<img src="site/icon.svg" width="64" height="64" alt="">

# BBA Arcade

A small arcade of browser games written in Rust (Bevy), compiled to WebAssembly, and hosted as a static site.

| Game | Source | Play at |
| --- | --- | --- |
| **DAM**: beaver dam-building co-op | [`games/dam/`](games/dam/README.md) | `/games/dam/` |

## Branches

- **`source`**: everything needed to build the arcade (this README, the games, the packages, the build scripts). Work here.
- **`main`**: only the built site, ready for GitHub Pages (Settings → Pages → deploy from branch `main`, folder `/`). It is generated: `node publish.mjs` builds `dist/` and commits it to `main`, naming the source commit it came from. Never edit `main` by hand.

Both are checked out at once: the repo folder is `source`, and `dist/` (ignored by `source`) is a git worktree of `main`, made by the first build. A build writes straight into `main`'s files; `cd dist && git status` shows what a publish would change.

## Layout

```
games/<slug>/        a game: its own repository, as a git submodule (see Games as submodules)
  game.json          title, crate name, renderers, loader colours
  Cargo.toml, src/   the game: one Rust crate (HUD, menus and sounds included); tests/: its headless tests
packages/            reusable Rust crates every game builds on (see packages/README.md)
  web/host.html      the one page template every game is served with
  host-helper/       tiny zero-dependency `bba-host` binary: local room hub + free no-account Quick Tunnel
  signal-worker/     Cloudflare Worker: optional co-op signaling server (default is a public relay)
site/                the homepage (index.html, icon.svg)
tests/               browser tests (Playwright on the real build) and a relay broker probe
tools/               brp.mjs: inspect a running game, replay and time-travel through recordings (tools/README.md)
check.mjs            every check before a change goes in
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
bash games/dam/play.sh    # native desktop window (fastest loop)
node publish.mjs [--push]      # build, then commit dist/ (main's checkout) to the main branch
```

Every crate shares one Cargo workspace and one `target/` (one directory per renderer), so the engine compiles once for all games. The first build takes about 5 minutes per renderer. After that, changing a game or a package rebuilds in about 20–30 s (cargo about 11 s, wasm-bindgen about 11 s per renderer; both renderers build in parallel). If a game's Rust didn't change, its wasm-bindgen output is reused from `target/<renderer>/bba-out/`.

`dist/` ships gzipped wasm (`*_bg.wasm.gz`, about 13 MB per renderer) because GitHub Pages can't set `Content-Encoding`. The host page unzips it.

## Checks and tests

```sh
node check.mjs              # lints (desktop + wasm, warnings fail), dependency audit, JS types, unit + headless game tests
node check.mjs --quick      # lints + tests only
node check.mjs --browser    # ...then the browser tests too
```

**Headless game tests** (`games/<slug>/tests/`) run the real game with no window or GPU, 60 frames a second as
fast as the CPU goes: DAM's walk, dam, weapon, pause and replay tests play about a minute of game in 6 seconds, the
same way every time. They drive the game like a player (`bba_app::sim::Sim`: keys, mouse, page commands) and read
its state directly. This is where gameplay tests go.

```sh
cargo test -p dam --features dyn --profile fast --test sim
```

**Browser tests** (`tests/`) check what only a browser shows: WebGPU rendering, pointer lock, the HUD, WebRTC co-op.
They drive the real build in Chrome (Playwright) through the page's `BBATEST` hooks (typed in `tests/bbatest.d.ts`).
They need Google Chrome (or `CHROME=<path>`) and a build in `dist/`.

```sh
cd tests && npm install && cd ..
node build.mjs dam --only webgpu
node tests/run.mjs             # play, dam, progress, pause, coop (about 10 minutes)
node tests/pause.mjs           # one test; --gl for WebGL2 on the CPU, --dist=<dir> for another build
node tests/coop.mjs --signal=http://127.0.0.1:8787   # co-op through a local signal worker instead of the relay
node tests/live.mjs            # the deployed site, after publishing
node tests/brokers.mjs         # which public MQTT brokers work for the relay
```

Each prints PASS/FAIL lines and exits non-zero on a failure. Screenshots go to `tests/out/<test>/`.

**Debugging**: record a session and replay it exactly, stop at any frame, and inspect or change the world from the
terminal (`node tools/brp.mjs`). See [tools/README.md](tools/README.md).

## Conventions

- Everything a teammate needs lives in this repo: code, tests, tools and their docs.
- When a change replaces something, remove the old version in the same change (old modes, aliases, unused fields, flags). Builds stay warning-free. Design notes (`BLUEPRINT.md`) are kept on purpose.
- Let the compiler check it instead of a comment or a test:
  - names are constants or enums, not strings: controls (`keys::GRAB`), commands (`GameCmd`), settings (`Switch`, `Level`), widget ids;
  - modes are a state machine (`bba_web::Screen`: Title / Play / Paused), not a set of flags;
  - text from outside (page commands, saves) is parsed into a type once, at the edge, and a bad value is reported there.
