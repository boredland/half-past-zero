//! Grid pathfinding around structures and resources.
//!
//! The map is divided into square cells of `CELL` world units. A cell is blocked when it lies
//! inside any non-unit entity's circle grown by `CLEARANCE` (every unit has radius 2, so a path
//! through free cells keeps units out of buildings) or inside the box it stands on. The grid is derived state: it is rebuilt from the
//! entities whenever the set of statics changes, so it needs no place in the state hash.
//!
//! A* uses integer octile costs (10 straight, 14 diagonal) and breaks ties by cell index, so
//! every machine finds the same path. Diagonal steps may not cut a blocked corner. The raw
//! cell path is shortened with a grid line-of-sight check, leaving only the turning points.
//! The heuristic is consistent, so each cell is expanded at most once and a search is bounded
//! by the grid size; an unreachable goal yields a route to the reachable cell closest to it.
//!
//! A bridge lies above the ground, as its `PathfindLayer` does in Zero Hour: its deck is got onto and
//! off at its ends only (`Cell`), and where there is room below, the cell counts twice, once on the
//! deck and once `under` it. What searches is therefore nodes: one for every cell, on top where there
//! is a deck, and after them one for each that can be passed under.

use std::collections::BinaryHeap;

use crate::fixed::{Angle, Fx, Vec2};

/// Cell edge in world units.
pub const CELL: i64 = 2;
/// An area of the terrain with fewer free cells than this is taken for rock.
const POCKET: usize = 25;
/// Extra margin around statics: the radius of a small unit. A wider one squeezes through what is
/// free only for that (`World::separate_units`).
pub const CLEARANCE: i64 = 2;

/// Something that stands in the way, both a circle and the box of a building that fills it.
#[derive(Clone, Copy, Debug)]
pub struct Obstacle {
    pub at: Vec2,
    pub radius: Fx,
    /// Half its width and half its length, and the way that runs (a unit vector).
    pub half: [Fx; 2],
    pub ahead: Vec2,
}

/// A place on the map: on top where there is a bridge, or on the ground `under` it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spot {
    pub at: Vec2,
    pub under: bool,
}

impl From<Vec2> for Spot {
    fn from(at: Vec2) -> Spot {
        Spot { at, under: false }
    }
}

/// What a cell has to do with a bridge that stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cell {
    /// Nothing.
    #[default]
    Ground,
    /// An end of its deck, where that meets the ground.
    End,
    /// Its deck, with no way under it.
    Deck,
    /// Its deck, and ground to walk on below.
    Over,
    /// Its railing, with no way under it: nobody gets there, and who is set down there is on the deck's edge.
    Rail,
}

/// Which level something is on. At the end of a bridge it is on both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Ground,
    End,
    Deck,
}

impl Side {
    /// Whether two so near each other can touch: not one on a deck and one beside or under it.
    pub fn meets(self, other: Side) -> bool {
        self == other || self == Side::End || other == Side::End
    }
}

/// Blocked cells of the map. `w`×`h` cells, row-major.
#[derive(Clone, Debug, Default)]
pub struct Grid {
    pub w: i32,
    pub h: i32,
    blocked: Vec<bool>,
    /// Summed-area table of `blocked`, `(w + 1)`×`(h + 1)`: entry `(x, y)` counts the blocked
    /// cells above and left of cell `(x, y)`, so any box is counted in four lookups.
    sums: Vec<u32>,
    /// Which connected area of free cells each cell belongs to (0 for blocked cells), so a
    /// destination can be checked for reachability without a search.
    area: Vec<u32>,
    /// The nearest free cell is found however far off it is.
    far: bool,
    /// What the cells have to do with bridges; empty where none stands. `bridged` counts them as `sums`
    /// does the blocked.
    bridges: Vec<Cell>,
    bridged: Vec<u32>,
    /// Cells of bridges and those round them, where a step has to ask for levels. Empty as well.
    beside: Vec<bool>,
    /// The nodes under decks: of each `Over` cell its node there, and back.
    below: Vec<u32>,
    above: Vec<u32>,
}

/// The cells a straight line leads through after the first: always one beside the last, or that past its corner.
struct Line {
    at: (i32, i32),
    end: (i32, i32),
    /// Which way it goes on either axis, how far off the next edge is there and how far edges are apart.
    by: (i32, i32),
    next: (u128, u128),
    each: (u128, u128),
}

impl Iterator for Line {
    type Item = (i32, i32);

    fn next(&mut self) -> Option<(i32, i32)> {
        if self.at == self.end {
            return None;
        }
        let (x, y) = (self.at.0 != self.end.0, self.at.1 != self.end.1);
        let (x, y) = (x && (!y || self.next.0 <= self.next.1), y && (!x || self.next.1 <= self.next.0));
        if x {
            self.at.0 += self.by.0;
            self.next.0 += self.each.0;
        }
        if y {
            self.at.1 += self.by.1;
            self.next.1 += self.each.1;
        }
        Some(self.at)
    }
}

/// How far a box of `half` its width and length that faces `facing` reaches from its middle along
/// x and y.
pub(crate) fn span(half: [Fx; 2], facing: Angle) -> [Fx; 2] {
    if facing == Angle(0) {
        return half;
    }
    let ahead = facing.ahead();
    let (s, c) = (ahead.x.abs(), ahead.y.abs());
    [half[0] * c + half[1] * s, half[0] * s + half[1] * c]
}

impl Grid {
    /// Builds the grid for a `width`×`height` map with `obstacles`, plus the map's impassable
    /// `terrain` cells (same layout, may be empty).
    pub fn new(width: Fx, height: Fx, obstacles: &[Obstacle], terrain: &[bool]) -> Grid {
        Self::with_bridges(width, height, obstacles, terrain, Vec::new())
    }

