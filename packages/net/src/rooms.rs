//! Room codes: what a "Host co-op" / "Join" menu needs.
//!
//! Three ways players connect (chosen automatically, transparent to games):
//! - **Local Host Helper** ([`crate::helper`]): if the host is running the tiny `bba-host` helper, rooms run over
//!   a free Quick Tunnel (`wss://`, port 443). Guests still just type the 5-letter room code (discovered via MQTT)
//!   and connect from any network (mobile data, hotspots, strict routers) with zero downloads or accounts.
//! - **Public WebRTC relay** (default without Host Helper, no server of ours): [`crate::relay`] swaps the WebRTC
//!   handshake over free public MQTT brokers; game traffic flows browser to browser.
//! - **Signal worker** (`packages/signal-worker`): used when a URL is set via `?signal=<url>` or `arcade.json`.
//!
//! [`host`] and [`join`] run in the background and return a [`Task`]: poll it from a system.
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
/// the Host Helper state: None = not configured, Some(Ok) = hosting through Host Helper, Some(Err(why)) = saved but offline
#[derive(Clone, Debug)]
pub struct Room { pub code: String, pub arg: String, pub helper: Option<Result<(), String>> }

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
    use crate::helper::{self, HelperConfig};
    use crate::relay::JoinFound;
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;

    /// query parameter from the page URL, URI-decoded
    fn query(name: &str) -> Option<String> {
        let w = web_sys::window()?;
        let s = w.location().search().ok()?;
        let prefix = format!("{name}=");
        s.trim_start_matches('?').split('&').find_map(|kv| {
            let v = kv.strip_prefix(&prefix)?;
            let dec = js_sys::decode_uri_component(v).ok().and_then(|x| x.as_string()).unwrap_or_else(|| v.to_string());
            (!dec.is_empty()).then_some(dec)
        })
    }

    /// the signal server's base URL, or None for the public relay / Host Helper
    fn signal() -> Option<String> {
        let w = web_sys::window()?;
        let from_url = query("signal");
        let from_cfg = js_sys::Reflect::get(&w, &"BBA_SIGNAL".into()).ok().and_then(|v| v.as_string());
        let s = [from_url, from_cfg].into_iter().flatten().find(|s| !s.is_empty())?;
        if s == "relay" { None } else { Some(s.trim_end_matches('/').to_string()) }
    }

    /// public STUN servers (used when hosting browser-to-browser without Host Helper)
    fn stun() -> serde_json::Value { serde_json::json!({ "urls": ["stun:stun.cloudflare.com:3478", "stun:stun.l.google.com:19302"] }) }

    fn relay_room(code: String, host: bool, name: &str, helper: Option<Result<(), String>>) -> Room {
        Room { arg: serde_json::json!({ "url": crate::relay::url(&code, host), "ice": stun(), "name": name }).to_string(), code, helper }
    }

    fn tunnel_room(code: String, ws: String, name: &str, helper: Option<Result<(), String>>) -> Room {
        Room { arg: serde_json::json!({ "url": format!("tunnel:{ws}"), "name": name }).to_string(), code, helper }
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

    async fn ice(base: &str) -> serde_json::Value {
        let Some(j) = get(&format!("{base}/api/ice")).await else { return serde_json::Value::Null; };
        let list = j.get("iceServers").and_then(|l| l.as_array()).cloned().unwrap_or_default();
        let s = list.iter().find(|x| x.get("credential").is_some_and(|c| !c.is_null())).or(list.first()).cloned();
        match s {
            Some(s) => serde_json::json!({ "urls": s["urls"], "username": s.get("username"), "credential": s.get("credential") }),
            None => serde_json::Value::Null,
        }
    }

    async fn arg(base: &str, code: &str, role: &str, name: &str) -> String {
        let ws = base.replacen("http", "ws", 1);
        let ice = ice(base).await;
        serde_json::json!({ "url": format!("{ws}/api/room/{code}?role={role}"), "ice": ice, "name": name }).to_string()
    }

    async fn host_via_helper(h: &HelperConfig, name: &str) -> Result<Room, String> {
        for _ in 0..3 {
            let code = super::new_code();
            match crate::relay::host_tunnel(&code, &h.url).await {
                Ok(()) => {
                    let ws = helper::ws_url(&h.url, &format!("/room/{code}?role=host&k={}", h.key));
                    return Ok(tunnel_room(code, ws, name, Some(Ok(()))));
                }
                Err(e) if e == "taken" => continue,
                Err(e) => return Err(e),
            }
        }
        Err("no free room code, try again.".into())
    }

    pub async fn host(name: String) -> Result<Room, String> {
        let Some(base) = signal() else {
            let mut helper_note = None;
            if let Some(h) = helper::saved() {
                if helper::alive(&h.url, 2500).await {
                    return host_via_helper(&h, &name).await;
                }
                helper_note = Some(Err("Host Helper isn't running".into()));
            }
            for _ in 0..3 {
                let code = super::new_code();
                match crate::relay::host(&code).await {
                    Ok(()) => return Ok(relay_room(code, true, &name, helper_note)),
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
                return Ok(Room { arg: arg(&base, &code, "host", &name).await, code, helper: None });
            }
        }
        Err("no free room code, try again.".into())
    }

    pub async fn join(code: String, name: String) -> Result<Room, String> {
        let code = code.to_uppercase();
        // Direct tunnel URL override (?tunnel=abc.trycloudflare.com): skips MQTT discovery
        if let Some(raw) = query("tunnel") && let Some(tunnel_url) = helper::normalize_url(&raw) {
            if !helper::room_live(&tunnel_url, &code, 4000).await {
                return Err(format!("nobody is hosting {code}. check the code?"));
            }
            let ws = helper::ws_url(&tunnel_url, &format!("/room/{code}?role=guest"));
            return Ok(tunnel_room(code, ws, &name, None));
        }
        let Some(base) = signal() else {
            return match crate::relay::join(&code).await? {
                JoinFound::Tunnel(tunnel_url) => {
                    if !helper::room_live(&tunnel_url, &code, 4000).await {
                        return Err(format!("nobody is hosting {code}. check the code?"));
                    }
                    let ws = helper::ws_url(&tunnel_url, &format!("/room/{code}?role=guest"));
                    Ok(tunnel_room(code, ws, &name, None))
                }
                JoinFound::WebRtc => Ok(relay_room(code, false, &name, None)),
                JoinFound::None => Err(format!("nobody is hosting {code}. check the code?")),
            };
        };
        let st = status(&base, &code).await.ok_or("can't reach the co-op server right now.")?;
        if !st.get("host").and_then(|h| h.as_bool()).unwrap_or(false) { return Err(format!("nobody is hosting {code}. check the code?")); }
        Ok(Room { arg: arg(&base, &code, "guest", &name).await, code, helper: None })
    }
}
