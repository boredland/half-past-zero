//! Where each building breaks and how its pieces go, in the metres it is drawn in at its model's own
//! radius (`-Z` is its back). Common shapes (a hall, a storey, a drum, a chimney) have a way of their
//! own to come down; a plan puts them where the building has them, in the order they give way.
//!
//! What an earlier cut takes is gone for the later ones, so what stands on something is named before
//! it, and the last cut, `rest`, takes whatever nobody asked for. After a change: `super::SORTED`.

use super::*;

/// Works out the plan of one building.
pub(super) type Planned = fn() -> Plan;

/// The buildings that come apart; the others leave a few plain slabs (`view::spawn_wreck`).
pub(super) const COLLAPSES: &[(&str, Planned)] = &[
    ("EU War Factory", eu_war_factory),
    ("APA Power Plant", apa_power_plant),
    ("GLA Barracks", gla_barracks),
    ("EU Command Center", eu_command_center),
    ("EU Power Plant", eu_power_plant),
    ("EU Supply Center", eu_supply_center),
    ("EU Barracks", eu_barracks),
    ("EU Tech Lab", eu_tech_lab),
    ("EU Supply Drop Zone", eu_drop_zone),
    ("EU Airfield", eu_airfield),
    ("EU Orbital Cannon", eu_orbital_cannon),
    ("EU Cannon Turret", eu_cannon_turret),
    ("EU Rocket Turret", eu_rocket_turret),
    ("EU Pulse Turret", eu_pulse_turret),
    ("EU Laser Turret", eu_laser_turret),
    ("APA Command Center", apa_command_center),
    ("APA Supply Center", apa_supply_center),
    ("APA Barracks", apa_barracks),
    ("APA War Factory", apa_war_factory),
    ("APA Tech Lab", apa_tech_lab),
    ("APA Airfield", apa_airfield),
    ("APA Network Center", apa_network),
    ("APA Nuclear Silo", apa_silo),
    ("APA Breeder Reactor", apa_breeder),
    ("APA Gatling Turret", apa_gatling_turret),
    ("APA Feed Tower", apa_tower),
    ("APA Bunker", apa_bunker),
    ("APA Stronghold", apa_stronghold),
    ("GLA Command Center", gla_command_center),
    ("GLA Supply Stash", gla_stash),
    ("GLA War Factory", gla_war_factory),
    ("GLA Tech Lab", gla_tech_lab),
    ("GLA Black Market", gla_black_market),
    ("GLA Tunnel Network", gla_tunnel),
    ("GLA Sneak Tunnel", gla_sneak_tunnel),
    ("GLA Rocket Site", gla_rocket_site),
    ("GLA Scud Storm", gla_scud_storm),
    ("GLA Demo Trap", gla_demo_trap),
    ("GLA Blast Trap", gla_blast_trap),
    ("AOC Dugout", aoc_dugout),
    ("AOC Generator", aoc_generator),
    ("AOC Post Office", aoc_post_office),
    ("AOC Internet Cafe", aoc_cafe),
    ("AOC Garage", aoc_garage),
    ("AOC Boat Ramp", aoc_boat_ramp),
    ("AOC Drone Meadow", aoc_meadow),
    ("AOC Think Shed", aoc_think_shed),
    ("AOC Crowdfunder", aoc_crowdfunder),
    ("AOC Flamingo Pond", aoc_pond),
    ("AOC Paddling Pool", aoc_paddling_pool),
    ("AOC Pitchfork", aoc_pitchfork),
    ("AOC Eavesdropper", aoc_eavesdropper),
    ("AOC Garden Gnome", aoc_gnome),
    ("Oil Derrick", derrick),
    ("Oil Refinery", refinery),
    ("Hospital", hospital),
    ("Repair Bay", repair_bay),
    ("Artillery Platform", artillery_platform),
    ("Reinforcement Pad", reinforcement_pad),
    // The houses of the maps (`town.rs`).
    ("Shanty", shanty),
    ("Town House", town_house),
    ("Urban Block", urban_block),
    ("Timbered House", gabled),
    ("Plastered House", gabled),
    ("Inn", gabled),
    ("Chalet", chalet),
    ("Barn", barn),
    ("Windmill", windmill),
    ("Ministry", ministry),
    ("Town Hall", town_hall),
    ("Flats", flats),
    ("High-Rise", high_rise),
    ("Offices", offices),
    ("Shop House", shop_house),
    ("Corner Shop", shop_house),
    ("Store", store),
    ("Temple", temple),
    ("Tea House", tea_house),
    ("Rampart", rampart),
    ("Bazaar House", bazaar),
    ("Merchant's House", bazaar),
    ("Courtyard House", courtyard),
    ("Yard House", courtyard),
    ("Tenement", tenement),
    ("Domed Hall", domed_hall),
    ("Minaret", minaret),
    ("Guard Tower", guard_tower),
    ("Warehouse", warehouse),
    ("Hangar", hangar),
    ("Bunker", bunker),
    ("Tent", tent),
    ("Grass Hut", grass_hut),
    ("Outhouse", outhouse),
    ("Filling Station", filling_station),
    ("Refinery", works),
];

/// The box over `[x0, x1, z0, z1]` from `y0` up to `y1`.
fn boxed([x0, x1, z0, z1]: [f32; 4], y0: f32, y1: f32) -> Vec<Plane> {
    [(Vec3::X, x1), (Vec3::NEG_X, -x0), (Vec3::Z, z1), (Vec3::NEG_Z, -z0), (Vec3::Y, y1), (Vec3::NEG_Y, -y0)]
        .into_iter()
        .filter(|p| p.1.abs() < FAR)
        .map(|(normal, at)| Plane { normal, at })
        .collect()
}

/// Further than anything reaches.
pub(super) const FAR: f32 = 90.0;

/// The part of the round thing at `(x, z)`, `r` in radius, between two angles from `+Z` to `+X`.
fn sector(x: f32, z: f32, r: f32, (from, to): (f32, f32), y0: f32, y1: f32) -> Vec<Plane> {
    let mut planes = boxed([x - r, x + r, z - r, z + r], y0, y1);
    let at = Vec3::new(x, 0.0, z);
    for (a, side) in [(from, -1.0), (to, 1.0)] {
        // Off the line itself to the right or the left.
        let normal = Vec3::new(a.cos(), 0.0, -a.sin()) * side;
        planes.push(Plane { normal, at: normal.dot(at) });
    }
    planes
}

fn cut(space: Vec<Plane>, go: Go) -> Cut {
    Cut { spaces: vec![space], go, thick: None, aims: None, when: ALWAYS }
}

fn tip(lag: f32, toward: f32) -> Go {
    Go::Tip { lag, toward: toward.to_radians(), joint: None }
}

/// A roof that comes down flat: what was at height `deck` ends just over the ground.
fn roof(lag: f32, deck: f32, turn: Vec3) -> Go {
    Go::Drop { lag, to: (0.0, 0.0), turn, deck: Some(deck), flat: 0.6 }
}

/// A roof that caves in: what was at height `deck` ends on the ground, one side of it in the rubble.
fn cave(lag: f32, deck: f32, to: (f32, f32), turn: Vec3) -> Go {
    Go::Cave { lag, to, turn, deck }
}

/// The four walls round `[x0, x1, z0, z1]`, each `t` deep, from `y0` to `y1`: they go outward, the
/// front first.
fn walls([x0, x1, z0, z1]: [f32; 4], t: f32, y0: f32, y1: f32, lags: [f32; 4]) -> [Cut; 4] {
    let [front, right, behind, left] = lags;
    [
        cut(boxed([x0, x1, z1 - t, z1 + 0.6], y0, y1), tip(front, 0.0)),
        cut(boxed([x0, x1, z0 - 0.6, z0 + t], y0, y1), tip(behind, 180.0)),
        cut(boxed([x1 - t, x1 + 0.6, z0, z1], y0, y1), tip(right, 90.0)),
        cut(boxed([x0 - 0.6, x0 + t, z0, z1], y0, y1), tip(left, 270.0)),
    ]
}

/// A chimney at `(x, z)`: it goes over and breaks at height `y` on the way.
fn chimney(x: f32, z: f32, r: f32, y: f32, lag: f32, toward: f32) -> [Cut; 2] {
    let ground = [x - r, x + r, z - r, z + r];
    let toward = toward.to_radians();
    [
        cut(boxed(ground, 0.4, y), Go::Tip { lag, toward, joint: None }),
        cut(boxed(ground, y, FAR), Go::Tip { lag, toward, joint: Some(y) }),
    ]
}

/// `space` as far as the plane `normal · p = at` only. A slanted one keeps what breaks there from
/// being a neat rectangle; what is beyond it is left for the next cut.
fn bitten(mut space: Vec<Plane>, normal: Vec3, at: f32) -> Vec<Plane> {
    if at < FAR {
        space.push(Plane { normal: normal.normalize(), at: at / normal.length() });
    }
    space
}

/// A strip of wall that goes over toward `toward` and breaks at height `y` on the way.
fn buckling(space: Vec<Plane>, y: f32, lag: f32, toward: f32) -> [Cut; 2] {
    let toward = toward.to_radians();
    let lower = bitten(space.clone(), Vec3::Y, y);
    [
        cut(lower, Go::Tip { lag, toward, joint: None }),
        cut(space, Go::Tip { lag: lag + 0.03, toward: toward + 0.12, joint: Some(y) }),
    ]
}

impl Cut {
    /// Broken this thick, not as thick as the plan's walls.
    fn thick(self, thick: f32) -> Cut {
        Cut { thick: Some(thick), ..self }
    }

    /// The gun on its ring.
    fn aims(self) -> Cut {
        Cut { aims: Some(Vec3::ZERO), ..self }
    }

    /// More that goes with it.
    fn and(mut self, space: Vec<Plane>) -> Cut {
        self.spaces.push(space);
        self
    }
}

/// It comes down whole, drifting by `to` and turning by `turn`.
fn falls(lag: f32, to: (f32, f32), turn: Vec3) -> Go {
    Go::Drop { lag, to, turn, deck: None, flat: 1.0 }
}

/// The box round `(x, z)`, `r` to every side, from `y0` up to `y1`.
fn round(x: f32, z: f32, r: f32, y0: f32, y1: f32) -> Vec<Plane> {
    boxed([x - r, x + r, z - r, z + r], y0, y1)
}

/// Whatever is left over the yard, pressed down where it stands.
fn rest(lag: f32) -> Cut {
    cut(boxed([-FAR, FAR, -FAR, FAR], 0.45, FAR), Go::Crush { lag, to: 0.3 })
}

/// A flag on its pole at `(x, z)`; the flag streams to `+X`.
fn flag(x: f32, z: f32, lag: f32, toward: f32) -> Cut {
    cut(boxed([x - 0.45, x + 3.3, z - 0.4, z + 0.4], 0.4, FAR), tip(lag, toward))
}

/// A number from -1 to 1 for the `k`th thing about `ground`, so that no two halls break alike.
fn odd([x0, x1, z0, z1]: [f32; 4], k: u32) -> f32 {
    let place = (x0 * 71.0 + x1 * 131.0 + z0 * 197.0 + z1 * 263.0) as i32 as u32;
    scatter(place.wrapping_mul(31).wrapping_add(k * 7 + 1)) * 2.0 - 1.0
}

/// When a wave that starts at `lag` and runs along the longer side of `ground` in `run` seconds, from
/// the far end if that is less than nothing, comes past `(x, z)`.
fn wave([x0, x1, z0, z1]: [f32; 4], lag: f32, run: f32, x: f32, z: f32) -> f32 {
    let t = if x1 - x0 > z1 - z0 { (x - x0) / (x1 - x0) } else { (z - z0) / (z1 - z0) };
    let t = t.clamp(0.0, 1.0);
    lag + run.abs() * if run < 0.0 { 1.0 - t } else { t }
}

/// The roof over `ground` and all that is on it from `eave` up: it gives way bay by bay, and a wide one
/// breaks along its middle and folds in.
fn roofs(ground: [f32; 4], eave: f32, lag: f32, run: f32) -> Vec<Cut> {
    let [x0, x1, z0, z1] = ground;
    let along = x1 - x0 > z1 - z0;
    let (from, long, side, wide) = if along { (x0, x1 - x0, z0, z1 - z0) } else { (z0, z1 - z0, x0, x1 - x0) };
    // `a` along it and `b` across it.
    let across = |a: f32, b: f32| if along { v(a, 0.0, b) } else { v(b, 0.0, a) };
    let bays = (long / 4.4).round().max(1.0);
    let mut cuts = Vec::new();
    for k in 0..bays as u32 {
        let odd = |n: u32| odd(ground, k * 10 + n);
        let end = from + long * (k as f32 + 1.0) / bays + odd(0) * 0.4;
        let slant = odd(1) * 0.55;
        let middle = side + wide / 2.0;
        let mut bay = boxed([x0 - 0.9, x1 + 0.9, z0 - 0.9, z1 + 0.9], eave, FAR);
        if k + 1 < bays as u32 {
            bay = bitten(bay, across(1.0, slant), end + slant * middle);
        }
        let mid = from + long * (k as f32 + 0.5) / bays;
        let at = across(mid, middle);
        let lag = wave(ground, lag, run, at.x, at.z);
        // Down toward `s` of its sides, askew and never quite where it was.
        let falls = |s: f32, late: f32, n: u32| {
            let sag = 0.30 + 0.09 * odd(n);
            let turn = across(1.0, 0.0) * s * sag * if along { 1.0 } else { -1.0 }
                + v(0.12 * odd(n + 1), 0.26 * odd(n + 2), 0.12 * odd(n + 3));
            let to = across(0.7 * odd(n + 4), 0.5 * odd(n + 5));
            cave(lag + late, eave + 0.1, (to.x, to.z), turn)
        };
        if wide > 5.2 {
            let ridge = middle + odd(2) * wide * 0.12;
            let lean = 0.35 * odd(3);
            let half = bitten(bay.clone(), across(lean, 1.0), ridge + lean * mid);
            cuts.push(cut(half, falls(1.0, 0.0, 4)));
            cuts.push(cut(bay, falls(-1.0, 0.1 + 0.05 * odd(8), 12)));
        } else {
            cuts.push(cut(bay, falls(if odd(4) < 0.0 { -1.0 } else { 1.0 }, 0.0, 5)));
        }
    }
    cuts
}

