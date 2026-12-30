//! Platform look: the system UI font and the user's accent colour.
//!
//! On macOS text uses San Francisco (the system font) and highlights follow
//! the accent colour from System Settings → Appearance. Elsewhere these are
//! no-ops and the Windows 7 palette stays as designed.

use egui::Color32;
use std::sync::OnceLock;

/// Makes the system UI font the first choice for proportional text, keeping
/// egui's built-in fonts as fallbacks for symbols and emoji.
pub fn use_system_font(ctx: &egui::Context) {
    if let Some(bytes) = imp::system_font() {
        ctx.add_font(egui::epaint::text::FontInsert {
            name: "system-ui".into(),
            data: egui::FontData::from_owned(bytes),
            families: vec![egui::epaint::text::InsertFontFamily {
                family: egui::FontFamily::Proportional,
                priority: egui::epaint::text::FontPriority::Highest,
            }],
        });
    }
}

/// The user's accent colour (macOS), read once per run.
pub fn accent() -> Option<Color32> {
    static ACCENT: OnceLock<Option<Color32>> = OnceLock::new();
    *ACCENT.get_or_init(|| {
        let a = imp::accent();
        // Documentation screenshots use macOS's default blue.
        if demo() {
            a.map(|_| Color32::from_rgb(0, 122, 255))
        } else {
            a
        }
    })
}

/// `RUSTWIN_DEMO=1`: neutral look and no personal details, for the
/// screenshots in the README and manual (scripts/screenshots.sh).
pub fn demo() -> bool {
    std::env::var_os("RUSTWIN_DEMO").is_some_and(|v| v == "1")
}

/// `color` mixed with white: `amount` 0 is white, 1 is `color`.
pub fn tint(color: Color32, amount: f32) -> Color32 {
    let mix = |c: u8| (255.0 + (c as f32 - 255.0) * amount).round() as u8;
    Color32::from_rgb(mix(color.r()), mix(color.g()), mix(color.b()))
}

#[cfg(target_os = "macos")]
mod imp {
    use egui::Color32;
    use objc2_app_kit::{NSColor, NSColorSpace};

    pub fn system_font() -> Option<Vec<u8>> {
        std::fs::read("/System/Library/Fonts/SFNS.ttf").ok()
    }

    pub fn accent() -> Option<Color32> {
        let c =
            NSColor::controlAccentColor().colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
        let to = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        Some(Color32::from_rgb(
            to(c.redComponent()),
            to(c.greenComponent()),
            to(c.blueComponent()),
        ))
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    pub fn system_font() -> Option<Vec<u8>> {
        None
    }
    pub fn accent() -> Option<egui::Color32> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tint_runs_from_white_to_the_colour() {
        let c = Color32::from_rgb(0, 100, 200);
        assert_eq!(tint(c, 0.0), Color32::WHITE);
        assert_eq!(tint(c, 1.0), c);
        assert_eq!(tint(c, 0.5), Color32::from_rgb(128, 178, 228));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn mac_has_a_system_font_and_accent() {
        assert!(imp::system_font().is_some_and(|b| b.len() > 1000));
        assert!(accent().is_some());
    }
}
