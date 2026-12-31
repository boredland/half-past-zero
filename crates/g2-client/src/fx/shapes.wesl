// The firestorm and the orbital cannon's beam (`shapes.rs`), a part of either at a time: the wall
// of flames and the fire on the ground inside it, the shaft of light and what its foot does to the
// ground. Then what goes off (`bursts.rs`): a big blast's ball of fire and the front it sends along
// the ground, an electromagnetic pulse, and arcs that jump about a hull or along a line. All of it is flame or light worked out from one sheet of noise that slides past as the
// match goes on.

import bevy_pbr::render::{
    forward_io::{Vertex, decompress_vertex},
    mesh_functions::get_world_from_local,
    mesh_view_bindings::view,
    view_transformations::position_world_to_clip,
};
@if(TONEMAP_IN_SHADER) import bevy_core_pipeline::tonemapping::tone_mapping;

const TAU: f32 = 6.2831853;

struct Shape {
    // Its middle on the ground, and how far it hurts.
    at: vec4<f32>,
    // x: seconds it has been there; y: how much of it is there, 0 to 1; z: where in the noise it
    // begins, so that no two are alike; w: how high its flames are.
    now: vec4<f32>,
    // The ground from its middle outwards, over `at.y`: sixteen points on each of four rings.
    ground: array<vec4<f32>, 16>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> shape: Shape;
@group(constants::MATERIAL_BIND_GROUP) @binding(1)
var noise_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2)
var noise_sampler: sampler;

struct Drawn {
    @builtin(position) position: vec4<f32>,
    // Which way round it is (0 to 1), and how far up or out.
    @location(0) place: vec2<f32>,
    // Which of the wall's sheets.
    @location(1) @interpolate(flat) sheet: f32,
@if(BALL)
    // Where on the ball, in its own size, and which way that faces.
    @location(2) body: vec3<f32>,
@if(BALL)
    @location(3) normal: vec3<f32>,
}

/// Noise on a body instead of a plane: laid on from three sides.
fn around(p: vec3<f32>, n: vec3<f32>) -> vec4<f32> {
    let w = n * n * n * n;
    let q = p + shape.now.z;
    return (textureSampleLevel(noise_texture, noise_sampler, q.zy, 0.0) * w.x
        + textureSampleLevel(noise_texture, noise_sampler, q.xz, 0.0) * w.y
        + textureSampleLevel(noise_texture, noise_sampler, q.xy, 0.0) * w.z) / (w.x + w.y + w.z);
}

fn chance(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.547);
}

/// A way out of a hull's middle, never downwards.
fn outwards(pick: vec2<f32>) -> vec3<f32> {
    let a = chance(pick) * TAU;
    let up = chance(pick + 3.1);
    return vec3(sin(a) * (1.1 - up), up, cos(a) * (1.1 - up));
}

/// Joint `k` of an arc over a hull that fills a box one wide to each side and one high: from one
/// spot on it to another by way of its top.
fn joint(k: f32, pick: vec2<f32>) -> vec3<f32> {
    let way = normalize(mix(outwards(pick), outwards(pick + 5.3), k) + vec3(0.0, 0.25, 0.0));
    let off = vec3(chance(pick + k * 9.1), chance(pick + k * 7.3), chance(pick + k * 5.7)) - 0.5;
    return way * vec3(0.95, 1.1, 0.95) * (0.95 + 0.2 * sin(k * TAU * 0.5)) + off * vec3(0.30, 0.26, 0.30);
}

fn height(ring: u32, spoke: u32) -> f32 {
    let k = ring * 16u + spoke % 16u;
    return shape.ground[k / 4u][k % 4u];
}

/// How high the ground is `out` (of its reach) from the middle, `round` of the way round.
fn ground_at(round: f32, out: f32) -> f32 {
    let s = fract(round) * 16.0;
    let spoke = u32(s);
    let r = clamp(out / 1.2 * 4.0, 0.0, 4.0);
    let ring = min(u32(r), 3u);
    let outer = mix(height(ring, spoke), height(ring, spoke + 1u), fract(s));
    var inner = 0.0;
    if ring > 0u {
        inner = mix(height(ring - 1u, spoke), height(ring - 1u, spoke + 1u), fract(s));
    }
    return mix(inner, outer, r - f32(ring));
}

