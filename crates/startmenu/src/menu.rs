//! The start menu panel itself. It lives inside a viewport the shell opens and
//! closes; it never quits the process, it just asks to be hidden.

use crate::theme;
use eframe::egui::{self, Align, Color32, Key, Layout, RichText, Sense, Vec2};
use shell_core::{App, Folder, State, Store, launch};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

pub const WIDTH: f32 = 420.0;
pub const HEIGHT: f32 = 540.0;
const LEFT_WIDTH: f32 = 260.0;
const ROW_HEIGHT: f32 = 34.0;
/// Indent per folder level in All Programs.
const INDENT: f32 = 18.0;

pub struct Menu {
    store: Store,
    pub state: State,
    apps: Vec<App>,
    /// All Programs, as folders (rebuilt when `apps` changes).
    tree: Folder,
    /// Expanded folders in All Programs, as paths of folder names.
    open_folders: HashSet<Vec<String>>,
    /// Scroll the selected row into view on the next frame.
    scroll_to_selected: bool,
    /// Real app icons from the OS, loaded in the background (made on first draw).
    textures: Option<shell_ui::TextureCache>,
    rescan: Option<Receiver<Vec<App>>>,
    query: String,
    selected: usize,
    all_programs: bool,
    was_focused: bool,
    /// Set when the menu wants to be hidden (launched something, Esc, lost focus).
    pub close_requested: bool,
    /// True when the close was caused by losing focus, so the shell can ignore
    /// the Start-button click that caused it instead of reopening immediately.
    pub closed_by_blur: bool,
    /// The user asked to quit the whole start menu process.
    pub quit_requested: bool,
    /// Keep the menu open even when it loses focus (screenshot mode).
    pub sticky: bool,
    /// "Shut down…" was clicked: asking for confirmation before shutting down.
    pub confirm_shutdown: bool,
    /// The global shortcut as shown to people ("⌥Space"), if one is active.
    pub hotkey_label: Option<String>,
    error: Option<String>,
}

/// One entry in the left pane.
#[derive(Clone)]
enum Row {
    App {
        app: App,
        depth: usize,
    },
    Folder {
        path: Vec<String>,
        depth: usize,
        open: bool,
    },
    Header(&'static str),
    /// Help and Support, found by searching `help`, `manual` or `support`.
    Help,
}

impl Row {
    fn app(app: App) -> Self {
        Row::App { app, depth: 0 }
    }
}

/// Appends `folder`'s rows: apps first, then subfolders (expanded ones
/// followed by their contents), as in Windows 7's All Programs.
fn push_tree(
    rows: &mut Vec<Row>,
    folder: &Folder,
    path: &mut Vec<String>,
    open: &HashSet<Vec<String>>,
) {
    let depth = path.len();
    for app in &folder.apps {
        rows.push(Row::App {
            app: app.clone(),
            depth,
        });
    }
    for sub in &folder.folders {
        path.push(sub.name.clone());
        let is_open = open.contains(path);
        rows.push(Row::Folder {
            path: path.clone(),
            depth,
            open: is_open,
        });
        if is_open {
            push_tree(rows, sub, path, open);
        }
        path.pop();
    }
}

impl Menu {
    pub fn new() -> Self {
        let store = Store::new("startmenu");
        let state = store.load();
        let apps = state.app_cache.clone();
        Self {
            store,
            state,
            tree: Folder::tree(&apps),
            open_folders: HashSet::new(),
            scroll_to_selected: false,
            textures: None,
            apps,
            rescan: None,
            query: String::new(),
            selected: 0,
            all_programs: false,
            was_focused: false,
            close_requested: false,
            closed_by_blur: false,
            sticky: false,
            confirm_shutdown: false,
            hotkey_label: None,
            quit_requested: false,
            error: None,
        }
    }

