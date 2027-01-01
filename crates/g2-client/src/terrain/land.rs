//! The heights the ground is drawn with, and the floors that are levelled in it under buildings.
//!
//! The sim only asks that the ground under a building is no more uneven than Zero Hour allows, and
//! leaves it as it is. Zero Hour levels it as the work begins (`TerrainLogic::flattenTerrain`): down
//! to its mean height, never up. Here it is cut on the high side and filled on the low one, so that
//! nothing comes up through a floor and no side hangs in the air, and a bank leads from the floor to
//! the land around (`bank`). This is in the picture alone: the sim, its hashes and every other
//! player know nothing of it.
//!
//! A floor is laid in the step the local player first sees its building, so it gives nothing away,
//! and it is the same again wherever those steps are played again: after loading, in a replay and on
//! the way back into an online match. It stays when the building is gone, as in the original.

use std::collections::BTreeSet;

use bevy::prelude::*;
use g2_maps::{MapFile, SAGE_PER_CELL, SAGE_PER_WORLD};
use g2_sim::{EntityId, PlayerId, World};

use super::{APRON, SURROUNDINGS, fbm};

/// How near the level of the floor beside it a building's own has to be to be laid level with it: two
/// that touch have points of the ground in common.
const JOINS: f32 = 2.5;
/// How far above the water a floor lies at least.
const DRY: f32 = 0.4;
/// How far a model may reach over the box it stands on.
const BRIM: f32 = 0.5;
/// How far round a floor the ground may be moved.
const REACH: f32 = 20.0;
/// How far below the deck of a landing stage the land under it ends.
const UNDER: f32 = 0.25;

/// The drawn ground: heights on a grid of points, and the floors in it.
#[derive(Clone)]
pub struct Land {
    pub cell: f32,
    /// How far it goes on past the playable area.
    pub margin: f32,
    /// How many points there are in a row, and how many rows.
    pub across: usize,
    pub down: usize,
    tops: Vec<f32>,
    /// Which points no longer lie where the map has them.
    moved: Vec<bool>,
    floors: Vec<Floor>,
    /// Whose floor is laid.
    known: BTreeSet<EntityId>,
    /// What has changed and is yet to be drawn.
    changes: Vec<Change>,
    /// How often anything has.
    pub version: u32,
}

/// What a building stands on, seen from above: a box, or a round patch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foot {
    pub at: Vec2,
    /// Half its width and its length, before it is turned.
    pub half: Vec2,
    /// Radians about the vertical, as a model's.
    pub yaw: f32,
    /// It is a circle this wide instead.
    pub round: Option<f32>,
}

/// A floor something stands on.
#[derive(Clone)]
struct Floor {
    /// `None` for what is the map's own and never goes.
    of: Option<EntityId>,
    foot: Foot,
    y: f32,
}

/// Points of the grid, from the first to past the last.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Patch {
    pub from: [usize; 2],
    pub to: [usize; 2],
}

/// How the ground was before a floor was laid.
#[derive(Clone)]
pub struct Change {
    pub patch: Patch,
    was: Vec<(f32, bool)>,
}

impl Patch {
    pub fn points(self) -> impl Iterator<Item = (usize, usize)> {
        (self.from[1]..self.to[1]).flat_map(move |j| (self.from[0]..self.to[0]).map(move |i| (i, j)))
    }

    /// Whether a point of `other` is one of its own, or next to one.
    pub fn meets(self, other: Patch) -> bool {
        (0..2).all(|k| self.from[k] <= other.to[k] + 1 && other.from[k] <= self.to[k] + 1)
    }

    /// Where point `(i, j)` is in the order of `points`.
    fn index(self, i: usize, j: usize) -> Option<usize> {
        let there = (self.from[0]..self.to[0]).contains(&i) && (self.from[1]..self.to[1]).contains(&j);
        there.then(|| (j - self.from[1]) * (self.to[0] - self.from[0]) + i - self.from[0])
    }
}

impl Foot {
    /// Of a `def` at `at` that faces `facing`: the box it stands on, which is `body` if it has walls of
    /// its own, or the circle it has without one.
    pub fn of(def: &g2_sim::Def, body: Option<[g2_sim::Fx; 2]>, at: g2_sim::Vec2, facing: g2_sim::Angle) -> Foot {
        let body = body.or(def.body);
        let round = body.is_none().then(|| def.radius.to_f32());
        let half = body.unwrap_or([def.radius; 2]).map(|h| h.to_f32()).into();
        Foot { at: Vec2::new(at.x.to_f32(), at.y.to_f32()), half, yaw: crate::sim::radians(facing), round }
    }

