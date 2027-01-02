//! What stands where: starts, supplies, buildings to capture, houses. Everything is chosen for the
//! first player and set down turned for the second.

use g2_sim::defs::Tech;
use g2_sim::nav::{Grid, Obstacle};
use g2_sim::rng::Pcg32;
use g2_sim::{Angle, Fx, Vec2};

use super::grid::{P, Reach, Way, distance, roll, shuffle};
use super::relief::Relief;
use super::scene::Scene;
use super::{CELL, Miss, Size, WORLD, fixed};

/// A cell of the sim's grid in SAGE units.
const NAV: i64 = g2_sim::nav::CELL * WORLD;

/// The ground as the sim's armies see it.
pub(super) struct Ground {
    size: Size,
    pub w: usize,
    pub blocked: Vec<bool>,
    /// Those of them that are nothing but cliff.
    pub cliffs: Vec<bool>,
    /// How far each cell is from the nearest blocked one, in fifths of a cell.
    pub room: Vec<i32>,
}

impl Ground {
    pub fn of(relief: &Relief) -> Ground {
        let size = relief.size;
        let (w, h) = Grid::dims(Fx::from_int(size.w() / WORLD), Fx::from_int(size.h() / WORLD));
        let (blocked, cliffs): (Vec<bool>, Vec<bool>) = (0..w * h)
            .map(|i| {
                // The grid has a row and a column beyond the edge, so the outermost cells within it are
                // closed too: then it is the same from either end.
                let (x, y) = (i % w, i / w);
                if x == 0 || y == 0 || x + 2 >= w || y + 2 >= h {
                    return (true, false);
                }
                // Every height cell the middle touches: turned round, a spot between two lies between them again.
                let c = P::new(x as i64 * NAV + NAV / 2, y as i64 * NAV + NAV / 2);
                let by = |v: i64| if v % CELL == 0 { [v - 1, v] } else { [v; 2] };
                let half = NAV / 2;
                let corners = [(-half, -half), (half, -half), (-half, half), (half, half)];
                let sunk = corners.iter().any(|&(x, y)| relief.sunk(c.plus(P::new(x, y)), 0));
                let cliff = by(c.y).iter().any(|&y| by(c.x).iter().any(|&x| relief.cliff(relief.corner(P::new(x, y)))));
                (sunk || cliff, cliff && !sunk)
            })
            .unzip();
        let room = distance(&blocked, w);
        Ground { size, w, blocked, cliffs, room }
    }

    pub fn size(&self) -> Size {
        self.size
    }

    /// Whether `p` is on the map, off its outermost cells.
    pub fn inside(&self, p: P) -> bool {
        self.size.inside(p, NAV)
    }

    /// The cell `p` is in.
    pub fn cell(&self, p: P) -> usize {
        (p.y / NAV) as usize * self.w + (p.x / NAV) as usize
    }

    pub fn centre(&self, i: usize) -> P {
        P::new((i % self.w) as i64 * NAV + NAV / 2, (i / self.w) as i64 * NAV + NAV / 2)
    }

    /// How much room there is round `p`, in SAGE units.
    pub fn room_at(&self, p: P) -> i64 {
        self.room[self.cell(p)] as i64 * NAV / 5 - NAV / 2
    }

    /// The ways from `p` over open ground, dearer close to a cliff.
    pub fn reach(&self, p: P) -> Reach {
        self.reach_for(p, |_| 0)
    }

    /// The same where each cell costs `more` besides.
    pub fn reach_for(&self, p: P, more: impl Fn(usize) -> i64) -> Reach {
        Reach::from(&[self.cell(p)], self.w, self.blocked.len(), |i| {
            let near = (25 - self.room[i] as i64).max(0) / 5;
            (!self.blocked[i]).then(|| 10 + near * 2 + more(i))
        })
    }

