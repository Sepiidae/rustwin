//! The macOS dock: a slim, always-on-top strip on the left or right edge of
//! the screen. From the top: the Start orb and Explorer, pinned apps, other
//! running apps, minimized windows, and the Trash.
//!
//! Click an app to switch to it (click again to hide it), or a minimized
//! window to bring it back. Right-click an app for its windows. Dots mark
//! running apps; hover magnifies and labels; drop apps from Finder to pin
//! them.

use crate::apps;
use crate::icons::{display_name, draw_icon};
use crate::platform::mac::{self, AxWindow, RunningApp, Windows};
use crate::settings::{self, Edge, Settings};
use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2, ViewportBuilder, ViewportId,
    pos2, vec2,
};
use shell_core::launch;
use shell_ui::TextureCache;
use shell_ui::menu::{Menu, context_menu};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const PAD: f32 = 8.0;
const SEPARATOR: f32 = 10.0;

#[derive(Clone, Debug, PartialEq)]
enum Item {
    Start,
    Explorer,
    /// A pinned app, and its process if it's running.
    Pinned(PathBuf, Option<RunningApp>),
    Running(RunningApp),
    Minimized(AxWindow),
    /// Ask for the Accessibility permission, to list windows.
    AllowWindows,
    Trash,
    Separator,
}

#[derive(Clone, Debug, PartialEq)]
enum Act {
    Click(Item),
    Open(PathBuf),
    Activate(i32),
    Hide(i32),
    Quit(i32),
    ShowWindow(AxWindow),
    Pin(PathBuf),
    Unpin(PathBuf),
    Reveal(PathBuf),
    SwapEdge,
    IconSize(f32),
    ToggleLogin,
    Manual,
    Exit,
}

pub struct Dock {
    running: Vec<RunningApp>,
    windows: Windows,
    trusted: bool,
    /// The app that was in front before the dock was clicked.
    last_front: Option<i32>,
    polled: Option<Instant>,
    applied: Option<(Vec2, Pos2)>,
}

