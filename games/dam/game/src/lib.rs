//! DAM: build the best dam. A BBA Arcade game (Rust + Bevy + Rapier, compiled to WebAssembly).
//! The engine-level parts (bootstrap, platform bus, UI kit, synth, co-op transport, effects, shaders, models) are the
//! arcade packages in /packages; this crate is the game itself, including its HUD, title screen and sound recipes.
//! `main.rs` runs it; the tests in `tests/` run it headless ([`bba_app::sim::Sim`]).
pub mod ai;
pub mod cmd;
pub mod combat;
pub mod dam;
pub mod data;
pub mod debug;
pub mod econ;
pub mod gfx;
pub mod hud;
pub mod invariants;
pub mod models;
pub mod net;
pub mod player;
pub mod save;
pub mod sounds;
pub mod things;
pub mod title;
pub mod world;

use bevy::prelude::*;

/// the arcade setup DAM runs on
pub fn arcade() -> bba_app::ArcadeApp {
    bba_app::ArcadeApp { title: "DAM", clear: 0xc4e4f2, gravity: -20.0, sounds: sounds::SOUNDS, controls: player::keys::ALL }
}

/// add the game to an app built by [`arcade`]
pub fn game(app: &mut App) {
    // reflected, so the Bevy Remote Protocol and inspectors can read and change them
    app.register_type::<player::Beaver>().register_type::<things::Thing>().register_type::<combat::Enemy>()
        .register_type::<dam::Dam>().register_type::<econ::Prog>().register_type::<world::Geo>();
    app.add_plugins((cmd::CmdPlugin, world::WorldPlugin, dam::DamPlugin, things::ThingsPlugin, player::PlayerPlugin, debug::DebugPlugin, econ::EconPlugin, ai::AiPlugin))
        .add_plugins((combat::CombatPlugin, save::SavePlugin, net::NetPlugin, gfx::GfxPlugin, title::TitlePlugin, hud::HudPlugin, invariants::InvariantsPlugin));
}
