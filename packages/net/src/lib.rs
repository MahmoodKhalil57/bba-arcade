//! bba-net: co-op between browsers. Supports two transparent transports behind one API:
//! - Direct browser-to-browser WebRTC (matchbox) with handshakes over public MQTT brokers ([`relay`]) or a signal server.
//! - Local Host Helper ([`helper`] + `bba-host`): host runs a tiny zero-account Quick Tunnel binary so friends on
//!   any network (mobile hotspots, strict routers, school Wi-Fi) join with the same 5-letter room code over `wss://`.
//!
//! - [`open`] connects; [`poll`] returns peer events and incoming packets; [`send`] / [`send_to_all`] serialize any
//!   `Serialize` message as JSON and return the bytes sent.
//! - [`rooms`]: room codes (host a free room, join by code) for the game's co-op menu.
//! - [`JoinArg`]: the argument of the game's `host` / `join` commands (room URL, optional ICE server, player name).
//! - [`Role`]: solo, host (runs the world) or guest; [`clean_name`] makes a display name safe for HTML.
//! - [`NetT`] + [`SmoothPlugin`]: entities whose transform comes over the network glide toward it.
//!
//! The desktop build compiles the same API as no-ops, so game code needs no `cfg`s.
pub mod helper;
pub mod rooms;
#[cfg(target_arch = "wasm32")]
pub mod relay;
#[cfg(target_arch = "wasm32")]
pub mod tunnel;

