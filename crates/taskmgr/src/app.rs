//! The Task Manager window: Applications, Processes and Performance tabs,
//! a status bar, and confirmations before anything is ended.

use crate::apps::{self, AppWin};
use crate::fmt;
use crate::graph::{self, Series};
use crate::sampler::{Cmd as SCmd, Proc, Sampler, Snapshot};
use eframe::egui::{self, Align, Color32, Layout, RichText, Sense, Vec2};
use shell_ui::devshot::DevShot;
use shell_ui::menu::{Menu, MenuBar, Shortcut};
use shell_ui::{Source, TextureCache};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const ROW_H: f32 = 20.0;
const TEXT: Color32 = Color32::from_rgb(20, 20, 20);
const MUTED: Color32 = Color32::from_rgb(100, 110, 125);
/// Inner margin of a group box; with its 1 px border, each side takes this + 1.
const GROUP_PAD: f32 = 6.0;
const DANGER: Color32 = Color32::from_rgb(176, 48, 40);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Applications,
    Processes,
    Performance,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Speed {
    High,
    Normal,
    Low,
    Paused,
}

impl Speed {
    fn interval(self) -> Option<Duration> {
        match self {
            Speed::High => Some(Duration::from_millis(500)),
            Speed::Normal => Some(Duration::from_secs(1)),
            Speed::Low => Some(Duration::from_secs(4)),
            Speed::Paused => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Col {
    Name,
    User,
    Pid,
    Cpu,
    Mem,
    Read,
    Write,
    IoWait,
}

impl Col {
    fn label(self) -> &'static str {
        match self {
            Col::Name => "Image Name",
            Col::User => "User Name",
            Col::Pid => "PID",
            Col::Cpu => "CPU",
            Col::Mem => "Memory",
            Col::Read => "Disk Read",
            Col::Write => "Disk Write",
            Col::IoWait => "I/O Wait",
        }
    }

    fn width(self) -> f32 {
        match self {
            Col::Name => 0.0, // takes what's left
            Col::User => 96.0,
            Col::Pid => 56.0,
            Col::Cpu => 56.0,
            Col::Mem => 96.0,
            Col::Read | Col::Write => 84.0,
            Col::IoWait => 64.0,
        }
    }

    /// The cell's text, and whether it's right-aligned.
    fn text(self, p: &Proc) -> (String, bool) {
        let rate = |b: u64| if b == 0 { "0".into() } else { fmt::rate(b) };
        match self {
            Col::Name => (p.name.clone(), false),
            Col::User => (p.user.clone(), false),
            Col::Pid => (p.pid.to_string(), true),
            Col::Cpu => (format!("{:02.0}", p.cpu), true),
            Col::Mem => (fmt::kb(p.mem), true),
            Col::Read => (rate(p.read), true),
            Col::Write => (rate(p.write), true),
            Col::IoWait => (p.io_wait.map_or("—".into(), |w| format!("{w:.0} %")), true),
        }
    }
}

/// Menu-bar and context-menu commands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd {
    Close,
    OnTop,
    Refresh,
    Speed(Speed),
    PerCore(bool),
    AllUsers,
    Tab(Tab),
    OpenLocation(u32),
    End(u32),
    EndTree(u32),
    SwitchTo,
    EndTask,
    GoToProcess,
}

enum Confirm {
    Process { pid: u32, name: String, tree: bool },
    Task(AppWin),
}

#[derive(Default)]
struct History {
    cpu: Series,
    cores: Vec<Series>,
    mem: Series,
    disk: Series,
    disk_active: Series,
    disk_resp: Series,
    iowait: Series,
    rx: Series,
    tx: Series,
}

pub struct TaskMgr {
    sampler: Sampler,
    snap: Snapshot,
    hist: History,
    tab: Tab,
    demo: bool,
    apps: Vec<AppWin>,
    app_sel: Option<isize>,
    sort: (Col, bool),
    filter: String,
    all_users: bool,
    sel: Option<u32>,
    scroll_to_sel: bool,
    confirm: Option<Confirm>,
    notice: Option<(String, Instant)>,
    speed: Speed,
    per_core: bool,
    on_top: bool,
    textures: TextureCache,
    menubar: Option<MenuBar<Cmd>>,
    shot: DevShot,
    cmds: Vec<Cmd>,
}

impl TaskMgr {
    pub fn new(cc: &eframe::CreationContext) -> Self {
        let ctx = cc.egui_ctx.clone();
        crate::theme::apply(&ctx);
        let demo = shell_ui::look::demo();
        let wake = ctx.clone();
        let tab = match std::env::var("RUSTWIN_TAB").as_deref() {
            Ok("applications") => Tab::Applications,
            Ok("performance") => Tab::Performance,
            _ => Tab::Processes,
        };
        Self {
            sampler: Sampler::start(move || wake.request_repaint(), demo),
            snap: Snapshot::default(),
            hist: History::default(),
            tab,
            demo,
            apps: Vec::new(),
            app_sel: None,
            sort: (Col::Cpu, true),
            filter: String::new(),
            all_users: demo,
            sel: None,
            scroll_to_sel: false,
            confirm: None,
            notice: None,
            speed: Speed::Normal,
            per_core: true,
            on_top: false,
            textures: TextureCache::new(&ctx, 2),
            menubar: MenuBar::install(&ctx, menus()),
            shot: DevShot::from_env(),
            cmds: Vec::new(),
        }
    }

