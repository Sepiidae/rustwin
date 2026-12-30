//! The macOS menu bar: File, Edit, View and Go, like Finder's. Commands map
//! onto the same [`Action`]s as the toolbar, context menus and keyboard.

use crate::app::{Action, Explorer, SortByDef, View};
use eframe::egui;
use shell_ui::menu::{Menu, MenuBar, Shortcut};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    NewWindow,
    NewFolder,
    Open,
    GetInfo,
    Rename,
    Trash,
    CloseWindow,
    Cut,
    Copy,
    Paste,
    CopyPath,
    SelectAll,
    View(View),
    Sort(SortByDef),
    ShowHidden,
    ShowPreview,
    Refresh,
    Back,
    Forward,
    Enclosing,
    GoTo,
    Home,
    Desktop,
    Documents,
    Downloads,
    Applications,
}

fn menus() -> Vec<(String, Menu<Cmd>)> {
    use Shortcut as K;
    let file = Menu::new()
        .item("New Window", Cmd::NewWindow)
        .key(K::cmd('n'))
        .item("New Folder", Cmd::NewFolder)
        .key(K::cmd_shift('n'))
        .separator()
        .item("Open", Cmd::Open)
        .key(K::cmd(K::DOWN))
        .item("Get Info", Cmd::GetInfo)
        .key(K::cmd('i'))
        .item("Rename", Cmd::Rename)
        .separator()
        .item("Move to Trash", Cmd::Trash)
        .key(K::cmd(K::BACKSPACE))
        .separator()
        .item("Close Window", Cmd::CloseWindow)
        .key(K::cmd('w'));
    let edit = Menu::new()
        .item("Cut", Cmd::Cut)
        .key(K::cmd('x'))
        .item("Copy", Cmd::Copy)
        .key(K::cmd('c'))
        .item("Paste", Cmd::Paste)
        .key(K::cmd('v'))
        .item("Copy Path", Cmd::CopyPath)
        .key(K::cmd_alt('c'))
        .separator()
        .item("Select All", Cmd::SelectAll)
        .key(K::cmd('a'));
    let mut view = Menu::new();
    for (v, key) in [
        (View::LargeIcons, '1'),
        (View::Icons, '2'),
        (View::List, '3'),
        (View::Details, '4'),
        (View::Tiles, '5'),
    ] {
        view = view.check(v.label(), false, Cmd::View(v)).key(K::cmd(key));
    }
    let sort = Menu::new()
        .check("Name", false, Cmd::Sort(SortByDef::Name))
        .check("Date Modified", false, Cmd::Sort(SortByDef::Modified))
        .check("Type", false, Cmd::Sort(SortByDef::Type))
        .check("Size", false, Cmd::Sort(SortByDef::Size));
    let view = view
        .separator()
        .submenu("Sort By", sort)
        .separator()
        .check("Show Hidden Files", false, Cmd::ShowHidden)
        .key(K::cmd_shift('.'))
        .check("Show Preview", false, Cmd::ShowPreview)
        .key(K::cmd_shift('p'))
        .separator()
        .item("Refresh", Cmd::Refresh)
        .key(K::cmd('r'));
    let go = Menu::new()
        .item("Back", Cmd::Back)
        .key(K::cmd('['))
        .item("Forward", Cmd::Forward)
        .key(K::cmd(']'))
        .item("Enclosing Folder", Cmd::Enclosing)
        .key(K::cmd(K::UP))
        .separator()
        .item("Home", Cmd::Home)
        .key(K::cmd_shift('h'))
        .item("Desktop", Cmd::Desktop)
        .key(K::cmd_shift('d'))
        .item("Documents", Cmd::Documents)
        .key(K::cmd_shift('o'))
        .item("Downloads", Cmd::Downloads)
        .key(K::cmd_alt('l'))
        .item("Applications", Cmd::Applications)
        .key(K::cmd_shift('a'))
        .separator()
        .item("Go to Folder…", Cmd::GoTo)
        .key(K::cmd('l'));
    vec![
        ("File".into(), file),
        ("Edit".into(), edit),
        ("View".into(), view),
        ("Go".into(), go),
    ]
}

