//! The relief: which ground lies high and which low, the cliffs between, and the ramps up.
//!
//! A map has up to three levels. A `Lay` says roughly where the high ground is, noise gives it its
//! outline, and what is too thin to stand on is cleaned away. Every point is reckoned from both
//! ends of the map alike, so that the relief looks the same from either start; the second half is
//! then set from the first, so that not even a rounding differs.

use g2_sim::Angle;
use g2_sim::rng::Pcg32;

use super::grid::{P, Way, distance, noise, roll, shuffle};
use super::scene::{Scene, Scenery};
use super::{BORDER, CELL, Miss, Size, WORLD};

/// A level is this much higher than the one below, in steps of the height map (`SAGE_PER_HEIGHT_STEP`):
/// 35 SAGE units, two and a half times a tank's height.
const STEP: i32 = 56;
/// The lowest level's height.
pub(super) const FLOOR: i32 = 70;
/// The height of all water, and of the ground at its edge. Nothing dry lies lower.
pub(super) const WATER: i32 = 44;
const EDGE: i32 = 48;
/// How deep it gets.
const BED: i32 = 18;
/// How steeply the ground is shaped to water and landmarks, in steps to ten SAGE units: vehicles manage it.
const BANK: i64 = 7;
/// How far the ground lies low round them.
const LOW: i64 = 9 * WORLD;
/// A height cell whose corners differ by this many steps is a cliff: 10 SAGE units, as for the
/// maps we import (`MapFile::cliffs_from_heights`).
const STEEP: i32 = 16;
/// How wide a cliff is, in fifths of a cell.
const FACE: i32 = 11;
/// Half a ramp's length.
const RISE: i64 = 13 * WORLD;
/// How far round a start the ground is of one level.
const YARD: i64 = 64 * WORLD;

/// Where the high ground is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lay {
    /// Both starts on plateaus over a common plain.
    Heights,
    /// One massif in the middle, the starts below it.
    Massif,
    /// A long ridge between the starts, with passes.
    Ridge,
    /// Table mountains here and there on a plain.
    Mesas,
    /// The starts at the two ends of a valley, high ground on both sides of it.
    Valley,
    /// The starts on the high rims of a wide hollow between them, or of two.
    Hollow,
    /// A round rim in the middle with gaps in it.
    Crater,
}

impl Lay {
    /// How far the crater's rim is from the middle.
    pub(super) const RIM: i64 = 47 * WORLD;

    /// The level the starts are on.
    fn base(self) -> i32 {
        match self {
            Lay::Heights | Lay::Hollow => 1,
            _ => 0,
        }
    }
}

/// A way up: the middle of it, and the direction it climbs in.
#[derive(Clone, Copy, Debug)]
pub(super) struct Ramp {
    pub at: P,
    pub up: Angle,
    /// Half its width.
    pub half: i64,
}

impl Ramp {
    fn turned(self, size: Size) -> Ramp {
        Ramp { at: size.turn(self.at), up: self.up.plus(Angle(32_768)), ..self }
    }

    /// `k` map lengths down (negative) or up from its middle.
    pub fn end(self, by: i64) -> P {
        self.at.plus(Way::of(self.up).go(by, 0))
    }
}

/// The height map's samples, `BORDER` more than the map on every side.
pub(super) struct Relief {
    pub size: Size,
    /// Samples across and down.
    pub w: usize,
    pub h: usize,
    pub z: Vec<i32>,
    /// How many levels up each sample's ground is.
    pub level: Vec<i32>,
    pub ramps: Vec<Ramp>,
    pub starts: [P; 2],
    pub scene: Scene,
    pub on: Scenery,
}

impl Relief {
    /// Where sample `i` is.
    pub fn at(&self, i: usize) -> P {
        P::new(((i % self.w) as i64 - BORDER) * CELL, ((i / self.w) as i64 - BORDER) * CELL)
    }

