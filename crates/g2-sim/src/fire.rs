//! What goes on after the shot: poison that works on in a soldier, vehicles and buildings that catch
//! fire, ground that burns, and the firestorms of shells that fall together. And who is in a house
//! that is emptied, burns down or falls.
//!
//! src: Zero Hour's `PoisonedBehavior`, `FlammableUpdate`, `FireWeaponUpdate`, `HistoricBonus` and
//! `FirestormDynamicGeometryInfoUpdate`; `DumbProjectileBehavior`, `GarrisonContain` and `OpenContain`
//! for the houses. There nobody gets anything for whom poison or fire kills later on; that is an
//! oversight TheSuperHackers have since mended, and here it is the kill of whoever it came from.

use crate::defs::{AbilityKind, Armour, BuildingRole, DamageKind, HP_SCALE, Residue, Storm, Weapon, resisted};
use crate::entity::{Entity, EntityId, PlayerId, Route};
use crate::fixed::{Angle, Fx, Vec2};
use crate::world::{Cloud, Event, POWER_SOURCE, SLACK, TICKS_PER_SECOND, World};

/// How often poison takes its toll, and how long after the last touch.
pub(crate) const SICK_EVERY: u32 = TICKS_PER_SECOND / 10;
const SICK_FOR: u32 = 3 * TICKS_PER_SECOND;
/// How much has to be burnt off a thing before it catches fire, and how long it may be left alone
/// before that starts anew.
const CATCHES: i32 = 20 * HP_SCALE;
const COOLS: u32 = 2 * TICKS_PER_SECOND;
/// How often it burns off some more (`Def::burns`), and how long.
const BURNS_EVERY: u32 = TICKS_PER_SECOND / 2;
const BURNS_FOR: u32 = 5 * TICKS_PER_SECOND;
/// How many times as fast as it otherwise turns a turret swings while it lays a wall of fire.
const SWINGS: i64 = 2;
/// A house with no more of its hit points than this, in percent, holds nobody.
const UNSAFE: i64 = 35;

/// Harm dealt this tick (`World::resolve_shots`). A shell's gun may be gone by the time it lands, so
/// whose it was comes with it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shot {
    pub shooter: EntityId,
    pub by: PlayerId,
    pub target: EntityId,
    pub damage: i32,
    pub kind: DamageKind,
    /// Not aimed at it, or fired on an earlier tick.
    pub splash: bool,
    /// Poison or fire at work, not a hit.
    pub after: bool,
    /// At this man of the building's (`Def::crew`).
    pub man: Option<u8>,
}

impl Shot {
    pub fn of(kind: DamageKind, shooter: EntityId, by: PlayerId, target: EntityId, damage: i32) -> Shot {
        Shot { shooter, by, target, damage, kind, splash: false, after: false, man: None }
    }

    pub fn spread(kind: DamageKind, shooter: EntityId, by: PlayerId, target: EntityId, damage: i32) -> Shot {
        Shot { splash: true, ..Shot::of(kind, shooter, by, target, damage) }
    }
}

/// Poison that goes on working in a soldier. Part of the state hash.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sick {
    /// What the last touch took, and takes again each time.
    pub damage: i32,
    pub next: u32,
    pub until: u32,
    pub by: EntityId,
    pub owner: PlayerId,
}

impl Sick {
    /// Of one whom `shot` has touched, and who may have been sick before.
    pub(crate) fn new(before: Option<Sick>, shot: &Shot, tick: u32) -> Sick {
        let soon = tick + SICK_EVERY;
        let next = before.map_or(soon, |s| s.next.min(soon));
        Sick { damage: shot.damage, next, until: tick + SICK_FOR, by: shot.shooter, owner: shot.by }
    }
}

/// How close to burning a vehicle or a building is, or since when it burns. Part of the state hash.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Fire {
    /// What flames took off it lately, and when they last did.
    pub taken: i32,
    pub last: u32,
    pub since: Option<u32>,
    pub by: EntityId,
    pub owner: PlayerId,
}

/// A shot of a weapon with a `Storm` came down here. Part of the state hash.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Ember {
    pub at: Vec2,
    pub tick: u32,
    pub storm: Storm,
}

impl Entity {
    /// Whether it is on fire.
    pub fn burning(&self) -> bool {
        self.fire.is_some_and(|f| f.since.is_some())
    }
}

