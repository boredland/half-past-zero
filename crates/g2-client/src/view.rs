//! Mirrors sim entities as procedural models (`models.rs`), or, when a native build finds a
//! decoded copy of the 2013 alpha (`alpha.rs`), as the alpha's own models.
//!
//! Each sim entity gets one root (`SimRef` + `Transform` at its ground position) with the model's
//! parts as children. Foundations are `site.rs`'s.
//! Overlays (collector counts, health bars) are drawn by `hud.rs`; `overlay_anchor` and
//! `depot_label` supply their position and data.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use g2_sim::{BuildingRole, Class, EntityId, Faction};

use crate::chores::{Chores, Slowly};
use crate::models::{self, Part, Prim, Slot};
use crate::sculpt::PieceMeshes;
use crate::sculpt::rubble::Fall;
use crate::sculpt::site::{Layer, Relief};
use crate::sim::{Previous, Sim, to_world};

/// Links a render entity to its sim entity.
#[derive(Component)]
pub struct SimRef(pub EntityId);

/// What the model under a root was made for: the def, in whose colours. Another one is made when a
/// unit is refitted, changes hands, drops its disguise, or gets something put on it (`worn.rs`).
#[derive(Component, Clone, Copy, PartialEq)]
struct Made(g2_sim::DefId, Option<g2_sim::PlayerId>, Look, u8);

/// Which of a def's looks something has: how much it has made of salvage, or that it is a hole.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    Plain,
    Geared(u8),
    Hole,
}

impl Look {
    fn of(e: &g2_sim::Entity) -> Look {
        match e.gear {
            _ if e.is_hole() => Look::Hole,
            0 => Look::Plain,
            _ if e.disguise.is_some() => Look::Plain,
            g => Look::Geared(g),
        }
    }
}

/// The finished model under a root; scaled vertically while under construction.
#[derive(Component)]
pub(crate) struct Body;

/// Scaffold shown while the building is a foundation.
#[derive(Component)]
struct Scaffold;

/// A deployable unit's stabiliser legs: they slide out while it sets up (scaled across by the
/// deploy progress) and are hidden while it is packed.
#[derive(Component)]
pub(crate) struct Outriggers;

/// A dark ring under an own stealth unit, shown while it is hidden from the enemy.
#[derive(Component)]
struct StealthHalo;

/// What a kill leaves behind: it sits on the ground for `life` seconds, then sinks out of sight
/// over the last `SINK_SECS` and goes.
#[derive(Component, Clone, Copy)]
pub(crate) struct Wreck {
    pub age: f32,
    pub life: f32,
    depth: f32,
    pub ground: f32,
}

impl Wreck {
    /// Lowers `tf` as far as the wreck has sunk by its age (not at all before its last
    /// `SINK_SECS`).
    pub fn sink(&self, tf: &mut Transform) {
        let sunk = ((self.age - (self.life - SINK_SECS)) / SINK_SECS).clamp(0.0, 1.0);
        if sunk > 0.0 {
            tf.translation.y =
                self.ground - self.depth * sunk + (tf.translation.y - self.ground).max(0.0) * (1.0 - sunk);
        }
    }
}

/// What is left of a vehicle, or its turret, on its way through the air: `vel` and `spin` a
/// second. One that `bursts` goes up in a second blast, `size` wide, where it comes down.
#[derive(Component)]
struct Flung {
    vel: Vec3,
    spin: Vec3,
    ground: f32,
    bursts: bool,
    size: f32,
}

/// Leaves the hulk of each vehicle and aircraft shot down in plain sight, burnt black, for its
/// root to go without (`sync_entities`). As in Zero Hour a tank's turret is blown off it, a light
/// vehicle is thrown up into the air and goes up again where it lands, and an aircraft falls. What
/// was run over is pressed flat where it stood.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn leave_hulks(
    mut commands: Commands,
    sim: Res<Sim>,
    assets: Res<Assets3d>,
    mirror: Res<Mirror>,
    hits: Res<crate::sim::Hits>,
    roots: Query<(&Transform, &Children, &InheritedVisibility), With<SimRef>>,
    bodies: Query<(&GlobalTransform, &Children), With<Body>>,
    parts: Query<(&crate::procanim::Moving, &Transform), Without<SimRef>>,
) {
    use crate::models::Motion;
    for shot in &hits.0 {
        let crate::sim::Shot::Hit { killed: true, target: Some(what), on: Some(id), at: spot, crushed, .. } = *shot
        else {
            continue;
        };
        let def = sim.world.rules.def(what);
        let vehicle = def.is_unit() && def.armour != g2_sim::Armour::Infantry;
        if !vehicle || sim.world.entity(id).is_some() || assets.alpha.contains_key(def.name) {
            continue;
        }
        let Some((root, children, seen)) = mirror.0.get(&id).and_then(|&r| roots.get(r).ok()) else { continue };
        let Some(body) = children.iter().find(|&c| bodies.contains(c)).filter(|_| seen.get()) else { continue };
        let (at, inside) = bodies.get(body).unwrap();
        let mut at = at.compute_transform();
        if crushed {
            at.scale.y *= FLAT;
        }
        let ground = sim.ground_y(at.translation.x, at.translation.z);
        let r = def.radius.to_f32();
        let salt = (id.index as f32 * 0.618_034).fract() * std::f32::consts::TAU;
        let side = Vec3::new(salt.cos(), 0.0, salt.sin());
        let fling = |vel: Vec3, spin: Vec3, bursts: bool| Flung { vel, spin, ground, bursts, size: r };
        let wreck = Wreck { age: 0.0, life: UNIT_WRECK_SECS, depth: r + 1.0, ground };
        for part in inside.iter() {
            commands.entity(part).remove::<crate::procanim::Moving>();
        }
        commands.entity(body).remove::<(ChildOf, Body)>().insert((crate::menu::MatchEntity, at, wreck));
        // One that burns first keeps its paint, and its turret, until it goes up.
        if let Some(secs) = crate::fx::burns(def, id).filter(|_| !crushed) {
            commands.entity(body).insert(Burning(secs, spot));
            continue;
        }
        let motion = |p: Entity| parts.get(p).ok().map(|m| m.0.motion);
        for part in inside.iter().filter(|&p| motion(p) != Some(Motion::Rider)) {
            commands.entity(part).insert(MeshMaterial3d(assets.rubble.clone()));
        }
        if crushed {
            continue;
        }
        let own = |p: Entity| parts.get(p).map_or(Transform::IDENTITY, |p| *p.1);
        let gait = crate::fx::Gait::of(def);
        if gait == crate::fx::Gait::Airborne {
            let rotors = inside.iter().filter_map(|p| match motion(p)? {
                Motion::Spin { pivot, rate } => Some((p, pivot, rate)),
                _ => None,
            });
            let high = at.translation.y - ground > 3.0;
            let speed = if high { def.speed().to_f32() * g2_sim::TICKS_PER_SECOND as f32 } else { 0.0 };
            commands.entity(body).insert(Crash::of(def, rotors.collect(), root.rotation * Vec3::Z * speed, salt < 3.1));
        } else if gait == crate::fx::Gait::Wheeled {
            // Its front wheels come off it, and whoever rode on it.
            let wheels = inside.iter().filter(|&p| matches!(motion(p), Some(Motion::Steered { .. })));
            for (k, wheel) in wheels.take(2).enumerate() {
                let way = root.rotation * Vec3::new(if k == 0 { 5.0 } else { -6.5 }, 0.0, 4.0 - 3.0 * k as f32);
                let vel = way + Vec3::Y * (11.0 + 3.0 * k as f32);
                let flung = Flung { ground: ground + 0.3, ..fling(vel, way.cross(Vec3::Y) * -0.9, false) };
                shed(&mut commands, &[(wheel, own(wheel))], at, Vec3::X, flung);
            }
            let rider = inside.iter().filter(|&p| motion(p) == Some(Motion::Rider));
            let rider: Vec<_> = rider.map(|p| (p, own(p))).collect();
            if !rider.is_empty() {
                let way = root.rotation * Vec3::Z * 9.0;
                let spin = way.cross(Vec3::Y) * -0.9;
                let flung = Flung { ground: ground + 0.35, ..fling(way + Vec3::Y * 12.0, spin, false) };
                shed(&mut commands, &rider, at, Vec3::Z, flung);
            }
            commands.entity(body).insert(fling(side * 2.5 + Vec3::Y * 13.0, side.cross(Vec3::Y) * -4.2, true));
        } else {
            let hub = |p: Entity| match parts.get(p).ok()?.0.motion {
                Motion::Turret(hub) | Motion::Barrel { pivot: hub, .. } | Motion::Missile { pivot: hub, .. } => {
                    Some(hub)
                }
                Motion::Rotary { mount: Some((hub, _)), .. } => Some(hub),
                _ => None,
            };
            let top: Vec<Entity> = inside.iter().filter(|&p| hub(p).is_some()).collect();
            if let Some(hub) = top.first().and_then(|&p| hub(p)) {
                // It turns over once about its own middle in the air, and lies where it drops: it is
                // hollow below, so it lands the right way up.
                let hub = hub + Vec3::Y * LYING;
                for &part in &top {
                    let mut tf = *parts.get(part).unwrap().1;
                    tf.translation -= hub;
                    commands.entity(part).insert(tf);
                }
                let at = Transform { translation: at.transform_point(hub), ..at };
                let wreck = Wreck { age: 0.0, life: UNIT_WRECK_SECS, depth: 3.0, ground };
                let (up, drop) = (15.0, (at.translation.y - ground - LYING).max(0.0));
                let turn = std::f32::consts::TAU * FALL / (up + (up * up + 2.0 * FALL * drop).sqrt());
                let hop = Flung {
                    ground: ground + LYING,
                    ..fling(side * 6.5 + Vec3::Y * up, side.cross(Vec3::Y) * -turn, false)
                };
                let turret = (crate::menu::MatchEntity, at, Visibility::default(), wreck, hop);
                commands.spawn(turret).add_children(&top);
            }
        }
    }
}

/// The parts `loose`, where they are in a body that is at `at`, come off it and are `flung` by
/// themselves, to lie where they land with `side` up.
fn shed(commands: &mut Commands, loose: &[(Entity, Transform)], at: Transform, side: Vec3, flung: Flung) {
    let middle = loose.iter().map(|p| p.1.translation).sum::<Vec3>() / loose.len().max(1) as f32;
    let laid = Quat::from_rotation_arc(Vec3::Y, side);
    for &(part, tf) in loose {
        let off = Transform { translation: tf.translation - middle, ..tf };
        commands.entity(part).insert(Transform::from_rotation(laid.inverse()) * off);
    }
    let from = Transform::from_translation(at.transform_point(middle)).with_rotation(at.rotation * laid);
    let wreck = Wreck { age: 0.0, life: UNIT_WRECK_SECS, depth: 1.2, ground: flung.ground };
    let parts: Vec<Entity> = loose.iter().map(|p| p.0).collect();
    commands
        .spawn((crate::menu::MatchEntity, from.with_scale(at.scale), Visibility::default(), wreck, flung))
        .add_children(&parts);
}

/// An aircraft shot down, until it hits the ground. One with rotors comes down in a wide ring, turning
/// about itself ever faster, and loses its blades on the way; a jet flies on, rolling over, and blows
/// up once more before it is down. Both trail fire and soot.
///
/// src: Zero Hour's `HelicopterSlowDeathBehavior` of the Comanche and of the Helix, and the Raptor's
/// `JetSlowDeathBehavior`; gravity there is 64 of its feet a second each second, 16 of our metres.
#[derive(Component)]
struct Crash {
    vel: Vec3,
    /// How fast it goes round its ring, and about itself: now, more each second, and at most.
    ring: f32,
    spin: f32,
    faster: f32,
    most: f32,
    /// How fast it rolls.
    roll: f32,
    falls: f32,
    rotors: Vec<(Entity, Vec3, f32)>,
    /// When the blades come off, or it blows up again.
    then: f32,
    age: f32,
    sooted: f32,
    size: f32,
}

impl Crash {
    fn of(def: &g2_sim::Def, rotors: Vec<(Entity, Vec3, f32)>, vel: Vec3, left: bool) -> Crash {
        let way = if left { 1f32 } else { -1.0 }.to_radians();
        let (ring, spin, faster, most, falls, then) = match def.name {
            _ if rotors.is_empty() => (0.0, 0.0, 0.0, 0.0, 1.1, 0.5),
            n if n.starts_with("APA Air Transport") => (80.0, 40.0, 16.7, 120.0, 0.08, 1.0),
            _ => (140.0, 100.0, 100.0, 300.0, 0.12, 1.5),
        };
        let roll = if rotors.is_empty() { 6.0 } else { 0.0 };
        let size = def.radius.to_f32();
        Crash {
            vel,
            ring: ring * way,
            spin: spin * way,
            faster: faster * way,
            most: most * way.abs(),
            roll,
            falls: falls * 16.0,
            rotors,
            then,
            age: 0.0,
            sooted: 0.0,
            size,
        }
    }

    /// Moves it on by `dt`; whether `then` has come.
    fn step(&mut self, tf: &mut Transform, dt: f32) -> bool {
        self.vel = Quat::from_rotation_y(self.ring * dt) * self.vel;
        self.vel.y -= self.falls * dt;
        self.spin = (self.spin + self.faster * dt).clamp(-self.most, self.most);
        tf.translation += self.vel * dt;
        tf.rotation = Quat::from_rotation_y(self.spin * dt) * tf.rotation * Quat::from_rotation_z(self.roll * dt);
        let before = self.age;
        self.age += dt;
        before < self.then && self.age >= self.then
    }
}

/// Metres between two puffs of soot behind a `Crash`.
const SOOT_STEP: f32 = 1.6;