/// The walls round `ground` from `foot` up to `eave`: they go outward in strips that broke on a slant,
/// every other one buckling on the way.
fn strips(ground: [f32; 4], foot: f32, eave: f32, lag: f32, run: f32) -> Vec<Cut> {
    let [x0, x1, z0, z1] = ground;
    let deep = 0.9f32.min((x1 - x0).min(z1 - z0) * 0.35);
    let mut cuts = Vec::new();
    for (side, toward) in [0.0, 180.0, 90.0, 270.0].into_iter().enumerate() {
        let along = side < 2;
        let space = match side {
            0 => [x0 - 0.9, x1 + 0.9, z1 - deep, z1 + 0.9],
            1 => [x0 - 0.9, x1 + 0.9, z0 - 0.9, z0 + deep],
            2 => [x1 - deep, x1 + 0.9, z0, z1],
            _ => [x0 - 0.9, x0 + deep, z0, z1],
        };
        let (from, long) = if along { (x0, x1 - x0) } else { (z0, z1 - z0) };
        let n = (long / 4.9).round().max(1.0);
        for k in 0..n as u32 {
            let odd = |m: u32| odd(ground, 200 + side as u32 * 40 + k * 10 + m);
            let mut strip = boxed(space, foot, eave);
            if k + 1 < n as u32 {
                let end = from + long * (k as f32 + 1.0) / n + odd(0) * 0.5;
                let slant = if odd(1) < 0.0 { -0.4 } else { 0.4 };
                let line = if along { v(1.0, slant, 0.0) } else { v(0.0, slant, 1.0) };
                strip = bitten(strip, line, end + slant * (foot + eave) / 2.0);
            }
            let at = from + long * (k as f32 + 0.5) / n;
            let (x, z) = if along { (at, (space[2] + space[3]) / 2.0) } else { ((space[0] + space[1]) / 2.0, at) };
            let lag = wave(ground, lag, run, x, z) + 0.32 + 0.14 * odd(2);
            let toward = toward + 9.0 * odd(3);
            if (k + side as u32).is_multiple_of(2) && eave - foot > 2.9 {
                cuts.extend(buckling(strip, foot + (eave - foot) * (0.5 + 0.1 * odd(4)), lag, toward));
            } else {
                cuts.push(cut(strip, tip(lag, toward)));
            }
        }
    }
    cuts
}

/// A hall over `ground` with walls up to `eave`: its roof, then its walls.
fn hall(ground: [f32; 4], eave: f32, lag: f32, run: f32) -> Vec<Cut> {
    let mut cuts = roofs(ground, eave, lag, run);
    cuts.extend(strips(ground, 0.45, eave, lag, run));
    cuts
}

/// What of an upper storey over `ground` is between `y0` and `y1`: it breaks across, and lengthways if
/// it is as wide as that, and the corners slide off outward as what is under them gives way.
fn storey(ground: [f32; 4], y0: f32, y1: f32, lag: f32, out: f32) -> Vec<Cut> {
    let [x0, x1, z0, z1] = ground;
    let (mx, mz) = ((x0 + x1) / 2.0 + 0.4 * odd(ground, 90), (z0 + z1) / 2.0 + 0.4 * odd(ground, 91));
    let (halves, deep) = (x1 - x0 > 3.4, z1 - z0 > 3.4);
    let mut cuts = Vec::new();
    for k in 0..4 {
        let (right, front) = (k % 2 == 1, k >= 2);
        if (right && !halves) || (front && !deep) {
            continue;
        }
        let odd = |n: u32| odd(ground, 100 + k * 10 + n);
        let mut part = boxed([x0 - 0.9, x1 + 0.9, z0 - 0.9, z1 + 0.9], y0, y1);
        // What is on the near side of the breaks; the last takes the rest.
        if halves && !right {
            part = bitten(part, v(1.0, 0.35, 0.2), mx + 0.35 * (y0 + y1.min(y0 + 3.0)) / 2.0 + 0.2 * mz);
        }
        if deep && !front {
            part = bitten(part, v(-0.15, 0.3, 1.0), mz + 0.3 * (y0 + y1.min(y0 + 3.0)) / 2.0 - 0.15 * mx);
        }
        let side = |there: bool, second: bool| f32::from(there) * if second { 1.0 } else { -1.0 };
        let dir = v(side(halves, right), 0.0, side(deep, front)).normalize_or(Vec3::X);
        let turn = Vec3::Y.cross(dir) * (0.5 + 0.22 * odd(0)) + Vec3::Y * 0.25 * odd(1);
        let to = (dir.x * out, dir.z * out);
        cuts.push(cut(part, Go::Drop { lag: lag + 0.1 * odd(2) + 0.1, to, turn, deck: None, flat: 0.7 }));
    }
    cuts
}

/// The round wall at `(x, z)` between `y0` and `y1` in `n` staves, the first from `aim` degrees on:
/// they fall outward one after the other within `run` seconds.
#[allow(clippy::too_many_arguments)]
fn staves(x: f32, z: f32, r: f32, y0: f32, y1: f32, n: u32, aim: f32, lag: f32, run: f32) -> Vec<Cut> {
    let step = 360.0 / n as f32;
    let one = |k: u32| {
        let turn = |k: f32| (aim + step * k).to_radians();
        // Not in turn: that would look like a flower opening.
        let lag = lag + run * (k * 2 % n) as f32 / n as f32;
        cut(
            sector(x, z, r, (turn(k as f32), turn(k as f32 + 1.0)), y0, y1),
            Go::Tip { lag, toward: turn(k as f32 + 0.5), joint: None },
        )
    };
    (0..n).map(one).collect()
}

/// The upper part of the round thing at `(x, z)`, from `y0` up, in three: they tilt out over what is
/// giving way under them and drift off by `out`.
fn crown(x: f32, z: f32, r: f32, y0: f32, aim: f32, lag: f32, out: f32) -> Vec<Cut> {
    let turn = |k: f32| (k * 120.0 + aim).to_radians();
    let one = |k: u32| {
        let k = k as f32;
        let to = turn(k + 0.5);
        let dir = v(to.sin(), 0.0, to.cos());
        let go = Go::Drop {
            lag: lag + 0.12 * k,
            to: (dir.x * out, dir.z * out),
            turn: Vec3::Y.cross(dir) * (0.95 + 0.15 * k),
            deck: None,
            flat: 0.8,
        };
        cut(sector(x, z, r, (turn(k), turn(k + 1.0)), y0, FAR), go)
    };
    (0..3).map(one).collect()
}

/// A cooling tower at `(x, z)`: it buckles at the height `waist`, its upper half goes down in shards of
/// its own shell and the lower opens like a peel.
fn cooling(x: f32, z: f32, r: f32, waist: f32, lag: f32, aim: f32) -> Vec<Cut> {
    let mut cuts: Vec<Cut> =
        crown(x, z, r, waist - 0.1, aim, lag + 0.2, 0.9).into_iter().map(|c| c.thick(0.15)).collect();
    for (k, late) in [0.0, 0.25, 0.1, 0.35].into_iter().enumerate() {
        let turn = |k: f32| (k * 90.0 + aim + 45.0).to_radians();
        let k = k as f32;
        let part = sector(x, z, r, (turn(k), turn(k + 1.0)), G + 0.1, waist + 0.1);
        cuts.push(cut(part, Go::Tip { lag: lag + late, toward: turn(k + 0.5), joint: None }).thick(0.18));
    }
    cuts
}

/// A tank or a silo at `(x, z)` with its lid over `top`: that jumps off and the shell splits.
fn tank(x: f32, z: f32, r: f32, top: f32, aim: f32, lag: f32) -> Vec<Cut> {
    let (s, c) = aim.to_radians().sin_cos();
    let mut cuts = vec![cut(round(x, z, r, top, FAR), falls(lag, (s * 0.8, c * 0.8), v(0.45 * c, 0.3, -0.45 * s)))];
    cuts.extend(staves(x, z, r, 0.45, top, 3, aim, lag + 0.15, 0.3).into_iter().map(|c| c.thick(0.12)));
    cuts
}

/// A defence: the gun, all that is in `head`, is thrown off its ring and the mount under it, `r` in
/// radius and `top` high, bursts.
fn mount(head: Vec<Vec<Plane>>, r: f32, top: f32) -> Vec<Cut> {
    let mut spaces = head.into_iter();
    let gun = cut(spaces.next().unwrap(), falls(0.0, (r * 0.45, -r * 0.4), v(0.35, 0.8, -1.15)));
    let mut cuts = vec![spaces.fold(gun, Cut::and).aims()];
    cuts.extend(staves(0.0, 0.0, r + 0.6, 0.45, top, 5, 20.0, 0.12, 0.3));
    cuts.push(rest(0.2));
    cuts
}

/// What a side builds of.
struct Stuff {
    core: [f32; 3],
    thick: f32,
    pad: f32,
    tints: &'static [[f32; 3]],
}

/// Steel, pale panels and a little orange.
const EU: Stuff = Stuff {
    core: [0.42, 0.41, 0.39],
    thick: 0.28,
    pad: 0.27,
    tints: &[
        [0.40, 0.41, 0.41],
        [0.22, 0.24, 0.26],
        [0.40, 0.41, 0.41],
        [0.55, 0.55, 0.53],
        [0.42, 0.40, 0.36],
        [0.22, 0.24, 0.26],
        [0.55, 0.30, 0.08],
    ],
};
/// Concrete, dark green steel and a little red.
const APA: Stuff = Stuff {
    core: [0.40, 0.38, 0.34],
    thick: 0.24,
    pad: 0.27,
    tints: &[
        [0.44, 0.42, 0.36],
        [0.17, 0.19, 0.18],
        [0.35, 0.34, 0.29],
        [0.28, 0.30, 0.28],
        [0.42, 0.40, 0.36],
        [0.34, 0.10, 0.06],
    ],
};
/// Mud brick, wood and rust.
const GLA: Stuff = Stuff {
    core: [0.40, 0.29, 0.18],
    thick: 0.34,
    pad: 0.2,
    tints: &[
        [0.45, 0.34, 0.22],
        [0.36, 0.27, 0.18],
        [0.30, 0.21, 0.13],
        [0.45, 0.34, 0.22],
        [0.36, 0.20, 0.12],
        [0.50, 0.40, 0.27],
    ],
};
/// Planks, tin, cardboard and turf.
const AOC: Stuff = Stuff {
    core: [0.38, 0.28, 0.18],
    thick: 0.16,
    pad: 0.2,
    tints: &[
        [0.36, 0.26, 0.16],
        [0.42, 0.43, 0.41],
        [0.48, 0.36, 0.22],
        [0.20, 0.26, 0.12],
        [0.30, 0.21, 0.13],
        [0.16, 0.38, 0.12],
    ],
};
/// Brick and concrete of a town.
const TOWN: Stuff = Stuff {
    core: [0.43, 0.38, 0.32],
    thick: 0.28,
    pad: 0.25,
    tints: &[[0.50, 0.46, 0.38], [0.40, 0.37, 0.32], [0.34, 0.20, 0.14], [0.52, 0.50, 0.46], [0.24, 0.24, 0.24]],
};

/// `n` bits from `from` to `reach` metres round the middle.
fn heap(n: u32, from: f32, reach: f32) -> Heap {
    Heap {
        n,
        from,
        reach,
        at: (0.0, 0.0),
        wide: (1.0, 1.0),
        lag: 0.6,
        over: 0.0,
        size: (reach / 6.5).clamp(0.3, 1.0),
        tints: Vec::new(),
    }
}

fn plan(stuff: Stuff, cuts: Vec<Cut>, heap: Heap) -> Plan {
    let color = |c: &[f32; 3]| rgb(c[0], c[1], c[2]);
    Plan {
        core: color(&stuff.core),
        thick: stuff.thick,
        pad: stuff.pad,
        pit: 0.0,
        cuts,
        heap: Heap { tints: stuff.tints.iter().map(color).collect(), ..heap },
        gear: Vec::new(),
    }
}

/// The same for a building of the GLA's, which leaves a hole `pit` metres wide in the middle.
fn holed(pit: f32, cuts: Vec<Cut>, heap: Heap) -> Plan {
    Plan { pit, ..plan(GLA, cuts, heap) }
}

/// Steel and glass: the roof falls in, bay by bay, the walls follow it outward with their frames, the
/// gate drops, and the stacks and the control tower are the last to go.
fn eu_war_factory() -> Plan {
    let mut cuts = Vec::new();
    for (z, lag, toward) in [(-7.0, 1.0, 235.0), (-5.55, 1.45, 285.0), (-4.1, 0.8, 300.0)] {
        cuts.extend(chimney(-8.35, z, 0.72, 4.4, lag, toward));
    }
    // The control tower: its base gives way under the cab.
    cuts.push(cut(
        boxed([4.4, 8.4, -8.3, -4.2], 4.62, FAR),
        Go::Drop { lag: 1.35, to: (1.6, 1.2), turn: v(0.75, 0.2, -0.95), deck: None, flat: 1.0 },
    ));
    cuts.push(cut(boxed([3.7, 9.0, -9.0, -2.9], 4.0, FAR), roof(1.4, 4.4, v(0.10, 0.0, -0.14))));
    cuts.extend(walls([3.8, 8.6, -8.6, -3.1], 1.0, 0.45, 4.0, [1.35, 1.2, 1.6, 1.75]));
    // The jib crane, boom and all.
    cuts.push(Cut {
        spaces: vec![boxed([6.4, 8.4, -2.7, -0.6], 0.4, FAR), boxed([3.85, 9.5, -3.0, 4.6], 2.0, FAR)],
        go: tip(0.75, 80.0),
        thick: None,
        aims: None,
        when: ALWAYS,
    });
    // The gate: its lintel breaks in the middle, the pillars go to the sides.
    for (x0, x1, lag, turn) in [(-9.0, -2.0, 0.7, v(0.35, 0.0, 0.16)), (-2.0, 3.9, 0.85, v(0.5, 0.0, -0.2))] {
        cuts.push(cut(
            boxed([x0, x1, 2.7, 7.6], 5.1, FAR),
            Go::Drop { lag, to: (0.0, 1.3), turn, deck: None, flat: 0.8 },
        ));
    }
    cuts.push(cut(boxed([-8.0, -5.7, 2.5, 6.4], 0.45, 5.2), tip(1.0, 300.0)));
    cuts.push(cut(boxed([1.7, 4.1, 2.5, 6.4], 0.45, 5.2), tip(1.15, 40.0)));
    cuts.push(cut(boxed([-6.2, 2.2, 4.3, 6.4], 0.45, 5.2), tip(0.6, 0.0)));
    // The hall.
    // Its roof breaks along the ridge and folds in, no two bays alike.
    let hall = [-8.2, 4.1, -8.2, 3.4];
    for (z, slant, ridge, left, right) in [
        (-4.6, 0.25, -1.2, (0.42, v(-0.14, 0.10, -0.19)), (0.55, v(-0.05, -0.12, 0.17))),
        (-0.7, -0.3, -2.9, (0.10, v(0.14, -0.14, -0.13)), (0.22, v(-0.12, 0.08, 0.27))),
        (FAR, 0.0, -1.7, (0.36, v(0.20, 0.06, -0.25)), (0.28, v(0.08, -0.16, 0.16))),
    ] {
        let bay = bitten(boxed(hall, 5.0, FAR), v(slant, 0.0, 1.0), z);
        cuts.push(cut(bitten(bay.clone(), v(1.0, 0.0, 0.3), ridge), roof(left.0, 6.5, left.1)));
        cuts.push(cut(bay, roof(right.0, 6.5, right.1)));
    }
    // Its walls go in strips that broke on a slant; every other one buckles on the way.
    let side = |x0: f32, x1: f32| boxed([x0, x1, -7.0, 2.9], 0.45, 5.0);
    let (left, right) = (side(-8.4, -6.6), side(2.4, 4.0));
    cuts.extend(buckling(bitten(left.clone(), v(0.0, 0.4, 1.0), -2.6), 2.3, 0.60, 262.0));
    cuts.push(cut(left, tip(0.42, 280.0)));
    cuts.push(cut(bitten(right.clone(), v(0.0, -0.45, 1.0), -4.4), tip(0.80, 96.0)));
    cuts.extend(buckling(right, 2.7, 0.50, 84.0));
    let behind = boxed([-8.2, 3.8, -8.2, -6.6], 0.45, 5.0);
    cuts.extend(buckling(bitten(behind.clone(), v(1.0, 0.5, 0.0), -3.2), 2.6, 0.62, 188.0));
    cuts.push(cut(bitten(behind.clone(), v(1.0, -0.35, 0.0), 0.2), tip(0.45, 176.0)));
    cuts.extend(buckling(behind, 1.9, 0.75, 170.0));
    // Whatever stands about the yard.
    cuts.push(cut(boxed([-FAR, FAR, -FAR, FAR], 0.42, FAR), Go::Crush { lag: 0.5, to: 0.35 }));
    plan(EU, cuts, Heap { lag: 0.7, over: 0.25, ..heap(230, 0.0, 8.6) })
}

