//! A small fluid solver that draws the puffs' animations (`puffs.bin`): a cloud of smoke, flame or
//! dust in a box of air that carries itself along, seen from the side. It runs only when they are
//! baked and in the test that compares them with what it draws, never in the game.
//!
//! The method is the usual one: what the air carries is looked up where it came from (Stam's
//! stable fluids, with MacCormack's correction so that it stays sharp), swirls the grid would lose
//! are given back (vorticity confinement), and pressure keeps the air from piling up. It works in
//! three dimensions, as smoke in a flat box winds itself into neat scrolls. Only sums and products
//! go in, no library's sines, so that every machine comes to the same frames.

use super::puffs::{CELL, FRAMES};

/// Cells of air along each side of the box.
const N: usize = 64;

/// What a sheet shows, as the solver is set up for it.
#[derive(Clone, Copy)]
pub struct Recipe {
    pub seed: u32,
    /// Steps before the first frame, and between two.
    lead: usize,
    pub steps: usize,
    /// Half the width of the cloud at first, across and up, as a share of the box.
    size: [f32; 2],
    /// Where its middle is, from the bottom.
    height: f32,
    /// How hard its warmth lifts it, and what share of the warmth is left after a step.
    lift: f32,
    cooling: f32,
    /// How hard the air is stirred at first, how fast the cloud bursts outward, and how much of the
    /// lost swirl is given back.
    stir: f32,
    burst: f32,
    swirl: f32,
    /// How much finer detail eats into it, at first and at last.
    ragged: [f32; 2],
    /// It is fire, which glows. It burns on the spot, fed at its foot until this far into the sheet,
    /// while a cloud drifts and is followed.
    fed: Option<f32>,
}

pub const SMOKE: Recipe = Recipe {
    seed: 9,
    lead: 5,
    steps: 3,
    size: [0.22, 0.22],
    height: 0.5,
    lift: 0.02,
    cooling: 0.985,
    stir: 1.5,
    burst: 0.8,
    swirl: 0.3,
    ragged: [0.35, 0.6],
    fed: None,
};

pub const FLAME: Recipe = Recipe {
    seed: 26,
    lead: 60,
    steps: 2,
    size: [0.17, 0.08],
    height: 0.17,
    lift: 0.42,
    cooling: 0.9,
    stir: 1.0,
    burst: 0.0,
    swirl: 0.45,
    ragged: [0.35, 0.75],
    fed: Some(0.55),
};

pub const DUST: Recipe = Recipe {
    seed: 43,
    lead: 4,
    steps: 2,
    size: [0.25, 0.21],
    height: 0.5,
    lift: 0.0,
    cooling: 0.97,
    stir: 1.0,
    burst: 0.9,
    swirl: 0.1,
    ragged: [0.35, 0.55],
    fed: None,
};

fn hash(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0xd816_3841)
        ^ (z as u32).wrapping_mul(0xcb1a_b31f)
        ^ seed.wrapping_mul(0x9e37_79b1);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    ((h ^ (h >> 15)) & 0xffff) as f32 / 65_535.0
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Soft noise from 0 to 1 with one bump per unit. Its grid lies askew, or its lines would show up as
/// steps along the box's own.
fn noise([x, y, z]: [f32; 3], seed: u32) -> f32 {
    let p = [0.36 * x + 0.48 * y - 0.8 * z, -0.8 * x + 0.6 * y, 0.48 * x + 0.64 * y + 0.6 * z];
    let c = p.map(|v| v.floor());
    let [x, y, z] = c.map(|v| v as i32);
    let [fx, fy, fz] = [0, 1, 2].map(|k| smooth(p[k] - c[k]));
    let row = |dy, dz| lerp(hash(x, y + dy, z + dz, seed), hash(x + 1, y + dy, z + dz, seed), fx);
    lerp(lerp(row(0, 0), row(1, 0), fy), lerp(row(0, 1), row(1, 1), fy), fz)
}

