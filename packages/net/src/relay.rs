//! Co-op handshakes over public MQTT brokers, so co-op needs no server of our own.
//!
//! Browsers can't open a WebRTC connection until they've swapped a few handshake messages (offer, answer, ICE
//! candidates). This module carries those messages over free public MQTT-over-WebSocket brokers; game traffic then
//! flows browser to browser as usual. It plugs into matchbox as a custom [`Signaller`], so the rest of `bba-net`
//! doesn't care which handshake path is in use. Deploy `packages/signal-worker` and set `"signal"` in `arcade.json`
//! to switch to the Cloudflare server instead (TURN, and later public room lists).
//!
//! - Every peer connects to all brokers at once, publishes to all of them and drops duplicates, so one broker being
//!   down or slow doesn't matter as long as both players reach one in common.
//! - Topics: `bba-arcade/1/<room>/h` is the host's door (guests knock there), `bba-arcade/1/<room>/<peer id>` is each
//!   peer's inbox. `<room>` is a hash of the page (host + path) and the room code.
//!   `bba-arcade/1/<room>/x` carries `left` notices.
//! - Messages are JSON `{k: unique id, f: sender id, t: kind, d: data}`; kinds: `ping`/`here` (are you there?),
//!   `join`/`welcome` (a guest asks in; the host then makes the WebRTC offer), `sig` (a matchbox signal), `left`.
//! - Leaving: each broker connection registers a `left` notice as its MQTT "last will", which the broker publishes
//!   the moment the connection drops (a closed tab, a crash). A broker hiccup drops connections too, so the other
//!   side pings the peer before believing it: no answer within ~5 s means gone (matchbox `PeerLeft`).
//!
//! Anyone who subscribes to these public topics can read the handshakes (they contain the players' IP addresses,
//! as any WebRTC handshake does). Game traffic itself is encrypted peer to peer (DTLS).
use std::cell::{Cell, RefCell};
use std::collections::{HashSet, VecDeque};
use std::rc::{Rc, Weak};

use futures::channel::mpsc;
use futures::{FutureExt, StreamExt};
use matchbox_socket::async_trait::async_trait;
use matchbox_socket::{PeerEvent, PeerId, PeerRequest, Signaller, SignallerBuilder, SignalingError};
use serde_json::{json, Value};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{BinaryType, MessageEvent, WebSocket};

/// public MQTT-over-WebSocket brokers (free, no account). `window.BBA_RELAYS` (from `arcade.json` `"relays"`) overrides.
pub const BROKERS: &[&str] = &["wss://broker.emqx.io:8084/mqtt", "wss://broker.hivemq.com:8884/mqtt"];

fn brokers() -> Vec<String> {
    let cfg = web_sys::window().and_then(|w| js_sys::Reflect::get(&w, &"BBA_RELAYS".into()).ok())
        .filter(js_sys::Array::is_array)
        .map(|v| js_sys::Array::from(&v).iter().filter_map(|x| x.as_string()).filter(|s| !s.is_empty()).collect::<Vec<_>>())
        .unwrap_or_default();
    if cfg.is_empty() { BROKERS.iter().map(|s| s.to_string()).collect() } else { cfg }
}

fn rand_hex(n: usize) -> String { (0..n).map(|_| char::from_digit((js_sys::Math::random() * 16.0) as u32 % 16, 16).unwrap_or('0')).collect() }
/// a UUID-shaped id (matchbox peer ids are UUIDs)
fn new_id() -> String { format!("{}-{}-4{}-8{}-{}", rand_hex(8), rand_hex(4), rand_hex(3), rand_hex(3), rand_hex(12)) }
fn peer_id(s: &str) -> Option<PeerId> { serde_json::from_value(Value::String(s.into())).ok() }

/// the room's topic prefix: same host + same game + same code = same room
/// (uses `window.BBA_GAME` from host.html so `/dam/` and `/bba-arcade/games/dam/` share rooms)
fn room_topic(code: &str) -> String {
    let w = web_sys::window();
    let loc = w.as_ref().map(|w| w.location());
    let host = loc.as_ref().and_then(|l| l.host().ok()).unwrap_or_default();
    let game = w.as_ref()
        .and_then(|w| js_sys::Reflect::get(w, &"BBA_GAME".into()).ok())
        .and_then(|v| v.as_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            loc.as_ref()
                .and_then(|l| l.pathname().ok())
                .unwrap_or_default()
                .trim_end_matches("index.html")
                .trim_end_matches('/')
                .to_string()
        });
    let mut h: u64 = 0xcbf2_9ce4_8422_2325; // FNV-1a
    for b in format!("{host}/{game}:{}", code.to_uppercase()).bytes() { h ^= b as u64; h = h.wrapping_mul(0x0100_0000_01b3); }
    format!("bba-arcade/1/{h:016x}")
}

