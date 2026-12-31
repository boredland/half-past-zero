//! What goes off, and what crackles, in shapes of their own: a big blast's ball of fire with the
//! front that runs out from it along the ground (a nuclear one's is a mushroom), the discharge of an
//! electromagnetic pulse, and the arcs that jump about whatever has been knocked out or is being
//! jammed. Drawn by `shapes.wesl` out of the same material, noise and clock as `shapes.rs`.
//!
//! Small blasts and kills stay puffs (`Spawner::explosion`), as do a big one's debris and the smoke
//! it leaves.

use std::collections::BTreeMap;

use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use g2_sim::defs::{Cargo, PowerKind, StatusKind};
use g2_sim::world::ShellSource;
use g2_sim::{EntityId, Fx, PlayerId, World};

use super::shapes::{Part, Shape, clock, disc, grid, ground, noise};
use super::{Blast, Fade, Look, Palette, Rng, Spawner};
use crate::menu::MatchEntity;
use crate::sim::{Shot, Sim};

/// Arcs about one hull, and segments of each.
const ARCS: usize = 5;
const JOINTS: usize = 12;

pub fn plugin(app: &mut App) {
    app.init_resource::<Bursts>()
        .add_systems(Startup, setup)
        .add_systems(Update, (gather.before(crate::view::ViewSet), (draw, crackle).after(crate::view::ViewSet)));
}

#[derive(Resource)]
struct Kit {
    noise: Handle<Image>,
    ball: Handle<Mesh>,
    disc: Handle<Mesh>,
    arcs: Handle<Mesh>,
    /// All arcs about hulls are one draw, and so are all from a jammer to what it jams.
    hull: Handle<Shape>,
    line: Handle<Shape>,
}

fn setup(
    mut commands: Commands,
    meshes: Option<ResMut<Assets<Mesh>>>,
    images: Option<ResMut<Assets<Image>>>,
    shapes: Option<ResMut<Assets<Shape>>>,
) {
    let (Some(mut meshes), Some(mut images), Some(mut shapes)) = (meshes, images, shapes) else { return };
    let noise = images.add(noise());
    let mut plain = |part| shapes.add(Shape::new(Vec4::ZERO, Vec4::Y, default(), noise.clone(), part));
    commands.insert_resource(Kit {
        hull: plain(Part::Hull),
        line: plain(Part::Line),
        ball: meshes.add(ball()),
        disc: meshes.add(disc()),
        arcs: meshes.add(arcs()),
        noise,
    });
}

/// A round body from its foot (v = 0) to its top; what shape it takes is the shader's, which goes by
/// where on it a corner is. It is drawn from the foot up (`grid` goes by z), so that a mushroom's cap
/// covers its stem; the side turned away isn't drawn at all.
fn ball() -> Mesh {
    grid(&[0.0], 48, 28, |k, row, _| (Vec3::new(k, 0.0, row), Vec2::new(k, row)))
}

/// Ribbons whose x is how far along they are, y which of them and z which side. That it fills the
/// box a hull is scaled to keeps the culling right.
fn arcs() -> Mesh {
    let sheets: Vec<f32> = (0..ARCS).map(|k| k as f32).collect();
    grid(&sheets, JOINTS, 1, |k, row, arc| {
        (Vec3::new(k * 2.0 - 1.0, arc / (ARCS - 1) as f32, row * 2.0 - 1.0), Vec2::new(k, arc))
    })
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Blast(Blast),
    Pulse,
}

/// Something that went off `from` seconds into the match.
struct Burst {
    kind: Kind,
    at: Vec3,
    /// How big its fire is, and how far its front runs: a pulse's as far as it reaches, a blast's at
    /// least as far as it harms.
    size: f32,
    wide: f32,
    from: f32,
    smoked: bool,
    drawn: Vec<Entity>,
}

impl Burst {
    /// Seconds the fire and the front take.
    fn lives(&self) -> (f32, f32) {
        let fire = match self.kind {
            Kind::Blast(Blast::Plasma) => 2.6,
            Kind::Blast(_) => (0.8 + self.size * 0.055).min(2.4),
            Kind::Pulse => 0.0,
        };
        (fire, if self.kind == Kind::Pulse { 1.5 } else { (0.45 + self.wide * 0.02).min(1.5) })
    }
}

/// What is going off.
#[derive(Resource, Default)]
struct Bursts(Vec<Burst>);

