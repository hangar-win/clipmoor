use std::ffi::c_void;
use std::ptr::{NonNull, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicPtr, AtomicU8, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use objc2_app_kit::{NSWorkspace, NSWorkspaceDidActivateApplicationNotification};
use objc2_application_services::{AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFMachPort, CFRunLoop, kCFRunLoopCommonModes};
use objc2_core_graphics::{CGEvent, CGEventField, CGEventSource, CGEventSourceStateID, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventTapProxy, CGEventType};
use tauri::{AppHandle, Emitter, Manager};

use crate::PanelCtl;
use crate::app::Host;
use crate::event;
use crate::keys::{HookAction, HookState, KeyEvent, Outside, PanelKey, Release, Shortcuts, outside};
use crate::mac::{caret, clipboard, keymap, panel_window, paste, session};
use crate::placement::{self, Align, Method, Rect};
use crate::settings::PanelPosition;

const TAP_RETRY: Duration = Duration::from_secs(2);
const TEXT_MAX: usize = 8;

static STATE: OnceLock<Mutex<HookState>> = OnceLock::new();
static JOBS: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();
static TAP: AtomicPtr<CFMachPort> = AtomicPtr::new(null_mut());
static PANEL: AtomicIsize = AtomicIsize::new(0);
static MODS: AtomicU8 = AtomicU8::new(0);
static UNLOCKING: AtomicBool = AtomicBool::new(false);
static POSITION: Mutex<PanelPosition> = Mutex::new(PanelPosition::Caret);
static AT_MOUSE: AtomicBool = AtomicBool::new(false);
static ALIGN: Mutex<Align> = Mutex::new(Align::Start);

enum Job {
    Open(Instant),
    Key(PanelKey),
    Paste,
    Click(i32, i32),
    Foreground(isize),
    OpenSettings,
}

pub struct HookHandle;

impl HookHandle {
    pub fn set_released(&self, reason: Release, on: bool) {
        state().set_released(reason, on);
    }

    pub fn set_takeover(&self, _on: bool) {}

    pub fn set_shortcuts(&self, s: Shortcuts) {
        state().set_shortcuts(s);
    }

    pub fn set_position(&self, p: PanelPosition) {
        *POSITION.lock().unwrap_or_else(|e| e.into_inner()) = p;
    }

    pub fn mods(&self) -> (bool, bool) {
        let m = MODS.load(Ordering::Relaxed);
        (m & 1 != 0, m & 2 != 0)
    }
}

fn state() -> MutexGuard<'static, HookState> {
    STATE.get().expect("hook not spawned").lock().unwrap_or_else(|e| e.into_inner())
}

pub fn reset_keys() {
    if let Some(s) = STATE.get() {
        s.lock().unwrap_or_else(|e| e.into_inner()).reset_keys();
    }
}

pub fn set_align(align: Align) {
    *ALIGN.lock().unwrap_or_else(|e| e.into_inner()) = align;
}

pub fn capture_keys(on: bool) {
    let open = on && panel_window::is_visible(panel());
    if let Some(s) = STATE.get() {
        s.lock().unwrap_or_else(|e| e.into_inner()).set_panel_open(open);
    }
}

pub fn set_recording(on: bool) {
    if let Some(s) = STATE.get() {
        s.lock().unwrap_or_else(|e| e.into_inner()).set_recording(on);
    }
}

fn system_down(vk: u32) -> bool {
    keymap::vk_down(vk, CGEventSource::flags_state(CGEventSourceStateID::CombinedSessionState).0)
}