async fn sleep(ms: i32) {
    let p = js_sys::Promise::new(&mut |res, _| {
        if let Some(w) = web_sys::window() { let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&res, ms); }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(p).await;
}

// ------------------------------------------------------------------ MQTT 3.1.1, only what we need
// CONNECT, SUBSCRIBE, PUBLISH at QoS 0, PINGREQ; we read CONNACK and PUBLISH and ignore the rest.
fn mstr(s: &str) -> Vec<u8> { let b = s.as_bytes(); let mut v = vec![(b.len() >> 8) as u8, b.len() as u8]; v.extend_from_slice(b); v }
fn packet(h: u8, body: Vec<u8>) -> Vec<u8> {
    let mut v = vec![h];
    let mut n = body.len();
    loop { let mut d = (n % 128) as u8; n /= 128; if n > 0 { d |= 128; } v.push(d); if n == 0 { break; } }
    v.extend(body); v
}
const KEEPALIVE_S: u16 = 120;
/// clean session; with a will (topic, message): QoS 0, not retained
fn connect_pkt(client: &str, will: Option<(&str, &str)>) -> Vec<u8> {
    let flags = if will.is_some() { 0x06 } else { 0x02 };
    let mut b = mstr("MQTT"); b.extend([4, flags, (KEEPALIVE_S >> 8) as u8, KEEPALIVE_S as u8]); b.extend(mstr(client));
    if let Some((t, m)) = will { b.extend(mstr(t)); b.extend(mstr(m)); }
    packet(0x10, b)
}
fn subscribe_pkt(pid: u16, topic: &str) -> Vec<u8> { let mut b = vec![(pid >> 8) as u8, pid as u8]; b.extend(mstr(topic)); b.push(0); packet(0x82, b) }
fn publish_pkt(topic: &str, payload: &str) -> Vec<u8> { let mut b = mstr(topic); b.extend_from_slice(payload.as_bytes()); packet(0x30, b) }
const PINGREQ: [u8; 2] = [0xC0, 0];

/// split complete packets off the front of `buf`: (first byte, body)
fn take_packets(buf: &mut Vec<u8>) -> Vec<(u8, Vec<u8>)> {
    let mut out = vec![];
    loop {
        let (mut len, mut mul, mut i) = (0usize, 1usize, 1usize);
        let complete = loop {
            let Some(&d) = buf.get(i) else { break false; };
            len += (d & 127) as usize * mul; mul *= 128; i += 1;
            if d & 128 == 0 { break true; }
            if i > 4 { buf.clear(); return out; } // malformed
        };
        if !complete || buf.len() < i + len { return out; }
        let body = buf[i..i + len].to_vec();
        out.push((buf[0], body));
        buf.drain(..i + len);
    }
}

// ------------------------------------------------------------------ connections to all brokers
struct Shared {
    links: Vec<(usize, WebSocket)>,
    subs: Vec<String>,
    pid: u16,
    tx: mpsc::UnboundedSender<(String, String)>,
    alive: bool,
    up: u32,
    failed: u32,
    /// (topic, sender id) of the `left` notice each connection registers as its last will
    will: Option<(String, String)>,
}
impl Shared {
    fn next_pid(&mut self) -> u16 { self.pid = self.pid.wrapping_add(1).max(1); self.pid }
}

/// one connection per broker; reconnects on its own while the relay is alive
fn open_link(sh: &Rc<RefCell<Shared>>, i: usize, url: String) {
    let Ok(ws) = WebSocket::new_with_str(&url, "mqtt") else { sh.borrow_mut().failed += 1; return; };
    ws.set_binary_type(BinaryType::Arraybuffer);
    let client = format!("bba{}", rand_hex(16));
    let was_up = Rc::new(Cell::new(false));

    // a fresh message id per connection, so a later real exit isn't mistaken for a duplicate of an earlier hiccup
    let will = sh.borrow().will.as_ref().map(|(t, me)| (t.clone(), json!({ "k": rand_hex(16), "f": me, "t": "left" }).to_string()));
    let w2 = ws.clone();
    let onopen = Closure::<dyn FnMut()>::new(move || { let _ = w2.send_with_u8_array(&connect_pkt(&client, will.as_ref().map(|(t, m)| (t.as_str(), m.as_str())))); });
    ws.set_onopen(Some(onopen.as_ref().unchecked_ref()));
    onopen.forget();

    let (weak, w2, up2, buf) = (Rc::downgrade(sh), ws.clone(), was_up.clone(), RefCell::new(Vec::<u8>::new()));
    let onmsg = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
        let Some(sh) = weak.upgrade() else { return; };
        let Ok(ab) = e.data().dyn_into::<js_sys::ArrayBuffer>() else { return; };
        buf.borrow_mut().extend(js_sys::Uint8Array::new(&ab).to_vec());
        let pkts = take_packets(&mut buf.borrow_mut());
        for (h, body) in pkts {
            match h >> 4 {
                2 if body.get(1) == Some(&0) => {
                    let mut s = sh.borrow_mut();
                    up2.set(true); s.up += 1;
                    s.links.push((i, w2.clone()));
                    let subs = s.subs.clone();
                    for t in subs { let pid = s.next_pid(); let _ = w2.send_with_u8_array(&subscribe_pkt(pid, &t)); }
                }
                3 if body.len() >= 2 => {
                    let tl = ((body[0] as usize) << 8) | body[1] as usize;
                    let qos = (h >> 1) & 3;
                    let start = 2 + tl + if qos > 0 { 2 } else { 0 };
                    if body.len() < start { continue; }
                    let topic = String::from_utf8_lossy(&body[2..2 + tl]).into_owned();
                    let payload = String::from_utf8_lossy(&body[start..]).into_owned();
                    let _ = sh.borrow().tx.unbounded_send((topic, payload));
                }
                _ => {}
            }
        }
    });
    ws.set_onmessage(Some(onmsg.as_ref().unchecked_ref()));
    onmsg.forget();

    let weak = Rc::downgrade(sh);
    let onclose = Closure::<dyn FnMut()>::new(move || {
        let Some(sh) = weak.upgrade() else { return; };
        let mut s = sh.borrow_mut();
        s.links.retain(|(j, _)| *j != i);
        if !was_up.get() { s.failed += 1; return; } // never connected: give up on this broker
        if s.up > 0 { s.up -= 1; }
        if !s.alive { return; }
        drop(s);
        let (weak, url) = (Rc::downgrade(&sh), url.clone());
        wasm_bindgen_futures::spawn_local(async move {
            sleep(1000).await;
            if let Some(sh) = weak.upgrade() && sh.borrow().alive { bevy::log::info!("relay: reconnecting to {url}"); open_link(&sh, i, url); }
        });
    });
    ws.set_onclose(Some(onclose.as_ref().unchecked_ref()));
    onclose.forget();
}