    /// Reset per-open UI state and refresh the app list in the background.
    /// The cached list is shown immediately; fresh results swap in when ready.
    pub fn on_open(&mut self, ctx: &egui::Context) {
        self.query.clear();
        self.selected = 0;
        self.all_programs = false;
        self.open_folders.clear();
        self.confirm_shutdown = false;
        self.was_focused = false;
        self.close_requested = false;
        self.closed_by_blur = false;
        self.error = None;
        if self.rescan.is_none() {
            let (tx, rx) = mpsc::channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(shell_core::discover_apps());
                ctx.request_repaint();
            });
            self.rescan = Some(rx);
        }
    }

    pub fn set_query(&mut self, q: String) {
        self.query = q;
    }

    pub fn save(&mut self) {
        if let Err(e) = self.store.save(&self.state) {
            self.error = Some(format!("Couldn't save settings: {e}"));
        }
    }

    fn app_for(&self, path: &Path) -> Option<App> {
        self.apps.iter().find(|a| a.path == path).cloned()
    }

    /// Rows to show in the left pane for the current mode.
    fn rows(&self) -> Vec<Row> {
        if !self.query.trim().is_empty() {
            let mut hits: Vec<Row> = shell_core::search(&self.apps, &self.query)
                .into_iter()
                .take(12)
                .map(|a| Row::app(a.clone()))
                .collect();
            if matches_help(&self.query) {
                hits.push(Row::Help);
            }
            return if hits.is_empty() {
                vec![Row::Header("No items match your search.")]
            } else {
                hits
            };
        }
        if self.all_programs {
            let mut rows = Vec::new();
            push_tree(&mut rows, &self.tree, &mut Vec::new(), &self.open_folders);
            return rows;
        }
        let mut rows: Vec<Row> = self
            .state
            .pinned
            .iter()
            .filter_map(|p| self.app_for(p))
            .map(Row::app)
            .collect();
        let recent: Vec<Row> = self
            .state
            .recent
            .iter()
            .filter(|p| !self.state.is_pinned(p))
            .filter_map(|p| self.app_for(p))
            .map(Row::app)
            .collect();
        if !recent.is_empty() {
            if !rows.is_empty() {
                rows.push(Row::Header("Recent"));
            }
            rows.extend(recent);
        }
        if rows.is_empty() {
            rows.push(Row::Header("Type to search, or open All Programs."));
        }
        rows
    }

    fn launch(&mut self, path: &Path) {
        match launch::open(path) {
            Ok(()) => {
                self.state.record_launch(path);
                self.save();
                self.close_requested = true;
            }
            Err(e) => self.error = Some(format!("Couldn't open {}: {e}", path.display())),
        }
    }

    /// Opens the online manual for this version, or the copy shipped with
    /// the install when no browser can be opened.
    fn open_help(&mut self) {
        let url = manual_url(env!("CARGO_PKG_VERSION"));
        match launch::open(Path::new(&url)) {
            Ok(()) => self.close_requested = true,
            Err(web) => match local_manual().map(|p| launch::open(&p)) {
                Some(Ok(())) => self.close_requested = true,
                Some(Err(e)) => self.error = Some(format!("Couldn't open the user manual: {e}")),
                None => self.error = Some(format!("Couldn't open the user manual: {web}")),
            },
        }
    }

    fn poll_rescan(&mut self) {
        let Some(rx) = &self.rescan else { return };
        if let Ok(apps) = rx.try_recv() {
            self.apps = apps;
            self.tree = Folder::tree(&self.apps);
            self.state.app_cache = self.apps.clone();
            self.rescan = None;
            self.save();
        }
    }

    /// Hide when the user clicks elsewhere, as a start menu should.
    fn close_on_blur(&mut self, ctx: &egui::Context) {
        if self.sticky {
            return;
        }
        let focused = ctx.input(|i| i.viewport().focused).unwrap_or(true);
        if focused {
            self.was_focused = true;
        } else if self.was_focused {
            self.close_requested = true;
            self.closed_by_blur = true;
        }
    }

    fn handle_keys(&mut self, ctx: &egui::Context, rows: &[Row]) {
        let selectable: Vec<usize> = rows
            .iter()
            .enumerate()
            .filter(|(_, r)| !matches!(r, Row::Header(_)))
            .map(|(i, _)| i)
            .collect();
        let pos = selectable.iter().position(|&i| i == self.selected);
        let (down, up, enter, esc, left, right) = ctx.input(|i| {
            (
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::Enter),
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
            )
        });
        if let (Some(&first), Some(&last)) = (selectable.first(), selectable.last()) {
            if down {
                self.selected = pos
                    .and_then(|p| selectable.get(p + 1).copied())
                    .unwrap_or(first);
            }
            if up {
                self.selected = pos
                    .and_then(|p| p.checked_sub(1))
                    .map(|p| selectable[p])
                    .unwrap_or(last);
            }
            if pos.is_none() {
                self.selected = first;
            }
        }
        if self.confirm_shutdown {
            // While asking, Esc only cancels the question and nothing else
            // reacts to Enter, so a stray key can't shut the computer down.
            if esc {
                self.confirm_shutdown = false;
            }
            return;
        }
        match rows.get(self.selected) {
            Some(Row::App { app, .. }) if enter => {
                let path = app.path.clone();
                self.launch(&path);
            }
            Some(Row::Folder { path, open, .. })
                if enter || (right && !open) || (left && *open) =>
            {
                self.toggle_folder(path);
            }
            // ← on an item inside a folder closes that folder and selects it.
            Some(Row::App { depth, .. } | Row::Folder { depth, .. }) if left && *depth > 0 => {
                let depth = *depth;
                if let Some(i) = rows[..self.selected]
                    .iter()
                    .rposition(|r| matches!(r, Row::Folder { depth: d, .. } if *d == depth - 1))
                    && let Row::Folder { path, .. } = &rows[i]
                {
                    let path = path.clone();
                    self.selected = i;
                    self.toggle_folder(&path);
                }
            }
            Some(Row::Help) if enter => self.open_help(),
            _ => {}
        }
        if esc {
            if !self.query.is_empty() {
                self.query.clear();
            } else if self.all_programs {
                self.all_programs = false;
                self.open_folders.clear();
            } else {
                self.close_requested = true;
            }
        }
    }

    /// Switches to All Programs with the top-level folder `open` expanded
    /// (dev aid for screenshots).
    pub fn show_all_programs(&mut self, open: &str) {
        self.all_programs = true;
        if !open.is_empty() {
            self.open_folders.insert(vec![open.to_string()]);
            if let Some(i) = self.rows().iter().position(
                |r| matches!(r, Row::Folder { path, .. } if path.len() == 1 && path[0] == open),
            ) {
                self.selected = i;
                self.scroll_to_selected = true;
            }
        }
    }

    /// How to open the menu again, until dismissed: an app that runs in
    /// the background should say how to reach it.
    fn tip(&mut self, ui: &mut egui::Ui) {
        let text = tip_text(self.hotkey_label.as_deref());
        egui::Frame::new()
            .fill(theme::TIP_BG)
            .stroke(egui::Stroke::new(1.0, theme::hover_stroke()))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("Open this menu anytime")
                        .strong()
                        .color(theme::TEXT),
                );
                ui.label(RichText::new(text).color(theme::TEXT).size(12.5));
                // A fixed-height row, so it doesn't stretch the tip.
                let row = Vec2::new(ui.available_width(), 24.0);
                ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Got it").clicked() {
                        self.state.tip_dismissed = true;
                        self.save();
                    }
                });
            });
        ui.add_space(6.0);
    }

    fn toggle_folder(&mut self, path: &[String]) {
        if !self.open_folders.remove(path) {
            self.open_folders.insert(path.to_vec());
        } else {
            // Closing a folder closes everything inside it too.
            self.open_folders.retain(|p| !p.starts_with(path));
        }
    }

    /// Draw the menu into the current viewport.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.textures
            .get_or_insert_with(|| shell_ui::TextureCache::new(&ctx, 4))
            .begin_frame();
        self.poll_rescan();
        self.close_on_blur(&ctx);
        let rows = self.rows();
        self.handle_keys(&ctx, &rows);

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                let full = ui.max_rect();
                let painter = ui.painter();
                painter.rect_filled(full, 6.0, theme::BORDER);
                let inner = full.shrink(3.0);
                let (left, right) = inner.split_left_right_at_x(inner.left() + LEFT_WIDTH);
                painter.rect_filled(left, 4.0, theme::LEFT_BG);
                paint_gradient(painter, right, theme::RIGHT_TOP, theme::RIGHT_BOTTOM);

                ui.scope_builder(egui::UiBuilder::new().max_rect(left.shrink(6.0)), |ui| {
                    self.left_pane(ui, &rows)
                });
                ui.scope_builder(egui::UiBuilder::new().max_rect(right.shrink(10.0)), |ui| {
                    self.right_pane(ui)
                });
            });
    }

    fn left_pane(&mut self, ui: &mut egui::Ui, rows: &[Row]) {
        let ctx = ui.ctx().clone();
        let mut to_launch: Option<PathBuf> = None;
        let mut to_pin: Option<PathBuf> = None;
        let mut to_reveal: Option<PathBuf> = None;
        let mut to_toggle: Option<Vec<String>> = None;
        let mut to_help = false;
        let scroll_now = std::mem::take(&mut self.scroll_to_selected);
        let arrows = ctx.input(|i| i.key_pressed(Key::ArrowDown) || i.key_pressed(Key::ArrowUp));

        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            // Search box (always focused, like Win7: just start typing).
            let search = egui::TextEdit::singleline(&mut self.query)
                .hint_text("Search programs and files")
                .desired_width(f32::INFINITY)
                .margin(Vec2::new(8.0, 6.0));
            let resp = ui.add(search);
            if !resp.has_focus() {
                resp.request_focus();
            }
            if resp.changed() {
                self.selected = 0;
            }

            if let Some(err) = &self.error {
                ui.label(RichText::new(err).color(Color32::DARK_RED).small());
            }

            ui.separator();
            if self.query.is_empty() {
                let label = if self.all_programs {
                    "◂  Back"
                } else {
                    "All Programs  ▸"
                };
                if ui
                    .add(
                        egui::Button::new(RichText::new(label).color(theme::TEXT))
                            .frame(false)
                            .min_size(Vec2::new(ui.available_width(), 26.0)),
                    )
                    .clicked()
                {
                    self.all_programs = !self.all_programs;
                    self.open_folders.clear();
                    self.selected = 0;
                }
                ui.separator();
            }

            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                if !self.state.tip_dismissed && self.query.is_empty() && !self.all_programs {
                    self.tip(ui);
                }
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        for (i, row) in rows.iter().enumerate() {
                            match row {
                                Row::Header(text) => {
                                    ui.add_space(4.0);
                                    ui.label(RichText::new(*text).color(theme::MUTED).small());
                                    ui.add_space(2.0);
                                }
                                Row::Help => {
                                    let resp = help_row(ui, i == self.selected);
                                    if i == self.selected && (scroll_now || arrows) {
                                        resp.scroll_to_me(Some(Align::Center));
                                    }
                                    if resp.hovered() {
                                        self.selected = i;
                                    }
                                    if resp.clicked() {
                                        to_help = true;
                                    }
                                }
                                Row::Folder { path, depth, open } => {
                                    let name = path.last().map(String::as_str).unwrap_or("");
                                    let resp =
                                        folder_row(ui, name, *depth, *open, i == self.selected);
                                    if i == self.selected && (scroll_now || arrows) {
                                        resp.scroll_to_me(Some(Align::Center));
                                    }
                                    if resp.hovered() {
                                        self.selected = i;
                                    }
                                    if resp.clicked() {
                                        to_toggle = Some(path.clone());
                                    }
                                }
                                Row::App { app, depth } => {
                                    let pinned = self.state.is_pinned(&app.path);
                                    // 24 pt icons; 64 px is sharp on Retina screens.
                                    let icon = self
                                        .textures
                                        .as_mut()
                                        .and_then(|t| t.get(&app.path, 64, shell_ui::Source::Icon));
                                    let resp = app_row(ui, app, icon, *depth, i == self.selected);
                                    if i == self.selected && (scroll_now || arrows) {
                                        resp.scroll_to_me(Some(Align::Center));
                                    }
                                    if resp.hovered() {
                                        self.selected = i;
                                    }
                                    if resp.clicked() {
                                        to_launch = Some(app.path.clone());
                                    }
                                    resp.context_menu(|ui| {
                                        if ui.button("Open").clicked() {
                                            to_launch = Some(app.path.clone());
                                            ui.close();
                                        }
                                        if ui
                                            .button(if pinned {
                                                "Unpin from Start Menu"
                                            } else {
                                                "Pin to Start Menu"
                                            })
                                            .clicked()
                                        {
                                            to_pin = Some(app.path.clone());
                                            ui.close();
                                        }
                                        if ui.button("Open file location").clicked() {
                                            to_reveal = Some(app.path.clone());
                                            ui.close();
                                        }
                                    });
                                }
                            }
                        }
                    });
            });
        });

        if to_help {
            self.open_help();
        }
        if let Some(p) = to_toggle {
            self.toggle_folder(&p);
        }
        if let Some(p) = to_pin {
            self.state.toggle_pin(&p);
            self.save();
        }
        if let Some(p) = to_reveal {
            match launch::reveal(&p) {
                // Get out of the way so the Finder/Explorer window is visible.
                Ok(()) => self.close_requested = true,
                Err(e) => self.error = Some(format!("Couldn't show {}: {e}", p.display())),
            }
        }
        if let Some(p) = to_launch {
            self.launch(&p);
        }
    }

    fn right_pane(&mut self, ui: &mut egui::Ui) {
        let user = whoami();
        ui.add_space(6.0);
        ui.label(
            RichText::new(user)
                .color(theme::RIGHT_TEXT)
                .size(17.0)
                .strong(),
        );
        ui.add_space(10.0);

        let mut target: Option<PathBuf> = None;
        let mut help = false;
        for (label, path) in places() {
            let Some(path) = path else { continue };
            let resp = place_row(ui, label);
            if resp.clicked() {
                target = Some(path);
            }
        }
        // Last in the list, as in Windows 7.
        if place_row(ui, "Help and Support")
            .on_hover_text("Read the rustwin user manual")
            .clicked()
        {
            help = true;
        }
        if let Some(p) = target {
            self.launch(&p);
        }
        if help {
            self.open_help();
        }

        ui.with_layout(Layout::bottom_up(Align::Max), |ui| {
            let button = |text: &str, fill: Color32| {
                egui::Button::new(RichText::new(text).color(theme::RIGHT_TEXT))
                    .fill(fill)
                    .min_size(Vec2::new(96.0, 28.0))
            };
            if self.confirm_shutdown {
                // Ask first: shutting down closes every app. Stacked to fit the
                // narrow column (this layout runs bottom-up).
                let full = Vec2::new(ui.available_width(), 28.0);
                // Full-width buttons with centred labels.
                let wide = |ui: &mut egui::Ui, b: egui::Button<'_>| {
                    ui.allocate_ui_with_layout(
                        full,
                        Layout::centered_and_justified(egui::Direction::LeftToRight),
                        |ui| ui.add(b),
                    )
                    .inner
                };
                if wide(ui, button("Cancel", theme::SHUTDOWN)).clicked() {
                    self.confirm_shutdown = false;
                }
                ui.add_space(4.0);
                if wide(ui, button("Shut down", theme::DANGER))
                    .on_hover_text("Close all apps and turn off the computer")
                    .clicked()
                {
                    self.confirm_shutdown = false;
                    match launch::shutdown() {
                        Ok(()) => self.close_requested = true,
                        Err(e) => self.error = Some(format!("Couldn't shut down: {e}")),
                    }
                }
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(
                        RichText::new("Unsaved work in open apps may be lost.")
                            .color(theme::RIGHT_TEXT)
                            .size(12.0),
                    )
                    .wrap(),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new("Shut down the computer?")
                            .color(theme::RIGHT_TEXT)
                            .strong(),
                    )
                    .wrap(),
                );
            } else if ui
                .add(button("Shut down…", theme::SHUTDOWN))
                .on_hover_text("Shut down the computer (asks first)")
                .clicked()
            {
                self.confirm_shutdown = true;
            }
            ui.add_space(4.0);
            // Fixed-height row so it doesn't swallow the remaining space.
            let row = Vec2::new(ui.available_width(), 20.0);
            ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(small_link("Quit"))
                    .on_hover_text("Quit the start menu (button and shortcut)")
                    .clicked()
                {
                    self.quit_requested = true;
                }
                ui.label(RichText::new("·").color(theme::RIGHT_TEXT).size(12.0));
                let label = if self.state.show_button {
                    "Hide Start button"
                } else {
                    "Show Start button"
                };
                if ui.add(small_link(label)).clicked() {
                    self.state.show_button = !self.state.show_button;
                    self.save();
                }
            });
        });
    }
}