pub fn spawn(app: AppHandle, _takeover: bool, shortcuts: Shortcuts) -> HookHandle {
    STATE.get_or_init(|| {
        let mut s = HookState::with_probe(false, system_down);
        s.set_shortcuts(shortcuts);
        s.set_alt_types(true);
        Mutex::new(s)
    });
    PANEL.store(app.state::<PanelCtl>().panel, Ordering::Relaxed);
    let (tx, rx) = mpsc::channel();
    let _ = JOBS.set(Mutex::new(tx));
    session::observe(&NSWorkspace::sharedWorkspace().notificationCenter(), unsafe { NSWorkspaceDidActivateApplicationNotification }, |_| post(Job::Foreground(panel_window::foreground())));
    std::thread::spawn(move || {
        for job in rx {
            run(&app, job);
        }
    });
    std::thread::spawn(|| {
        ask_for_access();
        loop {
            if let Some(tap) = create_tap() {
                listen(tap);
                return;
            }
            std::thread::sleep(TAP_RETRY);
        }
    });
    HookHandle
}

fn ask_for_access() {
    let prompt = CFDictionary::from_slices(&[unsafe { kAXTrustedCheckOptionPrompt }], &[CFBoolean::new(true)]);
    if !unsafe { AXIsProcessTrustedWithOptions(Some(prompt.as_opaque())) } {
        eprintln!("accessibility access missing; keyboard capture waits until it is granted");
    }
}

fn mask(types: &[CGEventType]) -> u64 {
    types.iter().fold(0, |m, t| m | 1 << t.0)
}

fn create_tap() -> Option<objc2_core_foundation::CFRetained<CFMachPort>> {
    let types = [CGEventType::KeyDown, CGEventType::KeyUp, CGEventType::FlagsChanged, CGEventType::LeftMouseDown, CGEventType::RightMouseDown, CGEventType::OtherMouseDown];
    unsafe { CGEvent::tap_create(CGEventTapLocation::SessionEventTap, CGEventTapPlacement::HeadInsertEventTap, CGEventTapOptions::Default, mask(&types), Some(tap_proc), null_mut()) }
}

fn listen(tap: objc2_core_foundation::CFRetained<CFMachPort>) {
    let Some(source) = CFMachPort::new_run_loop_source(None, Some(&tap), 0) else { return eprintln!("event tap source failed") };
    let Some(run_loop) = CFRunLoop::current() else { return };
    run_loop.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
    TAP.store(objc2_core_foundation::CFRetained::as_ptr(&tap).as_ptr(), Ordering::SeqCst);
    CGEvent::tap_enable(&tap, true);
    CFRunLoop::run();
}

fn panel() -> isize {
    PANEL.load(Ordering::Relaxed)
}

fn post(job: Job) {
    if let Some(tx) = JOBS.get() {
        let _ = tx.lock().unwrap_or_else(|e| e.into_inner()).send(job);
    }
}

fn text(ev: &CGEvent) -> Option<String> {
    let mut buf = [0u16; TEXT_MAX];
    let mut len = 0;
    unsafe { CGEvent::keyboard_get_unicode_string(Some(ev), TEXT_MAX as _, &mut len, buf.as_mut_ptr()) };
    let s = String::from_utf16_lossy(&buf[..(len as usize).min(TEXT_MAX)]);
    (!s.is_empty() && !s.chars().any(char::is_control)).then_some(s)
}

fn key_event(ty: CGEventType, ev: &CGEvent) -> Option<KeyEvent> {
    let code = CGEvent::integer_value_field(Some(ev), CGEventField::KeyboardEventKeycode) as u16;
    let flags = CGEvent::flags(Some(ev)).0;
    let vk = keymap::vk(code)?;
    let down = if ty == CGEventType::FlagsChanged { keymap::modifier_down(code, flags)? } else { ty == CGEventType::KeyDown };
    if ty != CGEventType::FlagsChanged && keymap::system_chord(vk, flags) {
        return None;
    }
    let ours = CGEvent::integer_value_field(Some(ev), CGEventField::EventSourceUserData) == paste::OUR_MARK;
    Some(KeyEvent { vk, down, ours })
}