/// Moves what fell out of the sky until it bursts on the ground.
fn crash(
    mut commands: Commands,
    sim: Res<Sim>,
    time: Res<Time>,
    living: Option<ResMut<crate::fx::Living>>,
    mut q: Query<(Entity, &mut Crash, &mut Transform)>,
    mut parts: Query<&mut Transform, Without<Crash>>,
) {
    let Some(mut living) = living else { return };
    let dt = time.delta_secs() * sim.speed as f32;
    for (id, mut f, mut tf) in &mut q {
        let then = f.step(&mut tf, dt);
        let ground = sim.ground_y(tf.translation.x, tf.translation.z);
        if tf.translation.y <= ground {
            living.later.push((0.0, tf.translation.with_y(ground + 1.0), f.size * 0.7));
            commands.entity(id).despawn();
            continue;
        }
        f.sooted += f.vel.length() * dt;
        if f.sooted > SOOT_STEP {
            f.sooted = 0.0;
            living.soot.push((tf.translation + Vec3::Y * 0.8, f.size));
        }
        for &(part, pivot, rate) in &f.rotors {
            if let Ok(mut tf) = parts.get_mut(part) {
                *tf = crate::procanim::turn(&tf, pivot, Quat::from_rotation_y(rate * dt));
            }
        }
        if !then {
            continue;
        }
        if f.rotors.is_empty() {
            living.later.push((0.0, tf.translation, f.size * 0.45));
        }
        for (k, &(part, pivot, rate)) in f.rotors.iter().enumerate() {
            let Ok(own) = parts.get(part) else { continue };
            let out = tf.rotation * pivot.with_y(0.0).normalize_or(if k % 2 == 0 { Vec3::X } else { Vec3::NEG_X });
            let vel = out * 7.0 + Vec3::Y * 9.0 + f.vel * 0.4;
            let spin = Vec3::new(1.1, 14.0 * rate.signum(), 0.7);
            let flung = Flung { vel, spin, ground: ground + 0.2, bursts: false, size: f.size };
            shed(&mut commands, &[(part, *own)], *tf, Vec3::Y, flung);
        }
        f.rotors.clear();
    }
}

/// A vehicle on fire, for so many seconds yet, and where: then it goes up and is burnt black.
#[derive(Component)]
struct Burning(f32, g2_sim::Vec2);

fn burn(
    mut commands: Commands,
    sim: Res<Sim>,
    time: Res<Time>,
    assets: Res<Assets3d>,
    mut heard: Option<ResMut<crate::sim::Heard>>,
    mut q: Query<(Entity, &mut Burning, &Children)>,
) {
    for (id, mut b, parts) in &mut q {
        // As the fire on it does (`fx::live`).
        b.0 -= if sim.speed == 0 { 0.0 } else { time.delta_secs() };
        if b.0 > 0.0 {
            continue;
        }
        commands.entity(id).remove::<Burning>();
        for part in parts.iter() {
            commands.entity(part).insert(MeshMaterial3d(assets.rubble.clone()));
        }
        if let Some(heard) = &mut heard {
            heard.0.push((crate::audio::Cue::Kill { building: false }, Some(b.1)));
        }
    }
}

/// How much of its height a vehicle keeps that was run over.
const FLAT: f32 = 0.35;
/// How high the middle of a turret that lies on the ground is.
const LYING: f32 = 0.7;
/// How fast what is flung falls, metres a second each second.
pub(crate) const FALL: f32 = 32.0;

/// Moves what was `Flung` until it comes down.
fn fling(
    mut commands: Commands,
    sim: Res<Sim>,
    time: Res<Time>,
    living: Option<ResMut<crate::fx::Living>>,
    mut q: Query<(Entity, &mut Flung, &mut Transform)>,
) {
    let Some(mut living) = living else { return };
    let dt = time.delta_secs() * sim.speed as f32;
    for (id, mut f, mut tf) in &mut q {
        f.vel.y -= FALL * dt;
        tf.translation += f.vel * dt;
        tf.rotation = Quat::from_scaled_axis(f.spin * dt) * tf.rotation;
        if f.vel.y < 0.0 && tf.translation.y <= f.ground {
            tf.translation.y = f.ground;
            commands.entity(id).remove::<Flung>();
            // It comes to rest nearly flat.
            let flat = Vec3::new(0.1, 1.0, 0.06).normalize();
            tf.rotation = Quat::from_rotation_arc(tf.rotation * Vec3::Y, flat) * tf.rotation;
            if f.bursts {
                living.later.push((0.0, tf.translation + Vec3::Y, f.size * 0.7));
                commands.entity(id).despawn();
            }
        }
    }
}

pub(crate) const SINK_SECS: f32 = 6.0;
/// Unit and building wrecks stay this long.
const UNIT_WRECK_SECS: f32 = 25.0;
const BUILDING_WRECK_SECS: f32 = 70.0;

/// Present in screenshot mode: effects keep their spawn state so the captured frame shows them.
#[derive(Resource)]
pub struct FreezeEffects;

#[derive(Resource, Default)]
pub struct Mirror(pub BTreeMap<EntityId, Entity>);

/// The meshes of the box-built parts there still are, by `surface::key`: the legs of units that
/// deploy. UVs in metres for the part's size, so the surface maps keep their scale.
fn part_meshes(meshes: &mut Assets<Mesh>) -> PartMeshes {
    let mut out = PartMeshes::default();
    for def in g2_rules::rules().defs.iter().filter(|d| d.deploy.is_some()) {
        for p in models::outriggers(def) {
            let key = crate::surface::key(&p);
            out.parts.entry(key).or_insert_with(|| meshes.add(crate::surface::part_mesh(key)));
        }
    }
    out
}

#[derive(Default)]
struct PartMeshes {
    parts: BTreeMap<(u8, [i32; 3]), Handle<Mesh>>,
    treads: BTreeMap<(u8, [i32; 3]), [Handle<Mesh>; crate::surface::TREAD_PHASES]>,
    /// A screen's, one for each of `screen::windows`; the first is in `parts` as well.
    reels: BTreeMap<(u8, [i32; 3]), crate::screen::Reel>,
}

/// The sculpted models' meshes. They take a while to make and much memory, so a model's are made
/// when a match first needs it, and kept for the matches after.
#[derive(Default)]
struct SculptMeshes {
    /// And whether with the snow on it.
    made: BTreeMap<u16, bool>,
    /// The far version of each mesh, by the near one's id.
    far: BTreeMap<AssetId<Mesh>, Handle<Mesh>>,
    pieces: PartMeshes,
    /// What those are made of (`Slot::index`).
    slots: BTreeSet<u8>,
    /// How high each model stands where, for its building site.
    reliefs: BTreeMap<u16, Relief>,
    /// What each model that falls apart breaks into, with the meshes of each chunk.
    falls: BTreeMap<u16, (Fall, Vec<ChunkMeshes>)>,
}

/// The meshes of a chunk: whether in the owner's colour, near and far.
type ChunkMeshes = Vec<(bool, [Handle<Mesh>; 2])>;

/// What stands on a def's building site (`site.rs`), and the building's outline.
struct SiteMeshes {
    relief: Relief,
    pieces: Vec<(Layer, Part, Handle<Mesh>)>,
}

impl SculptMeshes {
    /// Makes the meshes of the def called `name`, if it is sculpted and they aren't there yet.
    fn stock(&mut self, name: &str, snow: bool, meshes: &mut Assets<Mesh>) {
        if let Some(model) = crate::sculpt::model_of(name) {
            self.stock_model(model, snow, meshes);
        }
    }

    fn has(&self, model: u16, snow: bool) -> bool {
        self.made.get(&model).is_some_and(|&with| with >= (snow && crate::sculpt::holds_snow(model)))
    }

    fn stock_model(&mut self, model: u16, snow: bool, meshes: &mut Assets<Mesh>) {
        if !self.has(model, snow) {
            self.put(crate::chores::now(crate::sculpt::make(model, snow)), meshes);
        }
    }

    fn put(&mut self, made: crate::sculpt::Made, meshes: &mut Assets<Mesh>) {
        let crate::sculpt::Made { model, snow, pieces, relief, fall } = made;
        self.made.insert(model, snow);
        if let Some(mut fall) = fall {
            let handles = fall.chunks.iter_mut().map(|c| {
                let own = std::mem::take(&mut c.meshes).into_iter();
                own.map(|(team, pair)| (team, pair.map(|m| meshes.add(m)))).collect()
            });
            let handles = handles.collect();
            self.falls.insert(model, (fall, handles));
        }
        self.reliefs.insert(model, relief);
        for (part, piece) in pieces {
            let mut add = |pair: [Mesh; 2]| {
                let [near, far] = pair.map(|m| meshes.add(m));
                self.far.insert(near.id(), far);
                near
            };
            self.slots.insert(part.slot.index());
            let key = crate::surface::key(&part);
            match piece {
                PieceMeshes::Still(pair) => drop(self.pieces.parts.insert(key, add(*pair))),
                PieceMeshes::Belt(run) => {
                    let mut run = run.into_iter().map(&mut add);
                    let run = std::array::from_fn(|_| run.next().expect("a mesh for every phase"));
                    self.pieces.treads.insert(key, run);
                }
                PieceMeshes::Reel(run) => {
                    let run: crate::screen::Reel = run.into_iter().map(|m| meshes.add(m)).collect();
                    self.pieces.parts.insert(key, run[0].clone());
                    self.pieces.reels.insert(key, run);
                }
            }
        }
    }
}

/// Sculpted models, and whether each is wanted with the snow on it.
type Models = Vec<(u16, bool)>;

#[derive(Resource)]
pub(crate) struct Assets3d {
    cube: Handle<Mesh>,
    pub cylinder: Handle<Mesh>,
    /// `part_meshes`; none with an imported alpha: a part it has no model for (scaffolds,
    /// mostly) is drawn on the plain primitives above.
    parts: PartMeshes,
    sculpts: SculptMeshes,
    /// The factions whose sculpted models are all made (`stock_match`), without snow or with it.
    stocked: Vec<(Option<Faction>, bool)>,
    /// Every slot but `Team` per faction (`None` for neutral resources); `SlotKey::vehicle`
    /// keys hold the vehicles' variants of the metal slots.
    materials: BTreeMap<(Option<Faction>, SlotKey), Handle<StandardMaterial>>,
    /// `Slot::Team` per `models::TEAM_PALETTE` entry.
    team: Vec<Handle<StandardMaterial>>,
    /// `Slot::Screen` off and on.
    screen: [Handle<StandardMaterial>; 2],
    /// What runs on the screens, once there is a model with one.
    film: Option<Handle<Image>>,
    /// Rubble left where something died (its scorch mark is `fx::Palette::scorch`).
    pub(crate) rubble: Handle<StandardMaterial>,
    /// What a poisoned man has turned into.
    pub(crate) sickly: Handle<StandardMaterial>,
    /// Imported alpha models by def name: scene and the offset that puts its footprint's
    /// centre on the entity.
    alpha: BTreeMap<&'static str, (Handle<WorldAsset>, Vec3)>,
    /// Building sites by def name, each made when the first of its kind goes up.
    sites: BTreeMap<&'static str, SiteMeshes>,
    /// A flat unit-radius ring, the team marker under alpha models.
    ring: Handle<Mesh>,
}

impl Assets3d {
    /// The plainer mesh that stands for `near` in a view from far off, or `near` itself.
    pub(crate) fn far_mesh(&self, near: &Mesh3d) -> Mesh3d {
        Mesh3d(self.sculpts.far.get(&near.id()).unwrap_or(&near.0).clone())
    }

    /// A mesh like all the sculpted models', and of what they are made of a material with surface maps and
    /// one without; `None` under an imported alpha.
    pub(crate) fn examples(
        &self,
        all: &Assets<StandardMaterial>,
    ) -> Option<(Handle<Mesh>, Vec<Handle<StandardMaterial>>)> {
        let mesh = self.sculpts.pieces.parts.values().next()?;
        let mapped = |m: &&Handle<StandardMaterial>| all.get(*m).is_some_and(|m| m.normal_map_texture.is_some());
        let with = self.materials.values().find(mapped);
        let without = self.materials.values().find(|m| !mapped(m));
        Some((mesh.clone(), with.into_iter().chain(without).cloned().collect()))
    }

    /// Whether the models are our own and not an imported alpha's.
    pub(crate) fn sculpted_look(&self) -> bool {
        !self.parts.parts.is_empty()
    }

    /// Makes what stands on `def`'s building site if it isn't there yet; how high its roof is, and its
    /// slab.
    pub(crate) fn site(
        &mut self,
        def: &g2_sim::Def,
        faction: Option<Faction>,
        meshes: &mut Assets<Mesh>,
    ) -> (f32, f32) {
        if !self.sites.contains_key(def.name) {
            let r = def.radius.to_f32();
            let relief = crate::sculpt::model_of(def.name)
                .and_then(|m| Some(self.sculpts.reliefs.get(&m)?.scaled(r / crate::sculpt::radius(m))))
                .unwrap_or_else(|| Relief::new(r * 0.95));
            let pieces = crate::sculpt::site::site(def.faction.or(faction), &relief);
            let pieces = pieces.into_iter().map(|p| (p.layer, p.part, meshes.add(p.mesh))).collect();
            self.sites.insert(def.name, SiteMeshes { relief, pieces });
        }
        let relief = &self.sites[def.name].relief;
        (relief.top(), relief.slab)
    }

    pub(crate) fn site_pieces(&self, name: &str) -> &[(Layer, Part, Handle<Mesh>)] {
        self.sites.get(name).map_or(&[], |s| &s.pieces)
    }

    pub(crate) fn relief(&self, def: &g2_sim::Def) -> Option<&Relief> {
        self.sites.get(def.name).map(|s| &s.relief)
    }

    /// A spot on the roofs of `def`'s model, from two numbers between 0 and 1.
    fn roof(&self, def: &g2_sim::Def, a: f32, b: f32) -> Option<Vec3> {
        let model = crate::sculpt::model_of(def.name).filter(|_| !self.alpha.contains_key(def.name))?;
        let spot = self.sculpts.reliefs.get(&model)?.work(a, b);
        Some(spot * def.radius.to_f32() / crate::sculpt::radius(model))
    }

    /// The outline of `e` as it is drawn, a building that looks like `def`.
    pub(crate) fn outline(&self, sim: &Sim, e: &g2_sim::Entity, def: &g2_sim::Def) -> Option<(Vec2, f32)> {
        let model = match house(sim, e) {
            Some(stand) => stand.alone(),
            None => crate::sculpt::model_of(def.name),
        };
        let relief = model.and_then(|m| self.sculpts.reliefs.get(&m));
        relief.filter(|_| !e.is_hole()).map(Relief::outline)
    }

    /// What `slot` is made of on a building of `faction` in palette entry `team`.
    pub(crate) fn material(&self, faction: Option<Faction>, team: usize, slot: Slot) -> Handle<StandardMaterial> {
        match slot {
            Slot::Team => self.team[team].clone(),
            Slot::Screen => self.screen[1].clone(),
            _ => self.materials[&(faction, SlotKey::from(slot))].clone(),
        }
    }

    /// What a screen looks like that is off, and one that is on.
    pub(crate) fn screen(&self) -> &[Handle<StandardMaterial>; 2] {
        &self.screen
    }

    /// Draws the clips as soon as a model with a screen is there, long before one is seen.
    fn thread(&mut self, materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>) {
        if self.film.is_some() || self.sculpts.pieces.reels.is_empty() {
            return;
        }
        let film = images.add(crate::screen::film());
        if let Some(mut lit) = materials.get_mut(&self.screen[1]) {
            lit.emissive_texture = Some(film.clone());
        }
        self.film = Some(film);
    }

