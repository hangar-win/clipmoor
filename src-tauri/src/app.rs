use std::ops::{Deref, DerefMut};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use zeroize::Zeroizing;

use crate::capture::{self, CaptureContext, CaptureDecision, RawClip};
use crate::classify::classify;
use crate::clip::ClipFormats;
use crate::crypto::{self, CryptoError, Keys, LockRoot, lock_root};
use crate::event;
use crate::keys::{Hold, Release, hold_open};
use crate::lock::UnlockWindow;
use crate::lockbox::{Kdf, LockBox, LockMethod, PASSWORD_MIN, Stretched};
use crate::sensitive::{self, Sensitive};
use crate::settings::{self, Settings};
use crate::store::{self, Item, NewClip, Store, StoreError};
use crate::platform::hook::HookHandle;
use crate::platform::{clipboard, hello, keywrap, panel_window};
use crate::tray;

const RETENTION_EVERY: u32 = 50;
const OWN_ECHO: Duration = Duration::from_secs(2);
const RELOCK_TICK: Duration = Duration::from_secs(5);
const PROMPT_TIMEOUT: Duration = Duration::from_secs(120);
const PASSWORD_TIMEOUT: Duration = Duration::from_secs(300);

pub const HELLO_UNAVAILABLE: &str = "helloUnavailable";
pub const PASSWORD_SHORT: &str = "passwordShort";
pub const PASSWORD_WRONG: &str = "passwordWrong";
pub const PASSWORD_WAIT: &str = "passwordWait";

static APP: OnceLock<AppHandle> = OnceLock::new();
static PANEL_LOCKED: AtomicBool = AtomicBool::new(false);

pub struct Core {
    pub store: Store,
    pub keys: Keys,
    pub items: Vec<Item>,
    pub own_seq: Option<u32>,
    own_write: Option<([u8; 32], Instant)>,
    pub paused: bool,
    pub settings: Settings,
    pub unlock: UnlockWindow<LockRoot>,
    pub lock_box: LockBox,
    pub key_method: &'static str,
    pub key_missing: bool,
    pub settings_reset: bool,
    pub unreadable: usize,
}

impl Core {
    pub fn new(mut store: Store, keys: Keys, settings: Settings, now: i64) -> store::Result<Self> {
        store.lock_all = settings.lock_all_history;
        let unlock = UnlockWindow::new(settings.unlock_duration);
        let lock_box = match store.lock_box() {
            Err(StoreError::Json(e)) => {
                eprintln!("lock box unreadable ({:?}), falling back to Hello", e.classify());
                LockBox::default()
            }
            b => b?,
        };
        let mut core = Core { store, keys, lock_box, items: Vec::new(), own_seq: None, own_write: None, paused: false, settings, unlock, key_method: "dpapi", key_missing: false, settings_reset: false, unreadable: 0 };
        core.retain(now)?;
        core.reload()?;
        Ok(core)
    }

    pub fn reload(&mut self) -> store::Result<()> {
        let loaded = self.store.load(&self.keys, &self.items)?;
        self.items = loaded.items;
        self.unreadable = loaded.unreadable;
        Ok(())
    }

    pub fn refresh(&mut self) -> bool {
        let root = self.unlock.current(Instant::now()).cloned();
        let changed = root.is_some() != self.keys.lock_root.is_some();
        self.keys.lock_root = root;
        if changed && let Err(e) = self.reload() {
            eprintln!("reload failed: {e}");
        }
        changed
    }

    pub fn needs_panel_unlock(&self) -> bool {
        self.settings.lock_all_history && self.keys.lock_root.is_none()
    }

    pub fn unlock_root(&mut self, root: LockRoot, now: Instant) -> store::Result<()> {
        self.keys.lock_root = Some(root.clone());
        let checked = self.store.load(&self.keys, &[]).and_then(|l| if l.locked_bad > 0 && l.locked_ok == 0 { Err(StoreError::Crypto(CryptoError::Decrypt)) } else { Ok(()) }).and_then(|_| self.store.reconcile_all(&self.keys));
        if let Err(e) = checked {
            self.keys.lock_root = None;
            return Err(e);
        }
        self.unlock.set(root, now);
        self.reload()
    }

    fn forget_root(&mut self) {
        self.unlock.on_session_event(true);
        self.refresh();
    }

    /// Something is hidden behind the current method, so replacing the method needs that method first.
    fn guards_items(&self, can_unlock: bool) -> store::Result<bool> {
        Ok(self.store.has_locked()? || (can_unlock && (self.items.iter().any(|i| i.locked) || self.store.has_unsealed()?)))
    }

    /// Whether Hello may create a new key: nothing is sealed yet, so an old wrapped root protects nothing either.
    fn fresh_hello(&mut self) -> store::Result<bool> {
        if self.lock_box.method() != LockMethod::Hello || self.store.has_locked()? {
            return Ok(false);
        }
        if !self.lock_box.hello_derived() {
            self.forget_root();
            self.set_lock_box(LockBox::default(), |_| true)?;
        }
        Ok(true)
    }

