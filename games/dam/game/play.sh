#!/usr/bin/env bash
# Native desktop dev build: edit -> `bash play.sh` -> playing in seconds (Bevy is dynamically linked).
# Extra arguments go to the game: `bash play.sh --play` skips the title screen.
# The browser build is `node dev.mjs dam` at the repo root (auto-rebuild + reload).
cd "$(dirname "$0")" && CARGO_TARGET_DIR=../../../target/native exec cargo run -p dam --features dyn -- "$@"
