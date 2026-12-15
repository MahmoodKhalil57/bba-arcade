//! A TURN relay on the host's own Cloudflare account, for networks where browsers can't reach each other directly
//! (phone networks, strict routers). No server of ours: the host pastes a Cloudflare TURN key once (the settings'
//! Online tab), it stays in this browser, and every room they host asks Cloudflare for short-lived relay credentials
//! straight from the page. Only the host needs one: a guest on any network can reach the host's relay address.
//!
//! - [`codes`]: pick the key's two codes out of whatever was pasted (one at a time, both, or with text around them).
//! - [`check`]: find which code is which by asking Cloudflare, a background [`Task`]; [`save`] the key it returns.
//! - [`saved`] / [`forget`]: the key in this browser ([`bba_web::persist`]).
//! - [`ice`] (browser only): credentials for a room, as a [`crate::JoinArg`]'s `ice`.
use crate::rooms::Task;
use serde::{Deserialize, Serialize};

const KEY: &str = "bba_turn";
/// where a key is made: the Cloudflare dashboard's TURN page (Cloudflare asks to sign in or sign up first)
pub const DASHBOARD: &str = "https://dash.cloudflare.com/?to=/:account/realtime/turn";

/// a Cloudflare TURN key: its ID ("Turn Token ID") and secret ("API Token")
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TurnKey { pub id: String, pub token: String }

/// the long letter-and-digit runs in pasted text: the codes Cloudflare shows (and nothing like words or URLs)
pub fn codes(text: &str) -> Vec<String> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .filter(|w| w.len() >= 20 && w.chars().any(|c| c.is_ascii_digit()) && w.chars().any(|c| c.is_ascii_alphabetic()))
        .map(String::from).collect()
}
/// the two ways two codes can be a key, likelier first (the ID is the shorter one)
fn orders(a: &str, b: &str) -> [TurnKey; 2] {
    let (id, token) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    [TurnKey { id: id.into(), token: token.into() }, TurnKey { id: token.into(), token: id.into() }]
}

/// the key saved in this browser
pub fn saved() -> Option<TurnKey> { bba_web::persist::read(KEY).and_then(|s| serde_json::from_str(&s).ok()) }
pub fn save(k: &TurnKey) { bba_web::persist::write(KEY, &serde_json::to_string(k).unwrap_or_default()); }
pub fn forget() { bba_web::persist::remove(KEY); }

/// which of two codes is the ID and which the token: the key Cloudflare accepts
pub fn check(a: String, b: String) -> Task<Result<TurnKey, String>> {
    #[cfg(target_arch = "wasm32")]
    {
        let t = Task::new(); let t2 = t.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let mut last = Err(String::new());
            for k in orders(&a, &b) {
                last = ice(&k).await.map(|_| k);
                if !last.as_ref().is_err_and(|e| e.starts_with(REJECTED)) { break; }
            }
            t2.set(last);
        });
        t
    }
    #[cfg(not(target_arch = "wasm32"))]
    { let _ = orders(&a, &b); Task::done(Err("the relay works in the browser build.".into())) }
}
/// how a wrong key's error starts (so [`check`] tries the codes the other way round)
pub const REJECTED: &str = "those codes didn't work";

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
        .map_err(|_| "can't reach Cloudflare. check your connection and paste again.")?.dyn_into().map_err(|_| "fetch")?;
    match r.status() {
        200..=299 => {}
        400..=404 => return Err(format!("{REJECTED}. create a new key and paste its two codes.")),
        _ => return Err("Cloudflare is busy. paste again in a minute.".into()),
    }
    let txt = JsFuture::from(r.text().map_err(|_| "body")?).await.ok().and_then(|t| t.as_string()).unwrap_or_default();
    merge(&txt).ok_or_else(|| "Cloudflare is busy. paste again in a minute.".into())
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
    fn codes_are_found_in_whatever_was_pasted() {
        let (id, tok) = ("0123456789abcdef0123456789abcdef", "f00d".repeat(16));
        assert_eq!(codes(&format!("  \"{id}\"\n")), vec![id.to_string()]);
        // a whole dialog or a curl example: the codes, not the words or the URL's parts
        let dialog = format!("Turn Token ID\n{id}\nAPI Token\n{tok}\ncurl https://rtc.live.cloudflare.com/v1/turn/keys/{id}/credentials/generate-ice-servers");
        assert_eq!(codes(&dialog), vec![id.to_string(), tok.clone(), id.to_string()]);
        assert!(codes("generate-ice-servers transport=udp").is_empty());
        assert_eq!(orders(&tok, id)[0], TurnKey { id: id.into(), token: tok.clone() });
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
