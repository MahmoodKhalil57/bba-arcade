//! Record a session and replay it exactly: the bug report you can run.
//!
//! A [`Tape`] holds the random seed and, for every frame, its length and what came in from outside: keys, mouse
//! buttons and motion, page commands, UI clicks / slider moves / text field edits, and the [`Shell`] facts (pointer
//! lock, typing, co-op). Everything else is recomputed, so a replay lands on the same state frame for frame as long as
//! the schedule runs single-threaded (it always is on wasm; recording and replaying force it on the desktop).
//!
//! - Desktop: `--record <file>` writes a tape (every few seconds and on exit); `--replay <file>` plays one back,
//!   `--until <frame>` stops there (with `--headless` and `--remote`, to inspect it; see bba-app's README section).
//! - Browser: `?record=1`, then the `tape` command answers with a `tape` event holding the JSON.
//! - Tests: [`crate::sim::Sim::replay`].
use bba_input::{Input, input_code, parse_input};
use bba_ui::widgets::{Clicked, Slid, TextField};
use bba_web::{Shell, UiCmd};
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::{MouseButtonInput, MouseMotion};
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Resource, Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Tape {
    pub game: String,
    /// the [`bba_core::rnd`] seed
    pub seed: u32,
    /// what the game read from its saves (settings, save games): a replay starts from the same
    #[serde(default)]
    pub store: std::collections::HashMap<String, Option<String>>,
    pub frames: Vec<Frame>,
}

/// one frame's outside world (empty fields are left out of the JSON)
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Frame {
    /// seconds since the previous frame
    pub dt: f32,
    /// buttons: (input code as bba-input writes it, pressed, text the key typed)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub b: Vec<(String, bool, Option<String>)>,
    /// mouse motion
    #[serde(default, skip_serializing_if = "is_zero")]
    pub m: [f32; 2],
    /// page commands (cmd, arg)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub c: Vec<(String, String)>,
    /// UI outcomes: clicked button ids, (slider id, value), (text field id, new value)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub click: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slide: Vec<(String, f32)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub field: Vec<(String, String)>,
    /// the Shell after this frame, when it changed: [locked, want_capture, typing, online]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell: Option<[bool; 4]>,
}
fn is_zero(m: &[f32; 2]) -> bool { m[0] == 0.0 && m[1] == 0.0 }

impl Tape {
    pub fn to_json(&self) -> String { serde_json::to_string(self).unwrap_or_default() }
    pub fn from_json(s: &str) -> Result<Tape, String> { serde_json::from_str(s).map_err(|e| e.to_string()) }
}

/// frames run since the app started (the tape's frame index)
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameNo(pub u64);

fn shell_bits(s: &Shell) -> [bool; 4] { [s.locked, s.want_capture, s.typing, s.online] }

/// every schedule of the main app runs on one thread: the order systems draw random numbers in stays the same
pub fn single_threaded(app: &mut App) {
    use bevy::ecs::schedule::SingleThreadedExecutor;
    for (_, s) in app.world_mut().resource_mut::<Schedules>().iter_mut() { s.set_executor(SingleThreadedExecutor::new()); }
}

fn count_frames(mut n: ResMut<FrameNo>) { n.0 += 1; }

// ---------------------------------------------------------------- recording

/// records into the [`Tape`] resource; `path` (desktop) is written every few seconds and on exit
pub struct RecordPlugin { pub game: String, pub path: Option<std::path::PathBuf> }

#[derive(Resource)]
struct RecordTo { path: Option<std::path::PathBuf>, last_shell: [bool; 4], since_save: f32, fields: Vec<(String, String)> }

