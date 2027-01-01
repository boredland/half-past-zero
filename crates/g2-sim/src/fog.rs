//! Fog of war: what each player can see and has seen.
//!
//! The map is divided into square cells of `CELL` world units. Every tick a player's units and
//! finished buildings, and their allies' (allies share vision, as in Generals and OpenRA), look at
//! the cells within their sight radius; a cell stays *visible* for `LINGERS` after the last look,
//! whether whoever looked has gone on, is dead or was only a scan (Zero Hour's
//! `UnlookPersistDuration`). *Explored* cells are the union of everything ever visible. Enemy
//! units count only where visible; enemy buildings are remembered as last seen on explored cells
//! (`Vision::memory`).
//!
//! Sight ranges are Zero Hour's `ShroudClearingRange` (`Def::sight`), from the middle of whoever
//! looks. They have nothing to do with how far it shoots: a howitzer needs somebody to look for it.

use std::collections::BTreeMap;

use crate::defs::{BuildingRole, DefId, Rules};
use crate::entity::{Entities, Entity, EntityId, PlayerId};
use crate::fixed::{Fx, Vec2};

/// Fog cell edge in world units.
pub const CELL: i64 = 8;

/// How long the fog stays away once nobody looks any more.
pub const LINGERS: u32 = 5 * crate::world::TICKS_PER_SECOND;

/// An enemy building as a player last saw it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Seen {
    pub def: DefId,
    pub owner: PlayerId,
    pub pos: Vec2,
    /// How far out the parts of its plans were (`Entity::plan_parts`): to draw it by, not hashed.
    pub parts: [u32; 3],
}

/// One player's view of the map.
#[derive(Clone, Debug, Default)]
pub struct Vision {
    pub w: i32,
    pub h: i32,
    /// The tick this was last brought up to.
    now: u32,
    /// Per cell, the tick at which the fog closes over it; 0 if nobody ever looked there.
    closes: Vec<u32>,
    /// The player knew the map from the start (`map::Fog::Explored`): every cell counts as explored.
    pub known: bool,
    /// Enemy buildings last seen on explored cells, keyed by entity. A building seen destroyed
    /// (its cell visible, the building gone) is forgotten.
    pub memory: BTreeMap<EntityId, Seen>,
    /// Enemy stealth units one of this player's detectors has in range now. Recomputed every
    /// tick from positions, so it is not hashed.
    pub detected: std::collections::BTreeSet<EntityId>,
}

impl Vision {
    pub fn new(width: Fx, height: Fx) -> Vision {
        let w = (width.floor_int() / CELL + 1) as i32;
        let h = (height.floor_int() / CELL + 1) as i32;
        let n = (w * h) as usize;
        Vision { w, h, now: 0, closes: vec![0; n], known: false, memory: BTreeMap::new(), detected: Default::default() }
    }

    fn cell(&self, p: Vec2) -> Option<usize> {
        cell_index(self.w, self.h, p)
    }

    fn open(&self, i: usize) -> bool {
        self.closes[i] > self.now
    }

    pub fn is_visible(&self, p: Vec2) -> bool {
        self.cell(p).is_some_and(|i| self.open(i))
    }

    /// Whether somebody looks there at this moment, not only did so a little while ago.
    pub(crate) fn is_watched(&self, p: Vec2) -> bool {
        self.cell(p).is_some_and(|i| self.closes[i] > self.now + LINGERS)
    }

    pub fn is_explored(&self, p: Vec2) -> bool {
        self.cell(p).is_some_and(|i| self.known || self.closes[i] > 0)
    }

    /// Whether anybody looked there yet: knowing the map is no news of who is where.
    pub(crate) fn was_seen(&self, p: Vec2) -> bool {
        self.cell(p).is_some_and(|i| self.closes[i] > 0)
    }

    /// Cell `(x, y)` state for drawing: `(explored, visible)`.
    pub fn cell_state(&self, x: i32, y: i32) -> (bool, bool) {
        let i = (y * self.w + x) as usize;
        (self.known || self.closes[i] > 0, self.open(i))
    }

