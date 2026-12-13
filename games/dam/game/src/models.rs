//! DAM's models, built with bba-lowpoly (beaver, trees, fish, critters, loot, enemies, the raft).
use crate::data::*;
pub(crate) use bba_lowpoly::*;
use bevy::prelude::*;
use std::f32::consts::PI;
pub fn beaver(color: u32, belly: u32, tail_c: u32) -> Model {
    let mut m = Model::new();
    let body = m.part(None, Shape::Sphere(0.55, 10, 8), color, Vec3::new(0.0, 0.6, 0.0)); m.scl(body, 1.0, 0.85, 1.2).tag(body, "body");
    let b = m.part(None, Shape::Sphere(0.45, 8, 6), belly, Vec3::new(0.0, 0.52, 0.24)); m.scl(b, 0.9, 0.75, 1.0);
    let head = m.group(None, Vec3::new(0.0, 0.95, 0.55), "head");
    let hm = m.part(Some(head), Shape::Sphere(0.36, 10, 8), color, Vec3::ZERO); m.scl(hm, 1.0, 0.92, 1.0);
    m.part(Some(head), Shape::Sphere(0.2, 8, 6), belly, Vec3::new(0.0, -0.08, 0.3));
    m.part(Some(head), Shape::Sphere(0.07, 6, 5), 0x2b1d14, Vec3::new(0.0, -0.02, 0.48));
    m.part(Some(head), Shape::Box(0.16, 0.15, 0.04), 0xfffaf0, Vec3::new(0.0, -0.24, 0.42));
    for s in [-1.0f32, 1.0] {
        m.part(Some(head), Shape::Sphere(0.055, 6, 5), 0x2b1d14, Vec3::new(s * 0.15, 0.1, 0.3));
        m.part(Some(head), Shape::Sphere(0.09, 6, 5), color, Vec3::new(s * 0.25, 0.26, -0.02));
    }
    let tail = m.group(None, Vec3::new(0.0, 0.35, -0.6), "tail"); m.rot(tail, -0.25, 0.0, 0.0);
    m.part(Some(tail), Shape::Box(0.5, 0.09, 0.85), tail_c, Vec3::new(0.0, 0.0, -0.42));
    for (x, z) in [(-0.3, 0.35), (0.3, 0.35), (-0.32, -0.3), (0.32, -0.3)] {
        let p = m.group(None, Vec3::new(x, 0.28, z), "leg");
        let l = m.part(Some(p), Shape::Sphere(0.14, 6, 5), color, Vec3::new(0.0, -0.12, 0.0)); m.scl(l, 1.0, 1.3, 1.2);
    }
    m
}

