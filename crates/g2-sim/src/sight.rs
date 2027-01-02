//! Line of sight for direct fire, after Zero Hour: the ground and the buildings in between.
//!
//! A building blocks whatever crosses its footprint, however low it is, whosever it is
//! (`World::view_blocked`), for base defences and those inside something too. A unit in range that
//! doesn't see its target goes to the nearest spot from where it does (`World::close_in`).
//!
//! Zero Hour's terrain blocks one thing: the shot of a unit whose `KindOf` has
//! `ATTACK_NEEDS_LINE_OF_SIGHT` (its tanks, infantry and other direct-fire units; not artillery,
//! aircraft or base defences: `Pathfinder::isAttackViewBlockedByObstacle` skips `IMMOBILE`
//! shooters and targets significantly above the terrain). Vision (`doShroudReveal` is a flat disc) and
//! weapon range (`ATTACK_RANGE_IS_2D`) ignore height, so they stay flat here too.
//!
//! The test is `BaseHeightMapRenderObjClass::isClearLineOfSight`: a Bresenham walk over height
//! cells from the shooter's cell toward the target's (the target's own cell not tested), the
//! sight line falling or rising evenly from the shooter's eye to the target's centre, blocked
//! where a cell's highest corner stands more than `LOS_FUDGE` above it. The eye is the top of the
//! shooter (`getFiringLineOfSightOrigin`: position plus geometry height) and the aim point the
//! target's centre (`isClearGoalFiringLineOfSightTerrain`: half its geometry height).

use crate::defs::{Def, Weapon};
use crate::entity::EntityId;
use crate::fixed::{Fx, Vec2};
use crate::map::Heights;
use crate::nav::Spot;
use crate::world::{SLACK, World};

/// Half a cell of Zero Hour's pathfinding grid (10 of its units).
const HALF_CELL: Fx = Fx::from_ratio(5, 4);

/// How long a unit that found no spot to see its target from waits before it looks again.
const LOOK_AGAIN: u32 = 30;

/// How far out of range of its target a unit chooses the spot it is going to fire from.
const DRAWS_UP: Fx = Fx::from_int(45);
/// How many cells it looks at for one: Zero Hour's `ATTACK_CELL_LIMIT`.
const PLACES: u32 = 2_500;

/// Zero Hour's `LOS_FUDGE`, 0.5 SAGE units, in world units (6 SAGE units each).
const LOS_FUDGE: Fx = Fx::from_ratio(1, 12);
/// Geometry heights in world units, from GeneralsGamePatch2's INI: infantry stand 12 SAGE units
/// tall (`GeometryHeight = 12.0` on every rifleman and rocket soldier) and tanks and other
/// vehicles 10-15 (Crusader 10, Overlord 15), so every unit is taken as 12.
const UNIT_HEIGHT: Fx = Fx::from_int(2);
/// Structures range from 5 to 64 SAGE units tall; 24 is the median of Zero Hour's faction
/// buildings, so a building is aimed at 12 SAGE units up.
const STRUCTURE_HEIGHT: Fx = Fx::from_int(4);

/// How tall `d` stands, in world units.
fn height_of(d: &Def) -> Fx {
    if d.is_building() { STRUCTURE_HEIGHT } else { UNIT_HEIGHT }
}

impl Heights {
    /// Highest corner of height cell `(x, y)`, `None` off the grid.
    fn cell_top(&self, x: i64, y: i64) -> Option<Fx> {
        let (w, h) = (self.w as i64, self.h as i64);
        if x < 0 || y < 0 || x >= w - 1 || y >= h - 1 {
            return None;
        }
        let at = |x: i64, y: i64| self.z[(y * w + x) as usize];
        Some(at(x, y).max(at(x + 1, y)).max(at(x, y + 1)).max(at(x + 1, y + 1)))
    }

    /// Ground height at `p` (the cell's lower-left sample; 0 on flat maps).
    pub fn ground(&self, p: Vec2) -> Fx {
        if self.z.is_empty() {
            return Fx::ZERO;
        }
        let x = (p.x.0 / self.step.0).clamp(0, self.w as i64 - 1);
        let y = (p.y.0 / self.step.0).clamp(0, self.h as i64 - 1);
        self.z[(y * self.w as i64 + x) as usize]
    }

