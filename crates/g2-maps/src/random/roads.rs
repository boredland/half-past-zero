//! Roads: a net over a coarse lattice from start to start and to whatever is worth going to. Only
//! the picture has them, but they lie the same for both sides.

use std::collections::BTreeSet;

use g2_sim::Angle;

use super::grid::{P, Reach};
use super::places::Ground;
use super::{Size, WORLD};

/// How far apart the lattice's points are.
const STEP: i64 = 5 * WORLD;

pub(super) struct Roads {
    size: Size,
    w: usize,
    /// Neighbouring points a road joins, the lesser first.
    joined: BTreeSet<(usize, usize)>,
}

impl Roads {
    /// Joins `starts`, then each of `to` (in the first half) to what there is.
    pub fn new(size: Size, ground: &Ground, starts: [P; 2], to: &[P], rough: impl Fn(P) -> i64) -> Roads {
        let (w, h) = ((size.w() / STEP + 1) as usize, (size.h() / STEP + 1) as usize);
        let mut roads = Roads { size, w, joined: BTreeSet::new() };
        // Roads keep off the cliffs and don't run straight.
        let toll: Vec<Option<i64>> = (0..w * h)
            .map(|i| {
                let p = roads.at(i);
                let room = if size.inside(p, 8 * WORLD) { ground.room_at(p) } else { 0 };
                (room > 4 * WORLD).then(|| 20 + (12 * WORLD - room).max(0) / 6 + rough(p))
            })
            .collect();
        let [a, b] = starts.map(|s| roads.node(s));
        let mut used = BTreeSet::new();
        let across = Reach::from(&[a], w, w * h, |i| toll[i]);
        let middle = roads.node(size.middle());
        let through = across.cost[middle].zip(across.cost[b]).is_some_and(|(half, all)| half * 2 < all * 5 / 4);
        roads.lay(&across.way(if through { middle } else { b }), &mut used);
        for &p in to {
            let node = roads.node(p);
            let from: Vec<usize> = used.iter().copied().collect();
            let reach = Reach::from(&from, w, w * h, |i| toll[i]);
            if reach.cost[node].is_some() {
                roads.lay(&reach.way(node), &mut used);
            }
        }
        roads
    }

    fn at(&self, i: usize) -> P {
        P::new((i % self.w) as i64 * STEP, (i / self.w) as i64 * STEP)
    }

    fn node(&self, p: P) -> usize {
        ((p.y + STEP / 2) / STEP) as usize * self.w + ((p.x + STEP / 2) / STEP) as usize
    }

    fn lay(&mut self, way: &[usize], used: &mut BTreeSet<usize>) {
        let turn = |i: usize| self.node(self.size.turn(self.at(i)));
        let twin: Vec<usize> = way.iter().map(|&i| turn(i)).collect();
        for way in [way, &twin] {
            used.extend(way);
            self.joined.extend(way.windows(2).map(|s| (s[0].min(s[1]), s[0].max(s[1]))));
        }
    }

    fn next(&self, i: usize) -> Vec<usize> {
        let w = self.w;
        let round = [
            i.wrapping_sub(w + 1),
            i.wrapping_sub(w),
            i.wrapping_sub(w - 1),
            i.wrapping_sub(1),
            i + 1,
            i + w - 1,
            i + w,
            i + w + 1,
        ];
        round.into_iter().filter(|&j| self.joined.contains(&(i.min(j), i.max(j)))).collect()
    }

    /// How far `p` is from the middle of the nearest road.
    pub fn distance(&self, p: P) -> i64 {
        self.joined.iter().map(|&(a, b)| off(p, self.at(a), self.at(b))).min().unwrap_or(i64::MAX)
    }

    /// The way a road runs that comes by `p`.
    pub fn runs_at(&self, p: P) -> Option<Angle> {
        let i = self.node(p);
        let next = self.next(i);
        let (a, b) = (*next.first()?, *next.last()?);
        let from = if a == b { self.at(i) } else { self.at(a) };
        Some(from.to(self.at(b)).bearing())
    }

    /// The lattice points on a road.
    pub fn points(&self) -> impl Iterator<Item = P> + '_ {
        let all: BTreeSet<usize> = self.joined.iter().flat_map(|&(a, b)| [a, b]).collect();
        all.into_iter().map(|i| self.at(i))
    }

    /// The roads between one crossing or end and the next, as few straight pieces as follow them.
    pub fn lines(&self) -> Vec<Vec<P>> {
        let mut left = self.joined.clone();
        let nodes: BTreeSet<usize> = left.iter().flat_map(|&(a, b)| [a, b]).collect();
        let ends: Vec<usize> = nodes.iter().copied().filter(|&i| self.next(i).len() != 2).collect();
        let mut out = Vec::new();
        // From the crossings, and then what goes round without one.
        for i in ends.into_iter().chain(nodes) {
            for first in self.next(i) {
                if !left.remove(&(i.min(first), i.max(first))) {
                    continue;
                }
                let mut line = vec![i, first];
                loop {
                    let at = *line.last().unwrap();
                    let on = self.next(at);
                    let Some(&j) = on.iter().find(|&&j| on.len() == 2 && left.contains(&(at.min(j), at.max(j)))) else {
                        break;
                    };
                    left.remove(&(at.min(j), at.max(j)));
                    line.push(j);
                }
                let line: Vec<P> = line.into_iter().map(|i| self.at(i)).collect();
                out.push(straightened(&line, 3 * WORLD));
            }
        }
        out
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