/// Concrete: the reactor's lid falls into its drum, the barrel roof beside it caves in, and last the
/// cooling tower buckles at the waist and goes down in shards of its own shell.
fn apa_power_plant() -> Plan {
    let mut cuts = Vec::new();
    cuts.extend(cooling(-1.9, -1.9, 3.2, 3.4, 0.95, 20.0));
    // The reactor.
    cuts.push(cut(
        boxed([0.3, 4.9, -4.7, -0.1], 2.6, FAR),
        Go::Drop { lag: 0.1, to: (0.1, 0.0), turn: v(0.22, 0.4, -0.3), deck: None, flat: 0.75 },
    ));
    for k in 0..3 {
        let turn = |k: f32| (k * 120.0 - 25.0).to_radians();
        let lag = [0.35, 0.5, 0.65][k];
        cuts.push(cut(
            sector(2.5, -2.3, 2.5, (turn(k as f32), turn(k as f32 + 1.0)), G + 0.1, 2.7),
            Go::Tip { lag, toward: turn(k as f32 + 0.5), joint: None },
        ));
    }
    cuts.extend(chimney(4.1, 0.4, 0.5, 3.0, 0.7, 75.0));
    // The turbine hall under its barrel roof.
    for (x0, x1, lag, turn) in [(-4.6, -1.4, 0.4, v(0.1, 0.0, 0.16)), (-1.4, 1.9, 0.25, v(-0.12, 0.0, -0.12))] {
        cuts.push(cut(
            boxed([x0, x1, 1.0, 4.3], 1.9, FAR),
            Go::Drop { lag, to: (0.0, 0.0), turn, deck: Some(2.75), flat: 0.55 },
        ));
    }
    cuts.extend(walls([-4.1, 1.4, 1.2, 4.0], 0.7, G + 0.12, 1.95, [0.5, 0.6, 0.75, 0.65]));
    // Tank, pipes, rails.
    cuts.push(cut(
        boxed([2.2, 4.6, 2.3, 4.5], G + 0.1, FAR),
        Go::Drop { lag: 0.55, to: (0.5, 0.4), turn: v(0.5, 0.0, -1.1), deck: None, flat: 1.0 },
    ));
    cuts.push(cut(boxed([-FAR, FAR, -FAR, FAR], G + 0.1, FAR), Go::Crush { lag: 0.45, to: 0.35 }));
    plan(APA, cuts, Heap { lag: 0.8, over: 0.0, ..heap(130, 0.0, 6.6) })
}

/// Cloth, poles and mud brick: the air goes out of the tents, the hut's dome falls in and its walls
/// crumble outward, and the lookout goes over on its long legs. The middle stays clear, where the hole
/// is.
fn gla_barracks() -> Plan {
    let mut cuts = Vec::new();
    // The lookout, roof and all, away from the yard; it breaks at its first floor.
    let lookout = [-6.9, -2.9, 2.5, 6.4];
    cuts.push(cut(boxed(lookout, 0.4, 1.9), Go::Tip { lag: 0.55, toward: 5.4, joint: None }));
    cuts.push(cut(boxed(lookout, 1.9, 5.05), Go::Tip { lag: 0.55, toward: 5.4, joint: Some(1.9) }));
    cuts.push(cut(
        boxed(lookout, 5.05, FAR),
        Go::Drop { lag: 0.35, to: (-2.6, 2.9), turn: v(1.0, 0.5, 0.75), deck: None, flat: 1.0 },
    ));
    // The hut.
    cuts.push(cut(
        boxed([2.2, 6.6, 0.4, 4.4], 2.45, FAR),
        Go::Drop { lag: 0.1, to: (0.2, 0.0), turn: v(0.16, 0.3, -0.2), deck: Some(2.75), flat: 0.5 },
    ));
    cuts.extend(walls([2.75, 6.05, 0.95, 3.95], 0.75, 0.42, 2.45, [0.35, 0.45, 0.6, 0.5]));
    // The tents, the big one from one pole to the other.
    cuts.push(cut(boxed([-5.6, -1.9, -7.2, -1.2], 0.4, FAR), Go::Slump { lag: 0.2, to: (-0.4, -0.5) }));
    cuts.push(cut(boxed([-1.9, 2.0, -7.2, -1.9], 0.4, FAR), Go::Slump { lag: 0.45, to: (0.3, -0.5) }));
    cuts.push(cut(boxed([2.0, 7.4, -6.6, -0.6], 0.4, FAR), Go::Slump { lag: 0.05, to: (0.4, -0.3) }));
    cuts.push(cut(boxed([-7.6, -3.0, -1.2, 2.5], 0.4, FAR), Go::Slump { lag: 0.6, to: (-0.4, 0.0) }));
    cuts.push(cut(boxed([0.7, 4.6, 5.9, 6.9], 1.3, FAR), tip(0.7, 25.0)));
    cuts.push(cut(boxed([-FAR, FAR, -FAR, FAR], 0.5, FAR), Go::Crush { lag: 0.3, to: 0.4 }));
    plan(GLA, cuts, Heap { lag: 0.5, over: 0.0, ..heap(170, 4.1, 9.0) })
}

/// The cab with its dish slides off, the upper floors come apart under it, and the ground floor goes
/// from the left to the right.
fn eu_command_center() -> Plan {
    let mut cuts = vec![
        cut(round(-3.6, -2.4, 1.6, 9.62, FAR), falls(0.0, (-2.8, 2.6), v(0.9, 0.5, 0.9))),
        cut(round(-6.0, -5.6, 0.75, 7.35, FAR), tip(0.15, 250.0)),
        flag(-8.4, 7.6, 0.8, 5.0),
        cut(round(-3.6, -2.6, 3.1, 7.3, FAR), falls(0.1, (0.9, 1.8), v(0.42, 0.3, -0.2))),
    ];
    cuts.extend(storey([-7.2, 1.8, -6.9, 2.8], 4.45, FAR, 0.22, 1.2));
    cuts.extend(hall([-8.2, 8.2, -7.8, 5.2], 4.2, 0.4, 0.4));
    cuts.push(rest(0.6));
    plan(EU, cuts, Heap { over: 0.25, ..heap(250, 0.0, 9.0) })
}

/// Both cooling towers buckle, the second when the first is down, over a hall that has gone already.
fn eu_power_plant() -> Plan {
    let mut cuts = cooling(-1.95, -1.95, 1.95, 3.0, 0.45, 35.0);
    cuts.extend(cooling(1.95, -1.95, 1.95, 3.0, 0.95, 70.0));
    // The gas bottles roll off the hall.
    cuts.push(cut(boxed([-3.2, 1.2, 0.4, 1.65], 2.85, FAR), falls(0.1, (-0.6, -0.4), v(-0.9, 0.35, 0.12))));
    cuts.push(cut(boxed([-3.2, 1.2, 1.65, 3.0], 2.85, FAR), falls(0.2, (0.5, 2.6), v(1.3, -0.3, -0.1))));
    cuts.extend(hall([-3.6, 1.7, 0.2, 3.1], 2.65, 0.2, 0.25));
    cuts.push(rest(0.4));
    plan(EU, cuts, heap(120, 0.0, 5.2))
}

/// The crane goes over with its mast, the tower at its foot after it, and the store behind falls in
/// from the crane's side.
fn eu_supply_center() -> Plan {
    let mut cuts = vec![
        cut(boxed([-4.0, 0.9, -2.5, 2.6], 5.02, FAR), tip(0.35, 35.0)).and(round(-2.4, -0.9, 0.7, 3.9, FAR)),
        // The upper of the stacked containers slides off.
        cut(boxed([-6.0, -3.8, 3.0, 6.4], 1.85, FAR), falls(0.25, (2.4, 0.5), v(0.1, 0.4, -0.75))),
    ];
    cuts.extend(roofs([-6.5, -3.6, -1.5, 1.8], 4.85, 0.45, 0.1));
    cuts.extend(strips([-6.5, -3.6, -1.5, 1.8], 0.45, 4.85, 0.5, 0.1));
    cuts.extend(hall([-6.5, 6.3, -6.4, -2.3], 3.65, 0.15, 0.45));
    cuts.push(rest(0.4));
    plan(EU, cuts, heap(190, 0.0, 7.2))
}

/// The glass stair at the corner goes first and leaves both wings without a hold: they fall away from
/// it.
fn eu_barracks() -> Plan {
    let mut cuts = Vec::from(chimney(-3.4, -2.0, 1.45, 3.1, 0.1, 48.0));
    cuts.push(flag(4.9, 6.9, 0.7, 200.0));
    cuts.extend(hall([-7.0, 6.8, -6.9, -2.3], 4.5, 0.25, 0.5));
    cuts.extend(hall([-7.0, -3.8, -2.3, 5.6], 3.3, 0.35, 0.35));
    cuts.push(rest(0.4));
    plan(EU, cuts, heap(200, 0.0, 7.6))
}

/// The dish drops, the glass tower bursts ring by ring, and the building round its foot falls outward.
fn eu_tech_lab() -> Plan {
    let drum = || {
        let mut cuts = crown(0.0, 0.6, 4.6, 4.75, 40.0, 0.25, 1.6);
        cuts.extend(staves(0.0, 0.6, 4.6, 2.9, 4.8, 4, 20.0, 0.45, 0.25));
        cuts
    };
    let mut cuts = vec![cut(round(-5.2, -4.7, 1.0, 3.6, FAR), tip(0.5, 235.0))];
    cuts.extend(drum());
    // Below it has only its front to the open.
    let front = |a: f32, b: f32| sector(0.0, 0.6, 4.6, (a.to_radians(), b.to_radians()), 0.45, 2.9);
    cuts.push(cut(front(-88.0, 5.0), tip(0.6, 330.0)));
    cuts.push(cut(front(5.0, 88.0), tip(0.72, 40.0)));
    cuts.extend(hall([-7.0, 7.0, -6.6, 2.4], 3.2, 0.35, -0.4));
    cuts.push(rest(0.5));
    // What stands on the tower goes first: the dish, or what a battle plan put in its place.
    let all = |y0: f32| boxed([-FAR, FAR, -FAR, FAR], y0, FAR);
    let dish = vec![cut(all(-FAR), falls(0.05, (0.8, 3.2), v(1.1, 0.4, -0.5)))];
    let gun = Cut { aims: Some(v(0.0, 0.0, 0.6)), ..cut(all(-FAR), falls(0.1, (0.7, 2.6), v(0.45, 0.25, 0.4))) };
    let radar = vec![
        cut(all(9.9), falls(0.05, (1.6, 3.4), v(1.3, 0.3, -0.4))),
        cut(all(-FAR), falls(0.2, (-0.9, 1.8), v(0.9, 0.2, 0.7))),
    ];
    // The armour round the slab goes over outward, and the shutters with the walls they cover.
    let mut plates = Vec::new();
    for (k, (x, z, toward)) in [
        (-4.9, 7.35, 0.0),
        (4.9, 7.35, 0.0),
        (-7.45, 4.6, 270.0),
        (7.45, 4.6, 90.0),
        (-7.75, 0.2, 270.0),
        (7.75, 0.2, 90.0),
    ]
    .into_iter()
    .enumerate()
    {
        let (w, d) = if toward == 0.0 { (2.1, 0.75) } else { (0.75, 2.2) };
        let space = boxed([x - w, x + w, z - d, z + d], -FAR, FAR);
        plates.push(cut(space, tip(0.5 + 0.13 * (k * 5 % 6) as f32, toward + 14.0 * (k % 3) as f32 - 14.0)));
    }
    plates.extend(drum());
    plates.push(cut(all(-FAR), Go::Crush { lag: 0.6, to: 0.2 }));
    let gear = [(NO_PLAN, dish), (1 << 0, vec![gun]), (1 << 1, plates), (1 << 2, radar)];
    let gear = gear.into_iter().map(|(when, cuts)| Gear { when, cuts }).collect();
    Plan { gear, ..plan(EU, cuts, Heap { over: 0.2, ..heap(210, 0.0, 8.0) }) }
}

/// The little control tower goes over backward, and the crates tumble off the pad.
fn eu_drop_zone() -> Plan {
    let mut cuts = vec![
        cut(round(-3.0, -2.95, 1.6, 3.15, FAR), falls(0.2, (-1.2, -1.6), v(-1.0, 0.3, 0.6))),
        cut(round(-3.0, -2.95, 1.3, 0.45, 3.15), tip(0.15, 222.0)),
        cut(boxed([0.85, 2.7, 1.45, 3.1], 0.78, FAR), falls(0.05, (1.5, 1.6), v(0.8, 0.6, -0.9))),
        cut(boxed([-0.7, 0.85, 1.45, 3.1], 0.78, FAR), falls(0.1, (-1.4, 1.2), v(0.7, -0.5, 0.8))),
        cut(boxed([0.85, 2.7, -0.2, 1.45], 0.78, FAR), falls(0.0, (1.6, -0.9), v(-0.7, 0.9, -0.6))),
    ];
    cuts.extend(staves(0.0, 0.7, 5.0, 0.78, FAR, 4, 10.0, 0.2, 0.25));
    cuts.push(rest(0.3));
    plan(EU, cuts, heap(80, 0.0, 4.6))
}

