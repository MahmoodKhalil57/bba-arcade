#!/usr/bin/env node
// Publish: build dist/ and commit it as the `main` branch, which holds only what GitHub Pages serves.
//
//   node publish.mjs            build everything (fast profile), then commit dist/ to main
//   node publish.mjs --release  the slow, small LTO build
//   node publish.mjs --no-build commit whatever is in dist/ now
//   node publish.mjs --push     also `git push origin main`
//
// Source lives on `source`; `main` is generated. The commit message names the source commit it was built from.
// main is checked out in a git worktree at .publish/ (ignored), so your working copy never switches branches.
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { ROOT, DIST, build } from './build.mjs';

const a = process.argv.slice(2);
const git = (args, cwd = ROOT) => execFileSync('git', args, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] }).trim();
const has = (args, cwd) => { try { git(args, cwd); return true; } catch (e) { return false; } };

if (!a.includes('--no-build') && !await build({ release: a.includes('--release') })) process.exit(1);
if (!fs.existsSync(path.join(DIST, 'index.html'))) { console.error('dist/ is empty: build first'); process.exit(1); }

const WT = path.join(ROOT, '.publish');
if (!fs.existsSync(path.join(WT, '.git'))) {
  if (has(['rev-parse', '--verify', '--quiet', 'refs/heads/main'])) git(['worktree', 'add', WT, 'main']);
  else git(['worktree', 'add', '--orphan', '-b', 'main', WT]);
}
// mirror dist/ into the worktree (everything except .git)
for (const e of fs.readdirSync(WT)) if (e !== '.git') fs.rmSync(path.join(WT, e), { recursive: true, force: true });
fs.cpSync(DIST, WT, { recursive: true });

const src = git(['rev-parse', '--short', 'HEAD']);
const dirty = git(['status', '--porcelain', '--untracked-files=no']) ? ' (with uncommitted changes)' : '';
git(['add', '-A'], WT);
if (!git(['status', '--porcelain'], WT)) { console.log('main is already up to date'); process.exit(0); }
git(['commit', '-q', '-m', `publish ${src}${dirty}`], WT);
console.log(`main: ${git(['log', '-1', '--format=%h %s'], WT)}`);
if (a.includes('--push')) { git(['push', 'origin', 'main'], WT); console.log('pushed main'); }
