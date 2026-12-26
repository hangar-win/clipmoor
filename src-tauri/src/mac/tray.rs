use objc2_foundation::NSLocale;

pub fn system_locale() -> String {
    NSLocale::preferredLanguages().firstObject().map(|s| s.to_string()).unwrap_or_default()
}

pub fn windows_history_enabled() -> bool {
    false
}

pub fn open_windows_clipboard_settings() {}
