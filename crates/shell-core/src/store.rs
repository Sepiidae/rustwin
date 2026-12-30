//! Persisted state: the cached app index (so the menu paints instantly on
//! launch, before a rescan finishes), pinned apps, and launch history.

use crate::App;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const MAX_RECENT: usize = 10;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// Last discovered app list, shown immediately on next start.
    pub app_cache: Vec<App>,
    /// User-pinned apps, in display order.
    pub pinned: Vec<PathBuf>,
    /// Most recently launched first.
    pub recent: Vec<PathBuf>,
    /// Global shortcut that opens the start menu, e.g. "Alt+Space", "Ctrl+Shift+S".
    /// Empty disables it.
    pub hotkey: String,
    /// Screen position (points) of the Start button, once the user has dragged it.
    pub button_pos: Option<[f32; 2]>,
    /// Whether the floating Start button is shown. When hidden, the menu still
    /// opens from the shortcut or by running `startmenu` again.
    pub show_button: bool,
    /// The user dismissed the "how to open this menu" tip.
    pub tip_dismissed: bool,
}

pub const DEFAULT_HOTKEY: &str = "Alt+Space";

impl Default for State {
    fn default() -> Self {
        Self {
            app_cache: Vec::new(),
            pinned: Vec::new(),
            recent: Vec::new(),
            hotkey: DEFAULT_HOTKEY.into(),
            button_pos: None,
            show_button: true,
            tip_dismissed: false,
        }
    }
}

impl State {
    pub fn record_launch(&mut self, path: &Path) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_path_buf());
        self.recent.truncate(MAX_RECENT);
    }

    pub fn toggle_pin(&mut self, path: &Path) {
        if let Some(i) = self.pinned.iter().position(|p| p == path) {
            self.pinned.remove(i);
        } else {
            self.pinned.push(path.to_path_buf());
        }
    }

    pub fn is_pinned(&self, path: &Path) -> bool {
        self.pinned.iter().any(|p| p == path)
    }
}

/// Reads and writes `State` as JSON in the user's config directory.
pub struct Store {
    path: PathBuf,
}

impl Store {
    pub fn new(app_name: &str) -> Self {
        let dir = dirs::config_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("rustwin");
        Self {
            path: dir.join(format!("{app_name}.json")),
        }
    }

    pub fn at(path: PathBuf) -> Self {
        Self { path }
    }

    /// Missing or corrupt files yield the default state rather than an error.
    pub fn load(&self) -> State {
        std::fs::read(&self.path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Writes atomically (temp file + rename) so a crash never leaves a torn file.
    pub fn save(&self, state: &State) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec(state)?)?;
        std::fs::rename(tmp, &self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_is_mru_and_bounded() {
        let mut s = State::default();
        for i in 0..15 {
            s.record_launch(Path::new(&format!("/a{i}")));
        }
        s.record_launch(Path::new("/a5"));
        assert_eq!(s.recent.len(), MAX_RECENT);
        assert_eq!(s.recent[0], Path::new("/a5"));
        assert_eq!(
            s.recent.iter().filter(|p| *p == Path::new("/a5")).count(),
            1
        );
    }

    #[test]
    fn roundtrip_and_corrupt_file() {
        let path = std::env::temp_dir().join(format!("rustwin-store-{}.json", std::process::id()));
        let store = Store::at(path.clone());
        let mut s = State::default();
        s.toggle_pin(Path::new("/x"));
        store.save(&s).unwrap();
        assert!(store.load().is_pinned(Path::new("/x")));

        // Files written before a field existed load with that field's default.
        std::fs::write(&path, br#"{"pinned":["/y"]}"#).unwrap();
        let old = store.load();
        assert!(old.is_pinned(Path::new("/y")));
        assert_eq!(old.hotkey, DEFAULT_HOTKEY);
        assert!(old.show_button);

        std::fs::write(&path, b"{not json").unwrap();
        assert!(store.load().pinned.is_empty());
        std::fs::remove_file(path).ok();
    }
}
