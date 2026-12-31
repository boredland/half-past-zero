//! What only the picture has: the paint on the ground, trees, bushes and rocks, and litter. It is
//! strewn over the whole map at once, so the two halves don't look like one and its copy.

use g2_sim::rng::Pcg32;

use super::WORLD;
use super::grid::{P, distance, noise, roll};
use super::places::{HOUSES, Home};
use super::relief::{FLOOR, Relief};
use super::roads::Roads;

/// The savanna's ground, by the names the client knows the tones of (`terrain/tones.rs`).
pub(super) const PAINT: [&str; 7] = [
    "GrassSavanna",
    "GrassSavannaStraw",
    "GrassSavannaOlive",
    "DirtSavanna",
    "SandSavanna",
    "RockSavanna",
    "DirtSavannaRed",
];
const OCHRE: u8 = 0;
const STRAW: u8 = 1;
const OLIVE: u8 = 2;
const EARTH: u8 = 3;
const SAND: u8 = 4;
const ROCK: u8 = 5;
const RED: u8 = 6;

/// The kind of ground (`PAINT`) of every height cell, laid out like the relief's samples.
pub(super) fn paint(relief: &Relief, roads: &Roads, rng: &mut Pcg32) -> Vec<u8> {
    let seeds = [0; 4].map(|_| rng.next_u32());
    let cliff: Vec<bool> = (0..relief.z.len()).map(|i| relief.cliff(i)).collect();
    let near = distance(&cliff, relief.w);
    let mut trodden = vec![false; relief.z.len()];
    roads.points().for_each(|p| trodden[relief.near(p)] = true);
    let road = distance(&trodden, relief.w);
    // How red the earth is differs from map to map.
    let red = roll(rng, -350, 250);
    (0..relief.z.len())
        .map(|i| {
            let p = relief.at(i);
            let n = |k: usize, scale: i64| noise(p, scale, 3, seeds[k]);
            let ragged = (n(3, 110) / 90) as i32;
            let earth = if n(2, 600) > red { EARTH } else { RED };
            // The foot of a cliff is all scree and earth, and roads fray into the grass.
            if near[i] <= 5 {
                ROCK
            } else if near[i] < 17 + ragged * 2 || road[i] < 12 + ragged {
                earth
            } else if n(1, 460) > 260 {
                if relief.level[i] > 0 { SAND } else { earth }
            } else if n(0, 380) + n(3, 110) / 3 > 170 {
                STRAW
            } else if n(0, 380) + n(3, 110) / 3 < -190 - (relief.z[i] - FLOOR).max(0) as i64 * 3 {
                OLIVE
            } else {
                OCHRE
            }
        })
        .collect()
}

/// Something that grows or lies about: a template's name, where, and how it is turned (in
/// 65,536ths).
pub(super) type Thing = (&'static str, P, u16);

pub(super) struct Dresser<'a> {
    pub relief: &'a Relief,
    pub roads: &'a Roads,
    /// The spots to keep clear, and how far round them.
    pub clear: Vec<(P, i64)>,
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
        let bare = roll(rng, -120, 200);
        let mut out = Vec::new();
        for y in (-OUT..size.h() + OUT).step_by(STEP as usize) {
            for x in (-OUT..size.w() + OUT).step_by(STEP as usize) {
                let p = P::new(x + roll(rng, 0, STEP - 1), y + roll(rng, 0, STEP - 1));
                let (dice, turn) = (roll(rng, 0, 999), rng.next_u32() as u16);
                let far = near[self.relief.near(p)];
                let grove = noise(p, 520, 3, seeds[0]) - bare;
                let scrub = noise(p, 300, 2, seeds[1]) - bare / 2;
                if far < 4 {
                    continue;
                }
                let name = if far < 11 && dice < 260 {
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