    /// Centres of the cells nobody ever looked at, in row order.
    pub fn unexplored_centres(&self) -> impl Iterator<Item = Vec2> + '_ {
        let w = self.w;
        self.closes.iter().enumerate().filter(|&(_, &c)| c == 0).map(move |(i, _)| centre(i as i32 % w, i as i32 / w))
    }

    /// Centres of the cells out of sight now, in row order.
    pub fn unseen_centres(&self) -> impl Iterator<Item = Vec2> + '_ {
        let w = self.w;
        (0..w * self.h).map(move |i| centre(i % w, i / w)).filter(|&c| !self.is_visible(c))
    }

    /// Somebody looks at every cell whose centre lies within `r` of `c`. The test
    /// is exact on raw fixed-point values: squared sight distances stay far below `i64::MAX`.
    fn reveal(&mut self, c: Vec2, r: Fx) {
        let to_cell = |v: Fx| (v.floor_int().max(0) / CELL) as i32;
        let (x0, x1) = (to_cell(c.x - r), to_cell(c.x + r).min(self.w - 1));
        let (y0, y1) = (to_cell(c.y - r), to_cell(c.y + r).min(self.h - 1));
        let r2 = r.0 * r.0;
        let cx = centre(x0, 0).x.0 - c.x.0;
        let cell = Fx::from_int(CELL).0;
        for y in y0..=y1 {
            let dy = (centre(0, y).y - c.y).0;
            let rem = r2 - dy * dy;
            if rem < 0 {
                continue;
            }
            // The row's cells inside the disc are one contiguous run around the centre.
            let row = (y * self.w) as usize;
            let inside = |x: i32| {
                let dx = cx + (x - x0) as i64 * cell;
                dx * dx <= rem
            };
            let Some(first) = (x0..=x1).find(|&x| inside(x)) else { continue };
            let last = (first..=x1).rev().find(|&x| inside(x)).unwrap_or(first);
            self.closes[row + first as usize..=row + last as usize].fill(self.now + LINGERS + 1);
        }
    }

    /// Hash input: the explored cells, with when each closes, and the memory.
    pub(crate) fn hash_into(&self, mut put: impl FnMut(u64)) {
        let explored = self.closes.iter().filter(|&&c| c > 0).count();
        put(explored as u64);
        for (i, &c) in self.closes.iter().enumerate().filter(|&(_, &c)| c > 0) {
            put((c as u64) << 32 | i as u64);
        }
        put(self.memory.len() as u64);
        for (id, s) in &self.memory {
            put(((id.index as u64) << 32) | id.generation as u64);
            put(s.def.0 as u64);
            put(s.pos.x.0 as u64);
            put(s.pos.y.0 as u64);
        }
    }
}

/// How far `def` sees, for an entity that is (`complete`) or isn't finished yet: a building site
/// shows no more than the ground it stands on.
pub fn sight(rules: &Rules, def: DefId, complete: bool) -> Fx {
    let d = rules.def(def);
    if complete { d.sight } else { d.radius }
}

/// Whether `e` is stealthed at `tick`: a stealth unit that nothing has given away for long enough
/// (`World::reveal`), nor walks, if it must keep still, nor is still being built.
pub fn hidden(rules: &Rules, e: &Entity, tick: u32) -> bool {
    let quiet = e.revealed_until.is_none_or(|t| tick >= t);
    let d = rules.def(e.def);
    let still = (!d.still || e.vel == Vec2::ZERO) && e.is_complete();
    quiet && (d.stealth && still || e.scrambled || e.disguise.is_some())
}

/// Whether `e`, unit or building, can look for what hides, if its def finds any: finished, out in the
/// open and at work. Sight stays when it doesn't work, as in Zero Hour.
pub(crate) fn finds(rules: &Rules, e: &Entity) -> bool {
    e.hp > 0 && e.is_complete() && e.inside.is_none() && e.works(rules)
}

/// What players see besides what their own see for themselves.
#[derive(Default)]
pub struct Extra {
    /// Spots looked at from above: whose, where and how far around.
    pub spots: Vec<(PlayerId, Vec2, Fx)>,
    /// Per player: they see what their enemies' command centers see, and what all enemies do.
    pub taps: Vec<(bool, bool)>,
    /// How far each entity that sees or detects otherwise than its def says does so.
    pub sights: BTreeMap<EntityId, (Fx, Fx)>,
}

