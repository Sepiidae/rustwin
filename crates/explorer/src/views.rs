//! The file area: Details (sortable columns), List, Medium/Large icons and
//! Tiles. Only visible rows are laid out, so huge folders stay fast.

use crate::app::{Action, DragPaths, Explorer, SortByDef, View};
use crate::layout::drop_target;
use crate::listing::{Entry, format_time};
use crate::theme;
use eframe::egui::{self, Align2, Color32, FontId, Rect, Sense, Stroke, Vec2, pos2, vec2};
use shell_core::copy::format_bytes;
use shell_core::filekind::Kind;
use shell_ui::Source;

const ROW_H: f32 = 22.0;
const DATE_W: f32 = 150.0;
const TYPE_W: f32 = 130.0;
const SIZE_W: f32 = 80.0;

struct GridSpec {
    w: f32,
    h: f32,
    icon: f32,
}

fn grid_spec(v: View) -> GridSpec {
    match v {
        View::List => GridSpec {
            w: 240.0,
            h: ROW_H,
            icon: 16.0,
        },
        View::Icons => GridSpec {
            w: 96.0,
            h: 92.0,
            icon: 48.0,
        },
        View::LargeIcons => GridSpec {
            w: 136.0,
            h: 140.0,
            icon: 96.0,
        },
        View::Tiles => GridSpec {
            w: 260.0,
            h: 60.0,
            icon: 48.0,
        },
        View::Details => GridSpec {
            w: 0.0,
            h: ROW_H,
            icon: 16.0,
        },
    }
}

impl Explorer {
    pub fn file_view(&mut self, ui: &mut egui::Ui) {
        let area = ui.max_rect();
        // Background first, so items drawn later get the clicks.
        let bg = ui.interact(area, ui.scope_id().with("bg"), Sense::click());
        if bg.clicked() {
            self.actions.push(Action::ClearSelection);
        }
        drop_target(&bg, &self.dir.clone(), &mut self.actions);
        bg.context_menu(|ui| self.background_menu(ui));

        if let Some(err) = &self.load_error {
            ui.centered_and_justified(|ui| {
                ui.label(
                    egui::RichText::new(format!("Can't open this folder.\n\n{err}"))
                        .color(theme::MUTED),
                )
            });
            return;
        }
        if self.visible.is_empty() {
            let msg = if self.loading {
                "Working on it…"
            } else if !self.filter.is_empty() {
                "No items match your search."
            } else {
                "This folder is empty."
            };
            ui.add_space(30.0);
            ui.vertical_centered(|ui| ui.label(egui::RichText::new(msg).color(theme::MUTED)));
            return;
        }
        match self.settings.view {
            View::Details => self.details(ui),
            v => self.grid(ui, v),
        }
    }