impl Cloud {
    pub(crate) fn of(r: Residue, owner: PlayerId, at: Vec2, tick: u32) -> Cloud {
        Cloud {
            owner,
            at,
            radius: r.radius,
            damage: r.damage,
            kind: r.kind,
            every: r.every,
            swells: r.swells,
            drift: Vec2::ZERO,
            from: tick + r.delay,
            until: tick + r.ticks,
        }
    }

    /// How far it reaches at `tick`.
    pub fn reach(&self, tick: u32) -> Fx {
        if self.swells == 0 {
            return self.radius;
        }
        let t = tick.saturating_sub(self.from);
        let t = if t > self.swells { (2 * self.swells).saturating_sub(t) } else { t };
        Fx(self.radius.0 * t as i64 / self.swells as i64)
    }
}

impl World {
    /// A shot of `owner`'s came down at `at` and leaves `residue`, and a storm where it is the last of enough.
    pub(crate) fn leave(&mut self, owner: PlayerId, at: Vec2, residue: Option<Residue>, storm: Option<Storm>) {
        let tick = self.tick();
        self.clouds.extend(residue.map(|r| Cloud::of(r, owner, at, tick)));
        let Some(storm) = storm else { return };
        self.embers.retain(|e| e.tick + e.storm.ticks >= tick);
        let near = |e: &Ember| e.storm == storm && e.at.distance(at) <= storm.within;
        if self.embers.iter().filter(|e| near(e)).count() as u32 + 1 >= storm.count {
            self.embers.retain(|e| !near(e));
            self.clouds.push(Cloud::of(storm.cloud, owner, at, tick));
        } else {
            self.embers.push(Ember { at, tick, storm });
        }
    }

    /// Each active cloud harms every ground unit and building in its reach whenever its time comes
    /// (aircraft and units inside something are untouched, as with shells). Clouds past their end are
    /// dropped.
    pub(crate) fn step_clouds(&mut self) {
        let tick = self.tick();
        self.clouds.retain(|c| c.until > tick);
        for c in self.clouds.iter_mut().filter(|c| c.from < tick) {
            c.at = c.at + c.drift;
        }
        for c in self.clouds.iter().filter(|c| c.from <= tick && (tick - c.from).is_multiple_of(c.every)) {
            let reach = c.reach(tick);
            for e in self.entities.iter() {
                if !self.hurts(e) || e.inside.is_some() {
                    continue;
                }
                let d = self.rules.def(e.def);
                if self.aloft(e) || e.pos.distance(c.at) - d.radius > reach {
                    continue;
                }
                let damage = resisted(c.damage, c.kind, self.resists_of(e));
                let shot = Shot::spread(c.kind, POWER_SOURCE, c.owner, e.id, damage);
                self.shots.extend(self.at_men(e, c.at, |gap| (gap <= reach).then_some(c.damage), shot));
                if damage > 0 {
                    // The cloud itself is who the nearest man is near to.
                    let man = d.crew.filter(|w| w.passes.contains(&c.kind)).and_then(|_| self.nearest_man(e, c.at));
                    self.shots.push(Shot { man, ..shot });
                }
            }
        }
    }

