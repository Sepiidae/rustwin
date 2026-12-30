//! Window chrome: address bar, command bar, navigation pane, status bar.

use crate::app::{Action, DragPaths, Explorer, SortByDef, View};
use crate::theme;
use eframe::egui::{self, Align, Color32, Layout, RichText, Sense, Vec2};
use shell_core::copy::format_bytes;
use std::path::{Path, PathBuf};

impl Explorer {
    pub fn layout(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("address")
            .frame(bar_frame())
            .show(ui, |ui| self.address_bar(ui));
        egui::Panel::top("commands")
            .frame(bar_frame())
            .show(ui, |ui| self.command_bar(ui));
        egui::Panel::bottom("status")
            .frame(
                egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric(8, 3))
                    .fill(theme::NAV_BG),
            )
            .show(ui, |ui| self.status_bar(ui));
        egui::Panel::left("nav")
            .default_size(200.0)
            .size_range(140.0..=400.0)
            .resizable(true)
            .frame(
                egui::Frame::NONE
                    .fill(theme::NAV_BG)
                    .inner_margin(egui::Margin::same(6)),
            )
            .show(ui, |ui| self.nav_pane(ui));
        if self.settings.show_preview {
            egui::Panel::right("preview")
                .default_size(280.0)
                .size_range(180.0..=600.0)
                .resizable(true)
                .frame(
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(250, 251, 253))
                        .inner_margin(egui::Margin::same(10)),
                )
                .show(ui, |ui| self.preview_pane(ui));
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Color32::WHITE))
            .show(ui, |ui| self.file_view(ui));
    }

    fn address_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if ui
                .add_enabled(self.can_back(), nav_button("◀"))
                .on_hover_text("Back (Alt+Left)")
                .clicked()
            {
                self.actions.push(Action::Back);
            }
            if ui
                .add_enabled(self.can_forward(), nav_button("▶"))
                .on_hover_text("Forward (Alt+Right)")
                .clicked()
            {
                self.actions.push(Action::Forward);
            }
            if ui
                .add_enabled(self.dir.parent().is_some(), nav_button("▲"))
                .on_hover_text("Up (Alt+Up)")
                .clicked()
            {
                self.actions.push(Action::Up);
            }
            ui.add_space(6.0);

            let search_w = 220.0;
            let addr_w = (ui.available_width() - search_w - 12.0).max(120.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(addr_w, 26.0), Sense::hover());
            ui.painter().rect(
                rect,
                3.0,
                Color32::WHITE,
                egui::Stroke::new(1.0, Color32::from_rgb(170, 185, 205)),
                egui::StrokeKind::Inside,
            );
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(rect.shrink2(Vec2::new(4.0, 2.0)))
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    self.address_contents(ui);
                },
            );

            ui.add_space(6.0);
            let hint = format!(
                "Search {}",
                self.dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            );
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text(hint)
                    .desired_width(search_w)
                    .margin(Vec2::new(6.0, 4.0)),
            );
            if resp.changed() {
                self.rebuild_visible();
            }
            if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::F)) {
                resp.request_focus();
            }
        });
    }

    fn address_contents(&mut self, ui: &mut egui::Ui) {
        if let Some(text) = &mut self.address_edit {
            let resp = ui.add(
                egui::TextEdit::singleline(text)
                    .frame(egui::Frame::NONE)
                    .desired_width(f32::INFINITY),
            );
            resp.request_focus();
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                let target = expand_tilde(text.trim());
                self.actions.push(Action::Navigate(target));
            } else if ui.input(|i| i.key_pressed(egui::Key::Escape)) || resp.lost_focus() {
                self.address_edit = None;
            }
            return;
        }
        // Breadcrumbs: Home ▸ Documents (or Computer ▸ … outside home);
        // click a crumb to go there.
        let crumbs = crumbs(&self.dir, dirs::home_dir().as_deref());
        ui.spacing_mut().item_spacing.x = 0.0;
        for (i, (name, path)) in crumbs.iter().enumerate() {
            let resp = ui.add(
                egui::Button::new(RichText::new(name).color(Color32::BLACK))
                    .frame(false)
                    .small(),
            );
            if resp.clicked() {
                self.actions.push(Action::Navigate(path.clone()));
            }
            drop_target(&resp, path, &mut self.actions);
            if i + 1 < crumbs.len() {
                ui.label(RichText::new(" ▸ ").color(theme::MUTED).small());
            }
        }
        // Clicking the empty part of the bar switches to typing a path.
        let rest = ui.allocate_response(ui.available_size(), Sense::click());
        if rest.clicked() {
            self.address_edit = Some(self.dir.display().to_string());
        }
    }

    fn command_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let has_sel = !self.selected.is_empty();
            ui.menu_button("Organize ▾", |ui| {
                if ui
                    .add_enabled(
                        has_sel,
                        egui::Button::new("Cut").shortcut_text(shortcut("X")),
                    )
                    .clicked()
                {
                    self.actions.push(Action::Cut);
                }
                if ui
                    .add_enabled(
                        has_sel,
                        egui::Button::new("Copy").shortcut_text(shortcut("C")),
                    )
                    .clicked()
                {
                    self.actions.push(Action::Copy);
                }
                if ui
                    .add_enabled(
                        !self.clipboard.paths.is_empty(),
                        egui::Button::new("Paste").shortcut_text(shortcut("V")),
                    )
                    .clicked()
                {
                    self.actions.push(Action::Paste(self.dir.clone()));
                }
                ui.separator();
                if ui
                    .add(egui::Button::new("Select all").shortcut_text(shortcut("A")))
                    .clicked()
                {
                    self.actions.push(Action::SelectAll);
                }
                ui.separator();
                if ui
                    .add_enabled(
                        has_sel,
                        egui::Button::new("Delete").shortcut_text(if cfg!(target_os = "macos") {
                            "⌘⌫"
                        } else {
                            "Del"
                        }),
                    )
                    .clicked()
                {
                    self.actions.push(Action::Delete);
                }
                if ui
                    .add_enabled(
                        self.selected.len() == 1,
                        egui::Button::new("Rename").shortcut_text("F2"),
                    )
                    .clicked()
                {
                    self.actions.push(Action::BeginRename);
                }
                ui.separator();
                if ui
                    .add(egui::Button::new("Properties").shortcut_text(
                        if cfg!(target_os = "macos") {
                            "⌘I"
                        } else {
                            "Alt+Enter"
                        },
                    ))
                    .clicked()
                {
                    self.actions.push(Action::Properties(self.selected_paths()));
                }
                if ui
                    .add(egui::Button::new("Copy path").shortcut_text(shortcut("Alt+C")))
                    .clicked()
                {
                    self.actions.push(Action::CopyPath);
                }
                ui.checkbox(&mut self.settings.show_hidden.clone(), "Show hidden files")
                    .clicked()
                    .then(|| self.actions.push(Action::ToggleHidden));
            });
            if has_sel && ui.button("Open").clicked() {
                for p in self.selected_paths().into_iter().take(16) {
                    self.actions.push(Action::Open(p));
                }
            }
            if ui
                .button("New folder")
                .on_hover_text(shortcut("Shift+N"))
                .clicked()
            {
                self.actions.push(Action::NewFolder);
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let preview_label = if self.settings.show_preview {
                    "Hide preview"
                } else {
                    "Show preview"
                };
                if ui.button(preview_label).clicked() {
                    self.actions.push(Action::TogglePreview);
                }
                ui.menu_button(format!("{} ▾", self.settings.view.label()), |ui| {
                    for v in View::ALL {
                        if ui.radio(self.settings.view == v, v.label()).clicked() {
                            self.actions.push(Action::SetView(v));
                            ui.close();
                        }
                    }
                    ui.separator();
                    ui.label(RichText::new("Sort by").small().color(theme::MUTED));
                    for (label, by) in [
                        ("Name", SortByDef::Name),
                        ("Date modified", SortByDef::Modified),
                        ("Type", SortByDef::Type),
                        ("Size", SortByDef::Size),
                    ] {
                        let arrow = if self.settings.sort_by == by {
                            if self.settings.ascending {
                                " ▲"
                            } else {
                                " ▼"
                            }
                        } else {
                            ""
                        };
                        if ui
                            .radio(self.settings.sort_by == by, format!("{label}{arrow}"))
                            .clicked()
                        {
                            self.actions.push(Action::Sort(by));
                        }
                    }
                });
            });
        });
    }

    fn nav_pane(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                let groups = std::mem::take(&mut self.places);
                for g in groups.iter().filter(|g| !g.items.is_empty()) {
                    ui.add_space(6.0);
                    ui.label(RichText::new(g.title).color(theme::HEADER_TEXT).strong());
                    for (name, path) in &g.items {
                        self.tree_node(ui, name, path, 1);
                    }
                }
                self.places = groups;
            });
    }

    fn tree_node(&mut self, ui: &mut egui::Ui, name: &str, path: &Path, depth: usize) {
        let expanded = self.tree.expanded.contains(path);
        let current = self.dir == path;
        let (rect, resp) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::click());
        let p = ui.painter();
        if current {
            p.rect(
                rect,
                3.0,
                theme::select(),
                egui::Stroke::new(1.0, theme::select_stroke()),
                egui::StrokeKind::Inside,
            );
        } else if resp.hovered() {
            p.rect_filled(rect, 3.0, theme::hover());
        }
        let indent = rect.left() + depth as f32 * 16.0;
        let arrow_rect = egui::Rect::from_min_size(
            egui::pos2(indent - 16.0, rect.top()),
            Vec2::new(16.0, rect.height()),
        );
        let arrow_hot = ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|pos| arrow_rect.expand(2.0).contains(pos));
        paint_chevron(
            p,
            arrow_rect.center(),
            expanded,
            arrow_hot || resp.hovered(),
        );
        let icon = egui::Rect::from_min_size(
            egui::pos2(indent + 2.0, rect.center().y - 8.0),
            Vec2::splat(16.0),
        );
        shell_ui::icons::paint_kind(p, icon, shell_core::filekind::Kind::Folder, "");
        p.text(
            egui::pos2(icon.right() + 6.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            name,
            egui::FontId::proportional(13.0),
            Color32::BLACK,
        );

        let arrow_clicked = resp.clicked()
            && ui
                .input(|i| i.pointer.interact_pos())
                .is_some_and(|pos| arrow_rect.expand(2.0).contains(pos));
        if arrow_clicked || resp.double_clicked() {
            self.tree.toggle(path);
        } else if resp.clicked() {
            self.actions.push(Action::Navigate(path.to_path_buf()));
        }
        drop_target(&resp, path, &mut self.actions);
        resp.context_menu(|ui| {
            if ui.button("Open in new window").clicked() {
                self.actions.push(Action::OpenNewWindow(path.to_path_buf()));
                ui.close();
            }
            if ui.button("Properties").clicked() {
                self.actions
                    .push(Action::Properties(vec![path.to_path_buf()]));
                ui.close();
            }
        });

        if expanded && depth < 12 {
            let kids: Vec<(String, std::path::PathBuf)> = self.tree.children(path).to_vec();
            for (n, p) in kids {
                self.tree_node(ui, &n, &p, depth + 1);
            }
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let n = self.visible.len();
            ui.label(format!("{n} item{}", if n == 1 { "" } else { "s" }));
            if !self.selected.is_empty() {
                let bytes: u64 = self
                    .visible
                    .iter()
                    .map(|&i| &self.entries[i])
                    .filter(|e| self.selected.contains(&e.path))
                    .map(|e| e.size)
                    .sum();
                ui.label(
                    RichText::new(format!(
                        "   {} selected   {}",
                        self.selected.len(),
                        if bytes > 0 {
                            format_bytes(bytes)
                        } else {
                            String::new()
                        }
                    ))
                    .color(theme::MUTED),
                );
            }
            if let Some((msg, at)) = &self.message
                && at.elapsed().as_secs_f32() < 4.0
            {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(msg).color(theme::HEADER_TEXT))
                });
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(500));
            }
        });
    }
}

