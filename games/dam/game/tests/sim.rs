//! DAM's gameplay, headless: no window, no GPU, 60 frames a second as fast as the CPU goes. Each test plays a few
//! seconds of the real game (title screen included) and checks the outcome; the invariants (`invariants.rs`) are
//! checked on every frame too. `cargo test -p dam --features dyn --profile fast`.
use bba_app::sim::Sim;
use bba_app::tape::{RecordPlugin, Tape};
use bba_web::{Screen, Shell};
use bevy::prelude::*;
use dam::cmd::GameCmd;
use dam::combat::Enemy;
use dam::player::{Beaver, keys};
use dam::things::Thing;
use dam::world::Geo;

fn app() -> App {
    let mut app = dam::arcade().headless();
    dam::game(&mut app);
    app
}

/// through the title screen the way a player goes (Play, then the mouse is captured): on the first river
fn enter(s: &mut Sim) {
    s.secs(1.0);
    s.command("press", "play");
    s.frames(2);
    s.command("lock", "1");
    s.secs(0.5);
}
fn play() -> Sim { let mut s = Sim::new(app()); enter(&mut s); s }

fn me<T>(s: &mut Sim, f: impl Fn(&Beaver) -> T) -> T {
    let w = s.world();
    let mut q = w.query::<&Beaver>();
    q.iter(w).find(|b| b.local).map(f).expect("the local beaver")
}
/// what the tests need to know about a thing
#[derive(Clone, Copy, Debug, PartialEq)]
struct T { e: Entity, key: &'static str, nid: u32, worth: f32, held: bool }
fn things(s: &mut Sim) -> Vec<T> {
    let w = s.world();
    let mut q = w.query::<(Entity, &Thing)>();
    q.iter(w).map(|(e, t)| T { e, key: t.key, nid: t.nid, worth: t.worth, held: t.held_by.is_some() }).collect()
}
fn pos(s: &mut Sim, e: Entity) -> Vec3 { s.world().get::<Transform>(e).map_or(Vec3::NAN, |t| t.translation) }
fn hp_of_enemies(s: &mut Sim) -> f32 {
    let w = s.world();
    let mut q = w.query::<&Enemy>();
    q.iter(w).filter(|e| !e.dead).map(|e| e.hp).sum()
}
fn enemy_at(s: &mut Sim) -> Option<Vec3> {
    let w = s.world();
    let mut q = w.query::<&Enemy>();
    q.iter(w).find(|e| !e.dead).map(|e| e.pos)
}
/// look at a point, from where the beaver's eyes are
fn aim(s: &mut Sim, at: Vec3) {
    let eye = me(s, |b| b.pos) + Vec3::Y * dam::player::EYE;
    let d = at - eye;
    s.command("aim", &format!("{} {}", d.x.atan2(d.z), -d.y.atan2(d.xz().length())));
    s.frames(2);
}
fn held(s: &mut Sim) -> Option<T> {
    let h = me(s, |b| b.held)?;
    things(s).into_iter().find(|t| t.e == h)
}
/// the loose `key` nearest the beaver
fn nearest(s: &mut Sim, key: &str) -> Entity {
    let p = me(s, |b| b.pos);
    let mut loose: Vec<(f32, Entity)> = things(s).into_iter().filter(|t| t.key == key && !t.held).map(|t| (pos(s, t.e).distance(p), t.e)).collect();
    loose.sort_by(|a, b| a.0.total_cmp(&b.0));
    loose.first().unwrap_or_else(|| panic!("no loose {key}")).1
}
/// throw away what's held, put a fresh `key` in front of the beaver, look at it, grab it
/// (sent as page commands, the way the browser tests do it, so a recording catches them too)
fn hold_new(s: &mut Sim, key: &'static str) {
    // behind the beaver (the targets stand in front): a rocket would hit the old weapon lying on the ground
    if held(s).is_some() { s.command("aim", &format!("{} -0.4", std::f32::consts::PI)); s.hold(keys::THROW.keys[0], 0.6); s.secs(0.5); }
    let p = me(s, |b| b.pos);
    s.command("spawn", &format!("{key} {} {} {}", p.x, p.y + 0.6, p.z + 1.2));
    s.secs(0.8);
    let e = nearest(s, key);
    let at = pos(s, e);
    aim(s, at);
    s.tap(keys::GRAB.keys[0]);
    s.secs(0.5);
    assert_eq!(held(s).map(|t| t.key), Some(key), "grabbing a {key}");
}
/// one enemy (and only one) `dx`, `dz` from the beaver, standing still
fn foe_at(s: &mut Sim, dx: f32, dz: f32, key: &str) {
    s.command("hurtall", "99999");
    s.secs(0.8);
    let p = me(s, |b| b.pos);
    s.command("enemy", &format!("{key} {} {}", p.x + dx, p.z + dz));
    s.frames(1);
    s.command("freeze", "0");
    s.secs(0.4);
}

#[test]
fn boots_into_play_and_walks() {
    let mut s = play();
    assert_eq!(*s.res::<State<Screen>>().get(), Screen::Play);
    assert!(s.res::<Shell>().want_capture && s.res::<Shell>().locked);
    let trees = { let w = s.world(); w.query::<&dam::world::Tree>().iter(w).count() };
    assert!(trees > 30, "level built: {trees} trees");
    let (p0, ground) = me(&mut s, |b| (b.pos, b.ground));
    let gy = s.res::<Geo>().ground_at(p0.x, p0.z);
    assert!(ground && (p0.y - gy).abs() < 0.05, "standing on the terrain: {p0} vs ground {gy}");
    s.hold(keys::FORWARD.keys[0], 0.6);
    let p1 = me(&mut s, |b| b.pos);
    assert!((p1 - p0).xz().length() > 1.5, "walked {:.2} m", (p1 - p0).xz().length());
    s.press(keys::JUMP.keys[0]);
    s.frames(8);
    s.release(keys::JUMP.keys[0]);
    let (y, g) = me(&mut s, |b| (b.pos.y, b.ground));
    assert!(!g && y > s.res::<Geo>().ground_at(p1.x, p1.z) + 0.2, "jumping");
}

#[test]
fn the_pond_follows_the_lowest_column() {
    let mut s = play();
    let target = |s: &mut Sim| s.res::<Geo>().water_up_target;
    assert!((target(&mut s) - -1.0).abs() < 0.03, "the starting sill holds the river at its line: {}", target(&mut s));
    s.send(GameCmd::DamAll { twigs: 4.0, mud: 4.0 });
    s.secs(0.6);
    let even = (-1.8 + 4.0 * 0.3 + 4.0 * 0.22 - 0.05_f32).min(0.35);
    assert!((target(&mut s) - even).abs() < 0.03, "an even sealed dam raises the pond: {} vs {even}", target(&mut s));
    s.send(GameCmd::DamCol { i: 5, twigs: 1.0, mud: 1.0, q: 1.0 });
    s.secs(0.6);
    assert!((target(&mut s) - -1.0).abs() < 0.03, "one low column drains it: {}", target(&mut s));
    s.send(GameCmd::DamCol { i: 5, twigs: 3.0, mud: 3.0, q: 1.0 });
    s.secs(0.6);
    let patched = -1.8 + 3.0 * 0.3 + 3.0 * 0.22 - 0.05;
    assert!((target(&mut s) - patched).abs() < 0.03, "a part-way patch: the pond sits at the patch: {} vs {patched}", target(&mut s));
}

#[test]
fn loose_twigs_silt_up_and_bare_mud_erodes() {
    let mut s = play();
    let col = |s: &mut Sim, i: usize| s.res::<dam::dam::Dam>().cols[i];
    s.command("damall", "4 4");
    s.command("damcol", "5 5 0");
    s.secs(12.0);
    let c = col(&mut s, 5);
    assert!(c.mud > 0.2 && c.twigs < 5.0, "silt: loose twigs pack into mud: {c:?}");
    s.command("damcol", "7 0 8");
    s.secs(4.0);
    assert!(col(&mut s, 7).mud < 7.9, "mud with nothing holding it erodes: {:?}", col(&mut s, 7));
}

#[test]
fn chewing_a_log_makes_twig_bundles() {
    let mut s = play();
    s.command("tp", "-30 g 30");
    s.secs(0.5);
    hold_new(&mut s, "oak");
    let twigs = |s: &mut Sim| things(s).into_iter().filter(|t| t.key == "twigs").count();
    let before = twigs(&mut s);
    s.press(keys::ACT.keys[0]);
    for _ in 0..12 { s.secs(0.5); if held(&mut s).is_none() { break; } }
    s.release(keys::ACT.keys[0]);
    s.secs(0.5);
    assert!(held(&mut s).is_none() && twigs(&mut s) >= before + 3, "the log bursts into bundles: {before} -> {}", twigs(&mut s));
}

#[test]
fn rocks_stack_and_throw_one_at_a_time() {
    let mut s = play();
    s.send(GameCmd::Tp { x: -22.0, y: None, z: 38.0 });
    s.secs(0.5);
    hold_new(&mut s, "rock");
    let p = me(&mut s, |b| b.pos);
    s.command("spawn", &format!("rock {} {} {}", p.x + 0.8, p.y + 0.6, p.z + 1.2));
    s.secs(0.8);
    let loose = nearest(&mut s, "rock");
    let at = pos(&mut s, loose);
    aim(&mut s, at);
    s.tap(keys::GRAB.keys[0]);
    s.secs(0.5);
    assert_eq!(held(&mut s).map(|t| t.worth), Some(2.0), "picking up a rock while holding rocks stacks them");
    s.tap(keys::ACT.keys[0]);
    s.secs(0.25);
    assert_eq!(held(&mut s).map(|t| t.worth), Some(1.0), "one click throws one");
}

#[test]
fn every_weapon_hits() {
    let mut s = play();
    s.send(GameCmd::Tp { x: -30.0, y: None, z: 30.0 });
    s.secs(0.5);
    // the tail slam: behind hurts, in front doesn't
    s.send(GameCmd::Aim { yaw: 0.0, pitch: 0.1 });
    foe_at(&mut s, 0.0, -2.0, "wolf");
    let h0 = hp_of_enemies(&mut s);
    s.tap(keys::ACT.keys[0]);
    s.secs(0.6);
    assert!(hp_of_enemies(&mut s) < h0 - 10.0, "the tail slam hits what's behind");
    foe_at(&mut s, 0.0, 2.0, "wolf");
    s.send(GameCmd::Aim { yaw: 0.0, pitch: 0.1 });
    s.frames(2);
    let h0 = hp_of_enemies(&mut s);
    s.tap(keys::ACT.keys[0]);
    s.secs(0.6);
    assert!((hp_of_enemies(&mut s) - h0).abs() < 1.0, "the tail slam misses what's in front");
    let mut misses = vec![];
    for (key, dx, dz, hold) in [("stick", -1.8, 0.5, 0.08), ("flail", 0.0, -3.2, 0.08), ("spear", 0.0, 2.8, 0.08), ("sling", 0.0, 9.0, 0.08),
        ("gun", 0.0, 9.0, 0.08), ("ak", 0.0, 9.0, 0.7), ("bazooka", 0.0, 10.0, 0.08), ("laser", 0.0, 12.0, 0.7)] {
        // the last target is dead before the next weapon is picked up
        s.command("hurtall", "99999");
        s.secs(0.8);
        hold_new(&mut s, key);
        foe_at(&mut s, dx, dz, "coyote");
        let e = enemy_at(&mut s).expect("the target");
        aim(&mut s, e + Vec3::Y * 0.9);
        let h0 = hp_of_enemies(&mut s);
        s.hold(keys::ACT.keys[0], hold);
        s.secs(0.7);
        let dmg = h0 - hp_of_enemies(&mut s);
        if dmg < 5.0 { let me_at = me(&mut s, |b| b.pos); misses.push(format!("{key}: {dmg:.0} damage, beaver at {me_at}, target at {e}")); }
    }
    assert!(misses.is_empty(), "missed: {misses:?}");
}

#[test]
fn pausing_stops_a_solo_world() {
    let mut s = play();
    s.command("pause", "1");
    s.frames(3);
    assert_eq!(*s.res::<State<Screen>>().get(), Screen::Paused);
    let t0 = s.res::<Geo>().time;
    s.secs(1.0);
    assert!((s.res::<Geo>().time - t0).abs() < 1e-4, "the world clock stands still while paused");
    s.command("pause", "0");
    s.frames(3);
    assert_eq!(*s.res::<State<Screen>>().get(), Screen::Play);
    s.command("lock", "1");
    let t1 = s.res::<Geo>().time;
    s.secs(1.0);
    assert!(s.res::<Geo>().time - t1 > 0.9, "and runs again after Resume");
}

#[test]
fn a_replay_lands_on_the_same_state() {
    // record a bit of play: walk, turn, jump, throw a boot
    let mut a = app();
    a.add_plugins(RecordPlugin { game: "dam".into(), path: None });
    let mut s = Sim::new(a);
    enter(&mut s);
    s.hold(keys::FORWARD.keys[0], 0.4);
    s.mouse_move(Vec2::new(120.0, -20.0));
    s.frames(2);
    s.tap(keys::JUMP.keys[0]);
    hold_new(&mut s, "boot");
    s.hold(keys::THROW.keys[0], 0.5);
    s.secs(1.5);
    let end = (me(&mut s, |b| (b.pos, b.yaw, b.pitch)), things(&mut s).into_iter().map(|t| (t.key, t.nid)).collect::<Vec<_>>());
    let boot = things(&mut s).into_iter().find(|t| t.key == "boot").expect("the boot").e;
    let boot_at = pos(&mut s, boot);
    let tape: Tape = s.res::<Tape>().clone();
    let frames = s.frame_no();
    drop(s);
    assert_eq!(tape.frames.len() as u64, frames, "one tape entry per frame");
    let json = tape.to_json();
    // BBA_TAPE_OUT=<file>: keep the recording, to step through it with `node tools/brp.mjs replay <file>`
    if let Ok(p) = std::env::var("BBA_TAPE_OUT") { std::fs::write(&p, &json).expect("writing the tape"); }
    let tape = Tape::from_json(&json).expect("the tape reads back");
    let mut r = Sim::replay(app(), tape, None);
    assert_eq!(r.frame_no(), frames);
    let again = (me(&mut r, |b| (b.pos, b.yaw, b.pitch)), things(&mut r).into_iter().map(|t| (t.key, t.nid)).collect::<Vec<_>>());
    assert_eq!(end, again, "same beaver, same things");
    let boot2 = things(&mut r).into_iter().find(|t| t.key == "boot").expect("the boot").e;
    assert!(pos(&mut r, boot2).distance(boot_at) < 1e-3, "the thrown boot lands in the same spot: {} vs {}", pos(&mut r, boot2), boot_at);
}

#[test]
fn input_codes_round_trip() {
    for c in keys::ALL {
        for i in c.keys { assert_eq!(bba_input::parse_input(&bba_input::input_code(*i)), Some(*i), "{}", c.id); }
    }
}
