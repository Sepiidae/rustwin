//! Parallel file copy / move engine used by Explorer.
//!
//! A job scans its sources once (so totals are known up front), creates the
//! directory skeleton, then copies files on a pool of worker threads. Progress
//! is lock-free (atomics) so the UI can poll it every frame for free.
//!
//! Fast paths:
//! - Moves on the same volume are a single `rename` per top-level item.
//! - Small files use `std::fs::copy`, which uses the OS's best primitive
//!   (APFS clones on macOS, `CopyFileEx` on Windows, `copy_file_range` on Linux).
//! - Large files are copied in chunks so progress moves smoothly and cancel is
//!   responsive.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Files at least this large are copied in chunks with fine-grained progress.
const CHUNKED_THRESHOLD: u64 = 32 * 1024 * 1024;
const CHUNK: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Copy,
    Move,
}

/// What to do when the destination name already exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conflict {
    /// Keep both: "report.txt" becomes "report (2).txt".
    KeepBoth,
    Overwrite,
    Skip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Scanning,
    Copying,
    Done,
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct Options {
    pub mode: Mode,
    pub conflict: Conflict,
    /// Worker threads; 0 = choose automatically.
    pub threads: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            mode: Mode::Copy,
            conflict: Conflict::KeepBoth,
            threads: 0,
        }
    }
}

/// A point-in-time view of a job, cheap to take every frame.
#[derive(Debug, Clone)]
pub struct Progress {
    pub phase: Phase,
    pub total_bytes: u64,
    pub done_bytes: u64,
    pub total_files: usize,
    pub done_files: usize,
    pub errors: Vec<(PathBuf, String)>,
    pub elapsed_secs: f64,
}

impl Progress {
    pub fn fraction(&self) -> f32 {
        if self.total_bytes == 0 {
            if self.total_files == 0 {
                1.0
            } else {
                self.done_files as f32 / self.total_files as f32
            }
        } else {
            (self.done_bytes as f64 / self.total_bytes as f64) as f32
        }
    }

    pub fn bytes_per_sec(&self) -> f64 {
        if self.elapsed_secs > 0.0 {
            self.done_bytes as f64 / self.elapsed_secs
        } else {
            0.0
        }
    }

    pub fn finished(&self) -> bool {
        matches!(self.phase, Phase::Done | Phase::Cancelled)
    }
}

#[derive(Default)]
struct Shared {
    phase: AtomicU8,
    total_bytes: AtomicU64,
    done_bytes: AtomicU64,
    total_files: AtomicUsize,
    done_files: AtomicUsize,
    cancel: AtomicBool,
    errors: Mutex<Vec<(PathBuf, String)>>,
}

impl Shared {
    fn error(&self, path: &Path, e: impl ToString) {
        self.errors
            .lock()
            .unwrap()
            .push((path.to_path_buf(), e.to_string()));
    }
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// Handle to a running job. Dropping it does not stop the job; call `cancel`.
#[derive(Clone)]
pub struct Job {
    shared: Arc<Shared>,
    started: Instant,
    pub sources: Vec<PathBuf>,
    pub dest: PathBuf,
    pub mode: Mode,
}

impl Job {
    pub fn progress(&self) -> Progress {
        let s = &self.shared;
        Progress {
            phase: match s.phase.load(Ordering::Acquire) {
                0 => Phase::Scanning,
                1 => Phase::Copying,
                2 => Phase::Done,
                _ => Phase::Cancelled,
            },
            total_bytes: s.total_bytes.load(Ordering::Relaxed),
            done_bytes: s.done_bytes.load(Ordering::Relaxed),
            total_files: s.total_files.load(Ordering::Relaxed),
            done_files: s.done_files.load(Ordering::Relaxed),
            errors: s.errors.lock().unwrap().clone(),
            elapsed_secs: self.started.elapsed().as_secs_f64(),
        }
    }

    pub fn cancel(&self) {
        self.shared.cancel.store(true, Ordering::Relaxed);
    }

