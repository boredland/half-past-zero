//! What only the picture has: the paint on the ground, trees, bushes and rocks, and litter. It is
//! strewn over the whole map at once, so the two halves don't look like one and its copy.

use g2_sim::rng::Pcg32;

use super::grid::{P, Way, distance, noise, roll};
use super::places::{HOUSES, Home};
use super::relief::{FLOOR, Lay, Relief};
use super::roads::Roads;
use super::scene::{Mood, Scene};
use super::{CELL, WORLD};
use g2_sim::Angle;

/// The savanna's ground, by the names the client knows the tones of (`terrain/tones.rs`): seven kinds
/// for each `Mood` in turn, and then what only some scenes have.
pub(super) const PAINT: [&str; 44] = [
    "GrassSavanna",
    "GrassSavannaStraw",
    "GrassSavannaOlive",
    "DirtSavanna",
    "SandSavanna",
    "RockSavanna",
    "DirtSavannaRed",
    "GrassSavannaGreen",
    "GrassSavannaGreenStraw",
    "GrassSavannaGreenOlive",
    "DirtSavannaGreen",
    "SandSavannaGreen",
    "RockSavannaGreen",
    "DirtSavannaGreenRed",
    "GrassSavannaLaterite",
    "GrassSavannaLateriteStraw",
    "GrassSavannaLateriteOlive",
    "DirtSavannaLaterite",
    "SandSavannaLaterite",
    "RockSavannaLaterite",
    "DirtSavannaLateriteRed",
    "GrassSavannaPale",
    "GrassSavannaPaleStraw",
    "GrassSavannaPaleOlive",
    "DirtSavannaPale",
    "SandSavannaPale",
    "RockSavannaPale",
    "DirtSavannaPaleRed",
    "GrassSavannaBrown",
    "GrassSavannaBrownStraw",
    "GrassSavannaBrownOlive",
    "DirtSavannaBrown",
    "SandSavannaBrown",
    "RockSavannaBrown",
    "DirtSavannaBrownRed",
    "SandSavannaSalt",
    "DirtSavannaAsh",
    "ConcreteSavanna",
    "RockSavannaMonolith",
    "FieldSavannaGreen",
    "FieldSavannaLime",
    "FieldSavannaGold",
    "FieldSavannaEarth",
    "GrassSavannaLush",
];
const OCHRE: u8 = 0;
const STRAW: u8 = 1;
const OLIVE: u8 = 2;
const EARTH: u8 = 3;
const SAND: u8 = 4;
const ROCK: u8 = 5;
const RED: u8 = 6;
const KINDS: u8 = 7;
const SALT: u8 = 35;
const ASH: u8 = 36;
const CONCRETE: u8 = 37;
const MONOLITH: u8 = 38;
const FIELDS: u8 = 39;
const LUSH: u8 = 43;

/// The painted ground, and what follows from it for the plants.
pub(super) struct Painted {
    /// The kind of ground (`PAINT`) of every height cell, laid out like the relief's samples.
    pub kinds: Vec<u8>,
    /// Round fields and how large they are.
    pub fields: Vec<(P, i64)>,
    /// Where a fire has gone over the land.
    pub burnt: Vec<bool>,
}

