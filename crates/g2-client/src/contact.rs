//! Soft dark patches on the ground under buildings, vehicles and soldiers, where little of the sky's
//! light gets to. The native build has ambient occlusion for that, which needs compute shaders; a
//! browser has these instead, and only a browser.
//!
//! All patches in view are one mesh, laid out anew when something moves. It is cut from the ground's
//! own triangles (`Ground`), so a patch lies on any slope as the ground does, and from the decks of
//! bridges. A patch belongs to a model on the battlefield and is there only while that is drawn, so it
//! tells nothing about what the player doesn't see. Where several overlap, the darkest counts
//! (`contact.wesl`): a crowd is no darker than one of it.

use std::collections::BTreeMap;

use bevy::asset::RenderAssetUsages;
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology, VertexAttributeValues};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState, RenderPipelineDescriptor,
    SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;
use g2_sim::{Armour, EntityId};

use crate::camera::RtsCamera;
use crate::models::Motion;
use crate::procanim::Moving;
use crate::quality::Level;
use crate::sim::Sim;
use crate::view::{Assets3d, Body, Mirror, ViewSet};

const SHADER: &str = "embedded://g2_client/contact.wesl";

/// How dark it is right at a building, a vehicle and a man, and how far that reaches from each.
const BUILDING: (f32, f32) = (0.42, 2.0);
const VEHICLE: (f32, f32) = (0.6, 1.3);
const MAN: (f32, f32) = (0.45, 0.55);
/// Half as wide as a man's patch is.
const FEET: f32 = 0.35;
/// What a site has of the finished building's patch from the start.
const SITE: f32 = 0.4;
/// Pieces of a model that come this near to the ground count for its box: a hull, not a barrel.
const LOW: f32 = 0.6;
/// This high above the ground nothing leaves a patch any more.
const HIGH: f32 = 1.2;
/// How long the patch of a building outlasts it, in seconds, while the dust hides the spot.
const FADES: f32 = 1.5;
/// How far round what the camera looks at anything may be in view, as a share of its distance.
const VIEW: f32 = 1.1;
/// How far above the ground they lie: under the tyre tracks, craters and the fog.
const LIFT: f32 = 0.03;
/// The road on a bridge lies a little above its deck.
const DECK_LIFT: f32 = 0.09;

pub fn plugin(app: &mut App) {
    if !crate::platform::WEB && !cfg!(test) {
        return;
    }
    bevy::asset::embedded_asset!(app, "contact.wesl");
    crate::rehearse::material::<Patches>(app);
    app.init_resource::<Laid>()
        .add_systems(Update, (begin.run_if(crate::menu::scene_start), measure, lay).chain().after(ViewSet));
}

/// The first or the second time the patches are drawn (`contact.wesl`).
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
#[bind_group_data(Darken)]
struct Patches {
    darken: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Darken(bool);

impl From<&Patches> for Darken {
    fn from(p: &Patches) -> Darken {
        Darken(p.darken)
    }
}

impl Material for Patches {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
    /// Only the order goes by this: right after what is solid, before all that is clear.
    fn depth_bias(&self) -> f32 {
        if self.darken { -1e6 } else { -2e6 }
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
        if let Some(depth) = &mut descriptor.depth_stencil {
            // Bevy's depth grows toward the camera.
            (depth.bias.constant, depth.bias.slope_scale) = (4, 1.0);
        }
        let Some(fragment) = &mut descriptor.fragment else { return Ok(()) };
        let keep = BlendComponent {
            src_factor: BlendFactor::Zero,
            dst_factor: BlendFactor::One,
            operation: BlendOperation::Add,
        };
        let blend = if key.bind_group_data.0 {
            fragment.shader_defs.push("DARKEN".into());
            // Times the light left, and a little more of it in the colours the shader gives.
            let by_light = BlendComponent { src_factor: BlendFactor::Dst, dst_factor: BlendFactor::DstAlpha, ..keep };
            BlendState { color: by_light, alpha: BlendComponent::REPLACE }
        } else {
            let darkest = BlendComponent {
                src_factor: BlendFactor::One,
                dst_factor: BlendFactor::One,
                operation: BlendOperation::Min,
            };
            BlendState { color: keep, alpha: darkest }
        };
        fragment.targets.iter_mut().flatten().for_each(|t| t.blend = Some(blend));
        Ok(())
    }
}

/// The heights the ground is drawn with, `across` in a row and `cell` apart, the first at `-margin`.
#[derive(Resource)]
pub struct Ground {
    cell: f32,
    margin: f32,
    across: usize,
    tops: Vec<f32>,
}

impl Ground {
    /// Of the ground's own mesh.
    pub fn of(mesh: &Mesh, cell: f32, margin: f32, width: f32) -> Ground {
        let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
            unreachable!("the ground has points")
        };
        let across = ((width + 2.0 * margin) / cell) as usize + 1;
        Ground { cell, margin, across, tops: points.iter().map(|p| p[1]).collect() }
    }

