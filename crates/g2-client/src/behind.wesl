// What a building hides of a unit (`behind.rs`), in the unit's team colour. Each pixel is worked out
// from the line of sight alone, not from the piece being drawn, so that all pieces of a unit come to
// the same depth and only the first of them paints.

import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::view,
    view_transformations::{frag_coord_to_ndc, position_ndc_to_world, position_world_to_ndc},
};
@if(TONEMAP_IN_SHADER) import bevy_core_pipeline::tonemapping::tone_mapping;

struct Hidden {
    color: vec4<f32>,
    count: vec4<u32>,
    own: mat4x4<f32>,
    walls: array<mat4x4<f32>, 4>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> hidden: Hidden;

struct Painted {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
}

/// How far along `way` from `eye` one enters and leaves the box `into` leads to; it is missed if one
/// would leave before entering.
fn through(into: mat4x4<f32>, eye: vec3<f32>, way: vec3<f32>) -> vec2<f32> {
    let a = (into * vec4(eye, 1.0)).xyz;
    var d = (into * vec4(way, 0.0)).xyz;
    d = select(d, vec3(1e-7), abs(d) < vec3(1e-7));
    let s = (vec3(-1.0) - a) / d;
    let t = (vec3(1.0) - a) / d;
    let near = min(s, t);
    let far = max(s, t);
    return vec2(max(max(near.x, near.y), near.z), min(min(far.x, far.y), far.z));
}

@fragment
fn fragment(in: VertexOutput) -> Painted {
    let eye = view.world_position;
    let ndc = frag_coord_to_ndc(in.position);
    let way = normalize(position_ndc_to_world(vec3(ndc.xy, 1.0)) - eye);
    let own = through(hidden.own, eye, way);
    // The far side of the last building before the unit.
    var behind = -1.0;
    for (var k = 0u; k < hidden.count.x; k++) {
        let wall = through(hidden.walls[k], eye, way);
        if wall.x < wall.y && wall.x < own.x {
            behind = max(behind, wall.y);
        }
    }
    if own.x > own.y || behind < 0.0 {
        discard;
    }

    var out: Painted;
    // What was drawn here must be nearer than this: the unit itself and what stands between the
    // building and it are not.
    out.depth = position_world_to_ndc(eye + way * min(own.x, behind)).z;
    out.color = hidden.color;
@if(TONEMAP_IN_SHADER)
    out.color = tone_mapping(out.color, view.color_grading);
    return out;
}
