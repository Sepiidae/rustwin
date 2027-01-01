//! macOS: running apps (NSWorkspace) and their windows (Accessibility API).
//!
//! Listing, minimizing and restoring other apps' windows needs the
//! Accessibility permission (System Settings → Privacy & Security →
//! Accessibility). Without it the dock still shows, launches, switches to and
//! hides apps; it just can't list their windows.

use objc2_app_kit::{
    NSApplicationActivationOptions, NSApplicationActivationPolicy, NSRunningApplication,
    NSWorkspace,
};
use std::ffi::{c_char, c_void};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub struct RunningApp {
    pub pid: i32,
    pub name: String,
    pub bundle: Option<PathBuf>,
    pub hidden: bool,
    pub active: bool,
}

/// Apps with a Dock presence (regular activation policy), except us.
pub fn running_apps() -> Vec<RunningApp> {
    if super::demo() {
        return super::demo::running();
    }
    let me = std::process::id() as i32;
    let ws = NSWorkspace::sharedWorkspace();
    ws.runningApplications()
        .iter()
        .filter(|a| a.activationPolicy() == NSApplicationActivationPolicy::Regular)
        .filter(|a| a.processIdentifier() != me && !a.isTerminated())
        .map(|a| RunningApp {
            pid: a.processIdentifier(),
            name: a.localizedName().map(|n| n.to_string()).unwrap_or_default(),
            bundle: a
                .bundleURL()
                .and_then(|u| u.path())
                .map(|p| PathBuf::from(p.to_string())),
            hidden: a.isHidden(),
            active: a.isActive(),
        })
        .collect()
}

/// The frontmost app's pid, unless it's us.
pub fn frontmost() -> Option<i32> {
    let me = std::process::id() as i32;
    NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .map(|a| a.processIdentifier())
        .filter(|&p| p != me)
}

fn app(pid: i32) -> Option<objc2::rc::Retained<NSRunningApplication>> {
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
}

/// Bring an app forward with all its windows (un-hiding it if needed).
pub fn activate(pid: i32) {
    if let Some(a) = app(pid) {
        if a.isHidden() {
            a.unhide();
        }
        a.activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows);
    }
}

pub fn hide(pid: i32) {
    if let Some(a) = app(pid) {
        a.hide();
    }
}

pub fn quit(pid: i32) {
    if let Some(a) = app(pid) {
        a.terminate();
    }
}

// ----- windows, through the Accessibility API ----------------------------------

/// One window of a running app.
#[derive(Debug, Clone, PartialEq)]
pub struct AxWindow {
    pub pid: i32,
    /// Its position in the app's window list (to find it again).
    pub index: usize,
    pub title: String,
    pub minimized: bool,
}

enum Cmd {
    /// Un-minimize and raise window `index` of `pid` (checked by title).
    Restore(i32, usize, String),
    /// Un-minimize the app's first window if all of them are minimized.
    RestoreApp(i32),
}

/// Watches the windows of the given apps on a background thread (AX calls
/// can block on a busy app), and carries out window commands.
pub struct Windows {
    pids: Arc<Mutex<Vec<i32>>>,
    rx: Receiver<Vec<AxWindow>>,
    cmd: Sender<Cmd>,
    pub latest: Vec<AxWindow>,
}

