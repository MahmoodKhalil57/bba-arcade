// Sky: a banded gradient with a hard pixel sun, pixel clouds drifting slowly, and stars on night rivers.
import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::{globals, view},
};

struct Sky {
    zenith: vec4<f32>,
    horizon: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_col: vec4<f32>,
    // rgb: cloud colour, a: how cloudy
    cloud: vec4<f32>,
    // x: night
    misc: vec4<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> sky: Sky;

fn hash2(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(hash2(i), hash2(i + vec2<f32>(1.0, 0.0)), u.x);
    let b = mix(hash2(i + vec2<f32>(0.0, 1.0)), hash2(i + vec2<f32>(1.0, 1.0)), u.x);
    return mix(a, b, u.y);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let dir = normalize(in.world_position.xyz - view.world_position);
    // pixel crunch: snap the view direction to a coarse grid
    let q = floor(dir * 190.0) / 190.0;
    let k = smoothstep(-0.05, 0.55, q.y);
    let jitter = (hash2(floor(q.xz * 40.0)) - 0.5) * 0.02;
    let kb = clamp(floor((k + jitter) * 7.0) / 7.0, 0.0, 1.0);
    var col = mix(sky.horizon.rgb, sky.zenith.rgb, kb);
    // sun: soft glow, then a hard disc
    let sd = dot(normalize(q), sky.sun_dir.xyz);
    col = mix(col, sky.sun_col.rgb, smoothstep(0.95, 1.0, sd) * 0.3);
    if sd > 0.9978 {
        col = sky.sun_col.rgb * 3.0;
    }
    // clouds, projected onto a flat layer overhead
    if dir.y > 0.01 {
        let cp = q.xz / (q.y + 0.18) * 1.3 + vec2<f32>(globals.time * 0.012, globals.time * 0.004);
        let c = vnoise(cp * 0.9) * 0.65 + vnoise(cp * 2.3) * 0.35;
        let cq = floor(c * 5.0) / 5.0;
        let a = smoothstep(0.52, 0.8, cq) * sky.cloud.a * smoothstep(0.01, 0.18, dir.y);
        col = mix(col, sky.cloud.rgb, a);
    }
    // stars
    if sky.misc.x > 0.5 && dir.y > 0.04 {
        let s = hash2(floor(q.xz / (q.y + 0.3) * 150.0));
        if s > 0.9965 {
            col = col + vec3<f32>(1.0, 1.0, 1.0) * (s - 0.9965) * 500.0 * dir.y;
        }
    }
    return vec4<f32>(col, 1.0);
}