/// A folder in All Programs: folder icon, name and an open/closed arrow.
fn folder_row(
    ui: &mut egui::Ui,
    name: &str,
    depth: usize,
    open: bool,
    selected: bool,
) -> egui::Response {
    let (full, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_HEIGHT), Sense::click());
    let p = ui.painter();
    if selected {
        p.rect(
            full,
            3.0,
            theme::hover(),
            egui::Stroke::new(1.0, theme::hover_stroke()),
            egui::StrokeKind::Inside,
        );
    }
    let rect = full.with_min_x(full.left() + depth as f32 * INDENT);
    let icon = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 20.0, rect.center().y),
        Vec2::splat(24.0),
    );
    shell_ui::icons::paint_kind(p, icon, shell_core::filekind::Kind::Folder, "");
    let text_rect = rect
        .with_min_x(rect.left() + 40.0)
        .with_max_x(full.right() - 20.0);
    let galley = p.layout(
        name.to_string(),
        egui::FontId::proportional(14.0),
        theme::TEXT,
        text_rect.width().max(10.0),
    );
    p.with_clip_rect(text_rect).galley(
        egui::pos2(text_rect.left(), rect.center().y - galley.size().y / 2.0),
        galley,
        theme::TEXT,
    );
    p.text(
        egui::pos2(full.right() - 10.0, full.center().y),
        egui::Align2::CENTER_CENTER,
        if open { "▾" } else { "▸" },
        egui::FontId::proportional(12.0),
        theme::MUTED,
    );
    resp
}

