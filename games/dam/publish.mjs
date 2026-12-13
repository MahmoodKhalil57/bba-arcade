#!/usr/bin/env node
// Publish DAM's own site: build dist/ (without debug assertions) and commit it to this repository's `main` branch,
// which GitHub Pages serves at https://mahmoodkhalil57.github.io/dam/.
//
//   node publish.mjs [--release] [--no-build] [--push]
//
// The arcade shows DAM too, at /bba-arcade/games/dam/: there, update the submodule and publish the arcade.
import { arcadeTools, HERE, DIST } from './build.mjs';

const a = process.argv.slice(2);
const { buildGameSite, publishDist } = await arcadeTools();
if (!a.includes('--no-build') && !await buildGameSite({ gameDir: HERE, dist: DIST, release: a.includes('--release'), checks: false })) process.exit(1);
process.exit(publishDist(HERE, DIST, { push: a.includes('--push') }) ? 0 : 1);
