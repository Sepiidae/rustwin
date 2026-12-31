//! The Disk Usage window: a folder tree with sizes and inode counts, the
//! file types that take the most room, and a treemap or sunburst of the
//! folder being looked at.

use crate::fmt;
use crate::scan::{self, ExtStat, Kind, Metric, Node, Scan};
use crate::sunburst::{self, Hit};
use crate::treemap::{self, mix};
use crate::volume::{self, Usage};
use eframe::egui::{self, Align, Color32, Layout, Rect, RichText, Sense, Vec2, pos2, vec2};
use shell_ui::devshot::DevShot;
use shell_ui::menu::{Menu, MenuBar, Shortcut};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

const ROW_H: f32 = 20.0;
const TEXT: Color32 = Color32::from_rgb(20, 20, 20);
const MUTED: Color32 = Color32::from_rgb(100, 110, 125);
const DANGER: Color32 = Color32::from_rgb(176, 48, 40);
const FOLDER: Color32 = Color32::from_rgb(232, 190, 84);
/// File types outside the biggest few, and folders too small to split.
const OTHER: Color32 = Color32::from_gray(150);
const LINK: Color32 = Color32::from_gray(205);

/// Colours for the file types that take the most room, biggest first.
const EXT_COLORS: [Color32; 14] = [
    Color32::from_rgb(70, 90, 230),
    Color32::from_rgb(230, 70, 70),
    Color32::from_rgb(70, 200, 80),
    Color32::from_rgb(40, 200, 220),
    Color32::from_rgb(220, 60, 220),
    Color32::from_rgb(235, 210, 40),
    Color32::from_rgb(245, 140, 40),
    Color32::from_rgb(140, 80, 220),
    Color32::from_rgb(30, 160, 140),
    Color32::from_rgb(210, 120, 160),
    Color32::from_rgb(150, 195, 60),
    Color32::from_rgb(100, 170, 250),
    Color32::from_rgb(180, 110, 60),
    Color32::from_rgb(120, 140, 170),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Treemap,
    Sunburst,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Col {
    Name,
    Share,
    Size,
    Items,
    Files,
    Folders,
    Changed,
}

impl Col {
    fn label(self) -> &'static str {
        match self {
            Col::Name => "Name",
            Col::Share => "% of Folder",
            Col::Size => "Size",
            Col::Items => "Items",
            Col::Files => "Files",
            Col::Folders => "Folders",
            Col::Changed => "Last Change",
        }
    }
    fn width(self) -> f32 {
        match self {
            Col::Name => 0.0,
            Col::Share => 116.0,
            Col::Size => 74.0,
            Col::Items => 70.0,
            Col::Files => 66.0,
            Col::Folders => 60.0,
            Col::Changed => 128.0,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Cmd {
    Close,
    Rescan,
    Stop,
    FocusPath,
    ScanPath(PathBuf),
    View(View),
    Metric(Metric),
    ZoomOut,
    ZoomIn(Vec<u32>),
    Open(Vec<u32>),
    Reveal(Vec<u32>),
    CopyPath(Vec<u32>),
    Trash(Vec<u32>),
    /// Menu-bar versions, acting on the selection.
    OpenSel,
    RevealSel,
    CopySel,
    TrashSel,
}

struct Ext {
    stat: ExtStat,
    color: Color32,
    desc: String,
}

/// What the cached tree rows were built for: tree, folding and sort.
type RowKey = (u64, u64, Col, bool);

#[derive(Clone)]
struct Row {
    path: Vec<u32>,
    depth: u16,
}

/// What a cached layout was built for.
#[derive(Clone, PartialEq)]
struct Key {
    generation: u64,
    colors: u64,
    zoom: Vec<u32>,
    metric: Metric,
    size: (i32, i32),
}

enum Graph {
    Treemap(treemap::Layout),
    Sunburst(sunburst::Layout),
}

pub struct DiskUsage {
    tree: Option<Node>,
    root: PathBuf,
    scan: Option<Scan>,
    scanned_in: Option<Duration>,
    unreadable: u64,
    demo: bool,
    path_text: String,
    usage: Option<Usage>,
    /// Bumped whenever the tree changes.
    generation: u64,
    zoom: Vec<u32>,
    sel: Option<Vec<u32>>,
    hover: Option<Vec<u32>>,
    /// What the graph's right-click menu is about.
    menu_target: Option<Vec<u32>>,
    expanded: HashSet<Vec<u32>>,
    expanded_gen: u64,
    sort: (Col, bool),
    rows: Option<(RowKey, Rc<[Row]>)>,
    scroll_to_sel: bool,
    metric: Metric,
    view: View,
    exts: Vec<Ext>,
    ext_colors: HashMap<String, Color32>,
    colors_gen: u64,
    exts_at: Instant,
    ext_sel: Option<String>,
    graph: Option<(Key, View, Graph)>,
    graph_at: Instant,
    confirm: Option<Vec<u32>>,
    notice: Option<(String, Instant)>,
    menubar: Option<MenuBar<Cmd>>,
    shot: DevShot,
    cmds: Vec<Cmd>,
}

impl DiskUsage {
    pub fn new(cc: &eframe::CreationContext) -> Self {
        let ctx = cc.egui_ctx.clone();
        crate::theme::apply(&ctx);
        let metric = match std::env::var("RUSTWIN_METRIC").as_deref() {
            Ok("items") => Metric::Items,
            _ => Metric::Size,
        };
        let mut app = Self {
            tree: None,
            root: PathBuf::new(),
            scan: None,
            scanned_in: None,
            unreadable: 0,
            demo: shell_ui::look::demo(),
            path_text: String::new(),
            usage: None,
            generation: 0,
            zoom: Vec::new(),
            sel: None,
            hover: None,
            menu_target: None,
            expanded: HashSet::new(),
            expanded_gen: 0,
            sort: (metric_col(metric), true),
            rows: None,
            scroll_to_sel: false,
            metric,
            view: match std::env::var("RUSTWIN_VIEW").as_deref() {
                Ok("sunburst") => View::Sunburst,
                _ => View::Treemap,
            },
            exts: Vec::new(),
            ext_colors: HashMap::new(),
            colors_gen: 0,
            exts_at: Instant::now(),
            ext_sel: None,
            graph: None,
            graph_at: Instant::now(),
            confirm: None,
            notice: None,
            menubar: MenuBar::install(&ctx, menus()),
            shot: DevShot::from_env(),
            cmds: Vec::new(),
        };
        if app.demo {
            app.load_demo();
        } else {
            let start = std::env::args_os()
                .skip(1)
                .map(PathBuf::from)
                .find(|a| !a.to_string_lossy().starts_with("-psn"))
                .or_else(dirs::home_dir)
                .unwrap_or_else(|| PathBuf::from("/"));
            app.start(&ctx, start);
        }
        app
    }

    fn load_demo(&mut self) {
        let t = crate::demo::tree();
        self.root = PathBuf::from(&*t.name);
        self.path_text = t.name.to_string();
        self.tree = Some(t);
        self.usage = Some(volume::demo());
        self.scanned_in = Some(Duration::from_millis(2400));
        self.reset_view();
        // Show a couple of levels, as after a little browsing.
        if let Some(t) = &self.tree {
            let biggest = biggest_child(t, self.metric);
            if let Some(i) = biggest {
                self.expanded.insert(vec![i]);
                let b = &t.children[i as usize];
                if let Some(j) = biggest_child(b, self.metric) {
                    self.sel = Some(vec![i, j]);
                }
            }
        }
        self.refresh_exts();
    }

    fn reset_view(&mut self) {
        self.zoom.clear();
        self.sel = None;
        self.hover = None;
        self.expanded = HashSet::from([Vec::new()]);
        self.expanded_gen += 1;
        self.ext_sel = None;
        self.generation += 1;
    }

    fn start(&mut self, ctx: &egui::Context, path: PathBuf) {
        if let Some(s) = self.scan.take() {
            s.cancel();
        }
        let path = expand_home(&path);
        #[cfg(unix)]
        let path = std::fs::canonicalize(&path).unwrap_or(path);
        self.root = path.clone();
        self.path_text = path.display().to_string();
        self.tree = None;
        self.exts.clear();
        self.ext_colors.clear();
        self.unreadable = 0;
        self.scanned_in = None;
        self.usage = volume::usage(&path);
        self.reset_view();
        let wake = ctx.clone();
        self.scan = Some(Scan::start(path, move || wake.request_repaint()));
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Some(s) = &self.scan else { return };
        if s.poll(&mut self.tree) {
            self.generation += 1;
        }
        if s.done() {
            s.poll(&mut self.tree);
            self.generation += 1;
            self.scanned_in = Some(s.started.elapsed());
            self.unreadable = s.progress.unreadable();
            self.scan = None;
            self.usage = volume::usage(&self.root);
            self.refresh_exts();
        } else {
            if self.exts_at.elapsed() > Duration::from_secs(1) {
                self.refresh_exts();
            }
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn refresh_exts(&mut self) {
        self.exts_at = Instant::now();
        let Some(t) = &self.tree else { return };
        let stats = scan::extensions(t);
        self.ext_colors.clear();
        self.exts = stats
            .into_iter()
            .enumerate()
            .map(|(i, stat)| {
                let color = EXT_COLORS.get(i).copied().unwrap_or(OTHER);
                if i < EXT_COLORS.len() {
                    self.ext_colors.insert(stat.ext.clone(), color);
                }
                let desc = if stat.ext.is_empty() {
                    "File".to_string()
                } else {
                    shell_core::filekind::type_label(Path::new(&format!("x.{}", stat.ext)), false)
                };
                Ext { stat, color, desc }
            })
            .collect();
        self.colors_gen += 1;
    }

    fn color_of(&self, n: &Node) -> Color32 {
        match n.kind {
            Kind::File => n
                .ext()
                .and_then(|e| self.ext_colors.get(&e).copied())
                .or_else(|| {
                    self.ext_colors
                        .get("")
                        .copied()
                        .filter(|_| n.ext().is_none())
                })
                .unwrap_or(OTHER),
            Kind::Dir => OTHER,
            Kind::Link => LINK,
        }
    }

    fn node(&self, path: &[u32]) -> Option<&Node> {
        self.tree.as_ref()?.get(path)
    }

    fn full_path(&self, path: &[u32]) -> PathBuf {
        let mut p = self.root.clone();
        let Some(mut n) = self.tree.as_ref() else {
            return p;
        };
        for &i in path {
            let Some(c) = n.children.get(i as usize) else {
                break;
            };
            n = c;
            p.push(&*n.name);
        }
        p
    }

    fn scanning(&self) -> bool {
        self.scan.is_some()
    }

    /// Selects `path` and shows it in the tree.
    fn select(&mut self, path: Vec<u32>) {
        for k in 0..path.len() {
            self.expanded.insert(path[..k].to_vec());
        }
        self.expanded_gen += 1;
        self.sel = Some(path);
        self.scroll_to_sel = true;
    }

    fn run(&mut self, ctx: &egui::Context, cmd: Cmd) {
        let sel = || self.sel.clone();
        let cmd = match cmd {
            Cmd::OpenSel => sel().map(Cmd::Open),
            Cmd::RevealSel => sel().map(Cmd::Reveal),
            Cmd::CopySel => sel().map(Cmd::CopyPath),
            Cmd::TrashSel => sel().map(Cmd::Trash),
            c => Some(c),
        };
        let Some(cmd) = cmd else { return };
        match cmd {
            Cmd::Close => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Cmd::Rescan => {
                if self.demo {
                    self.load_demo();
                } else {
                    self.start(ctx, self.root.clone());
                }
            }
            Cmd::Stop => {
                if let Some(s) = &self.scan {
                    s.cancel();
                }
            }
            Cmd::FocusPath => ctx.memory_mut(|m| m.request_focus(path_id())),
            Cmd::ScanPath(p) => self.start(ctx, p),
            Cmd::View(v) => self.view = v,
            Cmd::Metric(m) => self.set_metric(m),
            Cmd::ZoomOut => {
                self.zoom.pop();
            }
            Cmd::ZoomIn(p) => {
                if self.node(&p).is_some_and(|n| n.is_dir()) {
                    self.zoom = p;
                }
            }
            Cmd::Open(p) => {
                let _ = shell_core::launch::open(&self.full_path(&p));
            }
            Cmd::Reveal(p) => {
                let _ = shell_core::launch::reveal(&self.full_path(&p));
            }
            Cmd::CopyPath(p) => ctx.copy_text(self.full_path(&p).display().to_string()),
            Cmd::Trash(p) => {
                if !p.is_empty() && !self.scanning() && !self.demo {
                    self.confirm = Some(p);
                }
            }
            Cmd::OpenSel | Cmd::RevealSel | Cmd::CopySel | Cmd::TrashSel => {}
        }
    }

    fn set_metric(&mut self, m: Metric) {
        if self.metric != m {
            if self.sort.0 == metric_col(self.metric) || self.sort.0 == Col::Share {
                self.sort = (metric_col(m), true);
            }
            self.metric = m;
        }
    }

    fn trash(&mut self, path: Vec<u32>) {
        let full = self.full_path(&path);
        let name = full
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match trash::delete(&full) {
            Ok(()) => {
                if let Some(t) = &mut self.tree {
                    t.remove(&path);
                }
                self.generation += 1;
                self.sel = None;
                self.refresh_exts();
                self.usage = volume::usage(&self.root);
                self.notice = Some((
                    format!("Moved “{name}” to the {}.", trash_name()),
                    Instant::now(),
                ));
            }
            Err(e) => {
                self.notice = Some((format!("Couldn't move “{name}”: {e}"), Instant::now()));
            }
        }
    }

    // ------------------------------------------------------------ menus

    fn menu_bar(&mut self) {
        let Some(bar) = self.menubar.take() else {
            return;
        };
        self.cmds.extend(bar.take());
        let has_sel = self.sel.is_some();
        let can_trash = has_sel
            && !self.scanning()
            && !self.demo
            && self.sel.as_ref().is_some_and(|s| !s.is_empty());
        bar.update(|c| match c {
            Cmd::Stop => (self.scanning(), false),
            Cmd::View(v) => (true, self.view == *v),
            Cmd::Metric(m) => (true, self.metric == *m),
            Cmd::ZoomOut => (!self.zoom.is_empty(), false),
            Cmd::OpenSel | Cmd::RevealSel | Cmd::CopySel => (has_sel, false),
            Cmd::TrashSel => (can_trash, false),
            _ => (true, false),
        });
        self.menubar = Some(bar);
    }

    /// The in-window menu bar, where there's no system one (Windows, Linux).
    fn window_menus(&mut self, ui: &mut egui::Ui) {
        if self.menubar.is_some() {
            return;
        }
        egui::Panel::top("menus").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                for (title, menu) in menus() {
                    ui.menu_button(title, |ui| {
                        if let Some(c) = shell_ui::menu::show_egui(ui, &menu) {
                            self.cmds.push(c);
                        }
                    });
                }
            });
        });
    }

    fn item_menu(&self, path: &[u32]) -> Menu<Cmd> {
        let p = path.to_vec();
        let is_dir = self.node(path).is_some_and(|n| n.is_dir());
        let can_trash = !path.is_empty() && !self.scanning() && !self.demo;
        Menu::new()
            .default_item("Open", Cmd::Open(p.clone()))
            .item(reveal_name(), Cmd::Reveal(p.clone()))
            .separator()
            .item_if(
                is_dir && self.zoom != path,
                "Zoom In",
                Cmd::ZoomIn(p.clone()),
            )
            .item_enabled("Zoom Out", !self.zoom.is_empty(), Cmd::ZoomOut)
            .item("Copy Path", Cmd::CopyPath(p.clone()))
            .separator()
            .item_enabled(
                format!("Move to {}…", trash_name()),
                can_trash,
                Cmd::Trash(p),
            )
    }

    fn keys(&mut self, ctx: &egui::Context) {
        if self.confirm.is_some() || ctx.egui_wants_keyboard_input() {
            return;
        }
        // Where there's no system menu bar, its shortcuts are handled here.
        if self.menubar.is_none() {
            let cmd = |k| ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, k));
            if cmd(egui::Key::R) {
                self.cmds.push(Cmd::Rescan);
            }
            if cmd(egui::Key::O) {
                self.cmds.push(Cmd::FocusPath);
            }
            if cmd(egui::Key::W) {
                self.cmds.push(Cmd::Close);
            }
            if cmd(egui::Key::Num1) {
                self.cmds.push(Cmd::View(View::Treemap));
            }
            if cmd(egui::Key::Num2) {
                self.cmds.push(Cmd::View(View::Sunburst));
            }
            if cmd(egui::Key::ArrowUp) {
                self.cmds.push(Cmd::ZoomOut);
            }
            let copy = egui::Modifiers::COMMAND | egui::Modifiers::ALT;
            if ctx.input_mut(|i| i.consume_key(copy, egui::Key::C)) {
                self.cmds.push(Cmd::CopySel);
            }
        }
        let pressed = |k| ctx.input(|i| i.key_pressed(k) && i.modifiers.is_none());
        if pressed(egui::Key::Backspace) {
            self.cmds.push(Cmd::ZoomOut);
        }
        if pressed(egui::Key::Delete) {
            self.cmds.push(Cmd::TrashSel);
        }
        if pressed(egui::Key::Escape) {
            self.sel = None;
        }
        if pressed(egui::Key::Enter)
            && let Some(s) = self.sel.clone()
        {
            self.cmds.push(Cmd::ZoomIn(s));
        }
        // Arrow keys move through the tree; ← and → fold and unfold.
        let rows = self.rows();
        let at = self
            .sel
            .as_ref()
            .and_then(|s| rows.iter().position(|r| &r.path == s));
        let step = if pressed(egui::Key::ArrowDown) {
            1
        } else if pressed(egui::Key::ArrowUp) {
            -1
        } else {
            0
        };
        if step != 0 && !rows.is_empty() {
            let i = at.map_or(0, |i| {
                (i as i64 + step).clamp(0, rows.len() as i64 - 1) as usize
            });
            self.sel = Some(rows[i].path.clone());
            self.scroll_to_sel = true;
        }
        if let Some(s) = self.sel.clone() {
            if pressed(egui::Key::ArrowRight) && self.node(&s).is_some_and(|n| n.is_dir()) {
                self.expanded.insert(s);
                self.expanded_gen += 1;
            } else if pressed(egui::Key::ArrowLeft) {
                if self.expanded.remove(&s) {
                    self.expanded_gen += 1;
                } else if let Some((_, parent)) = s.split_last() {
                    self.sel = Some(parent.to_vec());
                    self.scroll_to_sel = true;
                }
            }
        }
    }

    // ------------------------------------------------------------ top bars

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let up = ui
                .add_enabled(!self.zoom.is_empty(), egui::Button::new("⬆"))
                .on_hover_text("Zoom out");
            if up.clicked() {
                self.cmds.push(Cmd::ZoomOut);
            }
            let w = (ui.available_width() - 430.0).max(160.0);
            let te = ui.add(
                egui::TextEdit::singleline(&mut self.path_text)
                    .id(path_id())
                    .desired_width(w)
                    .hint_text("Folder to scan"),
            );
            if te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.cmds
                    .push(Cmd::ScanPath(PathBuf::from(self.path_text.trim())));
            }
            if self.scanning() {
                if ui.button("Stop").clicked() {
                    self.cmds.push(Cmd::Stop);
                }
            } else if ui.button("Scan").clicked() {
                self.cmds
                    .push(Cmd::ScanPath(PathBuf::from(self.path_text.trim())));
            }
            ui.menu_button("Disks ⏷", |ui| {
                for (name, p) in volume::places() {
                    if ui
                        .button(&name)
                        .on_hover_text(p.display().to_string())
                        .clicked()
                    {
                        self.cmds.push(Cmd::ScanPath(p));
                        ui.close();
                    }
                }
            });
            ui.separator();
            let mut m = self.metric;
            ui.selectable_value(&mut m, Metric::Size, "Size")
                .on_hover_text("Measure space on disk");
            ui.selectable_value(&mut m, Metric::Items, "Inodes")
                .on_hover_text("Measure the number of files, folders and links");
            if m != self.metric {
                self.cmds.push(Cmd::Metric(m));
            }
            ui.separator();
            ui.selectable_value(&mut self.view, View::Treemap, "Treemap");
            ui.selectable_value(&mut self.view, View::Sunburst, "Sunburst");
        });
    }

    fn disk_strip(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if let Some(u) = self.usage {
                gauge(ui, u.used as f32 / u.total.max(1) as f32);
                ui.label(
                    RichText::new(format!(
                        "Disk: {} used of {} · {} free",
                        fmt::size(u.used),
                        fmt::size(u.total),
                        fmt::size(u.avail)
                    ))
                    .color(TEXT),
                );
                ui.add_space(10.0);
                match u.inodes {
                    Some((used, total)) => {
                        gauge(ui, used as f32 / total.max(1) as f32);
                        ui.label(
                            RichText::new(format!(
                                "Inodes: {} used of {} ({})",
                                fmt::thousands(used),
                                fmt::thousands(total),
                                fmt::percent(used, total)
                            ))
                            .color(TEXT),
                        );
                    }
                    None => {
                        ui.label(RichText::new("Inodes: no fixed limit on this disk").color(MUTED));
                    }
                }
            }
            if let Some(t) = &self.tree {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} · {} items ({} files, {} folders)",
                            fmt::size(t.size),
                            fmt::thousands(t.items),
                            fmt::thousands(t.files),
                            fmt::thousands(t.dirs)
                        ))
                        .color(MUTED),
                    );
                    // Clones (APFS, Btrfs, ReFS) share blocks, but each copy
                    // reports them all, as `du` shows: say so rather than
                    // leave a total bigger than the disk unexplained.
                    if self.usage.is_some_and(|u| t.size > u.used) {
                        ui.label(RichText::new("ⓘ").color(MUTED)).on_hover_text(
                            "This is more than the disk has used: some files are clones that \
                             share space on disk, and each copy counts it in full (as du does).",
                        );
                    }
                });
            }
        });
    }

    // ------------------------------------------------------------ tree list

    fn rows(&mut self) -> Rc<[Row]> {
        let key = (self.generation, self.expanded_gen, self.sort.0, self.sort.1);
        if let Some((k, rows)) = &self.rows
            && *k == key
        {
            return rows.clone();
        }
        let mut out = Vec::new();
        if let Some(t) = &self.tree {
            self.add_rows(t, &mut Vec::new(), 0, &mut out);
        }
        let rows: Rc<[Row]> = out.into();
        self.rows = Some((key, rows.clone()));
        rows
    }

    fn add_rows(&self, n: &Node, path: &mut Vec<u32>, depth: u16, out: &mut Vec<Row>) {
        out.push(Row {
            path: path.clone(),
            depth,
        });
        if !self.expanded.contains(path) {
            return;
        }
        let mut kids: Vec<u32> = (0..n.children.len() as u32)
            .filter(|&i| !n.children[i as usize].deleted)
            .collect();
        let (col, desc) = self.sort;
        let metric = self.metric;
        kids.sort_by(|&a, &b| {
            let (a, b) = (&n.children[a as usize], &n.children[b as usize]);
            let o = match col {
                Col::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                Col::Share => metric.of(a).cmp(&metric.of(b)),
                Col::Size => a.size.cmp(&b.size),
                Col::Items => a.items.cmp(&b.items),
                Col::Files => a.files.cmp(&b.files),
                Col::Folders => a.dirs.cmp(&b.dirs),
                Col::Changed => a.modified.cmp(&b.modified),
            };
            let o = if desc { o.reverse() } else { o };
            o.then_with(|| a.name.cmp(&b.name))
        });
        for i in kids {
            path.push(i);
            self.add_rows(&n.children[i as usize], path, depth + 1, out);
            path.pop();
        }
    }

    fn tree_list(&mut self, ui: &mut egui::Ui) {
        let rows = self.rows();
        let w = ui.available_width() - 12.0;
        let fixed = [
            Col::Share,
            Col::Size,
            Col::Items,
            Col::Files,
            Col::Folders,
            Col::Changed,
        ];
        let name_w = (w - fixed.iter().map(|c| c.width()).sum::<f32>()).max(150.0);
        let cols: Vec<(&str, f32, bool)> = std::iter::once((Col::Name.label(), name_w, false))
            .chain(fixed.iter().map(|c| (c.label(), c.width(), true)))
            .collect();
        let all: Vec<Col> = std::iter::once(Col::Name).chain(fixed).collect();
        let arrow = all
            .iter()
            .position(|c| *c == self.sort.0)
            .map(|i| (i, self.sort.1));
        if let Some(i) = header(ui, &cols, arrow) {
            let c = all[i];
            self.sort = if self.sort.0 == c {
                (c, !self.sort.1)
            } else {
                (c, c != Col::Name)
            };
            return;
        }
        let scroll_to = if self.scroll_to_sel {
            self.sel
                .as_ref()
                .and_then(|s| rows.iter().position(|r| &r.path == s))
        } else {
            None
        };
        self.scroll_to_sel = false;
        let mut area = egui::ScrollArea::vertical()
            .id_salt("tree")
            .auto_shrink(false);
        if let Some(i) = scroll_to {
            let view = ui.available_height();
            let off = ui
                .ctx()
                .data(|d| d.get_temp::<f32>(egui::Id::unique("tree-scroll")))
                .unwrap_or(0.0);
            let y = i as f32 * ROW_H;
            if y < off || y + ROW_H > off + view {
                area = area.vertical_scroll_offset((y - view / 2.0).max(0.0));
            }
        }
        let mut clicked = None;
        let mut toggled = None;
        let mut zoom = None;
        let mut picked = None;
        let out = area.show_rows(ui, ROW_H, rows.len(), |ui, range| {
            let Some(tree) = &self.tree else { return };
            for row in &rows[range] {
                let Some(n) = tree.get(&row.path) else {
                    continue;
                };
                let parent = row
                    .path
                    .split_last()
                    .and_then(|(_, p)| tree.get(p))
                    .unwrap_or(n);
                let (rect, resp) = ui.allocate_exact_size(vec2(w, ROW_H), Sense::click());
                let selected = self.sel.as_ref() == Some(&row.path);
                row_bg(ui, rect, selected, resp.hovered());
                let p = ui.painter();
                let x0 = rect.left() + 4.0 + row.depth as f32 * 14.0;
                let foldable = n.is_dir() && n.children.iter().any(|c| !c.deleted);
                let open = self.expanded.contains(&row.path);
                if foldable {
                    p.text(
                        pos2(x0 + 5.0, rect.center().y),
                        egui::Align2::CENTER_CENTER,
                        if open { "⏷" } else { "⏵" },
                        egui::FontId::proportional(10.0),
                        MUTED,
                    );
                }
                let sw = Rect::from_center_size(pos2(x0 + 20.0, rect.center().y), vec2(12.0, 10.0));
                let swatch = if n.is_dir() { FOLDER } else { self.color_of(n) };
                p.rect_filled(sw, 2.0, swatch);
                let mut label = n.name.to_string();
                if n.unreadable {
                    label.push_str("  (no access)");
                }
                let nx = x0 + 30.0;
                cell(
                    ui,
                    rect,
                    nx,
                    rect.left() + name_w - nx - 4.0,
                    &label,
                    false,
                    if n.unreadable { MUTED } else { TEXT },
                );
                let mut x = rect.left() + name_w;
                for c in fixed {
                    let cw = c.width();
                    match c {
                        Col::Share => {
                            let whole = self.metric.of(parent);
                            let frac = if whole == 0 {
                                0.0
                            } else {
                                self.metric.of(n) as f32 / whole as f32
                            };
                            let bar = Rect::from_min_size(
                                pos2(x + 6.0, rect.center().y - 5.0),
                                vec2(54.0, 10.0),
                            );
                            p.rect_filled(bar, 1.0, Color32::from_gray(230));
                            let mut fill = bar;
                            fill.set_width(bar.width() * frac.clamp(0.0, 1.0));
                            p.rect_filled(fill, 1.0, share_color(row.depth));
                            cell(
                                ui,
                                rect,
                                x + 62.0,
                                cw - 68.0,
                                &fmt::percent(self.metric.of(n), whole),
                                true,
                                TEXT,
                            );
                        }
                        Col::Size => {
                            cell(ui, rect, x + 4.0, cw - 10.0, &fmt::size(n.size), true, TEXT)
                        }
                        Col::Items => cell(
                            ui,
                            rect,
                            x + 4.0,
                            cw - 10.0,
                            &fmt::thousands(n.items),
                            true,
                            TEXT,
                        ),
                        Col::Files => cell(
                            ui,
                            rect,
                            x + 4.0,
                            cw - 10.0,
                            &fmt::thousands(n.files),
                            true,
                            TEXT,
                        ),
                        Col::Folders => {
                            let t = if n.is_dir() {
                                fmt::thousands(n.dirs)
                            } else {
                                String::new()
                            };
                            cell(ui, rect, x + 4.0, cw - 10.0, &t, true, TEXT)
                        }
                        Col::Changed => cell(
                            ui,
                            rect,
                            x + 6.0,
                            cw - 10.0,
                            &fmt::date(n.modified),
                            false,
                            TEXT,
                        ),
                        Col::Name => {}
                    }
                    x += cw;
                }
                let on_arrow = resp
                    .interact_pointer_pos()
                    .is_some_and(|pt| pt.x < x0 + 12.0);
                if resp.clicked() {
                    if foldable && on_arrow {
                        toggled = Some(row.path.clone());
                    } else {
                        clicked = Some(row.path.clone());
                    }
                }
                if resp.double_clicked() && foldable && !on_arrow {
                    toggled = Some(row.path.clone());
                }
                if resp.secondary_clicked() {
                    clicked = Some(row.path.clone());
                }
                if resp.hovered() {
                    zoom = Some(row.path.clone());
                }
                if let Some(c) = shell_ui::menu::context_menu(&resp, || self.item_menu(&row.path)) {
                    picked = Some(c);
                }
            }
        });
        ui.ctx().data_mut(|d| {
            d.insert_temp(
                egui::Id::unique("tree-scroll"),
                out.state.clamped_offset().y,
            )
        });
        if let Some(p) = clicked {
            self.sel = Some(p);
        }
        if let Some(p) = toggled {
            if !self.expanded.remove(&p) {
                self.expanded.insert(p);
            }
            self.expanded_gen += 1;
        }
        if let Some(p) = zoom {
            self.hover = Some(p);
        }
        if let Some(c) = picked {
            self.cmds.push(c);
        }
    }

    // ------------------------------------------------------------ file types

    fn types(&mut self, ui: &mut egui::Ui) {
        let w = ui.available_width() - 12.0;
        let fixed = [70.0, 50.0, 64.0];
        let first = 92.0;
        let desc_w = (w - first - fixed.iter().sum::<f32>()).max(60.0);
        let pct_label = match self.metric {
            Metric::Size => "% Size",
            Metric::Items => "% Files",
        };
        header(
            ui,
            &[
                ("Extension", first, false),
                ("Description", desc_w, false),
                ("Size", fixed[0], true),
                (pct_label, fixed[1], true),
                ("Files", fixed[2], true),
            ],
            None,
        );
        let Some(t) = &self.tree else { return };
        let (total_size, total_files) = (t.size, t.files);
        let mut toggled = None;
        egui::ScrollArea::vertical()
            .id_salt("types")
            .auto_shrink(false)
            .show_rows(ui, ROW_H, self.exts.len(), |ui, range| {
                for e in &self.exts[range] {
                    let (rect, resp) = ui.allocate_exact_size(vec2(w, ROW_H), Sense::click());
                    let selected = self.ext_sel.as_ref() == Some(&e.stat.ext);
                    row_bg(ui, rect, selected, resp.hovered());
                    let sw = Rect::from_center_size(
                        pos2(rect.left() + 12.0, rect.center().y),
                        vec2(12.0, 12.0),
                    );
                    let p = ui.painter();
                    p.rect_filled(sw, 2.0, e.color);
                    p.rect_stroke(
                        sw,
                        2.0,
                        egui::Stroke::new(1.0, mix(e.color, Color32::BLACK, 0.3)),
                        egui::StrokeKind::Inside,
                    );
                    let name = if e.stat.ext.is_empty() {
                        "(none)".to_string()
                    } else {
                        format!(".{}", e.stat.ext)
                    };
                    let mut x = rect.left();
                    cell(ui, rect, x + 24.0, first - 28.0, &name, false, TEXT);
                    x += first;
                    cell(ui, rect, x + 4.0, desc_w - 8.0, &e.desc, false, MUTED);
                    x += desc_w;
                    cell(
                        ui,
                        rect,
                        x + 4.0,
                        fixed[0] - 10.0,
                        &fmt::size(e.stat.size),
                        true,
                        TEXT,
                    );
                    x += fixed[0];
                    let pct = match self.metric {
                        Metric::Size => fmt::percent(e.stat.size, total_size),
                        Metric::Items => fmt::percent(e.stat.files, total_files),
                    };
                    cell(ui, rect, x + 4.0, fixed[1] - 10.0, &pct, true, TEXT);
                    x += fixed[1];
                    cell(
                        ui,
                        rect,
                        x + 4.0,
                        fixed[2] - 10.0,
                        &fmt::thousands(e.stat.files),
                        true,
                        TEXT,
                    );
                    if resp.clicked() {
                        toggled = Some(e.stat.ext.clone());
                    }
                    resp.on_hover_text("Click to highlight these files in the graph");
                }
            });
        if let Some(e) = toggled {
            self.ext_sel = if self.ext_sel.as_ref() == Some(&e) {
                None
            } else {
                Some(e)
            };
        }
    }

    // ------------------------------------------------------------ graph

    fn graph(&mut self, ui: &mut egui::Ui) {
        // Breadcrumb: what's shown, and how to get back out.
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!self.zoom.is_empty(), egui::Button::new("⬆ Zoom Out"))
                .clicked()
            {
                self.cmds.push(Cmd::ZoomOut);
            }
            let shown = self.full_path(&self.zoom);
            ui.label(
                RichText::new(shown.display().to_string())
                    .strong()
                    .color(TEXT),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let what = match (self.view, self.metric) {
                    (View::Treemap, Metric::Size) => "Area shows space on disk",
                    (View::Treemap, Metric::Items) => "Area shows the number of items (inodes)",
                    (View::Sunburst, Metric::Size) => "Arc width shows space on disk",
                    (View::Sunburst, Metric::Items) => {
                        "Arc width shows the number of items (inodes)"
                    }
                };
                ui.label(RichText::new(what).color(MUTED));
            });
        });
        let rect = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(rect, Sense::click());
        let painter = ui.painter_at(rect);
        if self.node(&self.zoom).is_none() {
            self.zoom.clear();
        }
        let Some((total_size, total_items)) = self.node(&self.zoom).map(|n| (n.size, n.items))
        else {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                if self.scanning() {
                    "Scanning…"
                } else {
                    "Nothing to show"
                },
                egui::FontId::proportional(16.0),
                MUTED,
            );
            return;
        };
        let key = Key {
            generation: self.generation,
            colors: self.colors_gen,
            zoom: self.zoom.clone(),
            metric: self.metric,
            size: (rect.width() as i32, rect.height() as i32),
        };
        let fresh = match &self.graph {
            Some((k, v, _)) if *v == self.view => {
                *k == key
                    // While scanning, the tree changes constantly: lay out
                    // at most a few times a second.
                    || (self.scanning()
                        && self.graph_at.elapsed() < Duration::from_millis(400)
                        && k.zoom == key.zoom
                        && k.metric == key.metric
                        && k.size == key.size)
            }
            _ => false,
        };
        if !fresh && let Some(node) = self.node(&self.zoom) {
            let g = match self.view {
                View::Treemap => Graph::Treemap(treemap::build(
                    node,
                    &self.zoom,
                    rect.shrink(1.0),
                    self.metric,
                    &|n| self.color_of(n),
                )),
                View::Sunburst => {
                    Graph::Sunburst(sunburst::build(node, &self.zoom, rect, self.metric))
                }
            };
            let view = self.view;
            self.graph = Some((key, view, g));
            self.graph_at = Instant::now();
        }
        let pointer = resp.hover_pos();
        let mut hovered: Option<Vec<u32>> = None;
        let mut center = false;
        let Some((_, _, g)) = &self.graph else { return };
        match g {
            Graph::Treemap(l) => {
                painter.rect_filled(rect, 0.0, Color32::from_gray(60));
                let ext_sel = self.ext_sel.clone();
                let dim = |t: &treemap::Tile| {
                    ext_sel.as_ref().is_some_and(|e| {
                        let n = self.node(l.path(t));
                        n.is_none_or(|n| n.kind != Kind::File || n.ext().unwrap_or_default() != *e)
                    })
                };
                treemap::paint(&painter, l, &dim);
                if let Some(p) = pointer {
                    hovered = l.hit(p).map(|t| l.path(t).to_vec());
                }
                if let Some(h) = &hovered {
                    treemap::highlight(&painter, l, h, false);
                }
                if let Some(s) = &self.sel {
                    // A selection too small to have its own tile: outline
                    // the nearest folder that has one.
                    let mut s = s.as_slice();
                    while l.find(s).is_none() && s.len() > self.zoom.len() {
                        s = &s[..s.len() - 1];
                    }
                    treemap::highlight(&painter, l, s, true);
                }
            }
            Graph::Sunburst(l) => {
                painter.rect_filled(rect, 0.0, Color32::WHITE);
                let ext_sel = self.ext_sel.clone();
                let dim = |s: &sunburst::Seg| {
                    ext_sel.as_ref().is_some_and(|e| {
                        let n = self.node(l.path(s));
                        n.is_none_or(|n| !contains_ext(n, e))
                    })
                };
                sunburst::paint(&painter, l, &dim);
                if let Some(p) = pointer {
                    match l.hit(p) {
                        Some(Hit::Seg(s)) => hovered = Some(l.path(s).to_vec()),
                        Some(Hit::Center) => center = true,
                        None => {}
                    }
                }
                if let Some(h) = &hovered {
                    sunburst::highlight(&painter, l, h, false);
                }
                if let Some(s) = &self.sel {
                    sunburst::highlight(&painter, l, s, true);
                }
                // The middle: the folder's total; click it to zoom out.
                let fill = if center && !self.zoom.is_empty() {
                    Color32::from_rgb(128, 130, 160)
                } else {
                    Color32::from_rgb(110, 112, 145)
                };
                painter.circle_filled(l.center, l.hole - 2.0, fill);
                let (big, unit) = match self.metric {
                    Metric::Size => {
                        let s = fmt::size(total_size);
                        let (n, u) = s.split_once(' ').unwrap_or((&s, ""));
                        (n.to_string(), u.to_string())
                    }
                    Metric::Items => (fmt::thousands(total_items), "items".to_string()),
                };
                let fs = (l.hole * 0.42).clamp(12.0, 44.0);
                painter.text(
                    l.center - vec2(0.0, fs * 0.85),
                    egui::Align2::CENTER_CENTER,
                    "Total",
                    egui::FontId::proportional(fs * 0.36),
                    Color32::WHITE,
                );
                painter.text(
                    l.center,
                    egui::Align2::CENTER_CENTER,
                    big,
                    egui::FontId::proportional(fs),
                    Color32::WHITE,
                );
                painter.text(
                    l.center + vec2(0.0, fs * 0.8),
                    egui::Align2::CENTER_CENTER,
                    unit,
                    egui::FontId::proportional(fs * 0.36),
                    Color32::WHITE,
                );
            }
        }
        if resp.clicked() {
            if let Some(h) = hovered.clone() {
                self.select(h);
            } else if center {
                self.cmds.push(Cmd::ZoomOut);
            }
        }
        if resp.double_clicked()
            && let Some(h) = &hovered
        {
            // One level deeper, toward what was clicked.
            let next = match self.view {
                View::Treemap => h[..(self.zoom.len() + 1).min(h.len())].to_vec(),
                View::Sunburst => {
                    if self.node(h).is_some_and(|n| n.is_dir()) {
                        h.clone()
                    } else {
                        h[..h.len() - 1].to_vec()
                    }
                }
            };
            if next != self.zoom {
                self.cmds.push(Cmd::ZoomIn(next));
            }
        }
        if resp.secondary_clicked() {
            self.menu_target = hovered.clone().or_else(|| Some(self.zoom.clone()));
            if let Some(t) = self.menu_target.clone() {
                self.select(t);
            }
        }
        let target = self
            .menu_target
            .clone()
            .unwrap_or_else(|| self.zoom.clone());
        if let Some(c) = shell_ui::menu::context_menu(&resp, || self.item_menu(&target)) {
            self.cmds.push(c);
        }
        if hovered.is_some() {
            self.hover = hovered;
        }
    }

    // ------------------------------------------------------------ status

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if let Some(s) = &self.scan {
                ui.add(egui::Spinner::new().size(12.0));
                let pr = &s.progress;
                ui.label(format!(
                    "Scanning… {} items, {}",
                    fmt::thousands(pr.items()),
                    fmt::size(pr.bytes())
                ));
                ui.separator();
                ui.add(egui::Label::new(RichText::new(pr.current().display().to_string()).color(MUTED)).truncate());
                return;
            }
            if let Some((n, at)) = &self.notice
                && at.elapsed() < Duration::from_secs(8)
            {
                ui.label(RichText::new(n).color(TEXT));
                return;
            }
            if let Some(h) = &self.hover
                && let Some(n) = self.node(h)
            {
                let mut text = format!(
                    "{} — {}, {} items",
                    self.full_path(h).display(),
                    fmt::size(n.size),
                    fmt::thousands(n.items)
                );
                if n.is_dir() {
                    text.push_str(&format!(" ({} files, {} folders)", fmt::thousands(n.files), fmt::thousands(n.dirs)));
                }
                ui.add(egui::Label::new(text).truncate());
                return;
            }
            if let (Some(t), Some(d)) = (&self.tree, self.scanned_in) {
                ui.label(format!(
                    "Scanned {} items in {:.1} s",
                    fmt::thousands(t.items),
                    d.as_secs_f32()
                ));
                if self.unreadable > 0 {
                    ui.separator();
                    let hint = if cfg!(target_os = "macos") {
                        " (to include them, give Rustwin Disk Usage Full Disk Access in System Settings → Privacy & Security)"
                    } else {
                        " (no permission)"
                    };
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "{} folders couldn't be read{hint}",
                                fmt::thousands(self.unreadable)
                            ))
                            .color(MUTED),
                        )
                        .truncate(),
                    );
                }
            }
        });
    }

    fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(path) = &self.confirm else { return };
        let full = self.full_path(path);
        let n = self.node(path);
        let name = full
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let detail = n.map_or(String::new(), |n| {
            if n.is_dir() {
                format!(
                    "{} in {} files and {} folders.",
                    fmt::size(n.size),
                    fmt::thousands(n.files),
                    fmt::thousands(n.dirs)
                )
            } else {
                format!("{}.", fmt::size(n.size))
            }
        });
        let mut decided = None;
        let resp = egui::Modal::new(egui::Id::unique("diskusage-confirm")).show(ctx, |ui| {
            ui.set_max_width(380.0);
            ui.label(
                RichText::new(format!("Move “{name}” to the {}?", trash_name()))
                    .strong()
                    .size(15.0)
                    .color(TEXT),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!(
                    "{detail} You can put it back from the {} until you empty it.",
                    trash_name()
                ))
                .color(MUTED),
            );
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Cancel").clicked() {
                    decided = Some(false);
                }
                let ok = egui::Button::new(
                    RichText::new(format!("Move to {}", trash_name())).color(Color32::WHITE),
                )
                .fill(DANGER);
                if ui.add(ok).clicked() {
                    decided = Some(true);
                }
            });
        });
        if (resp.should_close() && decided.is_none())
            || ctx.input(|i| i.key_pressed(egui::Key::Escape))
        {
            decided = Some(false);
        }
        match decided {
            Some(true) => {
                if let Some(p) = self.confirm.take() {
                    self.trash(p);
                }
            }
            Some(false) => self.confirm = None,
            None => {}
        }
    }
}

