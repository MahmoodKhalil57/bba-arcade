//! bba-juice: small things that make a game feel good. Add [`JuicePlugin`], then:
//!
//! - [`Pop`]: scale a new entity up from nothing with an overshoot
//! - [`Squash`]: a squash-and-stretch spring; [`Squash::kick`] it when something lands or gets hit
//! - [`burst`] / [`puff`] / [`boom`] / [`shake`]: particle bursts, rising smoke, a fireball with a flash of light,
//!   camera shake. Callable from anywhere (no system parameters); while hosting a co-op game they are echoed to the
//!   guests through `bba_web::echo`.
//! - [`camfeel::CamFeel`]: first-person head bob, landing dip, strafe lean and FOV kick from a few movement inputs
use bba_core::*;
use bba_lowpoly::{Kit, Shape};
use bba_web::echo;
use bevy::prelude::*;
use std::sync::Mutex;

pub mod camfeel;

/// scale up from ~0 to `s` over `dur` seconds (ease-out-back)
#[derive(Component)]
pub struct Pop { pub t: f32, pub s: f32, pub dur: f32 }

/// a spring that squashes a model when it lands or gets hit; `base` is its rest scale
#[derive(Component)]
pub struct Squash { pub k: f32, pub v: f32, pub base: f32 }
impl Default for Squash { fn default() -> Self { Squash { k: 0.0, v: 0.0, base: 1.0 } } }
impl Squash { pub fn kick(&mut self, a: f32) { self.v -= a * 12.0; } }

enum Fx { Burst { p: Vec3, c: u32, n: u32, spd: f32, size: f32, grav: f32 }, Boom { p: Vec3, r: f32, c: u32 } }
static Q: Mutex<Vec<Fx>> = Mutex::new(Vec::new());
static SHAKE: Mutex<f32> = Mutex::new(0.0);

/// `n` little cubes of colour `c` flying out of `p` and falling
pub fn burst(p: Vec3, c: u32, n: u32, spd: f32, size: f32) { echo::custom("burst", vec![p.x, p.y, p.z, c as f32, n as f32, spd, size, 0.0]); lock(&Q).push(Fx::Burst { p, c, n, spd, size, grav: 14.0 }); }
/// like [`burst`], but the bits float up (smoke, sparks)
pub fn puff(p: Vec3, c: u32, n: u32, spd: f32, size: f32) { echo::custom("burst", vec![p.x, p.y, p.z, c as f32, n as f32, spd, size, 1.0]); lock(&Q).push(Fx::Burst { p, c, n, spd, size, grav: -2.0 }); }
/// an expanding fireball of radius `r` with a flash of light
pub fn boom(p: Vec3, r: f32, c: u32) { echo::custom("boom", vec![p.x, p.y, p.z, r, c as f32]); lock(&Q).push(Fx::Boom { p, r, c }); }
/// kick the camera (0.02 small, 0.07 huge); it decays by itself
pub fn shake(a: f32) { echo::custom("shake", vec![a]); let mut s = lock(&SHAKE); *s = s.max(a); }
/// the current shake amount (see [`apply_shake`])
pub fn shake_amt() -> f32 { *lock(&SHAKE) }
/// jitter a camera transform by the current shake
pub fn apply_shake(tf: &mut Transform) {
    let sh = shake_amt();
    if sh > 0.0 { tf.translation += Vec3::new(rand(-1.0, 1.0), rand(-1.0, 1.0), rand(-1.0, 1.0)) * sh * 1.2; tf.rotation *= Quat::from_euler(EulerRot::XYZ, rand(-1.0, 1.0) * sh * 0.4, rand(-1.0, 1.0) * sh * 0.4, rand(-1.0, 1.0) * sh * 0.6); }
}

#[derive(Component)]
struct Part { v: Vec3, life: f32, t: f32, s: f32, grav: f32, spin: Vec3 }
#[derive(Component)]
struct BoomC { t: f32, r: f32, mat: Handle<StandardMaterial> }

pub struct JuicePlugin;
impl Plugin for JuicePlugin {
    fn build(&self, app: &mut App) {
        echo::on_custom("burst", |d| { let p = Vec3::new(d[0], d[1], d[2]); let (c, n) = (d[3] as u32, d[4] as u32); if d[7] > 0.5 { puff(p, c, n, d[5], d[6]) } else { burst(p, c, n, d[5], d[6]) } });
        echo::on_custom("boom", |d| boom(Vec3::new(d[0], d[1], d[2]), d[3], d[4] as u32));
        echo::on_custom("shake", |d| shake(d[0]));
        app.init_resource::<Kit>().add_systems(PostUpdate, (pop, squash, spawn_fx, run_parts, run_booms));
    }
}

fn pop(time: Res<Time>, mut cmd: Commands, mut q: Query<(Entity, &mut Pop, &mut Transform)>) {
    for (e, mut p, mut tf) in &mut q {
        p.t += time.delta_secs();
        let x = clamp(p.t / p.dur, 0.0, 1.0);
        // easeOutBack
        let c1 = 1.70158; let c3 = c1 + 1.0;
        let k = 1.0 + c3 * (x - 1.0).powi(3) + c1 * (x - 1.0).powi(2);
        tf.scale = Vec3::splat(p.s * k.max(0.01));
        if x >= 1.0 { tf.scale = Vec3::splat(p.s); cmd.entity(e).remove::<Pop>(); }
    }
}

