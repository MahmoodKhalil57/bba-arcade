//! Game-agnostic star-topology WebSocket room hub.
//!
//! Rooms are keyed by a 4-8 character code. One host (authenticated by the helper's startup secret) owns each room;
//! up to [`MAX_GUESTS`] guests can join it.
//!
//! Wire format:
//! - Text frames: tiny JSON control notices (`{"joined":"g1"}`, `{"left":"g1"}`, `{"ping":1}` / `{"pong":1}`).
//! - Binary frames (raw game bytes, zero extra JSON/base64 overhead):
//!   - Host -> helper: `[id_len: u8][id UTF-8 bytes][payload]` (`id_len == 0` broadcasts `payload` to all guests).
//!   - Helper -> host: `[id_len: u8][id UTF-8 bytes][payload]`.
//!   - Guest <-> helper: `[payload]` directly (guests only ever talk to the host).
use std::collections::HashMap;
use std::io::BufReader;
use std::net::{Shutdown, TcpStream};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::ws::{self, HttpReq, WsMsg};

pub const MAX_GUESTS: usize = 16;
const QUEUE_CAP: usize = 256;
const READ_TIMEOUT: Duration = Duration::from_secs(120);

pub enum OutMsg {
    Text(String),
    Binary(Vec<u8>),
    Pong(Vec<u8>),
    Close(u16, &'static str),
}

type PeerTx = SyncSender<OutMsg>;

struct Room {
    host: PeerTx,
    guests: HashMap<String, PeerTx>,
    next_id: u32,
}

/// Shared state across all active rooms in this helper process.
pub struct Hub {
    secret: String,
    rooms: HashMap<String, Room>,
}

impl Hub {
    pub fn new(secret: String) -> Self {
        Self { secret, rooms: HashMap::new() }
    }

    pub fn room_count(&self) -> usize {
        self.rooms.len()
    }

    pub fn room_status(&self, code: &str) -> (bool, usize) {
        match self.rooms.get(code) {
            Some(r) => (true, r.guests.len()),
            None => (false, 0),
        }
    }

    fn secret_matches(&self, given: &str) -> bool {
        let a = self.secret.as_bytes();
        let b = given.as_bytes();
        if a.len() != b.len() {
            return false;
        }
        let mut diff = 0u8;
        for (&x, &y) in a.iter().zip(b.iter()) {
            diff |= x ^ y;
        }
        diff == 0
    }

    fn join_host(&mut self, code: &str, key: &str, tx: PeerTx) -> Result<(), (u16, &'static str)> {
        if !self.secret_matches(key) {
            return Err((4004, "forbidden"));
        }
        if self.rooms.contains_key(code) {
            return Err((4000, "taken"));
        }
        self.rooms.insert(code.to_string(), Room { host: tx, guests: HashMap::new(), next_id: 1 });
        Ok(())
    }

