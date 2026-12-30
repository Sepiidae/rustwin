//! Compare single-threaded and parallel copies of a generated tree.
//!
//!   cargo run --release -p shell-core --example copybench [files] [kb-per-file] [dest-dir]
//!
//! Pass a destination on another volume (e.g. a USB drive) to measure real I/O;
//! on the same APFS volume, macOS clones files, so this measures per-file overhead.

use shell_core::copy::{self, Conflict, Mode, Options, format_bytes};
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let files: usize = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(4000);
    let kb: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(64);
    let base = std::env::temp_dir().join(format!("rustwin-copybench-{}", std::process::id()));
    let dest_root = args
        .get(3)
        .map(PathBuf::from)
        .unwrap_or_else(|| base.clone());

    let src = base.join("src");
    std::fs::create_dir_all(&src).unwrap();
    let data = vec![42u8; kb * 1024];
    for i in 0..files {
        let dir = src.join(format!("d{:03}", i % 100));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("f{i}.bin")), &data).unwrap();
    }
    println!(
        "{files} files × {kb} KB = {}",
        format_bytes((files * kb * 1024) as u64)
    );

    for threads in [1, 0] {
        let dest = dest_root.join(format!("dst-{threads}-{}", std::process::id()));
        std::fs::create_dir_all(&dest).unwrap();
        let t = Instant::now();
        let p = copy::start(
            vec![src.clone()],
            dest.clone(),
            Options {
                mode: Mode::Copy,
                conflict: Conflict::KeepBoth,
                threads,
            },
            || {},
        )
        .wait();
        let secs = t.elapsed().as_secs_f64();
        assert!(
            p.errors.is_empty(),
            "{:?}",
            &p.errors[..p.errors.len().min(3)]
        );
        let label = if threads == 1 {
            "1 thread ".to_string()
        } else {
            "parallel ".to_string()
        };
        println!(
            "{label}: {secs:.2}s  ({}/s, {:.0} files/s)",
            format_bytes((p.done_bytes as f64 / secs) as u64),
            files as f64 / secs
        );
        std::fs::remove_dir_all(&dest).ok();
    }
    std::fs::remove_dir_all(&base).ok();
}