    /// The sample at the lesser corner of the height cell `p` is in.
    pub fn corner(&self, p: P) -> usize {
        ((p.y.div_euclid(CELL) + BORDER) * self.w as i64 + p.x.div_euclid(CELL) + BORDER) as usize
    }

    /// The sample nearest `p`.
    pub fn near(&self, p: P) -> usize {
        let k = |v: i64, n: usize| ((v + CELL / 2).div_euclid(CELL) + BORDER).clamp(0, n as i64 - 1) as usize;
        k(p.y, self.h) * self.w + k(p.x, self.w)
    }

    /// Whether the height cell with sample `i` at its lesser corner is a cliff.
    pub fn cliff(&self, i: usize) -> bool {
        let (x, y) = (i % self.w, i / self.w);
        if x + 1 >= self.w || y + 1 >= self.h {
            return false;
        }
        let c = [self.z[i], self.z[i + 1], self.z[i + self.w], self.z[i + self.w + 1]];
        let solid = [i, i + 1, i + self.w, i + self.w + 1].iter().any(|&j| self.on.solid[j]);
        solid || c.iter().max().unwrap() - c.iter().min().unwrap() >= STEEP
    }

    /// The ground's height at `p`, in steps times `CELL` squared.
    pub fn exact(&self, p: P) -> i64 {
        let (c, tx, ty) = (self.corner(p), p.x.rem_euclid(CELL), p.y.rem_euclid(CELL));
        let at = |dx: usize, dy: usize| self.z[c + dy * self.w + dx] as i64;
        let row = |dy: usize| at(0, dy) * (CELL - tx) + at(1, dy) * tx;
        row(0) * (CELL - ty) + row(1) * ty
    }

    /// Whether `p` is under more than `deep` steps of water.
    pub fn sunk(&self, p: P, deep: i64) -> bool {
        self.exact(p) < (WATER as i64 - deep) * CELL * CELL
    }

    /// Whether a building `half` as wide and long stands level enough about `p`: the sim allows two and a
    /// half world units from the lowest corner to the highest (`World::check_placement`).
    pub fn level_about(&self, p: P, half: i64) -> bool {
        let n = half / CELL;
        let i = self.near(p) as i64;
        let all = (-n..=n).flat_map(|y| (-n..=n).map(move |x| (i + y * self.w as i64 + x) as usize)).map(|j| self.z[j]);
        let (low, high) = all.fold((i32::MAX, i32::MIN), |(a, b), z| (a.min(z), b.max(z)));
        high - low <= 20
    }

    /// The relief of `scene` round the two `starts`.
    pub fn new(size: Size, scene: Scene, starts: [P; 2], rng: &mut Pcg32) -> Result<Relief, Miss> {
        let (w, h) = ((size.across + 2 * BORDER + 1) as usize, (size.down + 2 * BORDER + 1) as usize);
        let mut relief = Relief {
            size,
            w,
            h,
            z: vec![FLOOR; w * h],
            level: vec![0; w * h],
            ramps: Vec::new(),
            starts,
            scene,
            on: Scenery::default(),
        };
        relief.on = Scenery::new(scene, &relief, starts, rng);
        let [first, second] = relief.masks(scene.lay(), starts, rng);
        relief.level = first.iter().zip(&second).map(|(&a, &b)| a as i32 + b as i32).collect();
        // Up from the foot of each cliff over its width.
        for mask in [&first, &second] {
            let out: Vec<bool> = mask.iter().map(|m| !m).collect();
            for (z, d) in relief.z.iter_mut().zip(distance(&out, w)) {
                *z += STEP * d.min(FACE) / FACE;
            }
        }
        if scene == Scene::Oases {
            let mut on = std::mem::take(&mut relief.on);
            on.dig(&relief, starts, rng);
            relief.on = on;
        }
        relief.lay_ramps(starts, rng)?;
        // Gentle swells, and unevenness no wheel minds.
        let seeds = [rng.next_u32(), rng.next_u32()];
        for i in 0..w * h {
            let p = relief.at(i);
            relief.z[i] += (size.even(p, |p| noise(p, 420, 2, seeds[0])) * 17 / 1000) as i32;
            relief.z[i] += (size.even(p, |p| noise(p, 90, 1, seeds[1])) * 4 / 1000) as i32;
        }
        relief.shape();
        let last = w * h - 1;
        for i in 0..w * h / 2 {
            relief.z[last - i] = relief.z[i];
        }
        Ok(relief)
    }

