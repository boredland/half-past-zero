//! Random maps: a whole map from a seed, ours from the first cliff to the last bush.
//!
//! The name says everything about one: `random:<version>:<seed>:<size>:<players>`, for instance
//! `random:2:7:400:2`. Replays and online games carry only that, so the same name must give the same
//! map on every machine: all that ends up in the `MapDef` is made with whole numbers, the sim's fixed
//! point and its random numbers. `VERSION` goes up with every change that alters a map (a test has the
//! hashes of a few).
//!
//! How one is made: the seed is dealt a `Scene`, which is what one remembers of the map (a river, a crater,
//! a town), and a `Mood`, its colours (`scene`). The scene brings a `Lay`, which says where the high ground
//! is, and noise gives it its shape (`relief`);
//! starts, supplies, buildings to capture and villages are chosen by rule for the first player
//! (`places`); roads join them (`roads`), and the ways the computer's armies follow are looked for
//! (`ways`). The other half is the first turned by half a turn about the middle, exactly. If anything
//! is missing or can't be reached, the seed's next attempt has its turn. Then the ground is painted and
//! planted (`dress`), and everything goes into a `MapFile`, which the client draws like an imported one.
//!
//! Players know a map by its `code`, `2-7`: version and seed.
//!
//! So far there is one size, for two players, in the savanna. More sizes are more `Size`s, more climates
//! other paint and plants in `dress`, more players other turns than `Size::turn`.
//!
//! The idea of laying out a coarse plan first and putting the noise into it comes from
//! WaveFunctionCollapse and ProceduralTerrains (both MIT); no code of either is used.

mod dress;
mod grid;
mod places;
mod relief;
mod roads;
mod scene;
mod ways;

use g2_sim::map::{BridgeDef, Heights, TechSite, Way};
use g2_sim::rng::Pcg32;
use g2_sim::{Angle, Fx, MapDef, Vec2};

use crate::{
    BRIDGE_DECK_WIDTH, BRIDGE_HP, MapFile, MapObject, Props, Road, SAGE_PER_CELL, SAGE_PER_HEIGHT_STEP, SAGE_PER_WORLD,
    TextureClass, Water,
};
use grid::P;
use places::{Chooser, Ground, HOUSES, PILE, obstacle};
pub use relief::Lay;
use relief::{FLOOR, Relief, WATER};
pub use scene::{Mood, Scene};

/// Goes up with every change that alters a map: an old replay's map is then refused, not mistaken.
pub const VERSION: u32 = 2;

/// Seeds and the fingerprints of their maps. When these change, so does every map there is a replay of, and
/// `VERSION` has to go up with them. A test compares them, natively and in WebAssembly.
pub const KNOWN: &[(u64, u64)] = &[
    (1, 0x696205bd89346c6c),
    (2, 0xde15bf27bcf4188e),
    (3, 0xb9d770324eea9cc5),
    (4, 0x58af4873a2ad36c8),
    (5, 0x321fa0162c05a10e),
    (6, 0x21332dba289a1270),
    (7, 0x3e8b9a37a273b69b),
    (8, 0x22174223350342e5),
    (9, 0xa5eeb874b9940d2b),
    (10, 0xa50031225e5885d6),
    (2138022361802702867, 0xa4943e60554dc88b),
];

/// Whether this machine makes the maps of `KNOWN` as they are written down.
pub fn check_known() -> Result<(), String> {
    let mut now = Vec::new();
    for &(seed, _) in KNOWN {
        now.push((seed, Recipe::new(seed).make()?.def.fingerprint()));
    }
    let list: String = now.iter().map(|(seed, print)| format!("    ({seed}, 0x{print:016x}),\n")).collect();
    let what = "maps changed: raise `VERSION` and write these down";
    if now == KNOWN { Ok(()) } else { Err(format!("{what}\n{list}")) }
}

/// What the names of random maps begin with.
pub const PREFIX: &str = "random:";

