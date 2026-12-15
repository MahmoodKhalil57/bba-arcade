//! Room codes: what a "Host co-op" / "Join" menu needs. Game traffic flows between the players; only the handshake
//! needs a go-between, and there are two:
//!
//! - **the public relay** (default, no server of ours): [`crate::relay`] over free public MQTT brokers.
//! - **the arcade's signal server** (`packages/signal-worker` on Cloudflare): used when a URL is set with
//!   `?signal=<url>` on the page URL or `window.BBA_SIGNAL` (the `"signal"` in the arcade's `arcade.json`).
//!   It adds TURN for strict networks, and is where public room lists would live. `?signal=relay` forces the relay.
//!
//! A host with their own relay key ([`crate::turn`]) uses it for their rooms either way; guests need none.
//!
//! [`host`] and [`join`] run in the background and return a [`Task`]: poll it from a system.
//!
//! ```ignore
//! let t = bba_net::rooms::host("Bucky".into());
//! // later, every frame until it's done:
//! if let Some(r) = t.take() { match r { Ok(room) => command("host", &room.arg), Err(msg) => show(msg) } }
//! ```
use std::sync::{Arc, Mutex};

/// a background job's result, once it's there
pub struct Task<T>(Arc<Mutex<Option<T>>>);
impl<T> Clone for Task<T> { fn clone(&self) -> Self { Task(self.0.clone()) } }
impl<T> Task<T> {
    pub(crate) fn new() -> Self { Task(Arc::new(Mutex::new(None))) }
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn done(v: T) -> Self { let t = Self::new(); t.set(v); t }
    pub(crate) fn set(&self, v: T) { *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(v); }
    /// the result, once (None while still running)
    pub fn take(&self) -> Option<T> { self.0.lock().unwrap_or_else(|e| e.into_inner()).take() }
}

/// a room to connect to: its code, the argument for the game's `host` / `join` command ([`crate::JoinArg`] JSON), and
/// the host's own relay: None = not set up, Some(Ok) = in use, Some(Err(why)) = set up but Cloudflare said no
#[derive(Clone, Debug)]
pub struct Room { pub code: String, pub arg: String, pub relay: Option<Result<(), String>> }

const CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
/// a random 5-character code without look-alike characters
pub fn new_code() -> String { (0..5).map(|_| CHARS[((bba_core::rnd() * 32.0) as usize).min(31)] as char).collect() }
/// is this a plausible room code (4-8 letters/digits)?
pub fn valid_code(c: &str) -> bool { (4..=8).contains(&c.len()) && c.chars().all(|c| c.is_ascii_alphanumeric()) }

/// open a free room as its host
pub fn host(name: String) -> Task<Result<Room, String>> {
    #[cfg(target_arch = "wasm32")]
    { let t = Task::new(); let t2 = t.clone(); wasm_bindgen_futures::spawn_local(async move { t2.set(web::host(name).await); }); t }
    #[cfg(not(target_arch = "wasm32"))]
    { let _ = name; Task::done(Err("co-op runs in the browser build.".into())) }
}