/// `noise` with ever finer noise on top, `octaves` in all.
fn rough(p: [f32; 3], octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut all, mut k, mut f) = (0.0, 0.0, 1.0, 1.0);
    for o in 0..octaves {
        sum += noise(p.map(|v| v * f), seed + o) * k;
        all += k;
        (k, f) = (k * 0.55, f * 2.03);
    }
    sum / all
}

type Field = Vec<f32>;

fn at(x: usize, y: usize, z: usize) -> usize {
    x + N * (y + N * z)
}

/// Every cell and where it is, but for the outermost, which hold still, clear air.
fn cells() -> impl Iterator<Item = (usize, [f32; 3])> {
    let inner = 1..N - 1;
    inner.clone().flat_map(move |z| {
        let inner = 1..N - 1;
        inner.clone().flat_map(move |y| (1..N - 1).map(move |x| (at(x, y, z), [x as f32, y as f32, z as f32])))
    })
}

/// The cell `p` lies in, and how far along it.
fn corner(p: [f32; 3]) -> (usize, [f32; 3]) {
    let p = p.map(|v| v.clamp(0.0, N as f32 - 1.001));
    let c = p.map(|v| v as usize);
    (at(c[0], c[1], c[2]), [0, 1, 2].map(|k| p[k] - c[k] as f32))
}

fn sample(f: &[f32], p: [f32; 3]) -> f32 {
    let (i, [x, y, z]) = corner(p);
    let row = |i: usize| lerp(f[i], f[i + 1], x);
    lerp(lerp(row(i), row(i + N), y), lerp(row(i + N * N), row(i + N * N + N), y), z)
}

struct Air {
    flow: [Field; 3],
    /// The cloud and its warmth.
    dye: Field,
    heat: Field,
    /// Where the air of each cell was at first: fine detail is taken from there, and so moves along.
    from: [Field; 3],
    push: Field,
}

impl Air {
    fn new(r: &Recipe) -> Air {
        let clear = || vec![0.0; N * N * N];
        let mut a = Air {
            flow: [clear(), clear(), clear()],
            dye: clear(),
            heat: clear(),
            from: [clear(), clear(), clear()],
            push: clear(),
        };
        for z in 0..N {
            for y in 0..N {
                for x in 0..N {
                    let i = at(x, y, z);
                    let p = [x as f32, y as f32, z as f32];
                    (0..3).for_each(|k| a.from[k][i] = p[k]);
                    // From its middle, 1 at its rim.
                    let n = N as f32;
                    let d =
                        [(p[0] / n - 0.5) / r.size[0], (p[1] / n - r.height) / r.size[1], (p[2] / n - 0.5) / r.size[0]];
                    let far = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                    let lumps = rough(p.map(|v| v / 9.0), 3, r.seed);
                    let body = smooth((1.35 - far - lumps * 0.7) * 2.4);
                    a.dye[i] = body;
                    a.heat[i] = body * (0.4 + 1.2 * rough(p.map(|v| v / 7.0), 2, r.seed + 9));
                    let near = smooth(2.0 - far);
                    for k in 0..3 {
                        let stir = |size: f32, seed: u32| noise(p.map(|v| v / size), r.seed + seed + k as u32) - 0.5;
                        let stir = stir(12.0, 20) * 0.5 + stir(6.5, 30) * 1.3 + stir(3.5, 40) * 0.6;
                        a.flow[k][i] = near * (stir * r.stir + d[k] * r.burst * body);
                    }
                }
            }
        }
        a.settle();
        a
    }

    /// Takes out what would pile the air up: each cell passes on as much as it gets.
    fn settle(&mut self) {
        let far = [1, N, N * N];
        let mut pile = vec![0.0; N * N * N];
        for (i, _) in cells() {
            pile[i] = (0..3).map(|k| self.flow[k][i + far[k]] - self.flow[k][i - far[k]]).sum::<f32>() * 0.5;
        }
        // Over-relaxed: a dozen rounds do what plain ones take a hundred for.
        for _ in 0..14 {
            for (i, _) in cells() {
                let p = &self.push;
                let round = p[i - 1] + p[i + 1] + p[i - N] + p[i + N] + p[i - N * N] + p[i + N * N];
                self.push[i] += 1.7 * ((round - pile[i]) / 6.0 - self.push[i]);
            }
        }
        for (i, _) in cells() {
            for k in 0..3 {
                self.flow[k][i] -= 0.5 * (self.push[i + far[k]] - self.push[i - far[k]]);
            }
        }
    }

