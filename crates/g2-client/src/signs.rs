//! What a glance at a unit tells, as in Zero Hour: own ones that are hidden are see-through, those a
//! detector has found glow in time with it, a horde stands on a mark, a speaker sends rings out over those
//! it cheers on, and whoever is being healed or mended has a sign by its health bar (`hud::overlays`). And
//! a selected Listening Post tells where the enemy under the cursor is going.
//!
//! All of it is read from the match as it is; the rules never hear of any of this.

use std::collections::BTreeMap;
use std::f32::consts::TAU;

use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::SystemParam;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::PrimitiveTopology;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use g2_sim::defs::Effect;
use g2_sim::{Entity as Unit, EntityId, TICKS_PER_SECOND};

use crate::camera::RtsCamera;
use crate::input::Selection;
use crate::rehearse::{Rehearse, Stage};
use crate::sim::Sim;
use crate::view::{Assets3d, Body, Mirror, ViewSet};

/// How little of a hidden one is there at least; it comes and goes between this and all of it.
/// src: FriendlyOpacityMin (the Pathfinder's is lower), FriendlyOpacityMax, and `StealthUpdate`'s pulse: a fifth of a radian a frame.
const SEEN: f32 = 0.5;
const SNIPER: f32 = 0.3;
const PULSE: f32 = 0.2;
/// The light of one that is found, and how much of it is left a frame later.
/// src: `W3DScene`'s heat vision, MATERIAL_PASS_OPACITY_FADE_SCALAR.
const HEAT: LinearRgba = LinearRgba::rgb(0.5, 0.2, 0.0);
const COOLS: f32 = 0.8;
/// A detector looks again this often, in ticks.
const LOOKS: u32 = TICKS_PER_SECOND;

/// How long the sign of healing stays after the last of it, in ticks.
/// src: HEALING_ICON_DISPLAY_TIME.
const HEALING: u32 = 3 * TICKS_PER_SECOND;

/// A speaker's rings: one every `SPEAKS` ticks and another `SECOND` later, each there for `RING`. They grow
/// by `GROWS` a tick at first and by `SLOWS` of that in each after it (across, in Zero Hour's units).
/// src: DelayBetweenUpdates, and the particles SonicRange (BurstDelay, Lifetime, SizeRate, SizeRateDamping).
const SPEAKS: u32 = 2 * TICKS_PER_SECOND;
const SECOND: u32 = 5;
const RING: f32 = 30.0;
const GROWS: f32 = 10.0;
const SLOWS: f32 = 0.92;
/// How bright one is at first. Ours: several at once shouldn't hide who fights below them.
const LIGHT: f32 = 0.4;
/// Zero Hour's units of length in one of ours.
const ZH: f32 = 4.0;

pub fn plugin(app: &mut App) {
    app.init_resource::<Healed>()
        .add_systems(Startup, setup)
        .add_systems(Rehearse, rehearse)
        // A lit screen is put on again every frame; a site wants its building's own materials.
        .add_systems(Update, veil.after(crate::screen::play).before(crate::site::build))
        .add_systems(Update, (watch, lay).after(ViewSet));
}

/// How one that is hidden or found is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
enum Veil {
    /// Hidden: see-through.
    Hidden,
    /// An EU Sniper, who is more so.
    Faint,
    /// Hidden from us, but found.
    Found,
    /// Ours, and an enemy has found it.
    Betrayed,
    FaintBetrayed,
}

impl Veil {
    const ALL: [Veil; 5] = [Veil::Hidden, Veil::Faint, Veil::Found, Veil::Betrayed, Veil::FaintBetrayed];

    /// How much of it is there at `tick`, and how brightly it glows.
    fn at(self, tick: u32) -> (f32, f32) {
        let beat = 0.5 + 0.5 * (tick as f32 * PULSE).sin();
        let least = match self {
            Veil::Hidden | Veil::Betrayed => SEEN,
            Veil::Faint | Veil::FaintBetrayed => SNIPER,
            Veil::Found => 1.0,
        };
        let glow = match self {
            Veil::Hidden | Veil::Faint => 0.0,
            _ => COOLS.powi((tick % LOOKS) as i32),
        };
        (least + (1.0 - least) * beat, glow)
    }