    fn poll(&mut self) {
        if let Some(s) = self.sampler.newer_than(self.snap.seq) {
            let h = &mut self.hist;
            h.cpu.push(s.cpu);
            h.cores.resize_with(s.cores.len(), Series::default);
            for (series, v) in h.cores.iter_mut().zip(&s.cores) {
                series.push(*v);
            }
            h.mem
                .push(s.mem_used as f32 / s.mem_total.max(1) as f32 * 100.0);
            h.disk.push(s.disk as f32);
            h.disk_active.push(s.io.active.unwrap_or(0.0));
            h.disk_resp.push(s.io.response_ms.unwrap_or(0.0));
            h.iowait.push(s.io.iowait.unwrap_or(0.0));
            h.rx.push(s.net_rx as f32);
            h.tx.push(s.net_tx as f32);
            self.apps = if self.demo {
                apps::demo()
            } else {
                apps::list()
            };
            self.snap = s;
        }
        if let Some(n) = self.sampler.take_notice() {
            self.notice = Some((n, Instant::now()));
        }
    }

    fn run(&mut self, ctx: &egui::Context, cmd: Cmd) {
        match cmd {
            Cmd::Close => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Cmd::OnTop => {
                self.on_top = !self.on_top;
                ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if self.on_top {
                    egui::WindowLevel::AlwaysOnTop
                } else {
                    egui::WindowLevel::Normal
                }));
            }
            Cmd::Refresh => self.sampler.send(SCmd::Now),
            Cmd::Speed(s) => {
                self.speed = s;
                self.sampler.send(SCmd::Interval(s.interval()));
            }
            Cmd::PerCore(b) => self.per_core = b,
            Cmd::AllUsers => self.all_users = !self.all_users,
            Cmd::Tab(t) => self.tab = t,
            Cmd::OpenLocation(pid) => {
                if let Some(exe) = self.proc(pid).and_then(|p| p.exe.clone()) {
                    let _ = shell_core::launch::reveal(&exe);
                }
            }
            Cmd::End(pid) | Cmd::EndTree(pid) => {
                if let Some(p) = self.proc(pid) {
                    self.confirm = Some(Confirm::Process {
                        pid,
                        name: p.name.clone(),
                        tree: matches!(cmd, Cmd::EndTree(_)),
                    });
                }
            }
            Cmd::SwitchTo => {
                if let Some(a) = self.selected_app() {
                    apps::switch_to(&a);
                }
            }
            Cmd::EndTask => {
                if let Some(a) = self.selected_app() {
                    self.confirm = Some(Confirm::Task(a));
                }
            }
            Cmd::GoToProcess => {
                if let Some(a) = self.selected_app() {
                    self.tab = Tab::Processes;
                    self.sel = Some(a.pid);
                    self.filter.clear();
                    self.all_users = true;
                    self.scroll_to_sel = true;
                }
            }
        }
    }

    fn proc(&self, pid: u32) -> Option<&Proc> {
        self.snap.procs.iter().find(|p| p.pid == pid)
    }

    fn selected_app(&self) -> Option<AppWin> {
        let h = self.app_sel?;
        self.apps.iter().find(|a| a.handle == h).cloned()
    }

    fn menu_bar(&mut self, ctx: &egui::Context) {
        let Some(bar) = self.menubar.take() else {
            return;
        };
        self.cmds.extend(bar.take());
        let has_sel = self.sel.is_some() && self.tab == Tab::Processes;
        let has_app = self.app_sel.is_some() && self.tab == Tab::Applications;
        bar.update(|c| match c {
            Cmd::OnTop => (true, self.on_top),
            Cmd::Speed(s) => (true, self.speed == *s),
            Cmd::PerCore(b) => (true, self.per_core == *b),
            Cmd::AllUsers => (true, self.all_users),
            Cmd::Tab(t) => (true, self.tab == *t),
            Cmd::End(_) | Cmd::EndTree(_) => (has_sel, false),
            Cmd::SwitchTo | Cmd::EndTask | Cmd::GoToProcess => (has_app, false),
            _ => (true, false),
        });
        self.menubar = Some(bar);
        let _ = ctx;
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

    fn keys(&mut self, ctx: &egui::Context) {
        if self.confirm.is_some() || ctx.egui_wants_keyboard_input() {
            return;
        }
        let pressed = |k| ctx.input(|i| i.key_pressed(k));
        if self.tab == Tab::Processes {
            if let Some(pid) = self.sel
                && (pressed(egui::Key::Delete) || pressed(egui::Key::Backspace))
            {
                self.cmds.push(Cmd::End(pid));
            }
            let dir = if pressed(egui::Key::ArrowDown) {
                1
            } else if pressed(egui::Key::ArrowUp) {
                -1
            } else {
                0
            };
            if dir != 0 {
                let rows = self.rows();
                let at = self
                    .sel
                    .and_then(|s| rows.iter().position(|p| p.pid == s))
                    .map_or(0, |i| {
                        (i as i64 + dir).clamp(0, rows.len() as i64 - 1) as usize
                    });
                self.sel = rows.get(at).map(|p| p.pid);
                self.scroll_to_sel = true;
            }
        }
        if self.tab == Tab::Applications && self.app_sel.is_some() {
            if pressed(egui::Key::Enter) {
                self.cmds.push(Cmd::SwitchTo);
            }
            if pressed(egui::Key::Delete) || pressed(egui::Key::Backspace) {
                self.cmds.push(Cmd::EndTask);
            }
        }
    }

    // ------------------------------------------------------------- tabs

    fn tabs(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (t, label) in [
                (Tab::Applications, "Applications"),
                (Tab::Processes, "Processes"),
                (Tab::Performance, "Performance"),
            ] {
                let on = self.tab == t;
                let text = RichText::new(label).color(TEXT);
                if ui
                    .add(egui::Button::selectable(on, text).min_size(Vec2::new(96.0, 24.0)))
                    .clicked()
                {
                    self.tab = t;
                }
            }
        });
        ui.separator();
    }

    fn applications(&mut self, ui: &mut egui::Ui) {
        let buttons = |ui: &mut egui::Ui, me: &mut Self| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let any = me.app_sel.is_some();
                if ui
                    .add_enabled(any, egui::Button::new("Switch To"))
                    .clicked()
                {
                    me.cmds.push(Cmd::SwitchTo);
                }
                if ui.add_enabled(any, egui::Button::new("End Task")).clicked() {
                    me.cmds.push(Cmd::EndTask);
                }
            });
        };
        egui::Panel::bottom("app-buttons")
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(0, 6)))
            .show(ui, |ui| buttons(ui, self));
        egui::CentralPanel::default()
            .frame(list_frame())
            .show(ui, |ui| {
                let w = ui.available_width();
                header(
                    ui,
                    &[("Task", w - 100.0, None), ("Status", 100.0, None)],
                    None,
                );
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        let apps = self.apps.clone();
                        for a in &apps {
                            let selected = self.app_sel == Some(a.handle);
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::new(w, ROW_H + 4.0), Sense::click());
                            row_bg(ui, rect, selected, resp.hovered());
                            let mut x = rect.left() + 4.0;
                            if let Some(tex) = a
                                .path
                                .as_deref()
                                .and_then(|p| self.textures.get(p, 32, Source::Icon))
                            {
                                let r = egui::Rect::from_center_size(
                                    egui::pos2(x + 9.0, rect.center().y),
                                    Vec2::splat(18.0),
                                );
                                ui.painter().image(
                                    tex.id(),
                                    r,
                                    egui::Rect::from_min_max(
                                        egui::pos2(0.0, 0.0),
                                        egui::pos2(1.0, 1.0),
                                    ),
                                    Color32::WHITE,
                                );
                            }
                            x += 24.0;
                            cell(ui, rect, x, w - 100.0 - x, &a.title, false);
                            cell(ui, rect, w - 96.0, 96.0, "Running", false);
                            if resp.clicked() || resp.secondary_clicked() {
                                self.app_sel = Some(a.handle);
                            }
                            if resp.double_clicked() {
                                self.cmds.push(Cmd::SwitchTo);
                            }
                            if let Some(c) = shell_ui::menu::context_menu(&resp, || {
                                Menu::new()
                                    .default_item("Switch To", Cmd::SwitchTo)
                                    .item("End Task", Cmd::EndTask)
                                    .separator()
                                    .item("Go To Process", Cmd::GoToProcess)
                            }) {
                                self.cmds.push(c);
                            }
                        }
                        if self.apps.is_empty() {
                            ui.add_space(20.0);
                            ui.vertical_centered(|ui| {
                                ui.label(RichText::new("No windowed applications.").color(MUTED));
                            });
                        }
                    });
            });
    }

    /// Processes after the user filter and search, in sort order.
    fn rows(&self) -> Vec<Proc> {
        let q = self.filter.to_lowercase();
        let mut rows: Vec<Proc> = self
            .snap
            .procs
            .iter()
            .filter(|p| self.all_users || p.user == self.snap.me)
            .filter(|p| q.is_empty() || p.name.to_lowercase().contains(&q))
            .cloned()
            .collect();
        sort_procs(&mut rows, self.sort.0, self.sort.1);
        rows
    }

    fn processes(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("proc-buttons")
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(0, 6)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.all_users, "Show processes from all users");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let sel = self.sel.filter(|s| self.proc(*s).is_some());
                        if ui
                            .add_enabled(sel.is_some(), egui::Button::new("End Process"))
                            .clicked()
                            && let Some(pid) = sel
                        {
                            self.cmds.push(Cmd::End(pid));
                        }
                        ui.add(
                            egui::TextEdit::singleline(&mut self.filter)
                                .hint_text("Search processes")
                                .desired_width(160.0),
                        );
                    });
                });
            });
        let rows = self.rows();
        egui::CentralPanel::default()
            .frame(list_frame())
            .show(ui, |ui| {
                let w = ui.available_width() - 12.0;
                // I/O Wait only where the OS records it per process (Linux).
                let has_wait = self.snap.procs.iter().any(|p| p.io_wait.is_some());
                let fixed: Vec<Col> = [
                    Col::User,
                    Col::Pid,
                    Col::Cpu,
                    Col::Mem,
                    Col::Read,
                    Col::Write,
                ]
                .into_iter()
                .chain(has_wait.then_some(Col::IoWait))
                .collect();
                let name_w = (w - fixed.iter().map(|c| c.width()).sum::<f32>()).max(120.0);
                let cols: Vec<(&str, f32, Option<Col>)> =
                    std::iter::once((Col::Name.label(), name_w, Some(Col::Name)))
                        .chain(fixed.iter().map(|c| (c.label(), c.width(), Some(*c))))
                        .collect();
                if let Some(c) = header(ui, &cols, Some(self.sort)) {
                    self.sort = if self.sort.0 == c {
                        (c, !self.sort.1)
                    } else {
                        // Numbers start biggest first; text A–Z.
                        (c, !matches!(c, Col::Name | Col::User))
                    };
                }
                let scroll_to = self
                    .scroll_to_sel
                    .then(|| self.sel.and_then(|s| rows.iter().position(|p| p.pid == s)))
                    .flatten();
                self.scroll_to_sel = false;
                let mut area = egui::ScrollArea::vertical().auto_shrink(false);
                if let Some(i) = scroll_to {
                    let view = ui.available_height();
                    area = area.vertical_scroll_offset((i as f32 * ROW_H - view / 2.0).max(0.0));
                }
                area.show_rows(ui, ROW_H, rows.len(), |ui, range| {
                    for p in &rows[range] {
                        let selected = self.sel == Some(p.pid);
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(w, ROW_H), Sense::click());
                        row_bg(ui, rect, selected, resp.hovered());
                        let mut x = rect.left() + 4.0;
                        if let Some(tex) = p
                            .exe
                            .as_deref()
                            .map(icon_path)
                            .and_then(|e| self.textures.get(&e, 32, Source::Icon))
                        {
                            let r = egui::Rect::from_center_size(
                                egui::pos2(x + 8.0, rect.center().y),
                                Vec2::splat(16.0),
                            );
                            ui.painter().image(
                                tex.id(),
                                r,
                                egui::Rect::from_min_max(
                                    egui::pos2(0.0, 0.0),
                                    egui::pos2(1.0, 1.0),
                                ),
                                Color32::WHITE,
                            );
                        }
                        x += 22.0;
                        cell(ui, rect, x, name_w - 22.0, &p.name, false);
                        x = rect.left() + name_w;
                        for c in &fixed {
                            let (text, right) = c.text(p);
                            cell(ui, rect, x + 4.0, c.width() - 10.0, &text, right);
                            x += c.width();
                        }
                        if resp.clicked() || resp.secondary_clicked() {
                            self.sel = Some(p.pid);
                        }
                        let has_exe = p.exe.is_some();
                        if let Some(c) = shell_ui::menu::context_menu(&resp, || {
                            Menu::new()
                                .item_enabled(
                                    "Open File Location",
                                    has_exe,
                                    Cmd::OpenLocation(p.pid),
                                )
                                .separator()
                                .item("End Process", Cmd::End(p.pid))
                                .item("End Process Tree", Cmd::EndTree(p.pid))
                        }) {
                            self.cmds.push(c);
                        }
                    }
                });
            });
    }

    fn performance(&mut self, ui: &mut egui::Ui) {
        let s = &self.snap;
        let h = &self.hist;
        let tick = s.seq;
        let gauge_w = 96.0;
        let gap = 10.0;
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                let full = ui.available_width();
                let inset = 2.0 * (GROUP_PAD + 1.0);
                let graph_w = full - gauge_w - gap;
                let gh = 110.0;
                // CPU
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    group(ui, "CPU Usage", |ui| {
                        graph::gauge(
                            ui,
                            Vec2::new(gauge_w - inset, gh),
                            s.cpu / 100.0,
                            &format!("{:.0} %", s.cpu),
                        );
                    });
                    group(ui, "CPU Usage History", |ui| {
                        let w = graph_w - inset;
                        if self.per_core && h.cores.len() > 1 {
                            let n = h.cores.len();
                            let per_row = n.min(4);
                            let rows = n.div_ceil(per_row);
                            let cw = (w - (per_row - 1) as f32 * 3.0) / per_row as f32;
                            let ch = (gh - (rows - 1) as f32 * 3.0) / rows as f32;
                            ui.spacing_mut().item_spacing = Vec2::splat(3.0);
                            for r in 0..rows {
                                ui.horizontal(|ui| {
                                    for c in h.cores.iter().skip(r * per_row).take(per_row) {
                                        graph::history(
                                            ui,
                                            Vec2::new(cw, ch),
                                            &[(c, graph::LINE)],
                                            100.0,
                                            tick,
                                        );
                                    }
                                });
                            }
                        } else {
                            // Linux: time the CPUs sat waiting for I/O, in yellow.
                            let mut lines = vec![(&h.cpu, graph::LINE)];
                            if s.io.iowait.is_some() {
                                lines.push((&h.iowait, graph::LINE2));
                            }
                            graph::history(ui, Vec2::new(w, gh), &lines, 100.0, tick);
                        }
                    });
                });
                // Memory
                let mem_pct = s.mem_used as f32 / s.mem_total.max(1) as f32;
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    group(ui, "Memory", |ui| {
                        graph::gauge(
                            ui,
                            Vec2::new(gauge_w - inset, gh),
                            mem_pct,
                            &fmt::size(s.mem_used),
                        );
                    });
                    group(ui, "Physical Memory Usage History", |ui| {
                        graph::history(
                            ui,
                            Vec2::new(graph_w - inset, gh),
                            &[(&h.mem, graph::LINE)],
                            100.0,
                            tick,
                        );
                    });
                });
                // Disk and network
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    let third = (full - 2.0 * gap) / 3.0 - inset;
                    let size = Vec2::new(third, 80.0);
                    if s.io.active.is_some() {
                        group(ui, "Disk Active Time", |ui| {
                            graph::history(ui, size, &[(&h.disk_active, graph::LINE)], 100.0, tick);
                        });
                    } else {
                        group(ui, "Disk Activity", |ui| {
                            let top = h.disk.max().max(1024.0 * 1024.0);
                            graph::history(ui, size, &[(&h.disk, graph::LINE)], top, tick);
                        });
                    }
                    group(ui, "Disk Response Time", |ui| {
                        // Scale to the slowest recent response, at least 10 ms.
                        let top = h.disk_resp.max().max(10.0);
                        graph::history(ui, size, &[(&h.disk_resp, graph::LINE)], top, tick);
                    });
                    group(ui, "Network", |ui| {
                        let top = h.rx.max().max(h.tx.max()).max(64.0 * 1024.0);
                        graph::history(
                            ui,
                            size,
                            &[(&h.rx, graph::LINE), (&h.tx, graph::LINE2)],
                            top,
                            tick,
                        );
                    });
                });
                ui.add_space(4.0);
                // Totals
                ui.columns(3, |c| {
                    facts(
                        &mut c[0],
                        "Physical Memory",
                        &[
                            ("Total", fmt::size(s.mem_total)),
                            ("In use", fmt::size(s.mem_used)),
                            (
                                "Available",
                                fmt::size(s.mem_total.saturating_sub(s.mem_used)),
                            ),
                            (
                                "Swap",
                                format!("{} / {}", fmt::size(s.swap_used), fmt::size(s.swap_total)),
                            ),
                        ],
                    );
                    facts(
                        &mut c[1],
                        "System",
                        &[
                            ("Processes", s.procs.len().to_string()),
                            ("Logical CPUs", s.cores.len().to_string()),
                            ("Up Time", fmt::uptime(s.uptime)),
                            ("Received", fmt::rate(s.net_rx)),
                            ("Sent", fmt::rate(s.net_tx)),
                        ],
                    );
                    let mut disk = vec![
                        ("Read", fmt::rate(s.disk_read)),
                        ("Write", fmt::rate(s.disk_write)),
                    ];
                    if let Some(a) = s.io.active {
                        disk.push(("Active time", format!("{a:.0} %")));
                    }
                    disk.push((
                        "Response time",
                        s.io.response_ms
                            .map_or("—".into(), |ms| format!("{ms:.1} ms")),
                    ));
                    if let Some(q) = s.io.queue {
                        disk.push(("Queue length", format!("{q:.0}")));
                    }
                    if let Some(w) = s.io.iowait {
                        disk.push(("CPU I/O wait", format!("{w:.1} %")));
                    }
                    facts(&mut c[2], "Disk", &disk);
                });
            });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let s = &self.snap;
            let mem = s.mem_used as f32 / s.mem_total.max(1) as f32 * 100.0;
            if let Some((n, at)) = &self.notice
                && at.elapsed() < Duration::from_secs(8)
            {
                ui.label(RichText::new(n).color(DANGER));
                return;
            }
            ui.label(format!("Processes: {}", s.procs.len()));
            ui.separator();
            ui.label(format!("CPU Usage: {:.0}%", s.cpu));
            ui.separator();
            ui.label(format!("Physical Memory: {mem:.0}%"));
            if self.speed == Speed::Paused {
                ui.separator();
                ui.label(RichText::new("Updates paused").color(MUTED));
            }
        });
    }

    fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(c) = &self.confirm else { return };
        let (title, body, ok) = match c {
            Confirm::Process {
                name, tree: false, ..
            } => (
                format!("End {name}?"),
                "If an open program is associated with this process, it will close and you will lose any unsaved data. Ending a system process might make the system unstable.",
                "End process",
            ),
            Confirm::Process {
                name, tree: true, ..
            } => (
                format!("End the process tree of {name}?"),
                "This ends the process and every process it started. Open programs among them will close and you will lose any unsaved data.",
                "End process tree",
            ),
            Confirm::Task(a) => (
                format!("End {}?", a.title),
                "The program is asked to close, as if you had quit it. It may ask you to save your work first.",
                "End task",
            ),
        };
        let mut decided = None;
        let resp = egui::Modal::new(egui::Id::unique("taskmgr-confirm")).show(ctx, |ui| {
            ui.set_max_width(360.0);
            ui.label(RichText::new(&title).strong().size(15.0).color(TEXT));
            ui.add_space(6.0);
            ui.label(RichText::new(body).color(MUTED));
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Cancel").clicked() {
                    decided = Some(false);
                }
                let end = egui::Button::new(RichText::new(ok).color(Color32::WHITE)).fill(DANGER);
                if ui.add(end).clicked() {
                    decided = Some(true);
                }
            });
        });
        if resp.should_close() && decided.is_none() {
            decided = Some(false);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            decided = Some(false);
        }
        match decided {
            Some(true) => match self.confirm.take() {
                Some(Confirm::Process { pid, tree, .. }) => {
                    self.sampler.send(SCmd::End { pid, tree });
                    self.sel = None;
                }
                Some(Confirm::Task(a)) => {
                    if !apps::close(&a) && !self.demo {
                        self.notice =
                            Some((format!("Couldn't close {}.", a.title), Instant::now()));
                    }
                    self.sampler.send(SCmd::Now);
                }
                None => {}
            },
            Some(false) => self.confirm = None,
            None => {}
        }
    }
}

