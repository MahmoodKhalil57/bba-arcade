//! A TURN relay on the host's own Cloudflare account, for networks where browsers can't reach each other directly
//! (phone networks, strict routers). No server of ours: the host pastes a Cloudflare TURN key once (the settings'
//! Online tab walks them through it), it stays in this browser, and every room they host asks Cloudflare for
//! short-lived relay credentials straight from the page. Only the host needs one: a guest on any network can reach
//! the host's relay address.
//!
//! - [`saved`] / [`save`] / [`forget`]: the key in this browser ([`bba_web::persist`]).
//! - [`check`]: ask Cloudflare once with a key (the wizard's "Check and save"); a background [`Task`].
//! - [`ice`] (browser only): credentials for a room, as a [`crate::JoinArg`]'s `ice`.
use crate::rooms::Task;
use serde::{Deserialize, Serialize};

const KEY: &str = "bba_turn";
/// where a key is made: the Cloudflare dashboard's TURN page (it asks to sign in or sign up first)
pub const DASHBOARD: &str = "https://dash.cloudflare.com/?to=/:account/realtime/turn";
/// Cloudflare's sign-up page
pub const SIGN_UP: &str = "https://dash.cloudflare.com/sign-up";

/// a Cloudflare TURN key: its ID ("Turn Token ID") and secret ("API Token")
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TurnKey { pub id: String, pub token: String }
impl TurnKey {
    /// from what the player pasted: spaces, quotes and line breaks around or inside are dropped
    pub fn new(id: &str, token: &str) -> Result<TurnKey, String> {
        let clean = |s: &str| s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect::<String>();
        let (id, token) = (clean(id), clean(token));
        if id.len() < 16 { return Err("paste the Turn Token ID (the shorter code) into the first box.".into()); }
        if token.len() < 16 { return Err("paste the API Token (the longer code) into the second box.".into()); }
        Ok(TurnKey { id, token })
    }
}

/// the key saved in this browser
pub fn saved() -> Option<TurnKey> { bba_web::persist::read(KEY).and_then(|s| serde_json::from_str(&s).ok()) }
pub fn save(k: &TurnKey) { bba_web::persist::write(KEY, &serde_json::to_string(k).unwrap_or_default()); }
pub fn forget() { bba_web::persist::remove(KEY); }

/// does Cloudflare accept this key? (Ok once it handed out credentials)
pub fn check(k: TurnKey) -> Task<Result<(), String>> {
    #[cfg(target_arch = "wasm32")]
    { let t = Task::new(); let t2 = t.clone(); wasm_bindgen_futures::spawn_local(async move { t2.set(ice(&k).await.map(|_| ())); }); t }
    #[cfg(not(target_arch = "wasm32"))]
    { let _ = k; Task::done(Err("the relay works in the browser build.".into())) }
}

/// relay credentials for one room (valid a day), merged with Cloudflare's STUN into one `ice` entry
#[cfg(target_arch = "wasm32")]
pub async fn ice(k: &TurnKey) -> Result<serde_json::Value, String> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    let w = web_sys::window().ok_or("no window")?;
    let init = web_sys::RequestInit::new();
    init.set_method("POST");
    let h = web_sys::Headers::new().map_err(|_| "headers")?;
    let _ = h.set("Authorization", &format!("Bearer {}", k.token));
    let _ = h.set("Content-Type", "application/json");
    init.set_headers(&h);
    init.set_body(&wasm_bindgen::JsValue::from_str(r#"{"ttl":86400}"#));
    let url = format!("https://rtc.live.cloudflare.com/v1/turn/keys/{}/credentials/generate-ice-servers", k.id);
    let r: web_sys::Response = JsFuture::from(w.fetch_with_str_and_init(&url, &init)).await
        .map_err(|_| "couldn't reach Cloudflare. check your internet connection.")?.dyn_into().map_err(|_| "fetch")?;
    match r.status() {
        200..=299 => {}
        401 | 403 => return Err("Cloudflare didn't accept the API Token. copy it again (or make a new key: Cloudflare shows the token only once).".into()),
        404 => return Err("Cloudflare doesn't know that Turn Token ID. copy it again from the TURN page.".into()),
        s => return Err(format!("Cloudflare answered {s}. try again in a minute.")),
    }
    let txt = JsFuture::from(r.text().map_err(|_| "body")?).await.ok().and_then(|t| t.as_string()).unwrap_or_default();
    merge(&txt).ok_or_else(|| "Cloudflare's answer had no relay in it. try again in a minute.".into())
}

#[cfg(any(target_arch = "wasm32", test))]
/// Cloudflare's `{ iceServers: [{urls}, {urls, username, credential}] }` as one entry: every URL, the relay's login
fn merge(json: &str) -> Option<serde_json::Value> {
    let j: serde_json::Value = serde_json::from_str(json).ok()?;
    let list = j.get("iceServers")?.as_array()?;
    let turn = list.iter().find(|s| s.get("credential").is_some_and(|c| c.is_string()))?;
    let urls: Vec<serde_json::Value> = list.iter().flat_map(|s| match s.get("urls") {
        Some(serde_json::Value::Array(v)) => v.clone(),
        Some(u @ serde_json::Value::String(_)) => vec![u.clone()],
        _ => vec![],
    }).collect();
    Some(serde_json::json!({ "urls": urls, "username": turn["username"], "credential": turn["credential"] }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pasted_keys_are_cleaned_and_checked() {
        assert_eq!(TurnKey::new(" \"0123456789abcdef0123\"\n", "tok-EN_0123456789abcdef "), Ok(TurnKey { id: "0123456789abcdef0123".into(), token: "tok-EN_0123456789abcdef".into() }));
        assert!(TurnKey::new("short", "0123456789abcdef0123").is_err());
        assert!(TurnKey::new("0123456789abcdef0123", "").is_err());
    }
    #[test]
    fn cloudflare_servers_merge_into_one_entry() {
        let j = r#"{"iceServers":[{"urls":["stun:stun.cloudflare.com:3478"]},{"urls":["turn:turn.cloudflare.com:3478?transport=udp","turns:turn.cloudflare.com:443?transport=tcp"],"username":"u","credential":"c"}]}"#;
        let m = merge(j).unwrap_or_default();
        assert_eq!(m["urls"].as_array().map(Vec::len), Some(3));
        assert_eq!((m["username"].as_str(), m["credential"].as_str()), (Some("u"), Some("c")));
        assert!(merge(r#"{"iceServers":[{"urls":["stun:x"]}]}"#).is_none());
    }
}