    fn over(self, own: &StandardMaterial, tick: u32) -> StandardMaterial {
        let (there, glow) = self.at(tick);
        let mut m = own.clone();
        m.base_color = own.base_color.with_alpha(own.base_color.alpha() * there);
        if self != Veil::Found {
            m.alpha_mode = AlphaMode::Blend;
        }
        // One that shines anyway keeps its own light.
        if m.emissive_texture.is_none() {
            m.emissive = own.emissive + HEAT * glow;
        }
        m
    }
}

/// How `e` is drawn to the local player, if not plainly.
fn veil_of(sim: &Sim, e: &Unit) -> Option<Veil> {
    let world = &sim.world;
    if e.disguise.is_some() || !world.hidden(e) || world.standing_share(e).is_some() {
        return None;
    }
    let name = world.rules.def(e.def).name;
    // src: the demo trap's FriendlyOpacityMin is 100 %.
    if name.contains("Demo Trap") {
        return None;
    }
    let friend = e.owner.is_some_and(|o| world.allied(o, sim.local));
    let found = world.players().iter().enumerate().any(|(k, _)| {
        let p = g2_sim::PlayerId(k as u8);
        e.owner.is_some_and(|o| !world.allied(o, p)) && world.vision(p).detected.contains(&e.id)
    });
    Some(match (friend, found, name.contains("Sniper")) {
        (false, true, _) => Veil::Found,
        (_, true, faint) => [Veil::Betrayed, Veil::FaintBetrayed][faint as usize],
        (_, false, faint) => [Veil::Hidden, Veil::Faint][faint as usize],
    })
}

/// On a piece of a model that is not drawn plainly: what it is really made of.
#[derive(Component)]
struct Veiled(Handle<StandardMaterial>);

/// What they wear instead, by what it is made from, and that as it is.
#[derive(Default)]
struct Wardrobe {
    worn: HashMap<(AssetId<StandardMaterial>, Veil), (Handle<StandardMaterial>, StandardMaterial)>,
    tick: u32,
}

/// Puts it on and off. All that wear the same share one material, so it comes and goes for them together.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn veil(
    mut commands: Commands,
    sim: Res<Sim>,
    mirror: Res<Mirror>,
    assets: Option<Res<Assets3d>>,
    mut all: ResMut<Assets<StandardMaterial>>,
    roots: Query<&Children>,
    bodies: Query<&Children, With<Body>>,
    mut parts: Query<(&mut MeshMaterial3d<StandardMaterial>, Option<&Veiled>)>,
    veiled: Query<Entity, With<Veiled>>,
    mut wardrobe: Local<Wardrobe>,
) {
    let Some(assets) = assets else { return };
    if assets.is_added() {
        wardrobe.worn.clear();
    }
    let tick = sim.world.tick();
    let mut on: Vec<(Entity, Veil)> = Vec::new();
    for (&id, &root) in &mirror.0 {
        let Some(look) = sim.world.entity(id).filter(|e| sim.shows(e)).and_then(|e| veil_of(&sim, e)) else { continue };
        let Ok(children) = roots.get(root) else { continue };
        on.extend(children.iter().filter_map(|c| bodies.get(c).ok()).flatten().map(|p| (*p, look)));
    }
    on.sort_unstable();
    let ours = |w: &Wardrobe, m: &Handle<StandardMaterial>| w.worn.values().any(|(v, _)| v == m);
    for part in veiled.iter().filter(|p| on.binary_search_by_key(p, |o| o.0).is_err()) {
        // A wreck has been given something else to wear in the meantime.
        if let Ok((mut wears, Some(own))) = parts.get_mut(part)
            && ours(&wardrobe, &wears.0)
        {
            wears.0 = own.0.clone();
        }
        commands.entity(part).remove::<Veiled>();
    }
    let mut used: Vec<(AssetId<StandardMaterial>, Veil)> = Vec::new();
    for (part, look) in on {
        let Ok((mut wears, was)) = parts.get_mut(part) else { continue };
        let own = match was {
            Some(was) if ours(&wardrobe, &wears.0) => was.0.clone(),
            _ => {
                commands.entity(part).insert(Veiled(wears.0.clone()));
                wears.0.clone()
            }
        };
        let key = (own.id(), look);
        if !wardrobe.worn.contains_key(&key) {
            let Some(plain) = all.get(&own).cloned() else { continue };
            let new = all.add(look.over(&plain, tick));
            wardrobe.worn.insert(key, (new, plain));
        }
        let to = &wardrobe.worn[&key].0;
        if wears.0 != *to {
            wears.0 = to.clone();
        }
        used.push(key);
    }
    if core::mem::replace(&mut wardrobe.tick, tick) != tick {
        used.sort_unstable();
        used.dedup();
        for key in used {
            let (m, plain) = &wardrobe.worn[&key];
            if let Some(mut m) = all.get_mut(m) {
                *m = key.1.over(plain, tick);
            }
        }
    }
}

