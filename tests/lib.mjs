// Shared harness for the browser tests: serves the built site, starts Chrome, and drives the game through
// `window.BBATEST` (see games/dam/README.md). Each test is a plain script: `node tests/pause.mjs [--gl] [--dist=dist]`.
//
// Flags: --gl (WebGL2 on SwiftShader, CPU only) | --glhw (WebGL2 on the GPU) | default WebGPU on the GPU;
//        --dist=<dir> (default dist/), --signal=<url> (co-op: a signal worker instead of the public relay).
// Env:   CHROME=<path to chrome> (default: the installed Google Chrome).
// Screenshots go to tests/out/<test>/.
import { chromium } from 'playwright-core';
import { spawn } from 'node:child_process';
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const flag = n => process.argv.find(a => a === `--${n}` || a.startsWith(`--${n}=`));
export const opt = (n, d) => { const a = flag(n); return a && a.includes('=') ? a.slice(n.length + 3) : d; };

export const which = flag('gl') ? 'gl' : flag('glhw') ? 'glhw' : 'gpu';
export const dist = path.resolve(opt('dist', path.join(here, '..', 'dist')));
export const signal = opt('signal', '');
export const log = (...a) => console.log(...a);
export const W = ms => new Promise(r => setTimeout(r, ms));

const MIME = { '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.wasm': 'application/wasm', '.css': 'text/css', '.png': 'image/png', '.svg': 'image/svg+xml', '.json': 'application/json' };

/** serve the built site on a free port: { base, close } */
export async function serve(root = dist) {
  if (!fs.existsSync(path.join(root, 'games'))) { console.error(`no build in ${root}: run \`node build.mjs --only webgpu\` first`); process.exit(2); }
  const srv = http.createServer((q, r) => {
    let f = decodeURIComponent(new URL(q.url, 'http://x').pathname); if (f.endsWith('/')) f += 'index.html';
    const p = path.join(root, f);
    fs.readFile(p, (e, d) => { if (e) { r.writeHead(404); r.end(); return; } r.writeHead(200, { 'content-type': MIME[path.extname(p)] || 'application/octet-stream', 'content-length': d.length }); r.end(d); });
  });
  await new Promise(r => srv.listen(0, '127.0.0.1', () => r(null)));
  const port = /** @type {import('node:net').AddressInfo} */ (srv.address()).port;
  return { base: `http://127.0.0.1:${port}/`, close: () => srv.close() };
}

/** Chrome with the renderer the flags ask for */
export function launch(extra = []) {
  const args = ['--ignore-gpu-blocklist', '--autoplay-policy=no-user-gesture-required', ...extra];
  if (which === 'gl') args.push('--use-angle=swiftshader', '--enable-unsafe-swiftshader');
  if (which === 'gpu') args.push('--enable-unsafe-webgpu');
  return chromium.launch(process.env.CHROME ? { executablePath: process.env.CHROME, args } : { channel: 'chrome', args });
}

/** the game's URL on a server, with the renderer switch (and the co-op signal server, if given) */
export const gameUrl = (base, game = 'dam') => `${base}games/${game}/?${which === 'gpu' ? 'gpu' : 'gl'}=1${signal ? '&signal=' + encodeURIComponent(signal) : ''}`;

/** PASS/FAIL lines and a count */
export function checks() {
  const c = { fails: 0, ok: (cond, m, extra = '') => { if (!cond) c.fails++; log(cond ? 'PASS' : 'FAIL', m, extra); } };
  return c;
}

const ignored = /exceptions for control flow|ReadPixels|GPU stall/;

