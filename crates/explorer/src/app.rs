//! The Explorer window: state, navigation, actions and layout.

use crate::listing::{self, Entry, Loader, SortBy};
use crate::ops::{self, Clipboard, Jobs};
use crate::places::{self, Tree};
use eframe::egui::{self, Key, Modifiers};
use serde::{Deserialize, Serialize};
use shell_core::copy::Mode;
use shell_core::launch;
use shell_ui::TextureCache;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum View {
    Details,
    List,
    Icons,
    LargeIcons,
    Tiles,
}

impl View {
    pub const ALL: [View; 5] = [
        View::LargeIcons,
        View::Icons,
        View::List,
        View::Details,
        View::Tiles,
    ];
    pub fn label(self) -> &'static str {
        match self {
            View::Details => "Details",
            View::List => "List",
            View::Icons => "Medium icons",
            View::LargeIcons => "Large icons",
            View::Tiles => "Tiles",
        }
    }
}

/// Persisted preferences (explorer.json in the config dir).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub view: View,
    pub sort_by: SortByDef,
    pub ascending: bool,
    pub show_hidden: bool,
    pub show_preview: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortByDef {
    Name,
    Modified,
    Type,
    Size,
}

impl From<SortByDef> for SortBy {
    fn from(s: SortByDef) -> Self {
        match s {
            SortByDef::Name => SortBy::Name,
            SortByDef::Modified => SortBy::Modified,
            SortByDef::Type => SortBy::Type,
            SortByDef::Size => SortBy::Size,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            view: View::Details,
            sort_by: SortByDef::Name,
            ascending: true,
            show_hidden: false,
            show_preview: true,
        }
    }
}

fn settings_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("rustwin")
        .join("explorer.json")
}

/// Everything the UI can ask for; collected while drawing, applied afterwards.
#[derive(Debug, Clone)]
pub enum Action {
    Navigate(PathBuf),
    Open(PathBuf),
    OpenAll(Vec<PathBuf>),
    OpenNewWindow(PathBuf),
    Back,
    Forward,
    Up,
    Refresh,
    /// Click on the item at visible position `pos`.
    Click {
        pos: usize,
        modifiers: Modifiers,
    },
    SelectOnly(usize),
    SelectAll,
    ClearSelection,
    BeginRename,
    CommitRename,
    CancelRename,
    NewFolder,
    Delete,
    Cut,
    Copy,
    Paste(PathBuf),
    Drop {
        paths: Vec<PathBuf>,
        target: PathBuf,
        copy: bool,
    },
    CopyPath,
    /// Copy the current folder's path.
    CopyFolderPath,
    Sort(SortByDef),
    SetView(View),
    ToggleHidden,
    TogglePreview,
    /// Open a Properties window for these paths.
    Properties(Vec<PathBuf>),
}

pub struct Rename {
    pub path: PathBuf,
    pub text: String,
    pub focus_requested: bool,
}

/// Payload for dragging items within/between views.
#[derive(Clone)]
pub struct DragPaths(pub Vec<PathBuf>);

pub struct Explorer {
    pub dir: PathBuf,
    pub history: Vec<PathBuf>,
    pub hist_pos: usize,
    pub entries: Vec<Entry>,
    /// Indices into `entries` after filtering/sorting, in display order.
    pub visible: Vec<usize>,
    pub loading: bool,
    pub load_error: Option<String>,
    loader: Loader,
    pub selected: HashSet<PathBuf>,
    pub anchor: Option<usize>,
    pub focus: Option<usize>,
    pub scroll_to_focus: bool,
    pub renaming: Option<Rename>,
    pub settings: Settings,
    pub filter: String,
    pub address_edit: Option<String>,
    pub textures: TextureCache,
    /// Representative file per extension, so all ".pdf" files share one OS icon load.
    pub ext_icon: HashMap<String, PathBuf>,
    pub clipboard: Clipboard,
    jobs: Jobs,
    pub actions: Vec<Action>,
    pub message: Option<(String, Instant)>,
    err_tx: Sender<String>,
    err_rx: Receiver<String>,
    pub places: Vec<places::Group>,
    pub tree: Tree,
    type_ahead: (String, Instant),
    /// Select (and maybe rename) this path once the next listing arrives.
    pending_select: Option<(PathBuf, bool)>,
    pub grid_columns: usize,
    pub preview: crate::preview::Preview,
    /// The macOS menu bar (None elsewhere).
    pub menubar: Option<shell_ui::menu::MenuBar<crate::menubar::Cmd>>,
    devshot: shell_ui::devshot::DevShot,
    props: Vec<crate::properties::Properties>,
    next_props_id: u64,
}

