//! The Windows 7–style taskbar: Start orb, pinned apps, a button per open
//! window (click to switch, click again to minimize), clock, Show desktop.

use crate::apps;
use crate::icons::{display_name, draw_icon};
use crate::platform::{self, TopWindow};
use crate::settings::{self, Settings};
use eframe::egui::{self, Align2, Color32, FontId, Rect, Sense, Stroke, Vec2, pos2, vec2};
use shell_core::launch;
use shell_ui::TextureCache;
use shell_ui::menu::{Menu, context_menu};
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub const HEIGHT: f32 = 40.0;
const ORB_WIDTH: f32 = 54.0;
const PIN_WIDTH: f32 = 46.0;
const CLOCK_WIDTH: f32 = 96.0;
const SHOW_DESKTOP_WIDTH: f32 = 12.0;

#[derive(Clone, Debug, PartialEq)]
enum Act {
    Open(PathBuf),
    Pin(PathBuf),
    Unpin(PathBuf),
    Reveal(PathBuf),
    Restore(isize),
    Minimize(isize),
    Close(isize),
    TaskManager,
    Manual,
    ShowDesktop,
    ToggleDesktop,
    ToggleDesktopIcons,
    ToggleSystemTaskbar,
    ToggleWindowsKey,
    ToggleLogin,
    Exit,
}

pub struct Bar {
    windows: Vec<TopWindow>,
    polled: Option<Instant>,
}

impl Bar {
    pub fn new() -> Self {
        Self {
            windows: Vec::new(),
            polled: None,
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        if self
            .polled
            .is_none_or(|t| t.elapsed() > Duration::from_millis(400))
        {
            self.windows = platform::windows();
            self.polled = Some(Instant::now());
        }
        // Keep the window list and clock current.
        ctx.request_repaint_after(Duration::from_millis(450));
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, textures: &mut TextureCache, s: &mut Settings) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        let bar = ui.max_rect();
        let origin = ctx.input(|i| i.viewport().outer_rect.map_or(egui::Pos2::ZERO, |o| o.min));
        let mut picked: Option<Act> = None;

        // Dark glass with a bright top edge.
        let p = ui.painter();
        shell_ui::icons::gradient(
            p,
            bar,
            Color32::from_rgba_unmultiplied(28, 52, 86, 240),
            Color32::from_rgba_unmultiplied(8, 20, 40, 250),
        );
        p.line_segment(
            [bar.left_top(), bar.right_top()],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(160, 200, 240, 110)),
        );
        let bg = ui.interact(bar, ui.scope_id().with("bar-bg"), Sense::click());

        // Start orb.
        let orb_rect = Rect::from_min_size(bar.min, vec2(ORB_WIDTH, HEIGHT));
        let orb = ui.interact(orb_rect, ui.scope_id().with("orb"), Sense::click());
        let t = ctx.animate_bool(orb.id, orb.hovered());
        shell_ui::orb::paint(ui.painter(), orb_rect.center(), 16.0, t, false);
        if orb.clicked() {
            apps::toggle_start_menu([origin.x, origin.y - apps::START_MENU[1]]);
        }
        orb.on_hover_text("Start");

        // Pinned apps.
        let mut x = orb_rect.right() + 4.0;
        for path in s.pinned.clone() {
            let r = Rect::from_min_size(pos2(x, bar.top() + 2.0), vec2(PIN_WIDTH, HEIGHT - 4.0));
            let resp = ui.interact(r, ui.scope_id().with(("pin", &path)), Sense::click());
            glass_button(ui.painter(), r, resp.hovered(), false);
            draw_icon(
                ui,
                Rect::from_center_size(r.center(), Vec2::splat(24.0)),
                &path,
                textures,
            );
            if resp.clicked() {
                picked = Some(Act::Open(path.clone()));
            }
            let name = display_name(&path);
            if let Some(a) = context_menu(&resp, || {
                Menu::new()
                    .default_item(format!("Open {name}"), Act::Open(path.clone()))
                    .item("Open file location", Act::Reveal(path.clone()))
                    .separator()
                    .item("Unpin from taskbar", Act::Unpin(path.clone()))
            }) {
                picked = Some(a);
            }
            resp.on_hover_text(&name);
            x += PIN_WIDTH + 2.0;
        }
        x += 6.0;

