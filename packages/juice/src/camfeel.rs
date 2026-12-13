//! First-person camera feel, independent of how the player moves: feed it the movement state each frame and add
//! the result to the eye position, roll and field of view.
//!
//! ```ignore
//! let out = feel.step(dt, &CamIn { moving, ground, swim, dive, sprint, vy, vel, yaw, hurt, time, fov: 65.0 + sprint_bonus, calm });
//! cam.translation = eye + out.offset; cam.rotation = view * Quat::from_rotation_z(out.roll); fov = out.fov;
//! ```
use bba_core::*;
use bevy::prelude::*;

/// what the player is doing this frame
pub struct CamIn {
    pub moving: bool, pub ground: bool, pub swim: bool, pub dive: bool, pub sprint: bool,
    /// vertical speed (for the landing dip) and full velocity (for the strafe lean)
    pub vy: f32, pub vel: Vec3,
    /// look direction around Y (0 = +z)
    pub yaw: f32,
    /// 0..1 recent damage (a little rattle)
    pub hurt: f32,
    /// seconds, for the swim bob and rattle
    pub time: f32,
    /// the field of view to ease toward (degrees)
    pub fov: f32,
    /// no bob, landing dip, lean or rattle (the player turned camera motion off); diving still lowers the eye
    pub calm: bool,
}
/// offset to add to the eye, camera roll (radians), eased field of view (degrees)
pub struct CamOut { pub offset: Vec3, pub roll: f32, pub fov: f32 }

#[derive(Default)]
pub struct CamFeel { bob_ph: f32, bob_k: f32, land: f32, land_v: f32, was_ground: bool, last_vy: f32, roll: f32, fov: f32, swim_k: f32, dive_k: f32 }
impl CamFeel {
    pub fn step(&mut self, dt: f32, i: &CamIn) -> CamOut {
        if self.fov == 0.0 { self.fov = i.fov; self.was_ground = true; }
        // head bob while walking, a dip when you land, a lean into strafes
        self.bob_k = lerp(self.bob_k, if i.moving && i.ground && !i.swim { 1.0 } else { 0.0 }, exp_k(dt, 8.0));
        self.bob_ph += dt * if i.sprint { 13.0 } else { 10.0 };
        let bob_y = self.bob_ph.sin().abs() * 0.07 * self.bob_k; let bob_x = self.bob_ph.cos() * 0.035 * self.bob_k;
        if i.ground && !self.was_ground { self.land_v -= clamp(-self.last_vy * 0.035, 0.0, 0.5); }
        self.was_ground = i.ground; self.last_vy = i.vy;
        // critically-damped-ish spring back to 0
        self.land_v += (-self.land * 120.0 - self.land_v * 14.0) * dt; self.land += self.land_v * dt;
        let side = Vec3::new(-i.yaw.cos(), 0.0, i.yaw.sin());
        self.roll = lerp(self.roll, -i.vel.dot(side) * 0.004 + if i.hurt > 0.0 { (i.time * 40.0).sin() * 0.02 * i.hurt } else { 0.0 }, exp_k(dt, 6.0));
        self.swim_k = lerp(self.swim_k, if i.swim { 1.0 } else { 0.0 }, exp_k(dt, 5.0));
        self.dive_k = lerp(self.dive_k, if i.dive { 1.0 } else { 0.0 }, exp_k(dt, 4.0));
        let swim_bob = (i.time * 2.2).sin() * 0.06 * self.swim_k;
        self.fov = lerp(self.fov, i.fov, exp_k(dt, 6.0));
        if i.calm { return CamOut { offset: Vec3::Y * -0.65 * self.dive_k, roll: 0.0, fov: self.fov }; }
        CamOut { offset: Vec3::Y * (bob_y + self.land + swim_bob - 0.65 * self.dive_k) + side * bob_x, roll: self.roll, fov: self.fov }
    }
}