/// Windows 7–style tree chevron: hollow ▷ when collapsed, filled ◢ when
/// expanded; blue while the row is hovered.
fn paint_chevron(p: &egui::Painter, c: egui::Pos2, expanded: bool, hot: bool) {
    let color = if hot {
        theme::chevron_hot()
    } else {
        theme::CHEVRON
    };
    let s = 4.5; // half-size: a 9 px triangle
    if expanded {
        let pts = vec![
            egui::pos2(c.x + s, c.y - s),
            egui::pos2(c.x + s, c.y + s),
            egui::pos2(c.x - s, c.y + s),
        ];
        p.add(egui::Shape::convex_polygon(
            pts,
            color,
            egui::Stroke::new(1.0, color),
        ));
    } else {
        let pts = vec![
            egui::pos2(c.x - s * 0.6, c.y - s),
            egui::pos2(c.x + s * 0.8, c.y),
            egui::pos2(c.x - s * 0.6, c.y + s),
        ];
        p.add(egui::Shape::closed_line(pts, egui::Stroke::new(1.4, color)));
    }
}

/// Accept items dragged onto a folder: move, or copy with Ctrl (Windows) / Option (macOS).
pub fn drop_target(resp: &egui::Response, target: &Path, actions: &mut Vec<Action>) {
    if let Some(payload) = resp.dnd_hover_payload::<DragPaths>()
        && !payload.0.iter().any(|p| p == target)
    {
        resp.ctx.debug_painter().rect_stroke(
            resp.rect,
            3.0,
            egui::Stroke::new(2.0, theme::drop()),
            egui::StrokeKind::Inside,
        );
    }
    if let Some(payload) = resp.dnd_release_payload::<DragPaths>() {
        let copy = resp.ctx.input(|i| {
            if cfg!(target_os = "macos") {
                i.modifiers.alt
            } else {
                i.modifiers.ctrl
            }
        });
        actions.push(Action::Drop {
            paths: payload.0.clone(),
            target: target.to_path_buf(),
            copy,
        });
    }
}

