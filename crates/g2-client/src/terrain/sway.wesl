// Plants in the wind (`sway.rs`): Bevy's vertex shader for a plain mesh, for the picture and for
// the shadow pass alike, with every point moved by as much as it gives. That is what its vertex
// colour's alpha lacks to 1, in the plant's own units, so whatever isn't marked stands still.
// After the leaves of ez-tree in that three waves of different speed add up, out of step from
// plant to plant.

import bevy_pbr::render::{
    mesh_functions,
    view_transformations::position_world_to_clip,
};

@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::{Vertex, VertexOutput, decompress_vertex};
@else
import bevy_pbr::render::forward_io::{Vertex, VertexOutput, decompress_vertex};

// Where the wind blows to and how hard; how far the three waves have run.
@group(constants::MATERIAL_BIND_GROUP) @binding(103)
var wind_texture: texture_2d<f32>;

// How far the wind moves a point of a plant rooted at `root`, for each unit that it gives.
fn blown(p: vec3<f32>, root: vec2<f32>) -> vec3<f32> {
    let wind = textureLoad(wind_texture, vec2(0, 0), 0);
    let run = textureLoad(wind_texture, vec2(1, 0), 0).xyz;
    let gust = wind.z;
    // Neighbours are out of step. Litter shares one root a patch: there the place alone tells
    // the reeds apart.
    let own = dot(root, vec2(1.7, 2.3));
    let along = sin(run.x + own - dot(p.xz, wind.xy) * 0.25);
    let across = sin(run.y + own * 1.7 + dot(p, vec3(0.5, 0.3, -0.4)));
    let leaves = sin(run.z + own + dot(p, vec3(1.9, 1.3, 2.3)));
    // It leans before a gust and swings about that.
    let lean = 0.7 * gust + (0.14 + 0.26 * gust) * along + (0.03 + 0.07 * gust) * leaves;
    let sideways = (0.09 + 0.16 * gust) * across;
    return vec3(wind.x * lean - wind.y * sideways, 0.0, wind.y * lean + wind.x * sideways);
}

@vertex
fn vertex(packed: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let vertex = decompress_vertex(packed, packed.instance_index);
    let world_from_local = mesh_functions::get_world_from_local(packed.instance_index);
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4(vertex.position, 1.0));
@if(VERTEX_COLORS) {
    let gives = (1.0 - vertex.color.a) * length(world_from_local[0].xyz);
    let moved = blown(out.world_position.xyz, world_from_local[3].xz) * gives;
    out.world_position = vec4(out.world_position.xyz + moved, 1.0);
    out.color = vec4(vertex.color.rgb, 1.0);
}
    out.position = position_world_to_clip(out.world_position.xyz);
@if(PREPASS_PIPELINE && UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(VERTEX_NORMALS && (!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS))
    out.world_normal = mesh_functions::mesh_normal_local_to_world(vertex.normal, packed.instance_index);
@if(VERTEX_UVS_A)
    out.uv = vertex.uv;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = packed.instance_index;
    return out;
}
