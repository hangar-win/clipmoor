pub mod caret;
pub mod clipboard;
pub mod hello;
pub mod hook;
pub mod keymap;
pub mod keywrap;
pub mod panel_window;
pub mod paste;
pub mod session;
pub mod tray;

pub fn fatal(message: &str) -> ! {
    eprintln!("startup failed: {message}");
    if let Some(mtm) = objc2::MainThreadMarker::new() {
        let alert = objc2_app_kit::NSAlert::new(mtm);
        alert.setMessageText(&objc2_foundation::NSString::from_str("Clipmoor başlatılamadı / could not start"));
        alert.setInformativeText(&objc2_foundation::NSString::from_str(message));
        objc2_app_kit::NSApplication::sharedApplication(mtm).activate();
        alert.runModal();
    }
    std::process::exit(1)
}

pub fn purge_keys() -> i32 {
    let mut failed = false;
    for account in [keywrap::MASTER, hello::ACCOUNT] {
        if let Err(e) = keywrap::delete(account) {
            eprintln!("keychain {account}: {e}");
            failed = true;
        }
    }
    i32::from(failed)
}