    /// The sculpted models `def` is drawn with, and whether with the `snow` on them.
    fn models(&self, def: &g2_sim::Def, snow: bool) -> Models {
        if self.alpha.contains_key(def.name) {
            return Vec::new();
        }
        let own = crate::sculpt::model_of(def.name).map(|m| (m, snow));
        let wired = (def.name == "AOC FPV Drone").then(|| crate::sculpt::model_of(crate::sculpt::WIRED_FPV)).flatten();
        let worn = crate::worn::stock(def.name).filter_map(crate::sculpt::model_of);
        let geared = (1..=def.salvage.len() as u8).filter_map(|g| crate::sculpt::geared(def.name, g));
        own.into_iter().chain(wired.into_iter().chain(worn).chain(geared).map(|m| (m, false))).collect()
    }

    /// Makes the meshes that `def`'s model needs and that aren't there yet; whether any were.
    pub(crate) fn stock(&mut self, def: &g2_sim::Def, meshes: &mut Assets<Mesh>) -> bool {
        let new: Vec<_> = self.models(def, false).into_iter().filter(|&(m, snow)| !self.sculpts.has(m, snow)).collect();
        new.iter().for_each(|&(m, snow)| self.sculpts.stock_model(m, snow, meshes));
        !new.is_empty()
    }

    /// The models of every def of the factions in `sim`, its players' and any whose units are there,
    /// but for those of the factions that had their turn.
    fn roster(&self, sim: &Sim) -> Vec<(Option<Faction>, Models)> {
        let world = &sim.world;
        let there = world.entities().filter_map(|e| world.rules.def(e.def).faction);
        let sides = world.players().iter().map(|p| p.faction).chain(there).map(Some);
        let snow = sim.snowy();
        let mut roster = Vec::new();
        // And what is nobody's: supplies, oil, the map's own houses.
        for f in sides.chain([None]) {
            if self.stocked.contains(&(f, snow)) || roster.iter().any(|(had, _)| *had == f) {
                continue;
            }
            let defs = world.rules.defs.iter().filter(|d| d.faction == f);
            let mut all: Models = defs.flat_map(|d| self.models(d, snow)).collect();
            if f == Some(Faction::Gla) {
                let left = [crate::sculpt::HOLE, crate::sculpt::CRATE];
                all.extend(left.into_iter().filter_map(crate::sculpt::model_of).map(|m| (m, false)));
            }
            if f.is_none() && self.alpha.is_empty() {
                all.extend(sim.town.models().into_iter().map(|m| (m, snow)));
            }
            roster.push((f, all));
        }
        roster
    }

    /// Makes all that a match may show.
    fn stock_match(&mut self, sim: &Sim, meshes: &mut Assets<Mesh>) {
        for (f, models) in self.roster(sim) {
            models.into_iter().for_each(|(m, snow)| self.sculpts.stock_model(m, snow, meshes));
            self.stocked.push((f, sim.snowy()));
        }
    }

    /// Makes what stands on the battlefield as it is, which is all that is seen behind the main menu.
    fn stock_sight(&mut self, sim: &Sim, meshes: &mut Assets<Mesh>) {
        let (rules, snow) = (sim.world.rules, sim.snowy());
        for e in sim.world.entities() {
            for def in BTreeSet::from([e.def, sim.looks(e).0]) {
                let models = self.models(rules.def(def), snow);
                models.into_iter().for_each(|(m, snow)| self.sculpts.stock_model(m, snow, meshes));
            }
            if e.is_hole() {
                self.sculpts.stock(crate::sculpt::HOLE, false, meshes);
            }
        }
        if self.alpha.is_empty() {
            sim.town.models().into_iter().for_each(|m| self.sculpts.stock_model(m, snow, meshes));
        }
    }

    /// Leaves what a match may show besides to the `chores`.
    fn stock_later(&self, sim: &Sim, chores: &mut Chores) {
        for (model, snow) in self.roster(sim).into_iter().flat_map(|(_, models)| models) {
            let mut making = None;
            chores.add(move |world| {
                world.resource_scope(|world, mut assets: Mut<Assets3d>| {
                    let sculpts = &mut assets.bypass_change_detection().sculpts;
                    if sculpts.has(model, snow) {
                        return true;
                    }
                    let making =
                        making.get_or_insert_with(|| -> Slowly<_> { Box::pin(crate::sculpt::make(model, snow)) });
                    let made = crate::chores::go_on(making.as_mut());
                    let done = made.is_some();
                    made.into_iter().for_each(|m| sculpts.put(m, &mut world.resource_mut::<Assets<Mesh>>()));
                    done
                })
            });
        }
    }

    /// Those of the models called `names` and no others, for a model sheet: any before them go.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn stock_only(
        &mut self,
        names: &[String],
        snow: bool,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        images: &mut Assets<Image>,
    ) {
        self.sculpts = SculptMeshes::default();
        self.sites.clear();
        names.iter().for_each(|name| self.sculpts.stock(name, snow, meshes));
        self.thread(materials, images);
    }

    /// The table `key` is in: sculpted pieces have their own.
    fn table(&self, p: &Part) -> &PartMeshes {
        if matches!(p.prim, Prim::Sculpt { .. }) { &self.sculpts.pieces } else { &self.parts }
    }

    fn mesh(&self, p: &Part) -> Handle<Mesh> {
        let (key, table) = (crate::surface::key(p), self.table(p));
        match (table.parts.get(&key), table.treads.get(&key)) {
            (Some(mesh), _) if p.motion != models::Motion::Tread => mesh.clone(),
            (_, Some(run)) if p.motion == models::Motion::Tread => run[0].clone(),
            // A sculpted piece is always in stock; were one not, a box is better than a crash.
            _ => self.cube.clone(),
        }
    }
}

/// `Slot` with crate colours folded to an index, so it can key a map.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct SlotKey(u8);

impl From<Slot> for SlotKey {
    fn from(s: Slot) -> SlotKey {
        SlotKey(s.index())
    }
}

impl SlotKey {
    /// The key of `s` on a vehicle: hull, panel, dark metal and paint have their own materials there
    /// (`surface::Style::Armour`, `Paint`), the rest are shared with buildings.
    fn vehicle(s: Slot) -> SlotKey {
        match s {
            Slot::Hull | Slot::Panel | Slot::Dark | Slot::Paint => SlotKey(32 + SlotKey::from(s).0),
            _ => SlotKey::from(s),
        }
    }
}

/// What units and buildings are made of, on their models and on the simple shapes: mines, a wreck's
/// slabs, planks.
fn rehearse(mut stage: crate::rehearse::Stage, assets: Option<Res<Assets3d>>, all: Res<Assets<StandardMaterial>>) {
    let Some(assets) = assets else { return };
    let sculpt = assets.examples(&all).map(|e| e.0);
    for worn in assets.materials.values().chain(&assets.team).chain(&assets.screen).chain([&assets.rubble]) {
        for mesh in sculpt.iter().chain([&assets.cube]) {
            stage.show(mesh, worn, &all, true);
        }
    }
}

/// The view's frame systems, so others (`rig.rs`) can run after the mirror is in sync.
#[derive(SystemSet, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ViewSet;

pub struct ViewPlugin;

impl Plugin for ViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            crate::site::plugin,
            crate::behind::plugin,
            crate::contact::plugin,
            crate::fx::shapes::plugin,
        ));
        app.add_systems(crate::rehearse::Rehearse, (rehearse, crate::fx::rehearse));
        app.init_resource::<Mirror>().init_resource::<FarView>().init_resource::<Surfaces>().add_systems(
            Update,
            (
                (setup_scene, spawn_landmarks, crate::trains::spawn).chain().run_if(crate::menu::scene_start),
                crate::look::reflect,
                // Before the mirror despawns a dead squad's root, so its soldiers can stay.
                (crate::death::leave_bodies, leave_hulks).chain(),
                stock,
                (sync_entities, leave_planks).chain(),
                // Before a site puts its own materials on, or a screen would be lit while it goes up.
                (crate::screen::play, crate::site::build).chain(),
                (interpolate, crate::trains::drive),
                choose_detail,
                crate::procanim::drive,
                crate::procanim::pose_parts,
                (crate::procanim::rock_hulls, burn, fling, crash, crate::death::lay_bodies).chain(),
                crate::fx::setup.run_if(crate::menu::scene_start),
                crate::birds::setup.run_if(crate::menu::scene_start),
                // Before the shots are drained, so the bangs scatter the birds.
                crate::birds::fly,
                spawn_effects,
                crate::fx::age,
                crate::fx::face_camera,
                (age_wrecks, crate::fx::collapse::fall).chain(),
                sync_clouds,
                (sync_mines, sync_crates, crate::ropes::sync),
            )
                .chain()
                .in_set(ViewSet)
                .after(crate::menu::MenuSet),
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn setup_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut surfaces: ResMut<Surfaces>,
    cache: Option<Res<crate::alpha::Cache>>,
    server: Res<AssetServer>,
    before: Option<ResMut<Assets3d>>,
    sim: Option<Res<Sim>>,
    sky: Option<Res<crate::sky::Sky>>,
    (ui, chores): (Option<Res<crate::menu::Ui>>, Option<ResMut<Chores>>),
) {
    // The procedural look's parts get the surface maps of `surface.rs`; with an imported alpha
    // the few parts still drawn (scaffolds, defs it has no model for) keep plain colours, so
    // that look is exactly what it was.
    let textured = cache.is_none();
    let mut before = before;
    let film = before.as_mut().and_then(|b| b.film.take());
    let mut assets = Assets3d {
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        cylinder: meshes.add(Cylinder::new(0.5, 1.0)),
        parts: if textured { part_meshes(&mut meshes) } else { PartMeshes::default() },
        sculpts: before.map(|mut b| std::mem::take(&mut b.sculpts)).unwrap_or_default(),
        stocked: Vec::new(),
        sites: BTreeMap::new(),
        materials: BTreeMap::new(),
        team: Vec::new(),
        screen: crate::screen::materials(film.clone()).map(|m| materials.add(m)),
        film,
        rubble: materials.add(StandardMaterial {
            base_color: Color::srgb(0.16, 0.14, 0.12),
            perceptual_roughness: 0.95,
            ..default()
        }),
        sickly: materials.add(StandardMaterial {
            base_color: Color::srgb(0.50, 0.68, 0.33),
            perceptual_roughness: 0.95,
            ..default()
        }),
        alpha: cache.map_or_else(BTreeMap::new, |c| alpha_models(&c, &server)),
        ring: meshes.add(Torus::new(0.94, 1.0)),
    };
    // Behind the main menu, what is made of anything that isn't in sight is left to the chores.
    let mut chores = chores.filter(|_| !crate::chores::playing(ui.as_deref()));
    match &sim {
        Some(sim) if chores.is_some() => assets.stock_sight(sim, &mut meshes),
        Some(sim) => assets.stock_match(sim, &mut meshes),
        None => {}
    }
    let seen = chores.is_some().then(|| assets.sculpts.slots.clone());
    let mut later: BTreeMap<crate::surface::Style, Vec<(Handle<StandardMaterial>, StandardMaterial)>> = BTreeMap::new();
    let mut material = |base_color: Color, faction: Option<Faction>, slot: Slot, vehicle: bool| {
        let plain = finish(base_color, slot);
        let Some(style) = crate::surface::style(faction, slot, vehicle).filter(|_| textured) else {
            return materials.add(plain);
        };
        if !surfaces.made.contains_key(&style) && seen.as_ref().is_some_and(|s| !s.contains(&slot.index())) {
            let handle = materials.reserve_handle();
            later.entry(style).or_default().push((handle.clone(), plain));
            return handle;
        }
        let maps = surfaces.made.entry(style).or_insert_with(|| {
            let (roughness, metallic) = (plain.perceptual_roughness, plain.metallic);
            SurfaceMaps::of(crate::surface::Making::new(style, roughness, metallic).finish(), &mut images)
        });
        materials.add(with_maps(plain, maps))
    };
    let all_slots = [
        Slot::Hull,
        Slot::Panel,
        Slot::Dark,
        Slot::Tread,
        Slot::Hazard,
        Slot::Concrete,
        Slot::Glow,
        Slot::Oil,
        Slot::Wood,
        Slot::Deck,
        Slot::Paint,
        Slot::Metal,
        Slot::Matte,
        Slot::Glass,
    ]
    .into_iter()
    .chain((0..5).map(Slot::Crate));
    let factions = [None].into_iter().chain(Faction::ALL.map(Some));
    for slot in all_slots {
        for f in factions.clone() {
            let color = models::color(f, slot);
            assets.materials.insert((f, SlotKey::from(slot)), material(color, f, slot, false));
            if SlotKey::vehicle(slot) != SlotKey::from(slot) {
                assets.materials.insert((f, SlotKey::vehicle(slot)), material(color, f, slot, true));
            }
        }
    }
    let nobodys = Color::srgb(0.42, 0.42, 0.40);
    let team = models::TEAM_PALETTE.iter().chain([&nobodys]);
    assets.team = team.map(|&c| material(c, None, Slot::Team, false)).collect();
    for (style, mut waiting) in later {
        let mut making = None;
        let Some(chores) = &mut chores else { break };
        surfaces.waiting += 1;
        chores.add(move |world| {
            world.resource_scope(|world, mut surfaces: Mut<Surfaces>| {
                if let std::collections::btree_map::Entry::Vacant(place) = surfaces.made.entry(style) {
                    let (roughness, metallic) = (waiting[0].1.perceptual_roughness, waiting[0].1.metallic);
                    let making = making.get_or_insert_with(|| crate::surface::Making::new(style, roughness, metallic));
                    let Some(made) = making.step() else { return false };
                    place.insert(SurfaceMaps::of(made, &mut world.resource_mut::<Assets<Image>>()));
                }
                let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
                for (handle, plain) in waiting.drain(..) {
                    let _ = materials.insert(&handle, with_maps(plain, &surfaces.made[&style]));
                }
                surfaces.waiting -= 1;
                true
            })
        });
    }
    if let (Some(sim), Some(chores)) = (&sim, &mut chores) {
        assets.stock_later(sim, chores);
    }
    assets.thread(&mut materials, &mut images);
    commands.insert_resource(assets);
    if textured {
        let sky = sky.map_or_else(|| crate::sky::Sky::new(&mut images), |s| s.clone());
        commands.insert_resource(sky);
    } else {
        commands.remove_resource::<crate::sky::Sky>();
    }
    crate::look::spawn_lights(&mut commands, textured);
}

