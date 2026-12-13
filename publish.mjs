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
import { build, publishDist } from './build.mjs';

const a = process.argv.slice(2);
// the published build drops our debug assertions (they're for local builds and tests)
if (!a.includes('--no-build') && !await build({ release: a.includes('--release'), checks: false })) process.exit(1);
process.exit(publishDist(undefined, undefined, { push: a.includes('--push') }) ? 0 : 1);
