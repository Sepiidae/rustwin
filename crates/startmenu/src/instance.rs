//! Single instance: running `startmenu` while it's already running toggles the
//! existing menu instead of starting a second copy. This also lets you bind the
//! menu to anything that can run a command (a Dock alias, a keyboard tool, a
//! taskbar pin).
//!
//! If the new launch is a *different build* (you rebuilt or upgraded), the old
//! instance quits and the new one takes over, so you never keep running stale code.
//!
//! Uses a loopback TCP socket with a handshake, so an unrelated program that
//! happens to own the port is never mistaken for us.
//!
//! The taskbar talks to the same socket with two build-independent lines:
//! `rustwin-startmenu open-at X,Y` toggles the menu with its top-left corner
//! at screen point X,Y, and `rustwin-startmenu taskbar` (sent every few
//! seconds) says a taskbar with its own Start button is running.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

const PORT: u16 = 47_811;
const HELLO: &str = "rustwin-startmenu toggle ";
const ACK: &str = "rustwin-startmenu ok\n";
const REPLACE: &str = "rustwin-startmenu replace\n";
const OPEN_AT: &str = "rustwin-startmenu open-at ";
const TASKBAR: &str = "rustwin-startmenu taskbar";

/// What arrives from outside the process.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Request {
    /// Toggle the menu; open it with its top-left at this screen point if given.
    Toggle(Option<[f32; 2]>),
    /// A taskbar with its own Start button is running.
    Taskbar,
}

pub enum Instance {
    /// We're the running instance; toggle requests arrive on the channel.
    Primary,
    /// The running instance was asked to toggle; this process should exit.
    Forwarded,
    /// Couldn't coordinate (port taken by something else); run standalone.
    Standalone,
}

fn addr() -> SocketAddr {
    // RUSTWIN_INSTANCE_PORT lets tests run without touching a real running instance.
    let port = std::env::var("RUSTWIN_INSTANCE_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(PORT);
    (Ipv4Addr::LOCALHOST, port).into()
}

/// Identifies this exact binary: its size and modification time.
fn build_id() -> String {
    std::env::current_exe()
        .and_then(std::fs::metadata)
        .map(|m| {
            let t = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
            format!("{}-{}", m.len(), t.map_or(0, |d| d.as_nanos()))
        })
        .unwrap_or_else(|_| env!("CARGO_PKG_VERSION").to_string())
}

/// What a client should do after handing its request to the running instance.
#[derive(Debug, PartialEq)]
enum Reply {
    Toggled,
    Replace,
}

/// Hand off to a running instance, or become the running instance.
/// `on_toggle` is called (on a background thread) for each toggle request.
pub fn acquire(
    tx: Sender<Request>,
    at: Option<[f32; 2]>,
    on_toggle: impl Fn() + Send + 'static,
) -> Instance {
    let id = build_id();
    match forward(&id, at) {
        Ok(Reply::Toggled) => return Instance::Forwarded,
        Ok(Reply::Replace) | Err(_) => {}
    }
    // The old instance may still be shutting down after a Replace; wait briefly for the port.
    let deadline = Instant::now() + Duration::from_secs(3);
    let listener = loop {
        match TcpListener::bind(addr()) {
            Ok(l) => break l,
            Err(_) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => return Instance::Standalone,
        }
    };
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
            let mut line = String::new();
            if BufReader::new(&stream).read_line(&mut line).is_err() {
                continue;
            }
            let line = line.trim_end();
            let request = if let Some(pos) = line.strip_prefix(OPEN_AT) {
                Some(Request::Toggle(parse_at(pos)))
            } else if line == TASKBAR {
                Some(Request::Taskbar)
            } else {
                None
            };
            if let Some(r) = request {
                let _ = stream.write_all(ACK.as_bytes());
                if tx.send(r).is_err() {
                    break;
                }
                on_toggle();
                continue;
            }
            // "<build-id>" or "<build-id> <x>,<y>"
            let Some(rest) = line.strip_prefix(HELLO) else {
                continue;
            };
            let (their_id, at) = match rest.split_once(' ') {
                Some((i, pos)) => (i, parse_at(pos)),
                None => (rest, None),
            };
            if their_id == id {
                let _ = stream.write_all(ACK.as_bytes());
                if tx.send(Request::Toggle(at)).is_err() {
                    break;
                }
                on_toggle();
            } else {
                // A different build was launched: step aside for it. State is saved
                // on every change, so exiting here loses nothing.
                let _ = stream.write_all(REPLACE.as_bytes());
                let _ = stream.flush();
                std::process::exit(0);
            }
        }
    });
    Instance::Primary
}

/// "120,640" → [120.0, 640.0]
pub fn parse_at(s: &str) -> Option<[f32; 2]> {
    let (x, y) = s.split_once(',')?;
    let p = [x.trim().parse().ok()?, y.trim().parse().ok()?];
    p.iter().all(|v: &f32| v.is_finite()).then_some(p)
}

fn forward(id: &str, at: Option<[f32; 2]>) -> std::io::Result<Reply> {
    let mut s = TcpStream::connect_timeout(&addr(), Duration::from_millis(150))?;
    s.set_read_timeout(Some(Duration::from_millis(500)))?;
    let pos = at.map(|[x, y]| format!(" {x},{y}")).unwrap_or_default();
    s.write_all(format!("{HELLO}{id}{pos}\n").as_bytes())?;
    let mut line = String::new();
    BufReader::new(&s).read_line(&mut line)?;
    match line.as_str() {
        ACK => Ok(Reply::Toggled),
        REPLACE => Ok(Reply::Replace),
        _ => Err(std::io::ErrorKind::InvalidData.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_positions() {
        assert_eq!(parse_at("120,640"), Some([120.0, 640.0]));
        assert_eq!(parse_at(" 1.5 , 2 "), Some([1.5, 2.0]));
        assert_eq!(parse_at("nope"), None);
        assert_eq!(parse_at("NaN,1"), None);
    }

    #[test]
    fn taskbar_lines_work_across_builds() {
        // A throwaway port so a real running start menu is never touched.
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .and_then(|l| l.local_addr())
            .map(|a| a.port())
            .unwrap();
        // SAFETY: tests in this module don't read the variable concurrently.
        unsafe { std::env::set_var("RUSTWIN_INSTANCE_PORT", port.to_string()) };
        let (tx, rx) = std::sync::mpsc::channel();
        assert!(matches!(acquire(tx, None, || {}), Instance::Primary));
        let send = |line: &str| {
            let mut s = TcpStream::connect(addr()).unwrap();
            s.write_all(format!("{line}\n").as_bytes()).unwrap();
            let mut reply = String::new();
            BufReader::new(&s).read_line(&mut reply).unwrap();
            reply
        };
        assert_eq!(send("rustwin-startmenu open-at 10,20"), ACK);
        assert_eq!(send("rustwin-startmenu taskbar"), ACK);
        let got: Vec<Request> = rx.iter().take(2).collect();
        assert_eq!(got, [Request::Toggle(Some([10.0, 20.0])), Request::Taskbar]);
    }
}