impl eframe::App for TaskMgr {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.textures.begin_frame();
        self.poll();
        self.menu_bar(&ctx);
        self.keys(&ctx);
        self.window_menus(ui);
        egui::Panel::bottom("status")
            .frame(
                egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric(8, 3))
                    .fill(Color32::from_rgb(240, 240, 240)),
            )
            .show(ui, |ui| self.status_bar(ui));
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(Color32::from_rgb(248, 249, 251))
                    .inner_margin(egui::Margin::same(8)),
            )
            .show(ui, |ui| {
                self.tabs(ui);
                match self.tab {
                    Tab::Applications => self.applications(ui),
                    Tab::Processes => self.processes(ui),
                    Tab::Performance => self.performance(ui),
                }
            });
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
        .item("Close Window", Cmd::Close)
        .key(K::cmd('w'));
    let options = Menu::new().check("Always On Top", false, Cmd::OnTop);
    let speed = Menu::new()
        .check("High", false, Cmd::Speed(Speed::High))
        .check("Normal", false, Cmd::Speed(Speed::Normal))
        .check("Low", false, Cmd::Speed(Speed::Low))
        .check("Paused", false, Cmd::Speed(Speed::Paused));
    let cpu = Menu::new()
        .check("One Graph, All CPUs", false, Cmd::PerCore(false))
        .check("One Graph Per CPU", false, Cmd::PerCore(true));
    let view = Menu::new()
        .check("Applications", false, Cmd::Tab(Tab::Applications))
        .key(K::cmd('1'))
        .check("Processes", false, Cmd::Tab(Tab::Processes))
        .key(K::cmd('2'))
        .check("Performance", false, Cmd::Tab(Tab::Performance))
        .key(K::cmd('3'))
        .separator()
        .item("Refresh Now", Cmd::Refresh)
        .key(K::cmd('r'))
        .submenu("Update Speed", speed)
        .submenu("CPU History", cpu)
        .separator()
        .check("Show Processes from All Users", false, Cmd::AllUsers);
    vec![
        ("File".into(), file),
        ("Options".into(), options),
        ("View".into(), view),
    ]
}