@vertex
fn vertex(packed: Vertex) -> Drawn {
    let v = decompress_vertex(packed, packed.instance_index);
    var out: Drawn;
    let at = shape.at.xyz;
    let reach = shape.at.w;
    var p = at;
@if(ARC) {
    // Each arc jumps to somewhere else a dozen times a second, and isn't there every time.
    let model = get_world_from_local(packed.instance_index);
    let arc = v.uv.y;
    let beat = shape.now.x * 13.0 + arc * 0.37;
    let pick = vec2(floor(beat) % 61.0 + arc * 3.0, fract(floor(model[3].x + model[3].z) * 0.137) * 7.0);
    let ends = array<f32, 2>(v.uv.x, v.uv.x + 1.0 / 12.0);
    var spots: array<vec3<f32>, 2>;
    for (var i = 0u; i < 2u; i += 1u) {
        let k = ends[i];
@if(HULL)
        spots[i] = (model * vec4(joint(k, pick), 1.0)).xyz;
@if(!HULL) {
        let slack = sin(clamp(k, 0.0, 1.0) * TAU * 0.5);
        let off = vec3(chance(pick + k * 9.1), chance(pick + k * 7.3), chance(pick + k * 5.7)) - 0.5;
        spots[i] = (model * vec4(0.0, 0.0, k, 1.0)).xyz + off * (1.0 + arc * 0.6) * min(slack * 3.0, 1.0);
    }
    }
    p = spots[0];
    let side = normalize(cross(spots[1] - spots[0], view.world_position - p));
    // As wide on the screen from far away as it takes to be seen.
    let far = clamp(distance(view.world_position, p) / 105.0, 0.7, 2.0);
@if(HULL)
    let there = step(0.35, chance(pick + 11.0));
@if(!HULL)
    let there = step(arc * 0.3, chance(pick + 11.0));
    p += side * v.position.z * 0.34 * far * there;
    out.place = vec2(v.position.z, 1.0 - 0.7 * fract(beat));
    out.sheet = 0.0;
}
@if(BALL) {
    let turned = get_world_from_local(packed.instance_index)[2];
    let round = (v.uv.x + atan2(turned.x, turned.z) / TAU) * TAU;
    let way = vec3(sin(round), 0.0, cos(round));
    let age = shape.now.x / shape.now.w;
    let grown = 1.0 - exp(-age * 9.0);
    var n = way * sin(v.uv.y * TAU * 0.5) - vec3(0.0, cos(v.uv.y * TAU * 0.5), 0.0);
    var body = n * (0.28 + 0.62 * grown);
    var lift = (0.28 + 0.62 * grown) * 0.30 + age * 0.40;
    if shape.ground[0].x > 1.5 {
        // A mushroom: a stem that spreads at its foot, and a cap that rolls out over it.
        let tall = 0.35 + 1.75 * (1.0 - exp(-age * 5.0));
        let cap = 0.35 + 0.72 * (1.0 - exp(-age * 4.0));
        lift = 0.0;
        if v.uv.y < 0.45 {
            let h = v.uv.y / 0.45;
            n = way;
            body = way * (0.17 + 0.45 * exp(-h * 8.0) * grown + 0.10 * h * h) + vec3(0.0, h * tall * 0.86, 0.0);
        } else {
            let a = (v.uv.y - 0.45) / 0.55 * TAU * 0.5;
            n = normalize(way * sin(a) - vec3(0.0, cos(a), 0.0));
            body = way * mix(0.27, cap, sin(a)) * step(a, 3.13)
                + vec3(0.0, tall - cos(a) * cap * 0.52 + 0.10 * (1.0 - sin(a)) * step(a, 1.57), 0.0);
        }
    }
    // It swells out in lumps that climb as it rolls over.
    let lumps = around(body * 0.24 - vec3(0.0, age * 0.16, 0.0), n);
    let small = around(body * 0.55 - vec3(0.0, age * 0.30, 0.0), n);
    body += n * ((lumps.r - 0.5) * 0.44 + (small.g - 0.5) * 0.18) * min(length(body) * 1.5, 1.0);
    p += body * reach + vec3(0.0, lift * reach, 0.0);
    out.place = v.uv;
    out.sheet = 0.0;
    out.body = body;
    out.normal = n;
}
@if(SHAFT) {
    // A band that stands upright and turns to face the eye.
    let side = normalize(cross(vec3(0.0, 1.0, 0.0), view.world_position - at));
    let up = v.position.y * shape.now.w;
    p += side * v.position.x * reach + vec3(0.0, up, 0.0);
    out.place = vec2(v.uv.x, up);
    out.sheet = 0.0;
}
@if(ROUND) {
    // The mesh is turned to the eye, so that its far side is drawn first; the flames are not.
    let turned = get_world_from_local(packed.instance_index)[2];
    let round = v.uv.x + atan2(turned.x, turned.z) / TAU + 1.0;
    let way = vec2(sin(round * TAU), cos(round * TAU));
    var wide = length(v.position.xz);
    var up = 0.12;
@if(WALL) {
    let h = v.position.y;
    // Two sheets lean inwards from where it hurts, in and out a little as the ground burns; the
    // third is the funnel they feed.
    let uneven = sin(round * TAU * 5.0 + shape.now.x * 0.9) + sin(round * TAU * 11.0 - shape.now.x * 1.7);
    wide = 0.985 - 0.10 * v.uv.y + 0.012 * uneven - 0.22 * h * h;
    up = h * shape.now.w;
    if v.uv.y > 1.5 {
        wide = 0.12 + 0.10 * exp(-h * 7.0) + 0.17 * h * h;
        up = h * shape.now.w * 2.8;
    }
    // Where the ground falls away between two spokes, the flames still reach it.
    up -= (1.0 - h) * 0.3;
}
    p += vec3(way.x * wide * reach, ground_at(round, wide) + up, way.y * wide * reach);
    out.place = vec2(round, v.position.y);
@if(!WALL)
    out.place.y = wide;
    out.sheet = v.uv.y;
}
    out.position = position_world_to_clip(p);
@if(GROUND) {
    // A hand's breadth nearer than the ground it lies on, whatever bumps that has.
    let nearer = position_world_to_clip(p + normalize(view.world_position - p) * 0.7);
    out.position.z = nearer.z / nearer.w * out.position.w;
}
    return out;
}

