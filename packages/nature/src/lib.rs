//! bba-nature: a stylized outdoor look in three materials and one effect. Add [`NaturePlugin`], then:
//!
//! - **Sky** ([`SkyMat`] on [`sky_dome_mesh`]): banded gradient, hard pixel sun, drifting pixel clouds, stars at
//!   night. Keep the dome centred on the camera.
//! - **Water** ([`WaterMat`], built with [`water_material`]): two crossing sine waves, a depth tint read from a baked
//!   ground-height texture ([`height_texture`]), foam where it meets the shore, pixel sparkles.
//! - **Grass** ([`GrassMat`] on meshes from [`grass_chunks`]): blades that sway in the wind and bend away from up
//!   to 8 points ([`set_grass_benders`], e.g. players' feet).
//! - **Outline**: put the entity to highlight and its mesh entities in [`OutlineTarget`]; an inverted-hull outline
//!   follows it, pulsing gently.
//!
//! The shaders are WESL, embedded in the crate (`embedded://bba_nature/shaders/*.wesl`).
use bba_core::*;
use bevy::asset::{embedded_asset, RenderAssetUsages};
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, Extent3d, Face, TextureDimension, TextureFormat};
use bevy::shader::ShaderRef;

pub type WaterMat = ExtendedMaterial<StandardMaterial, WaterExt>;
pub type GrassMat = ExtendedMaterial<StandardMaterial, GrassExt>;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct WaterExt {
    #[uniform(100)] pub shallow: Vec4,
    #[uniform(100)] pub deep: Vec4,
    #[uniform(100)] pub foam: Vec4,
    /// x: area covered by the height texture (m), y: its size (texels), z: wave scale
    #[uniform(100)] pub info: Vec4,
    #[texture(101, sample_type = "float", filterable = false)] pub height: Handle<Image>,
}
impl MaterialExtension for WaterExt {
    fn vertex_shader() -> ShaderRef { "embedded://bba_nature/shaders/water.wesl".into() }
    fn fragment_shader() -> ShaderRef { "embedded://bba_nature/shaders/water.wesl".into() }
    fn enable_prepass() -> bool { false }
    fn enable_shadows() -> bool { false }
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct GrassExt {
    /// xyz: a point the grass bends away from, w: 1 if used
    #[uniform(100)] pub players: [Vec4; 8],
    #[uniform(100)] pub wind: Vec4,
}
impl MaterialExtension for GrassExt {
    fn vertex_shader() -> ShaderRef { "embedded://bba_nature/shaders/grass.wesl".into() }
    fn enable_prepass() -> bool { false }
    fn enable_shadows() -> bool { false }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct SkyMat {
    #[uniform(0)] pub zenith: Vec4,
    #[uniform(0)] pub horizon: Vec4,
    #[uniform(0)] pub sun_dir: Vec4,
    #[uniform(0)] pub sun_col: Vec4,
    /// rgb: cloud colour, a: how cloudy
    #[uniform(0)] pub cloud: Vec4,
    /// x: 1 at night (stars)
    #[uniform(0)] pub misc: Vec4,
}
impl Material for SkyMat {
    fn fragment_shader() -> ShaderRef { "embedded://bba_nature/shaders/sky.wesl".into() }
    fn enable_prepass() -> bool { false }
    fn enable_shadows() -> bool { false }
}
impl SkyMat {
    pub fn new(zenith: LinearRgba, horizon: LinearRgba, sun_dir: Vec3, sun: LinearRgba, night: bool) -> Self {
        SkyMat {
            zenith: lin4(zenith, 1.0), horizon: lin4(horizon, 1.0), sun_dir: sun_dir.normalize().extend(0.0), sun_col: lin4(sun, 1.0),
            cloud: if night { lin4(hexl(0x3a3f5a), 0.35) } else { lin4(hexl(0xffffff), 0.8) },
            misc: Vec4::new(if night { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0),
        }
    }
}

/// what to outline: `key` is the highlighted entity (changing it rebuilds the outline), `meshes` its mesh entities
#[derive(Resource, Default)]
pub struct OutlineTarget { pub key: Option<Entity>, pub meshes: Vec<Entity> }
#[derive(Resource, Default)]
struct OutlineSt { mat: Option<Handle<StandardMaterial>>, shown: Option<Entity>, hulls: Vec<Entity> }
#[derive(Component)]
struct Hull;

pub struct NaturePlugin;
impl Plugin for NaturePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/water.wesl");
        embedded_asset!(app, "shaders/sky.wesl");
        embedded_asset!(app, "shaders/grass.wesl");
        app.add_plugins((MaterialPlugin::<WaterMat>::default(), MaterialPlugin::<GrassMat>::default(), MaterialPlugin::<SkyMat>::default()))
            .init_resource::<OutlineTarget>().init_resource::<OutlineSt>()
            .add_systems(PostUpdate, outline);
    }
}

pub fn lin4(c: LinearRgba, a: f32) -> Vec4 { Vec4::new(c.red, c.green, c.blue, a) }

/// an inside-out sphere for the sky
pub fn sky_dome_mesh(radius: f32) -> Mesh {
    let mut m = Sphere::new(radius).mesh().uv(48, 24);
    if let Some(Indices::U32(ix)) = m.indices_mut() { for t in ix.chunks_mut(3) { t.swap(1, 2); } }
    if let Some(Indices::U16(ix)) = m.indices_mut() { for t in ix.chunks_mut(3) { t.swap(1, 2); } }
    m
}

/// bake `height(x, z)` over a `size` x `size` area into an `n` x `n` R32 texture (for [`water_material`])
pub fn height_texture(images: &mut Assets<Image>, size: f32, n: usize, height: impl Fn(f32, f32) -> f32) -> Handle<Image> {
    let mut hb = Vec::with_capacity(n * n * 4);
    for j in 0..n { for i in 0..n {
        let x = (i as f32 / (n - 1) as f32 - 0.5) * size; let z = (j as f32 / (n - 1) as f32 - 0.5) * size;
        hb.extend_from_slice(&height(x, z).to_le_bytes());
    } }
    images.add(Image::new(Extent3d { width: n as u32, height: n as u32, depth_or_array_layers: 1 }, TextureDimension::D2, hb, TextureFormat::R32Float, RenderAssetUsages::RENDER_WORLD))
}

/// water of colour `color` over terrain baked with [`height_texture`] (same `size` and `n`)
pub fn water_material(color: LinearRgba, night: bool, size: f32, n: usize, height: Handle<Image>) -> WaterMat {
    let wc = color;
    WaterMat {
        base: StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.08, reflectance: 0.6, alpha_mode: AlphaMode::Blend, double_sided: true, cull_mode: None, ..default() },
        extension: WaterExt {
            shallow: Vec4::new((wc.red * 1.3 + 0.03).min(1.0), (wc.green * 1.3 + 0.06).min(1.0), (wc.blue * 1.15 + 0.05).min(1.0), 0.5),
            deep: Vec4::new(wc.red * 0.12, wc.green * 0.22, wc.blue * 0.38, 0.95),
            foam: if night { Vec4::new(0.25, 0.3, 0.38, 1.0) } else { Vec4::new(0.92, 0.97, 1.0, 1.0) },
            info: Vec4::new(size, n as f32, 1.0, 0.0), height,
        },
    }
}

