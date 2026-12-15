# BBA Arcade packages

Reusable crates every arcade game builds on. Each is a normal Rust library in the workspace, documented in its `lib.rs` (`cargo doc -p <name> --open`). A game depends on the ones it needs with `<name>.workspace = true`.

| Crate | Folder | What it gives you |
| --- | --- | --- |
| `bba-app` | `app/` | One call to start a game: window bound to the page canvas, Rapier at a fixed 60 Hz, and the bus, input, UI, synth and juice plugins. It also applies the shadow and bloom settings, and handles the launch options: record a session to a tape and replay it (`tape`), run headless, serve the Bevy Remote Protocol (`remote`). `sim::Sim` runs a game headless for tests. |
| `bba-web` | `web-bridge/` | The platform layer. Game code calls plain functions (`toast`, `sfx_at`, `float_text`, `event`, `say`, `labels`, `hud`, `view`, `capture`). They arrive as Bevy messages and resources, so the browser and desktop builds behave the same. Also commands in (`UiCmd`), co-op echo of effects (`echo`), key-value saves (`persist`: localStorage or JSON files), and the player's `Settings` (volume, mouse sensitivity, field of view, shadows, bloom...), saved between visits. |
| `bba-input` | `input/` | Named, rebindable controls. Games ask for actions (`c.just_pressed("jump")`), never keys. Two bindings per control (keys or mouse buttons), saved per game. |
| `bba-ui` | `ui/` | Game UI in Bevy, no HTML. A theme with embedded fonts (Lilita One, Nunito; OFL), HTML-flavoured rich text (`<kbd>@grab</kbd>Grab <b>log</b>`: `@grab` shows whatever key is bound to `grab`), panels, bars, buttons, sliders, text fields, progress arcs (a small UI shader), toasts, floating numbers, world-space labels, speech bubbles, name tags, and fades/flashes/tints. Also the pause menu every game gets: Esc opens Resume / Settings / the game's quit button, and Settings has Display, Audio and Controls tabs (rebinding included). Tests drive menus with the `press`, `slide`, `type`, `pause` and `ui` commands. |
| `bba-synth` | `synth/` | Sound with no audio files. Each sound is a few lines of tones and filtered noise, played through WebAudio from Rust, with pitch pools, cooldowns, distance falloff, stereo panning, a reverb room and an underwater filter. |
| `bba-net` | `net/` | Co-op between browsers: direct WebRTC (matchbox) with room codes (`rooms::host` / `rooms::join`) over public MQTT brokers (`relay`, no server needed) or the signal worker, plus transparent `wss://` tunnel rooms (`tunnel` + `helper`) when the host runs `bba-host`, and smoothing for networked transforms. |
| `bba-host` | `host-helper/` | Standalone zero-dependency Host Helper binary (`bba-host`, ~400 KB) downloaded from the arcade homepage. Runs a local WebSocket room hub and opens a free zero-account Cloudflare Quick Tunnel (SSH fallback) so every arcade game can host across strict networks with zero setup for guests. |
| `bba-juice` | `juice/` | Game feel: pop-in, squash-and-stretch, particle bursts, explosions, camera shake, and a first-person camera feel (head bob, landing dip, lean, FOV kick). |
| `bba-nature` | `nature/` | Stylized outdoors: water (depth tint, shore foam, pixel crunch), a sky dome (sun, clouds, stars), wind-swept grass that bends around players, and a hover outline. WESL shaders are embedded. |
| `bba-lowpoly` | `lowpoly/` | Flat-shaded low-poly models as data (node trees with tags and rigs), cached meshes and materials, and heightfield terrain meshes and colliders. |
| `bba-core` | `core/` | Small shared helpers: clamp/lerp/smoothing, angles, value noise and fbm, a seedable RNG, hex colours. |

Not Rust crates:

- `web/host.html`: the page every game is served with (`build.mjs` fills it in from `game.json`). It only loads the wasm. The game draws everything else.
- `signal-worker/`: the optional Cloudflare Worker for co-op handshakes (see the root README).

## A minimal game

```rust
use bba_input::{Control, Controls, key};
use bba_synth::{Sound, Wave};
use bevy::prelude::*;

const SOUNDS: &[Sound] = &[Sound::new("coin", |v| v.tone(880.0, 0.1, Wave::Triangle, 0.1))];
const JUMP: Control = Control::new("jump", "Jump", &[key(KeyCode::Space)]);
const CONTROLS: &[Control] = &[JUMP];

fn main() {
    bba_app::ArcadeApp { title: "My Game", clear: 0x87ceeb, gravity: -9.81, sounds: SOUNDS, controls: CONTROLS }.run(|app| {
        app.add_systems(Startup, |mut cmd: Commands, th: Res<bba_ui::Theme>| {
            cmd.spawn(Camera2d);
            cmd.spawn(th.rich("<kbd>@jump</kbd>to <b>jump</b>", bba_ui::Face::Body, 18.0, th.c.text));
        })
        .add_systems(Update, |c: Controls| if c.just_pressed(JUMP) { bba_web::sfx("coin", 0.0); });
    });
}
```

Then call `bba_web::toast("hello", false, 2000)` or `bba_web::sfx("coin", 0.0)` from any system. Esc already opens the pause menu, and the jump key can be rebound there.

## Conventions

- Packages never depend on a game. If a package needs game data, the game passes it in (a plugin field, a resource, a callback).
- Browser-only code sits behind `cfg(target_arch = "wasm32")` with a desktop stand-in. Games compile and run natively (`--features dyn` for fast desktop iteration) with no `cfg`s of their own.
- Effects that guests in a co-op game should also see go through `bba_web::echo`. They are sent automatically while hosting.
