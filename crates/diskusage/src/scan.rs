//! Walks a folder tree in parallel and records, for every folder, the space
//! its contents take on disk and how many inodes (files, folders and links)
//! they use.
//!
//! Nothing is counted twice: symlinks are counted but never followed, a
//! hard-linked file counts once, and the walk stays on the disk it started on
//! (other disks mounted inside are skipped).

use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Instant, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Dir,
    File,
    Link,
}

/// What the graphs and percentages measure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metric {
    /// Bytes on disk.
    Size,
    /// Inodes: files, folders and links.
    Items,
}

impl Metric {
    pub fn of(self, n: &Node) -> u64 {
        match self {
            Metric::Size => n.size,
            Metric::Items => n.items,
        }
    }
}

/// A file, link or folder; a folder's numbers cover everything inside it.
#[derive(Clone, Debug)]
pub struct Node {
    pub name: Box<str>,
    pub kind: Kind,
    /// Bytes on disk.
    pub size: u64,
    /// Inodes, this one included.
    pub items: u64,
    pub files: u64,
    /// Folders inside (not counting this one).
    pub dirs: u64,
    /// Newest modification time inside, in Unix seconds.
    pub modified: i64,
    /// A folder that couldn't be listed: its contents are unknown.
    pub unreadable: bool,
    /// Moved to the Trash since the scan.
    pub deleted: bool,
    pub children: Vec<Node>,
}

impl Node {
    pub fn new(name: &str, kind: Kind, size: u64, modified: i64) -> Self {
        Self {
            name: name.into(),
            kind,
            size,
            items: 1,
            files: (kind == Kind::File) as u64,
            dirs: 0,
            modified,
            unreadable: false,
            deleted: false,
            children: Vec::new(),
        }
    }

    pub fn is_dir(&self) -> bool {
        self.kind == Kind::Dir
    }

    /// Adds a finished child and rolls its totals up into this folder.
    pub fn push(&mut self, child: Node) {
        self.size += child.size;
        self.items += child.items;
        self.files += child.files;
        self.dirs += child.dirs + child.is_dir() as u64;
        self.modified = self.modified.max(child.modified);
        self.children.push(child);
    }

    /// The lower-case extension of a file: "mp4" for "Trip.MP4".
    pub fn ext(&self) -> Option<String> {
        if self.kind != Kind::File {
            return None;
        }
        let n = &self.name;
        match n.rfind('.') {
            Some(i) if i > 0 && i + 1 < n.len() => Some(n[i + 1..].to_lowercase()),
            _ => None,
        }
    }

    /// The node at `path`, a list of child indices from here.
    pub fn get(&self, path: &[u32]) -> Option<&Node> {
        let mut n = self;
        for &i in path {
            n = n.children.get(i as usize)?;
        }
        Some(n)
    }

    /// Marks the node at `path` as gone (after moving it to the Trash) and
    /// takes its numbers off every folder above it. Indices stay valid.
    pub fn remove(&mut self, path: &[u32]) -> bool {
        let Some((&last, parents)) = path.split_last() else {
            return false;
        };
        let Some(t) = self.get(path).filter(|t| !t.deleted) else {
            return false;
        };
        let (size, items, files, dirs) = (t.size, t.items, t.files, t.dirs + t.is_dir() as u64);
        let mut n = self;
        let take = |n: &mut Node| {
            n.size = n.size.saturating_sub(size);
            n.items = n.items.saturating_sub(items);
            n.files = n.files.saturating_sub(files);
            n.dirs = n.dirs.saturating_sub(dirs);
        };
        for &i in parents {
            take(n);
            n = &mut n.children[i as usize];
        }
        take(n);
        let t = &mut n.children[last as usize];
        t.deleted = true;
        t.size = 0;
        t.items = 0;
        t.files = 0;
        t.dirs = 0;
        t.children = Vec::new();
        true
    }
}

/// Space and file count per extension, across a whole tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtStat {
    /// Lower case, without the dot; empty for files without one.
    pub ext: String,
    pub size: u64,
    pub files: u64,
}

