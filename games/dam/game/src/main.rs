//! DAM: build the best dam. A BBA Arcade game (Rust + Bevy + Rapier, compiled to WebAssembly).
//! The engine-level parts (bootstrap, platform bus, UI kit, synth, co-op transport, effects, shaders, models) are the
//! arcade packages in /packages; this crate is the game itself, including its HUD, title screen and sound recipes.
mod ai;
mod combat;
mod dam;
mod data;
mod debug;
mod econ;
mod gfx;
mod hud;
mod models;
mod net;
mod player;
mod save;
mod sounds;
mod things;
mod title;
mod world;


fn main() {
    bba_app::ArcadeApp { title: "DAM", clear: 0xc4e4f2, gravity: -20.0, sounds: sounds::SOUNDS, controls: player::CONTROLS }
        .build()
        .add_plugins((world::WorldPlugin, dam::DamPlugin, things::ThingsPlugin, player::PlayerPlugin, debug::DebugPlugin, econ::EconPlugin, ai::AiPlugin))
        .add_plugins((combat::CombatPlugin, save::SavePlugin, net::NetPlugin, gfx::GfxPlugin, title::TitlePlugin, hud::HudPlugin))
        .run();
}
