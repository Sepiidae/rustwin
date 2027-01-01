//! Menus described once and shown natively where possible.
//!
//! Build a [`Menu`] of items that carry an action value. On macOS,
//! [`context_menu`] pops up a real `NSMenu` (with the system's look,
//! keyboard navigation and type-to-select), and on Windows a Win32 popup
//! menu; elsewhere it draws the same items as an egui context menu.

use egui::{Response, Ui};

/// One entry of a [`Menu`].
#[derive(Clone, Debug)]
pub enum Item<A> {
    Action {
        label: String,
        action: A,
        enabled: bool,
        checked: bool,
        /// The default command (shown bold in the egui menu).
        default: bool,
        shortcut: Option<Shortcut>,
    },
    Separator,
    Submenu {
        label: String,
        menu: Menu<A>,
    },
}

/// A keyboard shortcut: ⌘ on macOS (Ctrl elsewhere) plus `key`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub key: char,
    pub shift: bool,
    pub alt: bool,
}

impl Shortcut {
    pub const BACKSPACE: char = '\u{8}';
    pub const UP: char = '\u{F700}';
    pub const DOWN: char = '\u{F701}';

    pub fn cmd(key: char) -> Self {
        Self {
            key,
            shift: false,
            alt: false,
        }
    }
    pub fn cmd_shift(key: char) -> Self {
        Self {
            key,
            shift: true,
            alt: false,
        }
    }
    pub fn cmd_alt(key: char) -> Self {
        Self {
            key,
            shift: false,
            alt: true,
        }
    }

    /// "⌘⇧N" on macOS, "Ctrl+Shift+N" elsewhere.
    pub fn label(&self) -> String {
        let key = match self.key {
            Self::BACKSPACE => {
                if cfg!(target_os = "macos") {
                    "⌫".into()
                } else {
                    "Backspace".into()
                }
            }
            Self::UP => "↑".into(),
            Self::DOWN => "↓".into(),
            c => c.to_uppercase().to_string(),
        };
        if cfg!(target_os = "macos") {
            format!(
                "{}{}⌘{key}",
                if self.alt { "⌥" } else { "" },
                if self.shift { "⇧" } else { "" }
            )
        } else {
            format!(
                "Ctrl+{}{}{key}",
                if self.shift { "Shift+" } else { "" },
                if self.alt { "Alt+" } else { "" }
            )
        }
    }
}

/// A list of menu items, built with the chaining methods.
#[derive(Clone, Debug)]
pub struct Menu<A> {
    pub items: Vec<Item<A>>,
}

impl<A> Default for Menu<A> {
    fn default() -> Self {
        Self { items: Vec::new() }
    }
}

impl<A> Menu<A> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn item(self, label: impl Into<String>, action: A) -> Self {
        self.push(label, action, true, false, false)
    }

    /// An item that is greyed out unless `enabled`.
    pub fn item_enabled(self, label: impl Into<String>, enabled: bool, action: A) -> Self {
        self.push(label, action, enabled, false, false)
    }

    /// The default command: bold in egui menus, first in native ones.
    pub fn default_item(self, label: impl Into<String>, action: A) -> Self {
        self.push(label, action, true, false, true)
    }

    /// An item with a check mark (or radio dot in egui) when `checked`.
    pub fn check(self, label: impl Into<String>, checked: bool, action: A) -> Self {
        self.push(label, action, true, checked, false)
    }

    /// Adds `label` → `action` only when `cond` holds.
    pub fn item_if(self, cond: bool, label: impl Into<String>, action: A) -> Self {
        if cond { self.item(label, action) } else { self }
    }

    /// Gives the most recently added item a keyboard shortcut.
    pub fn key(mut self, shortcut: Shortcut) -> Self {
        if let Some(Item::Action { shortcut: s, .. }) = self.items.last_mut() {
            *s = Some(shortcut);
        }
        self
    }

    pub fn separator(mut self) -> Self {
        // No leading, trailing or doubled separators.
        if self
            .items
            .last()
            .is_some_and(|i| !matches!(i, Item::Separator))
        {
            self.items.push(Item::Separator);
        }
        self
    }

    pub fn submenu(mut self, label: impl Into<String>, menu: Menu<A>) -> Self {
        self.items.push(Item::Submenu {
            label: label.into(),
            menu,
        });
        self
    }

    fn push(
        mut self,
        label: impl Into<String>,
        action: A,
        enabled: bool,
        checked: bool,
        default: bool,
    ) -> Self {
        self.items.push(Item::Action {
            label: label.into(),
            action,
            enabled,
            checked,
            default,
            shortcut: None,
        });
        self
    }

    /// Items with trailing separators removed.
    fn trimmed(&self) -> &[Item<A>] {
        let mut n = self.items.len();
        while n > 0 && matches!(self.items[n - 1], Item::Separator) {
            n -= 1;
        }
        &self.items[..n]
    }

    /// Every action, depth first, in the order native item tags are assigned.
    pub fn actions(&self) -> Vec<&A> {
        let mut out = Vec::new();
        fn walk<'a, A>(items: &'a [Item<A>], out: &mut Vec<&'a A>) {
            for i in items {
                match i {
                    Item::Action { action, .. } => out.push(action),
                    Item::Submenu { menu, .. } => walk(menu.trimmed(), out),
                    Item::Separator => {}
                }
            }
        }
        walk(self.trimmed(), &mut out);
        out
    }
}

