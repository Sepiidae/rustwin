use std::io;
use std::path::Path;
use std::process::Command;

/// The online user manual for release `version` (release tags are `vX.Y.Z`),
/// so the page matches the installed build.
pub fn manual_url(version: &str) -> String {
    format!("https://github.com/Sepiidae/rustwin/blob/v{version}/docs/manual.md")
}

/// Open the user manual for `version` in the default browser.
pub fn open_manual(version: &str) -> io::Result<()> {
    open(Path::new(&manual_url(version)))
}

/// Open an app, document or folder with the OS default handler, without blocking.
pub fn open(path: &Path) -> io::Result<()> {
    command_for(path).spawn().map(|_| ())
}

#[cfg(target_os = "macos")]
fn command_for(path: &Path) -> Command {
    let mut c = Command::new("open");
    c.arg(path);
    c
}

#[cfg(windows)]
fn command_for(path: &Path) -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // `start` resolves .lnk shortcuts, folders and documents like a double-click.
    let mut c = Command::new("cmd");
    c.args(["/C", "start", ""])
        .arg(path)
        .creation_flags(CREATE_NO_WINDOW);
    c
}

#[cfg(not(any(windows, target_os = "macos")))]
fn command_for(path: &Path) -> Command {
    let mut c = Command::new("xdg-open");
    c.arg(path);
    c
}

/// Show `path` in the file manager with the item selected
/// (Finder on macOS, Explorer on Windows). Falls back to opening the parent folder.
pub fn reveal(path: &Path) -> io::Result<()> {
    reveal_command(path).spawn().map(|_| ())
}

#[cfg(target_os = "macos")]
fn reveal_command(path: &Path) -> Command {
    let mut c = Command::new("open");
    c.arg("-R").arg(path);
    c
}

#[cfg(windows)]
fn reveal_command(path: &Path) -> Command {
    use std::os::windows::process::CommandExt;
    // Explorer parses its own command line and needs exactly `/select,"C:\a b\c.lnk"`;
    // the standard quoting would wrap the whole argument and break paths with spaces.
    let mut c = Command::new("explorer");
    c.raw_arg(format!("/select,\"{}\"", path.display()));
    c
}

#[cfg(not(any(windows, target_os = "macos")))]
fn reveal_command(path: &Path) -> Command {
    command_for(path.parent().unwrap_or(path))
}

/// Shut down the computer (asks the OS; the OS may prompt the user).
pub fn shutdown() -> io::Result<()> {
    #[cfg(target_os = "macos")]
    let mut c = {
        let mut c = Command::new("osascript");
        c.args(["-e", "tell application \"System Events\" to shut down"]);
        c
    };
    #[cfg(windows)]
    let mut c = {
        let mut c = Command::new("shutdown");
        c.args(["/s", "/t", "0"]);
        c
    };
    #[cfg(not(any(windows, target_os = "macos")))]
    let mut c = {
        let mut c = Command::new("systemctl");
        c.arg("poweroff");
        c
    };
    c.spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_url_points_at_the_release_tag() {
        assert_eq!(
            manual_url("0.5.0"),
            "https://github.com/Sepiidae/rustwin/blob/v0.5.0/docs/manual.md"
        );
    }

    #[test]
    fn reveal_selects_the_item() {
        let p = Path::new("/Applications/Some App.app");
        let c = reveal_command(p);
        let args: Vec<_> = c
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        if cfg!(target_os = "macos") {
            assert_eq!(c.get_program(), "open");
            assert_eq!(args, ["-R", "/Applications/Some App.app"]);
        } else if cfg!(windows) {
            assert_eq!(c.get_program(), "explorer");
            assert_eq!(args, [r#"/select,"/Applications/Some App.app""#]);
        }
    }
}