impl eframe::App for DiskUsage {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        self.menu_bar();
        self.keys(&ctx);
        self.window_menus(ui);
        self.hover = None;
        egui::Panel::bottom("status")
            .frame(
                egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric(8, 3))
                    .fill(Color32::from_rgb(240, 240, 240)),
            )
            .show(ui, |ui| self.status_bar(ui));
        let bg = Color32::from_rgb(248, 249, 251);
        egui::Panel::top("toolbar")
            .frame(egui::Frame::NONE.fill(bg).inner_margin(egui::Margin {
                left: 8,
                right: 8,
                top: 8,
                bottom: 4,
            }))
            .show(ui, |ui| {
                self.toolbar(ui);
                ui.add_space(2.0);
                self.disk_strip(ui);
            });
        egui::Panel::top("lists")
            .resizable(true)
            .default_size(260.0)
            .size_range(110.0..=600.0)
            .frame(
                egui::Frame::NONE
                    .fill(bg)
                    .inner_margin(egui::Margin::symmetric(8, 4)),
            )
            .show(ui, |ui| {
                egui::Panel::right("types")
                    .resizable(true)
                    .default_size(320.0)
                    .size_range(200.0..=600.0)
                    .frame(egui::Frame::NONE.inner_margin(egui::Margin {
                        left: 6,
                        right: 0,
                        top: 0,
                        bottom: 0,
                    }))
                    .show(ui, |ui| {
                        list_frame().show(ui, |ui| {
                            ui.set_min_size(ui.available_size());
                            self.types(ui)
                        });
                    });
                egui::CentralPanel::default()
                    .frame(list_frame())
                    .show(ui, |ui| self.tree_list(ui));
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(bg)
                    .inner_margin(egui::Margin::same(8)),
            )
            .show(ui, |ui| self.graph(ui));
        self.confirm_dialog(&ctx);
        for c in std::mem::take(&mut self.cmds) {
            self.run(&ctx, c);
        }
        self.shot.tick(&ctx);
    }
}

