//! The beaver: first-person movement (walk, sprint, jump, swim, dive), the camera, and the actions
//! (grab / throw / tail-slap / gnaw / eat), plus the HUD feed.
use bba_web::*;
use bba_web::echo::set_actor;
use bba_input::Controls;
use bba_juice::camfeel::{CamFeel, CamIn};
use crate::dam::Dam;
use crate::econ::*;
use crate::data::*;
use crate::models::*;
use crate::things::*;
use bba_core::*;
use crate::world::*;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;
use std::f32::consts::PI;

pub const EYE: f32 = 1.12;

/// DAM's controls, rebindable in Settings > Controls. Prompts show them as `<kbd>@id</kbd>`.
pub mod keys {
    use bba_input::{Control, key, mouse};
    use bevy::prelude::{KeyCode, MouseButton};
    pub const FORWARD: Control = Control::new("forward", "Move forward", &[key(KeyCode::KeyW)]);
    pub const BACK: Control = Control::new("back", "Move back", &[key(KeyCode::KeyS)]);
    pub const LEFT: Control = Control::new("left", "Move left", &[key(KeyCode::KeyA)]);
    pub const RIGHT: Control = Control::new("right", "Move right", &[key(KeyCode::KeyD)]);
    pub const JUMP: Control = Control::new("jump", "Jump / swim up", &[key(KeyCode::Space)]);
    pub const SPRINT: Control = Control::new("sprint", "Sprint", &[key(KeyCode::ShiftLeft), key(KeyCode::ShiftRight)]);
    pub const DIVE: Control = Control::new("dive", "Dive", &[key(KeyCode::KeyC)]);
    pub const GRAB: Control = Control::new("grab", "Grab / use / drop", &[key(KeyCode::KeyE)]);
    pub const THROW: Control = Control::new("throw", "Throw (hold)", &[mouse(MouseButton::Right), key(KeyCode::KeyQ)]);
    pub const ACT: Control = Control::new("act", "Slap / gnaw / eat / use", &[mouse(MouseButton::Left)]);
    pub const POCKET1: Control = Control::new("pocket1", "Cheek pouch 1", &[key(KeyCode::Digit1)]);
    pub const POCKET2: Control = Control::new("pocket2", "Cheek pouch 2", &[key(KeyCode::Digit2)]);
    pub const POCKET3: Control = Control::new("pocket3", "Cheek pouch 3", &[key(KeyCode::Digit3)]);
    pub const POCKET4: Control = Control::new("pocket4", "Cheek pouch 4", &[key(KeyCode::Digit4)]);
    pub const POCKET5: Control = Control::new("pocket5", "Cheek pouch 5", &[key(KeyCode::Digit5)]);
    pub const LOOK_LEFT: Control = Control::new("look_left", "Look left", &[key(KeyCode::ArrowLeft)]);
    pub const LOOK_RIGHT: Control = Control::new("look_right", "Look right", &[key(KeyCode::ArrowRight)]);
    pub const LOOK_UP: Control = Control::new("look_up", "Look up", &[key(KeyCode::ArrowUp)]);
    pub const LOOK_DOWN: Control = Control::new("look_down", "Look down", &[key(KeyCode::ArrowDown)]);
    pub const ALL: &[Control] = &[FORWARD, BACK, LEFT, RIGHT, JUMP, SPRINT, DIVE, GRAB, THROW, ACT, POCKET1, POCKET2, POCKET3, POCKET4, POCKET5, LOOK_LEFT, LOOK_RIGHT, LOOK_UP, LOOK_DOWN];
}
pub const GNAW_PERIOD: f32 = 0.65;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Anim { Tail, Gnaw, Throw }

#[derive(Component, Reflect)]
#[reflect(Component)]
pub struct Beaver {
    pub id: u8, pub local: bool, pub name: String,
    pub pos: Vec3, pub vel: Vec3, pub vel_s: Vec3, pub vy: f32, pub kv: Vec3, pub ground: bool, pub swim: bool, pub was_swim: bool, pub diving: bool, pub moving: bool, pub sprint: bool,
    pub yaw: f32, pub pitch: f32, pub face: f32, pub face_t: f32,
    pub held: Option<Entity>, pub charging: bool, pub charge: f32, pub eating: bool, pub eat_p: f32,
    pub hp: f32, pub food: f32, pub alive: bool, pub inv: f32, pub atk_cd: f32, pub gnaw_cd: f32,
    #[reflect(ignore)] pub anim: Option<(Anim, f32)>, pub last_hurt: f32, pub hurt_k: f32, pub step_t: f32,
    pub last_ate: f32, pub food_t: f32, pub starve_t: f32, pub reg_t: f32, pub dead_t: f32, pub eat_snd: f32,
    pub max_hp: f32, #[reflect(ignore)] pub pockets: Vec<Option<Stash>>,
}
impl Beaver {
    pub fn new(id: u8, local: bool, name: &str, pos: Vec3) -> Self {
        Beaver { id, local, name: name.into(), pos, vel: Vec3::ZERO, vel_s: Vec3::ZERO, vy: 0.0, kv: Vec3::ZERO, ground: true, swim: false, was_swim: false, diving: false, moving: false, sprint: false,
            yaw: PI * 0.5, pitch: 0.1, face: 0.0, face_t: 0.0, held: None, charging: false, charge: 0.0, eating: false, eat_p: 0.0,
            hp: 100.0, food: 100.0, alive: true, inv: 0.0, atk_cd: 0.0, gnaw_cd: 0.0, anim: None, last_hurt: -99.0, hurt_k: 0.0, step_t: 0.0,
            last_ate: 0.0, food_t: 0.0, starve_t: 0.0, reg_t: 0.0, dead_t: 0.0, eat_snd: 0.0, max_hp: 100.0, pockets: vec![] }
    }
    pub fn charge_k(&self) -> f32 { if self.charging { self.charge } else { 0.0 } }
    pub fn eye(&self) -> Vec3 { self.pos + Vec3::Y * EYE }
    pub fn look_dir(&self) -> Vec3 { let (cp, sp) = (self.pitch.cos(), self.pitch.sin()); Vec3::new(self.yaw.sin() * cp, -sp, self.yaw.cos() * cp) }
    pub fn hurt(&mut self, dmg: f32, knock: Vec3) {
        if !self.alive || self.inv > 0.0 { return; }
        self.hp -= dmg; self.inv = 0.3; self.kv += knock; self.hurt_k = 1.0; self.last_hurt = -1.0;
        if self.local { sfx_me("hurt", 0.0); } else { REMOTE_HURTS.with(|h| h.borrow_mut().push((self.id, knock))); }
        if self.hp <= 0.0 { self.hp = 0.0; self.alive = false; self.dead_t = 5.0; self.eating = false; self.charging = false; }
    }
}