/// What lies on the ground or in the air about a unit.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum What {
    /// A horde, by how many upgrades spur it on.
    Horde(u8),
    /// The first or second ring of a speaker, and whether it is the better one.
    Ring(u8, bool),
}

#[derive(Component, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Sign(EntityId, What);

#[derive(Resource)]
struct Kit {
    hordes: [(Handle<Mesh>, Handle<StandardMaterial>); 3],
    ring: Handle<Mesh>,
    /// Of the first and second ring, and of the better speaker's.
    rings: [[Handle<StandardMaterial>; 2]; 2],
}

/// A flat shape of rings, each from one distance to another, soft at both edges, and with `teeth` that point
/// outwards from the last.
fn disc(rings: &[(f32, f32)], teeth: usize, soft: bool) -> Mesh {
    const ROUND: usize = 40;
    let (mut pos, mut color): (Vec<Vec3>, Vec<[f32; 4]>) = default();
    let at = |r: f32, k: f32| Vec3::new((k * TAU).sin() * r, 0.0, (k * TAU).cos() * r);
    let white = |a: f32| [1.0, 1.0, 1.0, a];
    for &(a, b) in rings {
        let steps = if soft { [a, (a + b * 3.0) / 4.0, b] } else { [a, (a + b) / 2.0, b] };
        let strong = if soft { [0.0, 1.0, 0.0] } else { [1.0; 3] };
        for (k, j) in (0..ROUND).flat_map(|k| [(k, 0), (k, 1)]) {
            let (k0, k1) = (k as f32 / ROUND as f32, (k + 1) as f32 / ROUND as f32);
            for (j, k) in [(j, k0), (j + 1, k0), (j + 1, k1), (j, k0), (j + 1, k1), (j, k1)] {
                pos.push(at(steps[j], k));
                color.push(white(strong[j]));
            }
        }
    }
    let edge = rings.last().map_or(1.0, |r| r.1);
    for t in 0..teeth {
        let (k, wide) = (t as f32 / teeth as f32, 0.035);
        pos.extend([at(edge, k - wide), at(edge * 1.28, k), at(edge, k + wide)]);
        color.extend([white(1.0); 3]);
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![Vec3::Y; pos.len()])
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, color)
}

fn setup(
    mut commands: Commands,
    meshes: Option<ResMut<Assets<Mesh>>>,
    materials: Option<ResMut<Assets<StandardMaterial>>>,
) {
    let (Some(mut meshes), Some(mut materials)) = (meshes, materials) else { return };
    let mut flat = |base_color: Color, alpha_mode, depth_bias| {
        materials.add(StandardMaterial {
            base_color,
            alpha_mode,
            depth_bias,
            unlit: true,
            cull_mode: None,
            ..default()
        })
    };
    // One more ring for each upgrade, so that it isn't told by the colour alone.
    let hordes: [&[(f32, f32)]; 3] =
        [&[(0.66, 0.78)], &[(0.48, 0.55), (0.66, 0.78)], &[(0.32, 0.38), (0.48, 0.55), (0.66, 0.78)]];
    let colors =
        [Color::srgba(1.0, 0.82, 0.25, 0.6), Color::srgba(1.0, 0.5, 0.12, 0.65), Color::srgba(1.0, 0.2, 0.1, 0.7)];
    let hordes =
        std::array::from_fn(|k| (meshes.add(disc(hordes[k], 5, false)), flat(colors[k], AlphaMode::Blend, 20.0)));
    let ring = meshes.add(disc(&[(0.78, 1.0)], 0, true));
    let rings = std::array::from_fn(|_| std::array::from_fn(|_| flat(Color::BLACK, AlphaMode::Add, 0.0)));
    commands.insert_resource(Kit { hordes, ring, rings });
}