fn menus() -> Vec<(String, Menu<Cmd>)> {
    use Shortcut as K;
    let file = Menu::new()
        .item("Scan Folder…", Cmd::FocusPath)
        .key(K::cmd('o'))
        .item("Rescan", Cmd::Rescan)
        .key(K::cmd('r'))
        .item("Stop Scanning", Cmd::Stop)
        .separator()
        .item("Close Window", Cmd::Close)
        .key(K::cmd('w'));
    let edit = Menu::new()
        .item("Open", Cmd::OpenSel)
        .item(reveal_name(), Cmd::RevealSel)
        .item("Copy Path", Cmd::CopySel)
        .key(K::cmd_alt('c'))
        .separator()
        .item(format!("Move to {}", trash_name()), Cmd::TrashSel)
        .key(K::cmd(K::BACKSPACE));
    let view = Menu::new()
        .check("Treemap", false, Cmd::View(View::Treemap))
        .key(K::cmd('1'))
        .check("Sunburst", false, Cmd::View(View::Sunburst))
        .key(K::cmd('2'))
        .separator()
        .check("Size on Disk", false, Cmd::Metric(Metric::Size))
        .check(
            "Inodes (Files, Folders and Links)",
            false,
            Cmd::Metric(Metric::Items),
        )
        .separator()
        .item("Zoom Out", Cmd::ZoomOut)
        .key(K::cmd(K::UP));
    vec![
        ("File".into(), file),
        ("Edit".into(), edit),
        ("View".into(), view),
    ]
}

