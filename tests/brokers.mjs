// Probe public MQTT-over-WSS brokers for the co-op relay (packages/net/src/relay.rs): does it connect, pass a message
// between two clients, and publish a client's last will when it vanishes? Use it to pick `"relays"` in arcade.json.
// node tests/brokers.mjs [wss://host:port/path ...]   (no browser needed)
const BROKERS = process.argv.slice(2).length ? process.argv.slice(2) : [
  'wss://broker.emqx.io:8084/mqtt', 'wss://broker.hivemq.com:8884/mqtt', 'wss://test.mosquitto.org:8081/mqtt',
  'wss://public.mqtthq.com:8084/mqtt', 'wss://mqtt.eclipseprojects.io:443/mqtt'];
const enc = new TextEncoder(), dec = new TextDecoder();
const str = s => { const b = enc.encode(s); return [b.length >> 8, b.length & 255, ...b]; };
const len = n => { const o = []; do { let d = n % 128; n = Math.floor(n / 128); if (n) d |= 128; o.push(d); } while (n); return o; };
const pkt = (h, body) => new Uint8Array([h, ...len(body.length), ...body]);
// clean session; the will is QoS 0 and not retained, like the relay's (relay.rs connect_pkt)
const connect = (id, will) => { let f = 0x02; let p = [...str(id)]; if (will) { f |= 0x04; p.push(...str(will.t), ...str(will.m)); } return pkt(0x10, [...str('MQTT'), 4, f, 0, 60, ...p]); };
const sub = (t) => pkt(0x82, [0, 1, ...str(t), 0]);
const pub = (t, m) => pkt(0x30, [...str(t), ...enc.encode(m)]);
function client(url, id, will) {
  return new Promise((res, rej) => {
    const ws = new WebSocket(url, ['mqtt']); ws.binaryType = 'arraybuffer';
    const c = { ws, msgs: [], on: null };
    const to = setTimeout(() => rej(new Error('timeout')), 8000);
    ws.onerror = () => { clearTimeout(to); rej(new Error('ws error')); };
    ws.onclose = e => { clearTimeout(to); rej(new Error(`closed by the broker (${e.code})`)); };
    ws.onopen = () => ws.send(connect(id, will));
    ws.onmessage = ev => { const b = new Uint8Array(ev.data); const t = b[0] >> 4;
      if (t === 2) { clearTimeout(to); b[3] === 0 ? res(c) : rej(new Error('connack rc ' + b[3])); }
      if (t === 3) { let i = 1, m = 1, l = 0, d; do { d = b[i++]; l += (d & 127) * m; m *= 128; } while (d & 128); const tl = (b[i] << 8) | b[i + 1]; const topic = dec.decode(b.slice(i + 2, i + 2 + tl)); const payload = dec.decode(b.slice(i + 2 + tl)); c.msgs.push({ topic, payload, retain: !!(b[0] & 1), at: Date.now() }); c.on?.(); } };
  });
}
const wait = (c, pred, ms) => new Promise(r => { const t0 = Date.now(); const chk = () => { const m = c.msgs.find(pred); if (m) { c.on = null; r(m); } else if (Date.now() - t0 > ms) { c.on = null; r(null); } }; c.on = chk; setTimeout(chk, ms); chk(); });
for (const url of BROKERS) {
  const T = 'bba-arcade-probe/' + Math.random().toString(36).slice(2);
  const t0 = Date.now();
  try {
    const A = await client(url, 'a' + Math.random().toString(36).slice(2, 10), { t: T + '/left', m: 'LEFT' });
    const tc = Date.now() - t0;
    const B = await client(url, 'b' + Math.random().toString(36).slice(2, 10));
    B.ws.send(sub(T + '/msg')); B.ws.send(sub(T + '/left'));
    await new Promise(r => setTimeout(r, 500));
    const t1 = Date.now(); A.ws.send(pub(T + '/msg', 'HELLO'));
    const msg = await wait(B, m => m.payload === 'HELLO', 4000);
    // closing the socket without an MQTT DISCONNECT looks like a vanished client: the broker publishes the will
    const t2 = Date.now(); A.ws.close();
    const will = await wait(B, m => m.payload === 'LEFT', 15000);
    console.log(`${url}\n   connect ${tc}ms, message ${msg ? (msg.at - t1) + 'ms' : 'MISSING'}, last will ${will ? (will.at - t2) + 'ms' : 'MISSING (15s)'}`);
    setTimeout(() => B.ws.close(), 300);
  } catch (e) { console.log(`${url}\n   FAILED ${e.message} after ${Date.now() - t0}ms`); }
}
process.exit(0);