pub fn tree(spc: &str, alt: bool) -> (Model, f32, f32) {
    let mut m = Model::new();
    let h;
    let mut r = 0.3;
    let trunk = |m: &mut Model, rad: f32, hh: f32, c: u32| { m.part(None, Shape::Cyl(rad * 0.75, rad, hh, 7), c, Vec3::new(0.0, hh / 2.0, 0.0)); };
    let leaf = |m: &mut Model, s: Shape, c: u32, e: u32, p: Vec3| { let i = m.partf(None, s, c, e, 0, p); m.tag(i, "leaf"); i };
    match spc {
        "pine" => { trunk(&mut m, 0.28, 2.4, 0x6b4423); for (r, hh, y) in [(1.7, 2.0, 2.2), (1.3, 1.8, 3.2), (0.85, 1.5, 4.1)] { leaf(&mut m, Shape::Cone(r, hh, 8), 0x2f6b3a, 0, Vec3::new(0.0, y, 0.0)); } h = 4.8; }
        "fir" => { trunk(&mut m, 0.3, 2.6, 0x5a3a20); for i in 0..4 { leaf(&mut m, Shape::Cone(1.6 - i as f32 * 0.32, 1.7, 7), 0x24533f, 0, Vec3::new(0.0, 2.0 + i as f32 * 0.95, 0.0)); } h = 5.6; r = 0.32; }
        "birch" => { trunk(&mut m, 0.2, 3.6, 0xe9e4d6); leaf(&mut m, Shape::Ico(1.2), 0x9cc85a, 0, Vec3::new(0.0, 3.9, 0.0)); leaf(&mut m, Shape::Ico(0.9), 0x9cc85a, 0, Vec3::new(0.6, 3.3, 0.3)); h = 4.8; r = 0.22; }
        "oak" => { trunk(&mut m, 0.48, 2.3, 0x5a3a1f); leaf(&mut m, Shape::Ico(2.1), 0x3f7f2f, 0, Vec3::new(0.0, 3.6, 0.0)); leaf(&mut m, Shape::Ico(1.3), 0x3f7f2f, 0, Vec3::new(1.4, 3.0, 0.4)); h = 5.2; r = 0.48; }
        "cedar" => { trunk(&mut m, 0.38, 3.0, 0xa0522d); for i in 0..3 { leaf(&mut m, Shape::Cone(1.9 - i as f32 * 0.5, 1.4, 6), 0x3d6b45, 0, Vec3::new(0.0, 2.6 + i as f32, 0.0)); } h = 5.4; r = 0.4; }
        "acacia" => { trunk(&mut m, 0.26, 3.2, 0x7b5b3a); let c = leaf(&mut m, Shape::Cyl(2.8, 2.4, 0.55, 9), 0x6f8f2f, 0, Vec3::new(0.0, 3.5, 0.0)); m.scl(c, 1.0, 1.0, 0.8); h = 4.0; r = 0.28; }
        "baobab" => { trunk(&mut m, 1.0, 3.6, 0xb5a08a); for i in 0..4 { let a = i as f32 * 1.6; leaf(&mut m, Shape::Ico(0.75), 0x5f7f2f, 0, Vec3::new(a.cos(), 4.0, a.sin())); } h = 4.6; r = 1.0; }
        "maple" => { trunk(&mut m, 0.34, 2.5, 0x5d3a22); leaf(&mut m, Shape::Ico(1.9), if alt { 0xd2552b } else { 0xe08a2c }, 0, Vec3::new(0.0, 3.6, 0.0)); h = 5.2; r = 0.36; }
        "ironwood" => { trunk(&mut m, 0.45, 3.4, 0x4a4a50); leaf(&mut m, Shape::Ico(1.7), 0x2e4f3a, 0, Vec3::new(0.0, 4.0, 0.0)); h = 5.4; r = 0.46; }
        "crystal" => { trunk(&mut m, 0.3, 2.6, 0x3b2d5c); leaf(&mut m, Shape::Sphere(1.3, 4, 2), 0x8f6bff, 0x5a35ff, Vec3::new(0.0, 3.6, 0.0)); h = 4.8; r = 0.32; }
        _ => { trunk(&mut m, 0.5, 3.6, 0x1d1436); leaf(&mut m, Shape::Ico(1.5), 0x35f0d0, 0x20c0a0, Vec3::new(0.0, 4.4, 0.0)); h = 6.0; r = 0.5; }
    }
    (m, h, r)
}

pub fn log(d: &Sp, len: f32, r: f32, golden: bool) -> Model {
    let mut m = Model::new();
    let (c, e, f) = if golden { (0xffc93c, 0x7a5200, 4) } else { (d.c, d.glow, 0) };
    let b = m.partf(None, Shape::Cyl(r, r * 1.05, len, 8), c, e, f, Vec3::ZERO); m.rot(b, 0.0, 0.0, PI / 2.0);
    for s in [-1.0f32, 1.0] { let rr = m.partf(None, Shape::Cyl(r * 0.92, r * 0.92, 0.02, 8), if golden { 0xffe08a } else { d.ring }, d.glow, 0, Vec3::new(s * len / 2.0 * 1.0, 0.0, 0.0)); m.rot(rr, 0.0, 0.0, PI / 2.0); }
    m
}

pub fn fish(d: &Sp) -> Model {
    let mut m = Model::new();
    let (ln, th) = (d.len, if d.thin { 0.6 } else { 1.0 });
    let body = m.partf(None, Shape::Sphere(0.5, 10, 8), d.c, d.glow, 0, Vec3::new(0.0, 0.0, ln * 0.1)); m.scl(body, ln * 0.34 * th, ln * 0.42 * th, ln * 0.78).tag(body, "body");
    let bel = m.part(None, Shape::Sphere(0.5, 8, 6), d.belly, Vec3::new(0.0, -ln * 0.07, 0.0)); m.scl(bel, ln * 0.28 * th, ln * 0.28 * th, ln * 0.8);
    let tp = m.group(None, Vec3::new(0.0, 0.0, -ln * 0.26), "tail");
    let rear = m.partf(Some(tp), Shape::Sphere(0.5, 8, 6), d.c, d.glow, 0, Vec3::new(0.0, 0.0, -ln * 0.14)); m.scl(rear, ln * 0.24 * th, ln * 0.3 * th, ln * 0.52);
    let tl = m.partf(Some(tp), Shape::Cone(ln * 0.22, ln * 0.35, 4), d.c, d.glow, 0, Vec3::new(0.0, 0.0, -ln * 0.34)); m.rot(tl, -PI / 2.0, 0.0, 0.0).scl(tl, 0.35, 1.0, 1.0);
    m.partf(None, Shape::Cone(ln * 0.1, ln * 0.25, 3), d.c, d.glow, 0, Vec3::new(0.0, ln * 0.22 * th, 0.0));
    for s in [-1.0f32, 1.0] { m.part(None, Shape::Sphere(ln * 0.05, 5, 4), 0x111111, Vec3::new(s * ln * 0.14 * th, ln * 0.06, ln * 0.32)); }
    if d.stripes { for i in 0..3 { m.part(None, Shape::Box(ln * 0.36 * th, ln * 0.3, ln * 0.06), 0x2a2a1a, Vec3::new(0.0, 0.0, ln * (0.15 - i as f32 * 0.17))); } }
    if d.whisk { for s in [-1.0f32, 1.0] { let w = m.part(None, Shape::Cyl(0.01, 0.01, ln * 0.5, 3), 0x111111, Vec3::new(s * ln * 0.2, -ln * 0.05, ln * 0.45)); m.rot(w, 0.0, 0.0, s * 1.2); } }
    m
}