    fn local(&self, p: Vec2) -> Vec2 {
        let (s, c) = self.yaw.sin_cos();
        let d = p - self.at;
        Vec2::new(c * d.x - s * d.y, s * d.x + c * d.y)
    }

    fn world(&self, p: Vec2) -> Vec2 {
        let (s, c) = self.yaw.sin_cos();
        self.at + Vec2::new(c * p.x + s * p.y, c * p.y - s * p.x)
    }

    /// How far `p` is outside it.
    fn distance(&self, p: Vec2) -> f32 {
        match self.round {
            Some(r) => (p.distance(self.at) - r).max(0.0),
            None => (self.local(p).abs() - self.half).max(Vec2::ZERO).length(),
        }
    }

    /// How far it goes from its middle.
    fn far(&self) -> f32 {
        self.round.unwrap_or(self.half.length())
    }

    /// Whether it lies on any of the square from `lo` to `hi`.
    fn touches(&self, lo: Vec2, hi: Vec2) -> bool {
        if let Some(r) = self.round {
            return self.at.clamp(lo, hi).distance(self.at) < r;
        }
        let (s, c) = self.yaw.sin_cos();
        let (s, c) = (s.abs(), c.abs());
        let (middle, half) = ((lo + hi) / 2.0, (hi - lo) / 2.0);
        let reach = half + Vec2::new(c * self.half.x + s * self.half.y, s * self.half.x + c * self.half.y);
        let own = self.half + Vec2::new(c * half.x + s * half.y, s * half.x + c * half.y);
        (middle - self.at).abs().cmplt(reach).all() && self.local(middle).abs().cmplt(own).all()
    }

    /// Spots all over it, its edge included, about `step` apart.
    fn spots(&self, step: f32) -> Vec<Vec2> {
        let n = (self.half * 2.0 / step).ceil().max(Vec2::ONE);
        let on = |i: i32, j: i32| (Vec2::new(i as f32, j as f32) / n * 2.0 - 1.0) * self.half;
        let all = (0..=n.y as i32).flat_map(|j| (0..=n.x as i32).map(move |i| (i, j)));
        all.map(|(i, j)| on(i, j))
            .filter(|p| self.round.is_none_or(|r| p.length() <= r))
            .map(|p| self.world(p))
            .collect()
    }
}

/// How much higher or lower than a floor the land may be `d` away from it: a gentle bank that grows
/// steeper the further it has to go, so that it ends at the foot of a cliff rather than taking it away.
fn bank(d: f32) -> f32 {
    let d = (d - 2.0).max(0.0);
    0.3 * d + 0.12 * d * d
}

/// The height between the corners of a cell as its two triangles have it: `a` and `b`, `c` and `d`
/// behind them, `t` of the way from `a`.
fn between([a, b, c, d]: [f32; 4], t: Vec2) -> f32 {
    if t.x + t.y <= 1.0 { a + (b - a) * t.x + (c - a) * t.y } else { d + (c - d) * (1.0 - t.x) + (b - d) * (1.0 - t.y) }
}

impl Land {
    /// The ground of a map of `size`, level under what stands on it that nobody can take away.
    pub fn new(size: Vec2, source: Option<&MapFile>, town: &crate::town::Town) -> Land {
        // An imported map is larger, so it gets the coarser grid; its own has a point every 2.5 units.
        let cell = if source.is_some() { 3.0 } else { 2.0 };
        // Whole cells, so that water and darkness lie on the ground's own points.
        let margin = (if source.is_some() { SURROUNDINGS } else { APRON } / cell).ceil() * cell;
        let points = |v: f32| ((v + 2.0 * margin) / cell) as usize + 1;
        let mut land = Land {
            cell,
            margin,
            across: points(size.x),
            down: points(size.y),
            tops: Vec::new(),
            moved: Vec::new(),
            floors: Vec::new(),
            known: BTreeSet::new(),
            changes: Vec::new(),
            version: 0,
        };
        let all = (0..land.across * land.down).map(|k| land.at(k % land.across, k / land.across));
        land.tops = all.map(|p| natural(source, size, p)).collect();
        land.moved = vec![false; land.tops.len()];
        let stand = town.landmarks.iter().filter(|l| l.lift == 0.0 && !l.in_a_hill());
        let feet = stand.map(|l| (None, Foot { at: l.at, half: l.half(), yaw: l.yaw, round: None }, false));
        land.lay_all(source, &feet.collect::<Vec<_>>());
        land
    }