    /// Ground height at `p` between the samples around it.
    fn between(&self, p: Vec2) -> Fx {
        let split = |v: Fx, n: u32| {
            let i = (v.0 / self.step.0).clamp(0, (n as i64 - 2).max(0));
            (i, ((v - Fx(i * self.step.0)) / self.step).max(Fx::ZERO).min(Fx::ONE))
        };
        let ((x, tx), (y, ty)) = (split(p.x, self.w), split(p.y, self.h));
        let at =
            |x: i64, y: i64| self.z[(y.min(self.h as i64 - 1) * self.w as i64 + x.min(self.w as i64 - 1)) as usize];
        let along = |y: i64| at(x, y) + (at(x + 1, y) - at(x, y)) * tx;
        along(y) + (along(y + 1) - along(y)) * ty
    }

    /// Whether the ground under a box of `half` its width and length about `c`, facing `facing`, is no
    /// more uneven than `most` from its lowest to its highest point.
    pub(crate) fn level(&self, c: Vec2, half: [Fx; 2], facing: crate::fixed::Angle, most: Fx) -> bool {
        if self.z.is_empty() {
            return true;
        }
        // Every step from one edge on, and the other edge itself.
        let steps = |half: Fx| {
            let n = ((half + half).0 / self.step.0) + 1;
            (0..=n).map(move |k| (Fx(self.step.0 * k) - half).min(half))
        };
        let (mut low, mut high) = (Fx::from_int(i32::MAX as i64), Fx::from_int(i32::MIN as i64));
        for y in steps(half[1]) {
            for x in steps(half[0]) {
                let z = self.between(c + Vec2::new(x, y).turned(facing));
                (low, high) = (low.min(z), high.max(z));
                if high - low > most {
                    return false;
                }
            }
        }
        true
    }

    /// Levels the ground under a box of `half` its width and length about `c`, facing `facing`, or a circle
    /// of `round`, and a sample further on every side: down to its mean height, or that in the middle of a
    /// box if it is lower, and never up. Every sample lowered goes to `each` by its number and height.
    ///
    /// src: Zero Hour's `TerrainLogic::flattenTerrain`, but for its heights in steps of 0.625.
    pub(crate) fn flatten(
        &mut self,
        c: Vec2,
        half: [Fx; 2],
        facing: crate::fixed::Angle,
        round: Option<Fx>,
        mut each: impl FnMut(usize, Fx),
    ) {
        if self.z.is_empty() {
            return;
        }
        let back = crate::fixed::Angle(facing.0.wrapping_neg());
        let on = |x: i64, y: i64| {
            let to = Vec2::new(Fx(x * self.step.0), Fx(y * self.step.0)) - c;
            match round {
                Some(r) => to.length() < r,
                None => {
                    let p = to.turned(back);
                    p.x.abs() <= half[0] && p.y.abs() <= half[1]
                }
            }
        };
        let far = round.unwrap_or(half[0] + half[1]);
        let span = |v: Fx, n: u32| {
            let cell = |v: Fx| v.0.div_euclid(self.step.0);
            cell(v - far).max(0)..=(cell(v + far) + 1).min(n as i64 - 1)
        };
        let under: Vec<(i64, i64)> =
            span(c.y, self.h).flat_map(|y| span(c.x, self.w).map(move |x| (x, y))).filter(|&(x, y)| on(x, y)).collect();
        if under.is_empty() {
            return;
        }
        let w = self.w as i64;
        let sum: i64 = under.iter().map(|&(x, y)| self.z[(y * w + x) as usize].0).sum();
        let mean = Fx(sum.div_euclid(under.len() as i64));
        let level = if round.is_some() { mean } else { mean.min(self.between(c)) };
        for (x, y) in under {
            for (x, y) in (y - 1..=y + 1).flat_map(|y| (x - 1..=x + 1).map(move |x| (x, y))) {
                if x < 0 || y < 0 || x >= w || y >= self.h as i64 {
                    continue;
                }
                let i = (y * w + x) as usize;
                if self.z[i] > level {
                    self.z[i] = level;
                    each(i, level);
                }
            }
        }
    }

    /// Whether the straight line from `from` at height `z0` to `to` at height `z1` clears the
    /// ground, as Zero Hour's Bresenham walk tests it.
    pub fn clear(&self, from: Vec2, z0: Fx, to: Vec2, z1: Fx) -> bool {
        if self.z.is_empty() {
            return true;
        }
        let cell = |v: Fx| v.0.div_euclid(self.step.0);
        let (mut x, mut y) = (cell(from.x), cell(from.y));
        let (ex, ey) = (cell(to.x), cell(to.y));
        let (dx, dy) = ((ex - x).abs(), (ey - y).abs());
        let (sx, sy) = ((ex - x).signum(), (ey - y).signum());
        let (major, minor) = if dx >= dy { (dx, dy) } else { (dy, dx) };
        if major == 0 {
            return true;
        }
        let mut num = major / 2;
        for k in 0..major {
            let Some(top) = self.cell_top(x, y) else { break };
            // The sight line's height over this cell: exact in fixed point.
            let z = z0 + Fx((z1 - z0).0 * k / major);
            if top > z + LOS_FUDGE {
                return false;
            }
            num += minor;
            if num >= major {
                num -= major;
                if dx >= dy { y += sy } else { x += sx }
            }
            if dx >= dy { x += sx } else { y += sy }
        }
        true
    }
}