use bba_core::exp_k;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Role { #[default] Solo, Host, Guest }

/// a peer joined, left, or the connection to the room was lost
pub enum Ev { Joined(String), Left(String), Lost }

/// the argument of the page's `host` / `join` commands
#[derive(Deserialize)]
pub struct JoinArg { pub url: String, #[serde(default)] pub ice: Option<IceArg>, #[serde(default)] pub name: String }
#[derive(Deserialize)]
pub struct IceArg { pub urls: serde_json::Value, #[serde(default)] pub username: Option<String>, #[serde(default)] pub credential: Option<String> }
/// (urls, username, credential)
pub type Ice = (Vec<String>, Option<String>, Option<String>);
impl JoinArg {
    pub fn parse(json: &str) -> Option<JoinArg> { serde_json::from_str(json).ok() }
    pub fn ice(&self) -> Option<Ice> {
        let a = self.ice.as_ref()?;
        let urls = match &a.urls { serde_json::Value::String(s) => vec![s.clone()], serde_json::Value::Array(v) => v.iter().filter_map(|x| x.as_str().map(String::from)).collect(), _ => return None };
        Some((urls, a.username.clone(), a.credential.clone()))
    }
    /// the player's name, safe to show in HTML, or `fallback`
    pub fn name_or(&self, fallback: &str) -> String { let n = clean_name(&self.name); if n.is_empty() { fallback.into() } else { n } }
}
/// at most 16 characters, without HTML-significant ones
pub fn clean_name(s: &str) -> String { s.chars().filter(|c| !"<>&\"".contains(*c)).take(16).collect() }

/// connect to `url`: a tunnel room (`tunnel:wss://…`), a matchbox room (`wss://…`), or a relay room (`relay:CODE?role=…`)
pub fn open(url: &str, ice: Option<Ice>) { sock::open(url, ice) }
/// peer events and packets (peer key, bytes) since the last call
pub fn poll() -> (Vec<Ev>, Vec<(String, Vec<u8>)>) { sock::poll() }
/// send a message to one peer; returns the bytes sent
pub fn send<M: Serialize>(to: &str, reliable: bool, m: &M) -> usize {
    let Ok(b) = serde_json::to_vec(m) else { return 0; };
    sock::send(to, reliable, &b); b.len()
}
/// send a message to several peers (serialized once); returns the bytes sent
pub fn send_to_all<'a, M: Serialize>(to: impl IntoIterator<Item = &'a str>, reliable: bool, m: &M) -> usize {
    let Ok(b) = serde_json::to_vec(m) else { return 0; };
    let peers: Vec<&'a str> = to.into_iter().collect();
    if peers.is_empty() { return 0; }
    if sock::send_broadcast(&b) { return b.len(); }
    let mut n = 0; for k in peers { sock::send(k, reliable, &b); n += b.len(); } n
}
/// decode a packet sent with [`send`]
pub fn decode<M: for<'de> Deserialize<'de>>(bytes: &[u8]) -> Option<M> { serde_json::from_slice(bytes).ok() }
/// true in builds that can actually connect (the browser)
pub const AVAILABLE: bool = cfg!(target_arch = "wasm32");

#[cfg(target_arch = "wasm32")]
mod sock {
    use super::{Ev, Ice};
    use crate::tunnel::TunnelSocket;
    use matchbox_socket::{Packet, PeerId, PeerState, RtcIceServerConfig, WebRtcSocket};
    use std::cell::RefCell;
    use std::collections::HashMap;

    enum Conn {
        WebRtc(WebRtcSocket),
        Tunnel(TunnelSocket),
    }

    // the socket is !Send; wasm is single-threaded, so a thread-local is the honest home for it
    thread_local! {
        static S: RefCell<Option<Conn>> = const { RefCell::new(None) };
        static IDS: RefCell<HashMap<String, PeerId>> = RefCell::new(HashMap::new());
    }
    pub fn open(url: &str, ice: Option<Ice>) {
        if let Some(ws_url) = url.strip_prefix("tunnel:") {
            let conn = TunnelSocket::open(ws_url).map(Conn::Tunnel);
            S.with(|x| *x.borrow_mut() = conn);
            return;
        }
        crate::relay::stop_beacon();
        let mut b = WebRtcSocket::builder(url).add_reliable_channel().add_unreliable_channel().reconnect_attempts(Some(3));
        if url.starts_with("relay:") { b = b.signaller_builder(std::sync::Arc::new(crate::relay::Builder)); }
        if let Some((urls, username, credential)) = ice { b = b.ice_server(RtcIceServerConfig { urls, username, credential }); }
        let (s, fut) = b.build();
        wasm_bindgen_futures::spawn_local(async move { if let Err(e) = fut.await { bevy::log::warn!("co-op connection ended: {e:?}"); } });
        S.with(|x| *x.borrow_mut() = Some(Conn::WebRtc(s)));
    }
    pub fn poll() -> (Vec<Ev>, Vec<(String, Vec<u8>)>) {
        S.with(|x| {
            let mut g = x.borrow_mut();
            let Some(conn) = g.as_mut() else { return (vec![], vec![]); };
            match conn {
                Conn::Tunnel(t) => t.poll(),
                Conn::WebRtc(s) => {
                    let mut evs = vec![];
                    match s.try_update_peers() {
                        Ok(ps) => for (p, st) in ps {
                            let k = p.to_string();
                            IDS.with(|m| m.borrow_mut().insert(k.clone(), p));
                            evs.push(if st == PeerState::Connected { Ev::Joined(k) } else { Ev::Left(k) });
                        },
                        Err(_) => evs.push(Ev::Lost),
                    }
                    let mut msgs = vec![];
                    for ch in 0..2 { if let Ok(c) = s.get_channel_mut(ch) { for (p, pk) in c.receive() { msgs.push((p.to_string(), pk.to_vec())); } } }
                    (evs, msgs)
                }
            }
        })
    }
    pub fn send(to: &str, reliable: bool, data: &[u8]) {
        S.with(|x| {
            let mut g = x.borrow_mut();
            match g.as_mut() {
                Some(Conn::Tunnel(t)) => t.send(to, data),
                Some(Conn::WebRtc(s)) => {
                    let Some(p) = IDS.with(|m| m.borrow().get(to).copied()) else { return; };
                    if let Ok(c) = s.get_channel_mut(if reliable { 0 } else { 1 }) { let _ = c.try_send(Packet::from(data.to_vec()), p); }
                }
                None => {}
            }
        });
    }
    pub fn send_broadcast(data: &[u8]) -> bool {
        S.with(|x| matches!(x.borrow().as_ref(), Some(Conn::Tunnel(t)) if t.send_broadcast(data)))
    }
}
#[cfg(not(target_arch = "wasm32"))]
mod sock {
    use super::{Ev, Ice};
    pub fn open(_url: &str, _ice: Option<Ice>) { bevy::log::warn!("co-op runs in the browser build"); }
    pub fn poll() -> (Vec<Ev>, Vec<(String, Vec<u8>)>) { (vec![], vec![]) }
    pub fn send(_to: &str, _reliable: bool, _data: &[u8]) {}
    pub fn send_broadcast(_data: &[u8]) -> bool { false }
}

/// the target transform of something whose position comes over the network; [`SmoothPlugin`] eases toward it
/// (and snaps when it is more than 6 m away)
#[derive(Component)]
pub struct NetT { pub p: Vec3, pub q: Quat }

/// eases every [`NetT`] entity toward its target (or add [`smooth`] to your own system chain instead)
pub struct SmoothPlugin;
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct SmoothSet;
impl Plugin for SmoothPlugin {
    fn build(&self, app: &mut App) { app.add_systems(Update, smooth.in_set(SmoothSet)); }
}
/// the system itself, to place in your own chain (the plugin just adds it to `Update`)
pub fn smooth(time: Res<Time>, mut q: Query<(&NetT, &mut Transform)>) {
    let k = exp_k(time.delta_secs(), 14.0);
    for (t, mut tf) in &mut q {
        if tf.translation.distance(t.p) > 6.0 { tf.translation = t.p; tf.rotation = t.q; continue; }
        tf.translation = tf.translation.lerp(t.p, k); tf.rotation = tf.rotation.slerp(t.q, k);
    }
}
