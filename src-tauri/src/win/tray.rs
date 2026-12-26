use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, w};

const LANG_TURKISH: u16 = 0x1F;

pub fn system_locale() -> &'static str {
    if unsafe { GetUserDefaultUILanguage() } & 0x3FF == LANG_TURKISH { "tr" } else { "en" }
}

pub fn windows_history_enabled() -> bool {
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    let read = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Clipboard"), w!("EnableClipboardHistory"), RRF_RT_REG_DWORD, None, Some(&mut value as *mut u32 as *mut _), Some(&mut size)) };
    read == ERROR_SUCCESS && value == 1
}

pub fn open_windows_clipboard_settings() {
    unsafe {
        ShellExecuteW(None, w!("open"), w!("ms-settings:clipboard"), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}
