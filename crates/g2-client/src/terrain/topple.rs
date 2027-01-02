//! Vehicles drive through the trees: those fall over, away from them, bounce once and sink into the
//! ground; bushes bend aside and come back. Only the picture: trees are in nobody's way in the rules,
//! and only what the player sees knocks one over.

use std::collections::BTreeMap;

use bevy::prelude::*;

use super::plants::{Kind, Prop};
use crate::sim::{Sim, to_world};

/// What can be knocked over, or only aside.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub(super) struct Plant {
    bush: bool,
}

impl Plant {
    pub fn of(prop: Prop) -> Option<Plant> {
        match prop.kind {
            Kind::Stump | Kind::Rock => None,
            kind => Some(Plant { bush: kind == Kind::Bush }),
        }
    }
}

/// How wide a trunk counts as, whatever its tree looks like.
///
/// src: `TREE_RADIUS_APPROX` of Zero Hour's trees, 7 of its feet.
const TRUNK: f32 = 7.0 / 4.0;
/// Radians a frame a tree starts to fall at, and how much faster each frame; how much of that it bounces
/// back with, and below what it lies still or raises no dust; how far over it lies.
///
/// src: Zero Hour's trees: `MinimumToppleSpeed` 0.5, of which 20 % and 1 %, `BounceVelocityPercent` 30.
const STARTS: f32 = 0.1;
const GAINS: f32 = 0.005;
const BOUNCES: f32 = 0.3;
const STILL: f32 = 0.01;
const DUSTS: f32 = 0.03;
const LIES: f32 = std::f32::consts::FRAC_PI_2 - std::f32::consts::PI / 64.0;
/// Seconds a fallen tree takes to sink, and how deep.
///
/// src: `SinkTime` and `SinkDistance` of its trees.
const SINKS: f32 = 5.0;
const DEEP: f32 = 2.5;

/// A tree on its way down, then into the ground.
#[derive(Component)]
pub(super) struct Falls {
    upright: Transform,
    axis: Vec3,
    at: f32,
    speed: f32,
    /// Seconds it has lain.
    lain: Option<f32>,
}

impl Falls {
    fn new(upright: Transform, way: Vec2) -> Falls {
        Falls { upright, axis: Vec3::Y.cross(Vec3::new(way.x, 0.0, way.y)), at: 0.0, speed: STARTS, lain: None }
    }

    /// `dt` more seconds of it; whether it hits the ground hard enough to raise dust.
    fn step(&mut self, dt: f32) -> bool {
        if let Some(lain) = &mut self.lain {
            *lain += dt;
            return false;
        }
        let frames = dt * g2_sim::TICKS_PER_SECOND as f32;
        self.at = (self.at + self.speed * frames).min(LIES);
        if self.at < LIES || self.speed <= 0.0 {
            self.speed += GAINS * frames;
            return false;
        }
        self.speed *= -BOUNCES;
        if self.speed.abs() < STILL {
            self.lain = Some(0.0);
        }
        self.speed.abs() >= DUSTS
    }

    fn place(&self) -> Transform {
        let sunk = self.lain.map_or(0.0, |s| (s / SINKS).min(1.0) * DEEP);
        Transform {
            translation: self.upright.translation - Vec3::Y * sunk,
            rotation: Quat::from_axis_angle(self.axis, self.at) * self.upright.rotation,
            ..self.upright
        }
    }
}

/// A bush pushed aside, for so many seconds.
#[derive(Component)]
pub(super) struct Bent {
    upright: Transform,
    axis: Vec3,
    age: f32,
}

/// How far a bush bends, and the seconds it takes to, stays down and takes to come back.
const BENDS: f32 = 0.6;
const BENT: [f32; 3] = [0.2, 0.5, 1.2];

