//! Full-screen effects: a fade to black (level changes), a coloured edge flash (damage) and a tint (under water).
//!
//! ```ignore
//! fn hurt(mut fx: ResMut<ScreenFx>) { fx.flash(Color::srgba(1.0, 0.16, 0.08, 0.6)); }
//! fn travel(mut fx: ResMut<ScreenFx>) { fx.fade = true; }
//! ```
use bevy::prelude::*;
use bevy::ui::{ColorStop, RadialGradient, RadialGradientShape, UiPosition};

#[derive(Resource)]
pub struct ScreenFx {
    /// fade to black (eases over 0.6 s)
    pub fade: bool,
    /// edge tint on (eases over 0.25 s), and its colour
    pub tint: bool,
    pub tint_color: Color,
    flash: f32,
    flash_color: Color,
    fade_k: f32,
    tint_k: f32,
}
impl Default for ScreenFx {
    fn default() -> Self { ScreenFx { fade: false, tint: false, tint_color: Color::srgba(0.04, 0.16, 0.24, 0.55), flash: 0.0, flash_color: Color::NONE, fade_k: 0.0, tint_k: 0.0 } }
}
impl ScreenFx {
    /// a quick glow at the screen edges that fades in 0.35 s
    pub fn flash(&mut self, color: Color) { self.flash = 1.0; self.flash_color = color; }
}

#[derive(Component)]
struct FadeNode;
#[derive(Component)]
struct FlashNode;
#[derive(Component)]
struct TintNode;

pub struct FxPlugin;
impl Plugin for FxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ScreenFx>().add_systems(Startup, setup).add_systems(PostUpdate, update.before(bevy::ui::UiSystems::Prepare));
    }
}

fn full() -> Node { Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() } }

fn setup(mut cmd: Commands) {
    cmd.spawn((full(), BackgroundColor(Color::NONE), GlobalZIndex(100), FadeNode, Name::new("fade")));
    cmd.spawn((full(), GlobalZIndex(-5), FlashNode, Visibility::Hidden, Name::new("flash")));
    cmd.spawn((full(), GlobalZIndex(-6), TintNode, Visibility::Hidden, Name::new("tint")));
}

fn edge(color: Color, k: f32, from: f32) -> BackgroundGradient {
    BackgroundGradient(vec![RadialGradient::new(UiPosition::CENTER, RadialGradientShape::FarthestCorner,
        vec![ColorStop::percent(color.with_alpha(0.0), from), ColorStop::percent(color.with_alpha(color.alpha() * k), 100.0)]).into()])
}

fn update(mut cmd: Commands, time: Res<Time>, mut fx: ResMut<ScreenFx>, mut fade: Query<&mut BackgroundColor, With<FadeNode>>,
    flash: Query<(Entity, &Visibility), With<FlashNode>>, tint: Query<(Entity, &Visibility), (With<TintNode>, Without<FlashNode>)>) {
    let dt = time.delta_secs();
    let fx = &mut *fx;
    let step = |k: &mut f32, on: bool, secs: f32| { *k = if on { (*k + dt / secs).min(1.0) } else { (*k - dt / secs).max(0.0) }; };
    let (f0, t0) = (fx.fade_k, fx.tint_k);
    step(&mut fx.fade_k, fx.fade, 0.6);
    step(&mut fx.tint_k, fx.tint, 0.25);
    if (fx.fade_k - f0).abs() > f32::EPSILON && let Ok(mut bg) = fade.single_mut() { bg.0 = Color::srgba(0.0, 0.0, 0.0, fx.fade_k); }
    if let Ok((e, vis)) = flash.single() {
        if fx.flash > 0.0 {
            fx.flash = (fx.flash - dt / 0.35).max(0.0);
            cmd.entity(e).insert((edge(fx.flash_color, fx.flash, 35.0), Visibility::Inherited));
        } else if *vis != Visibility::Hidden { cmd.entity(e).insert(Visibility::Hidden); }
    }
    if let Ok((e, vis)) = tint.single() && ((fx.tint_k - t0).abs() > f32::EPSILON || (fx.tint_k > 0.0) != (*vis != Visibility::Hidden)) {
        if fx.tint_k > 0.0 { cmd.entity(e).insert((edge(fx.tint_color, fx.tint_k, 30.0), Visibility::Inherited)); }
        else { cmd.entity(e).insert(Visibility::Hidden); }
    }
}