    fn set_lock_box(&mut self, b: LockBox, check: impl FnOnce(&LockBox) -> bool) -> store::Result<()> {
        self.store.save_lock_box(&b, check)?;
        self.lock_box = b;
        Ok(())
    }

    /// Counts the try before the password is checked, so killing the app in between does not give it back.
    fn begin_attempt(&mut self, now: i64) -> Result<Kdf, Refused> {
        let kdf = self.lock_box.kdf().ok_or_else(|| Refused::new(hello::CANCELED))?;
        let wait = self.lock_box.wait(now);
        if wait > 0 {
            return Err(Refused { code: PASSWORD_WAIT.into(), wait });
        }
        self.set_lock_box(self.lock_box.failed(now), |_| true).map_err(|e| Refused::new(&e.to_string()))?;
        Ok(kdf)
    }

    fn finish_attempt(&mut self, stretched: &Stretched, now: i64) -> Result<LockRoot, Refused> {
        let root = self.lock_box.password_root(&self.keys.master, stretched).map_err(|_| Refused { code: PASSWORD_WRONG.into(), wait: self.lock_box.wait(now) })?;
        if let Err(e) = self.set_lock_box(self.lock_box.succeeded(), |_| true) {
            eprintln!("password tries not reset: {e}");
        }
        Ok(root)
    }

    /// Only the wrapping of `root` changes, items stay as they are. `hello` is the key of a newly added Hello.
    // ponytail: stretches the password twice under the core lock (well under a second), split it if capture ever stalls
    fn switch_lock(&mut self, method: LockMethod, root: &LockRoot, hello: Option<&LockRoot>, password: Option<&str>) -> store::Result<()> {
        // a derived root is its own Hello key
        let hello = hello.or((self.lock_box.hello_derived() && method != LockMethod::Password).then_some(root));
        let next = self.lock_box.switched(&self.keys.master, method, root, hello, password)?;
        let master = &self.keys.master;
        self.store.save_lock_box(&next, |saved| saved.opens(master, root, hello, password))?;
        self.lock_box = next;
        self.key_missing = false;
        Ok(())
    }

    pub fn apply_settings(&mut self, s: Settings, now: i64) -> store::Result<()> {
        let relock = self.store.lock_all != s.lock_all_history;
        self.store.lock_all = s.lock_all_history;
        self.unlock.set_duration(s.unlock_duration);
        self.settings = s;
        self.settings_reset = false;
        if relock && self.keys.lock_root.is_some() {
            self.store.reconcile_all(&self.keys)?;
        }
        self.retain(now)?;
        self.reload()
    }

    pub fn recent_sources(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for s in self.items.iter().filter_map(|i| i.meta.as_ref()).map(|m| &m.source) {
            if !s.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(s)) {
                out.push(s.clone());
            }
        }
        out
    }

    pub fn retain(&mut self, now: i64) -> store::Result<usize> {
        self.store.apply_retention(self.settings.history_max_items, self.settings.history_max_days, now)
    }

    pub fn expire(&mut self, now: i64) -> store::Result<bool> {
        let expired = self.settings.lock_sensitive && self.store.delete_expired(now)? > 0;
        if expired {
            self.reload()?;
        }
        Ok(expired)
    }

    fn content_tag(&self, f: &ClipFormats) -> Option<[u8; 32]> {
        let data = f.plain.as_deref().map(str::as_bytes).or(f.png.as_deref())?;
        Some(crypto::dedup_tag(&self.keys.dedup, data))
    }

    pub fn note_own_write(&mut self, f: &ClipFormats) {
        self.own_write = self.content_tag(f).map(|t| (t, Instant::now()));
    }

    fn is_own_echo(&self, f: &ClipFormats) -> bool {
        self.own_write.as_ref().is_some_and(|(tag, at)| at.elapsed() < OWN_ECHO && self.content_tag(f).as_ref() == Some(tag))
    }

    pub fn thumb_for(raw: &RawClip) -> Option<Vec<u8>> {
        raw.formats.png.as_deref().filter(|p| p.len() <= capture::IMAGE_MAX).and_then(capture::thumbnail)
    }

    pub fn store_clip(&mut self, raw: RawClip, thumb: Option<Vec<u8>>, sensitive: Option<Sensitive>, now: i64) -> store::Result<bool> {
        let source = raw.source_exe.clone();
        let ctx = CaptureContext { excluded_apps: &self.settings.excluded_apps, paused: self.paused, own_seq: self.own_seq };
        let CaptureDecision::Store(formats) = capture::decide_capture(raw, &ctx) else { return Ok(false) };
        if self.is_own_echo(&formats) {
            return Ok(false);
        }
        let kind = classify(formats.plain.as_deref(), formats.png.is_some());
        let thumb = thumb.filter(|_| formats.png.is_some());
        self.store.upsert_clip(&self.keys, &NewClip { formats, kind, source, thumb, sensitive: sensitive.filter(|_| self.settings.lock_sensitive) }, now)?;
        self.reload()?;
        Ok(true)
    }

    pub fn vacuum_if_due(&self) {
        let now = now();
        if self.store.vacuum_due(now)
            && let Err(e) = self.store.vacuum(now)
        {
            eprintln!("vacuum failed: {e}");
        }
    }
}