impl Bent {
    /// How it stands now; `None` once it is back.
    fn place(&self) -> Option<Transform> {
        let [down, stays, back] = BENT;
        let share = (self.age / down).min(1.0 - (self.age - down - stays) / back).min(1.0);
        let rotation = Quat::from_axis_angle(self.axis, BENDS * share.max(0.0)) * self.upright.rotation;
        (share > 0.0 || self.age < down).then_some(Transform { rotation, ..self.upright })
    }
}

/// Which way (x, z) a vehicle at `at` heading `way` pushes what stands at `plant`, if it reaches it with
/// half its width `wide`: trees away from it, bushes off its path.
fn pushed(at: Vec2, way: Vec2, wide: f32, plant: Vec2, bush: bool) -> Option<Vec2> {
    let off = plant - at;
    if off.length() > wide + TRUNK {
        return None;
    }
    let way = way.normalize_or(Vec2::Y);
    let aside = if way.perp_dot(off) > 0.0 { way.perp() } else { -way.perp() };
    Some(if bush { aside } else { off.normalize_or(way) })
}

/// The side of a square of the grid the plants are looked up in.
const CELL: f32 = 8.0;
type Grid = BTreeMap<(i32, i32), Vec<(Entity, Vec2)>>;

fn cell(at: Vec2) -> (i32, i32) {
    ((at.x / CELL).floor() as i32, (at.y / CELL).floor() as i32)
}

/// Knocks over what moving vehicles drive into, once a tick.
#[allow(clippy::type_complexity)]
pub(super) fn tread(
    mut commands: Commands,
    sim: Res<Sim>,
    mut grid: Local<Grid>,
    mut last: Local<u32>,
    fresh: Query<(), Added<Plant>>,
    plants: Query<(Entity, &Plant, &Transform, &Visibility), (Without<Falls>, Without<Bent>)>,
) {
    if !fresh.is_empty() {
        grid.clear();
        for (e, _, tf, _) in &plants {
            let at = tf.translation.xz();
            grid.entry(cell(at)).or_default().push((e, at));
        }
    }
    if *last == sim.world.tick() {
        return;
    }
    *last = sim.world.tick();
    let mut down: Vec<Entity> = Vec::new();
    for e in sim.world.entities() {
        let def = sim.world.rules.def(e.def);
        let drives = def.is_unit() && !def.flies() && !def.floats && def.armour != g2_sim::Armour::Infantry;
        if !drives || e.vel == g2_sim::Vec2::ZERO || e.inside.is_some() || !sim.sees(e) {
            continue;
        }
        let (at, way) = (to_world(e.pos).xz(), to_world(e.vel).xz());
        // From a bridge it reaches nothing that grows below.
        let deck = sim.world.bridge_of(e).and_then(|_| sim.deck_y(at.x, at.y));
        let wide = def.body.map_or(def.radius.to_f32() * 0.67, |b| b[0].min(b[1]).to_f32());
        let (lo, hi) = (cell(at - wide - TRUNK), cell(at + wide + TRUNK));
        let near = (lo.0..=hi.0).flat_map(|x| (lo.1..=hi.1).map(move |z| (x, z)));
        for &(id, stands) in near.filter_map(|c| grid.get(&c)).flatten() {
            let Ok((_, plant, tf, vis)) = plants.get(id) else { continue };
            let below = deck.is_some_and(|d| tf.translation.y < d - crate::sim::DECK);
            if *vis == Visibility::Hidden || below || down.contains(&id) {
                continue;
            }
            // src: Zero Hour's trees fall to a `CrusherLevel` above 1.
            let bends = plant.bush || def.crusher <= 1;
            let Some(way) = pushed(at, way, wide, stands, bends) else { continue };
            down.push(id);
            if bends {
                let axis = Vec3::Y.cross(Vec3::new(way.x, 0.0, way.y));
                commands.entity(id).insert(Bent { upright: *tf, axis, age: 0.0 });
            } else {
                commands.entity(id).insert(Falls::new(*tf, way));
            }
        }
    }
}