fn app_row(
    ui: &mut egui::Ui,
    app: &App,
    icon_tex: Option<egui::TextureHandle>,
    depth: usize,
    selected: bool,
) -> egui::Response {
    let (full, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_HEIGHT), Sense::click());
    let rect = full.with_min_x(full.left() + depth as f32 * INDENT);
    let p = ui.painter();
    if selected {
        p.rect(
            full,
            3.0,
            theme::hover(),
            egui::Stroke::new(1.0, theme::hover_stroke()),
            egui::StrokeKind::Inside,
        );
    }
    let icon = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 20.0, rect.center().y),
        Vec2::splat(24.0),
    );
    if let Some(tex) = icon_tex {
        p.image(
            tex.id(),
            icon,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        // Until the real icon arrives (or if the OS has none): a letter tile.
        p.rect_filled(icon, 4.0, theme::tile_color(&app.name));
        let initial = app
            .name
            .chars()
            .next()
            .unwrap_or('?')
            .to_uppercase()
            .to_string();
        p.text(
            icon.center(),
            egui::Align2::CENTER_CENTER,
            initial,
            egui::FontId::proportional(14.0),
            Color32::WHITE,
        );
    }
    let text_rect = rect
        .with_min_x(rect.left() + 40.0)
        .shrink2(Vec2::new(0.0, 0.0));
    let galley = ui.painter().layout(
        app.name.clone(),
        egui::FontId::proportional(14.0),
        theme::TEXT,
        text_rect.width() - 4.0,
    );
    p.with_clip_rect(text_rect).galley(
        egui::pos2(text_rect.left(), rect.center().y - galley.size().y / 2.0),
        galley,
        theme::TEXT,
    );
    resp.on_hover_text(app.path.display().to_string())
}