thread_local! {
    /// a guest's beaver got hurt on the host: the knock is sent to that guest (net.rs)
    pub static REMOTE_HURTS: std::cell::RefCell<Vec<(u8, Vec3)>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[derive(Component)]
pub struct MainCam;
#[derive(Component)]
pub struct BeaverModel;

/// what the local player is looking at
#[derive(Resource, Default)]
pub struct LookAt { pub thing: Option<Entity>, pub tree: Option<Entity>, pub obj: Option<Entity>, pub prompt: String }

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct PlayerSet;

pub struct PlayerPlugin;
impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LookAt>()
            .add_systems(Startup, spawn_local)
            .add_systems(Update, (place_on_load, look_input, move_local, find_look, local_input, apply_acts.run_if(crate::net::authority), vitals.run_if(crate::net::authority), camera_follow, push_hud).chain().in_set(PlayerSet).after(LevelSet))
            .add_message::<Act>();
    }
}

fn spawn_local(mut cmd: Commands, set: Res<Settings>, mut kit: ResMut<Kit>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let p = Vec3::new(SPOTS.spawn.x, 1.0, SPOTS.spawn.z);
    let e = cmd.spawn((
        Transform::from_translation(p), Visibility::Hidden,
        RigidBody::KinematicPositionBased, Collider::compound(vec![(Vec3::Y * 0.55, Quat::IDENTITY, Collider::ball(0.5))]),
        CollisionGroups::new(G_PLAYER, G_THING | G_ENEMY), Beaver::new(1, true, "you", p),
    )).id();
    let m = cmd.spawn((Transform::default(), Visibility::Inherited, ChildOf(e), BeaverModel)).id();
    spawn_model(&mut cmd, &mut kit, &mut meshes, &mut mats, m, &beaver(0x8b5a2b, 0xd9b38c, 0x3d2a1e), false);
    cmd.spawn((
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection { fov: set.fov.to_radians(), near: 0.05, far: 400.0, ..default() }),
        Transform::from_translation(p + Vec3::Y * EYE),
        fog_for(lv()), MainCam, bevy::render::view::ColorGrading::default(),
        bevy::core_pipeline::tonemapping::Tonemapping::TonyMcMapface,
        // WebGL2 compiles every shader on the main thread, and the D3D compiler behind it is slow on the big
        // Gaussian shadow-filter loops: the cheap 2x2 filter there cuts the startup freeze a lot
        if cfg!(feature = "webgl2") { bevy::light::ShadowFilteringMethod::Hardware2x2 } else { bevy::light::ShadowFilteringMethod::Gaussian },
        // bba-app takes it off while the Bloom setting is off
        bevy::post_process::bloom::Bloom { intensity: 0.08, ..bevy::post_process::bloom::Bloom::NATURAL },
    ));
}

fn place_on_load(mut ev: MessageReader<LoadLevel>, mut q: Query<&mut Beaver>) {
    if ev.read().count() == 0 { return; }
    for mut b in q.iter_mut() {
        // each player id gets its own spot, so co-op beavers don't spawn inside each other
        let x = SPOTS.spawn.x + b.id.max(1).saturating_sub(1) as f32 * 1.3; let z = SPOTS.spawn.z;
        b.pos = Vec3::new(x, terrain_h(x, z), z); b.vy = 0.0; b.vel = Vec3::ZERO; b.kv = Vec3::ZERO;
        b.yaw = (0.0 - x).atan2(0.0 - z);
    }
}

