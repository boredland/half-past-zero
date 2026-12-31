//! Units behind buildings: what a building hides of a unit is filled in its side's colour, drawn
//! through the building, as in Zero Hour. Only what the local player sees anyway is filled in: never
//! a unit in the fog, a stealthed one or one inside something (`Sim::shows`).
//!
//! `find` works out on the CPU which units have a building between them and the camera, and only
//! those are drawn a second time (their far models, `behind.wesl`). The shader paints where the
//! depth buffer holds something nearer than the unit *and* no further than the building's far side,
//! so neither the unit's own front, nor other units, trees and hills behind the building count. What
//! flies before the building does, so it is drawn once more, over the paint (`Over`).

use std::collections::BTreeMap;

use bevy::camera::primitives::{Aabb, Frustum, Sphere};
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, CompareFunction, RenderPipelineDescriptor, SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;

use crate::camera::RtsCamera;
use crate::rehearse::{self, Rehearse, Stage};
use crate::sim::Sim;
use crate::view::{Assets3d, Mirror, SimRef, ViewSet};

const SHADER: &str = "embedded://g2_client/behind.wesl";

/// How bright the side's colour is, about half as bright to the eye as its paint, which stays apart
/// from a silhouette over it (Zero Hour halves it too).
const SHADE: f32 = 0.25;
/// How little of what is painted over still shows.
const ALPHA: f32 = 0.8;
/// As many buildings may hide one unit.
const WALLS: usize = 4;
/// How far a unit's box reaches past its model: the far model differs a little from the near one.
const MARGIN: f32 = 0.15;

pub fn plugin(app: &mut App) {
    bevy::asset::embedded_asset!(app, "behind.wesl");
    rehearse::material::<Hidden>(app);
    app.add_systems(Update, find.after(ViewSet)).add_systems(Rehearse, rehearse);
}

/// One hidden unit's paint: boxes are matrices from the world to a cube from -1 to 1.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, PartialEq)]
struct Hidden {
    #[uniform(0)]
    color: LinearRgba,
    /// How many of `walls` there are.
    #[uniform(0)]
    count: UVec4,
    #[uniform(0)]
    own: Mat4,
    #[uniform(0)]
    walls: [Mat4; WALLS],
}

impl Material for Hidden {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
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
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(depth) = &mut descriptor.depth_stencil {
            // Bevy's depth falls with the distance: this passes behind what is drawn. All of a unit's
            // pieces have the same depth at a pixel, so writing it lets only one of them paint there.
            depth.depth_compare = Some(CompareFunction::Less);
            depth.depth_write_enabled = Some(true);
        }
        Ok(())
    }
}

/// Each piece of a model, by its holder and itself, with its copy.
type Copies = Vec<([Entity; 2], Entity)>;

/// On the root of a unit behind something: its paint and what wears it.
#[derive(Component)]
struct Behind {
    paint: Handle<Hidden>,
    copies: Copies,
}

/// On the root of an aircraft in front of one: it again, among what is drawn after the paint.
#[derive(Component)]
struct Over(Copies);

/// A copied piece. It hangs on the unit's root and not on the piece, which may stay on the field as
/// a wreck.
#[derive(Component)]
struct Shade;

/// A building's box about its root, worked out once.
#[derive(Component, Clone, Copy)]
struct Bulk(Vec3, Vec3);

/// A building in view.
struct Block {
    /// From the world into its box.
    into: Mat4,
    at: Vec3,
    /// Half its longest diagonal.
    reach: f32,
    /// Its ground in the rules, half its width and length or its radius, and which way that lies.
    ground: Option<(Vec3, Quat, Result<Vec2, f32>)>,
    top: f32,
}

impl Block {
    fn holds(&self, p: Vec3) -> bool {
        p.y < self.top
            && self.ground.is_some_and(|(at, turn, size)| {
                let off = turn.inverse() * (p - at);
                match size {
                    Ok(half) => off.xz().abs().cmplt(half).all(),
                    Err(r) => off.xz().length() < r,
                }
            })
    }
}

/// The matrix from the world into a cube from -1 to 1 round the box `lo` to `hi` of what stands at `tf`.
fn into_box(tf: &Transform, lo: Vec3, hi: Vec3) -> Mat4 {
    let half = ((hi - lo) / 2.0).max(Vec3::splat(0.05));
    (tf.to_matrix() * Mat4::from_translation((lo + hi) / 2.0) * Mat4::from_scale(half)).inverse()
}

