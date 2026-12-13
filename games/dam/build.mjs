#!/usr/bin/env node
// Build DAM as a site of its own into dist/: a checkout of this repository's `main` branch, which GitHub Pages serves
// at https://mahmoodkhalil57.github.io/dam/. (Inside the arcade, the arcade's build puts DAM at /bba-arcade/games/dam/.)
//
//   node build.mjs                 both renderers, ready to publish
//   node build.mjs --only webgpu   one renderer
//   node build.mjs --release       the slow, small LTO build
//   node build.mjs --dev           keep plain .wasm with function names
//
// The build tools are the arcade's. Cargo knows where the arcade packages are (the arcade's packages/ when this repo
// is its games/dam submodule, else cargo's checkout of the arcade repository), and build.mjs sits next to them.
import { execFileSync } from 'node:child_process';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

export const HERE = path.dirname(fileURLToPath(import.meta.url));
export const DIST = path.join(HERE, 'dist');

/** the arcade's build.mjs, from the copy of the arcade this game builds against */
export async function arcadeTools() {
  const meta = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--manifest-path', path.join(HERE, 'Cargo.toml')], { encoding: 'utf8', maxBuffer: 1 << 28 }));
  const web = meta.packages.find(p => p.name === 'bba-web');
  if (!web) throw new Error('cargo metadata has no bba-web: is the arcade dependency in Cargo.toml?');
  const root = path.dirname(path.dirname(path.dirname(web.manifest_path)));
  return import(pathToFileURL(path.join(root, 'build.mjs')).href);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const a = process.argv.slice(2);
  const oi = a.indexOf('--only');
  const { buildGameSite } = await arcadeTools();
  const ok = await buildGameSite({ gameDir: HERE, dist: DIST, only: oi >= 0 ? a[oi + 1] : null, release: a.includes('--release'), dev: a.includes('--dev') });
  process.exit(ok ? 0 : 1);
}