impl Dock {
    pub fn new(ctx: &egui::Context) -> Self {
        let wake = ctx.clone();
        Self {
            running: Vec::new(),
            windows: Windows::start(move || wake.request_repaint()),
            trusted: mac::trusted(),
            last_front: None,
            polled: None,
            applied: None,
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(pid) = mac::frontmost() {
            self.last_front = Some(pid);
        }
        if self
            .polled
            .is_none_or(|t| t.elapsed() > Duration::from_millis(800))
        {
            self.running = mac::running_apps();
            self.trusted = mac::trusted();
            self.windows
                .update(self.running.iter().map(|a| a.pid).collect());
            self.polled = Some(Instant::now());
        }
        ctx.request_repaint_after(Duration::from_millis(800));
    }

    fn items(&self, s: &Settings) -> Vec<Item> {
        let mut v = vec![Item::Start, Item::Explorer];
        // /Applications/Safari.app is a link to where Safari really lives.
        let real = |p: &PathBuf| std::fs::canonicalize(p).unwrap_or_else(|_| p.clone());
        let pinned: Vec<PathBuf> = s.pinned.iter().map(real).collect();
        let running_at = |p: &PathBuf| {
            let p = real(p);
            self.running
                .iter()
                .find(|a| a.bundle.as_ref().map(real) == Some(p.clone()))
        };
        v.extend(
            s.pinned
                .iter()
                .map(|p| Item::Pinned(p.clone(), running_at(p).cloned())),
        );
        let others: Vec<Item> = self
            .running
            .iter()
            .filter(|a| a.bundle.as_ref().is_none_or(|b| !pinned.contains(&real(b))))
            .cloned()
            .map(Item::Running)
            .collect();
        if !others.is_empty() {
            v.push(Item::Separator);
            v.extend(others);
        }
        if self.trusted {
            let minimized: Vec<Item> = self
                .windows
                .latest
                .iter()
                .filter(|w| w.minimized)
                .cloned()
                .map(Item::Minimized)
                .collect();
            if !minimized.is_empty() {
                v.push(Item::Separator);
                v.extend(minimized);
            }
        }
        v.push(Item::Separator);
        if !self.trusted {
            v.push(Item::AllowWindows);
        }
        v.push(Item::Trash);
        v
    }

    fn app_name(&self, pid: i32) -> String {
        self.running
            .iter()
            .find(|a| a.pid == pid)
            .map(|a| a.name.clone())
            .unwrap_or_default()
    }

    fn label(&self, item: &Item) -> String {
        match item {
            Item::Start => "Start".into(),
            Item::Explorer => "Explorer".into(),
            Item::Pinned(p, _) => display_name(p),
            Item::Running(a) => a.name.clone(),
            Item::Minimized(w) => {
                let app = self.app_name(w.pid);
                if w.title.is_empty() {
                    format!("{app} (minimized)")
                } else {
                    format!("{} — {app}", w.title)
                }
            }
            Item::AllowWindows => "Show windows here: allow Accessibility access".into(),
            Item::Trash => "Trash".into(),
            Item::Separator => String::new(),
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, textures: &mut TextureCache, s: &mut Settings) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        let items = self.items(s);
        let seps = items.iter().filter(|i| **i == Item::Separator).count() as f32;
        let cells = items.len() as f32 - seps;

        // Fit the screen: shrink the icons if there are too many.
        let screen = ctx.input(|i| i.viewport().monitor_size);
        let room = screen.map_or(900.0, |m| m.y - 120.0);
        let mut icon = s.dock_icon_size.clamp(24.0, 96.0);
        let cell_for = |icon: f32| icon + 12.0;
        let height = |icon: f32| cells * cell_for(icon) + seps * SEPARATOR + 2.0 * PAD;
        while icon > 20.0 && height(icon) > room {
            icon -= 2.0;
        }
        let cell = cell_for(icon);
        let size = vec2(cell + 2.0 * PAD, height(icon));

        // Vertically centred on the chosen edge.
        if let Some(screen) = screen {
            let x = match s.dock_edge {
                Edge::Left => 2.0,
                Edge::Right => screen.x - size.x - 2.0,
            };
            let pos = pos2(x, ((screen.y - size.y) / 2.0).max(30.0));
            if self.applied != Some((size, pos)) {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
                self.applied = Some((size, pos));
            }
        }

        let full = ui.max_rect();
        ui.painter().rect(
            full.shrink(1.0),
            12.0,
            Color32::from_rgba_unmultiplied(22, 34, 52, 215),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(170, 200, 235, 90)),
            egui::StrokeKind::Inside,
        );
        let bg = ui.interact(full, ui.scope_id().with("dock-bg"), Sense::click());

        let origin = ctx.input(|i| i.viewport().outer_rect.map_or(Pos2::ZERO, |o| o.min));
        let mut y = full.top() + PAD;
        let mut hovered: Option<(String, Rect)> = None;
        let mut picked: Option<Act> = None;
        for (i, item) in items.iter().enumerate() {
            if *item == Item::Separator {
                ui.painter().line_segment(
                    [
                        pos2(full.left() + 12.0, y + SEPARATOR / 2.0),
                        pos2(full.right() - 12.0, y + SEPARATOR / 2.0),
                    ],
                    Stroke::new(1.0, Color32::from_white_alpha(50)),
                );
                y += SEPARATOR;
                continue;
            }
            let r = Rect::from_min_size(pos2(full.left() + PAD, y), Vec2::splat(cell));
            let resp = ui.interact(r, ui.scope_id().with(("dock", i)), Sense::click());
            let t = ctx.animate_bool_with_time(resp.id, resp.hovered(), 0.12);
            let sz = icon * (1.0 + 0.16 * t);
            let ir = Rect::from_center_size(r.center(), Vec2::splat(sz));
            self.paint_item(ui, item, ir, t, textures);

            let running = match item {
                Item::Pinned(_, r) => r.is_some(),
                Item::Running(_) => true,
                _ => false,
            };
            if running {
                let dot_x = match s.dock_edge {
                    Edge::Left => full.left() + 4.0,
                    Edge::Right => full.right() - 4.0,
                };
                ui.painter().circle_filled(
                    pos2(dot_x, r.center().y),
                    2.5,
                    Color32::from_rgb(200, 230, 255),
                );
            }
            if resp.hovered() {
                hovered = Some((self.label(item), r.translate(origin.to_vec2())));
            }
            if resp.clicked() {
                picked = Some(Act::Click(item.clone()));
            }
            if let Some(a) = context_menu(&resp, || self.item_menu(item, s)) {
                picked = Some(a);
            }
            y += cell;
        }
        if let Some(a) = context_menu(&bg, || self.dock_menu(s)) {
            picked = Some(a);
        }

        // Drop apps (or anything) from Finder onto the dock to pin them.
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        for d in dropped {
            picked = Some(Act::Pin(d));
        }

        if let Some((label, r)) = hovered {
            tooltip(&ctx, &label, r, s.dock_edge);
        }
        if let Some(a) = picked {
            self.act(&ctx, a, s, origin, size);
        }
    }