/// The hangars fall in one after the other toward the control tower, which topples across the apron.
fn eu_airfield() -> Plan {
    let tower = |y0: f32, y1: f32| round(11.5, -5.9, 2.4, y0, y1);
    let mut cuts = vec![
        cut(tower(7.55, FAR), falls(0.85, (-1.8, 4.6), v(1.25, 0.3, 0.35))),
        cut(tower(3.15, 7.55), tip(0.8, 338.0)),
        cut(round(7.6, -6.8, 0.6, 3.15, FAR), tip(0.7, 215.0)),
        flag(-13.5, 8.1, 0.6, 200.0),
    ];
    // Every hangar's shell sags between its walls.
    for (k, x) in [-11.2f32, -6.3, -1.4, 3.5].into_iter().enumerate() {
        let (lag, k) = (0.05 + 0.2 * k as f32, k as f32);
        let bay = boxed([x - 2.45, x + 2.45, -8.9, -2.4], 2.65, FAR);
        let half = bitten(bay.clone(), v(0.2 - 0.12 * k, 0.0, 1.0), -5.6 + (0.2 - 0.12 * k) * x);
        cuts.push(cut(half, cave(lag + 0.12, 2.8, (0.3 - 0.2 * k, 0.4), v(0.34, 0.12 * k - 0.2, 0.12))));
        cuts.push(cut(bay, cave(lag, 2.8, (0.2 * k - 0.3, -0.3), v(-0.28, 0.16, 0.2 - 0.13 * k))));
    }
    cuts.extend(strips([-13.6, 6.0, -8.1, -3.2], 0.45, 2.65, 0.0, 0.7));
    cuts.extend(hall([6.5, 13.4, -7.9, -3.7], 2.95, 0.85, 0.2));
    cuts.push(rest(0.5));
    plan(EU, cuts, Heap { at: (0.0, -4.6), wide: (1.0, 0.42), ..heap(230, 0.0, 13.0) })
}

/// The lens breaks in two over its coil, the legs give outward, and last the drum it stands on.
fn eu_orbital_cannon() -> Plan {
    let lens = boxed([-FAR, FAR, -FAR, FAR], 7.15, FAR);
    let mut cuts = vec![
        cut(bitten(lens.clone(), v(1.0, 0.1, 0.35), 0.6), falls(0.35, (-1.9, 0.6), v(0.25, 0.3, 0.75))),
        cut(lens, falls(0.45, (1.7, 0.9), v(0.4, -0.2, -0.6))),
        cut(round(0.0, 0.0, 2.05, 2.95, 7.15), falls(0.6, (0.6, 0.4), v(0.9, 0.3, 0.5))),
    ];
    for (k, lag) in [0.35, 0.6, 0.45, 0.7].into_iter().enumerate() {
        let turn = |k: f32| (k * 90.0 + 12.0).to_radians();
        let k = k as f32;
        let to = turn(k + 0.5);
        let dir = v(to.sin(), 0.0, to.cos());
        let go = falls(lag, (dir.x * 1.6, dir.z * 1.6), Vec3::Y.cross(dir) * 1.15);
        cuts.push(cut(sector(0.0, 0.0, 6.6, (turn(k), turn(k + 1.0)), 3.15, 7.15), go));
    }
    cuts.extend(roofs([-5.2, 5.2, -5.2, 5.2], 2.65, 0.6, 0.2));
    cuts.extend(staves(0.0, 0.0, 7.0, 0.45, 2.75, 7, 0.0, 0.75, 0.4));
    cuts.push(rest(0.6));
    plan(EU, cuts, Heap { over: 0.2, lag: 0.8, ..heap(200, 0.0, 8.0) })
}

fn eu_cannon_turret() -> Plan {
    let head = vec![boxed([-2.0, 2.0, -2.6, 1.1], 1.02, FAR), boxed([-0.95, 0.95, 1.1, FAR], 1.52, FAR)];
    plan(EU, mount(head, 3.4, FAR), heap(80, 0.0, 4.6))
}

fn eu_rocket_turret() -> Plan {
    plan(EU, mount(vec![boxed([-FAR, FAR, -FAR, FAR], 1.45, FAR)], 2.1, 1.5), heap(50, 0.0, 2.9))
}

fn eu_pulse_turret() -> Plan {
    plan(EU, mount(vec![boxed([-FAR, FAR, -FAR, FAR], 1.52, FAR)], 2.1, 1.55), heap(50, 0.0, 2.9))
}

fn eu_laser_turret() -> Plan {
    plan(EU, mount(vec![boxed([-FAR, FAR, -FAR, FAR], 1.52, FAR)], 2.1, 1.55), heap(50, 0.0, 2.9))
}

/// A fortress: the dome breaks open and sinks through the keep, and the corner towers lean out and
/// take the walls with them.
fn apa_command_center() -> Plan {
    let mut cuts = vec![
        cut(round(0.0, -1.5, 1.7, 10.15, FAR), falls(0.0, (2.2, 3.4), v(1.2, 0.4, -0.6))),
        flag(-8.6, 8.6, 0.8, 340.0),
    ];
    cuts.extend(crown(0.0, -1.7, 4.0, 7.15, 15.0, 0.12, 1.3));
    cuts.extend(storey([-4.9, 4.9, -5.6, 2.2], 5.1, FAR, 0.28, 1.0));
    for (x, z, lag, toward) in
        [(-7.5, -7.5, 0.9, 222.0), (7.5, -7.5, 0.6, 132.0), (-7.5, 5.8, 0.5, 318.0), (7.5, 5.8, 1.0, 48.0)]
    {
        cuts.push(cut(round(x, z, 1.35, 0.45, FAR), tip(lag, toward)));
    }
    cuts.extend(hall([-7.6, 7.6, -7.6, 5.9], 4.35, 0.42, -0.35));
    cuts.push(rest(0.6));
    plan(APA, cuts, Heap { over: 0.25, ..heap(250, 0.0, 9.0) })
}

/// The heavy tiled roof comes down as a whole and pushes the walls out; the silos beside it go one
/// into the next.
fn apa_supply_center() -> Plan {
    let mut cuts = vec![flag(3.9, 2.8, 0.7, 20.0)];
    for (z, lag, toward) in [(-0.1, 0.35, 72.0), (-2.85, 0.6, 96.0), (-5.6, 0.85, 118.0)] {
        cuts.extend(chimney(5.75, z, 1.38, 2.6, lag, toward));
    }
    cuts.push(cut(boxed([-3.6, -0.2, -5.4, -3.3], 7.15, FAR), falls(0.0, (0.8, 1.6), v(0.7, 0.5, -0.3))));
    cuts.extend(roofs([-6.7, 2.9, -6.7, -1.7], 4.55, 0.1, 0.2));
    cuts.extend(strips([-6.7, 2.9, -6.7, -1.7], 0.45, 4.55, 0.15, 0.2));
    // The tiles over the loading bay.
    cuts.push(cut(boxed([-7.2, -1.9, -0.8, 3.2], 2.95, FAR), cave(0.3, 3.3, (-0.3, 0.2), v(0.2, 0.18, -0.24))));
    cuts.push(cut(boxed([-1.9, 3.4, -0.8, 3.2], 2.95, FAR), cave(0.45, 3.3, (0.4, 0.3), v(0.28, -0.2, 0.18))));
    cuts.extend(hall([4.4, 6.7, 3.3, 5.7], 2.6, 0.55, 0.1));
    cuts.push(rest(0.4));
    plan(APA, cuts, heap(210, 0.0, 7.6))
}

/// The gatehouse in the middle goes first, the roof breaks over it, and the watchtower follows.
fn apa_barracks() -> Plan {
    let mut cuts = Vec::from(chimney(5.0, 0.0, 1.1, 3.4, 0.75, 38.0));
    cuts.push(flag(2.8, 5.3, 0.65, 10.0));
    cuts.push(cut(boxed([-1.9, 1.9, -1.0, 0.6], 0.45, FAR), tip(0.1, 4.0)));
    cuts.extend(storey([-4.8, 4.8, -5.1, -2.0], 4.95, FAR, 0.12, 0.8));
    cuts.extend(hall([-5.3, 5.3, -5.6, -1.5], 3.95, 0.3, 0.3));
    cuts.push(rest(0.4));
    plan(APA, cuts, heap(160, 0.0, 6.6))
}

/// Three heavy bays under curved roofs go from the gate to the back, and the stacks behind come down
/// over them.
fn apa_war_factory() -> Plan {
    let mut cuts = Vec::new();
    for (x, lag, toward) in [(-7.4, 1.25, 20.0), (-5.4, 1.0, 62.0)] {
        cuts.push(cut(round(x, -7.2, 0.98, 4.55, 7.0), Go::Tip { lag, toward: f32::to_radians(toward), joint: None }));
        cuts.push(cut(round(x, -7.2, 0.98, 7.0, FAR), falls(lag, (1.6, 2.8), v(1.3, 0.3, 0.5))));
    }
    // The gate.
    cuts.push(cut(boxed([-8.6, -2.6, 2.9, 5.6], 4.3, FAR), falls(0.1, (0.3, 1.2), v(0.4, 0.0, 0.2))));
    cuts.push(cut(boxed([-2.6, 3.4, 2.9, 5.6], 4.3, FAR), falls(0.2, (-0.2, 1.4), v(0.5, 0.0, -0.22))));
    cuts.push(cut(boxed([-8.6, -5.8, 3.4, 5.6], 0.45, 4.3), tip(0.4, 335.0)));
    cuts.push(cut(boxed([0.7, 3.4, 3.4, 5.6], 0.45, 4.3), tip(0.55, 28.0)));
    cuts.extend(hall([-8.6, 3.4, -8.4, 3.6], 4.5, 0.75, -0.55));
    cuts.push(cut(boxed([4.6, 8.0, -3.6, 1.5], 1.2, FAR), tip(0.8, 80.0)));
    cuts.push(rest(0.5));
    plan(APA, cuts, Heap { over: 0.25, ..heap(240, 0.0, 9.0) })
}

/// The great screen falls flat on its face, the tower behind it breaks in half, and the base goes under
/// them.
fn apa_tech_lab() -> Plan {
    let mut cuts = vec![
        cut(round(0.0, -3.2, 0.9, 9.45, FAR), falls(0.1, (-2.6, -2.6), v(-1.3, 0.4, 0.8))),
        cut(boxed([-3.2, 3.2, -1.35, -0.2], 3.95, 9.2), tip(0.1, 2.0)),
    ];
    cuts.extend(storey([-4.4, 4.4, -5.2, -0.8], 6.4, FAR, 0.45, 1.5));
    cuts.extend(storey([-4.4, 4.4, -5.2, -0.8], 3.95, 6.4, 0.5, 0.7));
    cuts.extend(hall([-6.2, 6.2, -6.1, 3.0], 3.2, 0.55, 0.3));
    cuts.push(rest(0.6));
    plan(APA, cuts, Heap { over: 0.25, ..heap(190, 0.0, 7.2) })
}

/// The turf-covered arches cave in from the far end, and the pagoda over the control room folds at its
/// waist.
fn apa_airfield() -> Plan {
    let mut cuts = vec![
        cut(round(8.1, -6.6, 0.4, 7.6, FAR), tip(0.7, 200.0)),
        cut(round(9.6, -5.5, 2.3, 8.0, FAR), falls(0.75, (-1.4, 3.8), v(1.1, 0.3, 0.45))),
        cut(round(9.6, -5.5, 1.9, 4.9, 8.0), falls(0.8, (-0.4, 1.4), v(0.7, 0.2, 0.3))),
        flag(-11.9, 7.9, 0.6, 200.0),
    ];
    for (k, x) in [-10.0f32, -5.3, -0.6, 4.1].into_iter().enumerate() {
        let (lag, k) = (0.05 + 0.2 * k as f32, k as f32);
        let bay = boxed([x - 2.35, x + 2.35, -9.0, -2.6], 2.3, FAR);
        let half = bitten(bay.clone(), v(0.15 * k - 0.2, 0.0, 1.0), -5.7 + (0.15 * k - 0.2) * x);
        cuts.push(cut(half, cave(lag, 2.5, (0.25 * k - 0.4, 0.3), v(0.3, 0.2 - 0.12 * k, 0.14))));
        cuts.push(cut(bay, cave(lag + 0.1, 2.5, (0.3 - 0.2 * k, -0.4), v(-0.33, 0.12, 0.18 - 0.12 * k))));
    }
    cuts.extend(strips([-12.4, 6.5, -8.1, -3.2], 0.45, 2.3, 0.05, 0.7));
    cuts.extend(roofs([7.1, 12.1, -7.9, -3.1], 3.1, 0.85, 0.1));
    cuts.extend(strips([7.1, 12.1, -7.9, -3.1], 0.45, 3.1, 0.85, 0.1));
    cuts.push(rest(0.5));
    plan(APA, cuts, Heap { at: (0.0, -4.8), wide: (1.0, 0.42), ..heap(230, 0.0, 12.0) })
}

/// The big dish falls through its drum onto the roof, and the bunker walls lean out.
fn apa_network() -> Plan {
    let mut cuts = vec![
        cut(boxed([-2.7, 2.7, -3.6, 1.0], 7.2, FAR), falls(0.0, (1.2, 3.6), v(0.9, 0.3, -0.5))),
        cut(round(-5.6, -6.0, 0.8, 3.6, FAR), tip(0.55, 262.0)),
    ];
    cuts.extend(crown(0.0, -2.0, 4.2, 3.95, 25.0, 0.2, 1.1));
    cuts.extend(hall([-6.9, 6.9, -6.9, 5.0], 3.1, 0.35, 0.4));
    cuts.push(rest(0.5));
    plan(APA, cuts, Heap { over: 0.25, ..heap(210, 0.0, 8.0) })
}

/// The missile leans on its gantry, breaks and takes it down; the ring it stood in cracks open.
fn apa_silo() -> Plan {
    // The missile, if it is up.
    let missile = chimney(1.6, -0.6, 1.25, 5.4, 0.35, 68.0);
    let mut cuts = Vec::from(missile.map(|c| Cut { when: 1, ..c }));
    cuts.extend(chimney(1.6, -4.6, 1.15, 4.6, 0.55, 196.0));
    cuts.push(flag(-7.9, 7.9, 0.7, 195.0));
    cuts.extend(tank(-6.9, 1.7, 1.1, 2.5, 280.0, 0.75));
    cuts.extend(tank(-4.6, 1.7, 1.1, 2.5, 60.0, 0.9));
    cuts.push(cut(boxed([-7.3, -5.0, -6.2, -4.4], 3.5, FAR), falls(0.3, (0.6, 1.8), v(0.8, 0.3, -0.4))));
    cuts.extend(hall([-7.9, -4.4, -7.4, -1.4], 2.8, 0.35, 0.25));
    cuts.extend(staves(1.6, -0.6, 7.0, 1.0, FAR, 6, 15.0, 0.7, 0.35));
    cuts.push(rest(0.5));
    plan(APA, cuts, heap(170, 0.0, 8.6))
}