/// How many times a seed is tried before it is given up: of 12,000 seeds the worst needed 12. Codes
/// come from others, and none may keep a page busy for long.
const ATTEMPTS: u64 = 40;

/// SAGE units, in which everything is laid out, to a world unit and to a height cell.
const WORLD: i64 = SAGE_PER_WORLD;
const CELL: i64 = SAGE_PER_CELL;
/// Height cells the land goes on for past the map, for the eye.
const BORDER: i64 = 36;
/// World units between the sim's height samples: a cell of its grid, which divides the map evenly, as the
/// height map's cells don't in fixed point.
const SAMPLE: i64 = g2_sim::nav::CELL;

/// How large a map is, in height cells. A multiple of 6 on either side, so that it ends with a cell of
/// the sim's grid too and is the same turned round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    across: i64,
    down: i64,
}

impl Size {
    /// 400 by 400, as Crater Ridge.
    pub const MEDIUM: Size = Size { across: 240, down: 240 };

    /// The size with that number of world units a side.
    fn named(world: &str) -> Option<Size> {
        (world == "400").then_some(Size::MEDIUM)
    }

    fn w(self) -> i64 {
        self.across * CELL
    }

    fn h(self) -> i64 {
        self.down * CELL
    }

    fn middle(self) -> P {
        P::new(self.w() / 2, self.h() / 2)
    }

    /// Where `p` is for the other player.
    fn turn(self, p: P) -> P {
        P::new(self.w() - p.x, self.h() - p.y)
    }

    /// What `of` gives for `p` and for the other player's `p` together, the same for both.
    fn even(self, p: P, of: impl Fn(P) -> i64) -> i64 {
        (of(p) + of(self.turn(p))) * 5 / 7
    }

    /// Whether `p` is on the map and `margin` from its edge.
    fn inside(self, p: P, margin: i64) -> bool {
        p.x >= margin && p.y >= margin && p.x <= self.w() - margin && p.y <= self.h() - margin
    }
}

/// Which random map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recipe {
    pub seed: u64,
    pub size: Size,
}

/// Why an attempt came to nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Miss {
    /// No way between the starts.
    Apart,
    /// Nowhere to put a player's supplies.
    Supplies,
    /// Nowhere to put a derrick.
    Tech,
    /// Too little ground to build a base on.
    Cramped,
    /// Something is there that nobody gets to.
    CutOff,
    /// Every way between the starts leads through the same gap.
    OneWay,
}

/// A finished map.
#[derive(Debug)]
pub struct Made {
    pub def: MapDef,
    pub scene: Scene,
    pub mood: Mood,
    /// What was wrong with the attempts before.
    pub misses: Vec<Miss>,
    file: MapFile,
}

impl Made {
    /// The map for drawing, with the sim's in it (`MapFile::to_map_def`).
    pub fn into_file(self) -> MapFile {
        MapFile { made: Some(Box::new(self.def)), ..self.file }
    }
}

impl Recipe {
    /// A two-player map of the one size there is.
    pub fn new(seed: u64) -> Recipe {
        Recipe { seed, size: Size::MEDIUM }
    }

    pub fn name(self) -> String {
        format!("{PREFIX}{VERSION}:{}:{}:2", self.seed, self.size.across * CELL / WORLD)
    }

    /// The map called `name`; an error says what this version can't make of it.
    pub fn named(name: &str) -> Result<Recipe, String> {
        let bad = |what: &str| format!("map {name:?}: {what}");
        let parts: Vec<&str> = name.strip_prefix(PREFIX).ok_or_else(|| bad("not a random map"))?.split(':').collect();
        let [version, seed, size, players] = parts[..] else {
            return Err(bad("expected random:<version>:<seed>:<size>:<players>"));
        };
        if version != VERSION.to_string() {
            return Err(other_version(version, seed));
        }
        if players != "2" {
            return Err(bad("only for 2 players so far"));
        }
        let size = Size::named(size).ok_or_else(|| bad("the only size so far is 400"))?;
        let recipe = Recipe { seed: seed.parse().map_err(|_| bad("the seed is no number"))?, size };
        // One map, one name: replays compare them.
        if recipe.name() == name { Ok(recipe) } else { Err(bad("the seed is oddly written")) }
    }