/// What `slot` is made of, in `base_color`, without the maps of its surface.
fn finish(base_color: Color, slot: Slot) -> StandardMaterial {
    let (roughness, metallic, emissive) = match slot {
        Slot::Glow => (0.3, 0.0, base_color.to_linear() * 1.5),
        Slot::Oil => (0.08, 0.0, LinearRgba::BLACK),
        Slot::Hull | Slot::Panel | Slot::Deck | Slot::Dark | Slot::Tread => (0.55, 0.35, LinearRgba::BLACK),
        Slot::Paint => (0.52, 0.1, LinearRgba::BLACK),
        Slot::Metal => (0.38, 0.8, LinearRgba::BLACK),
        Slot::Matte => (0.95, 0.0, LinearRgba::BLACK),
        Slot::Glass => (0.06, 0.0, LinearRgba::BLACK),
        _ => (0.8, 0.0, LinearRgba::BLACK),
    };
    StandardMaterial {
        base_color,
        perceptual_roughness: roughness,
        metallic,
        // Three times as much of a mirror as real glass: a window is a few pixels wide.
        reflectance: if slot == Slot::Glass { 0.87 } else { 0.5 },
        emissive,
        ..default()
    }
}

/// The surface maps made so far, which are kept from match to match.
#[derive(Resource, Default)]
pub(crate) struct Surfaces {
    made: BTreeMap<crate::surface::Style, SurfaceMaps>,
    /// How many are still among the chores: until then some materials aren't there.
    pub waiting: usize,
}

/// One surface style's maps (`surface::Maps`) once they are assets.
pub(crate) struct SurfaceMaps {
    albedo: Handle<Image>,
    normal: Handle<Image>,
    surface: Handle<Image>,
    mean: Vec3,
}

impl SurfaceMaps {
    fn of(m: crate::surface::Maps, images: &mut Assets<Image>) -> SurfaceMaps {
        let (albedo, normal, surface) = (images.add(m.albedo), images.add(m.normal), images.add(m.surface));
        SurfaceMaps { albedo, normal, surface, mean: m.mean }
    }
}

/// `m` drawn with `maps`: its colour divided by the albedo map's mean, so the palette in
/// `models::color` (calibrated against the footage) keeps its average, and its roughness and
/// metallic moved into the surface map, which holds them per texel.
fn with_maps(m: StandardMaterial, maps: &SurfaceMaps) -> StandardMaterial {
    let c = m.base_color.to_linear();
    StandardMaterial {
        base_color: LinearRgba::rgb(c.red / maps.mean.x, c.green / maps.mean.y, c.blue / maps.mean.z).into(),
        base_color_texture: Some(maps.albedo.clone()),
        normal_map_texture: Some(maps.normal.clone()),
        metallic_roughness_texture: Some(maps.surface.clone()),
        perceptual_roughness: 1.0,
        metallic: 1.0,
        ..m
    }
}

/// A sculpted part's two meshes.
#[derive(Component)]
struct Detail {
    near: Handle<Mesh>,
    far: Handle<Mesh>,
}

/// Whether the view is zoomed out far enough for the plainer models.
#[derive(Resource, Default)]
pub(crate) struct FarView(pub bool);

/// How far out the camera swaps to them, and how far in it swaps back: apart, so that a view
/// resting on the line doesn't flicker. A tank is some 50 pixels long there at 720p.
const FAR_OUT: f32 = 135.0;
const NEAR_IN: f32 = 125.0;

fn choose_detail(
    cam: Query<&crate::camera::RtsCamera>,
    level: Option<Res<crate::quality::Level>>,
    mut far: ResMut<FarView>,
    mut parts: Query<(Ref<Detail>, &mut Mesh3d)>,
) {
    let Ok(cam) = cam.single() else { return };
    let share = level.map_or(1.0, |l| l.detail());
    let want = cam.distance > share * if far.0 { NEAR_IN } else { FAR_OUT };
    let turned = want != far.0;
    if turned {
        far.0 = want;
    }
    for (d, mut mesh) in &mut parts {
        if turned || (want && d.is_added()) {
            mesh.0 = if want { d.far.clone() } else { d.near.clone() };
        }
    }
}

/// One part of a model in `faction`'s materials, team-coloured in palette entry `team`; a
/// `vehicle`'s metal in its own finer finish.
pub(crate) fn part_bundle(
    assets: &Assets3d,
    faction: Option<Faction>,
    team: usize,
    vehicle: bool,
    p: &Part,
) -> (Mesh3d, MeshMaterial3d<StandardMaterial>, Transform) {
    let faction = match p.prim {
        // The same white on everybody's.
        _ if crate::sculpt::is_snow(p) => None,
        Prim::Sculpt { model, .. } => crate::sculpt::faction(model),
        _ => faction,
    };
    let key = if vehicle { SlotKey::vehicle(p.slot) } else { SlotKey::from(p.slot) };
    let material = match p.slot {
        Slot::Team => assets.team[team].clone(),
        Slot::Screen => assets.screen[1].clone(),
        _ => assets.materials[&(faction, key)].clone(),
    };
    (Mesh3d(assets.mesh(p)), MeshMaterial3d(material), p.transform())
}

/// Spawns `parts` (`part_bundle`). Parts that move (`procanim.rs`) follow the pose of `owner`,
/// the sim entity's root; without one they stand still.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_parts(
    parent: &mut ChildSpawnerCommands,
    assets: &Assets3d,
    owner: Option<Entity>,
    faction: Option<Faction>,
    team: usize,
    vehicle: bool,
    parts: &[Part],
) {
    for p in parts {
        let bundle = part_bundle(assets, faction, team, vehicle, p);
        let rest = bundle.2;
        let far = assets.sculpts.far.get(&bundle.0.id()).cloned();
        let near = bundle.0.0.clone();
        let mut e = parent.spawn(bundle);
        if let Some(far) = far.filter(|_| p.motion != models::Motion::Tread) {
            e.insert(Detail { near, far });
        }
        if let (Some(owner), Some(reel)) = (owner, assets.table(p).reels.get(&crate::surface::key(p))) {
            e.insert(crate::screen::Screen { owner, reel: reel.clone() });
        }
        if let Some(owner) = owner.filter(|_| p.motion != models::Motion::Still) {
            e.insert(crate::procanim::Moving { owner, rest, motion: p.motion });
        }
        if let (models::Motion::Tread, Some(run)) = (p.motion, assets.table(p).treads.get(&crate::surface::key(p))) {
            let far = std::array::from_fn(|k| assets.far_mesh(&Mesh3d(run[k].clone())).0);
            e.insert(crate::procanim::Tread { near: run.clone(), far });
        }
    }
}

/// `def`'s finished model at rest, as the battlefield draws it for `faction` and palette entry
/// `team`: the HUD's thumbnails (`thumbs.rs`) stand it in a studio of their own.
pub(crate) fn still_model(
    assets: &Assets3d,
    def: &g2_sim::Def,
    faction: Option<Faction>,
    team: usize,
) -> Vec<(Mesh3d, MeshMaterial3d<StandardMaterial>, Transform)> {
    let vehicle = def.is_unit() && def.armour != g2_sim::Armour::Infantry;
    still_parts(assets, &models::parts_for(def), faction, team, vehicle)
}

pub(crate) fn still_parts(
    assets: &Assets3d,
    parts: &[Part],
    faction: Option<Faction>,
    team: usize,
    vehicle: bool,
) -> Vec<(Mesh3d, MeshMaterial3d<StandardMaterial>, Transform)> {
    let seen = parts.iter().filter(|p| !p.motion.out_of_sight());
    seen.map(|p| part_bundle(assets, faction, team, vehicle, p)).collect()
}

/// Which way a plane stands on its airfield: to the runway, which turns with the building.
fn stand_faces(sim: &Sim, flight: g2_sim::entity::Flight) -> Quat {
    let field = flight.field.and_then(|f| sim.world.entity(f));
    Quat::from_rotation_y(field.map_or(0.0, crate::sim::facing))
}

/// How `e` is drawn if it is a house of an imported map.
pub fn house<'a>(sim: &'a Sim, e: &g2_sim::Entity) -> Option<&'a crate::town::Stand> {
    let civilian = sim.world.rules.def(e.def).role() == Some(BuildingRole::Civilian);
    sim.town.house(e.pos).filter(|_| civilian)
}

/// Stands a map's cranes, tanks and wagons on it, once.
fn spawn_landmarks(mut commands: Commands, assets: Res<Assets3d>, sim: Res<Sim>) {
    if !assets.sculpted_look() {
        return;
    }
    for l in &sim.town.landmarks {
        // On a slope it stands as deep as its lowest corner.
        let (half, turn) = (l.half() * 0.8, l.turn());
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (0.0, 0.0)];
        let ground = corners
            .map(|(x, z)| turn * Vec3::new(x * half.x, 0.0, z * half.y))
            .map(|p| sim.ground_y(l.at.x + p.x, l.at.y + p.z))
            .into_iter()
            .fold(f32::MAX, f32::min);
        commands
            .spawn((
                crate::menu::MatchEntity,
                crate::terrain::Scenery { at: l.at, radius: half.min_element() },
                Transform::from_xyz(l.at.x, ground + l.lift, l.at.y).with_rotation(turn),
                Visibility::Hidden,
            ))
            .with_children(|c| spawn_parts(c, &assets, None, None, 0, false, &l.parts()));
    }
}

/// The hole a building leaves takes up as much of its ground as a hole can.
fn hole_parts(def: &g2_sim::Def) -> Vec<Part> {
    let model = crate::sculpt::model_of(crate::sculpt::HOLE).unwrap();
    crate::sculpt::parts_for(model, def.radius.to_f32().clamp(5.0, 8.5))
}

fn spawn_entity(commands: &mut Commands, assets: &Assets3d, sim: &Sim, e: &g2_sim::Entity) -> Entity {
    let (what, owner) = sim.looks(e);
    let def = sim.world.rules.def(what);
    let faction = owner.map(|o| sim.world.player(o).faction);
    let team = owner.map_or(models::NOBODYS, |o| sim.teams[o.0 as usize]);
    let vehicle = def.is_unit() && def.armour != g2_sim::Armour::Infantry;
    let alpha = assets.alpha.get(def.name);
    let stand = house(sim, e).filter(|_| alpha.is_none());
    // A drone on a fibre has a look of its own.
    let wired = e.sent.as_ref().is_some_and(|s| s.wired) && def.name == "AOC FPV Drone";
    let wired = wired.then(|| crate::sculpt::model_of(crate::sculpt::WIRED_FPV)).flatten();
    let geared = match Look::of(e) {
        Look::Geared(g) => crate::sculpt::geared(def.name, g),
        _ => None,
    };
    let on = crate::worn::on(&sim.world, e);
    let mut parts = match (stand, wired.or(geared)) {
        _ if e.is_hole() => hole_parts(def),
        _ if alpha.is_some() => Vec::new(),
        (Some(stand), _) => stand.parts(),
        (None, Some(k)) => crate::sculpt::parts_for(k, def.radius.to_f32()),
        (None, None) => {
            let snow = sim.snowy().then(|| crate::sculpt::snow_for(def.name, def.radius.to_f32()));
            models::parts_for(def).into_iter().chain(snow.flatten()).collect()
        }
    };
    if alpha.is_none() {
        parts = crate::worn::on_chassis(def, e.id.index, parts);
        parts.extend(crate::worn::parts(e.def, on, def.radius.to_f32()));
    }
    let mut root = commands.spawn((
        crate::menu::MatchEntity,
        SimRef(e.id),
        Made(what, owner, Look::of(e), on),
        crate::procanim::Drive::new(e.id),
        Transform::from_translation(sim.to_world(e.pos) + Vec3::Y * flight_height(sim, e)).with_rotation(
            // A plane comes into view on its course.
            match e.flight {
                Some(f) if f.aloft() => Quat::from_rotation_y(e.vel.x.to_f32().atan2(e.vel.y.to_f32())),
                Some(f) => stand_faces(sim, f),
                None if stand.is_some() => stand.map_or(Quat::IDENTITY, |s| s.turn()),
                None if !def.is_unit() => Quat::from_rotation_y(crate::sim::facing(e)),
                None => Quat::IDENTITY,
            },
        ),
        Visibility::default(),
    ));
    let owner = root.id();
    root.with_children(|c| {
        c.spawn((Body, Transform::default(), Visibility::default())).with_children(|b| {
            match alpha.filter(|_| !e.is_hole()) {
                Some((scene, offset)) => {
                    // The alpha's models carry no team colour: a thin ring on the ground in the
                    // team's colour keeps the sides apart, as the alpha's selection rings did.
                    // Civilian buildings change hands, so they have none; a garrison's pips show
                    // who holds one.
                    let r = def.radius.to_f32();
                    if def.role() != Some(g2_sim::BuildingRole::Civilian) {
                        b.spawn((
                            Mesh3d(assets.ring.clone()),
                            MeshMaterial3d(assets.team[team].clone()),
                            Transform::from_xyz(0.0, 0.08, 0.0).with_scale(Vec3::new(r, 1.0, r)),
                        ));
                    }
                    b.spawn((WorldAssetRoot(scene.clone()), Transform::from_translation(*offset)));
                }
                None => spawn_parts(b, assets, Some(owner), faction, team, vehicle, &parts),
            }
        });
        // Our own models get a whole building site (`site.rs`); the alpha's keep a still scaffold.
        if def.is_building() && !assets.sculpted_look() {
            let w = def.radius.to_f32() * 1.75;
            let scaffold: Vec<Part> = models::scaffold(w, 7.0);
            c.spawn((Scaffold, Transform::default(), Visibility::Hidden))
                .with_children(|s| spawn_parts(s, assets, None, faction, team, false, &scaffold));
        }
        if def.deploy.is_some() && alpha.is_none() {
            let legs = models::outriggers(def);
            c.spawn((Outriggers, Transform::default(), Visibility::Hidden))
                .with_children(|s| spawn_parts(s, assets, Some(owner), faction, team, vehicle, &legs));
        }
        // Stealth units, and any unit a cloaking power may cover: a dark ring on the ground
        // while hidden, so their owner sees which ones the enemy can't.
        if def.is_unit() && !def.is_support_jet() {
            let r = def.radius.to_f32() * 1.6;
            c.spawn((
                StealthHalo,
                Mesh3d(assets.ring.clone()),
                MeshMaterial3d(assets.materials[&(Some(Faction::Gla), SlotKey::from(Slot::Dark))].clone()),
                Transform::from_xyz(0.0, 0.12, 0.0).with_scale(Vec3::new(r, 1.0, r)),
                Visibility::Hidden,
            ));
        }
    });
    root.id()
}

