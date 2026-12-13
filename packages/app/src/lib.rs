//! bba-app: the boilerplate every arcade game starts with, in one call.
//!
//! ```ignore
//! fn main() {
//!     bba_app::ArcadeApp { title: "DAM", clear: 0xc4e4f2, gravity: -20.0, sounds: SOUNDS, controls: CONTROLS }
//!         .run(|app| { app.add_plugins(MyGamePlugins); });
//! }
//! ```
//!
//! What you get:
//! - Bevy's default plugins with the window bound to the page's `<canvas id="bevy">` (browser) or a desktop window
//! - Rapier physics in the fixed schedule at 60 Hz, one substep, with the gravity you ask for
//! - `bba_web::BridgePlugin` (the bus), `bba_ui::UiPlugin` (fonts, toasts, world labels, widgets),
//!   `bba_synth::SynthPlugin` with your sound table, and `bba_juice::JuicePlugin` (particles, pop, squash, shake)
//! - `bba_input::InputPlugin` with your controls (rebindable in the pause menu, saved per game)
//! - the Display settings applied for you: shadows (every `DirectionalLight`) and bloom (every camera's `Bloom`)
//! - [`Launch`] options from the command line (desktop) or the page URL (browser): record a session to a [`tape`],
//!   replay one (headless, stopping at a frame), and serve the Bevy Remote Protocol ([`remote`], feature `remote`)
//! - [`ArcadeApp::headless`] + [`sim::Sim`]: the game without a window or GPU, stepped by tests
pub mod sim;
pub mod tape;
#[cfg(all(feature = "remote", not(target_arch = "wasm32")))]
pub mod remote;

use bba_core::hex;
use bba_web::Settings;
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

pub struct ArcadeApp {
    pub title: &'static str,
    /// the clear colour behind everything (0xRRGGBB)
    pub clear: u32,
    /// m/s² along Y (Earth is -9.81; arcade games often feel better heavier)
    pub gravity: f32,
    /// the game's sound recipes (see bba-synth)
    pub sounds: &'static [bba_synth::Sound],
    /// the game's controls and their default keys (see bba-input)
    pub controls: &'static [bba_input::Control],
}

#[derive(Resource)]
struct Gravity(f32);

/// how to run, from the command line (desktop) or the page URL (browser):
/// `--record <file>` / `?record=1`, `--replay <file>`, `--until <frame>`, `--headless`, `--remote`
#[derive(Default, Clone, Debug)]
pub struct Launch { pub record: Option<String>, pub replay: Option<String>, pub until: Option<u64>, pub headless: bool, pub remote: bool }
impl Launch {
    pub fn from_env() -> Launch {
        #[cfg(target_arch = "wasm32")]
        { Launch { record: bba_web::url_flag("record").then(String::new), ..default() } }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let a: Vec<String> = std::env::args().collect();
            let val = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
            Launch { record: val("--record"), replay: val("--replay"), until: val("--until").and_then(|v| v.parse().ok()),
                headless: a.iter().any(|x| x == "--headless"), remote: a.iter().any(|x| x == "--remote") }
        }
    }
}

impl ArcadeApp {
    /// the whole program: read the [`Launch`] options, build the app, let the game add itself, run
    pub fn run(self, game: impl FnOnce(&mut App)) -> AppExit {
        let l = Launch::from_env();
        let title = self.title.to_lowercase();
        let tape = l.replay.as_ref().map(|p| std::fs::read_to_string(p).map_err(|e| e.to_string()).and_then(|s| tape::Tape::from_json(&s))
            .unwrap_or_else(|e| panic!("can't read the tape {p}: {e}")));
        // a replay sees the saves the recording saw (and never touches the real ones); a recording notes them
        if let Some(t) = &tape { bba_web::persist::use_memory(t.store.iter().filter_map(|(k, v)| Some((k.clone(), v.clone()?))).collect()); }
        if l.record.is_some() { bba_web::persist::start_journal(); }
        let mut app = if l.headless { self.headless_with(true) } else { self.build() };
        game(&mut app);
        if let Some(p) = &l.record { app.add_plugins(tape::RecordPlugin { game: title, path: (!p.is_empty()).then(|| p.into()) }); }
        let replaying = tape.is_some();
        if let Some(t) = tape { app.add_plugins(tape::ReplayPlugin { tape: t, until: l.until }); }
        #[cfg(all(feature = "remote", not(target_arch = "wasm32")))]
        if l.remote { remote::add(&mut app); }
        #[cfg(not(all(feature = "remote", not(target_arch = "wasm32"))))]
        if l.remote { warn!("--remote needs a build with the `remote` feature"); }
        // headless: a replay runs as fast as it can, live play at 60 frames a second
        let wait = if replaying { std::time::Duration::ZERO } else { std::time::Duration::from_secs_f64(1.0 / 60.0) };
        if l.headless { app.add_plugins(bevy::app::ScheduleRunnerPlugin::run_loop(wait)); }
        app.run()
    }