fn look_input(mm: Res<AccumulatedMouseMotion>, c: Controls, shell: Res<Shell>, screen: Res<State<Screen>>, set: Res<Settings>, time: Res<Time>, mut q: Query<&mut Beaver>, cam: Query<&Projection, With<MainCam>>) {
    let dt = time.delta_secs();
    if *screen.get() != Screen::Play { return; }
    // the same turn per pixel at every field of view
    let fov = match cam.single() { Ok(Projection::Perspective(p)) => p.fov.to_degrees(), _ => set.fov };
    let fs = SENS_BASE * set.sens * fov / 65.0;
    let inv = if set.invert_y { -1.0 } else { 1.0 };
    for mut b in &mut q {
        if !b.local { continue; }
        if shell.locked {
            b.yaw -= mm.delta.x * fs;
            b.pitch = clamp(b.pitch + mm.delta.y * fs * inv, -1.45, 1.45);
        }
        if c.pressed(keys::LOOK_LEFT) { b.yaw += 2.2 * dt; }
        if c.pressed(keys::LOOK_RIGHT) { b.yaw -= 2.2 * dt; }
        if c.pressed(keys::LOOK_UP) { b.pitch = clamp(b.pitch - 1.4 * dt, -1.45, 1.45); }
        if c.pressed(keys::LOOK_DOWN) { b.pitch = clamp(b.pitch + 1.4 * dt, -1.45, 1.45); }
    }
}

fn move_local(
    time: Res<Time>, c: Controls, geo: Res<Geo>, screen: Res<State<Screen>>, mut q: Query<(&mut Beaver, &mut Transform)>,
    trees: Query<&Tree>, rocks: Query<(&Rock, &Transform), Without<Beaver>>, obst: Query<(&Obstacle, &Transform), (Without<Beaver>, Without<Rock>)>, masses: Query<&Thing>,
    mut models: Query<&mut Transform, (With<BeaverModel>, Without<Beaver>, Without<Rock>, Without<Obstacle>)>,
) {
    let dt = time.delta_secs().min(0.25);
    if dt <= 0.0 { return; }
    for (mut b, mut tf) in &mut q {
        if !b.local { continue; }
        b.atk_cd -= dt; b.face_t -= dt; b.gnaw_cd -= dt; b.inv -= dt; b.hurt_k = (b.hurt_k - dt * 2.0).max(0.0);
        if !b.alive { tf.translation = b.pos; continue; }
        let active = *screen.get() == Screen::Play;
        let k = |ctl| active && c.pressed(ctl);
        let f = fwd(b.yaw); let r = Vec3::new(-b.yaw.cos(), 0.0, b.yaw.sin());
        let mut mv = Vec3::ZERO;
        if k(keys::FORWARD) { mv += f; }
        if k(keys::BACK) { mv -= f; }
        if k(keys::RIGHT) { mv += r; }
        if k(keys::LEFT) { mv -= r; }
        let heavy = b.held.and_then(|h| masses.get(h).ok()).map(|t| clamp(t.mass / 40.0, 0.0, 0.35)).unwrap_or(0.0);
        b.sprint = k(keys::SPRINT);
        let spd = 7.0 * if b.sprint { 1.45 } else { 1.0 } * if b.swim { 1.4 } else { 1.0 } * (1.0 - heavy);
        let before = b.pos;
        b.moving = false;
        if mv.length_squared() > 0.0 { let m = mv.normalize() * spd * dt; b.pos += m; b.moving = true; }
        if b.face_t <= 0.0 { b.face = b.yaw; }
        let kv = b.kv; b.pos += kv * dt; b.kv *= (-dt * 5.0).exp();
        // round obstacles push you out
        let push = |c: Vec3, rr: f32, b: &mut Beaver| { let dx = b.pos.x - c.x; let dz = b.pos.z - c.z; let dd = dx.hypot(dz); let mn = rr + 0.45; if dd < mn && dd > 0.0 { b.pos.x = c.x + dx / dd * mn; b.pos.z = c.z + dz / dd * mn; } };
        for t in &trees { if t.falling.is_none() { push(t.pos, t.r, &mut b); } }
        for (o, t) in &rocks { push(t.translation, o.r * 0.8, &mut b); }
        for (o, t) in &obst { push(t.translation, o.r, &mut b); }
        b.pos.x = clamp(b.pos.x, -92.0, 92.0); b.pos.z = clamp(b.pos.z, -92.0, 92.0);
        let gy = geo.ground_at(b.pos.x, b.pos.z); let wl = geo.water_at(b.pos.x, b.pos.z);
        b.swim = gy < wl - 0.55;
        if b.swim && !b.was_swim { sfx("splash", clamp(-b.vy / 8.0, 0.4, 1.4)); }
        b.was_swim = b.swim;
        b.diving = b.swim && k(keys::DIVE);
        if b.swim {
            let target = if b.diving { (gy + 0.15).max(wl - 2.6) } else { wl - 0.55 };
            b.pos.y = lerp(b.pos.y, target, (dt * if b.diving { 2.2 } else { 6.0 }).min(1.0));
            b.vy = 0.0; b.ground = false;
            if k(keys::JUMP) { b.pos.y = b.pos.y.max(wl - 0.3); }
        } else {
            b.vy -= 26.0 * dt; b.pos.y += b.vy * dt;
            if b.pos.y <= gy { if b.vy < -9.0 { sfx("step", 1.0); } b.pos.y = gy; b.vy = 0.0; b.ground = true; } else if b.pos.y - gy > 0.25 { b.ground = false; }
            if k(keys::JUMP) && b.ground { b.vy = 8.5; b.ground = false; }
        }
        b.vel = (b.pos - before) / dt.max(0.001);
        let v = b.vel; b.vel_s = b.vel_s.lerp(v, 0.25);
        if b.charging { b.charge = (b.charge + dt / 0.8).min(1.0); }
        if b.moving && b.ground && !b.swim { b.step_t -= dt * if b.sprint { 1.45 } else { 1.0 }; if b.step_t <= 0.0 { b.step_t = 0.36; sfx("step", 0.0); } }
        if let Some((a, t)) = b.anim { let t = t + dt; b.anim = if t > 0.3 { None } else { Some((a, t)) }; }
        tf.translation = b.pos;
        tf.rotation = Quat::from_rotation_y(b.face);
        for mut m in &mut models { m.translation.y = if b.swim { 0.1 } else { 0.0 }; }
    }
}

