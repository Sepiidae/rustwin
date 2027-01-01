//! The desktop (Windows): wallpaper plus icons for the Desktop folder,
//! Computer and the Recycle Bin, in a window kept behind all others.
//! Click, Ctrl-click or drag to select; double-click or Enter to open;
//! Delete to recycle; right-click for menus. Refreshes when the folder
//! changes.

use crate::apps;
use crate::settings::{self, Settings};
use eframe::egui::{
    self, Align2, Color32, ColorImage, FontId, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2,
    pos2, vec2,
};
use notify::{RecursiveMode, Watcher};
use shell_core::filekind::{self, Kind};
use shell_core::launch;
use shell_ui::menu::{Menu, context_menu};
use shell_ui::{Source, TextureCache};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

const CELL: Vec2 = vec2(84.0, 88.0);
const ICON: f32 = 42.0;
const MARGIN: f32 = 10.0;

#[derive(Clone, Debug, PartialEq)]
enum Target {
    Path(PathBuf),
    Computer,
    RecycleBin,
}

#[derive(Clone, Debug)]
struct Item {
    name: String,
    target: Target,
    kind: Kind,
    ext: String,
}

impl Item {
    fn path(&self) -> Option<&Path> {
        match &self.target {
            Target::Path(p) => Some(p),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Act {
    Open(usize),
    Reveal(PathBuf),
    Wallpaper(Option<PathBuf>),
    Pin(PathBuf),
    Trash,
    ToggleIcons,
    Refresh,
    NewFolder,
    OpenDesktopFolder,
}

pub struct Desk {
    items: Vec<Item>,
    selected: HashSet<usize>,
    wallpaper: Option<TextureHandle>,
    wallpaper_for: Option<PathBuf>,
    wallpaper_rx: Option<Receiver<Option<ColorImage>>>,
    _watcher: Option<notify::RecommendedWatcher>,
    changes: Receiver<()>,
    dirty_since: Option<Instant>,
    rubber: Option<Pos2>,
    message: Option<(String, Instant)>,
}

impl Desk {
    pub fn new(ctx: &egui::Context) -> Self {
        let (tx, changes) = mpsc::channel();
        let wake = ctx.clone();
        let watcher = dirs::desktop_dir().and_then(|d| {
            let mut w = notify::recommended_watcher(move |r: notify::Result<notify::Event>| {
                if r.is_ok() {
                    let _ = tx.send(());
                    wake.request_repaint_after(Duration::from_millis(200));
                }
            })
            .ok()?;
            w.watch(&d, RecursiveMode::NonRecursive).ok()?;
            Some(w)
        });
        let mut d = Self {
            items: Vec::new(),
            selected: HashSet::new(),
            wallpaper: None,
            wallpaper_for: None,
            wallpaper_rx: None,
            _watcher: watcher,
            changes,
            dirty_since: None,
            rubber: None,
            message: None,
        };
        d.reload();
        d
    }

    fn reload(&mut self) {
        let bin = if cfg!(windows) {
            "Recycle Bin"
        } else {
            "Trash"
        };
        let mut items = vec![
            Item {
                name: "Computer".into(),
                target: Target::Computer,
                kind: Kind::Folder,
                ext: String::new(),
            },
            Item {
                name: bin.into(),
                target: Target::RecycleBin,
                kind: Kind::Folder,
                ext: String::new(),
            },
        ];
        let mut folders: Vec<PathBuf> = dirs::desktop_dir().into_iter().collect();
        if cfg!(windows)
            && let Some(public) = std::env::var_os("PUBLIC")
        {
            folders.push(PathBuf::from(public).join("Desktop"));
        }
        let mut files: Vec<Item> = folders
            .iter()
            .filter_map(|d| std::fs::read_dir(d).ok())
            .flat_map(|rd| rd.flatten())
            .filter(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                !n.starts_with('.') && !n.eq_ignore_ascii_case("desktop.ini")
            })
            .map(|e| {
                let p = e.path();
                let kind = filekind::kind_of(&p, p.is_dir());
                // Shortcuts and apps show without their extension, like Windows.
                let name = if matches!(kind, Kind::Shortcut | Kind::App) {
                    p.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                } else {
                    e.file_name().to_string_lossy().into_owned()
                };
                let ext = p
                    .extension()
                    .map(|x| x.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                Item {
                    name,
                    kind,
                    ext,
                    target: Target::Path(p),
                }
            })
            .collect();
        files.sort_by(|a, b| {
            (b.kind == Kind::Folder)
                .cmp(&(a.kind == Kind::Folder))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        items.extend(files);
        self.items = items;
        self.selected.clear();
    }

    fn poll(&mut self, ctx: &egui::Context, s: &Settings) {
        if self.changes.try_iter().count() > 0 {
            self.dirty_since = Some(Instant::now());
        }
        if self
            .dirty_since
            .is_some_and(|t| t.elapsed() > Duration::from_millis(150))
        {
            self.dirty_since = None;
            self.reload();
        }
        // (Re)load the wallpaper when the setting changes.
        let want = s
            .wallpaper
            .clone()
            .or_else(crate::platform::system_wallpaper);
        if want != self.wallpaper_for {
            self.wallpaper_for = want.clone();
            self.wallpaper = None;
            self.wallpaper_rx = want.map(|p| {
                let (tx, rx) = mpsc::channel();
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    let img = image::open(&p).ok().map(|i| {
                        let i = if i.width() > 3840 || i.height() > 2400 {
                            i.thumbnail(3840, 2400)
                        } else {
                            i
                        };
                        let rgba = i.to_rgba8();
                        ColorImage::from_rgba_unmultiplied(
                            [rgba.width() as usize, rgba.height() as usize],
                            rgba.as_raw(),
                        )
                    });
                    let _ = tx.send(img);
                    ctx.request_repaint();
                });
                rx
            });
        }
        if let Some(img) = self.wallpaper_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.wallpaper_rx = None;
            self.wallpaper =
                img.map(|i| ctx.load_texture("wallpaper", i, egui::TextureOptions::LINEAR));
        }
    }

    fn open(&mut self, item: &Item) {
        let r = match &item.target {
            Target::Path(p) if item.kind == Kind::Folder => apps::explore(Some(p)),
            Target::Path(p) => launch::open(p),
            Target::Computer => {
                apps::explore(Some(Path::new(if cfg!(windows) { "C:\\" } else { "/" })))
            }
            Target::RecycleBin if cfg!(windows) => std::process::Command::new("explorer.exe")
                .arg("shell:RecycleBinFolder")
                .spawn()
                .map(|_| ()),
            Target::RecycleBin => {
                apps::explore(dirs::home_dir().map(|h| h.join(".Trash")).as_deref())
            }
        };
        if let Err(e) = r {
            self.message = Some((format!("Couldn't open {}: {e}", item.name), Instant::now()));
        }
    }

    fn selected_paths(&self) -> Vec<PathBuf> {
        let mut v: Vec<usize> = self.selected.iter().copied().collect();
        v.sort();
        v.into_iter()
            .filter_map(|i| {
                self.items
                    .get(i)
                    .and_then(|it| it.path().map(Path::to_path_buf))
            })
            .collect()
    }

    /// Column-major from the top-left, like Windows.
    fn cell_rect(&self, i: usize, screen: Rect) -> Rect {
        let rows = (((screen.height() - 2.0 * MARGIN - crate::bar::HEIGHT) / CELL.y).floor()
            as usize)
            .max(1);
        let (col, row) = (i / rows, i % rows);
        Rect::from_min_size(
            pos2(
                screen.left() + MARGIN + col as f32 * CELL.x,
                screen.top() + MARGIN + row as f32 * CELL.y,
            ),
            CELL,
        )
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, textures: &mut TextureCache, s: &mut Settings) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx, s);
        let screen = ui.max_rect();
        self.paint_wallpaper(ui.painter(), screen);
        let mut picked: Option<Act> = None;

        let bg = ui.interact(
            screen,
            ui.scope_id().with("desk-bg"),
            Sense::click_and_drag(),
        );
        if bg.clicked() {
            self.selected.clear();
        }
        // Rubber-band selection.
        if bg.drag_started() {
            self.rubber = bg.interact_pointer_pos();
            if !ctx.input(|i| i.modifiers.command) {
                self.selected.clear();
            }
        }
        if let (Some(start), Some(now)) = (self.rubber, ctx.input(|i| i.pointer.hover_pos())) {
            let band = Rect::from_two_pos(start, now);
            ui.painter().rect(
                band,
                0.0,
                Color32::from_rgba_unmultiplied(51, 153, 255, 50),
                Stroke::new(1.0, Color32::from_rgb(51, 153, 255)),
                egui::StrokeKind::Inside,
            );
            for i in 0..self.items.len() {
                if band.intersects(self.cell_rect(i, screen).shrink(10.0)) {
                    self.selected.insert(i);
                }
            }
        }
        if bg.drag_stopped() {
            self.rubber = None;
        }
        if let Some(a) = context_menu(&bg, || {
            Menu::new()
                .check("Show desktop icons", s.show_desktop_icons, Act::ToggleIcons)
                .item("Refresh", Act::Refresh)
                .separator()
                .item("New folder", Act::NewFolder)
                .item("Open Desktop folder", Act::OpenDesktopFolder)
                .item_if(
                    s.wallpaper.is_some(),
                    "Use system wallpaper",
                    Act::Wallpaper(None),
                )
        }) {
            picked = Some(a);
        }

        if s.show_desktop_icons {
            for i in 0..self.items.len() {
                let rect = self.cell_rect(i, screen);
                let item = self.items[i].clone();
                let resp = ui.interact(rect, ui.scope_id().with(("desk-item", i)), Sense::click());
                let sel = self.selected.contains(&i);
                self.paint_item(ui, &item, rect, sel, resp.hovered(), textures);
                if resp.double_clicked() {
                    picked = Some(Act::Open(i));
                } else if resp.clicked() {
                    if ctx.input(|i| i.modifiers.command) {
                        if !self.selected.remove(&i) {
                            self.selected.insert(i);
                        }
                    } else {
                        self.selected = HashSet::from([i]);
                    }
                }
                if resp.secondary_clicked() && !sel {
                    self.selected = HashSet::from([i]);
                }
                if let Some(a) = context_menu(&resp, || item_menu(i, &item, s)) {
                    picked = Some(a);
                }
            }
        }
        self.keys(&ctx);
        if let Some(a) = picked {
            self.act(a, s, &ctx);
        }

        if let Some((msg, at)) = &self.message {
            if at.elapsed() < Duration::from_secs(5) {
                let r = Rect::from_center_size(
                    pos2(screen.center().x, screen.bottom() - 90.0),
                    vec2(520.0, 32.0),
                );
                ui.painter()
                    .rect_filled(r, 6.0, Color32::from_black_alpha(180));
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    msg,
                    FontId::proportional(13.0),
                    Color32::WHITE,
                );
                ctx.request_repaint_after(Duration::from_millis(500));
            } else {
                self.message = None;
            }
        }
    }

    fn paint_item(
        &self,
        ui: &egui::Ui,
        item: &Item,
        rect: Rect,
        sel: bool,
        hovered: bool,
        textures: &mut TextureCache,
    ) {
        let p = ui.painter();
        let (fill, edge) = if sel {
            (Some((120, 180, 90)), (170, 210, 200))
        } else if hovered {
            (Some((160, 200, 50)), (190, 220, 120))
        } else {
            (None, (0, 0, 0))
        };
        if let Some((c, c2, a)) = fill {
            p.rect(
                rect.shrink(2.0),
                3.0,
                Color32::from_rgba_unmultiplied(c, c2, 255, a),
                Stroke::new(
                    1.0,
                    Color32::from_rgba_unmultiplied(edge.0, edge.1, 255, edge.2),
                ),
                egui::StrokeKind::Inside,
            );
        }
        let icon = Rect::from_min_size(
            pos2(rect.center().x - ICON / 2.0, rect.top() + 6.0),
            Vec2::splat(ICON),
        );
        draw_item_icon(ui, icon, item, textures);
        // White label with a soft shadow so it reads on any wallpaper.
        let label = Rect::from_min_max(
            pos2(rect.left() + 2.0, icon.bottom() + 3.0),
            pos2(rect.right() - 2.0, rect.bottom()),
        );
        let mut job = egui::text::LayoutJob::simple(
            item.name.clone(),
            FontId::proportional(12.0),
            Color32::WHITE,
            label.width(),
        );
        job.wrap.max_rows = if sel { 4 } else { 2 };
        job.halign = egui::Align::Center;
        let mut shadow = job.clone();
        shadow
            .sections
            .iter_mut()
            .for_each(|s| s.format.color = Color32::from_black_alpha(200));
        let shadow = p.layout_job(shadow);
        let galley = p.layout_job(job);
        p.galley(
            pos2(label.center().x + 1.0, label.top() + 1.0),
            shadow,
            Color32::BLACK,
        );
        p.galley(pos2(label.center().x, label.top()), galley, Color32::WHITE);
    }

    fn keys(&mut self, ctx: &egui::Context) {
        let (enter, del, f5, all) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Delete)
                    || (i.modifiers.command && i.key_pressed(egui::Key::Backspace)),
                i.key_pressed(egui::Key::F5),
                i.modifiers.command && i.key_pressed(egui::Key::A),
            )
        });
        if enter {
            let items: Vec<Item> = self
                .selected
                .iter()
                .filter_map(|&i| self.items.get(i).cloned())
                .collect();
            for it in items.iter().take(16) {
                self.open(it);
            }
        }
        if del {
            self.trash_selected(ctx);
        }
        if f5 {
            self.reload();
        }
        if all {
            self.selected = (0..self.items.len()).collect();
        }
    }

    fn trash_selected(&mut self, ctx: &egui::Context) {
        let paths = self.selected_paths();
        if paths.is_empty() {
            return;
        }
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = trash::delete_all(&paths);
            ctx.request_repaint();
        });
        self.selected.clear();
    }

    fn act(&mut self, a: Act, s: &mut Settings, ctx: &egui::Context) {
        match a {
            Act::Open(i) => {
                if let Some(item) = self.items.get(i).cloned() {
                    self.open(&item);
                }
            }
            Act::Reveal(p) => {
                let _ = launch::reveal(&p);
            }
            Act::Wallpaper(w) => s.wallpaper = w,
            Act::Pin(p) => {
                if !s.pinned.contains(&p) {
                    s.pinned.push(p);
                }
            }
            Act::Trash => self.trash_selected(ctx),
            Act::ToggleIcons => s.show_desktop_icons = !s.show_desktop_icons,
            Act::Refresh => self.reload(),
            Act::NewFolder => {
                if let Some(d) = dirs::desktop_dir() {
                    let base = d.join("New folder");
                    let p = if base.exists() {
                        shell_core::copy::unique_name(&base, &Default::default())
                    } else {
                        base
                    };
                    let _ = std::fs::create_dir(p);
                }
            }
            Act::OpenDesktopFolder => {
                let _ = apps::explore(dirs::desktop_dir().as_deref());
            }
        }
        settings::save(s);
    }

    fn paint_wallpaper(&self, p: &egui::Painter, screen: Rect) {
        match &self.wallpaper {
            Some(t) => {
                // "Fill": cover the screen, cropping the overflow.
                let size = t.resolution_vec2();
                let scale = (screen.width() / size.x).max(screen.height() / size.y);
                let shown = screen.size() / (size * scale);
                let uv = Rect::from_center_size(pos2(0.5, 0.5), shown);
                p.image(t.id(), screen, uv, Color32::WHITE);
            }
            None => default_wallpaper(p, screen),
        }
    }
}

