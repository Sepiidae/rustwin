//! Rustwin taskbar.
//!
//! On Windows: a Windows 7–style taskbar along the bottom of the screen
//! (Start orb, pinned apps, a button per open window, clock, Show desktop)
//! that reserves its space like the system one, optionally replaces the
//! system taskbar and the Windows key, and draws the desktop behind all
//! windows.
//!
//! On macOS: a dock on the left or right edge of the screen with the Start
//! orb, pinned and running apps, and minimized windows.
//!
//! Dev aids: `RUSTWIN_DEMO=1` uses made-up windows and apps,
//! `RUSTWIN_TASKBAR=bar|dock` picks the layout, `RUSTWIN_SCREENSHOT=out.png`
//! saves the bar's own pixels and exits.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod apps;
mod autostart;
mod bar;
mod desk;
#[cfg(target_os = "macos")]
mod dock;
mod icons;
mod platform;
mod settings;

use eframe::egui::{self, ViewportBuilder, ViewportId};
use settings::Settings;
use shell_ui::TextureCache;
use shell_ui::devshot::DevShot;
use std::net::{Ipv4Addr, TcpListener};

/// Held for as long as we run, so a second copy knows to quit.
const INSTANCE_PORT: u16 = 47_812;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    /// Windows-style bar along the bottom.
    Bar,
    /// Dock on the side (macOS).
    Dock,
}

fn mode() -> Mode {
    match std::env::var("RUSTWIN_TASKBAR").as_deref() {
        Ok("bar") => Mode::Bar,
        _ if cfg!(target_os = "macos") => Mode::Dock,
        _ => Mode::Bar,
    }
}

fn main() -> eframe::Result {
    let shot = DevShot::from_env();
    let throwaway = shot.active() || platform::demo();
    let _instance = if throwaway {
        None
    } else {
        match TcpListener::bind((Ipv4Addr::LOCALHOST, INSTANCE_PORT)) {
            Ok(l) => Some(l),
            Err(_) => {
                eprintln!("taskbar: already running");
                return Ok(());
            }
        }
    };
    #[cfg(windows)]
    if !throwaway {
        // If we crash, don't leave the user without any taskbar.
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            platform::win::restore_system_taskbar(settings::load().system_taskbar_state);
            previous(info);
        }));
    }

    let mode = mode();
    let size = match mode {
        Mode::Bar => [1100.0, bar::HEIGHT],
        Mode::Dock => [64.0, 400.0],
    };
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_icon(app_icon())
            .with_title("Rustwin Taskbar")
            .with_inner_size(size)
            .with_resizable(false)
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false),
        event_loop_builder: Some(Box::new(|_builder| {
            // A background app on macOS: no Dock icon or menu bar of its own.
            #[cfg(target_os = "macos")]
            {
                use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
                _builder.with_activation_policy(ActivationPolicy::Accessory);
            }
        })),
        ..Default::default()
    };
    eframe::run_native(
        "rustwin-taskbar",
        options,
        Box::new(move |cc| Ok(Box::new(App::new(cc, mode, shot)))),
    )
}

struct App {
    mode: Mode,
    s: Settings,
    textures: TextureCache,
    bar: bar::Bar,
    #[cfg(target_os = "macos")]
    dock: Option<dock::Dock>,
    desk: Option<desk::Desk>,
    shot: DevShot,
    placed: Option<egui::Rect>,
    #[cfg(windows)]
    win: WinShell,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, mode: Mode, shot: DevShot) -> Self {
        let ctx = &cc.egui_ctx;
        shell_ui::look::use_system_font(ctx);
        ctx.set_visuals(egui::Visuals::dark());
        let s = settings::load();
        if !shot.active() && !platform::demo() {
            apps::announce_to_start_menu();
        }
        #[cfg(windows)]
        if mode == Mode::Bar && !shot.active() {
            let wake = ctx.clone();
            platform::win::hook_windows_key(move || wake.request_repaint());
        }
        Self {
            mode,
            textures: TextureCache::new(ctx, 2),
            bar: bar::Bar::new(),
            #[cfg(target_os = "macos")]
            dock: (mode == Mode::Dock).then(|| dock::Dock::new(ctx)),
            desk: None,
            shot,
            placed: None,
            #[cfg(windows)]
            win: WinShell::default(),
            s,
        }
    }

    /// Where the bar goes when the OS doesn't place it (macOS demo runs):
    /// along the bottom of the screen.
    fn place_bar(&mut self, ctx: &egui::Context) {
        let Some(screen) = ctx.input(|i| i.viewport().monitor_size) else {
            return;
        };
        let width = if platform::demo() { 1100.0 } else { screen.x };
        let r = egui::Rect::from_min_size(
            egui::pos2(0.0, screen.y - bar::HEIGHT),
            egui::vec2(width, bar::HEIGHT),
        );
        if self.placed != Some(r) {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(r.min));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(r.size()));
            self.placed = Some(r);
        }
    }

    /// The desktop: wallpaper and icons in a full-screen window kept behind
    /// everything else.
    fn show_desk(&mut self, ctx: &egui::Context) {
        if !self.s.show_desktop || self.shot.active() {
            self.desk = None;
            return;
        }
        let Some(screen) = ctx.input(|i| i.viewport().monitor_size) else {
            return;
        };
        let desk = self.desk.get_or_insert_with(|| desk::Desk::new(ctx));
        let (textures, s) = (&mut self.textures, &mut self.s);
        let builder = ViewportBuilder::default()
            .with_title("Desktop")
            .with_position(egui::Pos2::ZERO)
            .with_inner_size(screen)
            .with_decorations(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_active(false)
            .with_window_level(egui::WindowLevel::AlwaysOnBottom);
        ctx.show_viewport_immediate(
            ViewportId::from_hash_of("rustwin-desktop"),
            builder,
            |ui, _| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| desk.ui(ui, textures, s));
            },
        );
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn logic(&mut self, _ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(windows)]
        if self.mode == Mode::Bar && !self.shot.active() {
            self.win.logic(_ctx, &mut self.s);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.textures.begin_frame();
        match self.mode {
            Mode::Bar => {
                #[cfg(windows)]
                let placed_by_os = !self.shot.active() && self.win.place(&ctx, _frame);
                #[cfg(not(windows))]
                let placed_by_os = false;
                if !placed_by_os {
                    self.place_bar(&ctx);
                }
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| self.bar.ui(ui, &mut self.textures, &mut self.s));
                if cfg!(windows) {
                    self.show_desk(&ctx);
                }
            }
            Mode::Dock =>
            {
                #[cfg(target_os = "macos")]
                if let Some(dock) = &mut self.dock {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ui, |ui| dock.ui(ui, &mut self.textures, &mut self.s));
                }
            }
        }
        self.shot.tick(&ctx);
    }

    fn on_exit(&mut self) {
        #[cfg(windows)]
        self.win.shut_down(&mut self.s);
    }
}

