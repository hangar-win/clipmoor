use std::path::Path;

use security_framework::passwords::{delete_generic_password, get_generic_password, set_generic_password};
use zeroize::Zeroizing;

use crate::crypto::MasterKey;

#[cfg(not(test))]
const SERVICE: &str = "app.clipmoor";
#[cfg(test)]
const SERVICE: &str = "app.clipmoor.test";
pub const MASTER: &str = "master";
const NOT_FOUND: i32 = -25300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WrapMethod {
    Keychain,
}

impl WrapMethod {
    pub fn as_str(self) -> &'static str {
        "keychain"
    }
}

pub fn get(account: &str) -> Result<Option<Zeroizing<Vec<u8>>>, security_framework::base::Error> {
    match get_generic_password(SERVICE, account) {
        Ok(v) => Ok(Some(Zeroizing::new(v))),
        Err(e) if e.code() == NOT_FOUND => Ok(None),
        Err(e) => Err(e),
    }
}

pub fn set(account: &str, secret: &[u8]) -> Result<(), security_framework::base::Error> {
    set_generic_password(SERVICE, account, secret)
}

pub fn delete(account: &str) -> Result<(), security_framework::base::Error> {
    match delete_generic_password(SERVICE, account) {
        Err(e) if e.code() != NOT_FOUND => Err(e),
        _ => Ok(()),
    }
}

pub fn load_or_create(_path: &Path, _on_first_run: impl FnOnce()) -> anyhow::Result<(MasterKey, WrapMethod)> {
    if let Some(bytes) = get(MASTER)? {
        return Ok((MasterKey::from_bytes(bytes.as_slice().try_into()?), WrapMethod::Keychain));
    }
    let master = MasterKey::generate();
    set(MASTER, master.as_bytes())?;
    Ok((master, WrapMethod::Keychain))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the unlocked login keychain of a GUI session"]
    fn load_or_create_is_stable() {
        delete(MASTER).unwrap();
        let (a, method) = load_or_create(Path::new(""), || {}).unwrap();
        let (b, _) = load_or_create(Path::new(""), || {}).unwrap();
        delete(MASTER).unwrap();
        assert_eq!(a.as_bytes(), b.as_bytes());
        assert_eq!(method.as_str(), "keychain");
    }
}
