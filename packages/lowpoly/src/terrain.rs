//! Heightfield terrain from any `height(x, z)` function: a flat-shaded, vertex-coloured render mesh and (with the
//! `rapier` feature) the matching Rapier heightfield collider. Both span `size` metres centred on the origin, with
//! `seg` quads per side.
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

/// a flat-shaded grid mesh; `color(x, z, h)` picks each vertex colour (linear RGB)
pub fn mesh(size: f32, seg: usize, height: impl Fn(f32, f32) -> f32, color: impl Fn(f32, f32, f32) -> LinearRgba) -> Mesh {
    let n = seg + 1;
    let es = size / seg as f32;
    let mut pos = Vec::with_capacity(n * n);
    let mut col = Vec::with_capacity(n * n);
    for j in 0..n {
        for i in 0..n {
            let x = -size / 2.0 + i as f32 * es;
            let z = -size / 2.0 + j as f32 * es;
            let h = height(x, z);
            pos.push([x, h, z]);
            let c = color(x, z, h);
            col.push([c.red, c.green, c.blue, 1.0]);
        }
    }
    let mut idx = Vec::with_capacity(seg * seg * 6);
    for j in 0..seg { for i in 0..seg {
        let a = (j * n + i) as u32; let b = a + 1; let c = a + n as u32; let d = c + 1;
        idx.extend_from_slice(&[a, c, b, b, c, d]);
    } }
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
    m.insert_indices(Indices::U32(idx));
    m.duplicate_vertices();
    m.compute_flat_normals();
    m
}

/// the Rapier collider for the same grid as [`mesh`]
#[cfg(feature = "rapier")]
pub fn collider(size: f32, seg: usize, height: impl Fn(f32, f32) -> f32) -> bevy_rapier3d::prelude::Collider {
    let n = seg + 1;
    let es = size / seg as f32;
    // parry: rows run along z, columns along x, column-major storage
    let mut hs = Vec::with_capacity(n * n);
    for j in 0..n { for i in 0..n { hs.push(height(-size / 2.0 + j as f32 * es, -size / 2.0 + i as f32 * es)); } }
    bevy_rapier3d::prelude::Collider::heightfield(hs, n, n, Vec3::new(size, 1.0, size))
}