    /// Closes what `obstacles` take, as the sim does.
    pub fn build_on(&mut self, obstacles: &[Obstacle]) {
        let of = |v: i64| Fx::from_int(v / WORLD);
        let grid = Grid::new(of(self.size.w()), of(self.size.h()), obstacles, &self.blocked);
        self.blocked =
            (0..self.blocked.len()).map(|i| grid.blocked((i % self.w) as i32, (i / self.w) as i32)).collect();
        self.room = distance(&self.blocked, self.w);
    }
}

/// What a way of so many SAGE units over open ground costs in a `Reach`.
fn road(world: i64) -> i64 {
    world / g2_sim::nav::CELL * 100
}

/// A house: the template it is drawn as and its size (`garrisonable.txt`): the radius, half its
/// length and half its width.
pub(super) struct House {
    pub template: &'static str,
    pub radius: i64,
    pub long: i64,
    pub wide: i64,
}

const fn house(template: &'static str, radius: i64, long: i64, wide: i64) -> House {
    House { template, radius, long, wide }
}

pub(super) const HOUSES: &[House] = &[
    house("GrassHut01", 15, 15, 28),
    house("GrassHut02", 10, 10, 15),
    house("GrassHut03", 12, 12, 13),
    house("GrassHut04", 14, 14, 22),
    house("Shack", 12, 12, 16),
    house("BarnShed", 22, 22, 26),
    house("MogadishuHouse06", 21, 30, 21),
    house("MogadishuHouse04", 24, 38, 24),
    house("MogadishuShop01", 20, 20, 20),
    house("MogadishuHouse10", 25, 25, 28),
    house("GasStation", 30, 30, 30),
    house("Tent01", 18, 18, 20),
    house("Tent04", 26, 45, 26),
    house("GuardTower", 10, 10, 12),
    house("WatchTower03", 10, 10, 10),
    house("AirfieldHanger01", 53, 53, 79),
    house("GasStation03", 16, 16, 34),
    house("MogadishuDome", 16, 16, 16),
    house("MogadishuHighrise01", 30, 30, 40),
    house("MogadishuHouse05", 25, 25, 28),
];

/// The numbers in `HOUSES` of what stands beside a runway.
const HANGARS: [usize; 3] = [15, 15, 16];

/// What a settlement is made of, as numbers into `HOUSES`: what it has one of, and what fills it.
#[derive(Clone, Copy)]
struct Village {
    one: &'static [usize],
    many: &'static [usize],
}

const KRAAL: Village = Village { one: &[5], many: &[0, 1, 2, 3, 3] };
const HAMLET: Village = Village { one: &[10], many: &[6, 7, 8, 9] };
/// Half of the town in the middle.
const TOWN: Village = Village { one: &[17, 18, 10], many: &[6, 7, 8, 9, 18, 19] };
const CAMP: Village = Village { one: &[13, 12], many: &[11, 11, 4] };

/// A building of the first player's half; its number in `HOUSES`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Home {
    pub kind: usize,
    pub at: P,
    pub facing: Angle,
}

impl Home {
    pub fn obstacle(self) -> Obstacle {
        let h = &HOUSES[self.kind];
        obstacle(self.at, h.radius, [h.wide, h.long], self.facing)
    }

    fn reach(self) -> i64 {
        let h = &HOUSES[self.kind];
        (h.long * h.long + h.wide * h.wide).isqrt()
    }
}

/// What takes up a circle and a box of half its width and length on the ground.
pub(super) fn obstacle(at: P, radius: i64, half: [i64; 2], facing: Angle) -> Obstacle {
    Obstacle { at: at.world(), radius: fixed(radius), half: half.map(fixed), ahead: facing.ahead() }
}

/// How large a circle round a supply pile, and round the box of each building to capture, in SAGE units
/// (a test compares them with the rules).
pub(super) const PILE: i64 = 24;
pub(super) const fn reach(tech: Tech) -> i64 {
    match tech {
        Tech::Derrick => 47,
        Tech::Refinery => 82,
        Tech::Hospital => 102,
        Tech::RepairBay => 58,
        Tech::Artillery => 47,
        Tech::Pad => 95,
        // Only missions have one.
        Tech::Silo => 101,
    }
}

