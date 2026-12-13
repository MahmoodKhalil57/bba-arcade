<img src="site/icon.svg" width="64" height="64" alt="">

# BBA Arcade

A small arcade of browser games written in Rust (Bevy), compiled to WebAssembly, and hosted as a static site.

| Game | Source | Play at |
| --- | --- | --- |
| **DAM**: beaver dam-building co-op | [`games/dam/`](games/dam/README.md) | `/games/dam/` |

## Branches

- **`source`**: everything needed to build the arcade (this README, the games, the packages, the build scripts). Work here.
- **`main`**: only the built site, ready for GitHub Pages (Settings → Pages → deploy from branch `main`, folder `/`). It is generated: `node publish.mjs` builds `dist/` and commits it to `main`, naming the source commit it came from. Never edit `main` by hand.

## Layout

```
games/<slug>/
  game.json          title, crate name, renderers, loader colours
  game/              the game: one Rust crate (HUD, menus and sounds included)
packages/            reusable Rust crates every game builds on (see packages/README.md)
  web/host.html      the one page template every game is served with
  signal-worker/     Cloudflare Worker: optional co-op signaling server (default is a public relay)
site/                the homepage (index.html, icon.svg)
tests/               browser tests (Playwright on the real build) and a relay broker probe
arcade.json          arcade-wide settings: { "signal": worker URL or "" for the public relay, "relays": [...] }
build.mjs            source -> dist/        dev.mjs: live-rebuilding dev server        publish.mjs: dist/ -> main
```

A game is only Rust. `build.mjs` serves every game with the same small host page (`packages/web/host.html`). The page picks WebGPU or WebGL2, downloads the wasm with a progress bar, and hands the canvas to Bevy. The game draws its own menus, HUD, text, world labels and sound with the packages (`bba-ui`, `bba-synth`), so it is free to use the engine however it likes.

## Build

Needs Rust with the `wasm32-unknown-unknown` target, `wasm-bindgen-cli` (same version as the `wasm-bindgen` crate in `Cargo.lock`) and Node 20+.

```sh
node build.mjs                 # every game, both renderers -> dist/
node build.mjs dam --only webgpu
node build.mjs --release       # smaller LTO build (minutes; for a final release)
node dev.mjs dam               # http://localhost:8080/games/dam/?gpu=1, rebuilds + reloads on save
bash games/dam/game/play.sh    # native desktop window (fastest loop)
node publish.mjs [--push]      # build, then commit dist/ to the main branch
```

Every crate shares one Cargo workspace and one `target/` (one directory per renderer), so the engine compiles once for all games. The first build takes about 5 minutes per renderer. After that, changing a game or a package rebuilds in about 20–30 s (cargo about 11 s, wasm-bindgen about 11 s per renderer; both renderers build in parallel). If a game's Rust didn't change, its wasm-bindgen output is reused from `target/<renderer>/bba-out/`.

`dist/` ships gzipped wasm (`*_bg.wasm.gz`, about 13 MB per renderer) because GitHub Pages can't set `Content-Encoding`. The host page unzips it.

## Tests

The tests drive the real build in Chrome (Playwright) through the page's `BBATEST` hooks. They need Google Chrome installed (or `CHROME=<path>`) and a build in `dist/`.

```sh
cd tests && npm install && cd ..
node build.mjs dam --only webgpu
node tests/run.mjs             # play, dam, progress, pause, coop (about 10 minutes)
node tests/pause.mjs           # one test; --gl for WebGL2 on the CPU, --dist=<dir> for another build
node tests/coop.mjs --signal=http://127.0.0.1:8787   # co-op through a local signal worker instead of the relay
node tests/live.mjs            # the deployed site, after publishing
node tests/brokers.mjs         # which public MQTT brokers work for the relay
```

Each prints PASS/FAIL lines and exits non-zero on a failure. Screenshots go to `tests/out/<test>/`. `tests/lib.mjs` has the shared harness (serving `dist/`, starting Chrome, and helpers such as `cmd`, `state`, `ui`). Some ranged-weapon checks in `progress` are flaky (a different weapon misses now and then).

## Conventions

- Everything a teammate needs lives in this repo: code, tests, tools and their docs.
- When a change replaces something, remove the old version in the same change (old modes, aliases, unused fields, flags). Builds stay warning-free. Design notes (`BLUEPRINT.md`) are kept on purpose.

## Adding a game

1. `games/<slug>/game.json`: `{ "title": "…", "crate": "<crate>", "renderers": ["webgpu", "webgl2"] }` (optional `bg` and `accent` colour the loader).
2. `games/<slug>/game/`: a binary crate with `webgpu` / `webgl2` features (copy DAM's `Cargo.toml`). Start it with `bba_app::ArcadeApp { title, clear, gravity, sounds, controls }.build()`, then add your plugins. Read input through `bba_input::Controls`, so the pause menu can rebind it.
3. Add a card to the `GAMES` list in `site/index.html`.

## Co-op

Co-op connects players' browsers directly over WebRTC, and gameplay traffic never touches a server. Only the handshake, a few messages when someone joins, needs a go-between. There are two, chosen by `"signal"` in `arcade.json`:

**Public relay (default, `"signal": ""`).** No server of our own: the handshake goes over free public MQTT brokers (EMQX and HiveMQ; see `packages/net/src/relay.rs`). Invite-only rooms by code work out of the box on GitHub Pages. Trade-offs: anyone watching the public topics can see handshakes (including players' IP addresses, as in any WebRTC handshake; the game traffic itself is encrypted), the brokers are free services with no uptime promise, and there is no TURN, so a few strict networks can't connect. `"relays": ["wss://…/mqtt", …]` in `arcade.json` replaces the broker list.

**Signal worker (`"signal": "<worker URL>"`).** `packages/signal-worker` is a Cloudflare Worker (free plan) for when you're ready to run your own. Its Durable Objects hold each room's connections in memory only; nothing is stored. This is where TURN, and later public room lists (with a database such as D1), go. It serves:

- `/api/room/CODE`: rooms, matchbox protocol (`/api/room/CODE/status`: is someone hosting?);
- `/api/ice`: STUN, plus TURN if configured.

```sh
cd packages/signal-worker
npm install
npx wrangler login
npm run deploy                 # -> https://bba-arcade-signal.<you>.workers.dev
```

Then put that URL in `arcade.json` (`"signal"`) and publish again. A page URL can override the setting with `?signal=<url>`, or `?signal=relay` for the relay. For local tests, run `npm run dev` in `packages/signal-worker` and open a game with `?signal=http://127.0.0.1:8787` (or `node tests/coop.mjs --signal=http://127.0.0.1:8787`).

**Optional TURN relay** (worker only). A few strict networks can't connect directly without TURN. Create a TURN key in the Cloudflare dashboard (Realtime → TURN). Then, in `packages/signal-worker`, run `npx wrangler secret put TURN_KEY_ID` and `npx wrangler secret put TURN_KEY_API_TOKEN`.
