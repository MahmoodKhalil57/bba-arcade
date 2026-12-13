// Everything that must pass before a change goes in, fastest first; stops at the first failure.
//
//   node check.mjs              lints (native + wasm, warnings are errors), dependency audit, JS types, unit and headless game tests
//   node check.mjs --browser    then also build webgpu and run the browser tests (tests/run.mjs, about 10 minutes)
//   node check.mjs --quick      only lints and the headless tests (under a minute once built)
//
// The headless tests (games/*/game/tests) play the real game without a window in seconds; the browser tests check
// what only a browser shows (WebGPU rendering, pointer lock, WebRTC co-op).
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.dirname(fileURLToPath(import.meta.url));
const a = process.argv.slice(2);
const quick = a.includes('--quick'), browser = a.includes('--browser');
const games = fs.readdirSync(path.join(ROOT, 'games')).filter(g => fs.existsSync(path.join(ROOT, 'games', g, 'game.json')))
  .map(g => JSON.parse(fs.readFileSync(path.join(ROOT, 'games', g, 'game.json'), 'utf8')).crate || g);
const have = cmd => spawnSync(cmd, ['--version'], { stdio: 'ignore' }).status === 0;

/** @typedef {{ name: string, cmd?: string, args?: string[], env?: Record<string, string> }} Step */
/** @type {(name: string, cmd: string, args: string[], env?: Record<string, string>) => Step} */
const step = (name, cmd, args, env) => ({ name, cmd, args, env });
const skip = name => [{ name }];
const features = games.map(g => `${g}/dyn`).join(',');
const noChecks = [...fs.readFileSync(path.join(ROOT, 'Cargo.toml'), 'utf8').matchAll(/\[profile\.fast\.package\.([\w-]+)\]/g)]
  .flatMap(m => ['--config', `profile.fast.package.${m[1]}.debug-assertions=false`]);

/** @type {Step[]} */
const steps = [
  step('clippy (desktop)', 'cargo', ['clippy', '--workspace', '--all-targets', '--features', features, '--profile', 'fast', '--', '-D', 'warnings']),
  // the browser build as it is published: without our debug assertions (build.mjs `checks: false`)
  ...games.map(g => step(`clippy (wasm as published, ${g})`, 'cargo', ['clippy', '--target', 'wasm32-unknown-unknown', '-p', g, '--features', 'webgpu', '--profile', 'fast', ...noChecks, '--', '-D', 'warnings'])),
  ...(quick ? [] : [
    ...(have('cargo-deny') ? [step('dependency audit (cargo deny)', 'cargo', ['deny', '--all-features', 'check'])] : skip('dependency audit: cargo-deny not installed (cargo install cargo-deny), skipped')),
    ...(fs.existsSync(path.join(ROOT, 'tests', 'node_modules', 'typescript')) ? [step('JS types (tests/, tools/, scripts)', 'npx', ['--prefix', 'tests', 'tsc', '-p', 'tests'])] : skip('JS types: run `npm install` in tests/ first, skipped')),
  ]),
  step('tests (unit + headless games)', 'cargo', ['test', '--workspace', '--features', features, '--profile', 'fast']),
  ...(browser ? [step('build webgpu', 'node', ['build.mjs', '--only', 'webgpu']), step('browser tests', 'node', ['tests/run.mjs'])] : []),
];

const t0 = Date.now();
for (const { name, cmd, args, env } of steps) {
  if (!cmd) { console.log(`-- ${name}`); continue; }
  console.log(`\n== ${name}`);
  const t = Date.now();
    // npx is a script on Windows (npx.cmd): it needs a shell; cargo and node don't
  const r = spawnSync(process.platform === 'win32' && cmd === 'npx' ? 'npx.cmd' : cmd, args, { cwd: ROOT, stdio: 'inherit', shell: process.platform === 'win32' && cmd === 'npx', env: { ...process.env, ...env } });
  if (r.status !== 0) { console.log(`\nFAILED: ${name}`); process.exit(1); }
  console.log(`   ok (${((Date.now() - t) / 1000).toFixed(0)}s)`);
}
console.log(`\nall checks passed in ${((Date.now() - t0) / 1000).toFixed(0)}s`);
