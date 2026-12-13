//! bba-core: the small helpers every arcade game ends up rewriting.
//!
//! - scalar math: [`clamp`], [`lerp`], [`smooth`] (smoothstep), angle wrapping, frame-rate independent easing ([`exp_k`])
//! - ground-plane helpers for yaw-based games: [`fwd`], [`d2`]
//! - deterministic value noise ([`vnoise`], [`fbm`]) and a seedable RNG ([`Rng`], mulberry32) that match the JS
//!   versions bit for bit, so a level generated in Rust and one generated in JS (or on a co-op peer) are identical
//! - [`rnd`]/[`rand`]: a global, non-seeded RNG for cosmetic randomness
//! - colours as `0xRRGGBB` literals: [`hex`], [`hexl`]
use bevy::prelude::*;
use std::f32::consts::PI;

pub fn clamp(v: f32, a: f32, b: f32) -> f32 { v.max(a).min(b) }
pub fn lerp(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
pub fn smooth(a: f32, b: f32, x: f32) -> f32 { let t = clamp((x - a) / (b - a), 0.0, 1.0); t * t * (3.0 - 2.0 * t) }
pub fn ang_diff(a: f32, b: f32) -> f32 { let mut d = a - b; while d > PI { d -= 2.0 * PI; } while d < -PI { d += 2.0 * PI; } d }
pub fn lerp_angle(a: f32, b: f32, t: f32) -> f32 { a + ang_diff(b, a) * t.min(1.0) }
/// forward vector for a yaw (0 = +z)
pub fn fwd(yaw: f32) -> Vec3 { Vec3::new(yaw.sin(), 0.0, yaw.cos()) }
pub fn d2(a: Vec3, b: Vec3) -> f32 { (a.x - b.x).hypot(a.z - b.z) }
pub fn exp_k(dt: f32, rate: f32) -> f32 { 1.0 - (-dt * rate).exp() }

// value noise identical to the JS version (f64 so the sin hash matches)
fn hash(x: f64, z: f64, s: f64) -> f64 { let n = (x * 127.1 + z * 311.7 + s * 74.7).sin() * 43758.5453; n - n.floor() }
pub fn vnoise(x: f32, z: f32, s: f32) -> f32 {
    let (x, z, s) = (x as f64, z as f64, s as f64);
    let (xi, zi) = (x.floor(), z.floor());
    let (xf, zf) = (x - xi, z - zi);
    let (u, v) = (xf * xf * (3.0 - 2.0 * xf), zf * zf * (3.0 - 2.0 * zf));
    let l = |a: f64, b: f64, t: f64| a + (b - a) * t;
    l(l(hash(xi, zi, s), hash(xi + 1.0, zi, s), u), l(hash(xi, zi + 1.0, s), hash(xi + 1.0, zi + 1.0, s), u), v) as f32
}
pub fn fbm(x: f32, z: f32, s: f32) -> f32 { vnoise(x * 0.035, z * 0.035, s) * 0.75 + vnoise(x * 0.09, z * 0.09, s + 5.0) * 0.25 }

/// mulberry32, same stream as the JS build: co-op clients seed it to build identical rivers
#[derive(Clone)]
pub struct Rng(pub u32);
impl Rng {
    /// the next number in 0..1
    pub fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x6D2B79F5);
        let a = self.0;
        let mut t = (a ^ (a >> 15)).wrapping_mul(1 | a);
        t = (t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t))) ^ t;
        ((t ^ (t >> 14)) as f64 / 4294967296.0) as f32
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 { a + self.unit() * (b - a) }
    pub fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T { &v[((self.unit() * v.len() as f32) as usize).min(v.len() - 1)] }
    pub fn wpick<T: Copy>(&mut self, list: &[(T, f32)]) -> T {
        let s: f32 = list.iter().map(|i| i.1).sum();
        let mut r = self.unit() * s;
        for i in list { r -= i.1; if r <= 0.0 { return i.0; } }
        list[list.len() - 1].0
    }
    pub fn gauss(&mut self) -> f32 {
        let mut u = 0.0; let mut v = 0.0;
        while u == 0.0 { u = self.unit(); } while v == 0.0 { v = self.unit(); }
        (-2.0 * u.ln()).sqrt() * (2.0 * PI * v).cos()
    }
}

/// The game's general randomness. Each thread has a stream starting from [`rnd_seed`]; [`seed_rnd`] restarts this
/// thread's. A single-threaded schedule (always on wasm; recordings, replays and tests on the desktop) draws every
/// number from one stream, so the same seed gives the same game.
pub fn rnd() -> f32 { R.with(|r| r.borrow_mut().unit()) }
pub fn rand(a: f32, b: f32) -> f32 { a + rnd() * (b - a) }
/// the seed the streams start from (picked once per run)
pub fn rnd_seed() -> u32 { *SEED.get_or_init(seed0) }
/// restart this thread's stream from `seed` (replays and tests)
pub fn seed_rnd(seed: u32) { R.with(|r| *r.borrow_mut() = Rng(seed)); }
static SEED: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
thread_local! { static R: std::cell::RefCell<Rng> = std::cell::RefCell::new(Rng(rnd_seed())); }
#[cfg(target_arch = "wasm32")]
fn seed0() -> u32 { (js_sys::Math::random() * 4294967295.0) as u32 }
#[cfg(not(target_arch = "wasm32"))]
fn seed0() -> u32 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() ^ d.as_secs() as u32).unwrap_or(7) }

pub fn hex(c: u32) -> Color { Color::srgb_u8((c >> 16) as u8, (c >> 8 & 255) as u8, (c & 255) as u8) }
pub fn hexl(c: u32) -> LinearRgba { hex(c).to_linear() }