/// Recomputes every player's visible cells, the enemy stealth units their side's detectors
/// reveal, and updates explored cells and building memory. `teams[p]` is player `p`'s team: 0
/// alone, else allied with every player of the same team, whose sight and detectors they share.
pub fn update(visions: &mut [Vision], teams: &[u8], entities: &Entities, rules: &Rules, tick: u32, extra: &Extra) {
    let allied = |a: usize, b: usize| a == b || (teams[a] != 0 && teams[a] == teams[b]);
    for v in visions.iter_mut() {
        v.now = tick;
        v.detected.clear();
    }
    for e in entities.iter() {
        let Some(owner) = e.owner else { continue };
        if e.hp <= 0 {
            continue;
        }
        let r = extra.sights.get(&e.id).map_or_else(|| sight(rules, e.def, e.construction.is_none()), |s| s.0);
        let r = if e.hole.is_some() { r.max(crate::holes::HOLE_SIGHT) } else { r };
        let center = rules.def(e.def).role() == Some(BuildingRole::CommandCenter);
        for (p, v) in visions.iter_mut().enumerate() {
            let (centers, all) = extra.taps.get(p).copied().unwrap_or_default();
            if allied(p, owner.0 as usize) || all || centers && center {
                v.reveal(e.pos, r);
            }
        }
    }
    // A superweapon is no secret, unless it is hidden.
    for e in entities.iter() {
        let r = rules.def(e.def).seen_by_all;
        if r > Fx::ZERO && e.hp > 0 && e.construction.is_none() && !e.is_hole() && !hidden(rules, e, tick) {
            for v in visions.iter_mut() {
                v.reveal(e.pos, r);
            }
        }
    }
    for &(owner, at, r) in &extra.spots {
        for (_, v) in visions.iter_mut().enumerate().filter(|(p, _)| allied(*p, owner.0 as usize)) {
            v.reveal(at, r);
        }
    }
    let detectors: Vec<(PlayerId, Vec2, Fx)> = entities
        .iter()
        .filter(|e| finds(rules, e))
        .filter_map(|e| {
            let r = extra.sights.get(&e.id).map_or(rules.def(e.def).detection, |s| s.1);
            Some((e.owner?, e.pos, r))
        })
        .filter(|&(_, _, r)| r > Fx::ZERO)
        .collect();
    for e in entities.iter().filter(|e| e.hp > 0 && (rules.def(e.def).stealth || e.scrambled || e.disguise.is_some())) {
        let Some(owner) = e.owner else { continue };
        for &(d, at, r) in &detectors {
            if !allied(d.0 as usize, owner.0 as usize) && at.distance(e.pos) <= r + rules.def(e.def).radius {
                for (p, v) in visions.iter_mut().enumerate() {
                    if allied(p, d.0 as usize) {
                        v.detected.insert(e.id);
                    }
                }
            }
        }
    }
    for (p, v) in visions.iter_mut().enumerate() {
        // Forget remembered buildings whose spot is in view again: if still there, they are
        // re-added below with their current state.
        let (w, h, now, closes) = (v.w, v.h, v.now, &v.closes);
        v.memory.retain(|_, s| !cell_index(w, h, s.pos).is_some_and(|i| closes[i] > now));
        for e in entities.iter() {
            let Some(owner) = e.owner else { continue };
            // Bases only: one of the map's own changes hands, so its holder isn't remembered.
            let d = rules.def(e.def);
            if allied(owner.0 as usize, p) || e.hp <= 0 || !d.is_building() || d.is_local() {
                continue;
            }
            // One that is hidden isn't seen, so not remembered either.
            if v.is_visible(e.pos) && (!hidden(rules, e, tick) || v.detected.contains(&e.id)) {
                v.memory.insert(e.id, Seen { def: e.def, owner, pos: e.pos, parts: e.plan_parts(tick) });
            }
        }
    }
}

/// Index of the fog cell holding `p` on a `w`×`h` grid, if `p` is on the map.
fn cell_index(w: i32, h: i32, p: Vec2) -> Option<usize> {
    let (x, y) = ((p.x.floor_int() / CELL) as i32, (p.y.floor_int() / CELL) as i32);
    (p.x >= Fx::ZERO && p.y >= Fx::ZERO && x < w && y < h).then(|| (y * w + x) as usize)
}

/// Centre of fog cell `(x, y)`.
fn centre(x: i32, y: i32) -> Vec2 {
    let half = Fx::from_ratio(CELL, 2);
    Vec2::new(Fx::from_int(x as i64 * CELL) + half, Fx::from_int(y as i64 * CELL) + half)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reveal_marks_a_disc_and_explored_persists() {
        let mut v = Vision::new(Fx::from_int(100), Fx::from_int(100));
        v.reveal(Vec2::from_int(50, 50), Fx::from_int(20));
        assert!(v.is_visible(Vec2::from_int(50, 50)));
        assert!(v.is_visible(Vec2::from_int(65, 50)));
        assert!(!v.is_visible(Vec2::from_int(75, 50)), "outside the radius");
        assert!(!v.is_visible(Vec2::from_int(64, 64)), "the corner of the box is outside the disc");
        v.now = LINGERS;
        assert!(v.is_visible(Vec2::from_int(50, 50)), "it lingers");
        v.now += 1;
        assert!(!v.is_visible(Vec2::from_int(50, 50)));
        assert!(v.is_explored(Vec2::from_int(50, 50)), "explored stays");
    }

    #[test]
    fn reveal_marks_exactly_the_cells_whose_centre_is_in_range() {
        for (c, r) in [((50, 50), 20), ((3, 97), 31), ((0, 0), 9), ((99, 10), 14), ((41, 63), 1)] {
            let mut v = Vision::new(Fx::from_int(100), Fx::from_int(100));
            let (c, r) = (Vec2::from_int(c.0, c.1), Fx::from_int(r));
            v.reveal(c, r);
            for y in 0..v.h {
                for x in 0..v.w {
                    let d = centre(x, y) - c;
                    let inside =
                        d.x.0 as i128 * d.x.0 as i128 + d.y.0 as i128 * d.y.0 as i128 <= r.0 as i128 * r.0 as i128;
                    assert_eq!(v.open((y * v.w + x) as usize), inside, "{c:?} r {r:?} cell ({x}, {y})");
                }
            }
        }
    }
}