    /// Gives back the small swirls: a push round every spot that turns.
    fn swirl(&mut self, k: f32) {
        let mut curl = [0, 1, 2].map(|_| vec![0.0; N * N * N]);
        let mut size = vec![0.0; N * N * N];
        for (i, _) in cells() {
            let d = |of: usize, by: usize| 0.5 * (self.flow[of][i + by] - self.flow[of][i - by]);
            let c = [d(2, N) - d(1, N * N), d(0, N * N) - d(2, 1), d(1, 1) - d(0, N)];
            (0..3).for_each(|k| curl[k][i] = c[k]);
            size[i] = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt();
        }
        for (i, _) in cells() {
            let g = [1, N, N * N].map(|by| 0.5 * (size[i + by] - size[i - by]));
            let len = (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt() + 1e-4;
            let g = g.map(|v| v / len);
            let c = [curl[0][i], curl[1][i], curl[2][i]];
            self.flow[0][i] += k * (g[1] * c[2] - g[2] * c[1]);
            self.flow[1][i] += k * (g[2] * c[0] - g[0] * c[2]);
            self.flow[2][i] += k * (g[0] * c[1] - g[1] * c[0]);
        }
    }

    /// Evens out what differs from one cell to the next, which the grid would draw as steps.
    fn thicken(&mut self) {
        for f in &mut self.flow {
            for (i, _) in cells() {
                let round = f[i - 1] + f[i + 1] + f[i - N] + f[i + N] + f[i - N * N] + f[i + N * N];
                f[i] = lerp(f[i], round / 6.0, 0.3);
            }
        }
    }

    /// `f` a step on, as the air brings it: from `was`, where each cell's air was a step ago.
    fn carried(f: &[f32], was: &[[f32; 3]]) -> Field {
        let mut on = f.to_vec();
        cells().zip(was).for_each(|((i, _), was)| on[i] = sample(f, *was));
        on
    }

    /// The same, but sharp: there and back again (`next`, where it goes) shows what the way there
    /// blurred.
    fn sharp(f: &[f32], was: &[[f32; 3]], next: &[[f32; 3]]) -> Field {
        let on = Air::carried(f, was);
        let mut out = on.clone();
        for (((i, _), was), next) in cells().zip(was).zip(next) {
            let (c, _) = corner(*was);
            let round = [0, 1, N, N + 1, N * N, N * N + 1, N * N + N, N * N + N + 1].map(|d| f[c + d]);
            let (lo, hi) = round.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &v| (lo.min(v), hi.max(v)));
            if hi > 0.0 {
                out[i] = (on[i] + 0.5 * (f[i] - sample(&on, *next))).clamp(lo, hi);
            }
        }
        out
    }

    /// New fire at the foot of the flames, here more and there less, `now` steps in.
    fn feed(&mut self, r: &Recipe, now: usize) {
        for (i, [x, y, z]) in cells() {
            let n = N as f32;
            let d = [(x / n - 0.5) / r.size[0], (y / n - r.height) / r.size[1], (z / n - 0.5) / r.size[0]];
            let far = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            if far < 1.4 {
                let burns = rough([x / 7.0, y / 7.0 - now as f32 * 0.16, z / 7.0], 2, r.seed + 50);
                let hot = smooth((1.3 - far) * 2.0) * smooth(burns * 4.0 - 1.4);
                self.heat[i] = self.heat[i].max(hot);
                self.dye[i] = self.dye[i].max(hot);
            }
        }
    }

