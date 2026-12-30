//! Facts for a Properties window: recursive folder size (measured in the
//! background with live progress), size on disk, permissions, formatting.

use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Running totals for a set of files/folders; updated live by a worker thread.
#[derive(Default)]
pub struct Measure {
    pub files: AtomicU64,
    pub folders: AtomicU64,
    pub bytes: AtomicU64,
    pub on_disk: AtomicU64,
    pub unreadable: AtomicU64,
    pub done: AtomicBool,
    cancel: AtomicBool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Totals {
    pub files: u64,
    pub folders: u64,
    pub bytes: u64,
    pub on_disk: u64,
    pub unreadable: u64,
    pub done: bool,
}

impl Measure {
    pub fn totals(&self) -> Totals {
        Totals {
            files: self.files.load(Ordering::Relaxed),
            folders: self.folders.load(Ordering::Relaxed),
            bytes: self.bytes.load(Ordering::Relaxed),
            on_disk: self.on_disk.load(Ordering::Relaxed),
            unreadable: self.unreadable.load(Ordering::Relaxed),
            done: self.done.load(Ordering::Acquire),
        }
    }

    /// Stop early (e.g. the Properties window closed).
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// Measure `paths` recursively on a background thread. Symlinks are counted
/// but not followed (so loops and links to huge trees don't inflate sizes).
/// The top-level folders themselves are not counted in `folders`, matching
/// Explorer's "Contains: N Files, M Folders".
pub fn measure(paths: Vec<PathBuf>, on_update: impl Fn() + Send + 'static) -> Arc<Measure> {
    let m = Arc::new(Measure::default());
    let m2 = m.clone();
    std::thread::spawn(move || {
        let mut last = std::time::Instant::now();
        for p in &paths {
            walk(&m2, p, true, &mut || {
                if last.elapsed().as_millis() > 50 {
                    on_update();
                    last = std::time::Instant::now();
                }
            });
        }
        m2.done.store(true, Ordering::Release);
        on_update();
    });
    m
}

fn walk(m: &Measure, path: &Path, top: bool, tick: &mut dyn FnMut()) {
    if m.cancel.load(Ordering::Relaxed) {
        return;
    }
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        m.unreadable.fetch_add(1, Ordering::Relaxed);
        return;
    };
    if meta.is_dir() {
        if !top {
            m.folders.fetch_add(1, Ordering::Relaxed);
        }
        match std::fs::read_dir(path) {
            Ok(rd) => {
                for e in rd.flatten() {
                    walk(m, &e.path(), false, tick);
                }
            }
            Err(_) => {
                m.unreadable.fetch_add(1, Ordering::Relaxed);
            }
        }
    } else {
        m.files.fetch_add(1, Ordering::Relaxed);
        m.bytes.fetch_add(meta.len(), Ordering::Relaxed);
        m.on_disk.fetch_add(size_on_disk(&meta), Ordering::Relaxed);
        tick();
    }
}

/// Bytes actually allocated on disk.
#[cfg(unix)]
pub fn size_on_disk(meta: &Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    meta.blocks() * 512
}

/// Approximation on Windows: rounded up to the usual 4 KB NTFS cluster.
#[cfg(not(unix))]
pub fn size_on_disk(meta: &Metadata) -> u64 {
    meta.len().div_ceil(4096) * 4096
}

/// 1234567 → "1,234,567"
pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// "1.5 MB (1,572,864 bytes)", as Explorer shows it.
pub fn size_with_bytes(n: u64) -> String {
    if n < 1024 {
        format!("{} bytes", thousands(n))
    } else {
        format!("{} ({} bytes)", crate::copy::format_bytes(n), thousands(n))
    }
}

/// Unix permission string like "rwxr-xr-x" (None on Windows).
#[cfg(unix)]
pub fn permissions(meta: &Metadata) -> Option<String> {
    use std::os::unix::fs::PermissionsExt;
    let mode = meta.permissions().mode();
    let bit = |m: u32, c: char| if mode & m != 0 { c } else { '-' };
    Some(
        [
            bit(0o400, 'r'),
            bit(0o200, 'w'),
            bit(0o100, 'x'),
            bit(0o040, 'r'),
            bit(0o020, 'w'),
            bit(0o010, 'x'),
            bit(0o004, 'r'),
            bit(0o002, 'w'),
            bit(0o001, 'x'),
        ]
        .iter()
        .collect(),
    )
}

#[cfg(not(unix))]
pub fn permissions(_: &Metadata) -> Option<String> {
    None
}

/// Windows "Hidden" attribute (or a leading dot elsewhere).
pub fn is_hidden(path: &Path, meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let _ = path;
        meta.file_attributes() & 0x2 != 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        path.file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('.'))
    }
}

