//! Preview pane: image previews, the start of text files, folder item counts,
//! and details for everything else.

use crate::app::Explorer;
use crate::listing::{Entry, format_time};
use crate::theme;
use eframe::egui::{self, RichText, Vec2};
use shell_core::copy::format_bytes;
use shell_core::filekind::{self, Kind};
use shell_ui::Source;
use std::io::Read;
use std::path::{Path, PathBuf};

const TEXT_PREVIEW_BYTES: usize = 64 * 1024;

#[derive(Default)]
pub struct Preview {
    path: Option<PathBuf>,
    text: Option<String>,
    folder_items: Option<usize>,
}

impl Preview {
    /// Load the cheap extras (text excerpt, folder count) when the selection changes.
    fn update(&mut self, e: &Entry) {
        if self.path.as_deref() == Some(e.path.as_path()) {
            return;
        }
        self.path = Some(e.path.clone());
        self.text = filekind::is_previewable_text(e.kind)
            .then(|| read_text(&e.path))
            .flatten();
        self.folder_items = e
            .is_folder()
            .then(|| {
                std::fs::read_dir(&e.path)
                    .map(|rd| rd.take(100_000).count())
                    .ok()
            })
            .flatten();
    }
}

fn read_text(path: &Path) -> Option<String> {
    let mut buf = Vec::with_capacity(TEXT_PREVIEW_BYTES);
    std::fs::File::open(path)
        .ok()?
        .take(TEXT_PREVIEW_BYTES as u64)
        .read_to_end(&mut buf)
        .ok()?;
    if buf.contains(&0) {
        return None; // binary
    }
    Some(String::from_utf8_lossy(&buf).into_owned())
}

impl Explorer {
    pub fn preview_pane(&mut self, ui: &mut egui::Ui) {
        let sel = self.selected_paths();
        match sel.as_slice() {
            [] => {
                ui.label(
                    RichText::new(
                        self.dir
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| self.dir.display().to_string()),
                    )
                    .strong()
                    .size(15.0),
                );
                ui.label(
                    RichText::new(format!("{} items", self.visible.len())).color(theme::MUTED),
                );
                ui.add_space(12.0);
                ui.label(RichText::new("Select a file to preview it.").color(theme::MUTED));
            }
            [one] => {
                let Some(e) = self.pos_of(one).and_then(|p| self.entry_at(p)).cloned() else {
                    return;
                };
                self.preview.update(&e);
                self.single_preview(ui, &e);
            }
            many => {
                let bytes: u64 = many
                    .iter()
                    .filter_map(|p| self.pos_of(p).and_then(|i| self.entry_at(i)))
                    .map(|e| e.size)
                    .sum();
                ui.label(
                    RichText::new(format!("{} items selected", many.len()))
                        .strong()
                        .size(15.0),
                );
                if bytes > 0 {
                    ui.label(
                        RichText::new(format!("Total size: {}", format_bytes(bytes)))
                            .color(theme::MUTED),
                    );
                }
            }
        }
    }

    fn single_preview(&mut self, ui: &mut egui::Ui, e: &Entry) {
        let w = ui.available_width();
        let ppp = ui.ctx().pixels_per_point();
        if e.kind == Kind::Image {
            let px = ((w * ppp) as u32)
                .clamp(128, 1024)
                .next_power_of_two()
                .min(1024);
            match self.textures.get(&e.path, px, Source::Thumbnail) {
                Some(t) => {
                    let size = t.resolution_vec2();
                    let scale = (w / size.x).min(320.0 / size.y).min(1.0 * ppp.max(1.0));
                    ui.add(egui::Image::new(&t).fit_to_exact_size(size * scale));
                }
                None => {
                    ui.add_space(8.0);
                    ui.spinner();
                }
            }
        } else {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 112.0), egui::Sense::hover());
            let icon = egui::Rect::from_center_size(rect.center(), Vec2::splat(96.0));
            self.draw_icon(ui, icon, e, 1.0);
        }
        ui.add_space(8.0);
        ui.label(RichText::new(&e.name).strong().size(15.0));
        ui.label(RichText::new(&e.type_label).color(theme::MUTED));
        ui.add_space(6.0);
        egui::Grid::new("preview-details")
            .num_columns(2)
            .spacing([10.0, 4.0])
            .show(ui, |ui| {
                if !e.is_dir {
                    ui.label(RichText::new("Size").color(theme::MUTED));
                    ui.label(format!("{} ({} bytes)", format_bytes(e.size), e.size));
                    ui.end_row();
                }
                if let Some(n) = self.preview.folder_items {
                    ui.label(RichText::new("Contains").color(theme::MUTED));
                    ui.label(format!("{n} items"));
                    ui.end_row();
                }
                if let Some(m) = e.modified {
                    ui.label(RichText::new("Modified").color(theme::MUTED));
                    ui.label(format_time(m));
                    ui.end_row();
                }
                ui.label(RichText::new("Location").color(theme::MUTED));
                ui.label(
                    RichText::new(
                        e.path
                            .parent()
                            .map(shell_core::fsinfo::display_path)
                            .unwrap_or_default(),
                    )
                    .small(),
                );
                ui.end_row();
            });
        if let Some(text) = &self.preview.text {
            ui.add_space(8.0);
            ui.separator();
            egui::ScrollArea::both()
                .id_salt("text-preview")
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(text).monospace().size(11.5)).extend());
                });
        }
    }
}
