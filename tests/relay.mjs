// the co-op relay setup (Settings > Online): the title's "friends can't join?" link opens it, both codes paste in
// (Ctrl+V into a clicked box, and the Paste buttons), a wrong key gets Cloudflare's real answer, a key Cloudflare
// accepts (faked here) is saved and kept across a reload, hosting then uses the relay, and Remove forgets it.
// node tests/relay.mjs [--gl] [--dist=dir]
// The real thing, with a key from your own Cloudflare account: node tests/coop.mjs --net=strict --turn=<id>:<token>
import { setup } from './lib.mjs';
const { page, ev, until, shot, ok, cmd, get, url, base, finish } = await setup('relay');
const W = ms => page.waitForTimeout(ms);
const ui = async () => { await W(200); return get('ui'); };
const txt = (u, re) => u.texts.find(t => re.test(t)) || '';
const field = (u, id) => (u.fields.find(f => f.id === id) || {}).value;
const at = (u, id) => (u.buttons.find(b => b.id === id) || u.fields.find(f => f.id === id) || {}).at;
const ID = '0123456789abcdef0123456789abcdef', TOKEN = 'f'.repeat(64);

await page.context().grantPermissions(['clipboard-read', 'clipboard-write'], { origin: new URL(base).origin });
await page.goto(url, { waitUntil: 'commit' });
await ev(() => { localStorage.clear(); });
await page.reload({ waitUntil: 'commit' });
ok(await until(() => window.BBATEST && BBATEST.EV.ready, 120000), 'game ready');
let u = await ui();
ok(u.buttons.some(b => b.id === 'pm_online'), 'the title has a "friends can\'t join?" link');
await page.mouse.click(...at(u, 'pm_online'));
u = await ui();
ok(!!txt(u, /^Let friends join from any network$/) && !!txt(u, /^Relay: not set up/), 'it opens the Online tab: relay not set up', txt(u, /^Relay/));
ok(['pm_relay_signup', 'pm_relay_dashboard', 'pm_relay_save'].every(id => u.buttons.some(b => b.id === id)), 'the three steps are there');
ok(!u.buttons.some(b => b.id === 'pm_relay_forget'), 'no Remove button without a relay');
await shot('01_online_tab');

// step 3 is below the fold: scroll down to it, as a player does
await page.mouse.move(640, 420); await page.mouse.wheel(0, 900); await W(300);
u = await ui();
await shot('02_step3');
// pasting: Ctrl+V into a clicked box, then the Paste button of the other box
await ev(t => navigator.clipboard.writeText(`  "${t}"\n`), ID);
await page.mouse.click(...at(u, 'pm_relay_id')); await W(150); await page.keyboard.press('Control+V');
u = await ui();
ok(field(u, 'pm_relay_id')?.includes(ID), 'Ctrl+V pastes into the clicked box (and types no "v")', field(u, 'pm_relay_id'));
await ev(t => navigator.clipboard.writeText(t), TOKEN);
await page.mouse.click(...at(u, 'pm_relay_paste_token')); await W(300);
u = await ui();
ok(field(u, 'pm_relay_token') === TOKEN, 'the Paste button fills its own box', (field(u, 'pm_relay_token') || '').length + ' chars');
ok(!!txt(u, /^…f+\|?$/), 'a long code shows its end, not spilling out of the box', txt(u, /^…/));

// a key Cloudflare doesn't know: its real answer, nothing saved
await page.mouse.click(...at(u, 'pm_relay_save'));
ok(await until(() => { BBATEST.cmd('ui'); return (BBATEST.EV.ui?.texts || []).some(t => /Cloudflare (didn't|doesn't)/.test(t)); }, 15000), 'a wrong key gets Cloudflare\'s answer', txt(await ui(), /Cloudflare (didn't|doesn't)/));
ok(await ev(() => localStorage.getItem('bba_turn')) === null, 'a wrong key is not saved');

// a key Cloudflare accepts (faked: no real account in tests)
const creds = { iceServers: [{ urls: ['stun:stun.cloudflare.com:3478'] }, { urls: ['turn:turn.cloudflare.com:3478?transport=udp', 'turns:turn.cloudflare.com:443?transport=tcp'], username: 'u1', credential: 'c1' }] };
let asked = 0;
await page.route('https://rtc.live.cloudflare.com/**', r => { asked++; return r.fulfill({ status: 201, contentType: 'application/json', headers: { 'access-control-allow-origin': '*' }, body: JSON.stringify(creds) }); });
await cmd('press', 'pm_relay_save');
ok(await until(() => { BBATEST.cmd('ui'); return (BBATEST.EV.ui?.texts || []).some(t => /^Done!/.test(t)); }, 10000), 'an accepted key: "Done!"');
u = await ui();
ok(!!txt(u, /^Relay: ready/) && u.buttons.some(b => b.id === 'pm_relay_forget'), 'relay ready, with a Remove button', txt(u, /^Relay/));
ok(JSON.parse(await ev(() => localStorage.getItem('bba_turn')) || '{}').id === ID, 'the cleaned-up key is saved in this browser');
await shot('03_ready');

// kept across a reload; hosting asks Cloudflare for credentials and says the relay is on
await page.reload({ waitUntil: 'commit' });
ok(await until(() => window.BBATEST && BBATEST.EV.ready, 120000), 'reloaded');
await cmd('press', 'pm_online'); u = await ui();
ok(!!txt(u, /^Relay: ready/), 'still ready after a reload', txt(u, /^Relay/));
await cmd('press', 'pm_back'); await W(300);
asked = 0;
await cmd('press', 'host');
ok(await until(() => { BBATEST.cmd('ui'); return (BBATEST.EV.ui?.texts || []).some(t => /your relay is on/.test(t)); }, 15000), 'hosting uses the relay and says so');
ok(asked === 1, 'one request to Cloudflare for the room', String(asked));
await shot('04_hosting');

// Remove forgets it
await cmd('pause', '1'); await W(300); await cmd('press', 'pm_online'); await W(300);
await cmd('press', 'pm_relay_forget'); u = await ui();
ok(!!txt(u, /^Relay: not set up/) && await ev(() => localStorage.getItem('bba_turn')) === null, 'Remove forgets the relay', txt(u, /^Relay/));
await finish();
