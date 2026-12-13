// the basics: boot, walk, jump, the river carries twigs into the dam, grab / wind up / throw, tail slap, gnaw and fell a tree, swim and dive
// node tests/play.mjs [--gl] [--dist=dir]   (see lib.mjs)
import { setup, near, aimAt, log, which } from './lib.mjs';
const { page, ev, W, until, shot, ok, cmd, state, ui, uiText, H, errs, logs, url, finish } = await setup('play');
const t0 = Date.now();
await page.goto(url, { waitUntil: 'commit' });
const loaded = await until(() => window.BBATEST && BBATEST.EV.ready, 120000);
ok(loaded, 'wasm downloaded and instantiated', `${((Date.now() - t0) / 1000).toFixed(1)}s, backend ${await ev(() => BBATEST.backend)}`);
const booted = await until(() => BBATEST.H && BBATEST.H.locName, 90000);
ok(booted, 'game booted and is feeding the HUD', `${((Date.now() - t0) / 1000).toFixed(1)}s`);
if (!booted) { log(logs.slice(-30).join('\n')); await finish(); }
// hardware WebGL2 compiles shaders synchronously after boot: wait until the page is responsive again
const tR = Date.now(); await until(() => BBATEST.EV.ready, 120000); log('   responsive after', ((Date.now() - tR) / 1000).toFixed(1) + 's');
await cmd('press', 'play'); await W(500);
await cmd('lock', '1');
await W(2500);
await shot('r01_start');
let s = await state();
ok(s.trees > 30 && s.dam.cols.length === 12, 'level built: trees + starting dam', `trees ${s.trees}, dam ${s.dam.cols.length} columns, rating ${s.dam.rating}, fps ${s.fps.toFixed(1)}`);
ok(Math.abs(s.player.p[1] - s.groundAt) < .05 && s.player.ground, 'beaver stands on the terrain', JSON.stringify(s.player.p.map(v => +v.toFixed(2))));
// walk forward
const p0 = s.player.p;
await page.keyboard.down('KeyW'); await until(p0 => { BBATEST.cmd('state', ''); const st = BBATEST.EV.state; return st && Math.hypot(st.player.p[0] - p0[0], st.player.p[2] - p0[2]) > 1.5; }, 6000, p0); await page.keyboard.up('KeyW');
s = await state();
const walked = Math.hypot(s.player.p[0] - p0[0], s.player.p[2] - p0[2]);
ok(walked > 1.5, 'W walks (keyboard reaches the canvas)', walked.toFixed(2) + ' m');
// jump
await page.keyboard.down('Space'); await W(150); s = await state(); await page.keyboard.up('Space');
ok(!s.player.ground || s.player.p[1] > s.groundAt + .2, 'space jumps', (s.player.p[1] - s.groundAt).toFixed(2));
await W(800);
// view of the river and dam
await cmd('tp', '-8 g -12'); await cmd('aim', `${Math.PI * .55} 0.15`); await W(1500); await shot('r02_river');
// a twig bundle upstream floats, drifts with the current and snags on the dam
await cmd('spawn', 'twigs 0 0 -9'); await W(2500);
s = await state();
const log1 = near(s, 'twigs', [0, 0, -9]);
ok(log1 && Math.abs(log1.p[1] - s.dam.waterUp) < .6, 'twigs float on the pond', log1 && JSON.stringify({ y: +log1.p[1].toFixed(2), water: s.dam.waterUp.toFixed(2) }));
const n0 = s.dam.wedged;
let wedged = false;
for (let i = 0; i < 20 && !wedged; i++) { await W(2000); const st = await state(); wedged = st.dam.wedged > n0; const lg = st.things.find(t => t.e === log1.e); if (i % 3 === 0 || wedged) log('   log', lg ? lg.p.map(v => v.toFixed(1)).join(',') + ' v ' + lg.v.map(v => v.toFixed(1)).join(',') : 'gone', 'dam', st.dam.wedged); }
s = await state();
ok(wedged, 'the current carries it into the dam: the twigs snag on a column', `placed ${n0} -> ${s.dam.wedged}, rating ${s.dam.rating}, water target ${s.dam.waterTarget.toFixed(2)}`);
// grab, wind up, throw
await cmd('tp', '-30 g 30'); await W(300);
s = await state();
const P = s.player.p;
await cmd('spawn', `boot -30 ${P[1] + 1} 32`); await W(1500);
s = await state();
const boot = near(s, 'boot');
const [yaw, pitch] = aimAt(s.player.p, ...boot.p);
await cmd('aim', `${yaw} ${pitch}`); await until(() => /Grab/.test(BBATEST.H.prompt || ''), 4000);
const prompt = await ev(() => BBATEST.H.prompt);
ok(/Grab .*Boot/.test(prompt || ''), 'looking at a thing shows the grab prompt', (prompt || '').replace(/<[^>]+>/g, ' ').slice(0, 80));
await page.keyboard.press('KeyE'); await until(() => { BBATEST.cmd('state', ''); return BBATEST.EV.state && BBATEST.EV.state.player.held; }, 4000); await W(600);
s = await state();
const held = s.things.find(t => t.key === 'boot' && t.held);
ok(s.player.held && held.held, 'E grabs it', JSON.stringify(held && held.p.map(v => +v.toFixed(2))));
await shot('r03_held');
await cmd('aim', `${yaw} -0.3`);
await page.mouse.move(640, 360);
await page.mouse.down({ button: 'right' }); await until(() => BBATEST.H.charge > .6, 4000);
s = await state();
ok(s.player.charging && s.player.charge > .5, 'holding right mouse winds up', s.player.charge.toFixed(2));
await shot('r04_charge');
await page.mouse.up({ button: 'right' }); await until(() => !(BBATEST.H.charge > 0), 3000);
s = await state();
const thrown = s.things.find(t => t.e === boot.e);
const sp = thrown && Math.hypot(...thrown.v);
ok(!s.player.held && sp > 8, 'release throws it', `speed ${sp && sp.toFixed(1)}`);
await W(2500);
s = await state();
const landed = s.things.find(t => t.e === boot.e);
ok(landed && Math.hypot(landed.p[0] - P[0], landed.p[2] - P[2]) > 6, 'it flies and lands far away', landed && Math.hypot(landed.p[0] - P[0], landed.p[2] - P[2]).toFixed(1) + ' m');
// tail slap knocks a fish and hurts it
await cmd('tp', '-30 g 30'); await W(200);
s = await state();
await cmd('spawn', `trout -30 ${s.player.p[1] + .5} 31.3 1`); await W(1000);
s = await state();
const fish = near(s, 'trout');
const hp0 = fish && fish.hp;
let fish2;
for (let i = 0; i < 4; i++) {
  s = await state(); const f = s.things.find(t => t.e === fish.e); if (f) { await cmd('tp', `${f.p[0]} g ${f.p[2] + 1.2}`); await cmd('aim', '0 0.1'); } await W(500);
  await page.mouse.down({ button: 'left' }); await W(300); await page.mouse.up({ button: 'left' }); await W(600);
  s = await state(); fish2 = s.things.find(t => t.e === fish.e); if (!fish2 || fish2.hp < hp0) break;
}
ok(fish2 && fish2.hp < hp0, 'left click tail-slaps: the fish takes damage', `${hp0 && hp0.toFixed(1)} -> ${fish2 && fish2.hp.toFixed(1)}`);
// gnaw a tree
s = await state('trees');
const tree = s.treeList.map(t => ({ ...t, d: Math.hypot(t.p[0] - s.player.p[0], t.p[1] - s.player.p[2]) })).sort((a, b) => a.d - b.d)[0];
const dirx = s.player.p[0] - tree.p[0], dirz = s.player.p[2] - tree.p[1], dl = Math.hypot(dirx, dirz);
const sx = tree.p[0] + dirx / dl * (tree.r + 1.1), sz = tree.p[1] + dirz / dl * (tree.r + 1.1);
await cmd('tp', `${sx} g ${sz}`); await W(300);
s = await state();
const [ty, tp] = aimAt(s.player.p, tree.p[0], s.player.p[1] + 1, tree.p[1]);
await cmd('aim', `${ty} ${tp}`); await until(() => BBATEST.H.gnaw >= 0, 4000);
const gp = await ev(() => BBATEST.H.gnaw);
ok(gp >= 0, 'looking at a tree shows the gnaw ring', (await ev(() => BBATEST.H.prompt || '')).replace(/<[^>]+>/g, ' ').slice(0, 60));
for (let i = 0; i < 6; i++) { await page.mouse.down({ button: 'left' }); await W(300); await page.mouse.up({ button: 'left' }); await W(300); }
s = await state('trees');
const tr2 = s.treeList.find(t => Math.abs(t.p[0] - tree.p[0]) < .01 && Math.abs(t.p[1] - tree.p[1]) < .01);
ok(!tr2 || tr2.falling || tr2.prog > 0.2, 'clicking gnaws it (or fells it)', tr2 ? tr2.prog.toFixed(2) : 'felled');
await shot('r05_gnaw');
const WOOD = ['pine','birch','oak','fir','cedar','acacia','baobab','maple','ironwood','crystal','void'];
const logs0 = s.things.filter(t => WOOD.includes(t.key)).length;
await cmd('fell', String(ty + Math.PI / 2));
await W(400); await shot('r06_falling');
let fell = false;
for (let i = 0; i < 8 && !fell; i++) { await W(1000); const st = await state('trees'); fell = st.things.filter(t => WOOD.includes(t.key)).length > logs0; if (!fell && i === 7) log('   tree still there?', JSON.stringify(st.treeList.find(t => Math.abs(t.p[0] - tree.p[0]) < .01))); }
ok(fell, 'TIMBER: the tree falls and leaves a log', tree.sp);
await W(500); await shot('r07_log');
// swim and dive
await cmd('tp', '0 g -30'); await W(1200);
s = await state();
ok(s.player.swim, 'deep water: swimming', JSON.stringify({ y: +s.player.p[1].toFixed(2), water: +s.dam.waterUp.toFixed(2) }));
await cmd('aim', `${Math.PI} 0.1`);
await page.keyboard.down('KeyC'); await until(() => BBATEST.CAMV.under === 1, 6000);
const under = await ev(() => BBATEST.CAMV.under);
s = await state();
ok(s.player.dive && under === 1, 'hold C: dive under (camera underwater)', JSON.stringify({ y: +s.player.p[1].toFixed(2), under }));
await shot('r08_underwater');
await page.keyboard.up('KeyC'); await until(() => BBATEST.CAMV.under === 0, 6000);
ok(await ev(() => BBATEST.CAMV.under) === 0, 'release C: surface again');
await cmd('tp', '14 g 14'); await cmd('aim', `${-Math.PI * .75} 0.25`); await W(1200); await shot('r09_vista');
s = await state();
log('fps:', s.fps.toFixed(1));
await finish();