/// The domes blow off the breeders, the chimney goes over, and the cooling tower buckles last.
fn apa_breeder() -> Plan {
    let mut cuts = cooling(-2.15, -2.2, 2.75, 4.0, 0.75, 15.0);
    cuts.extend(chimney(4.35, -0.35, 0.42, 3.5, 0.5, 84.0));
    for (z, aim, lag) in [(1.75, 30.0, 0.0), (-2.45, 80.0, 0.3)] {
        cuts.push(cut(round(2.55, z, 2.08, 2.45, FAR), falls(lag, (0.5, 0.0), v(0.3, 0.4, -0.4))));
        cuts.extend(staves(2.55, z, 2.08, 0.45, 2.45, 3, aim, lag + 0.2, 0.25));
    }
    cuts.push(rest(0.4));
    plan(APA, cuts, heap(130, 0.0, 6.0))
}

fn apa_gatling_turret() -> Plan {
    plan(APA, mount(vec![boxed([-FAR, FAR, -FAR, FAR], 1.92, FAR)], 2.2, 1.95), heap(50, 0.0, 2.9))
}

/// The phone breaks across the middle and falls on its face, the cameras and the owner's colour up;
/// the cradle and the strut it leaned on fold up behind it.
fn apa_tower() -> Plan {
    // What lies before the strut, which leans away, with room for how far a break strays.
    let out = v(0.0, 0.296, 0.955);
    let before = |y0: f32, y1: f32, at: f32| {
        let mut space = boxed([-2.2, 2.2, -3.0, 3.0], y0, y1);
        space.push(Plane { normal: -out, at: -at });
        space
    };
    let toward = f32::to_radians(8.0);
    let cuts = vec![
        cut(before(1.75, 5.75, 0.8), Go::Tip { lag: 0.1, toward, joint: None }),
        cut(before(5.75, FAR, 0.3), Go::Tip { lag: 0.1, toward, joint: Some(5.75) }),
        cut(boxed([-2.2, 2.2, -3.0, 3.0], 1.35, FAR), Go::Crush { lag: 0.35, to: 0.25 }),
        rest(0.3),
    ];
    plan(APA, cuts, heap(26, 0.0, 1.9))
}

/// The roof falls in on whoever is inside and the ring of sandbags and concrete bursts outward.
fn apa_bunker() -> Plan {
    let mut cuts = crown(0.0, 0.0, 3.4, 2.0, 50.0, 0.0, 0.5);
    cuts.extend(staves(0.0, 0.0, 3.6, 0.45, 2.05, 6, 10.0, 0.1, 0.25));
    cuts.push(rest(0.2));
    plan(APA, cuts, heap(70, 0.0, 3.6))
}

/// A bunker with another on top.
fn apa_stronghold() -> Plan {
    let mut cuts = vec![cut(round(0.0, 0.0, 2.4, 3.65, FAR), falls(0.0, (1.7, 1.2), v(0.6, 0.4, -0.7)))];
    cuts.extend(crown(0.0, 0.0, 3.4, 2.0, 50.0, 0.12, 0.6));
    cuts.extend(staves(0.0, 0.0, 3.6, 0.45, 2.05, 6, 10.0, 0.25, 0.25));
    cuts.push(rest(0.3));
    plan(APA, cuts, heap(80, 0.0, 3.8))
}

/// Mud brick: the awning over the lookout flies off, the tower crumbles onto the roof, and the yard
/// wall falls outward piece by piece.
fn gla_command_center() -> Plan {
    let mut cuts = vec![
        cut(boxed([-6.6, -1.2, -7.4, -2.0], 9.0, FAR), falls(0.0, (-2.4, 1.6), v(0.5, 0.5, 0.45))),
        cut(round(3.6, -5.8, 0.75, 4.7, FAR), tip(0.45, 100.0)),
        flag(3.3, 7.4, 0.6, 20.0),
        // The awning by the gate.
        cut(boxed([-7.9, -4.5, 2.4, 5.6], 2.55, FAR), Go::Slump { lag: 0.3, to: (-0.3, 0.3) }),
        cut(boxed([-3.2, 1.6, 1.95, 4.9], 2.35, FAR), cave(0.15, 3.0, (0.3, 0.6), v(0.42, 0.2, 0.14))),
    ];
    cuts.extend(storey([-6.0, -1.8, -6.8, -2.6], 4.75, 9.0, 0.2, 1.1));
    cuts.extend(hall([-6.8, 5.4, -7.6, 1.8], 4.4, 0.3, 0.4));
    for (ground, lag, toward) in [
        ([-9.0, -7.5, -9.0, -1.0], 0.7, 268.0),
        ([-9.0, -7.5, -1.0, 7.2], 0.95, 274.0),
        ([-9.0, -1.0, 5.6, 7.2], 0.85, 356.0),
        ([-1.0, 9.0, 5.6, 7.2], 0.6, 3.0),
        ([7.5, 9.0, -1.2, 7.2], 0.75, 93.0),
    ] {
        cuts.push(cut(boxed(ground, 0.42, FAR), tip(lag, toward)));
    }
    cuts.push(rest(0.5));
    holed(2.4, cuts, heap(230, 4.1, 9.4))
}

/// The tripod goes over with what hangs on it, the tin roof slides off the store, the awnings go flat.
fn gla_stash() -> Plan {
    let mut cuts = vec![
        cut(boxed([-1.2, 2.9, 0.7, 4.5], 2.75, FAR), falls(0.25, (3.0, 2.2), v(0.6, 0.4, -1.0))),
        cut(boxed([1.8, 5.6, -4.7, -1.0], 0.45, FAR), Go::Slump { lag: 0.15, to: (0.4, -0.3) }),
        cut(boxed([-3.8, -1.0, -1.05, 1.8], 1.9, FAR), Go::Slump { lag: 0.4, to: (-1.6, 0.6) }),
    ];
    cuts.extend(hall([-4.9, 1.4, -5.0, -1.2], 2.65, 0.1, 0.3));
    cuts.push(rest(0.3));
    holed(1.9, cuts, heap(120, 3.4, 6.4))
}

/// The patchwork of tin over the yard drops off its posts sheet by sheet, the pipes topple, and the
/// house behind falls in.
fn gla_war_factory() -> Plan {
    let mut cuts = vec![cut(round(-6.2, -6.8, 0.4, 4.25, FAR), tip(0.7, 215.0))];
    cuts.push(cut(boxed([2.8, 5.6, -6.7, -5.3], 4.25, FAR), tip(0.55, 74.0)));
    for (k, x) in [-7.4f32, -4.4, -1.1, 2.3].into_iter().enumerate() {
        let to = [(-1.6, 0.8), (-1.2, 1.9), (1.0, 2.1), (1.8, 0.7)][k];
        let k = k as f32;
        let end = [-4.4, -1.1, 2.3, 5.4][k as usize];
        let turn = v(0.35 - 0.2 * k, 0.25 - 0.15 * k, 0.4 - 0.27 * k);
        cuts.push(cut(boxed([x, end, -1.6, 4.0], 3.6, FAR), falls(0.05 + 0.16 * ((k * 2.0) % 3.0), to, turn)));
    }
    cuts.extend(hall([-7.0, 6.8, -7.2, -3.6], 3.75, 0.35, 0.4));
    // The posts under the tin.
    cuts.push(cut(boxed([-7.2, -4.7, -1.2, 3.4], 0.45, 3.6), tip(0.3, 285.0)));
    cuts.push(cut(boxed([3.8, 5.2, -1.2, 3.4], 1.6, 3.6), tip(0.4, 80.0)));
    cuts.push(rest(0.4));
    holed(2.3, cuts, heap(190, 3.9, 8.2))
}

/// A palace of mud: its corner turrets lean out, the pavilion on top slides off, and floor after floor
/// sinks into the next.
fn gla_tech_lab() -> Plan {
    let mut cuts = vec![cut(boxed([-2.6, 2.6, -6.4, -1.2], 9.05, FAR), falls(0.0, (1.4, 1.8), v(0.5, 0.4, -0.35)))];
    for (x, z, lag, toward) in
        [(-7.0, -7.0, 0.7, 225.0), (7.0, -7.0, 0.95, 135.0), (-7.0, 2.6, 0.5, 300.0), (7.0, 2.6, 0.8, 62.0)]
    {
        cuts.extend(chimney(x, z, 0.85, 3.2, lag, toward));
    }
    cuts.push(cut(boxed([-3.4, 3.4, 2.65, 5.8], 3.3, FAR), cave(0.1, 3.6, (0.4, 0.5), v(0.38, 0.16, 0.14))));
    cuts.extend(storey([-2.0, 2.0, -5.6, -1.8], 7.05, 9.05, 0.15, 1.6));
    cuts.extend(storey([-4.6, 4.6, -6.2, -0.4], 4.3, 7.05, 0.3, 1.2));
    cuts.extend(hall([-7.0, 7.0, -7.0, 2.6], 3.85, 0.45, -0.35));
    cuts.push(rest(0.5));
    holed(2.3, cuts, heap(210, 4.0, 8.4))
}

/// The dish on its lattice goes over the back, the stalls go flat, the shop falls in.
fn gla_black_market() -> Plan {
    let mut cuts = vec![
        cut(boxed([-5.0, -3.0, -4.7, -3.1], 3.55, FAR), tip(0.4, 250.0)),
        cut(boxed([-5.0, -1.4, -1.6, 0.9], 1.95, FAR), Go::Slump { lag: 0.2, to: (-0.6, 0.6) }),
        cut(boxed([2.1, 5.1, -4.8, -1.0], 0.45, FAR), Go::Slump { lag: 0.05, to: (0.5, -0.4) }),
        cut(boxed([-5.2, -2.6, 0.9, 4.2], 0.45, FAR), Go::Slump { lag: 0.35, to: (-0.4, 0.3) }),
        cut(boxed([-3.2, 2.5, -1.3, 0.2], 1.7, FAR), falls(0.1, (0.0, 0.8), v(1.1, 0.1, 0.1))),
    ];
    cuts.extend(hall([-4.8, 0.6, -4.9, -1.9], 3.0, 0.2, 0.25));
    cuts.push(rest(0.35));
    holed(1.9, cuts, heap(120, 3.4, 6.2))
}

/// Not much stands there: the awning drops, and the mound caves in round the shaft.
fn gla_tunnel() -> Plan {
    let mut cuts = vec![
        cut(boxed([-2.2, 2.2, -2.7, -0.3], 1.95, FAR), falls(0.05, (0.8, -2.0), v(-0.4, 0.3, -0.35))),
        cut(boxed([-1.9, 1.9, 0.3, 3.0], 1.5, FAR), falls(0.15, (-0.6, 1.4), v(0.5, -0.2, 0.2))),
    ];
    cuts.extend(staves(0.0, 0.0, 4.2, 0.45, FAR, 4, 40.0, 0.2, 0.2));
    cuts.push(rest(0.2));
    holed(1.4, cuts, heap(70, 2.5, 4.2))
}

fn gla_sneak_tunnel() -> Plan {
    let mut cuts = vec![cut(boxed([1.1, 3.2, 0.0, 1.4], 0.5, FAR), tip(0.15, 60.0))];
    cuts.extend(staves(0.0, 0.0, 4.4, 0.45, FAR, 4, 25.0, 0.05, 0.2));
    cuts.push(rest(0.1));
    holed(1.5, cuts, heap(60, 2.7, 4.4))
}

/// The launchers keel over, the shelter behind them drops its roof, and the ring of stones scatters.
fn gla_rocket_site() -> Plan {
    let mut cuts = vec![
        cut(boxed([-3.2, -1.7, -2.0, 1.9], 0.95, FAR), tip(0.05, 255.0)),
        cut(boxed([1.3, 2.9, -2.0, 1.9], 0.95, FAR), tip(0.25, 100.0)),
        cut(boxed([-1.0, 0.9, 1.1, 4.4], 1.15, FAR), tip(0.15, 12.0)),
        cut(boxed([-2.4, 2.4, -5.4, -1.8], 2.15, FAR), falls(0.1, (0.4, -0.6), v(-0.3, 0.2, 0.25))),
    ];
    cuts.extend(staves(0.0, 0.0, 6.0, 0.95, FAR, 5, 30.0, 0.2, 0.25));
    cuts.push(rest(0.2));
    holed(1.9, cuts, heap(110, 3.4, 6.0))
}

/// Nine missiles stand in the scaffold: they fall every which way, and the poles after them.
fn gla_scud_storm() -> Plan {
    let mut cuts = vec![flag(-4.6, 6.0, 0.8, 20.0)];
    for (k, toward) in [205.0, 160.0, 118.0, 268.0, 15.0, 84.0, 312.0, 342.0, 44.0].into_iter().enumerate() {
        let (x, z) = (-4.2 + 3.0 * (k % 3) as f32, -4.5 + 2.7 * (k / 3) as f32);
        let lag = 0.05 + 0.13 * ((k * 4) % 9) as f32;
        let near = [x - 0.68, x + 0.68, z - 1.05, z + 1.05];
        cuts.push(cut(boxed(near, 1.15, FAR), tip(lag, toward)));
    }
    cuts.extend(roofs([5.2, 9.0, -6.4, -2.6], 2.95, 0.5, 0.1));
    cuts.extend(strips([5.2, 9.0, -6.4, -2.6], 0.45, 2.95, 0.5, 0.1));
    // The scaffold, side by side.
    let frame = [-5.9, 3.5, -6.6, 2.8];
    cuts.extend(strips(frame, 0.75, 7.2, 0.25, 0.4));
    // The crates by the wall and the lorry.
    cuts.push(cut(boxed([-9.2, -6.8, -5.4, -0.8], 1.85, FAR), falls(0.6, (-1.0, 0.8), v(0.2, 0.3, 0.7))));
    cuts.push(rest(0.5));
    holed(2.5, cuts, heap(200, 4.2, 9.6))
}

/// Set off or shot, there is little to find of it.
fn gla_demo_trap() -> Plan {
    let cuts = vec![
        cut(boxed([-0.6, 0.7, -0.6, 0.2], 0.5, FAR), falls(0.0, (0.9, -0.6), v(0.8, 0.6, -1.2))),
        cut(boxed([-FAR, FAR, -FAR, FAR], 0.25, FAR), Go::Crush { lag: 0.0, to: 0.3 }),
    ];
    Plan { pad: 0.08, ..plan(GLA, cuts, heap(18, 0.0, 1.5)) }
}

fn gla_blast_trap() -> Plan {
    let cuts = vec![
        cut(round(0.0, 0.0, 0.42, 0.45, FAR), falls(0.0, (-0.8, 0.7), v(1.1, 0.4, 0.8))),
        cut(boxed([0.0, FAR, -FAR, FAR], 0.25, FAR), falls(0.03, (0.8, 0.2), v(0.4, 0.8, -1.1))),
        cut(boxed([-FAR, FAR, -FAR, FAR], 0.25, FAR), Go::Crush { lag: 0.0, to: 0.3 }),
    ];
    Plan { pad: 0.08, ..plan(GLA, cuts, heap(18, 0.0, 1.5)) }
}