/// The alpha's models for our defs, at the alpha's own size: our footprints are its blueprints'
/// (`g2-rules`: `EntityRadius`, build-grid half extents), in the same units as its meshes, so
/// every model keeps the size it has next to every other, a tank against a war factory as in
/// the alpha. Each is moved so the centre of its footprint sits on the entity: the alpha's
/// origins are often off-centre. Height is left alone: the alpha's origin is at ground level,
/// and parts below it (a derrick's well, 3.2 m down) belong under the ground.
fn alpha_models(
    cache: &crate::alpha::Cache,
    server: &AssetServer,
) -> BTreeMap<&'static str, (Handle<WorldAsset>, Vec3)> {
    let bounds = cache.bounds();
    let mut out = BTreeMap::new();
    for def in g2_rules::rules().defs {
        let Some((path, (lo, hi))) = cache.model(def, &bounds) else { continue };
        let centre = (lo + hi) / 2.0;
        let offset = Vec3::new(-centre.x, 0.0, -centre.z);
        let handle =
            server.load(GltfAssetLabel::Scene(0).from_asset(bevy::asset::AssetPath::from(path).with_source("alpha")));
        out.insert(def.name, (handle, offset));
    }
    out
}

/// Whether every imported alpha model is loaded (true without an import). A model that
/// failed to load counts as not loaded, so a broken cache fails the headless check.
pub fn alpha_models_loaded(world: &World) -> bool {
    let (Some(assets), Some(server)) = (world.get_resource::<Assets3d>(), world.get_resource::<AssetServer>()) else {
        return true;
    };
    assets.alpha.values().all(|(scene, ..)| server.is_loaded_with_dependencies(scene))
}