pub fn install(ctx: &egui::Context) -> Option<MenuBar<Cmd>> {
    MenuBar::install(ctx, menus())
}

impl Explorer {
    /// Applies menu-bar picks and refreshes item states. Call once a frame.
    pub fn menu_bar(&mut self, ctx: &egui::Context) {
        let Some(bar) = self.menubar.take() else {
            return;
        };
        for cmd in bar.take() {
            self.menu_command(ctx, cmd);
        }
        // While a text field has focus, editing shortcuts must reach it.
        let typing = ctx.egui_wants_keyboard_input();
        let any = !self.selected.is_empty();
        let can_back = self.hist_pos > 0;
        let can_fwd = self.hist_pos + 1 < self.history.len();
        let has_parent = self.dir.parent().is_some();
        bar.update(|c| match c {
            Cmd::Cut | Cmd::Copy | Cmd::Trash => (any && !typing, false),
            Cmd::Open | Cmd::Rename => (any && !typing, false),
            Cmd::GetInfo => (!typing, false),
            Cmd::Paste => (!typing && !self.clipboard.paths.is_empty(), false),
            Cmd::CopyPath | Cmd::SelectAll => (!typing, false),
            Cmd::View(v) => (true, self.settings.view == *v),
            Cmd::Sort(s) => (true, self.settings.sort_by == *s),
            Cmd::ShowHidden => (true, self.settings.show_hidden),
            Cmd::ShowPreview => (true, self.settings.show_preview),
            Cmd::Back => (can_back && !typing, false),
            Cmd::Forward => (can_fwd && !typing, false),
            Cmd::Enclosing => (has_parent, false),
            _ => (true, false),
        });
        self.menubar = Some(bar);
    }

    fn menu_command(&mut self, ctx: &egui::Context, cmd: Cmd) {
        let go = |p: Option<PathBuf>| p.map(Action::Navigate);
        let action = match cmd {
            Cmd::NewWindow => Some(Action::OpenNewWindow(self.dir.clone())),
            Cmd::NewFolder => Some(Action::NewFolder),
            Cmd::Open => {
                for p in self.selected_paths().into_iter().take(16) {
                    self.actions.push(Action::Open(p));
                }
                None
            }
            Cmd::GetInfo => Some(Action::Properties(self.selected_paths())),
            Cmd::Rename => Some(Action::BeginRename),
            Cmd::Trash => Some(Action::Delete),
            Cmd::CloseWindow => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                None
            }
            Cmd::Cut => Some(Action::Cut),
            Cmd::Copy => Some(Action::Copy),
            Cmd::Paste => Some(Action::Paste(self.dir.clone())),
            Cmd::CopyPath => Some(Action::CopyPath),
            Cmd::SelectAll => Some(Action::SelectAll),
            Cmd::View(v) => Some(Action::SetView(v)),
            Cmd::Sort(s) => Some(Action::Sort(s)),
            Cmd::ShowHidden => Some(Action::ToggleHidden),
            Cmd::ShowPreview => Some(Action::TogglePreview),
            Cmd::Refresh => Some(Action::Refresh),
            Cmd::Back => Some(Action::Back),
            Cmd::Forward => Some(Action::Forward),
            Cmd::Enclosing => Some(Action::Up),
            Cmd::GoTo => {
                self.address_edit = Some(self.dir.display().to_string());
                None
            }
            Cmd::Home => go(dirs::home_dir()),
            Cmd::Desktop => go(dirs::desktop_dir()),
            Cmd::Documents => go(dirs::document_dir()),
            Cmd::Downloads => go(dirs::download_dir()),
            Cmd::Applications => Some(Action::Navigate(PathBuf::from("/Applications"))),
        };
        self.actions.extend(action);
    }
}
