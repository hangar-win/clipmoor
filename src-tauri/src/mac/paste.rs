use objc2_core_graphics::{CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation};

pub const OUR_MARK: i64 = 0x4B41_5254;
const KEY_V: u16 = 0x09;

pub fn send_paste() -> Result<(), String> {
    let source = CGEventSource::new(CGEventSourceStateID::CombinedSessionState);
    for down in [true, false] {
        let ev = CGEvent::new_keyboard_event(source.as_deref(), KEY_V, down).ok_or("keyboard event failed")?;
        CGEvent::set_flags(Some(&ev), CGEventFlags::MaskCommand);
        CGEvent::set_integer_value_field(Some(&ev), CGEventField::EventSourceUserData, OUR_MARK);
        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&ev));
    }
    Ok(())
}