/// Set or clear the Windows Hidden attribute. Not supported elsewhere
/// (hiding there means renaming to a dot-file).
#[cfg(windows)]
pub fn set_hidden(path: &Path, hidden: bool) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::MetadataExt;
    unsafe extern "system" {
        fn SetFileAttributesW(name: *const u16, attrs: u32) -> i32;
    }
    let attrs = std::fs::metadata(path)?.file_attributes();
    let new = if hidden { attrs | 0x2 } else { attrs & !0x2 };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: wide is NUL-terminated and outlives the call.
    if unsafe { SetFileAttributesW(wide.as_ptr(), new) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// `path` for display: on macOS and Linux, folders inside the home folder
/// are shown as `~/…`, as Finder and shells do. Windows shows full paths.
pub fn display_path(path: &Path) -> String {
    if !cfg!(windows)
        && let Some(home) = dirs::home_dir()
        && let Ok(rest) = path.strip_prefix(&home)
    {
        return if rest.as_os_str().is_empty() {
            "~".into()
        } else {
            format!("~/{}", rest.display())
        };
    }
    path.display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(size_with_bytes(12), "12 bytes");
        assert_eq!(size_with_bytes(1_572_864), "1.5 MB (1,572,864 bytes)");
    }

    #[test]
    fn measures_tree_without_following_links() {
        let root = std::env::temp_dir().join(format!("rustwin-measure-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        std::fs::write(root.join("x.bin"), vec![0u8; 1000]).unwrap();
        std::fs::write(root.join("a/y.bin"), vec![0u8; 2000]).unwrap();
        std::fs::write(root.join("a/b/z.bin"), vec![0u8; 3000]).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&root, root.join("a/loop")).unwrap();

        let m = measure(vec![root.clone()], || {});
        while !m.totals().done {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let t = m.totals();
        assert_eq!(t.folders, 2, "a and a/b; the root itself isn't counted");
        assert_eq!(
            t.files,
            if cfg!(unix) { 4 } else { 3 },
            "the symlink counts as one item"
        );
        assert!(t.bytes >= 6000 && t.bytes < 6000 + 4096);
        assert!(t.on_disk >= 6000);
        std::fs::remove_dir_all(root).ok();
    }

    #[cfg(unix)]
    #[test]
    fn permission_string() {
        use std::os::unix::fs::PermissionsExt;
        let p = std::env::temp_dir().join(format!("rustwin-perm-{}", std::process::id()));
        std::fs::write(&p, b"x").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o754)).unwrap();
        assert_eq!(
            permissions(&std::fs::metadata(&p).unwrap()).unwrap(),
            "rwxr-xr--"
        );
        std::fs::remove_file(p).ok();
    }

    #[cfg(unix)]
    #[test]
    fn display_path_abbreviates_home() {
        let home = dirs::home_dir().unwrap();
        assert_eq!(display_path(&home), "~");
        assert_eq!(display_path(&home.join("Documents/a")), "~/Documents/a");
        assert_eq!(display_path(Path::new("/tmp")), "/tmp");
    }
}
