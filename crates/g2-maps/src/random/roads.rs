//! Roads: a net from start to start and to whatever is worth going to. They are looked for on a coarse
//! lattice, over bridges and along streets that lie fixed, and then drawn as winding lines. Only the
//! picture has them, but they lie the same for both sides.

use std::collections::{BTreeMap, BTreeSet};

use g2_sim::Angle;

use super::grid::{P, Reach, noise};
use super::places::Ground;
use super::{Size, WORLD};

/// How far apart the lattice's points are.
const STEP: i64 = 5 * WORLD;

/// A road between one crossing or end and the next.
pub(super) struct Line {
    pub way: Vec<P>,
    /// Whether it is part of the way from start to start.
    pub main: bool,
}

pub(super) struct Roads {
    size: Size,
    w: usize,
    /// The points each point is joined to.
    net: BTreeMap<usize, BTreeSet<usize>>,
    /// Points that lie elsewhere than on the lattice: on bridges, in streets, at a road's end.
    exact: BTreeMap<usize, P>,
    /// Points of the main road, and those where a line has to keep its corner.
    main: BTreeSet<usize>,
    fixed: BTreeSet<usize>,
    pub lines: Vec<Line>,
}

impl Roads {
    /// Joins `starts` over what lies `fixed` (from end to end, both halves), then each of `to` (in the first
    /// half) to what there is.
    pub fn new(
        size: Size,
        ground: &Ground,
        starts: [P; 2],
        fixed: &[(P, P)],
        to: &[P],
        rough: impl Fn(P) -> i64,
        seed: u32,
    ) -> Roads {
        let (w, h) = ((size.w() / STEP + 1) as usize, (size.h() / STEP + 1) as usize);
        let mut roads = Roads {
            size,
            w,
            net: BTreeMap::new(),
            exact: BTreeMap::new(),
            main: BTreeSet::new(),
            fixed: BTreeSet::new(),
            lines: Vec::new(),
        };
        // Roads keep off the cliffs and the water and don't run straight.
        let toll: Vec<Option<i64>> = (0..w * h)
            .map(|i| {
                let p = roads.at(i);
                let room = if size.inside(p, 8 * WORLD) { ground.room_at(p) } else { 0 };
                // Through a gap only where there is no way round: this lattice is too coarse to miss one out.
                let tight = if room > 4 * WORLD { 0 } else { 150 };
                (room > WORLD).then(|| 20 + tight + (12 * WORLD - room).max(0) / 6 + rough(p))
            })
            .collect();
        let [a, b] = starts.map(|s| roads.node(s));
        for (node, p) in [a, b].into_iter().zip(starts) {
            roads.exact.insert(node, p);
        }
        for &(from, to) in fixed {
            let parts = (from.far(to) / (10 * WORLD)).max(1);
            let part = |k: i64| P::new(from.x + (to.x - from.x) * k / parts, from.y + (to.y - from.y) * k / parts);
            let nodes: Vec<usize> = (0..=parts).map(|k| roads.node(part(k))).collect();
            for (k, &i) in nodes.iter().enumerate() {
                roads.exact.insert(i, part(k as i64));
                roads.fixed.insert(i);
                roads.main.insert(i);
            }
            nodes.windows(2).filter(|n| n[0] != n[1]).for_each(|n| roads.join(n[0], n[1]));
        }
        // To the end of the bridge or the street that is nearest, or else through the middle, unless that is far round.
        let across = Reach::from(&[a], w, w * h, |i| toll[i]);
        let ends = fixed.iter().flat_map(|&(p, q)| [p, q]).map(|p| roads.node(p));
        let nearest = ends.filter_map(|i| Some((across.cost[i]?, i))).min();
        let middle = roads.node(size.middle());
        let through = across.cost[middle].zip(across.cost[b]).is_some_and(|(half, all)| half * 2 < all * 5 / 4);
        let first = nearest.map_or(if through { middle } else { b }, |n| n.1);
        if across.cost[first].is_some() {
            roads.lay(&across.way(first), true);
        }
        for &p in to {
            let node = roads.node(p);
            if roads.net.contains_key(&node) {
                continue;
            }
            // Out of the middle of a bridge nothing leads.
            let from: Vec<usize> =
                roads.net.keys().copied().filter(|&i| toll[i].is_some() || i == a || i == b).collect();
            let reach = Reach::from(&from, w, w * h, |i| toll[i]);
            if reach.cost[node].is_some() {
                let twin = roads.node(size.turn(p));
                roads.exact.insert(node, p);
                roads.exact.insert(twin, size.turn(p));
                roads.lay(&reach.way(node), false);
            }
        }
        roads.draw(ground, seed);
        roads
    }

    fn at(&self, i: usize) -> P {
        P::new((i % self.w) as i64 * STEP, (i / self.w) as i64 * STEP)
    }

    fn node(&self, p: P) -> usize {
        // Halfway between two it is the one farther out, so that both halves agree.
        let near = |v: i64, all: i64| ((v + STEP / 2 - (v * 2 < all) as i64) / STEP) as usize;
        near(p.y, self.size.h()) * self.w + near(p.x, self.size.w())
    }

    fn join(&mut self, a: usize, b: usize) {
        self.net.entry(a).or_default().insert(b);
        self.net.entry(b).or_default().insert(a);
    }