fn small_link(text: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(text).color(theme::RIGHT_TEXT).size(12.0)).frame(false)
}

fn place_row(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 3.0, theme::RIGHT_HOVER);
    }
    ui.painter().text(
        egui::pos2(rect.left() + 8.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(14.0),
        theme::RIGHT_TEXT,
    );
    resp
}

/// The Help and Support result in the left pane.
fn help_row(ui: &mut egui::Ui, selected: bool) -> egui::Response {
    let (full, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_HEIGHT), Sense::click());
    let p = ui.painter();
    if selected {
        p.rect(
            full,
            3.0,
            theme::hover(),
            egui::Stroke::new(1.0, theme::hover_stroke()),
            egui::StrokeKind::Inside,
        );
    }
    p.text(
        egui::pos2(full.left() + 10.0, full.center().y),
        egui::Align2::LEFT_CENTER,
        "Help and Support",
        egui::FontId::proportional(14.0),
        theme::TEXT,
    );
    resp.on_hover_text("Read the rustwin user manual")
}

fn paint_gradient(p: &egui::Painter, rect: egui::Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    p.add(mesh);
}

/// The ways to open the menu, for the tip.
fn tip_text(hotkey: Option<&str>) -> String {
    let mut ways = Vec::new();
    if cfg!(target_os = "macos") {
        ways.push("click Rustwin Start Menu in the Dock".to_string());
    }
    ways.push("click the Start button".to_string());
    if let Some(k) = hotkey {
        ways.push(format!("press {k}"));
    }
    let last = ways.pop().unwrap_or_default();
    let text = if ways.is_empty() {
        last
    } else {
        format!("{}, or {last}", ways.join(", "))
    };
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => format!("{}{}.", c.to_uppercase(), chars.as_str()),
        None => text,
    }
}

