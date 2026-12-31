//! The disk a folder is on: its space and inode use, and the list of disks.

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub total: u64,
    pub used: u64,
    /// Free space you can actually use (excluding space reserved for the system).
    pub avail: u64,
    /// (used, total) inodes, where the file system has a fixed number of them.
    pub inodes: Option<(u64, u64)>,
}

/// Space and inode use of the file system holding `path`.
pub fn usage(path: &Path) -> Option<Usage> {
    imp::usage(path)
}

/// Made-up figures for documentation screenshots.
pub fn demo() -> Usage {
    Usage {
        total: 494_384_795_648,
        used: 263_157_002_240,
        avail: 231_227_793_408,
        inodes: Some((2_103_331, 4_882_441_440)),
    }
}

/// The user's home folder, then each disk.
pub fn places() -> Vec<(String, PathBuf)> {
    let mut v = Vec::new();
    if let Some(h) = dirs::home_dir() {
        v.push(("Home".to_string(), h));
    }
    v.extend(imp::volumes());
    v
}

#[cfg(target_os = "macos")]
mod imp {
    use super::Usage;
    use std::path::{Path, PathBuf};

    pub fn usage(path: &Path) -> Option<Usage> {
        // statfs, not statvfs: statvfs's inode counts are 32-bit on macOS.
        let c = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).ok()?;
        let mut s: libc::statfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statfs(c.as_ptr(), &mut s) } != 0 {
            return None;
        }
        let bs = s.f_bsize as u64;
        Some(Usage {
            total: s.f_blocks * bs,
            used: (s.f_blocks - s.f_bfree) * bs,
            avail: s.f_bavail * bs,
            inodes: (s.f_files > 0).then(|| (s.f_files - s.f_ffree, s.f_files)),
        })
    }

    pub fn volumes() -> Vec<(String, PathBuf)> {
        let mut v = vec![("Macintosh HD".to_string(), PathBuf::from("/"))];
        if shell_ui::look::demo() {
            return v;
        }
        if let Ok(rd) = std::fs::read_dir("/Volumes") {
            for e in rd.flatten() {
                let p = e.path();
                let name = e.file_name().to_string_lossy().into_owned();
                // The boot disk shows up here too, as a link to "/".
                if std::fs::read_link(&p).is_ok()
                    || name.starts_with('.')
                    || name.starts_with("com.apple.")
                    || name == "Recovery"
                {
                    continue;
                }
                v.push((name, p));
            }
        }
        v
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use super::Usage;
    use std::path::{Path, PathBuf};

    pub fn usage(path: &Path) -> Option<Usage> {
        let c = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).ok()?;
        let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
            return None;
        }
        let bs = s.f_frsize as u64;
        let (files, ffree) = (s.f_files as u64, s.f_ffree as u64);
        Some(Usage {
            total: s.f_blocks as u64 * bs,
            used: (s.f_blocks as u64 - s.f_bfree as u64) * bs,
            avail: s.f_bavail as u64 * bs,
            // Btrfs and some others report 0: no fixed inode table.
            inodes: (files > 0).then(|| (files - ffree, files)),
        })
    }

    pub fn volumes() -> Vec<(String, PathBuf)> {
        vec![("File System".into(), "/".into())]
    }
}

#[cfg(windows)]
mod imp {
    use super::Usage;
    use std::path::{Path, PathBuf};
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows::core::HSTRING;

    pub fn usage(path: &Path) -> Option<Usage> {
        let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
        unsafe {
            GetDiskFreeSpaceExW(
                &HSTRING::from(path.as_os_str()),
                Some(&mut avail),
                Some(&mut total),
                Some(&mut free),
            )
        }
        .ok()?;
        Some(Usage {
            total,
            used: total.saturating_sub(free),
            avail,
            // NTFS has no fixed number of inodes (file records grow as needed).
            inodes: None,
        })
    }

    pub fn volumes() -> Vec<(String, PathBuf)> {
        // Skip A:/B: so a floppy drive never spins up.
        (b'C'..=b'Z')
            .map(|l| PathBuf::from(format!("{}:\\", l as char)))
            .filter(|p| p.exists())
            .map(|p| (format!("Local Disk ({})", &p.display().to_string()[..2]), p))
            .collect()
    }
}

#[cfg(not(any(unix, windows)))]
mod imp {
    use super::Usage;
    use std::path::{Path, PathBuf};
    pub fn usage(_: &Path) -> Option<Usage> {
        None
    }
    pub fn volumes() -> Vec<(String, PathBuf)> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn this_disk_has_space() {
        let u = super::usage(&std::env::temp_dir()).expect("usage");
        assert!(
            u.total > 0 && u.used <= u.total && u.avail <= u.total,
            "{u:?}"
        );
        if let Some((used, total)) = u.inodes {
            assert!(used > 0 && used <= total);
        }
    }
}