    fn point(&self, i: usize, j: usize) -> Vec3 {
        let at = Vec2::new(i as f32, j as f32) * self.cell - self.margin;
        Vec3::new(at.x, self.tops[j * self.across + i], at.y)
    }
}

/// A standing bridge's deck, from its end `a` toward `dir`, `len` long and `half` as wide, and how high its
/// ends are.
#[derive(Clone, Copy, Debug)]
struct Deck {
    a: Vec2,
    dir: Vec2,
    len: f32,
    half: f32,
    ends: [f32; 2],
}

/// How far a deck goes on past its ends, and how wide its rails are.
const REACH: f32 = g2_maps::SAGE_PER_CELL as f32 / g2_maps::SAGE_PER_WORLD as f32;
const RAIL: f32 = 0.7;

impl Deck {
    /// `p` along the deck and across it.
    fn local(&self, p: Vec2) -> Vec2 {
        Vec2::new((p - self.a).dot(self.dir), (p - self.a).dot(self.dir.perp()))
    }

    /// Whether `p` lies along the deck, and on it or below it.
    fn spans(&self, p: Vec2, more: f32) -> bool {
        let at = self.local(p);
        (-REACH - more..=self.len + REACH + more).contains(&at.x) && at.y.abs() <= self.half + more
    }

    /// Whether `p` is no further along than the deck, however far to its side.
    fn beside(&self, p: Vec2) -> bool {
        (-REACH..=self.len + REACH).contains(&self.local(p).x)
    }

    fn height(&self, along: f32) -> f32 {
        self.ends[0] + (self.ends[1] - self.ends[0]) * along / self.len
    }

    fn all(sim: &Sim) -> Vec<Deck> {
        let Some(file) = &sim.source else { return Vec::new() };
        let standing = |k: usize| sim.world.bridge(k as u16).is_none_or(|b| !b.down);
        let deck = |(_, b): (usize, &g2_maps::Road)| {
            let (a, z) = (Vec2::from(file.to_world(b.a.0, b.a.1)), Vec2::from(file.to_world(b.b.0, b.b.1)));
            let len = a.distance(z);
            let half = g2_maps::bridge_deck_width(&b.name) / g2_maps::SAGE_PER_WORLD as f32 / 2.0 - RAIL;
            let ends = [file.surface_y(a.x, a.y), file.surface_y(z.x, z.y)];
            (len >= 1.0).then(|| Deck { a, dir: (z - a) / len, len, half, ends })
        };
        file.bridges.iter().enumerate().filter(|(k, _)| standing(*k)).filter_map(deck).collect()
    }
}

/// The box something stands on the ground with, in the space of its model.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Foot {
    at: Vec2,
    half: Vec2,
    /// How wide its corners are rounded.
    round: f32,
}

/// On the root of a model: what it stands with, how dark that is and how far it reaches, and which
/// share of it there is.
#[derive(Component, Debug)]
struct Stands {
    feet: Vec<Foot>,
    dark: f32,
    reach: f32,
    share: f32,
}