impl Windows {
    pub fn start(wake: impl Fn() + Send + 'static) -> Self {
        let pids: Arc<Mutex<Vec<i32>>> = Default::default();
        let (tx, rx) = mpsc::channel();
        let (cmd, cmds) = mpsc::channel::<Cmd>();
        let watched = pids.clone();
        std::thread::spawn(move || {
            loop {
                // Act on commands straight away; otherwise refresh every 1.5 s.
                match cmds.recv_timeout(Duration::from_millis(1500)) {
                    Ok(c) => run(c),
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
                if !trusted() {
                    continue;
                }
                let pids = watched.lock().map(|p| p.clone()).unwrap_or_default();
                let list: Vec<AxWindow> = pids.iter().flat_map(|&p| list_windows(p)).collect();
                if tx.send(list).is_err() {
                    break;
                }
                wake();
            }
        });
        Self {
            pids,
            rx,
            cmd,
            latest: if super::demo() {
                super::demo::ax_windows()
            } else {
                Vec::new()
            },
        }
    }

    /// Which apps to watch, and pick up the newest lists.
    pub fn update(&mut self, pids: Vec<i32>) {
        if let Ok(mut p) = self.pids.lock() {
            *p = pids;
        }
        if let Some(l) = self.rx.try_iter().last()
            && !super::demo()
        {
            self.latest = l;
        }
    }

    pub fn of(&self, pid: i32) -> impl Iterator<Item = &AxWindow> {
        self.latest.iter().filter(move |w| w.pid == pid)
    }

    pub fn restore(&self, w: &AxWindow) {
        let _ = self.cmd.send(Cmd::Restore(w.pid, w.index, w.title.clone()));
        activate(w.pid);
    }

    pub fn restore_app(&self, pid: i32) {
        let _ = self.cmd.send(Cmd::RestoreApp(pid));
    }
}

type CFTypeRef = *const c_void;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: CFTypeRef) -> bool;
    fn AXUIElementCreateApplication(pid: i32) -> CFTypeRef;
    fn AXUIElementCopyAttributeValue(e: CFTypeRef, attr: CFTypeRef, value: *mut CFTypeRef) -> i32;
    fn AXUIElementSetAttributeValue(e: CFTypeRef, attr: CFTypeRef, value: CFTypeRef) -> i32;
    fn AXUIElementPerformAction(e: CFTypeRef, action: CFTypeRef) -> i32;
    fn AXUIElementSetMessagingTimeout(e: CFTypeRef, seconds: f32) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(cf: CFTypeRef);
    fn CFGetTypeID(cf: CFTypeRef) -> usize;
    fn CFArrayGetTypeID() -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFBooleanGetTypeID() -> usize;
    fn CFArrayGetCount(a: CFTypeRef) -> isize;
    fn CFArrayGetValueAtIndex(a: CFTypeRef, i: isize) -> CFTypeRef;
    fn CFBooleanGetValue(b: CFTypeRef) -> u8;
    fn CFStringCreateWithBytes(
        alloc: CFTypeRef,
        bytes: *const u8,
        len: isize,
        encoding: u32,
        external: u8,
    ) -> CFTypeRef;
    fn CFStringGetLength(s: CFTypeRef) -> isize;
    fn CFStringGetMaximumSizeForEncoding(len: isize, encoding: u32) -> isize;
    fn CFStringGetCString(s: CFTypeRef, buf: *mut c_char, size: isize, encoding: u32) -> u8;
    fn CFDictionaryCreate(
        alloc: CFTypeRef,
        keys: *const CFTypeRef,
        values: *const CFTypeRef,
        n: isize,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> CFTypeRef;
    static kCFBooleanTrue: CFTypeRef;
    static kCFBooleanFalse: CFTypeRef;
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
}

const UTF8: u32 = 0x0800_0100;

/// A CFString we own (released on drop).
struct CfStr(CFTypeRef);

impl CfStr {
    fn new(s: &str) -> Self {
        // SAFETY: valid UTF-8 bytes with their length.
        Self(unsafe {
            CFStringCreateWithBytes(std::ptr::null(), s.as_ptr(), s.len() as isize, UTF8, 0)
        })
    }
}

impl Drop for CfStr {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: we created it.
            unsafe { CFRelease(self.0) }
        }
    }
}

/// An owned CF object from a Copy/Create call.
struct Owned(CFTypeRef);

impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: returned to us with +1 retain.
            unsafe { CFRelease(self.0) }
        }
    }
}

fn copy_attr(e: CFTypeRef, name: &str) -> Option<Owned> {
    let attr = CfStr::new(name);
    let mut v: CFTypeRef = std::ptr::null();
    // SAFETY: `e` is a live AXUIElement, `v` receives a +1 reference.
    let err = unsafe { AXUIElementCopyAttributeValue(e, attr.0, &mut v) };
    (err == 0 && !v.is_null()).then_some(Owned(v))
}

fn to_string(v: CFTypeRef) -> Option<String> {
    // SAFETY: type-checked before reading.
    unsafe {
        if CFGetTypeID(v) != CFStringGetTypeID() {
            return None;
        }
        let max = CFStringGetMaximumSizeForEncoding(CFStringGetLength(v), UTF8) + 1;
        let mut buf = vec![0u8; max.max(1) as usize];
        if CFStringGetCString(v, buf.as_mut_ptr() as *mut c_char, max, UTF8) == 0 {
            return None;
        }
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        Some(String::from_utf8_lossy(&buf[..end]).into_owned())
    }
}

fn to_bool(v: CFTypeRef) -> Option<bool> {
    // SAFETY: type-checked before reading.
    unsafe { (CFGetTypeID(v) == CFBooleanGetTypeID()).then(|| CFBooleanGetValue(v) != 0) }
}