pub fn critter(key: &str, d: &Sp) -> Model {
    let mut m = Model::new();
    let c = d.c; let e = d.glow;
    let add = |m: &mut Model, s: Shape, c: u32, p: Vec3, sc: Vec3| { let i = m.partf(None, s, c, if c == d.c { e } else { 0 }, 0, p); m.scl(i, sc.x, sc.y, sc.z); i };
    match key {
        "crayfish" => { add(&mut m, Shape::Sphere(0.22, 7, 5), c, Vec3::ZERO, Vec3::new(1.0, 0.6, 1.5)); for s in [-1.0f32, 1.0] { add(&mut m, Shape::Sphere(0.1, 6, 4), c, Vec3::new(s * 0.22, 0.0, 0.38), Vec3::new(1.0, 0.7, 1.4)); } add(&mut m, Shape::Box(0.2, 0.06, 0.3), c, Vec3::new(0.0, 0.0, -0.36), Vec3::ONE); }
        "frog" => { add(&mut m, Shape::Sphere(0.24, 8, 6), c, Vec3::ZERO, Vec3::new(1.1, 0.7, 1.0)); for s in [-1.0f32, 1.0] { add(&mut m, Shape::Sphere(0.08, 6, 5), 0xf0f0d0, Vec3::new(s * 0.12, 0.14, 0.14), Vec3::ONE); add(&mut m, Shape::Sphere(0.04, 5, 4), 0x111111, Vec3::new(s * 0.12, 0.17, 0.2), Vec3::ONE); } }
        "muskrat" => { add(&mut m, Shape::Sphere(0.3, 8, 6), c, Vec3::ZERO, Vec3::new(0.9, 0.8, 1.3)); add(&mut m, Shape::Sphere(0.16, 7, 5), c, Vec3::new(0.0, 0.08, 0.38), Vec3::ONE); let t = add(&mut m, Shape::Cyl(0.03, 0.05, 0.6, 4), 0x111111, Vec3::new(0.0, -0.05, -0.6), Vec3::ONE); m.rot(t, PI / 2.0, 0.0, 0.0); }
        "snapper" => { add(&mut m, Shape::Hemi(0.5, 8, 5), 0x3a4a22, Vec3::new(0.0, -0.1, 0.0), Vec3::new(1.0, 0.6, 1.2)); add(&mut m, Shape::Sphere(0.18, 6, 5), c, Vec3::new(0.0, 0.0, 0.6), Vec3::ONE); }
        "croc" => { add(&mut m, Shape::Box(0.7, 0.35, 1.8), c, Vec3::ZERO, Vec3::ONE); add(&mut m, Shape::Box(0.45, 0.25, 0.9), c, Vec3::new(0.0, -0.02, 1.3), Vec3::ONE); add(&mut m, Shape::Box(0.2, 0.15, 1.1), c, Vec3::new(0.0, 0.0, -1.4), Vec3::ONE);
            for s in [-1.0f32, 1.0] { add(&mut m, Shape::Sphere(0.07, 5, 4), 0xf0e060, Vec3::new(s * 0.18, 0.18, 0.9), Vec3::ONE); for z in [-0.6, 0.6] { add(&mut m, Shape::Box(0.14, 0.2, 0.14), c, Vec3::new(s * 0.4, -0.18, z), Vec3::ONE); } } }
        _ => { add(&mut m, Shape::Sphere(0.4, 8, 6), c, Vec3::ZERO, Vec3::new(0.8, 0.6, 1.6)); for s in [-1.0f32, 1.0] { add(&mut m, Shape::Cyl(0.02, 0.02, 0.3, 4), c, Vec3::new(s * 0.1, 0.3, 0.5), Vec3::ONE); } }
    }
    m
}

