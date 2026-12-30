//! File operations: clipboard, copy/move jobs with a progress window, delete
//! to Recycle Bin / Trash, rename, new folder.

use eframe::egui::{self, Color32, RichText, ViewportBuilder, ViewportId};
use shell_core::copy::{self, Conflict, Job, Mode, Options, Phase, format_bytes};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Clone, Default)]
pub struct Clipboard {
    pub paths: Vec<PathBuf>,
    pub cut: bool,
}

struct Running {
    job: Job,
    started: Instant,
    dismissed: bool,
}

/// All copy/move jobs started from this window.
#[derive(Default)]
pub struct Jobs {
    jobs: Vec<Running>,
}

/// Don't flash the progress window for operations that finish instantly.
const SHOW_AFTER: Duration = Duration::from_millis(400);

impl Jobs {
    pub fn start(&mut self, ctx: &egui::Context, sources: Vec<PathBuf>, dest: PathBuf, mode: Mode) {
        let ctx2 = ctx.clone();
        let job = copy::start(
            sources,
            dest,
            Options {
                mode,
                conflict: Conflict::KeepBoth,
                threads: 0,
            },
            move || ctx2.request_repaint(),
        );
        self.jobs.push(Running {
            job,
            started: Instant::now(),
            dismissed: false,
        });
    }

    /// True if any job finished since the last call (so the view should refresh).
    pub fn any_active(&self) -> bool {
        self.jobs.iter().any(|j| !j.job.progress().finished())
    }

    /// Draw the progress window when there is something worth showing.
    pub fn ui(&mut self, ctx: &egui::Context) {
        // Forget finished jobs that ended cleanly; keep failed ones until dismissed.
        self.jobs.retain(|j| {
            let p = j.job.progress();
            !(j.dismissed || (p.finished() && p.errors.is_empty()))
        });
        let visible: Vec<usize> = (0..self.jobs.len())
            .filter(|&i| {
                let j = &self.jobs[i];
                j.started.elapsed() >= SHOW_AFTER || !j.job.progress().errors.is_empty()
            })
            .collect();
        if self.jobs.iter().any(|j| !j.job.progress().finished()) {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if visible.is_empty() {
            return;
        }
        let title = match visible.len() {
            1 => "1 operation in progress".to_string(),
            n => format!("{n} operations in progress"),
        };
        let height = 40.0 + 118.0 * visible.len().min(4) as f32;
        let builder = ViewportBuilder::default()
            .with_title(title)
            .with_inner_size([440.0, height])
            .with_resizable(false)
            .with_always_on_top();
        let jobs = &mut self.jobs;
        ctx.show_viewport_immediate(
            ViewportId::from_hash_of("copy-progress"),
            builder,
            |ui, _| {
                if ui.ctx().input(|i| i.viewport().close_requested()) {
                    // Closing the window cancels everything still running, like Windows.
                    for &i in &visible {
                        jobs[i].job.cancel();
                        jobs[i].dismissed = true;
                    }
                }
                egui::CentralPanel::default().show(ui, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for &i in &visible {
                            job_ui(ui, &mut jobs[i]);
                            ui.separator();
                        }
                    });
                });
            },
        );
    }
}

