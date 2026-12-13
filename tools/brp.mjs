// Inspect and steer a running game over the Bevy Remote Protocol, and travel through a recorded session.
// The game must be a desktop dev build (`--features dyn`) started with `--remote` (this tool can start it).
//
//   node tools/brp.mjs start [--crate dam] [--window]          run the game (headless unless --window) and serve BRP
//   node tools/brp.mjs replay <tape.json> [--until N] [--window] run a recording and stop at frame N (or its end)
//   node tools/brp.mjs goto N                                  time travel in the loaded replay: forward steps, back replays
//   node tools/brp.mjs stop                                    end the game this tool started
//
//   node tools/brp.mjs frame                                   { frame, paused, replay }
//   node tools/brp.mjs pause | resume | step [N]
//   node tools/brp.mjs cmd <name> [arg...]                     a page command (state, tp, spawn, damcol...)
//   node tools/brp.mjs event <name>                            the last payload of a game event (after `cmd state`)
//   node tools/brp.mjs query <Component> [field...]            every entity with it, e.g. `query Beaver pos hp held`
//   node tools/brp.mjs res <Resource> [path value]             read a resource, or set one field, e.g. `res Prog coins 500`
//   node tools/brp.mjs types                                   the reflected component and resource names
//   node tools/brp.mjs raw <method> [json]                     any BRP method
//
// A game started by this tool keeps running in the background (its pid and log are in target/brp/).
import { spawn, execSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const STATE = path.join(ROOT, 'target', 'brp');
const URL_ = process.env.BRP_URL || 'http://127.0.0.1:15702';
const [verb, ...rest] = process.argv.slice(2);
const flag = n => rest.includes(`--${n}`);
const opt = (n, d) => { const i = rest.indexOf(`--${n}`); return i >= 0 ? rest[i + 1] : d; };
const args = rest.filter((a, i) => !a.startsWith('--') && !(rest[i - 1] || '').startsWith('--until') && !(rest[i - 1] || '').startsWith('--crate'));
const out = v => console.log(typeof v === 'string' ? v : JSON.stringify(v, null, 2));
const sleep = ms => new Promise(r => setTimeout(r, ms));

let id = 0;
async function rpc(method, params) {
  const r = await fetch(URL_, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ jsonrpc: '2.0', id: ++id, method, params }) });
  const j = await r.json();
  if (j.error) throw new Error(`${method}: ${j.error.message}${j.error.data ? ' ' + JSON.stringify(j.error.data) : ''}`);
  return j.result;
}

// ---------------------------------------------------------------- the game process
function saved() { try { return JSON.parse(fs.readFileSync(path.join(STATE, 'game.json'), 'utf8')); } catch { return null; } }
function stop() {
  const s = saved();
  if (s) { try { process.platform === 'win32' ? execSync(`taskkill /pid ${s.pid} /t /f`, { stdio: 'ignore' }) : process.kill(-s.pid); } catch { /* already gone */ } }
  fs.rmSync(path.join(STATE, 'game.json'), { force: true });
}
async function launch({ crate = 'dam', tape = null, until = null, window = false }) {
  stop();
  fs.mkdirSync(STATE, { recursive: true });
  const gameArgs = ['--remote', ...(window ? [] : ['--headless']), ...(tape ? ['--replay', path.resolve(tape)] : []), ...(until != null ? ['--until', String(until)] : [])];
  const log = fs.openSync(path.join(STATE, 'game.log'), 'w');
  console.log(`building and starting ${crate} ${gameArgs.join(' ')} (log: target/brp/game.log)`);
  const p = spawn('cargo', ['run', '-q', '-p', crate, '--features', 'dyn', '--profile', 'fast', '--', ...gameArgs],
    { cwd: ROOT, detached: true, stdio: ['ignore', log, log] });
  p.unref();
  fs.writeFileSync(path.join(STATE, 'game.json'), JSON.stringify({ pid: p.pid, crate, tape: tape && path.resolve(tape), window }));
  // wait for the server (the first build can take a few minutes)
  for (let i = 0; i < 600; i++) {
    try { const f = await rpc('bba/frame'); return f; } catch { await sleep(1000); }
  }
  throw new Error('the game did not start: see target/brp/game.log');
}
async function settle() {
  // a replay runs as fast as it can; wait until it stands at its stop frame
  for (;;) { const f = await rpc('bba/frame'); if (f.paused) return f; await sleep(200); }
}

// ---------------------------------------------------------------- name lookup
async function fullName(short, kind) {
  const list = kind === 'res' ? await rpc('world.list_resources') : await rpc('world.list_components');
  const hit = list.filter(n => n === short || n.endsWith('::' + short));
  if (hit.length === 1) return hit[0];
  throw new Error(hit.length ? `${short} is ambiguous: ${hit.join(', ')}` : `no reflected ${kind === 'res' ? 'resource' : 'component'} called ${short} (try \`types\`)`);
}

// ---------------------------------------------------------------- verbs
try {
  switch (verb) {
    case 'start': out(await launch({ crate: opt('crate', 'dam'), window: flag('window') })); break;
    case 'replay': {
      if (!args[0]) throw new Error('replay <tape.json> [--until N]');
      await launch({ crate: opt('crate', 'dam'), tape: args[0], until: opt('until', null), window: flag('window') });
      out(await settle());
      break;
    }
    case 'goto': {
      const n = Number(args[0]); const s = saved(); const f = await rpc('bba/frame');
      if (!s?.tape) throw new Error('goto needs a replay started with `replay <tape>`');
      if (n >= f.frame) { if (n > f.frame) await rpc('bba/step', { frames: n - f.frame }); }
      else await launch({ crate: s.crate, tape: s.tape, until: n, window: s.window });
      out(await settle());
      break;
    }
    case 'stop': stop(); out('stopped'); break;
    case 'frame': out(await rpc('bba/frame')); break;
    case 'pause': case 'resume': out(await rpc(`bba/${verb}`)); break;
    case 'step': out(await rpc('bba/step', { frames: Number(args[0] || 1) })); break;
    case 'cmd': out(await rpc('bba/cmd', { cmd: args[0], arg: args.slice(1).join(' ') })); break;
    case 'event': out(await rpc('bba/events', args[0] ? { name: args[0] } : {})); break;
    case 'query': {
      const c = await fullName(args[0], 'comp');
      const rows = await rpc('world.query', { data: { components: [c] }, filter: {} });
      const fields = args.slice(1);
      out(rows.map(r => {
        const v = r.components[c];
        return { entity: r.entity, ...(fields.length ? Object.fromEntries(fields.map(k => [k, v?.[k]])) : v) };
      }));
      break;
    }
    case 'res': {
      const r = await fullName(args[0], 'res');
      if (args.length >= 3) { await rpc('world.mutate_resources', { resource: r, path: '.' + args[1], value: JSON.parse(args[2]) }); }
      out(await rpc('world.get_resources', { resource: r }));
      break;
    }
    case 'types': out({ components: (await rpc('world.list_components')).filter(n => !n.startsWith('bevy')), resources: (await rpc('world.list_resources')).filter(n => !n.startsWith('bevy')) }); break;
    case 'raw': out(await rpc(args[0], args[1] ? JSON.parse(args[1]) : undefined)); break;
    default: console.log(fs.readFileSync(fileURLToPath(import.meta.url), 'utf8').split('\n').filter(l => l.startsWith('//')).map(l => l.slice(3)).join('\n'));
  }
} catch (e) { console.error(e.message); process.exit(1); }