/// Biggest first.
pub fn extensions(root: &Node) -> Vec<ExtStat> {
    fn walk(n: &Node, m: &mut HashMap<String, (u64, u64)>) {
        if n.deleted {
            return;
        }
        if n.kind == Kind::File {
            let e = m.entry(n.ext().unwrap_or_default()).or_default();
            e.0 += n.size;
            e.1 += n.files;
        }
        for c in &n.children {
            walk(c, m);
        }
    }
    let mut m = HashMap::new();
    walk(root, &mut m);
    let mut v: Vec<ExtStat> = m
        .into_iter()
        .map(|(ext, (size, files))| ExtStat { ext, size, files })
        .collect();
    v.sort_by(|a, b| {
        b.size
            .cmp(&a.size)
            .then(b.files.cmp(&a.files))
            .then(a.ext.cmp(&b.ext))
    });
    v
}

/// Live counters from a running scan.
#[derive(Default)]
pub struct Progress {
    items: AtomicU64,
    bytes: AtomicU64,
    unreadable: AtomicU64,
    cancel: AtomicBool,
    done: AtomicBool,
    current: Mutex<PathBuf>,
}

impl Progress {
    pub fn items(&self) -> u64 {
        self.items.load(Ordering::Relaxed)
    }
    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }
    /// Folders that couldn't be read (no permission).
    pub fn unreadable(&self) -> u64 {
        self.unreadable.load(Ordering::Relaxed)
    }
    /// The folder being read right now.
    pub fn current(&self) -> PathBuf {
        self.current.lock().map(|c| c.clone()).unwrap_or_default()
    }
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

enum Msg {
    /// The top folder with its files; its folders follow as they finish.
    Root(Node),
    Child(Node),
}

/// A scan running on background threads.
pub struct Scan {
    pub progress: Arc<Progress>,
    pub started: Instant,
    rx: Receiver<Msg>,
}

impl Scan {
    /// Starts scanning `root`; `wake` is called whenever there's news.
    pub fn start(root: PathBuf, wake: impl Fn() + Send + Sync + 'static) -> Self {
        let progress = Arc::new(Progress::default());
        let (tx, rx) = mpsc::channel();
        let p = progress.clone();
        let wake = Arc::new(wake);
        std::thread::spawn(move || {
            let w = Walker::new(&root, p.clone());
            let name = root.display().to_string();
            match fs::metadata(&root) {
                Err(_) => {
                    let mut n = Node::new(&name, Kind::Dir, 0, 0);
                    n.unreadable = true;
                    let _ = tx.send(Msg::Root(n));
                }
                Ok(meta) if !meta.is_dir() => {
                    let _ = tx.send(Msg::Root(w.leaf(&name, Kind::File, &meta)));
                }
                Ok(meta) => {
                    let mut top = w.node(&name, &meta);
                    let dirs = w.read(&root, &mut top);
                    let _ = tx.send(Msg::Root(top));
                    wake();
                    // The top folder's subfolders are scanned in parallel and
                    // appear one by one as each finishes.
                    let wake2 = wake.clone();
                    dirs.into_par_iter().for_each_with(tx, |tx, (p, m, n)| {
                        let _ = tx.send(Msg::Child(w.dir(&p, &m, &n)));
                        wake2();
                    });
                }
            }
            p.done.store(true, Ordering::Release);
            wake();
        });
        Self {
            progress,
            started: Instant::now(),
            rx,
        }
    }

    /// Applies what's finished since the last call; true if `tree` changed.
    pub fn poll(&self, tree: &mut Option<Node>) -> bool {
        let mut changed = false;
        for m in self.rx.try_iter() {
            match m {
                Msg::Root(n) => *tree = Some(n),
                Msg::Child(n) => {
                    if let Some(t) = tree {
                        t.push(n);
                    }
                }
            }
            changed = true;
        }
        changed
    }

    /// Finished (or stopped); call `poll` once more to collect the rest.
    pub fn done(&self) -> bool {
        self.progress.done.load(Ordering::Acquire)
    }

    pub fn cancel(&self) {
        self.progress.cancel.store(true, Ordering::Relaxed);
    }
}