/// Whether we have the Accessibility permission.
pub fn trusted() -> bool {
    if super::demo() {
        return true;
    }
    // SAFETY: no arguments.
    unsafe { AXIsProcessTrusted() }
}

/// Ask for the Accessibility permission: macOS shows its prompt, which
/// leads to System Settings.
pub fn request_trust() {
    let key = CfStr::new("AXTrustedCheckOptionPrompt");
    // SAFETY: a one-entry CFDictionary of CF objects, released after use.
    unsafe {
        let keys = [key.0];
        let values = [kCFBooleanTrue];
        let dict = Owned(CFDictionaryCreate(
            std::ptr::null(),
            keys.as_ptr(),
            values.as_ptr(),
            1,
            &kCFTypeDictionaryKeyCallBacks,
            &kCFTypeDictionaryValueCallBacks,
        ));
        AXIsProcessTrustedWithOptions(dict.0);
    }
}

/// Calls `f(index, window)` for each window of app `pid`.
fn each_window(pid: i32, mut f: impl FnMut(usize, CFTypeRef)) {
    // SAFETY: AX calls on an element we create and release.
    unsafe {
        let app = Owned(AXUIElementCreateApplication(pid));
        if app.0.is_null() {
            return;
        }
        // Don't let a hung app stall us for the default 6 seconds.
        AXUIElementSetMessagingTimeout(app.0, 0.3);
        let Some(list) = copy_attr(app.0, "AXWindows") else {
            return;
        };
        if CFGetTypeID(list.0) != CFArrayGetTypeID() {
            return;
        }
        for i in 0..CFArrayGetCount(list.0) {
            f(i as usize, CFArrayGetValueAtIndex(list.0, i));
        }
    }
}

fn list_windows(pid: i32) -> Vec<AxWindow> {
    let mut out = Vec::new();
    each_window(pid, |index, w| {
        // Skip palettes, sheets and other non-document windows.
        let subrole = copy_attr(w, "AXSubrole").and_then(|s| to_string(s.0));
        if !matches!(subrole.as_deref(), Some("AXStandardWindow" | "AXDialog")) {
            return;
        }
        let title = copy_attr(w, "AXTitle")
            .and_then(|t| to_string(t.0))
            .unwrap_or_default();
        let minimized = copy_attr(w, "AXMinimized")
            .and_then(|m| to_bool(m.0))
            .unwrap_or(false);
        out.push(AxWindow {
            pid,
            index,
            title,
            minimized,
        });
    });
    out
}

fn set_bool(e: CFTypeRef, name: &str, value: bool) {
    let attr = CfStr::new(name);
    // SAFETY: setting a boolean attribute with the shared CFBoolean constants.
    unsafe {
        let v = if value {
            kCFBooleanTrue
        } else {
            kCFBooleanFalse
        };
        AXUIElementSetAttributeValue(e, attr.0, v);
    }
}

fn raise(e: CFTypeRef) {
    let action = CfStr::new("AXRaise");
    // SAFETY: performing a standard action on a live element.
    unsafe {
        AXUIElementPerformAction(e, action.0);
    }
    set_bool(e, "AXMain", true);
}

fn run(cmd: Cmd) {
    match cmd {
        Cmd::Restore(pid, index, title) => {
            with_window(pid, index, &title, |w| {
                set_bool(w, "AXMinimized", false);
                raise(w);
            });
        }
        Cmd::RestoreApp(pid) => {
            let wins = list_windows(pid);
            if let Some(first) = wins.first().filter(|_| wins.iter().all(|w| w.minimized)) {
                with_window(pid, first.index, &first.title, |w| {
                    set_bool(w, "AXMinimized", false);
                    raise(w);
                });
            }
        }
    }
}

/// Finds window `index` of `pid` again, if it still has the same title.
fn with_window(pid: i32, index: usize, title: &str, f: impl Fn(CFTypeRef)) {
    let mut done = false;
    each_window(pid, |i, w| {
        if done || i != index {
            return;
        }
        let t = copy_attr(w, "AXTitle")
            .and_then(|t| to_string(t.0))
            .unwrap_or_default();
        if t == title {
            f(w);
            done = true;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cf_strings_round_trip() {
        let s = CfStr::new("Fenêtre — 窓");
        assert_eq!(to_string(s.0).as_deref(), Some("Fenêtre — 窓"));
    }

    #[test]
    fn lists_running_apps_without_crashing() {
        // Under `cargo test` there may be no GUI session; this exercises the FFI.
        let _ = running_apps();
        let _ = frontmost();
        let _ = trusted();
    }
}