pub struct CoreGuard<'a>(MutexGuard<'a, Core>);

impl Deref for CoreGuard<'_> {
    type Target = Core;

    fn deref(&self) -> &Core {
        &self.0
    }
}

impl DerefMut for CoreGuard<'_> {
    fn deref_mut(&mut self) -> &mut Core {
        &mut self.0
    }
}

impl Drop for CoreGuard<'_> {
    fn drop(&mut self) {
        let locked = self.0.needs_panel_unlock();
        if PANEL_LOCKED.swap(locked, Ordering::Relaxed) != locked
            && let Some(app) = APP.get()
        {
            let _ = app.emit_to("panel", event::PANEL_LOCKED, locked);
        }
    }
}

pub fn lock(core: &Mutex<Core>) -> CoreGuard<'_> {
    let mut core = CoreGuard(core.lock().unwrap_or_else(|e| e.into_inner()));
    if core.refresh()
        && let Some(app) = APP.get()
    {
        let _ = app.emit(event::ITEMS_CHANGED, ());
    }
    core
}

pub fn core(app: &AppHandle) -> CoreGuard<'_> {
    lock(app.state::<Mutex<Core>>().inner())
}

pub fn panel_locked() -> bool {
    PANEL_LOCKED.load(Ordering::Relaxed)
}

pub fn with_unlock<T>(app: &AppHandle, f: impl Fn(&mut Core) -> store::Result<T>) -> Result<T, String> {
    let state = app.state::<Mutex<Core>>();
    let first = f(&mut lock(&state));
    match first {
        Err(StoreError::Locked) => {
            unlock(app, Host::Panel)?;
            f(&mut lock(&state)).map_err(|e| e.to_string())
        }
        r => r.map_err(|e| e.to_string()),
    }
}

pub fn apply_settings(app: &AppHandle, change: impl FnOnce(&mut Settings)) -> Result<(), String> {
    let path = settings::file(&app.path().app_local_data_dir().map_err(|e| e.to_string())?);
    let (s, relock) = {
        let state = app.state::<Mutex<Core>>();
        let mut core = lock(&state);
        let mut s = core.settings.clone();
        change(&mut s);
        settings::save(&path, &s).map_err(|e| e.to_string())?;
        let changed = core.settings.lock_all_history != s.lock_all_history;
        core.apply_settings(s.clone(), now()).map_err(|e| e.to_string())?;
        let relock = changed && (s.lock_all_history || core.store.has_locked().unwrap_or(false));
        (s, relock)
    };
    let hook = app.state::<HookHandle>();
    hook.set_takeover(s.takeover);
    hook.set_shortcuts(s.shortcuts);
    hook.set_position(s.panel_position);
    hold_open(Hold::KeepOpen, s.keep_panel_open);
    tray::set_language(app, s.language);
    let _ = app.emit(event::SETTINGS_CHANGED, &s);
    let _ = app.emit(event::ITEMS_CHANGED, ());
    if relock {
        unlock(app, Host::Settings)?;
    }
    Ok(())
}

static PROMPT: Mutex<()> = Mutex::new(());

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Host {
    Panel,
    Settings,
}

#[derive(Serialize, Debug)]
pub struct Refused {
    code: String,
    wait: i64,
}

impl Refused {
    fn new(code: &str) -> Self {
        Self { code: code.into(), wait: 0 }
    }
}

#[derive(Clone)]
struct Ask {
    host: Host,
    hello: bool,
    tx: Sender<Option<LockRoot>>,
}

#[derive(Serialize, Clone)]
struct AskView {
    host: Host,
    hello: bool,
    wait: i64,
}

static ASK: Mutex<Option<Ask>> = Mutex::new(None);

fn asked() -> MutexGuard<'static, Option<Ask>> {
    ASK.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn cancel_ask(host: Option<Host>) {
    if let Some(a) = asked().take_if(|a| host.is_none_or(|h| h == a.host)) {
        let _ = a.tx.send(None);
    }
}

pub fn asks_password(app: &AppHandle) -> bool {
    core(app).lock_box.method() != LockMethod::Hello
}

pub fn unlock(app: &AppHandle, host: Host) -> Result<(), String> {
    // the newest request wins; a question left open in the other window would block this one
    cancel_ask(None);
    let out = try_unlock(app, host);
    let missing = out.as_ref().err().is_some_and(|e| e == hello::KEY_MISSING);
    if missing || out.is_ok() {
        lock(&app.state::<Mutex<Core>>()).key_missing = missing;
    }
    if missing {
        let _ = app.emit(event::LOCK_ERROR, hello::KEY_MISSING);
        if !panel_window::is_visible(app.state::<crate::PanelCtl>().panel()) {
            tray::open_settings(app);
        }
    }
    out
}

fn lock_error(e: StoreError) -> String {
    match e {
        StoreError::Crypto(CryptoError::Decrypt) => hello::KEY_MISSING.to_string(),
        e => e.to_string(),
    }
}