/// Windows-only state: our screen reservation and the system taskbar.
#[cfg(windows)]
#[derive(Default)]
struct WinShell {
    hwnd: Option<isize>,
    /// The AppBar and the screen it was registered for (px, px, scale).
    appbar: Option<(platform::win::AppBar, (i32, i32, u32))>,
    system_hidden: bool,
    checked: Option<std::time::Instant>,
    recovered: bool,
    /// Whether the bar is currently kept above other windows.
    topmost: bool,
}

#[cfg(windows)]
impl WinShell {
    fn logic(&mut self, ctx: &egui::Context, s: &mut Settings) {
        use platform::win;
        use std::time::{Duration, Instant};
        // A crash last time may have left the system taskbar hidden.
        if !self.recovered {
            self.recovered = true;
            if !s.hide_system_taskbar && s.system_taskbar_state.is_some() {
                win::restore_system_taskbar(s.system_taskbar_state.take());
                settings::save(s);
            }
        }
        if s.hide_system_taskbar != self.system_hidden {
            if s.hide_system_taskbar {
                if s.system_taskbar_state.is_none() {
                    s.system_taskbar_state = win::system_taskbar_state();
                    settings::save(s);
                }
                win::hide_system_taskbar();
            } else {
                win::restore_system_taskbar(s.system_taskbar_state.take());
                settings::save(s);
            }
            self.system_hidden = s.hide_system_taskbar;
            // The free screen area changed: claim our strip again.
            self.appbar = None;
        }
        // Explorer sometimes shows its taskbar again (e.g. after restarting).
        if self.system_hidden
            && self
                .checked
                .is_none_or(|t| t.elapsed() > Duration::from_secs(2))
        {
            win::hide_system_taskbar();
            self.checked = Some(Instant::now());
            ctx.request_repaint_after(Duration::from_secs(2));
        }

        // Step behind full-screen programs; come back when they leave.
        if let Some(h) = self.hwnd {
            let want = !win::foreground_is_fullscreen();
            if want != self.topmost {
                win::set_topmost(h, want);
                self.topmost = want;
            }
            ctx.request_repaint_after(Duration::from_millis(500));
        }

        win::set_windows_key_enabled(s.windows_key_opens_menu);
        if win::windows_key_tapped() {
            let top = ctx.input(|i| i.viewport().outer_rect.map_or(0.0, |r| r.top()));
            apps::toggle_start_menu([0.0, top - apps::START_MENU[1]]);
        }
    }

    /// Reserve the bottom strip of the screen and move the bar into it.
    /// Returns false until the window handle is available.
    fn place(&mut self, ctx: &egui::Context, frame: &eframe::Frame) -> bool {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if self.hwnd.is_none() {
            self.hwnd = frame.window_handle().ok().and_then(|h| match h.as_raw() {
                RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
                _ => None,
            });
            self.topmost = true;
        }
        // winit rewrites the window's style when it changes its own flags,
        // so check ours every frame (a cheap read when nothing changed).
        if let Some(h) = self.hwnd {
            platform::win::make_no_activate(h);
        }
        let (Some(hwnd), Some(screen)) = (self.hwnd, ctx.input(|i| i.viewport().monitor_size))
        else {
            return false;
        };
        let ppp = ctx.pixels_per_point();
        let key = (
            (screen.x * ppp).round() as i32,
            (screen.y * ppp).round() as i32,
            (ppp * 100.0).round() as u32,
        );
        if self.appbar.as_ref().map(|(_, k)| *k) != Some(key) {
            self.appbar = None; // unregister before registering again
            let height = (bar::HEIGHT * ppp).round() as i32;
            let (appbar, rc) = platform::win::AppBar::register(hwnd, key.0, key.1, height);
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
                rc.left as f32 / ppp,
                rc.top as f32 / ppp,
            )));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                (rc.right - rc.left) as f32 / ppp,
                bar::HEIGHT,
            )));
            self.appbar = Some((appbar, key));
        }
        true
    }

    fn shut_down(&mut self, s: &mut Settings) {
        self.appbar = None;
        if self.system_hidden {
            platform::win::restore_system_taskbar(s.system_taskbar_state.take());
            settings::save(s);
            self.system_hidden = false;
        }
    }
}

/// The window icon (Alt+Tab on Windows, the Dock when not run from the .app).
fn app_icon() -> std::sync::Arc<egui::IconData> {
    let png = include_bytes!("../../../assets/icons/taskbar.png");
    std::sync::Arc::new(eframe::icon_data::from_png_bytes(png).unwrap_or_default())
}