/// On macOS a process's own executable has a plain icon; its app bundle has
/// the real one.
fn icon_path(exe: &Path) -> PathBuf {
    exe.ancestors()
        .find(|a| a.extension().is_some_and(|e| e == "app"))
        .unwrap_or(exe)
        .to_path_buf()
}

fn sort_procs(rows: &mut [Proc], col: Col, desc: bool) {
    rows.sort_by(|a, b| {
        let o = match col {
            Col::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            Col::User => a.user.to_lowercase().cmp(&b.user.to_lowercase()),
            Col::Pid => a.pid.cmp(&b.pid),
            Col::Cpu => a.cpu.total_cmp(&b.cpu),
            Col::Mem => a.mem.cmp(&b.mem),
            Col::Read => a.read.cmp(&b.read),
            Col::Write => a.write.cmp(&b.write),
            Col::IoWait => a
                .io_wait
                .unwrap_or(0.0)
                .total_cmp(&b.io_wait.unwrap_or(0.0)),
        };
        let o = if desc { o.reverse() } else { o };
        o.then(a.pid.cmp(&b.pid))
    });
}

fn list_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(Color32::WHITE)
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(200, 205, 212)))
}

/// Column headers; returns the column clicked, if any.
fn header(
    ui: &mut egui::Ui,
    cols: &[(&str, f32, Option<Col>)],
    sort: Option<(Col, bool)>,
) -> Option<Col> {
    let w: f32 = cols.iter().map(|c| c.1).sum();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, ROW_H + 2.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 0.0, Color32::from_rgb(245, 246, 248));
    p.hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        egui::Stroke::new(1.0, Color32::from_rgb(222, 225, 230)),
    );
    let mut x = rect.left();
    let mut clicked = None;
    for (i, (label, cw, col)) in cols.iter().enumerate() {
        let r = egui::Rect::from_min_size(egui::pos2(x, rect.top()), Vec2::new(*cw, rect.height()));
        let resp = ui.interact(r, ui.scope_id().with(("hdr", i)), Sense::click());
        if resp.hovered() && col.is_some() {
            ui.painter().rect_filled(r, 0.0, crate::theme::hover());
        }
        let arrow = match (sort, col) {
            (Some((s, desc)), Some(c)) if s == *c => {
                if desc {
                    " ▼"
                } else {
                    " ▲"
                }
            }
            _ => "",
        };
        let right = i > 0 && !matches!(col, Some(Col::User) | None);
        cell(ui, r, x + 4.0, cw - 10.0, &format!("{label}{arrow}"), right);
        if i > 0 {
            ui.painter().vline(
                x + 0.5,
                r.y_range(),
                egui::Stroke::new(1.0, Color32::from_rgb(222, 225, 230)),
            );
        }
        if resp.clicked() {
            clicked = *col;
        }
        x += cw;
    }
    clicked
}