fn try_unlock(app: &AppHandle, host: Host) -> Result<(), String> {
    let _one = PROMPT.lock().unwrap_or_else(|e| e.into_inner());
    if core(app).keys.lock_root.is_some() {
        return Ok(());
    }
    let root = authenticate(app, host, None)?;
    core(app).unlock_root(root, Instant::now()).map_err(lock_error)?;
    let _ = app.emit(event::ITEMS_CHANGED, ());
    Ok(())
}

/// Call with PROMPT held. `only` narrows the question to one method.
fn authenticate(app: &AppHandle, host: Host, only: Option<LockMethod>) -> Result<LockRoot, String> {
    let (method, create) = {
        let mut core = core(app);
        (only.unwrap_or(core.lock_box.method()), core.fresh_hello().map_err(|e| e.to_string())?)
    };
    if method == LockMethod::Hello { hello_root(app, create) } else { ask(app, host, method == LockMethod::Both) }
}

fn hello_root(app: &AppHandle, create: bool) -> Result<LockRoot, String> {
    let sig = Zeroizing::new(prompt(app, create)?);
    let core = core(app);
    core.lock_box.hello_root(&core.keys.master, &sig).map_err(|e| lock_error(e.into()))
}

fn ask(app: &AppHandle, host: Host, hello: bool) -> Result<LockRoot, String> {
    let (tx, rx) = mpsc::channel();
    *asked() = Some(Ask { host, hello, tx });
    let out = ask_in(app, host, hello, &rx);
    *asked() = None;
    let _ = app.emit(event::UNLOCK_ASK, None::<AskView>);
    out
}

fn ask_in(app: &AppHandle, host: Host, hello: bool, rx: &Receiver<Option<LockRoot>>) -> Result<LockRoot, String> {
    // focus moves before the hook lets go of the keys, so nothing typed reaches the target app
    if host == Host::Panel {
        focus_panel(app)?;
    }
    let wait = core(app).lock_box.wait(now());
    app.emit(event::UNLOCK_ASK, Some(AskView { host, hello, wait })).map_err(|e| e.to_string())?;
    rx.recv_timeout(PASSWORD_TIMEOUT).ok().flatten().ok_or_else(|| hello::CANCELED.to_string())
}

fn focus_panel(app: &AppHandle) -> Result<(), String> {
    let (tx, rx) = mpsc::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || drop(tx.send(crate::commands::panel_input(handle, true)))).map_err(|e| e.to_string())?;
    rx.recv().map_err(|e| e.to_string())?
}

pub fn answer_password(app: &AppHandle, password: &str) -> Result<(), Refused> {
    let ask = asked().clone().ok_or_else(|| Refused::new(hello::CANCELED))?;
    let kdf = core(app).begin_attempt(now())?;
    let stretched = kdf.stretch(password).map_err(|e| Refused::new(&e.to_string()))?;
    let root = core(app).finish_attempt(&stretched, now())?;
    let _ = ask.tx.send(Some(root));
    Ok(())
}

pub fn answer_hello(app: &AppHandle) -> Result<(), Refused> {
    let ask = asked().clone().filter(|a| a.hello).ok_or_else(|| Refused::new(hello::CANCELED))?;
    match hello_root(app, false) {
        Ok(root) => {
            let _ = ask.tx.send(Some(root));
            Ok(())
        }
        Err(e) => {
            // Hello hands the focus to the target app, the password still has to be typed here
            if ask.host == Host::Panel
                && let Err(e) = focus_panel(app)
            {
                eprintln!("panel focus after Hello failed: {e}");
            }
            Err(Refused::new(&e))
        }
    }
}

pub fn set_lock_method(app: &AppHandle, method: LockMethod, password: Option<&str>) -> Result<(), String> {
    let password = password.filter(|_| method != LockMethod::Hello);
    if password.is_some_and(|p| p.chars().count() < PASSWORD_MIN) {
        return Err(PASSWORD_SHORT.into());
    }
    let hello_ready = hello::available();
    cancel_ask(None);
    let _one = PROMPT.lock().unwrap_or_else(|e| e.into_inner());
    let fail = |e: StoreError| e.to_string();
    let (guarded, add_hello, proof) = {
        let mut core = core(app);
        let has_password = core.lock_box.kdf().is_some();
        if password.is_none() && core.lock_box.method() == method {
            return Ok(());
        }
        if password.is_none() && method != LockMethod::Hello && !has_password {
            return Err(PASSWORD_SHORT.into());
        }
        // a kept password only opens the root it already wraps, so that root is needed as well
        let guarded = core.guards_items(has_password || hello_ready).map_err(fail)? || (password.is_none() && method != LockMethod::Hello);
        if !guarded {
            // nothing is sealed under the old root; forgetting it here keeps new items from using it
            core.forget_root();
            if method == LockMethod::Hello {
                return core.set_lock_box(LockBox::default(), |_| true).map_err(fail);
            }
        }
        let add_hello = method != LockMethod::Password && (!guarded || core.lock_box.hello_off());
        (guarded, add_hello, core.lock_box.proof(method, password.is_some()))
    };
    if add_hello && !hello_ready {
        return Err(HELLO_UNAVAILABLE.into());
    }
    let root = if guarded {
        let root = authenticate(app, Host::Settings, proof)?;
        core(app).unlock_root(root.clone(), Instant::now()).map_err(lock_error)?;
        root
    } else {
        LockRoot::generate()
    };
    let hello = if add_hello {
        let sig = Zeroizing::new(prompt(app, true)?);
        Some(lock_root(&core(app).keys.master, &sig))
    } else {
        None
    };
    core(app).switch_lock(method, &root, hello.as_ref(), password).map_err(fail)?;
    let _ = app.emit(event::ITEMS_CHANGED, ());
    Ok(())
}