/// Shows `build()` as the right-click menu of `resp` and returns the chosen
/// action, if any. `build` only runs when the menu opens.
pub fn context_menu<A: Clone>(resp: &Response, build: impl FnOnce() -> Menu<A>) -> Option<A> {
    if native::AVAILABLE {
        if resp.secondary_clicked() {
            let menu = build();
            return native::popup(&menu).and_then(|i| menu.actions().get(i).map(|a| (*a).clone()));
        }
        return None;
    }
    let mut picked = None;
    resp.context_menu(|ui| picked = show_egui(ui, &build()));
    picked
}

/// Draws `menu` inside an open egui menu and returns the clicked action.
pub fn show_egui<A: Clone>(ui: &mut Ui, menu: &Menu<A>) -> Option<A> {
    let mut picked = None;
    for item in menu.trimmed() {
        match item {
            Item::Action {
                label,
                action,
                enabled,
                checked,
                default,
                shortcut,
            } => {
                let text = if *default {
                    egui::RichText::new(label).strong()
                } else {
                    egui::RichText::new(label)
                };
                let resp = if *checked {
                    ui.add_enabled(*enabled, egui::RadioButton::new(true, text))
                } else {
                    let mut b = egui::Button::new(text);
                    if let Some(k) = shortcut {
                        b = b.shortcut_text(k.label());
                    }
                    ui.add_enabled(*enabled, b)
                };
                if resp.clicked() {
                    picked = Some(action.clone());
                    ui.close();
                }
            }
            Item::Separator => {
                ui.separator();
            }
            Item::Submenu { label, menu } => {
                ui.menu_button(label, |ui| {
                    if let Some(a) = show_egui(ui, menu) {
                        picked = Some(a);
                    }
                });
            }
        }
    }
    picked
}

