//! Finding and starting the other Rustwin apps (start menu, Explorer, Task
//! Manager), and talking to the running start menu.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// The start menu's size, to open it just above the taskbar.
pub const START_MENU: [f32; 2] = [420.0, 540.0];

/// The start menu's single-instance port (see startmenu/src/instance.rs).
fn start_menu_addr() -> SocketAddr {
    let port = std::env::var("RUSTWIN_INSTANCE_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(47_811);
    (Ipv4Addr::LOCALHOST, port).into()
}

/// The app bundle name of a Rustwin binary on macOS.
fn bundle_name(bin: &str) -> &'static str {
    match bin {
        "startmenu" => "Rustwin Start Menu",
        "explorer" => "Rustwin Explorer",
        "taskmgr" => "Rustwin Task Manager",
        "diskusage" => "Rustwin Disk Usage",
        _ => "",
    }
}

/// Where the Rustwin program `bin` is installed: next to this program (the
/// Windows install folder, or a development build), else in its macOS app
/// bundle, beside ours or in /Applications.
pub fn find(bin: &str) -> Option<PathBuf> {
    let file = format!("{bin}{}", std::env::consts::EXE_SUFFIX);
    let exe = std::env::current_exe().ok();
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(dir) = exe.as_deref().and_then(Path::parent) {
        candidates.push(dir.join(&file));
    }
    if cfg!(target_os = "macos") && !bundle_name(bin).is_empty() {
        let inner = Path::new("Contents/MacOS").join(&file);
        let app = format!("{}.app", bundle_name(bin));
        // …/Rustwin Taskbar.app/Contents/MacOS/taskbar → …/
        if let Some(apps) = exe.as_deref().and_then(|e| e.ancestors().nth(4)) {
            candidates.push(apps.join(&app).join(&inner));
        }
        candidates.push(Path::new("/Applications").join(&app).join(&inner));
        if let Some(home) = dirs::home_dir() {
            candidates.push(home.join("Applications").join(&app).join(&inner));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Start the Rustwin program `bin` with `args`.
pub fn run(bin: &str, args: &[&std::ffi::OsStr]) -> std::io::Result<()> {
    let path = find(bin).unwrap_or_else(|| PathBuf::from(bin));
    Command::new(path).args(args).spawn().map(|_| ())
}

/// Open a folder in Rustwin Explorer (or the system file manager if it
/// isn't installed).
pub fn explore(dir: Option<&Path>) -> std::io::Result<()> {
    if find("explorer").is_some() {
        let args: Vec<&std::ffi::OsStr> = dir.map(Path::as_os_str).into_iter().collect();
        return run("explorer", &args);
    }
    let home = dirs::home_dir().unwrap_or_default();
    shell_core::launch::open(dir.unwrap_or(&home))
}

/// Task Manager: ours if installed, else the system's.
pub fn task_manager() -> std::io::Result<()> {
    if find("taskmgr").is_some() {
        return run("taskmgr", &[]);
    }
    if cfg!(windows) {
        Command::new("taskmgr.exe").spawn().map(|_| ())
    } else {
        shell_core::launch::open(Path::new(
            "/System/Applications/Utilities/Activity Monitor.app",
        ))
    }
}

/// Send one line to the running start menu; true if it answered.
fn tell_start_menu(line: &str) -> bool {
    let Ok(mut s) = TcpStream::connect_timeout(&start_menu_addr(), Duration::from_millis(150))
    else {
        return false;
    };
    let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
    if s.write_all(format!("{line}\n").as_bytes()).is_err() {
        return false;
    }
    let mut reply = String::new();
    BufReader::new(&s).read_line(&mut reply).is_ok() && reply.starts_with("rustwin-startmenu ok")
}

/// Toggle the start menu with its top-left corner at screen point `at`,
/// starting it if it isn't running. Runs in the background.
pub fn toggle_start_menu(at: [f32; 2]) {
    std::thread::spawn(move || {
        let [x, y] = at;
        if !tell_start_menu(&format!("rustwin-startmenu open-at {x},{y}")) {
            let pos = format!("{x},{y}");
            if let Err(e) = run("startmenu", &["--at".as_ref(), pos.as_ref()]) {
                eprintln!("taskbar: couldn't start the start menu: {e}");
            }
        }
    });
}

/// Tell the start menu every few seconds that we're running, so it hides its
/// floating Start button (the taskbar has its own).
pub fn announce_to_start_menu() {
    std::thread::spawn(|| {
        loop {
            tell_start_menu("rustwin-startmenu taskbar");
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn talks_the_start_menu_protocol() {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        // SAFETY: no other test in this crate reads the variable.
        unsafe { std::env::set_var("RUSTWIN_INSTANCE_PORT", port.to_string()) };
        let server = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut line = String::new();
            BufReader::new(&s).read_line(&mut line).unwrap();
            s.write_all(b"rustwin-startmenu ok\n").unwrap();
            line
        });
        assert!(tell_start_menu("rustwin-startmenu open-at 0,500"));
        assert_eq!(server.join().unwrap(), "rustwin-startmenu open-at 0,500\n");
    }

    #[test]
    fn unknown_programs_are_not_found() {
        assert_eq!(find("no-such-rustwin-program"), None);
    }
}