fn path_id() -> egui::Id {
    egui::Id::unique("diskusage-path")
}

fn metric_col(m: Metric) -> Col {
    match m {
        Metric::Size => Col::Size,
        Metric::Items => Col::Items,
    }
}

fn biggest_child(n: &Node, m: Metric) -> Option<u32> {
    n.children
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.deleted)
        .max_by(|a, b| m.of(a.1).cmp(&m.of(b.1)).then(Ordering::Equal))
        .map(|(i, _)| i as u32)
}

/// Whether any file under `n` (or `n` itself) has extension `ext`.
fn contains_ext(n: &Node, ext: &str) -> bool {
    if n.kind == Kind::File {
        return n.ext().unwrap_or_default() == ext;
    }
    n.children.iter().any(|c| contains_ext(c, ext))
}

fn expand_home(p: &Path) -> PathBuf {
    match (p.strip_prefix("~"), dirs::home_dir()) {
        (Ok(rest), Some(h)) => h.join(rest),
        _ => p.to_path_buf(),
    }
}

fn trash_name() -> &'static str {
    if cfg!(windows) {
        "Recycle Bin"
    } else {
        "Trash"
    }
}

fn reveal_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "Show in Finder"
    } else {
        "Open File Location"
    }
}

/// The bar colour in the "% of Folder" column, a shade per level.
fn share_color(depth: u16) -> Color32 {
    const SHADES: [Color32; 4] = [
        Color32::from_rgb(50, 60, 150),
        Color32::from_rgb(140, 50, 50),
        Color32::from_rgb(50, 130, 60),
        Color32::from_rgb(150, 110, 40),
    ];
    SHADES[depth as usize % SHADES.len()]
}