/// The box a building or a pile fills on the ground, whatever its height.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Cover {
    id: EntityId,
    at: Vec2,
    /// Half its width and half its length, and the way that runs.
    half: [Fx; 2],
    ahead: Vec2,
    /// From its middle to a corner, or a little more.
    round: Fx,
}

impl Cover {
    /// `p` as seen from the middle, across and along.
    fn local(&self, p: Vec2) -> [Fx; 2] {
        let to = p - self.at;
        [to.x * self.ahead.y - to.y * self.ahead.x, to.x * self.ahead.x + to.y * self.ahead.y]
    }

    /// Whether `p` lies in it or no further than `room` off.
    fn holds(&self, p: Vec2, room: Fx) -> bool {
        self.local(p).into_iter().zip(self.half).all(|(v, h)| v.abs() <= h + room)
    }

    /// Whether the straight line from `a` to `b` crosses it.
    fn cuts(&self, a: Vec2, b: Vec2) -> bool {
        // Most are nowhere near.
        let aside = |a: Fx, b: Fx, at: Fx| a.max(b) < at - self.round || a.min(b) > at + self.round;
        if aside(a.x, b.x, self.at.x) || aside(a.y, b.y, self.at.y) {
            return false;
        }
        let (a, b) = (self.local(a), self.local(b));
        // From where to where along the line it is between both pairs of walls.
        let (mut from, mut to) = (Fx::ZERO, Fx::ONE);
        for k in 0..2 {
            let (at, go, h) = (a[k], b[k] - a[k], self.half[k]);
            if go.abs() <= Fx::from_ratio(1, 64) {
                if at.abs() >= h {
                    return false;
                }
                continue;
            }
            let (s, e) = ((Fx::ZERO - h - at) / go, (h - at) / go);
            (from, to) = (from.max(s.min(e)), to.min(s.max(e)));
        }
        from < to
    }
}

impl World {
    /// Whether what `id` fires with `w` at `target` meets the ground or a building on the way. Shells
    /// go over both, as do planes and what is fired at them, and what is sent flies round them.
    pub(crate) fn blocked(&self, id: EntityId, target: EntityId, w: Weapon) -> bool {
        if w.shell.is_some() || w.suicidal || w.sends.is_some() {
            return false;
        }
        let (Some(e), Some(t)) = (self.entities.get(id), self.entities.get(target)) else { return false };
        let (sd, td) = (self.rules.def(e.def), self.rules.def(t.def));
        if sd.flies() || self.aloft(t) {
            return false;
        }
        e.inside.is_none() && self.terrain_blocks(sd, e.place(), td, t.place()) || self.view_blocked(id, target)
    }

    /// Whether a building stands between `id` and `target`: none of the two itself, nor what either
    /// is in or, the target, right up against.
    ///
    /// src: Zero Hour's `Pathfinder::attackBlockedByObstacleCallback`, for all but the building the target is
    /// up against, that being any whose cell of the grid it stands in.
    pub(crate) fn view_blocked(&self, id: EntityId, target: EntityId) -> bool {
        let (Some(e), Some(t)) = (self.entities.get(id), self.entities.get(target)) else { return false };
        let within = e.inside;
        let from = within.and_then(|c| self.entities.get(c)).map_or(e.pos, |c| c.pos);
        self.cover_between(from, t.pos, [Some(id), Some(target), within])
    }

