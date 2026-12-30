//! "Opens with": the default application for a file, by name.

use std::path::Path;

/// Friendly name of the app that opens `path` by default ("TextEdit", "Notepad").
pub fn default_app_name(path: &Path) -> Option<String> {
    imp::default_app_name(path)
}

#[cfg(target_os = "macos")]
mod imp {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSString, NSURL};
    use std::path::Path;

    pub fn default_app_name(path: &Path) -> Option<String> {
        objc2::rc::autoreleasepool(|_| {
            let url = NSURL::fileURLWithPath(&NSString::from_str(path.to_str()?));
            let app = NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&url)?;
            let app_path = app.path()?.to_string();
            Path::new(&app_path)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
        })
    }
}

#[cfg(windows)]
mod imp {
    use std::path::Path;
    use windows::Win32::UI::Shell::{ASSOCF_NONE, ASSOCSTR_FRIENDLYAPPNAME, AssocQueryStringW};
    use windows::core::{HSTRING, PCWSTR, PWSTR};

    pub fn default_app_name(path: &Path) -> Option<String> {
        let ext = format!(".{}", path.extension()?.to_string_lossy());
        let ext = HSTRING::from(ext);
        let mut buf = vec![0u16; 512];
        let mut len = buf.len() as u32;
        // SAFETY: buffer and length describe valid writable memory.
        unsafe {
            AssocQueryStringW(
                ASSOCF_NONE,
                ASSOCSTR_FRIENDLYAPPNAME,
                &ext,
                PCWSTR::null(),
                Some(PWSTR(buf.as_mut_ptr())),
                &mut len,
            )
        }
        .ok()
        .ok()?;
        let end = buf.iter().position(|&c| c == 0).unwrap_or(0);
        (end > 0).then(|| String::from_utf16_lossy(&buf[..end]))
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod imp {
    pub fn default_app_name(_: &std::path::Path) -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "macos")]
    #[test]
    fn text_files_have_a_default_app() {
        let p = std::env::temp_dir().join(format!("rustwin-assoc-{}.txt", std::process::id()));
        std::fs::write(&p, b"hi").unwrap();
        let name = super::default_app_name(&p);
        std::fs::remove_file(&p).ok();
        assert!(name.is_some_and(|n| !n.is_empty()));
    }

    // Which apps are registered depends on the machine (CI's Windows Server
    // image has no .txt handler), so only assert what holds everywhere.
    #[cfg(windows)]
    #[test]
    fn lookup_is_safe_on_any_machine() {
        let unknown = std::path::Path::new("x.rustwin-no-such-extension");
        assert_eq!(super::default_app_name(unknown), None);
        assert_eq!(
            super::default_app_name(std::path::Path::new("no-extension")),
            None
        );
        if let Some(name) = super::default_app_name(std::path::Path::new("x.txt")) {
            assert!(!name.is_empty());
        }
    }
}