fn find_look(q: Query<&Beaver>, things: Query<(Entity, &Thing, &Transform)>, trees: Query<(Entity, &Tree)>, inter: Query<(Entity, &Interact)>, prog: Res<Prog>, mut look: ResMut<LookAt>) {
    let Some(b) = q.iter().find(|b| b.local) else { return; };
    let cp = b.eye(); let dir = b.look_dir();
    // kind: 0 thing, 1 tree, 2 something to press E on
    let mut best: (f32, Option<Entity>, u8) = (1e9, None, 0);
    let mut consider = |e: Entity, pos: Vec3, max_d: f32, extra: f32, kind: u8| {
        let dp = (pos - b.pos).xz().length(); if dp > max_d { return; }
        let to = pos - cp; let dist = to.length(); let ang = clamp(to.normalize_or_zero().dot(dir), -1.0, 1.0).acos();
        if ang > 0.2 + (extra + 0.3).atan2(dist) { return; }
        let score = ang * 2.0 + dp * 0.05;
        if score < best.0 { best = (score, Some(e), kind); }
    };
    for (e, t, tf) in &things { if t.held_by.is_none() && Some(e) != b.held { consider(e, tf.translation, 3.2 + t.r, t.r, 0); } }
    for (e, it) in &inter { consider(e, it.pos, it.max_d, it.extra, 2); }
    for (e, t) in &trees { if t.falling.is_none() { consider(e, t.pos + Vec3::Y, 2.2 + t.r, t.r + 0.3, 1); } }
    look.thing = if best.2 == 0 { best.1 } else { None };
    look.tree = if best.2 == 1 { best.1 } else { None };
    look.obj = if best.2 == 2 { best.1 } else { None };
    look.prompt = String::new();
    if !b.alive { return; }
    if let Some(e) = look.thing && let Ok((_, t, _)) = things.get(e) {
        let sub = if t.alive { "slap it or slam it to bonk it".to_string() } else if t.d.k == Kind::Wood {
            let (n, q) = crate::things::chew_yield(t);
            format!("hold click to chew it into {n} bundles of {} twigs", crate::things::twig_word(q))
        } else if t.key == "twigs" {
            format!("{} twigs · drop on the dam to build it up", crate::things::twig_word(if t.rating_o > 0.0 { t.rating_o } else { crate::dam::RIVER_Q }))
        } else if t.key == "clump" {
            "drop on the dam to seal the twigs · washes away in open water".to_string()
        } else {
            let r = thing_rating(t);
            format!("worth {} coins{}", thing_worth(t) as i64, if r > 0.0 { format!(" · +{} dam rating", r as i64) } else { String::new() })
        };
        let nm = if t.drip { format!("<span class=\"drip\">{}</span>", thing_name(t)) } else { thing_name(t) };
        look.prompt = format!("<kbd>@grab</kbd>Grab {}{}<small>{}</small>", nm, if t.alive { " <b style=\"color:#ff6a4d\">(alive)</b>" } else { "" }, sub);
    }
    if let Some(e) = look.obj && let Ok((_, it)) = inter.get(e) { look.prompt = it.prompt.clone(); }
    if let Some(e) = look.tree && let Ok((_, t)) = trees.get(e) {
        look.prompt = format!("<kbd>@act</kbd>Gnaw the {} tree<small>hit it when the ring hits the circle</small>", sp(t.sp).n.replace(" Log", "").replace(" Wood", ""));
    }
    if let Some(h) = b.held && let Ok((_, t, _)) = things.get(h) {
        let usage = if weap(t.key).is_some() { "<kbd>@act</kbd>use · " } else if edible(t) { "hold <kbd>@act</kbd>to eat · " } else { "" };
        let sep = if look.prompt.is_empty() { "" } else { "<br>" };
        look.prompt = format!("{}{}<small>{}hold <kbd>@throw</kbd>to throw · <kbd>@pocket1</kbd>to <kbd>@pocket{}</kbd>pouch</small>", look.prompt, sep, usage, prog.pockets());
    }
}

/// what a beaver does: from this keyboard (local_input), or from a guest over the network (net.rs). The host (or a
/// solo game) applies them in apply_acts; a guest only sends them.
/// the tail slam's reach: a strip this long and this wide (each side) straight behind the beaver
pub const TAIL_LEN: f32 = 2.6;
pub const TAIL_W: f32 = 0.85;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ObjRef { Npc(u32), Ped(usize), Wheel, Raft, Mud(usize) }
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub enum ActK { Grab(u32), Use(ObjRef), Drop, Throw(f32), Slap, Gnaw(u32, bool), Eat(bool), Fire, Pocket(u8) }
#[derive(Message, Clone, Copy, Debug)]
pub struct Act { pub by: Entity, pub k: ActK }

