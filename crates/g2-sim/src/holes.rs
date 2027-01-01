//! What a destroyed building of the GLA leaves (`Def::rebuilt`): a hole on the same ground, out of
//! which a worker comes and puts it up again for nothing, over and over until the hole itself is
//! destroyed.
//!
//! src: Zero Hour's `RebuildHoleExposeDie` and `RebuildHoleBehavior`, with `GLAHole`'s figures. The
//! hole and the building going up in it are two things there, of which only one can be hit at a
//! time; here they are one, which is the hole while `Hole::bare`.

use crate::defs::HP_SCALE;
use crate::entity::{Entity, EntityId, Hole, Order, Route};
use crate::fixed::Fx;
use crate::world::{TICKS_PER_SECOND, World};

/// What it takes to be rid of a hole, and what one regains of that a second.
pub const HOLE_HP: i32 = 500 * HP_SCALE;
const HOLE_MENDS: i32 = HOLE_HP / 200;
/// How long until a worker comes, the first and any after it (`WorkerRespawnDelay`).
pub const WORKER_TICKS: u32 = 20 * TICKS_PER_SECOND;
/// How far a hole sees.
pub const HOLE_SIGHT: Fx = Fx::from_ratio(50, 4);

impl Entity {
    /// Whether it is a hole and nothing else for now.
    pub fn is_hole(&self) -> bool {
        self.hole.is_some_and(|h| h.bare)
    }
}

impl World {
    /// Buildings destroyed this tick leave their holes, and holes whose building was going up
    /// again are bare once more. Whoever was attacking the one goes on with the other.
    pub(crate) fn leave_holes(&mut self) {
        for id in self.entities.ids() {
            // A worker goes with what it was building.
            let Some(e) = self.entities.get(id) else { continue };
            if e.hp > 0 {
                continue;
            }
            if e.hole.is_some_and(|h| !h.bare) {
                self.fall_back(id);
                continue;
            }
            let Some(owner) = e.owner.filter(|&o| e.is_complete() && !self.player(o).defeated) else { continue };
            if self.rules.def(e.def).rebuilt.is_none() {
                continue;
            }
            let (def, pos, hull) = (e.def, e.pos, e.hull);
            let new = self.spawn_owned(def, owner, pos);
            let e = self.entities.get_mut(new).unwrap();
            e.hull = hull;
            e.scrambled = false;
            e.hole = Some(Hole { hp: HOLE_HP, until: 0, worker: None, bare: false });
            self.fall_back(new);
            for other in self.entities.ids() {
                let o = self.entities.get_mut(other).unwrap();
                o.order.turn_to(id, new);
                o.steps.iter_mut().for_each(|s| s.turn_to(id, new));
            }
        }
    }

    /// Whatever stood in the hole `id` is gone, its worker too, and it all begins again.
    pub(crate) fn fall_back(&mut self, id: EntityId) {
        let until = self.tick + WORKER_TICKS;
        let e = self.entities.get_mut(id).unwrap();
        let Some(h) = e.hole.as_mut() else { return };
        let worker = h.worker.take();
        (h.bare, h.until, e.hp, e.construction) = (true, until, h.hp, Some(0));
        e.statuses.clear();
        e.subdued = 0;
        if let Some(w) = worker {
            self.entities.despawn(w);
        }
    }

    /// Workers come out and get to work.
    pub(crate) fn update_holes(&mut self) {
        let mends = if self.tick.is_multiple_of(TICKS_PER_SECOND) { HOLE_MENDS } else { 0 };
        for id in self.entities.ids() {
            let e = self.entities.get(id).unwrap();
            let Some(mut h) = e.hole.filter(|_| e.hp > 0) else { continue };
            let (owner, pos, hull, d) = (e.owner.unwrap(), e.pos, e.hull, self.rules.def(e.def));
            let mut hp = e.hp;
            let mut begins = false;
            let own = if h.bare { &mut hp } else { &mut h.hp };
            *own = (*own + mends).min(HOLE_HP);
            if h.worker.is_some_and(|w| self.entities.get(w).is_none()) {
                (h.worker, h.until) = (None, self.tick + WORKER_TICKS);
            }
            if h.worker.is_none()
                && self.tick >= h.until
                && let Some(r) = d.rebuilt
            {
                let out = crate::world::front_edge(d) + self.rules.def(r.worker).radius;
                let at = self.map.clamp(pos + crate::world::exit_way(hull).scale(out));
                let w = self.spawn_owned(r.worker, owner, at);
                self.stats[owner.0 as usize].units_built += 1;
                self.entities.get_mut(w).unwrap().bound = true;
                h.worker = Some(w);
                if h.bare {
                    // The building begins with next to nothing, as every one does.
                    (h.bare, h.hp, hp) = (false, hp, HP_SCALE);
                    begins = true;
                }
            }
            if let Some(w) = h.worker.and_then(|w| self.entities.get_mut(w))
                && w.order != (Order::Construct { site: id })
            {
                (w.order, w.route) = (Order::Construct { site: id }, Route::default());
            }
            let e = self.entities.get_mut(id).unwrap();
            (e.hole, e.hp) = (Some(h), hp);
            if begins {
                self.level_ground(id);
            }
        }
    }
}