    fn paint_item(
        &self,
        ui: &egui::Ui,
        item: &Item,
        ir: Rect,
        t: f32,
        textures: &mut TextureCache,
    ) {
        let p = ui.painter();
        match item {
            Item::Start => shell_ui::orb::paint(p, ir.center(), ir.width() * 0.42, t, false),
            Item::Explorer => match apps::find("explorer")
                .or(crate::platform::demo().then(PathBuf::new))
            {
                Some(_) => draw_icon(ui, ir, &explorer_icon(), textures),
                None => shell_ui::icons::paint_kind(p, ir, shell_core::filekind::Kind::Folder, ""),
            },
            Item::Pinned(path, _) => draw_icon(ui, ir, path, textures),
            Item::Running(a) => match &a.bundle {
                Some(b) => draw_icon(ui, ir, b, textures),
                None => shell_ui::icons::letter_tile(p, ir, &a.name),
            },
            Item::Minimized(w) => {
                // The app's icon, smaller, on a window-like card.
                let card = ir.shrink(ir.width() * 0.06);
                p.rect(
                    card,
                    4.0,
                    Color32::from_rgba_unmultiplied(235, 242, 250, 40),
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(200, 220, 245, 120)),
                    egui::StrokeKind::Inside,
                );
                p.rect_filled(
                    Rect::from_min_size(card.min, vec2(card.width(), card.height() * 0.16)),
                    egui::CornerRadius {
                        nw: 4,
                        ne: 4,
                        sw: 0,
                        se: 0,
                    },
                    Color32::from_rgba_unmultiplied(200, 220, 245, 90),
                );
                let inner = Rect::from_center_size(
                    card.center() + vec2(0.0, card.height() * 0.06),
                    card.size() * 0.62,
                );
                match self
                    .running
                    .iter()
                    .find(|a| a.pid == w.pid)
                    .and_then(|a| a.bundle.clone())
                {
                    Some(b) => draw_icon(ui, inner, &b, textures),
                    None => shell_ui::icons::letter_tile(p, inner, &self.app_name(w.pid)),
                }
            }
            Item::AllowWindows => {
                let r = ir.shrink(ir.width() * 0.18);
                p.rect(
                    r,
                    5.0,
                    Color32::from_rgba_unmultiplied(255, 200, 80, 40),
                    Stroke::new(1.5, Color32::from_rgb(255, 205, 100)),
                    egui::StrokeKind::Inside,
                );
                p.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    "⊞",
                    FontId::proportional(r.height() * 0.7),
                    Color32::from_rgb(255, 215, 130),
                );
            }
            Item::Trash => crate::desk::bin_glyph(p, ir),
            Item::Separator => {}
        }
    }

    fn item_menu(&self, item: &Item, s: &Settings) -> Menu<Act> {
        let (path, app) = match item {
            Item::Pinned(p, a) => (Some(p.clone()), a.clone()),
            Item::Running(a) => (a.bundle.clone(), Some(a.clone())),
            Item::Minimized(w) => {
                return Menu::new()
                    .default_item("Show Window", Act::ShowWindow(w.clone()))
                    .item("Quit App", Act::Quit(w.pid));
            }
            Item::AllowWindows => {
                return Menu::new().default_item(
                    "Allow Accessibility Access…",
                    Act::Click(Item::AllowWindows),
                );
            }
            _ => return self.dock_menu(s),
        };
        let mut m = Menu::new();
        if let Some(a) = &app {
            let mut any = false;
            for w in self.windows.of(a.pid) {
                let title = if w.title.is_empty() {
                    a.name.clone()
                } else {
                    w.title.clone()
                };
                m = if w.minimized {
                    m.item(format!("{title} (minimized)"), Act::ShowWindow(w.clone()))
                } else {
                    m.item(title, Act::ShowWindow(w.clone()))
                };
                any = true;
            }
            if any {
                m = m.separator();
            }
            let in_front = self.last_front == Some(a.pid) && !a.hidden;
            m = if !in_front {
                m.item("Show", Act::Activate(a.pid))
            } else {
                m.item("Hide", Act::Hide(a.pid))
            };
        } else if let Some(p) = &path {
            m = m.default_item("Open", Act::Open(p.clone()));
        }
        if let Some(p) = &path {
            m = if s.pinned.contains(p) {
                m.item("Remove from Dock", Act::Unpin(p.clone()))
            } else {
                m.item("Keep in Dock", Act::Pin(p.clone()))
            };
            m = m.item("Show in Finder", Act::Reveal(p.clone()));
        }
        if let Some(a) = &app {
            m = m.separator().item("Quit", Act::Quit(a.pid));
        }
        m
    }

    fn dock_menu(&self, s: &Settings) -> Menu<Act> {
        let other = match s.dock_edge {
            Edge::Left => "Move to the Right Edge",
            Edge::Right => "Move to the Left Edge",
        };
        let size = s.dock_icon_size;
        Menu::new()
            .item(other, Act::SwapEdge)
            .submenu(
                "Icon Size",
                Menu::new()
                    .check("Small", size < 38.0, Act::IconSize(32.0))
                    .check("Medium", (38.0..52.0).contains(&size), Act::IconSize(44.0))
                    .check("Large", size >= 52.0, Act::IconSize(60.0)),
            )
            .check(
                "Open at Login",
                crate::autostart::enabled(),
                Act::ToggleLogin,
            )
            .separator()
            .item("User Manual", Act::Manual)
            .item("Quit Rustwin Taskbar", Act::Exit)
    }

    /// Bring an app forward, or hide it if it's already in front (like
    /// clicking a window's button on a Windows taskbar).
    fn toggle_app(&self, a: &RunningApp) {
        if self.last_front == Some(a.pid) && !a.hidden {
            mac::hide(a.pid);
        } else {
            mac::activate(a.pid);
            self.windows.restore_app(a.pid);
        }
    }

    fn act(&mut self, ctx: &egui::Context, a: Act, s: &mut Settings, origin: Pos2, size: Vec2) {
        let result = match a {
            Act::Click(Item::Start) => {
                let x = match s.dock_edge {
                    Edge::Left => origin.x + size.x + PAD,
                    Edge::Right => origin.x - PAD - apps::START_MENU[0],
                };
                apps::toggle_start_menu([
                    x,
                    (origin.y + size.y / 2.0 - apps::START_MENU[1] / 2.0).max(30.0),
                ]);
                Ok(())
            }
            Act::Click(Item::Explorer) => apps::explore(None),
            Act::Click(Item::Pinned(_, Some(app)) | Item::Running(app)) => {
                self.toggle_app(&app);
                Ok(())
            }
            Act::Click(Item::Pinned(p, None)) | Act::Open(p) => launch::open(&p),
            Act::Click(Item::Minimized(w)) | Act::ShowWindow(w) => {
                self.windows.restore(&w);
                Ok(())
            }
            Act::Click(Item::AllowWindows) => {
                mac::request_trust();
                Ok(())
            }
            Act::Click(Item::Trash) => {
                apps::explore(dirs::home_dir().map(|h| h.join(".Trash")).as_deref())
            }
            Act::Click(Item::Separator) => Ok(()),
            Act::Activate(pid) => {
                mac::activate(pid);
                Ok(())
            }
            Act::Hide(pid) => {
                mac::hide(pid);
                Ok(())
            }
            Act::Quit(pid) => {
                mac::quit(pid);
                Ok(())
            }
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
            Act::Reveal(p) => launch::reveal(&p),
            Act::SwapEdge => {
                s.dock_edge = match s.dock_edge {
                    Edge::Left => Edge::Right,
                    Edge::Right => Edge::Left,
                };
                Ok(())
            }
            Act::IconSize(px) => {
                s.dock_icon_size = px;
                Ok(())
            }
            Act::ToggleLogin => crate::autostart::set(!crate::autostart::enabled()),
            Act::Manual => launch::open_manual(env!("CARGO_PKG_VERSION")),
            Act::Exit => {
                ctx.send_viewport_cmd_to(ViewportId::ROOT, egui::ViewportCommand::Close);
                Ok(())
            }
        };
        if let Err(e) = result {
            eprintln!("dock: {e}");
        }
        settings::save(s);
        self.polled = None;
    }
}