pub fn obj_ref(it: &Interact, npc: Option<&NpcC>) -> ObjRef {
    match it.kind { IKind::Npc => ObjRef::Npc(npc.map(|n| n.id).unwrap_or(0)), IKind::Ped(i) => ObjRef::Ped(i), IKind::Wheel => ObjRef::Wheel, IKind::Raft => ObjRef::Raft, IKind::Mud(i) => ObjRef::Mud(i) }
}

fn local_input(
    c: Controls, shell: Res<Shell>, screen: Res<State<Screen>>, geo: Res<Geo>, look: Res<LookAt>,
    mut bq: Query<(Entity, &mut Beaver)>, things: Query<&Thing>, trees: Query<&Tree>, inter: Query<(&Interact, Option<&NpcC>)>, mut acts: MessageWriter<Act>,
) {
    let Some((me, mut b)) = bq.iter_mut().find(|(_, b)| b.local) else { return; };
    let mut act = |k: ActK| { acts.write(Act { by: me, k }); };
    if !b.alive || !shell.locked || *screen.get() != Screen::Play {
        if b.charging { b.charging = false; }
        if b.eating { b.eating = false; act(ActK::Eat(false)); }
        return;
    }
    let now = geo.time;
    for (i, p) in [keys::POCKET1, keys::POCKET2, keys::POCKET3, keys::POCKET4, keys::POCKET5].into_iter().enumerate() {
        if c.just_pressed(p) { act(ActK::Pocket(i as u8)); }
    }
    // grab what you look at, use what you look at, or drop what you hold
    if c.just_pressed(keys::GRAB) {
        if let Some(t) = look.thing.and_then(|e| things.get(e).ok()) { act(ActK::Grab(t.nid)); }
        else if let Some((it, npc)) = look.obj.and_then(|e| inter.get(e).ok()) { act(ActK::Use(obj_ref(it, npc))); }
        else if b.held.is_some() { act(ActK::Drop); }
    }
    // wind up a throw, release to throw
    let charge_down = c.just_pressed(keys::THROW);
    let charge_up = c.just_released(keys::THROW);
    if charge_down && b.held.is_some() { b.charging = true; b.charge = 0.0; }
    if charge_up && b.charging {
        b.charging = false;
        let c = b.charge;
        if b.held.is_some() { act(ActK::Throw(c)); if c >= 0.12 { b.anim = Some((Anim::Throw, 0.0)); } }
    }
    // act: eat what you hold / fire your weapon / gnaw the tree you look at / tail-slap
    let held = b.held.and_then(|h| things.get(h).ok());
    let held_edible = held.map(edible).unwrap_or(false);
    let eat = c.pressed(keys::ACT) && held_edible;
    if eat != b.eating { b.eating = eat; act(ActK::Eat(eat)); }
    if let Some(w) = held.and_then(|t| weap(t.key)) {
        let pull = if w.auto { c.pressed(keys::ACT) } else { c.just_pressed(keys::ACT) };
        if pull && b.atk_cd <= 0.0 { b.atk_cd = w.cd; b.face = b.yaw; b.face_t = 0.5; act(ActK::Fire); }
    } else if c.just_pressed(keys::ACT) && !held_edible {
        if b.held.is_none() && let Some(tree) = look.tree.and_then(|e| trees.get(e).ok()) {
            if b.gnaw_cd <= 0.0 && tree.falling.is_none() {
                b.gnaw_cd = 0.1;
                // the timing is judged here, on the gnawing player's own screen
                let phase = (now % GNAW_PERIOD) / GNAW_PERIOD; let perfect = !(0.06..=0.78).contains(&phase);
                b.face = (tree.pos.x - b.pos.x).atan2(tree.pos.z - b.pos.z); b.face_t = 0.3; b.anim = Some((Anim::Gnaw, 0.0));
                sfx_at("chomp", Vec3::new(tree.pos.x, b.pos.y + 0.7, tree.pos.z), if perfect { 1.0 } else { 0.0 }, "");
                if perfect { float_text(Vec3::new(tree.pos.x, b.pos.y + 1.8, tree.pos.z), "PERFECT", "#ffd25a", 16.0); }
                act(ActK::Gnaw(tree.id, perfect));
            }
        } else if b.atk_cd <= 0.0 {
            b.atk_cd = 0.45; b.anim = Some((Anim::Tail, 0.0)); b.face = b.yaw; b.face_t = 0.4;
            sfx_at("slap", b.pos + Vec3::Y * 0.5, 0.0, "");
            act(ActK::Slap);
        }
    }
}