    /// What players call it by: `2-7` is seed 7 of version 2 of the generator. The version is in it because
    /// another one makes another map of the same seed.
    pub fn code(self) -> String {
        format!("{VERSION}-{}", self.seed)
    }

    /// The map somebody typed in or pasted: a `code`, the whole name, or the seed alone.
    pub fn typed(text: &str) -> Result<Recipe, String> {
        let text = text.trim();
        if text.starts_with(PREFIX) {
            return Recipe::named(text);
        }
        let (version, seed) = text.split_once('-').map_or((None, text), |(v, s)| (Some(v), s));
        let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
        if !digits(seed) || !version.is_none_or(digits) {
            return Err(format!("A map code looks like {VERSION}-12345."));
        }
        if let Some(other) = version.filter(|&v| v.parse() != Ok(VERSION)) {
            return Err(other_version(other, seed));
        }
        seed.parse().map(Recipe::new).map_err(|_| "That map code is too long.".to_owned())
    }

    /// What its map is like, without making it.
    pub fn scene(self) -> Scene {
        Scene::of(self.seed)
    }

    /// How many can play on it.
    pub fn starts(self) -> usize {
        2
    }

    /// Makes the map: the first of the seed's attempts that comes out right.
    pub fn make(self) -> Result<Made, String> {
        let mut making = Making::new(self);
        loop {
            if let Some(made) = making.step() {
                return made;
            }
        }
    }