fn item_menu(i: usize, item: &Item, s: &Settings) -> Menu<Act> {
    let mut m = Menu::new().default_item("Open", Act::Open(i));
    if let Some(p) = item.path() {
        let p = p.to_path_buf();
        let pinnable = matches!(item.kind, Kind::App | Kind::Executable | Kind::Shortcut)
            && !s.pinned.contains(&p);
        m = m
            .item("Open file location", Act::Reveal(p.clone()))
            .item_if(
                item.kind == Kind::Image,
                "Set as desktop background",
                Act::Wallpaper(Some(p.clone())),
            )
            .item_if(pinnable, "Pin to taskbar", Act::Pin(p))
            .separator()
            .item(
                if cfg!(windows) {
                    "Delete"
                } else {
                    "Move to Trash"
                },
                Act::Trash,
            );
    }
    m
}

/// A deep blue gradient with soft diagonal light, in the spirit of Windows 7.
fn default_wallpaper(p: &egui::Painter, r: Rect) {
    shell_ui::icons::gradient(
        p,
        r,
        Color32::from_rgb(18, 84, 160),
        Color32::from_rgb(6, 32, 78),
    );
    for (i, (w, a)) in [(0.55, 26u8), (0.35, 20), (0.22, 16)].iter().enumerate() {
        let x0 = r.left() + r.width() * (0.18 + 0.2 * i as f32);
        let pts = vec![
            pos2(x0, r.bottom()),
            pos2(x0 + r.width() * w * 0.25, r.bottom()),
            pos2(x0 + r.width() * (0.45 + *w), r.top()),
            pos2(x0 + r.width() * (0.35 + *w), r.top()),
        ];
        p.add(egui::Shape::convex_polygon(
            pts,
            Color32::from_rgba_unmultiplied(160, 220, 255, *a),
            Stroke::NONE,
        ));
    }
    p.circle_filled(
        pos2(r.center().x, r.center().y - r.height() * 0.05),
        r.height() * 0.28,
        Color32::from_rgba_unmultiplied(120, 200, 255, 14),
    );
}

