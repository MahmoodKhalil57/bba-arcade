//! Co-op, browser to browser (transport: bba-net). Only the handshake goes through a go-between (the public relay or
//! the arcade's signal worker); game traffic flows directly between the players.
//!
//! The host runs the whole world. Guests move their own beaver (so it feels instant), send their pose ~20x/s and
//! their actions (grab, throw, gnaw, use...) as they happen, and draw what the host sends: snapshots of things,
//! enemies and players (15x/s), trees, the dam, progress, their own health and pouches, and every sound, toast,
//! particle and floating number (bba_web::echo queues those while hosting).
use bba_web::*;
use bba_web::echo::{set_forward, take_forward, take_personal, Echo};
use crate::combat::Enemy;
use crate::dam::Dam;
use crate::data::*;
use crate::econ::*;
use crate::models::*;
use crate::player::*;
use crate::save::SavedStash;
use crate::things::*;
use bba_core::*;
use crate::world::*;
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::f32::consts::PI;

pub use bba_net::{NetT, Role};
use bba_net::{clean_name, Ev, JoinArg};

pub struct PeerInfo { pub key: String, pub id: u8, pub ent: Entity, pub name: String }

#[derive(Resource, Default)]
pub struct Net {
    pub role: Role, pub my_id: u8, next_id: u8, pub peers: Vec<PeerInfo>, host_key: Option<String>, name: String, welcomed: bool,
    snap_t: f32, tree_t: f32, vit_t: f32, pose_t: f32, ui_t: f32, last_dam: String, last_prog: String,
    // guest: what the host's ids map to here
    things: HashMap<u32, Entity>, enemies: HashMap<u64, Entity>, players: HashMap<u8, Entity>,
    snap: Option<SnapR>, trees: Option<Vec<TreeR>>, sent: u64, recv: u64,
    /// guest: messages that arrived after a level change wait a frame, until the new level is built
    backlog: Vec<(String, Vec<u8>)>,
}
/// systems that change the world run only where the world lives: solo games and the host
pub fn authority(net: Res<Net>) -> bool { net.role != Role::Guest }
pub fn is_guest(net: &Net) -> bool { net.role == Role::Guest }