#[cfg(target_os = "macos")]
pub(crate) mod native {
    use super::{Item, Menu};
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject};
    use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
    use objc2_app_kit::{
        NSApplication, NSControlStateValueOff, NSControlStateValueOn, NSEvent,
        NSEventModifierFlags, NSMenu, NSMenuItem,
    };
    use objc2_foundation::NSString;
    use std::cell::{Cell, RefCell};

    pub const AVAILABLE: bool = true;

    type PickHandler = Box<dyn Fn(isize)>;

    thread_local! {
        static PICKED: Cell<Option<isize>> = const { Cell::new(None) };
        /// Called after each pick, e.g. to wake the egui event loop.
        static ON_PICK: RefCell<Option<PickHandler>> = const { RefCell::new(None) };
    }

    define_class!(
        // SAFETY: NSObject has no subclassing requirements; no ivars or Drop.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "RustwinMenuTarget"]
        pub(crate) struct Target;

        impl Target {
            #[unsafe(method(pick:))]
            fn pick(&self, sender: &NSMenuItem) {
                let tag = sender.tag();
                PICKED.set(Some(tag));
                ON_PICK.with_borrow(|f| {
                    if let Some(f) = f {
                        f(tag);
                    }
                });
            }
        }
    );

    impl Target {
        pub(crate) fn new(mtm: MainThreadMarker) -> Retained<Self> {
            // SAFETY: plain NSObject init.
            unsafe { msg_send![Self::alloc(mtm), init] }
        }
    }

    /// Calls `f(tag)` whenever any native menu item is chosen (menu bar too).
    pub(crate) fn set_on_pick(f: Box<dyn Fn(isize)>) {
        ON_PICK.set(Some(f));
    }

    /// Builds `items` into `menu`; item tags count from `*next`.
    pub(crate) fn fill<A>(
        mtm: MainThreadMarker,
        menu: &NSMenu,
        items: &Menu<A>,
        target: &Target,
        next: &mut isize,
        made: &mut Vec<Retained<NSMenuItem>>,
    ) {
        fn go<A>(
            mtm: MainThreadMarker,
            menu: &NSMenu,
            items: &[Item<A>],
            target: &Target,
            next: &mut isize,
            made: &mut Vec<Retained<NSMenuItem>>,
        ) {
            menu.setAutoenablesItems(false);
            for item in items {
                match item {
                    Item::Separator => menu.addItem(&NSMenuItem::separatorItem(mtm)),
                    Item::Action {
                        label,
                        enabled,
                        checked,
                        shortcut,
                        ..
                    } => {
                        let tag = *next;
                        *next += 1;
                        let (key, mods) = shortcut
                            .map(key_equivalent)
                            .unwrap_or((String::new(), NSEventModifierFlags::empty()));
                        // SAFETY: `pick:` exists on Target and takes the sender.
                        let mi = unsafe {
                            NSMenuItem::initWithTitle_action_keyEquivalent(
                                NSMenuItem::alloc(mtm),
                                &NSString::from_str(label),
                                Some(sel!(pick:)),
                                &NSString::from_str(&key),
                            )
                        };
                        if !key.is_empty() {
                            mi.setKeyEquivalentModifierMask(mods);
                        }
                        // SAFETY: the caller keeps `target` alive as long as the menu.
                        unsafe { mi.setTarget(Some(target as &AnyObject)) };
                        mi.setTag(tag);
                        mi.setEnabled(*enabled);
                        if *checked {
                            mi.setState(NSControlStateValueOn);
                        }
                        menu.addItem(&mi);
                        made.push(mi);
                    }
                    Item::Submenu { label, menu: sub } => {
                        let title = NSString::from_str(label);
                        let mi = NSMenuItem::new(mtm);
                        mi.setTitle(&title);
                        let m = NSMenu::initWithTitle(NSMenu::alloc(mtm), &title);
                        go(mtm, &m, sub.trimmed(), target, next, made);
                        mi.setSubmenu(Some(&m));
                        menu.addItem(&mi);
                    }
                }
            }
        }
        go(mtm, menu, items.trimmed(), target, next, made);
    }

    fn key_equivalent(k: super::Shortcut) -> (String, NSEventModifierFlags) {
        let mut mods = NSEventModifierFlags::Command;
        if k.shift {
            mods |= NSEventModifierFlags::Shift;
        }
        if k.alt {
            mods |= NSEventModifierFlags::Option;
        }
        (k.key.to_lowercase().to_string(), mods)
    }

    /// Menu-bar item tags start here so they never collide with popups.
    const BAR_BASE: isize = 1 << 20;

    thread_local! {
        static BAR_PICKS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    }

    pub struct Bar {
        _target: Retained<Target>,
        items: Vec<Retained<NSMenuItem>>,
    }

    /// Adds `menus` to the app's menu bar after the application menu.
    pub fn install_bar<A>(menus: &[(String, Menu<A>)], wake: Box<dyn Fn()>) -> Option<Bar> {
        let mtm = MainThreadMarker::new()?;
        let app = NSApplication::sharedApplication(mtm);
        let main = app.mainMenu().unwrap_or_else(|| {
            let m = NSMenu::new(mtm);
            app.setMainMenu(Some(&m));
            m
        });
        let target = Target::new(mtm);
        let mut next = BAR_BASE;
        let mut items = Vec::new();
        let insert_at = main.numberOfItems().min(1);
        for (i, (title, menu)) in menus.iter().enumerate() {
            let title = NSString::from_str(title);
            let top = NSMenuItem::new(mtm);
            top.setTitle(&title);
            let sub = NSMenu::initWithTitle(NSMenu::alloc(mtm), &title);
            fill(mtm, &sub, menu, &target, &mut next, &mut items);
            top.setSubmenu(Some(&sub));
            main.insertItem_atIndex(&top, insert_at + i as isize);
        }
        set_on_pick(Box::new(move |tag| {
            if let Ok(i) = usize::try_from(tag - BAR_BASE) {
                BAR_PICKS.with_borrow_mut(|p| p.push(i));
                wake();
            }
        }));
        Some(Bar {
            _target: target,
            items,
        })
    }

    impl Bar {
        pub fn take(&self) -> Vec<usize> {
            BAR_PICKS.take()
        }

        /// Sets item `i`'s enabled and checked state.
        pub fn set_state(&self, i: usize, enabled: bool, checked: bool) {
            if let Some(mi) = self.items.get(i) {
                if mi.isEnabled() != enabled {
                    mi.setEnabled(enabled);
                }
                let state = if checked {
                    NSControlStateValueOn
                } else {
                    NSControlStateValueOff
                };
                if mi.state() != state {
                    mi.setState(state);
                }
            }
        }
    }

    /// Pops `items` up at the mouse and returns the chosen action's index.
    pub fn popup<A>(items: &Menu<A>) -> Option<usize> {
        let mtm = MainThreadMarker::new()?;
        let target = Target::new(mtm);
        let menu = NSMenu::new(mtm);
        let mut next = 0;
        fill(mtm, &menu, items, &target, &mut next, &mut Vec::new());
        PICKED.set(None);
        // Tracks the menu modally; `pick:` runs before this returns.
        menu.popUpMenuPositioningItem_atLocation_inView(None, NSEvent::mouseLocation(), None);
        PICKED.take().and_then(|t| usize::try_from(t).ok())
    }
}