pub(super) fn paint(relief: &Relief, roads: &Roads, mood: Mood, rng: &mut Pcg32) -> Painted {
    let (scene, size) = (relief.scene, relief.size);
    let seeds = [0; 5].map(|_| rng.next_u32());
    let n = relief.z.len();
    let cliff: Vec<bool> = (0..n).map(|i| relief.cliff(i)).collect();
    let near = distance(&cliff, relief.w);
    let mut trodden = vec![false; n];
    roads.points().filter(|&p| size.inside(p, 0)).for_each(|p| trodden[relief.near(p)] = true);
    let road = distance(&trodden, relief.w);
    let shore = distance(&relief.on.wet, relief.w);
    let mark = distance(&relief.on.mark, relief.w);
    let fields = if scene == Scene::Fields { fields(relief, &near, rng) } else { Vec::new() };
    // The fire came from one side with the wind.
    let wind = Way::of(Angle(rng.next_u32() as u16));
    let front = roll(rng, -20, 30) * WORLD;
    let burnt: Vec<bool> = (0..n)
        .map(|i| {
            let p = relief.at(i);
            let ahead = size.middle().to(p).along(wind).0;
            scene == Scene::Burnt && ahead + noise(p, 520, 4, seeds[4]) * 75 * WORLD / 1000 > front && shore[i] > 8
        })
        .collect();
    let edge = distance(&burnt.iter().map(|b| !b).collect::<Vec<_>>(), relief.w);
    let base = mood as u8 * KINDS;
    // How red the earth is, how large the patches are and how much of the land they take differs from map to map.
    let red = roll(rng, -350, 250);
    let (wide, patchy) = (roll(rng, 70, 190), roll(rng, -90, 90));
    let kinds = (0..n)
        .map(|i| {
            let p = relief.at(i);
            let n = |k: usize, scale: i64| noise(p, scale * wide / 100, 3, seeds[k]);
            let fine = noise(p, 110, 3, seeds[3]);
            let ragged = (fine / 90) as i32;
            let earth = if n(2, 600) > red { EARTH } else { RED };
            let grass = {
                let blend = n(0, 380) + fine / 3;
                if n(1, 460) > 260 + patchy {
                    if relief.level[i] > 0 { SAND } else { earth }
                } else if blend > 170 + patchy {
                    STRAW
                } else if blend < -190 + patchy - (relief.z[i] - FLOOR).max(0) as i64 * 3 {
                    OLIVE
                } else {
                    OCHRE
                }
            };
            if relief.on.solid[i] {
                return MONOLITH;
            }
            // The foot of a cliff is all scree and earth, and roads fray into the grass.
            if near[i] <= 5 {
                return base + ROCK;
            }
            let trodden = near[i] < 17 + ragged * 2 || road[i] < 9 + ragged;
            if let Some(&(q, r)) = fields.iter().find(|f| f.0.far(p) <= f.1) {
                return FIELDS + crop(q, r, p);
            }
            match scene {
                Scene::Salt if relief.on.mark[i] => return SALT,
                Scene::Salt if mark[i] < 16 + ragged * 3 => return base + SAND,
                Scene::Airstrip if relief.on.mark[i] => return CONCRETE,
                Scene::Airstrip | Scene::Town if mark[i] < 11 + ragged * 2 => {
                    return if scene == Scene::Town && road[i] < 14 && relief.on.mark[i] {
                        CONCRETE
                    } else {
                        base + EARTH
                    };
                }
                Scene::Crater if relief.on.mark[i] => {
                    let d = size.middle().far(p);
                    return base + if d < Lay::RIM - 14 * WORLD { SAND } else { RED };
                }
                // What it threw out lies in rays about it.
                Scene::Crater if mark[i] < 150 && ray(size.middle(), p, seeds[4]) => return base + RED,
                Scene::Wadi if relief.on.mark[i] => return base + SAND,
                _ => {}
            }
            if scene == Scene::River && shore[i] < 60 && fords(relief, p) {
                return base + SAND;
            }
            if burnt[i] && edge[i] > 6 + ragged {
                return if fine > 430 { base + EARTH } else { ASH };
            }
            // It is green where there is water.
            let green = if scene == Scene::Shores { 40 } else { 26 };
            if shore[i] < green + ragged * 4 {
                return LUSH;
            }
            base + if trodden { earth } else { grass }
        })
        .collect();
    Painted { kinds, fields, burnt }
}

/// Whether `p` is on a ford of the river.
fn fords(relief: &Relief, p: P) -> bool {
    relief.on.keep.iter().any(|&(q, r)| r > 20 * WORLD && q.far(p) < 17 * WORLD)
}

/// Whether one of the rays that lead away from `middle` lies at `p`.
fn ray(middle: P, p: P, seed: u32) -> bool {
    let turn = middle.to(p).bearing().0 as i64;
    let d = middle.far(p);
    // Seventeen of them, each as long and as wide as it likes.
    let k = turn * 17 / 65_536;
    let off = (turn * 17 % 65_536 - 32_768).abs();
    let own = noise(P::new(k * 1_000, 0), 700, 1, seed);
    off < 9_000 + own * 6 && d < Lay::RIM + (38 + own / 25) * WORLD
}

/// Round fields on level ground away from the starts, large and small.
fn fields(relief: &Relief, near: &[i32], rng: &mut Pcg32) -> Vec<(P, i64)> {
    let size = relief.size;
    let mut out: Vec<(P, i64)> = Vec::new();
    for _ in 0..900 {
        let r = roll(rng, 12, 21) * WORLD;
        let p = P::new(roll(rng, 20, size.w() / WORLD - 20) * WORLD, roll(rng, 20, size.h() / WORLD - 20) * WORLD);
        let room = near[relief.near(p)] as i64 * CELL / 5;
        let free = relief.starts.iter().all(|s| s.far(p) > r + 40 * WORLD);
        if out.len() < 18 && room > r + 4 * WORLD && free && out.iter().all(|&(q, o)| q.far(p) > r + o + 2 * WORLD) {
            out.push((p, r));
        }
    }
    out
}

/// What grows at `p` in the round field of `r` about `q`: each is cut like a cake, into one piece to four.
fn crop(q: P, r: i64, p: P) -> u8 {
    let own = q.x / WORLD * 7 + q.y / WORLD * 13 + r;
    let pieces = [1, 1, 2, 4][(own % 4) as usize];
    let piece = (q.to(p).bearing().0 as i64 + own * 997).rem_euclid(65_536) * pieces / 65_536;
    ((own / 5 + piece * 3) % 4) as u8
}