/// The place `out` from the middle and `round` it, turned by `by`: noise laid out by this doesn't
/// run together in the middle.
fn flat_place(round: f32, out: f32, by: f32) -> vec2<f32> {
    let a = round * TAU + by;
    return vec2(sin(a), cos(a)) * out * shape.at.w;
}

fn noise(p: vec2<f32>) -> vec4<f32> {
    return textureSample(noise_texture, noise_sampler, p + shape.now.z);
}

@if(PULSE)
/// Bolts from the middle outwards, one in each of `many` slices of the way round, with `bends` bends.
fn bolts(round: f32, out: f32, many: f32, bends: f32, beat: f32) -> f32 {
    let place = fract(round) * many;
    let slice = floor(place);
    let k = floor(out * bends);
    let pick = vec2(slice + beat * 1.3, k * 1.7 + beat);
    let ends = vec2(chance(pick), chance(pick + vec2(0.0, 1.7)));
    // How far off it is, in the world's own measure and square to the way it runs there.
    let wide = TAU / many * out;
    let slant = 0.64 * (ends.y - ends.x) * wide * bends;
    let off = (place - slice - 0.18 - 0.64 * mix(ends.x, ends.y, fract(out * bends))) * wide * shape.at.w
        / sqrt(1.0 + slant * slant);
    let there = step(0.55, chance(vec2(slice, beat))) * step(0.25, chance(pick + 7.7));
    return (exp(-off * off / 0.035) + 0.16 * exp(-off * off / 0.6)) * there * smoothstep(0.03, 0.12, out);
}