pub fn loot(key: &str, d: &Sp) -> Model {
    let mut m = Model::new(); let c = d.c;
    match key {
        "boot" => { m.part(None, Shape::Box(0.22, 0.4, 0.22), c, Vec3::new(0.0, 0.1, -0.05)); m.part(None, Shape::Box(0.22, 0.15, 0.42), c, Vec3::new(0.0, -0.1, 0.06)); }
        "bottle" => { let b = m.partf(None, Shape::Cyl(0.12, 0.12, 0.4, 8), 0x5aa06a, 0, 2, Vec3::ZERO); m.rot(b, PI / 2.0, 0.0, 0.0); let k = m.part(None, Shape::Cyl(0.05, 0.05, 0.12, 6), 0xa07a4a, Vec3::new(0.0, 0.0, 0.26)); m.rot(k, PI / 2.0, 0.0, 0.0); m.part(None, Shape::Box(0.08, 0.08, 0.25), 0xf0e6d0, Vec3::ZERO); }
        "crate" => { m.part(None, Shape::Box(0.9, 0.9, 0.9), c, Vec3::ZERO); for s in [-1.0f32, 1.0] { m.part(None, Shape::Box(0.95, 0.1, 0.95), 0x6a4a2a, Vec3::new(0.0, s * 0.3, 0.0)); } }
        "pouch" => { m.part(None, Shape::Sphere(0.22, 7, 5), c, Vec3::ZERO); m.part(None, Shape::Cyl(0.06, 0.1, 0.12, 6), 0x6a4a2a, Vec3::new(0.0, 0.2, 0.0)); }
        "duck" => { let b = m.part(None, Shape::Sphere(0.22, 8, 6), c, Vec3::ZERO); m.scl(b, 1.0, 0.8, 1.2); m.part(None, Shape::Sphere(0.13, 7, 5), c, Vec3::new(0.0, 0.2, 0.15)); let k = m.part(None, Shape::Cone(0.05, 0.12, 4), 0xff7a1a, Vec3::new(0.0, 0.19, 0.3)); m.rot(k, PI / 2.0, 0.0, 0.0); }
        "chainsaw" => { m.part(None, Shape::Box(0.4, 0.4, 0.5), c, Vec3::new(0.0, 0.0, -0.25)); m.partf(None, Shape::Box(0.08, 0.15, 0.8), 0xbfc4c9, 0, 4, Vec3::new(0.0, 0.0, 0.35)); }
        "probe" => { m.partf(None, Shape::Sphere(0.25, 4, 2), 0x9aa3ad, 0, 4, Vec3::ZERO); m.partf(None, Shape::Sphere(0.1, 6, 5), 0x5ff5dc, 0x5ff5dc, 0, Vec3::ZERO); }
        "pelt" | "cpelt" => { m.part(None, Shape::Box(1.0, 0.12, 0.8), c, Vec3::ZERO); }
        "claw" => { for i in 0..3 { let k = m.part(None, Shape::Cone(0.05, 0.35, 4), c, Vec3::new((i as f32 - 1.0) * 0.1, 0.0, 0.0)); m.rot(k, 0.0, 0.0, 0.3); } }
        "grin" => { m.part(None, Shape::Box(0.4, 0.12, 0.1), c, Vec3::ZERO); }
        "beard" => { m.part(None, Shape::Box(0.5, 0.4, 0.15), c, Vec3::ZERO); }
        "tags" => { m.part(None, Shape::Box(0.15, 0.22, 0.02), c, Vec3::new(-0.04, 0.0, 0.0)); m.part(None, Shape::Box(0.15, 0.22, 0.02), c, Vec3::new(0.04, -0.03, 0.0)); }
        "berries" => { for i in 0..4 { m.partf(None, Shape::Sphere(0.12, 6, 5), 0xd02a3a, 0x400008, 0, Vec3::new(((i * 37 % 7) as f32 / 7.0 - 0.5) * 0.2, if i == 3 { 0.12 } else { 0.0 }, ((i * 53 % 5) as f32 / 5.0 - 0.5) * 0.2)); } m.part(None, Shape::Cone(0.1, 0.2, 4), 0x3a8a3a, Vec3::new(0.0, 0.24, 0.0)); }
        "meat" => { let b = m.part(None, Shape::Sphere(0.3, 7, 5), c, Vec3::ZERO); m.scl(b, 1.0, 0.8, 1.3); let k = m.part(None, Shape::Cyl(0.05, 0.05, 0.4, 5), 0xf8f0e0, Vec3::new(0.0, 0.0, 0.4)); m.rot(k, PI / 2.0, 0.0, 0.0); }
        "bone" => { let k = m.part(None, Shape::Cyl(0.05, 0.05, 0.4, 5), c, Vec3::ZERO); m.rot(k, 0.0, 0.0, PI / 2.0); for s in [-1.0f32, 1.0] { m.part(None, Shape::Sphere(0.08, 6, 5), c, Vec3::new(s * 0.2, 0.0, 0.0)); } }
        "sock" => { m.part(None, Shape::Box(0.15, 0.35, 0.15), c, Vec3::new(0.0, 0.08, 0.0)); m.part(None, Shape::Box(0.15, 0.12, 0.3), c, Vec3::new(0.0, -0.1, 0.08)); }
        "joke" => { m.part(None, Shape::Box(0.5, 0.12, 0.62), c, Vec3::ZERO); }
        "coffee" => { m.part(None, Shape::Cyl(0.14, 0.11, 0.3, 10), c, Vec3::ZERO); m.part(None, Shape::Cyl(0.15, 0.15, 0.05, 10), 0x8a5a33, Vec3::new(0.0, 0.16, 0.0)); }
        "antenna" => { m.part(None, Shape::Cyl(0.02, 0.03, 0.6, 5), c, Vec3::ZERO); m.partf(None, Shape::Sphere(0.07, 6, 5), 0xff4040, 0xff2020, 0, Vec3::new(0.0, 0.32, 0.0)); }
        "harmonica" => { m.part(None, Shape::Box(0.6, 0.14, 0.18), c, Vec3::ZERO); }
        "honey" => { m.partf(None, Shape::Cyl(0.2, 0.2, 0.4, 10), 0xffb627, 0x603000, 2, Vec3::ZERO); m.part(None, Shape::Cyl(0.22, 0.22, 0.06, 10), 0xd04030, Vec3::new(0.0, 0.22, 0.0)); }
        "brush" => { m.part(None, Shape::Box(0.2, 0.1, 0.4), c, Vec3::new(0.0, 0.0, 0.2)); m.part(None, Shape::Box(0.08, 0.06, 0.4), c, Vec3::new(0.0, 0.0, -0.2)); }
        "flag" => { m.part(None, Shape::Cyl(0.02, 0.02, 0.7, 4), 0x888888, Vec3::ZERO); m.part(None, Shape::Box(0.02, 0.22, 0.32), c, Vec3::new(0.0, 0.22, 0.16)); }
        "tinfoil" => { m.partf(None, Shape::Cone(0.28, 0.5, 7), 0xd8dce0, 0, 4, Vec3::ZERO); }
        "sling" => { m.part(None, Shape::Cyl(0.04, 0.04, 0.35, 5), 0x7a5230, Vec3::new(0.0, -0.15, 0.0)); for s in [-1.0f32, 1.0] { let f = m.part(None, Shape::Cyl(0.035, 0.035, 0.3, 5), 0x7a5230, Vec3::new(s * 0.08, 0.1, 0.0)); m.rot(f, 0.0, 0.0, -s * 0.4); } }
        "spear" => { let sh = m.part(None, Shape::Cyl(0.04, 0.04, 2.4, 5), c, Vec3::ZERO); m.rot(sh, PI / 2.0, 0.0, 0.0); let tp = m.part(None, Shape::Cone(0.09, 0.4, 5), 0x3f7f2f, Vec3::new(0.0, 0.0, 1.35)); m.rot(tp, PI / 2.0, 0.0, 0.0); }
        "cannon" => { let b = m.partf(None, Shape::Cyl(0.18, 0.22, 1.1, 10), 0x3a6ea5, 0, 4, Vec3::ZERO); m.rot(b, PI / 2.0, 0.0, 0.0); m.partf(None, Shape::Sphere(0.24, 8, 6), 0x7fd4ff, 0x1a5070, 0, Vec3::new(0.0, 0.05, -0.5)); }
        "clump" => { let b = m.part(None, Shape::Sphere(0.27, 7, 5), c, Vec3::ZERO); m.scl(b, 1.1, 0.75, 1.0); for i in 0..4 { let a = i as f32 * 1.7; m.part(None, Shape::Sphere(0.12, 5, 4), 0x5a4030, Vec3::new(a.cos() * 0.2, 0.08, a.sin() * 0.18)); } }
        "rock" => { for (i, o) in [Vec3::ZERO, Vec3::new(0.16, -0.06, 0.1), Vec3::new(-0.14, -0.07, -0.08)].into_iter().enumerate() { m.part(None, Shape::Ico(if i == 0 { 0.17 } else { 0.12 }), if i == 1 { 0x9a958a } else { c }, o); } }
        "stick" => { let k = m.part(None, Shape::Cyl(0.045, 0.035, 2.4, 6), c, Vec3::ZERO); m.rot(k, PI / 2.0, 0.0, 0.0); let b = m.part(None, Shape::Cyl(0.025, 0.02, 0.35, 5), c, Vec3::new(0.0, 0.1, 0.6)); m.rot(b, 0.6, 0.0, 0.0); }
        "flail" => {
            let k = m.part(None, Shape::Cyl(0.045, 0.045, 0.6, 6), 0x6a4a2a, Vec3::new(0.0, 0.0, -0.2)); m.rot(k, PI / 2.0, 0.0, 0.0);
            for i in 0..3 { m.part(None, Shape::Sphere(0.05, 5, 4), 0x9a9aa2, Vec3::new(0.0, 0.0, 0.14 + i as f32 * 0.1)); }
            m.partf(None, Shape::Ico(0.2), c, 0, 4, Vec3::new(0.0, 0.0, 0.5));
            for (x, y, z) in [(1.0, 0.0, 0.0), (-1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, -1.0, 0.0), (0.0, 0.0, 1.0)] { let sp = m.partf(None, Shape::Cone(0.05, 0.16, 4), 0xd8dce0, 0, 4, Vec3::new(x * 0.22, y * 0.22, 0.5 + z * 0.22)); m.rot(sp, if z > 0.0 { PI / 2.0 } else { -y * 0.0 }, 0.0, if x != 0.0 { -x * PI / 2.0 } else if y < 0.0 { PI } else { 0.0 }); }
        }
        "gun" => { m.partf(None, Shape::Box(0.1, 0.12, 0.42), c, 0, 4, Vec3::new(0.0, 0.05, 0.08)); let g = m.part(None, Shape::Box(0.09, 0.22, 0.1), 0x6a4a2a, Vec3::new(0.0, -0.1, -0.08)); m.rot(g, -0.3, 0.0, 0.0); m.part(None, Shape::Cyl(0.03, 0.03, 0.1, 6), 0x222222, Vec3::new(0.0, 0.08, 0.32)); }
        "ak" => {
            m.part(None, Shape::Box(0.08, 0.12, 0.6), 0x2a2a2a, Vec3::new(0.0, 0.03, 0.1));
            m.part(None, Shape::Box(0.08, 0.13, 0.32), c, Vec3::new(0.0, -0.02, -0.33));
            let b = m.partf(None, Shape::Cyl(0.025, 0.025, 0.35, 6), 0x2a2a2a, 0, 4, Vec3::new(0.0, 0.06, 0.55)); m.rot(b, PI / 2.0, 0.0, 0.0);
            let mg = m.part(None, Shape::Box(0.06, 0.24, 0.1), 0x3a3a3a, Vec3::new(0.0, -0.16, 0.12)); m.rot(mg, 0.35, 0.0, 0.0);
            m.part(None, Shape::Box(0.07, 0.07, 0.2), c, Vec3::new(0.0, 0.0, 0.32));
        }
        "bazooka" => {
            let t = m.partf(None, Shape::Cyl(0.13, 0.13, 1.4, 10), c, 0, 2, Vec3::ZERO); m.rot(t, PI / 2.0, 0.0, 0.0);
            let f = m.part(None, Shape::Cyl(0.16, 0.13, 0.2, 10), 0x2a3a2a, Vec3::new(0.0, 0.0, 0.7)); m.rot(f, PI / 2.0, 0.0, 0.0);
            m.part(None, Shape::Box(0.07, 0.2, 0.08), 0x2a2a2a, Vec3::new(0.0, -0.18, 0.05));
            m.part(None, Shape::Box(0.05, 0.1, 0.12), 0xffd23a, Vec3::new(0.0, 0.18, 0.15));
        }
        "laser" => {
            let b = m.partf(None, Shape::Cyl(0.09, 0.07, 0.7, 10), c, 0, 4, Vec3::new(0.0, 0.0, 0.05)); m.rot(b, PI / 2.0, 0.0, 0.0);
            for i in 0..3 { let r = m.partf(None, Shape::Cyl(0.11, 0.11, 0.04, 10), 0xff3df0, 0xff3df0, 0, Vec3::new(0.0, 0.0, -0.15 + i as f32 * 0.15)); m.rot(r, PI / 2.0, 0.0, 0.0); }
            m.partf(None, Shape::Sphere(0.07, 8, 6), 0xffffff, 0xff3df0, 0, Vec3::new(0.0, 0.0, 0.42));
            m.part(None, Shape::Box(0.07, 0.18, 0.1), 0x3a3a48, Vec3::new(0.0, -0.13, -0.05));
        }
        "mud" => { m.part(None, Shape::Sphere(0.28, 7, 6), c, Vec3::ZERO); m.part(None, Shape::Cyl(0.02, 0.02, 0.2, 4), 0xffd25a, Vec3::new(0.0, 0.3, 0.0)); }
        _ => { m.part(None, Shape::Sphere(if d.r > 0.0 { d.r } else { 0.3 }, 8, 6), c, Vec3::ZERO); }
    }
    m
}

