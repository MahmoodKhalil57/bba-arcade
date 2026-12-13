//! Things: every loose physical object (logs, fish, critters, loot). Rapier bodies with buoyancy, river current,
//! held-item steering, impact sounds/damage, and wedging into the dam.
use bba_web::*;
use crate::dam::{Dam, RIVER_Q};
use crate::data::*;
use bba_juice::Squash;
use crate::models::*;
use crate::player::Beaver;
use bba_core::*;
use crate::world::*;
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;
use std::f32::consts::PI;

/// fixed bodies that count as "the ground" for slams
#[derive(Component)]
pub struct Ground;

#[derive(Component)]
pub struct Thing {
    pub nid: u32, pub key: &'static str, pub d: &'static Sp, pub size: f32, pub alive: bool, pub hp: f32, pub r: f32, pub buoy: f32, pub mass: f32, pub len: f32,
    pub golden: bool, pub cook: f32, pub mult: f32, pub drip: bool,
    pub held_by: Option<Entity>, pub grab_t: f32, pub thrown_t: f32, pub thrown_by: Option<Entity>, pub thrown_from: Vec3, pub released_t: f32, pub no_self: Option<Entity>,
    pub in_water: Option<bool>, pub on_ground: bool, pub flash: f32, pub ai_t: f32, pub wrig: f32, pub landed: bool, pub prev_vel: Vec3, pub snd_t: f32,
    pub vis: Entity, pub rig: Rig, pub born: f32, pub pond: bool, pub hit_t: f32,
    /// phase 2: a pouch's coin value, bottle note read, colours before cooking, critter AI timers, crate smashed
    pub worth: f32, pub noted: bool, pub orig: Vec<Color>, pub escape_t: f32, pub bite_t: f32, pub lunge: f32, pub broke: bool, pub last_holder: Option<Entity>,
    /// phase 3: trophies carry their own name / rating / colour
    pub name_o: Option<String>, pub rating_o: f32, pub color_o: u32,
    /// a mud clump's time sitting in open water (it washes away)
    pub soak: f32,
}

#[derive(Default, Clone)]
pub struct SpawnOpts { pub size: Option<f32>, pub alive: Option<bool>, pub golden: bool, pub len_mul: f32, pub yaw: Option<f32>, pub vel: Vec3, pub drip: bool,
    pub cook: f32, pub mult: f32, pub worth: f32, pub held_by: Option<Entity>,
    pub name: Option<String>, pub rating: f32, pub color: u32 }

/// everything needed to spawn things, as one system parameter
#[derive(bevy::ecs::system::SystemParam)]
pub struct Spawner<'w, 's> {
    pub cmd: Commands<'w, 's>, pub kit: ResMut<'w, Kit>, pub meshes: ResMut<'w, Assets<Mesh>>, pub mats: ResMut<'w, Assets<StandardMaterial>>, pub seq: ResMut<'w, ThingSeq>,
}
impl Spawner<'_, '_> {
    pub fn thing(&mut self, now: f32, key: &'static str, pos: Vec3, o: SpawnOpts) -> Entity {
        spawn_thing(&mut self.cmd, &mut self.kit, &mut self.meshes, &mut self.mats, &mut self.seq, now, key, pos, o)
    }
}

/// let go of a held thing (drop or throw)
pub fn let_go(t: &mut Thing, cg: &mut CollisionGroups, v: &mut Velocity, holder: Entity, now: f32, vel: Option<Vec3>) {
    t.held_by = None; t.no_self = Some(holder); t.released_t = now; t.last_holder = Some(holder);
    cg.memberships = G_THING; cg.filters = G_GROUND | G_THING | G_ENEMY;
    if let Some(vv) = vel { v.linear = vv; }
}

#[derive(Resource, Default)]
pub struct ThingSeq(pub u32);

