//! System-wide keyboard shortcut that toggles the start menu from any app.

use eframe::egui;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use std::sync::mpsc::{self, Receiver};

pub struct Hotkey {
    // Must stay alive for the shortcut to remain registered.
    _manager: GlobalHotKeyManager,
    rx: Receiver<()>,
    pub label: String,
}

impl Hotkey {
    /// Register `spec` (e.g. "Alt+Space"). Returns an error message suitable
    /// for showing to the user if the spec is invalid or already taken.
    pub fn register(spec: &str, ctx: &egui::Context) -> Result<Self, String> {
        let hotkey: HotKey = spec
            .parse()
            .map_err(|e| format!("Invalid shortcut \"{spec}\": {e}"))?;
        let manager =
            GlobalHotKeyManager::new().map_err(|e| format!("Shortcuts unavailable: {e}"))?;
        manager
            .register(hotkey)
            .map_err(|e| format!("Couldn't register \"{spec}\" (another app may use it): {e}"))?;

        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let id = hotkey.id();
        GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
            if e.id == id && e.state == HotKeyState::Pressed {
                let _ = tx.send(());
                ctx.request_repaint();
            }
        }));
        Ok(Self {
            _manager: manager,
            rx,
            label: display(spec),
        })
    }

    /// True once per press since the last call.
    pub fn pressed(&self) -> bool {
        self.rx.try_iter().count() > 0
    }
}

/// "alt+space" → "Option+Space" on macOS, "Alt+Space" elsewhere.
pub fn display(spec: &str) -> String {
    spec.split('+')
        .map(|t| {
            let t = t.trim();
            match t.to_ascii_lowercase().as_str() {
                "alt" | "option" if cfg!(target_os = "macos") => "Option".to_string(),
                "alt" | "option" => "Alt".to_string(),
                "ctrl" | "control" => "Ctrl".to_string(),
                "cmd" | "command" | "super" | "meta" if cfg!(target_os = "macos") => {
                    "Cmd".to_string()
                }
                "cmd" | "command" | "super" | "meta" => "Win".to_string(),
                _ => {
                    let mut c = t.chars();
                    c.next()
                        .map(|f| f.to_uppercase().chain(c).collect())
                        .unwrap_or_default()
                }
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

#[cfg(test)]
mod tests {
    #[test]
    fn display_names() {
        let alt = if cfg!(target_os = "macos") {
            "Option"
        } else {
            "Alt"
        };
        assert_eq!(super::display("alt+space"), format!("{alt}+Space"));
        assert_eq!(super::display("Ctrl+Shift+s"), "Ctrl+Shift+S");
    }
}