/// How far whatever `source` sent harms anything at all, where that is more than its blast's `radius`.
pub fn reach_of(world: &World, source: ShellSource) -> Fx {
    let blast = match source {
        ShellSource::Gun { .. } => None,
        ShellSource::Blast { def } => world.rules.def(def).blast,
        ShellSource::Power { player, slot } => world.power_in(player, slot).and_then(|p| match p.kind {
            PowerKind::Shelling { blast, .. } | PowerKind::Volley { blast, .. } => Some(blast),
            PowerKind::Flyby { cargo: Cargo::Bomb(blast), .. } => Some(blast),
            _ => None,
        }),
    };
    blast.and_then(|b| b.outer).map_or(Fx::ZERO, |o| o.radius)
}

/// Whether `player`'s power in `slot` is an electromagnetic pulse.
pub fn is_pulse(world: &World, player: PlayerId, slot: u8) -> bool {
    world.power_in(player, slot).is_some_and(
        |p| matches!(p.kind, PowerKind::Field(f) | PowerKind::Flyby { cargo: Cargo::Field(f), .. } if f.emp),
    )
}

/// The blasts drawn as shapes: a power's bombs and missiles, not what guns lob.
pub(super) fn big(look: Look, radius: Fx) -> bool {
    matches!(look, Look::Strike { .. }) && radius >= Fx::from_int(10)
}

fn burst(sim: &Sim, shot: &Shot, from: f32) -> Option<Burst> {
    let (at, kind, size, wide) = match *shot {
        Shot::Blast { at, radius, wide, look } if big(look, radius) => {
            let r = radius.to_f32();
            let kind = super::blast_of(look);
            let size = r * if kind == Blast::Plasma { 1.3 } else { 0.85 };
            (at, Kind::Blast(kind), size, wide.to_f32().max(r * 1.7))
        }
        Shot::Field { at, radius, pulse: true, .. } => (at, Kind::Pulse, 0.0, radius.to_f32()),
        _ => return None,
    };
    let seen = !sim.fog || sim.world.vision(sim.local).is_visible(at);
    seen.then(|| Burst { kind, at: sim.to_world(at), size, wide, from, smoked: false, drawn: Vec::new() })
}

/// Takes note of what goes off before `view.rs` hands the shots to `spawn_shots`, which empties the
/// list. A still's come with how long ago they were (`Aftermath`).
fn gather(
    sim: Res<Sim>,
    fixed: Res<Time<Fixed>>,
    hits: Res<crate::sim::Hits>,
    aftermath: Option<Res<super::Aftermath>>,
    frozen: Option<Res<crate::view::FreezeEffects>>,
    mut bursts: ResMut<Bursts>,
) {
    let now = clock(&sim, &fixed);
    let past = aftermath.iter().flat_map(|a| &a.0).filter(|(_, age)| *age < 4.0);
    bursts.0.extend(past.filter_map(|(s, age)| burst(&sim, s, now - age)));
    // In a still, nothing would be there yet of what goes off in its last ticks.
    let from = now - if frozen.is_some() { 0.1 } else { 0.0 };
    bursts.0.extend(hits.0.iter().filter_map(|s| burst(&sim, s, from)));
}