    /// One tick of unit `id` laying a wall of fire about `aim` (`AbilityKind::Wall`): it drives to
    /// within reach, brings its turret round and then fires `w` without end, swinging by `sweep` steps of
    /// `Angle` to either side. The flames land as far off as `aim` is and creep on outward by `creeps`.
    ///
    /// src: Zero Hour's `DragonTankFireWallWeapon` and `FireWallSegment`.
    pub(crate) fn spray(
        &mut self,
        id: EntityId,
        slot: u8,
        aim: Vec2,
        w: Weapon,
        [sweep, creeps]: [i64; 2],
        speed: Fx,
    ) -> Vec2 {
        let tick = self.tick();
        let e = self.entities.get(id).unwrap();
        let (pos, owner, def, since) = (e.pos, e.owner.unwrap(), e.def, e.busy_until);
        let w = self.unit_weapon(e, w);
        let d = self.rules.def(def);
        let reach = w.range + d.radius;
        if aim.distance(pos) > reach {
            self.entities.get_mut(id).unwrap().busy_until = 0;
            // Just inside reach, so separation can't push it back out.
            return self.approach(id, aim, reach - SLACK, speed).0;
        }
        if self.spot_blocked(pos, aim) {
            self.entities.get_mut(id).unwrap().busy_until = 0;
            return self.approach(id, aim, d.radius, speed).0;
        }
        self.entities.get_mut(id).unwrap().route = Route::default();
        if since == 0 {
            if self.lay(id, aim) {
                self.entities.get_mut(id).unwrap().busy_until = tick;
                self.events.push(Event::AbilityUsed { player: owner, unit: id, def, slot, at: aim });
            }
            return pos;
        }
        let e = self.entities.get_mut(id).unwrap();
        if let Some(t) = d.turret {
            // Out to one side, back through the middle to the other, and round again.
            let swing = t.rate.0 as i64 * SWINGS;
            let gone = (tick - since) as i64 * swing % (4 * sweep).max(1);
            let off = if gone <= sweep {
                gone
            } else if gone <= 3 * sweep {
                2 * sweep - gone
            } else {
                gone - 4 * sweep
            };
            let want = (aim - pos).bearing().minus(e.hull).plus(Angle(off as i16 as u16));
            e.turret = e.turret.toward(want, Angle(swing as u16));
            e.laid = tick;
        }
        if e.cooldown > 0 {
            return pos;
        }
        e.cooldown = e.shot(w, tick);
        let ahead = e.hull.plus(e.turret).ahead();
        // Not under its own tracks.
        let far = aim.distance(pos).max(d.radius + Fx::ONE);
        let at = self.map.clamp(pos + ahead.scale(far));
        self.events.push(Event::Sprayed { shooter: id, from: pos, at });
        self.strike(id, owner, def, None, Weapon { residue: None, ..w }, at, None, false);
        let drift = ahead.scale(Fx(creeps));
        self.clouds.extend(w.residue.map(|r| Cloud { drift, ..Cloud::of(r, owner, at, tick) }));
        pos
    }

    /// One tick of unit `id` poisoning the ground at `aim` (`AbilityKind::Taint`): it drives to within reach
    /// of it and fires `w` there without end.
    ///
    /// src: Zero Hour's `ToxinTruckSprayer`.
    pub(crate) fn soak(&mut self, id: EntityId, slot: u8, aim: Vec2, w: Weapon, speed: Fx) -> Vec2 {
        let tick = self.tick();
        let e = self.entities.get(id).unwrap();
        let (pos, owner, def) = (e.pos, e.owner.unwrap(), e.def);
        let w = self.unit_weapon(e, w);
        let d = self.rules.def(def);
        if aim.distance(pos) > w.range + d.radius {
            return self.approach(id, aim, w.range + d.radius - SLACK, speed).0;
        }
        let e = self.entities.get_mut(id).unwrap();
        e.route = Route::default();
        if e.soaking.is_none() {
            self.events.push(Event::AbilityUsed { player: owner, unit: id, def, slot, at: aim });
        }
        let e = self.entities.get_mut(id).unwrap();
        let (since, shots, _) = e.soaking.unwrap_or((tick, 0, tick));
        let fires = e.cooldown == 0;
        e.soaking = Some((since, shots + fires as u32, tick));
        if fires {
            e.cooldown = e.shot(w, tick);
            self.events.push(Event::Sprayed { shooter: id, from: pos, at: aim });
            self.strike(id, owner, def, None, Weapon { residue: None, ..w }, aim, None, false);
        }
        pos
    }

    /// Where somebody has just left off poisoning the ground (`soak`) it stays poisoned, if they were at it for
    /// more than a moment.
    ///
    /// src: Zero Hour's `FireOCLAfterWeaponCooldownUpdate`, `MinShotsToCreateOCL = 4`.
    pub(crate) fn let_soak(&mut self) {
        const SHOTS: u32 = 4;
        let tick = self.tick();
        for id in self.entities.ids() {
            let e = self.entities.get(id).unwrap();
            let Some((since, shots, last)) = e.soaking.filter(|s| s.2 < tick) else { continue };
            let taint = self.rules.def(e.def).abilities.iter().find_map(|a| match a.kind {
                AbilityKind::Taint { weapon, stays, most } => Some((*weapon, stays, most)),
                _ => None,
            });
            if let (Some((w, stays, most)), Some(owner)) = (taint, e.owner)
                && let Some(residue) = self.unit_weapon(e, w).residue.filter(|_| shots >= SHOTS && e.hp > 0)
            {
                let ticks = ((last - since) * stays).min(most);
                self.clouds.push(Cloud::of(Residue { ticks, ..residue }, owner, e.pos, tick));
            }
            self.entities.get_mut(id).unwrap().soaking = None;
        }
    }

