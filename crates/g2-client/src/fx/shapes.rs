//! The two biggest effects of a match in shapes of their own, drawn by `shapes.wesl`: a firestorm
//! (`Cloud::swells`), a wall of flames that turns round a funnel, and the orbital cannon's beam
//! (`World::beams`), a shaft of light with a foot that burns the ground. Either is two pieces, what
//! stands up and what lies on the ground, and ends where it stops hurting. Puffs, sparks and what is
//! left on the ground come from `fx.rs`.
//!
//! Everything is worked out from the match's clock, so it stands still in a pause, runs with fast
//! forward and looks the same in every picture of the same tick.

use std::f32::consts::TAU;

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, Face, RenderPipelineDescriptor, SpecializedMeshPipelineError, TextureDimension,
    TextureFormat,
};
use bevy::shader::ShaderRef;
use g2_sim::{TICKS_PER_SECOND, Vec2 as SimVec2};

use crate::menu::MatchEntity;
use crate::quality::Level;
use crate::rehearse::{self, Rehearse, Stage};
use crate::sim::Sim;

const SHADER: &str = "embedded://g2_client/fx/shapes.wesl";

/// How high the beam comes from: out of the picture at any zoom.
const SKY: f32 = 160.0;
/// Points round and rings out from the middle at which a shape knows the ground, and how far out the
/// last ring is, of its reach.
const SPOKES: usize = 16;
const RINGS: usize = 4;
const LAST: f32 = 1.2;

pub fn plugin(app: &mut App) {
    bevy::asset::embedded_asset!(app, "shapes.wesl");
    rehearse::material::<Shape>(app);
    app.add_plugins(super::bursts::plugin)
        .add_systems(Startup, setup)
        .add_systems(Rehearse, rehearse)
        .add_systems(Update, draw.after(crate::view::ViewSet));
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Reflect)]
pub(super) enum Part {
    /// A firestorm's flames, and the fire on the ground inside them.
    Wall,
    Fire,
    /// The beam's light, and what it does to the ground.
    Shaft,
    Foot,
    /// What `bursts.rs` draws: a blast's fire and the front it sends along the ground, a pulse's,
    /// and arcs about a hull or along a line.
    Ball,
    Front,
    Pulse,
    Hull,
    Line,
    /// And the Doomscroll: phones coming down on parachutes, and the one in a held unit's hands.
    Phones,
    Feed,
}

impl Part {
    const ALL: [Part; 11] = [
        Part::Wall,
        Part::Fire,
        Part::Shaft,
        Part::Foot,
        Part::Ball,
        Part::Front,
        Part::Pulse,
        Part::Hull,
        Part::Line,
        Part::Phones,
        Part::Feed,
    ];

    fn def(self) -> &'static str {
        ["WALL", "FIRE", "SHAFT", "FOOT", "BALL", "FRONT", "PULSE", "HULL", "LINE", "PHONES", "FEED"][self as usize]
    }

    fn lies(self) -> bool {
        matches!(self, Part::Fire | Part::Foot | Part::Front | Part::Pulse)
    }

    /// What the shader has to know besides: how its corners are placed.
    fn made(self) -> &'static [&'static str] {
        match self {
            Part::Fire | Part::Foot | Part::Front | Part::Pulse => &["ROUND", "GROUND"],
            Part::Wall => &["ROUND"],
            Part::Hull | Part::Line => &["ARC"],
            Part::Phones | Part::Feed => &["PHONE"],
            Part::Shaft | Part::Ball => &[],
        }
    }
}

impl From<&Shape> for Part {
    fn from(s: &Shape) -> Part {
        s.part
    }
}

/// One piece as it is now; the fields are the shader's.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, PartialEq)]
#[bind_group_data(Part)]
pub(super) struct Shape {
    #[uniform(0)]
    at: Vec4,
    #[uniform(0)]
    pub(super) now: Vec4,
    #[uniform(0)]
    ground: Ground,
    #[texture(1, visibility(vertex, fragment))]
    #[sampler(2, visibility(vertex, fragment))]
    noise: Handle<Image>,
    part: Part,
}

impl Shape {
    pub(super) fn new(at: Vec4, now: Vec4, ground: Ground, noise: Handle<Image>, part: Part) -> Shape {
        Shape { at, now, ground, noise, part }
    }
}

/// How far the ground lies over or under a shape's middle at each of its points.
type Ground = [Vec4; SPOKES * RINGS / 4];

