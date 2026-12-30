//! Properties window (Alt+Enter / ⌘I): General facts about one item, or a
//! summary of several. Folder sizes are measured live in the background.
//! Name, Read-only and (on Windows) Hidden can be changed with OK/Apply.

use crate::listing::format_time;
use crate::ops;
use eframe::egui::{self, Align, Color32, Layout, RichText, Vec2, ViewportBuilder, ViewportId};
use shell_core::filekind::{self, Kind};
use shell_core::fsinfo::{self, Measure};
use shell_ui::{Source, TextureCache};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

const MUTED: Color32 = Color32::from_rgb(90, 90, 100);

pub struct Properties {
    id: u64,
    paths: Vec<PathBuf>,
    measure: Option<Arc<Measure>>,
    // single-item facts
    kind: Kind,
    ext: String,
    type_label: String,
    opens_with: Option<String>,
    size: u64,
    on_disk: u64,
    created: Option<SystemTime>,
    modified: Option<SystemTime>,
    accessed: Option<SystemTime>,
    permissions: Option<String>,
    dimensions: Option<(u32, u32)>,
    link_target: Option<PathBuf>,
    // editable
    name: String,
    orig_name: String,
    read_only: bool,
    orig_read_only: bool,
    hidden: bool,
    orig_hidden: bool,
    // multi-item summary
    files: usize,
    folders: usize,
    pub open: bool,
    error: Option<String>,
    devshot: shell_ui::devshot::DevShot,
}

