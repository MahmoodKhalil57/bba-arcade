//! bba-lowpoly: flat-shaded low-poly models built from primitives, described as data and spawned in one go.
//!
//! ```ignore
//! let mut m = Model::new();
//! let body = m.part(None, Shape::Sphere(0.4, 8, 6), 0x7a4a22, Vec3::Y * 0.5);
//! m.leg(Some(body), Vec3::new(0.2, -0.1, 0.0), 0.1, 0.3, 0x3a2412, "leg");
//! let rig = spawn_model(&mut cmd, &mut kit, &mut meshes, &mut mats, root, &m, false);
//! for leg in rig.all("leg") { /* animate */ }
//! ```
//!
//! - [`Kit`] caches meshes and materials by shape and colour, so a thousand identical rocks share one of each
//! - a [`Model`] is a node tree; nodes can be tagged so systems find parts later through the spawned [`Rig`]
//! - [`terrain`]: a flat-shaded, vertex-coloured heightfield mesh (and a matching Rapier collider) from any height fn
pub mod terrain;

use bba_core::*;
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use std::collections::HashMap;
use std::f32::consts::PI;

/// mesh + material caches so the same shapes and colours are shared
#[derive(Resource, Default)]
pub struct Kit { meshes: HashMap<String, Handle<Mesh>>, mats: HashMap<(u32, u32, u8), Handle<StandardMaterial>> }

#[derive(Clone, Copy, PartialEq)]
pub enum Shape { Sphere(f32, u32, u32), Ico(f32), Box(f32, f32, f32), Cyl(f32, f32, f32, u32), Cone(f32, f32, u32), Hemi(f32, u32, u32), Wedge(f32, f32, f32) }

fn flat(mut m: Mesh) -> Mesh { m.duplicate_vertices(); m.compute_flat_normals(); m }
fn key(s: Shape) -> String { match s {
    Shape::Sphere(a, b, c) => format!("s{a:.3}/{b}/{c}"), Shape::Ico(a) => format!("i{a:.3}"), Shape::Box(a, b, c) => format!("b{a:.3}/{b:.3}/{c:.3}"),
    Shape::Cyl(a, b, c, d) => format!("c{a:.3}/{b:.3}/{c:.3}/{d}"), Shape::Cone(a, b, c) => format!("k{a:.3}/{b:.3}/{c}"), Shape::Hemi(a, b, c) => format!("h{a:.3}/{b}/{c}"), Shape::Wedge(a, b, c) => format!("w{a:.3}/{b:.3}/{c:.4}") } }
pub fn build_shape(s: Shape) -> Mesh {
    match s {
        Shape::Sphere(r, w, h) => flat(Sphere::new(r).mesh().uv(w, h)),
        Shape::Ico(r) => flat(Sphere::new(r).mesh().ico(0).expect("an icosphere with no subdivisions always builds")),
        Shape::Box(x, y, z) => Cuboid::new(x, y, z).mesh().build(),
        Shape::Cyl(rt, rb, h, n) => flat(ConicalFrustum { radius_top: rt.max(0.001), radius_bottom: rb, height: h }.mesh().resolution(n).build()),
        Shape::Cone(r, h, n) => flat(Cone { radius: r, height: h }.mesh().resolution(n).build()),
        Shape::Hemi(r, w, h) => flat(hemisphere(r, w, h)),
        Shape::Wedge(r, h, a) => flat(wedge(r, h, a)),
    }
}
fn hemisphere(r: f32, w: u32, h: u32) -> Mesh {
    let (mut pos, mut idx) = (vec![], vec![]);
    for j in 0..=h { let v = j as f32 / h as f32 * PI / 2.0; for i in 0..=w { let u = i as f32 / w as f32 * 2.0 * PI; pos.push([r * v.cos() * u.cos(), r * v.sin(), r * v.cos() * u.sin()]); } }
    for j in 0..h { for i in 0..w { let a = j * (w + 1) + i; let b = a + w + 1; idx.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]); } }
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos); m.insert_indices(Indices::U32(idx)); m
}

/// a pie slice of radius r, thickness h and angle a, centred on +z (for the wheel)
fn wedge(r: f32, h: f32, a: f32) -> Mesh {
    let (h2, a0, a1) = (h / 2.0, -a / 2.0, a / 2.0);
    let p = |ang: f32, y: f32| [r * ang.sin(), y, r * ang.cos()];
    // 0 c, 1 a, 2 b (top) · 3 c', 4 a', 5 b' (bottom)
    let pos = vec![[0.0, h2, 0.0], p(a0, h2), p(a1, h2), [0.0, -h2, 0.0], p(a0, -h2), p(a1, -h2)];
    let idx: Vec<u32> = vec![0, 1, 2, 3, 5, 4, 4, 5, 2, 4, 2, 1, 3, 4, 1, 3, 1, 0, 3, 2, 5, 3, 0, 2];
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos); m.insert_indices(Indices::U32(idx)); m
}