    fn step(&mut self, r: &Recipe) {
        for (i, _) in cells() {
            self.flow[1][i] += self.heat[i] * r.lift;
        }
        self.swirl(r.swirl);
        self.thicken();
        self.settle();
        // The box goes along with the cloud, so that it stays in the middle of it.
        let all: f32 = self.dye.iter().sum::<f32>().max(1e-3);
        let drift = [0, 1, 2].map(|k| self.dye.iter().zip(&self.flow[k]).map(|(d, v)| d * v).sum::<f32>() / all);
        let drift = if r.fed.is_some() { [0.0; 3] } else { drift };
        let way = |by: f32| -> Vec<[f32; 3]> {
            cells().map(|(i, p)| [0, 1, 2].map(|k| p[k] + by * (self.flow[k][i] - drift[k]))).collect()
        };
        let (was, next) = (way(-1.0), way(1.0));
        self.flow = [0, 1, 2].map(|k| Air::carried(&self.flow[k], &was));
        self.from = [0, 1, 2].map(|k| Air::carried(&self.from[k], &was));
        self.dye = Air::sharp(&self.dye, &was, &next);
        self.heat = Air::sharp(&self.heat, &was, &next);
        self.heat.iter_mut().for_each(|h| *h *= r.cooling);
    }

    /// The middle of the cloud, and how far from it nearly all of it lies.
    fn frame(&self) -> ([f32; 3], f32) {
        let all: f32 = self.dye.iter().sum::<f32>().max(1e-3);
        let mut mid = [0.0; 3];
        for (i, p) in cells() {
            (0..3).for_each(|k| mid[k] += p[k] * self.dye[i] / all);
        }
        let mut shells = vec![0.0; N];
        for (i, p) in cells() {
            // As seen from the front.
            let d = ((p[0] - mid[0]) * (p[0] - mid[0]) + (p[1] - mid[1]) * (p[1] - mid[1])).sqrt();
            shells[(d as usize).min(N - 1)] += self.dye[i] / all;
        }
        let mut sum = 0.0;
        let reach = shells.iter().position(|s| {
            sum += s;
            sum > 0.97
        });
        (mid, reach.unwrap_or(N / 2) as f32 + 1.0)
    }
}

/// One frame: how much of what is behind each pixel is hidden (or how brightly it glows), and how
/// much light falls on what is seen there.
pub struct Frame {
    pub cover: Vec<f32>,
    pub light: Vec<f32>,
}

/// How far across the frame a cloud of `Air::frame`'s size reaches.
const FILL: f32 = 0.8;