impl Material for Shape {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    /// What it adds and how much it hides are two things: flames show on snow as well.
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }
    /// What lies on the ground is drawn before what stands and flies over it.
    fn depth_bias(&self) -> f32 {
        if self.part.lies() { -60.0 } else { 0.0 }
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let part = key.bind_group_data;
        for &def in [part.def()].iter().chain(part.made()) {
            descriptor.vertex.shader_defs.push(def.into());
            if let Some(fragment) = &mut descriptor.fragment {
                fragment.shader_defs.push(def.into());
            }
        }
        descriptor.primitive.cull_mode = (part == Part::Ball).then_some(Face::Back);
        Ok(())
    }
}

#[derive(Resource)]
struct Kit {
    noise: Handle<Image>,
    /// With three sheets of flame, and with two for a slow device.
    walls: [Handle<Mesh>; 2],
    disc: Handle<Mesh>,
    band: Handle<Mesh>,
}

fn setup(mut commands: Commands, meshes: Option<ResMut<Assets<Mesh>>>, images: Option<ResMut<Assets<Image>>>) {
    let (Some(mut meshes), Some(mut images)) = (meshes, images) else { return };
    commands.insert_resource(Kit {
        noise: images.add(noise()),
        walls: [&[0.0, 1.0, 2.0][..], &[0.0, 2.0]].map(|sheets| meshes.add(wall(sheets))),
        disc: meshes.add(disc()),
        band: meshes.add(band()),
    });
}

/// A sheet of noise that repeats at its edges: two clouds of their own in red and green, and in blue
/// thin bright threads.
pub(super) fn noise() -> Image {
    const N: usize = 128;
    let value = |x: f32, y: f32, cells: i32, seed: u32| {
        let (x, y) = (x * cells as f32, y * cells as f32);
        let (xi, yi) = (x.floor(), y.floor());
        let s = |t: f32| t * t * (3.0 - 2.0 * t);
        let (u, v) = (s(x - xi), s(y - yi));
        let at = |a: i32, b: i32| {
            let (a, b) = ((xi as i32 + a) % cells, (yi as i32 + b) % cells);
            super::Rng(seed ^ (a as u32) << 16 ^ (b as u32) << 4).next()
        };
        let row = |b: i32| at(0, b) + (at(1, b) - at(0, b)) * u;
        row(0) + (row(1) - row(0)) * v
    };
    let mut data = Vec::with_capacity(N * N * 4);
    for k in 0..N * N {
        let (x, y) = ((k % N) as f32 / N as f32, (k / N) as f32 / N as f32);
        let sum = |seed: u32, fold: bool| {
            [(5, 0.46), (11, 0.28), (23, 0.17), (47, 0.09)]
                .iter()
                .map(|&(cells, amp)| {
                    let v = value(x, y, cells, seed + cells as u32);
                    amp * if fold { 1.0 - (v * 2.0 - 1.0).abs() } else { v }
                })
                .sum::<f32>()
        };
        // Spread out over all a byte holds: a sum of octaves keeps to the middle.
        let wide = |v: f32| ((v - 0.5) * 1.7 + 0.5).clamp(0.0, 1.0);
        let all = [wide(sum(0x51f0, false)), wide(sum(0x9a30, false)), sum(0x77c0, true).powi(2), 1.0];
        data.extend(all.map(|v| (v * 255.0) as u8));
    }
    let size = Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: 1 };
    let mut image =
        Image::new(size, TextureDimension::D2, data, TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD);
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

/// `rows` by `across` quads through the points `at` gives, those with the least z first: the mesh is
/// always turned with its z to the eye.
pub(super) fn grid(sheets: &[f32], across: usize, rows: usize, at: impl Fn(f32, f32, f32) -> (Vec3, Vec2)) -> Mesh {
    let (mut pos, mut uv): (Vec<Vec3>, Vec<Vec2>) = default();
    let mut quads: Vec<(f32, [u32; 6])> = Vec::new();
    for &sheet in sheets {
        let first = pos.len() as u32;
        for row in 0..=rows {
            for k in 0..=across {
                let (p, t) = at(k as f32 / across as f32, row as f32 / rows as f32, sheet);
                pos.push(p);
                uv.push(t);
            }
        }
        let wide = across as u32 + 1;
        for q in 0..(across * rows) as u32 {
            let a = first + q / across as u32 * wide + q % across as u32;
            let depth = pos[a as usize].z + pos[a as usize + 1].z;
            quads.push((depth, [a, a + 1, a + wide, a + wide, a + 1, a + wide + 1]));
        }
    }
    quads.sort_by(|a, b| a.0.total_cmp(&b.0));
    let index = quads.iter().flat_map(|q| q.1).collect();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(index))
}