/// Sees to it that the models of a side that turns up in the middle of a match are there.
fn stock(
    mut assets: ResMut<Assets3d>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    sim: Res<Sim>,
    ui: Option<Res<crate::menu::Ui>>,
) {
    let assets = assets.bypass_change_detection();
    // Behind the main menu, and while a match is only about to replace what is there, nobody new comes.
    if ui.is_some_and(|u| u.screen != crate::menu::Screen::Match && !u.paused) {
        return assets.thread(&mut materials, &mut images);
    }
    assets.stock_match(&sim, &mut meshes);
    assets.thread(&mut materials, &mut images);
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn sync_entities(
    mut commands: Commands,
    mut mirror: ResMut<Mirror>,
    assets: Res<Assets3d>,
    sim: Res<Sim>,
    (roots, made): (Query<&Children, With<SimRef>>, Query<&Made>),
    mut bodies: Query<&mut Transform, (With<Body>, Without<SimRef>, Without<Scaffold>, Without<Outriggers>)>,
    mut scaffolds: Query<&mut Visibility, (With<Scaffold>, Without<SimRef>, Without<Outriggers>)>,
    mut legs: Query<(&mut Transform, &mut Visibility), (With<Outriggers>, Without<SimRef>, Without<Body>)>,
    mut halos: Query<&mut Visibility, (With<StealthHalo>, Without<SimRef>, Without<Scaffold>, Without<Outriggers>)>,
    mut root_tf: Query<
        (&mut Transform, &mut Visibility),
        (With<SimRef>, Without<Body>, Without<Scaffold>, Without<Outriggers>, Without<StealthHalo>),
    >,
) {
    let world = &sim.world;
    // A model goes when its entity does, except a remembered building destroyed out of sight:
    // it stays as a ghost until the player sees its spot again (and the sim forgets it).
    mirror.0.retain(|id, &mut e| {
        let keep = world.entity(*id).is_some() || sim.remembers(*id);
        if !keep {
            commands.entity(e).despawn();
        }
        keep
    });
    for e in world.entities() {
        let def = world.rules.def(e.def);
        // Kept as it was last seen while it is out of sight.
        if (sim.sees(e) || e.disguise.is_some())
            && let Some(&old) = mirror.0.get(&e.id)
            && made.get(old).is_ok_and(|&Made(what, owner, look, on)| {
                (what, owner) != sim.looks(e) || look != Look::of(e) || on != crate::worn::on(world, e)
            })
        {
            commands.entity(old).despawn();
            mirror.0.remove(&e.id);
        }
        let root = *mirror.0.entry(e.id).or_insert_with(|| spawn_entity(&mut commands, &assets, &sim, e));
        if let Ok((mut tf, mut vis)) = root_tf.get_mut(root) {
            if !def.is_unit() {
                tf.translation = sim.to_world(e.pos);
                if def.shore {
                    tf.rotation = sim.quay(def, e.pos);
                }
            }
            // Those in an open turret can be seen in it, though they can't be picked.
            let crew = || crate::crew::stands_in(world, e).is_some_and(|c| sim.sees(c)) && assets.sculpted_look();
            let roped = || crate::ropes::on(world, e).is_some() && sim.sees(e);
            vis.set_if_neq(if sim.shows(e) || roped() || crew() { Visibility::Inherited } else { Visibility::Hidden });
        }
        // A remembered building out of sight keeps the look it had when last seen.
        if !sim.sees(e) {
            continue;
        }
        let Ok(children) = roots.get(root) else { continue };
        // Foundations: an imported model rises inside the scaffold (ours: `site.rs`); an
        // imported supply pile sinks as it is used up (ours: `haul.rs`).
        let rise = match (def.class, world.standing_share(e)) {
            (_, Some(done)) if !assets.sculpted_look() => done.max(0.04),
            (Class::SupplyPile, _) if !assets.sculpted_look() => (e.resource as f32 / 25_000.0).clamp(0.3, 1.2),
            _ => 1.0,
        };
        // Outriggers: 0 packed, 1 deployed, in between while setting up or packing up.
        let out = match (e.deploy, def.deploy) {
            (g2_sim::entity::DeployState::Deployed, _) => 1.0,
            (g2_sim::entity::DeployState::Deploying(t), Some(d)) => 1.0 - t as f32 / d.ticks.max(1) as f32,
            (g2_sim::entity::DeployState::Packing(t), Some(d)) => t as f32 / d.ticks.max(1) as f32,
            _ => 0.0,
        };
        // Hidden from the enemy right now: the owner's ring shows it.
        let hidden = e.owner == Some(sim.local) && world.hidden(e);
        for &child in children {
            if let Ok(mut tf) = bodies.get_mut(child) {
                tf.scale = Vec3::new(1.0, rise, 1.0);
            }
            if let Ok(mut v) = scaffolds.get_mut(child) {
                *v = if !e.is_complete() { Visibility::Inherited } else { Visibility::Hidden };
            }
            if let Ok((mut tf, mut v)) = legs.get_mut(child) {
                tf.scale = Vec3::new(0.4 + 0.6 * out, 1.0, 1.0);
                v.set_if_neq(if out > 0.0 { Visibility::Inherited } else { Visibility::Hidden });
            }
            if let Ok(mut v) = halos.get_mut(child) {
                v.set_if_neq(if hidden { Visibility::Inherited } else { Visibility::Hidden });
            }
        }
    }
}

/// The planks a supply pile stood on, once it is used up: the place in the map's list it had.
#[derive(Component)]
struct BarePlanks(usize);

/// Leaves the planks of every used-up pile, as Zero Hour's empty warehouses stay. The sim is done
/// with them, so they go by what the map began with, and are there in a loaded match too. A building
/// put up on the spot hides them, and so does ground nobody has explored.
fn leave_planks(
    mut commands: Commands,
    assets: Res<Assets3d>,
    sim: Res<Sim>,
    mut planks: Query<(&BarePlanks, &mut Visibility)>,
) {
    if !assets.sculpted_look() {
        return;
    }
    let world = &sim.world;
    let pile = |e: &g2_sim::Entity| matches!(world.rules.def(e.def).class, Class::SupplyPile);
    let clear = |at: g2_sim::Vec2| {
        let (x, z) = (at.x.to_f32(), at.y.to_f32());
        sim.explored_at(x, z)
            && !world.entities().any(|e| {
                let d = world.rules.def(e.def);
                d.is_building() && e.pos.distance(at) < d.radius && sim.shows(e)
            })
    };
    let seen = |at| if clear(at) { Visibility::Inherited } else { Visibility::Hidden };
    let mut there = BTreeSet::new();
    for (p, mut vis) in &mut planks {
        there.insert(p.0);
        vis.set_if_neq(seen(world.map.supply_piles[p.0].0));
    }
    if there.len() == world.map.supply_piles.len() {
        return;
    }
    let left: Vec<g2_sim::Vec2> = world.entities().filter(|e| pile(e)).map(|e| e.pos).collect();
    for (k, &(at, _)) in world.map.supply_piles.iter().enumerate() {
        if there.contains(&k) || left.contains(&at) {
            continue;
        }
        let mut parts = models::parts_for(world.rules.def(world.rules.supply_pile()));
        parts.retain(|p| p.motion == models::Motion::Still);
        let spot = Transform::from_translation(sim.to_world(at));
        commands
            .spawn((crate::menu::MatchEntity, crate::terrain::Lying, BarePlanks(k), spot, seen(at)))
            .with_children(|c| spawn_parts(c, &assets, None, None, 0, false, &parts));
    }
}

/// Units are drawn between their previous and current sim positions, so motion is smooth at any
/// display rate even though the sim runs at 30 Hz.
fn interpolate(
    sim: Res<Sim>,
    prev: Res<Previous>,
    fixed: Res<Time<Fixed>>,
    time: Res<Time>,
    fire: Option<Res<crate::sim::Fire>>,
    mut q: Query<(&SimRef, &mut Transform)>,
) {
    let alpha = if sim.speed == 0 { 1.0 } else { fixed.overstep_fraction() };
    for (r, mut tf) in &mut q {
        let Some(e) = sim.world.entity(r.0) else { continue };
        if !sim.world.rules.def(e.def).is_unit() {
            continue;
        }
        if let Some((d, m)) = crate::ropes::on(&sim.world, e) {
            let yaw = sim.world.entity(d.carrier).map_or(0.0, |c| prev.bearings(c, alpha)[0]);
            let (at, way) = crate::ropes::slides(&sim, d, m, alpha, yaw);
            (tf.translation, tf.rotation) = (at, Quat::from_rotation_y(way));
            continue;
        }
        if let Some(c) = crate::crew::stands_in(&sim.world, e) {
            let gun: f32 = prev.bearings(c, alpha).iter().sum();
            let off = crate::crew::place(&sim.world, e, gun).unwrap_or(Vec3::ZERO);
            let at = sim.to_world(c.pos) + off;
            // He faces what he shoots at, and looks out over the wall between fights.
            let fights = fire.as_ref().is_some_and(|f| f.0.contains_key(&e.id));
            let way = if fights { prev.bearings(e, alpha)[0] } else { off.x.atan2(off.z) };
            let first = sim.speed == 0 || tf.translation.distance(at) > 2.0;
            let k = if first { 1.0 } else { (10.0 * time.delta_secs() * sim.speed as f32).min(1.0) };
            tf.translation = at;
            tf.rotation = tf.rotation.slerp(Quat::from_rotation_y(way), k);
            continue;
        }
        // Lerp on the flat sim plane, then sample the ground once, so a unit follows the
        // terrain between ticks instead of cutting through it. Aircraft ride above it.
        let now = to_world(e.pos);
        let before = prev.0.get(&r.0).map_or(now, |&p| to_world(p));
        let mut at = before.lerp(now, alpha);
        let ground = sim.ground_y(at.x, at.z);
        let heading = now - before;
        let yaw = |d: Vec3| Quat::from_rotation_y(d.x.atan2(d.z));
        if let Some(height) = way_height(&sim, e, at) {
            // Something sent looks where it goes: up from its sender, down at its target.
            let ahead = heading.with_y(0.0).normalize_or_zero() * 0.5;
            let rise = way_height(&sim, e, at + ahead).unwrap_or(height) - height;
            let mut nose = -(rise * 2.0).atan();
            let def = sim.world.rules.def(e.def);
            // A drone leans into its flight, and one whose link is cut hangs level.
            if def.linked && ahead != Vec3::ZERO {
                nose += 0.35;
            }
            at.y = ground + height;
            let first = tf.translation.distance(at) > 8.0;
            tf.translation = at;
            let facing = || Quat::from_rotation_y(prev.bearings(e, alpha)[0]);
            let way = if ahead == Vec3::ZERO { facing() } else { yaw(ahead) };
            // Interference shakes it.
            let shaken = (e.subdued as f32 / sim.world.max_hp(e).max(1) as f32).min(1.0) * 0.7;
            let t = time.elapsed_secs() * 23.0 + e.id.index as f32;
            let want = way * Quat::from_rotation_x(nose) * Quat::from_rotation_z(shaken * t.sin());
            let dt = time.delta_secs() * sim.speed as f32;
            let k = if first || sim.speed == 0 { 1.0 } else { (12.0 * dt).min(1.0) };
            tf.rotation = tf.rotation.slerp(want, k);
            continue;
        }
        let Some(flight) = e.flight else {
            let want = flight_height(&sim, e);
            at.y = ground + want;
            let was = tf.translation.y - ground;
            let def = sim.world.rules.def(e.def);
            if def.floats {
                // It rides on the water, lower than a bridge, bobs there and lifts its bow under way.
                let r = def.radius.to_f32();
                let t = time.elapsed_secs() + e.id.index as f32 * 1.7;
                let heave = (0.22 / r.sqrt()).min(0.1);
                at.y = sim.water_y(at.x, at.z).unwrap_or(ground) + heave * (t * 1.9).sin();
                let speed = heading.length() * g2_sim::TICKS_PER_SECOND as f32;
                let pitch = -(speed * 0.35 / r).min(0.14) + heave * 0.4 * (t * 1.3).sin();
                tf.translation = at;
                tf.rotation = Quat::from_rotation_y(prev.bearings(e, alpha)[0])
                    * Quat::from_rotation_x(pitch)
                    * Quat::from_rotation_z(heave * 0.6 * (t * 1.55).cos());
                continue;
            }
            if def.flies() && def.collector().is_some() && (-0.1..=crate::ropes::HIGHEST).contains(&was) {
                // It climbs from where it stood rather than jumping up.
                let dt = if sim.speed == 0 { 0.0 } else { time.delta_secs() * sim.speed as f32 };
                at.y = ground + was + (want - was).clamp(-14.0 * dt, 14.0 * dt);
            }
            if def.mends > 0 {
                // It comes down to its vehicle and goes up again.
                let dt = if sim.speed == 0 { 0.0 } else { time.delta_secs() * sim.speed as f32 };
                at.y = ground + was + (want - was).clamp(-9.0 * dt, 9.0 * dt);
            }
            let hull = prev.bearings(e, alpha)[0];
            (tf.translation, tf.rotation) =
                crate::leave::on_the_way(&sim, e, alpha, hull).unwrap_or_else(|| (at, Quat::from_rotation_y(hull)));
            continue;
        };
        // A plane climbs from its stand and comes down to it, leans into its turns, and is
        // pushed back to face the runway once it stands.
        let dt = if sim.speed == 0 { 0.0 } else { time.delta_secs() * sim.speed as f32 };
        let was = tf.translation.y - ground;
        let want = flight_height(&sim, e);
        let climbed = (want - was).clamp(-22.0 * dt, 11.0 * dt);
        at.y = ground + was + climbed;
        tf.translation = at;
        let nose = (tf.rotation * Vec3::Z).with_y(0.0).normalize_or(Vec3::Z);
        let (to, haste) = if matches!(flight.phase, g2_sim::entity::FlightPhase::Taxi { .. }) {
            (heading.normalize_or(nose), 6.0)
        } else if !flight.aloft() {
            (stand_faces(&sim, flight) * Vec3::Z, 1.5)
        } else if heading.length_squared() > 1e-6 {
            (heading.normalize(), 7.0)
        } else {
            continue;
        };
        let lag = nose.cross(to).y.clamp(-1.0, 1.0);
        let lean = if flight.aloft() { -lag * 2.2 } else { 0.0 };
        // A jet points its nose along its climb and its descent, as its springs hold it in Zero Hour:
        // `PitchInDirectionOfZVelFactor` 1.0, `PitchStiffness` 0.5 and `PitchDamping` 0.9.
        let run = heading.length() * g2_sim::TICKS_PER_SECOND as f32 * dt / sim.speed.max(1) as f32;
        let jet = flight.aloft() && !crate::sculpt::rotored(sim.world.rules.def(e.def));
        let rise = if jet && run > 1e-4 { (climbed / run).atan() * 0.8 } else { 0.0 };
        let want = yaw(to) * Quat::from_rotation_x(-rise) * Quat::from_rotation_z(lean.clamp(-0.9, 0.9));
        tf.rotation = tf.rotation.slerp(want, (haste * dt).min(1.0));
    }
}

/// How high an aircraft flies above the ground: the alpha helicopters' `AirCeiling` (16.5).
pub const FLIGHT_HEIGHT: f32 = 16.5;

/// How much higher each of three support planes flies than the one before, so those that meet pass
/// over each other.
const TIER: f32 = 2.5;

/// How high up the lowest of the support planes flies, and what it drops falls from.
///
/// src: Zero Hour's `PreferredHeight` is 100 for helicopters and jets, 130 for the Spectre, 150 for
/// the A-10, 90 for the spy drone and 50 for the other drones. Its cargo planes and bombers are at
/// 100 too and fly through helicopters, as nothing in the air collides there; ours go as high as
/// the gunship.
pub const SUPPORT_HEIGHT: f32 = FLIGHT_HEIGHT * 1.3;

/// How high above the ground the `def` with this `id` flies on its way.
pub fn cruise(def: &g2_sim::Def, id: EntityId) -> f32 {
    let tier = (id.index % 3) as f32 * TIER;
    match def.name {
        _ if !def.flies() => 0.0,
        // Its model hovers this high.
        _ if def.collector().is_some() => 7.2,
        "EU Strike Jet" => FLIGHT_HEIGHT * 1.5 + tier,
        "EU Spy Drone" | "AOC Lookout" => FLIGHT_HEIGHT * 0.9,
        "AOC Bee" => FLIGHT_HEIGHT * 0.3,
        "AOC Cruise Missile" => FLIGHT_HEIGHT * 0.7,
        n if n.ends_with("Drone") => FLIGHT_HEIGHT * 0.5,
        _ if def.is_support_jet() => SUPPORT_HEIGHT + tier,
        _ => FLIGHT_HEIGHT,
    }
}

/// How far a flying collector rises over the roofs between pile and depot, and over either, to have
/// room for its line below it (`haul.rs`).
const LIFT: f32 = 5.0;

fn lift(sim: &Sim, e: &g2_sim::Entity) -> f32 {
    use g2_sim::Order;
    let to = match e.order {
        Order::Gather { .. } => return LIFT,
        Order::Cast { aim, .. } => return crate::ropes::hover(sim, aim),
        Order::Move { target, .. } => Some((target, e.def)),
        _ => None,
    };
    to.map_or(0.0, |(at, def)| {
        let edge = sim.world.rules.def(def).radius.to_f32() + sim.world.rules.def(e.def).radius.to_f32();
        ((at.distance(e.pos).to_f32() - edge - 2.0) * 0.5).clamp(0.0, LIFT)
    })
}

/// How high up an airfield's stands are.
const STAND_HEIGHT: f32 = 0.34;

/// Where `e`, sent by `by`, was launched, if that is still there: a volley comes from its side's
/// superweapon, unless it flew in from the edge of the map or appeared in the air.
fn launcher(sim: &Sim, e: &g2_sim::Entity, by: EntityId) -> Option<g2_sim::Vec2> {
    use g2_sim::defs::{Origin, PowerKind};
    if let Some(by) = sim.world.entity(by) {
        return Some(by.pos);
    }
    let powers = sim.world.powers_of(e.owner?);
    let site = powers.iter().flatten().find_map(|p| match p.kind {
        PowerKind::Volley { def, origin: Origin::Site, .. } if def == e.def => p.requires,
        _ => None,
    })?;
    let ours = sim.world.entities().filter(|b| b.owner == e.owner && sim.world.rules.kind(b.def) == site);
    ours.map(|b| b.pos).min_by_key(|p| p.distance(e.pos))
}

/// How high above the ground something sent (`Order::Strike`) flies at `at`, which is on its way: it
/// comes up from what sent it and down on what it was sent at. `None` for anything else.
fn way_height(sim: &Sim, e: &g2_sim::Entity, at: Vec3) -> Option<f32> {
    let g2_sim::Order::Strike { at: to, by, .. } = e.order else { return None };
    if sim.world.rules.def(e.def).floats {
        return None;
    }
    let far = |p: g2_sim::Vec2| to_world(p).with_y(0.0).distance(at.with_y(0.0));
    let from = launcher(sim, e, by).map_or(f32::MAX, |p| 1.5 + far(p) * 0.6);
    Some(cruise(sim.world.rules.def(e.def), e.id).min(1.0 + far(to) * 0.5).min(from))
}

/// Where `e` is drawn: up in the air for what flies, over its dock for a lifter.
pub fn drawn_at(sim: &Sim, e: &g2_sim::Entity) -> Vec3 {
    let def = sim.world.rules.def(e.def);
    // The collector's model hovers of itself.
    let hovers = if def.flies() && def.collector().is_some() { cruise(def, e.id) } else { 0.0 };
    sim.to_world(e.pos)
        + crate::haul::berth(sim, e, 1.0)
        + crate::leave::behind(sim, e)
        + Vec3::Y * (flight_height(sim, e) + hovers)
}

/// How high above its vehicle's ground a drone hovers that mends it.
///
/// src: Zero Hour's `RepairMinAltitude` 18 and `RepairMaxAltitude` 24.
const MENDING_HEIGHT: f32 = 5.25;

/// Whether `e` is a drone at work on the vehicle it goes with.
pub fn mends(world: &g2_sim::World, e: &g2_sim::Entity) -> bool {
    let g2_sim::Order::Escort { leader } = e.order else { return false };
    let hurt =
        |l: &g2_sim::Entity| l.hp > 0 && (l.hp as i64) * 100 < world.max_hp(l) as i64 * g2_sim::World::DRONE_MENDS;
    world.rules.def(e.def).mends > 0 && world.entity(leader).is_some_and(hurt)
}

/// How high `e` is above the ground: `FLIGHT_HEIGHT` for aircraft, 0 for ground units, and for a
/// plane in between as it comes in to land. The collector's model hovers of itself; this is how
/// much higher it goes.
pub fn flight_height(sim: &Sim, e: &g2_sim::Entity) -> f32 {
    if mends(&sim.world, e) {
        return MENDING_HEIGHT;
    }
    use g2_sim::entity::FlightPhase;
    let def = sim.world.rules.def(e.def);
    match e.flight {
        _ if !def.flies() => 0.0,
        _ if def.collector().is_some() => lift(sim, e),
        _ if let Some(height) = way_height(sim, e, to_world(e.pos)) => height,
        _ if def.is_support_jet() => cruise(def, e.id),
        Some(f) if !f.aloft() => STAND_HEIGHT,
        Some(g2_sim::entity::Flight { field: Some(field), phase: FlightPhase::Landing, .. }) => {
            let left = sim.world.touchdown(field, e.pos).map_or(f32::MAX, |at| at.distance(e.pos).to_f32());
            (STAND_HEIGHT + (left - 3.0) * 0.45).clamp(STAND_HEIGHT, FLIGHT_HEIGHT)
        }
        _ => FLIGHT_HEIGHT,
    }
}

/// Combat effects (`fx.rs`) for every shot since the last frame, and the wreck of every kill;
/// then the battlefield's own life (`fx::live`): damage smoke, wreck smoke, dust, tread marks
/// and steaming stacks.
#[allow(clippy::too_many_arguments)]
fn spawn_effects(
    mut commands: Commands,
    assets: Res<Assets3d>,
    palette: Option<Res<crate::fx::Palette>>,
    living: Option<ResMut<crate::fx::Living>>,
    aftermath: Option<ResMut<crate::fx::Aftermath>>,
    sim: Res<Sim>,
    time: Res<Time>,
    frozen: Option<Res<FreezeEffects>>,
    mirror: Res<Mirror>,
    mut hits: ResMut<crate::sim::Hits>,
    roots: Query<&Transform, With<SimRef>>,
    ambient: Query<(), With<crate::fx::Ambient>>,
    camera: Query<(&Camera, &crate::camera::RtsCamera)>,
    level: Option<Res<crate::quality::Level>>,
    collapses: Query<&crate::fx::collapse::Collapse>,
) {
    let (Some(palette), Some(mut living)) = (palette, living) else { return };
    if let Some(mut aftermath) = aftermath {
        let past = std::mem::take(&mut aftermath.0);
        for (at, def, stood, age) in crate::fx::replay_aftermath(&mut commands, &palette, &sim, &mut living, past) {
            spawn_wreck(&mut commands, &assets, &palette, &sim, &mut living, (at, def, stood), age, (true, true));
        }
    }
    let mut falling = collapses.iter().filter(|c| c.falls()).count();
    let whole = collapses.iter().filter(|c| c.falls()).map(|c| (c.at.x, c.at.y));
    let mut buildings = whole.collect::<std::collections::BTreeSet<_>>().len();
    for killed in crate::fx::spawn_shots(&mut commands, &palette, &sim, &mut living, hits.0.drain(..), frozen.is_some())
    {
        let few = (falling < crate::fx::collapse::CROWD, buildings < crate::fx::collapse::CROWD);
        spawn_wreck(&mut commands, &assets, &palette, &sim, &mut living, killed, 0.0, few);
        falling += killed.2.is_some() as usize;
        buildings += killed.2.is_some() as usize;
    }
    let dt = time.delta_secs() * sim.speed as f32;
    let root =
        |id: EntityId| mirror.0.get(&id).and_then(|&e| roots.get(e).ok()).map(|tf| (tf.translation, tf.rotation));
    let spared = level.map_or(0, |l| crate::fx::AMBIENT_PUFFS - l.puffs());
    crate::fx::live(
        &mut commands,
        &palette,
        &sim,
        &mut living,
        dt,
        frozen.is_some(),
        &|name| assets.alpha.contains_key(name),
        &root,
        &|def, a, b| assets.roof(def, a, b),
        ambient.iter().count() + spared,
        camera
            .iter()
            .next()
            .map(|(c, view)| crate::fx::Sight::of(view, c.logical_viewport_size().unwrap_or(Vec2::ONE))),
    );
}

/// Leaves a scorch mark where a unit or building died, `age` seconds ago, and a few tumbled slabs or,
/// of a building that falls apart (`fx/collapse.rs`), its own pieces, and sets it smouldering
/// (`fx::Living::wreck`). Wrecks are decoration only: they are
/// not sim entities, never block anything and are not hashed. Their shapes come from the spot,
/// so a replay or a second viewer draws the same ones. `few`: whether so few come down that it is drawn
/// in full, and with shadows to the end (`collapse`).
#[allow(clippy::too_many_arguments)]
fn spawn_wreck(
    commands: &mut Commands,
    assets: &Assets3d,
    palette: &crate::fx::Palette,
    sim: &Sim,
    living: &mut crate::fx::Living,
    (at, def, stood): (g2_sim::Vec2, g2_sim::DefId, Option<crate::sim::Stood>),
    age: f32,
    few: (bool, bool),
) {
    let d = sim.world.rules.def(def);
    let building = d.is_building();
    let r = d.radius.to_f32().max(1.5);
    // The water closes over it; and of a soldier his body is all that is left (`death.rs`).
    if sim.over_water(at) || crate::death::falls(d) {
        return;
    }
    let ground = sim.ground_y(at.x.to_f32(), at.y.to_f32());
    let origin = sim.to_world(at).with_y(ground);
    let life = if building { BUILDING_WRECK_SECS } else { UNIT_WRECK_SECS };
    if age >= life {
        return;
    }
    living.wreck(origin, r, building, age, life);
    let seed = (at.x.0 as u32).wrapping_mul(0x9e37_79b1) ^ (at.y.0 as u32).wrapping_mul(0x85eb_ca6b);
    let rnd = |k: u32| {
        let mut h = seed ^ k.wrapping_mul(0xc2b2_ae35);
        h ^= h >> 15;
        h = h.wrapping_mul(0x2c1b_3c6d);
        h ^= h >> 12;
        (h & 0xffff) as f32 / 65_535.0
    };
    let wreck = |depth: f32| Wreck { age, life, depth, ground };
    // The scorch: a soft charred patch on the ground, wider than what died, at its own angle.
    let mut tf = Transform::from_translation(origin + Vec3::Y * 0.08)
        .with_rotation(Quat::from_rotation_y(rnd(97) * std::f32::consts::TAU))
        .with_scale(Vec3::new(r * 3.4, 1.0, r * 3.4));
    wreck(0.3).sink(&mut tf);
    commands.spawn((
        crate::menu::MatchEntity,
        Mesh3d(palette.decal.clone()),
        MeshMaterial3d(palette.scorch.clone()),
        tf,
        bevy::light::NotShadowCaster,
        wreck(0.3),
    ));
    if let Some(stood) = stood
        && collapse(commands, assets, sim, (at, d, stood), wreck(COLLAPSE_DEPTH), few)
    {
        return;
    }
    let slabs = if building { 5 } else { 2 };
    for k in 0..slabs {
        let (a, dist) = (rnd(k * 3) * std::f32::consts::TAU, rnd(k * 3 + 1) * r * 0.8);
        let size =
            Vec3::new(0.5 + rnd(k * 3 + 2) * r * 0.5, 0.25 + rnd(k * 5 + 7) * 0.5, 0.5 + rnd(k * 7 + 3) * r * 0.4);
        let mut tf = Transform::from_translation(origin + Vec3::new(a.cos() * dist, size.y * 0.35, a.sin() * dist))
            .with_rotation(Quat::from_euler(
                EulerRot::YXZ,
                rnd(k * 11) * std::f32::consts::TAU,
                (rnd(k * 13) - 0.5) * 0.4,
                (rnd(k * 17) - 0.5) * 0.4,
            ))
            .with_scale(size);
        wreck(size.y + 0.4).sink(&mut tf);
        commands.spawn((
            crate::menu::MatchEntity,
            Mesh3d(assets.cube.clone()),
            MeshMaterial3d(assets.rubble.clone()),
            tf,
            wreck(size.y + 0.4),
        ));
    }
}

/// How deep the pieces of a building sink, a little more than they lie high.
const COLLAPSE_DEPTH: f32 = 2.6;

/// Has the building `d` that stood at `at` come down in its own pieces, if it is one that does; unless
/// `fine`, in their plainer shapes, and unless `shaded` without shadows once they lie.
fn collapse(
    commands: &mut Commands,
    assets: &Assets3d,
    sim: &Sim,
    (at, d, stood): (g2_sim::Vec2, &g2_sim::Def, crate::sim::Stood),
    wreck: Wreck,
    (fine, shaded): (bool, bool),
) -> bool {
    let house = sim.town.house(at).filter(|_| d.role() == Some(BuildingRole::Civilian));
    let found = house.map(|h| h.model()).or_else(|| crate::sculpt::model_of(d.name));
    let found = found.filter(|_| !assets.alpha.contains_key(d.name));
    let Some((model, (fall, meshes))) = found.and_then(|m| Some((m, assets.sculpts.falls.get(&m)?))) else {
        return false;
    };
    let r = d.radius.to_f32();
    let root = Transform::from_translation(sim.to_world(at));
    // A house of a map's goes one of its copies after the other, from the middle on.
    let roots: Vec<(Transform, f32)> = match house {
        Some(h) => {
            let copy = |by: Vec3| {
                let there = Transform::from_translation(root.translation + h.turn() * by);
                (there.with_rotation(h.turn()).with_scale(h.stretch()), by.length() / 25.0)
            };
            h.places().into_iter().map(copy).collect()
        }
        None => {
            let turn = Quat::from_rotation_y(stood.facing);
            vec![(root.with_rotation(turn).with_scale(Vec3::splat(r / crate::sculpt::radius(model))), 0.0)]
        }
    };
    if wreck.age > 0.0 && crate::fx::collapse::built_on(sim, root.translation, r) {
        return true;
    }
    let team = stood.owner.map_or(models::NOBODYS, |o| sim.teams[o.0 as usize]);
    let faction = crate::sculpt::faction(model);
    let worn = [Slot::Paint, Slot::Team].map(|slot| assets.material(faction, team, slot));
    for (n, (root, late)) in roots.into_iter().enumerate() {
        let of = at;
        let at = if house.is_some() { crate::sim::to_sim(root.translation) } else { at };
        let wreck = Wreck { age: wreck.age - late, ..wreck };
        let fine = fine && n < crate::fx::collapse::CROWD;
        crate::fx::collapse::spawn(
            commands,
            sim,
            fall,
            (root, stood.aim, stood.plans),
            (of, at, r, shaded),
            wreck,
            |c, k, chunk, tf| {
                c.spawn((chunk, tf, Visibility::default())).with_children(|c| {
                    for (team, [near, far]) in &meshes[k] {
                        let near = if fine { near } else { far };
                        let look = MeshMaterial3d(worn[*team as usize].clone());
                        c.spawn((Mesh3d(near.clone()), look, Detail { near: near.clone(), far: far.clone() }));
                    }
                });
            },
        );
    }
    true
}

/// A drawn toxin cloud, by its centre.
#[derive(Component)]
struct CloudHaze(g2_sim::Vec2);

/// One soft pool per active cloud of poison or radiation the local player can see, rebuilt whenever
/// the set of them changes; the fumes over it are `fx::live`'s, and so is ground on fire.
fn sync_clouds(
    mut commands: Commands,
    sim: Res<Sim>,
    palette: Option<Res<crate::fx::Palette>>,
    drawn: Query<(Entity, &CloudHaze)>,
) {
    let Some(palette) = palette else { return };
    let mut pools = Vec::new();
    for c in crate::fx::clouds(&sim).filter(|c| c.kind != g2_sim::defs::DamageKind::Flame) {
        // One in another shows nothing more: a toxin tank leaves one with every shot.
        let covers = |o: &&g2_sim::world::Cloud| {
            o.kind == c.kind && o.radius >= c.radius && o.at.distance(c.at).to_f32() < c.radius.to_f32() * 0.6
        };
        if !pools.iter().any(covers) {
            pools.push(c);
        }
    }
    if pools.len() == drawn.iter().count() && drawn.iter().all(|(_, h)| pools.iter().any(|c| c.at == h.0)) {
        return;
    }
    for (e, _) in &drawn {
        commands.entity(e).despawn();
    }
    for c in pools {
        let r = c.radius.to_f32();
        let radiation = c.kind == g2_sim::defs::DamageKind::Radiation;
        commands.spawn((
            crate::menu::MatchEntity,
            crate::terrain::Lying,
            CloudHaze(c.at),
            Mesh3d(palette.decal.clone()),
            MeshMaterial3d(if radiation { palette.fallout.clone() } else { palette.poison.clone() }),
            // The sprite is clear well before its rim.
            Transform::from_translation(sim.to_world(c.at) + Vec3::Y * (0.2 + r * 0.02)).with_scale(Vec3::new(
                r * 2.6,
                1.0,
                r * 2.6,
            )),
            bevy::light::NotShadowCaster,
        ));
    }
}

#[derive(Component)]
struct MineMark(g2_sim::Vec2);

/// The local player's own mines lying in wait (`Cargo::Mines`): a low hazard-striped
/// canister where each was set, so its owner knows the cover is there. Nobody else sees one.
fn sync_mines(mut commands: Commands, sim: Res<Sim>, assets: Option<Res<Assets3d>>, drawn: Query<(Entity, &MineMark)>) {
    let Some(assets) = assets else { return };
    let mut mine: Vec<g2_sim::Vec2> = sim.world.mines().iter().filter(|t| t.owner == sim.local).map(|t| t.at).collect();
    for f in sim.world.minefields().iter().filter(|f| f.owner == sim.local) {
        mine.extend(f.spots());
    }
    if mine.len() * 2 == drawn.iter().count() && drawn.iter().all(|(_, m)| mine.contains(&m.0)) {
        return;
    }
    for (e, _) in &drawn {
        commands.entity(e).despawn();
    }
    let faction = Some(sim.world.player(sim.local).faction);
    let (Some(hazard), Some(dark)) = (
        assets.materials.get(&(faction, SlotKey::from(Slot::Hazard))),
        assets.materials.get(&(faction, SlotKey::from(Slot::Dark))),
    ) else {
        return;
    };
    for at in mine {
        let base = sim.to_world(at);
        let parts = [(dark, Vec3::new(1.4, 0.5, 1.4), 0.25), (hazard, Vec3::new(1.0, 0.25, 1.0), 0.6)];
        for (material, size, y) in parts {
            commands.spawn((
                crate::menu::MatchEntity,
                crate::terrain::Lying,
                MineMark(at),
                Mesh3d(assets.cylinder.clone()),
                MeshMaterial3d(material.clone()),
                Transform::from_translation(base + Vec3::Y * y).with_scale(size),
            ));
        }
    }
}

#[derive(Component)]
struct CrateMark(g2_sim::Vec2);

/// Salvage crates in sight, for the GLA and for who only watches: nobody else can take one.
fn sync_crates(
    mut commands: Commands,
    sim: Res<Sim>,
    assets: Option<Res<Assets3d>>,
    drawn: Query<(Entity, &CrateMark)>,
) {
    let Some(assets) = assets else { return };
    let shown = sim.spectating() || sim.world.salvages(sim.local);
    let there: Vec<g2_sim::Vec2> =
        sim.world.crates().iter().map(|c| c.at).filter(|&at| shown && sim.sees_spot(at)).collect();
    for (e, c) in &drawn {
        if !there.contains(&c.0) {
            commands.entity(e).despawn();
        }
    }
    let model = crate::sculpt::model_of(crate::sculpt::CRATE).unwrap();
    for &at in there.iter().filter(|&&at| drawn.iter().all(|(_, c)| c.0 != at)) {
        let turn = Quat::from_rotation_y((at.x.to_f32() * 7.3 + at.y.to_f32() * 3.1).sin() * 3.0);
        let parts = crate::sculpt::parts_for(model, 3.9);
        commands
            .spawn((
                crate::menu::MatchEntity,
                crate::terrain::Lying,
                CrateMark(at),
                Transform::from_translation(sim.to_world(at)).with_rotation(turn),
                Visibility::default(),
            ))
            .with_children(|c| spawn_parts(c, &assets, None, Some(Faction::Gla), 0, false, &parts));
    }
}

/// Wrecks sit still, then sink into the ground over their last seconds and go. Frozen with the
/// effects in screenshot mode.
fn age_wrecks(
    mut commands: Commands,
    time: Res<Time>,
    sim: Res<Sim>,
    frozen: Option<Res<FreezeEffects>>,
    mut q: Query<(Entity, &mut Wreck, &mut Transform)>,
) {
    if frozen.is_some() || sim.speed == 0 {
        return;
    }
    for (id, mut w, mut tf) in &mut q {
        w.age += time.delta_secs() * sim.speed as f32;
        if w.age >= w.life {
            commands.entity(id).despawn();
            continue;
        }
        w.sink(&mut tf);
    }
}

/// World-space anchor for overlays above an entity.
pub fn overlay_anchor(sim: &Sim, e: &g2_sim::Entity) -> Vec3 {
    let def = sim.world.rules.def(e.def);
    let height = match def.class {
        _ if let Some(stand) = house(sim, e) => stand.height() + 1.0,
        Class::Building { role: BuildingRole::CommandCenter, .. } => 12.0,
        // Civilian buildings are low: a shanty is 3 tall, a town house 7, a block 10.
        Class::Building { role: BuildingRole::Civilian, .. } => 2.6 + def.radius.to_f32() * 1.6,
        Class::Building { .. } => 8.0,
        Class::Unit { collector: Some(_), .. }
            if e.owner.is_some_and(|o| sim.world.player(o).faction == Faction::Eu) =>
        {
            10.0
        }
        _ => 4.0,
    };
    sim.to_world(e.pos)
        + crate::haul::berth(sim, e, 1.0)
        + crate::leave::behind(sim, e)
        + Vec3::Y * (height + flight_height(sim, e))
}

/// How many collectors bring their loads to `e`, for the label over the local player's supply
/// centers.
pub fn depot_label(sim: &Sim, e: &g2_sim::Entity) -> Option<u32> {
    let depot = sim.world.rules.def(e.def).role() == Some(BuildingRole::SupplyCenter);
    (depot && e.owner == Some(sim.local) && e.is_complete()).then(|| sim.world.depot_load(e.id))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A helicopter shot down comes round in a ring, ever faster about itself, and is down in some
    /// seconds; a jet keeps its way, rolls, and is down much sooner. Each has its moment before that.
    #[test]
    fn aircraft_come_down_as_they_are() {
        let rules = g2_rules::rules();
        let fall = |name: &str| {
            let def = rules.def(rules.find(name).unwrap());
            let speed = def.speed().to_f32() * g2_sim::TICKS_PER_SECOND as f32;
            let spins = crate::models::parts_for(def).into_iter().filter_map(|p| match p.motion {
                crate::models::Motion::Spin { pivot, rate } => Some((Entity::PLACEHOLDER, pivot, rate)),
                _ => None,
            });
            let mut c = Crash::of(def, spins.collect(), Vec3::Z * speed, true);
            let (mut tf, slow) = (Transform::from_xyz(0.0, FLIGHT_HEIGHT, 0.0), c.spin.abs());
            let (mut secs, mut then, mut far) = (0.0, None, 0.0f32);
            while tf.translation.y > 0.0 {
                secs += 0.02;
                if c.step(&mut tf, 0.02) {
                    then = Some(secs);
                }
                far = far.max(tf.translation.with_y(0.0).length());
            }
            assert!(then.is_some_and(|t| t < secs), "{name}: {then:?} of {secs}");
            (secs, far, c.spin.abs() > slow * 1.5, tf.up().y)
        };
        let (secs, far, faster, _) = fall("EU Longbow");
        assert!((3.0..6.0).contains(&secs) && faster && far < 40.0, "{secs} s, {far} m");
        let (jet, along, _, _) = fall("EU Fighter");
        assert!(jet < 2.0 && along > 40.0, "{jet} s, {along} m");
        assert!(fall("APA Air Transport").0 > secs, "the big one comes down slower");
    }

    /// Models are kept from match to match: a building made for a summer map gets its snow when a
    /// winter map comes, and keeps it.
    #[test]
    fn winter_comes_after_summer() {
        let (mut sculpts, mut meshes) = (SculptMeshes::default(), Assets::<Mesh>::default());
        let snow = crate::sculpt::snow_for("EU Barracks", 7.0).unwrap();
        for (winter, there) in [(false, false), (true, true), (false, true)] {
            sculpts.stock("EU Barracks", winter, &mut meshes);
            assert_eq!(sculpts.pieces.parts.contains_key(&crate::surface::key(&snow)), there, "winter: {winter}");
        }
    }
    use g2_sim::{CommandKind, PlayerId, PlayerSetup, Vec2};

    /// Support planes fly clear above every other aircraft, and those that meet above each other.
    #[test]
    fn support_planes_fly_above_the_rest() {
        let id = |index| EntityId { index, generation: 0 };
        let (support, rest): (Vec<_>, Vec<_>) = g2_rules::rules()
            .defs
            .iter()
            .filter(|d| d.is_unit() && d.flies())
            .partition(|d| cruise(d, id(0)) > FLIGHT_HEIGHT);
        let names: Vec<_> = support.iter().map(|d| d.name).collect();
        for name in
            ["EU Strike Jet", "EU Gunship", "EU Cargo Plane", "APA Cargo Plane", "APA Bomber", "GLA Cargo Plane"]
        {
            assert!(names.contains(&name), "{name}");
        }
        let top = rest.iter().map(|d| cruise(d, id(0))).fold(0.0, f32::max);
        for d in support {
            assert!((0..3).all(|k| cruise(d, id(k)) > top + 4.0), "{}", d.name);
            assert!((cruise(d, id(0)) - cruise(d, id(1))).abs() > 2.0, "{}", d.name);
        }
    }

    /// A remembered enemy building destroyed out of sight keeps its model (a ghost), so the
    /// player doesn't learn of the kill; once its spot is seen again the ghost goes.
    #[test]
    fn a_building_destroyed_out_of_sight_stays_as_a_ghost_until_seen() {
        let players = Sim::players([Faction::Eu, Faction::Gla], false).map(|p| PlayerSetup { ai: None, ..p });
        let sim = Sim::new(g2_rules::crater_ridge(), None, 1, players);
        let enemy = PlayerId(1);
        let rules = sim.world.rules;
        let first = |s: &Sim, owner, pred: fn(&g2_sim::Def) -> bool| {
            s.world.entities().find(|e| e.owner == Some(owner) && pred(rules.def(e.def))).unwrap().id
        };
        let dozer = first(&sim, sim.local, |d| d.is_constructor());
        let cc = first(&sim, enemy, |d| d.is_building());
        let (home, cc_pos) = (sim.world.entity(dozer).unwrap().pos, sim.world.entity(cc).unwrap().pos);
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<Image>()
            .insert_resource(sim)
            .init_resource::<Previous>()
            .init_resource::<crate::sim::Hits>()
            .add_plugins(ViewPlugin);
        let step_until = |app: &mut App, done: &dyn Fn(&Sim) -> bool, what: &str| {
            for _ in 0..30 * 120 {
                if done(app.world().resource::<Sim>()) {
                    return;
                }
                app.world_mut().resource_mut::<Sim>().world.step();
            }
            panic!("timed out: {what}");
        };
        let order = |app: &mut App, target: Vec2| {
            app.world_mut().resource_mut::<Sim>().order(CommandKind::Move { units: vec![dozer], target });
        };
        // Scout the enemy command center, then drive home until it is out of sight.
        order(&mut app, cc_pos - Vec2::from_int(21, 0));
        step_until(&mut app, &|s| s.remembers(cc), "scouted");
        order(&mut app, home);
        step_until(&mut app, &|s| !s.sees(s.world.entity(cc).unwrap()), "out of sight");
        app.update();
        assert!(app.world().resource::<Mirror>().0.contains_key(&cc), "drawn while remembered");
        // The GLA surrenders: its buildings go at the next cleanup, where we can't see them.
        app.world_mut().resource_mut::<Sim>().world.submit(enemy, CommandKind::Surrender);
        step_until(&mut app, &|s| s.world.entity(cc).is_none(), "destroyed");
        app.update();
        assert!(app.world().resource::<Sim>().remembers(cc));
        assert!(app.world().resource::<Mirror>().0.contains_key(&cc), "a ghost stays");
        // Back in sight of the spot: the sim forgets it and the ghost goes.
        order(&mut app, cc_pos - Vec2::from_int(21, 0));
        step_until(&mut app, &|s| !s.remembers(cc), "seen again");
        app.update();
        assert!(!app.world().resource::<Mirror>().0.contains_key(&cc), "the ghost is gone");
    }

    /// A kill leaves a scorch mark and rubble where it happened, a soldier's and a plain hit nothing; the
    /// wreckage sits on the ground, then sinks out of sight and goes, and never touches the sim.
    #[test]
    fn a_kill_leaves_wreckage_that_sinks_and_goes() {
        let players = Sim::players([Faction::Eu, Faction::Gla], false).map(|p| PlayerSetup { ai: None, ..p });
        let mut sim = Sim::new(g2_rules::crater_ridge(), None, 1, players);
        sim.fog = false;
        let target =
            sim.world.entities().find(|e| e.owner == Some(PlayerId(1)) && sim.world.rules.def(e.def).is_unit());
        let at = target.unwrap().pos;
        let [tank, man] = ["GLA Scorpion Tank", "GLA Rebel"].map(|n| sim.world.rules.find(n).unwrap());
        let hash = sim.world.state_hash();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<Image>()
            .insert_resource(sim)
            .init_resource::<Previous>()
            .init_resource::<crate::sim::Hits>()
            .add_plugins(ViewPlugin);
        app.update();
        let wrecks = |app: &mut App| app.world_mut().query::<&Wreck>().iter(app.world()).count();
        let hit = |killed, def| crate::sim::Shot::Hit {
            from: at,
            at,
            killed,
            tracer: false,
            target: killed.then_some(def),
            look: None,
            air: (0.0, 0.0),
            gun: None,
            on: None,
            nth: 0,
            hull: 0.0,
            crushed: false,
            death: None,
            stood: None,
        };
        app.world_mut().resource_mut::<crate::sim::Hits>().0.push(hit(true, tank));
        app.update();
        let n = wrecks(&mut app);
        assert!(n >= 3, "a scorch and rubble: {n}");
        // Not a kill: nothing is left behind.
        app.world_mut().resource_mut::<crate::sim::Hits>().0.push(hit(false, tank));
        app.update();
        assert_eq!(wrecks(&mut app), n, "a plain hit leaves no wreck");
        app.world_mut().resource_mut::<crate::sim::Hits>().0.push(hit(true, man));
        app.update();
        assert_eq!(wrecks(&mut app), n, "a man leaves his body and nothing else");
        // Time passes: the wreck sinks before it goes.
        let top = |app: &mut App| {
            app.world_mut()
                .query::<(&Wreck, &Transform)>()
                .iter(app.world())
                .map(|(_, t)| t.translation.y)
                .fold(f32::MIN, f32::max)
        };
        let high = top(&mut app);
        for mut w in app.world_mut().query::<&mut Wreck>().iter_mut(app.world_mut()) {
            w.age = w.life - SINK_SECS / 2.0;
        }
        app.update();
        assert!(top(&mut app) < high, "sinking");
        for mut w in app.world_mut().query::<&mut Wreck>().iter_mut(app.world_mut()) {
            w.age = w.life;
        }
        app.update();
        assert_eq!(wrecks(&mut app), 0, "gone");
        assert_eq!(app.world().resource::<Sim>().world.state_hash(), hash, "decoration never touches the sim");
    }

    /// A finished building that falls apart comes down in its own pieces, which lie still after a few
    /// seconds and in the end go all together; come upon later it lies as it would by then; one that
    /// wasn't finished leaves the plain slabs.
    #[test]
    fn a_building_comes_down_in_its_own_pieces() {
        use crate::fx::collapse::{Chunk, Collapse};
        let players = Sim::players([Faction::Eu, Faction::Gla], false).map(|p| PlayerSetup { ai: None, ..p });
        let mut sim = Sim::new(g2_rules::crater_ridge(), None, 1, players);
        sim.fog = false;
        let hash = sim.world.state_hash();
        let def = sim.world.rules.find("GLA Barracks").unwrap();
        let at = sim.world.entities().find(|e| e.owner == Some(sim.local)).unwrap().pos + Vec2::from_int(25, 0);
        let kill_at = |at, stood| crate::sim::Shot::Hit {
            from: at,
            at,
            killed: true,
            tracer: false,
            target: Some(def),
            look: None,
            air: (0.0, 0.0),
            gun: None,
            on: None,
            nth: 0,
            hull: 0.0,
            crushed: false,
            death: None,
            stood,
        };
        let kill = |stood| kill_at(at, stood);
        let stood = Some(crate::sim::Stood {
            owner: Some(PlayerId(1)),
            facing: 0.5,
            aim: 0.0,
            plans: crate::sculpt::rubble::NO_PLAN,
        });
        let start = |sim: Sim| {
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, AssetPlugin::default()))
                .init_asset::<Mesh>()
                .init_asset::<StandardMaterial>()
                .init_asset::<Image>()
                .insert_resource(sim)
                .init_resource::<Previous>()
                .init_resource::<crate::sim::Hits>()
                .add_plugins(ViewPlugin);
            app.update();
            app
        };
        let mut app = start(sim);
        let count = |app: &mut App| {
            let w = app.world_mut();
            (w.query::<&Collapse>().iter(w).count(), w.query::<&Chunk>().iter(w).count())
        };
        app.world_mut().resource_mut::<crate::sim::Hits>().0.push(kill(None));
        app.update();
        assert_eq!(count(&mut app), (0, 0), "slabs of an unfinished one");
        app.world_mut().resource_mut::<crate::sim::Hits>().0.push(kill(stood));
        app.update();
        let (one, moving) = count(&mut app);
        assert!(one == 1 && moving > 10, "{one} with {moving} pieces");
        let age = |app: &mut App, to: f32| {
            for mut w in app.world_mut().query_filtered::<&mut Wreck, With<Collapse>>().iter_mut(app.world_mut()) {
                w.age = to;
            }
            app.update();
        };
        let lie = |app: &mut App| -> Vec<Vec3> {
            let w = app.world_mut();
            let root = w.query_filtered::<&Children, With<Collapse>>().single(w).unwrap().to_vec();
            root.iter().map(|&c| w.get::<Transform>(c).unwrap().translation).collect()
        };
        age(&mut app, 8.0);
        assert_eq!(count(&mut app), (1, 0), "all lie still");
        let down = lie(&mut app);
        age(&mut app, BUILDING_WRECK_SECS);
        assert_eq!(count(&mut app).0, 0, "gone");
        // Of five at once the last two cast no shadows any more once they lie.
        let spots: Vec<Vec2> = (0..5).map(|k| at + Vec2::from_int(k * 20, 0)).collect();
        for &spot in &spots {
            app.world_mut().resource_mut::<crate::sim::Hits>().0.push(kill_at(spot, stood));
        }
        app.update();
        let shaded = |app: &mut App| -> Vec<bool> {
            let w = app.world_mut();
            let mut roots: Vec<(Vec2, Vec<Entity>)> =
                w.query::<(&Collapse, &Children)>().iter(w).map(|(c, p)| (c.at, p.to_vec())).collect();
            roots.sort_by_key(|r| r.0.x);
            let casts = |piece: &Entity| {
                let drawn = w.get::<Children>(*piece).unwrap();
                drawn.iter().map(|d| w.get::<bevy::light::NotShadowCaster>(d).is_none()).collect::<Vec<_>>()
            };
            let all = roots.iter().map(|(_, pieces)| pieces.iter().flat_map(casts).collect::<Vec<_>>());
            all.map(|casts| casts.windows(2).all(|c| c[0] == c[1]).then_some(casts[0]).expect("all alike")).collect()
        };
        assert_eq!(shaded(&mut app), [true; 5], "falling");
        age(&mut app, 8.0);
        assert_eq!(shaded(&mut app), [true, true, true, false, false], "lying");
        let sim = app.world_mut().remove_resource::<Sim>().unwrap();
        assert_eq!(sim.world.state_hash(), hash, "decoration never touches the sim");
        // The same one, found eight seconds after.
        let mut app = start(sim);
        app.insert_resource(crate::fx::Aftermath(vec![(kill(stood), 8.0)]));
        app.update();
        assert_eq!(lie(&mut app), down);
    }

    /// A shell handed over partway through its flight (a screenshot of one fired earlier)
    /// starts at that point of its arc, not at the muzzle, and still lands on time.
    #[test]
    fn a_shell_partway_through_its_flight_starts_where_it_is() {
        let players = Sim::players([Faction::Eu, Faction::Gla], false).map(|p| PlayerSetup { ai: None, ..p });
        let sim = Sim::new(g2_rules::crater_ridge(), None, 1, players);
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<Image>()
            .insert_resource(sim)
            .init_resource::<Previous>()
            .init_resource::<crate::sim::Hits>()
            .insert_resource(FreezeEffects)
            .add_plugins(ViewPlugin);
        let (from, at) = (Vec2::from_int(100, 100), Vec2::from_int(160, 100));
        let look = crate::fx::Look::Shell { toxic: false, napalm: false };
        for done in [0.0, 0.5] {
            app.world_mut().resource_mut::<crate::sim::Hits>().0.push(crate::sim::Shot::Shell {
                from,
                at,
                flight: 20,
                done,
                look,
                arc: None,
                gun: None,
                stand: (0.0, 0.0),
            });
        }
        app.update();
        let mut shells: Vec<(f32, f32, f32)> = app
            .world_mut()
            .query_filtered::<(&crate::fx::Flight, &Transform), Without<crate::fx::Billboard>>()
            .iter(app.world())
            .map(|(f, tf)| (tf.translation.x, f.age, f.life))
            .collect();
        shells.sort_by(|a, b| a.0.total_cmp(&b.0));
        let [(x0, age0, life0), (x1, age1, life1)] = shells[..] else { panic!("two shells: {shells:?}") };
        assert!((x0 - 100.0).abs() < 0.01, "a fresh shell starts at the muzzle: {x0}");
        assert!((x1 - 130.0).abs() < 0.01, "a half-flown shell starts halfway: {x1}");
        let tick = 1.0 / g2_sim::TICKS_PER_SECOND as f32;
        assert!(age0 == 0.0 && (life0 - 20.0 * tick).abs() < 1e-4);
        assert!((life1 - age1 - 20.0 * tick).abs() < 1e-4, "lands after the 20 ticks still left");
    }

    /// A used-up pile leaves its planks, once, and only it does.
    #[test]
    fn a_used_up_pile_leaves_its_planks() {
        let map = g2_rules::crater_ridge();
        let mut sim = Sim::new(map, None, 1, Sim::players([Faction::Eu, Faction::Gla], false));
        // As a match is loaded in which the first is gone already.
        let mut fewer = sim.world.map.clone();
        fewer.supply_piles.remove(0);
        let all =
            std::mem::replace(&mut sim, Sim::new(fewer, None, 1, Sim::players([Faction::Eu, Faction::Gla], false)));
        sim.world.map.supply_piles = all.world.map.supply_piles.clone();
        sim.fog = false;
        let want = sim.to_world(sim.world.map.supply_piles[0].0);
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<Image>()
            .insert_resource(sim)
            .init_resource::<Previous>()
            .init_resource::<crate::sim::Hits>()
            .add_plugins(ViewPlugin);
        for _ in 0..4 {
            app.update();
        }
        let mut q = app.world_mut().query::<(&BarePlanks, &Transform, &Children)>();
        let found: Vec<_> = q.iter(app.world()).map(|(p, tf, c)| (p.0, tf.translation, c.len())).collect();
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].0 == 0 && found[0].1 == want && found[0].2 >= 1, "{found:?}");
    }
}
