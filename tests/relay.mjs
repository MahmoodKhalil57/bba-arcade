// the co-op relay setup (Settings > Online): the title's "Friends can't join?" opens it; pasting (the Paste button,
// or Ctrl+V anywhere on the tab) takes the two codes one at a time or together, in any order, with text around
// them; a wrong key gets Cloudflare's real answer; a key Cloudflare accepts (faked here) turns the relay on, which
// a reload keeps and hosting uses; Turn off forgets it.
// node tests/relay.mjs [--gl] [--dist=dir]
// The real thing, with a key from your own Cloudflare account: node tests/coop.mjs --net=strict --turn=<id>:<token>
import { setup } from './lib.mjs';
const { page, ev, until, shot, ok, cmd, get, url, base, finish } = await setup('relay');
const W = ms => page.waitForTimeout(ms);
const ui = async () => { await W(200); return get('ui'); };
const txt = (u, re) => u.texts.find(t => re.test(t)) || '';
const has = (u, id) => u.buttons.some(b => b.id === id);
const at = (u, id) => (u.buttons.find(b => b.id === id) || {}).at;
/** wait until a UI text matches */
const shows = (re, ms = 15000) => until(s => { BBATEST.cmd('ui'); return (BBATEST.EV.ui?.texts || []).some(t => new RegExp(s).test(t)); }, ms, re.source);
const clip = t => ev(t => navigator.clipboard.writeText(t), t);
const ctrlV = async () => { await page.mouse.click(640, 230); await W(150); await page.keyboard.press('Control+V'); };
// the ID is the longer code here, so the first guess (shorter = ID) is wrong and the setup has to try the other way
const ID = '0123456789abcdef0123456789abcdef01234567', TOKEN = 'f00d'.repeat(8);

await page.context().grantPermissions(['clipboard-read', 'clipboard-write'], { origin: new URL(base).origin });
await page.goto(url, { waitUntil: 'commit' });
await ev(() => { localStorage.clear(); });
await page.reload({ waitUntil: 'commit' });
ok(await until(() => window.BBATEST && BBATEST.EV.ready, 120000), 'game ready');
let u = await ui();
ok(has(u, 'pm_online'), 'the title has "Friends can\'t join?"');
await page.mouse.click(...at(u, 'pm_online'));
u = await ui();
ok(!!txt(u, /^Relay off$/) && !!txt(u, /^STEP 1 OF 4$/) && has(u, 'pm_relay_open') && !has(u, 'pm_relay_back') && !has(u, 'pm_relay_forget'), 'it opens the Online tab: relay off, step 1', txt(u, /^Relay/));
await shot('01_step1');
// the walkthrough: each button opens Cloudflare (a new tab) or moves on, one screen at a time
const tabs = [];
page.context().on('page', t => tabs.push(t));
await page.mouse.click(...at(u, 'pm_relay_open')); u = await ui();
ok(!!txt(u, /^STEP 2 OF 4$/) && !!txt(u, /Activate Cloudflare Realtime/) && has(u, 'pm_relay_back'), 'Open Cloudflare: a new tab, and step 2 (activate Realtime)', `${tabs.length} tab(s)`);
await shot('02_step2');
await cmd('press', 'pm_relay_open'); u = await ui();
ok(!!txt(u, /^STEP 3 OF 4$/) && !!txt(u, /TURN Server/), 'step 3: create a key on the TURN Server page');
ok(u.buttons.filter(b => b.id === 'pm_relay_next').length === 1, 'step 3 has one way on (no Skip next to "Done, next")');
await shot('03_step3');
await cmd('press', 'pm_relay_back'); u = await ui();
ok(!!txt(u, /^STEP 2 OF 4$/), 'Previous step goes back a step');
await cmd('press', 'pm_relay_next'); await cmd('press', 'pm_relay_next'); u = await ui();
ok(!!txt(u, /^STEP 4 OF 4$/) && has(u, 'pm_relay_paste') && !has(u, 'pm_relay_next'), 'step 4: Paste');
await shot('04_step4');
for (const t of tabs) await t.close();

// pasting: junk, then one code (Paste button), then a wrong second code (Ctrl+V): Cloudflare's real answer
await clip('hello there'); await ctrlV();
ok(await shows(/^That isn't one of the codes/), 'pasting something else says so');
await clip(`Turn Token ID\n${'a1'.repeat(16)}\n`); await page.mouse.click(...at(u, 'pm_relay_paste'));
ok(await shows(/^Got the first code/), 'the Paste button takes one code and asks for the other');
await clip('b2'.repeat(20)); await ctrlV();
ok(await shows(/^those codes didn't work/), 'a wrong key: Cloudflare\'s real answer');
ok(await ev(() => localStorage.getItem('bba_turn')) === null, 'a wrong key is not saved');

// a key Cloudflare accepts (faked: no real account in tests), both codes in one paste with text around them
const creds = { iceServers: [{ urls: ['stun:stun.cloudflare.com:3478'] }, { urls: ['turn:turn.cloudflare.com:3478?transport=udp'], username: 'u1', credential: 'c1' }] };
let asked = 0;
await page.route('https://rtc.live.cloudflare.com/**', r => {
  asked++;
  const right = r.request().url().includes(`/keys/${ID}/`) && r.request().headers().authorization === `Bearer ${TOKEN}`;
  return r.fulfill({ status: right ? 201 : 401, contentType: 'application/json', headers: { 'access-control-allow-origin': '*' }, body: right ? JSON.stringify(creds) : '{}' });
});
await clip(`Turn Token ID\n${ID}\n\nAPI Token\n${TOKEN}\n`); await ctrlV();
ok(await shows(/^Relay on/), 'both codes in one paste: the relay is on', `${asked} requests`);
u = await ui();
ok(asked === 2, 'it found which code is which (the other order first)', String(asked));
ok(has(u, 'pm_relay_forget') && !has(u, 'pm_relay_paste'), 'relay on: Turn off shows, the setup steps hide');
ok(JSON.parse(await ev(() => localStorage.getItem('bba_turn')) || '{}').id === ID, 'the key is saved in this browser');
await shot('05_on');

// kept across a reload; hosting asks Cloudflare for credentials and says the relay is on
await page.reload({ waitUntil: 'commit' });
ok(await until(() => window.BBATEST && BBATEST.EV.ready, 120000), 'reloaded');
await cmd('press', 'pm_online');
ok(await shows(/^Relay on/, 3000), 'still on after a reload');
await cmd('press', 'pm_back'); await W(300);
asked = 0;
await cmd('press', 'host');
ok(await shows(/^relay on/), 'hosting uses the relay and says so');
ok(asked === 1, 'one request to Cloudflare for the room', String(asked));
await shot('06_hosting');

// Turn off forgets it
await cmd('pause', '1'); await W(300); await cmd('press', 'pm_online'); await W(300);
await cmd('press', 'pm_relay_forget');
ok(await shows(/^Relay off$/, 3000) && await ev(() => localStorage.getItem('bba_turn')) === null, 'Turn off forgets the relay');
await finish();
