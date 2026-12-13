//! Creature behaviour. Fish swim about and flee (hunters chase and bite swimmers); landed fish flop back to the
//! water and get away; critters crab-walk, hop, run or lunge at you. Held creatures wriggle free, and some
//! bite or zap the paws holding them. Runs at the fixed 60 Hz, right after the physics bookkeeping.
use bba_web::*;
use crate::data::*;
use bba_juice::Squash;
use crate::player::Beaver;
use crate::things::*;
use bba_core::*;
use crate::world::*;
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;
use std::f32::consts::PI;

pub struct AiPlugin;
impl Plugin for AiPlugin {
    fn build(&self, app: &mut App) { app.add_systems(FixedUpdate, ai.after(thing_update).run_if(crate::net::authority)); }
}

#[allow(clippy::type_complexity)]
fn ai(time: Res<Time>, geo: Res<Geo>, mut cmd: Commands, mut q: Query<(Entity, &mut Thing, &mut Transform, &mut Velocity, &mut Sleeping, &mut CollisionGroups)>,
    mut bq: Query<(Entity, &mut Beaver)>, mut sq: Query<&mut Squash>) {
    let dt = time.delta_secs();
    if dt <= 0.0 { return; }
    let now = geo.time;
    let players: Vec<(Entity, Vec3, bool)> = bq.iter().filter(|(_, b)| b.alive).map(|(e, b)| (e, b.pos, b.swim)).collect();
    for (e, mut t, mut tf, mut v, mut sl, mut cg) in &mut q {
        if !t.alive || !matches!(t.d.k, Kind::Fish | Kind::Critter) { continue; }
        let d = t.d; let p = tf.translation;
        t.ai_t -= dt; t.bite_t -= dt;
        // held: wriggle loose; biters bite, eels zap
        if let Some(h) = t.held_by {
            t.wrig -= dt;
            let Ok((_, mut b)) = bq.get_mut(h) else { continue; };
            if d.bite > 0.0 && t.bite_t <= 0.0 { t.bite_t = 1.1; b.hurt(d.bite, Vec3::ZERO); float_text(p, "CHOMP", "#ff6a4d", 20.0); }
            if d.zap > 0.0 && t.bite_t <= 0.0 { t.bite_t = 1.0; b.hurt(d.zap, Vec3::ZERO); float_text(p, "ZAP", "#7fd4ff", 20.0); }
            if t.wrig <= 0.0 {
                if b.held == Some(e) { b.held = None; b.charging = false; b.eating = false; b.eat_p = 0.0; }
                let_go(&mut t, &mut cg, &mut v, h, now, Some(Vec3::new(rand(-3.0, 3.0), 5.0, rand(-3.0, 3.0))));
                toast_to(b.id, b.local, "it slipped out of your paws!", false, 1400);
                sfx_at("splash", p, 0.5, "");
            }
            continue;
        }
        // the nearest beaver
        let near = players.iter().map(|(pe, pp, sw)| (*pe, *pp, *sw, d2(p, *pp))).min_by(|a, b| a.3.total_cmp(&b.3));
        let (tp_e, tp, tp_swim, to_p) = near.unwrap_or((Entity::PLACEHOLDER, p + Vec3::X * 99.0, false, 99.0));
        let away = Vec3::new(p.x - tp.x, 0.0, p.z - tp.z).normalize_or(Vec3::X);
        let sx = (river_x(p.z) - p.x).signum();
        let toward_water = Vec3::new(if sx == 0.0 { 1.0 } else { sx }, 0.0, if p.z > 0.0 { -0.3 } else { 0.2 }).normalize();
        let mut bite = |dmg: f32, knock: Vec3, word: &str, t: &mut Thing| {
            if let Ok((_, mut b)) = bq.get_mut(tp_e) { t.bite_t = 1.0; b.hurt(dmg, knock); float_text(p, word, "#ff6a4d", 20.0); }
        };
        if t.in_water == Some(true) {
            if t.landed && d.k == Kind::Fish {
                // a fish that made it back to the water swims off for good
                t.escape_t += dt; v.linear.x += (river_x(p.z) - p.x) * dt; v.linear.y -= 3.0 * dt;
                if t.escape_t > 1.3 {
                    toast(&format!("the {} got away", thing_name(&t)), false, 1800);
                    sfx_at("splash", p, 0.7, "");
                    cmd.entity(e).despawn();
                }
                continue;
            }
            if d.k == Kind::Fish {
                let wl = geo.water_at(p.x, p.z);
                let ty = (wl - 0.55).max(terrain_h(p.x, p.z) + 0.35);
                v.linear.y += (ty - p.y) * dt * 4.0;
                if t.ai_t <= 0.0 {
                    t.ai_t = rand(0.8, 2.0);
                    let mut dir = fwd(rand(0.0, 2.0 * PI));
                    if to_p < 4.0 && !d.hunt { dir = away; }
                    if d.hunt && tp_swim && to_p < 7.0 {
                        dir = -away;
                        if to_p < 1.4 && t.bite_t <= 0.0 { bite(d.bite, Vec3::ZERO, "CHOMP", &mut t); }
                    }
                    let spd = if d.hunt { 4.5 } else { 3.2 };
                    v.linear.x += dir.x * spd; v.linear.z += dir.z * spd;
                    sl.sleeping = false;
                }
                // stay in the pond, near the river's line
                if p.z > -1.2 { v.linear.z -= 4.0 * dt; }
                if p.z < -42.0 { v.linear.z += 4.0 * dt; }
                v.linear.x += (river_x(p.z) - p.x) * 0.3 * dt;
                let s = v.linear.xz().length();
                if s > 0.3 { tf.rotation = Quat::from_rotation_y(v.linear.x.atan2(v.linear.z)) * Quat::from_rotation_z((now * 8.0 + t.nid as f32).sin() * 0.2); v.angular = Vec3::ZERO; }
            } else if t.ai_t <= 0.0 {
                t.ai_t = rand(1.0, 2.0); v.linear.x += toward_water.x * -1.5;
            }
            continue;
        }
        if !t.on_ground { continue; }
        t.landed = true;
        sl.sleeping = false;
        if d.k == Kind::Fish {
            // flop toward the water
            if t.ai_t <= 0.0 {
                t.ai_t = rand(0.35, 0.8);
                v.linear += Vec3::new(toward_water.x * 1.8, 3.4, toward_water.z * 1.8);
                v.angular = Vec3::new(rand(-8.0, 8.0), rand(-4.0, 4.0), rand(-8.0, 8.0));
                if let Ok(mut s) = sq.get_mut(t.vis) { s.kick(0.3); }
            }
            continue;
        }
        let k = |rate: f32| (dt * rate).min(1.0);
        match d.beh {
            Beh::Crab => {
                v.linear.x = lerp(v.linear.x, toward_water.x * 1.4, k(3.0)); v.linear.z = lerp(v.linear.z, toward_water.z * 1.4, k(3.0));
                if to_p < 1.1 && t.bite_t <= 0.0 { bite(d.dmg, Vec3::ZERO, "PINCH", &mut t); }
            }
            Beh::Hop => if t.ai_t <= 0.0 {
                t.ai_t = rand(0.9, 1.6);
                let dir = if to_p < 5.0 { away } else { toward_water };
                v.linear += Vec3::new(dir.x * 3.0, 5.5, dir.z * 3.0);
                if let Ok(mut s) = sq.get_mut(t.vis) { s.kick(0.25); }
            },
            Beh::Run => {
                let dir = if to_p < 7.0 { away } else { toward_water };
                v.linear.x = lerp(v.linear.x, dir.x * 5.0, k(4.0)); v.linear.z = lerp(v.linear.z, dir.z * 5.0, k(4.0));
                if v.linear.xz().length() > 0.5 { tf.rotation = Quat::from_rotation_y(v.linear.x.atan2(v.linear.z)); v.angular = Vec3::ZERO; }
            }
            Beh::Bite => {
                if to_p < 3.0 && t.ai_t <= 0.0 {
                    t.ai_t = rand(1.2, 1.8);
                    v.linear += Vec3::new(-away.x * 5.0, 2.0, -away.z * 5.0); t.lunge = 0.5;
                }
                t.lunge -= dt;
                if t.lunge > 0.0 && to_p < 1.2 + t.r && t.bite_t <= 0.0 { bite(d.dmg, -away * 6.0, "SNAP", &mut t); }
                if to_p >= 3.0 { v.linear.x = lerp(v.linear.x, toward_water.x, k(2.0)); v.linear.z = lerp(v.linear.z, toward_water.z, k(2.0)); }
                if to_p < 6.0 { tf.rotation = Quat::from_rotation_y((-away.x).atan2(-away.z)); v.angular = Vec3::ZERO; }
            }
            Beh::None => {}
        }
    }
}