    fn attempt(self, attempt: u64) -> Result<Made, Miss> {
        let size = self.size;
        let mut rng = Pcg32::new(self.seed, attempt);
        let rng = &mut rng;
        let (scene, mood) = (Scene::of(self.seed), Mood::of(self.seed));
        let start = start(size, rng);
        let starts = [start, size.turn(start)];
        let relief = Relief::new(size, scene, starts, rng)?;

        let mut ground = Ground::of(&relief);
        let mut chooser = Chooser::new(&ground, size, starts, &relief.on.keep);
        let mut places = chooser.choose(rng)?;
        // Roads go to the villages first, then to what pays; nobody builds one to a few crates.
        let to: Vec<P> = (places.villages.iter().copied())
            .chain(places.supplies.iter().filter(|s| s.1 > places::SMALL).map(|s| s.0))
            .chain(places.tech.iter().map(|t| t.0))
            .collect();
        let winding = rng.next_u32();
        let wind = |p| (size.even(p, |p| grid::noise(p, 150, 2, winding)) + 700).clamp(0, 1400) / 25;
        let mut streets = relief.on.bridges.clone();
        if let Some((end, other)) = relief.on.line.filter(|_| scene == Scene::Town) {
            // The main street, with a street across each half of the town. They meet at `cross`.
            let along = grid::Way::of(end.to(other).bearing());
            let cross = end.plus(along.go(28 * WORLD, 0));
            let half = [end].into_iter().chain([-26, 26].map(|by| cross.plus(along.go(0, by * WORLD))));
            streets.extend(half.flat_map(|p| [(cross, p), (size.turn(cross), size.turn(p))]));
            streets.push((cross, size.turn(cross)));
        }
        let roads = roads::Roads::new(size, &ground, starts, &streets, &to, wind, winding);
        chooser.settle(rng, &relief, &roads, &mut places);

        let half = Angle(32_768);
        let both = |p: P| [p, size.turn(p)];
        let homes: Vec<places::Home> = (places.homes.iter())
            .flat_map(|&h| [h, places::Home { at: size.turn(h.at), facing: h.facing.plus(half), ..h }])
            .collect();
        let mut taken: Vec<_> = homes.iter().map(|h| h.obstacle()).collect();
        taken.extend(places.supplies.iter().flat_map(|s| both(s.0)).map(|p| obstacle(p, PILE, [0; 2], Angle(0))));
        for &(p, kind, facing) in &places.tech {
            taken.extend(both(p).map(|p| obstacle(p, places::reach(kind), [0; 2], facing)));
        }
        ground.build_on(&taken);
        check(&relief, &ground, start, &places)?;
        if !ways::two(&ground, starts) {
            return Err(Miss::OneWay);
        }

        let mut ways = Vec::new();
        for (side, line) in ways::to_first(&ground, starts) {
            let line = |turned: bool| line.iter().map(|&p| if turned { size.turn(p) } else { p }.world()).collect();
            ways.push(Way { to: 0, side, points: line(false) });
            ways.push(Way { to: 1, side, points: line(true) });
        }
        ways.sort_by_key(|w| (w.to, w.side));

        let house = |h: &places::Home| {
            let kind = &HOUSES[h.kind];
            let body = [fixed(kind.wide), fixed(kind.long)];
            g2_sim::map::House { at: h.at.world(), radius: fixed(kind.radius), body, facing: h.facing }
        };
        // The bridges come last: nobody has to rely on one, as it can be shot down.
        let Ground { blocked: raw, cliffs, .. } = Ground::of(&relief);
        let bridges: Vec<BridgeDef> = relief.on.bridges.iter().map(|&ends| bridge(&raw, size, ends)).collect();
        let mut deck = vec![false; raw.len()];
        bridges.iter().flat_map(|b| &b.cells).for_each(|&i| deck[i as usize] = true);
        let def = MapDef {
            name: self.name(),
            width: Fx::from_int(size.w() / WORLD),
            height: Fx::from_int(size.h() / WORLD),
            spawns: starts.map(P::world).to_vec(),
            supply_piles: places.supplies.iter().flat_map(|&(p, n)| both(p).map(|p| (p.world(), n))).collect(),
            tech: (places.tech.iter())
                .flat_map(|&(p, kind, facing)| {
                    [(p, facing), (size.turn(p), facing.plus(half))].map(|(p, facing)| TechSite {
                        kind,
                        at: p.world(),
                        facing,
                    })
                })
                .collect(),
            terrain: raw.iter().zip(&deck).map(|(&raw, &deck)| raw && !deck).collect(),
            cliffs: cliffs.iter().zip(&deck).map(|(&cliff, &deck)| cliff && !deck).collect(),
            water: water(&relief),
            decks: if bridges.is_empty() { Vec::new() } else { deck },
            civilians: homes.iter().map(house).collect(),
            bridges,
            heights: heights(&relief),
            trains: Vec::new(),
            ways,
            zone: Vec::new(),
        };

        let paint = dress::paint(&relief, &roads, mood, rng);
        let mut clear: Vec<(P, i64)> = starts.map(|s| (s, 26 * WORLD)).to_vec();
        clear.extend(places.supplies.iter().flat_map(|s| both(s.0)).map(|p| (p, 13 * WORLD)));
        clear.extend(places.tech.iter().flat_map(|t| both(t.0)).map(|p| (p, 15 * WORLD)));
        clear.extend(homes.iter().map(|h| (h.at, HOUSES[h.kind].radius * 3 / 2 + 3 * WORLD)));
        clear.extend(paint.fields.iter().map(|&(p, r)| (p, r + 2 * WORLD)));
        let dresser = dress::Dresser { relief: &relief, roads: &roads, clear, burnt: &paint.burnt, mood };
        let villages: Vec<P> = places.villages.iter().flat_map(|&p| both(p)).collect();
        let mut things = dresser.litter(&homes, &villages, rng);
        things.extend(dresser.grow(rng));
        let file = file(&relief, &paint.kinds, &roads, &homes, &things);
        Ok(Made { def, scene, mood, misses: Vec::new(), file })
    }
}