fn draw_item_icon(ui: &egui::Ui, rect: Rect, item: &Item, textures: &mut TextureCache) {
    let px = ((rect.width() * ui.ctx().pixels_per_point()) as u32)
        .next_power_of_two()
        .clamp(32, 256);
    let tex = match &item.target {
        Target::Path(p) if item.kind == Kind::Image => textures.get(p, px, Source::Thumbnail),
        Target::Path(p) => textures.get(p, px, Source::Icon),
        _ => None,
    };
    match tex {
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
        None => match item.target {
            Target::Computer => computer_glyph(ui.painter(), rect),
            Target::RecycleBin => bin_glyph(ui.painter(), rect),
            _ => shell_ui::icons::paint_kind(ui.painter(), rect, item.kind, &item.ext),
        },
    }
}

fn computer_glyph(p: &egui::Painter, r: Rect) {
    let screen = Rect::from_min_max(
        pos2(r.left() + r.width() * 0.08, r.top() + r.height() * 0.12),
        pos2(r.right() - r.width() * 0.08, r.top() + r.height() * 0.7),
    );
    p.rect(
        screen,
        3.0,
        Color32::from_rgb(30, 40, 55),
        Stroke::new(1.0, Color32::from_gray(200)),
        egui::StrokeKind::Inside,
    );
    shell_ui::icons::gradient(
        p,
        screen.shrink(3.0),
        Color32::from_rgb(70, 160, 240),
        Color32::from_rgb(20, 80, 170),
    );
    let stand = Rect::from_min_max(
        pos2(r.center().x - r.width() * 0.08, screen.bottom()),
        pos2(r.center().x + r.width() * 0.08, r.top() + r.height() * 0.82),
    );
    p.rect_filled(stand, 0.0, Color32::from_gray(170));
    p.rect_filled(
        Rect::from_center_size(
            pos2(r.center().x, r.top() + r.height() * 0.85),
            vec2(r.width() * 0.5, r.height() * 0.07),
        ),
        2.0,
        Color32::from_gray(200),
    );
}

/// A wastebasket, for the Recycle Bin / Trash.
pub fn bin_glyph(p: &egui::Painter, r: Rect) {
    let body = Rect::from_min_max(
        pos2(r.left() + r.width() * 0.22, r.top() + r.height() * 0.22),
        pos2(r.right() - r.width() * 0.22, r.bottom() - r.height() * 0.06),
    );
    p.rect(
        body,
        4.0,
        Color32::from_rgba_unmultiplied(220, 235, 250, 220),
        Stroke::new(1.0, Color32::from_gray(150)),
        egui::StrokeKind::Inside,
    );
    p.rect_filled(
        Rect::from_min_max(
            pos2(body.left() - 3.0, body.top() - 5.0),
            pos2(body.right() + 3.0, body.top()),
        ),
        2.0,
        Color32::from_gray(190),
    );
    for i in 1..4 {
        let x = body.left() + body.width() * i as f32 / 4.0;
        p.line_segment(
            [pos2(x, body.top() + 5.0), pos2(x, body.bottom() - 5.0)],
            Stroke::new(1.0, Color32::from_gray(160)),
        );
    }
}
