//! Dev aid: `RUSTWIN_SCREENSHOT=out.png` renders a few frames, saves the
//! window's own pixels (never the rest of the screen) and exits.

use std::path::PathBuf;

pub struct DevShot {
    path: Option<PathBuf>,
    frames: u32,
}

impl DevShot {
    pub fn from_env() -> Self {
        Self::from_var("RUSTWIN_SCREENSHOT")
    }

    /// Like `from_env`, but reading another variable (to capture a secondary window).
    pub fn from_var(name: &str) -> Self {
        Self {
            path: std::env::var_os(name).map(PathBuf::from),
            frames: 0,
        }
    }

    pub fn active(&self) -> bool {
        self.path.is_some()
    }

    /// Call once per frame from the viewport to capture.
    pub fn tick(&mut self, ctx: &egui::Context) {
        let Some(path) = &self.path else { return };
        self.frames += 1;
        // Give background loads (listings, icons, thumbnails) time to land;
        // RUSTWIN_SCREENSHOT_FRAMES waits longer (frames are ~30 ms apart).
        let wait = std::env::var("RUSTWIN_SCREENSHOT_FRAMES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(40);
        if self.frames == wait {
            let path = path.clone();
            ctx.request_screenshot(move |img| {
                let [w, h] = img.resolution();
                let bytes: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_array()).collect();
                let code = match image::save_buffer(
                    &path,
                    &bytes,
                    w as u32,
                    h as u32,
                    image::ColorType::Rgba8,
                ) {
                    Ok(()) => 0,
                    Err(e) => {
                        eprintln!("screenshot failed: {e}");
                        1
                    }
                };
                std::process::exit(code);
            });
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(30));
    }
}
