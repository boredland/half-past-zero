//! Who lives when something is destroyed: the pilot of a vehicle or plane that had a rank, and those
//! who run out of a building.
//!
//! src: Zero Hour's `EjectPilotDie` (`VeterancyLevels = ALL -REGULAR`, `DeathTypes = ALL -CRUSHED
//! -SPLATTED`) and the `OCL_...Survivors` of America's buildings.

use crate::defs::{Cargo, DefId, StatusEffect, StatusKind};
use crate::entity::{EntityId, PlayerId};
use crate::nav::Spot;
use crate::outfit::PARACHUTE;
use crate::powers::PendingDrop;
use crate::world::{Event, TICKS_PER_SECOND, World, around};

/// A `PendingDrop`'s slot for a pilot on a parachute.
pub const BAILED: u8 = crate::outfit::FLOWN_IN - 1;

/// How long a pilot on the ground can't be harmed; src: `OCL_EjectPilotOnGround`, `InvulnerableTime = 2000`.
const UNHARMED: u32 = 2 * TICKS_PER_SECOND;

/// `count` of `who` who get out at `at`, each of `rank`.
pub(crate) struct Out {
    owner: PlayerId,
    who: DefId,
    count: u32,
    at: Spot,
    /// How far from there they stand.
    off: crate::Fx,
    rank: u8,
    aloft: bool,
    /// Can't be harmed at first.
    pilot: bool,
}

impl World {
    /// Who gets out of `id`, which was just destroyed.
    pub(crate) fn gets_out(&self, id: EntityId, crushed: bool) -> Option<Out> {
        let e = self.entities.get(id)?;
        let (d, owner) = (self.rules.def(e.def), e.owner?);
        if !e.is_complete() || e.hole.is_some() || e.hp > 0 {
            return None;
        }
        let (rank, at, aloft) = (self.rank(e), e.place(), self.aloft(e));
        // Who has made off with a vehicle is no pilot.
        let theirs = d.faction == Some(self.player(owner).faction);
        // He is there again, run over or not.
        // src: Zero Hour's `HijackerUpdate`; he is used up in what has no `EjectPilotDie`.
        if let Some(who) = e.thief.filter(|_| d.pilot.is_some()) {
            return Some(Out { owner, who, count: 1, at, off: crate::Fx::ZERO, rank, aloft, pilot: false });
        }
        if let Some(who) = d.pilot.filter(|_| rank > 0 && !crushed && theirs) {
            return Some(Out { owner, who, count: 1, at, off: crate::Fx::ZERO, rank, aloft, pilot: true });
        }
        let (who, count) = d.survivors?;
        let off = d.radius / crate::Fx::from_int(2);
        Some(Out { owner, who, count, at, off, rank: 0, aloft: false, pilot: false })
    }

    pub(crate) fn get_out(&mut self, o: Out) {
        if o.aloft {
            let lands = self.tick + PARACHUTE;
            let (owner, at, cargo) = (o.owner, o.at.at, Cargo::Unit(o.who));
            self.drops.push(PendingDrop { owner, slot: BAILED, at, lands, cargo, rank: o.rank });
            return;
        }
        for k in 0..o.count {
            let at = self.nav.free_beside(self.map.clamp(o.at.at + around(k, o.off)), o.at);
            let id = self.spawn_owned(o.who, o.owner, at.at);
            self.entities.get_mut(id).unwrap().under = at.under;
            self.events.push(Event::GotOut { unit: id });
            self.promote(id, o.rank);
            if o.pilot {
                let unharmed = StatusEffect { kind: StatusKind::Unharmed, percent: 100, ticks: UNHARMED };
                let tick = self.tick;
                self.entities.get_mut(id).unwrap().add_status(unharmed, tick);
            }
        }
    }
}
