//! The dam: a row of columns from bank to bank, each built from twigs (height) and mud (the seal).
//!
//! - The pond only rises as high as the LOWEST column: water pours out through the gap.
//! - Bare twigs leak (a twiggy column holds back less water than its height); about one mud per twig seals it.
//! - Silt: where water seeps through loose twigs, the river slowly packs it with mud. The column seals itself
//!   but settles a little lower (twig height turns into less mud height).
//! - Erosion: mud with too few twigs to hold it washes away.
//! - River twigs snag on the dam where the current drops them (mostly mid-river), a few per minute.
use bba_web::*;
use crate::data::*;
use bba_juice::Pop;
use crate::models::*;
use bba_core::*;
use crate::world::*;
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

pub const NCOL: usize = 12;
/// metres of height per twig bundle / per mud clump
pub const TWIG_H: f32 = 0.3;
pub const MUD_H: f32 = 0.22;
/// a column can't grow much past this river's goal height
pub fn max_h() -> f32 { lv().goal + 0.6 }
/// how tall the starting sill is (progress counts from here)
pub const START_H: f32 = 1.5 * TWIG_H + 1.5 * MUD_H;
/// the highest the pond can sit (the valley overflows above this)
pub const POND_MAX: f32 = 0.35;
pub const COL_W: f32 = DAM_HALF * 2.0 / NCOL as f32;
/// quality of twigs the river brings (chewed logs give 1 to 3)
pub const RIVER_Q: f32 = 0.7;

#[derive(Clone, Copy, Default, Debug, serde::Serialize, serde::Deserialize, PartialEq, Reflect)]
pub struct Col { pub twigs: f32, pub mud: f32, /// sum of the twigs' quality
    pub q: f32 }
impl Col {
    pub fn height(&self) -> f32 { (self.twigs * TWIG_H + self.mud * MUD_H).min(max_h()) }
    /// 0 = sealed, 1 = bare twigs
    pub fn leak(&self) -> f32 { if self.twigs <= 0.01 { 0.0 } else { clamp(1.0 - self.mud / self.twigs, 0.0, 1.0) } }
    /// the water level this column holds back (y)
    pub fn hold(&self) -> f32 { BED + self.height() * (1.0 - 0.45 * self.leak()) }
    pub fn quality(&self) -> f32 { if self.twigs > 0.01 { self.q / self.twigs } else { 1.0 } }
    fn take(&mut self, twigs: f32, mud: f32) -> f32 {
        let t = twigs.min(self.twigs); let m = mud.min(self.mud);
        if self.twigs > 0.0 { self.q -= self.q * t / self.twigs; }
        self.twigs -= t; self.mud -= m; t + m
    }
}

#[derive(Reflect)]
pub struct Decor { pub name: String, pub rating: f32, pub color: u32, pub ent: Option<Entity> }

