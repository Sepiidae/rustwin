//! rustwin start menu: a resident Start button plus a global shortcut that
//! open a Windows 7–style menu. Renders natively with egui (GPU, no WebView).
//!
//! Ways to open the menu:
//! - click the Start button (bottom-left; drag it anywhere, position is saved)
//! - press the global shortcut (default Alt+Space / Option+Space)
//! - run `startmenu` again (toggles the running instance)
//! - the taskbar's Start button (see `instance`)
//!
//! `startmenu --at X,Y` opens the menu with its top-left corner at screen
//! point X,Y. While the taskbar runs, the floating Start button hides itself.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod button;
mod hotkey;
mod instance;
mod menu;
mod theme;

use eframe::egui::{self, ViewportBuilder, ViewportId};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

/// Gap between the menu and the Start button.
const GAP: f32 = 6.0;
/// The taskbar says it's running every few seconds; after this long without
/// word from it, the floating Start button comes back.
const TASKBAR_TIMEOUT: Duration = Duration::from_secs(15);

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let at = args
        .iter()
        .position(|a| a == "--at")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| instance::parse_at(s));
    let (tx, rx) = mpsc::channel();
    // The repaint hook is installed once egui exists; until then requests just queue.
    let waker: std::sync::Arc<std::sync::OnceLock<egui::Context>> = Default::default();
    let w = waker.clone();
    // Screenshot runs are throwaway renders; never hand off to (or take over
    // from) a real running instance.
    let screenshot_run = std::env::var_os("RUSTWIN_SCREENSHOT").is_some()
        || std::env::var_os("RUSTWIN_SCREENSHOT_BUTTON").is_some();
    if screenshot_run {
        drop(tx);
    } else if let instance::Instance::Forwarded = instance::acquire(tx, at, move || {
        if let Some(ctx) = w.get() {
            ctx.request_repaint();
        }
    }) {
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_icon(app_icon())
            .with_title("Start")
            .with_inner_size([button::SIZE, button::SIZE])
            .with_resizable(false)
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false),
        event_loop_builder: Some(Box::new(|_builder| {
            // A regular app on macOS: its Dock icon shows it's running, and
            // clicking the icon opens the menu (see `dock_clicks`).
            #[cfg(target_os = "macos")]
            {
                use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
                _builder.with_activation_policy(ActivationPolicy::Regular);
            }
        })),
        ..Default::default()
    };
    eframe::run_native(
        "rustwin-startmenu",
        options,
        Box::new(move |cc| {
            let _ = waker.set(cc.egui_ctx.clone());
            let mut shell = Shell::new(cc, rx);
            if let Some([x, y]) = at {
                shell.anchor = Some(egui::pos2(x, y));
                shell.set_open(&cc.egui_ctx, true);
            }
            Ok(Box::new(shell))
        }),
    )
}

struct Shell {
    menu: menu::Menu,
    open: bool,
    hotkey: Option<hotkey::Hotkey>,
    toggles: Receiver<instance::Request>,
    /// Where the caller asked this opening of the menu to go (top-left).
    anchor: Option<egui::Pos2>,
    /// When the taskbar last said it's running.
    taskbar_seen: Option<Instant>,
    /// Clicks on the Dock icon (macOS), handled like Start-button clicks.
    dock_clicks: Receiver<()>,
    placed: bool,
    /// The show/hide state last applied to the button window.
    button_applied: Option<bool>,
    /// When the menu last closed because it lost focus. A Start-button click
    /// right after that is the click that stole focus; don't reopen on it.
    blur_closed_at: Option<Instant>,
    /// Dev aid: `RUSTWIN_SCREENSHOT=menu.png` / `RUSTWIN_SCREENSHOT_BUTTON=button.png`
    /// render a few frames, save that window's own pixels and exit.
    screenshot: Option<(PathBuf, bool)>,
    frames: u32,
}

