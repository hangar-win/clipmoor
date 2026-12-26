use argon2::{Algorithm, Argon2, Block, Params, Version};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::crypto::{self, CryptoError, LockRoot, MasterKey, item_key, lock_root};

pub const PASSWORD_MIN: usize = 8;

// RFC 9106, second recommended option (64 MiB, 3 passes); stored per password, so they can be raised later
#[cfg(not(test))]
const M_COST: u32 = 64 * 1024;
#[cfg(test)]
const M_COST: u32 = 64;
const T_COST: u32 = 3;
const P_COST: u32 = 1;

const FREE_TRIES: u32 = 2;
const WAIT_FIRST: i64 = 5;
const WAIT_MAX: i64 = 900;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum LockMethod {
    Hello,
    Password,
    Both,
}

/// The lock root sealed under the key one unlock method produces.
#[derive(Serialize, Deserialize, Clone)]
struct Wrapped {
    salt: [u8; 32],
    root: Vec<u8>,
}

impl Wrapped {
    fn new(key: &LockRoot, root: &LockRoot) -> Self {
        let salt = crypto::new_salt();
        Self { salt, root: crypto::seal(&item_key(key.as_bytes(), &salt), root.as_bytes()) }
    }

    fn open(&self, key: &LockRoot) -> Result<LockRoot, CryptoError> {
        let plain = Zeroizing::new(crypto::open(&item_key(key.as_bytes(), &self.salt), &self.root)?);
        Ok(LockRoot::from_bytes(plain.as_slice().try_into().map_err(|_| CryptoError::Malformed)?))
    }
}

pub type Stretched = Zeroizing<[u8; 64]>;

#[derive(Serialize, Deserialize, Clone)]
pub struct Kdf {
    salt: [u8; 32],
    m_cost: u32,
    t_cost: u32,
    p_cost: u32,
}

impl Kdf {
    fn new() -> Self {
        Self { salt: crypto::new_salt(), m_cost: M_COST, t_cost: T_COST, p_cost: P_COST }
    }

    /// Slow on purpose; call it without holding the core lock.
    pub fn stretch(&self, password: &str) -> Result<Stretched, CryptoError> {
        let params = Params::new(self.m_cost, self.t_cost, self.p_cost, Some(64)).map_err(|_| CryptoError::Malformed)?;
        let mut memory = Zeroizing::new(vec![Block::default(); params.block_count()]);
        let mut out = Zeroizing::new([0u8; 64]);
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params).hash_password_into_with_memory(password.as_bytes(), &self.salt, out.as_mut(), memory.as_mut_slice()).map_err(|_| CryptoError::Malformed)?;
        Ok(out)
    }
}

#[derive(Serialize, Deserialize, Clone)]
struct PasswordSlot {
    kdf: Kdf,
    wrapped: Wrapped,
}

#[derive(Serialize, Deserialize, Clone, Default)]
enum HelloSlot {
    Off,
    /// The lock root is the Hello key itself: how every lock worked before the password existed.
    #[default]
    Derived,
    Wrapped(Wrapped),
}

/// How the lock root is reached. Items are sealed under the root, so changing a method never touches them.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct LockBox {
    hello: HelloSlot,
    password: Option<PasswordSlot>,
    failures: u32,
    failed_at: i64,
}

impl LockBox {
    pub fn method(&self) -> LockMethod {
        match (&self.hello, &self.password) {
            (_, None) => LockMethod::Hello,
            (HelloSlot::Off, Some(_)) => LockMethod::Password,
            (_, Some(_)) => LockMethod::Both,
        }
    }

    pub fn hello_off(&self) -> bool {
        matches!(self.hello, HelloSlot::Off)
    }

    pub fn hello_derived(&self) -> bool {
        matches!(self.hello, HelloSlot::Derived)
    }

    pub fn kdf(&self) -> Option<Kdf> {
        self.password.as_ref().map(|p| p.kdf.clone())
    }