/// Where the first player starts: near a corner, or towards the middle of a side. Never level with the middle
/// of the map: the computer lays out its base towards that, and there the two would go the same way.
fn start(size: Size, rng: &mut Pcg32) -> P {
    let whole = |v: i64| v / WORLD;
    let (w, h) = (whole(size.w()), whole(size.h()));
    let near = grid::roll(rng, 66, 86);
    let along = |rng: &mut Pcg32, n: i64| {
        if rng.below(5) < 3 { grid::roll(rng, 66, 100) } else { grid::roll(rng, n * 3 / 8, n / 2 - 6) }
    };
    // Even, so that it stands between cells whichever way round.
    let even = |v: i64| v / 2 * 2 * WORLD;
    let p = if rng.below(2) == 0 { (near, along(rng, h)) } else { (along(rng, w), near) };
    let p = P::new(even(p.0), even(p.1));
    // Either half may be the first: which corner a player gets must not follow from their number.
    let p = if rng.below(2) == 0 { P::new(size.w() - p.x, p.y) } else { p };
    if rng.below(2) == 0 { size.turn(p) } else { p }
}

/// Whether the first player gets everywhere they have to and can build at home. The second is no
/// worse off, with the same map turned round.
fn check(relief: &Relief, ground: &Ground, start: P, places: &places::Places) -> Result<(), Miss> {
    let size = ground.size();
    let far = ground.reach(start);
    let gets = |p: P, r: i64| {
        let near = |i: usize| ground.centre(i).far(p) <= r + 4 * WORLD;
        (0..ground.blocked.len()).any(|i| far.cost[i].is_some() && near(i))
    };
    // The first half's and the second's alike: either player may want the other's.
    let all = (places.supplies.iter().map(|s| (s.0, PILE)))
        .chain(places.tech.iter().map(|t| (t.0, places::reach(t.1))))
        .chain(places.homes.iter().map(|h| (h.at, HOUSES[h.kind].radius * 3 / 2)));
    if !gets(size.turn(start), 0) || !all.into_iter().all(|(p, r)| gets(p, r) && gets(size.turn(p), r)) {
        return Err(Miss::CutOff);
    }
    // Spots a large building may stand on, tried 6 world units apart: off the command centre and all that
    // stands there from the start, with the way out of either left free.
    let stands = (places.supplies.iter().map(|s| (s.0, PILE)))
        .chain(places.tech.iter().map(|t| (t.0, places::reach(t.1))))
        .chain(places.homes.iter().map(|h| (h.at, HOUSES[h.kind].radius)));
    let stands: Vec<(P, i64)> = stands.chain([(start, COMMAND)]).collect();
    let free = |p: P| {
        stands.iter().all(|&(at, r)| (p.x - at.x).abs() >= r + LARGE || (p.y - at.y).abs() >= r + LARGE + WAY_OUT)
    };
    let spots = (-10..=10).flat_map(|y| (-10..=10).map(move |x| P::new(x * 6 * WORLD, y * 6 * WORLD)));
    let spots = spots.filter(|by| by.far(P::new(0, 0)) <= 60 * WORLD).map(|by| start.plus(by));
    let room = spots.filter(|&p| ground.room_at(p) >= LARGE && relief.level_about(p, LARGE) && free(p)).count();
    if room >= YARD { Ok(()) } else { Err(Miss::Cramped) }
}

/// Half a large building, half a command centre, and what both keep free before their doors.
const LARGE: i64 = 12 * WORLD;
const COMMAND: i64 = 17 * WORLD;
const WAY_OUT: i64 = 8 * WORLD;

/// How many such spots there are within 60 of a start at least, of 317. By the sim's own measure
/// (`g2-tools figures`) that leaves 65 or more for a factory; the tightest of the two-player maps we import
/// has 68.
const YARD: usize = 92;

/// `v` SAGE units in world units.
fn fixed(v: i64) -> Fx {
    Fx::from_ratio(v, WORLD)
}

