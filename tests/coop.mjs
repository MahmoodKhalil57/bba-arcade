// co-op: two browsers, one hosts a room and one joins it. Checks the handshake, names, that both see the same
// world, guest movement and grabs going through the host, coins / dam / raids / travel staying in sync, and leaving.
// node tests/coop.mjs [--gl] [--dist=dir] [--signal=http://127.0.0.1:8787] [--net=lan|nat|strict] [--helper[=live]]
// The handshake goes over the public MQTT relay unless --signal points at a signal worker
// (`npm run dev` in packages/signal-worker serves one on 127.0.0.1:8787).
// --net plays the two browsers as if they were on different networks, all on this machine:
//   lan    (default) same network: peers may use each other's local addresses
//   nat    different home networks: local addresses are dropped, only the public (STUN) ones are tried
//   strict no direct path at all: WebRTC is blocked from connecting directly
// --helper launches the local `bba-host` Host Helper (--helper=live opens a real trycloudflare.com Quick Tunnel)
// and gives it to the host only; the guest still joins purely by 5-letter room code with zero config.
import path from 'node:path';
import fs from 'node:fs';
import { fileURLToPath } from 'node:url';
import { serve, launch, drive, checks, gameUrl, log, W, opt, startHelper } from './lib.mjs';
const NET = opt('net', 'lan');
const HELPER = process.argv.includes('--helper') ? 'local' : opt('helper', '');
if (!['lan', 'nat', 'strict'].includes(NET)) { console.error(`--net=${NET}: one of lan, nat, strict`); process.exit(2); }
if (!['', 'local', 'live'].includes(HELPER)) { console.error(`--helper=${HELPER}: one of local, live`); process.exit(2); }
const out = path.join(path.dirname(fileURLToPath(import.meta.url)), 'out', 'coop'); fs.mkdirSync(out, { recursive: true });
const srv = await serve();
const helper = HELPER ? await startHelper({ live: HELPER === 'live' }) : null;
if (helper) log('   helper', helper.url);
// both pages stay active side by side, and WebRTC may use local addresses
const browser = await launch(['--disable-renderer-backgrounding', '--disable-background-timer-throttling', '--disable-backgrounding-occluded-windows', '--disable-features=WebRtcHideLocalIpsWithMdns']);
const chk = checks(), ok = chk.ok;
async function mk(tag, net, pageUrl) {
  const page = await (await browser.newContext({ viewport: { width: 960, height: 540 } })).newPage();
  const d = drive(page, out, `[${tag}] `);
  await page.addInitScript(simulateNetwork, net);
  await page.goto(pageUrl, { waitUntil: 'commit' });
  /** wait until a UI text matches */
  const uiHas = async (re, ms = 3000) => { const t0 = Date.now(); for (;;) { const t = (await d.ui()).texts.find(x => re.test(x)); if (t) return t; if (Date.now() - t0 > ms) return ''; await W(250); } };
  return { ...d, uiHas, net: () => d.get('netstate'), st3: () => d.get('state3') };
}
/** runs in the page: wraps RTCPeerConnection to play `net` (see the top) and records what ICE did in `BBANET` */
function simulateNetwork([net, host]) {
  const P = window.RTCPeerConnection; if (!P) return;
  const log = /** @type {any} */ (window).BBANET = { local: [], remote: [], dropped: 0, states: [], ice: [] };
  const type = c => (/ typ (\w+)/.exec(c || '') || [])[1] || '?';
  const keep = c => net === 'lan' || type(c) !== 'host';
  window.RTCPeerConnection = class extends P {
    constructor(cfg = {}) {
      super(net === 'strict' && host ? { ...cfg, iceTransportPolicy: 'relay' } : cfg);
      log.ice = (cfg.iceServers || []).flatMap(s => [].concat(s.urls)).map(u => u.split(':')[0]);
      this.addEventListener('icecandidate', e => { if (e.candidate) log.local.push(type(e.candidate.candidate)); });
      this.addEventListener('iceconnectionstatechange', () => log.states.push(this.iceConnectionState));
    }
    addIceCandidate(c) {
      const line = c && (c.candidate ?? c);
      if (typeof line === 'string' && line) { log.remote.push(type(line)); if (!keep(line)) { log.dropped++; return Promise.resolve(); } }
      return super.addIceCandidate(c);
    }
    setRemoteDescription(d) {
      if (d && d.sdp) {
        const lines = d.sdp.split('\r\n'), cands = lines.filter(l => l.startsWith('a=candidate'));
        log.remote.push(...cands.map(type)); log.dropped += cands.filter(l => !keep(l)).length;
        if (net !== 'lan') d = { type: d.type, sdp: lines.filter(l => !l.startsWith('a=candidate') || keep(l)).join('\r\n') };
      }
      return super.setRemoteDescription(d);
    }
  };
}
async function done() {
  const errs = [...A.errs, ...B.errs];
  log(errs.length ? errs.slice(0, 20).join('\n') : 'no page errors');
  ok(errs.length === 0, 'no errors');
  log(chk.fails ? `${chk.fails} FAILED` : 'ALL PASS');
  if (helper) helper.stop();
  await browser.close(); srv.close(); process.exit(chk.fails ? 1 : 0);
}
const hostPageUrl = helper ? helper.link(gameUrl(srv.base)) : gameUrl(srv.base);
const A = await mk('host', [NET, true], hostPageUrl), B = await mk('guest', [NET, false], gameUrl(srv.base));
for (const [n, X] of /** @type {[string, typeof A][]} */ ([['host', A], ['guest', B]])) {
  ok(await X.until(() => window.BBATEST && BBATEST.EV.ready, 120000), `${n}: wasm loaded, co-op buttons ready`);
  await X.until(() => BBATEST.H && BBATEST.H.locName, 90000);
}
// ---------------- 1. host opens a room (with Host Helper, if started)
await A.cmd('type', 'name Hosty'); await A.cmd('press', 'host');
const roomT = await A.uiHas(/^room [A-Z0-9]{5}/, 10000);
ok(!!roomT, 'host: a room code shows in the HUD', roomT);
if (helper) ok(!!(await A.uiHas(/^Host Helper on/, 4000)), 'host: hosting via Host Helper');
const code = (roomT.match(/^room ([A-Z0-9]{5})/) || [])[1] || ''; log('   room', code);
await A.cmd('lock', '1');
// a wrong code is caught before connecting
await B.cmd('type', 'name Guesty'); await B.cmd('type', 'code ZZZZZ'); await B.cmd('press', 'join');
ok(!!(await B.uiHas(/nobody is hosting/, 6000)), 'guest: wrong code says nobody is hosting it');
// ---------------- 2. guest joins
const tJ = Date.now();
await B.cmd('type', 'code ' + code.toLowerCase()); await B.cmd('press', 'join');
const joined = await B.until(() => { BBATEST.cmd('netstate'); return BBATEST.EV.netstate && BBATEST.EV.netstate.welcomed; }, 30000);
ok(joined, `guest: connected (--net=${NET}${HELPER ? ', --helper=' + HELPER : ''}) and the host welcomed us`, `${((Date.now() - tJ) / 1000).toFixed(1)}s`);
if (!joined) { for (const [n, X] of /** @type {[string, typeof A][]} */ ([['host', A], ['guest', B]])) log(`   ${n} ICE:`, JSON.stringify(await X.ev(() => /** @type {any} */ (window).BBANET))); log(B.logs.slice(-20).join('\n')); log(A.logs.slice(-20).join('\n')); await done(); }
await B.cmd('lock', '1');
await W(3000);
let na = await A.net(), nb = await B.net();
ok(na.peers === 1 && na.others.length === 1 && na.others[0].name === 'Guesty', 'host: sees one guest beaver named Guesty', JSON.stringify(na.others));
ok(nb.others.length === 1 && nb.others[0].name === 'Hosty', 'guest: sees the host beaver, named Hosty', JSON.stringify(nb.others));
{ const me = (await B.state()).player.p, o = nb.others[0].p; ok(Math.hypot(me[0] - o[0], me[2] - o[2]) > 1, 'guest did not spawn inside the host', Math.hypot(me[0] - o[0], me[2] - o[2]).toFixed(2) + ' m apart'); }
{ const me = (await B.state()).player.p, o = nb.others[0].p; await B.cmd('aim', Math.atan2(o[0] - me[0], o[2] - me[2]) + ' 0'); await W(600); }
ok(!!(await B.uiHas(/^Hosty$/)), 'guest: a name tag floats over the host (facing them)');
ok(!!(await A.uiHas(/^room .*Guesty/s)), 'host: room panel lists Guesty');
ok(!!(await B.uiHas(/^in room .*connected/s)), 'guest: room panel says connected');
// ---------------- 3. the world matches
let sa = await A.state(), sb = await B.state();
ok(sa.trees === sb.trees && sa.trees > 20, 'same trees on both', `${sa.trees} / ${sb.trees}`);
{ const q = s => s.dam.cols.map(c => [c[0].toFixed(1), c[1].toFixed(1)]).join('|'); ok(q(sa) === q(sb), 'same dam columns', `${q(sa)} / ${q(sb)}`.slice(0, 120)); }
ok(Math.abs(sa.things.length - sb.things.length) <= 3, 'same river things (±3 in flight)', `${sa.things.length} / ${sb.things.length}`);
ok(sa.coins === sb.coins, 'same coins', `${sa.coins} / ${sb.coins}`);
ok(JSON.stringify(sa.bushes.map(b => b.p.map(Math.round))) === JSON.stringify(sb.bushes.map(b => b.p.map(Math.round))), 'same bushes (seeded)', `${sa.bushes.length} / ${sb.bushes.length}`);
ok(sa.npcs.length === sb.npcs.length && sb.npcs.length > 0 && sa.peds.length === sb.peds.length, 'same NPCs and shop pedestals', `${sa.npcs.length}/${sb.npcs.length} npcs, ${sa.peds.length}/${sb.peds.length} peds`);
await A.shot('01_joined'); await B.shot('01_joined');
// ---------------- 4. guest movement shows on the host
await B.cmd('tp', '-26 g 28'); await W(1500);
na = await A.net(); sb = await B.state();
const gp = na.others[0].p;
ok(Math.hypot(gp[0] - sb.player.p[0], gp[2] - sb.player.p[2]) < 1.0, 'host sees the guest where the guest is', `host sees ${gp.map(v => v.toFixed(1))}, guest at ${sb.player.p.map(v => v.toFixed(1))}`);
// host watches the guest walk (puppet legs/bob)
{ const g = (await A.net()).others[0].p; await A.cmd('tp', `${g[0] - 3.5} g ${g[2] - 1}`); await W(300);
  const sa2 = await A.state(); const hp = sa2.player.p; await A.cmd('aim', `${Math.atan2(g[0] - hp[0], g[2] - hp[2])} 0.15`);
  await B.cmd('aim', '1.2 0'); await B.page.keyboard.down('KeyW'); await W(450); await A.shot('04_puppet'); await W(150); await A.shot('04_puppet_b'); await B.page.keyboard.up('KeyW'); await W(500); }