/// `a` as seen from the side, `age` (0 to 1) into the sheet, with half the frame `half` cells wide,
/// as thick as it must be to hide `share` of the picture.
fn draw(a: &Air, r: &Recipe, mid: [f32; 3], half: f32, age: f32, share: f32) -> Frame {
    const S: usize = CELL;
    let to = |v: usize| (v as f32 + 0.5) / S as f32 * 2.0 - 1.0;
    let ragged = lerp(r.ragged[0], r.ragged[1], age);
    // The cloud again, as finely as it is drawn; y runs down here.
    let mut body = vec![0.0; S * S * S];
    for z in 0..S {
        for y in 0..S {
            for x in 0..S {
                let q = [to(x), -to(y), to(z)];
                // Clear at the rim, whatever strays there.
                let rim = (q[0] * q[0] + q[1] * q[1]).sqrt();
                let p = [0, 1, 2].map(|k| mid[k] + q[k] * half);
                let whole = if rim < 0.98 { sample(if r.fed.is_some() { &a.heat } else { &a.dye }, p) } else { 0.0 };
                if whole < 0.004 {
                    continue;
                }
                let from = [0, 1, 2].map(|k| sample(&a.from[k], p));
                let fine = rough(from.map(|v| v / 5.5), 4, r.seed + 60);
                let eaten = whole - ragged * (1.0 - smooth(fine * 2.6 - 0.75)) * (0.25 + 0.55 * whole);
                body[x + S * (y + S * z)] = eaten.max(0.0) * smooth((0.98 - rim) * 5.0);
            }
        }
    }
    let step = half * 2.0 / S as f32;
    let mut deep = vec![0.0f32; S * S];
    body.iter().enumerate().for_each(|(i, b)| deep[i % (S * S)] += b * step);
    // Halved in on, as a thicker cloud always hides more.
    let (mut lo, mut hi) = (0.005f32, 3.0f32);
    for _ in 0..16 {
        let thick = (lo * hi).sqrt();
        let hidden = deep.iter().map(|d| 1.0 - (-d * thick).exp()).sum::<f32>();
        if hidden < share * deep.len() as f32 { lo = thick } else { hi = thick }
    }
    let thick = lo;
    // Light falls in from the upper left, a little from the front, and from all of the sky above.
    let fall = |slant: [f32; 2], thick: f32| -> Field {
        let mut lit = vec![1.0f32; S * S * S];
        for y in 1..S {
            for z in 0..S {
                for x in 0..S {
                    let (u, w) = (x as f32 + slant[0], z as f32 + slant[1]);
                    let (cu, cw) = (u.floor(), w.floor());
                    let from = |du: f32, dw: f32| {
                        let (u, w) = (cu + du, cw + dw);
                        if u < 0.0 || w < 0.0 || u >= S as f32 || w >= S as f32 {
                            return 1.0;
                        }
                        let i = u as usize + S * (y - 1 + S * w as usize);
                        lit[i] * (-body[i] * thick * step).exp()
                    };
                    let (fu, fw) = (u - cu, w - cw);
                    let row = |dw: f32| lerp(from(0.0, dw), from(1.0, dw), fu);
                    lit[x + S * (y + S * z)] = lerp(row(0.0), row(1.0), fw);
                }
            }
        }
        lit
    };
    let mut out = Frame { cover: vec![0.0; S * S], light: vec![0.0; S * S] };
    let (sun, sky) =
        if r.fed.is_some() { (Vec::new(), Vec::new()) } else { (fall([-0.6, 0.5], 0.5), fall([0.23, -0.31], 0.16)) };
    for y in 0..S {
        for x in 0..S {
            let (mut through, mut light) = (1.0f32, 0.0f32);
            // The viewer is on the far side of the box: its last slice comes first.
            for z in (0..S).rev() {
                let i = x + S * (y + S * z);
                if body[i] <= 0.0 {
                    continue;
                }
                let here = through * (1.0 - (-body[i] * thick * step).exp());
                through -= here;
                if !r.fed.is_some() {
                    light += here * (0.12 + 0.5 * sun[i] + 0.38 * sky[i]);
                }
            }
            let cover = 1.0 - through;
            out.cover[x + S * y] = cover;
            out.light[x + S * y] = if cover > 1e-4 { light / cover } else { 0.0 };
        }
    }
    out
}

/// How much of the frame `f` hides.
pub fn hides(cover: &[f32]) -> f32 {
    cover.iter().sum::<f32>() / cover.len() as f32
}

/// The frames of `r`, each hiding as much of the picture as `share` says for its age.
pub fn film(r: &Recipe, share: impl Fn(f32) -> f32) -> Vec<Frame> {
    let mut air = Air::new(r);
    let mut steps = 0;
    let mut go = |air: &mut Air, many: usize| {
        for _ in 0..many {
            if r.fed.is_some_and(|f| steps < r.lead + (f * (FRAMES * r.steps) as f32) as usize) {
                air.feed(r, steps);
            }
            air.step(r);
            steps += 1;
        }
    };
    go(&mut air, r.lead);
    let mut reach = 0.0f32;
    (0..FRAMES)
        .map(|f| {
            if f > 0 {
                go(&mut air, r.steps);
            }
            let age = f as f32 / (FRAMES - 1) as f32;
            let (mid, now) = air.frame();
            // It may spread but not shrink in the frame, nor jump.
            reach = if f == 0 { now } else { reach.max(lerp(reach, now, 0.5)) };
            let n = N as f32;
            let (mid, half) =
                if r.fed.is_some() { ([0.5 * n, 0.45 * n, 0.5 * n], 0.42 * n) } else { (mid, reach / FILL) };
            draw(&air, r, mid, half, age, share(age))
        })
        .collect()
}