    /// `new` with the bridges that stand, whose decks `terrain` has open; `bridges` may be empty.
    /// No `Over` cell may lie beside an `End`.
    pub fn with_bridges(
        width: Fx,
        height: Fx,
        obstacles: &[Obstacle],
        terrain: &[bool],
        mut bridges: Vec<Cell>,
    ) -> Grid {
        let (w, h) = Self::dims(width, height);
        let (w, h) = (w as i32, h as i32);
        let mut blocked =
            if terrain.len() == (w * h) as usize { terrain.to_vec() } else { vec![false; (w * h) as usize] };
        let mut grid = Grid { w, h, bridges: bridges.clone(), ..Grid::default() };
        grid.dig();
        // A few free cells in the middle of rock lead nowhere, but one pushed onto the rock would
        // start from them, being nearest, and never find its way back down.
        if terrain.contains(&true) {
            grid.blocked = blocked;
            let area = grid.areas();
            let mut size = vec![0; area.iter().max().map_or(0, |&n| n as usize) + 1];
            area.iter().for_each(|&a| size[a as usize] += 1);
            blocked = core::mem::take(&mut grid.blocked);
            let under =
                |i: usize| grid.below.get(i).is_some_and(|&j| j > 0 && size[area[j as usize] as usize] >= POCKET);
            let small = |i: usize| size[area[i] as usize] < POCKET;
            let open: Vec<bool> = blocked.iter().map(|b| !b).collect();
            for (i, b) in blocked.iter_mut().enumerate() {
                *b |= small(i) && !under(i);
            }
            // No way leads under a deck into such a hole, and one beside it is part of the railing.
            for i in 0..bridges.len() {
                let (x, y) = ((i % w as usize) as i32, (i / w as usize) as i32);
                let by_deck = || {
                    let mut round = (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (x + dx, y + dy)));
                    round.any(|(x, y)| {
                        let on = x >= 0 && y >= 0 && x < w && y < h;
                        on && matches!(grid.bridges[(y * w + x) as usize], Cell::End | Cell::Deck | Cell::Over)
                    })
                };
                match bridges[i] {
                    Cell::Over if !under(i) => bridges[i] = Cell::Deck,
                    Cell::Ground if open[i] && small(i) && by_deck() => bridges[i] = Cell::Rail,
                    _ => {}
                }
            }
            grid.bridges = bridges;
            grid.dig();
        }
        let clearance = Fx::from_int(CLEARANCE);
        for &Obstacle { at: c, radius, half: [wide, long], ahead } in obstacles {
            // Hulls are kept out of the box itself (`World::part_hulls`), so it needs less room.
            let (wide, long) = (wide + Fx::ONE, long + Fx::ONE);
            let round = radius + clearance;
            // Its box as far as it reaches across and down the map.
            let (ax, ay) = (ahead.x.abs(), ahead.y.abs());
            let reach = round.max(wide * ay + long * ax).max(wide * ax + long * ay);
            let (x0, x1) = (Self::cell_of(c.x - reach).max(0), Self::cell_of(c.x + reach).min(w - 1));
            let (y0, y1) = (Self::cell_of(c.y - reach).max(0), Self::cell_of(c.y + reach).min(h - 1));
            for cy in y0..=y1 {
                for cx in x0..=x1 {
                    // Blocked when the cell centre is inside the grown circle or the grown box.
                    let at = Self::centre(cx, cy);
                    let to = at - c;
                    let along = (to.x * ahead.x + to.y * ahead.y).abs();
                    let across = (to.x * ahead.y - to.y * ahead.x).abs();
                    if at.distance(c) < round || across < wide && along < long {
                        blocked[(cy * w + cx) as usize] = true;
                    }
                }
            }
        }
        grid.sums = Self::summed(w, h, |i| blocked[i]);
        if !grid.bridges.is_empty() {
            grid.bridged = Self::summed(w, h, |i| grid.bridges[i] != Cell::Ground);
            grid.beside = vec![false; grid.bridges.len()];
            for i in (0..w * h).filter(|&i| grid.bridges[i as usize] != Cell::Ground) {
                let (x, y) = (i % w, i / w);
                for y in (y - 1).max(0)..=(y + 1).min(h - 1) {
                    let row = (y * w) as usize;
                    grid.beside[row + (x - 1).max(0) as usize..=row + (x + 1).min(w - 1) as usize].fill(true);
                }
            }
        }
        grid.blocked = blocked;
        grid.area = grid.areas();
        grid
    }

    /// Numbers the nodes under decks.
    fn dig(&mut self) {
        self.above = (0..self.bridges.len() as u32).filter(|&i| self.bridges[i as usize] == Cell::Over).collect();
        self.below = vec![0; if self.above.is_empty() { 0 } else { self.bridges.len() }];
        for (k, &i) in self.above.iter().enumerate() {
            self.below[i as usize] = (self.bridges.len() + k) as u32;
        }
    }

    /// The summed-area table of the cells that `count`.
    fn summed(w: i32, h: i32, count: impl Fn(usize) -> bool) -> Vec<u32> {
        let stride = (w + 1) as usize;
        let mut sums = vec![0u32; stride * (h + 1) as usize];
        for cy in 0..h as usize {
            let mut row = 0;
            for cx in 0..w as usize {
                row += count(cy * w as usize + cx) as u32;
                sums[(cy + 1) * stride + cx + 1] = sums[cy * stride + cx + 1] + row;
            }
        }
        sums
    }

    /// Labels the connected areas of free nodes, numbered from 1 in scan order. Four-way
    /// flood fill: a diagonal step is only taken when both cells beside it are free (see
    /// `find`), so it never joins areas the straight steps don't.
    fn areas(&self) -> Vec<u32> {
        let mut area = vec![0u32; self.nodes()];
        let mut next = 0;
        let mut stack = Vec::new();
        for start in 0..area.len() {
            let (x, y) = self.cell_of_node(start);
            if area[start] != 0 || self.blocked(x, y) {
                continue;
            }
            next += 1;
            area[start] = next;
            stack.push(start);
            while let Some(i) = stack.pop() {
                let (x, y) = self.cell_of_node(i);
                for to in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                    if let Some(j) = self.step(i, to).filter(|&j| area[j] == 0) {
                        area[j] = next;
                        stack.push(j);
                    }
                }
            }
        }
        area
    }

    /// How many nodes there are.
    pub(crate) fn nodes(&self) -> usize {
        (self.w * self.h) as usize + self.above.len()
    }

    /// The cell node `i` is in.
    fn cell_of_node(&self, i: usize) -> (i32, i32) {
        let n = (self.w * self.h) as usize;
        let i = if i < n { i } else { self.above[i - n] as usize } as i32;
        (i % self.w, i / self.w)
    }

    /// The middle of node `i`.
    fn spot(&self, i: usize) -> Spot {
        let (x, y) = self.cell_of_node(i);
        Spot { at: Self::centre(x, y), under: i >= (self.w * self.h) as usize }
    }

    fn node(&self, p: Spot) -> usize {
        let (x, y) = self.cell(p.at);
        let i = (y * self.w + x) as usize;
        match self.below.get(i) {
            Some(&j) if p.under && j > 0 => j as usize,
            _ => i,
        }
    }

    /// The node on `side` in cell `(x, y)`, if there is a free one.
    pub(crate) fn node_on(&self, (x, y): (i32, i32), side: Side) -> Option<usize> {
        if self.blocked(x, y) {
            return None;
        }
        let i = (y * self.w + x) as usize;
        match (self.bridges.get(i), side) {
            (None | Some(Cell::Ground), Side::Deck) | (Some(Cell::Deck), Side::Ground) => None,
            (Some(Cell::Over), Side::Ground) => Some(self.below[i] as usize),
            _ => Some(i),
        }
    }

    fn side_of(&self, node: usize) -> Side {
        match self.bridges.get(node) {
            None | Some(Cell::Ground) => Side::Ground,
            Some(Cell::End) => Side::End,
            Some(Cell::Deck | Cell::Over | Cell::Rail) => Side::Deck,
        }
    }

    /// Whether any bridge stands.
    pub(crate) fn bridged(&self) -> bool {
        !self.bridges.is_empty()
    }

    /// The level of who stands at `p`.
    pub(crate) fn side(&self, p: Spot) -> Side {
        if self.bridges.is_empty() { Side::Ground } else { self.side_of(self.node(p)) }
    }

    /// The node in cell `to` that a step there from node `from` leads to, if it is free and no railing
    /// lies between.
    fn step(&self, from: usize, to: (i32, i32)) -> Option<usize> {
        if self.bridges.is_empty() {
            return (!self.blocked(to.0, to.1)).then(|| (to.1 * self.w + to.0) as usize);
        }
        self.node_on(to, self.side_of(from))
    }

    /// Whether a railing lies between `from` and `to`, a step away.
    pub(crate) fn railed(&self, from: Spot, to: Vec2) -> bool {
        if self.bridges.is_empty() {
            return false;
        }
        let (x, y) = self.cell(to);
        // Whoever is on it gets off.
        if (x, y) == self.cell(from.at) {
            return false;
        }
        let to = self.bridges[(y * self.w + x) as usize];
        match self.side(from) {
            Side::Ground => matches!(to, Cell::Deck | Cell::Rail),
            Side::End => to == Cell::Rail,
            Side::Deck => matches!(to, Cell::Ground | Cell::Rail),
        }
    }

    /// Where one from `from` is at `to`, a step away: on the same level.
    pub(crate) fn onward(&self, from: Spot, to: Vec2) -> Spot {
        self.level(to, self.side(from))
    }

    /// `at` on `side`.
    pub(crate) fn level(&self, at: Vec2, side: Side) -> Spot {
        let (x, y) = self.cell(at);
        let over = self.bridges.get((y * self.w + x) as usize) == Some(&Cell::Over);
        Spot { at, under: over && side == Side::Ground }
    }

    /// This grid, but the nearest free cell is found however far off it is: water lies where it
    /// lies.
    pub(crate) fn far_seeing(self) -> Grid {
        Grid { far: true, ..self }
    }

    /// The cell nearest `c` that is `fit`, anywhere on the grid.
    fn nearest(&self, c: (i32, i32), fit: impl Fn(i32, i32) -> bool) -> Option<(i32, i32)> {
        let mut best: Option<(i32, i32, i32)> = None;
        for r in 1..=self.w.max(self.h) {
            // A corner of a ring is further off than the sides of those outside it.
            if best.is_some_and(|b| r * r > b.0) {
                break;
            }
            for k in -r..=r {
                for (dx, dy) in [(k, -r), (k, r), (-r, k), (r, k)] {
                    let (x, y, off) = (c.0 + dx, c.1 + dy, dx * dx + dy * dy);
                    if best.is_none_or(|b| (off, y, x) < b) && fit(x, y) {
                        best = Some((off, y, x));
                    }
                }
            }
        }
        best.map(|(_, y, x)| (x, y))
    }

    /// The connected area cell `i` belongs to, 0 for a blocked one.
    pub(crate) fn area_of(&self, i: usize) -> u32 {
        self.area[i]
    }

    fn area_at(&self, p: Spot) -> u32 {
        self.area[self.node(p)]
    }

    pub(crate) fn blocked_at(&self, p: Vec2) -> bool {
        let (x, y) = self.cell(p);
        self.blocked(x, y)
    }

    /// Whether `a` and `b` lie in free cells of one area. No, before the first step has laid the grid.
    pub(crate) fn same_area(&self, a: impl Into<Spot>, b: impl Into<Spot>) -> bool {
        let (a, b) = (a.into(), b.into());
        !self.area.is_empty() && self.area_at(a) != 0 && self.area_at(a) == self.area_at(b)
    }

    /// The centres of the free cells of the area `p` lies in.
    pub(crate) fn area_cells(&self, p: Vec2) -> impl Iterator<Item = Vec2> + '_ {
        let want = self.area_at(p.into());
        let all =
            self.area[..(self.w * self.h) as usize].iter().enumerate().filter(move |&(_, &a)| want != 0 && a == want);
        all.map(|(i, _)| Self::centre(i as i32 % self.w, i as i32 / self.w))
    }

    fn cell_of(v: Fx) -> i32 {
        (v.floor_int().max(0) / CELL) as i32
    }

    /// Cells across and down for a `width`×`height` map.
    pub fn dims(width: Fx, height: Fx) -> (usize, usize) {
        ((width.floor_int() / CELL + 1) as usize, (height.floor_int() / CELL + 1) as usize)
    }

    pub fn centre(cx: i32, cy: i32) -> Vec2 {
        let half = Fx::from_ratio(CELL, 2);
        Vec2::new(Fx::from_int(cx as i64 * CELL) + half, Fx::from_int(cy as i64 * CELL) + half)
    }

    pub fn cell(&self, p: Vec2) -> (i32, i32) {
        (Self::cell_of(p.x).min(self.w - 1), Self::cell_of(p.y).min(self.h - 1))
    }

    pub fn blocked(&self, cx: i32, cy: i32) -> bool {
        cx < 0 || cy < 0 || cx >= self.w || cy >= self.h || self.blocked[(cy * self.w + cx) as usize]
    }

    /// Whether any cell in the box spanned by cells `a` and `b` (inclusive, both on the grid)
    /// is blocked.
    pub fn any_blocked_in(&self, a: (i32, i32), b: (i32, i32)) -> bool {
        self.any_in(&self.sums, a, b)
    }

    /// The same for cells of bridges.
    fn any_bridge_in(&self, a: (i32, i32), b: (i32, i32)) -> bool {
        !self.bridges.is_empty() && self.any_in(&self.bridged, a, b)
    }

    fn any_in(&self, sums: &[u32], a: (i32, i32), b: (i32, i32)) -> bool {
        let (x0, x1) = (a.0.min(b.0) as usize, a.0.max(b.0) as usize + 1);
        let (y0, y1) = (a.1.min(b.1) as usize, a.1.max(b.1) as usize + 1);
        let s = |x: usize, y: usize| sums.get(y * (self.w + 1) as usize + x).copied().unwrap_or(0);
        s(x1, y1) + s(x0, y0) != s(x0, y1) + s(x1, y0)
    }

    /// Whether the straight segment `a`→`b` crosses only free cells, apart from the cells at its ends (a
    /// unit may stand at, and arrive at, an obstacle's edge), and ends on the level `b` is on.
    pub(crate) fn straight(&self, a: Spot, b: Spot) -> bool {
        let (ca, cb) = (self.cell(a.at), self.cell(b.at));
        if self.bridged_on(a.at, b.at) {
            let (there, goal) = (self.pass(self.node(a), a.at, b.at), self.node(b));
            return there == Some(goal);
        }
        // Every sampled point lies between `a` and `b` on both axes, so its cell is inside
        // the box of the end cells: a box with nothing blocked needs no sampling.
        if !self.any_blocked_in(ca, cb) {
            return true;
        }
        let steps = (a.at.distance(b.at).floor_int() / CELL).max(1);
        (1..steps).all(|k| {
            let c = self.cell(a.at + (b.at - a.at).scale(Fx::from_ratio(k, steps)));
            c == ca || c == cb || !self.blocked(c.0, c.1)
        })
    }

    /// Whether a bridge lies between `a` and `b` and there is no straight way over it, under it or past it.
    pub(crate) fn fenced(&self, a: Spot, b: Spot) -> bool {
        self.bridged_on(a.at, b.at) && !self.straight(a, b)
    }

    /// Where one at `from` comes out that goes straight to `to`, or about there if something is between.
    pub(crate) fn along(&self, from: Spot, to: Vec2) -> Spot {
        if self.bridges.is_empty() {
            return to.into();
        }
        let node = self.pass(self.node(from), from.at, to);
        self.level(
            to,
            node.map_or(self.side(from), |i| if i >= self.bridges.len() { Side::Ground } else { Side::Deck }),
        )
    }

    /// Whether a straight walk between two nodes crosses only free cells (supercover line, so
    /// a diagonal that grazes a blocked corner counts as blocked).
    fn line_free(&self, a: usize, b: usize) -> bool {
        let (ca, cb) = (self.cell_of_node(a), self.cell_of_node(b));
        if a < (self.w * self.h) as usize && !self.any_bridge_in(ca, cb) {
            return self.clear(ca, cb);
        }
        let (from, to) = (Self::centre(ca.0, ca.1), Self::centre(cb.0, cb.1));
        if self.bridged_on(from, to) {
            return self.pass(a, from, to) == Some(b);
        }
        self.walk(a, cb) == Some(b)
    }

    /// The node that one gets to from node `a` who goes straight from `from`, which lies in it, to `to`, over
    /// every cell the line touches: a railing must not catch him at a corner. What is in the way in the last of
    /// them doesn't count, as in `straight`.
    fn pass(&self, a: usize, from: Vec2, to: Vec2) -> Option<usize> {
        let (mut at, mut c, b) = (a, self.cell(from), self.cell(to));
        for next in self.line(from, to) {
            at = if next.0 != c.0 && next.1 != c.1 {
                self.cut(at, c, next)?
            } else {
                self.step(at, next).or_else(|| {
                    let end = next == b && self.blocked(next.0, next.1);
                    end.then(|| self.node(self.level(Self::centre(next.0, next.1), self.side_of(at))))
                })?
            };
            c = next;
        }
        Some(at)
    }

    /// The straight line from `from` to `to`, cell by cell.
    fn line(&self, from: Vec2, to: Vec2) -> Line {
        let (c, b, d) = (self.cell(from), self.cell(to), to - from);
        // How far along the line the next edge is on either axis, both times the same factor.
        let edge =
            |c: i32, v: Fx, d: Fx| (Fx::from_int((c as i64 + (d > Fx::ZERO) as i64) * CELL) - v).0.unsigned_abs();
        let (dx, dy) = (d.x.0.unsigned_abs() as u128, d.y.0.unsigned_abs() as u128);
        let cell = Fx::from_int(CELL).0.unsigned_abs() as u128;
        Line {
            at: c,
            end: b,
            by: ((b.0 - c.0).signum(), (b.1 - c.1).signum()),
            next: (edge(c.0, from.x, d.x) as u128 * dy, edge(c.1, from.y, d.y) as u128 * dx),
            each: (cell * dy, cell * dx),
        }
    }

    /// Whether the straight line from `from` to `to` leads over, under or along a bridge.
    fn bridged_on(&self, from: Vec2, to: Vec2) -> bool {
        let (mut c, b) = (self.cell(from), self.cell(to));
        if !self.any_bridge_in(c, b) {
            return false;
        }
        let bridge = |x: i32, y: i32| self.bridges[(y * self.w + x) as usize] != Cell::Ground;
        if bridge(c.0, c.1) {
            return true;
        }
        for next in self.line(from, to) {
            // Past a corner it touches the cells on either side of that.
            if bridge(next.0, next.1) || bridge(next.0, c.1) || bridge(c.0, next.1) {
                return true;
            }
            c = next;
        }
        false
    }

    /// The node a diagonal step from node `i` in cell `c` to cell `to` leads to, if it is the same by way of
    /// either cell beside it.
    fn cut(&self, i: usize, c: (i32, i32), to: (i32, i32)) -> Option<usize> {
        let j = self.step(i, to)?;
        if self.bridges.is_empty() {
            return (!self.blocked(to.0, c.1) && !self.blocked(c.0, to.1)).then_some(j);
        }
        let by = |side| self.step(i, side).and_then(|s| self.step(s, to));
        (by((to.0, c.1)) == Some(j) && by((c.0, to.1)) == Some(j)).then_some(j)
    }

    /// Whether a walk from cell `a` to cell `b` leads through free cells only, where there is no bridge.
    fn clear(&self, a: (i32, i32), b: (i32, i32)) -> bool {
        let (mut x, mut y) = a;
        let (dx, dy) = ((b.0 - x).abs(), (b.1 - y).abs());
        let (sx, sy) = ((b.0 - x).signum(), (b.1 - y).signum());
        let mut err = dx - dy;
        loop {
            if self.blocked(x, y) {
                return false;
            }
            if (x, y) == b {
                return true;
            }
            let e2 = 2 * err;
            let (go_x, go_y) = (e2 > -dy, e2 < dx);
            // Exact corner: both side cells must be free too.
            if go_x && go_y && (self.blocked(x + sx, y) || self.blocked(x, y + sy)) {
                return false;
            }
            if go_x {
                err -= dy;
                x += sx;
            }
            if go_y {
                err += dx;
                y += sy;
            }
        }
    }

    /// The node in cell `b` that such a walk from node `a` ends at, if nothing is in its way.
    fn walk(&self, a: usize, b: (i32, i32)) -> Option<usize> {
        let (mut at, (mut x, mut y)) = (a, self.cell_of_node(a));
        if self.blocked(x, y) {
            return None;
        }
        let (dx, dy) = ((b.0 - x).abs(), (b.1 - y).abs());
        let (sx, sy) = ((b.0 - x).signum(), (b.1 - y).signum());
        let mut err = dx - dy;
        while (x, y) != b {
            let e2 = 2 * err;
            match (e2 > -dy, e2 < dx) {
                (true, true) => {
                    // Exact corner: both side cells must be free too.
                    self.step(at, (x + sx, y))?;
                    self.step(at, (x, y + sy))?;
                    err += dx - dy;
                    x += sx;
                    y += sy;
                }
                (true, false) => {
                    err -= dy;
                    x += sx;
                }
                (false, _) => {
                    err += dx;
                    y += sy;
                }
            }
            at = self.step(at, (x, y))?;
        }
        Some(at)
    }

    /// Path from `from` to the nearest free cell that satisfies `goal`, as world-space turning
    /// points (excluding the start, ending at `end` when it is in sight). `goal(cell_centre)`
    /// decides arrival; `end` is where the unit finally steers. When no goal cell is
    /// reachable, the route ends at the reachable cell closest to `end`. `None` only when the
    /// unit stands deep inside blocked cells.
    pub fn find(&self, from: impl Into<Spot>, end: impl Into<Spot>, goal: impl Fn(Spot) -> bool) -> Option<Vec<Vec2>> {
        self.search(from, end, goal, |_| 1).map(|(way, _)| way.into_iter().map(|p| p.at).collect())
    }

    /// The way from `from` to `to` for a road that takes up `half` on either side: round about
    /// rather than through a gap too narrow for it, but not at any price. `None` if there is none.
    pub(crate) fn road(&self, from: Vec2, to: Vec2, half: Fx) -> Option<Vec<Vec2>> {
        let r = (half.floor_int() / CELL + 1) as i32;
        // The cells at either end lie at a building's edge.
        let (a, b) = (self.cell(from), self.cell(to));
        let near = |c: (i32, i32), e: (i32, i32)| (c.0 - e.0).abs().max((c.1 - e.1).abs()) <= r + 1;
        let toll = |i: usize| {
            let c = self.cell_of_node(i);
            let edge = |v: i32, size: i32| v.clamp(0, size - 1);
            let (low, high) =
                ((edge(c.0 - r, self.w), edge(c.1 - r, self.h)), (edge(c.0 + r, self.w), edge(c.1 + r, self.h)));
            let tight = self.any_blocked_in(low, high) || self.any_bridge_in(low, high) && self.hemmed(i, low, high);
            if near(c, a) || near(c, b) || !tight { 1 } else { 5 }
        };
        let goal = |c: Spot| c.at.distance(to) <= Fx::from_int(CELL);
        // Without one it would search all there is to find that out.
        let area = self.area_of(self.nearest_free(from.into())?);
        let joined = |c: (i32, i32)| {
            let each = [Side::Ground, Side::Deck].into_iter().filter_map(|s| self.node_on(c, s));
            each.into_iter().any(|i| self.area_of(i) == area && goal(self.spot(i)))
        };
        if !(-2..=2).any(|dy| (-2..=2).any(|dx| joined((b.0 + dx, b.1 + dy)))) {
            return None;
        }
        let (way, there) = self.search(from, to, goal, toll)?;
        there.then(|| way.into_iter().map(|p| p.at).collect())
    }

    /// Whether a railing runs between node `i` and a cell of the box from `low` to `high`.
    fn hemmed(&self, i: usize, low: (i32, i32), high: (i32, i32)) -> bool {
        let side = self.side_of(i);
        (low.1..=high.1).any(|y| (low.0..=high.0).any(|x| self.node_on((x, y), side).is_none()))
    }

    /// `find` where a step to node `i` costs `toll(i)` times as much; also whether it gets there.
    pub(crate) fn search(
        &self,
        from: impl Into<Spot>,
        end: impl Into<Spot>,
        goal: impl Fn(Spot) -> bool,
        toll: impl Fn(usize) -> i32,
    ) -> Option<(Vec<Spot>, bool)> {
        let (start, end) = (self.nearest_free(from.into())?, end.into());
        let target = self.cell(end.at);
        let h = |(x, y): (i32, i32)| {
            let (dx, dy) = ((x - target.0).abs(), (y - target.1).abs());
            10 * dx.max(dy) + 4 * dx.min(dy)
        };
        let (n, cells) = (self.nodes(), (self.w * self.h) as usize);
        let mut g = vec![i32::MAX; n];
        let mut closed = vec![false; n];
        let mut parent = vec![u32::MAX; n];
        let mut open = BinaryHeap::new();
        g[start] = 0;
        // Closest expanded cell to `end` (lowest h, then index), the fallback destination.
        let first = h(self.cell_of_node(start));
        let mut best = (first, start);
        // Max-heap of (−f, −h, −index): lowest f, then lowest h, then lowest index first.
        open.push((-first, -first, -(start as i64)));
        while let Some((_, _, neg_i)) = open.pop() {
            let i = (-neg_i) as usize;
            if closed[i] {
                continue;
            }
            closed[i] = true;
            let c = self.cell_of_node(i);
            // Nothing but ground round it: whatever isn't blocked can be walked.
            let inner = (1..self.w - 1).contains(&c.0) && (1..self.h - 1).contains(&c.1);
            let inner = inner && i < cells && self.beside.get(i) != Some(&true);
            if goal(Spot { at: Self::centre(c.0, c.1), under: i >= cells }) {
                return Some((self.smooth(start, i, &parent, Some(end), &toll), true));
            }
            best = best.min((h(c), i));
            for (dx, dy, cost) in
                [(1, 0, 10), (-1, 0, 10), (0, 1, 10), (0, -1, 10), (1, 1, 14), (1, -1, 14), (-1, 1, 14), (-1, -1, 14)]
            {
                let nb = (c.0 + dx, c.1 + dy);
                let way = if inner {
                    let free = |dx: i32, dy: i32| !self.blocked[(i as i32 + dy * self.w + dx) as usize];
                    let cuts = dx != 0 && dy != 0 && !(free(dx, 0) && free(0, dy));
                    (free(dx, dy) && !cuts).then(|| (i as i32 + dy * self.w + dx) as usize)
                } else if dx != 0 && dy != 0 {
                    self.cut(i, c, nb)
                } else {
                    self.step(i, nb)
                };
                let Some(j) = way else { continue };
                let ng = g[i] + cost * toll(j);
                if ng < g[j] {
                    g[j] = ng;
                    parent[j] = i as u32;
                    open.push((-(ng + h(nb)), -h(nb), -(j as i64)));
                }
            }
        }
        Some((self.smooth(start, best.1, &parent, None, &toll), false))
    }

    /// The centre of the nearest free cell to `p`, or `p` itself when its own cell is free (or
    /// nothing free is near). Move destinations are snapped with this, so a route can end there.
    pub fn free_point(&self, p: Vec2) -> Vec2 {
        let c = self.cell(p);
        match self.free_cell(c, |x, y| !self.blocked(x, y)) {
            Some(f) if f != c => Self::centre(f.0, f.1),
            _ => p,
        }
    }

    /// The same for a spot on the same level as `from`, which is beside it, where there is one.
    pub(crate) fn free_beside(&self, p: Vec2, from: Spot) -> Spot {
        let (c, side) = (self.cell(p), self.side(from));
        match self.free_cell(c, |x, y| self.node_on((x, y), side).is_some()) {
            Some(f) if f != c => self.level(Self::centre(f.0, f.1), side),
            Some(_) => self.level(p, side),
            None => self.free_point(p).into(),
        }
    }

    /// The deck nearest `p`, at most so far off as a railing is wide.
    pub(crate) fn on_deck(&self, p: Vec2) -> Option<Spot> {
        let near = Self::ring(self.cell(p), 3, |x, y| self.node_on((x, y), Side::Deck).is_some())?;
        Some(Self::centre(near.0, near.1).into())
    }

    /// Like `free_point`, but only cells a unit standing at `from` can walk to count: a free
    /// cell in a pocket walled in by buildings is no destination. `p` itself when its cell
    /// is reachable; `free_point(p)` when nothing reachable is near (or `from` is walled in).
    pub fn reachable_point(&self, p: impl Into<Spot>, from: impl Into<Spot>) -> Spot {
        let p = p.into();
        self.reachable_on(p.at, self.side(p), from.into())
    }

    /// The same for a place at `p` or near it on `side`, or on any where that has none.
    pub(crate) fn reachable_on(&self, p: Vec2, side: Side, from: Spot) -> Spot {
        let Some(f) = self.nearest_free(from) else { return self.free_point(p).into() };
        let (c, want) = (self.cell(p), self.area[f]);
        let on = |side: Side| {
            let reachable = |x: i32, y: i32| self.node_on((x, y), side).is_some_and(|i| self.area[i] == want);
            if reachable(c.0, c.1) {
                return Some(self.level(p, side));
            }
            let near = if self.far { self.nearest(c, reachable) } else { Self::ring(c, 32, reachable) };
            near.map(|(x, y)| self.level(Self::centre(x, y), side))
        };
        // Level with both is whatever is there; where there are two, that on top.
        let any = || self.bridged().then(|| on(Side::End)).flatten();
        on(side).or_else(any).unwrap_or_else(|| if self.far { p } else { self.free_point(p) }.into())
    }

    /// The node nearest to `p` that is free, on its level if there is one near, for starts inside a grown
    /// obstacle.
    fn nearest_free(&self, p: Spot) -> Option<usize> {
        let (c, side) = (self.cell(p.at), self.side(p));
        if !self.blocked(c.0, c.1) {
            return Some(self.node(p));
        }
        let fit = |side: Side| move |x: i32, y: i32| self.node_on((x, y), side).is_some();
        let on = |side: Side| self.free_cell(c, fit(side)).and_then(|f| self.node_on(f, side));
        // Not one past a railing, which it couldn't get to.
        let clear = |x: i32, y: i32| fit(side)(x, y) && !self.bridged_on(p.at, Self::centre(x, y));
        let near = (side == Side::Ground && self.bridged()).then(|| self.free_cell(c, clear)).flatten();
        near.and_then(|f| self.node_on(f, side)).or_else(|| on(side)).or_else(|| on(Side::End))
    }

    /// Nearest `fit` cell to `c` (ring search).
    fn free_cell(&self, c: (i32, i32), fit: impl Fn(i32, i32) -> bool) -> Option<(i32, i32)> {
        if fit(c.0, c.1) {
            return Some(c);
        }
        if self.far { self.nearest(c, fit) } else { Self::ring(c, 16, fit) }
    }

    /// The first `fit` cell on the rings round `c` up to `far`.
    fn ring(c: (i32, i32), far: i32, fit: impl Fn(i32, i32) -> bool) -> Option<(i32, i32)> {
        for r in 1..far {
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx.abs().max(dy.abs()) == r && fit(c.0 + dx, c.1 + dy) {
                        return Some((c.0 + dx, c.1 + dy));
                    }
                }
            }
        }
        None
    }

    /// Walks the parent chain back to `start` and keeps only the cells needed to stay in
    /// line of sight, then appends `end` (or the goal cell's centre when there is none).
    fn smooth(
        &self,
        start: usize,
        goal: usize,
        parent: &[u32],
        end: Option<Spot>,
        toll: &impl Fn(usize) -> i32,
    ) -> Vec<Spot> {
        let mut cells = vec![goal];
        let mut i = goal;
        while parent[i] != u32::MAX {
            i = parent[i] as usize;
            cells.push(i);
        }
        cells.reverse();
        debug_assert_eq!(cells[0], start);
        let mut out = Vec::new();
        let mut anchor = 0;
        let mut k = 1;
        // A short cut mustn't cost more than the way round.
        let count = (self.w * self.h) as usize;
        let worth = |a: usize, k: usize| {
            let dear = cells[a..=k].iter().map(|&c| toll(c)).max().unwrap_or(1);
            if dear > 1 {
                return true;
            }
            let (from, to) = (self.spot(cells[a]), self.spot(cells[k]).at);
            let steps = (from.at.distance(to).floor_int() / CELL).max(1);
            if cells[a] < count && !self.any_bridge_in(self.cell(from.at), self.cell(to)) {
                return (1..steps).all(|s| {
                    let (x, y) = self.cell(from.at + (to - from.at).scale(Fx::from_ratio(s, steps)));
                    toll((y * self.w + x) as usize) == 1
                });
            }
            let mut at = from;
            let mut cheap = |s| {
                at = self.onward(at, from.at + (to - from.at).scale(Fx::from_ratio(s, steps)));
                toll(self.node(at)) == 1
            };
            (1..steps).all(&mut cheap)
        };
        while k < cells.len() {
            if !self.line_free(cells[anchor], cells[k]) || !worth(anchor, k) {
                anchor = k - 1;
                out.push(self.spot(cells[anchor]));
            }
            k += 1;
        }
        // Steer to `end` only if it's in sight of the last turning point; else stop at the goal cell.
        let last = cells[anchor];
        match end {
            Some(end) if self.line_free(last, self.node(end)) => out.push(end),
            _ => out.push(self.spot(goal)),
        }
        out
    }
}

