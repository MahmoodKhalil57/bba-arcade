// the pause menu and settings: losing the mouse opens it and stops the world, the tabs, sliders and toggles,
// rebinding a key (and the prompts following it), Esc stepping back, everything kept across a reload,
// Reset keys, settings from the title screen, and Save & quit.
// node tests/pause.mjs [--gl] [--dist=dir]
import { setup, log } from './lib.mjs';
const { page, ev, until, shot, ok, cmd, state, get, url, finish } = await setup('pause');
const W = ms => page.waitForTimeout(ms);
// menus animate a little: let a press land before reading the UI
const ui = async () => { await W(150); return get('ui'); };
const has = (u, id) => u.buttons.some(b => b.id === id);
const txt = (u, re) => u.texts.find(t => re.test(t));
const slider = (u, id) => (u.sliders.find(s => s.id === id) || {}).value;
const boot = async () => {
  ok(await until(() => window.BBATEST && BBATEST.EV.ready, 120000), 'game ready');
};

await page.goto(url, { waitUntil: 'commit' });
await ev(() => { localStorage.clear(); });
await page.reload({ waitUntil: 'commit' });
await boot();
let u = await ui();
ok(has(u, 'pm_settings'), 'title has a Settings button');
ok(!!txt(u, /\[E\] Grab/), 'title key hints come from the keymap', txt(u, /Grab/));
// the real mouse, as a player uses it: click the name field, type, click Play
const at = id => (u.buttons.find(b => b.id === id) || u.fields.find(f => f.id === id) || {}).at;
await page.mouse.click(...at('name')); await page.keyboard.type('Clicky'); await W(200);
u = await ui();
ok(u.fields.find(f => f.id === 'name')?.value === 'Clicky', 'a mouse click focuses the name field and typing fills it', u.fields.find(f => f.id === 'name')?.value);
await page.mouse.click(...at('play')); await W(800);
ok(await ev(() => BBATEST.mode) === 'play', 'a mouse click on Play starts the game');
await cmd('lock', '1'); await W(1500);
u = await ui();
ok(!has(u, 'pm_resume'), 'no menu while playing');
// the browser drops pointer lock on Esc: that opens the pause menu
await cmd('lock', '0'); await W(400);
u = await ui();
ok(has(u, 'pm_resume') && has(u, 'pm_settings') && has(u, 'pm_quit') && !!txt(u, /^Paused$/), 'losing the mouse opens the pause menu', u.buttons.map(b => b.id).filter(i => i.startsWith('pm_')).join(','));
await shot('p01_paused');
let s1 = await state(); await W(1000); let s2 = await state();
ok(Math.abs(s2.t - s1.t) < 0.05, 'single player: the world stops while paused', `t ${s1.t.toFixed(2)} -> ${s2.t.toFixed(2)}`);
// settings
await cmd('press', 'pm_settings');
u = await ui();
ok(has(u, 'pm_tab_display') && has(u, 'pm_back') && slider(u, 'pm_set_fov') === 65 && has(u, 'pm_set_shadows'), 'settings open on Display', `fov ${slider(u, 'pm_set_fov')}`);
await shot('p02_display');
await cmd('slide', 'pm_set_fov 90'); await cmd('press', 'pm_set_bloom');
u = await ui();
ok(!!txt(u, /^90°$/), 'fov slider shows its value', u.texts.filter(t => /°/.test(t)).join(','));
await cmd('press', 'pm_tab_audio');
u = await ui();
ok(slider(u, 'pm_set_volume') !== undefined && slider(u, 'pm_set_fov') === undefined, 'audio tab swaps the panel', `volume ${slider(u, 'pm_set_volume')}`);
await cmd('slide', 'pm_set_volume 0.35');
await cmd('press', 'pm_tab_controls');
u = await ui();
ok(has(u, 'pm_key_grab_0') && has(u, 'pm_key_throw_1') && has(u, 'pm_key_mute_0') && has(u, 'pm_reset_keys'), 'controls tab lists every control (game + packages)', u.buttons.filter(b => b.id.startsWith('pm_key_')).length + ' binding buttons');
await shot('p03_controls');
await cmd('slide', 'pm_set_sens 2');
// rebind grab: E -> G
await cmd('press', 'pm_key_grab_0');
u = await ui();
ok(!!txt(u, /press a key/), 'binding waits for a key');
await page.keyboard.press('KeyG'); await W(300);
u = await ui();
ok(!txt(u, /press a key/) && u.texts.includes('G'), 'G is now bound', '');
// Esc steps back: settings -> pause -> playing
await page.keyboard.press('Escape'); await W(200);
u = await ui();
ok(has(u, 'pm_resume') && !has(u, 'pm_back'), 'Esc in settings goes back to the pause menu');
await W(400);
await page.keyboard.press('Escape'); await W(300);
u = await ui();
ok(!has(u, 'pm_resume'), 'Esc in the pause menu resumes');
await cmd('lock', '1'); await W(600);
s1 = await state(); await W(800); s2 = await state();
ok(s2.t - s1.t > 0.5, 'the world runs again', `t ${s1.t.toFixed(2)} -> ${s2.t.toFixed(2)}`);
const fov = await ev(() => BBATEST.CAMV && BBATEST.CAMV.fov);
ok(fov === undefined || Math.abs(fov - 90) < 3, 'the camera uses the new field of view', String(fov));
// the new key works and the prompt shows it
let s = await state();
const P = s.player.p;
await cmd('spawn', `boot ${P[0]} ${P[1] + 1} ${P[2] + 2}`); await W(1500);
s = await state();
const b = s.things.filter(t => t.key === 'boot').sort((a, c) => Math.hypot(a.p[0] - P[0], a.p[2] - P[2]) - Math.hypot(c.p[0] - P[0], c.p[2] - P[2]))[0];
const e = [P[0], P[1] + 1.12, P[2]], dx = b.p[0] - e[0], dy = b.p[1] - e[1], dz = b.p[2] - e[2];
await cmd('aim', `${Math.atan2(dx, dz)} ${-Math.atan2(dy, Math.hypot(dx, dz))}`);
await until(() => /Grab/.test(BBATEST.H.prompt || ''), 4000); await W(300);
u = await ui();
ok(!!txt(u, /\[G\] Grab/), 'the grab prompt shows the new key', txt(u, /Grab/));
await page.keyboard.press('KeyE'); await W(500);
s = await state();
ok(!s.player.held, 'E no longer grabs');
await page.keyboard.press('KeyG');
ok(await until(() => { BBATEST.cmd('state', ''); return BBATEST.EV.state && BBATEST.EV.state.player.held; }, 3000), 'G grabs');
// everything survives a reload
await W(1200);
await page.reload({ waitUntil: 'commit' });
await boot();
await cmd('press', 'pm_settings');
u = await ui();
ok(slider(u, 'pm_set_fov') === 90, 'settings open from the title and kept the fov', String(slider(u, 'pm_set_fov')));
const set = await ev(() => JSON.parse(localStorage.getItem('bba_settings') || '{}'));
ok(set.bloom === false && Math.abs(set.volume - 0.35) < 0.01 && set.sens === 2, 'settings saved', JSON.stringify(set));
await cmd('press', 'pm_tab_controls');
u = await ui();
ok(u.texts.includes('G'), 'the binding was kept');
await cmd('press', 'pm_reset_keys');
u = await ui();
ok(!u.texts.includes('G') && u.texts.includes('E'), 'Reset keys restores the defaults');
await page.keyboard.press('Escape'); await W(300);
u = await ui();
ok(!has(u, 'pm_back') && has(u, 'play'), 'Esc closes settings back to the title');
// Save & quit to title
await cmd('press', 'continue'); await cmd('press', 'play'); await W(500); await cmd('lock', '1'); await W(800);
await cmd('pause', '1'); await W(300);
await cmd('press', 'pm_quit');
await W(1500);
await boot();
u = await ui();
ok(has(u, 'continue') && has(u, 'play'), 'Save & quit returns to the title with a save to continue');
await finish();
