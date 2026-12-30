//! Clicking the app's Dock icon while it's running (macOS).
//!
//! macOS sends a running app the "reopen" Apple Event (`kAEReopenApplication`)
//! when its Dock icon is clicked or it is opened again from Finder,
//! Launchpad or Spotlight. [`on_reopen`] calls a function each time.

/// Calls `f` whenever the Dock icon is clicked (or the app is opened again)
/// while it's running. Call once, after the app has finished launching
/// (e.g. from eframe's creation callback). No-op except on macOS.
pub fn on_reopen(f: Box<dyn Fn()>) {
    imp::on_reopen(f);
}

#[cfg(target_os = "macos")]
mod imp {
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject};
    use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
    use std::cell::RefCell;

    /// 'aevt' and 'rapp': kCoreEventClass / kAEReopenApplication.
    const CORE_EVENT_CLASS: u32 = u32::from_be_bytes(*b"aevt");
    const REOPEN_APPLICATION: u32 = u32::from_be_bytes(*b"rapp");

    type Handler = Box<dyn Fn()>;

    thread_local! {
        static HANDLER: RefCell<Option<Handler>> = const { RefCell::new(None) };
        static TARGET: RefCell<Option<Retained<ReopenTarget>>> = const { RefCell::new(None) };
    }

    define_class!(
        // SAFETY: NSObject has no subclassing requirements; no ivars or Drop.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "RustwinReopenTarget"]
        struct ReopenTarget;

        impl ReopenTarget {
            #[unsafe(method(handleReopen:withReplyEvent:))]
            fn handle_reopen(&self, _event: &AnyObject, _reply: &AnyObject) {
                HANDLER.with_borrow(|h| {
                    if let Some(h) = h {
                        h();
                    }
                });
            }
        }
    );

    pub fn on_reopen(f: Box<dyn Fn()>) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        HANDLER.set(Some(f));
        // SAFETY: plain NSObject init.
        let target: Retained<ReopenTarget> = unsafe { msg_send![ReopenTarget::alloc(mtm), init] };
        let manager: Retained<AnyObject> =
            // SAFETY: class method returning the shared manager.
            unsafe { msg_send![objc2::class!(NSAppleEventManager), sharedAppleEventManager] };
        // SAFETY: the selector exists on `target` with the documented
        // (event, reply) signature, and `target` is kept alive in TARGET.
        // FourCharCode arguments are plain 32-bit integers.
        unsafe {
            let _: () = msg_send![
                &*manager,
                setEventHandler: &*target,
                andSelector: sel!(handleReopen:withReplyEvent:),
                forEventClass: CORE_EVENT_CLASS,
                andEventID: REOPEN_APPLICATION
            ];
        }
        TARGET.set(Some(target));
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    pub fn on_reopen(_: Box<dyn Fn()>) {}
}