impl Explorer {
    pub fn new(cc: &eframe::CreationContext<'_>, start: PathBuf) -> Self {
        crate::theme::apply(&cc.egui_ctx);
        let settings: Settings = std::fs::read(settings_path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let (err_tx, err_rx) = mpsc::channel();
        let mut s = Self {
            dir: start.clone(),
            history: vec![start.clone()],
            hist_pos: 0,
            entries: Vec::new(),
            visible: Vec::new(),
            loading: true,
            load_error: None,
            loader: Loader::new(&cc.egui_ctx),
            selected: HashSet::new(),
            anchor: None,
            focus: None,
            scroll_to_focus: false,
            renaming: None,
            settings,
            filter: String::new(),
            address_edit: None,
            textures: TextureCache::new(&cc.egui_ctx, 4),
            ext_icon: HashMap::new(),
            clipboard: Clipboard::default(),
            jobs: Jobs::default(),
            actions: Vec::new(),
            message: None,
            err_tx,
            err_rx,
            places: places::groups(),
            tree: Tree::default(),
            type_ahead: (String::new(), Instant::now()),
            pending_select: None,
            grid_columns: 1,
            preview: Default::default(),
            menubar: crate::menubar::install(&cc.egui_ctx),
            devshot: shell_ui::devshot::DevShot::from_env(),
            props: Vec::new(),
            next_props_id: 0,
        };
        // Dev aid: RUSTWIN_SELECT=<name> selects that item once the folder loads.
        if let Some(name) = std::env::var_os("RUSTWIN_SELECT") {
            s.pending_select = Some((start.join(name), false));
        }
        // Dev aid: RUSTWIN_PROPERTIES=<path> opens its Properties window at start.
        if let Some(p) = std::env::var_os("RUSTWIN_PROPERTIES") {
            s.actions.push(Action::Properties(vec![PathBuf::from(p)]));
        }
        s.loader.load(&start);
        s.loader.watch(&start);
        s
    }

    fn save_settings(&self) {
        let p = settings_path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(
            p,
            serde_json::to_vec_pretty(&self.settings).unwrap_or_default(),
        );
    }

    pub fn flash(&mut self, msg: impl Into<String>) {
        self.message = Some((msg.into(), Instant::now()));
    }

    // ----- navigation -------------------------------------------------------

    fn go(&mut self, dir: PathBuf, push_history: bool) {
        let dir = std::fs::canonicalize(&dir).unwrap_or(dir);
        if !dir.is_dir() {
            self.flash(format!("Can't find \"{}\".", dir.display()));
            return;
        }
        if push_history && dir != self.dir {
            self.history.truncate(self.hist_pos + 1);
            self.history.push(dir.clone());
            self.hist_pos = self.history.len() - 1;
        }
        // Remember which folder we came from so going Up re-selects it.
        let came_from = self.dir.clone();
        self.dir = dir.clone();
        self.filter.clear();
        self.selected.clear();
        self.anchor = None;
        self.focus = None;
        self.renaming = None;
        self.address_edit = None;
        self.loading = true;
        self.load_error = None;
        self.textures.clear_queue();
        if came_from.parent() == Some(dir.as_path()) {
            self.pending_select = Some((came_from, false));
        }
        self.loader.load(&dir);
        self.loader.watch(&dir);
    }

    pub fn can_back(&self) -> bool {
        self.hist_pos > 0
    }
    pub fn can_forward(&self) -> bool {
        self.hist_pos + 1 < self.history.len()
    }

    fn reload(&mut self) {
        self.loader.load(&self.dir.clone());
    }

    /// Recompute `visible` from entries + filter + sort, keeping selection.
    pub fn rebuild_visible(&mut self) {
        listing::sort(
            &mut self.entries,
            self.settings.sort_by.into(),
            self.settings.ascending,
        );
        let needle = self.filter.trim().to_lowercase();
        self.visible = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| self.settings.show_hidden || !e.hidden)
            .filter(|(_, e)| needle.is_empty() || e.name.to_lowercase().contains(&needle))
            .map(|(i, _)| i)
            .collect();
        let live: HashSet<&PathBuf> = self
            .visible
            .iter()
            .map(|&i| &self.entries[i].path)
            .collect();
        self.selected.retain(|p| live.contains(p));
        if self.focus.is_some_and(|f| f >= self.visible.len()) {
            self.focus = None;
        }
    }