fn keepalive(weak: Weak<RefCell<Shared>>) {
    wasm_bindgen_futures::spawn_local(async move {
        loop {
            sleep(20_000).await;
            let Some(sh) = weak.upgrade() else { return; };
            let s = sh.borrow();
            if !s.alive { return; }
            for (_, ws) in &s.links { let _ = ws.send_with_u8_array(&PINGREQ); }
        }
    });
}

/// a set of broker connections with a shared inbox
struct Relay { sh: Rc<RefCell<Shared>>, rx: mpsc::UnboundedReceiver<(String, String)> }
impl Relay {
    /// connect to every broker; ready once one is up and the others had a moment to catch up
    async fn connect(will: Option<(String, String)>) -> Result<Relay, String> {
        let urls = brokers();
        let (tx, rx) = mpsc::unbounded();
        let sh = Rc::new(RefCell::new(Shared { links: vec![], subs: vec![], pid: 0, tx, alive: true, up: 0, failed: 0, will }));
        for (i, u) in urls.iter().enumerate() { open_link(&sh, i, u.clone()); }
        keepalive(Rc::downgrade(&sh));
        let n = urls.len() as u32;
        let (mut t, mut first_up) = (0, None);
        loop {
            let (up, failed) = { let s = sh.borrow(); (s.up, s.failed) };
            if up > 0 && first_up.is_none() { first_up = Some(t); }
            if up >= n || (up > 0 && up + failed >= n) || first_up.is_some_and(|f| t - f >= 1500) { break; }
            if failed >= n || t >= 10_000 { sh.borrow_mut().alive = false; return Err("can't reach the co-op relay right now.".into()); }
            sleep(50).await; t += 50;
        }
        Ok(Relay { sh, rx })
    }
    fn subscribe(&self, topic: &str) {
        let mut s = self.sh.borrow_mut();
        s.subs.push(topic.into());
        let links: Vec<WebSocket> = s.links.iter().map(|(_, w)| w.clone()).collect();
        for w in links { let pid = s.next_pid(); let _ = w.send_with_u8_array(&subscribe_pkt(pid, topic)); }
    }
}
impl Drop for Relay {
    fn drop(&mut self) {
        let mut s = self.sh.borrow_mut();
        s.alive = false;
        for (_, w) in s.links.drain(..) { let _ = w.close(); }
    }
}

