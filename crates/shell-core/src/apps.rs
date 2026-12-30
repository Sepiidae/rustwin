use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// A launchable application.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct App {
    /// Display name ("Safari", "Notepad").
    pub name: String,
    /// What gets launched: a `.app` bundle on macOS, a `.lnk`/`.exe` on Windows.
    pub path: PathBuf,
}

/// Scan the platform's application locations. Results are sorted by name and
/// de-duplicated by name (first location wins: user before system).
pub fn discover_apps() -> Vec<App> {
    let mut apps = Vec::new();
    // RUSTWIN_APP_DIRS (a PATH-style list) replaces the scan locations; used
    // for tests and documentation screenshots.
    let roots = match std::env::var_os("RUSTWIN_APP_DIRS") {
        Some(list) => std::env::split_paths(&list).collect(),
        None => app_roots(),
    };
    for root in roots {
        scan(&root, 0, &mut apps);
    }
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
    apps
}

#[cfg(target_os = "macos")]
fn app_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(home) = dirs::home_dir() {
        roots.push(home.join("Applications"));
    }
    roots.push("/Applications".into());
    roots.push("/System/Applications".into());
    roots.push("/System/Library/CoreServices/Applications".into());
    roots
}

#[cfg(windows)]
fn app_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(appdata) = std::env::var_os("APPDATA") {
        roots.push(PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Some(pd) = std::env::var_os("ProgramData") {
        roots.push(PathBuf::from(pd).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    roots
}

#[cfg(not(any(windows, target_os = "macos")))]
fn app_roots() -> Vec<PathBuf> {
    vec!["/usr/share/applications".into()]
}

const MAX_DEPTH: usize = 4;

fn scan(dir: &Path, depth: usize, out: &mut Vec<App>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else { continue };
        if let Some(app) = as_app(&path) {
            out.push(app);
        } else if ft.is_dir() && depth < MAX_DEPTH && !is_hidden(&path) {
            scan(&path, depth + 1, out);
        }
    }
}

fn is_hidden(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with('.'))
}

/// Returns an `App` if `path` is a launchable item on this platform.
fn as_app(path: &Path) -> Option<App> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let launchable = if cfg!(target_os = "macos") {
        ext == "app"
    } else if cfg!(windows) {
        matches!(ext.as_str(), "lnk" | "exe" | "url")
    } else {
        ext == "desktop"
    };
    if !launchable {
        return None;
    }
    let name = path.file_stem()?.to_str()?.to_string();
    // Skip uninstallers and help shortcuts that clutter Windows Start Menu folders.
    let lower = name.to_lowercase();
    if lower.starts_with("uninstall") || lower.ends_with(" uninstall") {
        return None;
    }
    Some(App {
        name,
        path: path.to_path_buf(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_apps_in_nested_folders() {
        let tmp = std::env::temp_dir().join(format!("rustwin-apps-{}", std::process::id()));
        let ext = if cfg!(target_os = "macos") {
            "app"
        } else if cfg!(windows) {
            "lnk"
        } else {
            "desktop"
        };
        std::fs::create_dir_all(tmp.join("Utilities")).unwrap();
        std::fs::create_dir_all(tmp.join(format!("Top.{ext}"))).unwrap();
        std::fs::write(tmp.join(format!("Utilities/Inner.{ext}")), b"").unwrap();
        std::fs::write(tmp.join(format!("Uninstall Foo.{ext}")), b"").unwrap();
        std::fs::write(tmp.join("readme.txt"), b"").unwrap();

        let mut out = Vec::new();
        scan(&tmp, 0, &mut out);
        let mut names: Vec<_> = out.iter().map(|a| a.name.as_str()).collect();
        names.sort();
        assert_eq!(names, ["Inner", "Top"]);
        std::fs::remove_dir_all(&tmp).ok();
    }
}
