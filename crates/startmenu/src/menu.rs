//! The start menu panel itself. It lives inside a viewport the shell opens and
//! closes; it never quits the process, it just asks to be hidden.

use crate::theme;
use eframe::egui::{self, Align, Color32, Key, Layout, RichText, Sense, Vec2};
use shell_core::{App, State, Store, launch};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

pub const WIDTH: f32 = 420.0;
pub const HEIGHT: f32 = 540.0;
const LEFT_WIDTH: f32 = 260.0;
const ROW_HEIGHT: f32 = 34.0;

pub struct Menu {
    store: Store,
    pub state: State,
    apps: Vec<App>,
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
    error: Option<String>,
}

/// One entry in the left pane.
#[derive(Clone)]
enum Row {
    App(App),
    Header(&'static str),
}

impl Menu {
    pub fn new() -> Self {
        let store = Store::new("startmenu");
        let state = store.load();
        let apps = state.app_cache.clone();
        Self {
            store,
            state,
            apps,
            rescan: None,
            query: String::new(),
            selected: 0,
            all_programs: false,
            was_focused: false,
            close_requested: false,
            closed_by_blur: false,
            sticky: false,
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
            let hits: Vec<Row> = shell_core::search(&self.apps, &self.query)
                .into_iter()
                .take(12)
                .map(|a| Row::App(a.clone()))
                .collect();
            return if hits.is_empty() {
                vec![Row::Header("No items match your search.")]
            } else {
                hits
            };
        }
        if self.all_programs {
            return self.apps.iter().cloned().map(Row::App).collect();
        }
        let mut rows: Vec<Row> = self
            .state
            .pinned
            .iter()
            .filter_map(|p| self.app_for(p))
            .map(Row::App)
            .collect();
        let recent: Vec<Row> = self
            .state
            .recent
            .iter()
            .filter(|p| !self.state.is_pinned(p))
            .filter_map(|p| self.app_for(p))
            .map(Row::App)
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

    fn poll_rescan(&mut self) {
        let Some(rx) = &self.rescan else { return };
        if let Ok(apps) = rx.try_recv() {
            self.apps = apps;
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
            .filter(|(_, r)| matches!(r, Row::App(_)))
            .map(|(i, _)| i)
            .collect();
        let pos = selectable.iter().position(|&i| i == self.selected);
        let (down, up, enter, esc) = ctx.input(|i| {
            (
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::Enter),
                i.key_pressed(Key::Escape),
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
        if enter && let Some(Row::App(app)) = rows.get(self.selected) {
            let path = app.path.clone();
            self.launch(&path);
        }
        if esc {
            if !self.query.is_empty() {
                self.query.clear();
            } else if self.all_programs {
                self.all_programs = false;
            } else {
                self.close_requested = true;
            }
        }
    }

    /// Draw the menu into the current viewport.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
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
                    self.selected = 0;
                }
                ui.separator();
            }

            ui.with_layout(Layout::top_down(Align::Min), |ui| {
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
                                Row::App(app) => {
                                    let pinned = self.state.is_pinned(&app.path);
                                    let resp = app_row(ui, app, i == self.selected);
                                    if i == self.selected
                                        && ctx.input(|inp| {
                                            inp.key_pressed(Key::ArrowDown)
                                                || inp.key_pressed(Key::ArrowUp)
                                        })
                                    {
                                        resp.scroll_to_me(None);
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
        for (label, path) in places() {
            let Some(path) = path else { continue };
            let resp = place_row(ui, label);
            if resp.clicked() {
                target = Some(path);
            }
        }
        if let Some(p) = target {
            self.launch(&p);
        }

        ui.with_layout(Layout::bottom_up(Align::Max), |ui| {
            let btn = egui::Button::new(RichText::new("Shut down").color(theme::RIGHT_TEXT))
                .fill(theme::SHUTDOWN)
                .min_size(Vec2::new(96.0, 28.0));
            if ui
                .add(btn)
                .on_hover_text("Shut down the computer")
                .clicked()
                && let Err(e) = launch::shutdown()
            {
                self.error = Some(format!("Couldn't shut down: {e}"));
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

fn app_row(ui: &mut egui::Ui, app: &App, selected: bool) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_HEIGHT), Sense::click());
    let p = ui.painter();
    if selected {
        p.rect(
            rect,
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

fn whoami() -> String {
    std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| "User".into())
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