/// Whether the way from `from` to `to` leads through the box `into` leads to.
fn crosses(into: &Mat4, from: Vec3, to: Vec3) -> bool {
    let (a, b) = (into.transform_point3(from), into.transform_point3(to));
    let d = b - a;
    let d = Vec3::select(d.abs().cmplt(Vec3::splat(1e-6)), Vec3::splat(1e-6), d);
    let (s, t) = ((-1.0 - a) / d, (1.0 - a) / d);
    let (near, far) = (s.min(t).max_element().max(0.0), s.max(t).min_element().min(1.0));
    near < far
}

type Pieces<'w, 's> = Query<'w, 's, (&'static Transform, &'static Mesh3d, Option<&'static Aabb>), Without<Shade>>;
type Holders<'w, 's> =
    Query<'w, 's, (&'static Transform, &'static Visibility, &'static Children), (Without<Shade>, Without<SimRef>)>;

/// Every piece of the model under a root with `children`, by its holder and itself, with where it is
/// from the root. A ring on the ground has no pieces, and stays out.
fn pieces(children: &Children, holders: &Holders, parts: &Pieces) -> Vec<([Entity; 2], Transform)> {
    let mut out = Vec::new();
    for holder in children.iter() {
        let Ok((base, vis, inside)) = holders.get(holder) else { continue };
        if *vis == Visibility::Hidden {
            continue;
        }
        let own = inside.iter().filter_map(|p| Some(([holder, p], *base * *parts.get(p).ok()?.0)));
        out.extend(own);
    }
    out
}

/// The box round `pieces` in their root's space, once all of them are measured.
fn bounds(pieces: &[([Entity; 2], Transform)], parts: &Pieces) -> Option<(Vec3, Vec3)> {
    let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
    for ([_, p], tf) in pieces.iter().filter(|(_, tf)| tf.scale != Vec3::ZERO) {
        let aabb = parts.get(*p).ok()?.2?;
        let turned = Mat3::from_quat(tf.rotation).abs() * (Vec3::from(aabb.half_extents) * tf.scale.abs());
        let at = tf.transform_point(aabb.center.into());
        (lo, hi) = (lo.min(at - turned), hi.max(at + turned));
    }
    (lo.x <= hi.x).then_some((lo, hi))
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn find(
    mut commands: Commands,
    sim: Res<Sim>,
    (assets, mirror): (Option<Res<Assets3d>>, Res<Mirror>),
    mut paints: ResMut<Assets<Hidden>>,
    cam: Query<(&RtsCamera, Option<&Frustum>)>,
    roots: Query<
        (&Transform, &Children, Option<&Bulk>, Option<&Behind>, Option<&Over>),
        (With<SimRef>, Without<Shade>),
    >,
    (holders, parts): (Holders, Pieces),
    mut shades: Query<(&mut Transform, &mut Mesh3d), With<Shade>>,
    (worn, mut plain): (Query<&MeshMaterial3d<StandardMaterial>>, ResMut<Assets<StandardMaterial>>),
    mut glazed: Local<BTreeMap<AssetId<StandardMaterial>, Handle<StandardMaterial>>>,
) {
    let (Some(assets), Some((view, frustum))) = (assets.filter(|a| a.sculpted_look()), cam.iter().next()) else {
        return;
    };
    let eye = view.transform().translation;
    // The frustum is the last frame's, hence a little more than it.
    let in_view = |at: Vec3, reach: f32| {
        frustum.is_none_or(|f| f.intersects_sphere(&Sphere { center: at.into(), radius: reach + 3.0 }, false))
    };
    let world = &sim.world;
    let mut blocks: Vec<Block> = Vec::new();
    for (&id, &root) in &mirror.0 {
        // One without an entity is a building remembered but gone, which the player isn't to notice.
        let e = world.entity(id);
        if e.is_some_and(|e| world.rules.def(e.def).is_unit() || !sim.shows(e)) {
            continue;
        }
        let Ok((tf, children, bulk, ..)) = roots.get(root) else { continue };
        let Bulk(lo, hi) = match bulk {
            Some(b) => *b,
            None => {
                let Some((lo, hi)) = bounds(&pieces(children, &holders, &parts), &parts) else { continue };
                commands.entity(root).insert(Bulk(lo, hi));
                Bulk(lo, hi)
            }
        };
        let (at, reach) = (tf.transform_point((lo + hi) / 2.0), (hi - lo).length() / 2.0);
        if !in_view(at, reach) {
            continue;
        }
        let ground = e.map(|e| {
            let def = world.rules.def(e.def);
            let size = e.body.or(def.body).map(|b| Vec2::new(b[0].to_f32(), b[1].to_f32()));
            (sim.to_world(e.pos), Quat::from_rotation_y(crate::sim::facing(e)), size.ok_or(def.radius.to_f32()))
        });
        blocks.push(Block { into: into_box(tf, lo, hi), at, reach, ground, top: tf.translation.y + hi.y });
    }
    // Moves the copies along with what they copy, if they are still of all of `model`.
    let mut follow = |copies: &Copies, model: &Model, far: bool| {
        let same = copies.iter().map(|c| c.0).eq(model.iter().map(|p| p.0));
        for (&([_, piece], copy), (_, tf)) in copies.iter().zip(model).filter(|_| same) {
            let (Ok((mut old, mut mesh)), Ok((_, now, _))) = (shades.get_mut(copy), parts.get(piece)) else { continue };
            old.set_if_neq(*tf);
            if !far {
                mesh.set_if_neq(now.clone());
            }
        }
        same
    };
    let units = || {
        let of = |(&id, &root)| Some((world.entity(id)?, root, roots.get(root).ok()?));
        mirror.0.iter().filter_map(of).filter(|(e, ..)| world.rules.def(e.def).is_unit())
    };
    // Where each hidden one is, and how large.
    let mut painted: Vec<(Vec3, f32)> = Vec::new();
    for (e, root, (tf, children, _, behind, _)) in units() {
        let found = hidden(&sim, e, tf, &blocks, eye, &in_view, || {
            let all = pieces(children, &holders, &parts);
            let (lo, hi) = bounds(&all, &parts)?;
            Some((all, lo - MARGIN, hi + MARGIN))
        });
        let Some((all, paint)) = found else {
            if let Some(b) = behind {
                b.copies.iter().for_each(|&(_, copy)| commands.entity(copy).despawn());
                commands.entity(root).remove::<Behind>();
            }
            continue;
        };
        painted.push((tf.translation, world.rules.def(e.def).radius.to_f32()));
        if let Some(b) = behind
            && follow(&b.copies, &all, true)
        {
            if paints.get(&b.paint) != Some(&paint)
                && let Some(mut old) = paints.get_mut(&b.paint)
            {
                *old = paint;
            }
            continue;
        }
        behind.iter().flat_map(|b| &b.copies).for_each(|&(_, copy)| commands.entity(copy).despawn());
        let paint = paints.add(paint);
        let mut copies = Vec::with_capacity(all.len());
        commands.entity(root).with_children(|c| {
            for (which, tf) in all {
                let Ok((_, mesh, _)) = parts.get(which[1]) else { continue };
                let look = (assets.far_mesh(mesh), MeshMaterial3d(paint.clone()), NotShadowCaster, NotShadowReceiver);
                copies.push((which, c.spawn((Shade, look, tf)).id()));
            }
        });
        commands.entity(root).insert(Behind { paint, copies });
    }
    for (e, root, (tf, children, _, _, over)) in units() {
        let def = world.rules.def(e.def);
        if !def.flies() {
            continue;
        }
        let (at, r) = (tf.translation, def.radius.to_f32());
        let before = |&(p, size): &(Vec3, f32)| {
            let way = (p - eye).normalize();
            let along = (at - eye).dot(way);
            along < p.distance(eye) && (at - eye - way * along).length() < (r + size) * 2.0
        };
        if !sim.shows(e) || !painted.iter().any(before) {
            if let Some(Over(copies)) = over {
                copies.iter().for_each(|&(_, copy)| commands.entity(copy).despawn());
                commands.entity(root).remove::<Over>();
            }
            continue;
        }
        let all = pieces(children, &holders, &parts);
        if over.is_some_and(|o| follow(&o.0, &all, false)) {
            continue;
        }
        over.iter().flat_map(|o| &o.0).for_each(|&(_, copy)| commands.entity(copy).despawn());
        let mut copies = Vec::with_capacity(all.len());
        commands.entity(root).with_children(|c| {
            for (which, tf) in all {
                let (Ok((_, mesh, _)), Ok(worn)) = (parts.get(which[1]), worn.get(which[1])) else { continue };
                // The same but for its place in the frame: nothing shows through it.
                let look = glazed.get(&worn.id()).cloned().or_else(|| {
                    let look = glaze(plain.get(worn)?);
                    let look = plain.add(look);
                    glazed.insert(worn.id(), look.clone());
                    Some(look)
                });
                let Some(look) = look else { continue };
                copies.push((which, c.spawn((Shade, mesh.clone(), MeshMaterial3d(look), NotShadowCaster, tf)).id()));
            }
        });
        commands.entity(root).insert(Over(copies));
    }
    if assets.is_added() {
        glazed.retain(|&id, _| plain.contains(id));
    }
}

/// `worn` as an aircraft before a silhouette has it.
fn glaze(worn: &StandardMaterial) -> StandardMaterial {
    StandardMaterial { alpha_mode: AlphaMode::Blend, ..worn.clone() }
}

fn rehearse(
    mut stage: Stage,
    assets: Option<Res<Assets3d>>,
    mut plain: ResMut<Assets<StandardMaterial>>,
    mut paints: ResMut<Assets<Hidden>>,
) {
    let Some((mesh, made_of)) = assets.and_then(|a| a.examples(&plain)) else { return };
    let walls = [Mat4::IDENTITY; WALLS];
    let paint = paints.add(Hidden { color: LinearRgba::NONE, count: UVec4::ZERO, own: Mat4::IDENTITY, walls });
    stage.show(&mesh, &paint, &paints, false);
    for worn in made_of {
        let Some(look) = plain.get(&worn).map(glaze) else { continue };
        let look = plain.add(look);
        stage.show(&mesh, &look, &plain, false);
    }
}

/// The pieces of a model with where each is from its root.
type Model = Vec<([Entity; 2], Transform)>;

/// The pieces and the paint of `e`, drawn at `tf`, if any of `blocks` stands before it as seen from
/// `eye`; `model` tells its pieces and its box.
fn hidden(
    sim: &Sim,
    e: &g2_sim::Entity,
    tf: &Transform,
    blocks: &[Block],
    eye: Vec3,
    in_view: &impl Fn(Vec3, f32) -> bool,
    model: impl FnOnce() -> Option<(Model, Vec3, Vec3)>,
) -> Option<(Model, Hidden)> {
    let r = sim.world.rules.def(e.def).radius.to_f32();
    let rough = tf.translation;
    // One on its way out of the building that made it is still inside.
    if !sim.shows(e) || !in_view(rough, r * 2.0) || crate::leave::on_the_way(sim, e, 1.0, 0.0).is_some() {
        return None;
    }
    // Those whose box comes near the line of sight, by the balls round them.
    let way = (rough - eye).normalize();
    let close = |b: &&Block| {
        let off = b.at - eye;
        (off - way * off.dot(way)).length() < b.reach + r * 2.0 + 4.0 && off.length() < rough.distance(eye) + b.reach
    };
    let mut near: Vec<&Block> = blocks.iter().filter(close).collect();
    if near.is_empty() {
        return None;
    }
    let (all, lo, hi) = model()?;
    let middle = tf.transform_point((lo + hi) / 2.0);
    if near.iter().any(|b| b.holds(middle)) {
        return None;
    }
    let corner = |k: usize| Vec3::select(BVec3::new(k & 1 > 0, k & 2 > 0, k & 4 > 0), hi, lo);
    let points: Vec<Vec3> = (0..8).map(|k| tf.transform_point(corner(k))).chain([middle]).collect();
    near.retain(|b| points.iter().any(|&p| crosses(&b.into, eye, p)));
    if near.is_empty() {
        return None;
    }
    near.sort_by(|a, b| a.at.distance(rough).total_cmp(&b.at.distance(rough)));
    near.truncate(WALLS);
    let (_, owner) = sim.looks(e);
    let mut walls = [Mat4::IDENTITY; WALLS];
    walls.iter_mut().zip(&near).for_each(|(w, b)| *w = b.into);
    let color = (sim.team_color(owner?).to_linear() * SHADE).with_alpha(ALPHA);
    let count = UVec4::new(near.len() as u32, 0, 0, 0);
    Some((all, Hidden { color, count, own: into_box(tf, lo, hi), walls }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use g2_rules::rules;
    use g2_sim::mission::{Difficulty, Force, Goal, Mission, MissionId, Objective, Side};
    use g2_sim::{CommandKind, EntityId, Faction, PlayerId, PlayerSetup, Rules, World};

    const FACTORY: (i64, i64) = (100, 60);
    const THEIRS: (i64, i64) = (340, 340);

    /// Our war factory and their command center, with `forces` about them, in an app without a picture.
    fn stage(forces: &[(u8, &str, (i64, i64))]) -> App {
        let id = |n: &str| rules().find(n).unwrap_or_else(|| panic!("{n}"));
        let forces = [(0, "EU War Factory", FACTORY), (1, "GLA Command Center", THEIRS)].iter().chain(forces);
        let forces: Vec<Force> = forces.map(|&(o, n, (x, y))| Force::new(o, id(n), x, y)).collect();
        let side = |faction| Side { faction, credits: 500_000, ai: None, general: None, builds: None };
        let mission = Mission {
            campaign: g2_sim::mission::Campaign::HalfPastZero,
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
            .init_asset::<Hidden>()
            .insert_resource(sim)
            .init_resource::<crate::sim::Previous>()
            .init_resource::<crate::sim::Hits>()
            .add_plugins(crate::view::ViewPlugin)
            .add_systems(PostUpdate, bevy::camera::visibility::calculate_bounds);
        app
    }

    /// `d` behind the building at `at`, as the camera looks at it.
    fn rear(building: &str, at: (i64, i64), aside: i64) -> (i64, i64) {
        let d = rules().def(rules().find(building).unwrap());
        (at.0 + aside, at.1 - d.body.map_or(d.radius, |b| b[1]).to_f32().ceil() as i64 - 5)
    }

    /// The names of those with a silhouette, as seen from over `pivot`, and their paint.
    fn shown(app: &mut App, pivot: (i64, i64)) -> Vec<(&'static str, EntityId, Hidden)> {
        let pivot = Vec3::new(pivot.0 as f32, 0.0, pivot.1 as f32);
        let distance = crate::camera::DEFAULT_DISTANCE;
        let view = RtsCamera::new(pivot, distance);
        let old: Vec<Entity> = app.world_mut().query_filtered::<Entity, With<RtsCamera>>().iter(app.world()).collect();
        old.into_iter().for_each(|e| assert!(app.world_mut().despawn(e)));
        app.world_mut().spawn(view);
        // Models are measured a frame after they are there.
        for _ in 0..3 {
            app.update();
        }
        let found: Vec<(EntityId, Handle<Hidden>)> = app
            .world_mut()
            .query::<(&SimRef, &Behind)>()
            .iter(app.world())
            .map(|(r, b)| (r.0, b.paint.clone()))
            .collect();
        let (paints, sim) = (app.world().resource::<Assets<Hidden>>(), app.world().resource::<Sim>());
        let name = |id| sim.world.rules.def(sim.world.entity(id).unwrap().def).name;
        let mut out: Vec<_> =
            found.into_iter().map(|(id, p)| (name(id), id, paints.get(&p).unwrap().clone())).collect();
        out.sort_by_key(|f| f.0);
        out
    }

    fn names(app: &mut App, pivot: (i64, i64)) -> Vec<&'static str> {
        shown(app, pivot).iter().map(|f| f.0).collect()
    }

    /// Own and enemy units behind a building show, each in its side's colour, and go again when the
    /// view turns; one before the building or far from it does not.
    #[test]
    fn who_is_behind_a_building_shows() {
        let mut app = stage(&[
            (0, "EU Aegis Tank", rear("EU War Factory", FACTORY, 3)),
            (1, "GLA Technical", rear("EU War Factory", FACTORY, -4)),
            (0, "EU Fox LRV", (FACTORY.0, FACTORY.1 + 22)),
            (0, "EU Howitzer", (FACTORY.0 + 40, FACTORY.1)),
            (0, "EU Longbow", (FACTORY.0, FACTORY.1 + 1)),
        ]);
        let found = shown(&mut app, FACTORY);
        assert_eq!(found.iter().map(|f| f.0).collect::<Vec<_>>(), ["EU Aegis Tank", "GLA Technical"]);
        let sim = app.world().resource::<Sim>();
        for ((.., paint), owner) in found.iter().zip([PlayerId(0), PlayerId(1)]) {
            assert_eq!(paint.color, (sim.team_color(owner).to_linear() * SHADE).with_alpha(ALPHA));
            assert_eq!(paint.count.x, 1);
        }
        let shades = |app: &mut App| app.world_mut().query::<&Shade>().iter(app.world()).count();
        assert!(shades(&mut app) > 8);
        // The helicopter over the roof flies before them, so it is drawn over their paint.
        let over: Vec<EntityId> =
            app.world_mut().query_filtered::<&SimRef, With<Over>>().iter(app.world()).map(|r| r.0).collect();
        let sim = app.world().resource::<Sim>();
        assert!(over.len() == 1 && sim.world.entity(over[0]).is_some_and(|e| sim.world.rules.def(e.def).flies()));
        // Seen from the other side, what stood behind stands before.
        for mut cam in app.world_mut().query::<&mut RtsCamera>().iter_mut(app.world_mut()) {
            cam.yaw += std::f32::consts::PI;
        }
        app.update();
        let left: Vec<EntityId> =
            app.world_mut().query_filtered::<&SimRef, With<Behind>>().iter(app.world()).map(|r| r.0).collect();
        let name = |id: &EntityId| {
            let world = &app.world().resource::<Sim>().world;
            world.rules.def(world.entity(*id).unwrap().def).name
        };
        let left: Vec<&str> = left.iter().map(name).collect();
        assert!(left.contains(&"EU Fox LRV") && !left.contains(&"GLA Technical"), "{left:?}");
    }

    /// Whom the player doesn't see stays unseen: the same units show once nothing is hidden.
    #[test]
    fn fog_and_stealth_are_kept() {
        let mut app = stage(&[
            (1, "GLA Saboteur", rear("EU War Factory", FACTORY, 0)),
            (1, "GLA Scorpion Tank", rear("GLA Command Center", THEIRS, 0)),
        ]);
        assert!(names(&mut app, FACTORY).is_empty(), "stealth");
        assert!(names(&mut app, THEIRS).is_empty(), "fog");
        app.world_mut().resource_mut::<Sim>().fog = false;
        assert!(names(&mut app, FACTORY).contains(&"GLA Saboteur"));
        assert!(names(&mut app, THEIRS).contains(&"GLA Scorpion Tank"));
    }

    /// Nobody inside something shows, nor what is only just rolling out of its factory.
    #[test]
    fn who_is_inside_does_not_show() {
        let spot = rear("EU War Factory", FACTORY, 0);
        let mut app = stage(&[(0, "EU APC", spot), (0, "EU Recon Trooper", (spot.0, spot.1 - 6))]);
        assert_eq!(names(&mut app, FACTORY), ["EU APC", "EU Recon Trooper"]);
        let mut sim = app.world_mut().resource_mut::<Sim>();
        let of = |sim: &Sim, name: &str| {
            sim.world.entities().find(|e| sim.world.rules.def(e.def).name == name).map(|e| e.id)
        };
        let [carrier, man, factory] = ["EU APC", "EU Recon Trooper", "EU War Factory"].map(|n| of(&sim, n).unwrap());
        sim.world.submit(PlayerId(0), CommandKind::Garrison { units: vec![man], container: carrier });
        for _ in 0..600 {
            sim.step();
        }
        assert!(sim.world.entity(man).unwrap().inside.is_some());
        assert_eq!(names(&mut app, FACTORY), ["EU APC"]);
        let mut sim = app.world_mut().resource_mut::<Sim>();
        let def = rules().find("EU Fox LRV").unwrap();
        sim.world.submit(PlayerId(0), CommandKind::Train { producer: factory, def });
        while of(&sim, "EU Fox LRV").is_none() {
            sim.step();
        }
        let mut seen = 0;
        loop {
            let sim = app.world().resource::<Sim>();
            let e = sim.world.entities().find(|e| e.def == def).unwrap();
            if crate::leave::on_the_way(sim, e, 1.0, 0.0).is_none() {
                break;
            }
            assert_eq!(names(&mut app, FACTORY), ["EU APC"]);
            app.world_mut().resource_mut::<Sim>().step();
            seen += 1;
        }
        assert!(seen > 10, "{seen}");
    }

    #[test]
    fn a_line_of_sight_crosses_a_box_or_does_not() {
        let tf = Transform::from_xyz(10.0, 0.0, 0.0).with_rotation(Quat::from_rotation_y(0.5));
        let into = into_box(&tf, Vec3::new(-2.0, 0.0, -2.0), Vec3::new(2.0, 6.0, 2.0));
        let eye = Vec3::new(10.0, 80.0, 50.0);
        assert!(crosses(&into, eye, Vec3::new(10.0, 0.0, -4.0)), "behind it");
        assert!(!crosses(&into, eye, Vec3::new(10.0, 0.0, 8.0)), "before it");
        assert!(!crosses(&into, eye, Vec3::new(20.0, 0.0, -4.0)), "beside it");
        assert!(!crosses(&into, eye, Vec3::new(10.0, 9.0, 0.0)), "over it");
    }
}
