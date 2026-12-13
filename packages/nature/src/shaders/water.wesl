// Water: two crossing sines (the same ones buoyancy uses), a depth tint read from a baked ground-height
// texture, foam where the water meets the bank, and pixel sparkles. Pixel-quantized on purpose (the "crunch").
import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    mesh_functions,
    view_transformations::position_world_to_clip,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    mesh_view_bindings::globals,
};

struct WaterExt {
    shallow: vec4<f32>,
    deep: vec4<f32>,
    foam: vec4<f32>,
    // x: terrain size (m), y: height texture size (texels), z: wave scale
    info: vec4<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> water: WaterExt;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var height_tex: texture_2d<f32>;

fn wave(p: vec2<f32>, t: f32) -> f32 {
    return sin(p.x * 0.88 + t) * 0.03 + sin(p.y * 0.5 - t * 1.9) * 0.05;
}

fn hash2(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

fn ground(xz: vec2<f32>) -> f32 {
    let n = i32(water.info.y);
    let uv = (xz / water.info.x + 0.5) * f32(n - 1);
    let c = clamp(vec2<i32>(round(uv)), vec2<i32>(0, 0), vec2<i32>(n - 1, n - 1));
    return textureLoad(height_tex, c, 0).r;
}

@vertex
fn vertex(v: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let u = decompress_vertex(v, v.instance_index);
    let wfl = mesh_functions::get_world_from_local(v.instance_index);
    var wp = mesh_functions::mesh_position_local_to_world(wfl, vec4<f32>(u.position, 1.0));
    let t = globals.time;
    wp.y = wp.y + wave(wp.xz, t) * water.info.z;
    let dx = cos(wp.x * 0.88 + t) * 0.88 * 0.03 * water.info.z;
    let dz = cos(wp.z * 0.5 - t * 1.9) * 0.5 * 0.05 * water.info.z;
    out.world_position = wp;
    out.position = position_world_to_clip(wp.xyz);
    out.world_normal = normalize(vec3<f32>(-dx, 1.0, -dz));
@if(VERTEX_UVS_A)
    out.uv = u.uv;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = v.instance_index;
    return out;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let xz = in.world_position.xz;
    let t = globals.time;
    let depth = in.world_position.y - ground(xz);
    let px = floor(xz * 4.0) * 0.25;
    let n = hash2(px);
    let d = clamp(depth / 1.8 + (n - 0.5) * 0.1, 0.0, 1.0);
    let band = floor(d * 5.0) * 0.2;
    let col = mix(water.shallow.rgb, water.deep.rgb, band);
    // foam: a pulsing band where the water meets the bank
    let fw = 0.2 + 0.08 * sin(t * 2.2 + n * 6.28);
    let foam = select(0.0, 1.0, depth < fw);
    // sparkles: pixel cells that blink
    let sp = hash2(floor(xz * 3.0) + vec2<f32>(floor(t * 1.5), 0.0));
    let sparkle = select(0.0, 1.0, sp > 0.992) * (1.0 - foam);
    pbr_input.material.base_color = vec4<f32>(col, mix(water.shallow.a, water.deep.a, d));
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    let k = max(foam * 0.85, sparkle * 0.6);
    out.color = vec4<f32>(mix(out.color.rgb, water.foam.rgb, k), max(out.color.a, foam * 0.95));
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