fn apply_acts(
    mut ev: MessageReader<Act>, geo: Res<Geo>, mut bq: Query<(Entity, &mut Beaver)>,
    mut things: Query<(Entity, &mut Thing, &Transform, &mut Velocity, &mut ExternalImpulse, &mut CollisionGroups, &mut Sleeping)>,
    mut trees: Query<&mut Tree>, inter: Query<(Entity, &Interact, Option<&NpcC>)>, prog: Res<Prog>,
    mut uses: MessageWriter<Use>, mut slaps: MessageWriter<Slap>, mut pk: MessageWriter<PocketKey>, mut fire: MessageWriter<crate::combat::Fire>, mut cmd: Commands,
) {
    let now = geo.time;
    let mut cmd_despawn: Vec<Entity> = vec![];
    for a in ev.read() {
        let me = a.by;
        let Ok((_, mut b)) = bq.get_mut(me) else { continue; };
        if !b.alive { continue; }
        // sounds this act makes are already playing on the acting guest's machine
        set_actor(if b.local { 0 } else { b.id });
        match a.k {
            ActK::Pocket(i) => { pk.write(PocketKey { by: me, i: i as usize }); }
            ActK::Grab(nid) => {
                let Some(e) = things.iter().find(|(_, t, ..)| t.nid == nid && t.held_by.is_none()).map(|(e, ..)| e) else { continue; };
                // rocks onto rocks: one stack
                if let Some(h) = b.held && things.get(h).map(|x| x.1.key == "rock").unwrap_or(false) && things.get(e).map(|x| x.1.key == "rock").unwrap_or(false) {
                    let add = things.get(e).map(|x| x.1.worth.max(1.0)).unwrap_or(1.0);
                    let cur = things.get(h).map(|x| x.1.worth.max(1.0)).unwrap_or(1.0);
                    if cur + add <= crate::econ::ROCK_MAX {
                        if let Ok((_, mut ht, ..)) = things.get_mut(h) { ht.worth = cur + add; }
                        if let Ok((_, _, tf, ..)) = things.get(e) { sfx_at("pick", tf.translation, 0.0, ""); }
                        cmd_despawn.push(e);
                        continue;
                    }
                }
                if let Some(h) = b.held { release(&mut things, h, &mut b, me, Some(Vec3::Y), now); }
                if let Ok((_, mut t, tf, _, _, mut cg, mut sl)) = things.get_mut(e) {
                    t.held_by = Some(me); t.grab_t = now; t.no_self = None; t.pond = false;
                    t.wrig = if t.alive { rand(1.1, 2.1) / t.d.slip.max(0.1) } else { 0.0 };
                    cg.memberships = G_HELD; cg.filters = G_GROUND | G_THING | G_ENEMY; sl.sleeping = false;
                    b.held = Some(e); b.eat_p = 0.0;
                    sfx_at("pick", tf.translation, 0.0, "");
                }
            }
            ActK::Use(o) => { if let Some((e, ..)) = inter.iter().find(|(_, it, n)| obj_ref(it, *n) == o) { uses.write(Use { by: me, target: e }); } }
            ActK::Drop => { if let Some(h) = b.held { release(&mut things, h, &mut b, me, Some(Vec3::Y), now); } }
            ActK::Throw(c) => {
                let Some(h) = b.held else { continue; };
                b.charging = false;
                if c < 0.12 { let v = b.vel; release(&mut things, h, &mut b, me, Some(v), now); continue; }
                let v = b.look_dir() * (6.0 + c * 18.0) + Vec3::Y * (2.0 + c * 2.0) + Vec3::new(b.vel.x, 0.0, b.vel.z) * 0.5;
                release(&mut things, h, &mut b, me, Some(v), now);
                if let Ok((_, mut t, tf, mut vel, ..)) = things.get_mut(h) {
                    t.thrown_t = now; t.thrown_by = Some(me); t.thrown_from = tf.translation;
                    vel.angular = Vec3::new(rand(-5.0, 5.0), rand(-5.0, 5.0), rand(-5.0, 5.0));
                    sfx_at("throw", tf.translation, 0.0, "");
                }
            }
            ActK::Eat(on) => b.eating = on,
            ActK::Fire => { fire.write(crate::combat::Fire { by: me }); }
            ActK::Gnaw(id, perfect) => {
                let Some(mut tree) = trees.iter_mut().find(|t| t.id == id) else { continue; };
                if tree.falling.is_some() { continue; }
                let face = (tree.pos.x - b.pos.x).atan2(tree.pos.z - b.pos.z);
                tree.prog += (if perfect { 0.34 } else { 0.11 }) * prog.gnaw_mul() / sp(tree.sp).hard;
                if !b.local { sfx_at("chomp", Vec3::new(tree.pos.x, b.pos.y + 0.7, tree.pos.z), if perfect { 1.0 } else { 0.0 }, ""); }
                tree.shake = 0.15;
                if tree.prog >= 1.0 { tree.falling = Some((0.0, face)); }
            }
            ActK::Slap => {
                // tail slam: only the tail-shaped strip behind the beaver
                if !b.local { sfx_at("slap", b.pos + Vec3::Y * 0.5, 0.0, ""); }
                let pp = b.pos; let back = -fwd(b.yaw); let side = Vec3::new(back.z, 0.0, -back.x);
                slaps.write(Slap { by: me, pos: pp + back * (TAIL_LEN * 0.55), yaw: b.yaw });
                bba_juice::puff(pp + back * (TAIL_LEN * 0.6) + Vec3::Y * 0.1, 0xd8c8a8, 6, 2.0, 0.14);
                for (e, mut t, tf, _, mut imp, _, mut sl) in &mut things {
                    if t.held_by.is_some() || Some(e) == b.held { continue; }
                    let p = tf.translation; let rel = p - pp; let dy = p.y - (pp.y + 0.5);
                    let (along, across) = (rel.dot(back), rel.dot(side).abs());
                    if along < -t.r || along > TAIL_LEN + t.r || across > TAIL_W + t.r || dy.abs() > 1.8 { continue; }
                    sl.sleeping = false;
                    let m = t.mass.min(12.0); let n = (back * 1.5 + Vec3::new(p.x - pp.x, 0.0, p.z - pp.z).normalize_or_zero() * 0.5).normalize_or_zero();
                    let j = Vec3::new(n.x * 7.0 * m, 4.0 * m, n.z * 7.0 * m);
                    *imp = ExternalImpulse::at_point(j, p + Vec3::new(-n.x * t.r * 0.8, 0.1, -n.z * t.r * 0.8), p);
                    t.thrown_t = now; t.thrown_by = Some(me); t.thrown_from = p;
                    if t.alive { hurt_thing(&mut t, 25.0 * prog.dmg_mul(), p, "melee"); }
                    if t.d.crate_ { t.broke = true; }
                }
            }
        }
        set_actor(0);
    }
    for e in cmd_despawn { cmd.entity(e).despawn(); }
}