unsafe extern "C-unwind" fn tap_proc(_: CGEventTapProxy, ty: CGEventType, event: NonNull<CGEvent>, _: *mut c_void) -> *mut CGEvent {
    let pass = event.as_ptr();
    let ev = unsafe { event.as_ref() };
    if ty == CGEventType::TapDisabledByTimeout || ty == CGEventType::TapDisabledByUserInput {
        if let Some(tap) = unsafe { TAP.load(Ordering::SeqCst).as_ref() } {
            CGEvent::tap_enable(tap, true);
        }
        return pass;
    }
    if matches!(ty, CGEventType::LeftMouseDown | CGEventType::RightMouseDown | CGEventType::OtherMouseDown) {
        if panel_window::is_visible(panel()) {
            let p = CGEvent::location(Some(ev));
            post(Job::Click(p.x.round() as i32, p.y.round() as i32));
        }
        return pass;
    }
    let Some(key) = key_event(ty, ev) else { return pass };
    let action = {
        let mut s = state();
        let action = s.decide(key);
        let (ctrl, shift) = s.mods();
        MODS.store(ctrl as u8 | (shift as u8) << 1, Ordering::Relaxed);
        action
    };
    if ty == CGEventType::FlagsChanged {
        return pass;
    }
    match action {
        HookAction::Pass | HookAction::PassWithStartMask => return pass,
        HookAction::Swallow => {}
        HookAction::Translate => {
            if let Some(s) = text(ev) {
                post(Job::Key(PanelKey::Text { s }));
            }
        }
        HookAction::Open => post(Job::Open(Instant::now())),
        HookAction::PasteText => post(Job::Paste),
        HookAction::Forward(k) => post(Job::Key(k)),
    }
    null_mut()
}

fn run(app: &AppHandle, job: Job) {
    match job {
        Job::Open(at) => {
            let locked = !panel_window::is_visible(panel()) && crate::app::panel_locked();
            if locked && (UNLOCKING.load(Ordering::SeqCst) || !crate::app::asks_password(app)) {
                unlock_then_open(app);
                return;
            }
            toggle(app, at);
            if locked {
                unlock_in_panel(app);
            }
        }
        Job::OpenSettings => {
            if outside() == Outside::Close {
                close(app);
            } else {
                state().set_panel_open(false);
            }
            crate::tray::open_settings(app);
        }
        Job::Key(k) => {
            let _ = app.emit_to("panel", event::PANEL_KEY, k);
        }
        Job::Paste => {
            let app = app.clone();
            std::thread::spawn(move || {
                if let Some(s) = clipboard::text_for_search() {
                    let _ = app.emit_to("panel", event::PANEL_KEY, PanelKey::Text { s });
                }
            });
        }
        Job::Click(x, y) => {
            let act = outside();
            if act != Outside::Ignore && panel_window::is_visible(panel()) && !contains(panel_window::rect(panel()), x, y) {
                if act == Outside::Close { close(app) } else { state().set_panel_open(false) }
            }
        }
        Job::Foreground(pid) => {
            let act = outside();
            let ctl = app.state::<PanelCtl>();
            if act != Outside::Ignore && panel_window::is_visible(panel()) && foreign(pid, ctl.target()) {
                if act == Outside::Close {
                    close(app);
                } else {
                    ctl.set_target(pid);
                    state().set_panel_open(false);
                }
            }
        }
    }
}

/// The password is typed in the panel, which stays blank until it is right.
fn unlock_in_panel(app: &AppHandle) {
    UNLOCKING.store(true, Ordering::SeqCst);
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = crate::app::unlock(&app, Host::Panel) {
            eprintln!("unlock failed: {e}");
            if panel_window::is_visible(panel()) {
                close(&app);
            }
        }
        UNLOCKING.store(false, Ordering::SeqCst);
    });
}

fn unlock_then_open(app: &AppHandle) {
    if UNLOCKING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let unlocked = crate::app::unlock(&app, Host::Panel);
        UNLOCKING.store(false, Ordering::SeqCst);
        match unlocked {
            Ok(()) => post(Job::Open(Instant::now())),
            Err(e) => eprintln!("unlock failed: {e}"),
        }
    });
}

