use std::ptr::NonNull;

use objc2::MainThreadMarker;
use objc2_app_kit::NSScreen;
use objc2_application_services::{AXError, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{CFRetained, CFString, CFType, CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGEvent;
use objc2_foundation::NSRect;

use crate::placement::Rect;

const AX_TIMEOUT: f32 = 0.05;

pub fn flip(r: NSRect, primary_height: f64) -> Rect {
    let (x, y, w, h) = (r.origin.x, r.origin.y, r.size.width, r.size.height);
    Rect { left: x.round() as i32, top: (primary_height - y - h).round() as i32, right: (x + w).round() as i32, bottom: (primary_height - y).round() as i32 }
}

pub fn unflip(r: Rect, primary_height: f64) -> NSRect {
    NSRect::new(CGPoint::new(r.left as f64, primary_height - r.bottom as f64), CGSize::new((r.right - r.left) as f64, (r.bottom - r.top) as f64))
}

pub fn primary_height(mtm: MainThreadMarker) -> f64 {
    NSScreen::screens(mtm).firstObject().map_or(0.0, |s| s.frame().size.height)
}

fn gap(r: Rect, x: i32, y: i32) -> i64 {
    let dx = i64::from((r.left - x).max(x - r.right + 1).max(0));
    let dy = i64::from((r.top - y).max(y - r.bottom + 1).max(0));
    dx * dx + dy * dy
}

fn nearest(screens: &[(Rect, Rect)], r: Rect) -> Option<Rect> {
    let (x, y) = (r.left + (r.right - r.left) / 2, r.top + (r.bottom - r.top) / 2);
    screens.iter().min_by_key(|(frame, _)| gap(*frame, x, y)).map(|(_, work)| *work)
}

pub fn work_area(r: Rect) -> Rect {
    let screens = dispatch2::run_on_main(|mtm| {
        let h = primary_height(mtm);
        NSScreen::screens(mtm).iter().map(|s| (flip(s.frame(), h), flip(s.visibleFrame(), h))).collect::<Vec<_>>()
    });
    nearest(&screens, r).unwrap_or(r)
}

pub fn cursor() -> Option<Rect> {
    let p = CGEvent::location(Some(&*CGEvent::new(None)?));
    let (x, y) = (p.x.round() as i32, p.y.round() as i32);
    Some(Rect { left: x, top: y, right: x + 1, bottom: y + 1 })
}

fn attr(el: &AXUIElement, name: &str) -> Option<CFRetained<CFType>> {
    let mut out: *const CFType = std::ptr::null();
    let err = unsafe { el.copy_attribute_value(&CFString::from_str(name), NonNull::from(&mut out)) };
    (err == AXError::Success).then(|| NonNull::new(out as *mut CFType)).flatten().map(|p| unsafe { CFRetained::from_raw(p) })
}

fn param(el: &AXUIElement, name: &str, arg: &CFType) -> Option<CFRetained<CFType>> {
    let mut out: *const CFType = std::ptr::null();
    let err = unsafe { el.copy_parameterized_attribute_value(&CFString::from_str(name), arg, NonNull::from(&mut out)) };
    (err == AXError::Success).then(|| NonNull::new(out as *mut CFType)).flatten().map(|p| unsafe { CFRetained::from_raw(p) })
}

fn value<T: Default>(v: &CFType, ty: AXValueType) -> Option<T> {
    let mut out = T::default();
    unsafe { v.downcast_ref::<AXValue>()?.value(ty, NonNull::from(&mut out).cast()) }.then_some(out)
}

fn element(v: CFRetained<CFType>) -> Option<CFRetained<AXUIElement>> {
    v.downcast::<AXUIElement>().ok()
}

pub fn lookup() -> Option<Rect> {
    let system = unsafe { AXUIElement::new_system_wide() };
    unsafe { system.set_messaging_timeout(AX_TIMEOUT) };
    let focus = element(attr(&system, "AXFocusedUIElement")?)?;
    let range = attr(&focus, "AXSelectedTextRange")?;
    let r: CGRect = value(&*param(&focus, "AXBoundsForRange", &range)?, AXValueType::CGRect)?;
    let (x, y) = (r.origin.x.round() as i32, r.origin.y.round() as i32);
    Some(Rect { left: x, top: y, right: (r.origin.x + r.size.width).round().max(f64::from(x + 1)) as i32, bottom: (r.origin.y + r.size.height).round() as i32 })
}

pub fn window_rect(pid: isize) -> Option<Rect> {
    let app = unsafe { AXUIElement::new_application(pid as i32) };
    let window = element(attr(&app, "AXFocusedWindow")?)?;
    let p: CGPoint = value(&*attr(&window, "AXPosition")?, AXValueType::CGPoint)?;
    let s: CGSize = value(&*attr(&window, "AXSize")?, AXValueType::CGSize)?;
    let (x, y) = (p.x.round() as i32, p.y.round() as i32);
    Some(Rect { left: x, top: y, right: x + s.width.round() as i32, bottom: y + s.height.round() as i32 })
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: f64 = 1117.0;

    #[test]
    fn cocoa_frames_flip_to_top_left_origin_and_back() {
        let menu_bar_gone = NSRect::new(CGPoint::new(0.0, 0.0), CGSize::new(1728.0, 1084.0));
        assert_eq!(flip(menu_bar_gone, H), Rect { left: 0, top: 33, right: 1728, bottom: 1117 });
        let panel = Rect { left: 100, top: 200, right: 548, bottom: 840 };
        let cocoa = unflip(panel, H);
        assert_eq!((cocoa.origin.x, cocoa.origin.y, cocoa.size.width, cocoa.size.height), (100.0, 277.0, 448.0, 640.0));
        assert_eq!(flip(cocoa, H), panel);
    }

    #[test]
    fn screens_above_and_left_of_the_primary_get_negative_coordinates() {
        let above = NSRect::new(CGPoint::new(-200.0, 1117.0), CGSize::new(1920.0, 1080.0));
        assert_eq!(flip(above, H), Rect { left: -200, top: -1080, right: 1720, bottom: 0 });
    }

    #[test]
    fn work_area_comes_from_the_screen_under_the_rect() {
        let main = (Rect { left: 0, top: 0, right: 1728, bottom: 1117 }, Rect { left: 0, top: 33, right: 1728, bottom: 1117 });
        let side = (Rect { left: 1728, top: 0, right: 3648, bottom: 1080 }, Rect { left: 1728, top: 25, right: 3648, bottom: 1080 });
        let at = |x, y| Rect { left: x, top: y, right: x + 1, bottom: y + 1 };
        assert_eq!(nearest(&[main, side], at(100, 100)), Some(main.1));
        assert_eq!(nearest(&[main, side], at(2000, 500)), Some(side.1));
        assert_eq!(nearest(&[main, side], at(5000, 500)), Some(side.1));
        assert_eq!(nearest(&[], at(0, 0)), None);
    }
}