fn row_bg(ui: &egui::Ui, rect: egui::Rect, selected: bool, hovered: bool) {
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
fn cell(ui: &egui::Ui, row: egui::Rect, x: f32, w: f32, text: &str, right: bool) {
    let clip = egui::Rect::from_min_max(
        egui::pos2(x, row.top()),
        egui::pos2(x + w.max(0.0), row.bottom()),
    );
    let p = ui.painter_at(clip);
    let (pos, align) = if right {
        (
            egui::pos2(x + w, row.center().y),
            egui::Align2::RIGHT_CENTER,
        )
    } else {
        (egui::pos2(x, row.center().y), egui::Align2::LEFT_CENTER)
    };
    p.text(pos, align, text, egui::FontId::proportional(13.0), TEXT);
}

fn group(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::group(ui.style())
        .fill(Color32::WHITE)
        .inner_margin(egui::Margin::same(GROUP_PAD as i8))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(title).size(12.0).color(MUTED));
                body(ui);
            });
        });
}

fn facts(ui: &mut egui::Ui, title: &str, rows: &[(&str, String)]) {
    egui::Frame::group(ui.style())
        .fill(Color32::WHITE)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).strong().color(TEXT));
            egui::Grid::new(title)
                .num_columns(2)
                .spacing([12.0, 2.0])
                .show(ui, |ui| {
                    for (k, v) in rows {
                        ui.label(RichText::new(*k).color(MUTED));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(v).color(TEXT));
                        });
                        ui.end_row();
                    }
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, name: &str, cpu: f32) -> Proc {
        Proc {
            pid,
            parent: None,
            name: name.into(),
            user: String::new(),
            cpu,
            mem: pid as u64,
            disk: 0,
            read: 0,
            write: 0,
            io_wait: None,
            exe: None,
        }
    }

    #[test]
    fn sorting_is_stable_by_pid_and_case_blind() {
        let mut rows = vec![p(3, "beta", 1.0), p(1, "Alpha", 5.0), p(2, "alpha", 5.0)];
        sort_procs(&mut rows, Col::Name, false);
        assert_eq!(rows.iter().map(|r| r.pid).collect::<Vec<_>>(), [1, 2, 3]);
        sort_procs(&mut rows, Col::Cpu, true);
        assert_eq!(rows.iter().map(|r| r.pid).collect::<Vec<_>>(), [1, 2, 3]);
        sort_procs(&mut rows, Col::Mem, true);
        assert_eq!(rows[0].pid, 3);
    }

    #[test]
    fn bundle_icons_come_from_the_app() {
        assert_eq!(
            icon_path(Path::new("/Applications/Mail.app/Contents/MacOS/Mail")),
            PathBuf::from("/Applications/Mail.app")
        );
        assert_eq!(
            icon_path(Path::new("/usr/bin/zsh")),
            PathBuf::from("/usr/bin/zsh")
        );
    }
}