fn squash(time: Res<Time>, mut q: Query<(&mut Squash, &mut Transform)>) {
    let dt = time.delta_secs().min(0.05);
    for (mut s, mut tf) in &mut q {
        if s.k == 0.0 && s.v == 0.0 { continue; }
        s.v += (-s.k * 260.0 - s.v * 16.0) * dt; let v = s.v; s.k += v * dt;
        if s.k.abs() < 0.001 && s.v.abs() < 0.01 { s.k = 0.0; s.v = 0.0; }
        let y = (1.0 + s.k).max(0.3); let xz = 1.0 / y.sqrt();
        tf.scale = Vec3::new(s.base * xz, s.base * y, s.base * xz);
    }
}

fn spawn_fx(mut cmd: Commands, mut kit: ResMut<Kit>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>, parts: Query<(), With<Part>>, time: Res<Time>) {
    { let mut s = lock(&SHAKE); *s = (*s - time.delta_secs() * 0.15).max(0.0); }
    let list: Vec<Fx> = std::mem::take(&mut *lock(&Q));
    if list.is_empty() { return; }
    let mut n_live = parts.iter().count();
    let cube = kit.mesh(&mut meshes, Shape::Box(1.0, 1.0, 1.0));
    for f in list {
        match f {
            Fx::Burst { p, c, n, spd, size, grav } => {
                let mat = kit.mat(&mut mats, c, 0, 0);
                for _ in 0..n {
                    if n_live > 500 { break; }
                    n_live += 1;
                    let d = Vec3::new(rand(-1.0, 1.0), rand(0.2, 1.2), rand(-1.0, 1.0)).normalize_or(Vec3::Y);
                    let s = size * rand(0.6, 1.3);
                    cmd.spawn((Mesh3d(cube.clone()), MeshMaterial3d(mat.clone()), Transform::from_translation(p).with_scale(Vec3::splat(s)),
                        Part { v: d * spd * rand(0.5, 1.2), life: rand(0.45, 0.9), t: 0.0, s, grav, spin: Vec3::new(rand(-9.0, 9.0), rand(-9.0, 9.0), rand(-9.0, 9.0)) },
                        bevy::light::NotShadowCaster));
                }
            }
            Fx::Boom { p, r, c } => {
                let sphere = kit.mesh(&mut meshes, Shape::Ico(1.0));
                let mat = mats.add(StandardMaterial { base_color: hex(c).with_alpha(0.85), emissive: hexl(c) * 3.0, unlit: true, alpha_mode: AlphaMode::Blend, ..default() });
                cmd.spawn((Mesh3d(sphere), MeshMaterial3d(mat.clone()), Transform::from_translation(p).with_scale(Vec3::splat(0.2)), BoomC { t: 0.0, r, mat }, bevy::light::NotShadowCaster));
                cmd.spawn((PointLight { color: hex(c), intensity: 4.0e6 * r, range: r * 6.0, ..default() }, Transform::from_translation(p + Vec3::Y), BoomC { t: 0.0, r: -1.0, mat: Handle::default() }));
            }
        }
    }
}

fn run_parts(time: Res<Time>, mut cmd: Commands, mut q: Query<(Entity, &mut Part, &mut Transform)>) {
    let dt = time.delta_secs().min(0.05);
    for (e, mut p, mut tf) in &mut q {
        p.t += dt;
        if p.t >= p.life { cmd.entity(e).despawn(); continue; }
        let g = p.grav; p.v.y -= g * dt; p.v *= 1.0 - (1.5 * dt).min(0.5);
        tf.translation += p.v * dt;
        let sp = p.spin * dt; tf.rotate(Quat::from_euler(EulerRot::XYZ, sp.x, sp.y, sp.z));
        tf.scale = Vec3::splat(p.s * (1.0 - (p.t / p.life).powi(2)));
    }
}

fn run_booms(time: Res<Time>, mut cmd: Commands, mut q: Query<(Entity, &mut BoomC, Option<&mut Transform>, Option<&mut PointLight>)>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let dt = time.delta_secs();
    for (e, mut b, tf, light) in &mut q {
        b.t += dt;
        let k = b.t / 0.45;
        if k >= 1.0 { cmd.entity(e).despawn(); continue; }
        if let Some(mut l) = light { l.intensity *= 1.0 - (dt * 8.0).min(0.9); continue; }
        if let Some(mut tf) = tf { tf.scale = Vec3::splat(b.r * (1.0 - (1.0 - k).powi(3))); }
        if let Some(mut m) = mats.get_mut(&b.mat) { m.base_color = m.base_color.with_alpha(0.85 * (1.0 - k)); }
    }
}

/// lock, even if a panic elsewhere poisoned the mutex (the data is plain values, still usable)
fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> { m.lock().unwrap_or_else(std::sync::PoisonError::into_inner) }
