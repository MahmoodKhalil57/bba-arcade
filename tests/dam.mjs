// the dam: columns of twigs and mud, the pond level, leaks, silt and erosion, chewing logs, digging mud, snagging twigs, a failed defence
// node tests/dam.mjs [--gl] [--dist=dir]   (see lib.mjs)
import { setup, near, aimAt, log, which } from './lib.mjs';
const { page, ev, W, until, shot, ok, cmd, state, ui, uiText, H, errs, logs, url, finish } = await setup('dam');
const t0 = Date.now();
await page.goto(url, { waitUntil: 'commit' });
await until(() => window.BBATEST && BBATEST.EV.ready, 120000);
const booted = await until(() => BBATEST.H && BBATEST.H.locName, 90000);
ok(booted, 'booted', `${((Date.now() - t0) / 1000).toFixed(1)}s`);
await until(() => BBATEST.EV.ready, 120000);
await ev(() => localStorage.removeItem('dam_save'));
await cmd('press', 'play'); await W(500); await cmd('lock', '1'); await W(2000);
const near2 = (a, b, e = 0.03) => Math.abs(a - b) < e;
let s = await state();
// ---- 1. the starting sill holds the river at its natural level
ok(s.dam.cols.length === 12 && near2(s.dam.waterTarget, -1.0), 'start: 12 columns, pond at the river line', `target ${s.dam.waterTarget.toFixed(2)}, col0 ${JSON.stringify(s.dam.cols[0].map(v => +v.toFixed(2)))}`);
let h = await H();
ok(h.dam && h.dam.cols.length === 12 && typeof h.coins === 'number', 'HUD gets the dam strip data and coins', `pond ${h.dam && h.dam.pond.toFixed(3)}, coins ${h.coins}`);
ok((await ui()).texts.some(t => /DAM RATING/.test(t)), 'the Rust HUD is up (DAM RATING panel)');
// ---- 2. an even, sealed dam raises the pond
await cmd('damall', '4 4'); await W(600); s = await state();
const exp = Math.min(0.35, -1.8 + (4 * 0.3 + 4 * 0.22) - 0.05);
ok(near2(s.dam.waterTarget, exp), 'all columns 4 twigs + 4 mud: the pond rises', `target ${s.dam.waterTarget.toFixed(2)} (expect ${exp.toFixed(2)}), rating ${s.dam.rating}`);
await cmd('tp', '-8 g -14'); await cmd('aim', `${Math.PI * .1} 0.12`); await W(2500); await shot('d01_even');
// ---- 3. one low column: the water pours out there
await cmd('damcol', '5 1 1'); await W(600); s = await state(); h = await H();
ok(near2(s.dam.waterTarget, -1.0) && h.dam.low === 5, 'one low column drains the pond through the gap', `target ${s.dam.waterTarget.toFixed(2)}, lowest col ${h.dam.low}`);
await cmd('damcol', '5 3 3'); await W(600); s = await state(); h = await H();
const exp3 = -1.8 + (3 * 0.3 + 3 * 0.22) - 0.05;
ok(near2(s.dam.waterTarget, exp3) && h.dam.low === 5, 'patching the gap part way: the pond sits at the patch', `target ${s.dam.waterTarget.toFixed(2)} (expect ${exp3.toFixed(2)})`);
await W(3000); await shot('d02_gap');
const info = await uiText(/spilling|pond|river runs/);
ok(/spilling at column 6/.test(info), 'HUD names the spilling column', info);
// ---- 4. bare twigs leak; the river silts them up
await cmd('damcol', '5 5 0'); await W(600); s = await state();
const c5 = s.dam.cols[5];
ok(c5[3] < c5[2] - 1.8 + -1.8 + 1.8 && c5[4] > 0.9, 'a bare-twig column leaks: it holds less than its height', `height ${c5[2].toFixed(2)}, holds ${(c5[3] + 1.8).toFixed(2)} above bed, leak ${c5[4].toFixed(2)}`);
await W(12000); s = await state();
const c5b = s.dam.cols[5];
ok(c5b[1] > 0.2 && c5b[0] < 5, 'silt: over time loose twigs pack into mud', `twigs ${c5b[0].toFixed(2)}, mud ${c5b[1].toFixed(2)}, leak ${c5b[4].toFixed(2)}`);
// ---- 5. eroding: mud with no twigs washes away
await cmd('damcol', '7 0 8'); await W(4000); s = await state();
ok(s.dam.cols[7][1] < 7.9, 'mud with nothing holding it slumps off', `mud ${s.dam.cols[7][1].toFixed(2)}`);
await cmd('damall', '1.5 1.5'); await cmd('hurtall', '99999'); await W(1500);
// ---- 6. chew a log into twigs
await cmd('tp', '-30 g 30'); await W(400); s = await state();
let P = s.player.p;
await cmd('spawn', `oak -30 ${P[1] + 1} 32`); await W(1500); s = await state();
const lg = near(s, 'oak');
let [yaw, pitch] = aimAt(s.player.p, ...lg.p);
await cmd('aim', `${yaw} ${pitch}`); await until(() => /Grab/.test(BBATEST.H.prompt || ''), 4000);
const pr = (await H()).prompt || '';
ok(/chew it into \d+ bundles/.test(pr), 'looking at a log says how many twigs chewing gives', pr.replace(/<[^>]+>/g, ' ').slice(0, 90));
await page.keyboard.press('KeyE'); await until(() => { BBATEST.cmd('state', ''); return BBATEST.EV.state && BBATEST.EV.state.player.held; }, 4000); await W(500);
const tw0 = (await state()).things.filter(t => t.key === 'twigs').length;
await page.mouse.down({ button: 'left' }); await until(() => !BBATEST.H.held, 6000); await page.mouse.up({ button: 'left' });
await W(800); s = await state();
const tw1 = s.things.filter(t => t.key === 'twigs').length;
ok(tw1 - tw0 >= 3 && !s.player.held, 'hold click chews the log apart into twig bundles', `${tw0} -> ${tw1} bundles`);
await cmd('aim', `${yaw} 0.5`); await W(300); await shot('d03_chewed');
// ---- 7. dig mud from a patch
ok(s.dam.mud.length >= 4, 'mud patches on the banks', `${s.dam.mud.length} patches`);
const mp = s.dam.mud[0];
await cmd('tp', `${mp.p[0] + 2} g ${mp.p[2]}`); await W(600); s = await state();
[yaw, pitch] = aimAt(s.player.p, mp.p[0], mp.p[1] + 0.3, mp.p[2]);
await cmd('aim', `${yaw} ${pitch}`);
const dig = await until(() => /Dig mud/.test(BBATEST.H.prompt || ''), 4000);
ok(dig, 'looking at a patch: "Dig mud"', ((await H()).prompt || '').replace(/<[^>]+>/g, ' '));
await shot('d04_patch');
await page.keyboard.press('KeyE'); await W(600); s = await state();
const heldT = s.things.find(t => t.e === s.player.held);
ok(heldT && heldT.key === 'clump' && s.dam.mud[0].left === 5, 'E digs a mud clump into your paws', `held ${heldT && heldT.key}, left ${s.dam.mud[0].left}`);
await cmd('hurtall', '99999');
// ---- 8. drop it on the dam: it seals that column
await cmd('damcol', '1 4 0'); await W(300);
s = await state(); const m0 = s.dam.cols[1][1];
await cmd('tp', '-8 g -2.6'); await cmd('aim', '0 0.6'); await W(2000);
s = await state(); log('   before drop', JSON.stringify({ p: s.player.p, held: s.player.held, look: s.look, swim: s.player.swim }));
await page.keyboard.press('KeyE');
for (let i = 0; i < 6; i++) { await W(400); s = await state(); const c = s.things.find(t => t.key === 'clump'); log('   clump', c ? JSON.stringify({ p: c.p.map(v => +v.toFixed(2)), held: c.held, water: c.water }) : 'gone', 'mud1', s.dam.cols[1][1].toFixed(2)); }
ok(s.dam.cols[1][1] >= m0 + 0.9, 'a dropped clump packs into the column below it', `col 1 mud ${m0.toFixed(2)} -> ${s.dam.cols[1][1].toFixed(2)}`);
// ---- 9. the river's twigs snag on the dam by themselves
await cmd('damall', '4 4'); await W(400); s = await state(); const w0 = s.dam.wedged;
await cmd('spawn', 'twigs 0.5 0 -12'); await cmd('spawn', 'twigs -0.5 0 -14');
let snag = false; for (let i = 0; i < 15 && !snag; i++) { await W(1500); s = await state(); snag = s.dam.wedged > w0; }
ok(snag, 'floating twigs snag on the dam (mid-river)', `placed ${w0} -> ${s.dam.wedged}, snag budget ${s.dam.snag.toFixed(2)}`);
// ---- 10. damage tears material out of the column it hits
s = await state(); const before = s.dam.cols[2][0] + s.dam.cols[2][1];
await cmd('raid', 'mini'); await W(400); await cmd('raidtime', '0.3'); await W(800);
s = await state();
ok(s.dam.cols[2][0] + s.dam.cols[2][1] < before * 0.8, 'a failed defence wrecks part of every column', `${before.toFixed(1)} -> ${(s.dam.cols[2][0] + s.dam.cols[2][1]).toFixed(1)}`);
await cmd('damall', '5 5'); await cmd('damcol', '4 2 0'); await cmd('damcol', '8 6 1'); await W(4000);
await cmd('tp', '-2 g 9'); await cmd('aim', `${Math.PI} 0.18`); await W(3000); await shot('d05_down');
await cmd('tp', '-2 g -9'); await cmd('aim', '0 0.3'); await W(2000); await shot('d06_up');
await finish();
