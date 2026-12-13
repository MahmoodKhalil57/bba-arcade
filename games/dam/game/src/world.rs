//! The level: terrain (render mesh + Rapier heightfield), water planes, light, fog, trees and rocks.
use crate::data::*;
use crate::models::*;
use bba_core::*;
use bevy::light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, GlobalAmbientLight};

use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;
use std::f32::consts::PI;
use std::sync::atomic::{AtomicUsize, Ordering};

// ---------------------------------------------------------------- the current location (read everywhere)
static LOC: AtomicUsize = AtomicUsize::new(0);
pub fn lv() -> &'static Loc { &LOCS[LOC.load(Ordering::Relaxed)] }
pub fn loc_idx() -> usize { LOC.load(Ordering::Relaxed) }
pub fn set_loc(i: usize) { LOC.store(i.min(LOCS.len() - 1), Ordering::Relaxed); }

pub fn river_x(z: f32) -> f32 { (z * 0.021 + lv().seed).sin() * 6.0 * smooth(12.0, 40.0, z.abs()) }
pub fn terrain_h(x: f32, z: f32) -> f32 {
    let l = lv();
    let d = (x - river_x(z)).abs();
    let river = 1.0 - smooth(7.0, 11.5, d);
    let mut land = 0.45 + fbm(x, z, l.seed) * l.amp + (x.abs() - 60.0).max(0.0) * 0.4 + (z.abs() - 75.0).max(0.0) * 0.4;
    for s in FLAT { let k = 1.0 - smooth(5.0, 10.0, (x - s.x).hypot(z - s.z)); if k > 0.0 { land = lerp(land, 0.9, k); } }
    lerp(land, BED, river)
}
pub fn in_river(x: f32, z: f32) -> bool { (x - river_x(z)).abs() < 10.0 }
pub fn wave_at(t: f32, x: f32, z: f32) -> f32 { (x * 0.88 + t).sin() * 0.03 + (z * 0.5 - t * 1.9).sin() * 0.05 }

/// what the dam and water look like right now: everything that asks "how high is the ground / water here" reads this
#[derive(Resource)]
pub struct Geo { pub time: f32, pub water_up: f32, pub water_up_target: f32, pub dam_n: usize, pub dam_top: f32, pub dam_back_z: f32,
    /// top of each dam column (y)
    pub cols: [f32; crate::dam::NCOL] }
impl Default for Geo { fn default() -> Self { Geo { time: 0.0, water_up: BASE_WATER, water_up_target: BASE_WATER, dam_n: 0, dam_top: -99.0, dam_back_z: -0.6, cols: [BED; crate::dam::NCOL] } } }
impl Geo {
    pub fn water_at(&self, _x: f32, z: f32) -> f32 { if z < 0.0 { self.water_up } else { BASE_WATER } }
    pub fn ground_at(&self, x: f32, z: f32) -> f32 {
        let mut h = terrain_h(x, z);
        if x.abs() < DAM_HALF && z < 0.5 && z > -0.7 { h = h.max(self.cols[crate::dam::Dam::col_at(x)]); }
        h
    }
    pub fn surface_at(&self, x: f32, z: f32) -> f32 { self.ground_at(x, z).max(self.water_at(x, z)) }
    pub fn wave(&self, x: f32, z: f32) -> f32 { wave_at(self.time, x, z) }
    /// the pond has risen above the old river line: floating things collect against the dam
    pub fn catching(&self) -> bool { self.water_up_target >= BASE_WATER + 0.15 }
    pub fn in_dam_zone(&self, p: Vec3) -> bool { p.x.abs() < DAM_HALF + 0.8 && p.z < 1.6 && p.z > -2.2 && p.y < self.dam_top.max(self.water_up) + 2.5 }
}

// collision groups
pub const G_GROUND: Group = Group::GROUP_1;
pub const G_THING: Group = Group::GROUP_2;
pub const G_PLAYER: Group = Group::GROUP_3;
pub const G_ENEMY: Group = Group::GROUP_4;
pub const G_HELD: Group = Group::GROUP_5;

/// everything spawned for one location; despawned on travel
#[derive(Component)]
pub struct LevelEnt;
#[derive(Component)]
pub struct WaterPlane { pub up: bool }
#[derive(Component)]
pub struct Sun;
/// a big unlit gradient dome that follows the camera
#[derive(Component)]
pub struct SkyDome;