/// A patch where it lies in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Patch {
    at: Vec2,
    /// Which way its length lies.
    way: Vec2,
    half: Vec2,
    round: f32,
    dark: f32,
    reach: f32,
    /// It lies under a bridge.
    under: bool,
}

impl Patch {
    /// `p` as seen from its middle, across and along.
    fn local(&self, p: Vec2) -> Vec2 {
        let off = p - self.at;
        Vec2::new(off.dot(Vec2::new(self.way.y, -self.way.x)), off.dot(self.way))
    }

    fn world(&self, p: Vec2) -> Vec2 {
        self.at + Vec2::new(self.way.y, -self.way.x) * p.x + self.way * p.y
    }

    /// How far it goes from its middle.
    fn far(&self) -> f32 {
        self.half.length() + self.reach
    }
}

/// One of the two that draw the mesh all patches are in.
#[derive(Component)]
struct Carpet;

fn begin(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<Patches>>) {
    let mesh = meshes.add(Lay::default().mesh());
    for darken in [false, true] {
        commands.spawn((
            crate::menu::MatchEntity,
            Carpet,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(materials.add(Patches { darken })),
            // It is wherever the camera looks. And it is there from the start, though nothing may be in
            // view, so that the rehearsal finds it (`rehearse.rs`).
            NoFrustumCulling,
            NotShadowCaster,
            NotShadowReceiver,
        ));
    }
}

/// Works out once what a new model stands with, as soon as its pieces are measured.
#[allow(clippy::type_complexity)]
fn measure(
    mut commands: Commands,
    sim: Res<Sim>,
    mirror: Res<Mirror>,
    assets: Option<Res<Assets3d>>,
    roots: Query<&Children, Without<Stands>>,
    bodies: Query<&Children, With<Body>>,
    parts: Query<(&Transform, &Mesh3d, Option<&Aabb>, Option<&Moving>)>,
) {
    for (&id, &root) in &mirror.0 {
        let Ok(children) = roots.get(root) else { continue };
        let Some(e) = sim.world.entity(id) else { continue };
        let def = sim.world.rules.def(sim.looks(e).0);
        let pieces = || {
            let inside = children.iter().filter_map(|c| bodies.get(c).ok()).flat_map(|b| b.iter());
            inside.filter_map(|p| parts.get(p).ok())
        };
        let (kind, feet) = if def.flies() || def.floats {
            (MAN, Vec::new())
        } else if def.is_unit() && def.armour == Armour::Infantry {
            let mut men: Vec<(u8, Vec3)> = pieces()
                .filter_map(|(.., m)| match m?.motion {
                    Motion::Soldier { k, feet, .. } => Some((k, feet)),
                    _ => None,
                })
                .collect();
            men.sort_by_key(|m| m.0);
            men.dedup_by_key(|m| m.0);
            (MAN, men.into_iter().map(|(_, at)| Foot { at: at.xz(), half: Vec2::splat(FEET), round: FEET }).collect())
        } else {
            // Not by what turns or swings: a windmill's sails come down near the ground too.
            let firm = |m: Option<&Moving>| m.is_none_or(|m| matches!(m.motion, Motion::Tread | Motion::Wheel(_)));
            let stands = pieces().filter(|p| firm(p.3)).map(|(tf, _, aabb, _)| (tf, aabb));
            let Some(mut foot) = foot(stands) else { continue };
            if let (false, Some(foot), Some(assets)) = (def.is_unit(), &mut foot, &assets)
                && let Some((back, round)) = assets.outline(&sim, e, def)
            {
                foot.half *= 1.0 - back;
                foot.round = round * foot.half.min_element();
            }
            (if def.is_unit() { VEHICLE } else { BUILDING }, foot.into_iter().collect())
        };
        commands.entity(root).insert(Stands { feet, dark: kind.0, reach: kind.1, share: 1.0 });
    }
}