/// Turf over planks: the lid of the mound falls in, its flanks sink after it, and the lattice mast goes
/// down across the back.
fn aoc_dugout() -> Plan {
    let mut cuts = Vec::from(chimney(-4.7, -5.4, 0.7, 7.0, 0.35, 215.0));
    cuts.push(flag(-8.0, 7.4, 0.7, 15.0));
    cuts.push(cut(boxed([1.2, 4.0, -6.2, -4.2], 4.1, FAR), falls(0.1, (1.8, -1.4), v(-0.8, 0.4, -0.7))));
    // The plank porch.
    cuts.push(cut(boxed([-4.0, -1.0, 2.2, 5.8], 3.0, FAR), cave(0.15, 3.2, (-0.5, 0.5), v(0.34, 0.24, -0.2))));
    cuts.push(cut(boxed([-1.0, 1.8, 2.2, 5.8], 3.0, FAR), cave(0.3, 3.2, (0.4, 0.8), v(0.38, -0.2, 0.26))));
    cuts.push(cut(boxed([-6.4, -1.0, 3.7, 5.2], 0.45, FAR), tip(0.3, 350.0)));
    cuts.push(cut(boxed([-1.0, 4.2, 3.7, 5.2], 0.45, FAR), tip(0.42, 8.0)));
    cuts.push(cut(boxed([4.2, 9.0, -0.2, 4.5], 1.4, FAR), Go::Slump { lag: 0.45, to: (0.5, 0.3) }));
    cuts.extend(roofs([-5.0, 3.0, -5.4, 2.2], 3.45, 0.2, 0.25));
    // The flanks: earth doesn't tip, it settles where it is.
    for (ground, lag) in [
        ([-FAR, -1.0, -FAR, -2.0], 0.45),
        ([-1.0, 5.4, -FAR, -2.0], 0.6),
        ([-FAR, -1.0, -2.0, 3.6], 0.35),
        ([-1.0, 5.4, -2.0, 3.6], 0.5),
    ] {
        // The turf on top tears off and slides down the outside.
        let out = v(if ground[1] > 0.0 { 1.0 } else { -1.0 }, 0.0, if ground[3] < 0.0 { -1.0 } else { 1.0 });
        let (line, by) = (v(out.x, 0.0, -out.z), v(if out.x > 0.0 { 4.2 } else { -6.2 }, 0.0, -1.6 + 3.4 * out.z));
        let turf = bitten(boxed(ground, 1.7, FAR), line, line.dot(by));
        let slide = |far: f32, yaw: f32| Vec3::Y.cross(out) * far + Vec3::Y * yaw;
        cuts.push(cut(turf, cave(lag - 0.1, 2.2, (out.x * 0.9, out.z * 0.7), slide(0.2, 0.3))));
        cuts.push(cut(boxed(ground, 1.7, FAR), cave(lag, 2.2, (out.x * 0.3, out.z * 1.0), slide(0.28, -0.25))));
        cuts.push(cut(boxed(ground, 0.45, FAR), Go::Crush { lag, to: 0.3 }));
    }
    cuts.push(rest(0.4));
    plan(AOC, cuts, Heap { over: 0.25, ..heap(190, 0.0, 8.6) })
}

fn aoc_generator() -> Plan {
    let mut cuts = vec![
        flag(-3.3, 2.6, 0.45, 10.0),
        cut(boxed([-2.6, 0.0, -2.9, 1.1], 1.7, FAR), falls(0.0, (-0.9, 0.5), v(0.3, 0.4, 0.8))),
        cut(boxed([0.9, 3.1, -2.7, -0.45], 0.45, FAR), tip(0.15, 100.0)),
        cut(boxed([0.9, 3.1, -0.45, 1.8], 0.45, FAR), tip(0.3, 60.0)),
    ];
    cuts.extend(strips([-2.2, -0.2, -2.6, 0.8], 0.45, 1.7, 0.1, 0.1));
    cuts.push(rest(0.2));
    plan(AOC, cuts, heap(60, 0.0, 4.2))
}

/// A cardboard-and-tin affair: the roof folds down over its ridge, the walls flop outward, parcels
/// everywhere.
fn aoc_post_office() -> Plan {
    let mut cuts = vec![flag(-6.4, 5.8, 0.6, 10.0)];
    // The big parcel bursts.
    let parcel = [3.8, 6.8, 2.4, 5.4];
    cuts.push(cut(boxed([3.6, 7.0, 2.2, 5.6], 2.45, FAR), falls(0.3, (1.4, 1.0), v(0.5, 0.3, -0.4))));
    cuts.extend(strips(parcel, 0.45, 2.45, 0.2, 0.1));
    cuts.extend(hall([-5.6, 1.6, -5.6, 0.8], 3.25, 0.05, 0.3));
    cuts.push(rest(0.3));
    plan(AOC, cuts, heap(170, 0.0, 7.4))
}

/// Brick with a flat roof; the parasols go over in the draught.
fn aoc_cafe() -> Plan {
    let mut cuts = vec![
        flag(-6.9, 3.0, 0.6, 255.0),
        cut(boxed([-4.6, -0.5, -0.3, 1.1], 4.1, FAR), falls(0.0, (0.4, 2.6), v(1.2, 0.2, 0.1))),
        cut(round(-4.6, 4.6, 1.6, 1.3, FAR), tip(0.35, 330.0)),
        cut(round(-1.9, 5.2, 1.3, 1.3, FAR), tip(0.55, 40.0)),
        cut(boxed([4.6, 7.2, 0.0, 1.6], 0.45, FAR), tip(0.4, 175.0)),
        cut(boxed([3.0, 5.3, 3.7, 5.1], 0.45, FAR), tip(0.5, 60.0)),
    ];
    cuts.extend(hall([-6.2, 1.2, -4.6, 1.4], 3.75, 0.15, 0.3));
    cuts.push(rest(0.4));
    plan(AOC, cuts, heap(150, 0.0, 7.4))
}

/// A barn: the tin roof comes down along its ridge from the doors on.
fn aoc_garage() -> Plan {
    let mut cuts = vec![flag(-6.9, 6.6, 0.6, 350.0)];
    cuts.extend(hall([-4.8, 3.2, -6.4, 2.3], 3.45, 0.4, -0.4));
    cuts.extend(roofs([3.9, 7.3, -5.4, -0.9], 2.35, 0.45, 0.1));
    cuts.extend(strips([3.9, 7.3, -5.4, -0.9], 0.45, 2.35, 0.45, 0.1));
    // The scrap in its cage.
    cuts.push(cut(boxed([3.5, 8.2, 0.6, 7.0], 2.0, FAR), falls(0.35, (0.5, 0.4), v(0.25, 0.3, -0.3))));
    cuts.push(rest(0.4));
    plan(AOC, cuts, heap(200, 0.0, 8.4))
}

/// The shed falls in, the boat on the slip rolls over, and the tubs leaning on the wall slide down.
fn aoc_boat_ramp() -> Plan {
    let mut cuts = vec![
        flag(-7.2, 6.4, 0.6, 10.0),
        cut(boxed([-3.0, -0.2, -0.65, 4.4], 0.95, FAR), falls(0.35, (1.2, 0.8), v(0.1, 0.3, -1.2))),
        cut(boxed([4.2, 7.2, -8.6, -3.2], 0.45, FAR), tip(0.4, 80.0)),
    ];
    cuts.extend(hall([-5.9, 2.5, -7.4, -1.6], 3.55, 0.1, 0.35));
    cuts.push(rest(0.4));
    plan(AOC, cuts, heap(170, 0.0, 7.8))
}

/// The hut on stilts goes over with its legs, the shelter's tin roofs drop one by one.
fn aoc_meadow() -> Plan {
    let hut = [-9.6, -4.0, -9.2, -4.8];
    let mut cuts = vec![
        flag(-9.8, -3.6, 0.7, 330.0),
        cut(boxed(hut, 5.35, FAR), falls(0.1, (1.0, 2.8), v(0.8, 0.4, -0.3))),
        cut(boxed(hut, 2.95, 5.35), falls(0.2, (0.6, 1.9), v(0.75, 0.2, -0.25))),
        cut(boxed([-9.6, -6.8, -9.2, -4.8], 0.45, 2.95), tip(0.12, 340.0)),
        cut(boxed([-6.8, -4.0, -9.2, -4.8], 0.45, 2.95), tip(0.2, 25.0)),
    ];
    let shelter = [-1.7, 8.9, -8.9, -5.2];
    cuts.extend(roofs(shelter, 2.55, 0.25, 0.5));
    cuts.extend(strips(shelter, 0.6, 2.55, 0.25, 0.5));
    cuts.push(rest(0.4));
    plan(AOC, cuts, Heap { size: 0.8, ..heap(150, 0.0, 10.0) })
}

/// The shed under its steep roof folds up, and the racks of drones beside it fall flat.
fn aoc_think_shed() -> Plan {
    let mut cuts = vec![
        flag(-7.4, 6.6, 0.6, 10.0),
        cut(boxed([0.8, 3.9, -6.5, -1.1], 0.95, FAR), tip(0.25, 185.0)),
        cut(boxed([3.9, 6.9, -6.5, -1.1], 0.95, FAR), tip(0.42, 172.0)),
        cut(boxed([2.4, 5.3, 2.4, 5.8], 0.75, FAR), falls(0.2, (0.8, 0.8), v(0.7, 0.4, -0.7))),
        cut(boxed([-1.7, 1.0, 3.1, 4.5], 0.45, FAR), tip(0.35, 12.0)),
    ];
    cuts.extend(hall([-6.6, -0.6, -6.2, 0.6], 3.15, 0.1, 0.3));
    cuts.push(rest(0.4));
    plan(AOC, cuts, heap(150, 0.0, 7.4))
}

/// The jar bursts and spills its coins; the honey-coloured hut next to it folds up.
fn aoc_crowdfunder() -> Plan {
    let mut cuts = vec![
        flag(-5.2, 4.8, 0.6, 15.0),
        cut(round(2.2, -1.2, 2.3, 4.55, FAR), falls(0.0, (2.1, 1.8), v(0.7, 0.5, -0.8))),
        // The coins, before the glass round them: they sag to a heap.
        cut(round(2.2, -1.2, 1.72, 0.65, 4.5), Go::Crush { lag: 0.2, to: 0.2 }),
        cut(boxed([-4.7, -1.7, 2.5, 3.9], 0.45, FAR), tip(0.4, 8.0)),
    ];
    cuts.extend(staves(2.2, -1.2, 2.3, 0.65, 4.55, 6, 0.0, 0.1, 0.2).into_iter().map(|c| c.thick(0.06)));
    cuts.extend(hall([-5.0, -1.2, -4.4, -0.6], 2.65, 0.3, 0.2));
    cuts.push(rest(0.3));
    plan(AOC, cuts, heap(100, 0.0, 5.6))
}

/// Two racks of four flamingos: they drop off their struts and nod forward or back.
fn racks() -> Vec<Cut> {
    let mut cuts = Vec::from(chimney(0.0, -7.6, 0.6, 3.9, 0.7, 185.0));
    cuts.push(flag(-7.9, 3.2, 0.75, 20.0));
    for (k, x) in [-6.8f32, -5.2, -3.6, -2.05, 2.05, 3.6, 5.2, 6.8].into_iter().enumerate() {
        let lag = 0.05 + 0.11 * ((k * 3) % 8) as f32;
        let to =
            [(-0.9, 0.7), (-0.3, 1.6), (0.2, -0.8), (0.9, 0.9), (-0.7, 1.3), (0.1, 0.5), (0.5, 1.7), (1.0, -0.3)][k];
        let turn = v(-0.5 + 0.2 * to.1, to.0 * 0.7, -0.9 * to.0);
        cuts.push(cut(boxed([x - 0.8, x + 0.8, -7.1, -0.6], 1.05, FAR), falls(lag, to, turn)));
    }
    cuts
}

fn aoc_pond() -> Plan {
    let mut cuts = racks();
    cuts.extend(hall([4.8, 7.6, 2.6, 6.0], 2.4, 0.3, 0.1));
    cuts.push(rest(0.3));
    plan(AOC, cuts, heap(130, 0.0, 7.8))
}

/// As the pond, but the pool splits and the parasol goes over.
fn aoc_paddling_pool() -> Plan {
    let mut cuts = racks();
    cuts.push(cut(round(5.5, 4.6, 2.3, 0.9, FAR), tip(0.35, 65.0)));
    // The ring round the water, not the water.
    let turn = |k: usize| (k as f32 * 72.0 + 15.0).to_radians();
    for (k, lag) in [0.1, 0.3, 0.05, 0.22, 0.4].into_iter().enumerate() {
        let (a, b) = (turn(k), turn(k + 1));
        let out = (a + b) / 2.0;
        let mut part = sector(-1.2, 4.4, 3.4, (a, b), 0.55, FAR);
        let normal = v(-out.sin(), 0.0, -out.cos());
        part.push(Plane { normal, at: normal.dot(v(-1.2, 0.0, 4.4)) - 1.7 });
        cuts.push(cut(part, Go::Tip { lag, toward: out, joint: None }).thick(0.08));
    }
    cuts.push(rest(0.3));
    plan(AOC, cuts, heap(110, 0.0, 7.8))
}

fn aoc_pitchfork() -> Plan {
    plan(AOC, mount(vec![boxed([-FAR, FAR, -0.95, FAR], 1.15, FAR)], 2.0, FAR), heap(40, 0.0, 2.8))
}

/// The umbrella on its pole goes over like a cut tree.
fn aoc_eavesdropper() -> Plan {
    let mut cuts = Vec::from(chimney(0.0, 0.0, 1.5, 3.2, 0.1, 140.0));
    cuts.push(rest(0.1));
    plan(AOC, cuts, heap(26, 0.0, 2.0))
}

/// He loses his hat, then his composure.
fn aoc_gnome() -> Plan {
    let cuts = vec![
        cut(round(0.0, 0.0, 0.75, 2.95, FAR), falls(0.0, (-0.9, 0.9), v(1.2, 0.3, 0.8))),
        cut(boxed([0.85, FAR, 0.2, FAR], 0.45, FAR), tip(0.1, 60.0)),
        cut(boxed([-FAR, FAR, -FAR, 0.05], 0.45, FAR), tip(0.12, 195.0)),
        cut(boxed([-FAR, FAR, 0.05, FAR], 0.45, FAR), tip(0.05, 8.0)),
        rest(0.1),
    ];
    plan(AOC, cuts, heap(26, 0.0, 1.9))
}