fn release(things: &mut Query<(Entity, &mut Thing, &Transform, &mut Velocity, &mut ExternalImpulse, &mut CollisionGroups, &mut Sleeping)>, h: Entity, b: &mut Beaver, me: Entity, vel: Option<Vec3>, now: f32) {
    b.held = None; b.charging = false; b.eat_p = 0.0;
    if let Ok((_, mut t, _, mut v, _, mut cg, _)) = things.get_mut(h) { let_go(&mut t, &mut cg, &mut v, me, now, vel); }
}

/// hunger, eating what you hold, regeneration, death and respawn
fn vitals(time: Res<Time>, geo: Res<Geo>, prog: Res<Prog>, mut cmd: Commands, mut bq: Query<&mut Beaver>, mut things: Query<(Entity, &mut Thing, &Transform, &mut Velocity, &mut CollisionGroups)>) {
    let dt = time.delta_secs().min(0.1);
    let now = geo.time;
    for mut b in &mut bq {
        b.max_hp = prog.max_hp();
        if b.pockets.len() < prog.pockets() { let n = prog.pockets(); b.pockets.resize(n, None); }
        if b.last_hurt < 0.0 { b.last_hurt = now; }
        if !b.alive {
            if let Some(h) = b.held.take() && let Ok((_, mut t, _, mut v, mut cg)) = things.get_mut(h) {
                t.held_by = None; cg.memberships = G_THING; cg.filters = G_GROUND | G_THING | G_ENEMY | G_PLAYER; v.linear = Vec3::new(rand(-3.0, 3.0), 5.0, rand(-3.0, 3.0));
            }
            b.dead_t -= dt;
            if b.dead_t <= 0.0 {
                b.alive = true; b.hp = 60.0; b.food = b.food.max(30.0); b.inv = 2.0;
                let x = SPOTS.spawn.x + rand(-1.5, 1.5); let z = SPOTS.spawn.z + rand(-1.5, 1.5);
                b.pos = Vec3::new(x, terrain_h(x, z), z); b.vy = 0.0; b.kv = Vec3::ZERO;
            }
            continue;
        }
        if now - b.last_ate > 25.0 { b.food_t += dt; if b.food_t > 5.0 { b.food_t = 0.0; b.food = (b.food - 1.0).max(0.0); } }
        if b.food <= 0.0 { b.starve_t += dt; if b.starve_t > 2.5 { b.starve_t = 0.0; b.inv = 0.0; b.hurt(5.0, Vec3::ZERO); toast_to(b.id, b.local, "you're starving! eat something (hold click while holding food).", false, 3500); } }
        if b.food >= 80.0 && now - b.last_hurt > 4.0 && b.hp < b.max_hp { b.reg_t += dt; if b.reg_t > 1.7 { b.reg_t = 0.0; b.hp = (b.hp + 5.0).min(b.max_hp); b.food = (b.food - 5.0).max(0.0); } }
        // eating what you hold
        let Some(h) = b.held else { b.eat_p = (b.eat_p - dt * 2.0).max(0.0); continue; };
        let Ok((e, t, tf, ..)) = things.get_mut(h) else { continue; };
        if !b.eating || !edible(&t) || weap(t.key).is_some() { b.eat_p = (b.eat_p - dt * 2.0).max(0.0); continue; }
        b.eat_p += dt / if t.d.k == Kind::Wood { 2.2 } else { 1.1 };
        b.eat_snd -= dt; if b.eat_snd <= 0.0 { b.eat_snd = rand(0.1, 0.2); sfx_at("eat", tf.translation, 0.0, ""); }
        if b.eat_p >= 1.0 {
            let ck = if t.cook > 1.5 { 0.6 } else if t.cook > 0.7 { 2.0 } else { 1.0 };
            let food = (if t.d.food > 0.0 { t.d.food } else { 10.0 }) * ck * if t.d.k == Kind::Wood { 1.0 } else { t.size };
            let heal = t.d.heal * ck;
            b.food = (b.food + food).min(100.0); b.hp = (b.hp + heal).min(b.max_hp); b.last_ate = now;
            let p = b.pos + Vec3::Y * 2.0;
            float_text(p, &format!("+{} belly{}", food.round() as i64, if heal > 0.0 { format!(" · +{} hp", heal.round() as i64) } else { String::new() }), "#7fd36b", 18.0);
            if t.d.k == Kind::Wood {
                // chewed apart: the log bursts into twig bundles
                let (n, q) = crate::things::chew_yield(&t);
                let at = tf.translation;
                let base = t.d.n.trim_end_matches(" Log").trim_end_matches(" Wood");
                for k in 0..n {
                    let a = k as f32 / n as f32 * std::f32::consts::TAU + rand(-0.3, 0.3);
                    crate::things::queue_spawn("twigs", at + Vec3::new(a.cos() * 0.4, 0.3 + k as f32 * 0.05, a.sin() * 0.4), crate::things::SpawnOpts {
                        golden: t.golden, color: t.d.c, rating: q, name: Some(format!("{base} Twigs")), yaw: Some(rand(0.0, std::f32::consts::TAU)),
                        vel: Vec3::new(a.cos() * rand(2.0, 3.5), rand(3.0, 5.0), a.sin() * rand(2.0, 3.5)), ..default() });
                }
                bba_juice::burst(at, t.d.c, 14, 4.0, 0.12);
                toast_to(b.id, b.local, &format!("you chewed the {} into <b>{n} bundles of {} twigs</b>.", t.d.n, crate::things::twig_word(q)), false, 2600);
            }
            cmd.entity(e).despawn();
            b.held = None; b.eating = false; b.eat_p = 0.0;
        }
    }
}