thread_local! { static SPAWNQ: std::cell::RefCell<Vec<(&'static str, Vec3, SpawnOpts)>> = const { std::cell::RefCell::new(Vec::new()) }; }
/// spawn a thing next frame (for systems that can't take a Spawner)
pub fn queue_spawn(key: &'static str, pos: Vec3, o: SpawnOpts) { SPAWNQ.with(|q| q.borrow_mut().push((key, pos, o))); }
fn drain_spawns(geo: Res<Geo>, mut sp: Spawner) {
    let v = SPAWNQ.with(|q| std::mem::take(&mut *q.borrow_mut()));
    for (k, p, o) in v { sp.thing(geo.time, k, p, o); }
}

pub struct ThingsPlugin;
impl Plugin for ThingsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ThingSeq>()
            .init_resource::<RiverT>()
            .add_systems(Update, (drain_spawns, on_tree_fell, river_spawns).chain().after(LevelSet).after(crate::player::PlayerSet).run_if(crate::net::authority))
            // forces and per-step bookkeeping run with the physics, at a fixed 60 Hz (stable at any frame rate)
            .add_systems(FixedUpdate, (thing_forces.before(PhysicsSet::SyncBackend), thing_update.after(PhysicsSet::Writeback)).run_if(crate::net::authority));
    }
}

pub fn thing_name(t: &Thing) -> String {
    if t.key == "rock" { return format!("Rocks ×{}", t.worth.max(1.0) as u32); }
    if let Some(n) = &t.name_o { return n.clone(); }
    let cook = if t.cook > 1.5 { "Burnt " } else if t.cook > 0.7 { "Cooked " } else { "" };
    format!("{}{}{}{}", if t.drip { "Drip " } else { "" }, if t.golden { "Golden " } else { "" }, cook, t.d.n)
}
pub fn thing_worth(t: &Thing) -> f32 {
    if t.key == "rock" { return t.worth.max(1.0) * t.d.w; }
    if t.key == "pouch" || (t.d.k == Kind::Trophy && t.worth > 0.0) { return (if t.worth > 0.0 { t.worth } else { 30.0 } * t.mult).round(); }
    let cm = if t.cook > 1.5 { 0.5 } else if t.cook > 0.7 { 1.6 } else { 1.0 };
    (t.d.w * t.size * if t.golden { 3.0 } else { 1.0 } * cm * t.mult).round()
}
pub fn thing_rating(t: &Thing) -> f32 { if t.rating_o > 0.0 { return t.rating_o; } (t.d.rating * if t.golden { 3.0 } else { 1.0 } * if t.len > 0.0 { t.len / 2.4 } else { 1.0 }).round() }
/// what chewing a log gives: (bundles, twig quality)
pub fn chew_yield(t: &Thing) -> (usize, f32) {
    let lm = if t.len > 0.0 { t.len / 2.4 } else { 1.0 };
    let n = (clamp(3.0 + t.d.rating / 25.0, 3.0, 9.0) * lm).round() as usize + if t.golden { 2 } else { 0 };
    let q = clamp(0.9 + t.d.rating / 60.0, 1.0, 3.0) * if t.golden { 1.5 } else { 1.0 };
    (n, q)
}
pub fn twig_word(q: f32) -> &'static str { if q >= 2.5 { "iron-hard" } else if q >= 1.7 { "strong" } else if q >= 1.0 { "sturdy" } else { "flimsy" } }
pub fn edible(t: &Thing) -> bool { !t.alive && (t.d.food > 0.0 || t.d.k == Kind::Wood) }

#[allow(clippy::too_many_arguments)]
pub fn spawn_thing(cmd: &mut Commands, kit: &mut Kit, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>, seq: &mut ThingSeq, now: f32, key: &'static str, pos: Vec3, o: SpawnOpts) -> Entity {
    let d = sp(key);
    let creature = matches!(d.k, Kind::Fish | Kind::Critter);
    let size = o.size.unwrap_or(if creature { clamp(1.0 + Rng((rnd() * 4e9) as u32).gauss() * 0.18, 0.7, 1.5) } else { 1.0 });
    let alive = o.alive.unwrap_or(creature);
    let mut len = 0.0;
    let model = match d.k {
        Kind::Wood => { len = 2.4 * if o.len_mul > 0.0 { o.len_mul } else { 1.0 }; log(d, len, 0.3, o.golden) }
        Kind::Fish => fish(d),
        Kind::Critter => critter(key, d),
        Kind::Trophy => trophy(if o.color != 0 { o.color } else { 0xffd25a }),
        Kind::Corpse => beaver(0x8b5a2b, 0xd9b38c, 0x3d2a1e),
        Kind::Build if key == "twigs" => twigs(if o.color != 0 { o.color } else { d.c }, o.golden),
        _ => loot(key, d),
    };
    // physics shape
    let (collider, r) = match d.k {
        Kind::Wood => {
            let r = 0.3; let n = ((len / 0.7).round() as usize).max(2);
            (Collider::compound((0..n).map(|i| (Vec3::new(-len / 2.0 + r + i as f32 * (len - 2.0 * r) / (n - 1) as f32, 0.0, 0.0), Quat::IDENTITY, Collider::ball(r))).collect()), r)
        }
        Kind::Fish => { let r = (d.len * size * 0.2).max(0.2); (Collider::compound(vec![(Vec3::Z * d.len * size * 0.22, Quat::IDENTITY, Collider::ball(r)), (Vec3::Z * -d.len * size * 0.22, Quat::IDENTITY, Collider::ball(r))]), r) }
        Kind::Corpse => (Collider::compound([-0.4f32, 0.2, 0.6].iter().map(|z| (Vec3::new(0.0, 0.0, *z), Quat::IDENTITY, Collider::ball(0.42))).collect()), 0.42),
        _ if key == "croc" => { let r = 0.45 * size; (Collider::compound([-1.1f32, 0.0, 1.1].iter().map(|z| (Vec3::new(0.0, 0.0, z * size), Quat::IDENTITY, Collider::ball(r))).collect()), r) }
        _ if d.bx[0] > 0.0 => (Collider::cuboid(d.bx[0] * size, d.bx[1] * size, d.bx[2] * size), d.bx[0].min(d.bx[1]).min(d.bx[2]) * size + 0.05),
        _ => { let r = (if d.r > 0.0 { d.r } else { 0.3 }) * size; (Collider::ball(r), r) }
    };
    let kg = match d.k { Kind::Wood => 8.0 * len / 2.4, Kind::Fish => 2.0 * size.powi(3), Kind::Critter => (if d.big { 30.0 } else { 4.0 }) * size.powi(3), Kind::Corpse => 6.0, _ if key == "rock" => 0.6, Kind::Build => if key == "twigs" { 1.5 } else { 2.5 }, _ if d.bx[0] > 0.0 => 3.0, _ => 1.5 };
    let buoy = match d.k { Kind::Fish => 1.0, Kind::Wood => 1.8, Kind::Corpse => 1.4, Kind::Build => if key == "twigs" { 1.8 } else { 0.6 }, _ if key == "mud" || key == "tinfoil" => 0.9, _ => 1.5 };
    seq.0 += 1;
    let rot = Quat::from_rotation_y(o.yaw.unwrap_or(0.0));
    let e = cmd.spawn((
        Transform::from_translation(pos).with_rotation(rot), Visibility::default(),
        RigidBody::Dynamic, collider, ColliderMassProperties::Mass(kg), Velocity { linear: o.vel, angular: Vec3::ZERO },
        Damping { linear_damping: 0.05, angular_damping: 0.3 }, ExternalForce::default(), ExternalImpulse::default(),
        if o.held_by.is_some() { CollisionGroups::new(G_HELD, G_GROUND | G_THING | G_ENEMY) } else { CollisionGroups::new(G_THING, G_GROUND | G_THING | G_PLAYER | G_ENEMY) }, Friction::coefficient(0.45), Restitution::coefficient(0.12),
        Ccd::enabled(), Sleeping::default(), LevelEnt,
    )).id();
    let vis = cmd.spawn((Transform::from_scale(Vec3::splat(size)), Visibility::default(), ChildOf(e), Squash { base: size, ..default() })).id();
    let rig = spawn_model(cmd, kit, meshes, mats, vis, &model, true);
    let hp = (if d.hp > 0.0 { d.hp } else { 1.0 }) * size;
    cmd.entity(e).insert(Thing {
        nid: seq.0, key, d, size, alive, hp, r, buoy, mass: kg, len, golden: o.golden, cook: o.cook, mult: if o.mult > 0.0 { o.mult } else { 1.0 }, drip: o.drip,
        held_by: o.held_by, grab_t: if o.held_by.is_some() { now } else { -9.0 }, thrown_t: -99.0, thrown_by: None, thrown_from: pos, released_t: -99.0, no_self: None,
        in_water: None, on_ground: false, flash: 0.0, ai_t: rand(0.2, 1.0), wrig: 0.0, landed: false, prev_vel: o.vel, snd_t: -9.0,
        vis, rig: rig.clone(), born: now, pond: false, hit_t: -9.0,
        worth: o.worth, noted: false, orig: vec![], escape_t: 0.0, bite_t: 0.0, lunge: 0.0, broke: false, last_holder: o.held_by,
        name_o: o.name.clone(), rating_o: o.rating, color_o: o.color, soak: 0.0,
    });
    if !alive && creature { for m in &rig.mats { if let Some(mut mm) = mats.get_mut(m) { let c = mm.base_color.to_srgba(); mm.base_color = Color::srgb(c.red * 0.7, c.green * 0.7, c.blue * 0.7); } } }
    e
}

/// where a holder wants its held thing, and how it should be turned
pub fn view_quat(yaw: f32, pitch: f32) -> Quat { Quat::from_rotation_y(yaw + PI) * Quat::from_rotation_x(-pitch) }
pub fn hold_point(b: &Beaver, t: &Thing, geo: &Geo) -> Vec3 {
    let q = view_quat(b.yaw, b.pitch);
    let ce = 1.0 - (1.0 - b.charge_k()).powi(2);
    let (mut f, mut u, mut s) = if weap(t.key).is_some() { (match t.key { "spear" => 1.05, "stick" => 0.95, "bazooka" => 0.6, _ => 0.75 }, -0.3, 0.2) }
        else if t.d.k == Kind::Wood { (1.15, -0.55, 0.0) } else { (0.7 + t.r.min(1.0) * 1.1, -0.3, 0.0) };
    f -= 0.4 * ce; u += 0.07 * ce; s += 0.12 * ce;
    if b.eating && edible(t) { f = 0.45 + t.r * 0.6; u = -0.24; s = 0.0; }
    let mut out = b.pos + Vec3::Y * crate::player::EYE + q * Vec3::new(s, u, -f);
    let gy = geo.surface_at(out.x, out.z) + t.r.max(0.25);
    if out.y < gy { out.y = gy; }
    out
}
pub fn hold_quat(b: &Beaver, t: &Thing) -> Quat {
    let rel = match t.d.k {
        Kind::Wood => Quat::from_euler(EulerRot::XYZ, 0.1, 0.0, 0.05),
        Kind::Fish | Kind::Critter | Kind::Corpse => Quat::from_euler(EulerRot::XYZ, 0.15, PI / 2.0, 0.0),
        _ => Quat::from_euler(EulerRot::XYZ, 0.15, PI, 0.0),
    };
    view_quat(b.yaw, b.pitch) * rel
}

#[allow(clippy::type_complexity)]
fn thing_forces(time: Res<Time>, geo: Res<Geo>, mut q: Query<(&mut Thing, &Transform, &mut Velocity, &mut ExternalForce, &mut Sleeping, &mut CollisionGroups)>, beavers: Query<&Beaver>) {
    let h = time.delta_secs().min(0.25);
    if h <= 0.0 { return; }
    for (mut t, tf, mut v, mut f, mut sl, mut cg) in &mut q {
        let p = tf.translation;
        f.force = Vec3::ZERO; f.torque = Vec3::ZERO;
        if let Some(be) = t.held_by.and_then(|e| beavers.get(e).ok()) {
            // grabbed things swoop in (the gain ramps up over .3s), ride along with your smoothed velocity
            let target = hold_point(be, &t, &geo);
            let hp = clamp((geo.time - t.grab_t) / 0.3, 0.0, 1.0); let hk = hp * hp * (3.0 - 2.0 * hp);
            let gain = 5.0 + 11.0 * hk;
            let mut nv = (target - p) * gain + be.vel_s * hk;
            let cap = 25.0; let spd = nv.length(); if spd > cap { nv *= cap / spd; }
            v.linear = nv;
            let mut dq = hold_quat(be, &t) * tf.rotation.inverse();
            if dq.w < 0.0 { dq = -dq; }
            let ang = 2.0 * clamp(dq.w, -1.0, 1.0).acos(); let sn = (1.0 - dq.w * dq.w).max(1e-9).sqrt();
            let wk = (ang * 14.0 * hk).min(18.0) / sn;
            v.angular = Vec3::new(dq.x, dq.y, dq.z) * wk;
            if t.alive { v.angular += Vec3::new(rand(-7.0, 7.0), rand(-7.0, 7.0), rand(-7.0, 7.0)); }
            sl.sleeping = false;
            continue;
        }
        if t.held_by.is_some() { t.held_by = None; }
        // just thrown: ignore the beavers until it's clear of the thrower
        if let Some(ns) = t.no_self {
            let clear = match beavers.get(ns) { Ok(b) => (p - b.pos).xz().length() > 0.75 + t.r || (p.y - b.pos.y - 0.55).abs() > 1.25, Err(_) => true };
            if clear || geo.time - t.released_t > 1.5 { cg.filters |= G_PLAYER; t.no_self = None; }
        }
        let wl = geo.water_at(p.x, p.z) + geo.wave(p.x, p.z);
        let sub = clamp((wl - (p.y - t.r)) / (2.0 * t.r), 0.0, 1.0);
        if sub > 0.0 {
            sl.sleeping = false;
            f.force = Vec3::Y * t.mass * 20.0 * t.buoy * sub;
            let k = 1.0 - (1.6 * sub * h).min(1.0);
            v.linear.x *= k; v.linear.z *= k; v.linear.y *= 1.0 - (2.5 * sub * h).min(1.0);
            v.angular *= 1.0 - (2.0 * sub * h).min(1.0);
            if in_river(p.x, p.z) && !(t.alive && t.d.k == Kind::Fish && !t.landed) {
                let cur = if p.z < 0.0 { 3.2 } else { 4.0 };
                v.linear.z += (cur - v.linear.z) * sub * h * 1.2;
                v.linear.x += (river_x(p.z) - p.x) * 0.25 * sub * h;
            }
        }
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn thing_update(
    time: Res<Time>, geo: Res<Geo>, mut cmd: Commands, mut q: Query<(Entity, &mut Thing, &mut Transform, &mut Velocity, &mut Sleeping)>,
    mut sq: Query<&mut Squash>, mut dam: ResMut<Dam>, mut beavers: Query<&mut Beaver>, pond: Query<(), With<PondFish>>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 { return; }
    let now = geo.time;
    for (e, mut t, mut tf, mut v, _sl) in &mut q {
        if pond.contains(e) { t.pond = true; cmd.entity(e).remove::<PondFish>(); }
        let p = tf.translation;
        let wl = geo.water_at(p.x, p.z);
        let gy = geo.ground_at(p.x, p.z);
        // impacts: a sudden change of velocity means it hit something
        let dv = (v.linear - t.prev_vel).length();
        let held = t.held_by.is_some();
        if !held && dv > 3.0 && now - t.snd_t > 0.15 && now - t.born > 0.3 && now - t.released_t > 0.15 && now - t.grab_t > 0.15 {
            t.snd_t = now;
            let kind = match t.d.k { Kind::Wood => "wood", Kind::Fish | Kind::Critter => "fish", Kind::Corpse => "body", _ => "loot" };
            sfx_at("impact", p, clamp((dv - 1.2) / 10.8, 0.0, 1.0), kind);
            if let Ok(mut s) = sq.get_mut(t.vis) { s.kick(clamp(dv / 12.0, 0.1, 0.6)); }
            // alive things slammed hard enough get hurt
            if t.alive && dv > 5.5 { let dmg = (dv - 5.0) * 4.0; hurt_thing(&mut t, dmg, p, "slam"); }
            if t.d.crate_ && dv > 8.0 { t.broke = true; }
        }
        // a thrown mud bomb goes off when it lands
        if t.key == "mud" && !held && now - t.thrown_t < 3.0 && now - t.released_t > 0.05 && dv > 5.5 {
            crate::combat::boom(p, 3.6, 100.0, true, t.thrown_by);
            remove_thing(&mut cmd, e, &t, &mut beavers);
            continue;
        }
        t.prev_vel = v.linear;
        let was = t.in_water;
        let in_w = p.y < wl + geo.wave(p.x, p.z) + 0.05;
        t.in_water = Some(in_w);
        if in_w && was == Some(false) && v.linear.y < -2.5 && !held {
            sfx_at("splash", p, clamp(-v.linear.y / 8.0, 0.3, 1.6), "");
            if let Ok(mut s) = sq.get_mut(t.vis) { s.kick(0.4); }
        }
        t.on_ground = !in_w && p.y - t.r < gy + 0.25;
        let th = terrain_h(p.x, p.z);
        if p.y < th - 0.15 && !held { tf.translation.y = th + t.r + 0.05; if v.linear.y < 0.0 { v.linear.y *= -0.3; } }
        if p.z > 96.0 || p.y < -20.0 || p.x.abs() > 102.0 || p.z < -102.0 {
            if t.alive && t.landed { toast(&format!("the {} got away", thing_name(&t)), false, 2000); }
            remove_thing(&mut cmd, e, &t, &mut beavers);
            continue;
        }
        t.flash -= dt;
        // a mud clump left in open water washes away
        if t.key == "clump" && !held {
            if in_w && !geo.in_dam_zone(p) { t.soak += dt; } else { t.soak = (t.soak - dt).max(0.0); }
            if t.soak > 7.0 {
                bba_juice::puff(p, 0x5a4030, 6, 1.2, 0.25);
                remove_thing(&mut cmd, e, &t, &mut beavers);
                continue;
            }
        }
        if !held && geo.in_dam_zone(p) {
            match t.d.k {
                // trophies sit on top of the dam
                Kind::Trophy => {
                    let r = thing_rating(&t);
                    dam.add_decor(thing_name(&t), r, if t.color_o != 0 { t.color_o } else { 0xffd25a });
                    float_text(p + Vec3::Y, &format!("+{} rating", r as i64), "#ffd25a", 22.0);
                    sfx("build", 0.0);
                    remove_thing(&mut cmd, e, &t, &mut beavers);
                    continue;
                }
                // twigs and mud go into the column they land on
                Kind::Build if p.x.abs() < DAM_HALF => {
                    let river = t.last_holder.is_none();
                    if river && dam.snag < 1.0 { /* the current holds it against the dam until there's room to snag */ }
                    else {
                        let i = Dam::col_at(p.x);
                        let twig = t.key == "twigs";
                        let q = if t.rating_o > 0.0 { t.rating_o } else { RIVER_Q };
                        let before = dam.cols[i].hold();
                        if dam.add(i, if twig { 1.0 } else { 0.0 }, if twig { 0.0 } else { 1.0 }, q) {
                            if river { dam.snag -= 1.0; }
                            if twig { dam.wedged += 1; }
                            let after = dam.cols[i].hold();
                            let (txt, col) = if river { ("the river snagged twigs", "#cfe8ff") } else if twig { ("+twigs", "#e8c890") } else { ("+mud", "#c8a070") };
                            float_text(p + Vec3::Y, &format!("{txt}{}", if after > before + 0.01 { " ↑" } else { "" }), col, if river { 18.0 } else { 22.0 });
                            sfx("build", 0.0);
                            remove_thing(&mut cmd, e, &t, &mut beavers);
                            continue;
                        } else if !t.noted { t.noted = true; toast("that part of the dam is as tall as it can go.", false, 2000); }
                    }
                }
                Kind::Wood if !t.noted && t.last_holder.is_some() => {
                    t.noted = true;
                    toast("a whole log won't plug the dam. <b>hold click to chew it</b> into twig bundles first.", false, 3500);
                }
                _ => {}
            }
        }
    }
}

pub fn hurt_thing(t: &mut Thing, dmg: f32, p: Vec3, how: &str) -> bool {
    if !t.alive || dmg <= 0.0 { return false; }
    t.hp -= dmg; t.flash = 0.12;
    let kill = t.hp <= 0.0;
    float_text(p + Vec3::Y * 0.6, &format!("{}", dmg.round() as i64), if kill { "#ff4a3a" } else if how == "timber" { "#ffd25a" } else { "#fff" }, if kill { 24.0 } else { 18.0 });
    sfx_at("hit", p, 0.0, "");
    if kill { t.alive = false; t.wrig = 0.0; }
    kill
}

pub fn remove_thing(cmd: &mut Commands, e: Entity, t: &Thing, beavers: &mut Query<&mut Beaver>) {
    if let Some(h) = t.held_by && let Ok(mut b) = beavers.get_mut(h) && b.held == Some(e) { b.held = None; b.charging = false; }
    cmd.entity(e).despawn();
}

#[allow(clippy::too_many_arguments)]
fn on_tree_fell(mut ev: MessageReader<TreeFell>, mut cmd: Commands, mut kit: ResMut<Kit>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>,
    mut seq: ResMut<ThingSeq>, geo: Res<Geo>, mut things: Query<(&mut Thing, &Transform)>, mut beavers: Query<(&mut Beaver, &Transform), Without<Thing>>) {
    for f in ev.read() {
        sfx_at("thud", f.pos, 0.0, "");
        let d = fwd(f.dir);
        let mid = f.pos + d * f.h * 0.45;
        // the trunk crushes whatever is under it
        for (mut t, tf) in &mut things {
            if !t.alive { continue; }
            let rel = Vec3::new(tf.translation.x - f.pos.x, 0.0, tf.translation.z - f.pos.z); let along = rel.dot(d);
            if along < 0.0 || along > f.h { continue; }
            if (rel - d * along).length() < 1.2 + t.r { let p = tf.translation; hurt_thing(&mut t, 220.0, p, "timber"); }
        }
        for (mut b, _) in &mut beavers {
            let rel = Vec3::new(b.pos.x - f.pos.x, 0.0, b.pos.z - f.pos.z); let along = rel.dot(d);
            if along > 0.5 && along < f.h && (rel - d * along).length() < 1.0 { b.hurt(30.0, d * 8.0); toast_to(b.id, b.local, "you got timbered.", false, 1500); }
        }
        let golden = rnd() < 0.05;
        let len_mul = clamp(f.h / 4.6, 0.9, 1.35);
        spawn_thing(&mut cmd, &mut kit, &mut meshes, &mut mats, &mut seq, geo.time, f.sp, Vec3::new(mid.x, terrain_h(mid.x, mid.z) + 0.6, mid.z), SpawnOpts { golden, len_mul, yaw: Some(f.dir + PI / 2.0), ..default() });
        if golden { toast("a <b>golden</b> log! worth 3×", false, 2200); sfx("shine", 0.0); }
        toast("TIMBER!", false, 1000);
    }
}

#[derive(Resource)]
pub struct RiverT { pond: f32, drift: f32, twig: f32 }
impl Default for RiverT { fn default() -> Self { RiverT { pond: 2.0, drift: 3.0, twig: 2.0 } } }

/// the river carries things down to your dam; once the dam reaches the surface, fish move into your pond
#[allow(clippy::too_many_arguments)]
fn river_spawns(time: Res<Time>, geo: Res<Geo>, dam: Res<Dam>, prog: Res<crate::econ::Prog>, mut rt: ResMut<RiverT>, mut cmd: Commands, mut kit: ResMut<Kit>, mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>, mut seq: ResMut<ThingSeq>, things: Query<&Thing>, mut load: MessageReader<LoadLevel>) {
    if load.read().count() > 0 { *rt = RiverT::default(); }
    let dt = time.delta_secs();
    rt.pond -= dt; rt.drift -= dt; rt.twig -= dt;
    let li = loc_idx(); let l = lv();
    let n = things.iter().count();
    let mut rng = Rng((rnd() * 4e9) as u32);
    if rt.pond <= 0.0 {
        let p = dam.progress();
        rt.pond = lerp(2.5, 0.7, p);
        let want = if geo.catching() { (3 + (dam.rating() / (60.0 * MULT[li])) as usize).min(10) + (p * 22.0) as usize } else { 0 };
        let have = things.iter().filter(|t| t.d.k == Kind::Fish && t.alive && t.pond).count();
        if have < want && n < 95 {
            let z = rand(-28.0, -6.0); let x = river_x(z) + rand(-4.0, 4.0);
            let key = rng.wpick(l.pond);
            let e = spawn_thing(&mut cmd, &mut kit, &mut meshes, &mut mats, &mut seq, geo.time, key, Vec3::new(x, geo.water_up - 0.6, z), SpawnOpts { yaw: Some(rand(0.0, 6.28)), drip: rnd() < prog.drip_chance(), ..default() });
            cmd.entity(e).insert(PondFish);
        }
    }
    // a steady trickle of loose twigs, mostly down the middle where the current is strongest
    if rt.twig <= 0.0 {
        rt.twig = rand(7.0, 12.0);
        if n < 70 {
            let z = -70.0; let x = river_x(z) + rng.gauss() * 2.2;
            spawn_thing(&mut cmd, &mut kit, &mut meshes, &mut mats, &mut seq, geo.time, "twigs", Vec3::new(x, geo.water_up + 0.3, z),
                SpawnOpts { yaw: Some(rand(0.0, 6.28)), rating: RIVER_Q, ..default() });
        }
    }
    if rt.drift <= 0.0 {
        rt.drift = if geo.catching() { rand(5.0, 9.0) } else { rand(10.0, 16.0) };
        if n < 70 {
            let tier = dam.rating() >= [150.0, 400.0, 900.0, 1800.0, 3000.0][li];
            let mut table: Vec<(&'static str, f32)> = l.drift[0].to_vec();
            if tier { table.extend_from_slice(l.drift[1]); }
            // the quest's item floats by more often while it's wanted
            if let Want::Item(k, _) = l.npc.want && !prog.quest.done && (k == "duck" || k == "chainsaw") { table.push((k, if k == "duck" { 2.5 } else { 1.8 })); }
            let mut key = rng.wpick(&table);
            let z = -70.0; let x = river_x(z) + rand(-3.0, 3.0);
            let mut d = sp(key);
            // the river breaks trees into twigs long before they get here
            let mut o = SpawnOpts::default();
            if d.k == Kind::Wood {
                let golden = rnd() < 0.05;
                o = SpawnOpts { golden, color: d.c, rating: RIVER_Q * if golden { 2.5 } else { 1.0 } + d.rating / 400.0, name: Some(format!("{} Twigs", d.n.trim_end_matches(" Log").trim_end_matches(" Wood"))), ..o };
                key = "twigs"; d = sp(key);
            }
            spawn_thing(&mut cmd, &mut kit, &mut meshes, &mut mats, &mut seq, geo.time, key, Vec3::new(x, geo.water_up + 0.3, z),
                SpawnOpts { golden: o.golden, color: o.color, rating: o.rating, name: o.name, yaw: Some(rand(0.0, 6.28)), drip: d.k == Kind::Critter && rnd() < prog.drip_chance(),
                    worth: if key == "pouch" { (rand(20.0, 50.0) * MULT[li]).round() } else { 0.0 }, ..default() });
        }
    }
}
/// marks a fish spawned into the pond (set on the Thing next frame)
#[derive(Component)]
pub struct PondFish;