fn publish(sh: &Rc<RefCell<Shared>>, topic: &str, payload: &str) {
    let p = publish_pkt(topic, payload);
    for (_, w) in &sh.borrow().links { let _ = w.send_with_u8_array(&p); }
}

// ------------------------------------------------------------------ a room on the relay
struct Msg { f: String, t: String, d: Value }

/// one peer's end of a room: its id, its inbox, and duplicate filtering
struct Hub { relay: Relay, room: String, me: String, host: bool, seen: HashSet<String>, order: VecDeque<String> }
impl Hub {
    async fn open(code: &str, host: bool) -> Result<Hub, String> {
        let (room, me) = (room_topic(code), new_id());
        let relay = Relay::connect(Some((format!("{room}/x"), me.clone()))).await?;
        relay.subscribe(&format!("{room}/{me}"));
        relay.subscribe(&format!("{room}/x"));
        if host { relay.subscribe(&format!("{room}/h")); }
        Ok(Hub { relay, room, me, host, seen: HashSet::new(), order: VecDeque::new() })
    }
    /// to a peer's inbox, or (None) to the host's door
    fn send(&self, to: Option<&str>, t: &str, d: Value) { send_raw(&self.relay.sh, &self.room, &self.me, to, t, d) }
    fn accept(&mut self, topic: &str, payload: &str) -> Option<Msg> {
        if !topic.starts_with(&self.room) { return None; }
        let v: Value = serde_json::from_str(payload).ok()?;
        let k = v.get("k")?.as_str()?.to_string();
        let f = v.get("f")?.as_str()?.to_string();
        if f == self.me || !self.seen.insert(k.clone()) { return None; }
        self.order.push_back(k);
        if self.order.len() > 512 && let Some(old) = self.order.pop_front() { self.seen.remove(&old); }
        Some(Msg { f, t: v.get("t")?.as_str()?.to_string(), d: v.get("d").cloned().unwrap_or(Value::Null) })
    }
    async fn next(&mut self) -> Option<Msg> {
        loop {
            let (topic, payload) = self.relay.rx.next().await?;
            if let Some(m) = self.accept(&topic, &payload) { return Some(m); }
        }
    }
    /// the next message within `ms`
    async fn next_for(&mut self, ms: i32) -> Option<Msg> {
        let mut timer = Box::pin(sleep(ms).fuse());
        loop {
            let got = { let mut nx = self.relay.rx.next().fuse(); futures::select! { m = nx => m, _ = timer => return None } };
            let (topic, payload) = got?;
            if let Some(m) = self.accept(&topic, &payload) { return Some(m); }
        }
    }
}
fn send_raw(sh: &Rc<RefCell<Shared>>, room: &str, me: &str, to: Option<&str>, t: &str, d: Value) {
    let topic = match to { Some(p) => format!("{room}/{p}"), None => format!("{room}/h") };
    publish(sh, &topic, &json!({ "k": rand_hex(16), "f": me, "t": t, "d": d }).to_string());
}

// rooms::host / rooms::join connect first (to report errors in the menu); the signaller then takes that connection
thread_local! {
    static READY: RefCell<Option<(String, bool, Hub)>> = const { RefCell::new(None) };
    static BEACON: RefCell<Option<futures::channel::oneshot::Sender<()>>> = const { RefCell::new(None) };
}
fn stash(code: &str, hub: Hub) { READY.with(|r| *r.borrow_mut() = Some((code.to_uppercase(), hub.host, hub))); }
fn take(code: &str, host: bool) -> Option<Hub> {
    READY.with(|r| {
        let mut r = r.borrow_mut();
        if r.as_ref().is_some_and(|(c, h, _)| *c == code.to_uppercase() && *h == host) { r.take().map(|(_, _, hub)| hub) } else { None }
    })
}