/// Scans `root` and waits for the result (tests and tools).
#[cfg(test)]
pub fn scan_blocking(root: &Path) -> Node {
    let s = Scan::start(root.to_path_buf(), || {});
    let mut tree = None;
    while !s.done() {
        s.poll(&mut tree);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    s.poll(&mut tree);
    tree.expect("the scan reports its root")
}

type Pending = (PathBuf, Metadata, String);

struct Walker {
    progress: Arc<Progress>,
    /// (device, inode) of hard-linked files already counted.
    #[cfg_attr(not(unix), allow(dead_code))]
    links: Mutex<HashSet<(u64, u64)>>,
    /// Devices the walk may enter; empty means any.
    #[cfg_attr(not(unix), allow(dead_code))]
    devices: Vec<u64>,
    skip: Vec<PathBuf>,
}

impl Walker {
    fn new(root: &Path, progress: Arc<Progress>) -> Self {
        #[allow(unused_mut)]
        let (mut devices, mut skip) = (Vec::new(), Vec::new());
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if let Ok(m) = fs::metadata(root) {
                devices.push(m.dev());
            }
        }
        #[cfg(target_os = "macos")]
        {
            // On the boot disk the system and data volumes look like one tree:
            // the data volume's folders (/Users, /Applications, …) are linked
            // in. Count them there, and skip the data volume's own mount point
            // so nothing is counted twice.
            use std::os::unix::fs::MetadataExt;
            let dev = |p: &Path| fs::metadata(p).map(|m| m.dev()).ok();
            let data = Path::new("/System/Volumes/Data");
            if let (Some(r), Some(sys), Some(d)) = (dev(root), dev(Path::new("/")), dev(data))
                && r == sys
                && d != sys
            {
                devices.push(d);
                skip.push(PathBuf::from("/System/Volumes"));
            }
        }
        let _ = root;
        Self {
            progress,
            links: Mutex::new(HashSet::new()),
            devices,
            skip,
        }
    }

    fn count(&self, size: u64, items: u64) {
        self.progress.items.fetch_add(items, Ordering::Relaxed);
        self.progress.bytes.fetch_add(size, Ordering::Relaxed);
    }

    /// A folder node holding only its own inode, so far.
    fn node(&self, name: &str, meta: &Metadata) -> Node {
        let size = shell_core::fsinfo::size_on_disk(meta);
        self.count(size, 1);
        Node::new(name, Kind::Dir, size, mtime(meta))
    }

    fn leaf(&self, name: &str, kind: Kind, meta: &Metadata) -> Node {
        let mut n = Node::new(name, kind, 0, mtime(meta));
        if self.first_link(meta) {
            n.size = shell_core::fsinfo::size_on_disk(meta);
        } else {
            // Another name for a file already counted.
            n.items = 0;
            n.files = 0;
        }
        self.count(n.size, n.items);
        n
    }

    fn dir(&self, path: &Path, meta: &Metadata, name: &str) -> Node {
        let mut node = self.node(name, meta);
        let dirs = self.read(path, &mut node);
        let kids: Vec<Node> = if dirs.len() > 1 {
            dirs.into_par_iter()
                .map(|(p, m, n)| self.dir(&p, &m, &n))
                .collect()
        } else {
            dirs.into_iter()
                .map(|(p, m, n)| self.dir(&p, &m, &n))
                .collect()
        };
        for k in kids {
            node.push(k);
        }
        node
    }

    /// Adds `path`'s files and links to `node`; returns its folders.
    fn read(&self, path: &Path, node: &mut Node) -> Vec<Pending> {
        if self.progress.cancelled() {
            return Vec::new();
        }
        if let Ok(mut c) = self.progress.current.try_lock() {
            *c = path.to_path_buf();
        }
        let Ok(rd) = fs::read_dir(path) else {
            node.unreadable = true;
            self.progress.unreadable.fetch_add(1, Ordering::Relaxed);
            return Vec::new();
        };
        let mut dirs = Vec::new();
        for e in rd.flatten() {
            // Doesn't follow symlinks.
            let Ok(meta) = e.metadata() else { continue };
            let name = e.file_name().to_string_lossy().into_owned();
            let ft = meta.file_type();
            if ft.is_dir() && !ft.is_symlink() {
                let p = e.path();
                if self.enters(&p, &meta) {
                    dirs.push((p, meta, name));
                }
            } else {
                let kind = if ft.is_symlink() {
                    Kind::Link
                } else {
                    Kind::File
                };
                node.push(self.leaf(&name, kind, &meta));
            }
        }
        dirs
    }

    fn enters(&self, path: &Path, meta: &Metadata) -> bool {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if !self.devices.is_empty() && !self.devices.contains(&meta.dev()) {
                return false;
            }
        }
        let _ = meta;
        !self.skip.iter().any(|s| s == path)
    }

    #[cfg(unix)]
    fn first_link(&self, meta: &Metadata) -> bool {
        use std::os::unix::fs::MetadataExt;
        meta.nlink() <= 1
            || self
                .links
                .lock()
                .map(|mut l| l.insert((meta.dev(), meta.ino())))
                .unwrap_or(true)
    }

    #[cfg(not(unix))]
    fn first_link(&self, _: &Metadata) -> bool {
        true
    }
}