/// The box round those `pieces` that come near the ground: `None` while they aren't all measured.
fn foot<'a>(pieces: impl Iterator<Item = (&'a Transform, Option<&'a Aabb>)>) -> Option<Option<Foot>> {
    let (mut lo, mut hi) = (Vec2::MAX, Vec2::MIN);
    for (tf, aabb) in pieces {
        let aabb = aabb?;
        let half = Mat3::from_quat(tf.rotation).abs() * (Vec3::from(aabb.half_extents) * tf.scale.abs());
        let at = tf.transform_point(aabb.center.into());
        if at.y - half.y < LOW {
            (lo, hi) = (lo.min(at.xz() - half.xz()), hi.max(at.xz() + half.xz()));
        }
    }
    Some((lo.x <= hi.x).then(|| Foot { at: (lo + hi) / 2.0, half: (hi - lo) / 2.0, round: 0.0 }))
}

/// The patches that are drawn.
#[derive(Resource, Default)]
struct Laid(Vec<Patch>);

/// What each model left in the last frame, and whether it is a building's.
type Left = BTreeMap<EntityId, (bool, Vec<Patch>)>;

/// The patches of a building that is gone, and the share there still is of them.
struct Gone {
    id: EntityId,
    patches: Vec<Patch>,
    share: f32,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn lay(
    sim: Res<Sim>,
    mirror: Res<Mirror>,
    ground: Option<Res<Ground>>,
    level: Option<Res<Level>>,
    time: Res<Time>,
    cam: Query<&RtsCamera>,
    mut roots: Query<(&Transform, &Visibility, Option<&mut Stands>)>,
    carpets: Query<Ref<Mesh3d>, With<Carpet>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut phone: Local<Option<bool>>,
    (mut laid, mut last, mut gone): (ResMut<Laid>, Local<Left>, Local<Vec<Gone>>),
) {
    let (Some(ground), Some(carpet)) = (ground, carpets.iter().next()) else { return };
    // A new match: nothing of the last one's is left.
    if carpet.is_added() {
        (laid.0, *last, *gone) = Default::default();
    }
    let off = level.is_some_and(|l| *l == Level::Low) || *phone.get_or_insert_with(crate::platform::handheld);
    let world = &sim.world;
    let mut now = Left::new();
    for (&id, &root) in mirror.0.iter().filter(|_| !off) {
        let Ok((tf, visible, stands)) = roots.get_mut(root) else { continue };
        if *visible == Visibility::Hidden {
            continue;
        }
        let Some(mut stands) = stands else {
            // A model that has just changed for another isn't measured yet.
            now.extend(last.remove_entry(&id));
            continue;
        };
        let e = world.entity(id);
        let building = e.is_none_or(|e| !world.rules.def(e.def).is_unit());
        // One out of sight stays as it was last seen, its site no further.
        if let Some(e) = e.filter(|e| building && sim.sees(e)) {
            let done = world.standing_share(e).unwrap_or(1.0);
            stands.share = if e.selling.is_some() { done } else { SITE + (1.0 - SITE) * done };
        }
        let high = if building { 0.0 } else { tf.translation.y - sim.below(tf.translation) };
        let dark = stands.dark * stands.share * (1.0 - high.max(0.0) / HIGH);
        if dark <= 0.0 {
            continue;
        }
        let way = (tf.rotation * Vec3::Z).xz().normalize_or(Vec2::Y);
        let under = e.is_some_and(|e| !building && world.beneath(e));
        let (at, reach) = (tf.translation.xz(), stands.reach);
        let middle = Patch { at, way, half: Vec2::ZERO, round: 0.0, dark, reach, under };
        let own = stands.feet.iter().map(|f| Patch { at: middle.world(f.at), half: f.half, round: f.round, ..middle });
        now.insert(id, (building, own.collect()));
    }
    // A building's patch goes with it, but not at a stroke.
    for (id, (building, patches)) in std::mem::replace(&mut *last, now) {
        if building && !off && !mirror.0.contains_key(&id) {
            gone.push(Gone { id, patches, share: 1.0 });
        }
    }
    gone.iter_mut().for_each(|g| g.share -= time.delta_secs() / FADES);
    gone.retain(|g| g.share > 0.0 && !off && !mirror.0.contains_key(&g.id));
    let view = cam.iter().next();
    let in_view = |p: &Patch| view.is_none_or(|v| p.at.distance(v.pivot.xz()) < VIEW * v.distance + p.far());
    let faded = gone.iter().flat_map(|g| g.patches.iter().map(|p| Patch { dark: p.dark * g.share, ..*p }));
    let there = last.values().flat_map(|(_, patches)| patches).copied();
    let patches: Vec<Patch> = there.chain(faded).filter(in_view).collect();
    if laid.0 == patches {
        return;
    }
    let decks = Deck::all(&sim);
    let mut lay = Lay::default();
    patches.iter().for_each(|p| lay.patch(p, &ground, &decks));
    if let Some(mut mesh) = meshes.get_mut(&carpet.0) {
        *mesh = lay.mesh();
    }
    laid.0 = patches;
}

/// The patches' mesh in the making.
#[derive(Default)]
struct Lay {
    points: Vec<[f32; 3]>,
    /// Where each point is as seen from the middle of its patch, and the patch's own figures.
    at: Vec<[f32; 2]>,
    of: Vec<[f32; 4]>,
    round: Vec<[f32; 2]>,
    faces: Vec<u32>,
}

impl Lay {
    fn point(&mut self, p: Vec3, of: &Patch) -> u32 {
        self.points.push(p.to_array());
        self.at.push(of.local(p.xz()).to_array());
        self.of.push([of.half.x, of.half.y, of.reach, of.dark]);
        self.round.push([of.round, 0.0]);
        self.points.len() as u32 - 1
    }