/** helpers bound to one page */
export function drive(page, out, tag = '') {
  const errs = [], logs = [];
  page.on('pageerror', e => { if (!ignored.test(e.message)) errs.push(`${tag}PAGEERROR ${e.message}`); });
  page.on('console', m => { const t = m.text(); logs.push(m.type() + ' ' + t); if (m.type() === 'error' && !ignored.test(t)) errs.push(`${tag}${t}`); });
  const ev = (f, a) => page.evaluate(f, a);
  const until = (f, ms = 8000, a) => page.waitForFunction(f, a, { timeout: ms, polling: 100 }).then(() => true, () => false);
  const cmd = (c, a = '') => ev(([c, a]) => BBATEST.cmd(c, a), [c, a]);
  /** run a debug command and wait for the event it answers with */
  const get = async (name, c = name, a = '') => { await ev(n => { delete BBATEST.EV[n]; }, name); await cmd(c, a); await until(n => BBATEST.EV[n], 5000, name); return ev(n => BBATEST.EV[n], name); };
  const ui = () => get('ui');
  return {
    page, errs, logs, ev, until, cmd, get, ui,
    W: ms => page.waitForTimeout(ms),
    state: (a = '') => get('state', 'state', a),
    H: () => ev(() => BBATEST.H),
    uiText: async re => (await ui()).texts.find(t => re.test(t)) || '',
    shot: n => page.screenshot({ path: path.join(out, `${tag ? tag.replace(/\W/g, '') + '_' : ''}${n}.png`) }),
  };
}

/** the nearest thing of a kind to a point */
export const near = (s, k, P = s.player.p) => s.things.filter(t => t.key === k).sort((a, b) => Math.hypot(a.p[0] - P[0], a.p[2] - P[2]) - Math.hypot(b.p[0] - P[0], b.p[2] - P[2]))[0];
/** yaw and pitch from a beaver standing at P to a point */
export const aimAt = (P, x, y, z) => { const e = [P[0], P[1] + 1.12, P[2]], dx = x - e[0], dy = y - e[1], dz = z - e[2]; return [Math.atan2(dx, dz), -Math.atan2(dy, Math.hypot(dx, dz))]; };

/** start the built `bba-host` helper for tests: `{ url, key, link, stop }` */
export async function startHelper({ live = false } = {}) {
  const ext = process.platform === 'win32' ? '.exe' : '';
  const distName = process.platform === 'win32' ? 'bba-host-windows.exe' : process.platform === 'darwin' ? 'bba-host-macos' : 'bba-host-linux';
  const candidates = [path.join(dist, 'host', distName), path.join(here, '..', 'target', 'release', `bba-host${ext}`)];
  const bin = candidates.find(p => fs.existsSync(p));
  if (!bin) throw new Error('bba-host binary not found: run `node build.mjs --only webgpu` or `cargo build --release -p bba-host` first');
  const args = ['--no-open', '--quiet', ...(live ? [] : ['--local-only'])];
  const proc = spawn(bin, args, { stdio: ['ignore', 'pipe', 'pipe'] });
  let out = '';
  const ready = await new Promise((res, rej) => {
    const to = setTimeout(() => rej(new Error(`bba-host timed out:\n${out}`)), live ? 60000 : 10000);
    const onData = chunk => {
      out += chunk.toString();
      const m = out.match(/^READY (\S+) key=(\S+)/m);
      if (m) { clearTimeout(to); res({ url: m[1], key: m[2] }); }
    };
    proc.stdout.on('data', onData);
    proc.stderr.on('data', chunk => { out += chunk.toString(); });
    proc.on('exit', code => { clearTimeout(to); rej(new Error(`bba-host exited (${code}):\n${out}`)); });
  });
  const hostPart = ready.url.replace(/^https:\/\//, '');
  const link = base => `${base}${base.includes('?') ? '&' : '?'}host=${encodeURIComponent(hostPart)}&k=${encodeURIComponent(ready.key)}`;
  const stop = () => { try { proc.kill(); } catch {} };
  return { ...ready, link, stop };
}

/** one page on the local build: everything a single-player test needs, and `finish()` to report and exit */
export async function setup(name) {
  const out = path.join(here, 'out', name); fs.mkdirSync(out, { recursive: true });
  const srv = await serve();
  const browser = await launch();
  const page = await browser.newPage({ viewport: { width: 1280, height: 720 } });
  const d = drive(page, out);
  const c = checks();
  const finish = async () => {
    log('ERRORS', d.errs.length ? d.errs.slice(0, 10).join('\n') : 'none');
    log(c.fails ? `${c.fails} FAILED` : 'ALL PASS');
    await browser.close(); srv.close();
    process.exit(c.fails ? 1 : 0);
  };
  return { ...d, ok: c.ok, checks: c, browser, url: gameUrl(srv.base), base: srv.base, out, finish };
}