fn bar_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(theme::BAR_BOTTOM)
        .inner_margin(egui::Margin::symmetric(6, 4))
}

fn nav_button(t: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(t).size(13.0)).min_size(Vec2::new(28.0, 26.0))
}

fn shortcut(k: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("⌘{}", k.replace("Shift+", "⇧").replace("Alt+", "⌥"))
    } else {
        format!("Ctrl+{k}")
    }
}

/// The address-bar crumbs for `dir`, root first. Folders inside `home`
/// start at a "Home" crumb instead of the full path.
fn crumbs(dir: &Path, home: Option<&Path>) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    for p in dir.ancestors() {
        if Some(p) == home {
            out.push(("Home".to_string(), p.to_path_buf()));
            break;
        }
        out.push((crumb_name(p), p.to_path_buf()));
    }
    out.reverse();
    out
}

fn crumb_name(p: &Path) -> String {
    match p.file_name() {
        Some(n) => n.to_string_lossy().into_owned(),
        None if cfg!(windows) => p.display().to_string().trim_end_matches('\\').to_string(),
        None => "Computer".into(),
    }
}

fn expand_tilde(s: &str) -> PathBuf {
    match s.strip_prefix('~') {
        Some(rest) => dirs::home_dir()
            .map(|h| h.join(rest.trim_start_matches(['/', '\\'])))
            .unwrap_or_else(|| s.into()),
        None => s.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crumbs_start_at_home_inside_it() {
        let names = |d: &str, h: Option<&str>| -> Vec<String> {
            crumbs(Path::new(d), h.map(Path::new))
                .into_iter()
                .map(|c| c.0)
                .collect()
        };
        assert_eq!(
            names("/Users/me/Documents/a", Some("/Users/me")),
            ["Home", "Documents", "a"]
        );
        assert_eq!(names("/Users/me", Some("/Users/me")), ["Home"]);
        if cfg!(unix) {
            assert_eq!(
                names("/Users/meg", Some("/Users/me")),
                ["Computer", "Users", "meg"]
            );
            assert_eq!(names("/tmp", None), ["Computer", "tmp"]);
        }
    }
}