    /// Ground of `n` by `n` points, each as high as `top` has it.
    #[cfg(test)]
    pub fn shaped(cell: f32, margin: f32, n: usize, top: impl Fn(usize, usize) -> f32) -> Land {
        Land {
            cell,
            margin,
            across: n,
            down: n,
            tops: (0..n * n).map(|k| top(k % n, k / n)).collect(),
            moved: vec![false; n * n],
            floors: Vec::new(),
            known: BTreeSet::new(),
            changes: Vec::new(),
            version: 0,
        }
    }

    /// Where point `(i, j)` is on the map.
    pub fn at(&self, i: usize, j: usize) -> Vec2 {
        Vec2::new(i as f32, j as f32) * self.cell - self.margin
    }

    pub fn top(&self, i: usize, j: usize) -> f32 {
        self.tops[j * self.across + i]
    }

    pub fn point(&self, i: usize, j: usize) -> Vec3 {
        let at = self.at(i, j);
        Vec3::new(at.x, self.top(i, j), at.y)
    }

    /// The way the ground faces at point `(i, j)`.
    pub fn normal(&self, i: usize, j: usize) -> Vec3 {
        let (l, r) = (i.saturating_sub(1), (i + 1).min(self.across - 1));
        let (u, d) = (j.saturating_sub(1), (j + 1).min(self.down - 1));
        // The faces about a point, each as much as it is large, come to this.
        let x =
            (self.top(l, j) - self.top(r, j)) * 2.0 + self.top(l, d) - self.top(i, d) + self.top(i, u) - self.top(r, u);
        let z =
            (self.top(i, u) - self.top(i, d)) * 2.0 + self.top(r, u) - self.top(r, j) + self.top(l, j) - self.top(l, d);
        Vec3::new(x, 6.0 * self.cell, z).normalize()
    }

    /// The cell `p` is in and how far in it is.
    fn cell_at(&self, p: Vec2) -> (usize, usize, Vec2) {
        let q = (p + self.margin) / self.cell;
        let most = Vec2::new(self.across as f32 - 2.0, self.down as f32 - 2.0);
        let first = q.floor().clamp(Vec2::ZERO, most);
        (first.x as usize, first.y as usize, (q - first).clamp(Vec2::ZERO, Vec2::ONE))
    }

    fn corners(&self, i: usize, j: usize) -> [usize; 4] {
        let a = j * self.across + i;
        [a, a + 1, a + self.across, a + self.across + 1]
    }

    /// The height of the ground at `p` as it is drawn.
    pub fn drawn(&self, p: Vec2) -> f32 {
        let (i, j, t) = self.cell_at(p);
        between(self.corners(i, j).map(|k| self.tops[k]), t)
    }

    /// The same where it has been moved.
    pub fn levelled(&self, p: Vec2) -> Option<f32> {
        let (i, j, t) = self.cell_at(p);
        let corners = self.corners(i, j);
        corners.iter().any(|&k| self.moved[k]).then(|| between(corners.map(|k| self.tops[k]), t))
    }

    /// `levelled` before the latest `changes`.
    pub fn before(&self, changes: &[Change], p: Vec2) -> Option<f32> {
        let (i, j, t) = self.cell_at(p);
        let was = [(i, j), (i + 1, j), (i, j + 1), (i + 1, j + 1)].map(|(i, j)| {
            let k = j * self.across + i;
            // The first that moved a point knows where it was before all of them.
            let was = changes.iter().find_map(|c| c.patch.index(i, j).map(|n| c.was[n]));
            was.unwrap_or((self.tops[k], self.moved[k]))
        });
        was.iter().any(|w| w.1).then(|| between(was.map(|w| w.0), t))
    }

    /// Whether `p` is on the ground `change` moved, or beside it.
    pub fn concerns(&self, change: &Change, p: Vec2) -> bool {
        let (i, j, _) = self.cell_at(p);
        let Patch { from, to } = change.patch;
        (from[0]..to[0] + 1).contains(&(i + 1)) && (from[1]..to[1] + 1).contains(&(j + 1))
    }

