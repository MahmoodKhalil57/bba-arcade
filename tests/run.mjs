// Run browser tests one after another and sum them up: node tests/run.mjs [play dam progress pause relay coop] [--gl] [--dist=dir]
// With no names it runs all five against the local build (dist/). Flags are passed on to every test (see lib.mjs).
import { spawn } from 'node:child_process';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
const here = path.dirname(fileURLToPath(import.meta.url));
const ALL = ['play', 'dam', 'progress', 'pause', 'relay', 'coop'];
const names = process.argv.slice(2).filter(a => !a.startsWith('--'));
const flags = process.argv.slice(2).filter(a => a.startsWith('--'));
const results = [];
for (const name of names.length ? names : ALL) {
  console.log(`\n=== ${name}`);
  const t0 = Date.now();
  const code = await new Promise(r => spawn(process.execPath, [path.join(here, `${name}.mjs`), ...flags], { stdio: 'inherit' }).on('exit', r));
  results.push([name, code, ((Date.now() - t0) / 1000).toFixed(0) + 's']);
}
console.log('\n' + results.map(([n, c, t]) => `${c === 0 ? 'PASS' : 'FAIL'}  ${n.padEnd(9)} ${t}`).join('\n'));
process.exit(results.some(r => r[1] !== 0) ? 1 : 0);
