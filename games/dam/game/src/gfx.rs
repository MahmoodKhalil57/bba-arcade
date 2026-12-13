//! DAM's look, from bba-nature: each river's sky, water and grass, built on load; grass bends around beavers and
//! enemies; the thing you'd grab gets an outline. (Wind on the trees is in world.rs.)
use crate::data::*;
use crate::player::{Beaver, LookAt};
use crate::things::Thing;
use crate::world::*;
use bba_core::*;
use bba_nature::*;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;

#[derive(Resource, Default)]
struct GfxSt { grass: Option<Handle<GrassMat>> }

pub struct GfxPlugin;
impl Plugin for GfxPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(NaturePlugin).init_resource::<GfxSt>()
            .add_systems(Update, (on_load.after(LevelSet), grass_push, outline_target));
    }
}

#[allow(clippy::too_many_arguments)]
fn on_load(mut ev: MessageReader<LoadLevel>, mut cmd: Commands, mut meshes: ResMut<Assets<Mesh>>, mut images: ResMut<Assets<Image>>,
    mut water: ResMut<Assets<WaterMat>>, mut grass: ResMut<Assets<GrassMat>>, mut sky: ResMut<Assets<SkyMat>>, mut st: ResMut<GfxSt>) {
    if ev.read().count() == 0 { return; }
    let l = lv();
    // sky dome (follows the camera: player.rs)
    let sm = sky.add(SkyMat::new(hexl(l.sky), hexl(l.fog), Vec3::new(30.0, 60.0, 20.0), hexl(l.sun), l.night));
    cmd.spawn((Mesh3d(meshes.add(sky_dome_mesh(380.0))), MeshMaterial3d(sm), Transform::default(), SkyDome, LevelEnt, NotShadowCaster));
    // water over the baked ground height (depth tint and shore foam)
    const N: usize = 256;
    let img = height_texture(&mut images, TSIZE, N, terrain_h);
    let wm = water.add(water_material(hexl(l.water), l.night, TSIZE, N, img));
    let wmesh = meshes.add(Plane3d::default().mesh().size(TSIZE, TSIZE / 2.0).subdivisions(100));
    for up in [false, true] {
        cmd.spawn((Mesh3d(wmesh.clone()), MeshMaterial3d(wm.clone()), Transform::from_xyz(0.0, BASE_WATER, if up { -TSIZE / 4.0 } else { TSIZE / 4.0 }), WaterPlane { up }, LevelEnt, NotShadowCaster));
    }
    // grass on the dry land, away from the river and the dam
    let gm = grass.add(grass_material());
    st.grass = Some(gm.clone());
    let (g1, g2) = (hexl(l.grass), hexl(l.grass2));
    let mix = |a: LinearRgba, b: LinearRgba, t: f32| LinearRgba::rgb(lerp(a.red, b.red, t), lerp(a.green, b.green, t), lerp(a.blue, b.blue, t));
    let chunks = grass_chunks(150.0, 6, 1100, (l.seed * 313.0) as u32 + 11, |x, z| {
        let h = terrain_h(x, z);
        if !(0.6..3.4).contains(&h) || in_river(x, z) || (x.abs() < 16.0 && z.abs() < 6.0) { return None; }
        if vnoise(x * 0.06, z * 0.06, l.seed + 3.0) < 0.38 { return None; }
        Some((h, mix(g1, g2, vnoise(x * 0.08, z * 0.08, l.seed + 9.0))))
    });
    for mesh in chunks { cmd.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(gm.clone()), Transform::default(), LevelEnt, NotShadowCaster)); }
}

/// the grass bends away from the beavers (then the nearest enemies)
fn grass_push(st: Res<GfxSt>, mut mats: ResMut<Assets<GrassMat>>, bq: Query<&Beaver>, en: Query<&crate::combat::Enemy>) {
    let Some(h) = &st.grass else { return; };
    set_grass_benders(&mut mats, h, bq.iter().filter(|b| b.alive).map(|b| b.pos).chain(en.iter().filter(|e| !e.dead).map(|e| e.pos)));
}

/// outline the thing you'd grab (not the one already in your paws)
fn outline_target(look: Res<LookAt>, things: Query<&Thing>, bq: Query<&Beaver>, mut target: ResMut<OutlineTarget>) {
    let held = bq.iter().find(|b| b.local).and_then(|b| b.held);
    let want = look.thing.filter(|e| Some(*e) != held && things.contains(*e));
    if want != target.key {
        target.meshes = want.and_then(|e| things.get(e).ok()).map(|t| t.rig.meshes.clone()).unwrap_or_default();
        target.key = want;
    }
}