/// Something that grows or lies about: a template's name, where, and how it is turned (in
/// 65,536ths).
pub(super) type Thing = (&'static str, P, u16);

pub(super) struct Dresser<'a> {
    pub relief: &'a Relief,
    pub roads: &'a Roads,
    /// The spots to keep clear, and how far round them.
    pub clear: Vec<(P, i64)>,
    pub burnt: &'a [bool],
    pub mood: Mood,
}

impl Dresser<'_> {
    fn open(&self, p: P, road: i64) -> bool {
        self.clear.iter().all(|&(q, r)| q.far(p) > r) && self.roads.distance(p) > road
    }

    /// Trees in groves with single ones between, bushes round them, and rocks under the cliffs.
    pub fn grow(&self, rng: &mut Pcg32) -> Vec<Thing> {
        const STEP: i64 = 7 * WORLD;
        const OUT: i64 = 30 * WORLD;
        let size = self.relief.size;
        let seeds = [0; 3].map(|_| rng.next_u32());
        let cliff: Vec<bool> = (0..self.relief.z.len()).map(|i| self.relief.cliff(i)).collect();
        let near = distance(&cliff, self.relief.w);
        // Some maps are barer than others.
        let bare = roll(rng, -60, 120)
            + match self.mood {
                Mood::Green => -170,
                Mood::Pale => 150,
                _ => 0,
            };
        let on = &self.relief.on;
        let (shore, mark) = (distance(&on.wet, self.relief.w), distance(&on.mark, self.relief.w));
        let scene = self.relief.scene;
        let mut out = Vec::new();
        for y in (-OUT..size.h() + OUT).step_by(STEP as usize) {
            for x in (-OUT..size.w() + OUT).step_by(STEP as usize) {
                let p = P::new(x + roll(rng, 0, STEP - 1), y + roll(rng, 0, STEP - 1));
                let (dice, turn) = (roll(rng, 0, 999), rng.next_u32() as u16);
                let far = near[self.relief.near(p)];
                let grove = noise(p, 520, 3, seeds[0]) - bare;
                let scrub = noise(p, 300, 2, seeds[1]) - bare / 2;
                let i = self.relief.near(p);
                let bald = matches!(scene, Scene::Salt | Scene::Airstrip | Scene::Town) && mark[i] < 9
                    || scene == Scene::Wadi && mark[i] == 0;
                if far < 4 || shore[i] < 4 || bald {
                    continue;
                }
                let name = if shore[i] < 24 {
                    match dice {
                        0..=190 => "TreePalm",
                        191..=330 => "BushSavanna",
                        331..=400 => "TreeAcacia",
                        _ => continue,
                    }
                } else if self.burnt[i] {
                    match dice {
                        0..=55 => "TreeStump",
                        56..=70 => "RocksSavannaSmall",
                        _ => continue,
                    }
                } else if far < 11 && dice < 260 {
                    ["RocksSavanna", "RocksSavannaSmall", "RocksSavannaLarge"][(dice % 3) as usize]
                } else if dice < 16 + (grove - 120).clamp(0, 600) * 9 / 10 {
                    if dice % 5 == 0 { "TreeAcaciaYoung" } else { "TreeAcacia" }
                } else if dice > 940 - (scrub - 40).clamp(0, 500) * 6 / 10 {
                    "BushSavanna"
                } else if dice > 928 {
                    "RocksSavannaSmall"
                } else {
                    continue;
                };
                let road = if name.starts_with("Tree") { 6 } else { 4 } * WORLD;
                if self.open(p, road) {
                    out.push((name, p, turn));
                }
            }
        }
        out
    }

    /// Palms and what people leave lying, round the houses.
    pub fn litter(&self, homes: &[Home], villages: &[P], rng: &mut Pcg32) -> Vec<Thing> {
        let mut out = Vec::new();
        let kinds = [
            "TreePalm",
            "BushSavanna",
            "CrateSavanna",
            "BarrelSavanna",
            "ChainLinkFence",
            "CarSavanna",
            "TireSavanna",
            "TreeAcacia",
        ];
        for &middle in villages {
            for _ in 0..34 {
                let by = P::new(roll(rng, -34, 34) * WORLD, roll(rng, -34, 34) * WORLD);
                let (p, kind) = (middle.plus(by), kinds[rng.below(kinds.len() as u32) as usize]);
                let turn = rng.next_u32() as u16;
                let i = self.relief.near(p);
                let free = homes.iter().all(|h| h.at.far(p) > HOUSES[h.kind].radius * 3 / 2 + 2 * WORLD)
                    && out.iter().all(|&(_, q, _): &Thing| q.far(p) > 5 * WORLD);
                if free && !self.relief.cliff(i) && self.roads.distance(p) > 4 * WORLD && middle.far(p) < 36 * WORLD {
                    out.push((kind, p, turn));
                }
            }
        }
        out
    }
}