impl Spawner<'_, '_, '_> {
    /// The smoke a big blast's fire turns into, `age` seconds after that.
    fn smoke_of(&mut self, b: &Burst, kind: Blast, age: f32) {
        let mut rng = Rng(b.at.x.to_bits() ^ b.at.z.to_bits().rotate_left(9) ^ b.from.to_bits());
        let (r, tall) = (b.size, if kind == Blast::Plasma { 1.9 } else { 0.7 });
        for _ in 0..(4.0 + r * 0.3).min(10.0) as usize {
            let d = rng.dir(0.8);
            let life = rng.range(1.6, 2.4);
            let s = r * rng.range(0.35, 0.6);
            let p = super::Particle {
                age: 0.0,
                life,
                vel: d * r * rng.range(0.2, 0.5) + Vec3::Y * r * 0.25,
                drag: 1.5,
                gravity: -r * 0.05,
                size: (Vec3::splat(s), Vec3::splat(s * 2.2)),
                fade: if kind == Blast::Toxic { Fade::Fumes } else { Fade::Smoke },
                spin: 0.6,
                ground: 0.0,
            };
            if age < life {
                self.card(b.at + d * r * 0.5 + Vec3::Y * r * tall, p, age);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw(
    mut commands: Commands,
    sim: Res<Sim>,
    kit: Option<Res<Kit>>,
    palette: Option<Res<Palette>>,
    fixed: Res<Time<Fixed>>,
    camera: Query<&crate::camera::RtsCamera>,
    materials: Option<ResMut<Assets<Shape>>>,
    mut bursts: ResMut<Bursts>,
    mut drawn: Query<(&mut Transform, &MeshMaterial3d<Shape>)>,
) {
    let (Some(kit), Some(mut materials), Some(palette)) = (kit, materials, palette) else { return };
    let now = clock(&sim, &fixed);
    let turn = Quat::from_rotation_y(camera.iter().next().map_or(0.0, |c| c.yaw));
    bursts.0.retain_mut(|b| {
        let (age, (fire, front)) = (now - b.from, b.lives());
        // Another match, or one wound back, has none of them.
        let on = (0.0..fire.max(front)).contains(&age);
        if !on {
            b.drawn.drain(..).for_each(|e| commands.entity(e).try_despawn());
            return false;
        }
        if let Kind::Blast(kind) = b.kind
            && !b.smoked
            && age > fire * 0.45
        {
            b.smoked = true;
            Spawner { c: &mut commands, p: &palette }.smoke_of(b, kind, age - fire * 0.45);
        }
        if !b.drawn.is_empty() {
            for &e in &b.drawn {
                let Ok((mut tf, material)) = drawn.get_mut(e) else { continue };
                tf.rotation = turn;
                if materials.get(&material.0).is_some_and(|m| m.now.x != age)
                    && let Some(mut m) = materials.get_mut(&material.0)
                {
                    m.now.x = age;
                }
            }
            return true;
        }
        let seed = (b.at.x * 0.137 + b.at.z * 0.071 + b.from * 0.31).fract();
        let mut piece = |part: Part, reach: f32, life: f32, ground| {
            let shape =
                Shape::new(b.at.extend(reach), Vec4::new(age, 1.0, seed, life), ground, kit.noise.clone(), part);
            let mesh = if part == Part::Ball { &kit.ball } else { &kit.disc };
            commands
                .spawn((
                    MatchEntity,
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(materials.add(shape)),
                    Transform::from_translation(b.at).with_rotation(turn).with_scale(Vec3::splat(reach)),
                    NoFrustumCulling,
                    NotShadowCaster,
                    NotShadowReceiver,
                ))
                .id()
        };
        let part = if b.kind == Kind::Pulse { Part::Pulse } else { Part::Front };
        let mut out = vec![piece(part, b.wide, front, ground(&sim, b.at, b.wide))];
        if let Kind::Blast(kind) = b.kind {
            // A ball has no use for the ground: the first of its numbers says what burns.
            let mut what = [Vec4::ZERO; 16];
            what[0].x = kind as u8 as f32;
            out.push(piece(Part::Ball, b.size, fire, what));
        }
        b.drawn = out;
        true
    });
}

/// The arcs about what is knocked out, or what is being jammed in the air.
#[derive(Component)]
struct Crackle(EntityId);

/// A discharge from one place to another, from the match's second `from` on.
#[derive(Component)]
pub(super) struct Arc {
    a: Vec3,
    b: Vec3,
    left: f32,
}

impl Arc {
    pub(super) fn new(a: Vec3, b: Vec3) -> (MatchEntity, Arc) {
        (MatchEntity, Arc { a, b, left: 0.12 })
    }
}

/// Whether `e` is out of order by a discharge: soldiers that are stunned read a leaflet or have been
/// dazzled, and show that as `Cue::Stun`.
pub(super) fn crackles(sim: &Sim, e: &g2_sim::Entity) -> bool {
    let def = sim.world.rules.def(e.def);
    let stunned = e.statuses.iter().any(|s| s.kind == StatusKind::Stun);
    def.armour != g2_sim::Armour::Infantry && (stunned || e.subdued > 0 && def.flies())
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn crackle(
    mut commands: Commands,
    sim: Res<Sim>,
    kit: Option<Res<Kit>>,
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    frozen: Option<Res<crate::view::FreezeEffects>>,
    mirror: Res<crate::view::Mirror>,
    roots: Query<&Transform, (With<crate::view::SimRef>, Without<Crackle>)>,
    materials: Option<ResMut<Assets<Shape>>>,
    mut hulls: Query<(Entity, &Crackle, &mut Transform)>,
    mut lines: Query<(Entity, &mut Arc, Has<Mesh3d>)>,
) {
    let (Some(kit), Some(mut materials)) = (kit, materials) else { return };
    let mut now: BTreeMap<EntityId, Transform> = sim
        .world
        .entities()
        .filter(|e| e.inside.is_none() && crackles(&sim, e) && sim.sees(e))
        .map(|e| {
            let ground = sim.to_world(e.pos) + Vec3::Y * crate::view::flight_height(&sim, e);
            let at = mirror.0.get(&e.id).and_then(|&r| roots.get(r).ok()).map_or(ground, |tf| tf.translation);
            let def = sim.world.rules.def(e.def);
            let r = def.radius.to_f32().max(1.0);
            // A building's label floats a little over its roof.
            let tall = if def.is_building() {
                (crate::view::overlay_anchor(&sim, e).y - ground.y - 1.0).max(2.0)
            } else {
                1.0 + r * 0.8
            };
            (e.id, Transform::from_translation(at).with_scale(Vec3::new(r, tall, r)))
        })
        .collect();
    let any = !now.is_empty() || !lines.is_empty();
    for (id, c, mut tf) in &mut hulls {
        match now.remove(&c.0) {
            Some(new) => {
                tf.set_if_neq(new);
            }
            None => commands.entity(id).despawn(),
        }
    }
    let plain = || (Mesh3d(kit.arcs.clone()), NotShadowCaster, NotShadowReceiver);
    for (id, tf) in now {
        commands.spawn((MatchEntity, Crackle(id), plain(), MeshMaterial3d(kit.hull.clone()), tf));
    }
    let dt = if frozen.is_some() { 0.0 } else { time.delta_secs() * sim.speed as f32 };
    for (id, mut arc, dressed) in &mut lines {
        if !dressed {
            let way = arc.b - arc.a;
            let tf = Transform::from_translation(arc.a)
                .with_rotation(Quat::from_rotation_arc(Vec3::Z, way.normalize_or(Vec3::Z)))
                .with_scale(Vec3::new(1.0, 1.0, way.length()));
            commands.entity(id).insert((plain(), MeshMaterial3d(kit.line.clone()), tf, NoFrustumCulling));
            continue;
        }
        arc.left -= dt;
        if arc.left <= 0.0 {
            commands.entity(id).despawn();
        }
    }
    let t = clock(&sim, &fixed);
    for h in [&kit.hull, &kit.line] {
        if any
            && materials.get(h).is_some_and(|m| m.now.x != t)
            && let Some(mut m) = materials.get_mut(h)
        {
            m.now.x = t;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quiet() -> Sim {
        let players = Sim::players([g2_sim::Faction::Eu, g2_sim::Faction::Gla], true);
        Sim::new(g2_rules::crater_ridge(), None, 1, players)
    }

    /// A power's bomb goes off as a shape whose front runs at least as far as it hurts; what a gun lobs and
    /// what goes off out of sight does not.
    #[test]
    fn big_blasts_get_shapes_and_small_ones_do_not() {
        let mut sim = quiet();
        sim.fog = false;
        let at = g2_sim::Vec2::from_int(40, 40);
        let nuke = Look::Strike { toxic: false, nuke: true, missile: true };
        let shot =
            |radius, wide, look| Shot::Blast { at, radius: Fx::from_int(radius), wide: Fx::from_int(wide), look };
        let b = burst(&sim, &shot(15, 52, nuke), 1.0).expect("a shape");
        assert_eq!((b.kind, b.wide), (Kind::Blast(Blast::Plasma), 52.0));
        assert!(burst(&sim, &shot(12, 12, Look::Shell { toxic: false, napalm: false }), 1.0).is_none());
        assert!(burst(&sim, &shot(5, 5, nuke), 1.0).is_none());
        sim.fog = true;
        let mut spots = (0..200).map(|k| g2_sim::Vec2::from_int(k * 2, k * 2));
        let hidden = spots.find(|p| !sim.world.vision(sim.local).is_visible(*p)).expect("fog");
        let shot = Shot::Blast { at: hidden, radius: Fx::from_int(25), wide: Fx::from_int(25), look: nuke };
        assert!(burst(&sim, &shot, 1.0).is_none());
    }

    /// No blast's fire stands longer than the smoke of a blast did when it was all puffs.
    #[test]
    fn no_fire_hides_the_field_longer_than_smoke_did() {
        for (kind, size) in [(Blast::Fire, 10.0), (Blast::Fire, 32.0), (Blast::Toxic, 21.0), (Blast::Plasma, 13.0)] {
            let kind = Kind::Blast(kind);
            let b = Burst { kind, at: Vec3::ZERO, size, wide: 52.0, from: 0.0, smoked: false, drawn: Vec::new() };
            let (fire, front) = b.lives();
            assert!(fire <= 3.6 && front <= 3.6);
        }
    }
}
