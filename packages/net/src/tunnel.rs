//! Browser WebSocket transport for rooms hosted through a local Host Helper (`bba-host`).
//!
//! Speaks the same binary/text framing as `packages/host-helper/src/hub.rs`:
//! - Text frames: `{"joined":"<id>"}`, `{"left":"<id>"}`, `{"ping":1}` / `{"pong":1}`.
//! - Binary frames:
//!   - Host sends `[id_len][id][payload]` (`id_len == 0` broadcasts to all guests), receives `[id_len][id][payload]`.
//!   - Guest sends `[payload]`, receives `[payload]` (from `"host"`).
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use serde_json::Value;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{BinaryType, MessageEvent, WebSocket};

use crate::Ev;

pub struct TunnelSocket {
    ws: WebSocket,
    host: bool,
    evs: Rc<RefCell<Vec<Ev>>>,
    msgs: Rc<RefCell<Vec<(String, Vec<u8>)>>>,
    alive: Rc<Cell<bool>>,
}

async fn sleep(ms: i32) {
    let p = js_sys::Promise::new(&mut |res, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&res, ms);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(p).await;
}

impl TunnelSocket {
    /// Open a room connection to `ws_url` (`wss://.../room/CODE?role=host&k=...` or `?role=guest`).
    pub fn open(ws_url: &str) -> Option<Self> {
        let host = ws_url.contains("role=host");
        let ws = WebSocket::new(ws_url).ok()?;
        ws.set_binary_type(BinaryType::Arraybuffer);

        let evs = Rc::new(RefCell::new(Vec::<Ev>::new()));
        let msgs = Rc::new(RefCell::new(Vec::<(String, Vec<u8>)>::new()));
        let alive = Rc::new(Cell::new(true));

        let (evs_m, msgs_m) = (evs.clone(), msgs.clone());
        let onmsg = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
            if let Ok(txt) = e.data().dyn_into::<js_sys::JsString>() {
                let s: String = txt.into();
                if let Ok(v) = serde_json::from_str::<Value>(&s) {
                    if let Some(id) = v.get("joined").and_then(Value::as_str) {
                        evs_m.borrow_mut().push(Ev::Joined(id.to_string()));
                    } else if let Some(id) = v.get("left").and_then(Value::as_str) {
                        evs_m.borrow_mut().push(Ev::Left(id.to_string()));
                    }
                }
            } else if let Ok(ab) = e.data().dyn_into::<js_sys::ArrayBuffer>() {
                let bytes = js_sys::Uint8Array::new(&ab).to_vec();
                if host {
                    let Some(&len_u8) = bytes.first() else { return; };
                    let n = usize::from(len_u8);
                    if bytes.len() < 1 + n {
                        return;
                    }
                    let id = String::from_utf8_lossy(&bytes[1..1 + n]).into_owned();
                    msgs_m.borrow_mut().push((id, bytes[1 + n..].to_vec()));
                } else {
                    msgs_m.borrow_mut().push(("host".to_string(), bytes));
                }
            }
        });
        ws.set_onmessage(Some(onmsg.as_ref().unchecked_ref()));
        onmsg.forget();

        let (evs_c, alive_c) = (evs.clone(), alive.clone());
        let onclose = Closure::<dyn FnMut()>::new(move || {
            if alive_c.replace(false) {
                evs_c.borrow_mut().push(Ev::Lost);
            }
        });
        ws.set_onclose(Some(onclose.as_ref().unchecked_ref()));
        onclose.forget();

        // Keepalive ping every 20s so Cloudflare edge never drops an idle room socket
        let (ws_k, alive_k) = (ws.clone(), alive.clone());
        wasm_bindgen_futures::spawn_local(async move {
            loop {
                sleep(20_000).await;
                if !alive_k.get() {
                    return;
                }
                if ws_k.ready_state() == WebSocket::OPEN {
                    let _ = ws_k.send_with_str(r#"{"ping":1}"#);
                }
            }
        });

        Some(Self { ws, host, evs, msgs, alive })
    }

    pub fn poll(&self) -> (Vec<Ev>, Vec<(String, Vec<u8>)>) {
        (std::mem::take(&mut *self.evs.borrow_mut()), std::mem::take(&mut *self.msgs.borrow_mut()))
    }

    pub fn send(&self, to: &str, data: &[u8]) {
        if self.ws.ready_state() != WebSocket::OPEN {
            return;
        }
        if self.host {
            let id = to.as_bytes();
            let Ok(id_len) = u8::try_from(id.len()) else { return; };
            let mut framed = Vec::with_capacity(1 + id.len() + data.len());
            framed.push(id_len);
            framed.extend_from_slice(id);
            framed.extend_from_slice(data);
            let _ = self.ws.send_with_u8_array(&framed);
        } else {
            let _ = self.ws.send_with_u8_array(data);
        }
    }

    /// Host broadcast: sends the payload once (`id_len = 0`) and lets `bba-host` fan it out to every guest.
    pub fn send_broadcast(&self, data: &[u8]) -> bool {
        if !self.host || self.ws.ready_state() != WebSocket::OPEN {
            return false;
        }
        let mut framed = Vec::with_capacity(1 + data.len());
        framed.push(0);
        framed.extend_from_slice(data);
        let _ = self.ws.send_with_u8_array(&framed);
        true
    }
}

impl Drop for TunnelSocket {
    fn drop(&mut self) {
        self.alive.set(false);
        let _ = self.ws.close();
    }
}
