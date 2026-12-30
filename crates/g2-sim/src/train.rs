//! Trains on an imported map's railway. They go round for the whole match and nothing holds them
//! up: what the engine meets is dead, wagons shove vehicles aside and let men through, and most
//! buildings put up on the line are knocked down.
//!
//! src: Zero Hour's `RailroadBehavior` (`onCollide`, `update`) and the `TrainEngine` objects of
//! `CivilianUnit.ini`. Left out: blowing a train up. A demo trap on the line is knocked down like
//! the rest.
//!
//! A line that ends (the original campaigns have one) is not gone round: its train stands where the
//! map puts it until a mission sends it on to the next of its stations (`World::send_train`).

use crate::defs::BuildingRole;
use crate::entity::EntityId;
use crate::fixed::{Fx, Vec2};
use crate::world::{Event, World};

/// A point of a railway line, which runs straight from each to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub at: Vec2,
    /// How far along the line it is.
    pub along: Fx,
    /// Whether the stretch from here to the next point is in a tunnel.
    pub under: bool,
}

/// A line, and the train on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrainDef {
    /// The last point lies on the first, a round later, unless it is `open`.
    pub line: Vec<Point>,
    /// Half the length of each car, the engine first.
    pub cars: Vec<Fx>,
    /// Whether the line ends. Its train stands with its tail at the beginning.
    pub open: bool,
    /// How far along an open line its stations are, where the front of the train stops.
    pub stations: Vec<Fx>,
}

/// Half the width of a car (`GeometryMinorRadius = 10`).
const HALF_WIDTH: Fx = Fx::from_ratio(10, 6);
/// `SpeedMax = 5`, the push `update` starts it with, and `Acceleration = 1.03`, a tick.
const TOP_SPEED: Fx = Fx::from_ratio(5, 6);
const PUSH: Fx = Fx::from_ratio(2, 600);
const GAIN: Fx = Fx::from_ratio(103, 100);
/// `KillSpeedMin = 1`.
const KILLS_FROM: Fx = Fx::from_ratio(1, 6);
/// How it brakes for a station: a tick takes it this share of the way left, and at least that far. Ours.
const BRAKES: Fx = Fx::from_ratio(1, 40);
const CREEP: Fx = Fx::from_ratio(1, 30);

/// Where a train is: how far along its line its front is, and how far it goes in a tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Train {
    pub along: Fx,
    pub speed: Fx,
    /// On an open line: where it stops next, or stands.
    pub stop: Option<Fx>,
}

/// Where a car is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Car {
    /// Its two ends, which are on the line; between them it cuts the corner.
    pub front: Vec2,
    pub back: Vec2,
    pub half: Fx,
    /// Whether its middle is in a tunnel.
    pub under: bool,
}

impl Car {
    pub fn middle(&self) -> Vec2 {
        (self.front + self.back).scale(Fx::from_ratio(1, 2))
    }
}

impl TrainDef {
    /// The train as the match begins.
    pub fn start(&self) -> Train {
        if !self.open {
            return Train::default();
        }
        let along = self.cars.iter().fold(Fx::ZERO, |l, &half| l + half + half);
        Train { along, speed: Fx::ZERO, stop: Some(along) }
    }

    pub fn length(&self) -> Fx {
        self.line.last().map_or(Fx::ZERO, |p| p.along)
    }

    /// The point `along` the line, however many rounds that is, and whether it is in a tunnel.
    pub fn at(&self, along: Fx) -> (Vec2, bool) {
        let along = if self.open {
            along.max(Fx::ZERO).min(self.length())
        } else {
            Fx(along.0.rem_euclid(self.length().0.max(1)))
        };
        let k = self.line.partition_point(|p| p.along <= along).clamp(1, self.line.len() - 1);
        let (a, b) = (self.line[k - 1], self.line[k]);
        let part = (along - a.along) / (b.along - a.along).max(Fx(1));
        (a.at + (b.at - a.at).scale(part), a.under)
    }

    /// The cars of a train whose front is `along` the line, the engine first.
    pub fn cars_at(&self, along: Fx) -> impl Iterator<Item = Car> + '_ {
        let mut front = along;
        self.cars.iter().map(move |&half| {
            let (ahead, middle, behind) = (front, front - half, front - half - half);
            front = behind;
            Car { front: self.at(ahead).0, back: self.at(behind).0, half, under: self.at(middle).1 }
        })
    }
}

impl World {
    /// The trains, in the order of `MapDef::trains`.
    pub fn trains(&self) -> &[Train] {
        &self.trains
    }