#[derive(Resource, Reflect)]
#[reflect(Resource)]
pub struct Dam {
    pub cols: [Col; NCOL], pub decor: Vec<Decor>, pub dirty: bool, pub best: [f32; 5],
    /// twig bundles placed (for the end screen)
    pub wedged: u32,
    /// river twigs the dam can still snag right now (refills over time)
    pub snag: f32,
    /// a saved dam to rebuild on the next level load (columns, decor)
    #[reflect(ignore)] pub pending: Option<(Vec<Col>, Vec<(String, f32, u32)>)>,
    ents: [Option<Entity>; NCOL], keys: [(i32, i32); NCOL], sim_t: f32, spill_t: f32,
}
impl Default for Dam {
    fn default() -> Self {
        Dam { cols: [Col::default(); NCOL], decor: vec![], dirty: true, best: [0.0; 5], wedged: 0, snag: 2.0, pending: None,
            ents: [None; NCOL], keys: [(-1, -1); NCOL], sim_t: 0.0, spill_t: 0.0 }
    }
}
impl Dam {
    pub fn col_x(i: usize) -> f32 { -DAM_HALF + (i as f32 + 0.5) * COL_W }
    pub fn col_at(x: f32) -> usize { clamp(((x + DAM_HALF) / COL_W).floor(), 0.0, NCOL as f32 - 1.0) as usize }
    pub fn is_empty(&self) -> bool { self.cols.iter().all(|c| c.height() < 0.05) }
    pub fn top(&self) -> f32 { BED + self.cols.iter().map(|c| c.height()).fold(0.0, f32::max) }
    pub fn back_z(&self) -> f32 { -0.6 }
    /// which column limits the pond, and the level it allows
    pub fn lowest(&self) -> (usize, f32) {
        let mut best = (0, f32::MAX);
        for (i, c) in self.cols.iter().enumerate() { let h = c.hold(); if h < best.1 { best = (i, h); } }
        best
    }
    pub fn pond(&self) -> f32 { clamp(self.lowest().1 - 0.05, BASE_WATER, POND_MAX) }
    /// how close the dam is to this river's goal (0..1): every column counts, each capped at the goal
    pub fn progress(&self) -> f32 {
        let g = lv().goal;
        self.cols.iter().map(|c| clamp((c.height() - START_H) / (g - START_H), 0.0, 1.0)).sum::<f32>() / NCOL as f32
    }
    /// every column has reached the goal
    pub fn finished(&self) -> bool { self.cols.iter().all(|c| c.height() >= lv().goal - 0.01) }
    /// the rating: mostly how much water the dam holds back, plus how much good material is in it, plus trophies
    pub fn rating(&self) -> f32 {
        let li = loc_idx();
        let pond = (self.pond() - BASE_WATER) * 400.0 * MULT[li];
        let build: f32 = self.cols.iter().map(|c| (c.twigs * TWIG_H * c.quality() + c.mud * MUD_H) * 8.0 * MULT[li].sqrt()).sum();
        (pond + build).round() + self.decor.iter().map(|d| d.rating).sum::<f32>()
    }
    /// add material to column i; false if it's already as tall as it can be
    pub fn add(&mut self, i: usize, twigs: f32, mud: f32, q: f32) -> bool {
        let c = &mut self.cols[i];
        if c.height() >= max_h() - 0.05 { return false; }
        c.twigs += twigs; c.q += twigs * q; c.mud += mud;
        self.dirty = true;
        true
    }
    pub fn add_decor(&mut self, name: String, rating: f32, color: u32) { self.decor.push(Decor { name, rating, color, ent: None }); self.dirty = true; }
    /// claws and blasts tear material out of the column at x (and a little from its neighbours);
    /// returns a chunk (position, colour) for every whole bundle or clump torn loose
    pub fn damage(&mut self, a: f32, x: f32) -> Vec<(Vec3, u32)> {
        let i = Self::col_at(x);
        let mut out = vec![];
        for (j, k) in [(Some(i), 1.0), (i.checked_sub(1), 0.25), (Some(i + 1), 0.25)] {
            let Some(j) = j.filter(|j| *j < NCOL) else { continue; };
            let c = &mut self.cols[j];
            let before = c.twigs + c.mud;
            // strong twigs resist claws
            let hq = c.quality().max(0.7);
            c.take(a * 0.012 * k / hq, a * 0.01 * k);
            let after = c.twigs + c.mud;
            if after < before { self.dirty = true; }
            if before.floor() > after.floor() { out.push((Vec3::new(Self::col_x(j), BED + c.height(), 0.0), if c.leak() > 0.5 { 0x9a7040 } else { 0x5a4030 })); }
        }
        out
    }
    /// a failed defence: the raiders tear a quarter out of every column
    pub fn wreck(&mut self, frac: f32) -> Vec<(Vec3, u32)> {
        let mut out = vec![];
        for (i, c) in self.cols.iter_mut().enumerate() {
            let (t, m) = (c.twigs * frac, c.mud * frac);
            c.take(t, m);
            if t + m > 0.3 { out.push((Vec3::new(Self::col_x(i), BED + c.height(), 0.0), 0x6a4a2a)); }
        }
        self.dirty = true;
        out
    }
    /// the starting dam of a river: a low, even, sealed sill (the pond sits at the river's natural level)
    pub fn starter(&mut self) {
        for c in self.cols.iter_mut() { *c = Col { twigs: 1.5, mud: 1.5, q: 1.5 * RIVER_Q }; }
        self.dirty = true;
    }
    /// the shape of the dam for the HUD: per column [height, holds, leak] as a fraction of the goal height, plus the pond
    pub fn hud(&self) -> serde_json::Value {
        let n = |y: f32| clamp((y - BED) / lv().goal, 0.0, 1.2);
        let (lo, _) = self.lowest();
        serde_json::json!({
            "cols": self.cols.iter().map(|c| [n(BED + c.height()), n(c.hold()), c.leak()]).collect::<Vec<_>>(),
            "pond": n(self.pond()), "base": n(BASE_WATER), "max": n(POND_MAX), "low": lo, "goal": lv().goal, "prog": self.progress(), "done": self.finished(),
        })
    }
}

