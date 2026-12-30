use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// A launchable application.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct App {
    /// Display name ("Safari", "Notepad").
    pub name: String,
    /// What gets launched: a `.app` bundle on macOS, a `.lnk`/`.exe` on Windows.
    pub path: PathBuf,
    /// Folders between the scanned root and the app, e.g. `["Utilities"]`
    /// for /Applications/Utilities/Terminal.app. Empty at the top level.
    #[serde(default)]
    pub folder: Vec<String>,
}

/// A folder of the All Programs tree: its apps and subfolders, A to Z.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Folder {
    pub name: String,
    pub folders: Vec<Folder>,
    pub apps: Vec<App>,
}

impl Folder {
    /// Builds the tree from `apps`' folder paths. Folders with the same name
    /// (ignoring case) merge, so /Applications/Utilities and
    /// /System/Applications/Utilities become one "Utilities".
    pub fn tree(apps: &[App]) -> Folder {
        let mut root = Folder::default();
        for app in apps {
            let mut f = &mut root;
            for name in &app.folder {
                let i = match f
                    .folders
                    .iter()
                    .position(|c| c.name.eq_ignore_ascii_case(name))
                {
                    Some(i) => i,
                    None => {
                        f.folders.push(Folder {
                            name: name.clone(),
                            ..Default::default()
                        });
                        f.folders.len() - 1
                    }
                };
                f = &mut f.folders[i];
            }
            f.apps.push(app.clone());
        }
        root.sort();
        root
    }

    fn sort(&mut self) {
        self.apps.sort_by_key(|a| a.name.to_lowercase());
        self.folders.sort_by_key(|f| f.name.to_lowercase());
        for f in &mut self.folders {
            f.sort();
        }
    }

    /// The subfolder at `path` (names from this folder down), if any.
    pub fn find(&self, path: &[String]) -> Option<&Folder> {
        match path.split_first() {
            None => Some(self),
            Some((first, rest)) => self
                .folders
                .iter()
                .find(|f| f.name.eq_ignore_ascii_case(first))?
                .find(rest),
        }
    }

    /// Number of apps in this folder and all its subfolders.
    pub fn len(&self) -> usize {
        self.apps.len() + self.folders.iter().map(Folder::len).sum::<usize>()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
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
        scan(&root, &mut Vec::new(), &mut apps);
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

/// Scans `dir`, whose folders below the root are `folder`.
fn scan(dir: &Path, folder: &mut Vec<String>, out: &mut Vec<App>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else { continue };
        if let Some(mut app) = as_app(&path) {
            app.folder = folder.clone();
            out.push(app);
        } else if ft.is_dir() && folder.len() < MAX_DEPTH && !is_hidden(&path) {
            folder.push(entry.file_name().to_string_lossy().into_owned());
            scan(&path, folder, out);
            folder.pop();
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
        folder: Vec::new(),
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
        scan(&tmp, &mut Vec::new(), &mut out);
        out.sort_by(|a, b| a.name.cmp(&b.name));
        let found: Vec<_> = out
            .iter()
            .map(|a| (a.name.as_str(), a.folder.clone()))
            .collect();
        assert_eq!(
            found,
            [("Inner", vec!["Utilities".to_string()]), ("Top", vec![])]
        );
        std::fs::remove_dir_all(&tmp).ok();
    }

    fn app(name: &str, folder: &[&str]) -> App {
        App {
            name: name.into(),
            path: PathBuf::from(format!("/x/{name}")),
            folder: folder.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn tree_merges_folders_and_sorts() {
        let apps = [
            app("Zed", &[]),
            app("Terminal", &["Utilities"]),
            app("Safari", &[]),
            app("Disk Utility", &["utilities"]),
            app("Word", &["Microsoft Office", "Apps"]),
            app("Excel", &["Microsoft Office", "Apps"]),
        ];
        let t = Folder::tree(&apps);
        let names = |v: &[App]| v.iter().map(|a| a.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&t.apps), ["Safari", "Zed"]);
        assert_eq!(
            t.folders
                .iter()
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>(),
            ["Microsoft Office", "Utilities"]
        );
        let utils = t.find(&["Utilities".into()]).unwrap();
        assert_eq!(names(&utils.apps), ["Disk Utility", "Terminal"]);
        let office = t.find(&["Microsoft Office".into(), "apps".into()]).unwrap();
        assert_eq!(names(&office.apps), ["Excel", "Word"]);
        assert_eq!(t.len(), 6);
        assert!(t.find(&["Nope".into()]).is_none());
    }
}
