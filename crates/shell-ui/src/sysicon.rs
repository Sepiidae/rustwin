//! Real icons from the operating system, for apps, files and folders:
//! `NSWorkspace iconForFile` on macOS, `IShellItemImageFactory` on Windows.
//! Called on background threads by the texture cache.

use std::path::Path;

/// RGBA pixels plus size.
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The OS icon for `path` at roughly `size`×`size` pixels, if available.
pub fn icon(path: &Path, size: u32) -> Option<Pixels> {
    imp::icon(path, size)
}

#[cfg(target_os = "macos")]
mod imp {
    use super::Pixels;
    use objc2::AnyThread;
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSWorkspace};
    use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString};
    use std::path::Path;

    pub fn icon(path: &Path, size: u32) -> Option<Pixels> {
        objc2::rc::autoreleasepool(|_| {
            let ws = NSWorkspace::sharedWorkspace();
            let img = ws.iconForFile(&NSString::from_str(path.to_str()?));
            let s = size as f64;
            img.setSize(NSSize::new(s, s));
            let mut rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(s, s));
            // SAFETY: rect is a valid pointer; no context or hints.
            let cg = unsafe { img.CGImageForProposedRect_context_hints(&mut rect, None, None) }?;
            let rep = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &cg);
            // SAFETY: empty properties dictionary of the right type.
            let png = unsafe {
                rep.representationUsingType_properties(
                    NSBitmapImageFileType::PNG,
                    &NSDictionary::new(),
                )
            }?;
            let decoded = image::load_from_memory(&png.to_vec()).ok()?.to_rgba8();
            Some(Pixels {
                width: decoded.width(),
                height: decoded.height(),
                rgba: decoded.into_raw(),
            })
        })
    }
}

#[cfg(windows)]
mod imp {
    use super::Pixels;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC,
        GetDIBits, GetObjectW, HBITMAP, HGDIOBJ, ReleaseDC,
    };
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
    };
    use windows::core::PCWSTR;

    pub fn icon(path: &Path, size: u32) -> Option<Pixels> {
        // SAFETY: plain Win32/COM calls with valid arguments; every handle we
        // create is released before returning.
        unsafe {
            // Each worker thread needs COM; repeated init on a thread is harmless.
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            let factory: IShellItemImageFactory =
                SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
            let hbmp = factory
                .GetImage(
                    SIZE {
                        cx: size as i32,
                        cy: size as i32,
                    },
                    SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK,
                )
                .ok()?;
            let px = read_bitmap(hbmp);
            let _ = DeleteObject(HGDIOBJ(hbmp.0));
            px
        }
    }

    unsafe fn read_bitmap(hbmp: HBITMAP) -> Option<Pixels> {
        unsafe {
            let mut bm = BITMAP::default();
            if GetObjectW(
                HGDIOBJ(hbmp.0),
                std::mem::size_of::<BITMAP>() as i32,
                Some(&mut bm as *mut _ as *mut _),
            ) == 0
            {
                return None;
            }
            let (w, h) = (bm.bmWidth, bm.bmHeight.abs());
            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top-down rows
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bgra = vec![0u8; (w * h * 4) as usize];
            let dc = GetDC(None);
            let rows = GetDIBits(
                dc,
                hbmp,
                0,
                h as u32,
                Some(bgra.as_mut_ptr() as *mut _),
                &mut info,
                DIB_RGB_COLORS,
            );
            ReleaseDC(None, dc);
            if rows == 0 {
                return None;
            }
            // BGRA (premultiplied) → RGBA (straight).
            for px in bgra.as_chunks_mut::<4>().0 {
                let a = px[3] as u32;
                let (b, g, r) = (px[0] as u32, px[1] as u32, px[2] as u32);
                // Undo premultiplication; fully transparent pixels become 0.
                let un = |c: u32| {
                    (c * 255 + a / 2)
                        .checked_div(a)
                        .map_or(0, |v| v.min(255) as u8)
                };
                px[0] = un(r);
                px[1] = un(g);
                px[2] = un(b);
            }
            Some(Pixels {
                width: w as u32,
                height: h as u32,
                rgba: bgra,
            })
        }
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn notepad_has_an_icon() {
            let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
            let px = super::icon(std::path::Path::new(&format!(r"{windir}\notepad.exe")), 32)
                .expect("icon");
            assert!(px.width >= 16 && px.rgba.iter().skip(3).step_by(4).any(|&a| a > 0));
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod imp {
    pub fn icon(_: &std::path::Path, _: u32) -> Option<super::Pixels> {
        None
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    #[test]
    fn finder_has_an_icon() {
        let px = super::icon(
            std::path::Path::new("/System/Library/CoreServices/Finder.app"),
            64,
        )
        .expect("icon");
        assert!(px.width >= 64);
        assert!(
            px.rgba.iter().skip(3).step_by(4).any(|&a| a > 0),
            "icon is not fully transparent"
        );
    }
}