    pub fn entry_at(&self, pos: usize) -> Option<&Entry> {
        self.visible.get(pos).map(|&i| &self.entries[i])
    }

    pub fn pos_of(&self, path: &Path) -> Option<usize> {
        self.visible
            .iter()
            .position(|&i| self.entries[i].path == path)
    }

    pub fn selected_paths(&self) -> Vec<PathBuf> {
        // In display order, not hash order.
        self.visible
            .iter()
            .map(|&i| &self.entries[i].path)
            .filter(|p| self.selected.contains(*p))
            .cloned()
            .collect()
    }

    pub fn is_cut(&self, path: &Path) -> bool {
        self.clipboard.cut && self.clipboard.paths.iter().any(|p| p == path)
    }

    // ----- per-frame --------------------------------------------------------

    fn poll(&mut self) {
        if let Some(l) = self.loader.poll() {
            self.loading = false;
            match l.result {
                Ok(entries) => {
                    self.entries = entries;
                    self.load_error = None;
                }
                Err(e) => {
                    self.entries.clear();
                    self.load_error = Some(e);
                }
            }
            self.rebuild_visible();
            if let Some((path, rename)) = self.pending_select.take() {
                if let Some(pos) = self.pos_of(&path) {
                    self.select_only(pos);
                    self.scroll_to_focus = true;
                    if rename {
                        self.actions.push(Action::BeginRename);
                    }
                } else if !self.entries.is_empty() && rename {
                    // The watcher may deliver the listing before the new item exists.
                    self.pending_select = Some((path, rename));
                }
            }
        }
        if self.loader.changed() {
            self.tree.refresh(&self.dir.clone());
            self.reload();
        }
        for e in self.err_rx.try_iter().collect::<Vec<_>>() {
            self.flash(e);
        }
    }

    pub fn select_only(&mut self, pos: usize) {
        self.selected.clear();
        if let Some(e) = self.entry_at(pos) {
            self.selected.insert(e.path.clone());
        }
        self.anchor = Some(pos);
        self.focus = Some(pos);
    }