/// join the room with this code (checks that someone is hosting it)
pub fn join(code: String, name: String) -> Task<Result<Room, String>> {
    #[cfg(target_arch = "wasm32")]
    { let t = Task::new(); let t2 = t.clone(); wasm_bindgen_futures::spawn_local(async move { t2.set(web::join(code, name).await); }); t }
    #[cfg(not(target_arch = "wasm32"))]
    { let _ = (code, name); Task::done(Err("co-op runs in the browser build.".into())) }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use super::Room;
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;

    /// the signal server's base URL, or None for the public relay
    fn signal() -> Option<String> {
        let w = web_sys::window()?;
        let from_url = w.location().search().ok().and_then(|s| s.trim_start_matches('?').split('&').find_map(|kv| kv.strip_prefix("signal=").map(|v| js_sys::decode_uri_component(v).ok().and_then(|x| x.as_string()).unwrap_or_default())));
        let from_cfg = js_sys::Reflect::get(&w, &"BBA_SIGNAL".into()).ok().and_then(|v| v.as_string());
        let s = [from_url, from_cfg].into_iter().flatten().find(|s| !s.is_empty())?;
        if s == "relay" { None } else { Some(s.trim_end_matches('/').to_string()) }
    }

    /// public STUN servers (the relay has no TURN)
    fn stun() -> serde_json::Value { serde_json::json!({ "urls": ["stun:stun.cloudflare.com:3478", "stun:stun.l.google.com:19302"] }) }
    /// the host's own relay ([`crate::turn`]), if they set one up and Cloudflare answers
    async fn own_relay() -> Option<Result<serde_json::Value, String>> {
        let k = crate::turn::saved()?;
        Some(crate::turn::ice(&k).await)
    }
    /// (the `ice` to use, what [`Room::relay`] says)
    fn split(own: Option<Result<serde_json::Value, String>>) -> (Option<serde_json::Value>, Option<Result<(), String>>) {
        match own { None => (None, None), Some(Ok(i)) => (Some(i), Some(Ok(()))), Some(Err(e)) => (None, Some(Err(e))) }
    }
    fn relay_room(code: String, host: bool, name: &str, own: Option<Result<serde_json::Value, String>>) -> Room {
        let (ice, relay) = split(own);
        Room { arg: serde_json::json!({ "url": crate::relay::url(&code, host), "ice": ice.unwrap_or_else(stun), "name": name }).to_string(), code, relay }
    }

    /// GET a JSON document (None on any failure or non-2xx)
    async fn get(url: &str) -> Option<serde_json::Value> {
        let w = web_sys::window()?;
        let r: web_sys::Response = JsFuture::from(w.fetch_with_str(url)).await.ok()?.dyn_into().ok()?;
        if !r.ok() { return None; }
        let txt = JsFuture::from(r.text().ok()?).await.ok()?.as_string()?;
        serde_json::from_str(&txt).ok()
    }

    async fn status(base: &str, code: &str) -> Option<serde_json::Value> { get(&format!("{base}/api/room/{code}/status")).await }

    /// a STUN/TURN server (TURN when the server has credentials), as the JoinArg's `ice`
    async fn ice(base: &str) -> serde_json::Value {
        let Some(j) = get(&format!("{base}/api/ice")).await else { return serde_json::Value::Null; };
        let list = j.get("iceServers").and_then(|l| l.as_array()).cloned().unwrap_or_default();
        let s = list.iter().find(|x| x.get("credential").is_some_and(|c| !c.is_null())).or(list.first()).cloned();
        match s {
            Some(s) => serde_json::json!({ "urls": s["urls"], "username": s.get("username"), "credential": s.get("credential") }),
            None => serde_json::Value::Null,
        }
    }

    async fn arg(base: &str, code: &str, role: &str, name: &str, own: Option<serde_json::Value>) -> String {
        let ws = base.replacen("http", "ws", 1);
        let ice = match own { Some(i) => i, None => ice(base).await };
        serde_json::json!({ "url": format!("{ws}/api/room/{code}?role={role}"), "ice": ice, "name": name }).to_string()
    }

    pub async fn host(name: String) -> Result<Room, String> {
        let own = own_relay().await;
        let Some(base) = signal() else {
            for _ in 0..3 {
                let code = super::new_code();
                match crate::relay::host(&code).await {
                    Ok(()) => return Ok(relay_room(code, true, &name, own)),
                    Err(e) if e == "taken" => continue,
                    Err(e) => return Err(e),
                }
            }
            return Err("no free room code, try again.".into());
        };
        for _ in 0..5 {
            let code = super::new_code();
            let st = status(&base, &code).await.ok_or("can't reach the co-op server right now.")?;
            if !st.get("host").and_then(|h| h.as_bool()).unwrap_or(false) {
                let (own, relay) = split(own);
                return Ok(Room { arg: arg(&base, &code, "host", &name, own).await, code, relay });
            }
        }
        Err("no free room code, try again.".into())
    }

    pub async fn join(code: String, name: String) -> Result<Room, String> {
        let Some(base) = signal() else {
            return match crate::relay::join(&code).await? {
                true => Ok(relay_room(code, false, &name, None)),
                false => Err(format!("nobody is hosting {code}. check the code?")),
            };
        };
        let st = status(&base, &code).await.ok_or("can't reach the co-op server right now.")?;
        if !st.get("host").and_then(|h| h.as_bool()).unwrap_or(false) { return Err(format!("nobody is hosting {code}. check the code?")); }
        Ok(Room { arg: arg(&base, &code, "guest", &name, None).await, code, relay: None })
    }
}
