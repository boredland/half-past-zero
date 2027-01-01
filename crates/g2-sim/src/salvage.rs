//! What the GLA makes of wrecks: a vehicle one of theirs destroys leaves a crate, and whoever of
//! theirs gets to it first puts it to use (`Def::salvage`), learns from it, or sells it.
//!
//! src: Zero Hour's `SalvageCrateData` and `SalvageCrateCollide`, and `CreateCrateDie` for who
//! leaves one.

use crate::defs::{Armour, Faction, Gear};
use crate::entity::{Entity, EntityId, Order, PlayerId};
use crate::fixed::{Fx, Vec2};
use crate::nav::Spot;
use crate::rng::Pcg32;
use crate::world::{Event, TICKS_PER_SECOND, World};

/// Half as wide as a crate is.
const HALF: Fx = Fx::from_int(3);
/// How long it lies there, in seconds.
const LIES: [u32; 2] = [30, 35];
/// How often, in percent, one who can't fit it to anything rises a rank by it.
const LEARNS: u32 = 25;
/// What it is worth to anybody else.
const WORTH: [i64; 2] = [25, 75];

/// Part of the state hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Crate {
    pub at: Vec2,
    /// It lies under the bridge there (`nav::Spot`).
    pub under: bool,
    pub until: u32,
    /// The computer player's unit whose doing it was, until it has gone for it.
    pub by: Option<EntityId>,
}

/// What came of a crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Find {
    /// A better gun or thicker plates: the level reached.
    Gear(u8),
    Rank,
    Credits(i64),
}

impl World {
    pub fn crates(&self) -> &[Crate] {
        &self.crates
    }

    /// Whether `player` sees crates and may take them.
    pub fn salvages(&self, player: PlayerId) -> bool {
        self.player(player).faction == Faction::Gla
    }

    /// What `e` has made of crates so far.
    pub fn gear_of(&self, e: &Entity) -> Option<&'static Gear> {
        self.rules.def(e.def).salvage.get(e.gear.checked_sub(1)? as usize)
    }

    /// `e` is one of those who pick crates up: any man or vehicle of the GLA's, for the GLA.
    fn salvager(&self, e: &Entity) -> bool {
        let d = self.rules.def(e.def);
        e.owner.is_some_and(|o| self.salvages(o))
            && d.faction == Some(Faction::Gla)
            && d.is_unit()
            && !d.flies()
            && !e.bound
            && e.sent.is_none()
    }

    /// `shooter`, of `by`'s, has destroyed an enemy `def` at `at`.
    pub(crate) fn leave_crate(&mut self, shooter: EntityId, by: PlayerId, def: crate::defs::DefId, at: Spot) {
        let d = self.rules.def(def);
        // A bus leaves its crate once its wreck goes too.
        let wreck = self.rules.defs.iter().any(|b| b.wreck == Some(def));
        let vehicle = d.is_unit() && d.armour != Armour::Infantry && !d.flies() && !d.floats && d.wreck.is_none();
        // The men of a rocket site count, though it is the site that fires here.
        let takes = |e: &Entity| {
            self.salvager(e) || self.salvages(by) && self.rules.def(e.def).crew.is_some() && e.owner == Some(by)
        };
        let Some(e) = self.entities.get(shooter).filter(|e| (vehicle || wreck) && takes(e)) else { return };
        let fetches = self.is_ai(by) && self.rules.def(e.def).is_unit();
        let mut rng = Pcg32::new((self.tick as u64) << 32 | shooter.index as u64, 0x63_7261_7465);
        let lies = LIES[0] * TICKS_PER_SECOND + rng.below((LIES[1] - LIES[0]) * TICKS_PER_SECOND + 1);
        self.crates.push(Crate { at: at.at, under: at.under, until: self.tick + lies, by: fetches.then_some(shooter) });
    }

    /// Crates go to whoever is nearest of those who touch them, or when their time is up. A
    /// computer player's unit fetches the one it made once it has nothing else to do.
    pub(crate) fn update_crates(&mut self) {
        if self.crates.is_empty() {
            return;
        }
        let mut left = core::mem::take(&mut self.crates);
        left.retain_mut(|c| {
            let near = self
                .entities
                .iter()
                .filter(|e| e.hp > 0 && e.inside.is_none() && self.salvager(e))
                .map(|e| (self.off(e, Spot { at: c.at, under: c.under }) - self.rules.def(e.def).radius, e.id))
                .filter(|n| n.0 <= HALF)
                .min();
            if let Some((_, unit)) = near {
                self.salvage(unit, c.at);
                return false;
            }
            if let Some(by) = c.by {
                match self.entities.get(by).filter(|e| e.hp > 0) {
                    None => c.by = None,
                    Some(e) if e.order == Order::Idle && e.inside.is_none() => {
                        c.by = None;
                        let pace = self.speed_of(e);
                        self.entities.get_mut(by).unwrap().order = Order::Move { target: c.at, under: c.under, pace };
                    }
                    _ => {}
                }
            }
            self.tick < c.until
        });
        self.crates = left;
    }

    fn salvage(&mut self, unit: EntityId, at: Vec2) {
        let e = self.entities.get(unit).unwrap();
        let (player, d, rank) = (e.owner.unwrap(), self.rules.def(e.def), self.rank(e) as usize);
        let mut rng = Pcg32::new((self.tick as u64) << 32 | unit.index as u64, unit.generation as u64);
        let next = d.veterancy.and_then(|v| v.experience.get(rank).copied());
        let found = if (e.gear as usize) < d.salvage.len() {
            let e = self.entities.get_mut(unit).unwrap();
            e.gear += 1;
            // The new gun is loaded.
            e.clip_spent = 0;
            Find::Gear(e.gear)
        } else if let Some(needed) = next.filter(|_| rng.below(100) < LEARNS) {
            let old = self.max_hp(e);
            self.entities.get_mut(unit).unwrap().experience = needed;
            self.raise_hp(unit, old);
            self.events.push(Event::Promoted { player, unit, rank: rank as u8 + 1, at });
            Find::Rank
        } else {
            let credits = WORTH[0] + rng.below((WORTH[1] - WORTH[0]) as u32 + 1) as i64;
            self.players[player.0 as usize].credits += credits;
            self.stats[player.0 as usize].earned += credits;
            Find::Credits(credits)
        };
        self.events.push(Event::Salvaged { player, unit, at, found });
    }
}