- What must always hold is a `debug_assert!` or an invariant system (`games/dam/src/invariants.rs`): checked in local builds and tests, gone from the published game.
- Comments say why, not what; a doc comment on everything a package exports.
- Gameplay tests are headless (`tests/` in the game crate); browser tests only for what needs a browser.

## Adding a game

1. `games/<slug>/game.json`: `{ "title": "…", "crate": "<crate>", "renderers": ["webgpu", "webgl2"] }` (optional `bg` and `accent` colour the loader).
2. `games/<slug>/`: the game's crate next to game.json, with `webgpu` / `webgl2` features (copy DAM's `Cargo.toml` and `.cargo/config.toml`), ideally in its own repository added as a git submodule (see **Games as submodules**). Its `main` is `ArcadeApp { title, clear, gravity, sounds, controls }.run(add_your_plugins)` (see DAM's `lib.rs` / `main.rs`: the game is a library, so its headless tests can build it too). Read input through `bba_input::Controls`, so the pause menu can rebind it.
3. Add a card to the `GAMES` list in `site/index.html`.

## Games as submodules

Each game is its own repository, checked out here as a git submodule (`games/dam` is
[MahmoodKhalil57/dam](https://github.com/MahmoodKhalil57/dam)). A game is published in two places:

- **In the arcade**, at `/bba-arcade/games/<slug>/`, from whatever submodule commit the arcade records. To take a
  game's latest work: `git submodule update --remote games/dam`, commit the new pointer, `node publish.mjs --push`.
- **On its own**, at `/<repo>/` (DAM: https://mahmoodkhalil57.github.io/dam/), when its maintainer runs
  `node publish.mjs --push` in the game's repository. The same `source` / `main` + `dist/` worktree setup as here.

A game's `Cargo.toml` takes the arcade packages from this repository through git; here, `[patch]` in the root
`Cargo.toml` points them at the local `packages/`, so editing a package and the game together just works. A game's
build.mjs asks cargo where those packages are and uses this repository's build.mjs from there, so the build tools
stay in one place. Clone with `git clone --recurse-submodules` (or run `git submodule update --init` after cloning).

Working on a game from inside the arcade: `games/dam` is a normal checkout of the game's repository. Commit and push
there first, then commit the new submodule pointer here.

## Co-op

Co-op connects players' browsers directly over WebRTC, and gameplay traffic never touches a server. Only the handshake, a few messages when someone joins, needs a go-between. There are two, chosen by `"signal"` in `arcade.json`:

**Public relay (default, `"signal": ""`).** No server of our own: the handshake goes over free public MQTT brokers (EMQX and HiveMQ; see `packages/net/src/relay.rs`). Invite-only rooms by code work out of the box on GitHub Pages. Trade-offs: anyone watching the public topics can see handshakes (including players' IP addresses, as in any WebRTC handshake; the game traffic itself is encrypted), the brokers are free services with no uptime promise, and there is no shared TURN: a player whose network blocks direct connections needs a host with their own relay (below). `"relays": ["wss://…/mqtt", …]` in `arcade.json` replaces the broker list.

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

**Host Helper (no accounts, no server of ours, works on any network).** Some networks (mobile data, hotspots, strict routers, school Wi-Fi) block direct WebRTC connections. To host for friends on any network, the host downloads the tiny standalone `bba-host` helper (`packages/host-helper`, ~400 KB, zero dependencies) from the BBA Arcade homepage (`host/bba-host-windows.exe`) and double-clicks it. It runs a local WebSocket room hub, opens a free zero-account Cloudflare Quick Tunnel (`*.trycloudflare.com`, with `localhost.run` over SSH as fallback), and launches BBA Arcade in the browser with the helper pre-connected for every game. Guests still install nothing and just type the 5-letter room code (the host's browser announces the tunnel address over MQTT, and guests connect over standard `wss://` on port 443). Test locally: `node tests/coop.mjs --net=strict --helper`, or over a real public Quick Tunnel: `node tests/coop.mjs --net=strict --helper=live` (`tests/relay.mjs` tests the homepage and Settings → Online flow).

**Optional TURN relay for everyone** (worker only), so no host has to set one up. Create a TURN key in the Cloudflare dashboard (Realtime → TURN). Then, in `packages/signal-worker`, run `npx wrangler secret put TURN_KEY_ID` and `npx wrangler secret put TURN_KEY_API_TOKEN`.
