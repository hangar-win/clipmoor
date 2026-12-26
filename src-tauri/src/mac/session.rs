use std::ptr::NonNull;
use std::sync::Arc;

use block2::RcBlock;
use objc2_app_kit::{NSWorkspace, NSWorkspaceSessionDidBecomeActiveNotification, NSWorkspaceSessionDidResignActiveNotification, NSWorkspaceWillSleepNotification};
use objc2_foundation::{NSDistributedNotificationCenter, NSNotification, NSNotificationCenter, NSNotificationName, NSString};

use crate::mac::hook;

const SCREEN_LOCKED: &str = "com.apple.screenIsLocked";
const SCREEN_UNLOCKED: &str = "com.apple.screenIsUnlocked";

pub fn observe(center: &NSNotificationCenter, name: &NSNotificationName, f: impl Fn(&NSNotification) + 'static) {
    let block = RcBlock::new(move |n: NonNull<NSNotification>| f(unsafe { n.as_ref() }));
    let token = unsafe { center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block) };
    std::mem::forget(token);
}

fn relocks(name: &str) -> bool {
    [SCREEN_LOCKED, "NSWorkspaceWillSleepNotification", "NSWorkspaceSessionDidResignActiveNotification"].contains(&name)
}

fn resets_keys(name: &str) -> bool {
    [SCREEN_LOCKED, SCREEN_UNLOCKED, "NSWorkspaceSessionDidBecomeActiveNotification", "NSWorkspaceSessionDidResignActiveNotification"].contains(&name)
}

pub fn register(on_event: impl Fn() + Send + Sync + 'static) {
    let on_event = Arc::new(on_event);
    let handle = move |n: &NSNotification| {
        let name = n.name().to_string();
        if resets_keys(&name) {
            hook::reset_keys();
        }
        if relocks(&name) {
            on_event();
        }
    };
    let workspace = NSWorkspace::sharedWorkspace().notificationCenter();
    for name in unsafe { [NSWorkspaceWillSleepNotification, NSWorkspaceSessionDidResignActiveNotification, NSWorkspaceSessionDidBecomeActiveNotification] } {
        observe(&workspace, name, handle.clone());
    }
    let distributed = NSDistributedNotificationCenter::defaultCenter();
    for name in [SCREEN_LOCKED, SCREEN_UNLOCKED] {
        observe(&distributed, &NSString::from_str(name), handle.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_lock_sleep_and_user_switch_relock() {
        for name in [SCREEN_LOCKED, "NSWorkspaceWillSleepNotification", "NSWorkspaceSessionDidResignActiveNotification"] {
            assert!(relocks(name), "{name}");
        }
        assert!(!relocks(SCREEN_UNLOCKED));
        assert!(!relocks("NSWorkspaceSessionDidBecomeActiveNotification"));
    }

    #[test]
    fn lock_unlock_and_session_switch_reset_tracked_keys() {
        assert!(resets_keys(SCREEN_LOCKED) && resets_keys(SCREEN_UNLOCKED));
        assert!(resets_keys("NSWorkspaceSessionDidBecomeActiveNotification"));
        assert!(!resets_keys("NSWorkspaceWillSleepNotification"));
    }
}
