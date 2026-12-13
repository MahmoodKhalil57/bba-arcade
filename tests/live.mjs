// smoke test of the deployed site: the homepage links to the game, the game boots to its title and goes into play.
// node tests/live.mjs [site URL]   (default: the GitHub Pages site; run it after `node publish.mjs --push` has deployed)
import path from 'node:path';
import fs from 'node:fs';
import { fileURLToPath } from 'node:url';
import { launch, checks, log } from './lib.mjs';
const BASE = process.argv.slice(2).find(a => !a.startsWith('--')) || 'https://mahmoodkhalil57.github.io/bba-arcade/';
const out = path.join(path.dirname(fileURLToPath(import.meta.url)), 'out', 'live'); fs.mkdirSync(out, { recursive: true });
const shot = n => page.screenshot({ path: path.join(out, n + '.png') });
const browser = await launch();
const page = await browser.newPage({ viewport: { width: 960, height: 540 } });
const chk = checks(), ok = chk.ok;
const errs = []; page.on('pageerror', e => errs.push(e.message)); page.on('response', r => { if (r.status() >= 400) errs.push(r.status() + ' ' + r.url()); });
await page.goto(BASE); await page.waitForTimeout(1500); await shot('home');
const href = await page.evaluate(() => [...document.querySelectorAll('a')].map(a => a.href).find(h => h.includes('games/dam')));
ok(!!href, 'the homepage links to DAM', href);
await page.goto(href + '?gpu=1');
const t0 = Date.now();
const ready = await page.waitForFunction(() => window.BBATEST && window.BBATEST.EV.ready !== undefined, null, { timeout: 120000 }).then(() => true, () => false);
ok(ready, 'the game boots to its title', `${((Date.now() - t0) / 1000).toFixed(1)}s, ${await page.evaluate(() => window.BBATEST?.backend)}`);
await page.waitForTimeout(1000); await shot('title');
await page.evaluate(() => BBATEST.cmd('press', 'play')); await page.waitForTimeout(4000);
ok(await page.evaluate(() => BBATEST.mode) === 'play', 'Play goes into the game');
await shot('play');
ok(errs.length === 0, 'no errors', errs.join('\n  '));
await browser.close();
log(chk.fails ? chk.fails + ' FAILED' : 'ALL PASS');
process.exit(chk.fails ? 1 : 0);
