//! Co-op echo: the host runs the world, so everything players should see or hear happens on the host. While
//! [`set_forward`] is on, every call in this crate (sounds, toasts, floating text, shared events) is also queued
//! here; the game's netcode drains the queue with [`take_forward`] and sends it to the guests, who replay each item
//! with [`crate::play_echo`].
//!
//! Effects that live in other crates (particles, explosions, camera shake, projectiles) use [`Echo::Custom`]: send
//! with [`custom`], and register a replay function once with [`on_custom`].
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

/// one replicated effect
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Echo {
    Sfx(String, [f32; 3], f32, String),
    Head(String, f32),
    Toast(String, bool, u32),
    Float([f32; 3], String, String, f32),
    Ev(String, String),
    /// a named effect with its numbers (positions, colours as `0xRRGGBB` — exact in an f32 — counts, sizes)
    Custom(String, Vec<f32>),
}

/// a replay function for a [`Echo::Custom`] effect, by name
type Handler = (&'static str, fn(&[f32]));
struct St { on: bool, actor: u8, all: Vec<(u8, Echo)>, personal: Vec<(u8, Echo)>, handlers: Vec<Handler> }
static ST: Mutex<St> = Mutex::new(St { on: false, actor: 0, all: Vec::new(), personal: Vec::new(), handlers: Vec::new() });

/// start or stop queueing (on while hosting)
pub fn set_forward(on: bool) { lock(&ST).on = on; }
/// while applying a guest's action, tag what it causes with that guest's id so it isn't echoed back to them
pub fn set_actor(id: u8) { lock(&ST).actor = id; }
/// queue an effect for every guest (except the current actor)
pub fn fwd(e: Echo) { let mut s = lock(&ST); if s.on { let a = s.actor; s.all.push((a, e)); } }
/// queue an effect for one guest only
pub fn personal(id: u8, e: Echo) { let mut s = lock(&ST); if s.on { s.personal.push((id, e)); } }
/// everything queued since the last call: (actor id, effect); skip the ones whose actor is the receiving guest
pub fn take_forward() -> Vec<(u8, Echo)> { std::mem::take(&mut lock(&ST).all) }
/// per-guest effects since the last call: (guest id, effect)
pub fn take_personal() -> Vec<(u8, Echo)> { std::mem::take(&mut lock(&ST).personal) }

/// queue a custom effect for the guests (the caller plays it locally itself)
pub fn custom(kind: &str, data: Vec<f32>) { fwd(Echo::Custom(kind.into(), data)); }
/// register how a guest replays a custom effect (call once, e.g. in a plugin's `build`)
pub fn on_custom(kind: &'static str, f: fn(&[f32])) {
    let mut s = lock(&ST);
    s.handlers.retain(|h| h.0 != kind);
    s.handlers.push((kind, f));
}
pub(crate) fn replay_custom(kind: &str, data: &[f32]) {
    let f = lock(&ST).handlers.iter().find(|h| h.0 == kind).map(|h| h.1);
    if let Some(f) = f { f(data); } else { bevy::log::warn!("no replay handler for echo '{kind}'"); }
}

/// lock, even if a panic elsewhere poisoned the mutex (the data is plain values, still usable)
fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> { m.lock().unwrap_or_else(std::sync::PoisonError::into_inner) }
