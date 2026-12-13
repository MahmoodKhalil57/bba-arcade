//! Test hooks driven from the page (`DAM.cmd(...)` -> ui_command): teleport, aim, spawn, fell, and a state dump
//! sent back with `bba_web::event("state", json)` (the page keeps it in `BBATEST.EV.state`). Used by the automated browser tests.
use bba_web::*;
use crate::dam::Dam;
use crate::data::*;
use crate::models::Kit;
use crate::player::Beaver;
use crate::things::*;
use crate::world::*;
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

pub struct DebugPlugin;
impl Plugin for DebugPlugin {
    fn build(&self, app: &mut App) { app.add_systems(Update, run.after(crate::player::PlayerSet)); }
}

fn f(a: &[&str], i: usize) -> f32 { a.get(i).and_then(|s| s.parse().ok()).unwrap_or(0.0) }

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn run(
    mut ev: MessageReader<UiCmd>, mut bq: Query<&mut Beaver>, mut things: Query<(Entity, &Thing, &Transform, &Velocity)>, mut trees: Query<&mut Tree>,
    mut dam: ResMut<Dam>, geo: Res<Geo>, mut cmd: Commands, mut kit: ResMut<Kit>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>, mut seq: ResMut<ThingSeq>,
    diag: Res<Time>, look: Res<crate::player::LookAt>,
    (mut prog, mut gull_t, npcs, peds, wheel, gulls, (bushes, muds)): (ResMut<crate::econ::Prog>, ResMut<crate::econ::GullT>, Query<&crate::econ::NpcC>, Query<&crate::econ::Pedestal>,
        Res<crate::econ::WheelSt>, Query<&crate::econ::Gull>, (Query<&crate::econ::Bush>, Query<(&crate::econ::MudPatch, &Transform)>)),
) {
    for c in ev.read() {
        let a: Vec<&str> = c.arg.split_whitespace().collect();
        match c.cmd.as_str() {
            "tp" => for mut b in &mut bq { if b.local { b.pos = Vec3::new(f(&a, 0), f(&a, 1), f(&a, 2)); if a.len() < 2 || a[1] == "g" { b.pos.y = geo.ground_at(b.pos.x, b.pos.z); } b.vy = 0.0; } },
            "hurtme" => for mut b in &mut bq { if b.local { b.hp = (b.hp - f(&a, 0)).max(1.0); } },
            "aim" => for mut b in &mut bq { if b.local { b.yaw = f(&a, 0); b.pitch = f(&a, 1); } },
            "spawn" => if let Some(k) = a.first() && let Some(d) = SP.iter().find(|s| s.key == *k) {
                let p = Vec3::new(f(&a, 1), f(&a, 2), f(&a, 3));
                spawn_thing(&mut cmd, &mut kit, &mut meshes, &mut mats, &mut seq, geo.time, d.key, p, SpawnOpts { alive: a.get(4).map(|s| *s == "1"), ..default() });
            },
            "fell" => {
                // fell the tree nearest the player, toward the player's view direction
                let Some(b) = bq.iter().find(|b| b.local) else { continue; };
                let mut best: Option<Mut<Tree>> = None; let mut bd = 1e9;
                for t in &mut trees { let d = (t.pos - b.pos).xz().length(); if t.falling.is_none() && d < bd { bd = d; best = Some(t); } }
                if let Some(mut t) = best { t.prog = 1.0; t.falling = Some((0.0, f(&a, 0))); }
            }
            "push" => for (_, _, _, v) in &mut things { let _ = v; },
            "coins" | "twigs" => prog.coins = f(&a, 0),
            "up" => if let Some(i) = ["cheeks", "teeth", "fur", "power", "clover"].iter().position(|k| Some(k) == a.first()) { prog.up[i] = f(&a, 1) as u32; },
            "gull" => gull_t.0 = 0.0,
            // damcol i twigs mud [q]: set one dam column; damall twigs mud: every column
            "damcol" => { let i = (f(&a, 0) as usize).min(crate::dam::NCOL - 1); let q = if a.len() > 3 { f(&a, 3) } else { 1.0 }; dam.cols[i] = crate::dam::Col { twigs: f(&a, 1), mud: f(&a, 2), q: f(&a, 1) * q }; dam.dirty = true; }
            "damall" => { for c in dam.cols.iter_mut() { *c = crate::dam::Col { twigs: f(&a, 0), mud: f(&a, 1), q: f(&a, 0) }; } dam.dirty = true; }
            // toss key x y z vx vy vz [drip]: spawn something already flying (counts as thrown)
            "toss" => if let Some(k) = a.first() && let Some(d) = SP.iter().find(|s| s.key == *k) {
                let p = Vec3::new(f(&a, 1), f(&a, 2), f(&a, 3));
                let e = spawn_thing(&mut cmd, &mut kit, &mut meshes, &mut mats, &mut seq, geo.time, d.key, p,
                    SpawnOpts { alive: Some(false), vel: Vec3::new(f(&a, 4), f(&a, 5), f(&a, 6)), drip: a.get(7) == Some(&"drip"), ..default() });
                cmd.entity(e).insert(crate::econ::Tossed);
            },
            "state" => {
                let b = bq.iter().find(|b| b.local);
                let list: Vec<_> = things.iter().map(|(e, t, tf, v)| serde_json::json!({
                    "e": e.to_bits(), "key": t.key, "p": [tf.translation.x, tf.translation.y, tf.translation.z], "v": [v.linear.x, v.linear.y, v.linear.z],
                    "held": t.held_by.is_some(), "alive": t.alive, "drip": t.drip, "cook": t.cook, "mult": t.mult, "worth": thing_worth(t), "pond": t.pond, "hp": t.hp, "water": t.in_water, "r": t.r,
                    "lk": b.map(|b| { let to = tf.translation - b.eye(); let dp = (tf.translation - b.pos).xz().length(); let ang = to.normalize_or_zero().dot(b.look_dir()).clamp(-1.0, 1.0).acos(); [dp, ang, 0.2 + (t.r + 0.3).atan2(to.length())] }) })).collect();
                let tr: Vec<_> = trees.iter().map(|t| serde_json::json!({ "sp": t.sp, "p": [t.pos.x, t.pos.z], "r": t.r, "prog": t.prog, "falling": t.falling.is_some() })).collect();
                let s = serde_json::json!({
                    "t": geo.time, "fps": 1.0 / diag.delta_secs().max(1e-4),
                    "player": b.map(|b| serde_json::json!({ "p": [b.pos.x, b.pos.y, b.pos.z], "yaw": b.yaw, "pitch": b.pitch, "swim": b.swim, "dive": b.diving, "ground": b.ground, "held": b.held.map(|e| e.to_bits()), "charge": b.charge, "charging": b.charging, "hp": b.hp, "alive": b.alive })),
                    "things": list, "trees": tr.len(), "treeList": if a.first() == Some(&"trees") { serde_json::Value::Array(tr) } else { serde_json::Value::Null },
                    "dam": { "cols": dam.cols.iter().map(|c| [c.twigs, c.mud, c.height(), c.hold(), c.leak()]).collect::<Vec<_>>(), "pond": dam.pond(), "snag": dam.snag, "wedged": dam.wedged, "decor": dam.decor.len(), "mud": muds.iter().map(|(m, tf)| serde_json::json!({ "p": [tf.translation.x, tf.translation.y, tf.translation.z], "left": m.left })).collect::<Vec<_>>(), "rating": dam.rating(), "top": geo.dam_top, "waterUp": geo.water_up, "waterTarget": geo.water_up_target, "catching": geo.catching() },
                    "groundAt": b.map(|b| geo.ground_at(b.pos.x, b.pos.z)), "look": { "thing": look.thing.map(|e| e.to_bits()), "tree": look.tree.is_some(), "obj": look.obj.map(|e| e.to_bits()), "prompt": look.prompt.clone() },
                    "coins": prog.coins, "up": prog.up, "quest": { "talked": prog.quest.talked, "prog": prog.quest.prog, "done": prog.quest.done, "beat": prog.quest.beat, "paid": prog.quest.paid },
                    "pockets": b.map(|b| b.pockets.iter().map(|p| p.as_ref().map(|s| s.key)).collect::<Vec<_>>()),
                    "npcs": npcs.iter().map(|n| serde_json::json!({ "name": n.name, "otter": n.otter, "mouth": [n.mouth.x, n.mouth.y, n.mouth.z], "line": n.line })).collect::<Vec<_>>(),
                    "peds": peds.iter().map(|p| serde_json::json!({ "i": p.i, "key": crate::econ::shop_key(p.i), "p": [p.pos.x, p.pos.y, p.pos.z], "price": crate::econ::shop_price(p.i, &prog) })).collect::<Vec<_>>(),
                    "wheel": { "p": [wheel.pos.x, wheel.pos.y, wheel.pos.z], "spinning": wheel.spinning, "pads": wheel.pads.iter().map(|(_, p)| [p.x, p.y, p.z]).collect::<Vec<_>>() },
                    "gulls": gulls.iter().map(|g| serde_json::json!({ "p": [g.pos.x, g.pos.y, g.pos.z], "dive": g.dive, "carry": g.carry.is_some() })).collect::<Vec<_>>(),
                    "bushes": bushes.iter().map(|b| serde_json::json!({ "p": [b.pos.x, b.pos.y, b.pos.z], "ready": b.ready })).collect::<Vec<_>>(),
                });
                event("state", &s.to_string());
            }
            _ => {}
        }
    }
}
