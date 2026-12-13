//! Arcs: progress rings and timers drawn by a tiny UI shader (`arc.wesl`, embedded).
//!
//! ```ignore
//! let m = arcs.add(Arc::new(Color::WHITE, 5.0));
//! cmd.spawn((Node { width: Val::Px(48.0), height: Val::Px(48.0), ..default() }, MaterialNode(m.clone()), ArcProgress(0.0)));
//! // later: set ArcProgress(0.4) and the arc follows
//! ```
use bevy::asset::embedded_asset;
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;

/// the material: colour, and `p` = (progress 0..1, stroke px, radius px or 0 to fit, unused)
#[derive(AsBindGroup, Asset, TypePath, Debug, Clone)]
pub struct Arc {
    #[uniform(0)]
    pub color: LinearRgba,
    #[uniform(1)]
    pub p: Vec4,
}
impl Arc {
    /// a full ring with this stroke width
    pub fn new(color: Color, stroke: f32) -> Self { Arc { color: color.into(), p: Vec4::new(1.0, stroke, 0.0, 0.0) } }
}
impl UiMaterial for Arc {
    fn fragment_shader() -> ShaderRef { "embedded://bba_ui/arc.wesl".into() }
}

/// drive an arc node: progress (0..1) and colour; the material follows when either changes
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct ArcProgress { pub k: f32, pub color: Color }

pub struct ArcPlugin;
impl Plugin for ArcPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "arc.wesl");
        app.add_plugins(UiMaterialPlugin::<Arc>::default()).add_systems(PostUpdate, follow);
    }
}

fn follow(q: Query<(&ArcProgress, &MaterialNode<Arc>), Changed<ArcProgress>>, mut mats: ResMut<Assets<Arc>>) {
    for (a, m) in &q {
        if let Some(mut mat) = mats.get_mut(&m.0) { mat.p.x = a.k.clamp(0.0, 1.0); mat.color = a.color.into(); }
    }
}
