//! Whole-number geometry the generator works with: positions, noise, and distances on a grid.
//!
//! Lengths are in SAGE units (`SAGE_PER_WORLD` to a world unit) with y down the map, as the sim has
//! it. Nothing here is a float, and nothing depends on the order a hash map gives.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use g2_sim::Angle;
use g2_sim::rng::Pcg32;

/// A spot, or the way from one to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct P {
    pub x: i64,
    pub y: i64,
}

impl P {
    pub const fn new(x: i64, y: i64) -> P {
        P { x, y }
    }

    pub fn to(self, o: P) -> P {
        P::new(o.x - self.x, o.y - self.y)
    }

    pub fn plus(self, o: P) -> P {
        P::new(self.x + o.x, self.y + o.y)
    }

    pub fn far(self, o: P) -> i64 {
        let d = self.to(o);
        (d.x * d.x + d.y * d.y).isqrt()
    }

    /// Which way it points.
    pub fn bearing(self) -> Angle {
        g2_sim::Vec2::from_int(self.x, self.y).bearing()
    }

    /// How far it goes `ahead` (`way`), and to the side of that.
    pub fn along(self, way: Way) -> (i64, i64) {
        ((self.x * way.x + self.y * way.y) >> 16, (self.x * way.y - self.y * way.x) >> 16)
    }
}

/// A direction: a unit vector with 16 bits of fraction.
#[derive(Clone, Copy, Debug)]
pub(super) struct Way {
    x: i64,
    y: i64,
}

impl Way {
    pub fn of(a: Angle) -> Way {
        let v = a.ahead();
        Way { x: v.x.0, y: v.y.0 }
    }

    /// `ahead` along it and `aside` across, as `P::along` measures them.
    pub fn go(self, ahead: i64, aside: i64) -> P {
        P::new((self.x * ahead + self.y * aside) >> 16, (self.y * ahead - self.x * aside) >> 16)
    }
}

/// A number from `lo` to `hi`, both included.
pub(super) fn roll(rng: &mut Pcg32, lo: i64, hi: i64) -> i64 {
    lo + rng.below((hi - lo + 1) as u32) as i64
}

pub(super) fn shuffle<T>(rng: &mut Pcg32, of: &mut [T]) {
    for i in (1..of.len()).rev() {
        of.swap(i, rng.below(i as u32 + 1) as usize);
    }
}

// ---- noise ----------------------------------------------------------------------------------

/// The value of lattice point `(x, y)` in 0..=4095.
fn lattice(x: i64, y: i64, seed: u32) -> i64 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77) ^ seed;
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    ((h ^ (h >> 15)) & 4095) as i64
}

/// Value noise over a lattice `scale` apart, 0..=4095.
fn value(p: P, scale: i64, seed: u32) -> i64 {
    let split = |v: i64| {
        let t = v.rem_euclid(scale) * 4096 / scale;
        (v.div_euclid(scale), (t * t * (3 * 4096 - 2 * t)) >> 24)
    };
    let ((x, tx), (y, ty)) = (split(p.x), split(p.y));
    let row = |y: i64| {
        let (a, b) = (lattice(x, y, seed), lattice(x + 1, y, seed));
        a * 4096 + (b - a) * tx
    };
    let (top, low) = (row(y), row(y + 1));
    (top * 4096 + (low - top) * ty) >> 24
}

/// Layers of noise, each half as strong and wide as the one before: about -1000..=1000 round 0.
pub(super) fn noise(p: P, scale: i64, layers: u32, seed: u32) -> i64 {
    let (mut sum, mut all) = (0, 0);
    for k in 0..layers {
        let weight = 1 << (layers - 1 - k);
        sum += value(p, (scale >> k).max(1), seed.wrapping_add(k * 7919)) * weight;
        all += weight;
    }
    (sum / all - 2048) * 1000 / 1400
}

// ---- grids ----------------------------------------------------------------------------------

/// Chamfer distance, in fifths of a cell, from every cell of a grid `w` across to the nearest one
/// that is `set`; `FAR` without any. It is a true shortest way, so a turned grid gives it turned.
pub(super) const FAR: i32 = 1 << 20;