/// Moves what was knocked over or aside.
pub(super) fn topple(
    mut commands: Commands,
    sim: Res<Sim>,
    time: Res<Time>,
    mut living: Option<ResMut<crate::fx::Living>>,
    mut trees: Query<(Entity, &mut Falls, &mut Transform), Without<Bent>>,
    mut bushes: Query<(Entity, &mut Bent, &mut Transform), Without<Falls>>,
) {
    let dt = time.delta_secs() * sim.speed as f32;
    if dt == 0.0 {
        return;
    }
    for (id, mut f, mut tf) in &mut trees {
        if f.step(dt)
            && let Some(living) = &mut living
        {
            let way = f.axis.cross(Vec3::Y) * f.upright.scale.y * 3.5;
            living.dust.push((f.upright.translation + way, f.upright.scale.x * 1.6));
        }
        *tf = f.place();
        if f.lain.is_some_and(|s| s >= SINKS) {
            commands.entity(id).despawn();
        }
    }
    for (id, mut b, mut tf) in &mut bushes {
        b.age += dt;
        match b.place() {
            Some(at) => *tf = at,
            None => {
                *tf = b.upright;
                commands.entity(id).remove::<Bent>();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tree falls away from the vehicle, bounces, lies within two seconds and then sinks; the frame
    /// rate makes no difference to speak of.
    #[test]
    fn a_tree_falls_away_and_sinks() {
        let way = pushed(Vec2::ZERO, Vec2::X, 1.5, Vec2::new(2.0, 1.0), false).unwrap();
        let mut ends = Vec::new();
        for fps in [30.0, 144.0] {
            let mut f = Falls::new(Transform::from_xyz(2.0, 0.0, 1.0), way);
            let (mut secs, mut bounced) = (0.0, false);
            while f.lain.is_none() {
                bounced |= f.step(1.0 / fps) | (f.speed < 0.0);
                secs += 1.0 / fps;
                assert!(secs < 3.0, "it never lies");
            }
            let top = f.place().rotation * Vec3::Y;
            assert!(top.y < 0.1 && top.xz().normalize().dot(way) > 0.99 && bounced, "{top}");
            assert_eq!(f.place().translation.y, 0.0);
            f.step(SINKS);
            assert_eq!(f.place().translation.y, -DEEP);
            ends.push(secs);
        }
        assert!((ends[0] - ends[1]).abs() < 0.3, "{ends:?}");
    }

    /// A bush gives way to the side it stands on and comes back up; what is out of reach stays.
    #[test]
    fn a_bush_bends_aside_and_comes_back() {
        let to = |plant: Vec2| pushed(Vec2::ZERO, Vec2::Y, 1.5, plant, true);
        assert!(to(Vec2::new(1.0, 1.0)).unwrap().x > 0.9 && to(Vec2::new(-1.0, 1.0)).unwrap().x < -0.9);
        assert_eq!(to(Vec2::new(4.0, 0.0)), None);
        let at = |age: f32| Bent { upright: Transform::IDENTITY, axis: Vec3::X, age }.place();
        let over = |age: f32| at(age).unwrap().rotation.angle_between(Quat::IDENTITY);
        assert!(over(0.1) > 0.2 && over(0.4) > over(0.1) && over(1.4) < over(0.4));
        assert_eq!(at(BENT.iter().sum::<f32>() + 0.01), None);
    }

    /// Everything that grows can be driven over, stones and stumps can't.
    #[test]
    fn stones_stay() {
        assert_eq!(Plant::of(Prop::new(Kind::Rock)), None);
        assert_eq!(Plant::of(Prop::new(Kind::Stump)), None);
        assert_eq!(Plant::of(Prop::new(Kind::Bush)), Some(Plant { bush: true }));
        assert_eq!(Plant::of(Prop::new(Kind::Palm)), Some(Plant { bush: false }));
    }
}