#[derive(Component)]
pub struct DamPart;
#[derive(Component)]
pub struct DamBody;

pub struct DamPlugin;
impl Plugin for DamPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Dam>().add_systems(Update, (reset_on_load, dam_sim.run_if(crate::net::authority), dam_sync).chain().after(LevelSet));
    }
}

fn reset_on_load(mut ev: MessageReader<LoadLevel>, mut dam: ResMut<Dam>) {
    if ev.read().count() == 0 { return; }
    // level entities (including the dam's) are despawned by the loader
    dam.decor.clear(); dam.ents = [None; NCOL]; dam.keys = [(-1, -1); NCOL]; dam.snag = 2.0;
    if let Some((cols, decor)) = dam.pending.take() {
        for (i, c) in cols.into_iter().take(NCOL).enumerate() { dam.cols[i] = c; }
        for (n, r, c) in decor { dam.add_decor(n, r, c); }
    } else {
        dam.starter();
        if dam.wedged == 0 && loc_idx() == 0 {
            toast("the pond is only as high as <b>the lowest gap in your dam</b>. chew logs into twigs, dig mud from the dark banks, and build it up bank to bank.", false, 9000);
        }
    }
    dam.dirty = true;
}

/// silt, erosion, the river's snag allowance, and water spilling through the lowest gap
fn dam_sim(time: Res<Time>, mut dam: ResMut<Dam>, geo: Res<Geo>) {
    let dt = time.delta_secs().min(0.1);
    dam.snag = (dam.snag + dt / 12.0).min(3.0);
    dam.sim_t += dt;
    if dam.sim_t >= 0.5 {
        let st = dam.sim_t; dam.sim_t = 0.0;
        let wet = geo.water_up;
        let mut changed = false;
        for c in dam.cols.iter_mut() {
            // water seeping through loose twigs leaves silt behind: twigs get packed into mud
            let leak = c.leak();
            if leak > 0.0 && wet > BED + 0.3 && c.twigs > 0.3 {
                let x = 0.035 * leak * st;
                c.take(x, 0.0); c.mud += x * 0.85; changed = true;
            }
            // mud with nothing to hold it washes downstream
            let excess = c.mud - (c.twigs * 1.6 + 1.0);
            if excess > 0.0 { c.mud -= (0.05 * (1.0 + excess * 0.2) * st).min(excess); changed = true; }
        }
        if changed { dam.dirty = true; }
    }
    // the spill: water pours over (or through) the column that limits the pond
    dam.spill_t -= dt;
    let (lo, hold) = dam.lowest();
    if dam.spill_t <= 0.0 && geo.water_up >= hold - 0.12 && geo.water_up > BASE_WATER + 0.02 && geo.water_up < POND_MAX - 0.02 {
        dam.spill_t = 0.14;
        let p = Vec3::new(Dam::col_x(lo) + rand(-COL_W * 0.4, COL_W * 0.4), geo.water_up, 0.75);
        bba_juice::puff(p, 0xe4f6ff, 2, 1.6, 0.14);
    }
}

