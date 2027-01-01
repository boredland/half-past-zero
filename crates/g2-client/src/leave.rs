//! Vehicles driving out of the building that made them. The rules put a new one down in front of
//! its factory; it is drawn coming out through the door, then along the way it has gone since, until
//! it has caught up with itself. Only the picture: the simulation knows nothing of it.

use std::collections::BTreeMap;

use bevy::prelude::*;
use g2_sim::world::Event;
use g2_sim::{EntityId, TICKS_PER_SECOND, World};

use crate::models::{Motion, Part};
use crate::sim::{Sim, facing, to_world};

/// How much longer catching up takes than driving out at its own speed would, and the shortest and
/// longest it may, seconds.
const HASTE: f32 = 1.3;
const SECS: [f32; 2] = [0.8, 4.0];
/// How far behind the shut door a vehicle's nose is at first.
const BEHIND: f32 = 0.5;

/// Those on their way out, by the vehicle.
#[derive(Default)]
pub struct Exits(BTreeMap<EntityId, Exit>);

struct Exit {
    /// The last tick it stood in the factory.
    since: u32,
    /// Seconds until it has caught up.
    secs: f32,
    /// Where the rules put it, and the way out from there.
    spot: Vec3,
    out: Vec3,
    /// How far it has to go from inside to that spot, and from which part of that way on it turns
    /// from the door's middle toward the spot, which is `aside` of it.
    run: f32,
    turns: f32,
    aside: Vec3,
    /// How high the building's floor is, and where on the way it ends.
    floor: f32,
    ends: f32,
    /// Where it was at each tick since.
    trail: Vec<Vec3>,
}

/// The box round `parts`: its corners.
fn span<'a>(parts: impl Iterator<Item = &'a Part>) -> Option<(Vec3, Vec3)> {
    parts.map(|p| (p.at - p.size / 2.0, p.at + p.size / 2.0)).reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
}