fn mtime(meta: &Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rustwin-du-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn sample(name: &str) -> PathBuf {
        let d = tmp(name);
        fs::create_dir_all(d.join("a")).unwrap();
        fs::create_dir_all(d.join("b")).unwrap();
        fs::write(d.join("a/x.TXT"), vec![1u8; 10_000]).unwrap();
        fs::write(d.join("a/y.log"), b"log").unwrap();
        fs::write(d.join("c.txt"), b"hello").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(d.join("a"), d.join("link")).unwrap();
        d
    }

    #[test]
    fn counts_items_files_and_folders() {
        let d = sample("counts");
        let t = scan_blocking(&d);
        let links = cfg!(unix) as u64;
        // root, a, b, x, y, c (+ the link)
        assert_eq!(t.items, 6 + links);
        assert_eq!(t.files, 3);
        assert_eq!(t.dirs, 2);
        let sum: u64 = t.children.iter().map(|c| c.size).sum();
        assert!(t.size >= sum && sum > 10_000, "{} vs {sum}", t.size);
        let a = t.children.iter().find(|c| &*c.name == "a").unwrap();
        assert_eq!((a.items, a.files, a.dirs), (3, 2, 0));
        if let Some(l) = t.children.iter().find(|c| &*c.name == "link") {
            assert_eq!(l.kind, Kind::Link);
            assert!(l.children.is_empty(), "links aren't followed");
        }
        fs::remove_dir_all(d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn hard_links_count_once() {
        let d = tmp("links");
        fs::write(d.join("one"), vec![7u8; 50_000]).unwrap();
        fs::hard_link(d.join("one"), d.join("two")).unwrap();
        let t = scan_blocking(&d);
        assert_eq!(t.files, 1);
        assert_eq!(t.items, 2);
        let sizes: Vec<u64> = t.children.iter().map(|c| c.size).collect();
        assert_eq!(sizes.iter().filter(|s| **s == 0).count(), 1, "{sizes:?}");
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn remove_takes_numbers_off_every_parent() {
        let d = sample("remove");
        let mut t = scan_blocking(&d);
        let before = (t.size, t.items, t.files, t.dirs);
        let ai = t.children.iter().position(|c| &*c.name == "a").unwrap() as u32;
        let a_size = t.children[ai as usize].size;
        assert!(t.remove(&[ai]));
        assert!(!t.remove(&[ai]), "already gone");
        assert_eq!(t.size, before.0 - a_size);
        assert_eq!(t.items, before.1 - 3);
        assert_eq!(t.files, before.2 - 2);
        assert_eq!(t.dirs, before.3 - 1);
        assert!(t.children[ai as usize].deleted);
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn extensions_group_case_blind() {
        let mut root = Node::new("r", Kind::Dir, 0, 0);
        root.push(Node::new("A.TXT", Kind::File, 100, 0));
        root.push(Node::new("b.txt", Kind::File, 50, 0));
        root.push(Node::new("Makefile", Kind::File, 10, 0));
        root.push(Node::new(".profile", Kind::File, 5, 0));
        let e = extensions(&root);
        assert_eq!(
            e[0],
            ExtStat {
                ext: "txt".into(),
                size: 150,
                files: 2
            }
        );
        assert_eq!(
            e[1],
            ExtStat {
                ext: String::new(),
                size: 15,
                files: 2
            }
        );
    }

    #[test]
    fn missing_folder_is_unreadable() {
        let t = scan_blocking(Path::new("/definitely/not/here"));
        assert!(t.unreadable);
    }
}