/// a column, drawn: twigs criss-crossed up its height, packed mud filling the sealed part
fn column_model(c: &Col, i: usize) -> Model {
    let mut m = Model::new();
    let h = c.height();
    if h < 0.02 { return m; }
    let sealed = h * (1.0 - c.leak()).max(c.mud * MUD_H / h.max(0.01));
    let mh = sealed.min(h).max(c.mud * MUD_H);
    if mh > 0.02 {
        let k = m.part(None, Shape::Box(COL_W * 0.98, mh, 1.0), 0x5a4030, Vec3::new(0.0, mh / 2.0, -0.1));
        m.rot(k, 0.0, 0.0, ((i as f32) * 2.7).sin() * 0.015);
        // a rounded, wet-looking top
        for j in 0..3 {
            let s = (i * 13 + j * 7) as f32;
            let b = m.part(None, Shape::Sphere(0.45, 7, 4), if j == 1 { 0x654a36 } else { 0x5a4030 }, Vec3::new((j as f32 - 1.0) * COL_W * 0.3, mh, -0.1 + (s * 1.9).sin() * 0.15));
            m.scl(b, 1.0, 0.35, 1.15);
        }
    }
    let q = c.quality();
    let tc = if q > 2.2 { 0x4b4a55 } else if q > 1.4 { 0x6e4728 } else if q > 0.9 { 0x8a5a33 } else { 0x9a7a50 };
    let n = (c.twigs.round() as usize * 3).min(42);
    for k in 0..n {
        let s = (i * 97 + k * 31) as f32;
        let y = (k as f32 + 0.5) / n as f32 * h;
        let len = 1.3 + (s * 1.7).sin().abs() * 0.9;
        let p = Vec3::new((s * 3.1).sin() * COL_W * 0.3, y, (s * 5.3).sin() * 0.45 - 0.1);
        let st = m.part(None, Shape::Cyl(0.045, 0.035, len, 5), tc, p);
        m.rot(st, (s * 2.3).sin() * 0.5, (s * 1.3).sin() * 0.8, std::f32::consts::FRAC_PI_2 + (s * 0.7).sin() * 0.35);
    }
    m
}

fn dam_sync(mut dam: ResMut<Dam>, mut geo: ResMut<Geo>, mut cmd: Commands, mut kit: ResMut<Kit>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>,
    mut first: Local<bool>) {
    if !dam.dirty { return; }
    dam.dirty = false;
    let silent = !*first; *first = true;
    for i in 0..NCOL {
        let c = dam.cols[i];
        let key = (c.twigs.round() as i32 * 100 + (c.quality() * 3.0) as i32, (c.mud * 2.0).round() as i32 + ((c.leak() * 4.0).round() as i32) * 1000);
        if dam.keys[i] == key && dam.ents[i].is_some() { continue; }
        let grew = dam.keys[i].0 >= 0 && key.0 / 100 > dam.keys[i].0 / 100;
        dam.keys[i] = key;
        if let Some(e) = dam.ents[i].take() { cmd.entity(e).despawn(); }
        let h = c.height();
        let x = Dam::col_x(i);
        let e = cmd.spawn((Transform::from_xyz(x, BED, 0.0), Visibility::default(), DamPart, LevelEnt)).id();
        spawn_model(&mut cmd, &mut kit, &mut meshes, &mut mats, e, &column_model(&c, i), false);
        if h > 0.05 {
            cmd.spawn((Collider::cuboid(COL_W / 2.0, h / 2.0 + 0.5, 0.6), Transform::from_xyz(0.0, h / 2.0 - 0.5, -0.1), RigidBody::Fixed,
                CollisionGroups::new(G_GROUND, G_THING | G_HELD), Friction::coefficient(0.5), DamBody, crate::things::Ground, ChildOf(e)));
        }
        if grew && !silent { cmd.entity(e).insert(Pop { t: 0.6, s: 1.0, dur: 0.75 }); }
        dam.ents[i] = Some(e);
    }
    let top = dam.top();
    let nd = dam.decor.len();
    for i in 0..nd {
        if dam.decor[i].ent.is_some() { continue; }
        let m = trophy(dam.decor[i].color);
        let x = -6.0 + (i % 5) as f32 * 3.0;
        let y = (BED + dam.cols[Dam::col_at(x)].height()).max(BASE_WATER);
        let e = cmd.spawn((Transform::from_xyz(x, y + 0.45, -0.25).with_scale(Vec3::splat(0.01)), Visibility::default(), DamPart, LevelEnt, Pop { t: 0.0, s: 1.5, dur: 0.5 })).id();
        spawn_model(&mut cmd, &mut kit, &mut meshes, &mut mats, e, &m, false);
        dam.decor[i].ent = Some(e);
    }
    let r = dam.rating(); let li = loc_idx(); dam.best[li] = dam.best[li].max(r);
    let was_catching = geo.catching();
    for i in 0..NCOL { geo.cols[i] = BED + dam.cols[i].height(); }
    geo.dam_n = if dam.is_empty() { 0 } else { NCOL };
    geo.dam_top = top; geo.dam_back_z = dam.back_z();
    geo.water_up_target = dam.pond();
    if silent { geo.water_up = geo.water_up_target; }
    if !silent && !was_catching && geo.catching() {
        toast("the pond rises over the old river line. <b>floating things now get stuck against your dam</b>, and fish move into your pond.", false, 6000);
    }
}
