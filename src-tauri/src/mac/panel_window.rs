use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use dispatch2::{DispatchQueue, run_on_main};
use objc2::rc::autoreleasepool;
use objc2::{ClassType, MainThreadMarker, MainThreadOnly, define_class};
use objc2_app_kit::{NSApplicationActivationOptions, NSPanel, NSResponder, NSRunningApplication, NSStatusWindowLevel, NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask, NSWorkspace};
use objc2_foundation::{NSObject, NSPoint};
use tauri::WebviewWindow;

use crate::PanelCtl;
use crate::mac::caret::{self, flip, primary_height, unflip};
use crate::placement::{self, Align, Rect};

static FOCUSABLE: AtomicBool = AtomicBool::new(false);
static SHOWN: Mutex<Vec<isize>> = Mutex::new(Vec::new());
static GRAB: Mutex<(i32, i32)> = Mutex::new((0, 0));
const PREVIEW_MARGIN: i32 = 40;
const ACTIVATE_WAIT: Duration = Duration::from_millis(500);

define_class!(
    #[unsafe(super(NSPanel, NSWindow, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "ClipmoorPanel"]
    struct Panel;

    impl Panel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            FOCUSABLE.load(Ordering::Relaxed)
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main(&self) -> bool {
            false
        }
    }
);

impl PanelCtl {
    pub fn panel(&self) -> isize {
        self.panel
    }

    pub fn preview(&self) -> isize {
        self.preview
    }

    pub fn target(&self) -> isize {
        self.target.load(Ordering::Relaxed)
    }

    pub fn set_target(&self, pid: isize) {
        self.target.store(pid, Ordering::Relaxed);
    }
}

fn ns(window: isize) -> &'static NSWindow {
    unsafe { &*(window as *const NSWindow) }
}

fn now<R: Send>(window: isize, f: impl FnOnce(&NSWindow, MainThreadMarker) -> R + Send) -> R {
    run_on_main(move |mtm| f(ns(window), mtm))
}

fn later(window: isize, f: impl FnOnce(&NSWindow, MainThreadMarker) + Send + 'static) {
    match MainThreadMarker::new() {
        Some(mtm) => f(ns(window), mtm),
        None => DispatchQueue::main().exec_async(move || f(ns(window), unsafe { MainThreadMarker::new_unchecked() })),
    }
}

fn float(w: &NSWindow) {
    w.setLevel(NSStatusWindowLevel);
    w.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::FullScreenAuxiliary | NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::IgnoresCycle);
    w.setHidesOnDeactivate(false);
}

pub fn init_panel(window: &WebviewWindow) -> Result<isize, Box<dyn std::error::Error>> {
    let ptr = window.ns_window()? as isize;
    now(ptr, |w, _| {
        unsafe { objc2::ffi::object_setClass(w as *const NSWindow as *mut _, Panel::class()) };
        w.setStyleMask(w.styleMask() | NSWindowStyleMask::NonactivatingPanel);
        float(w);
    });
    Ok(ptr)
}

pub fn init_preview(window: &WebviewWindow) -> Result<isize, Box<dyn std::error::Error>> {
    let ptr = window.ns_window()? as isize;
    now(ptr, |w, _| float(w));
    Ok(ptr)
}

pub fn prompt_owner(_ctl: &PanelCtl) -> isize {
    0
}

fn mark(window: isize, on: bool) {
    let mut shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
    shown.retain(|&w| w != window);
    if on {
        shown.push(window);
    }
}

pub fn is_visible(window: isize) -> bool {
    SHOWN.lock().unwrap_or_else(|e| e.into_inner()).contains(&window)
}

pub fn rect(window: isize) -> Rect {
    now(window, |w, mtm| flip(w.frame(), primary_height(mtm)))
}

fn set_frame(w: &NSWindow, mtm: MainThreadMarker, r: Rect) {
    w.setFrame_display(unflip(r, primary_height(mtm)), true);
}

pub fn show_at(window: isize, x: i32, y: i32) {
    mark(window, true);
    later(window, move |w, mtm| {
        w.setFrameTopLeftPoint(NSPoint::new(f64::from(x), primary_height(mtm) - f64::from(y)));
        w.orderFrontRegardless();
    });
}

pub fn hide(window: isize) {
    mark(window, false);
    later(window, |w, _| w.orderOut(None));
}

pub fn take_focus(window: isize) -> bool {
    FOCUSABLE.store(true, Ordering::Relaxed);
    let ok = now(window, |w, _| {
        w.makeKeyWindow();
        w.isKeyWindow()
    });
    if !ok {
        FOCUSABLE.store(false, Ordering::Relaxed);
    }
    ok
}

pub fn give_back_focus(window: isize, target: isize) {
    FOCUSABLE.store(false, Ordering::Relaxed);
    later(window, move |w, _| {
        if w.isKeyWindow() {
            w.orderOut(None);
            w.orderFrontRegardless();
            activate(target);
        }
    });
}

pub fn show_centered(preview: isize, panel: isize, (w, h): (f64, f64), min: f64) {
    let p = rect(panel);
    let r = placement::centered((w.round() as i32, h.round() as i32), min.round() as i32, PREVIEW_MARGIN, p, caret::work_area(p));
    mark(preview, true);
    now(preview, move |w, mtm| {
        set_frame(w, mtm, r);
        w.orderFrontRegardless();
    });
}

pub fn resize(window: isize, (w, h): (f64, f64), align: Align) {
    let size = (w.round() as i32, h.round() as i32);
    let r = rect(window);
    let (x, y) = if is_visible(window) { placement::resized(r, size, align) } else { (r.left, r.top) };
    now(window, move |w, mtm| set_frame(w, mtm, Rect { left: x, top: y, right: x + size.0, bottom: y + size.1 }));
    if is_visible(window) {
        release(window);
    }
}

pub fn grab(window: isize) {
    if let Some(c) = caret::cursor() {
        let r = rect(window);
        *GRAB.lock().unwrap_or_else(|e| e.into_inner()) = (c.left - r.left, c.top - r.top);
    }
}

pub fn drag(window: isize) {
    if let Some(c) = caret::cursor() {
        let (dx, dy) = *GRAB.lock().unwrap_or_else(|e| e.into_inner());
        move_to(window, c.left - dx, c.top - dy);
    }
}

pub fn release(window: isize) {
    let r = rect(window);
    let (x, y) = placement::clamp((r.left, r.top), (r.right - r.left, r.bottom - r.top), caret::work_area(r));
    if (x, y) != (r.left, r.top) {
        move_to(window, x, y);
    }
}

fn move_to(window: isize, x: i32, y: i32) {
    now(window, move |w, mtm| w.setFrameTopLeftPoint(NSPoint::new(f64::from(x), primary_height(mtm) - f64::from(y))));
}

pub fn foreground() -> isize {
    autoreleasepool(|_| NSWorkspace::sharedWorkspace().frontmostApplication().map_or(0, |a| a.processIdentifier() as isize))
}

fn activate(pid: isize) {
    autoreleasepool(|_| {
        if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid as i32) {
            app.activateWithOptions(NSApplicationActivationOptions::empty());
        }
    });
}

pub fn restore_foreground(target: isize) {
    if target == 0 || foreground() == target {
        return;
    }
    activate(target);
    let started = Instant::now();
    while foreground() != target && started.elapsed() < ACTIVATE_WAIT {
        std::thread::sleep(Duration::from_millis(10));
    }
}
