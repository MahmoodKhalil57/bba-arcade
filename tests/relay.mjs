// Host Helper setup (homepage + Settings > Online):
// - homepage shows the Host Helper download button, captures ?host=...&k=... and strips the secret from the URL bar,
//   shows the live connected badge, and Disconnect clears it;
// - game title's "Friends can't join?" opens Settings > Online: shows off state, Download opens the homepage section,
//   pasting junk or an offline helper gives clear feedback and saves nothing, pasting a running bba-host link connects,
//   persists across reload, hosting announces Host Helper on, and Turn off clears it.
// node tests/relay.mjs [--gl] [--dist=dir]
import { setup, startHelper } from './lib.mjs';
const { page, ev, until, shot, ok, cmd, get, url, base, finish } = await setup('relay');
const W = ms => page.waitForTimeout(ms);
const ui = async () => { await W(200); return get('ui'); };
const txt = (u, re) => u.texts.find(t => re.test(t)) || '';
const has = (u, id) => u.buttons.some(b => b.id === id);
const at = (u, id) => (u.buttons.find(b => b.id === id) || {}).at;
/** wait until a UI text matches */
const shows = (re, ms = 15000) => until(s => { BBATEST.cmd('ui'); return (BBATEST.EV.ui?.texts || []).some(t => new RegExp(s).test(t)); }, ms, re.source);
const clip = t => ev(t => navigator.clipboard.writeText(t), t);
const ctrlV = async () => { await page.mouse.click(640, 175); await W(150); await page.keyboard.press('Control+V'); };

const helper = await startHelper();
try {
  await page.context().grantPermissions(['clipboard-read', 'clipboard-write'], { origin: new URL(base).origin });

  // 1. Homepage: download card + auto-connect via ?host=...&k=...
  await page.goto(base, { waitUntil: 'domcontentloaded' });
  await ev(() => { localStorage.clear(); });
  await page.reload({ waitUntil: 'domcontentloaded' });
  ok(await until(() => !!document.querySelector('#host-helper a[href*="bba-host"]'), 5000), 'homepage shows the Host Helper download button');
  await shot('01_home_download');

  await page.goto(helper.link(base), { waitUntil: 'domcontentloaded' });
  ok(await until(() => /HOST HELPER CONNECTED/.test(document.getElementById('host-helper')?.textContent || ''), 8000), 'homepage connects automatically from ?host=...&k=...');
  ok(!page.url().includes('k='), 'homepage strips the host secret from the address bar', page.url());
  await shot('02_home_connected');

  await page.click('#helper-off');
  ok(await ev(() => localStorage.getItem('bba_host_helper')) === null, 'homepage Disconnect clears the saved helper');

  // 2. Game Settings > Online tab
  await page.goto(url, { waitUntil: 'commit' });
  ok(await until(() => window.BBATEST && BBATEST.EV.ready, 120000), 'game ready');
  let u = await ui();
  ok(has(u, 'pm_online'), 'the title has "Friends can\'t join?"');
  await page.mouse.click(...at(u, 'pm_online'));
  u = await ui();
  ok(!!txt(u, /^Host Helper off$/) && has(u, 'pm_helper_download') && has(u, 'pm_helper_paste') && !has(u, 'pm_helper_forget'),
    'it opens the Online tab: Host Helper off with Download & Paste', txt(u, /^Host Helper/));
  await shot('03_online_off');

  // Download button opens the homepage's #host-helper section in a new tab
  const tabs = [];
  page.context().on('page', t => tabs.push(t));
  await page.mouse.click(...at(u, 'pm_helper_download'));
  await W(400);
  ok(tabs.length === 1 && tabs[0].url().includes('#host-helper'), 'Download Host Helper opens the arcade homepage section', tabs[0]?.url() || '');
  for (const t of tabs) await t.close();

  // Pasting junk or an offline helper gives clear feedback and saves nothing
  await clip('hello there'); await ctrlV();
  ok(await shows(/^That isn't a Host Helper link/), 'pasting junk says it is not a Host Helper link');
  await clip('READY http://127.0.0.1:1 key=deadbeef1234'); await ctrlV();
  ok(await shows(/^Host Helper isn't running/), 'pasting an offline helper says it is not running');
  ok(await ev(() => localStorage.getItem('bba_host_helper')) === null, 'an offline helper is not saved');

  // Pasting the real running helper link turns Host Helper on
  await clip(helper.link(base));
  await page.mouse.click(...at(u, 'pm_helper_paste'));
  ok(await shows(/^Host Helper on/), 'pasting a live bba-host link turns Host Helper on');
  u = await ui();
  ok(has(u, 'pm_helper_forget') && !has(u, 'pm_helper_paste'), 'Host Helper on: Turn off shows, setup steps hide');
  ok(JSON.parse(await ev(() => localStorage.getItem('bba_host_helper')) || '{}').key === helper.key, 'helper config is saved in localStorage');
  await shot('04_online_on');

  // Kept across reload, and hosting uses it
  await page.reload({ waitUntil: 'commit' });
  ok(await until(() => window.BBATEST && BBATEST.EV.ready, 120000), 'reloaded');
  await cmd('press', 'pm_online');
  ok(await shows(/^Host Helper on/, 5000), 'still connected after a reload');
  await cmd('press', 'pm_back'); await W(300);
  await cmd('press', 'host');
  ok(await shows(/^Host Helper on: friends can join from any network/), 'hosting uses Host Helper and says so');
  await shot('05_hosting');

  // Turn off forgets it
  await cmd('pause', '1'); await W(300); await cmd('press', 'pm_online'); await W(300);
  await cmd('press', 'pm_helper_forget');
  ok(await shows(/^Host Helper off$/, 3000) && await ev(() => localStorage.getItem('bba_host_helper')) === null, 'Turn off forgets the Host Helper');
} finally {
  helper.stop();
}
await finish();
