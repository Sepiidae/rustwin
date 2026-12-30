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

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

const PORT: u16 = 47_811;
const HELLO: &str = "rustwin-startmenu toggle ";
const ACK: &str = "rustwin-startmenu ok\n";
const REPLACE: &str = "rustwin-startmenu replace\n";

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
pub fn acquire(tx: Sender<()>, on_toggle: impl Fn() + Send + 'static) -> Instance {
    let id = build_id();
    match forward(&id) {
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
            let Some(their_id) = line.strip_prefix(HELLO).map(str::trim_end) else {
                continue;
            };
            if their_id == id {
                let _ = stream.write_all(ACK.as_bytes());
                if tx.send(()).is_err() {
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

fn forward(id: &str) -> std::io::Result<Reply> {
    let mut s = TcpStream::connect_timeout(&addr(), Duration::from_millis(150))?;
    s.set_read_timeout(Some(Duration::from_millis(500)))?;
    s.write_all(format!("{HELLO}{id}\n").as_bytes())?;
    let mut line = String::new();
    BufReader::new(&s).read_line(&mut line)?;
    match line.as_str() {
        ACK => Ok(Reply::Toggled),
        REPLACE => Ok(Reply::Replace),
        _ => Err(std::io::ErrorKind::InvalidData.into()),
    }
}