// ---------------------------------------------------------------- wire format
#[derive(Serialize, Deserialize, Clone)]
pub struct ThR { n: u32, k: u16, p: [f32; 3], q: [f32; 4], s: f32, #[serde(default)] f: u8, #[serde(default)] h: u8, #[serde(default)] c: f32, #[serde(default)] l: f32,
    #[serde(default)] o: u32, #[serde(default, skip_serializing_if = "Option::is_none")] nm: Option<String> }
#[derive(Serialize, Deserialize, Clone)]
pub struct EnR { id: u64, k: u16, p: [f32; 3], y: f32, f: u8, sp: f32, atk: f32, fl: f32, im: f32, hp: f32 }
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct PoseR { id: u8, p: [f32; 3], y: f32, pi: f32, v: [f32; 3], f: u8, ch: f32, #[serde(default, skip_serializing_if = "String::is_empty")] nm: String }
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct SnapR { th: Vec<ThR>, en: Vec<EnR>, pl: Vec<PoseR> }
#[derive(Serialize, Deserialize, Clone)]
pub struct TreeR { id: u32, sp: u16, x: f32, z: f32, sc: f32, r: f32, pr: f32, fa: Option<f32> }
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct ProgR { tw: f32, up: [u32; 5], ta: bool, qp: u32, dn: bool, cl: bool, vi: bool, #[serde(default)] qb: bool, #[serde(default)] qpd: bool }
#[derive(Serialize, Deserialize, Clone)]
pub struct VitR { hp: f32, fo: f32, mx: f32, al: bool, dt: f32, h: Option<u32>, e: f32, pk: Vec<Option<SavedStash>> }

#[derive(Serialize, Deserialize)]
enum Msg {
    // guest -> host
    Hello(String), Pose(PoseR), Act(ActK),
    // host -> guest
    Welcome { id: u8, loc: usize }, Level(usize), Snap(SnapR), Trees(Vec<TreeR>), Dam(Vec<[f32; 3]>, Vec<(String, f32, u32)>),
    Prog(ProgR), Vit(VitR), Hurt([f32; 3]), Fx(Vec<Echo>),
}

fn send(net: &mut Net, to: &str, reliable: bool, m: &Msg) { net.sent += bba_net::send(to, reliable, m) as u64; }
fn send_all(net: &mut Net, reliable: bool, m: &Msg) { net.sent += bba_net::send_to_all(net.peers.iter().map(|p| p.key.as_str()), reliable, m) as u64; }
fn status(net: &Net) {
    event("net", &json!({ "role": format!("{:?}", net.role), "id": net.my_id, "peers": net.peers.iter().map(|p| p.name.clone()).collect::<Vec<_>>(), "ok": net.role != Role::Guest || net.welcomed }).to_string());
}

/// a co-op world keeps running while the pause menu is open
fn online(net: Res<Net>, mut shell: ResMut<Shell>) {
    let on = net.role != Role::Solo;
    if shell.online != on { shell.online = on; }
}

pub struct NetPlugin;
impl Plugin for NetPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Net>()
            .add_systems(Update, ((commands, poll).chain(), online).before(LevelSet).before(PlayerSet))
            .add_systems(Update, (apply_trees, apply_snap, bba_net::smooth, puppets, hold_local, send_out, name_tags).chain().after(PlayerSet).after(crate::combat::CombatSet));
    }
}

#[allow(clippy::too_many_arguments)]
fn commands(mut ev: MessageReader<UiCmd>, mut net: ResMut<Net>, mut st: ResMut<crate::save::SaveSt>, bq: Query<&Beaver>) {
    for c in ev.read() {
        match c.cmd.as_str() {
            "host" => if net.role == Role::Solo && let Some(a) = JoinArg::parse(&c.arg) {
                if !bba_net::AVAILABLE { toast("co-op runs in the browser build.", false, 3000); }
                bba_net::open(&a.url, a.ice());
                net.role = Role::Host; net.my_id = 1; net.next_id = 2;
                net.name = a.name_or("host");
                set_forward(true);
                status(&net);
            },
            "join" => if net.role == Role::Solo && let Some(a) = JoinArg::parse(&c.arg) {
                bba_net::open(&a.url, a.ice());
                net.role = Role::Guest; net.name = a.name_or("beaver");
                st.started = false;
                status(&net);
            },
            "netstate" => {
                let me = bq.iter().find(|b| b.local);
                event("netstate", &json!({ "role": format!("{:?}", net.role), "id": net.my_id, "welcomed": net.welcomed, "peers": net.peers.len(),
                    "things": net.things.len(), "enemies": net.enemies.len(), "players": net.players.len(), "sent": net.sent, "recv": net.recv,
                    "held": me.and_then(|b| b.held).is_some(), "hp": me.map(|b| b.hp),
                    "others": bq.iter().filter(|b| !b.local).map(|b| json!({ "id": b.id, "name": b.name, "p": [b.pos.x, b.pos.y, b.pos.z] })).collect::<Vec<_>>() }).to_string());
            }
            _ => {}
        }
    }
}

fn spawn_remote(cmd: &mut Commands, kit: &mut Kit, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>, id: u8, name: &str, p: Vec3) -> Entity {
    let colors = [0x8b5a2b, 0x6b4a8a, 0x3a6ea5, 0x7a8a2a, 0xa0522d, 0x2a7a6a, 0x8a3a3a, 0x5a5a5a];
    let c = colors[id as usize % colors.len()];
    let e = cmd.spawn((Transform::from_translation(p), Visibility::default(), RigidBody::KinematicPositionBased,
        Collider::compound(vec![(Vec3::Y * 0.55, Quat::IDENTITY, Collider::ball(0.5))]), CollisionGroups::new(G_PLAYER, G_THING | G_ENEMY),
        Beaver::new(id, false, name, p), NetT { p, q: Quat::IDENTITY })).id();
    let m = cmd.spawn((Transform::default(), Visibility::Inherited, ChildOf(e))).id();
    let rig = spawn_model(cmd, kit, meshes, mats, m, &beaver(c, 0xd9b38c, 0x3d2a1e), false);
    cmd.entity(e).insert(Puppet { rig, model: m, step: 0.0, sw: 0.0, vel: Vec3::ZERO, tilt: Vec2::ZERO });
    e
}

/// another player's beaver body: legs step with its speed, it bobs, wags, looks up and down, and leans into
/// changes of speed through a lagging spring
#[derive(Component)]
pub struct Puppet { rig: Rig, model: Entity, step: f32, sw: f32, vel: Vec3, tilt: Vec2 }
fn puppets(time: Res<Time>, mut q: Query<(&Beaver, &mut Puppet)>, mut tfs: Query<&mut Transform, Without<Beaver>>) {
    let dt = time.delta_secs().clamp(1e-4, 0.1);
    let now = time.elapsed_secs();
    for (b, mut p) in &mut q {
        let spd = b.vel.xz().length();
        p.sw = lerp(p.sw, if b.moving && b.alive { 0.7 } else { 0.0 }, (dt * 8.0).min(1.0));
        p.step += dt * (4.0 + spd * 1.6);
        let acc = (b.vel - p.vel) / dt; p.vel = b.vel;
        let f = fwd(b.face); let r = Vec3::new(-f.z, 0.0, f.x);
        let tg = Vec2::new(clamp(acc.dot(f) * 0.012, -0.22, 0.22), clamp(acc.dot(r) * 0.01, -0.18, 0.18));
        p.tilt = p.tilt.lerp(tg, (dt * 6.0).min(1.0));
        let (step, sw, tilt) = (p.step, p.sw, p.tilt);
        if let Ok(mut tf) = tfs.get_mut(p.model) {
            tf.translation.y = (step * 2.0).sin().abs() * 0.08 * sw / 0.7 - if b.swim { 0.35 } else { 0.0 };
            tf.rotation = Quat::from_rotation_x(tilt.x) * Quat::from_rotation_z(tilt.y);
            tf.scale = if b.alive { Vec3::ONE } else { Vec3::new(1.2, 0.3, 1.2) };
        }
        let legs = p.rig.all("leg");
        for (i, l) in legs.into_iter().enumerate() {
            let ph = [0.0, PI, PI, 0.0][i % 4];
            if let Ok(mut tf) = tfs.get_mut(l) { tf.rotation = Quat::from_rotation_x((step + ph).sin() * sw); }
        }
        if let Some(t) = p.rig.get("tail") && let Ok(mut tf) = tfs.get_mut(t) {
            tf.rotation = Quat::from_euler(EulerRot::XYZ, -0.25 + (step * 2.0).sin() * 0.15 * sw, (now * 3.0).sin() * 0.15, 0.0);
        }
        if let Some(h) = p.rig.get("head") && let Ok(mut tf) = tfs.get_mut(h) { tf.rotation = Quat::from_rotation_x(clamp(b.pitch * 0.6, -0.5, 0.5)); }
    }
}

fn pose_of(b: &Beaver) -> PoseR {
    let f = u8::from(b.swim) | u8::from(b.diving) << 1 | u8::from(b.charging) << 2 | u8::from(b.moving) << 3 | u8::from(b.ground) << 4 | u8::from(b.sprint) << 5;
    PoseR { id: b.id, p: b.pos.into(), y: b.yaw, pi: b.pitch, v: b.vel.into(), f, ch: b.charge, nm: String::new() }
}
fn set_pose(b: &mut Beaver, p: &PoseR) {
    b.pos = Vec3::from(p.p); b.yaw = p.y; b.pitch = p.pi; b.vel = Vec3::from(p.v); b.vel_s = b.vel_s.lerp(b.vel, 0.5);
    b.swim = p.f & 1 != 0; b.diving = p.f & 2 != 0; b.charging = p.f & 4 != 0; b.moving = p.f & 8 != 0; b.ground = p.f & 16 != 0; b.sprint = p.f & 32 != 0; b.charge = p.ch;
    b.face = p.y;
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn poll(mut net: ResMut<Net>, mut cmd: Commands, mut kit: ResMut<Kit>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>,
    mut bq: Query<(Entity, &mut Beaver)>, mut nt: Query<&mut NetT>, mut acts: MessageWriter<Act>, mut load: MessageWriter<LoadLevel>,
    (mut dam, mut prog, things): (ResMut<Dam>, ResMut<Prog>, Query<(Entity, &Thing)>)) {
    if net.role == Role::Solo { return; }
    let (evs, fresh) = bba_net::poll();
    let mut msgs = std::mem::take(&mut net.backlog); msgs.extend(fresh);
    let host = net.role == Role::Host;
    for e in evs {
        match e {
            Ev::Joined(k) if host => {
                if net.peers.iter().any(|p| p.key == k) { continue; }
                let id = net.next_id; net.next_id = net.next_id.wrapping_add(1).max(2);
                let p = Vec3::new(SPOTS.spawn.x + id as f32 * 1.3, 0.0, SPOTS.spawn.z); let p = Vec3::new(p.x, terrain_h(p.x, p.z), p.z);
                let ent = spawn_remote(&mut cmd, &mut kit, &mut meshes, &mut mats, id, "friend", p);
                net.peers.push(PeerInfo { key: k.clone(), id, ent, name: "friend".into() });
                send(&mut net, &k, true, &Msg::Welcome { id, loc: loc_idx() });
                // the new guest needs everything: force the slow syncs out this frame
                net.last_dam.clear(); net.last_prog.clear(); net.tree_t = 0.0;
                status(&net);
            }
            Ev::Left(k) if host => {
                if let Some(i) = net.peers.iter().position(|p| p.key == k) {
                    let p = net.peers.remove(i);
                    cmd.entity(p.ent).despawn();
                    toast(&format!("<b>{}</b> left", p.name), false, 2500);
                    status(&net);
                }
            }
            Ev::Joined(k) => {
                if net.host_key.is_none() { net.host_key = Some(k.clone()); let n = net.name.clone(); send(&mut net, &k, true, &Msg::Hello(n)); }
            }
            Ev::Left(_) | Ev::Lost => {
                if host { continue; }
                if net.welcomed || net.host_key.is_some() { event("net", &json!({ "role": "Guest", "lost": true }).to_string()); net.role = Role::Solo; net.welcomed = false; return; }
            }
        }
    }
    let mut it = msgs.into_iter();
    while let Some((from, data)) = it.next() {
        net.recv += data.len() as u64;
        let Some(m) = bba_net::decode::<Msg>(&data) else { continue; };
        if host {
            let Some(pi) = net.peers.iter().position(|p| p.key == from) else { continue; };
            let ent = net.peers[pi].ent;
            match m {
                Msg::Hello(name) => {
                    let name = clean_name(&name);
                    net.peers[pi].name = name.clone();
                    if let Ok((_, mut b)) = bq.get_mut(ent) { b.name = name.clone(); }
                    toast(&format!("<b>{name}</b> joined the river"), false, 3000);
                    sfx("coin", 0.0);
                    status(&net);
                }
                Msg::Pose(p) => if let Ok((_, mut b)) = bq.get_mut(ent) {
                    if !b.alive { continue; }
                    set_pose(&mut b, &p);
                    if let Ok(mut t) = nt.get_mut(ent) { t.p = b.pos; t.q = Quat::from_rotation_y(b.face); }
                },
                Msg::Act(k) => { acts.write(Act { by: ent, k }); }
                _ => {}
            }
            continue;
        }
        // guest
        let me = bq.iter().find(|(_, b)| b.local).map(|(e, _)| e);
        match m {
            Msg::Welcome { id, loc } => {
                net.my_id = id; net.welcomed = true;
                if let Some(me) = me && let Ok((_, mut b)) = bq.get_mut(me) { b.id = id; }
                set_loc(loc); load.write(LoadLevel);
                net.things.clear(); net.enemies.clear();
                toast("joined! the host's river is yours too.", false, 3000);
                status(&net);
                net.backlog = it.collect(); return;
            }
            Msg::Level(loc) => { set_loc(loc); load.write(LoadLevel); net.things.clear(); net.enemies.clear(); net.trees = None; net.snap = None; net.backlog = it.collect(); return; }
            Msg::Snap(s) => net.snap = Some(s),
            Msg::Trees(t) => net.trees = Some(t),
            Msg::Dam(p, d) => {
                for (i, c) in p.iter().take(crate::dam::NCOL).enumerate() { dam.cols[i] = crate::dam::Col { twigs: c[0], mud: c[1], q: c[2] }; }
                if dam.decor.len() != d.len() {
                    for x in dam.decor.drain(..) { if let Some(e) = x.ent { cmd.entity(e).despawn(); } }
                    for (n, r, c) in d { dam.add_decor(n, r, c); }
                }
                dam.dirty = true;
            }
            Msg::Prog(p) => {
                prog.coins = p.tw; prog.up = p.up; prog.quest.talked = p.ta; prog.quest.prog = p.qp; prog.quest.done = p.dn; prog.quest.beat = p.qb; prog.quest.paid = p.qpd; prog.cleared = p.cl; prog.victory = p.vi;
            }
            Msg::Vit(v) => if let Some(me) = me && let Ok((_, mut b)) = bq.get_mut(me) {
                let was = b.alive;
                b.hp = v.hp; b.food = v.fo; b.max_hp = v.mx; b.alive = v.al; b.dead_t = v.dt; b.eat_p = v.e;
                b.held = v.h.and_then(|n| net.things.get(&n).copied()).filter(|e| things.contains(*e));
                if b.held.is_none() { b.charging = false; }
                b.pockets = v.pk.iter().map(|s| s.as_ref().and_then(crate::save::de)).collect();
                if !was && v.al {
                    // respawned on the host: come back at the spawn point
                    let x = SPOTS.spawn.x + rand(-1.5, 1.5); let z = SPOTS.spawn.z + rand(-1.5, 1.5);
                    b.pos = Vec3::new(x, terrain_h(x, z), z); b.vy = 0.0; b.kv = Vec3::ZERO;
                }
            },
            Msg::Hurt(k) => if let Some(me) = me && let Ok((_, mut b)) = bq.get_mut(me) { b.kv += Vec3::from(k); b.hurt_k = 1.0; sfx_me("hurt", 0.0); },
            Msg::Fx(list) => for f in list { play_echo(f); },
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- guest: draw what the host sent
#[allow(clippy::too_many_arguments)]
fn apply_trees(mut net: ResMut<Net>, mut cmd: Commands, mut kit: ResMut<Kit>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>, mut q: Query<(Entity, &mut Tree)>) {
    let Some(list) = net.trees.take() else { return; };
    let first = q.is_empty();
    let mut seen = std::collections::HashSet::new();
    for r in &list {
        seen.insert(r.id);
        if let Some((_, mut t)) = q.iter_mut().find(|(_, t)| t.id == r.id) {
            if r.pr > t.prog + 0.01 { t.shake = 0.15; }
            t.prog = r.pr;
            if let Some(dir) = r.fa && t.falling.is_none() { t.falling = Some((0.0, dir)); }
        } else if let Some(d) = SP.get(r.sp as usize) {
            let e = place_tree(&mut cmd, &mut kit, &mut meshes, &mut mats, r.id, d.key, r.x, r.z, r.sc, r.r, r.pr, !first);
            if let Some(dir) = r.fa { let _ = (e, dir); }
        }
    }
    for (e, t) in &q { if t.falling.is_none() && !seen.contains(&t.id) { cmd.entity(e).despawn(); } }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn apply_snap(mut net: ResMut<Net>, geo: Res<Geo>, mut spn: Spawner, mut things: Query<(&mut Thing, &mut NetT)>,
    mut enemies: Query<(&mut Enemy, &mut NetT), Without<Thing>>, mut bq: Query<(Entity, &mut Beaver)>, mut nt: Query<&mut NetT, (Without<Thing>, Without<Enemy>)>) {
    if net.role != Role::Guest { return; }
    let Some(s) = net.snap.take() else { return; };
    let now = geo.time;
    let me = bq.iter().find(|(_, b)| b.local).map(|(e, _)| e);
    // players (everyone but me)
    let mut alive_p = vec![];
    for p in &s.pl {
        if p.id == net.my_id { continue; }
        alive_p.push(p.id);
        let e = match net.players.get(&p.id).copied().filter(|e| bq.contains(*e)) {
            Some(e) => e,
            None => { let e = spawn_remote(&mut spn.cmd, &mut spn.kit, &mut spn.meshes, &mut spn.mats, p.id, "friend", Vec3::from(p.p)); net.players.insert(p.id, e); continue; }
        };
        if let Ok((_, mut b)) = bq.get_mut(e) { set_pose(&mut b, p); if !p.nm.is_empty() && b.name != p.nm { b.name = p.nm.clone(); } }
        if let Ok(mut t) = nt.get_mut(e) { t.p = Vec3::from(p.p); t.q = Quat::from_rotation_y(p.y); }
    }
    let gone: Vec<u8> = net.players.keys().filter(|k| !alive_p.contains(k)).copied().collect();
    for k in gone { if let Some(e) = net.players.remove(&k) && bq.contains(e) { spn.cmd.entity(e).despawn(); } }
    let holder = |id: u8, net: &Net| -> Option<Entity> { if id == 0 { None } else if id == net.my_id { me } else { net.players.get(&id).copied() } };
    // things
    let mut keep = std::collections::HashSet::new();
    for r in &s.th {
        keep.insert(r.n);
        let p = Vec3::from(r.p); let q = Quat::from_array(r.q);
        let h = holder(r.h, &net);
        if let Some(e) = net.things.get(&r.n).copied() && let Ok((mut t, mut tg)) = things.get_mut(e) {
            tg.p = p; tg.q = q; t.alive = r.f & 1 != 0; t.held_by = h; t.cook = r.c;
            continue;
        }
        let Some(d) = SP.get(r.k as usize) else { continue; };
        spn.seq.0 = r.n.wrapping_sub(1);
        let e = spn.thing(now, d.key, p, SpawnOpts { size: Some(r.s), alive: Some(r.f & 1 != 0), golden: r.f & 2 != 0, drip: r.f & 4 != 0, cook: r.c, len_mul: r.l,
            color: r.o, name: r.nm.clone(), held_by: h, ..default() });
        spn.cmd.entity(e).insert((RigidBody::KinematicPositionBased, NetT { p, q }, Transform::from_translation(p).with_rotation(q)));
        net.things.insert(r.n, e);
    }
    let drop: Vec<u32> = net.things.keys().filter(|k| !keep.contains(k)).copied().collect();
    for k in drop { if let Some(e) = net.things.remove(&k) && things.contains(e) { spn.cmd.entity(e).despawn(); } }
    // enemies
    let mut keep_e = std::collections::HashSet::new();
    for r in &s.en {
        keep_e.insert(r.id);
        let p = Vec3::from(r.p);
        if let Some(e) = net.enemies.get(&r.id).copied() && let Ok((mut en, mut tg)) = enemies.get_mut(e) {
            en.pos = p; en.yaw = r.y; en.moving = r.f & 1 != 0; en.charging = if r.f & 2 != 0 { 0.5 } else { 0.0 }; en.phase = if r.f & 4 != 0 { 2 } else { 1 };
            en.spd = r.sp; en.atk = r.atk; en.flash = r.fl; en.immortal = r.im; en.hp = r.hp;
            tg.p = p; tg.q = Quat::from_rotation_y(r.y);
            continue;
        }
        let Some(c) = ETYPES.get(r.k as usize) else { continue; };
        let e = crate::combat::spawn_enemy(&mut spn, &geo, c.key, p);
        spn.cmd.entity(e).insert(NetT { p, q: Quat::from_rotation_y(r.y) });
        net.enemies.insert(r.id, e);
    }
    let drop: Vec<u64> = net.enemies.keys().filter(|k| !keep_e.contains(k)).copied().collect();
    for k in drop { if let Some(e) = net.enemies.remove(&k) && let Ok((en, _)) = enemies.get(e) { bba_juice::burst(en.center(), 0xffffff, 10, 5.0, 0.15); spn.cmd.entity(e).despawn(); } }
}

/// glide network-driven things toward where the host says they are
/// a guest's own held thing follows its paws right away instead of waiting for the host
fn hold_local(net: Res<Net>, geo: Res<Geo>, bq: Query<&Beaver>, mut q: Query<(&Thing, &mut Transform, &mut NetT)>) {
    if net.role != Role::Guest { return; }
    let Some(b) = bq.iter().find(|b| b.local) else { return; };
    let Some(h) = b.held else { return; };
    if let Ok((t, mut tf, mut tg)) = q.get_mut(h) { let p = hold_point(b, t, &geo); let r = hold_quat(b, t); tf.translation = p; tf.rotation = r; tg.p = p; tg.q = r; }
}

/// floating names over the other players (bba-ui draws them)
fn name_tags(net: Res<Net>, q: Query<(&Beaver, &Transform)>, mut had: Local<bool>) {
    if net.role == Role::Solo { return; }
    let list: Vec<_> = q.iter().filter(|(b, _)| !b.local && b.alive).map(|(b, t)| (b.name.clone(), t.translation + Vec3::Y * 1.7)).collect();
    if list.is_empty() && !*had { return; }
    *had = !list.is_empty();
    tags(&list);
}

// ---------------------------------------------------------------- sending
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn send_out(time: Res<Time>, mut net: ResMut<Net>, mut acts: MessageReader<Act>, mut loads: MessageReader<LoadLevel>, bq: Query<(Entity, &Beaver)>,
    things: Query<(Entity, &Thing, &Transform)>, enemies: Query<(Entity, &Enemy)>, trees: Query<&Tree>, (dam, prog): (Res<Dam>, Res<Prog>)) {
    let dt = time.delta_secs();
    match net.role {
        Role::Solo => { acts.clear(); loads.clear(); }
        Role::Guest => {
            loads.clear();
            let Some(hk) = net.host_key.clone() else { acts.clear(); return; };
            let me = bq.iter().find(|(_, b)| b.local);
            for a in acts.read() { if Some(a.by) == me.map(|m| m.0) { send(&mut net, &hk, true, &Msg::Act(a.k)); } }
            net.pose_t -= dt;
            if net.pose_t <= 0.0 && net.welcomed && let Some((_, b)) = me { net.pose_t = 0.05; let mut p = pose_of(b); p.id = net.my_id; send(&mut net, &hk, false, &Msg::Pose(p)); }
        }
        Role::Host => {
            acts.clear();
            if loads.read().count() > 0 { let l = loc_idx(); send_all(&mut net, true, &Msg::Level(l)); net.tree_t = 0.3; net.last_dam.clear(); }
            // sounds, toasts, particles: to every guest except the one whose action caused them
            let fx = take_forward();
            if !fx.is_empty() {
                let peers: Vec<(String, u8)> = net.peers.iter().map(|p| (p.key.clone(), p.id)).collect();
                for (k, id) in peers {
                    let list: Vec<Echo> = fx.iter().filter(|(a, _)| *a != id).map(|(_, f)| f.clone()).collect();
                    if !list.is_empty() { send(&mut net, &k, true, &Msg::Fx(list)); }
                }
            }
            for (id, f) in take_personal() { if let Some(k) = net.peers.iter().find(|p| p.id == id).map(|p| p.key.clone()) { send(&mut net, &k, true, &Msg::Fx(vec![f])); } }
            let hurts: Vec<(u8, Vec3)> = REMOTE_HURTS.with(|h| std::mem::take(&mut *h.borrow_mut()));
            for (id, k) in hurts { if let Some(pk) = net.peers.iter().find(|p| p.id == id).map(|p| p.key.clone()) { send(&mut net, &pk, true, &Msg::Hurt(k.into())); } }
            if net.peers.is_empty() { return; }
            let pid = |e: Option<Entity>| -> u8 { e.and_then(|e| bq.get(e).ok()).map(|(_, b)| if b.local { 1 } else { b.id }).unwrap_or(0) };
            // snapshots
            net.snap_t -= dt;
            if net.snap_t <= 0.0 {
                net.snap_t = 1.0 / 15.0;
                let th: Vec<ThR> = things.iter().map(|(_, t, tf)| ThR {
                    n: t.nid, k: sp_idx(t.key), p: tf.translation.into(), q: tf.rotation.to_array(), s: t.size,
                    f: u8::from(t.alive) | u8::from(t.golden) << 1 | u8::from(t.drip) << 2, h: pid(t.held_by), c: t.cook, l: if t.len > 0.0 { t.len / 2.4 } else { 0.0 }, o: t.color_o, nm: t.name_o.clone(),
                }).collect();
                let en: Vec<EnR> = enemies.iter().filter(|(_, e)| !e.dead).map(|(ee, e)| EnR {
                    id: ee.to_bits(), k: ETYPES.iter().position(|x| x.key == e.c.key).unwrap_or(0) as u16, p: e.pos.into(), y: e.yaw,
                    f: u8::from(e.moving) | u8::from(e.charging > 0.0) << 1 | u8::from(e.phase == 2) << 2, sp: e.spd, atk: e.atk, fl: e.flash, im: e.immortal, hp: e.hp,
                }).collect();
                let pl: Vec<PoseR> = bq.iter().map(|(_, b)| { let mut p = pose_of(b); if b.local { p.id = 1; p.nm = net.name.clone(); } else { p.nm = b.name.clone(); } p }).collect();
                send_all(&mut net, false, &Msg::Snap(SnapR { th, en, pl }));
            }
            net.tree_t -= dt;
            if net.tree_t <= 0.0 {
                net.tree_t = 0.5;
                let list: Vec<TreeR> = trees.iter().map(|t| TreeR { id: t.id, sp: sp_idx(t.sp), x: t.pos.x, z: t.pos.z, sc: t.sc, r: t.rot, pr: t.prog, fa: t.falling.map(|f| f.1) }).collect();
                send_all(&mut net, true, &Msg::Trees(list));
            }
            let dsig = format!("{}:{:?}", dam.decor.len(), dam.cols.iter().map(|c| ((c.twigs * 4.0).round() as i32, (c.mud * 4.0).round() as i32)).collect::<Vec<_>>());
            if dsig != net.last_dam {
                net.last_dam = dsig;
                let m = Msg::Dam(dam.cols.iter().map(|c| [c.twigs, c.mud, c.q]).collect(), dam.decor.iter().map(|d| (d.name.clone(), d.rating, d.color)).collect());
                send_all(&mut net, true, &m);
            }
            let pr = ProgR { tw: prog.coins, up: prog.up, ta: prog.quest.talked, qp: prog.quest.prog, dn: prog.quest.done, cl: prog.cleared, vi: prog.victory, qb: prog.quest.beat, qpd: prog.quest.paid };
            let ps = serde_json::to_string(&pr).unwrap_or_default();
            if ps != net.last_prog { net.last_prog = ps; send_all(&mut net, true, &Msg::Prog(pr)); }
            net.vit_t -= dt;
            if net.vit_t <= 0.0 {
                net.vit_t = 0.1;
                let peers: Vec<(String, Entity)> = net.peers.iter().map(|p| (p.key.clone(), p.ent)).collect();
                for (k, e) in peers {
                    let Ok((_, b)) = bq.get(e) else { continue; };
                    let v = VitR { hp: b.hp, fo: b.food, mx: b.max_hp, al: b.alive, dt: b.dead_t, h: b.held.and_then(|h| things.get(h).ok()).map(|(_, t, _)| t.nid), e: b.eat_p,
                        pk: b.pockets.iter().map(|s| s.as_ref().map(crate::save::ser)).collect() };
                    send(&mut net, &k, false, &Msg::Vit(v));
                }
            }
            net.ui_t -= dt;
        }
    }
}
