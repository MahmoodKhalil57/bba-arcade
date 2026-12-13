#!/usr/bin/env node
// Publish: build dist/ and commit it as the `main` branch, which holds only what GitHub Pages serves.
//
//   node publish.mjs            build everything (fast profile), then commit dist/ to main
//   node publish.mjs --release  the slow, small LTO build
//   node publish.mjs --no-build commit whatever is in dist/ now
//   node publish.mjs --push     also `git push origin main`
//
// Source lives on `source`; `main` is generated. The commit message names the source commit it was built from.
// dist/ is main's checkout (a git worktree; see build.mjs prepareDist), so publishing is a commit inside it.
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { ROOT, DIST, build, prepareDist } from './build.mjs';

const a = process.argv.slice(2);
const git = (args, cwd = ROOT) => execFileSync('git', args, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] }).trim();

// the published build drops our debug assertions (they're for local builds and tests)
if (!a.includes('--no-build') && !await build({ release: a.includes('--release'), checks: false })) process.exit(1);
prepareDist();
if (!fs.existsSync(path.join(DIST, 'index.html'))) { console.error('dist/ is empty: build first'); process.exit(1); }

const src = git(['rev-parse', '--short', 'HEAD']);
const dirty = git(['status', '--porcelain', '--untracked-files=no']) ? ' (with uncommitted changes)' : '';
git(['add', '-A'], DIST);
if (!git(['status', '--porcelain'], DIST)) { console.log('main is already up to date'); process.exit(0); }
git(['commit', '-q', '-m', `publish ${src}${dirty}`], DIST);
console.log(`main: ${git(['log', '-1', '--format=%h %s'], DIST)}`);
if (a.includes('--push')) { git(['push', 'origin', 'main'], DIST); console.log('pushed main'); }