#[derive(Component)]
pub struct Tree { pub id: u32, pub sp: &'static str, pub pos: Vec3, pub r: f32, pub h: f32, pub sc: f32, pub prog: f32, pub shake: f32, pub falling: Option<(f32, f32)>, pub inner: Entity, pub trunk: Entity, pub model: Entity, pub rot: f32 }
#[derive(Component)]
pub struct Rock { pub r: f32 }
/// a round thing players can't walk through (npcs, stalls)
#[derive(Component)]
pub struct Obstacle { pub r: f32 }

#[derive(Resource, Default)]
pub struct Trees { pub seq: u32, pub regrow: Vec<f32> }

#[derive(Message)]
pub struct LoadLevel;
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct LevelSet;

pub struct WorldPlugin;
impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Geo>().init_resource::<Trees>().init_resource::<Kit>()
            .insert_resource(DirectionalLightShadowMap { size: 2048 })
            .insert_resource(GlobalAmbientLight { color: Color::WHITE, brightness: 300.0, ..default() })
            .add_message::<LoadLevel>()
            .add_systems(Startup, (setup_lights, |mut w: MessageWriter<LoadLevel>| { w.write(LoadLevel); }))
            .add_systems(Update, (load_level.in_set(LevelSet), water_update, tree_update).chain())
            .add_message::<TreeFell>();
    }
}

fn setup_lights(mut cmd: Commands) {
    let cascades = CascadeShadowConfigBuilder { num_cascades: 3, minimum_distance: 0.1, maximum_distance: 90.0, first_cascade_far_bound: 14.0, overlap_proportion: 0.25 }.build();
    cmd.spawn((
        DirectionalLight { color: hex(0xfff0d0), illuminance: 9000.0, shadow_maps_enabled: !bba_web::url_flag("noshadow"), ..default() },
        Transform::from_xyz(30.0, 60.0, 20.0).looking_at(Vec3::ZERO, Vec3::Y),
        cascades, Sun,
    ));
}

pub fn terrain_mesh() -> Mesh {
    let l = lv();
    let (g1, g2, sand, rock, bed) = (hexl(l.grass), hexl(l.grass2), hexl(l.sand), hexl(l.rock), hexl(l.bed));
    let mix = |a: LinearRgba, b: LinearRgba, t: f32| LinearRgba::rgb(lerp(a.red, b.red, t), lerp(a.green, b.green, t), lerp(a.blue, b.blue, t));
    bba_lowpoly::terrain::mesh(TSIZE, TSEG, terrain_h, |x, z, h| if h < -1.2 { bed } else if h < 0.5 { mix(sand, g1, smooth(0.0, 0.5, h)) } else {
        let mut c = mix(g1, g2, vnoise(x * 0.08, z * 0.08, l.seed + 9.0));
        if h > 3.2 { c = mix(c, rock, smooth(3.2, 5.5, h)); }
        c
    })
}

pub fn terrain_collider() -> Collider { bba_lowpoly::terrain::collider(TSIZE, TSEG, terrain_h) }

pub fn valid_tree_spot(x: f32, z: f32, trees: &[(Vec3, f32)]) -> bool {
    if terrain_h(x, z) < 1.0 { return false; }
    for s in [SPOTS.otter, SPOTS.npc, SPOTS.ritual, SPOTS.spawn, SPOTS.lodge, SPOTS.fire, SPOTS.wheel, SPOTS.raft] { if (x - s.x).hypot(z - s.z) < 7.5 { return false; } }
    if z.abs() < 6.0 && x.abs() < 16.0 { return false; }
    !trees.iter().any(|(p, _)| (x - p.x).hypot(z - p.z) < 3.0)
}