impl Properties {
    pub fn new(id: u64, paths: Vec<PathBuf>, ctx: &egui::Context) -> Self {
        let first = paths[0].clone();
        let lmeta = std::fs::symlink_metadata(&first).ok();
        let meta = std::fs::metadata(&first).ok().or_else(|| lmeta.clone());
        let is_dir = meta.as_ref().is_some_and(|m| m.is_dir());
        let single = paths.len() == 1;
        let kind = filekind::kind_of(&first, is_dir);
        let (files, folders) =
            paths.iter().fold(
                (0, 0),
                |(f, d), p| if p.is_dir() { (f, d + 1) } else { (f + 1, d) },
            );

        // Measure folders (and multi-selections) in the background.
        let needs_measure = !single || is_dir;
        let measure = needs_measure.then(|| {
            let ctx = ctx.clone();
            fsinfo::measure(paths.clone(), move || ctx.request_repaint())
        });
        let read_only = meta.as_ref().is_some_and(|m| m.permissions().readonly());
        let hidden = meta.as_ref().is_some_and(|m| fsinfo::is_hidden(&first, m));
        let name = first
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| first.display().to_string());
        Self {
            id,
            measure,
            kind,
            ext: first
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default(),
            type_label: filekind::type_label(&first, is_dir),
            opens_with: (single && !is_dir)
                .then(|| shell_ui::assoc::default_app_name(&first))
                .flatten(),
            size: meta.as_ref().map_or(0, |m| m.len()),
            on_disk: meta.as_ref().map_or(0, fsinfo::size_on_disk),
            created: meta.as_ref().and_then(|m| m.created().ok()),
            modified: meta.as_ref().and_then(|m| m.modified().ok()),
            accessed: meta.as_ref().and_then(|m| m.accessed().ok()),
            permissions: meta.as_ref().and_then(fsinfo::permissions),
            dimensions: (single && kind == Kind::Image)
                .then(|| image_dimensions(&first))
                .flatten(),
            link_target: lmeta
                .filter(|m| m.file_type().is_symlink())
                .and_then(|_| std::fs::read_link(&first).ok()),
            orig_name: name.clone(),
            name,
            read_only,
            orig_read_only: read_only,
            hidden,
            orig_hidden: hidden,
            files,
            folders,
            paths,
            open: true,
            error: None,
            devshot: shell_ui::devshot::DevShot::from_var("RUSTWIN_SCREENSHOT_PROPS"),
        }
    }

    fn single(&self) -> bool {
        self.paths.len() == 1
    }

    fn title(&self) -> String {
        if self.single() {
            format!("{} Properties", self.orig_name)
        } else {
            format!("{} items Properties", self.paths.len())
        }
    }

    fn dirty(&self) -> bool {
        self.name.trim() != self.orig_name
            || self.read_only != self.orig_read_only
            || self.hidden != self.orig_hidden
    }

    /// Apply edits. Returns true if anything on disk changed.
    fn apply(&mut self) -> bool {
        let mut changed = false;
        self.error = None;
        if self.single() && self.name.trim() != self.orig_name {
            match ops::rename(&self.paths[0], &self.name) {
                Ok(new) => {
                    self.paths[0] = new;
                    self.orig_name = self.name.trim().to_string();
                    changed = true;
                }
                Err(e) => {
                    self.error = Some(e);
                    return changed;
                }
            }
        }
        if self.read_only != self.orig_read_only {
            for p in &self.paths {
                let r = std::fs::metadata(p).and_then(|m| {
                    let mut perm = m.permissions();
                    #[allow(clippy::permissions_set_readonly_false)]
                    perm.set_readonly(self.read_only);
                    std::fs::set_permissions(p, perm)
                });
                if let Err(e) = r {
                    self.error = Some(format!("Couldn't change Read-only on {}: {e}", p.display()));
                }
            }
            self.orig_read_only = self.read_only;
            changed = true;
        }
        #[cfg(windows)]
        if self.hidden != self.orig_hidden {
            for p in &self.paths {
                if let Err(e) = fsinfo::set_hidden(p, self.hidden) {
                    self.error = Some(format!("Couldn't change Hidden on {}: {e}", p.display()));
                }
            }
            self.orig_hidden = self.hidden;
            changed = true;
        }
        changed
    }

    /// Draw the window. Returns true if files changed (caller refreshes).
    pub fn ui(&mut self, ctx: &egui::Context, textures: &mut TextureCache) -> bool {
        let mut changed = false;
        let builder = ViewportBuilder::default()
            .with_title(self.title())
            .with_inner_size([400.0, 520.0])
            .with_resizable(false);
        // Screenshot runs: stay on top, since macOS stops drawing covered windows.
        let builder = if self.devshot.active() {
            builder.with_always_on_top()
        } else {
            builder
        };
        ctx.show_viewport_immediate(
            ViewportId::from_hash_of(("properties", self.id)),
            builder,
            |ui, _| {
                if ui
                    .ctx()
                    .input(|i| i.viewport().close_requested() || i.key_pressed(egui::Key::Escape))
                {
                    self.open = false;
                }
                egui::Panel::bottom(("props-buttons", self.id))
                    .frame(egui::Frame::NONE.inner_margin(egui::Margin::same(10)))
                    .show(ui, |ui| {
                        if let Some(e) = &self.error {
                            ui.label(RichText::new(e).color(Color32::DARK_RED).small());
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add_enabled(
                                    self.dirty(),
                                    egui::Button::new("Apply").min_size(Vec2::new(72.0, 24.0)),
                                )
                                .clicked()
                            {
                                changed |= self.apply();
                            }
                            if ui
                                .add(egui::Button::new("Cancel").min_size(Vec2::new(72.0, 24.0)))
                                .clicked()
                            {
                                self.open = false;
                            }
                            if ui
                                .add(egui::Button::new("OK").min_size(Vec2::new(72.0, 24.0)))
                                .clicked()
                                || ui.input(|i| i.key_pressed(egui::Key::Enter))
                            {
                                changed |= self.apply();
                                if self.error.is_none() {
                                    self.open = false;
                                }
                            }
                        });
                    });
                egui::CentralPanel::default().show(ui, |ui| self.general(ui, textures));
                self.devshot.tick(ui.ctx());
            },
        );
        if !self.open
            && let Some(m) = &self.measure
        {
            m.cancel();
        }
        changed
    }

    fn general(&mut self, ui: &mut egui::Ui, textures: &mut TextureCache) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(40.0), egui::Sense::hover());
            self.icon(ui, rect, textures);
            ui.add_space(6.0);
            if self.single() {
                ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(f32::INFINITY));
            } else {
                ui.label(
                    RichText::new(format!("{} files, {} folders", self.files, self.folders))
                        .strong(),
                );
            }
        });
        ui.separator();

        let totals = self.measure.as_ref().map(|m| m.totals());
        let measuring = totals.is_some_and(|t| !t.done);
        let location = self.paths[0]
            .parent()
            .map(shell_core::fsinfo::display_path)
            .unwrap_or_default();
        let all_same_parent = self
            .paths
            .iter()
            .all(|p| p.parent().map(shell_core::fsinfo::display_path) == Some(location.clone()));

        egui::Grid::new(("props", self.id))
            .num_columns(2)
            .min_col_width(92.0)
            .spacing([14.0, 7.0])
            .show(ui, |ui| {
                let row = |ui: &mut egui::Ui, k: &str, v: String| {
                    ui.label(RichText::new(k).color(MUTED));
                    ui.add(egui::Label::new(v).wrap());
                    ui.end_row();
                };
                if self.single() {
                    let ty = if self.ext.is_empty() || self.kind == Kind::Folder {
                        self.type_label.clone()
                    } else {
                        format!("{} (.{})", self.type_label, self.ext)
                    };
                    row(
                        ui,
                        if self.kind == Kind::Folder {
                            "Type:"
                        } else {
                            "Type of file:"
                        },
                        ty,
                    );
                    if let Some(app) = &self.opens_with {
                        row(ui, "Opens with:", app.clone());
                    }
                    row(ui, "Location:", location.clone());
                } else {
                    row(
                        ui,
                        "Type:",
                        if self.folders > 0 && self.files > 0 {
                            "Multiple types".into()
                        } else if self.folders > 0 {
                            "All folders".into()
                        } else {
                            "All files".into()
                        },
                    );
                    row(
                        ui,
                        "Location:",
                        if all_same_parent {
                            format!("All in {location}")
                        } else {
                            "Various folders".into()
                        },
                    );
                }
                let (bytes, disk) = match totals {
                    Some(t) => (t.bytes, t.on_disk),
                    None => (self.size, self.on_disk),
                };
                let suffix = if measuring { "  …" } else { "" };
                row(
                    ui,
                    "Size:",
                    format!("{}{suffix}", fsinfo::size_with_bytes(bytes)),
                );
                row(
                    ui,
                    "Size on disk:",
                    format!("{}{suffix}", fsinfo::size_with_bytes(disk)),
                );
                if let Some(t) = totals {
                    let mut contains = format!(
                        "{} Files, {} Folders",
                        fsinfo::thousands(t.files),
                        fsinfo::thousands(t.folders)
                    );
                    if t.unreadable > 0 {
                        contains.push_str(&format!(" ({} couldn't be read)", t.unreadable));
                    }
                    row(ui, "Contains:", format!("{contains}{suffix}"));
                }
            });

        if self.single() {
            ui.separator();
            egui::Grid::new(("props-dates", self.id))
                .num_columns(2)
                .min_col_width(92.0)
                .spacing([14.0, 7.0])
                .show(ui, |ui| {
                    for (k, t) in [
                        ("Created:", self.created),
                        ("Modified:", self.modified),
                        ("Accessed:", self.accessed),
                    ] {
                        if let Some(t) = t {
                            ui.label(RichText::new(k).color(MUTED));
                            ui.label(long_time(t));
                            ui.end_row();
                        }
                    }
                    if let Some((w, h)) = self.dimensions {
                        ui.label(RichText::new("Dimensions:").color(MUTED));
                        ui.label(format!("{w} × {h} pixels"));
                        ui.end_row();
                    }
                    if let Some(t) = &self.link_target {
                        ui.label(RichText::new("Link target:").color(MUTED));
                        ui.add(egui::Label::new(t.display().to_string()).wrap());
                        ui.end_row();
                    }
                    if let Some(p) = &self.permissions {
                        ui.label(RichText::new("Permissions:").color(MUTED));
                        ui.label(RichText::new(p).monospace());
                        ui.end_row();
                    }
                });
        }

        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Attributes:").color(MUTED));
            ui.checkbox(&mut self.read_only, "Read-only");
            // Only Windows has a Hidden attribute; elsewhere it's the leading dot.
            ui.add_enabled(
                cfg!(windows),
                egui::Checkbox::new(&mut self.hidden, "Hidden"),
            )
            .on_disabled_hover_text(
                "On this system, files are hidden by starting their name with a dot.",
            );
        });
    }

    fn icon(&self, ui: &egui::Ui, rect: egui::Rect, textures: &mut TextureCache) {
        let px = ((rect.width() * ui.ctx().pixels_per_point()) as u32)
            .next_power_of_two()
            .clamp(32, 256);
        let tex = if self.single() && self.kind != Kind::Folder {
            textures.get(&self.paths[0], px, Source::Icon)
        } else {
            None
        };
        match tex {
            Some(t) => {
                let size = t.resolution_vec2();
                let scale = (rect.width() / size.x).min(rect.height() / size.y);
                ui.painter().image(
                    t.id(),
                    egui::Rect::from_center_size(rect.center(), size * scale),
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            None => {
                let kind = if self.single() {
                    self.kind
                } else {
                    Kind::Folder
                };
                shell_ui::icons::paint_kind(ui.painter(), rect, kind, &self.ext);
            }
        }
    }
}

fn image_dimensions(path: &Path) -> Option<(u32, u32)> {
    image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}

/// "Tuesday, December 29, 2026, 8:05:12 PM"
fn long_time(t: SystemTime) -> String {
    chrono::DateTime::<chrono::Local>::from(t)
        .format("%A, %B %-d, %Y, %-I:%M:%S %p")
        .to_string()
}

#[allow(dead_code)]
fn short(t: SystemTime) -> String {
    format_time(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gathers_facts_and_applies_edits() {
        let dir = std::env::temp_dir().join(format!("rustwin-props-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.txt"), b"hello").unwrap();
        std::fs::write(dir.join("sub/b.txt"), b"world!").unwrap();
        let ctx = egui::Context::default();

        let mut p = Properties::new(1, vec![dir.join("a.txt")], &ctx);
        assert_eq!(p.size, 5);
        assert_eq!(p.type_label, "TXT file");
        assert!(p.measure.is_none(), "single files aren't measured");
        p.name = "renamed.txt".into();
        p.read_only = true;
        assert!(p.dirty());
        assert!(p.apply());
        assert!(dir.join("renamed.txt").exists());
        assert!(
            std::fs::metadata(dir.join("renamed.txt"))
                .unwrap()
                .permissions()
                .readonly()
        );
        p.read_only = false;
        p.apply();

        let folder = Properties::new(2, vec![dir.clone()], &ctx);
        let m = folder.measure.clone().expect("folders are measured");
        while !m.totals().done {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(
            (m.totals().files, m.totals().folders, m.totals().bytes),
            (2, 1, 11)
        );

        let multi = Properties::new(3, vec![dir.join("renamed.txt"), dir.join("sub")], &ctx);
        assert_eq!((multi.files, multi.folders), (1, 1));
        assert_eq!(multi.title(), "2 items Properties");
        std::fs::remove_dir_all(dir).ok();
    }
}