/// Stop answering room-code pings for any previous Host Helper room.
pub fn stop_beacon() {
    BEACON.with(|b| { if let Some(tx) = b.borrow_mut().take() { let _ = tx.send(()); } });
}

/// What a room-code lookup found on the public MQTT brokers.
pub enum JoinFound { None, WebRtc, Tunnel(String) }

/// is someone hosting this room? asks `tries` times, 800 ms apart
async fn find_host(hub: &mut Hub, tries: u32) -> JoinFound {
    for _ in 0..tries {
        hub.send(None, "ping", Value::Null);
        let mut left = 800;
        while left > 0 {
            let t0 = js_sys::Date::now();
            match hub.next_for(left).await {
                Some(m) if m.t == "here" => {
                    if let Some(raw) = m.d.get("tunnel").and_then(Value::as_str)
                        && let Some(url) = crate::helper::normalize_url(raw)
                    {
                        return JoinFound::Tunnel(url);
                    }
                    return JoinFound::WebRtc;
                }
                Some(_) => {}
                None => break,
            }
            left -= (js_sys::Date::now() - t0) as i32;
        }
    }
    JoinFound::None
}

/// open `code` as its host; errors if no broker is reachable or someone already hosts it
pub async fn host(code: &str) -> Result<(), String> {
    stop_beacon();
    let mut hub = Hub::open(code, false).await?;
    // codes are random, so a clash is rare: a short check is enough
    if !matches!(find_host(&mut hub, 2).await, JoinFound::None) { return Err("taken".into()); }
    hub.relay.subscribe(&format!("{}/h", hub.room));
    hub.host = true;
    stash(code, hub);
    Ok(())
}

/// Announce a Host Helper room code on MQTT so guests typing the 5-letter code automatically discover `tunnel_url`.
pub async fn host_tunnel(code: &str, tunnel_url: &str) -> Result<(), String> {
    stop_beacon();
    let mut hub = Hub::open(code, false).await?;
    if !matches!(find_host(&mut hub, 2).await, JoinFound::None) { return Err("taken".into()); }
    hub.relay.subscribe(&format!("{}/h", hub.room));
    hub.host = true;
    let (tx, rx) = futures::channel::oneshot::channel::<()>();
    BEACON.with(|b| *b.borrow_mut() = Some(tx));
    let url = tunnel_url.to_string();
    wasm_bindgen_futures::spawn_local(async move {
        let mut stop = rx.fuse();
        loop {
            let msg = {
                let mut nx = Box::pin(hub.next().fuse());
                futures::select! {
                    _ = stop => break,
                    m = nx => m,
                }
            };
            let Some(m) = msg else { break; };
            if m.t == "ping" {
                hub.send(Some(&m.f), "here", json!({ "tunnel": url }));
            }
        }
    });
    Ok(())
}

/// connect as a guest of `code`; returns whether the host is using WebRTC, a Host Helper tunnel, or isn't there
pub async fn join(code: &str) -> Result<JoinFound, String> {
    let mut hub = Hub::open(code, false).await?;
    match find_host(&mut hub, 4).await {
        JoinFound::WebRtc => { stash(code, hub); Ok(JoinFound::WebRtc) }
        other => Ok(other),
    }
}

/// the room URL for [`Builder`]: `relay:CODE?role=host|guest`
pub fn url(code: &str, host: bool) -> String { format!("relay:{}?role={}", code.to_uppercase(), if host { "host" } else { "guest" }) }

// ------------------------------------------------------------------ the matchbox side
/// builds a [`RelaySignaller`] for a `relay:` room URL
#[derive(Debug, Default)]
pub struct Builder;

#[async_trait(?Send)]
impl SignallerBuilder for Builder {
    async fn new_signaller(&self, _attempts: Option<u16>, room_url: String) -> Result<Box<dyn Signaller>, SignalingError> {
        let rest = room_url.strip_prefix("relay:").unwrap_or(&room_url);
        let (code, q) = rest.split_once('?').unwrap_or((rest, ""));
        let host = q.contains("role=host");
        let hub = match take(code, host) { Some(h) => h, None => Hub::open(code, host).await.map_err(|_| SignalingError::StreamExhausted)? };
        Ok(Box::new(RelaySignaller(Inner { hub, assigned: false, known: HashSet::new(), host_id: None, welcomed: Rc::new(Cell::new(false)), doubt: vec![] })))
    }
}

