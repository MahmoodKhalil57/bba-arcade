//! Saving: the game serializes its own state; this module decides where it goes and when.
//!
//! - Storage is key-value: [`write`], [`read`], [`remove`]. Browser: localStorage. Desktop: `<key>.json` in the
//!   working directory.
//! - [`request`] asks for a save at the next chance (after a big moment); [`Autosave`] adds a steady timer.
//! - [`use_memory`]: a store that lives only in memory (tests, replays: the player's real saves stay untouched).
//!   [`start_journal`] / [`journal`] note every value read, so a recording can carry what the game found.
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

static MEM: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
static JOURNAL: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);
fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> { m.lock().unwrap_or_else(std::sync::PoisonError::into_inner) }

/// from now on keep everything in memory, starting from `values`
pub fn use_memory(values: HashMap<String, String>) { *lock(&MEM) = Some(values); }
/// note every key read from now on, with what it held then
pub fn start_journal() { lock(&JOURNAL).get_or_insert_default(); }
/// what was read since [`start_journal`] (None = it wasn't there)
pub fn journal() -> HashMap<String, Option<String>> { lock(&JOURNAL).clone().unwrap_or_default() }

static WANT: AtomicBool = AtomicBool::new(false);
/// save as soon as possible
pub fn request() { WANT.store(true, Ordering::Relaxed); }

/// a timer plus the [`request`] flag: `tick` says when to save
pub struct Autosave { pub every: f32, left: f32 }
impl Autosave {
    pub fn new(every: f32) -> Self { Autosave { every, left: every } }
    /// advance by `dt`; returns true when a save is due. While `blocked` (loading, mid-transition) nothing happens
    /// and a pending request waits.
    pub fn tick(&mut self, dt: f32, blocked: bool) -> bool {
        self.left -= dt;
        if blocked { return false; }
        if !WANT.load(Ordering::Relaxed) && self.left > 0.0 { return false; }
        WANT.store(false, Ordering::Relaxed);
        self.left = self.every;
        true
    }
}

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> { web_sys::window()?.local_storage().ok()? }

/// store a value
pub fn write(key: &str, value: &str) {
    if let Some(m) = lock(&MEM).as_mut() { m.insert(key.into(), value.into()); return; }
    #[cfg(target_arch = "wasm32")]
    { if let Some(s) = storage() { let _ = s.set_item(key, value); } }
    #[cfg(not(target_arch = "wasm32"))]
    { let _ = std::fs::write(format!("{key}.json"), value); }
}

/// a stored value
pub fn read(key: &str) -> Option<String> {
    let v = read_store(key);
    if let Some(j) = lock(&JOURNAL).as_mut() { j.entry(key.into()).or_insert_with(|| v.clone()); }
    v
}
fn read_store(key: &str) -> Option<String> {
    if let Some(m) = lock(&MEM).as_ref() { return m.get(key).cloned(); }
    #[cfg(target_arch = "wasm32")]
    { storage()?.get_item(key).ok()? }
    #[cfg(not(target_arch = "wasm32"))]
    { std::fs::read_to_string(format!("{key}.json")).ok() }
}

/// forget a value
pub fn remove(key: &str) {
    if let Some(m) = lock(&MEM).as_mut() { m.remove(key); return; }
    #[cfg(target_arch = "wasm32")]
    { if let Some(s) = storage() { let _ = s.remove_item(key); } }
    #[cfg(not(target_arch = "wasm32"))]
    { let _ = std::fs::remove_file(format!("{key}.json")); }
}
