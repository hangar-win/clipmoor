mod app;
pub mod capture;
pub mod classify;
pub mod clip;
mod commands;
pub mod crypto;
mod keys;
pub mod search;
pub mod lock;
pub mod lockbox;
mod paste_flow;
pub mod sensitive;
pub mod placement;
mod settings;
pub mod store;
mod tray;
mod update;
#[cfg(windows)]
mod win;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
use win as platform;
#[cfg(target_os = "macos")]
use mac as platform;

use std::sync::Mutex;
use std::sync::atomic::AtomicIsize;
use std::time::Instant;
use tauri::Manager;

pub mod event {
    pub const ITEMS_CHANGED: &str = "items-changed";
    pub const SETTINGS_CHANGED: &str = "settings-changed";
    pub const LOCK_ERROR: &str = "lock-error";
    pub const UNLOCK_ASK: &str = "unlock-ask";
    pub const PANEL_LOCKED: &str = "panel-locked";
    pub const PANEL_KEY: &str = "panel-key";
    pub const PANEL_SHOWN: &str = "panel-shown";
    pub const PANEL_HIDDEN: &str = "panel-hidden";
    pub const PREVIEW_ITEM: &str = "preview-item";
    pub const UPDATE_CHANGED: &str = "update-changed";
}

pub struct PanelCtl {
    pub panel: isize,
    pub target: AtomicIsize,
    pub opened_at: Mutex<Option<Instant>>,
    pub preview: isize,
    pub preview_id: Mutex<Option<i64>>,
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    app::init(app)?;
    update::init(app.handle());
    for label in ["preview", "panel"] {
        let config = app.config().app.windows.iter().find(|w| w.label == label).ok_or("window config missing")?;
        tauri::WebviewWindowBuilder::from_config(app.handle(), config)?.build()?;
    }
    let panel = platform::panel_window::init_panel(&app.get_webview_window("panel").ok_or("panel window missing")?)?;
    let preview_window = app.get_webview_window("preview").ok_or("preview window missing")?;
    preview_window.set_ignore_cursor_events(true)?;
    let preview = platform::panel_window::init_preview(&preview_window)?;
    app.manage(PanelCtl { panel, target: AtomicIsize::new(0), opened_at: Mutex::new(None), preview, preview_id: Mutex::new(None) });
    let (takeover, position, shortcuts, settings_reset) = {
        let core = app.state::<Mutex<app::Core>>();
        let core = app::lock(&core);
        (core.settings.takeover, core.settings.panel_position, core.settings.shortcuts, core.settings_reset)
    };
    let hook = platform::hook::spawn(app.handle().clone(), takeover, shortcuts);
    hook.set_position(position);
    app.manage(hook);
    if settings_reset {
        tray::open_settings(app.handle());
    }
    Ok(())
}

pub fn run() {
    if std::env::args().any(|a| a == "--purge-keys") {
        std::process::exit(platform::purge_keys());
    }
    let ran = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| tray::open_settings(app)))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            if let Err(e) = setup(app) {
                platform::fatal(&e.to_string());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![commands::list_items, commands::activate, commands::copy_text, commands::item_image, commands::hide_panel, commands::panel_painted, commands::drag_panel, commands::set_panel_geometry, commands::capture_panel_keys, commands::item_text, commands::toggle_pin, commands::pin_items, commands::list_groups, commands::create_group, commands::rename_group, commands::delete_group, commands::move_to_group, commands::panel_input, commands::preview_item, commands::place_preview, commands::set_locked, commands::get_settings, commands::save_settings, commands::set_keep_open,commands::delete_item, commands::delete_history, commands::delete_all, commands::recent_sources, commands::app_info, commands::set_autostart, commands::open_settings, commands::open_windows_clipboard_settings, commands::set_recording, commands::answer_password, commands::answer_hello, commands::cancel_unlock, commands::set_lock_method, update::update_state, update::check_update, update::install_update])
        .run(tauri::generate_context!());
    if let Err(e) = ran {
        platform::fatal(&e.to_string());
    }
}