    /// Unit `id`, in range of `target` (`tr` from its middle to its edge) but with something in between,
    /// on its way to the nearest spot from where it sees it within reach of `w`; without one it drives
    /// straight up to it.
    ///
    /// src: Zero Hour's `Pathfinder::findAttackPath`.
    pub(crate) fn close_in(&mut self, id: EntityId, target: EntityId, w: Weapon, tr: Fx, speed: Fx) -> Vec2 {
        let (e, t) = (self.entities.get(id).unwrap(), self.entities.get(target).unwrap());
        let (sd, td, tpos, tspot) = (self.rules.def(e.def), self.rules.def(t.def), t.pos, t.place());
        let within = t.inside;
        let far = tr + w.range_vs(false).unwrap_or(Fx::ZERO) - SLACK;
        let good = |p: Spot| {
            let gap = p.at.distance(tpos);
            gap <= far
                && gap - tr >= w.min_range
                && !self.terrain_blocks(sd, p, td, tspot)
                && !self.cover_between(p.at, tpos, [Some(id), Some(target), within])
        };
        let known = e.spot.filter(|s| s.0 == target);
        let spot = match known {
            Some((_, at, _)) if at.at != tpos && good(at) => at,
            Some((_, at, since)) if at.at == tpos && self.tick < since + LOOK_AGAIN => at,
            _ => {
                // Where others of its side stand already there is no room.
                let taken: Vec<(Spot, Fx)> = self
                    .entities
                    .iter()
                    .filter(|o| o.id != id && o.owner == e.owner && o.vel == Vec2::ZERO && o.inside.is_none())
                    .map(|o| (o, self.rules.def(o.def)))
                    .filter(|(o, d)| d.is_unit() && !d.flies() && o.pos.distance(tpos) <= far + d.radius)
                    .map(|(o, d)| (o.place(), d.radius + sd.radius))
                    .collect();
                let found = core::cell::Cell::new(None);
                let goal = |p: Spot| {
                    let room = |t: &(Spot, Fx)| t.0.under != p.under || t.0.at.distance(p.at) >= t.1;
                    let fits = p.at.distance(e.pos) > SLACK && good(p) && taken.iter().all(room);
                    if fits {
                        found.set(Some(p));
                    }
                    fits
                };
                self.grid_of(sd).0.find(e.place(), tspot, goal);
                found.get().unwrap_or(tspot)
            }
        };
        if known.is_none_or(|k| k.1 != spot || spot.at == tpos && self.tick >= k.2 + LOOK_AGAIN) {
            self.entities.get_mut(id).unwrap().spot = Some((target, spot, self.tick));
        }
        let near = if spot.at == tpos { tr } else { Fx::ZERO };
        self.approach(id, spot, near, speed).0
    }

    /// Unit `id`, not yet in range of `target`, on its way to a spot of its own to fire from: straight
    /// ahead if there is room, else the nearest in range where nobody of its side stands or is
    /// going to, so that a column draws up round what it attacks and doesn't queue behind its first. None
    /// while it is far off, or if there is no such spot.
    ///
    /// src: Zero Hour's `Pathfinder::findAttackPath`, whose `checkDestination` leaves out cells that are
    /// another unit's goal.
    pub(crate) fn fan_out(&mut self, id: EntityId, target: EntityId, w: Weapon, tr: Fx, speed: Fx) -> Option<Vec2> {
        let (e, t) = (self.entities.get(id).unwrap(), self.entities.get(target).unwrap());
        let (sd, td, tpos, tspot) = (self.rules.def(e.def), self.rules.def(t.def), t.pos, t.place());
        let far = tr + w.range_vs(self.aloft(t))? - SLACK;
        let gap = e.pos.distance(tpos);
        if !sd.is_unit() || sd.flies() || sd.floats || w.suicidal || far <= sd.radius || gap > far + DRAWS_UP {
            return None;
        }
        let known = e.spot.filter(|s| s.0 == target);
        // Whoever found none looks less often.
        let every = known.map_or(0, |s| if s.1.at == tpos { LOOK_AGAIN * 2 } else { LOOK_AGAIN / 2 });
        let fresh = known.is_some_and(|s| self.tick < s.2 + every);
        let within = t.inside;
        let over = w.shell.is_some() || w.sends.is_some() || self.aloft(t);
        let good = |p: Spot| {
            let gap = p.at.distance(tpos);
            gap <= far
                && gap - tr >= w.min_range
                && (over
                    || !self.terrain_blocks(sd, p, td, tspot)
                        && !self.cover_between(p.at, tpos, [Some(id), Some(target), within]))
        };
        let spot = match known {
            Some((_, at, _)) if fresh && (at.at == tpos || good(at)) => at,
            _ => {
                let taken: Vec<(Spot, Fx)> = self
                    .entities
                    .iter()
                    .filter(|o| o.id != id && o.owner == e.owner && o.inside.is_none() && o.hp > 0)
                    .map(|o| (o, self.rules.def(o.def)))
                    .filter(|(_, d)| d.is_unit() && !d.flies())
                    .filter_map(|(o, d)| {
                        let goes = o.spot.filter(|s| s.1.at != tpos && self.tick < s.2 + LOOK_AGAIN).map(|s| s.1);
                        let at = if o.vel == Vec2::ZERO { Some(o.place()) } else { goes };
                        at.map(|at| (at, d.radius + sd.radius))
                    })
                    .filter(|(at, r)| at.at.distance(tpos) <= far + *r)
                    .collect();
                let free = |p: Spot| taken.iter().all(|t| t.0.under != p.under || t.0.at.distance(p.at) >= t.1);
                let ahead = self.nav.along(e.place(), tpos + (e.pos - tpos).scale(far / gap));
                let stays = known.map(|k| k.1).filter(|&at| at.at != tpos && good(at) && free(at));
                if let Some(at) = stays {
                    at
                } else if free(ahead) {
                    ahead
                } else {
                    // It looks at so many places at most: with all taken it would search the whole map.
                    let (found, seen) = (core::cell::Cell::new(None), core::cell::Cell::new(0));
                    let goal = |p: Spot| {
                        seen.set(seen.get() + 1);
                        let fits = good(p) && free(p);
                        if fits {
                            found.set(Some(p));
                        }
                        fits || seen.get() >= PLACES
                    };
                    let grid = self.grid_of(sd).0;
                    let toll = self.tolls(id, tpos);
                    grid.search(e.place(), tspot, goal, |i| toll[i]);
                    found.get().unwrap_or(tspot)
                }
            }
        };
        if !fresh || known.is_none_or(|k| k.1 != spot) {
            self.entities.get_mut(id).unwrap().spot = Some((target, spot, self.tick));
        }
        (spot.at != tpos).then(|| self.approach(id, spot, Fx::ZERO, speed).0)
    }