/// Sheets one inside the other round the middle; how far in and up they go is the shader's.
fn wall(sheets: &[f32]) -> Mesh {
    grid(sheets, 48, 8, |k, row, sheet| {
        let (s, c) = (k * TAU).sin_cos();
        // The funnel is behind the near half of the wall and before the far one.
        let wide = if sheet > 1.5 { 0.1 } else { 1.0 - 0.1 * sheet };
        (Vec3::new(s * wide, row, c * wide), Vec2::new(k, sheet))
    })
}

pub(super) fn disc() -> Mesh {
    grid(&[0.0], 48, 8, |k, row, _| {
        let (s, c) = (k * TAU).sin_cos();
        (Vec3::new(s, 0.0, c) * row * 1.08, Vec2::new(k, row * 1.08))
    })
}

fn band() -> Mesh {
    grid(&[0.0], 1, 1, |k, row, _| {
        let side = (k * 2.0 - 1.0) * 0.7;
        (Vec3::new(side, row, 0.0), Vec2::new(side, row))
    })
}

/// Seconds into the match as it is drawn, between two ticks too.
pub fn clock(sim: &Sim, fixed: &Time<Fixed>) -> f32 {
    (sim.world.tick() as f32 + fixed.overstep_fraction() * sim.speed as f32) / TICKS_PER_SECOND as f32
}

/// Which one it is: a storm by where and when it broke out, a beam by whose it is.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum Which {
    Storm(SimVec2, u32),
    Beam(g2_sim::PlayerId, u8),
    /// What the cannon sends up to orbit, by the building.
    Rising(g2_sim::EntityId),
}

/// A firestorm or a beam as it is now.
struct Seen {
    which: Which,
    at: Vec3,
    /// How far the wall or the foot reaches, and how wide the shaft is drawn for.
    reach: f32,
    wide: f32,
    age: f32,
    /// How much there is of what stands up, and of what lies on the ground.
    there: [f32; 2],
    tall: f32,
}

/// How many seconds the light grows before a beam strikes, and it and a storm take to die away.
const WARNING: f32 = 1.0;
const FADE: f32 = 0.35;
/// How many seconds a beam takes up to orbit and down. src: Zero Hour's `BeamTravelTime`.
const RISES: f32 = 2.5;
/// How high the cannon's lens stands once it is unfolded, by the building's radius.
const LENS: f32 = 1.2;

fn seen(sim: &Sim, now: f32) -> Vec<Seen> {
    let secs = |tick: u32| tick as f32 / TICKS_PER_SECOND as f32;
    let storms = super::clouds(sim).filter(|c| c.swells > 0).map(|c| {
        let reach = c.reach(sim.world.tick()).to_f32().max(0.5);
        let there = (secs(c.until) - now).min(now - secs(c.from)).clamp(0.0, FADE) / FADE;
        Seen {
            which: Which::Storm(c.at, c.from),
            at: sim.to_world(c.at),
            reach,
            wide: reach,
            age: (now - secs(c.from)).max(0.0),
            there: [there; 2],
            tall: (reach * 0.5).clamp(1.5, 9.0),
        }
    });
    // Over the last second before it burns a beam is a thread of light where it will strike.
    let beams = sim.world.beams().iter().filter(|b| sim.world.tick() + TICKS_PER_SECOND >= b.from).map(|b| {
        let tick = sim.world.tick();
        let radius = if tick < b.from { b.radius.to_f32() } else { b.width(tick).to_f32().max(1.0) };
        let (age, burning) = (now - secs(b.from), sim.world.tick() >= b.from);
        let coming = (1.0 + age / WARNING).clamp(0.0, 1.0);
        let left = ((secs(b.until) - now) / FADE).clamp(0.0, 1.0);
        Seen {
            which: Which::Beam(b.owner, b.slot),
            at: sim.to_world(b.foot),
            reach: if burning { radius } else { radius * (0.08 + 0.10 * coming) },
            wide: if burning { radius * (0.4 + 0.6 * left) } else { radius * (0.10 + 0.08 * coming) },
            age: age + WARNING,
            there: if burning { [left.sqrt(), left] } else { [0.75 + 0.25 * coming, coming * coming] },
            tall: SKY,
        }
    });
    // It is sent up so long before it comes down, and ends as much earlier.
    let rising = sim.world.beams().iter().filter_map(|b| {
        let site = sim.world.entity(b.site)?;
        let (from, until) = (secs(b.from) - RISES, secs(b.until) - RISES);
        let there = ((now - from) / FADE).min((until - now) / FADE).clamp(0.0, 1.0);
        let r = sim.world.rules.def(site.def).radius.to_f32();
        (there > 0.0).then_some(Seen {
            which: Which::Rising(b.site),
            at: sim.to_world(site.pos) + Vec3::Y * LENS * r,
            reach: r * 0.3,
            wide: r * (0.1 + 0.2 * there),
            age: now - from + WARNING,
            there: [there; 2],
            tall: SKY,
        })
    });
    storms.chain(beams).chain(rising).collect()
}