        // One button per open window, sharing what's left of the bar.
        let right = bar.right() - CLOCK_WIDTH - SHOW_DESKTOP_WIDTH;
        let n = self.windows.len().max(1) as f32;
        let w = ((right - x) / n).clamp(44.0, 190.0);
        for win in self.windows.clone() {
            let r = Rect::from_min_size(pos2(x, bar.top() + 2.0), vec2(w - 3.0, HEIGHT - 4.0));
            if r.right() > right {
                break;
            }
            let resp = ui.interact(r, ui.scope_id().with(("win", win.id)), Sense::click());
            glass_button(ui.painter(), r, resp.hovered(), win.active);
            let icon =
                Rect::from_min_size(pos2(r.left() + 8.0, r.center().y - 12.0), Vec2::splat(24.0));
            match &win.exe {
                Some(exe) => draw_icon(ui, icon, exe, textures),
                None => shell_ui::icons::letter_tile(ui.painter(), icon, &win.title),
            }
            if w > 70.0 {
                let text = Rect::from_min_max(
                    pos2(icon.right() + 6.0, r.top()),
                    pos2(r.right() - 6.0, r.bottom()),
                );
                let color = if win.minimized {
                    Color32::from_gray(185)
                } else {
                    Color32::WHITE
                };
                let mut job = egui::text::LayoutJob::simple_singleline(
                    win.title.clone(),
                    FontId::proportional(12.5),
                    color,
                );
                job.wrap.max_width = text.width();
                job.wrap.max_rows = 1;
                job.wrap.break_anywhere = true;
                let g = ui.painter().layout_job(job);
                ui.painter().with_clip_rect(text).galley(
                    pos2(text.left(), r.center().y - g.size().y / 2.0),
                    g,
                    color,
                );
            }
            if resp.clicked() {
                platform::activate_or_minimize(win.id);
                self.polled = None;
            }
            let pinned = win.exe.as_ref().is_some_and(|e| s.pinned.contains(e));
            if let Some(a) = context_menu(&resp, || {
                let mut m = Menu::new();
                if win.minimized {
                    m = m.default_item("Restore", Act::Restore(win.id));
                } else {
                    m = m.item("Minimize", Act::Minimize(win.id));
                }
                if let Some(exe) = &win.exe {
                    m = m
                        .separator()
                        .item_if(
                            !pinned,
                            "Pin this program to taskbar",
                            Act::Pin(exe.clone()),
                        )
                        .item("Open file location", Act::Reveal(exe.clone()));
                }
                m.separator().item("Close window", Act::Close(win.id))
            }) {
                picked = Some(a);
            }
            resp.on_hover_text(&win.title);
            x += w;
        }

        // Clock (a fixed time in demo mode, so screenshots don't change).
        let now = if platform::demo() {
            chrono::NaiveDate::from_ymd_opt(2026, 6, 15)
                .and_then(|d| d.and_hms_opt(10, 42, 0))
                .unwrap_or_default()
        } else {
            chrono::Local::now().naive_local()
        };
        let clock = Rect::from_min_max(
            pos2(right, bar.top()),
            pos2(bar.right() - SHOW_DESKTOP_WIDTH, bar.bottom()),
        );
        let cresp = ui.interact(clock, ui.scope_id().with("clock"), Sense::hover());
        let c = clock.center();
        let p = ui.painter();
        p.text(
            pos2(c.x, c.y - 8.0),
            Align2::CENTER_CENTER,
            now.format("%-I:%M %p").to_string(),
            FontId::proportional(12.5),
            Color32::WHITE,
        );
        p.text(
            pos2(c.x, c.y + 8.0),
            Align2::CENTER_CENTER,
            now.format("%-m/%-d/%Y").to_string(),
            FontId::proportional(12.0),
            Color32::WHITE,
        );
        cresp.on_hover_text(now.format("%A, %B %-d, %Y").to_string());

