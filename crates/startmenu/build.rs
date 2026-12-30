//! Embeds the app icon in the Windows .exe (Explorer, the taskbar, Alt+Tab).
//! Only when building on Windows: cross-checks from macOS skip it, so they
//! don't need a Windows resource compiler.

fn main() {
    println!("cargo:rerun-if-changed=../../assets/icons/startmenu.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/icons/startmenu.ico");
        res.compile().expect("embedding the Windows icon");
    }
}