/// Explorer's icon: its app bundle if installed, for the real icon.
fn explorer_icon() -> PathBuf {
    if crate::platform::demo() {
        return PathBuf::from("/demo/Rustwin Explorer.app");
    }
    apps::find("explorer")
        .and_then(|bin| bin.ancestors().nth(3).map(PathBuf::from))
        .filter(|p| p.extension().is_some_and(|e| e == "app"))
        .unwrap_or_else(|| PathBuf::from("/Applications/Rustwin Explorer.app"))
}

/// A label beside the hovered icon, in its own click-through window (the
/// dock itself is too narrow to hold it).
fn tooltip(ctx: &egui::Context, label: &str, r: Rect, edge: Edge) {
    let w = 18.0 + 7.2 * label.chars().count() as f32;
    let x = match edge {
        Edge::Left => r.right() + PAD + 10.0,
        Edge::Right => r.left() - PAD - 10.0 - w,
    };
    let builder = ViewportBuilder::default()
        .with_title("Dock label")
        .with_position(pos2(x, r.center().y - 13.0))
        .with_inner_size([w, 26.0])
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_taskbar(false)
        .with_mouse_passthrough(true)
        .with_active(false);
    let label = label.to_owned();
    ctx.show_viewport_immediate(
        ViewportId::from_hash_of("dock-tip"),
        builder,
        move |ui, _| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    let r = ui.max_rect();
                    ui.painter().rect_filled(
                        r,
                        6.0,
                        Color32::from_rgba_unmultiplied(22, 34, 52, 235),
                    );
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        &label,
                        FontId::proportional(12.5),
                        Color32::WHITE,
                    );
                });
        },
    );
}