    pub fn hello_root(&self, master: &MasterKey, signature: &[u8]) -> Result<LockRoot, CryptoError> {
        self.open_hello(lock_root(master, signature))
    }

    fn open_hello(&self, key: LockRoot) -> Result<LockRoot, CryptoError> {
        match &self.hello {
            HelloSlot::Off => Err(CryptoError::Decrypt),
            HelloSlot::Derived => Ok(key),
            HelloSlot::Wrapped(w) => w.open(&key),
        }
    }

    pub fn password_root(&self, master: &MasterKey, stretched: &Stretched) -> Result<LockRoot, CryptoError> {
        self.password.as_ref().ok_or(CryptoError::Decrypt)?.wrapped.open(&lock_root(master, stretched.as_slice()))
    }

    /// The method that has to be proven before the other one is dropped, so the one left behind is known to work.
    pub fn proof(&self, method: LockMethod, new_password: bool) -> Option<LockMethod> {
        (self.method() == LockMethod::Both && method != LockMethod::Both && !new_password).then_some(method)
    }

    /// `hello` and `password` are given only when that method is new; a method that is kept keeps its wrapped root.
    pub fn switched(&self, master: &MasterKey, method: LockMethod, root: &LockRoot, hello: Option<&LockRoot>, password: Option<&str>) -> Result<LockBox, CryptoError> {
        let hello = match (method, hello, &self.hello) {
            (LockMethod::Password, ..) => HelloSlot::Off,
            (_, Some(key), _) => HelloSlot::Wrapped(Wrapped::new(key, root)),
            (_, None, HelloSlot::Wrapped(w)) => HelloSlot::Wrapped(w.clone()),
            _ => return Err(CryptoError::Decrypt),
        };
        let password = match (method, password) {
            (LockMethod::Hello, _) => None,
            (_, Some(p)) => {
                let kdf = Kdf::new();
                let wrapped = Wrapped::new(&lock_root(master, kdf.stretch(p)?.as_slice()), root);
                Some(PasswordSlot { kdf, wrapped })
            }
            (_, None) => Some(self.password.clone().ok_or(CryptoError::Decrypt)?),
        };
        Ok(LockBox { hello, password, failures: 0, failed_at: 0 })
    }

    /// True when every method that was just written really leads back to `root`.
    pub fn opens(&self, master: &MasterKey, root: &LockRoot, hello: Option<&LockRoot>, password: Option<&str>) -> bool {
        let same = |r: Result<LockRoot, CryptoError>| r.is_ok_and(|r| r.as_bytes() == root.as_bytes());
        hello.is_none_or(|key| same(self.open_hello(key.clone())))
            && password.is_none_or(|p| same(self.kdf().ok_or(CryptoError::Decrypt).and_then(|k| k.stretch(p)).and_then(|s| self.password_root(master, &s))))
    }

    pub fn wait(&self, now: i64) -> i64 {
        let Some(over) = self.failures.checked_sub(FREE_TRIES + 1) else { return 0 };
        let wait = (WAIT_FIRST << over.min(16)).min(WAIT_MAX);
        // a clock set back must not stretch the wait
        (self.failed_at + wait - now).clamp(0, wait)
    }

    pub fn failed(&self, now: i64) -> LockBox {
        LockBox { failures: self.failures.saturating_add(1), failed_at: now, ..self.clone() }
    }