impl Shell {
    fn new(cc: &eframe::CreationContext<'_>, toggles: Receiver<instance::Request>) -> Self {
        theme::apply(&cc.egui_ctx);
        let mut menu = menu::Menu::new();
        let screenshot_run = std::env::var_os("RUSTWIN_SCREENSHOT").is_some()
            || std::env::var_os("RUSTWIN_SCREENSHOT_BUTTON").is_some();
        let hotkey = match menu.state.hotkey.trim() {
            "" => None,
            // Screenshot runs don't take the shortcut from a running copy.
            _ if screenshot_run => None,
            spec => match hotkey::Hotkey::register(spec, &cc.egui_ctx) {
                Ok(h) => Some(h),
                Err(e) => {
                    eprintln!("{e}");
                    None
                }
            },
        };

        menu.hotkey_label = hotkey.as_ref().map(|h| h.label.clone());
        if screenshot_run && !menu.state.hotkey.trim().is_empty() {
            menu.hotkey_label = Some(hotkey::display(&menu.state.hotkey));
        }

        let (dock_tx, dock_clicks) = mpsc::channel();
        let ctx = cc.egui_ctx.clone();
        shell_ui::dock::on_reopen(Box::new(move || {
            let _ = dock_tx.send(());
            ctx.request_repaint();
        }));

        let screenshot = std::env::var_os("RUSTWIN_SCREENSHOT")
            .map(|p| (PathBuf::from(p), true))
            .or_else(|| {
                std::env::var_os("RUSTWIN_SCREENSHOT_BUTTON").map(|p| (PathBuf::from(p), false))
            });
        let mut shell = Self {
            menu,
            open: false,
            hotkey,
            toggles,
            anchor: None,
            taskbar_seen: None,
            dock_clicks,
            placed: false,
            button_applied: None,
            blur_closed_at: None,
            screenshot,
            frames: 0,
        };
        // Opening the app opens the menu on macOS, so starting it from the
        // Dock, Launchpad or Spotlight visibly does something. (On Windows it
        // starts with the session, where a menu popping up would be in the way.)
        if shell.screenshot.is_none() && cfg!(target_os = "macos") {
            shell.set_open(&cc.egui_ctx, true);
        }
        if let Some((_, true)) = shell.screenshot {
            shell.menu.sticky = true;
            shell.set_open(&cc.egui_ctx, true);
            if let Ok(q) = std::env::var("RUSTWIN_QUERY") {
                shell.menu.set_query(q);
            }
            // RUSTWIN_CONFIRM_SHUTDOWN=1 shows the shutdown question.
            if std::env::var_os("RUSTWIN_CONFIRM_SHUTDOWN").is_some() {
                shell.menu.confirm_shutdown = true;
            }
            // RUSTWIN_ALL_PROGRAMS=<folder> shows All Programs with it open.
            if let Ok(f) = std::env::var("RUSTWIN_ALL_PROGRAMS") {
                shell.menu.show_all_programs(&f);
            }
        }
        shell
    }

    fn set_open(&mut self, ctx: &egui::Context, open: bool) {
        if open && !self.open {
            self.menu.on_open(ctx);
        }
        self.open = open;
    }

    fn toggle(&mut self, ctx: &egui::Context) {
        self.set_open(ctx, !self.open);
    }

    /// Toggle, opening at `at` (top-left, screen points) or the default spot.
    fn toggle_at(&mut self, ctx: &egui::Context, at: Option<[f32; 2]>) {
        if !self.open {
            self.anchor = at.map(|[x, y]| egui::pos2(x, y));
        }
        self.toggle(ctx);
    }

    /// The menu just closed because it lost focus: a click on the Start
    /// button or Dock icon right now is the click that took the focus, and
    /// must not reopen it.
    fn just_blurred(&self) -> bool {
        self.blur_closed_at
            .is_some_and(|t| t.elapsed() < Duration::from_millis(350))
    }

    /// First frame: put the button at its saved spot, or bottom-left.
    fn place_button(&mut self, ctx: &egui::Context) {
        if self.placed {
            return;
        }
        let pos = match self.menu.state.button_pos {
            Some([x, y]) => Some(egui::pos2(x, y)),
            None => ctx.input(|i| i.viewport().monitor_size).map(|m| {
                // macOS: sit above the Dock. Windows: above the taskbar (which hides
                // this button while it runs; it has its own Start button).
                let bottom = if cfg!(target_os = "macos") {
                    96.0
                } else {
                    56.0
                };
                egui::pos2(8.0, m.y - button::SIZE - bottom)
            }),
        };
        if let Some(pos) = pos {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
            self.placed = true;
        }
    }

    /// Hidden = a 1×1 transparent window that ignores the mouse, so nothing is
    /// in the way. The process (and the shortcut) keep running.
    fn apply_button_visibility(&mut self, ctx: &egui::Context) {
        let show = self.button_shown();
        if self.button_applied == Some(show) {
            return;
        }
        let size = if show { button::SIZE } else { 1.0 };
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(size, size)));
        ctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(!show));
        self.button_applied = Some(show);
    }

    /// The floating button shows unless it's switched off or a taskbar
    /// (with its own Start button) is running.
    fn button_shown(&self) -> bool {
        self.menu.state.show_button
            && self
                .taskbar_seen
                .is_none_or(|t| t.elapsed() > TASKBAR_TIMEOUT)
    }

    /// Open the menu where the taskbar asked, or above the button (below it
    /// if there's no room), left-aligned.
    fn menu_position(&self, ctx: &egui::Context) -> egui::Pos2 {
        let (rect, monitor) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().monitor_size));
        let screen = monitor.unwrap_or(egui::vec2(1920.0, 1080.0));
        if let Some(a) = self.anchor {
            return egui::pos2(
                a.x.clamp(0.0, (screen.x - menu::WIDTH).max(0.0)),
                a.y.clamp(0.0, (screen.y - menu::HEIGHT).max(0.0)),
            );
        }
        let rect = rect.unwrap_or(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::Vec2::splat(button::SIZE),
        ));
        let x = rect.left().clamp(0.0, (screen.x - menu::WIDTH).max(0.0));
        let above = rect.top() - menu::HEIGHT - GAP;
        let y = if above >= 0.0 {
            above
        } else {
            (rect.bottom() + GAP).min(screen.y - menu::HEIGHT)
        };
        egui::pos2(x, y.max(0.0))
    }

    fn maybe_screenshot(&mut self, ctx: &egui::Context, in_menu: bool) {
        let Some((path, want_menu)) = &self.screenshot else {
            return;
        };
        if *want_menu != in_menu {
            return;
        }
        self.frames += 1;
        // RUSTWIN_SCREENSHOT_FRAMES waits longer, e.g. for icons to load.
        let wait = std::env::var("RUSTWIN_SCREENSHOT_FRAMES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(15);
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
        ctx.request_repaint_after(Duration::from_millis(16));
    }
}