fn prompt(app: &AppHandle, create: bool) -> Result<Vec<u8>, String> {
    let hook = app.state::<HookHandle>();
    let ctl = app.state::<crate::PanelCtl>();
    let owner = panel_window::prompt_owner(&ctl);
    hold_open(Hold::Prompt, true);
    hook.set_released(Release::Prompt, true);
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(hello::sign(owner, create));
    });
    let sig = rx.recv_timeout(PROMPT_TIMEOUT).unwrap_or_else(|_| Err(hello::CANCELED.to_string()));
    hook.set_released(Release::Prompt, false);
    hold_open(Hold::Prompt, false);
    sig
}

pub fn after_use(app: &AppHandle) {
    if let Some(state) = app.try_state::<Mutex<Core>>() {
        let mut core = lock(&state);
        core.unlock.after_use();
        if core.refresh() {
            let _ = app.emit(event::ITEMS_CHANGED, ());
        }
    }
}

fn relock_on_session_event(app: &AppHandle) {
    {
        let state = app.state::<Mutex<Core>>();
        let mut core = lock(&state);
        let relock = core.settings.relock_on_session_change;
        core.unlock.on_session_event(relock);
        core.refresh();
    }
    let _ = app.emit(event::ITEMS_CHANGED, ());
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

pub fn init(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let _ = APP.set(app.handle().clone());
    let dir = app.path().app_local_data_dir()?;
    std::fs::create_dir_all(&dir)?;
    let (settings, settings_reset) = settings::load(&settings::file(&dir));
    tray::create(app.handle(), settings.language)?;
    let handle = app.handle().clone();
    let (master, method) = keywrap::load_or_create(&dir.join("master.key"), || tray::set_busy(&handle, true))?;
    tray::set_busy(app.handle(), false);
    let mut core = open_core(&dir, Keys::new(master), settings)?;
    core.key_method = method.as_str();
    core.settings_reset = settings_reset;
    hold_open(Hold::KeepOpen, core.settings.keep_panel_open);
    PANEL_LOCKED.store(core.needs_panel_unlock(), Ordering::Relaxed);
    app.manage(Mutex::new(core));
    let (tx, rx) = mpsc::channel();
    let handle = app.handle().clone();
    clipboard::start_listener(tx, move || relock_on_session_event(&handle));
    let handle = app.handle().clone();
    std::thread::spawn(move || capture_loop(handle, rx));
    let handle = app.handle().clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(RELOCK_TICK);
            let expired = lock(&handle.state::<Mutex<Core>>()).expire(now());
            match expired {
                Ok(true) => drop(handle.emit(event::ITEMS_CHANGED, ())),
                Ok(false) => {}
                Err(e) => eprintln!("expiry failed: {e}"),
            }
        }
    });
    Ok(())
}

fn open_core(dir: &Path, keys: Keys, settings: Settings) -> store::Result<Core> {
    let store = Store::open(&dir.join("clipmoor.db"))?;
    Core::new(store, keys, settings, now())
}

fn can_unlock(state: &Mutex<Core>) -> bool {
    let has_password = lock(state).lock_box.kdf().is_some();
    has_password || hello::available()
}