fn whoami() -> String {
    std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| "User".into())
}

/// The user manual for release `version` (tags are `vX.Y.Z`).
fn manual_url(version: &str) -> String {
    format!("https://github.com/Sepiidae/rustwin/blob/v{version}/docs/manual.md")
}

/// The manual shipped with the install, if present: next to the executable
/// (Windows, zips) or in the app bundle's `Contents/Resources` (macOS pkg).
fn local_manual() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let mut candidates = vec![dir.join("manual.md")];
    if let Some(contents) = dir.parent() {
        candidates.push(contents.join("Resources").join("manual.md"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// True when a search query is a word start of `help`, `manual` or `support`.
fn matches_help(query: &str) -> bool {
    let q = query.trim().to_lowercase();
    !q.is_empty()
        && ["help", "manual", "support", "help and support"]
            .iter()
            .any(|k| k.starts_with(&q))
}

/// Right-pane shortcuts. Missing locations are skipped.
fn places() -> Vec<(&'static str, Option<PathBuf>)> {
    let home = dirs::home_dir();
    let mut v = vec![
        ("Documents", dirs::document_dir()),
        ("Pictures", dirs::picture_dir()),
        ("Music", dirs::audio_dir()),
        ("Downloads", dirs::download_dir()),
    ];
    if cfg!(target_os = "macos") {
        v.push(("Home", home));
        v.push(("Applications", Some("/Applications".into())));
        v.push((
            "System Settings",
            Some("/System/Applications/System Settings.app".into()),
        ));
    } else if cfg!(windows) {
        v.push(("Computer", Some("shell:MyComputerFolder".into())));
        v.push(("Control Panel", Some("shell:ControlPanelFolder".into())));
    } else {
        v.push(("Home", home));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::{manual_url, matches_help, tip_text};

    #[test]
    fn manual_url_points_at_the_release_tag() {
        assert_eq!(
            manual_url("0.5.0"),
            "https://github.com/Sepiidae/rustwin/blob/v0.5.0/docs/manual.md"
        );
    }

    #[test]
    fn search_finds_help() {
        for q in ["help", "Manual", " supp", "man"] {
            assert!(matches_help(q), "{q}");
        }
        assert!(!matches_help("") && !matches_help("calc"));
    }

    #[test]
    fn tip_lists_every_way_to_open_the_menu() {
        let t = tip_text(Some("⌥Space"));
        assert!(t.starts_with(if cfg!(target_os = "macos") {
            "Click Rustwin"
        } else {
            "Click the Start"
        }));
        assert!(t.ends_with(", or press ⌥Space."));
        assert!(
            tip_text(None).ends_with("click the Start button.")
                || tip_text(None) == "Click the Start button."
        );
    }
}
