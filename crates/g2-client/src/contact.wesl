// The soft dark patches under what stands on the ground (`contact.rs`), drawn twice over: first the
// light that each leaves goes into the picture's alpha, where the darkest of several counts and not
// their sum; then the picture is darkened by that, and its alpha is 1 again.

import bevy_pbr::render::forward_io::VertexOutput;

/// Less red is lost than blue, as in this sun's shadows, or a patch looks grey on sand.
const WARM: vec3<f32> = vec3(0.2, 0.09, 0.0);

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    // From the middle of the box, half its size, how far it reaches and how dark it is.
    let at = abs(in.uv);
    let half = in.color.xy;
    let reach = in.color.z;
    let r = clamp(in.uv_b.x, min(reach, min(half.x, half.y)), min(half.x, half.y));
    let q = at - half + r;
    let away = length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - r;
    let k = clamp(1.0 - away / reach, 0.0, 1.0);
    let dark = in.color.w * k * k;
@if(DARKEN)
    return vec4(WARM * dark, 1.0);
@else
    return vec4(0.0, 0.0, 0.0, 1.0 - dark);
}