    /// the app with a window (the browser canvas or a desktop window)
    pub fn build(self) -> App {
        let window = WindowPlugin {
            primary_window: Some(Window {
                title: self.title.into(),
                canvas: Some("#bevy".into()),
                fit_canvas_to_parent: true,
                prevent_default_event_handling: true,
                ..default()
            }),
            ..default()
        };
        self.make(DefaultPlugins.set(window))
    }

    /// the app without a window or GPU: for tests ([`sim::Sim`]) and headless replays. Saves stay in memory.
    pub fn headless(self) -> App { self.headless_with(false) }

    /// `log`: Bevy's log output (a headless program wants it; tests run many apps in one process, so they don't)
    fn headless_with(self, log: bool) -> App {
        use bevy::render::{RenderPlugin, settings::WgpuSettings};
        if bba_web::persist::journal().is_empty() { bba_web::persist::use_memory(Default::default()); }
        let plugins = DefaultPlugins.build()
            .set(WindowPlugin { primary_window: None, exit_condition: bevy::window::ExitCondition::DontExit, close_when_requested: false, ..default() })
            .set(RenderPlugin { render_creation: WgpuSettings { backends: None, ..default() }.into(), ..default() })
            .disable::<bevy::winit::WinitPlugin>();
        if log { self.make(plugins) } else { self.make(plugins.disable::<bevy::log::LogPlugin>()) }
    }

    fn make(self, base: impl PluginGroup) -> App {
        let mut app = App::new();
        app.insert_resource(ClearColor(hex(self.clear)))
            .add_plugins(base)
            .add_plugins(RapierPhysicsPlugin::<NoUserData>::default().in_fixed_schedule())
            .insert_resource(Time::<Fixed>::from_hz(60.0))
            .insert_resource(TimestepMode::Fixed { dt: 1.0 / 60.0, substeps: 1 })
            .insert_resource(Gravity(self.gravity))
            .add_plugins(bba_web::BridgePlugin)
            .add_plugins(bba_input::InputPlugin { controls: self.controls, save_key: format!("{}_keys", self.title.to_lowercase()) })
            .add_plugins((bba_ui::UiPlugin, bba_synth::SynthPlugin { sounds: self.sounds }, bba_juice::JuicePlugin))
            .add_systems(Update, gravity)
            .add_systems(PostUpdate, (shadows, bloom));
        app
    }
}

/// Rapier's config entity appears after startup: set the gravity once it exists
fn gravity(g: Res<Gravity>, mut q: Query<&mut RapierConfiguration>, mut done: Local<bool>) {
    if *done { return; }
    for mut c in &mut q { c.gravity = Vec3::Y * g.0; *done = true; }
}

/// shadows on or off for every sun (new ones too)
fn shadows(set: Res<Settings>, mut q: Query<&mut DirectionalLight>) {
    for mut l in &mut q {
        if (set.is_changed() || l.is_added()) && l.shadow_maps_enabled != set.shadows { l.shadow_maps_enabled = set.shadows; }
    }
}

/// the bloom a camera had, kept while bloom is off
#[derive(Component)]
struct KeptBloom(Bloom);

fn bloom(mut cmd: Commands, set: Res<Settings>, on: Query<(Entity, &Bloom)>, off: Query<(Entity, &KeptBloom)>) {
    if set.bloom {
        for (e, k) in &off { cmd.entity(e).insert(k.0.clone()).remove::<KeptBloom>(); }
    } else {
        for (e, b) in &on { cmd.entity(e).insert(KeptBloom(b.clone())).remove::<Bloom>(); }
    }
}