/// the grass material (vertex-coloured blades from [`grass_chunks`])
pub fn grass_material() -> GrassMat {
    GrassMat {
        // cull_mode None without double_sided: both faces keep the upward normal (double_sided would light the backs from below)
        base: StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 1.0, reflectance: 0.1, cull_mode: None, ..default() },
        extension: GrassExt { players: [Vec4::ZERO; 8], wind: Vec4::new(1.0, 0.0, 0.0, 0.0) },
    }
}

/// grass tufts over a `span` x `span` area in `nc` x `nc` chunks (so the camera can skip the ones behind it).
/// Each chunk tries `tries` spots; `place(x, z)` returns the ground height and colour to grow a tuft there, or None.
pub fn grass_chunks(span: f32, nc: usize, tries: usize, seed: u32, place: impl Fn(f32, f32) -> Option<(f32, LinearRgba)>) -> Vec<Mesh> {
    let mut r = Rng(seed);
    let mix = |a: LinearRgba, b: LinearRgba, t: f32| LinearRgba::rgb(lerp(a.red, b.red, t), lerp(a.green, b.green, t), lerp(a.blue, b.blue, t));
    let cs = span / nc as f32;
    let mut out = vec![];
    for cj in 0..nc { for ci in 0..nc {
        let (mut pos, mut col, mut uv, mut nrm) = (vec![], vec![], vec![], vec![]);
        for _ in 0..tries {
            let x = -span / 2.0 + (ci as f32 + r.unit()) * cs; let z = -span / 2.0 + (cj as f32 + r.unit()) * cs;
            let Some((h, ground)) = place(x, z) else { continue; };
            for _ in 0..3 {
                let (bx, bz) = (x + r.range(-0.25, 0.25), z + r.range(-0.25, 0.25));
                let yaw = r.range(0.0, std::f32::consts::TAU); let w = r.range(0.03, 0.055); let ht = r.range(0.22, 0.45);
                let (s, c) = yaw.sin_cos(); let lean = r.range(-0.12, 0.12);
                let y = h - 0.03;
                pos.extend_from_slice(&[[bx - c * w, y, bz + s * w], [bx + c * w, y, bz - s * w], [bx + lean * s, y + ht, bz + lean * c]]);
                let base = ground * 0.78; let tip = mix(ground, LinearRgba::rgb(0.9, 1.0, 0.45), 0.12) * 1.12;
                col.extend_from_slice(&[[base.red, base.green, base.blue, 1.0], [base.red, base.green, base.blue, 1.0], [tip.red, tip.green, tip.blue, 1.0]]);
                uv.extend_from_slice(&[[0.0, 0.0], [1.0, 0.0], [0.5, 1.0]]);
                nrm.extend_from_slice(&[[0.0, 1.0, 0.0]; 3]);
            }
        }
        if pos.is_empty() { continue; }
        let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
        m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nrm);
        m.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
        m.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
        out.push(m);
    } }
    out
}