#[allow(clippy::too_many_arguments)]
pub fn place_tree(cmd: &mut Commands, kit: &mut Kit, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>, id: u32, sp: &'static str, x: f32, z: f32, sc: f32, rot: f32, prog: f32, pop: bool) -> Entity {
    let (model, h, r) = tree(sp, id % 2 == 0);
    let y = terrain_h(x, z) - 0.1;
    let root = cmd.spawn((Transform::from_xyz(x, y, z).with_scale(Vec3::splat(if pop { 0.01 } else { sc })), Visibility::default(), LevelEnt,
        RigidBody::Fixed, CollisionGroups::new(G_GROUND, G_THING | G_HELD))).id();
    // the trunk collider (a child so it isn't scaled with the root's pop-in)
    let trunk = cmd.spawn((Collider::cylinder(h * 0.5, r), Transform::from_xyz(0.0, h * 0.5, 0.0), ChildOf(root))).id();
    let inner = cmd.spawn((Transform::default(), Visibility::default(), ChildOf(root))).id();
    let mdl = cmd.spawn((Transform::from_rotation(Quat::from_rotation_y(rot)), Visibility::default(), ChildOf(inner))).id();
    spawn_model(cmd, kit, meshes, mats, mdl, &model, false);
    cmd.entity(root).insert(Tree { id, sp, pos: Vec3::new(x, terrain_h(x, z), z), r: r * sc, h: h * sc, sc, prog, shake: 0.0, falling: None, inner, trunk, model: mdl, rot });
    if pop { cmd.entity(root).insert(bba_juice::Pop { t: 0.0, s: sc, dur: 0.8 }); }
    root
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_tree(cmd: &mut Commands, kit: &mut Kit, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>, trees: &mut Trees, existing: &[(Vec3, f32)], avoid: &[Vec3], pop: bool) -> Option<(Vec3, f32)> {
    for _ in 0..40 {
        let x = rand(-80.0, 80.0) * if rnd() < 0.6 { 0.5 } else { 1.0 };
        let z = rand(-80.0, 80.0);
        if !valid_tree_spot(x, z, existing) || avoid.iter().any(|p| (x - p.x).hypot(z - p.z) < 10.0) { continue; }
        let mut r = Rng((rnd() * 4e9) as u32);
        let sp = r.wpick(lv().trees);
        trees.seq += 1;
        place_tree(cmd, kit, meshes, mats, trees.seq, sp, x, z, rand(0.85, 1.2), rand(0.0, 2.0 * PI), 0.0, pop);
        return Some((Vec3::new(x, 0.0, z), 0.5));
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn load_level(
    mut ev: MessageReader<LoadLevel>, mut cmd: Commands, old: Query<Entity, With<LevelEnt>>, mut kit: ResMut<Kit>, mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>, mut trees: ResMut<Trees>, mut clear: ResMut<ClearColor>, mut amb: ResMut<GlobalAmbientLight>,
    mut sun: Query<&mut DirectionalLight, With<Sun>>, mut fog: Query<&mut DistanceFog>, mut geo: ResMut<Geo>, net: Res<crate::net::Net>,
) {
    if ev.read().count() == 0 { return; }
    for e in &old { cmd.entity(e).despawn(); }
    let l = lv();
    trees.regrow.clear();
    clear.0 = hex(l.fog);
    amb.color = hex(l.hemi); amb.brightness = if l.night { 140.0 } else { 260.0 };
    for mut s in &mut sun { s.color = hex(l.sun); s.illuminance = l.sun_i * 3800.0; }
    for mut f in &mut fog { f.color = hex(l.fog); f.directional_light_color = hex(l.sun).with_alpha(0.5); }
    geo.water_up = BASE_WATER; geo.water_up_target = BASE_WATER;
    // the sky dome, water and grass are built by gfx.rs (shaders)
    // terrain
    let tm = mats.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 1.0, reflectance: 0.15, ..default() });
    cmd.spawn((Mesh3d(meshes.add(terrain_mesh())), MeshMaterial3d(tm), Transform::default(), LevelEnt));
    cmd.spawn((terrain_collider(), RigidBody::Fixed, Transform::default(), CollisionGroups::new(G_GROUND, G_THING | G_HELD), Friction::coefficient(0.5), Restitution::coefficient(0.15), LevelEnt, crate::things::Ground));
    // trees
    let mut placed: Vec<(Vec3, f32)> = vec![];
    for _ in 0..if crate::net::is_guest(&net) { 0 } else { 70 } {
        // spawn_tree can't see the not-yet-applied Tree components, so track positions here
        if let Some(p) = spawn_tree(&mut cmd, &mut kit, &mut meshes, &mut mats, &mut trees, &placed, &[], false) { placed.push(p); }
    }
    // rocks
    let mut r = Rng((l.seed * 1000.0) as u32 + 7);
    for _ in 0..38 {
        let x = r.range(-90.0, 90.0); let z = r.range(-90.0, 90.0);
        if terrain_h(x, z) < 0.3 && rnd() < 0.7 { continue; }
        if (x).abs() < 14.0 && z.abs() < 6.0 { continue; }
        if [SPOTS.otter, SPOTS.npc, SPOTS.ritual, SPOTS.spawn, SPOTS.fire, SPOTS.wheel].iter().any(|s| (x - s.x).hypot(z - s.z) < 6.0) { continue; }
        let s = r.range(0.4, 1.3);
        let mesh = kit.mesh(&mut meshes, Shape::Ico(1.0));
        let mat = kit.mat(&mut mats, l.rock, 0, 0);
        cmd.spawn((Mesh3d(mesh), MeshMaterial3d(mat), Transform::from_xyz(x, terrain_h(x, z) + s * 0.2, z).with_scale(Vec3::new(s * 1.3, s * 0.8, s)).with_rotation(Quat::from_rotation_y(r.range(0.0, 6.0))),
            RigidBody::Fixed, Collider::ball(1.0), CollisionGroups::new(G_GROUND, G_THING | G_HELD), Rock { r: s * 1.1 }, LevelEnt));
    }
}

fn water_update(time: Res<Time>, mut geo: ResMut<Geo>, mut q: Query<(&WaterPlane, &mut Transform)>) {
    let dt = time.delta_secs();
    geo.time += dt;
    let d = geo.water_up_target - geo.water_up;
    geo.water_up += d.signum() * (d.abs()).min(dt * 0.35);
    for (w, mut t) in &mut q { t.translation.y = if w.up { geo.water_up } else { BASE_WATER }; }
}

/// tree shake and falling; the fall's end spawns the log and hits whatever is under it (things module listens)
#[derive(Message)]
pub struct TreeFell { pub sp: &'static str, pub pos: Vec3, pub dir: f32, pub h: f32 }

#[allow(clippy::type_complexity)]
fn tree_update(
    time: Res<Time>, geo: Res<Geo>, mut cmd: Commands, mut q: Query<(Entity, &mut Tree, &mut Transform)>, mut tf: Query<&mut Transform, Without<Tree>>,
    mut fell: MessageWriter<TreeFell>, mut trees: ResMut<Trees>, mut kit: ResMut<Kit>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>,
    players: Query<&crate::player::Beaver>, net: Res<crate::net::Net>,
) {
    let dt = time.delta_secs();
    for (e, mut t, mut root) in &mut q {
        let Some((ft, dir)) = t.falling else {
            t.shake -= dt;
            if let Ok(mut it) = tf.get_mut(t.inner) {
                // gnaw shake, otherwise a slow sway in the wind
                let ph = t.id as f32 * 1.7;
                it.rotation = if t.shake > 0.0 { Quat::from_rotation_z((geo.time * 60.0).sin() * 0.03) }
                    else { Quat::from_rotation_z((geo.time * 1.3 + ph).sin() * 0.014) * Quat::from_rotation_x((geo.time * 0.9 + ph * 0.7).sin() * 0.01) };
            }
            continue;
        };
        if ft == 0.0 { cmd.entity(t.trunk).despawn(); }
        let ft = ft + dt;
        t.falling = Some((ft, dir));
        let ang = (2.4 * ft * ft + 0.1 * ft).min(PI / 2.0);
        root.rotation = Quat::from_rotation_y(dir);
        if let Ok(mut it) = tf.get_mut(t.inner) { it.rotation = Quat::from_rotation_x(ang); }
        if let Ok(mut mt) = tf.get_mut(t.model) { mt.rotation = Quat::from_rotation_y(t.rot - dir); }
        if ang >= PI / 2.0 {
            fell.write(TreeFell { sp: t.sp, pos: t.pos, dir, h: t.h });
            cmd.entity(e).despawn();
            trees.regrow.push(40.0);
        }
    }
    let mut due = 0;
    trees.regrow.retain_mut(|r| { *r -= dt; if *r <= 0.0 { due += 1; false } else { true } });
    if due > 0 && !crate::net::is_guest(&net) {
        let existing: Vec<(Vec3, f32)> = q.iter().map(|(_, t, _)| (t.pos, t.r)).collect();
        let avoid: Vec<Vec3> = players.iter().map(|b| b.pos).collect();
        for _ in 0..due { spawn_tree(&mut cmd, &mut kit, &mut meshes, &mut mats, &mut trees, &existing, &avoid, true); }
    }
}

/// a fog component for the camera, matching the location
pub fn fog_for(l: &Loc) -> DistanceFog {
    DistanceFog { color: hex(l.fog), directional_light_color: hex(l.sun).with_alpha(0.4), directional_light_exponent: 24.0, falloff: FogFalloff::ExponentialSquared { density: 0.0065 } }
}