fn rehearse(
    mut stage: Stage,
    kit: Option<Res<Kit>>,
    assets: Option<Res<Assets3d>>,
    mut all: ResMut<Assets<StandardMaterial>>,
) {
    if let Some(kit) = kit {
        for (mesh, worn) in &kit.hordes {
            stage.show(mesh, worn, &all, false);
        }
        stage.show(&kit.ring, &kit.rings[0][0], &all, false);
    }
    let Some((mesh, made_of)) = assets.and_then(|a| a.examples(&all)) else { return };
    for worn in made_of {
        for look in Veil::ALL {
            let Some(m) = all.get(&worn).map(|m| look.over(m, 0)) else { continue };
            let m = all.add(m);
            stage.show(&mesh, &m, &all, true);
        }
    }
}

/// How many upgrades spur on `e` in its horde, if it stands in one.
fn horde(sim: &Sim, e: &Unit) -> Option<u8> {
    e.massed.then(|| {
        let spurs = e.owner.into_iter().flat_map(|o| sim.world.effects(o, e.def));
        spurs.filter(|x| matches!(x, Effect::Horde { .. })).count().min(2) as u8
    })
}

/// Whether `e` has a speaker that is on, and if so whether it is the better one.
fn speaks(sim: &Sim, e: &Unit) -> Option<bool> {
    let world = &sim.world;
    let def = world.rules.def(e.def);
    let on = e.is_complete() && !e.stunned() && (e.powered || !def.needs_power) && e.selling.is_none();
    let aura = world.aura_of(e).filter(|a| on && a.rate != 100)?;
    Some(def.aura.is_some_and(|own| aura.rate > own.rate))
}

/// Lays down the marks and rings there are now.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn lay(
    mut commands: Commands,
    sim: Res<Sim>,
    mirror: Res<Mirror>,
    kit: Option<Res<Kit>>,
    fixed: Res<Time<Fixed>>,
    mut all: ResMut<Assets<StandardMaterial>>,
    roots: Query<&Transform, Without<Sign>>,
    mut laid: Query<(Entity, &Sign, &mut Transform)>,
) {
    let Some(kit) = kit else { return };
    let now = crate::fx::shapes::clock(&sim, &fixed) * TICKS_PER_SECOND as f32;
    let ages = [0, SECOND].map(|from| (now - from as f32).rem_euclid(SPEAKS as f32)).map(|a| (a < RING).then_some(a));
    let mut want: BTreeMap<Sign, Transform> = BTreeMap::new();
    for (&id, &root) in &mirror.0 {
        let Some(e) = sim.world.entity(id).filter(|e| e.hp > 0 && sim.shows(e) && !sim.fooled_by(e)) else { continue };
        let Ok(tf) = roots.get(root) else { continue };
        let def = sim.world.rules.def(e.def);
        if let Some(n) = horde(&sim, e) {
            // src: HordeUpdate: three and a half times as wide as a vehicle's radius.
            let man = def.armour == g2_sim::Armour::Infantry;
            let r = if man { MAN } else { def.radius.to_f32() * 1.75 };
            let at = Transform {
                translation: tf.translation + tf.up() * 0.18,
                rotation: tf.rotation,
                scale: Vec3::splat(r),
            };
            want.insert(Sign(id, What::Horde(n)), at);
        }
        if let Some(better) = speaks(&sim, e) {
            // Out of the top of a tower or a turret, and down from below a helicopter.
            let up = if def.is_building() {
                12.5
            } else if def.flies() {
                -0.5
            } else {
                6.0
            };
            for (k, age) in ages.iter().enumerate() {
                let Some(age) = *age else { continue };
                let sinks = if def.flies() { age * 0.06 } else { 0.0 };
                let across = GROWS * (1.0 - SLOWS.powf(age)) / (1.0 - SLOWS) / ZH;
                let at = Transform::from_translation(tf.translation + Vec3::Y * (up - sinks));
                want.insert(
                    Sign(id, What::Ring(k as u8, better)),
                    at.with_scale(Vec3::splat((across / 2.0).max(0.01))),
                );
            }
        }
    }
    if want.keys().any(|s| matches!(s.1, What::Ring(..))) {
        for (k, age) in ages.iter().enumerate() {
            let Some(age) = *age else { continue };
            let left = LIGHT * (1.0 - age / RING);
            for (better, color) in [(0, Vec3::new(1.0, 0.1, 0.05)), (1, Vec3::new(1.0, 0.45, 0.1))] {
                if let Some(mut m) = all.get_mut(&kit.rings[better][k]) {
                    m.base_color = Color::LinearRgba(LinearRgba::from_vec3(color * left));
                }
            }
        }
    }
    for (e, sign, mut tf) in &mut laid {
        match want.remove(sign) {
            Some(at) => *tf = at,
            None => commands.entity(e).despawn(),
        }
    }
    for (sign, at) in want {
        let (mesh, worn) = match sign.1 {
            What::Horde(n) => kit.hordes[n as usize].clone(),
            What::Ring(k, better) => (kit.ring.clone(), kit.rings[better as usize][k as usize].clone()),
        };
        let plain = (crate::menu::MatchEntity, NotShadowCaster, NotShadowReceiver);
        commands.spawn((sign, Mesh3d(mesh), MeshMaterial3d(worn), at, plain));
    }
}