    pub fn succeeded(&self) -> LockBox {
        LockBox { failures: 0, failed_at: 0, ..self.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn master() -> MasterKey {
        MasterKey::from_bytes(&[7u8; 64])
    }

    fn open(b: &LockBox, password: &str) -> Result<LockRoot, CryptoError> {
        b.password_root(&master(), &b.kdf().unwrap().stretch(password)?)
    }

    #[test]
    fn password_wraps_and_opens_the_root_and_a_wrong_one_does_not() {
        let root = LockRoot::generate();
        let b = LockBox::default().switched(&master(), LockMethod::Password, &root, None, Some("doğru parola")).unwrap();
        assert_eq!(b.method(), LockMethod::Password);
        assert_eq!(open(&b, "doğru parola").unwrap().as_bytes(), root.as_bytes());
        assert!(open(&b, "yanlış parola").is_err());
        assert!(b.opens(&master(), &root, None, Some("doğru parola")) && !b.opens(&master(), &root, None, Some("yanlış parola")));
        let stolen = b.password_root(&MasterKey::from_bytes(&[8u8; 64]), &b.kdf().unwrap().stretch("doğru parola").unwrap());
        assert!(stolen.is_err(), "the password alone must not be enough without the master key");
        assert!(b.hello_root(&master(), b"imza").is_err());
    }

    #[test]
    fn stored_box_never_contains_the_password_or_the_root() {
        let root = LockRoot::generate();
        let b = LockBox::default().switched(&master(), LockMethod::Password, &root, None, Some("doğru parola")).unwrap();
        let json = serde_json::to_string(&b).unwrap();
        assert!(!json.contains("parola"));
        assert!(!json.contains(&serde_json::to_string(&root.as_bytes()[..32]).unwrap().replace(['[', ']'], "")));
        let back: LockBox = serde_json::from_str(&json).unwrap();
        assert_eq!(open(&back, "doğru parola").unwrap().as_bytes(), root.as_bytes());
    }

    #[test]
    fn both_methods_reach_the_same_root_and_a_kept_one_survives_a_change() {
        let key = lock_root(&master(), b"imza");
        let root = LockRoot::generate();
        let both = LockBox::default().switched(&master(), LockMethod::Both, &root, Some(&key), Some("ilk parola")).unwrap();
        assert_eq!(both.hello_root(&master(), b"imza").unwrap().as_bytes(), root.as_bytes());
        assert!(both.hello_root(&master(), b"baska").is_err());
        let changed = both.switched(&master(), LockMethod::Both, &root, None, Some("yeni parola")).unwrap();
        assert!(open(&changed, "ilk parola").is_err());
        assert_eq!(open(&changed, "yeni parola").unwrap().as_bytes(), root.as_bytes());
        assert_eq!(changed.hello_root(&master(), b"imza").unwrap().as_bytes(), root.as_bytes());
        let hello = changed.switched(&master(), LockMethod::Hello, &root, None, None).unwrap();
        assert_eq!((hello.method(), hello.kdf().is_none()), (LockMethod::Hello, true));
    }

    #[test]
    fn a_method_without_a_key_is_refused_and_dropping_one_needs_the_other_proven() {
        let root = LockRoot::generate();
        assert!(LockBox::default().switched(&master(), LockMethod::Password, &root, None, None).is_err());
        let password = LockBox::default().switched(&master(), LockMethod::Password, &root, None, Some("ilk parola")).unwrap();
        assert!(password.switched(&master(), LockMethod::Hello, &root, None, None).is_err());
        let both = password.switched(&master(), LockMethod::Both, &root, Some(&lock_root(&master(), b"imza")), None).unwrap();
        assert_eq!(both.proof(LockMethod::Hello, false), Some(LockMethod::Hello));
        assert_eq!(both.proof(LockMethod::Password, false), Some(LockMethod::Password));
        assert_eq!(both.proof(LockMethod::Both, true), None);
        assert_eq!(password.proof(LockMethod::Both, false), None);
    }

    #[test]
    fn wait_grows_with_failures_is_capped_and_ignores_a_clock_set_back() {
        let mut b = LockBox::default();
        let mut waits = Vec::new();
        for _ in 0..12 {
            b = b.failed(1000);
            waits.push(b.wait(1000));
        }
        assert_eq!(waits, [0, 0, 5, 10, 20, 40, 80, 160, 320, 640, 900, 900]);
        assert_eq!((b.wait(1899), b.wait(1900), b.wait(0)), (1, 0, 900));
        assert_eq!(b.succeeded().wait(1000), 0);
    }
}
