//! A game running headless (no window, no GPU) at a fixed 60 frames a second, driven by code: the fast way to test
//! gameplay. Seconds of play run in milliseconds, and the same inputs always give the same result.
//!
//! ```ignore
//! let mut sim = Sim::new(game(ArcadeApp { .. }.headless()));
//! sim.secs(1.0);
//! sim.hold(Input::Key(KeyCode::KeyW), 0.5);
//! assert!(sim.world().query::<&Beaver>()...);
//! ```
use crate::tape::{FrameNo, Replay, ReplayPlugin, Tape, single_threaded};
use bba_input::Input;
use bevy::ecs::message::Message;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use bevy::input::mouse::{MouseButtonInput, MouseMotion};
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use std::time::Duration;

pub const FPS: f32 = 60.0;

/// The platform bus and the in-memory saves are one per process: two games running at once (parallel tests) would
/// read each other's messages. Every Sim holds this lock, so the games in one test binary take turns.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub struct Sim { pub app: App, _turn: std::sync::MutexGuard<'static, ()> }

fn turn() -> std::sync::MutexGuard<'static, ()> {
    let g = ONE_AT_A_TIME.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    bba_web::clear_bus();
    bba_web::persist::use_memory(Default::default());
    g
}

impl Sim {
    /// finish setting up `app` (built with [`crate::ArcadeApp::headless`] plus the game's plugins) and run its first frame
    pub fn new(mut app: App) -> Sim {
        let t = turn();
        bba_core::seed_rnd(1);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(1.0 / FPS)));
        app.finish();
        app.cleanup();
        single_threaded(&mut app);
        let mut sim = Sim { app, _turn: t };
        sim.frames(1);
        sim
    }
    /// replay `tape` up to frame `until` (or its end); the returned sim stands at that frame
    pub fn replay(mut app: App, tape: Tape, until: Option<u64>) -> Sim {
        let t = turn();
        bba_web::persist::use_memory(tape.store.iter().filter_map(|(k, v)| Some((k.clone(), v.clone()?))).collect());
        app.add_plugins(ReplayPlugin { tape, until });
        app.finish();
        app.cleanup();
        let mut sim = Sim { app, _turn: t };
        while !sim.app.world().resource::<Replay>().paused { sim.app.update(); }
        sim
    }
    pub fn frames(&mut self, n: u32) { for _ in 0..n { self.app.update(); } }
    pub fn secs(&mut self, s: f32) { self.frames((s * FPS).ceil() as u32); }
    pub fn frame_no(&self) -> u64 { self.app.world().get_resource::<FrameNo>().map_or(0, |f| f.0) }

    pub fn world(&mut self) -> &mut World { self.app.world_mut() }
    pub fn res<R: Resource>(&self) -> &R { self.app.world().resource::<R>() }
    pub fn send<M: Message>(&mut self, m: M) { self.app.world_mut().write_message(m); }
    /// a command as the page would send it (`BBATEST.cmd`)
    pub fn command(&mut self, cmd: &str, arg: &str) { bba_web::command(cmd, arg); }

    fn button(&mut self, i: Input, down: bool) {
        let state = if down { ButtonState::Pressed } else { ButtonState::Released };
        let window = Entity::PLACEHOLDER;
        match i {
            Input::Key(k) => self.send(KeyboardInput { key_code: k, logical_key: Key::Unidentified(NativeKey::Unidentified), state, text: None, repeat: false, window }),
            Input::Mouse(b) => self.send(MouseButtonInput { button: b, state, window }),
        }
    }
    pub fn press(&mut self, i: Input) { self.button(i, true); }
    pub fn release(&mut self, i: Input) { self.button(i, false); }
    /// press, one frame, release, one frame
    pub fn tap(&mut self, i: Input) { self.press(i); self.frames(1); self.release(i); self.frames(1); }
    /// hold for `s` seconds, then release
    pub fn hold(&mut self, i: Input, s: f32) { self.press(i); self.secs(s); self.release(i); self.frames(1); }
    pub fn mouse_move(&mut self, d: Vec2) { self.send(MouseMotion { delta: d }); }
}