// ---------------- 5. guest grabs a thing the host spawned, then drops it
await B.cmd('aim', '0 0.35'); await W(200);
sb = await B.state(); let P = sb.player.p;
const fx = P[0] + Math.sin(sb.player.yaw) * 1.6, fz = P[2] + Math.cos(sb.player.yaw) * 1.6;
await A.cmd('spawn', `boot ${fx} ${P[1] + 0.4} ${fz}`); await W(1500);
sb = await B.state();
const boot = sb.things.find(t => t.key === 'boot');
ok(!!boot, 'guest: the host-spawned boot appears', boot && boot.p.map(v => v.toFixed(1)).join(','));
if (boot) {
  const e = [P[0], P[1] + 1.12, P[2]], dx = boot.p[0] - e[0], dy = boot.p[1] - e[1], dz = boot.p[2] - e[2];
  await B.cmd('aim', `${Math.atan2(dx, dz)} ${-Math.atan2(dy, Math.hypot(dx, dz))}`); await W(400);
  await B.page.keyboard.press('KeyE');
  const held = await B.until(() => { BBATEST.cmd('netstate'); return BBATEST.EV.netstate && BBATEST.EV.netstate.held; }, 4000);
  sa = await A.state();
  if (!held) { const s2 = await B.state(); log('   grab miss: boot then', boot.p.map(v => v.toFixed(2)).join(','), 'boot now (guest)', JSON.stringify(s2.things.find(t => t.key === 'boot')?.p?.map(v => +v.toFixed(2))), 'look', JSON.stringify(s2.look), 'player', JSON.stringify(s2.player.p.map(v => +v.toFixed(2)))); }
  ok(held && sa.things.some(t => t.key === 'boot' && t.held), 'guest grabs it: held on the host and on the guest');
  ok(await B.until(() => /Boot/i.test(BBATEST.H.held || ''), 2000), 'guest HUD shows the boot in paws', await B.ev(() => BBATEST.H.held));
  await W(500); await B.page.keyboard.press('KeyE');
  const dropped = await B.until(() => { BBATEST.cmd('netstate'); return BBATEST.EV.netstate && !BBATEST.EV.netstate.held; }, 4000);
  await W(400); sa = await A.state();
  ok(dropped && !sa.things.some(t => t.key === 'boot' && t.held), 'guest drops it again');
}
// ---------------- 6. twigs sync
await A.cmd('coins', '321'); await W(800);
ok((await B.H()).coins === 321, 'coins set on the host show on the guest HUD', String((await B.H()).coins));
// ---------------- 6b. dam columns sync (and the guest's pond follows)
await A.cmd('damall', '4 4'); await A.cmd('damcol', '3 2 1'); await W(1200);
{ const da = (await A.state()).dam, db = (await B.state()).dam;
  ok(Math.abs(db.cols[3][0] - 2) < 0.2 && Math.abs(db.cols[5][1] - 4) < 0.2 && Math.abs(da.waterTarget - db.waterTarget) < 0.02, 'a dam change on the host rebuilds the guest dam and pond', `guest col3 ${db.cols[3][0].toFixed(2)}/${db.cols[3][1].toFixed(2)}, pond ${da.waterTarget.toFixed(2)} / ${db.waterTarget.toFixed(2)}`); }
