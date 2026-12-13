//! bba-app: the boilerplate every arcade game starts with, in one call.
//!
//! ```ignore
//! fn main() {
//!     bba_app::ArcadeApp { title: "DAM", clear: 0xc4e4f2, gravity: -20.0, sounds: SOUNDS, controls: CONTROLS }
//!         .build()
//!         .add_plugins(MyGamePlugins)
//!         .run();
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

impl ArcadeApp {
    pub fn build(self) -> App {
        let mut app = App::new();
        app.insert_resource(ClearColor(hex(self.clear)))
            .add_plugins(DefaultPlugins.set(WindowPlugin {
                primary_window: Some(Window {
                    title: self.title.into(),
                    canvas: Some("#bevy".into()),
                    fit_canvas_to_parent: true,
                    prevent_default_event_handling: true,
                    ..default()
                }),
                ..default()
            }))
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