/// The tanks burst, the beam pitches off its frame and the frame folds, and the flare goes last.
fn derrick() -> Plan {
    let mut cuts = Vec::from(chimney(3.7, -4.3, 0.5, 3.6, 0.7, 170.0));
    cuts.push(flag(-4.3, 4.6, 0.65, 345.0));
    cuts.push(cut(boxed([-2.6, -0.5, -2.6, 3.6], 4.05, FAR), falls(0.2, (-0.7, 1.2), v(0.55, 0.2, 0.25))));
    cuts.push(cut(boxed([-2.8, -0.3, -1.1, 2.1], 0.45, 4.05), tip(0.3, 262.0)));
    cuts.extend(tank(2.85, 2.75, 1.65, 3.0, 40.0, 0.05));
    cuts.extend(tank(2.85, -0.75, 1.65, 3.0, 100.0, 0.3));
    cuts.push(rest(0.3));
    plan(TOWN, cuts, Heap { tints: Vec::new(), ..heap(80, 0.0, 5.2) })
}

/// The tanks go up one after the other, and the columns behind come down across them.
fn refinery() -> Plan {
    let mut cuts = Vec::from(chimney(3.0, -4.35, 0.75, 7.2, 0.95, 128.0));
    cuts.extend(chimney(-3.6, -4.1, 1.55, 5.5, 0.6, 208.0));
    cuts.extend(chimney(-0.9, -4.0, 1.15, 4.2, 0.85, 172.0));
    cuts.push(flag(2.0, 5.9, 0.7, 30.0));
    cuts.extend(tank(-5.1, 0.85, 1.42, 2.75, 290.0, 0.0));
    cuts.extend(tank(-5.1, 4.3, 1.45, 2.3, 250.0, 0.25));
    // The gas sphere splits along its seam.
    cuts.extend(crown(4.4, 0.25, 2.2, 1.6, 55.0, 0.35, 0.8));
    cuts.extend(roofs([1.5, 4.5, -5.7, -3.0], 3.45, 0.8, 0.1));
    cuts.extend(strips([1.5, 4.5, -5.7, -3.0], 1.1, 3.45, 0.75, 0.1));
    cuts.push(cut(boxed([-1.9, 0.4, -1.8, 4.6], 0.9, FAR), tip(0.55, 95.0)));
    cuts.extend(hall([2.5, 6.3, 3.5, 5.7], 2.35, 0.55, 0.1));
    cuts.push(rest(0.5));
    plan(TOWN, cuts, heap(170, 0.0, 7.4))
}

/// Four floors of brick: the middle block sinks into itself and the wings lean in on it.
fn hospital() -> Plan {
    let mut cuts = vec![
        cut(boxed([-1.6, 1.6, -5.0, -2.6], 8.65, FAR), falls(0.05, (0.8, 0.6), v(0.4, 0.3, -0.3))),
        flag(-3.7, 5.6, 0.8, 355.0),
        // The porch.
        cut(boxed([-3.6, 3.6, 0.65, 5.9], 4.4, FAR), roof(0.0, 4.75, v(0.25, 0.0, 0.1))),
        cut(boxed([-3.6, 3.6, 2.65, 5.9], 2.3, 4.4), roof(0.1, 2.6, v(0.2, 0.0, -0.08))),
    ];
    cuts.extend(storey([-3.3, 3.3, -5.6, -0.2], 4.4, FAR, 0.2, 0.7));
    cuts.extend(storey([-9.2, -3.3, -5.2, 0.6], 4.0, FAR, 0.5, 1.0));
    cuts.extend(storey([3.3, 9.2, -5.2, 0.6], 4.0, FAR, 0.75, 1.0));
    cuts.extend(strips([-9.2, 9.2, -5.5, 0.6], 0.6, 4.2, 0.5, 0.35));
    cuts.push(rest(0.6));
    plan(TOWN, cuts, Heap { over: 0.25, ..heap(260, 0.0, 9.0) })
}

/// The arms fold over and the frame they hang on goes down corner by corner.
fn repair_bay() -> Plan {
    let mut cuts = vec![
        cut(boxed([-4.5, -1.2, -0.95, -0.25], 0.5, FAR), tip(0.5, 262.0)),
        cut(boxed([2.0, 4.8, 1.3, 3.6], 0.5, FAR), tip(0.1, 60.0)),
        cut(boxed([-4.8, -2.0, -3.6, -1.3], 0.5, FAR), tip(0.3, 240.0)),
    ];
    cuts.extend(staves(0.0, 0.0, 5.2, 0.55, FAR, 4, 0.0, 0.15, 0.4));
    cuts.push(rest(0.3));
    plan(TOWN, cuts, heap(90, 0.0, 5.0))
}

/// The gun is thrown off, the deck falls in, and the concrete ring bursts.
fn artillery_platform() -> Plan {
    let head = vec![round(0.0, 0.0, 1.95, 2.72, FAR), boxed([-0.7, 0.7, 1.9, FAR], 2.8, FAR)];
    let mut cuts = vec![flag(-3.9, -2.4, 0.5, 250.0)];
    let mut gun = mount(head, 3.6, 1.95);
    cuts.push(gun.remove(0));
    cuts.extend(roofs([-3.2, 3.2, -3.2, 3.2], 1.9, 0.1, 0.1));
    cuts.extend(gun);
    plan(TOWN, cuts, heap(90, 0.0, 4.4))
}

/// Most of it is a painted slab: the booth folds up and the lamps go over.
fn reinforcement_pad() -> Plan {
    let mut cuts = vec![
        flag(-8.8, 3.6, 0.5, 10.0),
        cut(round(8.6, 5.6, 0.5, 0.5, FAR), tip(0.2, 60.0)),
        cut(round(-8.6, 5.6, 0.5, 0.5, FAR), tip(0.45, 320.0)),
        cut(round(8.6, -5.6, 0.45, 0.5, FAR), tip(0.35, 120.0)),
        cut(round(-8.6, -5.6, 0.45, 0.5, FAR), tip(0.6, 230.0)),
    ];
    cuts.extend(hall([-8.3, -5.9, -5.3, -3.7], 2.15, 0.05, 0.1));
    cuts.push(rest(0.3));
    plan(TOWN, cuts, heap(110, 0.0, 7.0))
}

/// Mud brick and lime.
const MUD: Stuff = Stuff {
    core: [0.46, 0.35, 0.24],
    thick: 0.3,
    pad: 0.1,
    tints: &[[0.55, 0.45, 0.32], [0.46, 0.35, 0.24], [0.34, 0.26, 0.18], [0.60, 0.54, 0.44], [0.26, 0.19, 0.12]],
};
/// Beams, boards and tiles.
const TIMBER: Stuff = Stuff {
    core: [0.40, 0.32, 0.24],
    thick: 0.2,
    pad: 0.1,
    tints: &[[0.24, 0.16, 0.10], [0.55, 0.50, 0.42], [0.36, 0.18, 0.12], [0.30, 0.21, 0.14], [0.36, 0.20, 0.14]],
};
/// Cast concrete and what hangs on it.
const CAST: Stuff = Stuff {
    core: [0.42, 0.40, 0.37],
    thick: 0.26,
    pad: 0.1,
    tints: &[[0.46, 0.44, 0.40], [0.36, 0.35, 0.33], [0.22, 0.23, 0.24], [0.54, 0.51, 0.45], [0.40, 0.32, 0.26]],
};

/// The steep roof over `ground` from `eave` up, its ridge along `X`: bay by bay its two slopes slide
/// off the walls and lie down to either side.
fn pitched(ground: [f32; 4], eave: f32, lag: f32, run: f32) -> Vec<Cut> {
    let [x0, x1, z0, z1] = ground;
    let mid = (z0 + z1) / 2.0;
    let bays = ((x1 - x0) / 4.2).round().max(1.0);
    let mut cuts = Vec::new();
    for k in 0..bays as u32 {
        let odd = |n: u32| odd(ground, 400 + k * 12 + n);
        let mut bay = boxed([x0 - 1.0, x1 + 1.0, z0 - 1.1, z1 + 1.1], eave, FAR);
        if k + 1 < bays as u32 {
            let slant = 0.45 * odd(0);
            bay = bitten(bay, v(1.0, 0.0, slant), x0 + (x1 - x0) * (k as f32 + 1.0) / bays + slant * mid);
        }
        let lag = wave(ground, lag, run, x0 + (x1 - x0) * (k as f32 + 0.5) / bays, mid);
        let slides = |s: f32, n: u32| {
            let turn = v(-s * (0.5 + 0.14 * odd(n)), 0.24 * odd(n + 1), 0.16 * odd(n + 2));
            cave(lag + 0.08 * (1.0 + odd(n + 3)), eave + 0.3, (0.6 * odd(n + 4), s * 0.8), turn)
        };
        cuts.push(cut(bitten(bay.clone(), v(0.0, 0.0, -1.0), -mid), slides(1.0, 2)));
        cuts.push(cut(bay, slides(-1.0, 7)));
    }
    cuts
}

/// A house over `ground` that comes down on its own feet: its floors, parted at the heights `levels`,
/// drop one into the other, the lowest first, and the walls of the ground floor are pushed outward.
/// Its roof, whose deck lies at `deck`, ends on top.
fn floors(ground: [f32; 4], levels: &[f32], deck: f32, lag: f32) -> Vec<Cut> {
    let mut cuts = Vec::new();
    for (k, &y0) in levels.iter().enumerate().rev() {
        let y1 = levels.get(k + 1).copied().unwrap_or(FAR);
        let k = k as f32;
        let storey = storey(ground, y0, y1, lag + 0.07 * k, 0.5 + 0.25 * k);
        cuts.extend(if y1 == FAR { on_top(storey, deck) } else { storey });
    }
    cuts.extend(strips(ground, 0.45, levels[0], lag + 0.05, 0.15));
    cuts
}

/// The `cuts` of a roof with its deck at `deck`, to lie open to the sky on all else.
fn on_top(mut cuts: Vec<Cut>, at: f32) -> Vec<Cut> {
    for c in &mut cuts {
        if let Go::Drop { deck, .. } = &mut c.go {
            *deck = Some(at);
        }
    }
    cuts
}

/// The iron sheets slide off, the walls crumble outward, and the lean-to folds.
fn shanty() -> Plan {
    let mut cuts = vec![cut(boxed([-2.4, -1.5, -1.3, 1.2], 0.3, FAR), tip(0.25, 265.0))];
    cuts.extend(storey([-1.5, 1.6, -1.4, 1.5], 2.12, FAR, 0.0, 0.6));
    cuts.extend(strips([-1.45, 1.45, -1.25, 1.25], 0.3, 2.12, 0.0, 0.1));
    cuts.push(rest(0.2));
    plan(MUD, cuts, heap(50, 0.0, 2.9))
}

/// The tiled hat breaks over the ridge, the chimney goes through it, and the walls lean out.
fn town_house() -> Plan {
    let mut cuts = vec![cut(round(1.15, -0.8, 0.5, 6.1, FAR), falls(0.0, (-0.5, 0.9), v(0.9, 0.2, 0.5)))];
    cuts.extend(floors([-2.2, 2.2, -1.85, 1.85], &[2.7, 4.75], 4.95, 0.05));
    cuts.push(rest(0.3));
    plan(TOWN, cuts, heap(80, 0.0, 4.0))
}

fn urban_block() -> Plan {
    let mut cuts = vec![cut(boxed([-3.2, -0.6, -2.8, -0.2], 7.72, FAR), falls(0.0, (0.7, 0.8), v(0.4, 0.3, -0.5)))];
    cuts.extend(floors([-3.6, 3.6, -3.2, 3.2], &[2.8, 5.2, 7.4], 7.7, 0.05));
    cuts.push(rest(0.3));
    plan(TOWN, cuts, Heap { over: 0.15, ..heap(130, 0.0, 5.8) })
}

/// The dormers go with the slopes they sit on, then the frame leans apart.
fn gabled() -> Plan {
    let r = [-3.85, 3.85, -2.3, 2.3];
    let mut cuts = vec![cut(round(2.75, -0.7, 0.45, 7.3, FAR), falls(0.1, (0.4, -1.2), v(-0.9, 0.2, 0.3)))];
    cuts.extend(pitched(r, 5.0, 0.0, 0.25));
    cuts.extend(strips(r, 0.45, 5.0, 0.15, 0.2));
    cuts.push(rest(0.35));
    plan(TIMBER, cuts, heap(120, 0.0, 5.2))
}

fn chalet() -> Plan {
    let r = [-4.3, 4.3, -2.9, 2.6];
    let mut cuts = vec![
        cut(round(-2.4, -0.8, 0.45, 5.8, FAR), falls(0.1, (-0.5, 1.4), v(1.0, 0.2, 0.3))),
        cut(boxed([-4.4, 4.4, 3.3, 4.0], 0.35, 2.1), tip(0.3, 4.0)),
    ];
    cuts.extend(pitched([-4.3, 4.3, -2.9, 2.9], 2.75, 0.0, 0.25));
    cuts.extend(strips(r, 0.45, 2.75, 0.1, 0.2));
    cuts.push(rest(0.3));
    plan(TIMBER, cuts, heap(110, 0.0, 5.6))
}

fn barn() -> Plan {
    let r = [-4.1, 4.1, -3.2, 3.2];
    let mut cuts = pitched(r, 2.25, 0.0, 0.3);
    cuts.extend(strips(r, 0.3, 2.25, 0.1, 0.25));
    cuts.push(rest(0.3));
    plan(TIMBER, cuts, heap(100, 0.0, 5.4))
}

/// The sails drop off their hub, the cap tilts, and the tower cracks open from its gallery down.
fn windmill() -> Plan {
    let mut cuts = vec![
        cut(boxed([-5.5, 5.5, 2.56, 3.6], 1.2, FAR), tip(0.0, 8.0)),
        cut(round(0.0, 0.0, 1.8, 5.92, FAR), falls(0.25, (0.6, -1.7), v(-1.0, 0.3, -0.4))),
    ];
    cuts.extend(crown(0.0, 0.0, 2.7, 3.2, 40.0, 0.35, 1.0));
    cuts.extend(staves(0.0, 0.0, 2.7, 0.45, 3.2, 4, 10.0, 0.45, 0.3));
    cuts.push(rest(0.5));
    plan(TOWN, cuts, heap(90, 0.0, 4.4))
}

/// The portico of a state's building: the pediment falls on its steps and the columns go every which
/// way.
fn portico(lag: f32) -> Vec<Cut> {
    let mut cuts = vec![cut(boxed([-3.4, 3.4, 4.25, 5.8], 5.65, FAR), falls(lag, (0.3, 0.7), v(0.7, 0.1, 0.12)))];
    for (x, late, toward) in [(-1.6, 0.1, 340.0), (1.6, 0.22, 25.0)] {
        cuts.push(cut(boxed([x - 1.7, x + 1.7, 4.5, 5.6], 1.0, 5.65), tip(lag + late, toward)));
    }
    cuts
}