/// How far the ground lies above or below `at` round about it.
pub(super) fn ground(sim: &Sim, at: Vec3, reach: f32) -> Ground {
    let mut out = [Vec4::ZERO; SPOKES * RINGS / 4];
    for k in 0..SPOKES * RINGS {
        let (s, c) = ((k % SPOKES) as f32 / SPOKES as f32 * TAU).sin_cos();
        let r = reach * LAST * (k / SPOKES + 1) as f32 / RINGS as f32;
        let up = sim.below(at + Vec3::new(s * r, 0.0, c * r)) - at.y;
        // It runs up a slope, but not up a cliff.
        out[k / 4][k % 4] = up.clamp(-r, r);
    }
    out
}

/// The light a shape throws on what is around it.
#[derive(Component)]
struct Glow;

/// Each part once. Its shader places its points itself, some of them without asking for a size, so
/// all corners of the sample are one point.
fn rehearse(mut stage: Stage, kit: Option<Res<Kit>>, mut all: ResMut<Assets<Shape>>) {
    let Some(kit) = kit else { return };
    let point = stage.meshes.add(grid(&[0.0], 1, 1, |_, _, _| (Vec3::ZERO, Vec2::ZERO)));
    for part in Part::ALL {
        let shape = all.add(Shape::new(Vec4::ZERO, Vec4::ZERO, default(), kit.noise.clone(), part));
        stage.show(&point, &shape, &all, false);
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn draw(
    mut commands: Commands,
    sim: Res<Sim>,
    kit: Option<Res<Kit>>,
    fixed: Res<Time<Fixed>>,
    level: Option<Res<Level>>,
    camera: Query<&crate::camera::RtsCamera>,
    materials: Option<ResMut<Assets<Shape>>>,
    mut drawn: Query<(Entity, &Which, &mut Transform, &mut Mesh3d, &MeshMaterial3d<Shape>), Without<Glow>>,
    mut lights: Query<(Entity, &Which, &mut Transform, &mut PointLight), With<Glow>>,
) {
    let (Some(kit), Some(mut materials)) = (kit, materials) else { return };
    let now = seen(&sim, clock(&sim, &fixed));
    let gone = |w: &Which| !now.iter().any(|s| s.which == *w);
    for e in drawn.iter().filter(|d| gone(d.1)).map(|d| d.0).chain(lights.iter().filter(|l| gone(l.1)).map(|l| l.0)) {
        commands.entity(e).despawn();
    }
    let turn = Quat::from_rotation_y(camera.iter().next().map_or(0.0, |c| c.yaw));
    let low = level.is_some_and(|l| *l == Level::Low) as usize;
    for s in now {
        let storm = matches!(s.which, Which::Storm(..));
        let seed = (s.at.x * 0.137 + s.at.z * 0.071).fract();
        let part = |part: Part| {
            let reach = if part == Part::Shaft { s.wide } else { s.reach };
            let there = s.there[part.lies() as usize];
            let shape = Shape {
                at: s.at.extend(reach),
                now: Vec4::new(s.age, there, seed, s.tall),
                ground: if part == Part::Shaft { default() } else { ground(&sim, s.at, reach) },
                noise: kit.noise.clone(),
                part,
            };
            let mesh = match part {
                Part::Wall => &kit.walls[low],
                Part::Shaft => &kit.band,
                _ => &kit.disc,
            };
            let place =
                Transform::from_translation(s.at).with_rotation(turn).with_scale(Vec3::new(reach, s.tall, reach));
            (shape, mesh, place)
        };
        let parts: &[Part] = match s.which {
            Which::Storm(..) => &[Part::Fire, Part::Wall],
            Which::Beam(..) => &[Part::Foot, Part::Shaft],
            Which::Rising(_) => &[Part::Shaft],
        };
        let flicker = 1.0 + 0.12 * (s.age * 31.0).sin() + 0.08 * (s.age * 47.0 + 1.0).sin();
        let (color, power, range, up) = if storm {
            (Color::srgb(1.0, 0.5, 0.15), 6.0e6 * (s.reach / 14.0).min(1.5), s.reach * 3.0, 3.0 + s.reach * 0.3)
        } else {
            (Color::srgb(0.55, 0.85, 1.0), 3.0e7 * s.there[1], 70.0, 6.0)
        };
        let (power, up) = (power * s.there[0] * flicker, s.at + Vec3::Y * up);
        let mut is_new = true;
        for (_, which, mut tf, mut mesh, material) in &mut drawn {
            let Some(old) = (*which == s.which).then(|| materials.get(&material.0)).flatten() else { continue };
            is_new = false;
            let (shape, now, place) = part(old.part);
            tf.set_if_neq(place);
            mesh.set_if_neq(Mesh3d(now.clone()));
            if *old != shape
                && let Some(mut old) = materials.get_mut(&material.0)
            {
                *old = shape;
            }
        }
        for (_, which, mut tf, mut light) in &mut lights {
            if *which == s.which {
                tf.translation = up;
                (light.intensity, light.range) = (power, range);
            }
        }
        if !is_new {
            continue;
        }
        for &p in parts {
            let (shape, mesh, place) = part(p);
            commands.spawn((
                MatchEntity,
                s.which,
                Mesh3d(mesh.clone()),
                MeshMaterial3d(materials.add(shape)),
                place,
                NoFrustumCulling,
                NotShadowCaster,
                NotShadowReceiver,
            ));
        }
        let light = PointLight { color, intensity: power, range, shadow_maps_enabled: false, ..default() };
        commands.spawn((MatchEntity, Glow, s.which, light, Transform::from_translation(up)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    /// None is left out of the rehearsal, which goes by the list.
    #[test]
    fn every_part_is_listed_once() {
        use bevy::reflect::Typed;
        let parts: std::collections::HashSet<Part> = Part::ALL.into();
        assert_eq!(parts.len(), Part::type_info().as_enum().unwrap().variant_len());
    }

    /// What is further from the eye is drawn first, and nothing reaches past the shape's own size but
    /// for the ragged edge of what lies on the ground.
    #[test]
    fn the_far_side_of_a_shape_is_drawn_first() {
        for mesh in [wall(&[0.0, 1.0, 2.0]), disc()] {
            let Some(VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
                panic!("no positions")
            };
            assert!(p.iter().all(|p| p[0].hypot(p[2]) < 1.1 && (0.0..=1.0).contains(&p[1])));
            let index: Vec<usize> = mesh.indices().unwrap().iter().collect();
            let depths: Vec<f32> = index.as_chunks::<6>().0.iter().map(|q| p[q[0]][2] + p[q[1]][2]).collect();
            assert!(depths.windows(2).all(|w| w[0] <= w[1]));
        }
    }

    /// The noise repeats without a seam: across the edge it changes no more than elsewhere.
    #[test]
    fn the_noise_has_no_seam() {
        let image = noise();
        let (n, data) = (image.width() as usize, image.data.as_ref().unwrap());
        for c in 0..3 {
            let step = |x: usize| {
                let at = |x: usize, y: usize| data[(y * n + x % n) * 4 + c] as i32;
                (0..n).map(|y| (at(x + 1, y) - at(x, y)).abs()).sum::<i32>()
            };
            let most = (0..n - 1).map(step).max().unwrap();
            assert!(step(n - 1) <= most, "channel {c}: {} at the edge, {most} within", step(n - 1));
        }
    }

    /// Where the ground is flat a shape lies flat; the clock of a paused match stands still.
    #[test]
    fn a_paused_match_has_a_clock_that_stands() {
        let players = Sim::players([g2_sim::Faction::Eu, g2_sim::Faction::Gla], true);
        let mut sim = Sim::new(g2_rules::crater_ridge(), None, 1, players);
        assert_eq!(ground(&sim, Vec3::ZERO, 20.0), [Vec4::ZERO; 16]);
        let mut fixed = Time::<Fixed>::from_hz(30.0);
        sim.speed = 0;
        let still = clock(&sim, &fixed);
        fixed.accumulate_overstep(std::time::Duration::from_millis(20));
        assert_eq!(clock(&sim, &fixed), still);
        sim.speed = 2;
        assert!((clock(&sim, &fixed) - still - 0.04).abs() < 1e-3, "twice as fast");
    }
}