/// tell the grass which points to bend away from (the first 8 are used)
pub fn set_grass_benders(mats: &mut Assets<GrassMat>, h: &Handle<GrassMat>, points: impl IntoIterator<Item = Vec3>) {
    let mut arr = [Vec4::ZERO; 8];
    for (i, p) in points.into_iter().take(8).enumerate() { arr[i] = p.extend(1.0); }
    if let Some(mut m) = mats.get_mut(h) && m.extension.players != arr { m.extension.players = arr; }
}

/// a white inverted-hull outline on the [`OutlineTarget`], pulsing a little
fn outline(time: Res<Time>, target: Res<OutlineTarget>, mesh_q: Query<&Mesh3d, Without<Hull>>, mut hulls: Query<&mut Transform, With<Hull>>,
    mut st: ResMut<OutlineSt>, mut cmd: Commands, mut mats: ResMut<Assets<StandardMaterial>>) {
    if target.key != st.shown {
        for h in st.hulls.drain(..) { if let Ok(mut ec) = cmd.get_entity(h) { ec.try_despawn(); } }
        st.shown = target.key;
        if target.key.is_some() {
            let mat = st.mat.get_or_insert_with(|| mats.add(StandardMaterial {
                base_color: Color::srgb(1.0, 0.97, 0.88), unlit: true, fog_enabled: false, cull_mode: Some(Face::Front), ..default() })).clone();
            for &m in &target.meshes {
                let Ok(mh) = mesh_q.get(m) else { continue; };
                let h = cmd.spawn((Mesh3d(mh.0.clone()), MeshMaterial3d(mat.clone()), Transform::from_scale(Vec3::splat(1.1)), NotShadowCaster, Hull, ChildOf(m))).id();
                st.hulls.push(h);
            }
        }
    }
    let s = 1.09 + 0.025 * (time.elapsed_secs() * 7.0).sin();
    for mut tf in &mut hulls { tf.scale = Vec3::splat(s); }
}