    fn apply(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::Navigate(p) => self.go(p, true),
            Action::Open(p) => {
                if p.is_dir()
                    && shell_core::filekind::kind_of(&p, true) == shell_core::filekind::Kind::Folder
                {
                    self.go(p, true);
                } else if let Err(e) = launch::open(&p) {
                    self.flash(format!("Couldn't open {}: {e}", p.display()));
                }
            }
            Action::OpenNewWindow(p) => {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).arg(p).spawn();
                }
            }
            Action::Back if self.can_back() => {
                self.hist_pos -= 1;
                self.go(self.history[self.hist_pos].clone(), false);
            }
            Action::Forward if self.can_forward() => {
                self.hist_pos += 1;
                self.go(self.history[self.hist_pos].clone(), false);
            }
            Action::Back | Action::Forward => {}
            Action::Up => {
                if let Some(parent) = self.dir.parent().map(Path::to_path_buf) {
                    self.go(parent, true);
                }
            }
            Action::Refresh => {
                self.tree = Tree::default();
                self.places = places::groups();
                self.reload();
            }
            Action::Click { pos, modifiers } => {
                let Some(path) = self.entry_at(pos).map(|e| e.path.clone()) else {
                    return;
                };
                if modifiers.shift {
                    let a = self.anchor.unwrap_or(pos);
                    if !modifiers.command {
                        self.selected.clear();
                    }
                    for p in a.min(pos)..=a.max(pos) {
                        if let Some(e) = self.entry_at(p) {
                            self.selected.insert(e.path.clone());
                        }
                    }
                    self.focus = Some(pos);
                } else if modifiers.command {
                    if !self.selected.remove(&path) {
                        self.selected.insert(path);
                    }
                    self.anchor = Some(pos);
                    self.focus = Some(pos);
                } else {
                    self.select_only(pos);
                }
            }
            Action::SelectOnly(pos) => self.select_only(pos),
            Action::SelectAll => {
                self.selected = self
                    .visible
                    .iter()
                    .map(|&i| self.entries[i].path.clone())
                    .collect();
            }
            Action::ClearSelection => {
                self.selected.clear();
                self.anchor = None;
            }
            Action::BeginRename => {
                let sel = self.selected_paths();
                if let [path] = sel.as_slice() {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    self.renaming = Some(Rename {
                        path: path.clone(),
                        text: name,
                        focus_requested: false,
                    });
                    self.scroll_to_focus = true;
                }
            }
            Action::CommitRename => {
                if let Some(r) = self.renaming.take() {
                    match ops::rename(&r.path, &r.text) {
                        Ok(new) => {
                            self.pending_select = Some((new, false));
                            self.reload();
                        }
                        Err(e) => {
                            self.flash(e);
                            self.renaming = Some(r); // let them fix it
                        }
                    }
                }
            }
            Action::CancelRename => self.renaming = None,
            Action::NewFolder => match ops::new_folder(&self.dir) {
                Ok(p) => {
                    self.pending_select = Some((p, true));
                    self.reload();
                }
                Err(e) => self.flash(format!("Couldn't create a folder: {e}")),
            },
            Action::Delete => {
                let paths = self.selected_paths();
                if !paths.is_empty() {
                    let n = paths.len();
                    ops::trash(paths, ctx, self.err_tx.clone());
                    let bin = if cfg!(windows) {
                        "Recycle Bin"
                    } else {
                        "Trash"
                    };
                    self.flash(format!(
                        "Moved {n} item{} to the {bin}",
                        if n == 1 { "" } else { "s" }
                    ));
                }
            }
            Action::Cut | Action::Copy => {
                let paths = self.selected_paths();
                if !paths.is_empty() {
                    let cut = matches!(action, Action::Cut);
                    self.flash(format!(
                        "{} {} item{}",
                        if cut { "Cut" } else { "Copied" },
                        paths.len(),
                        if paths.len() == 1 { "" } else { "s" }
                    ));
                    self.clipboard = Clipboard { paths, cut };
                }
            }
            Action::Paste(target) => {
                if self.clipboard.paths.is_empty() {
                    return;
                }
                let mode = if self.clipboard.cut {
                    Mode::Move
                } else {
                    Mode::Copy
                };
                self.jobs
                    .start(ctx, self.clipboard.paths.clone(), target, mode);
                if self.clipboard.cut {
                    self.clipboard = Clipboard::default();
                }
            }
            Action::Drop {
                paths,
                target,
                copy,
            } => {
                // Dropping onto itself or its own folder does nothing.
                let paths: Vec<PathBuf> = paths
                    .into_iter()
                    .filter(|p| p != &target && p.parent() != Some(target.as_path()))
                    .collect();
                if !paths.is_empty() {
                    self.jobs.start(
                        ctx,
                        paths,
                        target,
                        if copy { Mode::Copy } else { Mode::Move },
                    );
                }
            }
            Action::OpenAll(paths) => {
                for p in paths {
                    self.apply(ctx, Action::Open(p));
                }
            }
            Action::CopyFolderPath => ctx.copy_text(self.dir.display().to_string()),
            Action::CopyPath => {
                let text = self
                    .selected_paths()
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join("\n");
                let text = if text.is_empty() {
                    self.dir.display().to_string()
                } else {
                    text
                };
                ctx.copy_text(text);
                self.flash("Copied path");
            }
            Action::Sort(by) => {
                if self.settings.sort_by == by {
                    self.settings.ascending = !self.settings.ascending;
                } else {
                    self.settings.sort_by = by;
                    self.settings.ascending = by != SortByDef::Modified; // newest first feels right
                }
                self.rebuild_visible();
                self.save_settings();
            }
            Action::SetView(v) => {
                self.settings.view = v;
                self.save_settings();
            }
            Action::ToggleHidden => {
                self.settings.show_hidden = !self.settings.show_hidden;
                self.rebuild_visible();
                self.save_settings();
            }
            Action::TogglePreview => {
                self.settings.show_preview = !self.settings.show_preview;
                self.save_settings();
            }
            Action::Properties(paths) => {
                let paths = if paths.is_empty() {
                    vec![self.dir.clone()]
                } else {
                    paths
                };
                self.next_props_id += 1;
                self.props.push(crate::properties::Properties::new(
                    self.next_props_id,
                    paths,
                    ctx,
                ));
            }
        }
    }

    /// Keyboard shortcuts for the file view (ignored while typing in a text box).
    fn keys(&mut self, ctx: &egui::Context) {
        let typing = ctx.egui_wants_keyboard_input();
        let ev: Vec<egui::Event> = ctx.input(|i| i.events.clone());
        let m = ctx.input(|i| i.modifiers);

        for e in &ev {
            match e {
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    let cmd = modifiers.command;
                    match key {
                        // These work everywhere (even with the search box focused).
                        Key::ArrowLeft if modifiers.alt => self.actions.push(Action::Back),
                        Key::ArrowRight if modifiers.alt => self.actions.push(Action::Forward),
                        Key::ArrowUp if modifiers.alt || (cmd && cfg!(target_os = "macos")) => {
                            self.actions.push(Action::Up)
                        }
                        Key::OpenBracket if cmd => self.actions.push(Action::Back),
                        Key::CloseBracket if cmd => self.actions.push(Action::Forward),
                        Key::F5 => self.actions.push(Action::Refresh),
                        Key::R if cmd => self.actions.push(Action::Refresh),
                        Key::N if cmd && modifiers.shift => self.actions.push(Action::NewFolder),
                        Key::N if cmd => self.actions.push(Action::OpenNewWindow(self.dir.clone())),
                        Key::L if cmd => self.address_edit = Some(self.dir.display().to_string()),
                        _ if typing => {}
                        Key::Enter if modifiers.alt && !cfg!(target_os = "macos") => {
                            self.actions.push(Action::Properties(self.selected_paths()))
                        }
                        Key::I if cmd && cfg!(target_os = "macos") => {
                            self.actions.push(Action::Properties(self.selected_paths()))
                        }
                        Key::Enter if self.renaming.is_none() => {
                            for p in self.selected_paths().into_iter().take(16) {
                                self.actions.push(Action::Open(p));
                            }
                        }
                        Key::ArrowDown if cmd && cfg!(target_os = "macos") => {
                            for p in self.selected_paths().into_iter().take(16) {
                                self.actions.push(Action::Open(p));
                            }
                        }
                        Key::Backspace if !cmd => self.actions.push(Action::Back),
                        Key::F2 => self.actions.push(Action::BeginRename),
                        Key::Delete => self.actions.push(Action::Delete),
                        Key::Backspace if cmd => self.actions.push(Action::Delete), // macOS: ⌘⌫
                        Key::A if cmd => self.actions.push(Action::SelectAll),
                        Key::C if cmd && modifiers.alt => self.actions.push(Action::CopyPath),
                        Key::C if cmd => self.actions.push(Action::Copy),
                        Key::X if cmd => self.actions.push(Action::Cut),
                        Key::V if cmd => self.actions.push(Action::Paste(self.dir.clone())),
                        Key::Escape => self.actions.push(Action::ClearSelection),
                        Key::ArrowDown
                        | Key::ArrowUp
                        | Key::ArrowLeft
                        | Key::ArrowRight
                        | Key::Home
                        | Key::End => self.move_focus(*key, *modifiers),
                        _ => {}
                    }
                }
                // Copy/cut/paste arrive as dedicated events on some platforms.
                egui::Event::Copy if !typing => self.actions.push(Action::Copy),
                egui::Event::Cut if !typing => self.actions.push(Action::Cut),
                egui::Event::Paste(_) if !typing => {
                    self.actions.push(Action::Paste(self.dir.clone()))
                }
                // Type-ahead: typing a name jumps to the first match.
                egui::Event::Text(t) if !typing && !m.command => self.type_ahead(t),
                _ => {}
            }
        }
    }

    fn move_focus(&mut self, key: Key, m: Modifiers) {
        let n = self.visible.len();
        if n == 0 {
            return;
        }
        let cols = if self.settings.view == View::Details {
            1
        } else {
            self.grid_columns.max(1)
        };
        let cur = self.focus.unwrap_or(0) as isize;
        let next = match key {
            Key::ArrowDown => cur + cols as isize,
            Key::ArrowUp => cur - cols as isize,
            Key::ArrowRight if cols > 1 => cur + 1,
            Key::ArrowLeft if cols > 1 => cur - 1,
            Key::Home => 0,
            Key::End => n as isize - 1,
            _ => return,
        };
        let next = if self.focus.is_none() {
            0
        } else {
            next.clamp(0, n as isize - 1) as usize
        };
        if m.shift {
            self.actions.push(Action::Click {
                pos: next,
                modifiers: Modifiers {
                    shift: true,
                    ..Default::default()
                },
            });
        } else {
            self.actions.push(Action::SelectOnly(next));
        }
        self.scroll_to_focus = true;
    }

    fn type_ahead(&mut self, t: &str) {
        if self.type_ahead.1.elapsed() > Duration::from_millis(900) {
            self.type_ahead.0.clear();
        }
        self.type_ahead.0.push_str(&t.to_lowercase());
        self.type_ahead.1 = Instant::now();
        let prefix = self.type_ahead.0.clone();
        if let Some(pos) = (0..self.visible.len()).find(|&p| {
            self.entry_at(p)
                .is_some_and(|e| e.name.to_lowercase().starts_with(&prefix))
        }) {
            self.actions.push(Action::SelectOnly(pos));
            self.scroll_to_focus = true;
        }
    }

    fn external_drops(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if !dropped.is_empty() {
            self.actions.push(Action::Drop {
                paths: dropped,
                target: self.dir.clone(),
                copy: true,
            });
        }
    }
}

impl eframe::App for Explorer {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.textures.begin_frame();
        self.poll();
        self.keys(&ctx);
        self.menu_bar(&ctx);
        self.external_drops(&ctx);

        let title = self
            .dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.dir.display().to_string());
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));

        self.layout(ui);
        self.jobs.ui(&ctx);
        let mut props_changed = false;
        for p in &mut self.props {
            props_changed |= p.ui(&ctx, &mut self.textures);
        }
        self.props.retain(|p| p.open);
        if props_changed {
            self.reload();
        }
        self.devshot.tick(&ctx);

        let was_active = self.jobs.any_active();
        let actions = std::mem::take(&mut self.actions);
        for a in actions {
            self.apply(&ctx, a);
        }
        if was_active {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }
}