/// Smallest-first priority helper kept for clarity in tests.
#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: i64, y: i64) -> Vec2 {
        Vec2::from_int(x, y)
    }

    fn round(at: Vec2, r: i64) -> Obstacle {
        Obstacle { at, radius: Fx::from_int(r), half: [Fx::ZERO; 2], ahead: v(0, 1) }
    }

    /// A long building that stands at an angle blocks the ground under it and no more.
    #[test]
    fn a_turned_box_blocks_what_it_covers() {
        let ahead = crate::fixed::Angle::degrees(45).ahead();
        let house = Obstacle { at: v(50, 50), radius: Fx::ONE, half: [Fx::from_int(3), Fx::from_int(15)], ahead };
        let grid = Grid::new(Fx::from_int(100), Fx::from_int(100), &[house], &[]);
        let blocked = |x, y| {
            let c = grid.cell(v(x, y));
            grid.blocked(c.0, c.1)
        };
        assert!(blocked(58, 58) && blocked(42, 42), "along it");
        assert!(!blocked(58, 42) && !blocked(42, 58), "beside it");
        assert!(!blocked(65, 65), "past its end");
    }

    #[test]
    fn walks_around_a_wall_of_buildings_and_is_deterministic() {
        // Three overlapping buildings form a wall across x = 50 between y = 20 and y = 80.
        let wall = [round(v(50, 30), 10), round(v(50, 50), 10), round(v(50, 70), 10)];
        let grid = Grid::new(Fx::from_int(100), Fx::from_int(100), &wall, &[]);
        let (from, to) = (v(20, 50), v(80, 50));
        let path = grid.find(from, to, |c| c.at.distance(to) <= Fx::from_int(2)).expect("a way around");
        assert_eq!(*path.last().unwrap(), to);
        // Every leg stays clear of every building (radius + unit radius).
        let mut prev = from;
        for &p in &path {
            for k in 0..=20 {
                let q = prev + (p - prev).scale(Fx::from_ratio(k, 20));
                for &Obstacle { at: c, radius: r, .. } in &wall {
                    assert!(q.distance(c) >= r + Fx::from_int(1), "leg {prev:?}->{p:?} enters {c:?} at {q:?}");
                }
            }
            prev = p;
        }
        assert!(path.len() >= 2, "goes around, not through: {path:?}");
        assert_eq!(grid.find(from, to, |c| c.at.distance(to) <= Fx::from_int(2)), Some(path));
    }

    /// A long box turned a quarter lies across, and one turned an eighth along the diagonal.
    #[test]
    fn a_turned_box_blocks_where_it_lies() {
        let long = |d| Obstacle {
            at: v(50, 50),
            radius: Fx::from_int(4),
            half: [Fx::from_int(6), Fx::from_int(20)],
            ahead: Angle::degrees(d).ahead(),
        };
        let grid = |d| Grid::new(Fx::from_int(100), Fx::from_int(100), &[long(d)], &[]);
        let at = |g: &Grid, x, y| {
            let c = g.cell(v(x, y));
            g.blocked(c.0, c.1)
        };
        let spots = |g: &Grid| [at(g, 50, 66), at(g, 66, 50), at(g, 62, 62), at(g, 62, 38)];
        assert_eq!(spots(&grid(0)), [true, false, false, false]);
        assert_eq!(spots(&grid(90)), [false, true, false, false]);
        assert_eq!(spots(&grid(45)), [false, false, true, false]);
        assert_eq!(spots(&grid(135)), [false, false, false, true]);
    }

    #[test]
    fn open_ground_is_a_single_straight_leg() {
        let grid = Grid::new(Fx::from_int(100), Fx::from_int(100), &[], &[]);
        let to = v(90, 10);
        assert_eq!(grid.find(v(5, 95), to, |c| c.at.distance(to) <= Fx::from_int(2)), Some(vec![to]));
    }

    #[test]
    fn box_test_matches_a_scan_of_every_cell() {
        let rocks = [round(v(30, 20), 5), round(v(70, 60), 3)];
        let grid = Grid::new(Fx::from_int(100), Fx::from_int(80), &rocks, &[]);
        let cells: Vec<(i32, i32)> =
            (0..grid.h).step_by(3).flat_map(|y| (0..grid.w).step_by(3).map(move |x| (x, y))).collect();
        let (mut hits, mut misses) = (0, 0);
        for &a in &cells {
            for &b in cells.iter().step_by(7) {
                let scan =
                    (a.1.min(b.1)..=a.1.max(b.1)).any(|y| (a.0.min(b.0)..=a.0.max(b.0)).any(|x| grid.blocked(x, y)));
                assert_eq!(grid.any_blocked_in(a, b), scan, "{a:?}..{b:?}");
                if scan { hits += 1 } else { misses += 1 }
            }
        }
        assert!(hits > 100 && misses > 100, "both outcomes covered: {hits}/{misses}");
    }

    #[test]
    fn enclosed_goals_route_to_the_closest_reachable_cell() {
        // A ring of buildings around (50,50) with the goal in its centre.
        let ring: Vec<_> = (0..16)
            .map(|k| {
                let a = k as f64 * std::f64::consts::TAU / 16.0;
                round(v(50 + (a.cos() * 20.0) as i64, 50 + (a.sin() * 20.0) as i64), 6)
            })
            .collect();
        let grid = Grid::new(Fx::from_int(100), Fx::from_int(100), &ring, &[]);
        let to = v(50, 50);
        let path = grid.find(v(5, 5), to, |c| c.at.distance(to) <= Fx::from_int(2)).expect("a partial route");
        let stop = *path.last().unwrap();
        let c = grid.cell(stop);
        assert!(!grid.blocked(c.0, c.1), "stops on a free cell: {stop:?}");
        // Outside the ring (radius 20 + 6 + clearance), as close to it as the free cells allow.
        let d = stop.distance(to);
        assert!(d > Fx::from_int(26) && d < Fx::from_int(32), "stops just outside the ring, {d:?} from the goal");
    }

    #[test]
    fn impassable_terrain_is_walked_around() {
        // A river of terrain cells across the whole map at x = 48..52 except a ford at the top.
        let (w, h) = Grid::dims(Fx::from_int(100), Fx::from_int(100));
        let terrain: Vec<bool> = (0..w * h).map(|i| (24..=26).contains(&(i % w)) && i / w > 5).collect();
        let grid = Grid::new(Fx::from_int(100), Fx::from_int(100), &[], &terrain);
        let (from, to) = (v(20, 80), v(80, 80));
        let path = grid.find(from, to, |c| c.at.distance(to) <= Fx::from_int(2)).unwrap();
        assert_eq!(*path.last().unwrap(), to);
        assert!(path.iter().any(|p| p.y < Fx::from_int(14)), "crosses at the ford: {path:?}");
    }

    #[test]
    fn a_spot_in_a_walled_pocket_snaps_to_one_the_unit_can_reach() {
        // The same ring as above: (50,50) is free but walled in.
        let ring: Vec<_> = (0..16)
            .map(|k| {
                let a = k as f64 * std::f64::consts::TAU / 16.0;
                round(v(50 + (a.cos() * 20.0) as i64, 50 + (a.sin() * 20.0) as i64), 6)
            })
            .collect();
        let grid = Grid::new(Fx::from_int(100), Fx::from_int(100), &ring, &[]);
        let inside = v(50, 50);
        assert_eq!(grid.free_point(inside), inside, "free, so free_point keeps it");
        let outside = grid.reachable_point(inside, v(5, 5)).at;
        // `find` stops within the goal's reach (2), so a route ends at or just short of it.
        let path = grid.find(v(5, 5), outside, |c| c.at.distance(outside) <= Fx::from_int(2)).unwrap();
        let end = *path.last().unwrap();
        assert!(end.distance(outside) <= Fx::from_int(2), "a route reaches the snapped spot: {path:?}");
        assert!(outside.distance(inside) > Fx::from_int(26), "outside the ring: {outside:?}");
        // From inside the ring, the spot itself is reachable and kept.
        assert_eq!(grid.reachable_point(inside, v(52, 48)).at, inside);
    }
}