fn job_ui(ui: &mut egui::Ui, r: &mut Running) {
    let p = r.job.progress();
    let verb = match (r.job.mode, p.phase) {
        (_, Phase::Scanning) => "Preparing to",
        _ => "",
    };
    let action = match r.job.mode {
        Mode::Copy => "copy",
        Mode::Move => "move",
    };
    let items = p.total_files;
    let dest_name = r
        .job
        .dest
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| r.job.dest.display().to_string());
    let heading = match p.phase {
        Phase::Done if p.errors.is_empty() => format!("Finished {action}ing {items} items"),
        Phase::Done => format!("{} problems while {action}ing", p.errors.len()),
        Phase::Cancelled => "Cancelled".to_string(),
        _ if verb.is_empty() => format!("{}ing {items} items to {dest_name}", capitalize(action)),
        _ => format!("{verb} {action}…"),
    };
    ui.label(RichText::new(heading).strong().size(14.0));
    ui.label(
        RichText::new(format!("to {}", r.job.dest.display()))
            .small()
            .color(Color32::GRAY),
    );
    ui.add_space(4.0);
    ui.add(
        egui::ProgressBar::new(p.fraction())
            .desired_height(14.0)
            .fill(Color32::from_rgb(6, 176, 37)),
    );

    let speed = p.bytes_per_sec();
    let remaining = if speed > 0.0 && p.total_bytes > p.done_bytes {
        Some((p.total_bytes - p.done_bytes) as f64 / speed)
    } else {
        None
    };
    ui.horizontal(|ui| {
        ui.label(format!(
            "{} of {}  ·  {}/s  ·  {} items remaining",
            format_bytes(p.done_bytes),
            format_bytes(p.total_bytes),
            format_bytes(speed as u64),
            p.total_files.saturating_sub(p.done_files)
        ));
    });
    ui.horizontal(|ui| {
        if let Some(secs) = remaining.filter(|_| !p.finished()) {
            ui.label(format!("Time remaining: {}", human_duration(secs)));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if p.finished() {
                if ui.button("Dismiss").clicked() {
                    r.dismissed = true;
                }
            } else if ui.button("Cancel").clicked() {
                r.job.cancel();
            }
        });
    });
    if !p.errors.is_empty() {
        egui::CollapsingHeader::new(format!("{} couldn't be {action}d", p.errors.len()))
            .id_salt(r.started)
            .show(ui, |ui| {
                for (path, err) in p.errors.iter().take(50) {
                    ui.label(
                        RichText::new(format!("{}: {err}", path.display()))
                            .small()
                            .color(Color32::DARK_RED),
                    );
                }
            });
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

pub fn human_duration(secs: f64) -> String {
    match secs as u64 {
        0..=4 => "a few seconds".into(),
        s @ 5..=59 => format!("about {s} seconds"),
        s @ 60..=3599 => format!("about {} minutes", s.div_ceil(60)),
        s => format!("about {:.1} hours", s as f64 / 3600.0),
    }
}

/// Characters a file name can't contain on this platform.
pub fn invalid_name(name: &str) -> Option<&'static str> {
    let name = name.trim();
    if name.is_empty() || name == "." || name == ".." {
        return Some("Enter a name.");
    }
    if name.contains('/') || (cfg!(windows) && name.chars().any(|c| r#"\:*?"<>|"#.contains(c))) {
        return Some(if cfg!(windows) {
            r#"A file name can't contain any of these characters: \ / : * ? " < > |"#
        } else {
            "A file name can't contain \"/\"."
        });
    }
    None
}

pub fn rename(path: &Path, new_name: &str) -> Result<PathBuf, String> {
    if let Some(msg) = invalid_name(new_name) {
        return Err(msg.into());
    }
    let target = path.with_file_name(new_name.trim());
    if target == path {
        return Ok(target);
    }
    // Allow case-only renames on case-insensitive filesystems.
    let case_only =
        target.to_string_lossy().to_lowercase() == path.to_string_lossy().to_lowercase();
    if target.exists() && !case_only {
        return Err(format!(
            "There is already a file with the name \"{}\".",
            new_name.trim()
        ));
    }
    std::fs::rename(path, &target).map_err(|e| e.to_string())?;
    Ok(target)
}

pub fn new_folder(dir: &Path) -> Result<PathBuf, String> {
    let base = dir.join("New folder");
    let path = if base.exists() {
        copy::unique_name(&base, &Default::default())
    } else {
        base
    };
    std::fs::create_dir(&path).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Move to the Recycle Bin / Trash on a background thread.
pub fn trash(paths: Vec<PathBuf>, ctx: &egui::Context, on_error: std::sync::mpsc::Sender<String>) {
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        if let Err(e) = trash::delete_all(&paths) {
            let _ = on_error.send(format!(
                "Couldn't move to {}: {e}",
                if cfg!(windows) {
                    "the Recycle Bin"
                } else {
                    "the Trash"
                }
            ));
        }
        ctx.request_repaint();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_rules() {
        let dir = std::env::temp_dir().join(format!("rustwin-ops-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), b"1").unwrap();
        std::fs::write(dir.join("b.txt"), b"2").unwrap();
        assert!(
            rename(&dir.join("a.txt"), "b.txt").is_err(),
            "won't overwrite"
        );
        assert!(rename(&dir.join("a.txt"), "x/y").is_err());
        assert!(rename(&dir.join("a.txt"), "  ").is_err());
        let renamed = rename(&dir.join("a.txt"), "c.txt").unwrap();
        assert!(renamed.exists() && !dir.join("a.txt").exists());

        let f1 = new_folder(&dir).unwrap();
        let f2 = new_folder(&dir).unwrap();
        assert_eq!(f1.file_name().unwrap(), "New folder");
        assert_eq!(f2.file_name().unwrap(), "New folder (2)");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn durations() {
        assert_eq!(human_duration(2.0), "a few seconds");
        assert_eq!(human_duration(42.0), "about 42 seconds");
        assert_eq!(human_duration(125.0), "about 3 minutes");
    }
}