fn ministry() -> Plan {
    let mut cuts = portico(0.0);
    cuts.extend(storey([-3.4, 3.4, -2.8, 2.6], 7.9, FAR, 0.1, 0.6));
    cuts.extend(hall([-7.6, 7.6, -4.2, 4.2], 7.15, 0.2, 0.35));
    cuts.push(rest(0.5));
    plan(TOWN, cuts, Heap { over: 0.2, ..heap(200, 0.0, 8.6) })
}

/// The clock tower goes forward over the portico, then the roof.
fn town_hall() -> Plan {
    let tower = |y0: f32, y1: f32| boxed([-1.55, 1.55, 0.7, 3.8], y0, y1);
    let mut cuts = vec![
        cut(tower(11.3, FAR), falls(0.1, (0.8, 4.6), v(1.4, 0.2, -0.3))),
        cut(tower(8.6, 11.3), falls(0.15, (0.4, 2.6), v(0.8, 0.3, -0.2))),
    ];
    cuts.extend(portico(0.3));
    cuts.extend(pitched([-7.6, 7.6, -4.2, 4.2], 7.2, 0.35, -0.3));
    cuts.extend(strips([-7.6, 7.6, -4.2, 4.2], 0.45, 7.2, 0.4, -0.3));
    cuts.push(rest(0.6));
    plan(TOWN, cuts, Heap { over: 0.2, ..heap(200, 0.0, 8.6) })
}

fn flats() -> Plan {
    let mut cuts = vec![cut(boxed([-1.6, 1.6, -2.0, 1.0], 8.72, FAR), falls(0.0, (0.5, 0.5), v(0.3, 0.3, 0.5)))];
    cuts.extend(floors([-5.95, 5.95, -2.7, 2.7], &[2.5, 4.55, 6.55], 8.64, 0.1));
    cuts.push(rest(0.4));
    plan(CAST, cuts, Heap { over: 0.2, ..heap(170, 0.0, 6.6) })
}

fn high_rise() -> Plan {
    let mut cuts = on_top(storey([-3.2, 3.2, -2.6, 2.6], 13.7, FAR, 0.35, 1.0), 13.66);
    cuts.extend(floors([-4.7, 4.7, -3.9, 3.9], &[2.4, 4.4, 7.95, 11.5], 13.66, 0.1));
    cuts.push(rest(0.5));
    plan(CAST, cuts, Heap { over: 0.3, ..heap(190, 0.0, 6.8) })
}

fn offices() -> Plan {
    let mut cuts = on_top(storey([-5.0, 5.0, -4.0, 4.0], 15.6, FAR, 0.4, 1.0), 15.55);
    cuts.extend(floors([-6.6, 6.6, -5.6, 5.6], &[2.8, 5.4, 8.9, 12.4], 15.55, 0.1));
    cuts.push(rest(0.5));
    let steel =
        Stuff { tints: &[[0.30, 0.33, 0.35], [0.14, 0.18, 0.20], [0.46, 0.44, 0.40], [0.22, 0.28, 0.31]], ..CAST };
    plan(steel, cuts, Heap { over: 0.3, ..heap(240, 0.0, 8.4) })
}

/// The signs come off its front before the floors go.
fn shop_house() -> Plan {
    let mut cuts = vec![
        cut(boxed([-3.5, -2.6, 2.45, 3.4], 3.3, FAR), falls(0.0, (-0.3, 1.6), v(1.2, 0.3, 0.2))),
        cut(boxed([2.6, 3.5, 2.45, 3.4], 3.3, FAR), falls(0.12, (0.5, 1.3), v(1.4, -0.2, 0.3))),
        cut(boxed([0.3, 2.7, -2.2, 0.0], 7.7, FAR), falls(0.05, (-0.6, 0.6), v(0.4, 0.2, 0.5))),
    ];
    cuts.extend(floors([-3.3, 3.3, -2.35, 2.3], &[2.95, 5.15], 7.64, 0.05));
    cuts.push(rest(0.3));
    plan(TOWN, cuts, heap(110, 0.0, 4.8))
}

fn store() -> Plan {
    let mut cuts = vec![cut(boxed([3.6, 5.0, 3.72, 4.4], 4.75, FAR), falls(0.5, (0.8, 1.6), v(1.2, 0.3, -0.3)))];
    cuts.extend(hall([-4.9, 4.9, -4.2, 3.7], 3.85, 0.0, 0.3));
    cuts.push(rest(0.4));
    plan(CAST, cuts, heap(120, 0.0, 6.0))
}

/// One roof comes down on the other, and both on the pillars.
fn temple() -> Plan {
    let mut cuts = on_top(storey([-4.0, 4.0, -2.6, 2.4], 5.2, FAR, 0.0, 0.7), 5.3);
    cuts.extend(on_top(storey([-4.6, 4.6, -3.1, 2.9], 3.35, 5.2, 0.15, 1.0), 3.5));
    cuts.extend(strips([-4.5, 4.5, -3.0, 2.8], 1.0, 3.35, 0.1, 0.25));
    // The upper step of the terrace goes under them.
    cuts.push(rest(0.3));
    plan(TIMBER, cuts, heap(150, 0.0, 6.0))
}

fn tea_house() -> Plan {
    let mut cuts = on_top(storey([-3.0, 3.0, -2.3, 2.2], 6.2, FAR, 0.0, 0.7), 6.3);
    cuts.extend(storey([-3.4, 3.4, -2.5, 2.4], 3.15, 6.2, 0.12, 0.8));
    cuts.extend(strips([-3.4, 3.4, -2.5, 2.4], 0.45, 3.15, 0.1, 0.2));
    cuts.push(rest(0.3));
    plan(TIMBER, cuts, heap(110, 0.0, 5.0))
}

/// The walk along the top breaks and the facings slide off the fill.
fn rampart() -> Plan {
    let mut cuts = roofs([-6.0, 6.0, -2.3, 2.3], 3.9, 0.0, 0.3);
    cuts.extend(strips([-6.0, 6.0, -2.6, 2.6], 0.6, 3.9, 0.05, 0.3));
    cuts.push(rest(0.4));
    plan(Stuff { thick: 0.5, ..TOWN }, cuts, Heap { over: 0.35, ..heap(170, 0.0, 6.4) })
}

fn bazaar() -> Plan {
    let mut cuts = vec![cut(boxed([0.1, 2.7, -2.1, 0.1], 7.0, FAR), falls(0.0, (-0.6, 0.7), v(0.4, 0.3, 0.4)))];
    cuts.extend(floors([-3.3, 3.3, -3.0, 3.0], &[2.65, 4.75], 6.95, 0.05));
    cuts.push(rest(0.3));
    plan(MUD, cuts, Heap { over: 0.15, ..heap(120, 0.0, 5.0) })
}

/// The low wing first, then the high one; the walls of the yard fall outward.
fn courtyard() -> Plan {
    let mut cuts = vec![
        cut(boxed([-4.4, -0.4, 3.1, 3.9], 0.3, FAR), tip(0.3, 0.0)),
        cut(boxed([-0.4, 4.4, 3.1, 3.9], 0.3, FAR), tip(0.45, 5.0)),
        cut(boxed([-4.1, -1.7, 1.1, 2.9], 1.55, FAR), Go::Slump { lag: 0.2, to: (0.2, 0.3) }),
    ];
    cuts.extend(hall([1.0, 4.2, -3.4, 1.6], 3.85, 0.2, 0.15));
    cuts.extend(hall([-4.2, 1.0, -3.4, 1.0], 2.55, 0.0, 0.2));
    cuts.push(rest(0.3));
    plan(MUD, cuts, heap(110, 0.0, 5.2))
}

fn tenement() -> Plan {
    let mut cuts = vec![cut(boxed([-3.9, -1.3, -2.1, 0.5], 11.0, FAR), falls(0.0, (0.6, 0.6), v(0.4, 0.3, -0.4)))];
    cuts.extend(floors([-5.0, 5.0, -3.0, 3.0], &[2.45, 4.5, 6.55, 8.6], 10.8, 0.1));
    cuts.push(rest(0.5));
    plan(CAST, cuts, Heap { over: 0.3, ..heap(180, 0.0, 6.4) })
}

/// The dome falls through the hall in shards, then the hall; the turrets are the last to go.
fn domed_hall() -> Plan {
    let mut cuts: Vec<Cut> = crown(0.0, -0.2, 2.8, 5.4, 15.0, 0.0, 0.5).into_iter().map(|c| c.thick(0.18)).collect();
    for (x, z, lag, toward) in
        [(-6.1, 4.0, 0.7, 320.0), (6.1, 4.0, 0.9, 40.0), (6.1, -4.4, 0.8, 140.0), (-6.1, -4.4, 1.0, 220.0)]
    {
        cuts.extend(chimney(x, z, 1.05, 3.4, lag, toward));
    }
    cuts.extend(buckling(boxed([-2.2, 2.2, 3.7, 5.1], 0.45, 5.4), 2.8, 0.5, 0.0));
    cuts.extend(hall([-6.4, 6.4, -4.6, 4.2], 4.25, 0.15, 0.3));
    cuts.push(rest(0.4));
    plan(MUD, cuts, Heap { over: 0.2, ..heap(190, 0.0, 7.6) })
}

/// It goes over like a tree and breaks at its hoop, the gallery and the little dome going ahead.
fn minaret() -> Plan {
    let mut cuts = vec![cut(round(0.0, 0.0, 1.5, 9.8, FAR), falls(0.1, (1.2, 3.8), v(1.3, 0.3, -0.4)))];
    cuts.extend(chimney(0.0, 0.0, 1.5, 5.4, 0.2, 18.0));
    cuts.push(rest(0.2));
    plan(MUD, cuts, heap(60, 0.0, 3.0))
}

fn guard_tower() -> Plan {
    let mut cuts = Vec::from(chimney(0.0, 0.0, 2.2, 4.85, 0.1, 25.0));
    cuts.push(rest(0.2));
    plan(TIMBER, cuts, heap(40, 0.0, 2.6))
}

fn warehouse() -> Plan {
    let mut cuts = vec![cut(round(-4.7, -3.3, 0.6, 4.6, FAR), tip(0.3, 240.0))];
    cuts.extend(hall([-5.7, 5.7, -4.3, 4.0], 3.85, 0.1, 0.35));
    cuts.push(rest(0.4));
    plan(TOWN, cuts, heap(150, 0.0, 6.6))
}

/// The iron shell sags bay by bay between its ends.
fn hangar() -> Plan {
    let mut cuts = roofs([-4.4, 4.4, -3.2, 3.2], 1.9, 0.0, 0.35);
    cuts.extend(strips([-4.5, 4.5, -3.25, 3.25], 0.3, 1.9, 0.05, 0.35));
    cuts.push(rest(0.4));
    plan(Stuff { thick: 0.1, ..CAST }, cuts, heap(80, 0.0, 5.2))
}

fn bunker() -> Plan {
    let mut cuts = storey([-3.1, 3.1, -2.5, 2.5], 1.25, FAR, 0.0, 0.5);
    cuts.extend(strips([-3.1, 3.1, -2.5, 2.5], 0.3, 1.25, 0.05, 0.1));
    cuts.push(rest(0.2));
    plan(Stuff { thick: 0.45, ..CAST }, cuts, Heap { over: 0.2, ..heap(80, 0.0, 4.0) })
}

fn tent() -> Plan {
    let half = |x0: f32, x1: f32, lag: f32, to: f32| {
        cut(boxed([x0, x1, -3.0, 3.0], 0.05, FAR), Go::Slump { lag, to: (to, 0.2) })
    };
    let cuts = vec![half(-FAR, 0.2, 0.0, -0.2), half(0.2, FAR, 0.2, 0.3)];
    plan(TIMBER, cuts, heap(24, 0.0, 2.8))
}

fn grass_hut() -> Plan {
    let mut cuts = crown(0.0, 0.0, 2.5, 1.7, 30.0, 0.0, 0.6);
    cuts.extend(staves(0.0, 0.0, 2.4, 0.15, 1.7, 4, 0.0, 0.1, 0.2));
    cuts.push(rest(0.1));
    let straw =
        Stuff { core: [0.40, 0.31, 0.16], thick: 0.12, tints: &[[0.44, 0.35, 0.18], [0.24, 0.17, 0.10]], ..TIMBER };
    plan(straw, cuts, heap(50, 0.0, 2.6))
}

fn outhouse() -> Plan {
    let mut cuts = vec![cut(boxed([-1.0, 1.0, -1.0, 1.0], 2.15, FAR), falls(0.0, (0.4, -0.7), v(-0.4, 0.3, 0.3)))];
    cuts.extend(walls([-0.75, 0.75, -0.68, 0.68], 0.12, 0.05, 2.15, [0.05, 0.2, 0.1, 0.15]));
    cuts.push(cut(boxed([-FAR, FAR, -FAR, FAR], 0.02, FAR), Go::Crush { lag: 0.1, to: 0.1 }));
    plan(Stuff { thick: 0.05, ..TIMBER }, cuts, heap(14, 0.0, 1.2))
}

/// The broad roof tips off its two posts over the pumps.
fn filling_station() -> Plan {
    let mut cuts = vec![cut(boxed([4.8, 5.8, 4.4, 5.1], 4.0, FAR), falls(0.4, (0.5, 1.5), v(1.3, 0.2, -0.4)))];
    cuts.extend(roofs([-5.2, 5.2, -0.7, 4.9], 3.42, 0.0, 0.25));
    for (x, toward) in [(-3.2, 320.0), (3.2, 35.0)] {
        cuts.push(cut(round(x, 2.2, 0.24, 2.0, 3.42), tip(0.15, toward)));
    }
    cuts.extend(hall([-5.0, 5.0, -4.9, -1.7], 2.95, 0.3, -0.25));
    cuts.push(rest(0.2));
    plan(CAST, cuts, heap(110, 0.0, 6.0))
}

/// A works with its tanks: they burst one after the other, and the still goes over last.
fn works() -> Plan {
    let mut cuts = Vec::from(chimney(7.2, -6.8, 0.8, 4.6, 0.7, 285.0));
    cuts.push(cut(boxed([0.4, 4.9, -6.4, -3.3], 4.6, FAR), Go::Tip { lag: 0.8, toward: 0.5, joint: Some(4.6) }));
    cuts.push(cut(boxed([0.4, 4.9, -6.4, -3.3], 2.5, 4.6), Go::Tip { lag: 0.8, toward: 0.5, joint: Some(0.5) }));
    cuts.extend(tank(-5.2, 3.8, 3.6, 3.6, 20.0, 0.0));
    cuts.extend(tank(-5.4, -4.4, 3.0, 4.4, 200.0, 0.3));
    cuts.extend(tank(5.9, 5.4, 2.6, 2.6, 80.0, 0.15));
    cuts.extend(hall([4.6, 8.6, -3.6, 1.4], 3.35, 0.4, 0.2));
    cuts.push(rest(0.4));
    plan(CAST, cuts, heap(180, 0.0, 9.0))
}