impl eframe::App for Shell {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    /// Requests from outside the window: the shortcut, the Dock icon and a
    /// second `startmenu` launch. Handled here, not in `ui`: eframe calls only
    /// `logic` while macOS considers the Start button's window hidden (on
    /// another Space, behind a full-screen app, display asleep, button
    /// hidden), and the menu must still open then.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.hotkey.as_ref().is_some_and(|h| h.pressed()) {
            self.toggle_at(ctx, None);
        }
        for r in self.toggles.try_iter().collect::<Vec<_>>() {
            match r {
                // A click on the taskbar's Start button that just closed the
                // menu (by taking focus from it) must not reopen it.
                instance::Request::Toggle(Some(_)) if self.just_blurred() => {}
                instance::Request::Toggle(at) => self.toggle_at(ctx, at),
                instance::Request::Taskbar => self.taskbar_seen = Some(Instant::now()),
            }
        }
        if self.dock_clicks.try_iter().count() > 0 && !self.just_blurred() {
            self.toggle_at(ctx, None);
        }
        // Bring the floating button back once the taskbar has gone quiet.
        if self.taskbar_seen.is_some() {
            ctx.request_repaint_after(Duration::from_secs(5));
        }
        // The menu window is created in `ui`; while the button's window is
        // hidden, ask for that pass anyway. Once the menu shows, its own
        // window being visible keeps `ui` running.
        if self.open && ctx.input(|i| i.viewport().visible()) == Some(false) {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
            ctx.request_repaint();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.place_button(&ctx);

        // The Start button (this window).
        let tip = match &self.hotkey {
            Some(h) => format!("Start ({})\nRight-click to hide", h.label),
            None => "Start\nRight-click to hide".to_string(),
        };
        self.apply_button_visibility(&ctx);
        let resp = if self.button_shown() {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| button::ui(ui, self.open, &tip))
                .inner
        } else {
            button::ButtonResponse {
                clicked: false,
                hide_requested: false,
                drag_finished: false,
            }
        };
        if resp.hide_requested {
            self.menu.state.show_button = false;
            self.menu.save();
        }
        if resp.clicked && !self.just_blurred() {
            self.toggle_at(&ctx, None);
        }
        if resp.drag_finished
            && let Some(r) = ctx.input(|i| i.viewport().outer_rect)
        {
            self.menu.state.button_pos = Some([r.left(), r.top()]);
            self.menu.save();
        }
        self.maybe_screenshot(&ctx, false);

        // The menu (its own window), created on open and destroyed on close.
        if self.open {
            let id = ViewportId::from_hash_of("rustwin-startmenu-menu");
            let builder = ViewportBuilder::default()
                .with_title("Start Menu")
                .with_inner_size([menu::WIDTH, menu::HEIGHT])
                .with_position(self.menu_position(&ctx))
                .with_resizable(false)
                .with_decorations(false)
                .with_transparent(true)
                .with_always_on_top()
                .with_taskbar(false)
                .with_active(true);
            ctx.show_viewport_immediate(id, builder, |ui, _class| {
                let vctx = ui.ctx().clone();
                if !self.menu.sticky
                    && vctx.input(|i| i.viewport().focused) == Some(false)
                    && self.frames == 0
                {
                    // Make sure the new window actually takes keyboard focus.
                    vctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                self.menu.ui(ui);
                self.maybe_screenshot(&vctx, true);
            });
            if self.menu.quit_requested {
                ctx.send_viewport_cmd_to(ViewportId::ROOT, egui::ViewportCommand::Close);
            }
            if self.menu.close_requested {
                if self.menu.closed_by_blur {
                    self.blur_closed_at = Some(Instant::now());
                }
                self.open = false;
            }
        }
    }
}

/// The window icon (taskbar, Alt+Tab, Dock when not run from the .app).
fn app_icon() -> std::sync::Arc<egui::IconData> {
    let png = include_bytes!("../../../assets/icons/startmenu.png");
    std::sync::Arc::new(eframe::icon_data::from_png_bytes(png).unwrap_or_default())
}