/// Windows: right-click menus are real Win32 popup menus (system look,
/// keyboard navigation, no clipping to the window). There is no app menu
/// bar, so apps keep their in-window command bar.
#[cfg(windows)]
mod win_popup {
    use super::{Item, Menu};
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, DestroyMenu, GA_ROOT, GetAncestor, GetCursorPos,
        GetWindowThreadProcessId, HMENU, MENU_ITEM_FLAGS, MF_CHECKED, MF_GRAYED, MF_POPUP,
        MF_SEPARATOR, MF_STRING, PostMessageW, SetForegroundWindow, SetMenuDefaultItem,
        TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx, WM_NULL, WindowFromPoint,
    };
    use windows::core::PCWSTR;

    fn wide(s: &str) -> Vec<u16> {
        // A single '&' would underline the next letter: double it.
        s.replace('&', "&&").encode_utf16().chain(Some(0)).collect()
    }

    /// Adds `items` to `menu`; command ids count from `*next` (0 means "none").
    unsafe fn fill<A>(menu: HMENU, items: &[Item<A>], next: &mut usize) {
        for item in items {
            // SAFETY: `menu` is a live popup menu owned by the caller.
            unsafe {
                match item {
                    Item::Separator => {
                        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                    }
                    Item::Action {
                        label,
                        enabled,
                        checked,
                        default,
                        shortcut,
                        ..
                    } => {
                        *next += 1;
                        let mut flags: MENU_ITEM_FLAGS = MF_STRING;
                        if !enabled {
                            flags |= MF_GRAYED;
                        }
                        if *checked {
                            flags |= MF_CHECKED;
                        }
                        let text = match shortcut {
                            Some(k) => format!("{label}\t{}", k.label()),
                            None => label.clone(),
                        };
                        let w = wide(&text);
                        let _ = AppendMenuW(menu, flags, *next, PCWSTR(w.as_ptr()));
                        if *default {
                            let _ = SetMenuDefaultItem(menu, *next as u32, 0);
                        }
                    }
                    Item::Submenu { label, menu: sub } => {
                        if let Ok(h) = CreatePopupMenu() {
                            fill(h, sub.trimmed(), next);
                            let w = wide(label);
                            let _ = AppendMenuW(menu, MF_POPUP, h.0 as usize, PCWSTR(w.as_ptr()));
                        }
                    }
                }
            }
        }
    }

    /// Pops `items` up at the mouse; returns the chosen action's index.
    pub fn popup<A>(items: &Menu<A>) -> Option<usize> {
        // SAFETY: plain Win32 calls; the menu is destroyed before returning.
        unsafe {
            let mut pt = POINT::default();
            GetCursorPos(&mut pt).ok()?;
            // The menu needs an owner window on this thread: the one clicked.
            let hwnd: HWND = GetAncestor(WindowFromPoint(pt), GA_ROOT);
            if hwnd.is_invalid() || GetWindowThreadProcessId(hwnd, None) != GetCurrentThreadId() {
                return None;
            }
            let menu = CreatePopupMenu().ok()?;
            let mut next = 0;
            fill(menu, items.trimmed(), &mut next);
            // Without this the menu doesn't close when you click elsewhere.
            let _ = SetForegroundWindow(hwnd);
            let cmd = TrackPopupMenuEx(
                menu,
                (TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY).0,
                pt.x,
                pt.y,
                hwnd,
                None,
            );
            let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            usize::try_from(cmd.0).ok()?.checked_sub(1)
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub(crate) mod native {
    #[cfg(windows)]
    pub const AVAILABLE: bool = true;
    #[cfg(windows)]
    pub use super::win_popup::popup;

    #[cfg(not(windows))]
    pub const AVAILABLE: bool = false;
    #[cfg(not(windows))]
    pub fn popup<A>(_: &super::Menu<A>) -> Option<usize> {
        None
    }
    pub struct Bar;
    pub fn install_bar<A>(_: &[(String, super::Menu<A>)], _: Box<dyn Fn()>) -> Option<Bar> {
        None
    }
    impl Bar {
        pub fn take(&self) -> Vec<usize> {
            Vec::new()
        }
        pub fn set_state(&self, _: usize, _: bool, _: bool) {}
    }
}

/// The application menu bar on macOS. Elsewhere [`MenuBar::install`]
/// returns `None` and the app keeps its in-window command bar.
pub struct MenuBar<A> {
    bar: native::Bar,
    actions: Vec<A>,
}

impl<A: Clone> MenuBar<A> {
    /// Adds `menus` (title, items) to the menu bar. Choosing an item wakes
    /// `ctx`; collect the actions with [`MenuBar::take`] each frame.
    pub fn install(ctx: &egui::Context, menus: Vec<(String, Menu<A>)>) -> Option<Self> {
        let ctx = ctx.clone();
        let bar = native::install_bar(&menus, Box::new(move || ctx.request_repaint()))?;
        let actions = menus
            .iter()
            .flat_map(|(_, m)| m.actions().into_iter().cloned())
            .collect();
        Some(Self { bar, actions })
    }

    /// Actions chosen since the last call.
    pub fn take(&self) -> Vec<A> {
        self.bar
            .take()
            .into_iter()
            .filter_map(|i| self.actions.get(i).cloned())
            .collect()
    }

    /// Updates every item's enabled and checked state; `state(action)`
    /// returns `(enabled, checked)`. Disabled items let their shortcut
    /// through to the window (e.g. ⌘C to a focused text field).
    pub fn update(&self, mut state: impl FnMut(&A) -> (bool, bool)) {
        for (i, a) in self.actions.iter().enumerate() {
            let (enabled, checked) = state(a);
            self.bar.set_state(i, enabled, checked);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_are_numbered_depth_first_and_separators_tidied() {
        let m = Menu::new()
            .separator()
            .item("a", 1)
            .separator()
            .separator()
            .submenu("sub", Menu::new().item("b", 2).item("c", 3).separator())
            .item_if(false, "hidden", 9)
            .item("d", 4)
            .separator();
        assert_eq!(m.actions(), vec![&1, &2, &3, &4]);
        assert!(!matches!(m.items[0], Item::Separator));
        assert_eq!(m.trimmed().len(), 4);
    }
}