    /// Lets the ground down to the water and its bed, levels what lies flat, and raises the rock.
    fn shape(&mut self) {
        let away =
            |of: &[bool]| -> Vec<i64> { distance(of, self.w).into_iter().map(|d| d as i64 * CELL / 5).collect() };
        let inside = |of: &[bool]| away(&of.iter().map(|o| !o).collect::<Vec<_>>());
        // How high a landmark lies.
        let flat = match self.scene {
            Scene::Salt => Some(FLOOR - 8),
            Scene::Airstrip | Scene::Town => Some(FLOOR + 2),
            Scene::Wadi => Some(EDGE + 6),
            _ => None,
        };
        let (shore, deep) = (away(&self.on.wet), inside(&self.on.wet));
        let (mark, rock) = (away(&self.on.mark), inside(&self.on.solid));
        for i in 0..self.z.len() {
            let z = self.z[i];
            let mut to = z;
            if let Some(flat) = flat {
                let by = (mark[i] * BANK / CELL) as i32;
                to = to.clamp(flat - by, flat + by);
            }
            if self.on.wet[i] {
                to = (WATER - 3 - (deep[i] * BANK / CELL) as i32).max(BED);
            } else {
                to = to.min(EDGE + (shore[i] * BANK / CELL).min(1_000) as i32).max(EDGE);
            }
            if self.on.solid[i] {
                // Steep at its foot, and round on top.
                let (d, wide) = (rock[i].min(20 * WORLD), 20 * WORLD);
                to += 34 + (118 * d * (2 * wide - d) / (wide * wide)) as i32;
            }
            self.z[i] = to.min(250);
        }
    }