/// From 0 at `a` to 1 at `b`, starting and ending gently.
fn ease(x: f32, a: f32, b: f32) -> f32 {
    let x = ((x - a) / (b - a).max(1e-4)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

impl Exit {
    /// How `unit` comes out of `from`; `None` if it isn't by a door in the front.
    fn of(world: &World, unit: EntityId, from: EntityId) -> Option<Exit> {
        let (e, f) = (world.entity(unit)?, world.entity(from)?);
        let (def, made_by) = (world.rules.def(e.def), world.rules.def(f.def));
        if def.flies() || def.floats || made_by.hangar.is_some() {
            return None;
        }
        let parts = crate::models::parts_for(made_by);
        let (lo, hi) = span(parts.iter().filter(|p| matches!(p.motion, Motion::Door { .. })))?;
        let front = Quat::from_rotation_y(facing(f));
        let spot = to_world(e.pos);
        let local = front.inverse() * (spot - to_world(f.pos));
        if local.z < hi.z {
            return None;
        }
        let nose = span(crate::models::parts_for(def).iter().filter(|p| !p.motion.out_of_sight()))?.1.z;
        let inside = hi.z - nose - BEHIND;
        let run = local.z - inside;
        let edge = made_by.body.map_or(made_by.radius, |b| b[1].max(made_by.radius)).to_f32();
        let speed = def.speed().to_f32() * TICKS_PER_SECOND as f32;
        Some(Exit {
            since: world.tick() - 1,
            secs: (HASTE * run / speed.max(1.0)).clamp(SECS[0], SECS[1]),
            spot,
            out: front * Vec3::Z,
            run,
            // Once its middle is through.
            turns: nose + BEHIND,
            aside: front * Vec3::X * ((lo.x + hi.x) / 2.0 - local.x),
            floor: (lo.y - 0.04).max(0.0),
            ends: edge - inside,
            trail: vec![spot],
        })
    }

    /// The spot `s` along its way: out of the door, then where it went.
    fn at(&self, s: f32, gone: &[Vec3]) -> Vec3 {
        if s <= self.run {
            let level = self.floor * (1.0 - ease(s, self.ends, self.run));
            let aside = self.aside * (1.0 - ease(s, self.turns, self.run));
            return self.spot - self.out * (self.run - s) + aside + Vec3::Y * level;
        }
        let mut left = s - self.run;
        for w in gone.windows(2) {
            let step = w[0].distance(w[1]);
            if left <= step && step > 0.0 {
                return w[0].lerp(w[1], left / step);
            }
            left -= step;
        }
        *gone.last().unwrap_or(&self.spot)
    }

    /// Where it is drawn, above the ground, and the way it faces, `alpha` of the way through the
    /// tick `tick`; it faces `hull` in the rules.
    fn shown(&self, tick: u32, alpha: f32, hull: f32) -> Option<(Vec3, Quat)> {
        let t = (tick.saturating_sub(self.since + 1) as f32 + alpha) / TICKS_PER_SECOND as f32;
        let u = t / self.secs;
        if u >= 1.0 {
            return None;
        }
        let mut gone = self.trail.clone();
        if let [.., a, b] = &mut gone[..] {
            *b = a.lerp(*b, alpha);
        }
        let went: f32 = gone.windows(2).map(|w| w[0].distance(w[1])).sum();
        let s = went + self.run * (1.0 - (1.0 - u).powf(HASTE));
        let ahead = (self.at(s + 0.8, &gone) - self.at((s - 0.8).max(0.0), &gone)).with_y(0.0);
        let ahead = if s < 0.8 || ahead.length() < 0.2 { self.out } else { ahead };
        let way = Quat::from_rotation_y(ahead.x.atan2(ahead.z));
        Some((self.at(s, &gone), way.slerp(Quat::from_rotation_y(hull), ease(u, 0.7, 1.0))))
    }
}

impl Exits {
    /// Takes in what came out in `world`'s last step, and where the others went.
    pub fn observe(&mut self, world: &World) {
        let tick = world.tick();
        self.0.retain(|&id, x| {
            let there = world.entity(id).filter(|e| e.inside.is_none());
            x.trail.extend(there.map(|e| to_world(e.pos)));
            there.is_some() && ((tick - x.since) as f32) < x.secs * TICKS_PER_SECOND as f32 + 1.0
        });
        for e in world.events() {
            if let Event::RolledOut { unit, from } = *e {
                self.0.extend(Exit::of(world, unit, from).map(|x| (unit, x)));
            }
        }
    }
}

/// Where `e` is drawn on its way out of the building that made it, on the ground, and the way it
/// faces (`hull` in the rules, radians), `alpha` of the way through the tick.
pub fn on_the_way(sim: &Sim, e: &g2_sim::Entity, alpha: f32, hull: f32) -> Option<(Vec3, Quat)> {
    let (at, way) = sim.exits.0.get(&e.id)?.shown(sim.world.tick(), alpha, hull)?;
    Some((at.with_y(at.y + sim.level_y(at.x, at.z, sim.world.beneath(e))), way))
}

/// How far from where the rules have it `e` is drawn for that.
pub fn behind(sim: &Sim, e: &g2_sim::Entity) -> Vec3 {
    on_the_way(sim, e, 1.0, 0.0).map_or(Vec3::ZERO, |(at, _)| at - sim.foot(e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use g2_sim::mission::{Difficulty, Force, Goal, Mission, MissionId, Objective, Side};
    use g2_sim::{CommandKind, Faction, PlayerId, PlayerSetup, Rules, Vec2 as Spot};

    const S: u32 = TICKS_PER_SECOND;

    /// A match with one building of `player` 0's, `made_by`, at (100, `y`), with all it needs.
    fn stage(faction: Faction, made_by: &'static str, y: i64) -> (Sim, EntityId) {
        let id = |n: &str| g2_rules::rules().find(n).unwrap_or_else(|| panic!("{n}"));
        let side = |faction| Side { faction, credits: 500_000, ai: None, general: None, builds: None };
        let mission = Mission {
            campaign: g2_sim::mission::Campaign::HalfPastZero,
            key: "test",
            name: "Test",
            map: "Crater Ridge",
            briefing: "",
            sides: Box::leak(Box::new([side(faction), side(Faction::Gla)])),
            forces: Box::leak(Box::new([
                Force::new(0, id(made_by), 100, y),
                Force::new(1, id("GLA Command Center"), 340, 340),
            ])),
            objectives: Box::leak(Box::new([Objective { text: "", goal: Goal::Survive { ticks: 1_000_000 } }])),
            triggers: &[],
        };
        let rules: &'static Rules =
            Box::leak(Box::new(Rules { missions: Box::leak(Box::new([mission])), ..*g2_rules::rules() }));
        let setup = rules.missions[0].setup(g2_rules::crater_ridge(), 1, None);
        let players = Sim::players([faction, Faction::Gla], false).map(|p| PlayerSetup { ai: None, ..p });
        let mut sim = Sim::new(g2_rules::crater_ridge(), None, 1, players);
        sim.world = World::with_mission(&setup, rules, MissionId(0), Difficulty::Normal);
        let from = sim.world.entities().find(|e| e.def == id(made_by)).unwrap().id;
        (sim, from)
    }

    /// Steps until `from` has made a `def`.
    fn make(sim: &mut Sim, from: EntityId, def: g2_sim::DefId) -> Option<EntityId> {
        sim.world.submit(PlayerId(0), CommandKind::Train { producer: from, def });
        for _ in 0..200 * S {
            sim.step();
            for e in sim.world.events() {
                match *e {
                    Event::RolledOut { unit, .. } => return Some(unit),
                    Event::Rejected { .. } => return None,
                    _ => {}
                }
            }
        }
        None
    }

    /// Everything on wheels or tracks starts behind the door, comes out between its posts, moves on
    /// without a jump and ends up where the rules have it, whether it stays there or is sent on.
    #[test]
    fn vehicles_drive_out_of_the_door() {
        let mut seen = 0;
        for (faction, made_by) in [
            (Faction::Eu, "EU Command Center"),
            (Faction::Eu, "EU War Factory"),
            (Faction::Apa, "APA Command Center"),
            (Faction::Apa, "APA War Factory"),
            (Faction::Gla, "GLA War Factory"),
            (Faction::Aoc, "AOC Dugout"),
            (Faction::Aoc, "AOC Garage"),
        ] {
            let rules = g2_rules::rules();
            let b = rules.def(rules.find(made_by).unwrap());
            let doors = crate::models::parts_for(b);
            let (lo, hi) = span(doors.iter().filter(|p| matches!(p.motion, Motion::Door { .. }))).unwrap();
            let mut made = 0;
            for &def in b.produces.iter().filter(|&&d| !rules.def(d).flies()) {
                let d = rules.def(def);
                for sent in [false, true] {
                    let (mut sim, from) = stage(faction, made_by, 60);
                    if sent {
                        let rally = CommandKind::SetRally { producer: from, at: Spot::from_int(40, 40) };
                        sim.world.submit(PlayerId(0), rally);
                    }
                    // What takes a technology this side hasn't got here is of the same kind anyway.
                    let Some(unit) = make(&mut sim, from, def) else { continue };
                    made += 1;
                    let home = to_world(sim.world.entity(from).unwrap().pos);
                    let nose =
                        span(crate::models::parts_for(d).iter().filter(|p| !p.motion.out_of_sight())).unwrap().1.z;
                    let at = |sim: &Sim, alpha: f32| {
                        let e = sim.world.entity(unit).unwrap();
                        on_the_way(sim, e, alpha, facing(e)).map(|(at, way)| (at - home, way))
                    };
                    let (first, way) = at(&sim, 0.0).unwrap_or_else(|| panic!("{} just appears", d.name));
                    assert!(first.z + nose < hi.z, "{} starts before the door: {first}", d.name);
                    assert!((first.x - (lo.x + hi.x) / 2.0).abs() < 0.1 && way.angle_between(Quat::IDENTITY) < 0.01);
                    let mut last = first;
                    let (mut ticks, mut out) = (0, false);
                    while let Some((now, _)) = at(&sim, 1.0) {
                        let step = (now - last).with_y(0.0).length() * S as f32;
                        let speed = d.speed().to_f32() * S as f32;
                        assert!(step < speed * 3.2 + 3.0, "{} jumps {step} a second", d.name);
                        // Sent behind the factory, it goes round it once it is out.
                        out |= now.z > b.radius.to_f32();
                        assert!(out || now.z >= last.z - 0.01, "{} backs in", d.name);
                        if !out && now.z < hi.z {
                            assert!(now.x > lo.x && now.x < hi.x, "{} goes through the wall at {now}", d.name);
                        }
                        last = now;
                        ticks += 1;
                        assert!(ticks < 5 * S, "{} never arrives", d.name);
                        sim.step();
                    }
                    let e = sim.world.entity(unit).unwrap();
                    let off = (to_world(e.pos) - home - last).with_y(0.0).length();
                    assert!(off < 1.0, "{} is {off} from where it is", d.name);
                    assert_eq!(behind(&sim, e), Vec3::ZERO);
                    assert!(sim.exits.0.is_empty() || ticks > 0);
                    assert!(!sent || e.vel != Spot::ZERO, "{} drives on", d.name);
                }
            }
            assert!(made >= 2, "{made_by}: {made}");
            seen += made;
        }
        assert!(seen >= 40, "{seen}");
    }

    /// A factory nobody turned does on either half of the map.
    #[test]
    fn they_use_the_door_wherever_it_stands() {
        for y in [60, 200, 340] {
            let (mut sim, from) = stage(Faction::Gla, "GLA War Factory", y);
            let unit = make(&mut sim, from, g2_rules::rules().find("GLA Technical").unwrap()).unwrap();
            assert!(sim.exits.0.contains_key(&unit), "{y}");
        }
    }

    /// It is all in the picture: the rules have it before the building from the first.
    #[test]
    fn the_rules_know_nothing_of_it() {
        let (mut sim, from) = stage(Faction::Eu, "EU War Factory", 60);
        let (mut plain, _) = stage(Faction::Eu, "EU War Factory", 60);
        let def = g2_rules::ids::EU_AEGIS;
        plain.world.submit(PlayerId(0), CommandKind::Train { producer: from, def });
        let unit = make(&mut sim, from, def).unwrap();
        for _ in 0..S {
            sim.step();
        }
        while plain.world.tick() < sim.world.tick() {
            plain.world.step();
        }
        assert_eq!(sim.world.state_hash(), plain.world.state_hash());
        let e = sim.world.entity(unit).unwrap();
        assert!(crate::view::drawn_at(&sim, e).distance(sim.to_world(e.pos)) > 2.0);
    }
}