fn camera_follow(time: Res<Time>, geo: Res<Geo>, set: Res<Settings>, q: Query<&Beaver>, mut cam: Query<(&mut Transform, &mut Projection, &mut bevy::pbr::DistanceFog), With<MainCam>>, mut st: Local<CamFeel>,
    mut sky: Query<&mut Transform, (With<SkyDome>, Without<MainCam>)>) {
    let dt = time.delta_secs().min(0.1);
    let Some(b) = q.iter().find(|b| b.local) else { return; };
    let Ok((mut tf, mut proj, mut fog)) = cam.single_mut() else { return; };
    let feel = st.step(dt, &CamIn { moving: b.moving, ground: b.ground, swim: b.swim, dive: b.diving, sprint: b.sprint, vy: b.vy, vel: b.vel, yaw: b.yaw, hurt: b.hurt_k, time: geo.time,
        fov: set.fov + if b.sprint && b.moving { 7.0 } else { 0.0 } - 5.0 * b.charge_k(), calm: !set.motion });
    let eye = b.pos + Vec3::Y * EYE + feel.offset;
    if let Projection::Perspective(p) = proj.as_mut() { p.fov = feel.fov.to_radians(); }
    tf.translation = eye;
    for mut s in &mut sky { s.translation = eye; }
    tf.rotation = view_quat(b.yaw, b.pitch) * Quat::from_rotation_z(feel.roll);
    // explosions and slams shake the camera
    if set.motion { bba_juice::apply_shake(&mut tf); }
    // under water: thick tinted fog
    let wl = geo.water_at(eye.x, eye.z) + geo.wave(eye.x, eye.z);
    let under = eye.y < wl;
    let l = lv();
    if under {
        fog.color = hex(l.water).darker(0.15);
        fog.falloff = bevy::pbr::FogFalloff::ExponentialSquared { density: 0.12 };
    } else {
        fog.color = hex(l.fog);
        fog.falloff = bevy::pbr::FogFalloff::ExponentialSquared { density: 0.0065 };
    }
    view(eye, b.yaw, b.pitch, feel.fov, if under { 1.0 } else { 0.0 });
}

#[derive(Default)]
pub struct HudMemo { t: f32 }

fn push_hud(time: Res<Time>, q: Query<&Beaver>, look: Res<LookAt>, trees: Query<&Tree>, dam: Res<Dam>, geo: Res<Geo>, prog: Res<Prog>, things: Query<&Thing>, mut memo: Local<HudMemo>,
    ws: Res<crate::combat::WaveSt>, raid: Res<crate::combat::RaidSt>) {
    memo.t -= time.delta_secs();
    let Some(b) = q.iter().find(|b| b.local) else { return; };
    let ph = (geo.time % GNAW_PERIOD) / GNAW_PERIOD;
    let total = total_score(&dam);
    let held = b.held.and_then(|h| things.get(h).ok()).map(|t| {
        let n = if t.drip { format!("<span class=\"drip\">{}</span>", thing_name(t)) } else { thing_name(t) };
        format!("{}{}{}", n, if t.alive { " <span style=\"color:#ff6a4d\">wriggling!</span>" } else { "" }, if b.eat_p > 0.0 { format!(" · eating {:.0}%", b.eat_p * 100.0) } else { String::new() })
    }).unwrap_or_default();
    let pk: Vec<String> = (0..prog.pockets()).map(|i| b.pockets.get(i).cloned().flatten().map(|s| s.name()).unwrap_or_default()).collect();
    let s = serde_json::json!({
        "hp": b.hp, "food": b.food, "alive": b.alive, "charge": b.charge_k(), "prompt": look.prompt, "gnaw": if look.tree.is_some() { ph } else { -1.0 },
        "rating": dam.rating(), "total": total, "loc": loc_idx(), "locName": lv().name, "catching": geo.catching(), "dam": dam.hud(), "wave": { "n": ws.n, "t": if raid.run.is_some() || prog.cleared || dam.progress() < 0.08 { -1.0 } else { ws.t }, "boss": ws.boss_in },
        "swim": b.swim, "dive": b.diving, "hurt": b.hurt_k, "eat": b.eat_p, "deadT": b.dead_t,
        "gprog": look.tree.and_then(|e| trees.get(e).ok()).map(|t| t.prog).unwrap_or(0.0),
        "maxHp": b.max_hp, "coins": prog.coins, "pk": pk, "held": held, "quest": quest_html(&prog, &dam),
        "pond": things.iter().filter(|t| t.pond && t.alive).count(),
    });
    hud(&s.to_string());
}