impl Plugin for RecordPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Tape { game: self.game.clone(), seed: bba_core::rnd_seed(), store: default(), frames: vec![] })
            .insert_resource(RecordTo { path: self.path.clone(), last_shell: [false; 4], since_save: 0.0, fields: vec![] })
            .init_resource::<FrameNo>()
            .add_systems(First, count_frames)
            .add_systems(PreUpdate, record_input.after(bevy::input::InputSystems))
            .add_systems(Last, (record_outcomes, save_tape).chain());
    }
    fn finish(&self, app: &mut App) {
        single_threaded(app);
        bba_core::seed_rnd(app.world().resource::<Tape>().seed);
    }
}

fn record_input(time: Res<Time<Real>>, mut tape: ResMut<Tape>, mut keys: MessageReader<KeyboardInput>, mut buttons: MessageReader<MouseButtonInput>, mut motion: MessageReader<MouseMotion>) {
    let mut f = Frame { dt: time.delta_secs(), ..default() };
    for k in keys.read() {
        if k.repeat { continue; }
        f.b.push((input_code(Input::Key(k.key_code)), k.state.is_pressed(), k.text.as_ref().map(|t| t.to_string())));
    }
    for b in buttons.read() { f.b.push((input_code(Input::Mouse(b.button)), b.state.is_pressed(), None)); }
    for m in motion.read() { f.m[0] += m.delta.x; f.m[1] += m.delta.y; }
    tape.frames.push(f);
}

fn record_outcomes(mut tape: ResMut<Tape>, mut rec: ResMut<RecordTo>, shell: Res<Shell>, mut cmds: MessageReader<UiCmd>, mut clicks: MessageReader<Clicked>,
    mut slid: MessageReader<Slid>, fields: Query<&TextField>) {
    let Some(f) = tape.frames.last_mut() else { return; };
    f.c.extend(cmds.read().map(|c| (c.cmd.clone(), c.arg.clone())));
    f.click.extend(clicks.read().map(|c| c.0.clone()));
    f.slide.extend(slid.read().map(|s| (s.0.clone(), s.1)));
    for t in &fields {
        match rec.fields.iter_mut().find(|(id, _)| *id == t.id) {
            Some((_, v)) if *v == t.value => {}
            Some((_, v)) => { v.clone_from(&t.value); f.field.push((t.id.clone(), t.value.clone())); }
            None => rec.fields.push((t.id.clone(), t.value.clone())),
        }
    }
    let s = shell_bits(&shell);
    if s != rec.last_shell { rec.last_shell = s; f.shell = Some(s); }
}

fn save_tape(time: Res<Time<Real>>, mut tape: ResMut<Tape>, mut rec: ResMut<RecordTo>, exit: MessageReader<AppExit>, mut cmds: MessageReader<UiCmd>) {
    tape.store = bba_web::persist::journal();
    if cmds.read().any(|c| c.cmd == "tape") { bba_web::event("tape", &tape.to_json()); }
    rec.since_save += time.delta_secs();
    if rec.since_save < 5.0 && exit.is_empty() { return; }
    rec.since_save = 0.0;
    let Some(p) = &rec.path else { return; };
    #[cfg(not(target_arch = "wasm32"))]
    if let Err(e) = std::fs::write(p, tape.to_json()) { warn!("can't write the tape to {}: {e}", p.display()); }
    // the browser has no files: the `tape` command hands the recording to the page instead
    #[cfg(target_arch = "wasm32")]
    warn_once!("recording to {} only works on the desktop", p.display());
}

// ---------------------------------------------------------------- replaying

/// plays a [`Tape`] back. Stops feeding it at `until` (or its end): from then on the world stands still
/// ([`Replay::paused`]) until [`Replay::until`] is moved on (the remote `bba/step` method does that).
pub struct ReplayPlugin { pub tape: Tape, pub until: Option<u64> }

#[derive(Resource)]
pub struct Replay { pub tape: Tape, pub until: u64, pub paused: bool }