    /// The same for a shot from `from` at the ground at `to`.
    pub(crate) fn spot_blocked(&self, from: Vec2, to: Vec2) -> bool {
        self.cover_between(from, to, [None; 3])
    }

    pub(crate) fn cover_between(&self, from: Vec2, to: Vec2, but: [Option<EntityId>; 3]) -> bool {
        self.cover.iter().any(|c| {
            !but.contains(&Some(c.id)) && c.cuts(from, to) && !c.holds(to, HALF_CELL) && !c.holds(from, Fx::ZERO)
        })
    }

    /// Gathers `World::cover` anew: all that stands, but for a Demo Trap and the hole a GLA building leaves
    /// (`GeometryIsSmall`, `CAN_SEE_THROUGH_STRUCTURE`).
    pub(crate) fn refresh_cover(&mut self) {
        let mut cover = core::mem::take(&mut self.cover);
        cover.clear();
        cover.extend(self.entities.iter().filter_map(|e| {
            let d = self.rules.def(e.def);
            if d.is_unit() || d.trip > Fx::ZERO || e.is_hole() {
                return None;
            }
            let half = self.walls(e);
            Some(Cover { id: e.id, at: e.pos, half, ahead: e.hull.ahead(), round: half[0] + half[1] })
        }));
        self.cover = cover;
    }

    /// Whether the ground is between unit `sd` at `from` and `td` at `to`. Only units on it are ever
    /// blocked (Zero Hour spares its defences, which can't move round a hill), and only from what
    /// is on it.
    fn terrain_blocks(&self, sd: &Def, from: Spot, td: &Def, to: Spot) -> bool {
        let h = &self.ground;
        if h.z.is_empty() || !sd.is_unit() || td.flies() {
            return false;
        }
        let eye = h.ground(from.at) + self.lift(from) + height_of(sd);
        let aim = h.ground(to.at) + self.lift(to) + height_of(td) / Fx::from_int(2);
        !h.clear(from.at, eye, to.at, aim)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 20×20 grid, one world unit per sample, flat at 0 but for a wall 5 high on column 10.
    fn ridge() -> Heights {
        let (w, h) = (20u32, 20u32);
        let z = (0..w * h).map(|i| if i % w == 10 { Fx::from_int(5) } else { Fx::ZERO }).collect();
        Heights { step: Fx::ONE, w, h, z }
    }

    #[test]
    fn a_ridge_blocks_a_low_line_and_not_a_high_one() {
        let r = ridge();
        let (a, b) = (Vec2::from_int(3, 5), Vec2::from_int(17, 5));
        assert!(!r.clear(a, Fx::from_int(2), b, Fx::ONE), "over the ridge, low");
        assert!(r.clear(a, Fx::from_int(8), b, Fx::from_int(6)), "over the ridge, high");
        assert!(r.clear(a, Fx::from_int(2), Vec2::from_int(8, 9), Fx::ONE), "short of it");
        assert!(Heights::default().clear(a, Fx::ZERO, b, Fx::ZERO), "flat maps see everything");
    }
}