/// `known`: the host's guests; `host_id`: a guest's host (the first peer to answer its knock)
/// `doubt`: peers whose connection dropped, being pinged: (id, when to act, pings sent)
struct Inner { hub: Hub, assigned: bool, known: HashSet<String>, host_id: Option<String>, welcomed: Rc<Cell<bool>>, doubt: Vec<(String, f64, u8)> }
/// matchbox signalling over the relay. The host is told about each guest (NewPeer) and makes the offer; guests only
/// ever talk to the host (star topology, like the arcade's signal worker).
pub struct RelaySignaller(Inner);
// SAFETY: matchbox requires Send + Sync, but wasm32 runs this on a single thread and the value never leaves it.
#[allow(unsafe_code)]
unsafe impl Send for RelaySignaller {}
#[allow(unsafe_code)]
unsafe impl Sync for RelaySignaller {}

#[async_trait(?Send)]
impl Signaller for RelaySignaller {
    async fn send(&mut self, request: PeerRequest) -> Result<(), SignalingError> {
        let s = &self.0;
        match request {
            PeerRequest::Signal { receiver, data } => s.hub.send(Some(&receiver.to_string()), "sig", serde_json::to_value(data).unwrap_or(Value::Null)),
            PeerRequest::KeepAlive => {}
        }
        Ok(())
    }

    async fn next_message(&mut self) -> Result<PeerEvent, SignalingError> {
        let s = &mut self.0;
        if !s.assigned {
            s.assigned = true;
            if !s.hub.host {
                // knock until the host answers (messages can be lost while a broker reconnects)
                let (sh, room, me, welcomed) = (Rc::downgrade(&s.hub.relay.sh), s.hub.room.clone(), s.hub.me.clone(), s.welcomed.clone());
                wasm_bindgen_futures::spawn_local(async move {
                    for _ in 0..20 {
                        if welcomed.get() { return; }
                        let Some(sh) = sh.upgrade() else { return; };
                        send_raw(&sh, &room, &me, None, "join", Value::Null);
                        drop(sh);
                        sleep(1500).await;
                    }
                });
            }
            return peer_id(&s.hub.me).map(PeerEvent::IdAssigned).ok_or(SignalingError::UnknownFormat);
        }
        loop {
            // peers in doubt: ping once more after 2 s, give up 3 s after that
            let now = js_sys::Date::now();
            if let Some(i) = s.doubt.iter().position(|d| d.1 <= now) {
                let (id, _, pings) = s.doubt[i].clone();
                if pings < 2 { s.hub.send(Some(&id), "ping", Value::Null); s.doubt[i] = (id, now + 3000.0, pings + 1); continue; }
                s.doubt.remove(i);
                s.known.remove(&id);
                if let Some(p) = peer_id(&id) { return Ok(PeerEvent::PeerLeft(p)); }
                continue;
            }
            let m = match s.doubt.iter().map(|d| d.1).reduce(f64::min) {
                Some(t) => match s.hub.next_for((t - now).max(1.0) as i32).await { Some(m) => m, None => continue },
                None => match s.hub.next().await { Some(m) => m, None => return Err(SignalingError::StreamExhausted) },
            };
            match (s.hub.host, m.t.as_str()) {
                (_, "ping") => s.hub.send(Some(&m.f), "here", Value::Null),
                (_, "here") => s.doubt.retain(|d| d.0 != m.f),
                (_, "left") => {
                    let mine = if s.hub.host { s.known.contains(&m.f) } else { s.host_id.as_deref() == Some(m.f.as_str()) };
                    if mine && !s.doubt.iter().any(|d| d.0 == m.f) { s.hub.send(Some(&m.f), "ping", Value::Null); s.doubt.push((m.f, now + 2000.0, 1)); }
                }
                (true, "join") => {
                    s.hub.send(Some(&m.f), "welcome", Value::Null);
                    if s.known.insert(m.f.clone()) && let Some(p) = peer_id(&m.f) { return Ok(PeerEvent::NewPeer(p)); }
                }
                (false, "welcome") => { s.host_id.get_or_insert(m.f); s.welcomed.set(true); }
                (_, "sig") => {
                    // the host takes signals from guests it let in; a guest only from its host
                    if s.hub.host { if !s.known.contains(&m.f) { continue; } }
                    else if s.host_id.get_or_insert_with(|| m.f.clone()) != &m.f { continue; }
                    s.welcomed.set(true);
                    let (Some(p), Ok(data)) = (peer_id(&m.f), serde_json::from_value(m.d)) else { continue; };
                    return Ok(PeerEvent::Signal { sender: p, data });
                }
                _ => {}
            }
        }
    }
}