/// a bundle of sticks tied with grass
pub fn twigs(c: u32, golden: bool) -> Model {
    let mut m = Model::new();
    let c = if golden { 0xffd25a } else { c };
    for i in 0..7 {
        let a = i as f32 * 2.4; let r = if i == 0 { 0.0 } else { 0.08 };
        let k = m.part(None, Shape::Cyl(0.035, 0.03, 1.0 + (i as f32 * 1.3).sin() * 0.12, 5), c, Vec3::new((i as f32 * 0.9).sin() * 0.05, a.sin() * r, a.cos() * r));
        m.rot(k, (i as f32).sin() * 0.08, (i as f32 * 1.7).sin() * 0.12, PI / 2.0);
    }
    for x in [-0.2f32, 0.2] { let k = m.part(None, Shape::Cyl(0.13, 0.13, 0.06, 7), 0x8aa040, Vec3::new(x, 0.0, 0.0)); m.rot(k, 0.0, 0.0, PI / 2.0); }
    m
}

pub fn trophy(color: u32) -> Model {
    let mut m = Model::new();
    m.part(None, Shape::Cyl(0.3, 0.36, 0.25, 8), 0x4a3020, Vec3::new(0.0, -0.2, 0.0));
    m.partf(None, Shape::Ico(0.3), 0xffd25a, 0x7a5200, 4, Vec3::ZERO);
    let r = m.partf(None, Shape::Cyl(0.42, 0.42, 0.06, 16), color, color, 0, Vec3::ZERO); m.tag(r, "ring");
    m
}