/// What the first player's half has.
#[derive(Default)]
pub(super) struct Places {
    pub supplies: Vec<(P, i64)>,
    pub tech: Vec<(P, Tech, Angle)>,
    pub homes: Vec<Home>,
    /// The middles of the settlements.
    pub villages: Vec<P>,
}

/// Supplies as the maps we import have them.
const DOCK: i64 = 30_000;
const PILE_WORTH: i64 = 11_250;
pub(super) const SMALL: i64 = 3_750;

pub(super) struct Chooser<'a> {
    pub ground: &'a Ground,
    pub size: Size,
    pub starts: [P; 2],
    /// How far each cell is from either start.
    pub far: [Reach; 2],
    /// What is taken, and how much room it wants.
    taken: Vec<(P, i64)>,
    /// How many of those belong to the scenery, which only wants the room it says.
    kept: usize,
}

impl<'a> Chooser<'a> {
    pub fn new(ground: &'a Ground, size: Size, starts: [P; 2], keep: &[(P, i64)]) -> Chooser<'a> {
        let far = starts.map(|s| ground.reach(s));
        Chooser { ground, size, starts, far, taken: keep.to_vec(), kept: keep.len() }
    }

    /// A spot with `room` round it and `apart` from all there is, that is `fit` by how far it is from
    /// its own start and from the other; `None` if there is none.
    fn spot(&mut self, rng: &mut Pcg32, room: i64, apart: i64, fit: impl Fn(P, i64, i64) -> bool) -> Option<P> {
        let (size, ground) = (self.size, self.ground);
        let mut all = Vec::new();
        for y in (2..size.h() / NAV - 1).step_by(2) {
            for x in (2..size.w() / NAV - 1).step_by(2) {
                let p = P::new(x * NAV, y * NAV);
                let i = ground.cell(p);
                let [Some(own), Some(other)] = [0, 1].map(|k| self.far[k].cost[i]) else { continue };
                let (twin, middle) = (size.turn(p), size.middle());
                // Level with the middle the computer would go about it the same way for both (`spiral_cell`).
                let aside = p.x != middle.x && p.y != middle.y;
                if aside
                    && size.inside(p, 16 * WORLD)
                    && ground.room_at(p) >= room
                    && p.far(twin) >= apart * 2
                    && self.taken.iter().enumerate().all(|(k, &(q, r))| {
                        let by = if k < self.kept { r + room } else { apart.max(r) };
                        q.far(p) >= by && q.far(twin) >= by
                    })
                    && fit(p, own, other)
                {
                    all.push(p);
                }
            }
        }
        if all.is_empty() {
            return None;
        }
        let p = all[rng.below(all.len() as u32) as usize];
        self.taken.push((p, apart));
        Some(p)
    }

    /// Chooses everything but the houses.
    pub fn choose(&mut self, rng: &mut Pcg32) -> Result<Places, Miss> {
        let (mut out, starts) = (Places::default(), self.starts);
        let u = WORLD;
        self.taken.push((starts[0], 40 * u));
        // At home, where the first supply centre goes: near, but not in the way of the base.
        let home =
            self.spot(rng, 12 * u, 40 * u, |p, own, _| (42 * u..=54 * u).contains(&p.far(starts[0])) && own < road(80));
        out.supplies.push((home.ok_or(Miss::Supplies)?, DOCK));
        // To expand to, clearly on its own side.
        let second =
            self.spot(rng, 20 * u, 62 * u, |_, own, other| own > road(105) && own < road(230) && own * 3 < other * 2);
        out.supplies.push((second.ok_or(Miss::Supplies)?, DOCK));
        // To fight for, as far from the one as from the other.
        if rng.below(3) > 0 {
            let even = |_: P, own: i64, other: i64| own * 10 < other * 12 && other * 10 < own * 12;
            let worth = if rng.below(3) == 0 { DOCK } else { PILE_WORTH };
            if let Some(p) = self.spot(rng, 16 * u, 45 * u, even) {
                out.supplies.push((p, worth));
            }
        }
        for _ in 0..roll(rng, 1, 2) {
            let worth = if rng.below(3) == 0 { PILE_WORTH } else { SMALL };
            if let Some(p) = self.spot(rng, 9 * u, 34 * u, |_, own, other| own > road(65) && own < other) {
                out.supplies.push((p, worth));
            }
        }
        for k in 0..roll(rng, 1, 2) {
            let Some(p) = self.spot(rng, 12 * u, 34 * u, |_, own, other| own > road(62) && own * 10 < other * 9) else {
                if k == 0 {
                    return Err(Miss::Tech);
                }
                break;
            };
            out.tech.push((p, Tech::Derrick, eighth(rng)));
        }
        let mut others = [Tech::Refinery, Tech::Hospital, Tech::RepairBay, Tech::Artillery, Tech::Pad];
        shuffle(rng, &mut others);
        for &kind in &others[..roll(rng, 1, 2) as usize] {
            let p = self.spot(rng, 18 * u, 40 * u, |_, own, other| own > road(95) && own < other);
            out.tech.extend(p.map(|p| (p, kind, eighth(rng))));
        }
        for _ in 0..roll(rng, 1, 2) {
            // People live where a road can get to them.
            let p = self.spot(rng, 20 * u, 48 * u, |_, own, other| own > road(95) && own < other);
            out.villages.extend(p);
        }
        Ok(out)
    }

    /// Builds the settlements beside the roads there are, and a watch tower or two by the ramps.
    pub fn settle(&mut self, rng: &mut Pcg32, relief: &Relief, roads: &super::roads::Roads, out: &mut Places) {
        let kinds = [KRAAL, HAMLET, CAMP];
        let main = relief.on.line.map(|(a, b)| (a, a.to(b).bearing()));
        // Half the town lies along the first half of its street.
        let town = main.filter(|_| relief.scene == Scene::Town);
        let mut middles: Vec<(P, bool)> = out.villages.iter().map(|&p| (p, false)).collect();
        middles.extend(town.map(|(end, along)| (end.plus(Way::of(along).go(26 * WORLD, 0)), true)));
        for (k, &(middle, in_town)) in middles.iter().enumerate() {
            let village = if in_town { TOWN } else { kinds[(rng.below(3) as usize + k) % kinds.len()] };
            let street = town.filter(|_| in_town).map(|t| t.1).or_else(|| roads.runs_at(middle));
            let street = street.unwrap_or_else(|| eighth(rng));
            let mut want: Vec<usize> = village.one.to_vec();
            for _ in 0..if in_town { 13 } else { roll(rng, 4, 7) } {
                want.push(village.many[rng.below(village.many.len() as u32) as usize]);
            }
            // Along the street on both sides, a second row behind the first.
            let way = Way::of(street);
            let mut lots = Vec::new();
            for row in [9, -9, 20, -20] {
                for k in -3..=3 {
                    lots.push((row, way.go((k * 11 + roll(rng, -2, 2)) * WORLD, (row + roll(rng, -1, 1)) * WORLD)));
                }
            }
            lots.sort_by_key(|(row, by)| (row.abs() + by.x.abs().max(by.y.abs()) / WORLD, by.x, by.y));
            let mut built: Vec<Home> = Vec::new();
            for (row, by) in lots {
                let Some(&kind) = want.first() else { break };
                let at = middle.plus(by).whole();
                // Its long side to the street, more or less.
                let h = &HOUSES[kind];
                let quarter = if h.long > h.wide { 16_384 } else { 0 };
                let turn = if row > 0 { 16_384 } else { 49_152 };
                let askew = Angle(roll(rng, -900, 900) as i16 as u16);
                let home = Home { kind, at, facing: street.plus(Angle(turn)).plus(Angle(quarter)).plus(askew) };
                let reach = home.reach();
                let clear = self.size.inside(at, reach + 8 * WORLD)
                    && self.ground.room_at(at) > reach + 5 * WORLD
                    && roads.distance(at) > reach + 20
                    && built.iter().all(|o| o.at.far(at) > o.reach() + reach + 14)
                    && self.taken.iter().enumerate().all(|(k, &(q, r))| {
                        // What the scenery keeps free, the town may use.
                        let by = if k < self.kept { if in_town { 0 } else { r } } else { 14 * WORLD };
                        q == middle || [q, self.size.turn(q)].iter().all(|q| q.far(at) >= reach + by)
                    });
                if clear {
                    built.push(home);
                    want.remove(0);
                }
            }
            out.homes.extend(built);
        }
        // Hangars along one side of the runway, their gates to it.
        if let Some((end, along)) = main.filter(|_| relief.scene == Scene::Airstrip) {
            for (k, &kind) in HANGARS[..roll(rng, 2, 3) as usize].iter().enumerate() {
                let by = Way::of(along).go((10 + 32 * k as i64) * WORLD, 24 * WORLD);
                let home = Home { kind, at: end.plus(by).whole(), facing: along.plus(Angle(16_384)) };
                let clear = self.ground.room_at(home.at) > home.reach() + 3 * WORLD
                    && roads.distance(home.at) > home.reach() + 20
                    && self.taken[self.kept..].iter().all(|&(q, _)| {
                        [q, self.size.turn(q)].iter().all(|q| q.far(home.at) > home.reach() + 12 * WORLD)
                    });
                if clear && self.size.inside(home.at, home.reach() + 6 * WORLD) {
                    out.homes.push(home);
                }
            }
        }
        // Somebody watches the ways up.
        for r in &relief.ramps {
            let side = if rng.below(2) == 0 { 1 } else { -1 };
            let at = r.at.plus(Way::of(r.up).go(17 * WORLD, side * (r.half + 7 * WORLD))).whole();
            let [own, other] = [0, 1].map(|k| self.starts[k].far(at));
            let open = self.size.inside(at, 12 * WORLD) && self.ground.room_at(at) > 5 * WORLD;
            if own < other
                && own > 62 * WORLD
                && open
                && roads.distance(at) > 40
                && rng.below(2) == 0
                && out.homes.iter().all(|h| h.at.far(at) > 14 * WORLD)
                && self.taken.iter().all(|&(q, r)| q.far(at).min(self.size.turn(q).far(at)) > r.min(18 * WORLD))
            {
                out.homes.push(Home { kind: 13 + rng.below(2) as usize, at, facing: r.up });
            }
        }
    }
}

/// One of the eight ways to face.
fn eighth(rng: &mut Pcg32) -> Angle {
    Angle(rng.below(8) as u16 * 8_192)
}

impl P {
    /// The nearest spot at whole world units, which the picture's floats hold exactly.
    pub fn whole(self) -> P {
        let near = |v: i64| (v + WORLD / 2).div_euclid(WORLD) * WORLD;
        P::new(near(self.x), near(self.y))
    }

    pub fn world(self) -> Vec2 {
        Vec2::new(fixed(self.x), fixed(self.y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_stands_there_is_as_large_as_the_rules_say() {
        let r = g2_rules::rules();
        let pile = r.def(g2_rules::ids::SUPPLY_PILE);
        assert!(pile.radius <= fixed(PILE), "a pile: {:?}", pile.radius);
        for tech in Tech::ALL {
            let def = r.def(r.tech(tech));
            let corner = def.body.map_or(def.radius, |[a, b]| Vec2::new(a, b).length());
            assert!(corner <= fixed(reach(tech)), "{tech:?}: {corner:?}");
        }
    }
}
