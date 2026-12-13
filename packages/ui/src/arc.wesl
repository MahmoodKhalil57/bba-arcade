// An arc or ring for UI nodes: a stroke of `p.y` px around the node's centre, drawn clockwise from 12 o'clock up to
// `p.x` (0..1) of a full turn. p.z: radius in px (0 = fit the node). Antialiased by one pixel.
import bevy_ui_render::ui_vertex_output::UiVertexOutput;

@group(1) @binding(0) var<uniform> color: vec4<f32>;
@group(1) @binding(1) var<uniform> p: vec4<f32>;

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let px = (in.uv - vec2<f32>(0.5, 0.5)) * in.size;
    let r = length(px);
    let half = p.y * 0.5;
    var rad = p.z;
    if (rad <= 0.0) { rad = min(in.size.x, in.size.y) * 0.5 - half - 1.0; }
    let ring = 1.0 - smoothstep(half - 0.75, half + 0.75, abs(r - rad));
    var a = atan2(px.x, -px.y) / 6.2831853;
    if (a < 0.0) { a = a + 1.0; }
    let on = select(0.0, 1.0, a <= p.x || p.x >= 0.999);
    return vec4<f32>(color.rgb, color.a * ring * on);
}