    /// What has changed since it was last asked.
    pub fn take_changes(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.changes)
    }

    pub fn changed(&self) -> bool {
        !self.changes.is_empty()
    }

    /// Goes by a step of `world`: lays the floor of each building the player `local` sees for the first
    /// time. What is nobody's is on the map for all to see, and has one from the start.
    pub fn follow(&mut self, world: &World, source: Option<&MapFile>, local: PlayerId, fog: bool) {
        let vision = world.vision(local);
        let remembers = |id: &EntityId| fog && vision.memory.contains_key(id);
        let before = self.floors.len();
        self.floors.retain(|f| f.of.is_none_or(|id| world.entity(id).is_some() || remembers(&id)));
        if before != self.floors.len() {
            self.known.retain(|id| world.entity(*id).is_some() || remembers(id));
        }
        let mut new: Vec<&g2_sim::Entity> = world
            .entities()
            .filter(|e| {
                let def = world.rules.def(e.def);
                // A trap is small enough to lie as the ground does.
                let stands = !def.is_unit() && def.trip == g2_sim::Fx::ZERO && !self.known.contains(&e.id);
                stands && (!fog || e.owner.is_none() || world.sees(local, e) || remembers(&e.id))
            })
            .collect();
        // The same in whichever step they are first looked for.
        new.sort_by_key(|e| (e.owner.is_some(), e.owner != Some(local), e.id));
        self.known.extend(new.iter().map(|e| e.id));
        let foot = |e: &g2_sim::Entity| {
            let def = world.rules.def(e.def);
            (Some(e.id), Foot::of(def, e.body, e.pos, e.hull), def.shore)
        };
        self.lay_all(source, &new.into_iter().map(foot).collect::<Vec<_>>());
    }

    /// Lays all these floors. Those that touch each other, a row of houses or a heap of supplies, lie at
    /// the mean of them all unless that is too far off for one of them.
    fn lay_all(&mut self, source: Option<&MapFile>, feet: &[(Option<EntityId>, Foot, bool)]) {
        let Some(file) = source else {
            return feet.iter().for_each(|&(of, foot, shore)| self.lay(source, of, foot, shore, None));
        };
        let under: Vec<BTreeSet<(usize, usize)>> = feet
            .iter()
            .map(|(_, foot, shore)| {
                let patch = self.patch(foot.at, foot.far() + self.cell * 2.0);
                let on = patch.points().zip(self.under(foot, patch));
                on.filter(|(_, u)| *u && !shore).map(|(p, _)| p).collect()
            })
            .collect();
        let own: Vec<f32> = feet.iter().map(|(_, foot, _)| self.mean(foot)).collect();
        let mut done = vec![false; feet.len()];
        for first in 0..feet.len() {
            if done[first] {
                continue;
            }
            done[first] = true;
            let mut row = vec![first];
            let mut next = 0;
            while next < row.len() {
                for k in 0..feet.len() {
                    if !done[k] && !under[k].is_disjoint(&under[row[next]]) {
                        done[k] = true;
                        row.push(k);
                    }
                }
                next += 1;
            }
            let mean = row.iter().map(|&k| own[k]).sum::<f32>() / row.len() as f32;
            let wet = row.iter().flat_map(|&k| &under[k]).filter_map(|&(i, j)| water_at(file, self.at(i, j)));
            let level = wet.map(|w| w + DRY).fold(mean, f32::max);
            let together = row.len() > 1 && row.iter().all(|&k| (own[k] - level).abs() < JOINS);
            for &k in &row {
                let (of, foot, shore) = feet[k];
                self.lay(source, of, foot, shore, together.then_some(level));
            }
        }
    }

    /// How high the ground under `foot` lies on average.
    fn mean(&self, foot: &Foot) -> f32 {
        let spots = foot.spots(1.0);
        spots.iter().map(|&p| self.drawn(p)).sum::<f32>() / spots.len() as f32
    }

    /// The points of `patch` that a floor under `foot` needs level: the corners of every cell it is on.
    fn under(&self, foot: &Foot, patch: Patch) -> Vec<bool> {
        let mut out = vec![false; patch.points().count()];
        for (i, j) in patch.points() {
            let lo = self.at(i, j);
            if i + 1 < patch.to[0] && j + 1 < patch.to[1] && foot.touches(lo - BRIM, lo + self.cell + BRIM) {
                for (i, j) in [(i, j), (i + 1, j), (i, j + 1), (i + 1, j + 1)] {
                    out[patch.index(i, j).unwrap()] = true;
                }
            }
        }
        out
    }

    fn patch(&self, at: Vec2, far: f32) -> Patch {
        let first = |v: f32| ((v - far + self.margin) / self.cell).floor().max(0.0) as usize;
        let last = |v: f32, n: usize| (((v + far + self.margin) / self.cell).ceil().max(0.0) as usize + 1).min(n);
        Patch { from: [first(at.x), first(at.y)], to: [last(at.x, self.across), last(at.y, self.down)] }
    }

    /// How high a floor under `foot` would be.
    pub fn floor(&self, source: &MapFile, foot: &Foot) -> f32 {
        let patch = self.patch(foot.at, foot.far() + self.cell * 2.0);
        let under = self.under(foot, patch);
        let (_, shared) = self.beside(foot, patch, &under);
        self.level(Some(source), foot, false, (patch, &under), &shared)
    }

    /// The height of each point of `patch` that a floor beside `foot` needs, and the heights of the
    /// floors that have points in common with it, which are `under` it.
    fn beside(&self, foot: &Foot, patch: Patch, under: &[bool]) -> (Vec<Option<f32>>, Vec<f32>) {
        let mut beside: Vec<Option<f32>> = vec![None; under.len()];
        let mut shared = Vec::new();
        let near = |f: &&Floor| f.foot.at.distance(foot.at) < f.foot.far() + foot.far() + REACH;
        for f in self.floors.iter().filter(near) {
            let theirs = self.under(&f.foot, patch);
            for (k, _) in theirs.iter().enumerate().filter(|t| *t.1) {
                beside[k] = Some(beside[k].map_or(f.y, |y| y.min(f.y)));
            }
            if theirs.iter().zip(under).any(|(a, b)| *a && *b) {
                shared.push(f.y);
            }
        }
        (beside, shared)
    }

    fn level(
        &self,
        source: Option<&MapFile>,
        foot: &Foot,
        shore: bool,
        (patch, under): (Patch, &[bool]),
        shared: &[f32],
    ) -> f32 {
        // The sim's ground is flat on our own map, and everything stands at no height at all.
        let Some(file) = source else { return 0.0 };
        if shore {
            return file.surface_y(foot.at.x, foot.at.y) - UNDER;
        }
        let mean = self.mean(foot);
        let off = |y: &f32| (y - mean).abs();
        let level = shared.iter().copied().filter(|y| off(y) < JOINS).min_by(|a, b| off(a).total_cmp(&off(b)));
        let wet = patch.points().zip(under).filter(|(_, u)| **u);
        let wet = wet.filter_map(|((i, j), _)| water_at(file, self.at(i, j)));
        wet.map(|w| w + DRY).fold(level.unwrap_or(mean), f32::max)
    }

    fn heights(&self, patch: Patch) -> Vec<(f32, bool)> {
        patch.points().map(|(i, j)| (self.top(i, j), self.moved[j * self.across + i])).collect()
    }

    /// Lays a floor under `foot`, at `level` if that is settled already.
    fn lay(&mut self, source: Option<&MapFile>, of: Option<EntityId>, foot: Foot, shore: bool, level: Option<f32>) {
        let patch = self.patch(foot.at, foot.far() + REACH);
        let under = self.under(&foot, patch);
        let was = self.heights(patch);
        let (beside, shared) = self.beside(&foot, patch, &under);
        let y = level.unwrap_or_else(|| self.level(source, &foot, shore, (patch, &under), &shared));
        for (k, (i, j)) in patch.points().enumerate() {
            let (p, n) = (self.at(i, j), j * self.across + i);
            let top = self.tops[n];
            let to = if shore {
                // It stands in the water on its posts; only the land under it makes way.
                if beside[k].is_some() { top } else { top.min(y + bank(foot.distance(p))) }
            } else if under[k] {
                beside[k].map_or(y, |b| b.min(y))
            } else if beside[k].is_some() || source.is_some_and(|f| bridged(f, p)) {
                top
            } else {
                let most = bank(foot.distance(p));
                // What lies under water stays there, so that the shore stays where it is.
                let wet = source.and_then(|f| water_at(f, p)).is_some_and(|w| top < w);
                if wet { top.min(y + most) } else { top.clamp(y - most, y + most) }
            };
            // Ground that is level already keeps its height to the last digit.
            if (to - top).abs() > 1e-4 {
                self.tops[n] = to;
                self.moved[n] = true;
            }
        }
        self.floors.push(Floor { of, foot, y });
        // Only what did move is drawn anew.
        let is = self.heights(patch);
        let moved = || patch.points().enumerate().filter(|(k, _)| is[*k] != was[*k]).map(|(_, p)| p);
        let (across, down) = (|| moved().map(|p| p.0), || moved().map(|p| p.1));
        let (Some(i0), Some(i1)) = (across().min(), across().max()) else { return };
        let (Some(j0), Some(j1)) = (down().min(), down().max()) else { return };
        let part = Patch { from: [i0, j0], to: [i1 + 1, j1 + 1] };
        let was = part.points().map(|(i, j)| was[patch.index(i, j).unwrap()]).collect();
        self.changes.push(Change { patch: part, was });
        self.version += 1;
    }
}

