//! Folder contents: loaded on a background thread, sorted, filtered, and
//! refreshed automatically when the folder changes on disk.

use notify::{RecursiveMode, Watcher};
use shell_core::filekind::{self, Kind};
use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant, SystemTime};

#[derive(Debug, Clone)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub kind: Kind,
    pub type_label: String,
    pub ext: String,
    pub hidden: bool,
}

impl Entry {
    pub fn from_path(path: PathBuf) -> Option<Self> {
        let meta = std::fs::metadata(&path)
            .or_else(|_| std::fs::symlink_metadata(&path))
            .ok()?;
        let name = path.file_name()?.to_string_lossy().into_owned();
        let is_dir = meta.is_dir();
        Some(Self {
            kind: filekind::kind_of(&path, is_dir),
            type_label: filekind::type_label(&path, is_dir),
            ext: path
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default(),
            hidden: is_hidden(&name, &meta),
            size: if is_dir { 0 } else { meta.len() },
            modified: meta.modified().ok(),
            is_dir,
            name,
            path,
        })
    }

    /// Folders (but not .app bundles) are navigated into rather than opened.
    pub fn is_folder(&self) -> bool {
        self.is_dir && self.kind == Kind::Folder
    }
}

#[cfg(windows)]
fn is_hidden(name: &str, meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 0x2;
    const SYSTEM: u32 = 0x4;
    name.starts_with('.') || meta.file_attributes() & (HIDDEN | SYSTEM) != 0
}

#[cfg(not(windows))]
fn is_hidden(name: &str, _: &std::fs::Metadata) -> bool {
    name.starts_with('.')
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortBy {
    Name,
    Modified,
    Type,
    Size,
}

/// Sort folders first, then by the column; names compare "naturally"
/// (file2 before file10) and case-insensitively.
pub fn sort(entries: &mut [Entry], by: SortBy, ascending: bool) {
    entries.sort_by(|a, b| {
        let folders_first = b.is_folder().cmp(&a.is_folder());
        if folders_first != Ordering::Equal {
            return folders_first;
        }
        let ord = match by {
            SortBy::Name => natural_cmp(&a.name, &b.name),
            SortBy::Modified => a.modified.cmp(&b.modified),
            SortBy::Type => a
                .type_label
                .cmp(&b.type_label)
                .then_with(|| natural_cmp(&a.name, &b.name)),
            SortBy::Size => a.size.cmp(&b.size),
        };
        if ascending { ord } else { ord.reverse() }
    });
}

pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let na: String = std::iter::from_fn(|| a.next_if(|c| c.is_ascii_digit())).collect();
                let nb: String = std::iter::from_fn(|| b.next_if(|c| c.is_ascii_digit())).collect();
                let (ta, tb) = (na.trim_start_matches('0'), nb.trim_start_matches('0'));
                let ord = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (Some(x), Some(y)) => {
                let ord = x.to_lowercase().cmp(y.to_lowercase());
                if ord != Ordering::Equal {
                    return ord;
                }
                a.next();
                b.next();
            }
        }
    }
}

pub struct Loaded {
    pub generation: u64,
    pub result: Result<Vec<Entry>, String>,
}

/// Loads folders in the background and watches the current one for changes.
pub struct Loader {
    generation: u64,
    rx: Receiver<Loaded>,
    tx: mpsc::Sender<Loaded>,
    ctx: egui::Context,
    watcher: Option<notify::RecommendedWatcher>,
    changes: Receiver<()>,
    changes_tx: mpsc::Sender<()>,
    dirty_since: Option<Instant>,
}

use eframe::egui;

impl Loader {
    pub fn new(ctx: &egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let (changes_tx, changes) = mpsc::channel();
        Self {
            generation: 0,
            rx,
            tx,
            ctx: ctx.clone(),
            watcher: None,
            changes,
            changes_tx,
            dirty_since: None,
        }
    }

    /// Start loading `dir`; any older load still in flight is ignored when it lands.
    pub fn load(&mut self, dir: &Path) {
        self.generation += 1;
        let generation = self.generation;
        let (tx, ctx, dir) = (self.tx.clone(), self.ctx.clone(), dir.to_path_buf());
        std::thread::spawn(move || {
            let result = std::fs::read_dir(&dir)
                .map_err(|e| e.to_string())
                .map(|rd| {
                    rd.flatten()
                        .filter_map(|e| Entry::from_path(e.path()))
                        .collect::<Vec<_>>()
                });
            let _ = tx.send(Loaded { generation, result });
            ctx.request_repaint();
        });
    }

    /// Watch `dir` so outside changes (another app, a finished copy) show up.
    pub fn watch(&mut self, dir: &Path) {
        let (tx, ctx) = (self.changes_tx.clone(), self.ctx.clone());
        self.watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if res.is_ok() {
                let _ = tx.send(());
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        })
        .ok()
        .and_then(|mut w| w.watch(dir, RecursiveMode::NonRecursive).ok().map(|_| w));
    }

    /// The newest finished load, if any arrived since the last call.
    pub fn poll(&mut self) -> Option<Loaded> {
        let mut newest = None;
        for l in self.rx.try_iter() {
            if l.generation == self.generation {
                newest = Some(l);
            }
        }
        newest
    }

    /// True (once) when the watched folder changed and has been quiet for a moment.
    pub fn changed(&mut self) -> bool {
        if self.changes.try_iter().count() > 0 {
            self.dirty_since = Some(Instant::now());
        }
        match self.dirty_since {
            Some(t) if t.elapsed() >= Duration::from_millis(150) => {
                self.dirty_since = None;
                true
            }
            Some(_) => {
                self.ctx.request_repaint_after(Duration::from_millis(160));
                false
            }
            None => false,
        }
    }
}

/// "12/29/2026 8:05 PM" in local time.
pub fn format_time(t: SystemTime) -> String {
    chrono::DateTime::<chrono::Local>::from(t)
        .format("%-m/%-d/%Y %-I:%M %p")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order() {
        let mut v = vec!["file10", "File2", "file1", "a"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, ["a", "file1", "File2", "file10"]);
    }

    #[test]
    fn folders_sort_first() {
        let dir = std::env::temp_dir().join(format!("rustwin-sort-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("zfolder")).unwrap();
        std::fs::write(dir.join("a.txt"), b"x").unwrap();
        let mut e: Vec<Entry> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter_map(|e| Entry::from_path(e.path()))
            .collect();
        sort(&mut e, SortBy::Name, true);
        assert_eq!(e[0].name, "zfolder");
        std::fs::remove_dir_all(dir).ok();
    }
}