impl Plugin for ReplayPlugin {
    fn build(&self, app: &mut App) {
        let until = self.until.unwrap_or(self.tape.frames.len() as u64).min(self.tape.frames.len() as u64);
        let first = self.tape.frames.first().map_or(1.0 / 60.0, |f| f.dt);
        app.insert_resource(Replay { tape: self.tape.clone(), until, paused: false })
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(first)))
            .init_resource::<FrameNo>()
            .add_systems(First, (count_replay_frames, feed_input).chain())
            .add_systems(PreUpdate, feed_ui.after(bba_web::BusSet).after(bba_input::RebindSet))
            .add_systems(Last, (feed_shell, next_dt).chain());
    }
    fn finish(&self, app: &mut App) {
        single_threaded(app);
        bba_core::seed_rnd(self.tape.seed);
    }
}

/// the frame number only moves while the replay plays (a stopped replay stays on its frame)
fn count_replay_frames(r: Res<Replay>, mut n: ResMut<FrameNo>) { if !r.paused { n.0 += 1; } }

/// this frame's entry, while the replay runs
fn current(r: &Replay, n: &FrameNo) -> Option<Frame> {
    if r.paused || n.0 == 0 || n.0 > r.until { return None; }
    r.tape.frames.get((n.0 - 1) as usize).cloned()
}

fn key_of(code: KeyCode, text: Option<&str>) -> Key {
    match code {
        KeyCode::Enter => Key::Enter, KeyCode::Backspace => Key::Backspace, KeyCode::Escape => Key::Escape, KeyCode::Tab => Key::Tab,
        _ => text.map_or(Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified), |t| Key::Character(t.into())),
    }
}

fn feed_input(r: Res<Replay>, n: Res<FrameNo>, mut keys: MessageWriter<KeyboardInput>, mut buttons: MessageWriter<MouseButtonInput>, mut motion: MessageWriter<MouseMotion>) {
    let Some(f) = current(&r, &n) else { return; };
    let window = Entity::PLACEHOLDER;
    for (code, down, text) in &f.b {
        let state = if *down { ButtonState::Pressed } else { ButtonState::Released };
        match parse_input(code) {
            Some(Input::Key(k)) => { keys.write(KeyboardInput { key_code: k, logical_key: key_of(k, text.as_deref()), state, text: text.as_deref().map(Into::into), repeat: false, window }); }
            Some(Input::Mouse(b)) => { buttons.write(MouseButtonInput { button: b, state, window }); }
            None => warn!("replay: unknown input {code:?}"),
        }
    }
    if !is_zero(&f.m) { motion.write(MouseMotion { delta: Vec2::from(f.m) }); }
    // press / slide / type only produce UI outcomes, and those are on the tape already
    for (c, a) in f.c { if !matches!(c.as_str(), "press" | "slide" | "type") { bba_web::ui_command(c, a); } }
}

fn feed_ui(r: Res<Replay>, n: Res<FrameNo>, mut clicks: MessageWriter<Clicked>, mut slid: MessageWriter<Slid>, mut fields: Query<&mut TextField>) {
    let Some(f) = current(&r, &n) else { return; };
    for id in f.click { clicks.write(Clicked(id)); }
    for (id, v) in f.slide { slid.write(Slid(id, v)); }
    for (id, v) in f.field { for mut t in &mut fields { if t.id == id { t.value.clone_from(&v); } } }
}

fn feed_shell(r: Res<Replay>, n: Res<FrameNo>, mut shell: ResMut<Shell>) {
    let Some(f) = current(&r, &n) else { return; };
    if let Some([locked, want_capture, typing, online]) = f.shell { *shell = Shell { locked, want_capture, typing, online }; }
}

/// the next frame's length; once the replay stops, time stands still
fn next_dt(mut r: ResMut<Replay>, n: Res<FrameNo>, mut strat: ResMut<TimeUpdateStrategy>) {
    if n.0 >= r.until && !r.paused { r.paused = true; info!("replay: stopped at frame {}", n.0); }
    let dt = if r.paused { 0.0 } else { r.tape.frames.get(n.0 as usize).map_or(0.0, |f| f.dt) };
    *strat = TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(dt));
}
