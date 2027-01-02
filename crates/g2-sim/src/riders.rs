//! The Combat Cycle's riders (`Def::riders`). It is what its rider makes of it: each has a def of the cycle's
//! with their own weapon, pace and blast, and stays inside as an entity of their own. Whoever gets on throws
//! the one before off. Without a rider it tips over and is gone (`Def::crumbles`), and destroyed it takes
//! them with it.
//!
//! src: Zero Hour's `RiderChangeContain`.

use crate::defs::DefId;
use crate::entity::{Entity, EntityId, Order, PlayerId};
use crate::fire::Shot;
use crate::fixed::Vec2;
use crate::world::{STEALTH_REVEAL_TICKS, World};

impl World {
    /// Whether `e` is one that somebody rides.
    pub fn ridden(&self, e: &Entity) -> bool {
        !self.rules.def(e.def).riders.is_empty()
    }

    /// Whether `e` sits on one.
    pub fn riding(&self, e: &Entity) -> bool {
        e.inside.and_then(|c| self.entity(c)).is_some_and(|c| self.ridden(c))
    }

    /// Who rides `bike`.
    pub fn rider_of(&self, bike: EntityId) -> Option<EntityId> {
        self.entities.iter().find(|e| e.inside == Some(bike)).map(|e| e.id)
    }

    /// `unit` is as experienced as `rank` takes, no more and no less, and keeps its share of health.
    pub(crate) fn set_rank(&mut self, unit: EntityId, rank: u8) {
        let e = self.entities.get(unit).unwrap();
        let old = self.max_hp(e);
        let needed = self.rules.def(e.def).veterancy.map_or(0, |v| match rank {
            0 => 0,
            n => v.experience[n as usize - 1],
        });
        self.entities.get_mut(unit).unwrap().experience = needed;
        self.raise_hp(unit, old);
    }

    /// `rider`, who is inside `bike` by now, rides it: it is what it is with them, and of their rank.
    pub(crate) fn ride(&mut self, rider: EntityId, bike: EntityId) {
        let (r, b) = (self.entities.get(rider).unwrap(), self.entities.get(bike).unwrap());
        let (rank, hidden, d) = (self.rank(r), self.hidden(b), self.rules.def(b.def));
        let (kind, owner) = (self.rules.kind(r.def), b.owner.unwrap());
        let Some(&(_, with)) = d.riders.iter().find(|w| w.0 == kind) else { return };
        let with = self.rules.own(self.player(owner).general, with);
        let hides = |w: &World, def: DefId| w.rules.def(def).stealth_by.is_some_and(|u| w.has(owner, u));
        let (before, now) = (hides(self, b.def), hides(self, with));
        let tick = self.tick();
        let b = self.entities.get_mut(bike).unwrap();
        b.def = with;
        b.scrambled = b.scrambled && !before || now;
        b.ability_at = [0; crate::defs::MAX_ABILITIES];
        b.clip_spent = 0;
        b.order = Order::Idle;
        if hidden {
            b.revealed_until = Some(tick + STEALTH_REVEAL_TICKS);
        }
        self.set_rank(bike, rank);
        self.set_rank(rider, 0);
    }

    /// `riders` have got off `bike`, and have its rank.
    pub(crate) fn got_off(&mut self, riders: &[EntityId], bike: EntityId) {
        let rank = self.rank(self.entities.get(bike).unwrap());
        for &r in riders {
            self.set_rank(r, rank);
        }
        self.set_rank(bike, 0);
    }

    /// `bike` is left for good: nobody's, and about to tip over.
    pub(crate) fn scuttle(&mut self, bike: EntityId) {
        let e = self.entities.get_mut(bike).unwrap();
        (e.owner, e.order, e.vel, e.income_ticks) = (None, Order::Idle, Vec2::ZERO, 0);
        e.steps.clear();
        e.queue.clear();
        e.rally = None;
        e.home = None;
        e.route = Default::default();
    }

    /// What dies as somebody kills whoever rides `bike`: it, while it moves, else only they.
    pub(crate) fn unseated(&self, bike: &Entity) -> EntityId {
        self.rider_of(bike.id).filter(|_| bike.vel == Vec2::ZERO).unwrap_or(bike.id)
    }

    /// Somebody of `player`'s, `by`, shoots the rider off `bike`: it is wrecked under him while it moves, else it
    /// loses him and tips over.
    ///
    /// src: `DAMAGE_KILLPILOT` in Zero Hour's `ActiveBody::attemptDamage`.
    pub(crate) fn unseat(&mut self, bike: EntityId, player: PlayerId, by: EntityId, kind: crate::defs::DamageKind) {
        let hit = self.unseated(self.entities.get(bike).unwrap());
        if hit != bike {
            self.evacuate(bike);
        }
        // It strikes with the next tick's shots.
        let all = self.entities.get(hit).unwrap().hp;
        self.shots.push(Shot::of(kind, by, player, hit, all));
    }

    /// Whatever somebody is to ride has its rider from the first.
    pub(crate) fn seat_riders(&mut self) {
        for id in self.entities.ids() {
            let e = self.entities.get(id).unwrap();
            if let Some(owner) = e.owner.filter(|_| e.hp > 0 && self.ridden(e) && self.rider_of(id).is_none()) {
                self.man(id, owner);
            }
        }
    }
}