// ---------------------------------------------------------------- enemies
/// four-legged animals (coyote, wolf, bear, lion...). Tags: head, tail, leg x4. Scale is applied by the spawner.
pub fn quad(o: &QuadO) -> Model {
    let mut m = Model::new();
    let (len, h, w) = (o.len, o.h, o.w);
    m.part(None, Shape::Box(w, h * 0.62, len), o.color, Vec3::new(0.0, h * 1.22, 0.0));
    let head = m.group(None, Vec3::new(0.0, h * 1.5, len / 2.0 + w * 0.2), "head");
    m.part(Some(head), Shape::Box(w * 0.8, w * 0.72, w * 0.8), o.color, Vec3::ZERO);
    m.part(Some(head), Shape::Box(w * 0.42, w * 0.34, w * 0.55), o.dark, Vec3::new(0.0, -w * 0.14, w * 0.6));
    for s in [-1.0f32, 1.0] {
        m.partf(Some(head), Shape::Box(w * 0.12, w * 0.1, w * 0.05), 0x111111, o.eye, 0, Vec3::new(s * w * 0.22, w * 0.1, w * 0.41));
        if o.round { m.part(Some(head), Shape::Sphere(w * 0.16, 6, 5), o.color, Vec3::new(s * w * 0.32, w * 0.38, -w * 0.1)); }
        else { m.part(Some(head), Shape::Cone(w * 0.14, w * 0.35, 4), o.dark, Vec3::new(s * w * 0.25, w * 0.5, -w * 0.1)); }
    }
    if o.mane != 0 { let mn = m.part(Some(head), Shape::Ico(w * 0.85), o.mane, Vec3::new(0.0, 0.0, -w * 0.3)); m.scl(mn, 1.15, 1.15, 0.8); }
    let tl = if o.tail >= 0.0 { o.tail } else { len * 0.45 };
    let tail = m.group(None, Vec3::new(0.0, h * 1.3, -len / 2.0), "tail"); m.rot(tail, 0.5, 0.0, 0.0);
    m.part(Some(tail), Shape::Box(w * 0.16, w * 0.16, tl), o.dark, Vec3::new(0.0, 0.0, -tl * 0.4));
    if o.spots != 0 { for i in 0..5 { m.part(None, Shape::Box(w * 1.02, h * 0.14, len * 0.1), o.spots, Vec3::new(0.0, h * (1.15 + (i as f32 * 1.7).sin() * 0.06), (i as f32 / 4.0 - 0.5) * 0.8 * len)); } }
    for (x, z) in [(-1.0f32, 1.0f32), (1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] { m.leg(None, Vec3::new(x * w * 0.32, h, z * len * 0.36), w * 0.24, h, o.dark, "leg"); }
    m
}
/// people (lumberjacks, soldiers). Tags: leg x2, arm x2
pub fn human(o: &HumanO) -> Model {
    let mut m = Model::new();
    for s in [-1.0f32, 1.0] { m.leg(None, Vec3::new(s * 0.16, 0.9, 0.0), 0.24, 0.9, o.pants, "leg"); }
    m.part(None, Shape::Box(0.62, 0.75, 0.36), o.shirt, Vec3::new(0.0, 1.28, 0.0));
    m.part(None, Shape::Box(0.38, 0.4, 0.38), o.skin, Vec3::new(0.0, 1.88, 0.0));
    for s in [-1.0f32, 1.0] { m.part(None, Shape::Box(0.06, 0.06, 0.02), 0x222222, Vec3::new(s * 0.09, 1.93, 0.19)); }
    if o.helmet != 0 { m.part(None, Shape::Box(0.46, 0.18, 0.46), o.helmet, Vec3::new(0.0, 2.12, 0.0)); }
    if o.hat != 0 { m.part(None, Shape::Box(0.4, 0.16, 0.4), o.hat, Vec3::new(0.0, 2.15, 0.0)); }
    if o.beard != 0 { m.part(None, Shape::Box(0.4, 0.24, 0.1), o.beard, Vec3::new(0.0, 1.74, 0.2)); }
    let mut arms = vec![];
    for s in [-1.0f32, 1.0] { arms.push(m.leg(None, Vec3::new(s * 0.42, 1.62, 0.0), 0.18, 0.72, o.shirt, "arm")); }
    if o.gun {
        let g = m.part(Some(arms[1]), Shape::Box(0.1, 0.14, 0.8), 0x222222, Vec3::new(0.0, -0.66, 0.2)); m.rot(g, PI / 2.0 - 1.3, 0.0, 0.0);
        for a in &arms { m.rot(*a, -1.3, 0.0, 0.0); }
    } else {
        let ax = m.group(Some(arms[1]), Vec3::new(0.0, -0.68, 0.0), "");
        let hd = m.part(Some(ax), Shape::Cyl(0.04, 0.04, 0.95, 5), 0x7a5230, Vec3::new(0.0, 0.0, 0.35)); m.rot(hd, PI / 2.0, 0.0, 0.0);
        m.partf(Some(ax), Shape::Box(0.06, 0.28, 0.22), 0xbfc4c9, 0, 4, Vec3::new(0.0, 0.12, 0.75));
    }
    m
}
pub fn tank() -> Model {
    let mut m = Model::new();
    let (gr, dk) = (0x4b5a2a, 0x2a2a26);
    m.part(None, Shape::Box(2.6, 0.9, 4.0), gr, Vec3::new(0.0, 0.95, 0.0));
    for s in [-1.0f32, 1.0] { m.part(None, Shape::Box(0.6, 0.8, 4.3), dk, Vec3::new(s * 1.45, 0.45, 0.0)); }
    let tur = m.group(None, Vec3::new(0.0, 1.7, 0.0), "turret");
    m.part(Some(tur), Shape::Box(1.6, 0.6, 1.8), gr, Vec3::ZERO);
    let b = m.part(Some(tur), Shape::Cyl(0.14, 0.14, 2.6, 8), dk, Vec3::new(0.0, 0.0, 2.0)); m.rot(b, PI / 2.0, 0.0, 0.0);
    m
}
/// flying saucers (drones, the mothership). Tag: spin (the light ring)
pub fn saucer(r: f32, glow: u32, big: bool) -> Model {
    let mut m = Model::new();
    m.partf(None, Shape::Cyl(r, r * 0.35, r * 0.28, 24), 0x9aa3ad, 0, 4, Vec3::ZERO);
    m.partf(None, Shape::Cyl(r * 0.55, r, r * 0.14, 24), 0x9aa3ad, 0, 4, Vec3::new(0.0, r * 0.2, 0.0));
    m.partf(None, Shape::Hemi(r * 0.4, 16, 8), 0x7fe8ff, 0x2aa0c0, 2, Vec3::new(0.0, r * 0.26, 0.0));
    let ring = m.group(None, Vec3::ZERO, "spin");
    let n = if big { 18 } else { 6 };
    for i in 0..n { let a = i as f32 / n as f32 * 2.0 * PI; m.partf(Some(ring), Shape::Sphere(r * 0.07, 6, 5), glow, glow, 0, Vec3::new(a.cos() * r * 0.92, 0.0, a.sin() * r * 0.92)); }
    m.partf(None, Shape::Cyl(r * 0.3, r * 0.3, 0.05, 16), glow, glow, 0, Vec3::new(0.0, -r * 0.15, 0.0));
    m
}
pub fn enemy_model(b: &EBody) -> Model {
    match b { EBody::Quad(o) => quad(o), EBody::Human(o) => human(o), EBody::Tank => tank(), EBody::Saucer(r, g, big) => saucer(*r, *g, *big) }
}
pub fn raft() -> Model {
    let mut m = Model::new();
    for i in 0..5 { let l = m.part(None, Shape::Cyl(0.2, 0.2, 3.0, 7), 0x8a5a33, Vec3::new((i as f32 - 2.0) * 0.42, 0.0, 0.0)); m.rot(l, PI / 2.0, 0.0, 0.0); }
    m.part(None, Shape::Cyl(0.06, 0.06, 2.4, 5), 0x5a3b22, Vec3::new(0.0, 1.2, 0.0));
    m.part(None, Shape::Box(1.4, 1.2, 0.04), 0xf2e8d0, Vec3::new(0.0, 1.6, 0.05));
    m
}