        // Show desktop: the sliver at the far right.
        let sd = Rect::from_min_max(pos2(bar.right() - SHOW_DESKTOP_WIDTH, bar.top()), bar.max);
        let sresp = ui.interact(sd, ui.scope_id().with("show-desktop"), Sense::click());
        ui.painter().rect(
            sd,
            0.0,
            Color32::from_white_alpha(if sresp.hovered() { 60 } else { 18 }),
            Stroke::new(1.0, Color32::from_white_alpha(50)),
            egui::StrokeKind::Inside,
        );
        if sresp.clicked() {
            picked = Some(Act::ShowDesktop);
        }
        sresp.on_hover_text("Show desktop");

        if let Some(a) = context_menu(&bg, || {
            Menu::new()
                .item("Task Manager", Act::TaskManager)
                .item("Show the desktop", Act::ShowDesktop)
                .item("User manual", Act::Manual)
                .separator()
                .check("Rustwin desktop", s.show_desktop, Act::ToggleDesktop)
                .check(
                    "Desktop icons",
                    s.show_desktop_icons,
                    Act::ToggleDesktopIcons,
                )
                .check(
                    "Hide the Windows taskbar",
                    s.hide_system_taskbar,
                    Act::ToggleSystemTaskbar,
                )
                .check(
                    "Windows key opens this Start menu",
                    s.windows_key_opens_menu,
                    Act::ToggleWindowsKey,
                )
                .check(
                    if cfg!(windows) {
                        "Start with Windows"
                    } else {
                        "Open at Login"
                    },
                    crate::autostart::enabled(),
                    Act::ToggleLogin,
                )
                .separator()
                .item("Exit taskbar", Act::Exit)
        }) {
            picked = Some(a);
        }

        // Drop programs or files on the taskbar to pin them.
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        for d in dropped {
            if !s.pinned.contains(&d) {
                s.pinned.push(d);
                settings::save(s);
            }
        }

        if let Some(a) = picked {
            self.act(&ctx, a, s);
        }
    }

    fn act(&mut self, ctx: &egui::Context, a: Act, s: &mut Settings) {
        let result = match a {
            Act::Open(p) => launch::open(&p),
            Act::Manual => launch::open_manual(env!("CARGO_PKG_VERSION")),
            Act::Reveal(p) => launch::reveal(&p),
            Act::Pin(p) => {
                if !s.pinned.contains(&p) {
                    s.pinned.push(p);
                }
                Ok(())
            }
            Act::Unpin(p) => {
                s.pinned.retain(|x| *x != p);
                Ok(())
            }
            Act::Restore(id) => {
                platform::restore(id);
                Ok(())
            }
            Act::Minimize(id) => {
                platform::minimize(id);
                Ok(())
            }
            Act::Close(id) => {
                platform::close(id);
                Ok(())
            }
            Act::TaskManager => apps::task_manager(),
            Act::ShowDesktop => {
                platform::show_desktop(&self.windows);
                Ok(())
            }
            Act::ToggleDesktop => {
                s.show_desktop = !s.show_desktop;
                Ok(())
            }
            Act::ToggleDesktopIcons => {
                s.show_desktop_icons = !s.show_desktop_icons;
                Ok(())
            }
            Act::ToggleSystemTaskbar => {
                s.hide_system_taskbar = !s.hide_system_taskbar;
                Ok(())
            }
            Act::ToggleWindowsKey => {
                s.windows_key_opens_menu = !s.windows_key_opens_menu;
                Ok(())
            }
            Act::ToggleLogin => crate::autostart::set(!crate::autostart::enabled()),
            Act::Exit => {
                ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close);
                Ok(())
            }
        };
        if let Err(e) = result {
            eprintln!("taskbar: {e}");
        }
        settings::save(s);
        self.polled = None;
    }
}

fn glass_button(p: &egui::Painter, r: Rect, hovered: bool, active: bool) {
    let (top, bottom, edge) = if active {
        (95, 70, 150)
    } else if hovered {
        (60, 35, 100)
    } else {
        return;
    };
    shell_ui::icons::gradient(
        p,
        r,
        Color32::from_rgba_unmultiplied(150, 200, 255, top),
        Color32::from_rgba_unmultiplied(80, 140, 220, bottom),
    );
    p.rect_stroke(
        r,
        3.0,
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(190, 225, 255, edge)),
        egui::StrokeKind::Inside,
    );
}
