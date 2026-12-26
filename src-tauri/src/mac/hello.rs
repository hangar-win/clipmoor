use std::sync::mpsc;

use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_foundation::{NSError, NSString};
use objc2_local_authentication::{LAContext, LAError, LAPolicy};
use rand::RngCore;

use crate::mac::{keywrap, tray};

pub const KEY_MISSING: &str = "lockKeyMissing";
pub const CANCELED: &str = "lockCanceled";
pub const ACCOUNT: &str = "lock";
const SECRET_LEN: usize = 32;

fn reason() -> &'static str {
    if tray::system_locale().to_ascii_lowercase().starts_with("tr") { "pano geçmişinin kilidini açmak" } else { "unlock your clipboard history" }
}

fn verdict(code: Option<isize>) -> Result<(), String> {
    match code {
        None => Ok(()),
        Some(c) if [LAError::UserCancel, LAError::SystemCancel, LAError::AppCancel].iter().any(|e| e.0 == c) => Err(CANCELED.into()),
        Some(c) => Err(format!("touch id error {c}")),
    }
}

fn authenticate() -> Result<(), String> {
    let (tx, rx) = mpsc::channel();
    let reply = RcBlock::new(move |ok: Bool, err: *mut NSError| {
        let code = (!ok.as_bool()).then(|| unsafe { err.as_ref() }.map_or(0, |e| e.code()));
        let _ = tx.send(code);
    });
    let context = unsafe { LAContext::new() };
    unsafe { context.evaluatePolicy_localizedReason_reply(LAPolicy::DeviceOwnerAuthentication, &NSString::from_str(reason()), &reply) };
    verdict(rx.recv().unwrap_or(Some(LAError::SystemCancel.0)))
}

pub fn available() -> bool {
    unsafe { LAContext::new().canEvaluatePolicy_error(LAPolicy::DeviceOwnerAuthentication) }.is_ok()
}

pub fn sign(_owner: isize, create: bool) -> Result<Vec<u8>, String> {
    let stored = keywrap::get(ACCOUNT).map_err(|e| format!("keychain: {e}"))?;
    if stored.is_none() && !create {
        return Err(KEY_MISSING.into());
    }
    authenticate()?;
    if let Some(secret) = stored {
        return Ok(secret.to_vec());
    }
    let mut secret = vec![0u8; SECRET_LEN];
    rand::thread_rng().fill_bytes(&mut secret);
    keywrap::set(ACCOUNT, &secret).map_err(|e| format!("keychain: {e}"))?;
    Ok(secret)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancels_map_to_the_cancel_code_and_others_surface() {
        assert_eq!(verdict(None), Ok(()));
        for c in [-2, -4, -9] {
            assert_eq!(verdict(Some(c)), Err(CANCELED.to_string()));
        }
        assert_eq!(verdict(Some(-7)), Err("touch id error -7".to_string()));
    }
}