fn capture_loop(app: AppHandle, rx: Receiver<RawClip>) {
    let state = app.state::<Mutex<Core>>();
    lock(&state).vacuum_if_due();
    let mut since_retention = 0;
    for raw in rx {
        let thumb = Core::thumb_for(&raw);
        // without a way to unlock, nothing could open the item again
        let sensitive = raw.formats.plain.as_deref().and_then(sensitive::detect).filter(|_| can_unlock(&state));
        let mut core = lock(&state);
        match core.store_clip(raw, thumb, sensitive, now()) {
            Ok(false) => continue,
            Ok(true) => {}
            Err(e) => {
                eprintln!("capture failed: {e}");
                continue;
            }
        }
        since_retention += 1;
        if since_retention >= RETENTION_EVERY {
            since_retention = 0;
            if let Err(e) = core.retain(now()).and_then(|_| core.reload()) {
                eprintln!("retention failed: {e}");
            }
            core.vacuum_if_due();
        }
        drop(core);
        let _ = app.emit(event::ITEMS_CHANGED, ());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::ClipMarkers;
    use crate::classify::Kind;
    use crate::crypto::MasterKey;
    use crate::lock::UnlockDuration;

    impl Core {
        fn capture(&mut self, raw: RawClip, now: i64) -> store::Result<bool> {
            let thumb = Self::thumb_for(&raw);
            let sensitive = raw.formats.plain.as_deref().and_then(sensitive::detect);
            self.store_clip(raw, thumb, sensitive, now)
        }

        fn unlock_with(&mut self, signature: &[u8], now: Instant) -> store::Result<()> {
            let root = self.lock_box.hello_root(&self.keys.master, signature)?;
            self.unlock_root(root, now)
        }

        fn unlock_password(&mut self, password: &str, now: i64) -> Result<(), Refused> {
            let stretched = self.begin_attempt(now)?.stretch(password).unwrap();
            let root = self.finish_attempt(&stretched, now)?;
            self.unlock_root(root, Instant::now()).unwrap();
            Ok(())
        }
    }

    fn core() -> Core {
        Core::new(Store::open_in_memory().unwrap(), Keys::new(MasterKey::generate()), Settings::default(), 0).unwrap()
    }

    fn raw(text: &str, seq: u32) -> RawClip {
        RawClip { formats: ClipFormats { plain: Some(text.into()), ..Default::default() }, markers: ClipMarkers::default(), seq, source_exe: "notepad.exe".into() }
    }

    fn texts(c: &Core) -> Vec<&str> {
        c.items.iter().map(|i| i.search.as_deref().unwrap()).collect()
    }

    #[test]
    fn recopy_moves_to_top_and_own_write_is_skipped() {
        let mut c = core();
        assert!(c.capture(raw("a", 1), 100).unwrap());
        assert!(c.capture(raw("b", 2), 200).unwrap());
        assert!(c.capture(raw("a", 3), 300).unwrap());
        assert_eq!(texts(&c), ["a", "b"]);
        c.own_seq = Some(4);
        assert!(!c.capture(raw("c", 4), 400).unwrap());
        assert_eq!(texts(&c), ["a", "b"]);
    }

    #[test]
    fn own_write_echo_is_skipped_even_with_another_sequence() {
        let mut c = core();
        let mut rich = raw("a", 1);
        rich.formats.html = Some(b"<b>a</b>".to_vec());
        c.capture(rich, 100).unwrap();
        c.capture(raw("b", 2), 150).unwrap();
        c.note_own_write(&ClipFormats { plain: Some("a".into()), ..Default::default() });
        assert!(!c.capture(raw("a", 9), 200).unwrap());
        assert_eq!(texts(&c), ["b", "a"]);
        assert!(c.capture(raw("c", 10), 300).unwrap());
    }

    fn relock(c: &mut Core) {
        c.unlock.on_session_event(true);
        c.refresh();
    }

    #[test]
    fn lock_all_hides_history_until_unlocked_and_seals_pending_copies() {
        let mut c = Core::new(Store::open_in_memory().unwrap(), Keys::new(MasterKey::generate()), Settings { lock_all_history: true, ..Settings::default() }, 0).unwrap();
        assert!(c.capture(raw("a", 1), 100).unwrap());
        assert!(c.needs_panel_unlock());
        c.unlock_with(b"imza", Instant::now()).unwrap();
        assert!(!c.needs_panel_unlock());
        assert!(c.capture(raw("b", 2), 200).unwrap());
        assert_eq!(texts(&c), ["b", "a"]);
        assert!(c.items.iter().all(|i| i.locked));
        relock(&mut c);
        assert!(c.needs_panel_unlock());
        assert!(c.items.iter().all(|i| i.search.is_none()));
    }

    #[test]
    fn sensitive_text_is_locked_until_unlocked_and_then_expires() {
        const TOKEN: &str = "ghp_16C7e42F292c6912E7710c838347Ae173f2a";
        let mut c = core();
        c.capture(raw(TOKEN, 1), 100).unwrap();
        let id = c.items[0].id;
        assert!(c.items[0].locked && c.items[0].search.is_none());
        assert!(matches!(c.store.formats(&c.keys, id), Err(StoreError::Locked)));
        c.unlock_with(b"imza", Instant::now()).unwrap();
        assert_eq!(c.store.formats(&c.keys, id).unwrap().plain.as_deref(), Some(TOKEN));
        relock(&mut c);
        assert!(!c.expire(100 + 86_400).unwrap());
        assert!(c.expire(101 + 86_400).unwrap() && c.items.is_empty());
    }

    #[test]
    fn sensitive_text_is_an_ordinary_item_when_the_setting_is_off() {
        let mut c = Core::new(Store::open_in_memory().unwrap(), Keys::new(MasterKey::generate()), Settings { lock_sensitive: false, ..Settings::default() }, 0).unwrap();
        c.capture(raw("Kedi!2024Mavi", 1), 100).unwrap();
        assert!(!c.items[0].locked);
        assert_eq!(texts(&c), ["kedi!2024mavi"]);
    }

    #[test]
    fn wrong_signature_is_rejected_and_items_stay_hidden() {
        let mut c = core();
        c.capture(raw("a", 1), 100).unwrap();
        c.unlock_with(b"imza", Instant::now()).unwrap();
        c.store.set_item_locked(&c.keys, c.items[0].id, true).unwrap();
        relock(&mut c);
        assert!(c.unlock_with(b"baska", Instant::now()).is_err());
        assert!(c.keys.lock_root.is_none() && c.items[0].search.is_none());
        c.unlock_with(b"imza", Instant::now()).unwrap();
        assert_eq!(texts(&c), ["a"]);
    }

    #[test]
    fn hello_items_stay_readable_through_password_method_and_password_changes() {
        let mut c = core();
        c.capture(raw("a", 1), 100).unwrap();
        c.unlock_with(b"imza", Instant::now()).unwrap();
        let id = c.items[0].id;
        c.store.set_item_locked(&c.keys, id, true).unwrap();
        let root = c.keys.lock_root.clone().unwrap();
        let sealed = c.store.sealed_plain(id);

        c.switch_lock(LockMethod::Both, &root, None, Some("ilk parola")).unwrap();
        for _ in 0..2 {
            relock(&mut c);
            assert!(c.items[0].search.is_none());
            c.unlock_password("ilk parola", 100).unwrap();
            assert_eq!(texts(&c), ["a"]);
            relock(&mut c);
            c.unlock_with(b"imza", Instant::now()).unwrap();
            assert_eq!(texts(&c), ["a"]);
            c.lock_box = c.store.lock_box().unwrap();
        }

        c.switch_lock(LockMethod::Password, &root, None, Some("yeni parola")).unwrap();
        relock(&mut c);
        assert!(c.unlock_with(b"imza", Instant::now()).is_err());
        assert_eq!(c.unlock_password("ilk parola", 100).unwrap_err().code, PASSWORD_WRONG);
        c.unlock_password("yeni parola", 100).unwrap();
        assert_eq!(texts(&c), ["a"]);

        let other = lock_root(&c.keys.master, b"yeni imza");
        c.switch_lock(LockMethod::Hello, &root, Some(&other), None).unwrap();
        relock(&mut c);
        assert!(c.unlock_with(b"imza", Instant::now()).is_err());
        c.unlock_with(b"yeni imza", Instant::now()).unwrap();
        assert_eq!(texts(&c), ["a"]);
        assert_eq!(c.store.sealed_plain(id), sealed, "changing the method must not re-encrypt items");
    }

    #[test]
    fn a_method_change_that_would_leave_no_way_in_keeps_the_old_one() {
        let mut c = core();
        let root = LockRoot::generate();
        assert!(c.switch_lock(LockMethod::Password, &root, None, None).is_err());
        assert_eq!(c.lock_box.method(), LockMethod::Hello);
        c.switch_lock(LockMethod::Password, &root, None, Some("ilk parola")).unwrap();
        assert!(c.switch_lock(LockMethod::Hello, &root, None, None).is_err());
        assert!(c.store.save_lock_box(&LockBox::default(), |_| false).is_err());
        c.lock_box = c.store.lock_box().unwrap();
        assert_eq!(c.lock_box.method(), LockMethod::Password);
        c.unlock_password("ilk parola", 100).unwrap();
    }

    #[test]
    fn hidden_items_guard_the_method_and_an_empty_history_does_not() {
        let mut c = core();
        c.capture(raw("a", 1), 100).unwrap();
        assert!(!c.guards_items(true).unwrap());
        c.capture(raw("Kedi!2024Mavi", 2), 200).unwrap();
        assert!(c.guards_items(true).unwrap() && !c.store.has_locked().unwrap());
        c.unlock_with(b"imza", Instant::now()).unwrap();
        assert!(c.guards_items(false).unwrap());
    }

    #[test]
    fn hello_starts_over_only_when_nothing_is_sealed() {
        let mut c = core();
        let key = lock_root(&c.keys.master, b"imza");
        c.switch_lock(LockMethod::Password, &LockRoot::generate(), None, Some("ilk parola")).unwrap();
        assert!(!c.fresh_hello().unwrap());
        let root = LockRoot::generate();
        c.switch_lock(LockMethod::Hello, &root, Some(&key), None).unwrap();
        c.capture(raw("a", 1), 100).unwrap();
        c.unlock_with(b"imza", Instant::now()).unwrap();
        c.store.set_item_locked(&c.keys, c.items[0].id, true).unwrap();
        assert!(!c.fresh_hello().unwrap() && !c.lock_box.hello_derived());
        c.store.delete_all().unwrap();
        assert!(c.fresh_hello().unwrap() && c.lock_box.hello_derived());
    }

    #[test]
    fn wrong_passwords_wait_longer_each_time_even_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let open = || open_core(dir.path(), Keys::new(MasterKey::from_bytes(&[5u8; 64])), Settings::default()).unwrap();
        let mut c = open();
        c.switch_lock(LockMethod::Password, &LockRoot::generate(), None, Some("ilk parola")).unwrap();
        for wait in [0, 0, 5] {
            let e = c.unlock_password("yanlış parola", 1000).unwrap_err();
            assert_eq!((e.code.as_str(), e.wait), (PASSWORD_WRONG, wait));
        }
        drop(c);
        let mut c = open();
        let e = c.unlock_password("ilk parola", 1001).unwrap_err();
        assert_eq!((e.code.as_str(), e.wait), (PASSWORD_WAIT, 4));
        assert_eq!(c.unlock_password("yanlış parola", 1005).unwrap_err().wait, 10);
        // a try cut off by a crash still counts
        c.begin_attempt(1015).unwrap();
        drop(c);
        let mut c = open();
        assert_eq!(c.unlock_password("ilk parola", 1016).unwrap_err().wait, 19);
        c.unlock_password("ilk parola", 1035).unwrap();
        assert_eq!(c.lock_box.wait(1035), 0);
    }

    #[test]
    fn sensitive_text_is_locked_and_opened_with_only_a_password() {
        const TOKEN: &str = "ghp_16C7e42F292c6912E7710c838347Ae173f2a";
        let mut c = core();
        c.switch_lock(LockMethod::Password, &LockRoot::generate(), None, Some("ilk parola")).unwrap();
        c.capture(raw(TOKEN, 1), 100).unwrap();
        let id = c.items[0].id;
        assert!(matches!(c.store.formats(&c.keys, id), Err(StoreError::Locked)));
        c.unlock_password("ilk parola", 100).unwrap();
        assert!(c.store.has_locked().unwrap());
        assert_eq!(c.store.formats(&c.keys, id).unwrap().plain.as_deref(), Some(TOKEN));
        relock(&mut c);
        assert!(c.items[0].meta.is_none());
        assert!(can_unlock(&Mutex::new(c)), "auto-lock must not wait for Hello");
    }

    #[test]
    fn relock_reports_a_change_once() {
        let mut c = core();
        c.unlock_with(b"imza", Instant::now()).unwrap();
        c.unlock.on_session_event(true);
        assert!(c.refresh());
        assert!(!c.refresh());
    }

    #[test]
    fn every_time_relocks_after_use() {
        let mut c = Core::new(Store::open_in_memory().unwrap(), Keys::new(MasterKey::generate()), Settings { unlock_duration: UnlockDuration::EveryTime, ..Settings::default() }, 0).unwrap();
        c.unlock_with(b"imza", Instant::now()).unwrap();
        c.unlock.after_use();
        c.refresh();
        assert!(c.keys.lock_root.is_none());
    }

    #[test]
    fn applied_settings_take_effect_without_restart() {
        let mut c = core();
        for (i, t) in ["a", "b", "c"].into_iter().enumerate() {
            c.capture(raw(t, i as u32 + 1), 100 + i as i64).unwrap();
        }
        c.unlock_with(b"imza", Instant::now()).unwrap();
        c.apply_settings(Settings { history_max_items: 2, lock_all_history: true, unlock_duration: UnlockDuration::EveryTime, ..Settings::default() }, 200).unwrap();
        assert_eq!(texts(&c), ["c", "b"]);
        assert!(c.items.iter().all(|i| i.locked));
        c.unlock.after_use();
        c.refresh();
        assert!(c.needs_panel_unlock());
        c.unlock_with(b"imza", Instant::now()).unwrap();
        c.apply_settings(Settings::default(), 200).unwrap();
        assert!(c.items.iter().all(|i| !i.locked));
    }

    #[test]
    fn recent_sources_are_distinct_newest_first() {
        let mut c = core();
        let mut r = raw("a", 1);
        r.source_exe = "Code.exe".into();
        c.capture(r, 100).unwrap();
        c.capture(raw("b", 2), 200).unwrap();
        c.capture(raw("c", 3), 300).unwrap();
        assert_eq!(c.recent_sources(), ["notepad.exe", "Code.exe"]);
    }

    #[test]
    fn recent_sources_fold_case_and_skip_hidden_locked_items() {
        let mut c = core();
        for (i, (text, exe)) in [("a", "Code.exe"), ("b", "notepad.exe"), ("c", "CODE.EXE"), ("d", "KeePassXC.exe")].into_iter().enumerate() {
            let mut r = raw(text, i as u32 + 1);
            r.source_exe = exe.into();
            c.capture(r, 100 + i as i64).unwrap();
        }
        assert_eq!(c.recent_sources(), ["KeePassXC.exe", "CODE.EXE", "notepad.exe"]);
        c.unlock_with(b"imza", Instant::now()).unwrap();
        c.store.set_item_locked(&c.keys, c.items[0].id, true).unwrap();
        relock(&mut c);
        assert_eq!(c.recent_sources(), ["CODE.EXE", "notepad.exe"]);
    }

    #[test]
    fn image_clip_is_classified_and_thumbnailed() {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(300, 300).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let mut c = core();
        let mut r = raw("", 1);
        r.formats.png = Some(png.into_inner());
        assert!(c.capture(r, 100).unwrap());
        let item = &c.items[0];
        assert_eq!(item.meta.as_ref().unwrap().kind, Kind::Image);
        let thumb = image::load_from_memory(&c.store.thumb(&c.keys, item.id).unwrap().unwrap()).unwrap();
        assert_eq!(thumb.height(), 96);
    }
}
