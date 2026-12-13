#!/usr/bin/env node
// Dev loop: builds a game for one renderer, serves dist/ on http://localhost:8080, rebuilds when you save a Rust
// file (the game or any package) and reloads the open tab.
//
//   node dev.mjs            the first game, WebGPU
//   node dev.mjs dam webgl2 a game, WebGL2
//
// Dev builds keep the plain .wasm with function names (better stack traces) and skip gzip.
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { ROOT, DIST, games, build } from './build.mjs';

const a = process.argv.slice(2);
const R = a.includes('webgl2') ? 'webgl2' : 'webgpu';
const g = games(a.filter(x => x !== 'webgl2' && x !== 'webgpu'))[0];
if (!g) { console.error('no such game'); process.exit(1); }
const PORT = +process.env.PORT || 8080;
const MIME = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm', '.css': 'text/css', '.png': 'image/png', '.svg': 'image/svg+xml', '.json': 'application/json' };
const clients = new Set();
const RELOAD = `<script>new EventSource('/__dev').onmessage = e => { if (e.data === 'reload') location.reload(); else console.log('[dev]', e.data); };</script>`;

http.createServer((q, r) => {
  const u = new URL(q.url, 'http://x');
  if (u.pathname === '/__dev') { r.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-cache' }); r.write('data: hello\n\n'); clients.add(r); q.on('close', () => clients.delete(r)); return; }
  let f = decodeURIComponent(u.pathname); if (f.endsWith('/')) f += 'index.html';
  const p = path.join(DIST, f);
  if (!p.startsWith(DIST)) { r.writeHead(403); r.end(); return; }
  fs.readFile(p, (e, d) => {
    if (e) { r.writeHead(404); r.end(); return; }
    if (p.endsWith('index.html')) d = Buffer.from(d.toString().replace('</body>', RELOAD + '</body>'));
    r.writeHead(200, { 'content-type': MIME[path.extname(p)] || 'application/octet-stream', 'cache-control': 'no-store' }); r.end(d);
  });
}).listen(PORT, () => console.log(`[dev] http://localhost:${PORT}/games/${g.slug}/?${R === 'webgpu' ? 'gpu' : 'gl'}=1  (${R}; edit and save)`));

const send = m => { for (const c of clients) c.write(`data: ${m}\n\n`); };
let busy = false, again = false;
async function rebuild() {
  if (busy) { again = true; return; }
  busy = true; send('building...');
  const ok = await build({ filter: [g.slug], only: R, dev: true });
  send(ok ? 'reload' : 'build failed, see the terminal');
  busy = false; if (again) { again = false; rebuild(); }
}
let timer = null;
const watch = dir => fs.existsSync(dir) && fs.watch(dir, { recursive: true }, (_, f) => { if (f && /\.(rs|wesl|toml|html)$/.test(f)) { clearTimeout(timer); timer = setTimeout(rebuild, 250); } });
watch(path.join(g.dir, 'game', 'src'));
watch(path.join(ROOT, 'packages'));
rebuild();