fn contains(r: Rect, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

fn foreign(pid: isize, target: isize) -> bool {
    pid != 0 && pid != std::process::id() as isize && pid != target
}

pub fn open_settings() {
    post(Job::OpenSettings);
}

pub fn open_at_mouse() {
    AT_MOUSE.store(true, Ordering::Relaxed);
    post(Job::Open(Instant::now()));
}

fn toggle(app: &AppHandle, at: Instant) {
    let mode = if AT_MOUSE.swap(false, Ordering::Relaxed) { PanelPosition::Mouse } else { *POSITION.lock().unwrap_or_else(|e| e.into_inner()) };
    let ctl = app.state::<PanelCtl>();
    let panel = ctl.panel();
    if panel_window::is_visible(panel) {
        if state().panel_open() {
            close(app);
        } else {
            ctl.set_target(panel_window::foreground());
            state().set_panel_open(true);
            let _ = app.emit_to("panel", event::PANEL_SHOWN, ());
        }
        return;
    }
    *ctl.opened_at.lock().unwrap() = Some(at);
    let fg = panel_window::foreground();
    ctl.set_target(fg);
    state().set_panel_open(true);
    let (x, y) = position(panel, fg, mode);
    panel_window::show_at(panel, x, y);
    let _ = app.emit_to("panel", event::PANEL_SHOWN, ());
}

fn position(panel: isize, fg: isize, mode: PanelPosition) -> (i32, i32) {
    let started = Instant::now();
    let mouse = caret::cursor();
    let target = caret::window_rect(fg).unwrap_or_else(|| caret::work_area(mouse.unwrap_or(Rect { left: 0, top: 0, right: 1, bottom: 1 })));
    let screen = caret::work_area(target);
    let anchor = match mode {
        PanelPosition::Caret => placement::anchor(caret::lookup().map(|r| (Method::Ax, r)), mouse, target, 96, screen),
        PanelPosition::Mouse => mouse.map_or((Method::Center, screen), |c| (Method::Mouse, c)),
        PanelPosition::Center => (Method::Center, screen),
    };
    let r = panel_window::rect(panel);
    let align = *ALIGN.lock().unwrap_or_else(|e| e.into_inner());
    let at = placement::spot(anchor, (r.right - r.left, r.bottom - r.top), caret::work_area(anchor.1), align);
    if cfg!(debug_assertions) {
        let (m, a) = anchor;
        eprintln!("caret: method={} rect=({},{},{},{}) ms={:.1} -> panel=({},{})", format!("{m:?}").to_lowercase(), a.left, a.top, a.right, a.bottom, started.elapsed().as_secs_f64() * 1000.0, at.0, at.1);
    }
    at
}

pub fn close(app: &AppHandle) {
    crate::app::cancel_ask(Some(Host::Panel));
    let ctl = app.state::<PanelCtl>();
    panel_window::give_back_focus(ctl.panel(), ctl.target());
    panel_window::hide(ctl.panel());
    crate::commands::preview_item(app.clone(), None);
    {
        let mut s = state();
        s.set_panel_open(false);
        s.set_released(Release::Dialog, false);
    }
    let _ = app.emit_to("panel", event::PANEL_HIDDEN, ());
    crate::app::after_use(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_outside_panel_rect_is_detected() {
        let r = Rect { left: 100, top: 100, right: 548, bottom: 740 };
        assert!(!contains(r, 50, 300));
        assert!(!contains(r, 548, 300));
        assert!(contains(r, 100, 100));
        assert!(contains(r, 547, 739));
    }

    #[test]
    fn activating_another_app_counts_but_ours_and_the_target_do_not() {
        let me = std::process::id() as isize;
        assert!(foreign(42, 7));
        assert!(!foreign(7, 7));
        assert!(!foreign(me, 7));
        assert!(!foreign(0, 7));
    }

    #[test]
    fn tap_mask_has_one_bit_per_event_type() {
        assert_eq!(mask(&[CGEventType::KeyDown, CGEventType::FlagsChanged]), (1 << 10) | (1 << 12));
    }
}