    /// The poisoned and what burns lose some more.
    pub(crate) fn smoulder(&mut self) {
        let tick = self.tick();
        for id in self.entities.ids() {
            let e = self.entities.get(id).unwrap();
            if e.hp <= 0 {
                continue;
            }
            if let Some(mut s) = e.sick {
                if tick >= s.next {
                    self.shots
                        .push(Shot { after: true, ..Shot::spread(DamageKind::Poison, s.by, s.owner, id, s.damage) });
                    s.next = tick + SICK_EVERY;
                }
                self.entities.get_mut(id).unwrap().sick = (tick < s.until).then_some(s);
            }
            let e = self.entities.get(id).unwrap();
            let Some(mut f) = e.fire else { continue };
            if let Some(since) = f.since {
                let burnt = tick - since;
                if burnt > 0 && burnt.is_multiple_of(BURNS_EVERY) {
                    let damage = resisted(self.rules.def(e.def).burns, DamageKind::Flame, self.resists_of(e));
                    if damage > 0 {
                        let shot = Shot::spread(DamageKind::Flame, f.by, f.owner, id, damage);
                        self.shots.push(Shot { after: true, ..shot });
                    }
                }
                f.since = (burnt < BURNS_FOR).then_some(since);
            }
            let over = f.since.is_none() && tick > f.last + COOLS;
            self.entities.get_mut(id).unwrap().fire = (!over).then_some(f);
        }
    }

    /// `shot` has just taken its damage off its target, which stands: poison stays in a soldier, and
    /// what isn't one may catch fire.
    pub(crate) fn linger(&mut self, shot: &Shot) {
        let tick = self.tick();
        let Some(e) = self.entities.get(shot.target).filter(|e| e.hp > 0 && shot.damage > 0) else { return };
        let d = self.rules.def(e.def);
        let soldier = d.is_unit() && d.armour == Armour::Infantry;
        let (sick, fire, burns) = (e.sick, e.fire, d.burns > 0);
        let e = self.entities.get_mut(shot.target).unwrap();
        match shot.kind {
            DamageKind::Poison if soldier && !shot.after => {
                e.sick = Some(Sick::new(sick, shot, tick));
            }
            DamageKind::Flame | DamageKind::ParticleBeam if burns && !soldier => {
                let fresh = Fire { taken: 0, last: tick, since: None, by: shot.shooter, owner: shot.by };
                let mut f = fire.filter(|f| f.since.is_some() || tick <= f.last + COOLS).unwrap_or(fresh);
                f.last = tick;
                // What burns off it by itself doesn't set it alight anew.
                if f.since.is_none() && !shot.after {
                    f.taken = f.taken.saturating_add(shot.damage);
                    (f.by, f.owner) = (shot.shooter, shot.by);
                    f.since = (f.taken >= CATCHES).then_some(tick);
                }
                e.fire = Some(f);
            }
            _ => {}
        }
    }

    /// Up to `most` of those who hold `house` are killed by a shot of `shooter`'s, if anybody does.
    pub(crate) fn clear_out(&mut self, shooter: EntityId, owner: PlayerId, house: Option<EntityId>, most: u32) -> bool {
        let Some(house) = house.filter(|&h| self.holed_up(h).is_some()) else { return false };
        for man in self.occupants(house).into_iter().take(most as usize) {
            let all = self.entities.get(man).unwrap().hp;
            self.shots.push(Shot::spread(DamageKind::Stun, shooter, owner, man, all));
        }
        true
    }

    /// The held building at `at`, if one stands there.
    pub(crate) fn house_at(&self, at: Vec2) -> Option<EntityId> {
        let there = |e: &&Entity| e.hp > 0 && e.pos.distance(at) <= self.girth(e, at);
        self.entities.iter().filter(there).map(|e| e.id).find(|&e| self.holed_up(e).is_some())
    }

    /// Whether nobody stays in `e` because it is about to come down: a house, not a bunker.
    pub(crate) fn rickety(&self, e: &Entity) -> bool {
        self.rules.def(e.def).role() == Some(BuildingRole::Civilian)
            && e.hp as i64 * 100 <= self.max_hp(e) as i64 * UNSAFE
    }

    /// Whoever is in a house that has become unsafe comes out.
    pub(crate) fn quit_houses(&mut self) {
        for id in self.entities.ids() {
            let e = self.entities.get(id).unwrap();
            if e.owner.is_some() && e.hp > 0 && self.rickety(e) {
                self.evacuate(id);
            }
        }
    }
}