    fn background_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("View", |ui| {
            for v in View::ALL {
                if ui.radio(self.settings.view == v, v.label()).clicked() {
                    self.actions.push(Action::SetView(v));
                    ui.close();
                }
            }
        });
        ui.menu_button("Sort by", |ui| {
            for (label, by) in [
                ("Name", SortByDef::Name),
                ("Date modified", SortByDef::Modified),
                ("Type", SortByDef::Type),
                ("Size", SortByDef::Size),
            ] {
                if ui.radio(self.settings.sort_by == by, label).clicked() {
                    self.actions.push(Action::Sort(by));
                    ui.close();
                }
            }
        });
        if ui.button("Refresh").clicked() {
            self.actions.push(Action::Refresh);
            ui.close();
        }
        ui.separator();
        if ui
            .add_enabled(!self.clipboard.paths.is_empty(), egui::Button::new("Paste"))
            .clicked()
        {
            self.actions.push(Action::Paste(self.dir.clone()));
            ui.close();
        }
        if ui.button("New folder").clicked() {
            self.actions.push(Action::NewFolder);
            ui.close();
        }
        if ui.button("Copy path").clicked() {
            self.actions.push(Action::ClearSelection);
            self.actions.push(Action::CopyPath);
            ui.close();
        }
        ui.separator();
        if ui.button("Properties").clicked() {
            self.actions
                .push(Action::Properties(vec![self.dir.clone()]));
            ui.close();
        }
    }

    // ----- Details ----------------------------------------------------------

    fn details(&mut self, ui: &mut egui::Ui) {
        let width = ui.available_width();
        let name_w = (width - DATE_W - TYPE_W - SIZE_W - 16.0).max(160.0);
        // Header with sort arrows.
        let (hrect, _) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
        let mut x = hrect.left() + 6.0;
        for (label, by, w, right) in [
            ("Name", SortByDef::Name, name_w, false),
            ("Date modified", SortByDef::Modified, DATE_W, false),
            ("Type", SortByDef::Type, TYPE_W, false),
            ("Size", SortByDef::Size, SIZE_W, true),
        ] {
            let r = Rect::from_min_size(pos2(x, hrect.top()), vec2(w, hrect.height()));
            let resp = ui.interact(r, ui.scope_id().with(label), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(r, 0.0, theme::HOVER);
            }
            let arrow = if self.settings.sort_by == by {
                if self.settings.ascending {
                    "  ▲"
                } else {
                    "  ▼"
                }
            } else {
                ""
            };
            let (anchor, px) = if right {
                (Align2::RIGHT_CENTER, r.right() - 8.0)
            } else {
                (Align2::LEFT_CENTER, r.left() + 4.0)
            };
            ui.painter().text(
                pos2(px, r.center().y),
                anchor,
                format!("{label}{arrow}"),
                FontId::proportional(12.5),
                theme::HEADER_TEXT,
            );
            ui.painter().line_segment(
                [
                    r.right_top() + vec2(0.0, 4.0),
                    r.right_bottom() - vec2(0.0, 4.0),
                ],
                Stroke::new(1.0, Color32::from_gray(225)),
            );
            if resp.clicked() {
                self.actions.push(Action::Sort(by));
            }
            x += w;
        }

        let n = self.visible.len();
        let mut area = egui::ScrollArea::vertical()
            .auto_shrink(false)
            .id_salt(("details", &self.dir));
        if let Some(off) = self.scroll_offset_for_focus(ui, ROW_H, 1) {
            area = area.vertical_scroll_offset(off);
        }
        let out = area.show_rows(ui, ROW_H, n, |ui, range| {
            for pos in range {
                let Some(e) = self.entry_at(pos).cloned() else {
                    continue;
                };
                let (rect, _) = ui.allocate_exact_size(vec2(width, ROW_H), Sense::hover());
                let resp = self.item(ui, rect, pos, &e);
                let p = &ui.painter().clone();
                let dim = if self.is_cut(&e.path) { 0.5 } else { 1.0 };
                let text = Color32::BLACK.gamma_multiply(dim);
                let muted = theme::MUTED.gamma_multiply(dim);
                let icon = Rect::from_min_size(
                    pos2(rect.left() + 6.0, rect.center().y - 8.0),
                    Vec2::splat(16.0),
                );
                self.draw_icon(ui, icon, &e, dim);
                let name_rect = Rect::from_min_max(
                    pos2(icon.right() + 6.0, rect.top()),
                    pos2(rect.left() + 6.0 + name_w - 4.0, rect.bottom()),
                );
                if !self.rename_widget(ui, name_rect, &e) {
                    clipped_text(p, name_rect, &e.name, text, 13.0);
                }
                let mut x = rect.left() + 6.0 + name_w;
                let date = e.modified.map(format_time).unwrap_or_default();
                clipped_text(
                    p,
                    Rect::from_min_size(pos2(x + 4.0, rect.top()), vec2(DATE_W - 8.0, ROW_H)),
                    &date,
                    muted,
                    12.5,
                );
                x += DATE_W;
                clipped_text(
                    p,
                    Rect::from_min_size(pos2(x + 4.0, rect.top()), vec2(TYPE_W - 8.0, ROW_H)),
                    &e.type_label,
                    muted,
                    12.5,
                );
                x += TYPE_W;
                if !e.is_dir {
                    p.text(
                        pos2(x + SIZE_W - 8.0, rect.center().y),
                        Align2::RIGHT_CENTER,
                        size_kb(e.size),
                        FontId::proportional(12.5),
                        muted,
                    );
                }
                let _ = resp;
            }
        });
        self.remember_viewport(ui, out.state.clamped_offset().y, out.inner_rect.height());
    }

    // ----- Grid views -------------------------------------------------------

    fn grid(&mut self, ui: &mut egui::Ui, view: View) {
        let spec = grid_spec(view);
        let width = ui.available_width() - 8.0;
        let cols = ((width / spec.w).floor() as usize).max(1);
        self.grid_columns = cols;
        let n = self.visible.len();
        let rows = n.div_ceil(cols);
        let mut area = egui::ScrollArea::vertical()
            .auto_shrink(false)
            .id_salt(("grid", &self.dir, view as u8));
        if let Some(off) = self.scroll_offset_for_focus(ui, spec.h, cols) {
            area = area.vertical_scroll_offset(off);
        }
        let out = area.show_rows(ui, spec.h, rows, |ui, range| {
            for row in range {
                let (row_rect, _) = ui.allocate_exact_size(vec2(width, spec.h), Sense::hover());
                for col in 0..cols {
                    let pos = row * cols + col;
                    let Some(e) = self.entry_at(pos).cloned() else {
                        break;
                    };
                    let rect = Rect::from_min_size(
                        pos2(row_rect.left() + 4.0 + col as f32 * spec.w, row_rect.top()),
                        vec2(spec.w - 4.0, spec.h - 2.0),
                    );
                    self.item(ui, rect, pos, &e);
                    self.grid_item_contents(ui, rect, &e, view, &spec);
                }
            }
        });
        self.remember_viewport(ui, out.state.clamped_offset().y, out.inner_rect.height());
    }

    fn grid_item_contents(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        e: &Entry,
        view: View,
        spec: &GridSpec,
    ) {
        let dim = if self.is_cut(&e.path) { 0.5 } else { 1.0 };
        let text = Color32::BLACK.gamma_multiply(dim);
        let muted = theme::MUTED.gamma_multiply(dim);
        match view {
            View::List => {
                let icon = Rect::from_min_size(
                    pos2(rect.left() + 4.0, rect.center().y - 8.0),
                    Vec2::splat(16.0),
                );
                self.draw_icon(ui, icon, e, dim);
                let name =
                    Rect::from_min_max(pos2(icon.right() + 6.0, rect.top()), rect.right_bottom());
                if !self.rename_widget(ui, name, e) {
                    clipped_text(ui.painter(), name, &e.name, text, 13.0);
                }
            }
            View::Tiles => {
                let icon = Rect::from_min_size(
                    pos2(rect.left() + 6.0, rect.center().y - spec.icon / 2.0),
                    Vec2::splat(spec.icon),
                );
                self.draw_icon(ui, icon, e, dim);
                let x = icon.right() + 8.0;
                let line = |i: f32| {
                    Rect::from_min_size(
                        pos2(x, rect.top() + 6.0 + i * 16.0),
                        vec2(rect.right() - x - 4.0, 16.0),
                    )
                };
                if !self.rename_widget(ui, line(0.0), e) {
                    clipped_text(ui.painter(), line(0.0), &e.name, text, 13.0);
                }
                clipped_text(ui.painter(), line(1.0), &e.type_label, muted, 12.0);
                if !e.is_dir {
                    clipped_text(ui.painter(), line(2.0), &format_bytes(e.size), muted, 12.0);
                }
            }
            _ => {
                let icon = Rect::from_min_size(
                    pos2(rect.center().x - spec.icon / 2.0, rect.top() + 4.0),
                    Vec2::splat(spec.icon),
                );
                self.draw_icon(ui, icon, e, dim);
                let label = Rect::from_min_max(
                    pos2(rect.left() + 2.0, icon.bottom() + 2.0),
                    pos2(rect.right() - 2.0, rect.bottom()),
                );
                if !self.rename_widget(
                    ui,
                    Rect::from_min_size(label.min, vec2(label.width(), 20.0)),
                    e,
                ) {
                    let galley = ui.painter().layout(
                        e.name.clone(),
                        FontId::proportional(12.5),
                        text,
                        label.width(),
                    );
                    let rows = galley.rows.len();
                    // Two lines max, centred, like Explorer.
                    let galley = if rows > 2 {
                        let mut job = egui::text::LayoutJob::simple(
                            e.name.clone(),
                            FontId::proportional(12.5),
                            text,
                            label.width(),
                        );
                        job.wrap.max_rows = 2;
                        job.wrap.break_anywhere = true;
                        job.halign = egui::Align::Center;
                        ui.painter().layout_job(job)
                    } else {
                        let mut job = egui::text::LayoutJob::simple(
                            e.name.clone(),
                            FontId::proportional(12.5),
                            text,
                            label.width(),
                        );
                        job.halign = egui::Align::Center;
                        ui.painter().layout_job(job)
                    };
                    ui.painter().with_clip_rect(label).galley(
                        pos2(label.center().x, label.top()),
                        galley,
                        text,
                    );
                }
            }
        }
    }

    // ----- shared item behaviour --------------------------------------------

    /// Selection highlight + click/double-click/drag/context menu for one item.
    fn item(&mut self, ui: &mut egui::Ui, rect: Rect, pos: usize, e: &Entry) -> egui::Response {
        let id = ui.scope_id().with(("item", &e.path));
        let resp = ui.interact(rect, id, Sense::click_and_drag());
        let selected = self.selected.contains(&e.path);
        let p = ui.painter();
        if selected {
            p.rect(
                rect,
                3.0,
                theme::SELECT,
                Stroke::new(1.0, theme::SELECT_STROKE),
                egui::StrokeKind::Inside,
            );
        } else if resp.hovered() {
            p.rect(
                rect,
                3.0,
                theme::HOVER,
                Stroke::new(1.0, theme::SELECT),
                egui::StrokeKind::Inside,
            );
        }
        if self.focus == Some(pos) && ui.ctx().memory(|m| m.focused().is_none()) && !selected {
            p.rect_stroke(
                rect,
                3.0,
                Stroke::new(1.0, theme::SELECT_STROKE),
                egui::StrokeKind::Inside,
            );
        }

        if resp.double_clicked() {
            self.actions.push(Action::Open(e.path.clone()));
        } else if resp.clicked() {
            let modifiers = ui.input(|i| i.modifiers);
            self.actions.push(Action::Click { pos, modifiers });
        }
        if resp.secondary_clicked() && !selected {
            self.actions.push(Action::SelectOnly(pos));
        }
        if resp.drag_started() {
            let paths = if selected {
                self.selected_paths()
            } else {
                vec![e.path.clone()]
            };
            resp.dnd_set_drag_payload(DragPaths(paths));
        }
        if resp.dragged() {
            // Show what's being dragged next to the pointer.
            if let (Some(pointer), Some(payload)) = (
                ui.input(|i| i.pointer.hover_pos()),
                egui::DragAndDrop::payload::<DragPaths>(ui.ctx()),
            ) {
                let label = if payload.0.len() == 1 {
                    e.name.clone()
                } else {
                    format!("{} items", payload.0.len())
                };
                let painter = ui
                    .ctx()
                    .layer_painter(egui::LayerId::new(egui::Order::Tooltip, id.with("drag")));
                let r = Rect::from_min_size(
                    pointer + vec2(14.0, 10.0),
                    vec2(8.0 + 7.5 * label.chars().count().min(40) as f32, 22.0),
                );
                painter.rect(
                    r,
                    3.0,
                    Color32::from_rgba_unmultiplied(220, 235, 252, 235),
                    Stroke::new(1.0, theme::SELECT_STROKE),
                    egui::StrokeKind::Inside,
                );
                painter.text(
                    r.left_center() + vec2(6.0, 0.0),
                    Align2::LEFT_CENTER,
                    label,
                    FontId::proportional(12.5),
                    Color32::BLACK,
                );
            }
        }
        if e.is_folder() {
            drop_target(&resp, &e.path, &mut self.actions);
        }
        let e2 = e.clone();
        resp.context_menu(|ui| self.item_menu(ui, &e2));
        resp
    }

    fn item_menu(&mut self, ui: &mut egui::Ui, e: &Entry) {
        let multi = self.selected.len() > 1;
        if ui.button(egui::RichText::new("Open").strong()).clicked() {
            for p in self.selected_paths().into_iter().take(16) {
                self.actions.push(Action::Open(p));
            }
            ui.close();
        }
        if e.is_folder() && !multi && ui.button("Open in new window").clicked() {
            self.actions.push(Action::OpenNewWindow(e.path.clone()));
            ui.close();
        }
        ui.separator();
        if ui.button("Cut").clicked() {
            self.actions.push(Action::Cut);
            ui.close();
        }
        if ui.button("Copy").clicked() {
            self.actions.push(Action::Copy);
            ui.close();
        }
        if e.is_folder()
            && !multi
            && ui
                .add_enabled(
                    !self.clipboard.paths.is_empty(),
                    egui::Button::new("Paste into folder"),
                )
                .clicked()
        {
            self.actions.push(Action::Paste(e.path.clone()));
            ui.close();
        }
        ui.separator();
        if ui.button("Copy path").clicked() {
            self.actions.push(Action::CopyPath);
            ui.close();
        }
        if !multi && ui.button("Rename").clicked() {
            self.actions.push(Action::BeginRename);
            ui.close();
        }
        if ui
            .button(if cfg!(windows) {
                "Delete"
            } else {
                "Move to Trash"
            })
            .clicked()
        {
            self.actions.push(Action::Delete);
            ui.close();
        }
    }

    /// Inline rename box; returns true if it drew one (caller skips the label).
    fn rename_widget(&mut self, ui: &mut egui::Ui, rect: Rect, e: &Entry) -> bool {
        let Some(r) = self.renaming.as_mut() else {
            return false;
        };
        if r.path != e.path {
            return false;
        }
        let id = ui.scope_id().with("rename");
        let edit = egui::TextEdit::singleline(&mut r.text)
            .id(id)
            .margin(vec2(2.0, 1.0))
            .desired_width(rect.width());
        let resp = ui.put(
            rect.with_max_y(rect.top() + rect.height().min(22.0))
                .translate(vec2(0.0, ((rect.height() - 22.0) / 2.0).max(0.0))),
            edit,
        );
        if !r.focus_requested {
            r.focus_requested = true;
            resp.request_focus();
            // Select the name without its extension, like Explorer does.
            let stem_len = if e.is_dir {
                r.text.chars().count()
            } else {
                r.text
                    .rfind('.')
                    .map(|i| r.text[..i].chars().count())
                    .unwrap_or(r.text.chars().count())
            };
            if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(stem_len),
                    )));
                state.store(ui.ctx(), id);
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.actions.push(Action::CancelRename);
        } else if resp.lost_focus() && r.focus_requested {
            self.actions.push(Action::CommitRename);
        }
        true
    }

    /// Real OS icon (or image thumbnail) when loaded; vector glyph meanwhile.
    pub fn draw_icon(&mut self, ui: &egui::Ui, rect: Rect, e: &Entry, dim: f32) {
        let ppp = ui.ctx().pixels_per_point();
        let px = (rect.width() * ppp).ceil() as u32;
        let bucket = [16, 32, 48, 64, 96, 128, 256, 512]
            .into_iter()
            .find(|&b| b >= px)
            .unwrap_or(512);
        let tint = Color32::WHITE.gamma_multiply(dim);

        let tex = if e.kind == Kind::Image && rect.width() >= 32.0 {
            self.textures.get(&e.path, bucket, Source::Thumbnail)
        } else if e.is_folder() {
            None // the vector folder is crisp and instant
        } else if matches!(e.kind, Kind::App | Kind::Executable | Kind::Shortcut)
            || e.ext == "ico"
            || e.ext.is_empty()
        {
            self.textures.get(&e.path, bucket, Source::Icon)
        } else {
            // All files of one type share an icon: load it once per extension.
            let rep = self
                .ext_icon
                .entry(e.ext.clone())
                .or_insert_with(|| e.path.clone())
                .clone();
            self.textures.get(&rep, bucket, Source::Icon)
        };
        match tex {
            Some(t) => {
                let size = t.resolution_vec2();
                let scale = (rect.width() / size.x).min(rect.height() / size.y);
                let r = Rect::from_center_size(rect.center(), size * scale);
                ui.painter().image(
                    t.id(),
                    r,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    tint,
                );
            }
            None => shell_ui::icons::paint_kind(ui.painter(), rect, e.kind, &e.ext),
        }
    }

    // ----- keep the focused item on screen ----------------------------------

    fn remember_viewport(&self, ui: &egui::Ui, offset: f32, height: f32) {
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::unique("explorer-viewport"), (offset, height)));
    }

    fn scroll_offset_for_focus(&mut self, ui: &egui::Ui, row_h: f32, cols: usize) -> Option<f32> {
        if !std::mem::take(&mut self.scroll_to_focus) {
            return None;
        }
        let focus = self
            .focus
            .or_else(|| self.selected.iter().next().and_then(|p| self.pos_of(p)))?;
        let (offset, height): (f32, f32) = ui
            .ctx()
            .data(|d| d.get_temp(egui::Id::unique("explorer-viewport")))?;
        let top = (focus / cols) as f32 * row_h;
        if top < offset {
            Some(top)
        } else if top + row_h > offset + height {
            Some(top + row_h - height)
        } else {
            None
        }
    }
}

fn clipped_text(p: &egui::Painter, rect: Rect, text: &str, color: Color32, size: f32) {
    let mut job = egui::text::LayoutJob::simple_singleline(
        text.to_owned(),
        FontId::proportional(size),
        color,
    );
    job.wrap.max_width = rect.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = p.layout_job(job);
    p.with_clip_rect(rect).galley(
        pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
}

/// Explorer's Details view shows sizes in KB.
fn size_kb(bytes: u64) -> String {
    let kb = bytes.div_ceil(1024);
    let s = kb.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    format!("{out} KB")
}

#[cfg(test)]
mod tests {
    #[test]
    fn kb_format() {
        assert_eq!(super::size_kb(0), "0 KB");
        assert_eq!(super::size_kb(1), "1 KB");
        assert_eq!(super::size_kb(5 * 1024 * 1024), "5,120 KB");
    }
}