/// A small usage bar, red when nearly full.
fn gauge(ui: &mut egui::Ui, frac: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(90.0, 10.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 2.0, Color32::from_gray(222));
    let mut f = rect;
    f.set_width(rect.width() * frac.clamp(0.0, 1.0));
    let c = if frac > 0.9 {
        DANGER
    } else {
        shell_ui::look::accent().unwrap_or(Color32::from_rgb(38, 160, 218))
    };
    p.rect_filled(f, 2.0, c);
    p.rect_stroke(
        rect,
        2.0,
        egui::Stroke::new(1.0, Color32::from_gray(190)),
        egui::StrokeKind::Inside,
    );
}

fn list_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(Color32::WHITE)
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(200, 205, 212)))
}

/// Column headers (label, width, right-aligned); returns the one clicked.
/// `arrow` marks the sorted column and whether it's descending.
fn header(
    ui: &mut egui::Ui,
    cols: &[(&str, f32, bool)],
    arrow: Option<(usize, bool)>,
) -> Option<usize> {
    let w: f32 = cols.iter().map(|c| c.1).sum();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, ROW_H + 2.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, 0.0, Color32::from_rgb(245, 246, 248));
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        egui::Stroke::new(1.0, Color32::from_rgb(222, 225, 230)),
    );
    let mut x = rect.left();
    let mut clicked = None;
    for (i, (label, cw, right)) in cols.iter().enumerate() {
        let r = Rect::from_min_size(pos2(x, rect.top()), Vec2::new(*cw, rect.height()));
        let resp = ui.interact(r, ui.scope_id().with(("hdr", i)), Sense::click());
        if resp.hovered() && arrow.is_some() {
            ui.painter().rect_filled(r, 0.0, crate::theme::hover());
        }
        let mark = match arrow {
            Some((a, desc)) if a == i => {
                if desc {
                    " ▼"
                } else {
                    " ▲"
                }
            }
            _ => "",
        };
        cell(
            ui,
            r,
            x + 4.0,
            cw - 10.0,
            &format!("{label}{mark}"),
            *right,
            TEXT,
        );
        if i > 0 {
            ui.painter().vline(
                x + 0.5,
                r.y_range(),
                egui::Stroke::new(1.0, Color32::from_rgb(222, 225, 230)),
            );
        }
        if resp.clicked() {
            clicked = Some(i);
        }
        x += cw;
    }
    clicked
}