    /// Which samples are on the first level or higher, and which on the second.
    fn masks(&self, lay: Lay, starts: [P; 2], rng: &mut Pcg32) -> [Vec<bool>; 2] {
        let size = self.size;
        let seeds = [rng.next_u32(), rng.next_u32()];
        let middle = size.middle();
        let axis = Way::of(starts[0].to(starts[1]).bearing());
        // How wide, how winding, how rough this one is.
        let (wide, scale) = (roll(rng, 0, 100), roll(rng, 330, 480));
        let bend = roll(rng, -60, 60) * WORLD;
        let passes = [roll(rng, 40, 75) * WORLD, roll(rng, 115, 150) * WORLD];
        // Not into the lake.
        // A pass leads through at an angle.
        let slant = roll(rng, 30, 75) * if rng.below(2) == 0 { 1 } else { -1 };
        let through = rng.below(2) == 0 && self.scene != Scene::Lake;
        let high = if lay == Lay::Crater { i64::MAX } else { roll(rng, 950, 1300) };
        let apart = starts[0].far(starts[1]);
        // Long lines are already winding enough; what is round or empty takes more.
        let much = match lay {
            // Nothing in nature is as round as a crater.
            Lay::Crater => 0,
            Lay::Valley | Lay::Hollow => 3,
            _ => 5,
        };
        let rough = |p: P| {
            let fine = size.even(p, |p| noise(p, 130, 2, seeds[1]));
            (size.even(p, |p| noise(p, scale, 3, seeds[0])) * much + fine * 2) / 4
        };
        let mesas = |p: P| size.even(p, |p| noise(p, 290, 1, seeds[0] ^ 77)) * 2;
        // About 1000 where the lay wants high ground, -1000 where low.
        let shape = |p: P| -> i64 {
            let near = p.far(starts[0]).min(p.far(starts[1]));
            let (along, across) = middle.to(p).along(axis);
            let falls = |d: i64, half: i64, over: i64| ((half - d) * 1000 / over).clamp(-1100, 1000);
            // Nothing is cut off along a straight line.
            let cut = |v: i64| (v + size.even(p, |p| noise(p, 170, 2, seeds[1] ^ 9)) * 9 * WORLD / 1000).abs();
            match lay {
                Lay::Heights => falls(near, (82 + wide / 8) * WORLD, 55 * WORLD),
                Lay::Massif => {
                    let d = middle.far(p) + (across.abs() - along.abs()) / 5;
                    falls(d, (56 + wide / 4) * WORLD, 40 * WORLD) - 150
                }
                Lay::Ridge => {
                    // It bends the other way on the other side of the middle.
                    let line = bend * (across * (apart - across.abs().min(apart))) / (apart * apart / 4).max(1);
                    let gap = passes
                        .iter()
                        .map(|g| cut(across.abs() - g + slant * across.signum() * along / 100))
                        .min()
                        .unwrap();
                    let gap = if through { gap.min(cut(across.abs())) } else { gap };
                    falls((along - line).abs(), (15 + wide / 10) * WORLD, 22 * WORLD)
                        - ((13 * WORLD - gap).max(0) * 400 / WORLD).min(1800)
                        + 150
                }
                Lay::Mesas => mesas(p) - 420 - wide * 2,
                Lay::Valley => -falls(across.abs(), (52 + wide / 6) * WORLD, 40 * WORLD),
                Lay::Hollow => {
                    let d = across.abs() + (30 * WORLD - near).max(0);
                    let run = -falls(d.max(middle.far(p) * 2 / 3), (34 + wide / 3) * WORLD, 40 * WORLD);
                    // Some have a causeway across the middle, which makes two of it.
                    let across = if through { falls(along.abs(), 24 * WORLD, 14 * WORLD) } else { -1100 };
                    run.max(falls(near, 74 * WORLD, 55 * WORLD)).max(across)
                }
                Lay::Crater => {
                    let gap = if through { along.abs() } else { (across.abs() - along.abs()).abs() * 7 / 10 };
                    falls((middle.far(p) - Lay::RIM).abs(), 10 * WORLD, 6 * WORLD) * 2
                        - (((if through { 13 } else { 9 }) * WORLD - gap).max(0) * 400 / WORLD).min(4_000)
                }
            }
        };
        let low = self.on.low(self.scene, self.w, LOW + if self.scene == Scene::River { 14 } else { 8 } * WORLD);
        // The crater stands by itself.
        let aloof = |p: P| if lay == Lay::Crater { (90 * WORLD - middle.far(p)).max(0) * 60 / WORLD } else { 0 };
        let mut value: Vec<i64> = (0..self.z.len())
            .map(|i| {
                let p = self.at(i);
                // Off the map the land rises, so that it ends in hills.
                let out = (-p.x).max(-p.y).max(p.x - size.w()).max(p.y - size.h()) + 6 * WORLD;
                // A plain has a few outcrops of its own.
                let bare = matches!(lay, Lay::Heights | Lay::Massif | Lay::Ridge | Lay::Crater);
                let shape = if bare { shape(p).max(mesas(p) - 1100 - aloof(p)) } else { shape(p) };
                // Water and landmarks lie low, whatever the noise says.
                let down = if low[i] { 6_000 } else { 0 };
                shape + rough(p) + (out * 900 / (30 * WORLD)).clamp(0, 1800) - down
            })
            .collect();
        let last = value.len() - 1;
        for i in 0..value.len() / 2 {
            value[last - i] = value[i];
        }
        // No plateau is a circle.
        let yard = |i: usize| {
            let p = self.at(i);
            let ragged = YARD + size.even(p, |p| noise(p, 260, 2, seeds[1] ^ 5)) * 22 * WORLD / 1000;
            starts.iter().any(|s| s.far(p) < ragged)
        };
        let clean = |mask: Vec<bool>| self.without_specks(self.grown(&self.grown(&mask, 14, -14), -24, 24));
        let mut first =
            clean(value.iter().enumerate().map(|(i, &v)| if yard(i) { lay.base() == 1 } else { v > 0 }).collect());
        // Cleaning may have closed the last of a gap.
        let low = self.on.low(self.scene, self.w, LOW + if self.scene == Scene::River { 6 * WORLD } else { 0 });
        first
            .iter_mut()
            .zip(&low)
            .enumerate()
            .for_each(|(i, (f, &low))| *f &= !low || starts.iter().any(|s| s.far(self.at(i)) < YARD));
        let inner = self.grown(&first, -42, 0);
        let second = clean(
            value.iter().zip(&inner).enumerate().map(|(i, (&v, &inner))| inner && v > high && !yard(i)).collect(),
        );
        [first, second]
    }

