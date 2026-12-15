//! Local Host Helper (`bba-host`): a tiny zero-account program the host downloads once from the BBA Arcade homepage
//! and double-clicks. It opens a free public Quick Tunnel and launches BBA Arcade with `?host=<domain>&k=<secret>`,
//! which saves the tunnel address in this browser for every arcade game.
//!
//! Guests need nothing: they type the host's 5-letter room code as usual, discover the host's tunnel over the public
//! MQTT room topic, and connect over standard `wss://` through port 443 (works on mobile data, hotspots and strict
//! firewalls where direct WebRTC fails).
use crate::rooms::Task;
use serde::{Deserialize, Serialize};

const KEY: &str = "bba_host_helper";

/// Saved Host Helper connection info in this browser (`url` is `https://...trycloudflare.com` or `http://127.0.0.1:...`)
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct HelperConfig {
    pub url: String,
    pub key: String,
}

/// Where the player downloads the Host Helper (the arcade homepage's download section)
pub fn download_url() -> String {
    let home = bba_web::home_url();
    if home.contains('#') { home } else { format!("{home}#host-helper") }
}

/// The Host Helper saved in this browser
pub fn saved() -> Option<HelperConfig> {
    bba_web::persist::read(KEY).and_then(|s| serde_json::from_str(&s).ok())
}
pub fn save(c: &HelperConfig) {
    bba_web::persist::write(KEY, &serde_json::to_string(c).unwrap_or_default());
}
pub fn forget() {
    bba_web::persist::remove(KEY);
}

/// Normalize a host/URL fragment (`abc.trycloudflare.com`, `https://abc.trycloudflare.com/`, `http://127.0.0.1:47890`)
pub fn normalize_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    let full = if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        trimmed.to_string()
    } else if trimmed.starts_with("127.0.0.1") || trimmed.starts_with("localhost") {
        format!("http://{trimmed}")
    } else {
        format!("https://{trimmed}")
    };
    let rest = full.strip_prefix("https://").or_else(|| {
        let r = full.strip_prefix("http://")?;
        (r.starts_with("127.0.0.1") || r.starts_with("localhost")).then_some(r)
    })?;
    let host = rest.split('/').next().unwrap_or("");
    if host.is_empty() || host.contains(char::is_whitespace) || !host.contains('.') && !host.starts_with("localhost") {
        return None;
    }
    Some(full)
}

/// Parse a Host Helper link or readiness line pasted by the user:
/// - `https://mahmoodkhalil57.github.io/bba-arcade/?host=abc.trycloudflare.com&k=0123abcd`
/// - `host=abc.trycloudflare.com&k=0123abcd`
/// - `READY https://abc.trycloudflare.com key=0123abcd`
pub fn parse_link(text: &str) -> Option<HelperConfig> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    // 1. Query string form (`?host=...&k=...` or `host=...&k=...`)
    if let Some(q) = t.split_once("host=").map(|(_, after)| format!("host={after}")) {
        let q = q.split_whitespace().next().unwrap_or(&q);
        let q = q.split('#').next().unwrap_or(q);
        let (mut host, mut key) = (None, None);
        for kv in q.split('&') {
            if let Some((k, v)) = kv.split_once('=') {
                match k {
                    "host" => host = Some(percent_decode(v)),
                    "k" | "key" => key = Some(percent_decode(v)),
                    _ => {}
                }
            }
        }
        if let (Some(h), Some(k)) = (host, key)
            && let Some(url) = normalize_url(&h)
            && valid_key(&k)
        {
            return Some(HelperConfig { url, key: k });
        }
    }
    // 2. Console output form (`READY https://... key=...` or `https://... key=...`)
    let mut url = None;
    let mut key = None;
    for tok in t.split_whitespace() {
        if let Some(k) = tok.strip_prefix("key=").or_else(|| tok.strip_prefix("k=")) {
            if valid_key(k) {
                key = Some(k.to_string());
            }
        } else if (tok.starts_with("https://") || tok.starts_with("http://127.0.0.1") || tok.starts_with("http://localhost"))
            && !tok.contains("?host=")
            && let Some(u) = normalize_url(tok)
        {
            url = Some(u);
        }
    }
    Some(HelperConfig { url: url?, key: key? })
}