/// How wide the mark under a soldier is.
const MAN: f32 = 2.2;

/// Who was healed when, and how well each was a tick ago.
#[derive(Resource, Default)]
pub struct Healed {
    tick: u32,
    was: BTreeMap<EntityId, (i32, Option<u32>)>,
}

impl Healed {
    /// Whether `e` has the sign.
    pub fn shows(&self, sim: &Sim, e: &Unit) -> bool {
        let last = self.was.get(&e.id).and_then(|w| w.1);
        let hurt = e.hp < sim.world.max_hp(e) && e.hp > 0 && e.is_complete() && e.selling.is_none();
        hurt && last.is_some_and(|t| sim.world.tick() <= t + HEALING)
    }
}

/// Keeps book of it.
fn watch(sim: Res<Sim>, mut healed: ResMut<Healed>) {
    let tick = sim.world.tick();
    if healed.tick == tick {
        return;
    }
    // Another match, or an earlier time in this one.
    let old = if tick > healed.tick { core::mem::take(&mut healed.was) } else { BTreeMap::new() };
    healed.tick = tick;
    for e in sim.world.entities().filter(|e| e.hp > 0) {
        let hurt = e.hp < sim.world.max_hp(e);
        let was = old.get(&e.id);
        // What is only going up gains hit points too, but isn't healed.
        let more = e.is_complete() && was.is_some_and(|w| e.hp > w.0);
        if hurt || was.is_some() {
            let last = if more { Some(tick) } else { was.and_then(|w| w.1) };
            healed.was.insert(e.id, (e.hp, last));
        }
    }
    healed.was.retain(|id, _| sim.world.entity(*id).is_some_and(|e| e.hp < sim.world.max_hp(e)));
}

/// The way of the enemy the cursor points at, if one of the Listening Posts selected sees that far.
///
/// src: REVEALS_ENEMY_PATHS, `W3DWaypointBuffer::drawWaypoints`.
fn way(sim: &Sim, sel: &Selection, under: EntityId) -> Option<Vec<Vec3>> {
    let world = &sim.world;
    let e = world.entity(under).filter(|e| sim.sees(e))?;
    e.owner.filter(|o| !world.allied(*o, sim.local))?;
    let post = world.rules.find("APA Listening Post")?;
    let near = |p: &Unit| {
        p.owner == Some(sim.local)
            && world.rules.counts_as(p.def, post)
            && p.pos.distance(e.pos) <= world.rules.def(p.def).sight
    };
    sel.0.iter().filter_map(|id| world.entity(*id)).find(|p| near(p))?;
    let steps = std::iter::once(&e.order).chain(&e.steps);
    let mut to: Vec<Vec3> = steps.filter_map(|s| crate::input::goal(sim, *s)).map(|(at, _)| sim.to_world(at)).collect();
    if to.is_empty() {
        to.extend(e.route.waypoints.first().map(|at| sim.to_world(*at)));
    }
    (!to.is_empty()).then(|| std::iter::once(crate::view::drawn_at(sim, e)).chain(to).collect())
}

/// Where the cursor is.
#[derive(SystemParam)]
pub struct Cursor<'w, 's> {
    window: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    cam: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<RtsCamera>>,
}

