//! The combat drop (`AbilityKind::Drop`): a transport hovers over a spot or a house and lets down
//! those of its men who can (`Def::ropes`), one after another on each of four ropes. Whoever comes
//! down on a held house kills up to two inside: with the second he falls himself, else he moves in.
//!
//! While he is on the rope he counts as aboard, so nobody can shoot him; if the transport is shot
//! down he is on the ground at once.
//!
//! src: Zero Hour's `ChinookCombatDropState` (`NumRopes`, `PerRopeDelayMin` and `Max`) and
//! `AIRappelState`; its Chinook flies at 100 and lets them down at `RappelSpeed` 30.

use crate::command::Aim;
use crate::defs::{BuildingRole, DamageKind};
use crate::entity::{Entity, EntityId, Order, PlayerId, Route};
use crate::fire::Shot;
use crate::fixed::{Fx, Vec2};
use crate::world::{SLACK, World, around};

pub const ROPES: usize = 4;
/// How many ticks apart the men on one rope set out, at least and at most.
const APART: [u32; 2] = [27, 45];
/// How long one is on his way down, to the ground and to a roof (taken as 24 high).
const DOWN: [u32; 2] = [100, 76];
/// How many one man takes on.
const TAKES_ON: usize = 2;

/// A combat drop going on. Part of the state hash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RopeDrop {
    pub carrier: EntityId,
    pub(crate) aim: Aim,
    /// The house they come down on.
    pub into: Option<EntityId>,
    pub at: Vec2,
    /// The tick from which each rope is free again.
    pub ropes: [u32; ROPES],
    pub men: Vec<Roped>,
}

/// A man on his way down: on which rope, from which tick, and the one he is down on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Roped {
    pub man: EntityId,
    pub rope: u8,
    pub from: u32,
    pub lands: u32,
}

impl World {
    /// The combat drops going on, in order of beginning.
    pub fn rope_drops(&self) -> &[RopeDrop] {
        &self.rope_drops
    }

    /// Whether men can come down on `house`: one that whoever comes may hold, whoever does now.
    pub fn drops_into(&self, house: &Entity) -> bool {
        let d = self.rules.def(house.def);
        house.hp > 0 && d.role() == Some(BuildingRole::Civilian) && d.garrison.is_some() && !self.rickety(house)
    }

    /// Who aboard `carrier` can go down a rope and isn't on one yet, the first to do so.
    pub fn next_down(&self, carrier: EntityId) -> Option<EntityId> {
        let roped = |id: &EntityId| self.rope_drops.iter().any(|d| d.men.iter().any(|m| m.man == *id));
        self.occupants(carrier)
            .into_iter()
            .find(|id| self.entity(*id).is_some_and(|e| self.rules.def(e.def).ropes) && !roped(id))
    }

    /// One tick of `Order::Cast` with a drop: it flies there, loses what it has collected and hovers
    /// until the last is down.
    pub(crate) fn drop_step(&mut self, id: EntityId, slot: u8, aim: Aim, pos: Vec2, speed: Fx) -> (Vec2, Order) {
        let order = Order::Cast { slot, aim };
        if self.rope_drops.iter().any(|d| d.carrier == id && d.aim == aim) {
            return (pos, order);
        }
        let (at, into) = match aim {
            Aim::Unit(t) => match self.entity(t).filter(|t| self.drops_into(t)) {
                Some(t) => (t.pos, Some(t.id)),
                None => return (pos, Order::Idle),
            },
            Aim::Point(p) => (self.nav.free_point(p), None),
            Aim::Here => return (pos, Order::Idle),
        };
        if self.next_down(id).is_none() {
            return (pos, Order::Idle);
        }
        let (p, there) = self.approach(id, at, Fx::ZERO, speed);
        if there {
            let tick = self.tick;
            let ropes = core::array::from_fn(|_| tick + self.rng.below(APART[1] - APART[0] + 1));
            self.entities.get_mut(id).unwrap().cargo = 0;
            self.rope_drops.push(RopeDrop { carrier: id, aim, into, at, ropes, men: Vec::new() });
        }
        (p, order)
    }