/// How high the highest water of `file` stands that there may be at `p`, seen or under the ground.
fn water_at(file: &MapFile, p: Vec2) -> Option<f32> {
    let (x, y) = file.to_sage(p.x, p.y);
    let over = file.water.iter().filter(|w| super::inside(&w.outline, x, y)).map(|w| w.z).reduce(f32::max)?;
    Some((over - file.base_height) / SAGE_PER_WORLD as f32)
}

/// Whether the ground at `p` is a bridge's: below it, or where it comes ashore.
fn bridged(file: &MapFile, p: Vec2) -> bool {
    let beside = (SAGE_PER_CELL / 2) as f32;
    let near = [(0.0, 0.0), (1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)];
    let (x, y) = file.to_sage(p.x, p.y);
    !file.bridges.is_empty() && near.iter().any(|d| file.bridge_deck_at(x + d.0 * beside, y + d.1 * beside).is_some())
}

/// How far the built-in map's ridge has risen at `p`, 0 in the playable area, which is `size`, to 1.
pub(super) fn ridge(size: Vec2, p: Vec2) -> f32 {
    let out = (-p.x).max(-p.y).max(p.x - size.x).max(p.y - size.y);
    let wobble = (fbm(p.x * 0.03, p.y * 0.03, 7, 3) - 0.5) * 30.0;
    ((out + 18.0 + wobble) / 40.0).clamp(0.0, 1.0)
}

