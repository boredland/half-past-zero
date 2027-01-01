//! What sets one map apart from the next at first sight: its layout, its water and its landmark go
//! together as a `Scene`, and a `Mood` gives the whole land its colours. Both are dealt like cards, so
//! that maps tried one after another differ.

use g2_sim::Angle;
use g2_sim::rng::Pcg32;

use super::grid::{P, Way, distance, noise, roll, shuffle};
use super::relief::{Lay, Relief};
use super::{CELL, Size, WORLD};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Scene {
    /// A river between the starts, with a bridge in the middle and fords on both sides of it.
    River,
    /// Where something fell from the sky: a round rim with gaps.
    Crater,
    /// A lake in the hollow between the starts.
    Lake,
    /// A small town in the middle.
    Town,
    /// A disused airstrip between the starts.
    Airstrip,
    /// A dried-up salt lake, white and bare.
    Salt,
    /// A ridge, and waterholes under palms on both sides of it.
    Oases,
    /// Round irrigated fields along the valley.
    Fields,
    /// One huge red rock on the plain.
    Monolith,
    /// Water along both flanks.
    Shores,
    /// A fire has gone over half of it.
    Burnt,
    /// A dry riverbed with a few pools left.
    Wadi,
}

impl Scene {
    pub const ALL: [Scene; 12] = [
        Scene::River,
        Scene::Crater,
        Scene::Lake,
        Scene::Town,
        Scene::Airstrip,
        Scene::Salt,
        Scene::Oases,
        Scene::Fields,
        Scene::Monolith,
        Scene::Shores,
        Scene::Burnt,
        Scene::Wadi,
    ];

    /// That of `seed`: each twelve in a row have one of each, in an order of their own.
    pub(super) fn of(seed: u64) -> Scene {
        dealt(seed, Scene::ALL, u64::MAX >> 1)
    }

    /// What players call it.
    pub fn title(self) -> &'static str {
        match self {
            Scene::River => "River",
            Scene::Crater => "Crater",
            Scene::Lake => "Lake",
            Scene::Town => "Town",
            Scene::Airstrip => "Airstrip",
            Scene::Salt => "Salt pan",
            Scene::Oases => "Waterholes",
            Scene::Fields => "Fields",
            Scene::Monolith => "Red rock",
            Scene::Shores => "Two coasts",
            Scene::Burnt => "Burnt land",
            Scene::Wadi => "Dry riverbed",
        }
    }

    pub fn lay(self) -> Lay {
        match self {
            Scene::River | Scene::Airstrip | Scene::Wadi => Lay::Heights,
            Scene::Crater => Lay::Crater,
            Scene::Lake => Lay::Hollow,
            Scene::Town | Scene::Salt | Scene::Monolith => Lay::Mesas,
            Scene::Oases | Scene::Burnt => Lay::Ridge,
            Scene::Fields => Lay::Valley,
            Scene::Shores => Lay::Massif,
        }
    }

    /// Whether lorries come here: then the main road is paved.
    pub(super) fn paved(self) -> bool {
        matches!(self, Scene::River | Scene::Town | Scene::Airstrip)
    }
}

/// The colours of the land.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mood {
    /// Ochre grass.
    Dry,
    /// Green, after the rains.
    Green,
    /// Red earth.
    Red,
    /// Bleached grass and pale rock.
    Pale,
    /// Dark earth and brown grass.
    Brown,
}

impl Mood {
    pub const ALL: [Mood; 5] = [Mood::Dry, Mood::Green, Mood::Red, Mood::Pale, Mood::Brown];

    /// Five in a row have one of each: with twelve scenes, sixty maps go by before a pair can return.
    pub(super) fn of(seed: u64) -> Mood {
        dealt(seed, Mood::ALL, u64::MAX >> 2)
    }
}

/// The card `seed` gets when `all` are dealt over and over, shuffled anew each time.
fn dealt<T: Copy, const N: usize>(seed: u64, mut all: [T; N], stream: u64) -> T {
    let n = N as u64;
    shuffle(&mut Pcg32::new(seed / n, stream), &mut all);
    all[(seed % n) as usize]
}

/// What a scene puts on the ground, sample by sample of the relief.
#[derive(Default)]
pub(super) struct Scenery {
    /// Under water.
    pub wet: Vec<bool>,
    /// The landmark: rim and floor of the crater, the salt, the runway, the town, the dry riverbed.
    pub mark: Vec<bool>,
    /// Bare rock nobody gets onto.
    pub solid: Vec<bool>,
    /// Bridges, from end to end.
    pub bridges: Vec<(P, P)>,
    /// The runway's or the main street's ends.
    pub line: Option<(P, P)>,
    /// Spots to leave free, and how far round them: fords, the ends of bridges, the runway.
    pub keep: Vec<(P, i64)>,
}

/// Half the river's width, and half a ford's.
const RIVER: i64 = 9 * WORLD;
const FORD: i64 = 13 * WORLD;
/// How far past the water's edge a bridge begins.
const BANK: i64 = 9 * WORLD;