    /// `mask` grown by `one` and then by `two` fifths of a cell; negative shrinks it.
    fn grown(&self, mask: &[bool], one: i32, two: i32) -> Vec<bool> {
        let mut mask = mask.to_vec();
        for by in [one, two].into_iter().filter(|&by| by != 0) {
            let to: Vec<bool> = mask.iter().map(|&m| m == (by > 0)).collect();
            mask = distance(&to, self.w).into_iter().map(|d| if by > 0 { d <= by } else { d > -by }).collect();
        }
        mask
    }

    /// `mask` without the hills and hollows that are too small to be of any use.
    fn without_specks(&self, mut mask: Vec<bool>) -> Vec<bool> {
        const LEAST: usize = 170;
        let (piece, n) = self.pieces(&mask);
        let mut size = vec![0; n + 1];
        piece.iter().for_each(|&p| size[p as usize] += 1);
        for (m, &p) in mask.iter_mut().zip(&piece) {
            *m ^= p != 0 && size[p as usize] < LEAST;
        }
        mask
    }

    /// The connected pieces of what is the same in `of`, numbered from 1; 0 off the map.
    fn pieces<T: PartialEq>(&self, of: &[T]) -> (Vec<u32>, usize) {
        let mut piece = vec![0u32; of.len()];
        let on: Vec<bool> = (0..piece.len()).map(|i| self.size.inside(self.at(i), 0)).collect();
        let (mut n, mut stack) = (0, Vec::new());
        for start in 0..piece.len() {
            if !on[start] || piece[start] != 0 {
                continue;
            }
            n += 1;
            piece[start] = n;
            stack.push(start);
            while let Some(i) = stack.pop() {
                for j in [i - 1, i + 1, i - self.w, i + self.w] {
                    if on[j] && piece[j] == 0 && of[j] == of[i] {
                        piece[j] = n;
                        stack.push(j);
                    }
                }
            }
        }
        (piece, n as usize)
    }