    /// Block until the job finishes (used by tests and the benchmark).
    pub fn wait(&self) -> Progress {
        loop {
            let p = self.progress();
            if p.finished() {
                return p;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
}

/// Start copying or moving `sources` into the directory `dest`.
/// `on_update` is called from worker threads whenever progress changes
/// meaningfully (use it to request a UI repaint).
pub fn start(
    sources: Vec<PathBuf>,
    dest: PathBuf,
    opts: Options,
    on_update: impl Fn() + Send + Sync + 'static,
) -> Job {
    let shared = Arc::new(Shared::default());
    let job = Job {
        shared: shared.clone(),
        started: Instant::now(),
        sources: sources.clone(),
        dest: dest.clone(),
        mode: opts.mode,
    };
    let on_update = Arc::new(on_update);
    std::thread::spawn(move || {
        run(&shared, sources, &dest, &opts, on_update.clone());
        let phase = if shared.cancelled() { 3 } else { 2 };
        shared.phase.store(phase, Ordering::Release);
        on_update();
    });
    job
}

/// One file to copy.
struct Task {
    src: PathBuf,
    dst: PathBuf,
    size: u64,
    symlink: bool,
}

fn run(
    shared: &Shared,
    sources: Vec<PathBuf>,
    dest: &Path,
    opts: &Options,
    on_update: Arc<dyn Fn() + Send + Sync>,
) {
    let dest_canon = fs::canonicalize(dest).unwrap_or_else(|_| dest.to_path_buf());
    let mut tasks = Vec::new();
    let mut dirs = Vec::new();
    let mut move_cleanup = Vec::new();
    let mut taken: HashSet<PathBuf> = HashSet::new();

    for src in &sources {
        if shared.cancelled() {
            return;
        }
        let Some(name) = src.file_name() else {
            shared.error(src, "can't copy a filesystem root");
            continue;
        };
        // Refuse to copy a folder into itself or its own subfolder.
        if let Ok(sc) = fs::canonicalize(src)
            && dest_canon.starts_with(&sc)
        {
            shared.error(src, "the destination folder is inside the source folder");
            continue;
        }
        let mut target = dest.join(name);
        if same_file(src, &target) {
            // Copying onto itself (paste in the same folder): always keep both.
            if opts.mode == Mode::Move {
                continue;
            }
            target = unique_name(&target, &taken);
        } else if target.symlink_metadata().is_ok() || taken.contains(&target) {
            match opts.conflict {
                Conflict::KeepBoth => target = unique_name(&target, &taken),
                Conflict::Skip => continue,
                Conflict::Overwrite => {
                    let is_dir = target
                        .symlink_metadata()
                        .map(|m| m.is_dir())
                        .unwrap_or(false);
                    let r = if is_dir {
                        fs::remove_dir_all(&target)
                    } else {
                        fs::remove_file(&target)
                    };
                    if let Err(e) = r {
                        shared.error(&target, e);
                        continue;
                    }
                }
            }
        }
        taken.insert(target.clone());

        // Fast path: same-volume move is just a rename.
        if opts.mode == Mode::Move && fs::rename(src, &target).is_ok() {
            let n = count_files(&target);
            shared.total_files.fetch_add(n, Ordering::Relaxed);
            shared.done_files.fetch_add(n, Ordering::Relaxed);
            continue;
        }
        scan(shared, src, &target, &mut tasks, &mut dirs);
        if opts.mode == Mode::Move {
            move_cleanup.push(src.clone());
        }
    }

    // Largest first: keeps all workers busy until the end instead of one
    // worker grinding through a big file alone.
    tasks.sort_by_key(|t| std::cmp::Reverse(t.size));
    shared.phase.store(1, Ordering::Release);
    on_update();

    for d in &dirs {
        if let Err(e) = fs::create_dir_all(d) {
            shared.error(d, e);
        }
    }

    let threads = if opts.threads > 0 {
        opts.threads
    } else {
        std::thread::available_parallelism()
            .map_or(4, |n| n.get())
            .clamp(2, 8)
    };
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads.min(tasks.len().max(1)) {
            scope.spawn(|| {
                let mut buf = vec![0u8; CHUNK];
                let mut last_ping = Instant::now();
                loop {
                    if shared.cancelled() {
                        break;
                    }
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(t) = tasks.get(i) else { break };
                    match copy_one(shared, t, &mut buf) {
                        Ok(()) => {
                            shared.done_files.fetch_add(1, Ordering::Relaxed);
                        }
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => break,
                        Err(e) => {
                            shared.error(&t.src, e);
                            shared.done_files.fetch_add(1, Ordering::Relaxed);
                            // Count failed bytes as processed so the bar still completes.
                            shared.done_bytes.fetch_add(t.size, Ordering::Relaxed);
                        }
                    }
                    if last_ping.elapsed().as_millis() > 30 {
                        on_update();
                        last_ping = Instant::now();
                    }
                }
            });
        }
    });

    // Moves across volumes: delete originals only if everything copied cleanly.
    if opts.mode == Mode::Move && !shared.cancelled() && shared.errors.lock().unwrap().is_empty() {
        for src in move_cleanup {
            let is_dir = src.symlink_metadata().map(|m| m.is_dir()).unwrap_or(false);
            let r = if is_dir {
                fs::remove_dir_all(&src)
            } else {
                fs::remove_file(&src)
            };
            if let Err(e) = r {
                shared.error(&src, e);
            }
        }
    }
}

fn scan(shared: &Shared, src: &Path, dst: &Path, tasks: &mut Vec<Task>, dirs: &mut Vec<PathBuf>) {
    if shared.cancelled() {
        return;
    }
    let meta = match src.symlink_metadata() {
        Ok(m) => m,
        Err(e) => return shared.error(src, e),
    };
    if meta.file_type().is_symlink() {
        tasks.push(Task {
            src: src.into(),
            dst: dst.into(),
            size: 0,
            symlink: true,
        });
        shared.total_files.fetch_add(1, Ordering::Relaxed);
    } else if meta.is_dir() {
        dirs.push(dst.to_path_buf());
        match fs::read_dir(src) {
            Ok(rd) => {
                for entry in rd.flatten() {
                    scan(
                        shared,
                        &entry.path(),
                        &dst.join(entry.file_name()),
                        tasks,
                        dirs,
                    );
                }
            }
            Err(e) => shared.error(src, e),
        }
    } else {
        tasks.push(Task {
            src: src.into(),
            dst: dst.into(),
            size: meta.len(),
            symlink: false,
        });
        shared.total_files.fetch_add(1, Ordering::Relaxed);
        shared.total_bytes.fetch_add(meta.len(), Ordering::Relaxed);
    }
}

fn copy_one(shared: &Shared, t: &Task, buf: &mut [u8]) -> io::Result<()> {
    if t.symlink {
        return copy_symlink(&t.src, &t.dst);
    }
    if t.size < CHUNKED_THRESHOLD {
        fs::copy(&t.src, &t.dst)?;
        shared.done_bytes.fetch_add(t.size, Ordering::Relaxed);
        return Ok(());
    }
    let mut from = File::open(&t.src)?;
    let meta = from.metadata()?;
    let mut to = File::create(&t.dst)?;
    let mut copied = 0u64;
    loop {
        if shared.cancelled() {
            drop(to);
            let _ = fs::remove_file(&t.dst); // don't leave a truncated file behind
            shared.done_bytes.fetch_sub(copied, Ordering::Relaxed);
            return Err(io::ErrorKind::Interrupted.into());
        }
        let n = from.read(buf)?;
        if n == 0 {
            break;
        }
        to.write_all(&buf[..n])?;
        copied += n as u64;
        shared.done_bytes.fetch_add(n as u64, Ordering::Relaxed);
    }
    to.set_permissions(meta.permissions())?;
    if let Ok(m) = meta.modified() {
        let _ = to.set_modified(m);
    }
    Ok(())
}

#[cfg(unix)]
fn copy_symlink(src: &Path, dst: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(fs::read_link(src)?, dst)
}

#[cfg(windows)]
fn copy_symlink(src: &Path, dst: &Path) -> io::Result<()> {
    // Creating symlinks needs Developer Mode or admin on Windows; copy the target instead.
    fs::copy(src, dst).map(|_| ())
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// "name.ext" → "name (2).ext", "name (3).ext", … — the first that's free.
pub fn unique_name(path: &Path, taken: &HashSet<PathBuf>) -> PathBuf {
    let parent = path.parent().unwrap_or(Path::new(""));
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    // Folders with dots ("my.folder") have no real extension.
    let (stem, ext) = if path.is_dir() {
        (format!("{stem}{ext}"), String::new())
    } else {
        (stem, ext)
    };
    (2..)
        .map(|n| parent.join(format!("{stem} ({n}){ext}")))
        .find(|p| p.symlink_metadata().is_err() && !taken.contains(p))
        .expect("unbounded")
}

fn count_files(path: &Path) -> usize {
    match path.symlink_metadata() {
        Ok(m) if m.is_dir() => fs::read_dir(path)
            .map(|rd| rd.flatten().map(|e| count_files(&e.path())).sum())
            .unwrap_or(0),
        Ok(_) => 1,
        Err(_) => 0,
    }
}

/// "1.5 MB", "830 KB", "12 bytes".
pub fn format_bytes(n: u64) -> String {
    const UNITS: [&str; 5] = ["KB", "MB", "GB", "TB", "PB"];
    if n < 1024 {
        return format!("{n} bytes");
    }
    let mut v = n as f64 / 1024.0;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if v < 10.0 {
        format!("{v:.1} {}", UNITS[u])
    } else {
        format!("{v:.0} {}", UNITS[u])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tmp(PathBuf);
    impl Tmp {
        fn new(tag: &str) -> Self {
            static N: AtomicUsize = AtomicUsize::new(0);
            let p = std::env::temp_dir().join(format!(
                "rustwin-copy-{tag}-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            Tmp(p)
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn tree(root: &Path) {
        fs::create_dir_all(root.join("src/sub/deeper")).unwrap();
        fs::write(root.join("src/a.txt"), b"alpha").unwrap();
        fs::write(root.join("src/sub/b.bin"), vec![7u8; 100_000]).unwrap();
        fs::write(root.join("src/sub/deeper/c.txt"), b"charlie").unwrap();
        fs::create_dir_all(root.join("src/empty")).unwrap();
    }

    fn opts(mode: Mode, conflict: Conflict) -> Options {
        Options {
            mode,
            conflict,
            threads: 4,
        }
    }

    #[test]
    fn copies_tree_with_totals() {
        let t = Tmp::new("tree");
        tree(&t.0);
        fs::create_dir(t.0.join("dst")).unwrap();
        let p = start(
            vec![t.0.join("src")],
            t.0.join("dst"),
            opts(Mode::Copy, Conflict::KeepBoth),
            || {},
        )
        .wait();
        assert_eq!(p.phase, Phase::Done);
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        assert_eq!(p.total_files, 3);
        assert_eq!(p.done_files, 3);
        assert_eq!(p.total_bytes, 5 + 100_000 + 7);
        assert_eq!(p.done_bytes, p.total_bytes);
        assert_eq!(
            fs::read(t.0.join("dst/src/sub/b.bin")).unwrap().len(),
            100_000
        );
        assert_eq!(
            fs::read(t.0.join("dst/src/sub/deeper/c.txt")).unwrap(),
            b"charlie"
        );
        assert!(t.0.join("dst/src/empty").is_dir());
        assert!(t.0.join("src/a.txt").exists(), "copy keeps the source");
    }

    #[test]
    fn large_file_chunked_copy_is_exact() {
        let t = Tmp::new("large");
        let data: Vec<u8> = (0..(CHUNKED_THRESHOLD as usize + 12_345))
            .map(|i| (i % 251) as u8)
            .collect();
        fs::write(t.0.join("big.dat"), &data).unwrap();
        fs::create_dir(t.0.join("dst")).unwrap();
        let p = start(
            vec![t.0.join("big.dat")],
            t.0.join("dst"),
            opts(Mode::Copy, Conflict::KeepBoth),
            || {},
        )
        .wait();
        assert!(p.errors.is_empty());
        assert_eq!(fs::read(t.0.join("dst/big.dat")).unwrap(), data);
    }

    #[test]
    fn paste_into_same_folder_keeps_both() {
        let t = Tmp::new("same");
        fs::write(t.0.join("report.txt"), b"1").unwrap();
        for _ in 0..2 {
            start(
                vec![t.0.join("report.txt")],
                t.0.clone(),
                opts(Mode::Copy, Conflict::Overwrite),
                || {},
            )
            .wait();
        }
        assert!(t.0.join("report (2).txt").exists());
        assert!(t.0.join("report (3).txt").exists());
    }

    #[test]
    fn conflict_policies() {
        let t = Tmp::new("conflict");
        fs::create_dir_all(t.0.join("a")).unwrap();
        fs::create_dir_all(t.0.join("b")).unwrap();
        fs::write(t.0.join("a/x.txt"), b"new").unwrap();
        fs::write(t.0.join("b/x.txt"), b"old").unwrap();
        let src = vec![t.0.join("a/x.txt")];

        start(
            src.clone(),
            t.0.join("b"),
            opts(Mode::Copy, Conflict::Skip),
            || {},
        )
        .wait();
        assert_eq!(fs::read(t.0.join("b/x.txt")).unwrap(), b"old");

        start(
            src.clone(),
            t.0.join("b"),
            opts(Mode::Copy, Conflict::KeepBoth),
            || {},
        )
        .wait();
        assert_eq!(fs::read(t.0.join("b/x (2).txt")).unwrap(), b"new");

        start(
            src,
            t.0.join("b"),
            opts(Mode::Copy, Conflict::Overwrite),
            || {},
        )
        .wait();
        assert_eq!(fs::read(t.0.join("b/x.txt")).unwrap(), b"new");
    }

    #[test]
    fn move_same_volume_renames() {
        let t = Tmp::new("move");
        tree(&t.0);
        fs::create_dir(t.0.join("dst")).unwrap();
        let p = start(
            vec![t.0.join("src")],
            t.0.join("dst"),
            opts(Mode::Move, Conflict::KeepBoth),
            || {},
        )
        .wait();
        assert!(p.errors.is_empty());
        assert_eq!(p.done_files, 3);
        assert!(!t.0.join("src").exists());
        assert!(t.0.join("dst/src/sub/deeper/c.txt").exists());
    }

    #[test]
    fn refuses_copy_into_itself() {
        let t = Tmp::new("self");
        tree(&t.0);
        let p = start(
            vec![t.0.join("src")],
            t.0.join("src/sub"),
            opts(Mode::Copy, Conflict::KeepBoth),
            || {},
        )
        .wait();
        assert_eq!(p.errors.len(), 1);
        assert!(!t.0.join("src/sub/src").exists());
    }

    #[test]
    fn cancel_stops_and_leaves_no_partial_file() {
        let t = Tmp::new("cancel");
        fs::write(
            t.0.join("big.dat"),
            vec![1u8; (CHUNKED_THRESHOLD * 4) as usize],
        )
        .unwrap();
        fs::create_dir(t.0.join("dst")).unwrap();
        let job = start(
            vec![t.0.join("big.dat")],
            t.0.join("dst"),
            opts(Mode::Copy, Conflict::KeepBoth),
            || {},
        );
        job.cancel();
        let p = job.wait();
        assert_eq!(p.phase, Phase::Cancelled);
        let copied = t.0.join("dst/big.dat");
        assert!(!copied.exists() || fs::metadata(&copied).unwrap().len() == CHUNKED_THRESHOLD * 4);
    }

    #[test]
    fn formats_sizes() {
        assert_eq!(format_bytes(12), "12 bytes");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(5 * 1024 * 1024 * 1024), "5.0 GB");
        assert_eq!(format_bytes(300 * 1024 * 1024), "300 MB");
    }
}
