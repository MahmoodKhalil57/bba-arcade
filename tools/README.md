# Tools: finding out what the game is doing

Three ways in, from cheapest to deepest. All of them work from a terminal, so a person or a coding agent can use them.

## 1. Fail fast: invariants and debug assertions

Local builds, `cargo test` and the browser tests keep our crates' debug assertions on: `debug_assert!`, and each
game's invariant checks (DAM: `games/dam/game/src/invariants.rs`: held things, NaN positions, broken dam columns...).
A broken rule panics on the frame it broke, naming the entity. `node publish.mjs` builds without them.

## 2. Record, replay, time travel

A **tape** is a session's random seed, its saved data and, for every frame, its length and inputs (keys, mouse,
page commands, UI clicks). The game is deterministic on one thread, so replaying a tape lands on the same state frame
for frame (`games/dam/game/tests/sim.rs` checks that).

```sh
cargo run -p dam --features dyn --profile fast -- --record bug.tape.json     # play; the tape is written as you go
cargo run -p dam --features dyn --profile fast -- --replay bug.tape.json     # watch it again in a window
BBA_TAPE_OUT=t.json cargo test -p dam --features dyn --profile fast --test sim -- a_replay   # a test's session
```

In the browser: open the game with `?record=1`; `BBATEST.cmd('tape')` puts the tape in `BBATEST.EV.tape`.

**Time travel** replays a tape headless and stops at a frame, then lets you look around over the Bevy Remote Protocol:

```sh
node tools/brp.mjs replay bug.tape.json --until 1200    # builds if needed, replays, stops at frame 1200
node tools/brp.mjs query Beaver pos hp held             # any reflected component (Beaver, Thing, Enemy...)
node tools/brp.mjs res Dam cols                          # any reflected resource (Dam, Prog, Geo...)
node tools/brp.mjs cmd state && node tools/brp.mjs event state   # the game's own state dump
node tools/brp.mjs goto 1500                             # forward: steps on
node tools/brp.mjs goto 900                              # back: replays from the start to 900 (seconds, headless)
node tools/brp.mjs res Prog coins 500                    # change something and step on to see what follows
node tools/brp.mjs stop
```

`node tools/brp.mjs start` does the same with a live (unrecorded) headless game; `--window` shows it.
`node tools/brp.mjs` alone lists every verb. The game must be a desktop dev build (`--features dyn`, which includes
the protocol) started with `--remote`; the tool starts it for you. Only types registered for reflection are visible
(DAM registers its main ones in `games/dam/game/src/lib.rs`; add `#[derive(Reflect)]` and `register_type` for more).

## 3. A native debugger

For stepping through Rust code itself, use the desktop build (`--features dyn`) under a native debugger:

- **Windows**: WinDbg (`winget install Microsoft.WinDbg`). Its *Time Travel Debugging* records a run and steps
  backwards; recording needs an administrator prompt (`TTD.exe -out trace <dam.exe>`), replaying the trace doesn't.
  `cdb`, the console debugger in the same package, takes scripted commands, so an agent can drive it.
- **Linux**: `rr record` / `rr replay` (time travel) under `gdb`, or plain `rust-gdb` / `rust-lldb`.
- **VS Code**: the CodeLLDB extension debugs the desktop build with breakpoints.

Usually the tape is the better first step: it reproduces the bug exactly, and the remote protocol shows the world's
state at any frame without a debugger.

## Other tools here

- `tests/brokers.mjs`: which public MQTT brokers work for the co-op relay.
- `../check.mjs`: every check before a change goes in (see the root README).