pub(super) fn distance(set: &[bool], w: usize) -> Vec<i32> {
    let h = set.len() / w;
    let mut d: Vec<i32> = set.iter().map(|&s| if s { 0 } else { FAR }).collect();
    let mut pass = |back: bool| {
        for k in 0..set.len() {
            let i = if back { set.len() - 1 - k } else { k };
            let (x, y) = ((i % w) as i32, (i / w) as i32);
            for (dx, dy, cost) in [(-1, 0, 5), (0, -1, 5), (-1, -1, 7), (1, -1, 7)] {
                let (nx, ny) = if back { (x - dx, y - dy) } else { (x + dx, y + dy) };
                if nx >= 0 && ny >= 0 && nx < w as i32 && ny < h as i32 {
                    d[i] = d[i].min(d[ny as usize * w + nx as usize] + cost);
                }
            }
        }
    };
    pass(false);
    pass(true);
    d
}

/// The cheapest ways from `from` over a grid `w` across. `cost` is that of entering a cell, for each
/// 10 of the way there (14 on a diagonal), or `None` where nothing goes. Diagonals don't cut corners.
pub(super) struct Reach {
    /// The cost of getting to each cell, `None` where nothing gets.
    pub cost: Vec<Option<i64>>,
    back: Vec<u32>,
}

impl Reach {
    pub fn from(from: &[usize], w: usize, n: usize, cost: impl Fn(usize) -> Option<i64>) -> Reach {
        let h = (n / w) as i32;
        let mut reach = Reach { cost: vec![None; n], back: vec![u32::MAX; n] };
        let mut heap = BinaryHeap::new();
        for &i in from {
            reach.cost[i] = Some(0);
            heap.push(Reverse((0i64, i as u32)));
        }
        while let Some(Reverse((c, i))) = heap.pop() {
            if reach.cost[i as usize] != Some(c) {
                continue;
            }
            let (x, y) = ((i as usize % w) as i32, (i as usize / w) as i32);
            let at = |dx: i32, dy: i32| {
                let (nx, ny) = (x + dx, y + dy);
                (nx >= 0 && ny >= 0 && nx < w as i32 && ny < h).then(|| ny as usize * w + nx as usize)
            };
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let Some((j, each)) = at(dx, dy).and_then(|j| Some((j, cost(j)?))) else { continue };
                let straight = dx == 0 || dy == 0;
                if !straight && [at(dx, 0), at(0, dy)].iter().any(|n| n.is_none_or(|n| cost(n).is_none())) {
                    continue;
                }
                let next = c + each * if straight { 10 } else { 14 };
                if reach.cost[j].is_none_or(|old| next < old) {
                    reach.cost[j] = Some(next);
                    reach.back[j] = i;
                    heap.push(Reverse((next, j as u32)));
                }
            }
        }
        reach
    }

    /// The cells from where it began to `to`.
    pub fn way(&self, to: usize) -> Vec<usize> {
        let mut way = vec![to];
        while let Some(&b) = self.back.get(*way.last().unwrap()).filter(|&&b| b != u32::MAX) {
            way.push(b as usize);
        }
        way.reverse();
        way
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_keeps_its_bounds_and_joins() {
        let (mut low, mut high) = (0, 0);
        for i in -3000..3000 {
            let n = noise(P::new(i, i * 3 % 977), 300, 3, 5);
            (low, high) = (low.min(n), high.max(n));
            let next = noise(P::new(i + 1, i * 3 % 977), 300, 3, 5);
            assert!((next - n).abs() < 60, "a step from {n} to {next} at {i}");
        }
        assert!(low < -500 && high > 500 && low >= -1500 && high <= 1500, "{low}..{high}");
    }

    #[test]
    fn distances_are_the_same_turned() {
        let set: Vec<bool> = (0..40 * 30).map(|i| lattice(i, 3, 9) < 60).collect();
        let turned: Vec<bool> = set.iter().rev().copied().collect();
        let back: Vec<i32> = distance(&turned, 40).into_iter().rev().collect();
        assert_eq!(distance(&set, 40), back);
    }
}