impl Scenery {
    /// What there is of `scene` before there are hills.
    pub fn new(scene: Scene, relief: &Relief, starts: [P; 2], rng: &mut Pcg32) -> Scenery {
        let n = relief.z.len();
        let mut out =
            Scenery { wet: vec![false; n], mark: vec![false; n], solid: vec![false; n], ..Scenery::default() };
        let size = relief.size;
        let middle = size.middle();
        let bearing = starts[0].to(starts[1]).bearing();
        let axis = Way::of(bearing);
        let seed = rng.next_u32();
        // The same on both sides of the middle, about -1000 to 1000.
        let rough = |p: P, scale: i64| size.even(p, |p| noise(p, scale, 3, seed));
        let set = |of: &dyn Fn(P) -> bool| {
            let mut mask: Vec<bool> = (0..n).map(|i| of(relief.at(i))).collect();
            halve(&mut mask);
            mask
        };
        // How far `p` is from the middle, where what lies there is drawn out across the way between the starts.
        let oval = |p: P| {
            let (along, across) = middle.to(p).along(axis);
            (along * along * 25 / 16 + across * across).isqrt()
        };
        match scene {
            Scene::River | Scene::Wadi => {
                let line = course(size, axis, rng);
                let mut on = vec![false; n];
                line.iter().filter(|&&p| size.inside(p, -58 * WORLD)).for_each(|&p| on[relief.near(p)] = true);
                let off: Vec<i64> = distance(&on, relief.w).into_iter().map(|d| d as i64 * CELL / 5).collect();
                let fords = roll(rng, 78, 108) * WORLD;
                let at = |p: P| middle.to(p).along(axis).1.abs();
                if scene == Scene::River {
                    out.wet = set(&|p| {
                        off[relief.near(p)] < RIVER + rough(p, 170) * 2 * WORLD / 1000
                            && (at(p) - fords).abs() > FORD + rough(p, 80) * WORLD / 1000
                    });
                    // Square to the river, not to the way between the starts.
                    let k = line.len() / 2;
                    let over = Way::of(line[k - 6].to(line[k + 6]).bearing().plus(Angle(16_384)));
                    let end = middle.plus(over.go(RIVER + 2 * WORLD + BANK, 0)).whole();
                    out.bridges.push((end, size.turn(end)));
                    out.keep.extend([end, size.turn(end)].map(|p| (p, 16 * WORLD)));
                    for side in [-1, 1] {
                        let near = |p: &&P| (middle.to(**p).along(axis).1 - side * fords).abs();
                        out.keep.push((*line.iter().min_by_key(near).unwrap(), 24 * WORLD));
                    }
                } else {
                    let half = roll(rng, 11, 15) * WORLD;
                    out.mark = set(&|p| off[relief.near(p)] < half + rough(p, 150) * 4 * WORLD / 1000);
                    out.wet = set(&|p| {
                        let across = at(p) + rough(p, 110) * 9 * WORLD / 1000;
                        let dry = across < 18 * WORLD || (across - fords).abs() < 22 * WORLD;
                        off[relief.near(p)] < 7 * WORLD + rough(p, 90) * 2 * WORLD / 1000
                            && !dry
                            && rough(p, 420) > -260
                    });
                }
            }
            Scene::Lake => {
                let r = roll(rng, 44, 56) * WORLD;
                out.wet = set(&|p| oval(p) + rough(p, 260) * 13 * WORLD / 1000 < r);
            }
            Scene::Shores => {
                let far = [P::new(0, 0), P::new(size.w(), 0)].map(|c| middle.to(c).along(axis).1.abs());
                let edge = far[0].max(far[1]) * roll(rng, 64, 71) / 100;
                out.wet = set(&|p| middle.to(p).along(axis).1.abs() + rough(p, 330) * 20 * WORLD / 1000 > edge);
            }
            Scene::Salt => {
                let r = roll(rng, 52, 62) * WORLD;
                out.mark = set(&|p| oval(p) + rough(p, 300) * 14 * WORLD / 1000 < r);
            }
            Scene::Airstrip | Scene::Town => {
                // Across the way between the starts, more or less.
                let turn = Angle((16_384 + roll(rng, -4_500, 4_500)) as u16);
                let way = Way::of(bearing.plus(turn));
                let long = if scene == Scene::Town { 52 } else { 64 } * WORLD;
                let end = middle.plus(way.go(long, 0)).whole();
                out.line = Some((end, size.turn(end)));
                let (wide, more) = if scene == Scene::Town { (30, 12) } else { (6, 3) };
                out.mark = set(&|p| {
                    let (along, across) = middle.to(p).along(way);
                    let ragged = if scene == Scene::Town { rough(p, 120) * 5 * WORLD / 1000 } else { 0 };
                    along.abs() < long + more * WORLD + ragged && across.abs() < wide * WORLD + ragged
                });
                let every = 13 * WORLD;
                let room = if scene == Scene::Town { 31 } else { 15 } * WORLD;
                out.keep.extend((-long / every..=long / every).map(|k| (middle.plus(way.go(k * every, 0)), room)));
            }
            Scene::Monolith => {
                let r = roll(rng, 27, 33) * WORLD;
                let mut rocks = vec![(middle, r)];
                // Smaller ones have broken off it.
                for _ in 0..roll(rng, 2, 4) {
                    let by = Way::of(Angle(rng.next_u32() as u16)).go(roll(rng, 48, 85) * WORLD, 0);
                    let p = middle.plus(by);
                    let small = roll(rng, 5, 9) * WORLD;
                    let free = starts.iter().all(|s| s.far(p) > 80 * WORLD)
                        && rocks.iter().all(|&(q, r)| q.far(p) > r + small + 16 * WORLD);
                    if size.inside(p, 24 * WORLD) && free && p.far(size.turn(p)) > 60 * WORLD {
                        rocks.extend([(p, small), (size.turn(p), small)]);
                    }
                }
                out.solid = set(&|p| {
                    rocks.iter().any(|&(q, r)| {
                        let d = if q == middle { oval(p) } else { q.far(p) };
                        d < r + rough(p, 150) * (r / 6) / 1000
                    })
                });
                out.keep.extend(rocks.iter().map(|&(p, r)| (p, r + 10 * WORLD)));
            }
            Scene::Crater => {
                let r = Lay::RIM + 12 * WORLD;
                out.mark = set(&|p| middle.far(p) + rough(p, 90) * 3 * WORLD / 1000 < r);
            }
            // Theirs come once there are hills, or are only painted.
            Scene::Oases | Scene::Fields | Scene::Burnt => {}
        }
        out
    }