    /// `p` on the triangles of the ground and on the decks it reaches.
    fn patch(&mut self, p: &Patch, ground: &Ground, decks: &[Deck]) {
        let far = p.far();
        let near: Vec<&Deck> = decks.iter().filter(|d| !p.under && d.spans(p.at, far)).collect();
        // What stands on a deck leaves nothing on the ground below it or on the banks beside.
        let on = near.iter().find(|d| d.spans(p.at, RAIL)).copied();
        let (c, m) = (ground.cell, ground.margin);
        let down = ground.tops.len() / ground.across;
        // The box round it, square to the map.
        let reach = p.way.abs() * p.half.y + p.way.yx().abs() * p.half.x + p.reach;
        let cells = |v: f32, n: usize| (((v + m) / c).floor().max(0.0) as usize).min(n - 1);
        let (i0, i1) = (cells(p.at.x - reach.x, ground.across), cells(p.at.x + reach.x, ground.across - 1) + 1);
        let (j0, j1) = (cells(p.at.y - reach.y, down), cells(p.at.y + reach.y, down - 1) + 1);
        let first = self.points.len() as u32;
        let wide = (i1 + 1).saturating_sub(i0) as u32;
        for (j, i) in (j0..=j1).flat_map(|j| (i0..=i1).map(move |i| (j, i))) {
            self.point(ground.point(i, j) + Vec3::Y * LIFT, p);
        }
        for (j, i) in (j0..j1).flat_map(|j| (i0..i1).map(move |i| (j, i))) {
            let middle = (Vec2::new(i as f32, j as f32) + 0.5) * c - m;
            // Off its corners.
            let off = (p.local(middle).abs() - p.half).max(Vec2::ZERO).length();
            if off > p.reach + c * 0.71 || on.is_some_and(|d| d.beside(middle)) {
                continue;
            }
            let a = first + (j - j0) as u32 * wide + (i - i0) as u32;
            let (b, c, d) = (a + 1, a + wide, a + wide + 1);
            self.faces.extend([a, c, b, b, c, d]);
        }
        for deck in near {
            let (x, y) = (p.half.x + p.reach, p.half.y + p.reach);
            let mut rim =
                [(-x, -y), (x, -y), (x, y), (-x, y)].map(|(x, y)| deck.local(p.world(Vec2::new(x, y)))).to_vec();
            for (axis, end, side) in [
                (Vec2::X, -REACH, 1.0),
                (Vec2::X, deck.len + REACH, -1.0),
                (Vec2::Y, -deck.half, 1.0),
                (Vec2::Y, deck.half, -1.0),
            ] {
                rim = clip(&rim, |q| (q.dot(axis) - end) * side);
            }
            if rim.len() < 3 {
                continue;
            }
            // Seen from above it runs the other way round than a face of the ground's does.
            let up = |q: Vec2| {
                let flat = deck.a + deck.dir * q.x + deck.dir.perp() * q.y;
                Vec3::new(flat.x, deck.height(q.x) + DECK_LIFT, flat.y)
            };
            let first = self.points.len() as u32;
            let turn: f32 = (0..rim.len()).map(|k| rim[k].perp_dot(rim[(k + 1) % rim.len()])).sum();
            if turn > 0.0 {
                rim.reverse();
            }
            let n = rim.len() as u32;
            for q in rim {
                self.point(up(q), p);
            }
            self.faces.extend((1..n - 1).flat_map(|k| [first, first + k, first + k + 1]));
        }
    }

