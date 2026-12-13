// Grass: blades sway in the wind and bend away from players walking through them.
// uv.y runs 0 at the root to 1 at the tip; the fragment stage is the standard one (vertex colours).
import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput, decompress_vertex},
    mesh_functions,
    view_transformations::position_world_to_clip,
    mesh_view_bindings::globals,
};

struct GrassExt {
    // xyz: a point the grass bends away from (a player's feet), w: 1 if used
    players: array<vec4<f32>, 8>,
    // x: wind strength
    wind: vec4<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> grass: GrassExt;

@vertex
fn vertex(v: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let u = decompress_vertex(v, v.instance_index);
    let wfl = mesh_functions::get_world_from_local(v.instance_index);
    var wp = mesh_functions::mesh_position_local_to_world(wfl, vec4<f32>(u.position, 1.0));
    var w = 0.0;
@if(VERTEX_UVS_A)
    w = u.uv.y;
    let w2 = w * w;
    let t = globals.time;
    let ph = wp.x * 0.15 + wp.z * 0.11;
    wp.x = wp.x + sin(t * 2.8 + ph) * 0.13 * w2 * grass.wind.x;
    wp.z = wp.z + cos(t * 2.1 + ph * 1.3) * 0.06 * w2 * grass.wind.x;
    for (var i = 0; i < 8; i = i + 1) {
        let p = grass.players[i];
        if p.w < 0.5 {
            continue;
        }
        let d = wp.xz - p.xz;
        let dist = length(d);
        let k = (1.0 - smoothstep(0.25, 1.3, dist)) * w * step(abs(wp.y - p.y), 1.6);
        if k > 0.0 {
            let dir = d / max(dist, 0.001);
            wp.x = wp.x + dir.x * k * 0.5;
            wp.z = wp.z + dir.y * k * 0.5;
            wp.y = wp.y - k * 0.3;
        }
    }
    out.world_position = wp;
    out.position = position_world_to_clip(wp.xyz);
    out.world_normal = vec3<f32>(0.0, 1.0, 0.0);
@if(VERTEX_UVS_A)
    out.uv = u.uv;
@if(VERTEX_COLORS)
    out.color = u.color;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = v.instance_index;
    return out;
}