pub fn paths(mut gizmos: Gizmos, sim: Res<Sim>, sel: Res<Selection>, cursor: Cursor) {
    let (Ok(window), Ok(cam)) = (cursor.window.single(), cursor.cam.single()) else { return };
    let Some(way) = crate::input::under_cursor(&sim, window, cam).and_then(|id| way(&sim, &sel, id)) else { return };
    let color = Color::srgb(0.95, 0.5, 0.0);
    let way: Vec<Vec3> = way.into_iter().map(|p| p + Vec3::Y * 0.6).collect();
    for &p in &way[1..] {
        gizmos.circle(Isometry3d::new(p, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)), 0.9, color);
    }
    gizmos.linestrip(way, color);
}

#[cfg(test)]
mod tests {
    use super::*;
    use g2_rules::rules;
    use g2_sim::mission::{Difficulty, Force, Goal, Mission, MissionId, Objective, Side};
    use g2_sim::{CommandKind, Faction, PlayerId, PlayerSetup, Rules, Vec2, World};

    /// The APA, which is us, against the GLA: a command center each, and `forces`.
    fn stage(forces: &[(u8, &str, (i64, i64))]) -> Sim {
        let id = |n: &str| rules().find(n).unwrap_or_else(|| panic!("{n}"));
        let bases = [(0, "APA Command Center", (30, 370)), (1, "GLA Command Center", (370, 30))];
        let forces: Vec<Force> = bases.iter().chain(forces).map(|&(o, n, (x, y))| Force::new(o, id(n), x, y)).collect();
        let side = |faction| Side { faction, credits: 500_000, ai: None, general: None, builds: None };
        let mission = Mission {
            campaign: g2_sim::mission::Campaign::HalfPastZero,
            key: "test",
            name: "Test",
            map: "Crater Ridge",
            briefing: "",
            sides: Box::leak(Box::new([side(Faction::Apa), side(Faction::Gla)])),
            forces: Box::leak(forces.into_boxed_slice()),
            objectives: Box::leak(Box::new([Objective { text: "", goal: Goal::Survive { ticks: 1_000_000 } }])),
            triggers: &[],
        };
        let rules: &'static Rules = Box::leak(Box::new(Rules { missions: Box::leak(Box::new([mission])), ..*rules() }));
        let setup = rules.missions[0].setup(g2_rules::crater_ridge(), 1, None);
        let players = Sim::players([Faction::Apa, Faction::Gla], false).map(|p| PlayerSetup { ai: None, ..p });
        let mut sim = Sim::new(g2_rules::crater_ridge(), None, 1, players);
        sim.world = World::with_mission(&setup, rules, MissionId(0), Difficulty::Normal);
        sim
    }

    fn run(sim: &mut Sim, ticks: u32) {
        (0..ticks).for_each(|_| sim.world.step());
    }