    /// Whether a train would hit a `def` built at `pos`. Anyone may build there, as in Zero Hour; the
    /// AI knows better.
    pub(crate) fn on_railway(&self, def: crate::defs::DefId, pos: Vec2) -> bool {
        let near = self.rules.def(def).radius * Fx::from_ratio(3, 2) + HALF_WIDTH;
        self.map.trains.iter().flat_map(|t| t.line.windows(2)).any(|w| {
            let (to, off) = (w[1].at - w[0].at, pos - w[0].at);
            let part = (off.x * to.x + off.y * to.y) / to.length_sq().max(Fx(1));
            let foot = w[0].at + to.scale(part.max(Fx::ZERO).min(Fx::ONE));
            !w[0].under && pos.distance(foot) < near
        })
    }

    /// Sends train `k` on to `station` of its open line.
    pub(crate) fn send_train(&mut self, k: usize, station: usize) {
        let at = self.map.trains[k].stations[station];
        self.trains[k].stop = Some(at);
    }

    /// Whether train `k` stands at `station` of its line.
    pub fn at_station(&self, k: usize, station: usize) -> bool {
        self.trains[k].along == self.map.trains[k].stations[station]
    }

    /// Moves the trains on, and deals with what is in their way.
    pub(crate) fn step_trains(&mut self) {
        self.roll_trains();
        for k in 0..self.trains.len() {
            let t = self.trains[k];
            let cars: Vec<Car> = self.map.trains[k].cars_at(t.along).collect();
            for (i, car) in cars.into_iter().enumerate() {
                // What is in a tunnel meets nothing on the hill above it.
                if !car.under {
                    self.meet(&car, i == 0 && t.speed >= KILLS_FROM);
                }
            }
        }
    }

    /// Moves the trains a tick on, and nothing else.
    pub fn roll_trains(&mut self) {
        for (t, def) in self.trains.iter_mut().zip(&self.map.trains) {
            if let Some(stop) = t.stop {
                let left = (stop - t.along).max(Fx::ZERO);
                t.speed = ((t.speed + PUSH) * GAIN).min(TOP_SPEED).min(left * BRAKES + CREEP).min(left);
                t.along += t.speed;
                continue;
            }
            t.speed = ((t.speed + PUSH) * GAIN).min(TOP_SPEED);
            t.along = Fx((t.along + t.speed).0.rem_euclid(def.length().0.max(1)));
        }
    }

    /// `car` hits what it is on top of; `kills`: it is an engine at speed.
    fn meet(&mut self, car: &Car, kills: bool) {
        let to = car.front - car.back;
        let length = to.length();
        if length == Fx::ZERO {
            return;
        }
        let (middle, ahead) = (car.middle(), to.scale(Fx::ONE / length));
        let mut dead: Vec<EntityId> = Vec::new();
        let mut aside: Vec<(EntityId, Vec2)> = Vec::new();
        for e in self.entities.iter().filter(|e| e.hp > 0 && e.inside.is_none()) {
            let d = self.rules.def(e.def);
            // The ramps at a wagon's door stand clear of it (`mission::Action::Ramps`).
            if d.flies() || d.is_unit() && d.speed() == Fx::ZERO {
                continue;
            }
            let half = self.walls(e);
            // Its corner is at most one and a half times its longer half away.
            let near = car.half + (half[0].max(half[1])) * Fx::from_ratio(3, 2) + HALF_WIDTH;
            let off = e.pos - middle;
            if off.x.abs() > near || off.y.abs() > near {
                continue;
            }
            let mut hull = self.hull_at(e, middle);
            hull.fit([HALF_WIDTH, car.half], ahead);
            let Some(out) = hull.overlap(&self.hull_at(e, e.pos)) else { continue };
            if d.is_unit() {
                if kills {
                    dead.push(e.id);
                } else if d.armour != crate::defs::Armour::Infantry {
                    aside.push((e.id, out.scale(Fx::from_ratio(1, 4))));
                }
            } else if e.owner.is_some()
                && !matches!(
                    d.role(),
                    None | Some(BuildingRole::SupplyCenter | BuildingRole::Civilian | BuildingRole::Tech(_))
                )
            {
                dead.push(e.id);
            }
        }
        for (id, by) in aside {
            let from = self.entities.get(id).unwrap().pos;
            let to = self.map.clamp(from + by);
            if !self.nav_blocked_at(to) || self.nav_blocked_at(from) {
                self.entities.get_mut(id).unwrap().pos = to;
            }
        }
        for id in dead {
            let tick = self.tick;
            let e = self.entities.get_mut(id).unwrap();
            e.hp = 0;
            e.last_hit = Some(tick);
            let (at, def, victim) = (e.pos, e.def, e.owner);
            if let Some(o) = victim {
                let s = &mut self.stats[o.0 as usize];
                if self.rules.def(def).is_unit() { s.units_lost += 1 } else { s.buildings_lost += 1 }
            }
            self.events.push(Event::HitByTrain { target: id, def, at, victim });
        }
    }
}