    /// Lays ramps: first those that join what nothing joins yet, then a few more.
    fn lay_ramps(&mut self, starts: [P; 2], rng: &mut Pcg32) -> Result<(), Miss> {
        let size = self.size;
        let mut edges: Vec<usize> = (0..self.level.len())
            .filter(|&i| {
                size.inside(self.at(i), 20 * WORLD)
                    && [i - 1, i + 1, i - self.w, i + self.w].iter().any(|&j| self.level[j] < self.level[i])
            })
            .collect();
        shuffle(rng, &mut edges);
        let low = self.on.low(self.scene, self.w, 6 * WORLD);
        let ramps: Vec<Ramp> = edges
            .into_iter()
            .filter_map(|i| self.fits(i, roll(rng, 9, 13) * WORLD))
            .filter(|r| starts.iter().all(|s| s.far(r.at) > YARD))
            .filter(|r| (-1..=1).all(|k| !low[self.near(r.end(k * RISE))]))
            .collect();
        let (piece, n) = self.pieces(&self.level);
        let mut joined: Vec<usize> = (0..=n).collect();
        fn root(joined: &[usize], mut a: usize) -> usize {
            while joined[a] != a {
                a = joined[a];
            }
            a
        }
        let more = roll(rng, 1, 3);
        let mut extra = 0;
        for (joins, apart) in [(true, 40), (false, 85)] {
            for &r in &ramps {
                let twin = r.turned(size);
                let clear = |o: &Ramp| o.at.far(r.at) > apart * WORLD;
                if !clear(&twin) || !self.ramps.iter().all(clear) || (!joins && extra >= more) {
                    continue;
                }
                let ends = |r: Ramp| [-1, 1].map(|k| piece[self.near(r.end(k * (RISE + 4 * WORLD)))] as usize);
                let both = [(r, ends(r)), (twin, ends(twin))];
                let [a, b] = both[0].1;
                if joins && root(&joined, a) == root(&joined, b) {
                    continue;
                }
                extra += i64::from(!joins);
                for (r, ends) in both {
                    let [a, b] = ends.map(|e| root(&joined, e));
                    joined[a] = b;
                    self.ramps.push(r);
                }
            }
        }
        let [a, b] = starts.map(|s| root(&joined, piece[self.near(s)] as usize));
        if a != b {
            return Err(Miss::Apart);
        }
        for r in self.ramps.clone() {
            self.pour(r);
        }
        Ok(())
    }

    /// A ramp over the edge at sample `i`, if the ground on both sides of it is flat for long enough.
    fn fits(&self, i: usize, half: i64) -> Option<Ramp> {
        // Up is where most of the higher ground round it is.
        let (mut up, level) = (P::new(0, 0), self.level[i]);
        for dy in -7..=7i64 {
            for dx in -7..=7i64 {
                let j = (i as i64 + dy * self.w as i64 + dx) as usize;
                if dx * dx + dy * dy <= 49 && self.level.get(j).is_some_and(|&l| l >= level) {
                    up = up.plus(P::new(dx, dy));
                }
            }
        }
        if up == P::new(0, 0) {
            return None;
        }
        let up = up.bearing();
        let (at, way) = (self.at(i), Way::of(up));
        let is = |ahead: i64, aside: i64, level: i32| {
            let p = at.plus(way.go(ahead, aside));
            self.size.inside(p, 6 * WORLD) && self.level[self.near(p)] == level
        };
        let mut far = RISE - 3 * WORLD;
        while far <= RISE + 9 * WORLD {
            let mut aside = -half - 2 * WORLD;
            while aside <= half + 2 * WORLD {
                if !is(far, aside, level) || !is(-far, aside, level - 1) {
                    return None;
                }
                aside += CELL;
            }
            far += CELL;
        }
        Some(Ramp { at, up, half })
    }

    /// Turns the ground at `r` into an even slope that its sides fall or rise to.
    fn pour(&mut self, r: Ramp) {
        const SIDE: i64 = 24;
        let way = Way::of(r.up);
        let low = FLOOR + STEP * self.level[self.near(r.end(-RISE - 4 * WORLD))];
        for i in 0..self.z.len() {
            let (ahead, aside) = r.at.to(self.at(i)).along(way);
            // Wider at its foot, where it runs out into the plain.
            let half = r.half + (-ahead).max(0) / 5;
            if ahead.abs() > RISE || aside.abs() >= half + SIDE {
                continue;
            }
            let slope = low + (STEP as i64 * (ahead + RISE) / (2 * RISE)) as i32;
            let share = (half + SIDE - aside.abs()).min(SIDE) as i32;
            self.z[i] += (slope - self.z[i]) * share / SIDE as i32;
        }
    }
}