impl Kit {
    pub fn mesh(&mut self, meshes: &mut Assets<Mesh>, s: Shape) -> Handle<Mesh> { self.meshes.entry(key(s)).or_insert_with(|| meshes.add(build_shape(s))).clone() }
    /// shared material: colour, emissive, flags (1 = unlit, 2 = transparent, 4 = metal)
    pub fn mat(&mut self, mats: &mut Assets<StandardMaterial>, c: u32, e: u32, f: u8) -> Handle<StandardMaterial> {
        self.mats.entry((c, e, f)).or_insert_with(|| mats.add(make_mat(c, e, f))).clone()
    }
}
pub fn make_mat(c: u32, e: u32, f: u8) -> StandardMaterial {
    StandardMaterial {
        base_color: if f & 2 != 0 { hex(c).with_alpha(0.7) } else { hex(c) },
        emissive: if e != 0 { hexl(e) * 1.5 } else { LinearRgba::BLACK },
        perceptual_roughness: if f & 4 != 0 { 0.35 } else { 0.85 },
        metallic: if f & 4 != 0 { 0.6 } else { 0.0 },
        reflectance: 0.3,
        unlit: f & 1 != 0,
        alpha_mode: if f & 2 != 0 { AlphaMode::Blend } else { AlphaMode::Opaque },
        ..default()
    }
}

/// a model is a list of nodes; a node may have geometry and may be tagged so systems can find it (legs, head, tail...)
#[derive(Clone)]
pub struct Node { pub parent: Option<usize>, pub tf: Transform, pub geo: Option<(Shape, u32, u32, u8)>, pub tag: &'static str }
#[derive(Default, Clone)]
pub struct Model { pub nodes: Vec<Node>, pub scale: f32 }
impl Model {
    pub fn new() -> Self { Model { nodes: vec![], scale: 1.0 } }
    pub fn group(&mut self, parent: Option<usize>, p: Vec3, tag: &'static str) -> usize { self.nodes.push(Node { parent, tf: Transform::from_translation(p), geo: None, tag }); self.nodes.len() - 1 }
    pub fn part(&mut self, parent: Option<usize>, s: Shape, c: u32, p: Vec3) -> usize { self.nodes.push(Node { parent, tf: Transform::from_translation(p), geo: Some((s, c, 0, 0)), tag: "" }); self.nodes.len() - 1 }
    pub fn partf(&mut self, parent: Option<usize>, s: Shape, c: u32, e: u32, f: u8, p: Vec3) -> usize { self.nodes.push(Node { parent, tf: Transform::from_translation(p), geo: Some((s, c, e, f)), tag: "" }); self.nodes.len() - 1 }
    pub fn rot(&mut self, i: usize, x: f32, y: f32, z: f32) -> &mut Self { self.nodes[i].tf.rotation = Quat::from_euler(EulerRot::XYZ, x, y, z); self }
    pub fn scl(&mut self, i: usize, x: f32, y: f32, z: f32) -> &mut Self { self.nodes[i].tf.scale = Vec3::new(x, y, z); self }
    pub fn tag(&mut self, i: usize, t: &'static str) -> &mut Self { self.nodes[i].tag = t; self }
    /// copy another model in under node `parent` (its root nodes hang off `parent`)
    pub fn embed(&mut self, sub: &Model, parent: usize) {
        let base = self.nodes.len();
        for n in &sub.nodes { self.nodes.push(Node { parent: Some(n.parent.map(|p| p + base).unwrap_or(parent)), tf: n.tf, geo: n.geo, tag: n.tag }); }
    }
    /// a leg that hangs from a pivot (box offset down by half its length)
    pub fn leg(&mut self, parent: Option<usize>, p: Vec3, w: f32, len: f32, c: u32, tag: &'static str) -> usize {
        let pv = self.group(parent, p, tag); self.part(Some(pv), Shape::Box(w, len, w), c, Vec3::new(0.0, -len / 2.0, 0.0)); pv
    }
}

/// what the spawned model looks like from the ECS side
#[derive(Component, Default, Clone)]
pub struct Rig { pub tags: Vec<(&'static str, Entity)>, pub mats: Vec<Handle<StandardMaterial>>, pub meshes: Vec<Entity> }
impl Rig {
    pub fn get(&self, t: &str) -> Option<Entity> { self.tags.iter().find(|x| x.0 == t).map(|x| x.1) }
    pub fn all(&self, t: &str) -> Vec<Entity> { self.tags.iter().filter(|x| x.0 == t).map(|x| x.1).collect() }
}

/// spawn the model's nodes under `root`. `unique` gives the thing its own materials (so it can be tinted alone)
pub fn spawn_model(cmd: &mut Commands, kit: &mut Kit, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>, root: Entity, m: &Model, unique: bool) -> Rig {
    let mut ents: Vec<Entity> = Vec::with_capacity(m.nodes.len());
    let mut rig = Rig::default();
    let mut own: HashMap<(u32, u32, u8), Handle<StandardMaterial>> = HashMap::new();
    for n in &m.nodes {
        let parent = n.parent.map(|p| ents[p]).unwrap_or(root);
        let e = if let Some((s, c, em, f)) = n.geo {
            let mh = kit.mesh(meshes, s);
            let mt = if unique { own.entry((c, em, f)).or_insert_with(|| mats.add(make_mat(c, em, f))).clone() } else { kit.mat(mats, c, em, f) };
            if !rig.mats.contains(&mt) { rig.mats.push(mt.clone()); }
            let e = cmd.spawn((Mesh3d(mh), MeshMaterial3d(mt), n.tf, ChildOf(parent))).id();
            rig.meshes.push(e); e
        } else { cmd.spawn((n.tf, Visibility::default(), ChildOf(parent))).id() };
        if !n.tag.is_empty() { rig.tags.push((n.tag, e)); }
        ents.push(e);
    }
    rig
}