fn valid_key(k: &str) -> bool {
    (4..=128).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let (Some(hi), Some(lo)) = (hex_val(b[i + 1]), hex_val(b[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// Convert an HTTP(S) base URL + path/query into a WS(S) URL.
pub fn ws_url(base: &str, path_and_query: &str) -> String {
    let base = base.trim_end_matches('/');
    let ws = if let Some(rest) = base.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = base.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        format!("wss://{base}")
    };
    format!("{ws}{path_and_query}")
}

/// Check whether a Host Helper at `cfg.url` is reachable right now.
pub fn check(cfg: HelperConfig) -> Task<Result<HelperConfig, String>> {
    #[cfg(target_arch = "wasm32")]
    {
        let t = Task::new();
        let t2 = t.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let res = if alive(&cfg.url, 4000).await {
                Ok(cfg)
            } else {
                Err("Host Helper isn't running right now. Double-click bba-host first.".into())
            };
            t2.set(res);
        });
        t
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = cfg;
        Task::done(Err("Host Helper runs in the browser build.".into()))
    }
}

/// Check the currently saved Host Helper (Ok(None) if none saved, Ok(Some) if running, Err if saved but not running).
pub fn check_saved() -> Task<Result<Option<HelperConfig>, String>> {
    let Some(cfg) = saved() else {
        return Task::done(Ok(None));
    };
    #[cfg(target_arch = "wasm32")]
    {
        let t = Task::new();
        let t2 = t.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let res = if alive(&cfg.url, 3000).await {
                Ok(Some(cfg))
            } else {
                Err("Host Helper isn't running right now. Double-click bba-host to reconnect.".into())
            };
            t2.set(res);
        });
        t
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = cfg;
        Task::done(Ok(None))
    }
}

/// Ping `{base}/status` with a timeout; true iff the helper answers `{"ok":true,...}`.
#[cfg(target_arch = "wasm32")]
pub async fn alive(base: &str, timeout_ms: i32) -> bool {
    use futures::FutureExt;
    let url = format!("{}/status", base.trim_end_matches('/'));
    let mut timer = Box::pin(sleep(timeout_ms).fuse());
    let mut req = Box::pin(fetch_json(&url).fuse());
    let got = futures::select! {
        r = req => r,
        _ = timer => None,
    };
    got.and_then(|v| v.get("ok").and_then(serde_json::Value::as_bool))
        .unwrap_or(false)
}

#[cfg(target_arch = "wasm32")]
pub async fn room_live(base: &str, code: &str, timeout_ms: i32) -> bool {
    use futures::FutureExt;
    let url = format!("{}/room/{}/status", base.trim_end_matches('/'), code.to_uppercase());
    let mut timer = Box::pin(sleep(timeout_ms).fuse());
    let mut req = Box::pin(fetch_json(&url).fuse());
    let got = futures::select! {
        r = req => r,
        _ = timer => None,
    };
    got.and_then(|v| v.get("host").and_then(serde_json::Value::as_bool))
        .unwrap_or(false)
}

#[cfg(target_arch = "wasm32")]
async fn fetch_json(url: &str) -> Option<serde_json::Value> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    let w = web_sys::window()?;
    let r: web_sys::Response = JsFuture::from(w.fetch_with_str(url)).await.ok()?.dyn_into().ok()?;
    if !r.ok() {
        return None;
    }
    let txt = JsFuture::from(r.text().ok()?).await.ok()?.as_string()?;
    serde_json::from_str(&txt).ok()
}

#[cfg(target_arch = "wasm32")]
async fn sleep(ms: i32) {
    let p = js_sys::Promise::new(&mut |res, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&res, ms);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(p).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_helper_links_and_lines() {
        assert_eq!(
            parse_link("https://mahmoodkhalil57.github.io/bba-arcade/?host=sunny-beaver.trycloudflare.com&k=abcd1234ef56"),
            Some(HelperConfig { url: "https://sunny-beaver.trycloudflare.com".into(), key: "abcd1234ef56".into() })
        );
        assert_eq!(
            parse_link("READY http://127.0.0.1:47890 key=sec9999"),
            Some(HelperConfig { url: "http://127.0.0.1:47890".into(), key: "sec9999".into() })
        );
        assert_eq!(
            parse_link("host=http%3A%2F%2F127.0.0.1%3A9000&k=testkey1"),
            Some(HelperConfig { url: "http://127.0.0.1:9000".into(), key: "testkey1".into() })
        );
        assert_eq!(parse_link("not a link"), None);
        assert_eq!(parse_link("http://evil.example.com/?host=http://evil.example.com&k=abcd"), None);
    }

    #[test]
    fn converts_http_to_ws_urls() {
        assert_eq!(
            ws_url("https://a.trycloudflare.com/", "/room/ABCD?role=guest"),
            "wss://a.trycloudflare.com/room/ABCD?role=guest"
        );
        assert_eq!(
            ws_url("http://127.0.0.1:47890", "/room/ABCD?role=host&k=1"),
            "ws://127.0.0.1:47890/room/ABCD?role=host&k=1"
        );
    }
}
