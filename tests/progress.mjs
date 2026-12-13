// progression: the goal, waves, the boss, the raft on, the quest reward, the tail slam, every weapon, stacking rocks
// node tests/progress.mjs [--gl] [--dist=dir]   (see lib.mjs)
import { setup, near, aimAt, log, which } from './lib.mjs';
const { page, ev, W, until, shot, ok, cmd, state, ui, uiText, H, errs, logs, url, finish } = await setup('progress');
await page.goto(url, { waitUntil: 'commit' });
await until(() => window.BBATEST && BBATEST.EV.ready, 120000);
ok(await until(() => BBATEST.H && BBATEST.H.locName, 90000), 'booted');
await until(() => BBATEST.EV.ready, 120000);
await ev(() => localStorage.removeItem('dam_save'));
await cmd('press', 'play'); await W(500); await cmd('lock', '1'); await W(1500);
async function st3() { await ev(() => { delete BBATEST.EV.state3; }); await cmd('state3'); await until(() => BBATEST.EV.state3, 5000); return ev(() => BBATEST.EV.state3); }
const live = r => r.enemies.filter(e => !e.dead);
let s = await state(), r3, h = await H();
// ---- 1. a starting dam draws no waves; the goal shows
ok(h.dam.goal === 3.5 && h.dam.prog < 0.01 && h.wave.t < 0, 'start: goal 3.5 m, 0% done, no waves yet', `goal ${h.dam.goal}, ${(h.dam.prog * 100).toFixed(0)}%, wave t ${h.wave.t}`);
{ const g = await uiText(/^goal /); ok(/3.5 m/.test(g), 'HUD shows the goal line', g); }
// ---- 2. half way up: a milestone wave comes for the dam
await cmd('damall', '4 4'); await W(5000);
r3 = await st3(); h = await H();
ok(r3.wave >= 1 && live(r3).length >= 2, 'building half the dam draws a wave', `${(h.dam.prog * 100).toFixed(0)}% → wave ${r3.wave}: ${live(r3).map(e => e.key).join(',')}`);
await shot('g01_wave');
const hpA = live(r3)[0] && live(r3)[0].max;
await cmd('hurtall', '99999'); await W(1500);
await cmd('wave'); await W(1500); r3 = await st3();
ok(r3.wave >= 2 && live(r3).length >= 2, 'the next wave follows (sooner and bigger as the dam grows)', `wave ${r3.wave}: ${live(r3).length} foes, hp ${live(r3)[0] && live(r3)[0].max.toFixed(0)} (first wave ${hpA && hpA.toFixed(0)})`);
await cmd('hurtall', '99999'); await W(1000);
// ---- 3. finishing the dam calls the boss
await cmd('damall', '7 7'); await W(1500); h = await H();
ok(h.dam.done && h.wave.boss >= 0, 'every column at the goal: "the ground starts to shake"', `done ${h.dam.done}, boss in ${h.wave.boss.toFixed(1)}`);
await W(5500); r3 = await st3();
ok(r3.raid && r3.raid.kind === 'Boss' && r3.enemies.some(e => e.key === 'alpha'), 'the river boss arrives', JSON.stringify(r3.raid));
await shot('g02_boss');
await cmd('hurtall', '99999'); await W(4000); r3 = await st3();
ok(r3.cleared && !r3.raid, 'beating the boss clears the river', `cleared ${r3.cleared}`);
await W(1500); s = await state();
const raftLbl = !!(await uiText(/Raft to/));
ok(raftLbl, 'the raft to the next river appears');
// ---- 4. the quest: the quest-giver's thanks bring a mid-tier boss; beating it earns the gift
await cmd('loc', '0'); await W(2500);
await cmd('raid', 'quest'); await W(800); r3 = await st3();
const qb = live(r3)[0];
ok(r3.raid && r3.raid.kind === 'Quest' && r3.raid.name === 'Coyote Chief' && qb.max > 700, 'quest boss: the Coyote Chief (tougher than the lure coyote)', `${r3.raid && r3.raid.name}, hp ${qb && qb.max}`);
await cmd('hurtall', '99999'); await W(2500); s = await state(); r3 = await st3();
ok(s.quest.beat && s.things.some(t => t.key === 'trophy') && s.things.filter(t => t.key === 'meat').length >= 2, 'beating it: trophy + meat, quest marked beaten', JSON.stringify(s.quest));
ok(/reward/.test((await H()).quest), 'the quest panel says to go get the reward', (await H()).quest.replace(/<[^>]+>/g, ' ').slice(0, 100));
const npc = s.npcs.find(n => !n.otter);
await cmd('tp', `${npc.mouth[0] + 3} g ${npc.mouth[2]}`); await W(500); s = await state();
let [yaw, pitch] = aimAt(s.player.p, npc.mouth[0], npc.mouth[1], npc.mouth[2]);
await cmd('aim', `${yaw} ${pitch}`); await until(() => /Talk to/.test(BBATEST.H.prompt || ''), 3000);
await page.keyboard.press('KeyE'); await W(1500); s = await state();
const gift = s.things.find(t => t.key === 'flail');
ok(s.quest.paid && gift, 'talking to the Old Turtle hands over the Shell Flail', `paid ${s.quest.paid}, flail ${!!gift}`);
await shot('g03_gift');
// ---- 5. weapons
async function holdNew(key, extra = '') {
  s = await state(); const P = s.player.p;
  if (s.player.held) { await page.keyboard.press('KeyE'); await W(300); }
  await cmd('spawn', `${key} ${P[0]} ${P[1] + 0.6} ${P[2] + 1.2}`); await W(800); s = await state();
  const t = near(s, key); const [y, p] = aimAt(s.player.p, ...t.p);
  await cmd('aim', `${y} ${p}`); await until(() => /Grab/.test(BBATEST.H.prompt || ''), 3000);
  await page.keyboard.press('KeyE'); await W(700);
}
async function foeAt(dx, dz, key = 'wolf') { s = await state(); const P = s.player.p; await cmd('enemy', `${key} ${P[0] + dx} ${P[2] + dz}`); await cmd('freeze', '0'); await W(400); }
const hpOf = async () => { const r = await st3(); return live(r).reduce((a, e) => a + e.hp, 0); };
await cmd('hurtall', '99999'); await W(800);
await cmd('tp', '-30 g 30'); await W(500);
// tail slam: behind hurts, in front doesn't
await cmd('aim', '0 0.1'); await W(200);
await foeAt(0, -2.0); let h0 = await hpOf();
await page.mouse.down({ button: 'left' }); await W(80); await page.mouse.up({ button: 'left' }); await W(600);
let h1 = await hpOf();
ok(h1 < h0 - 10, 'LMB tail slam hits what is right behind the beaver', `${h0.toFixed(0)} -> ${h1.toFixed(0)}`);
await cmd('hurtall', '99999'); await W(800);
await foeAt(0, 2.0); h0 = await hpOf(); await cmd('aim', '0 0.1');
await page.mouse.down({ button: 'left' }); await W(80); await page.mouse.up({ button: 'left' }); await W(600);
h1 = await hpOf();
ok(Math.abs(h1 - h0) < 1, 'the tail slam misses what is in front', `${h0.toFixed(0)} -> ${h1.toFixed(0)}`);
await cmd('hurtall', '99999'); await W(800);
const fire = async (ms = 80) => { await page.mouse.down({ button: 'left' }); await W(ms); await page.mouse.up({ button: 'left' }); await W(700); };
const results = {};
for (const [key, dx, dz, ms] of /** @type {[string, number, number, number][]} */ ([['stick', -1.8, 0.5, 80], ['flail', 0, -3.2, 80], ['spear', 0, 2.8, 80], ['sling', 0, 9, 80], ['gun', 0, 9, 80], ['ak', 0, 9, 700], ['bazooka', 0, 10, 80], ['laser', 0, 12, 700]])) {
  await holdNew(key);
  await foeAt(dx, dz, 'coyote');
  s = await state(); const e = live(await st3())[0];
  if (e) { const [y, p] = aimAt(s.player.p, e.p[0], e.p[1] + 0.9, e.p[2]); await cmd('aim', `${y} ${p}`); }
  h0 = await hpOf(); await fire(ms); h1 = await hpOf();
  for (let k = 0; k < 3 && h1 >= h0 - 5; k++) { s = await state(); const e2 = live(await st3())[0]; if (e2) { const [y, p] = aimAt(s.player.p, e2.p[0], e2.p[1] + 0.9, e2.p[2]); await cmd('aim', `${y} ${p}`); } await fire(ms); h1 = await hpOf(); }
  results[key] = Math.round(h0 - h1);
  ok(h1 < h0 - 5, `${key}: hits`, `${(h0 - h1).toFixed(0)} dmg`);
  await cmd('hurtall', '99999'); await W(700);
  await shot('g04_' + key);
}
log('   damage per click/burst', JSON.stringify(results));
// rocks: a stack, thrown one at a time
await page.keyboard.press('KeyE'); await W(300); await cmd('tp', '-22 g 38'); await W(600);
await holdNew('rock');
{ s = await state(); const P = s.player.p; await cmd('spawn', `rock ${P[0] + 0.8} ${P[1] + 0.6} ${P[2] + 1.2}`); await W(800); s = await state();
  const t2 = s.things.filter(t => t.key === 'rock' && !t.held).sort((a, b) => Math.hypot(a.p[0] - P[0], a.p[2] - P[2]) - Math.hypot(b.p[0] - P[0], b.p[2] - P[2]))[0];
  const [y, p] = aimAt(s.player.p, ...t2.p); await cmd('aim', `${y} ${p}`); await until(() => /Grab/.test(BBATEST.H.prompt || ''), 3000);
  await page.keyboard.press('KeyE'); await W(600); }
s = await state();
const held = s.things.find(t => t.e === s.player.held);
ok(held && held.worth === 2, 'rocks stack: picking up a rock while holding rocks', `stack ${held && held.worth}, ${(await H()).held}`);
const n0 = held && held.worth;
await foeAt(0, 6, 'coyote'); s = await state(); { const e = live(await st3())[0]; const [y, p] = aimAt(s.player.p, e.p[0], e.p[1] + 0.9, e.p[2]); await cmd('aim', `${y} ${p - 0.08}`); }
// one click, checked right away (the coyote soon arrives and can knock the stack out of your paws)
await page.mouse.down({ button: 'left' }); await W(80); await page.mouse.up({ button: 'left' }); await W(250);
s = await state();
const held2 = s.things.find(t => t.e === s.player.held);
ok(held2 && held2.worth === n0 - 1, 'rocks: LMB throws one from the stack', `stack ${n0} -> ${held2 && held2.worth}`);
await finish();