/// The cells under enough water for a boat, as the importer has them (`MapFile::water_nav_cells`); none on dry land.
fn water(relief: &Relief) -> Vec<bool> {
    let size = relief.size;
    let step = SAMPLE * WORLD;
    let (w, h) = g2_sim::nav::Grid::dims(fixed(size.w()), fixed(size.h()));
    let cells: Vec<bool> = (0..w * h)
        .map(|i| {
            let p = P::new((i % w) as i64 * step, (i / w) as i64 * step);
            // The grid has a row and a column beyond the map.
            let on = p.x < size.w() && p.y < size.h();
            let half = step / 2;
            on && [(0, 0), (step, 0), (0, step), (step, step), (half, half)]
                .iter()
                .all(|&(x, y)| relief.sunk(p.plus(P::new(x, y)), 2))
        })
        .collect();
    if cells.contains(&true) { cells } else { Vec::new() }
}

/// What stands for a bridge between two `ends` in the sim, over the cells that are closed without it
/// (`raw`); the same deck as `MapFile::deck_of` has.
fn bridge(raw: &[bool], size: Size, ends: (P, P)) -> BridgeDef {
    let step = SAMPLE * WORLD;
    let w = g2_sim::nav::Grid::dims(fixed(size.w()), fixed(size.h())).0;
    let (a, b) = ends;
    let (d, len) = (a.to(b), a.far(b));
    let cells: Vec<u32> = (0..raw.len())
        .filter(|&i| {
            let c = P::new((i % w) as i64 * step + step / 2, (i / w) as i64 * step + step / 2);
            // From the middle, so that it is the same from either end.
            let q = P::new(2 * c.x - a.x - b.x, 2 * c.y - a.y - b.y);
            let (along, across) = ((q.x * d.x + q.y * d.y).abs(), (q.x * d.y - q.y * d.x).abs());
            along <= (len + 2 * CELL) * len && across <= BRIDGE_DECK_WIDTH as i64 * len
        })
        .map(|i| i as u32)
        .collect();
    let gap = cells.iter().copied().filter(|&i| raw[i as usize]).collect();
    let width = fixed(BRIDGE_DECK_WIDTH as i64);
    BridgeDef { a: a.world(), b: b.world(), width, hp: Some(BRIDGE_HP), cells, gap }
}

/// The sim's height samples, between those of the relief; over water its surface.
fn heights(relief: &Relief) -> Heights {
    let size = relief.size;
    let step = SAMPLE * WORLD;
    let (w, h) = (size.w() / step + 1, size.h() / step + 1);
    let z = (0..w * h)
        .map(|i| {
            let p = P::new(i % w * step, i / w * step);
            let steps = relief.exact(p).max(WATER as i64 * CELL * CELL) - FLOOR as i64 * CELL * CELL;
            // A step is ten sixteenths of a SAGE unit (`SAGE_PER_HEIGHT_STEP`).
            Fx::from_ratio(steps * 10, CELL * CELL * 16 * WORLD)
        })
        .collect();
    Heights { step: Fx::from_int(SAMPLE), w: w as u32, h: h as u32, z }
}

