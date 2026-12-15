#!/usr/bin/env node
// Build the arcade into dist/ (exactly what the `main` branch / GitHub Pages serves).
//
//   node build.mjs                 every game, both renderers, publish-ready (gzipped wasm, no debug names)
//   node build.mjs dam             only these games
//   node build.mjs --only webgpu   one renderer
//   node build.mjs --release       the slow, small LTO build (minutes; for a final release)
//   node build.mjs --dev           keep plain .wasm with function names (what dev.mjs uses)
//   node build.mjs --static        only the pages and config (no Rust)
//
// Layout:
//   site/                       -> dist/                  the homepage
//   packages/web/host.html      -> dist/games/<g>/index.html   every game's page (a loader; the game draws the rest)
//   games/<g>/ (a Rust crate)   -> dist/games/<g>/<renderer>/<crate>.js + <crate>_bg.wasm[.gz]
//   games/<g>/game.json         { "title", "crate", "renderers": ["webgpu", "webgl2"], "bg", "accent" }
//   arcade.json                 { "url": the arcade's address, "signal": signal worker URL (empty = public relay),
//                                 "relays": [MQTT wss URLs] } -> dist/lib/bba/signal.js
//
// A game can also be built and published on its own, from its own repository (games are git submodules): its
// build.mjs finds this file through cargo and calls `buildGameSite` / `publishDist` (see games/dam/build.mjs).
//
// wasm-bindgen output is cached per game and renderer in target/<renderer>/bba-out/, keyed on the compiled wasm,
// so a game whose Rust didn't change costs only cargo's no-op check.
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { spawn, execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

export const ROOT = path.dirname(fileURLToPath(import.meta.url));
export const DIST = path.join(ROOT, 'dist');
const j = p => JSON.parse(fs.readFileSync(p, 'utf8'));
/** arcade-wide settings (arcade.json) */
export const CONFIG = fs.existsSync(path.join(ROOT, 'arcade.json')) ? j(path.join(ROOT, 'arcade.json')) : {};

const git = (args, cwd) => execFileSync('git', args, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();

/**
 * `dist` is a git worktree of `root`'s repository with the `main` branch checked out: a build writes straight into
 * main's working tree (the source branch ignores dist/), so publishing is a commit there. Made on first use: from
 * the local main, else origin/main, else a new empty main.
 */
export function prepareDist(root = ROOT, dist = DIST) {
  if (fs.existsSync(path.join(dist, '.git'))) return;
  const has = ref => { try { git(['rev-parse', '--verify', '--quiet', ref], root); return true; } catch { return false; } };
  // an old plain dist/ folder is only build output: it is rebuilt
  fs.rmSync(dist, { recursive: true, force: true });
  git(['worktree', 'prune'], root);
  if (has('refs/heads/main')) git(['worktree', 'add', dist, 'main'], root);
  else if (has('refs/remotes/origin/main')) git(['worktree', 'add', '--track', '-b', 'main', dist, 'origin/main'], root);
  else git(['worktree', 'add', '--orphan', '-b', 'main', dist], root);
  console.log(`${path.relative(root, dist)}/ is now a checkout of the main branch`);
}

/** empty `dist` for a full build, keeping its git link */
function clearDist(dist) { for (const e of fs.readdirSync(dist)) if (e !== '.git') fs.rmSync(path.join(dist, e), { recursive: true, force: true }); }

/** commit what's in `dist` to main, naming the source commit it was built from; `push`: also push main */
export function publishDist(root = ROOT, dist = DIST, { push = false } = {}) {
  prepareDist(root, dist);
  if (!fs.existsSync(path.join(dist, 'index.html'))) { console.error('dist/ is empty: build first'); return false; }
  const src = git(['rev-parse', '--short', 'HEAD'], root);
  const dirty = git(['status', '--porcelain', '--untracked-files=no'], root) ? ' (with uncommitted changes)' : '';
  git(['add', '-A'], dist);
  if (!git(['status', '--porcelain'], dist)) { console.log('main is already up to date'); return true; }
  git(['commit', '-q', '-m', `publish ${src}${dirty}`], dist);
  console.log(`main: ${git(['log', '-1', '--format=%h %s'], dist)}`);
  if (push) { git(['push', 'origin', 'main'], dist); console.log('pushed main'); }
  return true;
}

/** a game folder: game.json plus where it lives */
export function readGame(dir) { const g = j(path.join(dir, 'game.json')); return { slug: g.slug || path.basename(dir), dir, ...g }; }
export function games(filter = []) {
  const dir = path.join(ROOT, 'games');
  return fs.readdirSync(dir).filter(g => fs.existsSync(path.join(dir, g, 'game.json')) && (!filter.length || filter.includes(g)))
    .map(slug => readGame(path.join(dir, slug)));
}

function run(cmd, args, opts = {}) {
  return new Promise(res => {
    const p = spawn(cmd, args, { cwd: ROOT, stdio: ['ignore', 'inherit', 'inherit'], ...opts, env: { ...process.env, ...(opts.env || {}) } });
    p.on('close', code => res(code === 0));
  });
}
const sleep = ms => new Promise(r => setTimeout(r, ms));

function copyDir(from, to) {
  if (!fs.existsSync(from)) return;
  fs.mkdirSync(to, { recursive: true });
  for (const e of fs.readdirSync(from, { withFileTypes: true })) {
    if (e.name === 'README.md' || e.name.startsWith('.')) continue;
    const a = path.join(from, e.name), b = path.join(to, e.name);
    if (e.isDirectory()) copyDir(a, b); else fs.copyFileSync(a, b);
  }
}

const esc = s => String(s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);

/**
 * a game's page: the shared host template filled in from game.json. `up`: from the page to the site's root (the
 * icon and lib/); `home`: where "back to the arcade" goes.
 */
export function hostPage(g, { up = '../../', home = '../../' } = {}) {
  const meta = { title: g.title || g.slug, crate: g.crate, renderers: g.renderers || ['webgpu', 'webgl2'] };
  return fs.readFileSync(path.join(ROOT, 'packages', 'web', 'host.html'), 'utf8')
    .replaceAll('{{TITLE}}', esc(meta.title))
    .replaceAll('{{BG}}', g.bg || '#0d0a07')
    .replaceAll('{{ACCENT}}', g.accent || '#ffd25a')
    .replaceAll('{{UP}}', up)
    .replaceAll('{{HOME}}', esc(home))
    .replaceAll('{{GAME_JSON}}', JSON.stringify(meta));
}

/** what every game page loads from the site's root: lib/bba/signal.js (co-op config) and .nojekyll */
function writeLib(dist) {
  fs.mkdirSync(path.join(dist, 'lib', 'bba'), { recursive: true });
  fs.writeFileSync(path.join(dist, 'lib', 'bba', 'signal.js'), `// generated by build.mjs from arcade.json: how co-op players find each other.\n// BBA_SIGNAL: the signal worker's URL, or empty for the public relay; BBA_RELAYS: MQTT brokers for the relay (empty = bba-net's defaults)\nwindow.BBA_SIGNAL = ${JSON.stringify(CONFIG.signal || '')};\nwindow.BBA_RELAYS = ${JSON.stringify(CONFIG.relays || [])};\n`);
  // GitHub Pages: serve the files as they are (no Jekyll)
  fs.writeFileSync(path.join(dist, '.nojekyll'), '');
}

/** the arcade's pages and config: everything except the wasm */
export function buildStatic(list) {
  copyDir(path.join(ROOT, 'site'), DIST);
  writeLib(DIST);
  for (const g of list) {
    const out = path.join(DIST, 'games', g.slug);
    fs.mkdirSync(out, { recursive: true });
    fs.writeFileSync(path.join(out, 'index.html'), hostPage(g));
  }
}

/** the crates whose debug assertions publishing turns off: the `[profile.fast.package.*]` entries in `file` */
const ownCrates = file => [...fs.readFileSync(file, 'utf8').matchAll(/\[profile\.fast\.package\.([\w-]+)\]/g)].map(m => m[1]);

/**
 * one game, one renderer: cargo -> wasm-bindgen -> (gzip), into `out`. `checks`: keep our debug assertions (off for
 * publishing). `cwd`: where cargo runs (the arcade, or a game's own repository); `profiles`: the file that defines
 * the fast profile there.
 */
export async function buildWasm(g, renderer, { profile = 'fast', dev = false, checks = true, out = path.join(DIST, 'games', g.slug, renderer), cwd = ROOT, profiles = path.join(ROOT, 'Cargo.toml'), targetRoot = path.join(ROOT, 'target') } = {}) {
  const t0 = Date.now();
  const off = profile === 'fast' && !checks ? ownCrates(profiles).flatMap(c => ['--config', `profile.fast.package.${c}.debug-assertions=false`]) : [];
  const target = path.join(targetRoot, renderer);
  const ok = await run('cargo', ['build', '--profile', profile, '--target', 'wasm32-unknown-unknown', '-p', g.crate, '--features', renderer, '--quiet', ...off],
    { cwd, env: { CARGO_TARGET_DIR: target } });
  if (!ok) return false;
  const t1 = Date.now();
  const wasm = path.join(target, 'wasm32-unknown-unknown', profile, `${g.crate}.wasm`);
  const cache = path.join(target, 'bba-out', `${g.slug}-${profile}${dev ? '-dev' : ''}${off.length ? '-ship' : ''}`);
  const stampFile = path.join(cache, '.stamp');
  const st = fs.statSync(wasm), stamp = `${st.size}:${st.mtimeMs}`;
  const raw = path.join(cache, `${g.crate}_bg.wasm`);
  let note = '', t2 = t1;
  if (fs.existsSync(stampFile) && fs.readFileSync(stampFile, 'utf8') === stamp) note = ', unchanged';
  else {
    fs.rmSync(cache, { recursive: true, force: true });
    const args = ['--target', 'web', '--no-typescript', '--out-dir', cache, '--out-name', g.crate, wasm];
    // the name section is half the file and only helps stack traces: keep it for dev builds only
    if (!dev) args.unshift('--remove-name-section');
    if (!await run('wasm-bindgen', args)) return false;
    t2 = Date.now();
    if (!dev) {
      // static hosts can't set Content-Encoding, so ship a .gz and let the page unzip it (packages/web/host.html)
      const gz = zlib.gzipSync(fs.readFileSync(raw), { level: profile === 'release' ? 9 : 6 });
      fs.writeFileSync(raw + '.gz', gz); fs.rmSync(raw);
    }
    fs.writeFileSync(stampFile, stamp);
  }
  fs.rmSync(out, { recursive: true, force: true });
  // Windows can briefly lock the old output while a browser or scanner has it open: retry
  for (let i = 0; ; i++) { try { copyDir(cache, out); break; } catch (e) { if (i === 5) throw e; console.log('  output locked, retrying...'); await sleep(2000); } }
  if (!dev) note += `, ${(fs.statSync(raw + '.gz').size / 1048576).toFixed(1)} MB gzipped`;
  console.log(`  ${g.slug}/${renderer}: cargo ${((t1 - t0) / 1000).toFixed(1)}s, bindgen ${((t2 - t1) / 1000).toFixed(1)}s, pack ${((Date.now() - t2) / 1000).toFixed(1)}s${note}`);
  return true;
}

/** the renderers to build for a game, and the profile */
const plan = (g, { only, release }) => ({ renderers: (g.renderers || ['webgpu', 'webgl2']).filter(r => !only || r === only), profile: release ? 'release' : 'fast' });

/** tiny zero-account Host Helper binary (`packages/host-helper`), served from `dist/host/` */
export async function buildHostHelper() {
  const pkg = path.join(ROOT, 'packages', 'host-helper', 'Cargo.toml');
  if (!fs.existsSync(pkg)) return true;
  const t0 = Date.now();
  const ok = await run('cargo', ['build', '--release', '-p', 'bba-host', '--quiet']);
  if (!ok) return false;
  const ext = process.platform === 'win32' ? '.exe' : '';
  const src = path.join(ROOT, 'target', 'release', `bba-host${ext}`);
  const name = process.platform === 'win32' ? 'bba-host-windows.exe' : process.platform === 'darwin' ? 'bba-host-macos' : 'bba-host-linux';
  const dir = path.join(DIST, 'host');
  fs.mkdirSync(dir, { recursive: true });
  fs.copyFileSync(src, path.join(dir, name));
  console.log(`  host/${name}: ${(fs.statSync(src).size / 1024).toFixed(0)} KB (${((Date.now() - t0) / 1000).toFixed(1)}s)`);
  return true;
}

/** the arcade: homepage, every game's page and wasm, into dist/ */
export async function build({ filter = [], only = null, release = false, dev = false, staticOnly = false, checks = true } = {}) {
  const t0 = Date.now();
  const list = games(filter);
  prepareDist();
  if (!filter.length && !only && !staticOnly) clearDist(DIST);
  buildStatic(list);
  if (staticOnly) return true;
  let ok = await buildHostHelper();
  for (const g of list) {
    const { renderers, profile } = plan(g, { only, release });
    console.log(`${g.title || g.slug}: ${renderers.join(' + ')} (${profile}${dev ? ', dev' : ''}${checks ? '' : ', no checks'})`);
    // the renderers build in parallel (separate target dirs, so no cargo lock contention)
    const res = await Promise.all(renderers.map(r => buildWasm(g, r, { profile, dev, checks })));
    ok = ok && res.every(Boolean);
  }
  console.log(ok ? `built dist/ in ${((Date.now() - t0) / 1000).toFixed(1)}s` : 'build FAILED');
  return ok;
}

/**
 * one game as a site of its own (its repository's build.mjs calls this): the game's page at the root of `dist`,
 * linking back to the arcade (arcade.json `url`). Cargo runs in the game's folder, with the profiles from its
 * `.cargo/config.toml`.
 */
export async function buildGameSite({ gameDir, dist, only = null, release = false, dev = false, checks = true }) {
  const t0 = Date.now();
  const g = readGame(gameDir);
  prepareDist(gameDir, dist);
  if (!only) clearDist(dist);
  writeLib(dist);
  fs.copyFileSync(path.join(fs.existsSync(path.join(gameDir, 'icon.svg')) ? gameDir : path.join(ROOT, 'site'), 'icon.svg'), path.join(dist, 'icon.svg'));
  fs.writeFileSync(path.join(dist, 'index.html'), hostPage(g, { up: '', home: CONFIG.url || '../' }));
  const { renderers, profile } = plan(g, { only, release });
  console.log(`${g.title || g.slug}: ${renderers.join(' + ')} (${profile}${dev ? ', dev' : ''}${checks ? '' : ', no checks'})`);
  // cargo's target folder: the arcade's when the game is its submodule (the engine is compiled once), else the game's
  const targetRoot = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--no-deps'], { cwd: gameDir, encoding: 'utf8', maxBuffer: 1 << 26 })).target_directory;
  const res = await Promise.all(renderers.map(r => buildWasm(g, r, { profile, dev, checks, out: path.join(dist, r), cwd: gameDir, profiles: path.join(gameDir, '.cargo', 'config.toml'), targetRoot })));
  const ok = res.every(Boolean);
  console.log(ok ? `built ${path.relative(gameDir, dist)}/ in ${((Date.now() - t0) / 1000).toFixed(1)}s` : 'build FAILED');
  return ok;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const a = process.argv.slice(2);
  const oi = a.indexOf('--only');
  const only = oi >= 0 ? a[oi + 1] : null;
  const filter = a.filter((x, i) => !x.startsWith('--') && a[i - 1] !== '--only');
  const ok = await build({ filter, only, release: a.includes('--release'), dev: a.includes('--dev'), staticOnly: a.includes('--static') });
  process.exit(ok ? 0 : 1);
}