    /// Men set out on the ropes that are free, and whoever is down does what he came for.
    pub(crate) fn step_ropes(&mut self) {
        let tick = self.tick;
        for k in 0..self.rope_drops.len() {
            let RopeDrop { carrier, aim, into, at, ropes, .. } = self.rope_drops[k];
            let hovers = |e: &&Entity| matches!(e.order, Order::Cast { aim: a, .. } if a == aim) && !e.stunned();
            let hovers = self.entity(carrier).filter(hovers).is_some();
            for (r, _) in ropes.iter().enumerate().filter(|r| hovers && *r.1 <= tick) {
                let Some(man) = self.next_down(carrier) else { break };
                let apart = APART[0] + self.rng.below(APART[1] - APART[0] + 1);
                let d = &mut self.rope_drops[k];
                d.ropes[r] = tick + apart;
                d.men.push(Roped { man, rope: r as u8, from: tick, lands: tick + DOWN[into.is_some() as usize] });
            }
            // Whoever got out some other way is on no rope.
            let aboard = |m: &Roped| self.entity(m.man).is_some_and(|e| e.inside == Some(carrier) && e.hp > 0);
            let men: Vec<Roped> = self.rope_drops[k].men.iter().copied().filter(aboard).collect();
            let (down, mut left): (Vec<_>, Vec<_>) = men.into_iter().partition(|m| m.lands <= tick);
            for m in down {
                if !self.touch_down(m, at, into) {
                    // His one man falls this tick; he gets in on the next.
                    left.push(Roped { lands: tick + 1, ..m });
                }
            }
            let over = left.is_empty() && self.next_down(carrier).is_none();
            self.rope_drops[k].men = left;
            if over && hovers {
                self.entities.get_mut(carrier).unwrap().order = Order::Idle;
            }
        }
        let casts = |d: &RopeDrop| {
            self.entities.get(d.carrier).is_some_and(|e| matches!(e.order, Order::Cast { aim, .. } if aim == d.aim))
        };
        let keep: Vec<bool> = self.rope_drops.iter().map(|d| !d.men.is_empty() || casts(d)).collect();
        let mut keep = keep.into_iter();
        self.rope_drops.retain(|_| keep.next().unwrap());
    }

    /// `m` is down at `at`; whether that is all.
    fn touch_down(&mut self, m: Roped, at: Vec2, into: Option<EntityId>) -> bool {
        let owner = self.entity(m.man).unwrap().owner.unwrap();
        let Some(house) = into.filter(|&h| self.entity(h).is_some_and(|h| self.drops_into(h))) else {
            self.set_down(m, at, Fx::from_int(3));
            return true;
        };
        // Each man inside falls to one of them.
        let met: Vec<EntityId> = self.shots.iter().filter(|s| s.kind == DamageKind::Stun).map(|s| s.target).collect();
        let foes: Vec<EntityId> = self
            .occupants(house)
            .into_iter()
            .filter(|&f| self.entity(f).is_some_and(|f| f.hp > 0 && self.hostile(owner, f.owner)) && !met.contains(&f))
            .take(TAKES_ON)
            .collect();
        for &f in &foes {
            let all = self.entity(f).unwrap().hp;
            self.shots.push(Shot::spread(DamageKind::Stun, m.man, owner, f, all));
        }
        if foes.len() == TAKES_ON {
            self.fall(m.man, owner);
        } else if !foes.is_empty() || self.occupants(house).into_iter().any(|f| met.contains(&f)) {
            return false;
        } else if self.gets_in(owner, house, m.man) {
            self.entities.get_mut(m.man).unwrap().inside = None;
            self.enter(m.man, house);
        } else {
            let r = self.rules.def(self.entity(house).unwrap().def).radius;
            self.set_down(m, at, r + SLACK * Fx::from_int(3));
        }
        true
    }

    fn gets_in(&self, owner: PlayerId, house: EntityId, man: EntityId) -> bool {
        self.admits(house, man) && self.enterable(owner, house, man)
    }

    fn fall(&mut self, man: EntityId, owner: PlayerId) {
        self.entities.get_mut(man).unwrap().hp = 0;
        self.stats[owner.0 as usize].units_lost += 1;
    }

    /// The man stands on the ground, `off` from `at` on his rope's side.
    fn set_down(&mut self, m: Roped, at: Vec2, off: Fx) {
        let spot = self.nav.free_point(self.map.clamp(at + around(m.rope as u32 * 2 + 1, off)));
        let e = self.entities.get_mut(m.man).unwrap();
        (e.inside, e.pos, e.under, e.order, e.route) = (None, spot, false, Order::Idle, Route::default());
    }

    /// The ropes of transports that are lost: who was on one is on the ground.
    pub(crate) fn cut_ropes(&mut self) {
        let lost = |w: &World, d: &RopeDrop| w.entity(d.carrier).is_none_or(|c| c.hp <= 0);
        for k in 0..self.rope_drops.len() {
            if !lost(self, &self.rope_drops[k]) {
                continue;
            }
            for m in core::mem::take(&mut self.rope_drops[k].men) {
                if self.entity(m.man).is_some_and(|e| e.inside == Some(self.rope_drops[k].carrier) && e.hp > 0) {
                    let at = self.rope_drops[k].at;
                    self.set_down(m, at, Fx::from_int(3));
                }
            }
        }
        let gone: Vec<bool> = self.rope_drops.iter().map(|d| lost(self, d)).collect();
        let mut gone = gone.into_iter();
        self.rope_drops.retain(|_| !gone.next().unwrap());
    }

    pub(crate) fn hash_ropes(&self, mut put: impl FnMut(u64)) {
        for d in &self.rope_drops {
            let at = |v: Vec2| [v.x.0 as u64, v.y.0 as u64];
            put(d.carrier.index as u64);
            put(d.into.map_or(u64::MAX, |t| t.index as u64));
            at(d.at).into_iter().for_each(&mut put);
            d.ropes.iter().for_each(|&r| put(r as u64));
            for m in &d.men {
                put(m.man.index as u64);
                put((m.rope as u64) << 32 | m.lands as u64);
            }
        }
    }
}