    /// Digs waterholes into the low ground, two or three for each side.
    pub fn dig(&mut self, relief: &Relief, starts: [P; 2], rng: &mut Pcg32) {
        let size = relief.size;
        let mut holes: Vec<(P, i64)> = Vec::new();
        let many = 2 * roll(rng, 2, 3) as usize;
        for _ in 0..400 {
            if holes.len() >= many {
                break;
            }
            let p = P::new(roll(rng, 28, size.w() / WORLD - 28), roll(rng, 28, size.h() / WORLD - 28));
            let p = P::new(p.x * WORLD, p.y * WORLD);
            let r = roll(rng, 10, 14) * WORLD;
            let low = |q: P| relief.level[relief.near(q)] == 0;
            let round = (0..12).map(|k| Way::of(Angle(k * 5_461)));
            let free = starts.iter().all(|s| s.far(p) > 82 * WORLD)
                && p.far(size.turn(p)) > 60 * WORLD
                && holes.iter().all(|&(q, _)| q.far(p) > 60 * WORLD)
                && low(p)
                && round.flat_map(|w| [12, 24].map(|by| p.plus(w.go(by * WORLD, 0)))).all(low);
            if free {
                holes.extend([(p, r), (size.turn(p), r)]);
            }
        }
        let seed = rng.next_u32();
        for i in 0..self.wet.len() {
            let p = relief.at(i);
            let ragged = size.even(p, |p| noise(p, 90, 2, seed)) * 3 * WORLD / 1000;
            self.wet[i] = holes.iter().any(|&(q, r)| q.far(p) + ragged < r);
        }
        halve(&mut self.wet);
        self.keep.extend(holes.iter().map(|&(p, r)| (p, r + 8 * WORLD)));
    }

    /// What has to lie low for it: the water and the landmark, and `by` round them.
    pub fn low(&self, scene: Scene, w: usize, by: i64) -> Vec<bool> {
        let core: Vec<bool> = (0..self.wet.len())
            .map(|i| self.wet[i] || self.solid[i] || self.mark[i] && scene != Scene::Crater)
            .collect();
        distance(&core, w).into_iter().map(|d| d as i64 * CELL / 5 <= by).collect()
    }
}

/// Sets the second half of `mask` to the first turned round.
fn halve(mask: &mut [bool]) {
    let last = mask.len() - 1;
    for i in 0..mask.len() / 2 {
        mask[last - i] = mask[i];
    }
}

/// The middle of a river that winds through the middle of the map, square to `axis`, from far outside to far
/// outside: two waves laid over one another.
fn course(size: Size, axis: Way, rng: &mut Pcg32) -> Vec<P> {
    let either = |rng: &mut Pcg32| if rng.below(2) == 0 { 1 } else { -1 };
    let waves = [
        (roll(rng, 12, 22) * either(rng) * WORLD, roll(rng, 270, 400) * WORLD),
        (roll(rng, 3, 7) * either(rng) * WORLD, roll(rng, 105, 160) * WORLD),
    ];
    let step = CELL / 2;
    let long = 380 * WORLD / step;
    (-long..=long)
        .map(|k| {
            let s = k * step;
            let by: i64 = waves
                .iter()
                .map(|&(high, every)| (Angle((s * 65_536 / every).rem_euclid(65_536) as u16).ahead().x.0 * high) >> 16)
                .sum();
            size.middle().plus(axis.go(by, s))
        })
        .collect()
}