    fn mesh(mut self) -> Mesh {
        if self.faces.is_empty() {
            // One without size: a mesh has to have something in it.
            (self.points, self.at, self.of) = (vec![[0.0; 3]; 3], vec![[0.0; 2]; 3], vec![[1.0, 1.0, 1.0, 0.0]; 3]);
            (self.round, self.faces) = (vec![[0.0; 2]; 3], vec![0, 1, 2]);
        }
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.points)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.at)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, self.round)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.of)
            .with_inserted_indices(Indices::U32(self.faces))
    }
}

/// What of the polygon `rim` is on the side where `side` is positive.
fn clip(rim: &[Vec2], side: impl Fn(Vec2) -> f32) -> Vec<Vec2> {
    let mut out = Vec::with_capacity(rim.len() + 1);
    for (k, &p) in rim.iter().enumerate() {
        let q = rim[(k + 1) % rim.len()];
        let (a, b) = (side(p), side(q));
        if a >= 0.0 {
            out.push(p);
        }
        if (a >= 0.0) != (b >= 0.0) {
            out.push(p.lerp(q, a / (a - b)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use g2_rules::rules;
    use g2_sim::mission::{Campaign, Difficulty, Force, Goal, Mission, MissionId, Objective, Side};
    use g2_sim::{Faction, PlayerSetup, Rules, World};

    const OURS: (i64, i64) = (100, 60);
    const THEIRS: (i64, i64) = (340, 340);

    /// Our war factory and their command center, with `forces` about them, in an app without a picture.
    fn stage(forces: &[(u8, &str, (i64, i64))]) -> App {
        let id = |n: &str| rules().find(n).unwrap_or_else(|| panic!("{n}"));
        let forces = [(0, "EU War Factory", OURS), (1, "GLA Command Center", THEIRS)].iter().chain(forces);
        let forces: Vec<Force> = forces.map(|&(o, n, (x, y))| Force::new(o, id(n), x, y)).collect();
        let side = |faction| Side { faction, credits: 500_000, ai: None, general: None, builds: None };
        let mission = Mission {
            campaign: Campaign::HalfPastZero,
            key: "test",
            name: "Test",
            map: "Crater Ridge",
            briefing: "",
            sides: Box::leak(Box::new([side(Faction::Eu), side(Faction::Gla)])),
            forces: Box::leak(forces.into_boxed_slice()),
            objectives: Box::leak(Box::new([Objective { text: "", goal: Goal::Survive { ticks: 1_000_000 } }])),
            triggers: &[],
        };
        let rules: &'static Rules = Box::leak(Box::new(Rules { missions: Box::leak(Box::new([mission])), ..*rules() }));
        let setup = rules.missions[0].setup(g2_rules::crater_ridge(), 1, None);
        let players = Sim::players([Faction::Eu, Faction::Gla], false).map(|p| PlayerSetup { ai: None, ..p });
        let mut sim = Sim::new(g2_rules::crater_ridge(), None, 1, players);
        sim.world = World::with_mission(&setup, rules, MissionId(0), Difficulty::Normal);
        sim.step();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<Image>()
            .insert_resource(sim)
            .init_resource::<crate::sim::Previous>()
            .init_resource::<crate::sim::Hits>()
            .insert_resource(flat())
            .add_plugins(crate::view::ViewPlugin)
            .add_systems(PostUpdate, bevy::camera::visibility::calculate_bounds);
        app.world_mut().spawn(RtsCamera::new(Vec3::new(200.0, 0.0, 200.0), 400.0));
        // Models are measured a frame after they are there.
        (0..3).for_each(|_| app.update());
        app
    }

    /// Level ground, 400 by 400, in cells of 2.
    fn flat() -> Ground {
        Ground { cell: 2.0, margin: 10.0, across: 211, tops: vec![0.0; 211 * 211] }
    }

    /// The patches within `far` of `at`.
    fn about(app: &App, at: (i64, i64), far: f32) -> Vec<Patch> {
        let at = Vec2::new(at.0 as f32, at.1 as f32);
        app.world().resource::<Laid>().0.iter().filter(|p| p.at.distance(at) < far).copied().collect()
    }

    fn entity(app: &App, name: &str) -> EntityId {
        let world = &app.world().resource::<Sim>().world;
        world.entities().find(|e| world.rules.def(e.def).name == name).map(|e| e.id).unwrap()
    }

    /// A building has one as large as the ground it stands on, a tank one of its hull without the barrel,
    /// turned with it, and every man one of his own; what flies has none.
    #[test]
    fn each_has_a_patch_of_its_own_shape() {
        let app =
            stage(&[(0, "EU Aegis Tank", (150, 60)), (0, "EU Longbow", (200, 60)), (0, "EU Recon Trooper", (240, 60))]);
        let [factory] = about(&app, OURS, 5.0)[..] else { panic!("one patch") };
        let body = rules().def(rules().find("EU War Factory").unwrap()).body.unwrap().map(|b| b.to_f32());
        assert!((factory.half - Vec2::from(body)).abs().max_element() < 3.0, "{factory:?} on {body:?}");
        assert_eq!((factory.dark, factory.reach), BUILDING);
        let [tank] = about(&app, (150, 60), 5.0)[..] else { panic!("one patch") };
        assert!(tank.half.y > tank.half.x && tank.half.y < 6.0, "{tank:?}");
        let e = entity(&app, "EU Aegis Tank");
        let root = app.world().resource::<Mirror>().0[&e];
        let nose = (app.world().get::<Transform>(root).unwrap().rotation * Vec3::Z).xz();
        assert!(tank.way.distance(nose) < 1e-3);
        assert!(about(&app, (200, 60), 8.0).is_empty(), "under a helicopter");
        let men = about(&app, (240, 60), 5.0);
        assert!(!men.is_empty() && men.iter().all(|p| p.half == Vec2::splat(FEET)), "{men:?}");
    }

    /// Nothing on the ground tells of what the fog hides or who sneaks about, nor of somebody inside.
    #[test]
    fn no_patch_betrays_anything() {
        let mut app = stage(&[(1, "GLA Saboteur", (130, 90)), (1, "GLA Scorpion Tank", (340, 300))]);
        assert!(about(&app, (130, 90), 6.0).is_empty(), "stealth");
        assert!(about(&app, THEIRS, 60.0).is_empty(), "fog");
        app.world_mut().resource_mut::<Sim>().fog = false;
        app.update();
        assert!(!about(&app, (130, 90), 6.0).is_empty());
        assert_eq!(about(&app, THEIRS, 60.0).len(), 2);
        // And gone again at once with what it belongs to.
        app.world_mut().resource_mut::<Sim>().fog = true;
        app.update();
        assert!(about(&app, THEIRS, 60.0).is_empty(), "fog again");
        let mut app = stage(&[(0, "EU APC", (150, 60)), (0, "EU Recon Trooper", (150, 68))]);
        let before = about(&app, (150, 60), 20.0).len();
        let (man, carrier) = (entity(&app, "EU Recon Trooper"), entity(&app, "EU APC"));
        let mut sim = app.world_mut().resource_mut::<Sim>();
        sim.world.submit(g2_sim::PlayerId(0), g2_sim::CommandKind::Garrison { units: vec![man], container: carrier });
        (0..600).for_each(|_| sim.step());
        assert!(sim.world.entity(man).unwrap().inside.is_some());
        app.update();
        assert!(before > 1 && about(&app, (150, 60), 20.0).len() == 1);
    }

    /// A sold building's patch grows fainter with it, and what is left fades once it is gone.
    #[test]
    fn it_goes_with_its_building() {
        let mut app = stage(&[]);
        let factory = entity(&app, "EU War Factory");
        app.world_mut()
            .resource_mut::<Sim>()
            .world
            .submit(g2_sim::PlayerId(0), g2_sim::CommandKind::Sell { building: factory });
        let mut dark = BUILDING.0;
        while app.world().resource::<Sim>().world.entity(factory).is_some() {
            app.world_mut().resource_mut::<Sim>().step();
            app.update();
            let now = about(&app, OURS, 5.0).first().map_or(0.0, |p| p.dark);
            assert!(now <= dark && dark - now < 0.05, "{dark} to {now}");
            dark = now;
        }
        assert!(dark < 0.05, "{dark}");
    }

    /// On a slope every point of a patch is on the ground's own triangles, and what stands on a bridge
    /// leaves its patch on the deck and none on the ground beneath.
    #[test]
    fn it_lies_on_what_is_drawn() {
        let mut ground = flat();
        for (k, top) in ground.tops.iter_mut().enumerate() {
            *top = ((k % 211) as f32 * 0.7).sin() + (k / 211) as f32 * 0.3;
        }
        let p = Patch {
            at: Vec2::new(31.0, 47.0),
            way: Vec2::new(0.6, 0.8),
            half: Vec2::new(2.0, 4.0),
            round: 0.0,
            dark: 0.5,
            reach: 1.5,
            under: false,
        };
        let mut lay = Lay::default();
        lay.patch(&p, &ground, &[]);
        for q in &lay.points {
            let (i, j) = ((q[0] + 10.0) / 2.0, (q[2] + 10.0) / 2.0);
            assert_eq!((i.fract(), j.fract()), (0.0, 0.0));
            assert!((q[1] - LIFT - ground.point(i as usize, j as usize).y).abs() < 1e-5);
        }
        // All that is dark is covered.
        let covered = |at: Vec2| {
            lay.faces.chunks(3).any(|f| {
                let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(lay.points[f[k] as usize]).xz());
                [(a, b), (b, c), (c, a)].iter().all(|&(a, b)| (b - a).perp_dot(at - a) <= 1e-3)
            })
        };
        for (x, y) in (-20..=20).flat_map(|x| (-20..=20).map(move |y| (x as f32 / 20.0, y as f32 / 20.0))) {
            let at = p.world(Vec2::new(x * (p.half.x + 0.9 * p.reach), y * p.half.y));
            assert!(covered(at), "{at}");
        }

        let deck = Deck { a: Vec2::new(20.0, 47.0), dir: Vec2::X, len: 30.0, half: 3.0, ends: [5.0, 8.0] };
        let mut lay = Lay::default();
        lay.patch(&p, &ground, &[deck]);
        assert!(!lay.faces.is_empty());
        for f in lay.faces.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(lay.points[f[k] as usize]));
            assert!((b - a).cross(c - a).y > 0.0, "seen from above");
            for q in [a, b, c] {
                assert!((q.y - DECK_LIFT - deck.height(q.x - 20.0)).abs() < 1e-3 && (q.z - 47.0).abs() < 3.001, "{q}");
            }
        }
    }
}