    fn join_guest(&mut self, code: &str, tx: PeerTx) -> Result<String, (u16, &'static str)> {
        let Some(room) = self.rooms.get_mut(code) else {
            return Err((4001, "nohost"));
        };
        if room.guests.len() >= MAX_GUESTS {
            return Err((4002, "full"));
        }
        let id = format!("g{}", room.next_id);
        room.next_id = room.next_id.wrapping_add(1).max(1);
        let _ = tx.try_send(OutMsg::Text(r#"{"joined":"host"}"#.to_string()));
        let _ = room.host.try_send(OutMsg::Text(format!(r#"{{"joined":"{id}"}}"#)));
        room.guests.insert(id.clone(), tx);
        Ok(id)
    }

    fn route_from_host(&self, code: &str, data: &[u8]) {
        let Some(room) = self.rooms.get(code) else { return; };
        let Some(&id_len_u8) = data.first() else { return; };
        let id_len = usize::from(id_len_u8);
        if data.len() < 1 + id_len {
            return;
        }
        let payload = &data[1 + id_len..];
        if id_len == 0 {
            for tx in room.guests.values() {
                let _ = tx.try_send(OutMsg::Binary(payload.to_vec()));
            }
        } else if let Ok(target) = std::str::from_utf8(&data[1..1 + id_len])
            && let Some(tx) = room.guests.get(target)
        {
            let _ = tx.try_send(OutMsg::Binary(payload.to_vec()));
        }
    }

    fn route_from_guest(&self, code: &str, guest_id: &str, data: &[u8]) {
        let Some(room) = self.rooms.get(code) else { return; };
        let id_bytes = guest_id.as_bytes();
        let Ok(id_len) = u8::try_from(id_bytes.len()) else { return; };
        let mut framed = Vec::with_capacity(1 + id_bytes.len() + data.len());
        framed.push(id_len);
        framed.extend_from_slice(id_bytes);
        framed.extend_from_slice(data);
        let _ = room.host.try_send(OutMsg::Binary(framed));
    }

    fn leave_host(&mut self, code: &str) {
        if let Some(room) = self.rooms.remove(code) {
            for tx in room.guests.values() {
                let _ = tx.try_send(OutMsg::Text(r#"{"left":"host"}"#.to_string()));
                let _ = tx.try_send(OutMsg::Close(4003, "host left"));
            }
        }
    }

    fn leave_guest(&mut self, code: &str, guest_id: &str) {
        if let Some(room) = self.rooms.get_mut(code)
            && room.guests.remove(guest_id).is_some()
        {
            let _ = room.host.try_send(OutMsg::Text(format!(r#"{{"left":"{guest_id}"}}"#)));
        }
    }
}

pub fn valid_code(code: &str) -> bool {
    (4..=8).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn spawn_writer(mut stream: TcpStream) -> PeerTx {
    let (tx, rx) = mpsc::sync_channel::<OutMsg>(QUEUE_CAP);
    thread::spawn(move || {
        while let Ok(msg) = rx.recv() {
            let res = match msg {
                OutMsg::Text(s) => ws::write_frame(&mut stream, ws::OP_TEXT, s.as_bytes()),
                OutMsg::Binary(b) => ws::write_frame(&mut stream, ws::OP_BIN, &b),
                OutMsg::Pong(b) => ws::write_frame(&mut stream, ws::OP_PONG, &b),
                OutMsg::Close(code, reason) => {
                    let _ = ws::write_close(&mut stream, code, reason);
                    let _ = stream.shutdown(Shutdown::Both);
                    break;
                }
            };
            if res.is_err() {
                break;
            }
        }
    });
    tx
}

/// Handle one incoming TCP connection (HTTP status/CORS or WebSocket room).
pub fn handle_client(stream: TcpStream, hub: Arc<Mutex<Hub>>, arcade_url: Arc<String>, quiet: bool) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let Ok(mut write_stream) = stream.try_clone() else { return; };
    let mut reader = BufReader::new(stream);
    let Ok(req) = ws::read_http_request(&mut reader) else { return; };

    if req.method == "OPTIONS" {
        let _ = ws::write_http(&mut write_stream, "204 No Content", "text/plain", b"");
        return;
    }

    if req.path == "/status" {
        let rooms = hub.lock().map(|h| h.room_count()).unwrap_or(0);
        let body = format!(r#"{{"ok":true,"v":1,"rooms":{rooms}}}"#);
        let _ = ws::write_http(&mut write_stream, "200 OK", "application/json", body.as_bytes());
        return;
    }

    if req.path == "/" {
        let body = format!(
            "<!doctype html><meta charset=utf-8><title>BBA Arcade Host Helper</title>\
             <body style=\"font:16px/1.6 system-ui,sans-serif;background:#0d1014;color:#f4ead6;padding:32px\">\
             <h2 style=\"color:#ffb43b\">BBA Arcade Host Helper is running</h2>\
             <p>Leave the helper window open while hosting co-op rooms. \
             <a style=\"color:#2fd3c0\" href=\"{arcade_url}\">Open BBA Arcade</a></p></body>"
        );
        let _ = ws::write_http(&mut write_stream, "200 OK", "text/html; charset=utf-8", body.as_bytes());
        return;
    }

    // /room/<CODE>/status or /room/<CODE>
    if let Some(rest) = req.path.strip_prefix("/room/") {
        if let Some(code_raw) = rest.strip_suffix("/status") {
            let code = code_raw.to_ascii_uppercase();
            if !valid_code(&code) {
                let _ = ws::write_http(&mut write_stream, "400 Bad Request", "application/json", br#"{"error":"bad code"}"#);
                return;
            }
            let (host, peers) = hub.lock().map(|h| h.room_status(&code)).unwrap_or((false, 0));
            let body = format!(r#"{{"host":{host},"peers":{peers}}}"#);
            let _ = ws::write_http(&mut write_stream, "200 OK", "application/json", body.as_bytes());
            return;
        }
        let code = rest.to_ascii_uppercase();
        if valid_code(&code) {
            handle_ws_room(req, &code, reader, write_stream, hub, quiet);
            return;
        }
    }

    let _ = ws::write_http(&mut write_stream, "404 Not Found", "text/plain", b"not found");
}

fn handle_ws_room(
    req: HttpReq,
    code: &str,
    mut reader: BufReader<TcpStream>,
    mut write_stream: TcpStream,
    hub: Arc<Mutex<Hub>>,
    quiet: bool,
) {
    if !req.is_websocket_upgrade() {
        let _ = ws::write_http(&mut write_stream, "426 Upgrade Required", "text/plain", b"expected websocket");
        return;
    }
    let Some(ws_key) = req.header("sec-websocket-key") else { return; };
    if ws::write_ws_upgrade(&mut write_stream, ws_key).is_err() {
        return;
    }
    let _ = reader.get_ref().set_read_timeout(Some(READ_TIMEOUT));

    let role = req.query_param("role").unwrap_or_else(|| "guest".into());
    let auth_key = req.query_param("k").unwrap_or_default();
    let tx = spawn_writer(write_stream);

    if role == "host" {
        let joined = hub.lock().map(|mut h| h.join_host(code, &auth_key, tx.clone()));
        match joined {
            Ok(Ok(())) => {
                if !quiet {
                    log_line(&format!("Room {code} opened"));
                }
            }
            Ok(Err((close_code, reason))) => {
                let _ = tx.try_send(OutMsg::Close(close_code, reason));
                return;
            }
            Err(_) => return,
        }
        loop {
            match ws::read_message(&mut reader) {
                Ok(WsMsg::Binary(data)) => {
                    if let Ok(h) = hub.lock() {
                        h.route_from_host(code, &data);
                    }
                }
                Ok(WsMsg::Text(s)) => {
                    if s.contains("ping") {
                        let _ = tx.try_send(OutMsg::Text(r#"{"pong":1}"#.to_string()));
                    }
                }
                Ok(WsMsg::Ping(p)) => {
                    let _ = tx.try_send(OutMsg::Pong(p));
                }
                Ok(WsMsg::Pong(_)) => {}
                Ok(WsMsg::Close) | Err(_) => break,
            }
        }
        if let Ok(mut h) = hub.lock() {
            h.leave_host(code);
        }
        if !quiet {
            log_line(&format!("Room {code} closed"));
        }
    } else {
        let joined = hub.lock().map(|mut h| h.join_guest(code, tx.clone()));
        let guest_id = match joined {
            Ok(Ok(id)) => {
                if !quiet {
                    log_line(&format!("Guest {id} joined {code}"));
                }
                id
            }
            Ok(Err((close_code, reason))) => {
                let _ = tx.try_send(OutMsg::Close(close_code, reason));
                return;
            }
            Err(_) => return,
        };
        loop {
            match ws::read_message(&mut reader) {
                Ok(WsMsg::Binary(data)) => {
                    if let Ok(h) = hub.lock() {
                        h.route_from_guest(code, &guest_id, &data);
                    }
                }
                Ok(WsMsg::Text(s)) => {
                    if s.contains("ping") {
                        let _ = tx.try_send(OutMsg::Text(r#"{"pong":1}"#.to_string()));
                    }
                }
                Ok(WsMsg::Ping(p)) => {
                    let _ = tx.try_send(OutMsg::Pong(p));
                }
                Ok(WsMsg::Pong(_)) => {}
                Ok(WsMsg::Close) | Err(_) => break,
            }
        }
        if let Ok(mut h) = hub.lock() {
            h.leave_guest(code, &guest_id);
        }
        if !quiet {
            log_line(&format!("Guest {guest_id} left {code}"));
        }
    }
}

#[allow(clippy::print_stdout)]
fn log_line(msg: &str) {
    println!("  [{msg}]");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn start_server(secret: &str) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let hub = Arc::new(Mutex::new(Hub::new(secret.into())));
        let arcade = Arc::new("https://example.invalid/".to_string());
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let h = hub.clone();
                let a = arcade.clone();
                thread::spawn(move || handle_client(stream, h, a, true));
            }
        });
        port
    }

    fn ws_connect(port: u16, path: &str) -> (BufReader<TcpStream>, TcpStream) {
        let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        s.write_all(req.as_bytes()).expect("write");
        let w = s.try_clone().expect("clone");
        let mut r = BufReader::new(s);
        let mut head = String::new();
        loop {
            let mut line = String::new();
            std::io::BufRead::read_line(&mut r, &mut line).expect("read");
            head.push_str(&line);
            if line == "\r\n" {
                break;
            }
        }
        assert!(head.contains("101 Switching Protocols"), "head: {head}");
        (r, w)
    }

    fn send_masked(w: &mut TcpStream, op: u8, data: &[u8]) {
        let mask = [0xAA, 0x55, 0x11, 0x22];
        let mut frame = vec![0x80 | op];
        if data.len() < 126 {
            frame.push(0x80 | data.len() as u8);
        } else {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(data.len() as u16).to_be_bytes());
        }
        frame.extend_from_slice(&mask);
        for (i, b) in data.iter().enumerate() {
            frame.push(b ^ mask[i & 3]);
        }
        w.write_all(&frame).expect("send");
        w.flush().expect("flush");
    }

    #[test]
    fn room_routing_auth_broadcast_and_cleanup() {
        let port = start_server("sec123");

        // HTTP /status works
        let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        s.write_all(b"GET /status HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").expect("write");
        let mut resp = String::new();
        s.read_to_string(&mut resp).expect("read");
        assert!(resp.contains(r#""ok":true"#), "resp: {resp}");

        // Wrong secret rejected
        let (mut bad_r, _) = ws_connect(port, "/room/ABCDE?role=host&k=wrong");
        assert_eq!(ws::read_message(&mut bad_r).ok(), Some(WsMsg::Close));

        // Guest before host rejected
        let (mut nohost_r, _) = ws_connect(port, "/room/ABCDE?role=guest");
        assert_eq!(ws::read_message(&mut nohost_r).ok(), Some(WsMsg::Close));

        // Real host opens room, two guests join
        let (mut hr, mut hw) = ws_connect(port, "/room/ABCDE?role=host&k=sec123");
        let (mut g1r, mut g1w) = ws_connect(port, "/room/ABCDE?role=guest");
        assert_eq!(ws::read_message(&mut g1r).ok(), Some(WsMsg::Text(r#"{"joined":"host"}"#.into())));
        assert_eq!(ws::read_message(&mut hr).ok(), Some(WsMsg::Text(r#"{"joined":"g1"}"#.into())));

        let (mut g2r, _g2w) = ws_connect(port, "/room/ABCDE?role=guest");
        assert_eq!(ws::read_message(&mut g2r).ok(), Some(WsMsg::Text(r#"{"joined":"host"}"#.into())));
        assert_eq!(ws::read_message(&mut hr).ok(), Some(WsMsg::Text(r#"{"joined":"g2"}"#.into())));

        // Guest -> host
        send_masked(&mut g1w, ws::OP_BIN, b"hello");
        assert_eq!(ws::read_message(&mut hr).ok(), Some(WsMsg::Binary(b"\x02g1hello".to_vec())));

        // Host broadcast (id_len = 0) reaches both guests
        send_masked(&mut hw, ws::OP_BIN, b"\x00world");
        assert_eq!(ws::read_message(&mut g1r).ok(), Some(WsMsg::Binary(b"world".to_vec())));
        assert_eq!(ws::read_message(&mut g2r).ok(), Some(WsMsg::Binary(b"world".to_vec())));

        // Host unicast to g2 reaches only g2
        send_masked(&mut hw, ws::OP_BIN, b"\x02g2only2");
        assert_eq!(ws::read_message(&mut g2r).ok(), Some(WsMsg::Binary(b"only2".to_vec())));

        // Guest 1 leaves -> host notified
        drop(g1w);
        drop(g1r);
        assert_eq!(ws::read_message(&mut hr).ok(), Some(WsMsg::Text(r#"{"left":"g1"}"#.into())));

        // Host leaves -> remaining guest notified & closed
        drop(hw);
        drop(hr);
        assert_eq!(ws::read_message(&mut g2r).ok(), Some(WsMsg::Text(r#"{"left":"host"}"#.into())));
        assert_eq!(ws::read_message(&mut g2r).ok(), Some(WsMsg::Close));
    }
}