/// The height the map itself has at `p`.
pub(super) fn natural(source: Option<&MapFile>, size: Vec2, p: Vec2) -> f32 {
    if let Some(file) = source {
        // The original's relief, which models are placed on; past the playable area it is what
        // the map's author made round it. Where even that ends, the relief around the nearest
        // edge point, averaged over a window that widens with distance (5×5 samples), so that
        // it softens instead of streaking outward.
        let more = file.border as f32 * SAGE_PER_CELL as f32 / SAGE_PER_WORLD as f32;
        let (lo, hi) = (Vec2::splat(-more), size + more);
        let edge = p.clamp(lo, hi);
        let out = p.distance(edge);
        if out == 0.0 {
            return file.ground_y(p.x, p.y);
        }
        let spread = out * 0.5;
        let mut sum = 0.0;
        for j in -2..=2 {
            for i in -2..=2 {
                let q = (edge + Vec2::new(i as f32, j as f32) * spread).clamp(lo, hi);
                sum += file.ground_y(q.x, q.y);
            }
        }
        return sum / 25.0;
    }
    let b = ridge(size, p);
    let ridge = b * b * (14.0 + fbm(p.x * 0.05, p.y * 0.05, 4, 11) * 22.0);
    // Gentle undulation only; the sim ground is flat, so keep it within ±0.3.
    let undulate = (fbm(p.x * 0.02, p.y * 0.02, 3, 5) - 0.5) * 0.6 * (1.0 - b);
    ridge + undulate
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Sim;
    use g2_sim::{Angle, Def, DefId, Faction, Fx};

    /// Two maps we make ourselves and some of the original's, hills, shores and towns among them.
    const MAPS: [&str; 7] = [
        "random:2:7:400:2",
        "random:2:21:400:2",
        "random:2:5:400:2",
        "gen:Alpine Assault",
        "gen:Golden Oasis",
        "zh:Winding River",
        "zh:Tournament Desert",
    ];

    /// Each map at the same time as the others.
    fn each<T: Send>(what: impl Fn(&'static str) -> T + Sync) -> Vec<T> {
        std::thread::scope(|s| {
            let what = &what;
            let all: Vec<_> = MAPS.into_iter().map(|name| s.spawn(move || what(name))).collect();
            all.into_iter().map(|t| t.join().unwrap()).collect()
        })
    }

    fn on(name: &str, spectate: bool) -> Sim {
        let file = g2_maps::load_file_named(&g2_maps::vendored_root(), name).unwrap();
        let map = file.to_map_def(name);
        let mut sim = Sim::new(map, Some(file), 1, Sim::players([Faction::Eu, Faction::Gla], spectate));
        sim.fog = false;
        sim
    }

    /// How far the ground `height` comes up through a floor on `foot` at `y`, and how far it lies below.
    fn gaps(height: impl Fn(Vec2) -> f32, foot: &Foot, y: f32) -> [f32; 2] {
        let off = foot.spots(0.5).into_iter().map(|p| height(p) - y);
        off.fold([0.0; 2], |[up, down], d| [up.max(d), down.max(-d)])
    }

    /// The most uneven spot a `def` may be built on, by how far its ground rises.
    fn worst(sim: &Sim, id: DefId, def: &Def) -> Option<(g2_sim::Vec2, Angle, f32)> {
        let size = [sim.world.map.width, sim.world.map.height].map(|v| v.to_f32() as i64);
        let turns: &[i64] = if def.shore { &[0] } else { &[0, 30, 90] };
        let mut spots = Vec::new();
        for (x, y) in (8..size[1]).step_by(7).flat_map(|y| (8..size[0]).step_by(7).map(move |x| (x, y))) {
            for &t in turns {
                let (at, facing) = (g2_sim::Vec2::from_int(x, y), Angle::degrees(t));
                let foot = Foot::of(def, None, at, facing);
                let rise = foot.spots(2.5).into_iter().map(|p| sim.land.drawn(p));
                let (lo, hi) = rise.fold((f32::MAX, f32::MIN), |(lo, hi), h| (lo.min(h), hi.max(h)));
                spots.push((at, facing, hi - lo));
            }
        }
        spots.sort_by(|a, b| b.2.total_cmp(&a.2));
        spots.into_iter().find(|s| sim.world.check_placement(id, s.0, s.1).is_ok())
    }

    /// Every building on the steepest spot it may be built on: no ground comes up through its floor and
    /// none falls short of it, where before it did by as much as two units.
    #[test]
    fn no_floor_is_cut_or_hangs_at_the_steepest_spots() {
        let found = each(|name| {
            let mut was = [0.0f32; 2];
            let sim = on(name, false);
            let mut line = [[0.0f32; 2]; 2];
            for (k, def) in sim.world.rules.defs.iter().enumerate().filter(|(_, d)| d.is_building()) {
                let id = DefId(k as u16);
                if def.role().is_none() || def.trip > Fx::ZERO {
                    continue;
                }
                let Some((at, facing, rise)) = worst(&sim, id, def) else { continue };
                let foot = Foot::of(def, None, at, facing);
                let before = gaps(|p| sim.land.drawn(p), &foot, sim.ground_y(foot.at.x, foot.at.y));
                let mut land = sim.land.clone();
                land.lay(sim.source.as_ref(), None, foot, def.shore, None);
                let y = land.floors.last().unwrap().y;
                let after = gaps(|p| land.drawn(p), &foot, y);
                println!(
                    "{name:22} {:28} rises {rise:.2}: {before:.2?} -> {after:.2?} at {:?} turned {:.2}",
                    def.name, foot.at, foot.yaw
                );
                for k in 0..2 {
                    line[0][k] = line[0][k].max(before[k]);
                    line[1][k] = line[1][k].max(after[k]);
                    if !def.shore {
                        was[k] = was[k].max(before[k]);
                        assert!(after[k] < 0.01, "{name}: {} at {}: {after:?}", def.name, foot.at);
                    }
                }
            }
            println!(
                "== {name}: through {:.2} -> {:.2}, short {:.2} -> {:.2}",
                line[0][0], line[1][0], line[0][1], line[1][1]
            );
            was
        });
        let was = found.into_iter().fold([0.0f32; 2], |a, b| [a[0].max(b[0]), a[1].max(b[1])]);
        assert!(was[0] > 1.0 && was[1] > 1.0, "{was:?}");
    }

    /// The same for all that stands on a map as the match begins, and for the bases two computers build,
    /// where what stands side by side has to get along.
    #[test]
    fn bases_and_towns_stand_level() {
        each(|name| {
            let mut sim = on(name, true);
            let size = [sim.world.map.width, sim.world.map.height].map(|v| v.to_f32());
            let bare = Land::new(size.into(), sim.source.as_ref(), &Default::default());
            for minutes in [0, 6] {
                (0..minutes * 60 * g2_sim::TICKS_PER_SECOND).for_each(|_| sim.step());
                sim.level();
                let (mut was, mut is, mut cut) = ([0.0f32; 2], [0.0f32; 2], 0);
                for f in &sim.land.floors {
                    let e = f.of.and_then(|id| sim.world.entity(id));
                    if e.is_some_and(|e| sim.world.rules.def(e.def).shore) {
                        continue;
                    }
                    let before = gaps(|p| bare.drawn(p), &f.foot, bare.drawn(f.foot.at));
                    let after = gaps(|p| sim.land.drawn(p), &f.foot, sim.ground_y(f.foot.at.x, f.foot.at.y));
                    cut += usize::from(before.iter().any(|&d| d > 0.1));
                    for k in 0..2 {
                        (was[k], is[k]) = (was[k].max(before[k]), is[k].max(after[k]));
                    }
                    let what = e.map_or("one of the map's own", |e| sim.world.rules.def(e.def).name);
                    assert!(after[0] < 0.1 && after[1] < 0.3, "{name}: {what} at {}: {after:.2?}", f.foot.at);
                }
                let n = sim.land.floors.len();
                println!("{name} after {minutes} min: {cut} of {n} floors off by {was:.2?}, now {is:.2?}");
            }
        });
    }

    /// Two computers' match, seen by one of them through its fog, once as it is played and once as it is
    /// played again on loading or coming back: the ground is the same, and what the one has never seen of
    /// the other lies under ground nobody has touched.
    #[test]
    fn the_ground_is_the_same_played_again_and_gives_nothing_away() {
        let match_on = |name: &str| {
            let mut sim = on(name, true);
            sim.fog = true;
            sim
        };
        let (mut played, mut again) = (match_on(MAPS[0]), match_on(MAPS[0]));
        // The battlefield is drawn before the first step is taken; while loading it isn't.
        played.level();
        let natural = played.land.clone();
        let mut unseen = 0;
        for tick in 0..8 * 60 * g2_sim::TICKS_PER_SECOND {
            played.step();
            again.world.step();
            again.land.follow(&again.world, again.source.as_ref(), again.local, again.fog);
            if tick % 600 == 0 {
                let others = played.world.entities().filter(|e| e.owner.is_some_and(|o| o != played.local));
                let hidden = |e: &&g2_sim::Entity| {
                    !played.world.rules.def(e.def).is_unit() && !played.land.known.contains(&e.id)
                };
                for e in others.filter(hidden) {
                    assert!(!played.shows(e));
                    let at = Vec2::new(e.pos.x.to_f32(), e.pos.y.to_f32());
                    assert_eq!(played.land.drawn(at), natural.drawn(at), "it shows at {at}");
                    unseen += 1;
                }
            }
        }
        assert!(unseen > 20, "{unseen}");
        assert!(played.land.version > natural.version + 5, "nothing was built");
        assert!(played.land.tops == again.land.tops && played.land.moved == again.land.moved);
    }

    /// A building that is gone leaves its ground level, and the next one on the spot finds it so.
    #[test]
    fn the_ground_stays_level_when_the_building_is_gone() {
        let sim = on(MAPS[0], false);
        let def = sim.world.rules.def(g2_rules::ids::EU_POWER);
        let (at, facing, _) = worst(&sim, g2_rules::ids::EU_POWER, def).unwrap();
        let foot = Foot::of(def, None, at, facing);
        let mut land = sim.land.clone();
        land.lay(sim.source.as_ref(), Some(EntityId { index: 9_999, generation: 1 }), foot, false, None);
        let (version, y) = (land.version, land.drawn(foot.at));
        // Nobody by that number is there.
        land.follow(&sim.world, sim.source.as_ref(), sim.local, false);
        assert!(land.floors.iter().all(|f| f.of.is_none_or(|id| id.index != 9_999)));
        let laid = land.version;
        land.lay(sim.source.as_ref(), None, foot, false, None);
        assert!(version > 0 && land.version == laid && (land.drawn(foot.at) - y).abs() < 1e-4);
    }

    /// Ground below a bridge and at its ends stays where the deck needs it, and land that was dry stays so.
    #[test]
    fn decks_and_shores_keep_their_ground() {
        each(|name| {
            let mut sim = on(name, true);
            (0..3 * 60 * g2_sim::TICKS_PER_SECOND).for_each(|_| sim.step());
            let (land, file) = (&sim.land, sim.source.as_ref().unwrap());
            let all = (0..land.down).flat_map(|j| (0..land.across).map(move |i| (i, j)));
            for (i, j) in all.filter(|&(i, j)| land.moved[j * land.across + i]) {
                let p = land.at(i, j);
                let (x, y) = file.to_sage(p.x, p.y);
                if let Some(deck) = file.bridge_deck_at(x, y) {
                    let deck = (deck - file.base_height) / SAGE_PER_WORLD as f32;
                    let least = file.ground_y(p.x, p.y).max(deck);
                    assert!(land.top(i, j) < least + 0.1, "{name}: the ground comes through the deck at {p}");
                }
                let dry = file.water_y(p.x, p.y).is_none();
                let afloat = file.water_over(p.x, p.y, land.top(i, j)).is_some();
                // Only what stands in the water cuts into its shore.
                let quay = |f: &Floor| {
                    let e = f.of.and_then(|id| sim.world.entity(id));
                    e.is_some_and(|e| sim.world.rules.def(e.def).shore) && f.foot.distance(p) < REACH
                };
                assert!(!(dry && afloat) || land.floors.iter().any(quay), "{name}: flooded at {p}");
            }
        });
    }
}