/// The map as the importer would have read it, for the picture. SAGE's y runs up the map.
fn file(
    relief: &Relief,
    paint: &[u8],
    roads: &roads::Roads,
    homes: &[places::Home],
    things: &[dress::Thing],
) -> MapFile {
    let size = relief.size;
    let (w, h) = (relief.w - 1, relief.h - 1);
    let samples =
        |of: &dyn Fn(usize) -> usize| (0..w * h).map(|i| (h - of(i / w)) * relief.w + i % w).collect::<Vec<_>>();
    let (points, cells) = (samples(&|row| row), samples(&|row| row + 1));
    let object = |name: &str, p: P, turn: Angle, flags: i32| MapObject {
        name: name.to_owned(),
        x: p.x as f32,
        y: (size.h() - p.y) as f32,
        // From east to north there, from down the map to east here.
        angle: turn.minus(Angle(16_384)).0 as f32 / 65_536.0 * std::f32::consts::TAU,
        flags,
        props: Props::new(),
    };
    let mut objects: Vec<MapObject> =
        homes.iter().map(|h| object(HOUSES[h.kind].template, h.at, h.facing, 0)).collect();
    let paved = relief.scene.paved();
    // What crosses on top comes last.
    for main in [false, true] {
        let name = match (main, paved) {
            (true, true) => "TwoLaneOld3",
            (true, false) => "DirtRoadTracks3",
            _ => "DirtRoad3",
        };
        for line in roads.lines.iter().filter(|l| l.main == main) {
            for piece in line.way.windows(2) {
                objects.push(object(name, piece[0], Angle(0), 0x2));
                objects.push(object(name, piece[1], Angle(0), 0x4));
            }
        }
    }
    // The runway's middle line.
    if let Some((a, b)) = relief.on.line.filter(|_| relief.scene == Scene::Airstrip) {
        objects.push(object("TwoLaneDarkDotted", a, Angle(0), 0x2));
        objects.push(object("TwoLaneDarkDotted", b, Angle(0), 0x4));
    }
    objects.extend(things.iter().map(|&(name, p, turn)| object(name, p, Angle(turn), 0)));
    let spot = |p: P| (p.x as f32, (size.h() - p.y) as f32);
    // One sheet under all of the land, that shows wherever the ground is low enough.
    let far = BORDER * CELL;
    let corners = [(-far, -far), (size.w() + far, -far), (size.w() + far, size.h() + far), (-far, size.h() + far)];
    let outline = corners.map(|(x, y)| spot(P::new(x, y))).to_vec();
    let lake = Water { outline, z: WATER as f32 * SAGE_PER_HEIGHT_STEP };
    let bridges = (relief.on.bridges.iter())
        .map(|&(a, b)| Road { name: "BridgeSavanna".into(), a: spot(a), b: spot(b), angled: [false; 2], tight: false })
        .collect();
    MapFile {
        grid_w: w as u32,
        grid_h: h as u32,
        border: BORDER as u32,
        heights: points.iter().map(|&i| relief.z[i].clamp(0, 255) as u8).collect(),
        base_height: FLOOR as f32 * SAGE_PER_HEIGHT_STEP,
        tiles: cells.iter().map(|&i| (paint[i] as u16) << 2).collect(),
        texture_classes: (dress::PAINT.iter().enumerate())
            .map(|(k, name)| TextureClass { first_tile: k as i32, num_tiles: 1, name: name.to_string() })
            .collect(),
        cliffs: cells.iter().map(|&i| relief.cliff(i)).collect(),
        water: if relief.on.wet.contains(&true) { vec![lake] } else { Vec::new() },
        zone: Vec::new(),
        world: Props::new(),
        objects,
        bridges,
        links: Vec::new(),
        made: None,
    }
}

/// A map being made, an attempt at a time, for who can't wait for all of them at once.
pub struct Making {
    recipe: Recipe,
    misses: Vec<Miss>,
}

impl Making {
    pub fn new(recipe: Recipe) -> Making {
        Making { recipe, misses: Vec::new() }
    }

    /// The seed's next attempt: the map, or `None` if it came to nothing and another is due.
    pub fn step(&mut self) -> Option<Result<Made, String>> {
        let tried = self.misses.len() as u64;
        if tried == ATTEMPTS {
            return Some(Err(format!("{}: nothing came of {ATTEMPTS} attempts", self.recipe.name())));
        }
        match self.recipe.attempt(tried) {
            Ok(made) => Some(Ok(Made { misses: std::mem::take(&mut self.misses), ..made })),
            Err(miss) => {
                self.misses.push(miss);
                None
            }
        }
    }
}

fn other_version(version: &str, seed: &str) -> String {
    format!(
        "Random map {version}-{seed} is from version {version} of the map generator. This game has version {VERSION} \
         and can't make it."
    )
}

/// Where `v` is for the other player, for tests and tools.
pub fn turned(map: &MapDef, v: Vec2) -> Vec2 {
    Vec2::new(map.width - v.x, map.height - v.y)
}