    fn the<'a>(sim: &'a Sim, name: &str) -> &'a Unit {
        sim.world.entities().find(|e| sim.world.rules.def(e.def).name == name).unwrap_or_else(|| panic!("no {name}"))
    }

    #[test]
    fn who_hides_is_see_through_and_who_is_found_glows() {
        let commando = ("APA Commando", "GLA Saboteur");
        let mut sim =
            stage(&[(0, commando.0, (100, 300)), (1, commando.1, (300, 100)), (0, "APA Red Guard", (100, 320))]);
        run(&mut sim, 60);
        assert_eq!(veil_of(&sim, the(&sim, commando.0)), Some(Veil::Hidden));
        assert_eq!(veil_of(&sim, the(&sim, "APA Red Guard")), None);

        // A Listening Post of ours finds theirs, and a Radar Van of theirs ours.
        let mut sim = stage(&[
            (0, commando.0, (100, 300)),
            (1, "GLA Radar Van", (112, 300)),
            (1, commando.1, (300, 100)),
            (0, "APA Listening Post", (290, 100)),
        ]);
        let found = (0..120).any(|_| {
            sim.world.step();
            let of =
                |n| sim.world.entities().find(|e| sim.world.rules.def(e.def).name == n).and_then(|e| veil_of(&sim, e));
            of(commando.0) == Some(Veil::Betrayed) && of(commando.1) == Some(Veil::Found)
        });
        assert!(found);
    }

    #[test]
    fn it_comes_and_goes_and_the_light_fades_until_the_next_look() {
        let there: Vec<f32> = (0..32).map(|t| Veil::Hidden.at(t).0).collect();
        let (least, most) = there.iter().fold((1.0f32, 0.0f32), |(a, b), &x| (a.min(x), b.max(x)));
        assert!((least - SEEN).abs() < 0.02 && most > 0.98, "{least} to {most}");
        assert!((0..60).all(|t| Veil::Found.at(t).0 == 1.0 && Veil::Hidden.at(t).1 == 0.0));
        assert_eq!(Veil::Found.at(0).1, 1.0);
        assert!(Veil::Found.at(LOOKS - 1).1 < 0.01 && Veil::Found.at(LOOKS).1 == 1.0);
    }

    #[test]
    fn five_together_stand_on_a_mark() {
        let five: Vec<_> = (0..5).map(|k| (0, "APA Red Guard", (100 + 5 * k, 300))).collect();
        let mut sim = stage(&five);
        run(&mut sim, 60);
        assert_eq!(horde(&sim, the(&sim, "APA Red Guard")), Some(0));
        let mut sim = stage(&five[..2]);
        run(&mut sim, 60);
        assert_eq!(horde(&sim, the(&sim, "APA Red Guard")), None);
    }

    #[test]
    fn a_speaker_sends_rings_out() {
        let mut sim = stage(&[(0, "APA Heavy Tank (Speaker)", (100, 300)), (0, "APA Heavy Tank", (130, 300))]);
        run(&mut sim, 10);
        assert_eq!(speaks(&sim, the(&sim, "APA Heavy Tank (Speaker)")), Some(false));
        assert_eq!(speaks(&sim, the(&sim, "APA Heavy Tank")), None);
    }

    /// Who is mended has the sign, until three seconds after the last of it, and who is only hurt hasn't.
    #[test]
    fn the_sign_of_healing_stays_three_seconds() {
        let mut app = App::new();
        let (near, far) = ("APA Heavy Tank", "APA Dragon Tank");
        let sim = stage(&[
            (0, "APA Heavy Tank (Speaker)", (100, 300)),
            (0, near, (115, 300)),
            (0, far, (100, 100)),
            (1, "GLA RPG Trooper", (130, 300)),
            (1, "GLA RPG Trooper", (115, 100)),
        ]);
        app.insert_resource(sim).init_resource::<Healed>().add_systems(Update, watch);
        let (mut signs, mut hurt) = ([0, 0], [0, 0]);
        for _ in 0..30 * TICKS_PER_SECOND {
            app.world_mut().resource_mut::<Sim>().world.step();
            app.update();
            let (sim, healed) = (app.world().resource::<Sim>(), app.world().resource::<Healed>());
            for (k, n) in [near, far].into_iter().enumerate() {
                let Some(e) = sim.world.entities().find(|e| sim.world.rules.def(e.def).name == n) else { continue };
                signs[k] += healed.shows(sim, e) as u32;
                hurt[k] += (e.hp < sim.world.max_hp(e)) as u32;
            }
        }
        assert!(signs[0] > HEALING && hurt[1] > 0 && signs[1] == 0, "{signs:?} of {hurt:?}");
    }

    /// A Listening Post that is selected tells where the enemy under the cursor is going.
    #[test]
    fn a_listening_post_tells_their_way() {
        let (post, theirs) = ("APA Listening Post", "GLA Scorpion Tank");
        let mut sim = stage(&[(0, post, (100, 300)), (1, theirs, (140, 300))]);
        run(&mut sim, 10);
        let (us, it) = (the(&sim, post).id, the(&sim, theirs).id);
        let sel = Selection([us].into_iter().collect());
        assert_eq!(way(&sim, &sel, it), None, "it goes nowhere");
        sim.world.submit(PlayerId(1), CommandKind::Move { units: vec![it], target: Vec2::from_int(200, 340) });
        run(&mut sim, 10);
        let to = way(&sim, &sel, it).expect("its way");
        assert!(to.last().unwrap().xz().distance(bevy::math::Vec2::new(200.0, 340.0)) < 3.0, "{to:?}");
        assert_eq!(way(&sim, &Selection(default()), it), None, "only who asks is told");
    }
}