    fn lay(&mut self, way: &[usize], main: bool) {
        let turn = |i: usize| self.node(self.size.turn(self.at(i)));
        let twin: Vec<usize> = way.iter().map(|&i| turn(i)).collect();
        for way in [way, &twin] {
            way.windows(2).for_each(|s| self.join(s[0], s[1]));
            if main {
                self.main.extend(way);
            }
        }
    }

    /// Draws the lines: the lattice's points moved a little to either side and the corners between them
    /// worn off, wherever there is room.
    fn draw(&mut self, ground: &Ground, seed: u32) {
        let size = self.size;
        // One way for one half and the other way for the other, so that they still lie turned.
        let push =
            |p: P, k: u32| (noise(p, 210, 2, seed ^ k) - noise(size.turn(p), 210, 2, seed ^ k)) * 5 * WORLD / 1400;
        let free = |p: P| size.inside(p, 6 * WORLD) && ground.room_at(p) > 3 * WORLD;
        let spot = |i: usize| {
            self.exact.get(&i).copied().unwrap_or_else(|| {
                let p = self.at(i);
                let moved = p.plus(P::new(push(p, 1), push(p, 2)));
                if free(moved) { moved } else { p }
            })
        };
        let stops: Vec<usize> =
            self.net.iter().filter(|(i, n)| n.len() != 2 || self.fixed.contains(i)).map(|(&i, _)| i).collect();
        let mut left: BTreeSet<(usize, usize)> =
            self.net.iter().flat_map(|(&a, n)| n.iter().map(move |&b| (a.min(b), a.max(b)))).collect();
        let mut lines = Vec::new();
        // From the crossings, and then what goes round without one.
        for i in stops.iter().chain(self.net.keys()).copied() {
            for &first in &self.net[&i] {
                if !left.remove(&(i.min(first), i.max(first))) {
                    continue;
                }
                let mut line = vec![i, first];
                loop {
                    let at = *line.last().unwrap();
                    let on = &self.net[&at];
                    let next = on.iter().copied().find(|&j| left.contains(&(at.min(j), at.max(j))));
                    let Some(j) = next.filter(|_| on.len() == 2 && !self.fixed.contains(&at)) else { break };
                    left.remove(&(at.min(j), at.max(j)));
                    line.push(j);
                }
                let main = line.iter().all(|i| self.main.contains(i));
                let mut way: Vec<P> = line.into_iter().map(spot).collect();
                for _ in 0..7 {
                    let was = way.clone();
                    for (p, w) in way.iter_mut().skip(1).zip(was.windows(3)) {
                        let mean = |a: i64, b: i64, c: i64| (a + 2 * b + c) / 4;
                        let q = P::new(mean(w[0].x, w[1].x, w[2].x), mean(w[0].y, w[1].y, w[2].y));
                        if free(q) {
                            *p = q;
                        }
                    }
                }
                lines.push(Line { way: straightened(&way, WORLD / 2), main });
            }
        }
        self.lines = lines;
    }

    fn pieces(&self) -> impl Iterator<Item = (P, P)> + '_ {
        self.lines.iter().flat_map(|l| l.way.windows(2).map(|s| (s[0], s[1])))
    }

    /// How far `p` is from the middle of the nearest road.
    pub fn distance(&self, p: P) -> i64 {
        self.pieces().map(|(a, b)| off(p, a, b)).min().unwrap_or(i64::MAX)
    }

    /// The way the road runs that is nearest to `p`, if one comes by.
    pub fn runs_at(&self, p: P) -> Option<Angle> {
        let near = self.pieces().map(|(a, b)| (off(p, a, b), a, b)).min()?;
        (near.0 < 9 * WORLD).then(|| near.1.to(near.2).bearing())
    }

    /// Spots along the roads, close together.
    pub fn points(&self) -> impl Iterator<Item = P> + '_ {
        self.pieces().flat_map(|(a, b)| {
            let parts = (a.far(b) / (STEP / 5)).max(1);
            (0..=parts).map(move |k| P::new(a.x + (b.x - a.x) * k / parts, a.y + (b.y - a.y) * k / parts))
        })
    }
}

/// How far `p` is from the line between `a` and `b`.
fn off(p: P, a: P, b: P) -> i64 {
    let (d, q) = (a.to(b), a.to(p));
    let len = d.x * d.x + d.y * d.y;
    if len == 0 {
        return p.far(a);
    }
    let t = (q.x * d.x + q.y * d.y).clamp(0, len);
    p.far(P::new(a.x + d.x * t / len, a.y + d.y * t / len))
}

/// `line` with only the points it takes to stay within `by` of it.
pub(super) fn straightened(line: &[P], by: i64) -> Vec<P> {
    let (first, last) = (line[0], line[line.len() - 1]);
    let worst = (1..line.len().max(2) - 1)
        .max_by_key(|&k| if first == last { line[k].far(first) } else { off(line[k], first, last) });
    match worst {
        Some(k) if first == last || off(line[k], first, last) > by => {
            let mut out = straightened(&line[..=k], by);
            out.pop();
            out.extend(straightened(&line[k..], by));
            out
        }
        _ => vec![first, last],
    }
}