// ---------------- 7. a raid on the host shows on the guest (enemy + boss bar)
await A.cmd('raid', 'mini'); await W(1500);
let r3 = await A.st3(); nb = await B.net();
ok(r3.enemies.length >= 1 && nb.enemies === r3.enemies.length, 'raid enemies mirrored on the guest', `${r3.enemies.length} / ${nb.enemies}`);
ok(await B.until(() => BBATEST.EV.boss && BBATEST.EV.boss.name, 3000), 'guest: boss bar shows');
await B.shot('02_raid');
await A.cmd('hurtall', '9999'); await W(1500);
nb = await B.net();
ok(nb.enemies === 0, 'enemies killed on the host vanish on the guest', String(nb.enemies));
// ---------------- 8. host travels: guest follows
const locA0 = (await A.H()).locName;
await A.cmd('loc', '1'); await W(5000);
const la = (await A.H()).locName, lb = (await B.H()).locName;
ok(la !== locA0 && la === lb, 'host changes river: guest follows', `${la} / ${lb}`);
sa = await A.state(); sb = await B.state();
ok(sa.trees === sb.trees, 'new river: same trees', `${sa.trees} / ${sb.trees}`);
await B.shot('03_loc1');
// ---------------- 9. guest leaves
await B.page.context().close();
ok(await A.until(() => { BBATEST.cmd('netstate'); return BBATEST.EV.netstate && BBATEST.EV.netstate.peers === 0 && BBATEST.EV.netstate.others.length === 0; }, 20000), 'guest closes the tab: host drops the guest beaver');
na = await A.net(); log('   bytes host sent', na.sent, 'recv', na.recv);
await done();
