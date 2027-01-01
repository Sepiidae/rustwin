//! Starting the taskbar when you log in.
//!
//! Windows: a value under HKCU\Software\Microsoft\Windows\CurrentVersion\Run.
//! macOS: a LaunchAgent in ~/Library/LaunchAgents.

use std::io;

#[cfg(windows)]
mod imp {
    use std::io;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE: &str = "RustwinTaskbar";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn reg(args: &[&str]) -> io::Result<bool> {
        Command::new("reg")
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|o| o.status.success())
    }

    pub fn enabled() -> bool {
        reg(&["query", KEY, "/v", VALUE]).unwrap_or(false)
    }

    pub fn set(on: bool) -> io::Result<()> {
        let ok = if on {
            let exe = std::env::current_exe()?;
            let cmd = format!("\"{}\"", exe.display());
            reg(&["add", KEY, "/v", VALUE, "/t", "REG_SZ", "/d", &cmd, "/f"])?
        } else {
            reg(&["delete", KEY, "/v", VALUE, "/f"])?
        };
        if ok {
            Ok(())
        } else {
            Err(io::Error::other("reg.exe failed"))
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::io;
    use std::path::PathBuf;

    const LABEL: &str = "io.github.sepiidae.rustwin.taskbar";

    fn plist() -> Option<PathBuf> {
        dirs::home_dir().map(|h| {
            h.join("Library/LaunchAgents")
                .join(format!("{LABEL}.plist"))
        })
    }

    pub fn enabled() -> bool {
        plist().is_some_and(|p| p.exists())
    }

    fn escape(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }

    pub fn set(on: bool) -> io::Result<()> {
        let path = plist().ok_or_else(|| io::Error::other("no home folder"))?;
        if !on {
            return match std::fs::remove_file(&path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        let exe = std::env::current_exe()?;
        let body = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{LABEL}</string>
  <key>ProgramArguments</key><array><string>{}</string></array>
  <key>RunAtLoad</key><true/>
  <key>ProcessType</key><string>Interactive</string>
</dict>
</plist>
"#,
            escape(&exe.display().to_string())
        );
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, body)
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod imp {
    pub fn enabled() -> bool {
        false
    }
    pub fn set(_: bool) -> std::io::Result<()> {
        Err(std::io::Error::other("not supported on this system"))
    }
}

/// Whether the taskbar starts when you log in.
pub fn enabled() -> bool {
    !crate::platform::demo() && imp::enabled()
}

pub fn set(on: bool) -> io::Result<()> {
    if crate::platform::demo() {
        return Ok(());
    }
    imp::set(on)
}