/// The colour of fire by how hot it is.
fn fire(heat: f32) -> vec3<f32> {
    let red = mix(vec3(0.10, 0.010, 0.002), vec3(1.2, 0.17, 0.01), smoothstep(0.0, 0.35, heat));
    let yellow = mix(red, vec3(2.2, 0.70, 0.07), smoothstep(0.3, 0.7, heat));
    return mix(yellow, vec3(3.4, 1.9, 0.5), smoothstep(0.7, 1.0, heat));
}

/// The colour of the beam's light by how strong it is.
fn plasma(heat: f32) -> vec3<f32> {
    let blue = mix(vec3(0.02, 0.10, 0.30), vec3(0.25, 0.75, 1.7), smoothstep(0.0, 0.5, heat));
    return mix(blue, vec3(3.0, 3.4, 3.8), smoothstep(0.5, 1.0, heat));
}

@fragment
fn fragment(in: Drawn) -> @location(0) vec4<f32> {
    let t = shape.now.x;
    let u = in.place.x;
    let v = in.place.y;
    var glow = vec3(0.0);
    // How much of what lies behind it hides.
    var cover = 0.0;

@if(WALL) {
    let funnel = in.sheet > 1.5;
    let twist = select(0.10, 0.35, funnel);
    let turn = select(0.045, 0.16, funnel) * t;
    let wraps = select(5.0, 2.0, funnel);
    let tall = select(0.42, 1.0, funnel);
    // The whole pattern leans round as it climbs, and climbs as it turns.
    let p = vec2((u - turn - twist * v * tall) * wraps + in.sheet * 0.37, v * tall);
    let bend = noise(p * vec2(1.0, 0.8) - vec2(0.0, t * 0.55)).rg - 0.5;
    let big = noise(p * vec2(1.0, 0.9) + bend * 0.25 - vec2(0.0, t * 0.85));
    let fine = noise(p * vec2(3.0, 1.7) + bend * 0.35 - vec2(0.31, t * 1.7));
    // Tongues of all heights, the tallest where the big noise is strongest.
    let tongue = big.r * 0.62 + fine.g * 0.38;
    let foot = smoothstep(0.0, select(0.16, 0.3, funnel), v);
    let heat = (tongue - 0.33 - v * v * 0.40 - v * 0.12) * 2.2 + (1.0 - v) * 0.08;
    let there = smoothstep(0.0, 0.35, heat) * foot * (1.0 - smoothstep(0.8, 1.0, v));
    glow = fire(clamp(heat, 0.0, 1.0)) * there * select(0.85, 0.6, funnel);
    cover = there * 0.40;
}

@if(FIRE) {
    // Patches that turn with the wall, the inner ones faster, and a ragged line of them as far as it
    // hurts.
    let p = flat_place(u, v, -t * 0.30 - (1.0 - v) * 1.1) / 21.0;
    let bend = noise(p * 1.3 + vec2(0.0, t * 0.22)).rg - 0.5;
    let big = noise(p + bend * 0.30);
    let fine = noise(p * 2.7 + bend * 0.45 + vec2(t * 0.11, t * 0.31));
    let n = big.g * 0.6 + fine.r * 0.4;
    let edge = 1.0 - smoothstep(0.96, 1.03, v + (fine.g - 0.5) * 0.08);
    let rim = smoothstep(0.78, 0.97, v) * edge;
    let heat = (n - 0.56) * 2.2 + rim * 0.42;
    let there = smoothstep(0.0, 0.45, heat) * edge;
    glow = fire(clamp(heat, 0.0, 0.8)) * there * 0.8;
    // The ground is burnt black under it.
    cover = max(there * 0.5, edge * (0.42 + 0.35 * big.r));
}

@if(SHAFT) {
    let x = abs(u);
    // Light that runs down it, in long streaks.
    let run = noise(vec2(u * 0.16 + 0.5, v * 0.012 + t * 1.5));
    let quick = noise(vec2(u * 1.7, v * 0.011 + t * 2.3));
    let pulse = 0.85 + 0.3 * (run.r - 0.5) + 0.12 * sin(v * 0.35 + t * 40.0);
    let wide = 0.10 * pulse;
    let core = exp(-pow(x / wide, 2.0));
    let sheath = exp(-pow(x / (0.27 + 0.10 * (run.g - 0.5)), 2.0));
    let threads = smoothstep(0.50, 0.85, quick.b) * sheath * sheath;
    glow = vec3(3.0, 3.3, 3.6) * core + vec3(0.04, 0.26, 0.95) * sheath * (0.25 + 1.1 * run.b)
        + vec3(0.45, 1.2, 2.6) * threads * 0.8;
    // It ends round, as something with a round foot does.
    let end = smoothstep(0.0, 0.25, v / shape.at.w + 0.25 - 2.5 * x * x);
    glow *= end;
    cover = (core * 0.75 + sheath * 0.25) * end;
}

@if(FOOT) {
    let out = v;
    let p = vec2(u * 4.0, out * 0.5 - t * 0.9);
    let bend = noise(vec2(u * 3.0, out * 0.4 - t * 0.35)).rg - 0.5;
    let big = noise(p + bend * 0.2);
    let fine = noise(p * vec2(3.0, 1.3) + bend * 0.3);
    // The cracks lie still while the foot passes over them.
    let crack = noise((flat_place(u, out, 0.0) + shape.at.xz) / 13.0);
    let far = out + (fine.g - 0.5) * 0.07 + (crack.g - 0.5) * 0.10;
    let edge = 1.0 - smoothstep(0.94, 1.0, far);
    let rim = smoothstep(0.80, 0.95, far) * edge;
    let middle = exp(-pow(out / 0.26, 2.0));
    let streaks = smoothstep(0.45, 0.9, big.b * 0.6 + fine.b * 0.5) * (1.0 - out * 0.8);
    // White-hot where the light falls, a pale haze outwards, and the earth itself glowing in between.
    let ember = smoothstep(0.55, 0.85, crack.b) * edge * (1.0 - smoothstep(0.3, 1.05, out));
    // Where it hurts ends in a line of earth that has just caught fire, hotter here than there.
    let front = rim * smoothstep(0.35, 0.75, crack.r * 0.8 + fine.r * 0.25);
    let light = middle * 1.2 + streaks * 0.5;
    glow = plasma(clamp(light, 0.0, 1.0)) * clamp(light * 1.3, 0.0, 1.0) * edge
        + fire(0.6 * ember) * ember + fire(0.30 + 0.45 * front) * rim * (0.35 + 0.6 * front);
    cover = edge * (0.62 + 0.30 * middle);
}

@if(BALL) {
    let age = t / shape.now.w;
    let kind = shape.ground[0].x;
    let n = normalize(in.normal);
    let rolls = vec3(0.0, age, 0.0);
    let big = around(in.body * 0.24 - rolls * 0.16, n);
    let fine = around(in.body * 0.62 + (big.rgb - 0.5) * 0.10 - rolls * 0.34, n);
    let grain = around(in.body * 1.5 + (fine.rgb - 0.5) * 0.12 - rolls * 0.5, n);
    // Fire shows deep in the folds long after the outside has turned to soot, and longest below.
    let fold = (1.0 - big.r) * 0.55 + fine.b * 0.55 + grain.b * 0.20;
    let slow = select(0.0, 0.22, kind > 1.5);
    let heat = 1.12 + slow - 2.6 * pow(age, 0.62) + fold * 0.95 - n.y * 0.16;
    var hot = fire(clamp(heat, 0.0, 1.0));
    if kind > 0.5 && kind < 1.5 {
        // Fire with something foul in it, not a green light.
        hot = mix(hot, vec3(hot.r * 0.55, hot.r * 0.50, hot.b), 0.55);
    }
    hot += vec3(3.0, 2.8, 2.5) * exp(-t * select(16.0, 7.0, kind > 1.5));
    // Soot in the sun, darker in the folds.
    let sun = clamp(dot(normalize(n + (fine.rgb - 0.5) * 1.3), normalize(vec3(-0.45, 0.8, -0.4))), 0.0, 1.0);
    var soot = vec3(0.060, 0.047, 0.038) * (0.25 + 1.9 * sun) * (1.25 - fold * 0.95);
    if kind > 0.5 && kind < 1.5 {
        soot *= vec3(0.95, 1.20, 0.55);
    }
    let look = mix(soot, hot, smoothstep(0.02, 0.42, heat));
    // Its outline is ragged, and it comes apart in rags at the last.
    let eye = normalize(view.world_position - (shape.at.xyz + in.body * shape.at.w));
    let facing = dot(n, eye);
    let rags = big.g * 0.4 + fine.g * 0.4 + grain.r * 0.2;
    let late = smoothstep(0.3, 0.9, age);
    let body = smoothstep(0.12 + late * 0.20, 0.45 + late * 0.50, facing + (rags - 0.5) * (0.8 + late * 1.6))
        * smoothstep(0.0, 0.34, rags + 0.86 - age * 1.60) * (1.0 - smoothstep(0.75, 1.0, age));
    glow = look * body;
    cover = body * mix(0.96, 0.62, smoothstep(0.35, 0.8, age));
    glow *= mix(1.0, 0.70, smoothstep(0.35, 0.8, age));
}

@if(FRONT) {
    // Air pressed outwards, seen by the dust it lifts: a thin bright edge and a ragged skirt.
    let age = t / shape.now.w;
    let near = noise((flat_place(u, v, 0.0) + shape.at.xz) / 17.0);
    let rays = noise(vec2(u * 7.0, v * 0.6 - age * 0.7));
    let behind = (1.0 - exp(-age * 4.2)) * 1.0 - v + (near.g - 0.5) * 0.07 + (rays.r - 0.5) * 0.05;
    let fades = pow(1.0 - age, 1.4);
    let skirt = smoothstep(0.0, 0.05, behind) * exp(-max(behind, 0.0) * 6.0)
        * smoothstep(0.25, 0.75, near.r * 0.6 + rays.g * 0.5);
    let lead = smoothstep(0.0, 0.015, behind) * exp(-max(behind, 0.0) * 34.0) * (0.4 + 0.6 * rays.r);
    let dust = clamp(skirt * 0.60 + lead * 0.60, 0.0, 0.9) * fades;
    let lit = exp(-t * 9.0) * exp(-v * 3.4) * (1.0 - smoothstep(0.4, 1.0, v));
    glow = vec3(0.46, 0.38, 0.28) * dust * (0.7 + 0.6 * near.r) + vec3(2.4, 1.3, 0.5) * lit;
    cover = dust;
}

@if(PULSE) {
    // A discharge that leaps outwards over the ground in jagged bolts, somewhere else at each beat.
    let age = t / shape.now.w;
    let beat = floor(t * 15.0) % 61.0;
    let near = noise((flat_place(u, v, 0.0) + shape.at.xz) / 26.0);
    let behind = (1.0 - exp(-age * 5.0)) * 1.01 - v + (near.g - 0.5) * 0.06;
    let fades = pow(1.0 - age, 1.4);
    let past = smoothstep(0.0, 0.02, behind);
    let lead = past * exp(-max(behind, 0.0) * 14.0);
    let sparks = (bolts(u, v, 13.0, 9.0, beat) + bolts(u, v, 29.0, 15.0, beat + 0.5) * 0.7)
        * past * exp(-max(behind, 0.0) * 2.6);
    let lit = exp(-t * 10.0) * exp(-v * 3.4) * (1.0 - smoothstep(0.4, 1.0, v));
    glow = (vec3(2.4, 2.7, 3.2) * sparks + vec3(0.07, 0.12, 0.26) * lead) * fades + vec3(1.6, 1.9, 2.4) * lit;
    cover = clamp(sparks * 0.7 + lead * 0.05, 0.0, 0.8) * fades;
}

@if(ARC) {
    let x = abs(u);
    let core = exp(-pow(x / 0.20, 2.0));
    let haze = exp(-pow(x / 0.55, 2.0)) * (1.0 - x);
    glow = (vec3(2.6, 2.8, 3.2) * core + vec3(0.20, 0.34, 0.75) * haze) * v;
    cover = (core * 0.8 + haze * 0.2) * v;
}

    var seen = vec4(glow, 1.0);
@if(TONEMAP_IN_SHADER)
    seen = tone_mapping(seen, view.color_grading);
    return vec4(seen.rgb, clamp(cover, 0.0, 1.0)) * shape.now.y;
}
