//! Drawing app and file icons from the texture cache.

use eframe::egui::{self, Color32, Rect, pos2};
use shell_ui::{Source, TextureCache};
use std::path::Path;

/// Draws `path`'s icon fitted into `rect`; a lettered tile while it loads.
/// PNG files (Rustwin's own icons, in demo mode) are drawn as images.
pub fn draw_icon(ui: &egui::Ui, rect: Rect, path: &Path, textures: &mut TextureCache) {
    // Follow links (e.g. /Applications/Safari.app), or the OS adds an alias badge.
    let resolved = crate::platform::demo::icon_for(path).or_else(|| {
        path.symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink())
            .then(|| std::fs::canonicalize(path).ok())
            .flatten()
    });
    let path = resolved.as_deref().unwrap_or(path);
    let px = ((rect.width() * ui.ctx().pixels_per_point()) as u32)
        .next_power_of_two()
        .clamp(16, 256);
    let image = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("png"));
    let source = if image {
        Source::Thumbnail
    } else {
        Source::Icon
    };
    match textures.get(path, px, source) {
        Some(t) => {
            let size = t.resolution_vec2();
            let scale = (rect.width() / size.x).min(rect.height() / size.y);
            ui.painter().image(
                t.id(),
                Rect::from_center_size(rect.center(), size * scale),
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        None => shell_ui::icons::letter_tile(ui.painter(), rect.shrink(2.0), &display_name(path)),
    }
}

/// "Safari" for /Applications/Safari.app, "notepad" for notepad.exe.
pub fn display_name(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}
