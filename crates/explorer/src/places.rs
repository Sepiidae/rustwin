//! Navigation pane: Favorites, Libraries, Computer (drives/volumes), each an
//! expandable folder tree loaded lazily.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub struct Group {
    pub title: &'static str,
    pub items: Vec<(String, PathBuf)>,
}

pub fn groups() -> Vec<Group> {
    let home = dirs::home_dir();
    let mut fav = Vec::new();
    let push = |v: &mut Vec<(String, PathBuf)>, name: &str, p: Option<PathBuf>| {
        if let Some(p) = p.filter(|p| p.exists()) {
            v.push((name.to_string(), p));
        }
    };
    push(&mut fav, "Desktop", dirs::desktop_dir());
    push(&mut fav, "Downloads", dirs::download_dir());
    push(&mut fav, "Home", home.clone());
    if cfg!(target_os = "macos") {
        push(&mut fav, "Applications", Some("/Applications".into()));
    }

    let mut libs = Vec::new();
    push(&mut libs, "Documents", dirs::document_dir());
    push(&mut libs, "Pictures", dirs::picture_dir());
    push(&mut libs, "Music", dirs::audio_dir());
    push(&mut libs, "Videos", dirs::video_dir());

    vec![
        Group {
            title: "Favorites",
            items: fav,
        },
        Group {
            title: "Libraries",
            items: libs,
        },
        Group {
            title: "Computer",
            items: volumes(),
        },
    ]
}

#[cfg(target_os = "macos")]
fn volumes() -> Vec<(String, PathBuf)> {
    let mut v = vec![("Macintosh HD".to_string(), PathBuf::from("/"))];
    // Documentation screenshots show only the boot disk.
    if shell_ui::look::demo() {
        return v;
    }
    if let Ok(rd) = std::fs::read_dir("/Volumes") {
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            // The boot volume also appears here as a symlink to "/"; Time Machine
            // snapshots, Recovery and dot-volumes are hidden, as in Finder.
            if std::fs::read_link(&p).is_ok()
                || name.starts_with('.')
                || name.starts_with("com.apple.")
                || name == "Recovery"
            {
                continue;
            }
            v.push((e.file_name().to_string_lossy().into_owned(), p));
        }
    }
    v
}

#[cfg(windows)]
fn volumes() -> Vec<(String, PathBuf)> {
    // Skip A:/B: so we never wake a floppy drive.
    (b'C'..=b'Z')
        .map(|l| PathBuf::from(format!("{}:\\", l as char)))
        .filter(|p| p.exists())
        .map(|p| (format!("Local Disk ({})", &p.display().to_string()[..2]), p))
        .collect()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn volumes() -> Vec<(String, PathBuf)> {
    vec![("File System".into(), "/".into())]
}

/// Expanded/collapsed state and cached child folders for the tree.
#[derive(Default)]
pub struct Tree {
    pub expanded: HashSet<PathBuf>,
    children: HashMap<PathBuf, Vec<(String, PathBuf)>>,
}

impl Tree {
    /// Sub-folders of `dir` (not hidden), loaded on first expand.
    pub fn children(&mut self, dir: &Path) -> &[(String, PathBuf)] {
        self.children.entry(dir.to_path_buf()).or_insert_with(|| {
            let mut v: Vec<(String, PathBuf)> = std::fs::read_dir(dir)
                .map(|rd| {
                    rd.flatten()
                        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
                        .filter(|(n, p)| {
                            !n.starts_with('.') && p.extension().is_none_or(|x| x != "app")
                        })
                        .collect()
                })
                .unwrap_or_default();
            v.sort_by(|a, b| crate::listing::natural_cmp(&a.0, &b.0));
            v
        })
    }

    pub fn toggle(&mut self, dir: &Path) {
        if !self.expanded.remove(dir) {
            self.expanded.insert(dir.to_path_buf());
        }
    }

    /// Forget cached children so the next expand re-reads (after changes).
    pub fn refresh(&mut self, dir: &Path) {
        self.children.remove(dir);
    }
}