fn row_bg(ui: &egui::Ui, rect: Rect, selected: bool, hovered: bool) {
    if selected {
        ui.painter().rect(
            rect.shrink(0.5),
            2.0,
            crate::theme::hover(),
            egui::Stroke::new(1.0, crate::theme::hover_stroke()),
            egui::StrokeKind::Inside,
        );
    } else if hovered {
        ui.painter()
            .rect_filled(rect, 2.0, shell_ui::look::tint(crate::theme::hover(), 0.5));
    }
}

/// Text clipped to a cell, left- or right-aligned.
fn cell(ui: &egui::Ui, row: Rect, x: f32, w: f32, text: &str, right: bool, color: Color32) {
    let clip = Rect::from_min_max(pos2(x, row.top()), pos2(x + w.max(0.0), row.bottom()));
    let p = ui.painter_at(clip);
    let (pos, align) = if right {
        (pos2(x + w, row.center().y), egui::Align2::RIGHT_CENTER)
    } else {
        (pos2(x, row.center().y), egui::Align2::LEFT_CENTER)
    };
    p.text(pos, align, text, egui::FontId::proportional(13.0), color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_is_expanded() {
        let h = dirs::home_dir().unwrap();
        assert_eq!(expand_home(Path::new("~/Movies")), h.join("Movies"));
        assert_eq!(expand_home(Path::new("/tmp")), PathBuf::from("/tmp"));
    }

    #[test]
    fn ext_search_looks_inside_folders() {
        let mut d = Node::new("d", Kind::Dir, 0, 0);
        d.push(Node::new("a.MOV", Kind::File, 1, 0));
        assert!(contains_ext(&d, "mov"));
        assert!(!contains_ext(&d, "mp4"));
    }

    #[test]
    fn demo_tree_is_believable() {
        let t = crate::demo::tree();
        assert!(t.size > 30 * (1 << 30));
        // The node_modules folder wins on inodes, not on size.
        let dev = t.children.iter().find(|c| &*c.name == "Developer").unwrap();
        let movies = t.children.iter().find(|c| &*c.name == "Movies").unwrap();
        assert!(dev.items > movies.items * 10);
        assert!(movies.size > dev.size);
    }
}
