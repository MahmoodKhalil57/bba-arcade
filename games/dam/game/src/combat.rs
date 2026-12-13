//! Phase 3: the fights. Enemies (raid groups and bosses) called by the ritual rock, their AI and phase-2 specials,
//! weapons and projectiles, explosions, kill montages, trophies, raids won or lost, and the raft to the next river.
use bba_web::*;
use crate::dam::Dam;
use crate::data::*;
use crate::econ::*;
use crate::models::*;
use crate::player::{Beaver, PlayerSet, TAIL_LEN, TAIL_W};
use crate::things::*;
use bba_core::*;
use crate::world::*;
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;
use serde_json::json;
use std::cell::RefCell;
use std::f32::consts::PI;

// ---------------------------------------------------------------- queues: any system can hit an enemy or set off a blast
pub struct Hit { pub e: Entity, pub dmg: f32, pub how: &'static str, pub by: Option<Entity>, pub dist: f32, pub knock: Vec3 }
struct Blast { p: Vec3, r: f32, dmg: f32, player: bool, by: Option<Entity> }
thread_local! {
    static HITS: RefCell<Vec<Hit>> = const { RefCell::new(Vec::new()) };
    static BLASTS: RefCell<Vec<Blast>> = const { RefCell::new(Vec::new()) };
}
pub fn hit_enemy(h: Hit) { HITS.with(|q| q.borrow_mut().push(h)); }

/// what kind of fight: a lure's mini-boss (farmable), the quest's mid-tier boss, or the river's boss (called by a finished dam)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RaidKind { Mini, Quest, Boss }
thread_local! {
    static RAID_REQ: RefCell<Vec<RaidKind>> = const { RefCell::new(Vec::new()) };
    static RAID_BUSY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
/// ask for a raid to start (from systems that don't own the raid state); false if one is already running
pub fn request_raid(k: RaidKind) -> bool { if RAID_BUSY.with(|b| b.get()) { return false; } RAID_REQ.with(|q| q.borrow_mut().push(k)); true }
/// an explosion: `player` blasts hurt enemies (and you, a bit); enemy blasts hurt players and the dam
pub fn boom(p: Vec3, r: f32, dmg: f32, player: bool, by: Option<Entity>) { BLASTS.with(|q| q.borrow_mut().push(Blast { p, r, dmg, player, by })); }

// ---------------------------------------------------------------- components and state
#[derive(Component)]
pub struct Enemy {
    pub c: &'static EType, pub pos: Vec3, pub hp: f32, pub max_hp: f32, pub yaw: f32, pub cd: f32, pub aggro_t: f32, pub flash: f32,
    pub kv: Vec3, pub vy: f32, pub air: f32, pub special: f32, pub p2_t: f32, pub charging: f32, pub charge_hit: bool, pub seed: f32,
    pub dead: bool, pub moving: bool, pub spd: f32, pub atk: f32, pub phase: u8, pub immortal: f32, pub beam_t: f32,
    pub vis: Entity, pub s0: f32, pub rig: Rig, pub step: f32, pub sw: f32, pub fl_on: bool, pub e0: Vec<LinearRgba>,
}
impl Enemy { pub fn center(&self) -> Vec3 { self.pos + Vec3::Y * self.c.hc } }

#[derive(Component)]
pub struct Proj { player: bool, by: Option<Entity>, pos: Vec3, vel: Vec3, dmg: f32, grav: f32, aoe: f32, size: f32, life: f32, start: Vec3, hits: Vec<Entity>, push: f32, color: u32 }

/// an airstrike marker: explodes when the timer runs out
#[derive(Component)]
struct Strike { t: f32, p: Vec3, visual: bool }

#[derive(Component)]
pub struct RaftC;

pub struct RaidRun { pub kind: RaidKind, pub boss: bool, pub list: Vec<Entity>, pub leader: Entity, pub time: f32, pub lost: u32, pub prop: Entity, pub top: Entity, pub name: &'static str, pub max_total: f32 }
#[derive(Resource, Default)]
pub struct RaidSt { pub run: Option<RaidRun>, pub warn_t: f32, pub ui_t: f32, pub kill_times: Vec<f32>, pub cleared_t: f32 }

/// waves: a growing dam draws attackers; the closer it is to the goal, the sooner and the more of them
#[derive(Resource)]
pub struct WaveSt { pub t: f32, pub n: u32, pub marks: u8, pub boss_in: f32 }
impl Default for WaveSt { fn default() -> Self { WaveSt { t: 90.0, n: 0, marks: 0, boss_in: -1.0 } } }
#[derive(Component)]
pub struct WaveFoe;

#[derive(Resource, Default)]
pub struct TravelSt { pub t: f32, pub busy: bool, carry: Vec<(Entity, Stash)>, restore_in: u8 }

/// LMB with a weapon in your paws
#[derive(Message, Clone, Copy)]
pub struct Fire { pub by: Entity }

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CombatSet;

pub struct CombatPlugin;
impl Plugin for CombatPlugin {
    fn build(&self, app: &mut App) {
        // co-op guests draw the host's projectiles and strike markers
        bba_web::echo::on_custom("proj", |d| queue_vis(VisFx::Proj(Vec3::new(d[0], d[1], d[2]), Vec3::new(d[3], d[4], d[5]), d[6], d[7], d[8] as u32, d[9])));
        bba_web::echo::on_custom("strike", |d| queue_vis(VisFx::Strike(Vec3::new(d[0], d[1], d[2]), d[3])));
        app.init_resource::<RaidSt>().init_resource::<TravelSt>().init_resource::<WaveSt>().add_message::<Fire>()
            .add_systems(FixedUpdate, thrown_hits.before(PhysicsSet::SyncBackend).run_if(crate::net::authority))
            .add_systems(Update, (on_load, (enemy_ai, weapons, tail_slams, projectiles, explosions, timber, apply_hits, raid_update, ritual_check, waves, travel).chain().run_if(crate::net::authority),
                strikes, vis_fx, beams, raft, anim_enemies, debug3).chain().in_set(CombatSet).after(PlayerSet).after(LevelSet));
    }
}

// ---------------------------------------------------------------- co-op guests: projectiles and strike markers are drawn, not simulated
pub enum VisFx { Proj(Vec3, Vec3, f32, f32, u32, f32), Strike(Vec3, f32) }
thread_local! { static VIS: RefCell<Vec<VisFx>> = const { RefCell::new(Vec::new()) }; }
pub fn queue_vis(v: VisFx) { VIS.with(|q| q.borrow_mut().push(v)); }
#[derive(Component)]
struct VisProj { vel: Vec3, grav: f32, life: f32 }
fn vis_fx(time: Res<Time>, geo: Res<Geo>, mut spn: Spawner, mut q: Query<(Entity, &mut VisProj, &mut Transform)>) {
    let list: Vec<VisFx> = VIS.with(|q| q.borrow_mut().drain(..).collect());
    for v in list {
        match v {
            VisFx::Proj(p, vel, grav, size, color, life) => {
                let mesh = spn.kit.mesh(&mut spn.meshes, Shape::Sphere(1.0, 8, 6));
                let mat = spn.kit.mat(&mut spn.mats, color, color, 1);
                spn.cmd.spawn((Mesh3d(mesh), MeshMaterial3d(mat), Transform::from_translation(p).with_scale(Vec3::splat(size)), bevy::light::NotShadowCaster, LevelEnt, VisProj { vel, grav, life }));
            }
            VisFx::Strike(p, t) => spawn_strike(&mut spn, p, t, true),
        }
    }
    let dt = time.delta_secs().min(0.05);
    for (e, mut v, mut tf) in &mut q {
        let g = v.grav; v.vel.y -= g * dt; let vel = v.vel; tf.translation += vel * dt; v.life -= dt;
        let p = tf.translation;
        if v.life <= 0.0 || p.y < terrain_h(p.x, p.z) || p.y < geo.water_at(p.x, p.z) { spn.cmd.entity(e).despawn(); }
    }
}

fn at(spot: Vec3) -> Vec3 { Vec3::new(spot.x, terrain_h(spot.x, spot.z), spot.z) }
fn dam_point(p: Vec3, dam: &Dam) -> Vec3 { Vec3::new(clamp(p.x, -8.0, 8.0), 0.0, if p.z >= -0.2 { 1.8 } else { dam.back_z() - 1.6 }) }

fn on_load(mut ev: MessageReader<LoadLevel>, mut raid: ResMut<RaidSt>, mut ws: ResMut<WaveSt>) {
    if ev.read().count() == 0 { return; }
    raid.run = None; raid.cleared_t = 0.0; *ws = WaveSt::default();
    RAID_REQ.with(|q| q.borrow_mut().clear()); RAID_BUSY.with(|b| b.set(false));
    HITS.with(|q| q.borrow_mut().clear()); BLASTS.with(|q| q.borrow_mut().clear());
    event_all("boss", "null");
}

// ---------------------------------------------------------------- spawning
pub fn spawn_enemy(spn: &mut Spawner, geo: &Geo, key: &str, pos: Vec3) -> Entity { spawn_enemy_m(spn, geo, key, pos, 1.0) }
pub fn spawn_enemy_m(spn: &mut Spawner, geo: &Geo, key: &str, pos: Vec3, hp_mul: f32) -> Entity {
    let c = etype(key);
    let gy = geo.ground_at(pos.x, pos.z); let wl = geo.water_at(pos.x, pos.z);
    let y = if c.fly > 0.0 { gy.max(wl) + c.fly } else if gy < wl - 0.5 { wl - 0.5 } else { gy };
    let p = Vec3::new(pos.x, y, pos.z);
    let s0 = match c.body { EBody::Quad(o) => o.scale, _ => 1.0 };
    let e = spn.cmd.spawn((Transform::from_translation(p), Visibility::default(), RigidBody::KinematicPositionBased,
        Collider::compound(vec![(Vec3::Y * c.hc, Quat::IDENTITY, Collider::ball(c.r))]), CollisionGroups::new(G_ENEMY, G_THING | G_HELD), LevelEnt)).id();
    let vis = spn.cmd.spawn((Transform::from_scale(Vec3::splat(s0)), Visibility::default(), ChildOf(e))).id();
    let rig = spawn_model(&mut spn.cmd, &mut spn.kit, &mut spn.meshes, &mut spn.mats, vis, &enemy_model(&c.body), true);
    spn.cmd.entity(e).insert(Enemy {
        c, pos: p, hp: c.hp * hp_mul, max_hp: c.hp * hp_mul, yaw: 0.0, cd: rand(0.5, 1.5), aggro_t: 0.0, flash: 0.0, kv: Vec3::ZERO, vy: 0.0, air: 0.0,
        special: if c.spawn > 0.0 { c.spawn } else { rand(2.0, 5.0) }, p2_t: 4.0, charging: 0.0, charge_hit: false, seed: rand(0.0, 10.0),
        dead: false, moving: false, spd: 0.0, atk: 0.0, phase: 1, immortal: 0.0, beam_t: 0.0, vis, s0, rig, step: 0.0, sw: 0.0, fl_on: false, e0: vec![],
    });
    bba_juice::burst(p + Vec3::Y, 0xffffff, 10, 4.0, 0.15);
    e
}

fn spawn_proj(spn: &mut Spawner, p: Proj) {
    let mesh = spn.kit.mesh(&mut spn.meshes, Shape::Sphere(1.0, 8, 6));
    let mat = spn.kit.mat(&mut spn.mats, p.color, p.color, 1);
    bba_web::echo::custom("proj", vec![p.pos.x, p.pos.y, p.pos.z, p.vel.x, p.vel.y, p.vel.z, p.grav, p.size, p.color as f32, p.life]);
    spn.cmd.spawn((Mesh3d(mesh), MeshMaterial3d(mat), Transform::from_translation(p.pos).with_scale(Vec3::splat(p.size)), bevy::light::NotShadowCaster, LevelEnt, p));
}

fn shoot(spn: &mut Spawner, e: &Enemy, target: Vec3) {
    let Some(r) = e.c.ranged else { return; };
    let mut o = e.center(); if e.c.fly > 0.0 { o.y -= e.c.r * 0.2; }
    let dir = target - o; let dist = dir.length();
    let mut v = dir.normalize_or_zero() * r.speed;
    if r.grav > 0.0 { v.y += r.grav * (dist / r.speed) / 2.0; }
    spawn_proj(spn, Proj { player: false, by: None, pos: o, vel: v, dmg: r.dmg, grav: r.grav, aoe: r.aoe, size: r.size, life: 4.0, start: o, hits: vec![], push: 0.0, color: r.color });
    sfx_at(if e.c.heavy { "boom" } else { "zap" }, o, 0.0, "");
}

fn spawn_strike(spn: &mut Spawner, p: Vec3, t: f32, visual: bool) {
    if !visual { bba_web::echo::custom("strike", vec![p.x, p.y, p.z, t]); }
    let mesh = spn.kit.mesh(&mut spn.meshes, Shape::Cyl(3.0, 3.0, 0.04, 24));
    let mat = spn.mats.add(StandardMaterial { base_color: hex(0xff3030).with_alpha(0.5), emissive: hexl(0xff3030), unlit: true, alpha_mode: AlphaMode::Blend, ..default() });
    spn.cmd.spawn((Mesh3d(mesh), MeshMaterial3d(mat), Transform::from_translation(p), Strike { t, p, visual }, bevy::light::NotShadowCaster, LevelEnt));
}

pub fn damage_dam(dam: &mut Dam, raid: &mut RaidSt, a: f32, x: f32, now: f32) {
    if dam.is_empty() { return; }
    let broke = dam.damage(a, x);
    for (p, c) in &broke { bba_juice::burst(*p, *c, 10, 5.0, 0.2); sfx_at("hit", *p, 0.0, ""); }
    if let Some(r) = raid.run.as_mut() { r.lost += broke.len() as u32; }
    if now - raid.warn_t > 7.0 { raid.warn_t = now; toast("your dam is under attack!", false, 2500); }
}

/// things fly away from a point (mostly upward); anything already flying fast is left alone
fn push_blast<F: bevy::ecs::query::QueryFilter>(things: &mut Query<(&mut Thing, &Transform, &mut Velocity, &mut Sleeping), F>, pos: Vec3, r: f32, force: f32) {
    for (t, tf, mut v, mut sl) in things.iter_mut() {
        if t.held_by.is_some() { continue; }
        let d = tf.translation - pos; let dd = d.length();
        if dd > r || v.linear.length() > 25.0 { continue; }
        let mut n = d / dd.max(0.01); n.y = n.y.max(0.0) + 2.0; let n = n.normalize();
        let k = (1.0 - 0.6 * dd / r) * force * t.mass.min(12.0) / t.mass;
        sl.sleeping = false; v.linear += n * k; v.angular = Vec3::new(rand(-8.0, 8.0), rand(-8.0, 8.0), rand(-8.0, 8.0));
    }
}
/// a shove along the ground (slams and roars)
fn push_things<F: bevy::ecs::query::QueryFilter>(things: &mut Query<(&mut Thing, &Transform, &mut Velocity, &mut Sleeping), F>, pos: Vec3, r: f32, force: f32) {
    for (t, tf, mut v, mut sl) in things.iter_mut() {
        if t.held_by.is_some() { continue; }
        let p = tf.translation; let (dx, dz) = (p.x - pos.x, p.z - pos.z); let dd = dx.hypot(dz);
        if dd < r && dd > 0.01 { sl.sleeping = false; v.linear += Vec3::new(dx / dd * force * 0.3, force * 0.25, dz / dd * force * 0.3); }
    }
}

// ---------------------------------------------------------------- enemy AI
type ThingsQ<'w, 's, F> = Query<'w, 's, (&'static mut Thing, &'static Transform, &'static mut Velocity, &'static mut Sleeping), F>;

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn enemy_ai(time: Res<Time>, geo: Res<Geo>, mut dam: ResMut<Dam>, mut raid: ResMut<RaidSt>, mut spn: Spawner, mut q: Query<(Entity, &mut Enemy, &mut Transform)>,
    mut bq: Query<(Entity, &mut Beaver)>, mut things: ThingsQ<Without<Enemy>>) {
    let dt = time.delta_secs().min(0.05);
    if dt <= 0.0 { return; }
    let now = geo.time;
    let snap: Vec<(Entity, Vec3, f32, bool, &str)> = q.iter().map(|(e, en, _)| (e, en.pos, en.c.r, en.dead, en.c.key)).collect();
    let n_drones = snap.iter().filter(|s| s.4 == "drone" && !s.3).count();
    let players: Vec<(Entity, Vec3, bool)> = bq.iter().map(|(e, b)| (e, b.pos, b.alive)).collect();
    for (ee, mut e, mut tf) in &mut q {
        if e.dead { continue; }
        let c = e.c;
        e.cd -= dt; e.aggro_t -= dt; e.flash -= dt; e.special -= dt; e.atk -= dt; e.immortal -= dt; e.p2_t -= dt;
        let tg = players.iter().filter(|p| p.2).min_by(|a, b| d2(a.1, e.pos).total_cmp(&d2(b.1, e.pos))).copied();
        let to_p = tg.map(|p| d2(p.1, e.pos)).unwrap_or(999.0);
        let tgt_player = tg.is_some() && (to_p < c.aggro || e.aggro_t > 0.0 || dam.is_empty());
        let tp = match tg { Some(p) if tgt_player => p.1, _ => dam_point(e.pos, &dam) };
        let (dx, dz) = (tp.x - e.pos.x, tp.z - e.pos.z); let d = dx.hypot(dz).max(0.001);
        let mut want = if c.ranged.is_some() { c.keep } else if tgt_player { c.range * 0.75 } else { 0.5 };
        let mut spd = c.speed * if e.phase == 2 { 1.25 } else { 1.0 };
        if e.charging > 0.0 { e.charging -= dt; spd *= 2.8; want = 0.0; }
        else if c.charge && tgt_player && e.special <= 0.0 && to_p > 6.0 && to_p < 20.0 { e.charging = 0.75; e.special = 6.0; e.charge_hit = false; sfx_at("roar", e.pos, 0.0, ""); }
        let gy = geo.ground_at(e.pos.x, e.pos.z); let wl = geo.water_at(e.pos.x, e.pos.z);
        if c.fly == 0.0 && gy < wl - 0.5 { spd *= 0.65; }
        e.moving = false;
        if d > want && e.immortal <= 0.0 { let mv = (d - want).min(spd * dt); e.pos.x += dx / d * mv; e.pos.z += dz / d * mv; e.moving = true; }
        let kv = e.kv; e.pos += kv * dt; e.kv *= (-dt * 6.0).exp();
        for (oe, op, or, odead, _) in &snap {
            if *oe == ee || *odead { continue; }
            let (sx, sz) = (e.pos.x - op.x, e.pos.z - op.z); let sd = sx.hypot(sz); let mn = (c.r + or) * 0.8;
            if sd > 0.0 && sd < mn { e.pos.x += sx / sd * (mn - sd) * 0.5; e.pos.z += sz / sd * (mn - sd) * 0.5; }
        }
        e.pos.x = clamp(e.pos.x, -95.0, 95.0); e.pos.z = clamp(e.pos.z, -95.0, 95.0);
        e.yaw = lerp_angle(e.yaw, dx.atan2(dz), dt * 8.0);
        e.spd = if e.moving { spd } else { 0.0 };
        let gy2 = geo.ground_at(e.pos.x, e.pos.z); let wl2 = geo.water_at(e.pos.x, e.pos.z);
        if c.fly > 0.0 { e.pos.y = lerp(e.pos.y, gy2.max(wl2) + c.fly + (now * 2.0 + e.seed).sin() * 0.4, (dt * 3.0).min(1.0)); }
        else {
            if e.vy != 0.0 || e.air > 0.0 { e.vy -= 22.0 * dt; let vy = e.vy; e.air += vy * dt; if e.air <= 0.0 { e.air = 0.0; e.vy = 0.0; } }
            e.pos.y = (if gy2 < wl2 - 0.5 { wl2 - 0.5 } else { gy2 }) + e.air;
        }
        if e.immortal <= 0.0 {
            if let Some((pe, ppos, _)) = tg && tgt_player {
                let pc = ppos + Vec3::Y * 0.6;
                if let Some(r) = c.ranged { if to_p < r.range && e.cd <= 0.0 { e.cd = r.cd * rand(0.8, 1.2); shoot(&mut spn, &e, pc); } }
                else if to_p < c.range + 0.4 && e.cd <= 0.0 && (ppos.y - e.pos.y).abs() < 3.0 {
                    e.cd = c.cd; e.atk = 0.3;
                    if let Ok((_, mut b)) = bq.get_mut(pe) { b.hurt(c.dmg, Vec3::new(dx / d, 0.2, dz / d) * 6.0); }
                }
                if e.charging > 0.0 && !e.charge_hit && to_p < c.range + 0.6 {
                    e.charge_hit = true;
                    if let Ok((_, mut b)) = bq.get_mut(pe) { b.hurt(c.dmg * 1.3, Vec3::new(dx / d, 0.3, dz / d) * 12.0); }
                }
            } else if let Some(r) = c.ranged {
                if d < r.range && e.cd <= 0.0 { e.cd = r.cd * rand(0.8, 1.2); let top = dam.top(); shoot(&mut spn, &e, Vec3::new(tp.x, top - 0.5, tp.z)); }
            } else if d < 2.0 && !dam.is_empty() {
                damage_dam(&mut dam, &mut raid, c.dam * dt, e.pos.x, now);
                if e.cd <= 0.0 { e.cd = c.cd; e.atk = 0.3; bba_juice::burst(Vec3::new(e.pos.x, dam.top(), if e.pos.z > 0.0 { 0.6 } else { dam.back_z() }), 0x6a4a2a, 4, 3.0, 0.15); }
            }
            if e.phase == 2 && e.p2_t <= 0.0 { phase2_special(&mut e, to_p, tg.map(|p| p.1).unwrap_or(tp), &mut spn, &mut bq, &mut things, &geo); }
        }
        // the mothership drops drones
        if c.spawn > 0.0 && e.special <= 0.0 && raid.run.is_some() {
            e.special = c.spawn;
            if n_drones < 6 { for _ in 0..2 { spawn_enemy(&mut spn, &geo, "drone", e.pos + Vec3::new(rand(-4.0, 4.0), 0.0, rand(-4.0, 4.0))); } }
        }
        // tractor beam: lifts everything under the ship
        if e.beam_t > 0.0 {
            e.beam_t -= dt;
            for (t, ttf, mut v, mut sl) in &mut things {
                let p = ttf.translation;
                if t.held_by.is_some() || (p.x - e.pos.x).hypot(p.z - e.pos.z) > 9.0 { continue; }
                sl.sleeping = false; v.linear.y = lerp(v.linear.y, 6.0, (dt * 3.0).min(1.0)); v.linear.x += (e.pos.x - p.x) * dt; v.linear.z += (e.pos.z - p.z) * dt;
            }
            for (_, mut b) in &mut bq { if b.alive && d2(b.pos, e.pos) < 7.0 { b.vy = b.vy.max(7.0); b.ground = false; } }
            if rnd() < dt * 20.0 { bba_juice::puff(Vec3::new(e.pos.x + rand(-5.0, 5.0), e.pos.y - rand(2.0, 12.0), e.pos.z + rand(-5.0, 5.0)), 0x7cff6a, 1, 1.0, 0.2); }
        }
        // walkers shove beavers out of their way
        if c.fly == 0.0 {
            for (_, mut b) in &mut bq {
                let (px, pz) = (b.pos.x - e.pos.x, b.pos.z - e.pos.z); let dd = px.hypot(pz); let mn = c.r * 0.9 + 0.45;
                if dd < mn && dd > 0.01 && (b.pos.y - e.pos.y).abs() < 2.0 + c.hc { b.pos.x = e.pos.x + px / dd * mn; b.pos.z = e.pos.z + pz / dd * mn; }
            }
        }
        tf.translation = e.pos; tf.rotation = Quat::from_rotation_y(e.yaw);
    }
}

#[allow(clippy::type_complexity)]
fn phase2_special(e: &mut Enemy, to_p: f32, tp: Vec3, spn: &mut Spawner, bq: &mut Query<(Entity, &mut Beaver)>, things: &mut ThingsQ<Without<Enemy>>, geo: &Geo) {
    match e.c.p2 {
        P2::Slam => {
            e.p2_t = 6.0;
            if to_p < 12.0 {
                sfx_at("boom", e.pos, 0.0, ""); bba_juice::boom(e.pos + Vec3::Y * 0.3, 7.0, 0x8a6a4a); bba_juice::shake(0.05);
                for (_, mut b) in bq.iter_mut() { if b.alive && d2(b.pos, e.pos) < 7.0 { let k = Vec3::new(b.pos.x - e.pos.x, 4.0, b.pos.z - e.pos.z).normalize_or_zero() * 14.0; b.hurt(20.0, k); } }
                push_things(things, e.pos, 10.0, 14.0);
                toast("GROUND SLAM", false, 1200);
            }
        }
        P2::Roar => {
            e.p2_t = 8.0; sfx_at("roar", e.pos, 0.0, ""); bba_juice::shake(0.05);
            for (_, mut b) in bq.iter_mut() { if b.alive && d2(b.pos, e.pos) < 12.0 { let k = Vec3::new(b.pos.x - e.pos.x, 2.0, b.pos.z - e.pos.z).normalize_or_zero() * 16.0; b.hurt(8.0, k); } }
            push_things(things, e.pos, 12.0, 12.0);
            toast("ROOOAR", false, 1200);
        }
        P2::Airstrike => {
            e.p2_t = 7.0; toast("incoming airstrike!", false, 1500);
            for k in 0..5 { let mut p = tp + Vec3::new(rand(-7.0, 7.0), 0.0, rand(-7.0, 7.0)); p.y = geo.surface_at(p.x, p.z) + 0.05; spawn_strike(spn, p, 1.4 + k as f32 * 0.15, false); }
        }
        P2::Beam => { e.p2_t = 9.0; e.beam_t = 3.0; toast("TRACTOR BEAM", false, 1500); }
        P2::Howl | P2::None => e.p2_t = 99.0,
    }
}

// ---------------------------------------------------------------- weapons
fn aim_point(b: &Beaver, enemies: &Query<(Entity, &Enemy)>) -> Vec3 {
    let o = b.eye(); let d = b.look_dir(); let mut best = 90.0f32;
    for (_, e) in enemies {
        if e.dead { continue; }
        let oc = o - e.center(); let bb = oc.dot(d); let cc = oc.length_squared() - e.c.r * e.c.r; let disc = bb * bb - cc;
        if disc < 0.0 { continue; }
        let t = -bb - disc.sqrt();
        if t > 0.3 && t < best { best = t; }
    }
    let mut t = 1.0;
    while t < best { let p = o + d * t; if p.y < terrain_h(p.x, p.z) { best = t; break; } t += 0.8; }
    o + d * best
}

/// a laser beam, drawn for a moment
#[derive(Component)]
struct Beam(f32);
fn beams(time: Res<Time>, mut cmd: Commands, mut q: Query<(Entity, &mut Beam)>) {
    for (e, mut b) in &mut q { b.0 -= time.delta_secs(); if b.0 <= 0.0 { cmd.entity(e).despawn(); } }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn weapons(mut ev: MessageReader<Fire>, mut bq: Query<&mut Beaver>, mut things: Query<(Entity, &mut Thing, &Transform)>, enemies: Query<(Entity, &Enemy)>, prog: Res<Prog>, geo: Res<Geo>, mut spn: Spawner) {
    for f in ev.read() {
        let Ok(mut b) = bq.get_mut(f.by) else { continue; };
        let Some(h) = b.held else { continue; };
        let Ok((_, mut t, tf)) = things.get_mut(h) else { continue; };
        let Some(w) = weap(t.key) else { continue; };
        let origin = tf.translation;
        let mul = prog.dmg_mul(); let pp = b.pos;
        // rocks: throw one real rock; the stack in your paws shrinks
        if t.key == "rock" {
            let aim = aim_point(&b, &enemies);
            let dir = (aim - origin).normalize_or(b.look_dir());
            let vel = dir * w.speed + Vec3::Y * 2.5;
            let e = spn.thing(geo.time, "rock", origin + dir * 0.4, SpawnOpts { worth: 1.0, vel, ..default() });
            spn.cmd.entity(e).insert(crate::econ::Tossed);
            sfx_at("throw", origin, 0.0, "");
            t.worth = t.worth.max(1.0) - 1.0;
            if t.worth < 0.5 { spn.cmd.entity(h).despawn(); b.held = None; }
            continue;
        }
        if w.melee {
            sfx_at("slap", pp + Vec3::Y * 0.6, 0.0, "");
            // a swing all around you shows as a ring of dust
            if w.arc >= PI - 0.01 { bba_juice::puff(pp + Vec3::Y * 0.5, 0xd8c8a8, 10, w.range * 1.6, 0.16); }
            for (ee, e) in &enemies {
                if e.dead { continue; }
                let (dx, dz) = (e.pos.x - pp.x, e.pos.z - pp.z); let d = dx.hypot(dz) - e.c.r * 0.7;
                if d > w.range || ang_diff(dx.atan2(dz), b.yaw).abs() > w.arc || (e.center().y - (pp.y + 0.6)).abs() > 2.5 + e.c.r { continue; }
                hit_enemy(Hit { e: ee, dmg: w.dmg * mul, how: "spear", by: Some(f.by), dist: 0.0, knock: Vec3::new(dx, 0.0, dz).normalize_or_zero() * 5.0 * w.push });
            }
            let held = h;
            for (te, mut th, ttf) in &mut things {
                if te == held || !th.alive { continue; }
                let p = ttf.translation; let (dx, dz) = (p.x - pp.x, p.z - pp.z);
                if dx.hypot(dz) < w.range && ang_diff(dx.atan2(dz), b.yaw).abs() <= w.arc { hurt_thing(&mut th, w.dmg * mul, p, "spear"); }
            }
            continue;
        }
        if w.beam {
            // an instant beam: through every enemy on the line, stopped by the ground
            let o = b.eye() + b.look_dir() * 0.3; let d = b.look_dir();
            let mut len = w.range; let mut k = 0.5;
            while k < len { let p = o + d * k; if p.y < terrain_h(p.x, p.z) { len = k; break; } k += 0.5; }
            for (ee, e) in &enemies {
                if e.dead { continue; }
                let oc = e.center() - o; let along = oc.dot(d);
                if along < 0.0 || along > len { continue; }
                if (oc - d * along).length() < e.c.r + 0.25 { hit_enemy(Hit { e: ee, dmg: w.dmg * mul, how: "proj", by: Some(f.by), dist: along, knock: Vec3::ZERO }); }
            }
            let end = o + d * len;
            let mesh = spn.kit.mesh(&mut spn.meshes, Shape::Cyl(1.0, 1.0, 1.0, 6));
            let mat = spn.kit.mat(&mut spn.mats, w.color, w.color, 1);
            let mid = (origin + end) / 2.0; let dir = (end - origin).normalize_or_zero();
            spn.cmd.spawn((Mesh3d(mesh), MeshMaterial3d(mat), Transform::from_translation(mid).with_rotation(Quat::from_rotation_arc(Vec3::Y, dir)).with_scale(Vec3::new(0.05, (end - origin).length(), 0.05)),
                bevy::light::NotShadowCaster, LevelEnt, Beam(0.06)));
            if rnd() < 0.4 { bba_juice::burst(end, w.color, 2, 2.0, 0.08); sfx_at("zap", origin, 0.0, ""); }
            continue;
        }
        let aim = aim_point(&b, &enemies);
        let dir = (aim - origin).normalize_or(b.look_dir());
        spawn_proj(&mut spn, Proj { player: true, by: Some(f.by), pos: origin, vel: dir * w.speed, dmg: w.dmg * mul, grav: w.grav, aoe: w.aoe, size: w.size, life: 2.5, start: origin, hits: vec![], push: w.push, color: w.color });
        sfx_at(if w.aoe > 0.0 { "boom" } else { "shoot" }, origin, 0.0, "");
    }
}

/// the tail slam: everything in the tail-shaped strip right behind the beaver gets whacked
fn tail_slams(mut ev: MessageReader<Slap>, prog: Res<Prog>, enemies: Query<(Entity, &Enemy)>, bq: Query<&Beaver>) {
    for s in ev.read() {
        let Ok(b) = bq.get(s.by) else { continue; };
        let back = -fwd(s.yaw); let side = Vec3::new(back.z, 0.0, -back.x);
        let mut hit = false;
        for (ee, e) in &enemies {
            if e.dead { continue; }
            let rel = e.pos - b.pos; let along = rel.dot(back); let across = rel.dot(side).abs();
            if along < -e.c.r * 0.5 || along > TAIL_LEN + e.c.r * 0.8 || across > TAIL_W + e.c.r * 0.8 || (e.center().y - (b.pos.y + 0.5)).abs() > 1.6 + e.c.r { continue; }
            hit_enemy(Hit { e: ee, dmg: 25.0 * prog.dmg_mul(), how: "slam", by: Some(s.by), dist: 0.0, knock: back * 7.0 });
            hit = true;
        }
        if hit { bba_juice::shake(0.02); }
    }
}

/// thrown things that fly into an enemy hurt it (checked before the physics step, while they still have their speed)
fn thrown_hits(geo: Res<Geo>, time: Res<Time>, mut things: Query<(Entity, &mut Thing, &Transform, &Velocity)>, enemies: Query<(Entity, &Enemy)>, mut cmd: Commands, mut beavers: Query<&mut Beaver>) {
    let now = geo.time; let dt = time.delta_secs();
    for (te, mut t, tf, v) in &mut things {
        if t.held_by.is_some() || now - t.thrown_t > 3.0 || now - t.hit_t < 0.4 { continue; }
        let spd = v.linear.length(); if spd < 5.5 { continue; }
        let p = tf.translation;
        for (ee, en) in &enemies {
            if en.dead || p.distance(en.center()) > en.c.r + t.r + spd * dt + 0.15 { continue; }
            t.hit_t = now;
            if t.key == "mud" { t.thrown_t = -99.0; boom(p, 3.6, 100.0, true, t.thrown_by); remove_thing(&mut cmd, te, &t, &mut beavers); break; }
            hit_enemy(Hit { e: ee, dmg: (spd - 4.0) * 4.0 * (t.mass / 2.0).sqrt(), how: "thrown", by: t.thrown_by, dist: t.thrown_from.distance(p), knock: Vec3::new(v.linear.x, 0.0, v.linear.z).normalize_or_zero() * 4.0 });
            break;
        }
    }
}

// ---------------------------------------------------------------- projectiles, strikes, explosions
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn projectiles(time: Res<Time>, geo: Res<Geo>, mut cmd: Commands, mut q: Query<(Entity, &mut Proj, &mut Transform)>, enemies: Query<(Entity, &Enemy)>,
    mut things: Query<(Entity, &mut Thing, &Transform, &mut Velocity, &mut Sleeping), Without<Proj>>, mut bq: Query<&mut Beaver>, mut dam: ResMut<Dam>, mut raid: ResMut<RaidSt>) {
    let dt = time.delta_secs().min(0.05);
    for (pe, mut p, mut tf) in &mut q {
        let g = p.grav; p.vel.y -= g * dt; let v = p.vel; p.pos += v * dt; p.life -= dt; tf.translation = p.pos;
        let pos = p.pos;
        let (mut hit, mut splash) = (false, false);
        if pos.y < terrain_h(pos.x, pos.z) { hit = true; } else if pos.y < geo.water_at(pos.x, pos.z) { hit = true; splash = true; }
        if !hit && p.player {
            for (ee, en) in &enemies {
                if en.dead || p.hits.contains(&ee) { continue; }
                if pos.distance(en.center()) < en.c.r + p.size + 0.2 {
                    hit_enemy(Hit { e: ee, dmg: p.dmg, how: "proj", by: p.by, dist: pos.distance(p.start), knock: Vec3::new(v.x, 0.0, v.z).normalize_or_zero() * 3.0 });
                    p.hits.push(ee); hit = true; break;
                }
            }
            if !hit {
                for (te, mut t, ttf, mut tv, mut sl) in &mut things {
                    if t.held_by.is_some() || p.hits.contains(&te) { continue; }
                    let tp = ttf.translation;
                    if tp.distance(pos) < t.r + p.size + 0.25 {
                        sl.sleeping = false;
                        let k = p.push * t.mass.min(6.0) / t.mass; tv.linear += Vec3::new(v.x / 40.0 * k, k, v.z / 40.0 * k);
                        if t.alive { hurt_thing(&mut t, p.dmg, tp, "proj"); }
                        if t.d.crate_ { t.broke = true; }
                        p.hits.push(te); hit = true; break;
                    }
                }
            }
        } else if !hit {
            for mut b in &mut bq {
                if b.alive && pos.distance(b.pos + Vec3::Y * 0.6) < 0.8 + p.size { if p.aoe == 0.0 { b.hurt(p.dmg, Vec3::new(v.x, 0.0, v.z).normalize_or_zero() * 4.0); } hit = true; break; }
            }
            if !hit && !dam.is_empty() && pos.x.abs() < DAM_HALF && pos.z < 0.6 && pos.z > dam.back_z() - 0.4 && pos.y < BED + dam.cols[Dam::col_at(pos.x)].height() + 0.2 {
                if p.aoe == 0.0 { damage_dam(&mut dam, &mut raid, p.dmg, pos.x, geo.time); }
                hit = true;
            }
        }
        if hit || p.life <= 0.0 {
            if hit && p.aoe > 0.0 { boom(pos, p.aoe, p.dmg, p.player, p.by); } else if hit { bba_juice::burst(pos, if splash { 0xbfe8ff } else { p.color }, 5, 3.0, 0.1); }
            cmd.entity(pe).despawn();
        }
    }
}

fn strikes(time: Res<Time>, raid: Res<RaidSt>, mut cmd: Commands, mut q: Query<(Entity, &mut Strike, &MeshMaterial3d<StandardMaterial>)>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let dt = time.delta_secs();
    for (e, mut s, m) in &mut q {
        if raid.run.is_none() && !s.visual { cmd.entity(e).despawn(); continue; }
        s.t -= dt;
        if let Some(mut mm) = mats.get_mut(&m.0) { mm.base_color = mm.base_color.with_alpha(0.35 + 0.3 * (time.elapsed_secs() * 20.0).sin()); }
        if s.t <= 0.0 { cmd.entity(e).despawn(); if !s.visual { boom(s.p, 3.0, 22.0, false, None); } }
    }
}

#[allow(clippy::too_many_arguments)]
fn explosions(geo: Res<Geo>, prog: Res<Prog>, mut spn: Spawner, enemies: Query<(Entity, &Enemy)>, mut things: ThingsQ<()>, mut bq: Query<&mut Beaver>, mut dam: ResMut<Dam>, mut raid: ResMut<RaidSt>) {
    let list: Vec<Blast> = BLASTS.with(|q| q.borrow_mut().drain(..).collect());
    let mut rng = Rng((rnd() * 4e9) as u32);
    for bl in list {
        let (pos, r) = (bl.p, bl.r);
        let dmg = if bl.player { bl.dmg * prog.dmg_mul() } else { bl.dmg };
        bba_juice::boom(pos, r, if bl.player { 0x9a6a3a } else { 0xffaa33 });
        bba_juice::burst(pos, if bl.player { 0x5a3b1e } else { 0xff8833 }, 16, 7.0, 0.25);
        bba_juice::shake((r * 0.012).min(0.09));
        sfx_at("boom", pos, 0.0, "");
        let wl = geo.water_at(pos.x, pos.z);
        if bl.player {
            for (ee, en) in &enemies {
                if en.dead { continue; }
                let c = en.center(); let dd = pos.distance(c);
                if dd < r + en.c.r { hit_enemy(Hit { e: ee, dmg: dmg * (1.0 - 0.4 * clamp(dd / (r + en.c.r), 0.0, 1.0)), how: "boom", by: bl.by, dist: 0.0, knock: (c - pos).with_y(0.0).normalize_or_zero() * 8.0 }); }
            }
            for (mut t, tf, ..) in &mut things { let p = tf.translation; if t.alive && p.distance(pos) < r + t.r { hurt_thing(&mut t, dmg, p, "boom"); } }
            // a blast under water spits fish out
            if pos.y < wl - 0.1 {
                let n = 3 + (rnd() * 3.0) as usize;
                for k in 0..n {
                    let key = rng.wpick(lv().pond);
                    spn.thing(geo.time, key, pos + Vec3::new(rand(-1.0, 1.0), 1.0 + k as f32 * 0.5, rand(-1.0, 1.0)),
                        SpawnOpts { alive: Some(false), drip: rnd() < prog.drip_chance(), vel: Vec3::new(rand(-3.5, 3.5), rand(9.0, 13.0), rand(-3.5, 3.5)), ..default() });
                }
                bba_juice::burst(pos.with_y(wl + 0.2), 0xffffff, 18, 7.0, 0.14);
                sfx_at("splash", pos, 2.0, "");
            }
            for mut b in &mut bq { if b.alive && pos.distance(b.pos) < r * 0.7 { let k = Vec3::new(b.pos.x - pos.x, 3.0, b.pos.z - pos.z).normalize_or_zero() * 10.0; b.hurt(15.0, k); } }
        } else {
            for mut b in &mut bq {
                if !b.alive { continue; }
                let pc = b.pos + Vec3::Y * 0.6; let dd = pos.distance(pc);
                if dd < r + 0.5 { let k = (pc - pos).with_y(0.0).normalize_or_zero() * 9.0; b.hurt(dmg * (1.0 - 0.4 * clamp(dd / r, 0.0, 1.0)), k); }
            }
            if !dam.is_empty() && pos.x.abs() < DAM_HALF + r && pos.z < 0.6 + r && pos.z > dam.back_z() - r && pos.y < dam.top() + r {
                damage_dam(&mut dam, &mut raid, dmg * 1.3, pos.x, geo.time);
            }
        }
        push_blast(&mut things, pos, r * 1.6, 9.0);
    }
}

/// falling trees crush enemies too
fn timber(mut ev: MessageReader<TreeFell>, enemies: Query<(Entity, &Enemy)>) {
    for f in ev.read() {
        let d = fwd(f.dir);
        for (ee, en) in &enemies {
            if en.dead { continue; }
            let rel = Vec3::new(en.pos.x - f.pos.x, 0.0, en.pos.z - f.pos.z); let along = rel.dot(d);
            if along < 0.0 || along > f.h { continue; }
            if (rel - d * along).length() < 1.2 + en.c.r { hit_enemy(Hit { e: ee, dmg: 220.0, how: "timber", by: None, dist: 0.0, knock: d * 6.0 }); }
        }
    }
}

// ---------------------------------------------------------------- hits, kills, the montage
fn score_kill(h: &Hit, air: bool, overkill: bool, k: Option<&Beaver>, times: &mut Vec<f32>, now: f32) -> f32 {
    let mut b: Vec<(&str, f32)> = vec![];
    match h.how { "melee" => b.push(("BONK", 1.05)), "spear" => b.push(("SKEWERED", 1.1)), "thrown" => b.push(("AIR MAIL", 1.3)), "timber" => b.push(("TIMBER!", 1.5)),
        "slam" => b.push(("SLAM DUNK", 1.2)), "boom" => b.push(("KABOOM", 1.25)), _ => {} }
    if (h.how == "thrown" || h.how == "proj") && h.dist > 15.0 { b.push(("LONG TOSS", 1.3)); }
    if h.how == "proj" && h.dist < 2.5 { b.push(("POINT BLANK", 1.1)); }
    if air { b.push(("FLY FISHING", 1.25)); }
    if let Some(k) = k {
        if k.alive && !k.ground && !k.swim { b.push(("AERIAL", 1.25)); }
        if !k.alive { b.push(("FROM BEYOND THE DAM", 1.5)); }
    }
    if overkill { b.push(("OVERKILL", 1.25)); }
    times.retain(|t| now - t < 3.0); times.push(now);
    match times.len() { 2 => b.push(("DOUBLE BONK", 1.05)), 3 => b.push(("TRIPLE BONK", 1.1)), n if n >= 4 => b.push(("BEAVER PILE", 1.2)), _ => {} }
    if b.len() >= 4 { b.push(("IMPRESSIVE", 2.0)); }
    if b.is_empty() { b.push(("NOOB", 1.01)); }
    let m: f32 = b.iter().map(|x| x.1).product();
    event_all("montage", &json!({ "list": b, "m": m }).to_string());
    m
}

#[allow(clippy::too_many_arguments)]
fn apply_hits(geo: Res<Geo>, mut prog: ResMut<Prog>, mut raid: ResMut<RaidSt>, mut spn: Spawner, mut enemies: Query<(Entity, &mut Enemy)>, bq: Query<(Entity, &Beaver)>) {
    let list: Vec<Hit> = HITS.with(|q| q.borrow_mut().drain(..).collect());
    let now = geo.time;
    for h in list {
        let Ok((_, mut e)) = enemies.get_mut(h.e) else { continue; };
        if e.dead { continue; }
        let c = e.center();
        if e.immortal > 0.0 { float_text(c + Vec3::Y * e.c.r, "IMMUNE", "#aaa", 18.0); continue; }
        e.hp -= h.dmg; e.flash = 0.12; e.aggro_t = 6.0;
        if h.knock != Vec3::ZERO && !e.c.heavy { e.kv += h.knock; if e.c.fly == 0.0 { e.vy = e.vy.max((h.knock.length() * 0.45).min(5.0)); } }
        let kill = e.hp <= 0.0;
        float_text(c + Vec3::new(rand(-0.4, 0.4), e.c.r * 0.6 + 0.5, 0.0), &format!("{}", h.dmg.round() as i64),
            if kill { "#ff4a3a" } else if h.how == "timber" { "#ffd25a" } else { "#fff" }, if kill { 28.0 } else if h.how == "timber" { 26.0 } else { 20.0 });
        sfx_at("hit", c, 0.0, "");
        let leader = raid.run.as_ref().map(|r| r.leader == h.e).unwrap_or(false);
        if leader && e.phase == 1 && e.hp < e.max_hp * 0.5 && e.hp > 0.0 {
            e.phase = 2; e.immortal = 1.6; sfx_at("roar", e.pos, 0.0, ""); bba_juice::shake(0.04);
            toast(&format!("{} is furious!", e.c.name), true, 2200);
            if e.c.p2 == P2::Howl { let p = e.pos; for _ in 0..3 { spawn_enemy(&mut spn, &geo, "wolf", p + Vec3::new(rand(-5.0, 5.0), 0.0, rand(-5.0, 5.0))); } }
        }
        if !kill { continue; }
        e.dead = true; prog.kills += 1;
        let killer = h.by.and_then(|b| bq.get(b).ok()).or_else(|| bq.iter().find(|(_, b)| b.local)).map(|(_, b)| b);
        let air = e.c.fly > 0.0 || e.pos.y - geo.ground_at(e.pos.x, e.pos.z) > 0.6;
        let m = score_kill(&h, air, e.hp < -50.0, killer, &mut raid.kill_times, now);
        bba_juice::burst(c, if e.c.fly > 0.0 { 0x5ff5dc } else { 0x8a6a4a }, 18, 6.0, 0.22);
        if e.c.heavy { bba_juice::boom(c, 6.0, 0xffcc66); sfx_at("boom", c, 0.0, ""); bba_juice::shake(0.05); }
        spn.cmd.entity(h.e).despawn();
        if !e.c.drop.is_empty() { spn.thing(now, e.c.drop, c + Vec3::Y * 0.5, SpawnOpts { mult: m, ..default() }); }
        let at_pos = e.pos;
        drop(e);
        // is the raid over? (bosses: the leader; mini raids: everyone in the group)
        let won = match &raid.run {
            Some(r) if r.kind != RaidKind::Mini => r.leader == h.e,
            Some(r) => r.list.iter().all(|x| enemies.get(*x).map(|(_, en)| en.dead).unwrap_or(true)),
            None => false,
        };
        if won { raid_win(&mut raid, &mut prog, &mut spn, &mut enemies, at_pos, m, &geo); }
    }
}

fn end_raid(r: &RaidRun, cmd: &mut Commands, enemies: &mut Query<(Entity, &mut Enemy)>) {
    for (ee, mut en) in enemies.iter_mut() { if !en.dead { en.dead = true; bba_juice::burst(en.center(), 0xffffff, 10, 5.0, 0.15); cmd.entity(ee).despawn(); } }
    cmd.entity(r.prop).despawn();
    event_all("boss", "null");
}

fn raid_win(raid: &mut RaidSt, prog: &mut Prog, spn: &mut Spawner, enemies: &mut Query<(Entity, &mut Enemy)>, at_p: Vec3, mult: f32, geo: &Geo) {
    let Some(r) = raid.run.take() else { return; };
    let l = lv(); let m = MULT[loc_idx()];
    let pos = Vec3::new(at_p.x, geo.surface_at(at_p.x, at_p.z) + 1.5, at_p.z);
    prog.bosses += 1;
    toast(&format!("{} defeated!", r.name), true, 3500);
    sfx("fanfare", 0.0); bba_juice::boom(pos, 5.0, 0xffd25a);
    let flawless = r.lost == 0;
    if flawless { toast("FLAWLESS DAM · trophy worth ×1.5", true, 2600); }
    let (name, worth, rating, meat) = match r.kind {
        RaidKind::Boss => (l.boss.trophy.to_string(), 400.0, 300.0, 3),
        RaidKind::Quest => (format!("{} Trophy", r.name), 220.0, 150.0, 2),
        RaidKind::Mini => (format!("{} Trophy", r.name), 120.0, 80.0, 1),
    };
    spn.thing(geo.time, "trophy", pos, SpawnOpts {
        mult: mult * if flawless { 1.5 } else { 1.0 }, name: Some(name), worth: (worth * m).round(),
        rating: (rating * m).round(), color: l.boss.color, vel: Vec3::new(rand(-2.0, 2.0), 14.0, rand(-2.0, 2.0)), ..default() });
    for _ in 0..meat {
        spn.thing(geo.time, "meat", pos + Vec3::new(rand(-1.0, 1.0), 0.5, rand(-1.0, 1.0)), SpawnOpts { vel: Vec3::new(rand(-5.0, 5.0), 9.0, rand(-5.0, 5.0)), ..default() });
    }
    match r.kind {
        RaidKind::Quest => { prog.quest.beat = true; toast(&format!("go back to <b>{}</b> for your reward.", l.npc.name), false, 6000); }
        RaidKind::Boss => {}
        RaidKind::Mini => toast("throw the trophy onto your dam for a rating boost, or sell it to the otter. buy another lure to farm it again.", false, 5000),
    }
    end_raid(&r, &mut spn.cmd, enemies);
    if r.kind == RaidKind::Boss && !prog.cleared { prog.cleared = true; raid.cleared_t = 2.5; }
    bba_web::persist::request();
}

fn raid_fail(r: RaidRun, dam: &mut Dam, spn: &mut Spawner, enemies: &mut Query<(Entity, &mut Enemy)>, _now: f32) {
    for (p, c) in dam.wreck(0.25) { bba_juice::burst(p, c, 6, 5.0, 0.2); }
    sfx("boom", 0.0); bba_juice::shake(0.07);
    toast(&format!("time's up. the {} wrecked part of your dam and left.", r.name), true, 4000);
    match r.kind {
        RaidKind::Boss => toast("rebuild the dam to the goal and it will come back.", false, 5000),
        RaidKind::Quest => toast(&format!("talk to <b>{}</b> to call it back.", lv().npc.name), false, 5000),
        RaidKind::Mini => {}
    }
    end_raid(&r, &mut spn.cmd, enemies);
    bba_web::persist::request();
}

fn location_cleared(prog: &mut Prog, dam: &Dam) {
    sfx("fanfare", 0.0);
    if loc_idx() + 1 >= LOCS.len() {
        prog.victory = true;
        let t = prog.play_t.round() as i64;
        event_all("victory", &json!({ "total": total_score(dam).round(), "logs": dam.wedged, "kills": prog.kills, "sold": prog.sold, "bosses": prog.bosses, "time": format!("{}m {}s", t / 60, t % 60) }).to_string());
    } else {
        toast(&format!("{} is yours.", lv().name), true, 4000);
        toast("the <b>raft</b> downriver is waiting by the pond.", false, 6000);
    }
    bba_web::persist::request();
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn raid_update(time: Res<Time>, geo: Res<Geo>, mut raid: ResMut<RaidSt>, mut prog: ResMut<Prog>, mut dam: ResMut<Dam>, mut spn: Spawner, mut enemies: Query<(Entity, &mut Enemy)>,
    mut tfs: Query<&mut Transform, Without<Enemy>>) {
    let dt = time.delta_secs();
    prog.play_t += dt;
    if raid.cleared_t > 0.0 { raid.cleared_t -= dt; if raid.cleared_t <= 0.0 { location_cleared(&mut prog, &dam); } }
    RAID_BUSY.with(|b| b.set(raid.run.is_some()));
    let Some(r) = raid.run.as_mut() else { return; };
    r.time -= dt;
    if r.time <= 0.0 { let r = raid.run.take().unwrap(); raid_fail(r, &mut dam, &mut spn, &mut enemies, geo.time); return; }
    if let Ok(mut tf) = tfs.get_mut(r.top) { tf.rotate_y(dt * 2.0); tf.translation.y = 3.0 + (geo.time * 3.0).sin() * 0.2; }
    raid.ui_t -= dt;
    if raid.ui_t > 0.0 { return; }
    raid.ui_t = 0.1;
    let r = raid.run.as_ref().unwrap();
    let (hp, mx) = if r.boss { enemies.get(r.leader).map(|(_, e)| (e.hp.max(0.0), e.max_hp)).unwrap_or((0.0, 1.0)) }
        else { (r.list.iter().map(|x| enemies.get(*x).map(|(_, e)| if e.dead { 0.0 } else { e.hp.max(0.0) }).unwrap_or(0.0)).sum(), r.max_total) };
    let alive = r.list.iter().filter(|x| enemies.get(**x).map(|(_, e)| !e.dead).unwrap_or(false)).count();
    let p2 = enemies.get(r.leader).map(|(_, e)| e.phase == 2).unwrap_or(false);
    let name = if r.kind == RaidKind::Mini && r.list.len() > 1 { format!("{}s ({} left)", r.name, alive) } else { format!("{}{}", r.name, if p2 { " · PHASE 2" } else { "" }) };
    let s = r.time.ceil() as i64;
    event_all("boss", &json!({ "name": name, "hp": hp / mx.max(1.0), "timer": format!("leaves in <b>{}:{:02}</b> · dam chunks torn out: {}", s / 60, s % 60, r.lost) }).to_string());
}

// ---------------------------------------------------------------- the ritual rock
fn start_raid(raid: &mut RaidSt, spn: &mut Spawner, geo: &Geo, kind: RaidKind) {
    let l = lv();
    let (group, time, mul, name) = match kind {
        RaidKind::Boss => (l.boss.group, l.boss.raid, 1.0, etype(l.boss.group[0]).name),
        RaidKind::Quest => (l.qboss.group, 240.0, l.qboss.hp_mul, l.qboss.name),
        RaidKind::Mini => (l.mini.group, l.mini.raid, 1.0, etype(l.mini.group[0]).name),
    };
    let side = if rnd() < 0.5 { -1.0 } else { 1.0 };
    let base = spawn_base(side);
    let list: Vec<Entity> = group.iter().enumerate().map(|(i, k)| spawn_enemy_m(spn, geo, k, base + Vec3::new(rand(-5.0, 5.0), 0.0, rand(-5.0, 5.0)), if i == 0 { mul } else { 1.0 })).collect();
    let g = at(SPOTS.ritual);
    let prop = spn.cmd.spawn((Transform::from_translation(g), Visibility::default(), LevelEnt)).id();
    let mesh = spn.kit.mesh(&mut spn.meshes, Shape::Ico(0.7));
    let mat = spn.kit.mat(&mut spn.mats, l.boss.color, l.boss.color, 0);
    let top = spn.cmd.spawn((Mesh3d(mesh), MeshMaterial3d(mat), Transform::from_xyz(0.0, 3.0, 0.0).with_scale(Vec3::new(0.8, 1.3, 0.8)), ChildOf(prop), bevy::light::NotShadowCaster)).id();
    spn.cmd.spawn((PointLight { color: hex(l.boss.color), intensity: 400_000.0, range: 35.0, shadow_maps_enabled: false, ..default() }, Transform::from_xyz(0.0, 3.2, 0.0), ChildOf(prop)));
    let first = etype(group[0]);
    raid.run = Some(RaidRun { kind, boss: kind == RaidKind::Boss, leader: list[0], list, time, lost: 0, prop, top, name,
        max_total: group.iter().enumerate().map(|(i, k)| etype(k).hp * if i == 0 { mul } else { 1.0 }).sum() });
    raid.ui_t = 0.0;
    RAID_BUSY.with(|b| b.set(true));
    sfx("horn", 0.0); if first.heavy || kind != RaidKind::Mini { sfx("roar", 0.0); }
    let msg = match kind {
        RaidKind::Boss => format!("your dam is finished... and it woke something. <b>{name}</b> incoming!"),
        RaidKind::Quest => format!("<b>{name}</b> incoming!"),
        RaidKind::Mini => format!("the {} glows... <b>{}{}</b> incoming!", l.ritual, name, if group.len() > 1 { "s" } else { "" }),
    };
    toast(&msg, true, 3500);
}

/// somewhere on high ground well away from the dam, on one side of it
fn spawn_base(side: f32) -> Vec3 {
    for _ in 0..40 { let (x, z) = (rand(-40.0, 40.0), side * rand(42.0, 62.0)); if terrain_h(x, z) > 0.8 { return Vec3::new(x, 0.0, z); } }
    Vec3::new(35.0, 0.0, side * 50.0)
}

/// waves: the taller the dam gets, the more (and the tougher) things come for it; a finished dam calls the boss
#[allow(clippy::too_many_arguments)]
fn waves(time: Res<Time>, geo: Res<Geo>, dam: Res<Dam>, prog: Res<Prog>, mut ws: ResMut<WaveSt>, mut raid: ResMut<RaidSt>, mut spn: Spawner, foes: Query<&Enemy, With<WaveFoe>>) {
    let dt = time.delta_secs();
    let p = dam.progress();
    // the boss: a finished dam calls it (after a short warning)
    if !prog.cleared && raid.run.is_none() && dam.finished() {
        if ws.boss_in < 0.0 { ws.boss_in = 5.0; toast("the dam is finished. the ground starts to shake...", true, 4000); bba_juice::shake(0.04); }
        ws.boss_in -= dt;
        if ws.boss_in <= 0.0 { ws.boss_in = -1.0; start_raid(&mut raid, &mut spn, &geo, RaidKind::Boss); }
        return;
    } else if ws.boss_in >= 0.0 && !dam.finished() { ws.boss_in = -1.0; }
    if raid.run.is_some() || prog.cleared { return; }
    let alive = foes.iter().filter(|e| !e.dead).count();
    // milestones (a quarter, half, three quarters of the way) send a wave right away
    let mark = (p * 4.0).floor().min(3.0) as u8;
    if mark > ws.marks { ws.marks = mark; ws.t = ws.t.min(3.0); toast(&format!("your dam is {}% done. <b>it's drawing attention...</b>", mark as u32 * 25), false, 3500); }
    if p < 0.08 { return; }
    ws.t -= dt;
    if ws.t > 0.0 || alive >= 14 { return; }
    ws.n += 1;
    ws.t = lerp(120.0, 45.0, p);
    let l = lv();
    let n = (1 + (p * 6.0) as usize + ws.n as usize / 3).min(10);
    let hp = 0.5 + p * 0.9 + ws.n as f32 * 0.04;
    let mut rng = Rng((rnd() * 4e9) as u32);
    let base = spawn_base(if rnd() < 0.5 { -1.0 } else { 1.0 });
    let mut names: Vec<&str> = vec![];
    for _ in 0..n {
        let k = rng.wpick(l.waves);
        let e = spawn_enemy_m(&mut spn, &geo, k, base + Vec3::new(rand(-6.0, 6.0), 0.0, rand(-6.0, 6.0)), hp);
        spn.cmd.entity(e).insert(WaveFoe);
        names.push(etype(k).name);
    }
    names.sort(); names.dedup();
    sfx("horn", 0.0);
    toast(&format!("<b>wave {}</b>: {} × {} coming for your dam!", ws.n, n, names.join(" / ")), true, 3000);
}

#[allow(clippy::too_many_arguments)]
fn ritual_check(geo: Res<Geo>, mut raid: ResMut<RaidSt>, mut spn: Spawner, mut things: Query<(Entity, &Thing, &Transform, &mut Velocity)>, mut bq: Query<&mut Beaver>,
    mut cool: Local<Vec<(Entity, f32)>>) {
    let now = geo.time;
    let rp = at(SPOTS.ritual);
    cool.retain(|c| now - c.1 < 1.0);
    for (e, t, tf, mut v) in &mut things {
        if t.held_by.is_some() || !matches!(t.d.k, Kind::Lure | Kind::Ritual) { continue; }
        let p = tf.translation;
        if (p.x - rp.x).hypot(p.z - rp.z) >= 1.6 || p.y > rp.y + 3.0 || cool.iter().any(|c| c.0 == e) { continue; }
        let l = lv();
        let nope = if raid.run.is_some() { Some("something is already coming. deal with that first.") }
            else if t.d.k == Kind::Ritual { Some("the boss doesn't care about trinkets anymore. <b>finish your dam</b> and it will come.") }
            else if t.key != l.mini.lure { Some("nothing around here cares about that.") } else { None };
        if let Some(msg) = nope { toast(msg, false, 2000); v.linear = Vec3::new(0.0, 5.0, 3.0); cool.push((e, now)); continue; }
        bba_juice::burst(p, 0xffd25a, 20, 4.0, 0.15);
        remove_thing(&mut spn.cmd, e, t, &mut bq);
        start_raid(&mut raid, &mut spn, &geo, RaidKind::Mini);
    }
    let req: Vec<RaidKind> = RAID_REQ.with(|q| q.borrow_mut().drain(..).collect());
    if let Some(k) = req.first() && raid.run.is_none() { start_raid(&mut raid, &mut spn, &geo, *k); }
}

// ---------------------------------------------------------------- the raft downriver
fn raft(prog: Res<Prog>, geo: Res<Geo>, mut spn: Spawner, mut q: Query<&mut Transform, With<RaftC>>, mut load: MessageReader<LoadLevel>, mut wait: Local<u8>) {
    if load.read().count() > 0 { *wait = 2; return; }
    if *wait > 0 { *wait -= 1; return; }
    for mut tf in &mut q { tf.translation.y = geo.water_up - 0.05 + geo.wave(tf.translation.x, tf.translation.z) * 2.0; tf.rotation = Quat::from_rotation_z((geo.time * 1.3).sin() * 0.03); }
    if !prog.cleared || !q.is_empty() || loc_idx() + 1 >= LOCS.len() { return; }
    let next = LOCS[loc_idx() + 1].name;
    let p = Vec3::new(SPOTS.raft.x, geo.water_up, SPOTS.raft.z);
    let e = spn.cmd.spawn((Transform::from_translation(p), Visibility::default(), LevelEnt, RaftC,
        Interact { kind: IKind::Raft, pos: p + Vec3::Y * 0.6, max_d: 4.5, extra: 1.5, prompt: format!("<kbd>@grab</kbd>Take the raft to {next}<small>your cheek pouches and what you hold come along</small>") })).id();
    spawn_model(&mut spn.cmd, &mut spn.kit, &mut spn.meshes, &mut spn.mats, e, &raft_model(), false);
    add_label(900, &format!("Raft to {next} · <kbd>@grab</kbd>"), p + Vec3::Y * 2.6, "q", 60.0);
}
fn raft_model() -> Model { crate::models::raft() }

#[allow(clippy::too_many_arguments)]
fn travel(time: Res<Time>, geo: Res<Geo>, mut ts: ResMut<TravelSt>, mut uses: MessageReader<Use>, rafts: Query<(), With<RaftC>>, mut bq: Query<(Entity, &mut Beaver)>,
    things: Query<&Thing>, mut prog: ResMut<Prog>, mut load: MessageWriter<LoadLevel>, mut spn: Spawner) {
    for u in uses.read() {
        if !rafts.contains(u.target) || ts.busy || loc_idx() + 1 >= LOCS.len() { continue; }
        ts.busy = true; ts.t = 0.7; event_all("fade", "1");
    }
    if ts.busy && ts.t > 0.0 {
        ts.t -= time.delta_secs();
        if ts.t <= 0.0 {
            ts.carry.clear();
            for (be, mut b) in &mut bq {
                if let Some(h) = b.held.take() { if let Ok(t) = things.get(h) && !t.alive { ts.carry.push((be, Stash::of(t))); } spn.cmd.entity(h).despawn(); }
                b.charging = false; b.eating = false;
            }
            set_loc(loc_idx() + 1);
            prog.quest = Quest::default(); prog.cleared = false;
            load.write(LoadLevel);
            ts.restore_in = 4;
        }
    }
    if ts.restore_in > 0 {
        ts.restore_in -= 1;
        if ts.restore_in == 0 {
            let carry: Vec<(Entity, Stash)> = ts.carry.drain(..).collect();
            for (be, st) in carry {
                if let Ok((_, mut b)) = bq.get_mut(be) { let e = spn.thing(geo.time, st.key, b.eye() + b.look_dir() * 0.9, st.opts(Some(be))); b.held = Some(e); }
            }
            ts.busy = false; event_all("fade", "0");
            toast(lv().name, true, 3500);
            toast(&format!("meet <b>{}</b> on the west bank. the otter has new stock.", lv().npc.name), false, 5000);
            bba_web::persist::request();
        }
    }
}

// ---------------------------------------------------------------- enemy animation
fn anim_enemies(time: Res<Time>, geo: Res<Geo>, mut q: Query<&mut Enemy>, mut tfs: Query<&mut Transform, Without<Enemy>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let dt = time.delta_secs().min(0.05); let now = geo.time;
    for mut e in &mut q {
        if e.dead { continue; }
        let e = &mut *e;
        // immune bosses blink white
        let on = e.immortal > 0.0 && ((now * 10.0) as i32) % 2 == 1;
        if on != e.fl_on {
            e.fl_on = on;
            if e.e0.is_empty() { e.e0 = e.rig.mats.iter().map(|m| mats.get(m).map(|x| x.emissive).unwrap_or(LinearRgba::BLACK)).collect(); }
            for (i, m) in e.rig.mats.iter().enumerate() { if let Some(mut mm) = mats.get_mut(m) { mm.emissive = if on { LinearRgba::WHITE * 2.0 } else { e.e0[i] }; } }
        }
        // squash when hit, lean into attacks and charges, bob while walking
        let k = (e.flash.max(0.0) / 0.12) * 0.18;
        e.sw = lerp(e.sw, if e.moving { 0.55 } else { 0.0 }, (dt * 8.0).min(1.0));
        e.step += dt * e.spd * 2.2 / e.s0.max(0.5);
        if let Ok(mut tf) = tfs.get_mut(e.vis) {
            tf.scale = Vec3::new(e.s0 * (1.0 + k * 0.5), e.s0 * (1.0 - k), e.s0 * (1.0 + k * 0.5));
            let lean = if e.atk > 0.0 { 0.25 * e.atk / 0.3 } else { 0.0 } + if e.charging > 0.0 { 0.2 } else { 0.0 };
            tf.translation.y = if e.c.fly == 0.0 { (e.step * 2.0).sin().abs() * 0.06 * e.sw / 0.55 } else { 0.0 };
            tf.rotation = Quat::from_rotation_x(lean);
        }
        let legs = e.rig.all("leg");
        let n = legs.len();
        for (i, l) in legs.into_iter().enumerate() {
            let ph = if n == 4 { [0.0, PI, PI, 0.0][i] } else { i as f32 * PI };
            if let Ok(mut tf) = tfs.get_mut(l) { tf.rotation = Quat::from_rotation_x((e.step + ph).sin() * e.sw); }
        }
        if let EBody::Human(o) = e.c.body && !o.gun {
            for (i, a) in e.rig.all("arm").into_iter().enumerate() {
                let x = if i == 1 && e.atk > 0.0 { -2.4 * clamp(e.atk / 0.3, 0.0, 1.0) } else { (e.step + i as f32 * PI + PI).sin() * e.sw * 0.9 };
                if let Ok(mut tf) = tfs.get_mut(a) { tf.rotation = Quat::from_rotation_x(x); }
            }
        }
        if let Some(h) = e.rig.get("head") && let Ok(mut tf) = tfs.get_mut(h) { tf.rotation = Quat::from_rotation_x(if e.atk > 0.0 { 0.5 } else { 0.0 } + (now * 2.0 + e.seed).sin() * 0.06); }
        if let Some(t) = e.rig.get("tail") && let Ok(mut tf) = tfs.get_mut(t) { tf.rotation = Quat::from_euler(EulerRot::XYZ, 0.5, (now * 6.0 + e.seed).sin() * 0.5, 0.0); }
        if let Some(s) = e.rig.get("spin") && let Ok(mut tf) = tfs.get_mut(s) { tf.rotate_y(dt * 2.5); }
    }
}

// ---------------------------------------------------------------- test hooks
#[allow(clippy::too_many_arguments)]
fn debug3(mut ev: MessageReader<UiCmd>, geo: Res<Geo>, mut raid: ResMut<RaidSt>, mut spn: Spawner, mut prog: ResMut<Prog>, mut enemies: Query<(Entity, &mut Enemy)>,
    projs: Query<&Proj>, mut load: MessageWriter<LoadLevel>, mut ws: ResMut<WaveSt>) {
    let f = |a: &[&str], i: usize| -> f32 { a.get(i).and_then(|s| s.parse().ok()).unwrap_or(0.0) };
    for c in ev.read() {
        let a: Vec<&str> = c.arg.split_whitespace().collect();
        match c.cmd.as_str() {
            // raid mini|boss: start a raid as if the lure/item was dropped on the rock
            "raid" => if raid.run.is_none() { let k = match a.first() { Some(&"boss") => RaidKind::Boss, Some(&"quest") => RaidKind::Quest, _ => RaidKind::Mini }; start_raid(&mut raid, &mut spn, &geo, k); },
            // enemy key x z
            "enemy" => if let Some(k) = a.first() && ETYPES.iter().any(|e| e.key == *k) { spawn_enemy(&mut spn, &geo, k, Vec3::new(f(&a, 1), 0.0, f(&a, 2))); },
            // hurt all enemies by n
            "hurtall" => for (ee, en) in &enemies { if !en.dead { hit_enemy(Hit { e: ee, dmg: f(&a, 0), how: "melee", by: None, dist: 0.0, knock: Vec3::ZERO }); } },
            // raidtime s: set the raid timer
            "raidtime" => if let Some(r) = raid.run.as_mut() { r.time = f(&a, 0); },
            "freeze" => for (_, mut en) in &mut enemies { en.immortal = f(&a, 0); },
            "loc" => { set_loc(f(&a, 0) as usize); prog.quest = Quest::default(); prog.cleared = a.get(1) == Some(&"cleared"); load.write(LoadLevel); }
            "cleared" => { prog.cleared = true; }
            // wave: send the next wave now
            "wave" => ws.t = 0.0,
            "boom" => boom(Vec3::new(f(&a, 0), f(&a, 1), f(&a, 2)), f(&a, 3).max(1.0), f(&a, 4), a.get(5) != Some(&"e"), None),
            "state3" => {
                let s = json!({
                    "enemies": enemies.iter().map(|(_, e)| json!({ "key": e.c.key, "p": [e.pos.x, e.pos.y, e.pos.z], "hp": e.hp, "max": e.max_hp, "phase": e.phase, "dead": e.dead, "imm": e.immortal })).collect::<Vec<_>>(),
                    "raid": raid.run.as_ref().map(|r| json!({ "boss": r.boss, "kind": format!("{:?}", r.kind), "time": r.time, "lost": r.lost, "n": r.list.len(), "name": r.name })),
                    "projs": projs.iter().count(), "wave": ws.n, "bossIn": ws.boss_in, "kills": prog.kills, "bosses": prog.bosses, "cleared": prog.cleared, "victory": prog.victory, "loc": loc_idx(),
                });
                event("state3", &s.to_string());
            }
            _ => {}
        }
    }
}
