//! What units and buildings get once their owner has bought it: a launcher on the roof, pods under the
//! wings, plates and sandbags round a house, nets over it. Each is a model of its own in the frame of
//! the one it goes on (`crate::worn`), so that one stays as it is.

use super::aircraft::slung;
use super::gla_buildings::{scrap, wood};
use super::kit::*;
use super::tanks::{turn, v};
use super::yard::*;
use super::*;
use crate::models::Readied;

/// The launcher beside the Fox's gun: a box for one long missile, a sight on it.
pub(super) fn fox_tow(c: &mut Clay) -> Finish {
    use eu::*;
    let ring = v(0.0, 2.1, -0.35);
    c.bevel = 0.03;
    c.moving(Motion::Turret(ring));
    c.paint(slate());
    c.slab(0.38, 0.5, &[(-0.62, 2.2), (-0.1, 2.2), (-0.2, 2.66), (-0.5, 2.66)]);
    c.moving(Motion::Barrel { pivot: ring, trunnion: v(0.0, 2.6, -0.35) });
    gunmetal(c).rod(v(0.36, 2.6, -0.35), v(0.72, 2.6, -0.35), 0.07, 8);
    c.paint(pale());
    c.turned(
        v(0.74, 2.62, -1.05),
        Vec3::Z,
        &[
            (0.0, 0.16),
            (0.05, 0.2),
            (0.3, 0.2),
            (0.32, 0.165),
            (1.35, 0.165),
            (1.37, 0.2),
            (1.55, 0.2),
            (1.55, 0.14),
            (1.3, 0.13),
        ],
        14,
    );
    c.tube(v(0.74, 2.62, 0.5));
    c.paint(orange()).turned(v(0.74, 2.62, 0.0), Vec3::Z, &[(0.0, 0.17), (0.09, 0.17)], 14);
    c.turned(v(0.74, 2.62, 0.2), Vec3::Z, &[(0.0, 0.1), (0.1, 0.09), (0.22, 0.02)], 10);
    c.paint(slate()).cuboid(v(0.74, 2.9, -0.35), v(0.26, 0.22, 0.5));
    glass(c).turned(v(0.74, 2.9, -0.11), Vec3::Z, &[(0.0, 0.08), (0.03, 0.07)], 10);
    finish()
}

/// Pods of small rockets under the Longbow's wings, inside its missiles.
pub(super) fn longbow_pods(c: &mut Clay) -> Finish {
    use eu::*;
    c.bevel = 0.04;
    c.both(|c| {
        let at = v(1.05, 1.02, -0.6);
        c.paint(slate());
        c.turned(at, Vec3::Z, &[(0.0, 0.2), (0.06, 0.27), (1.5, 0.27), (1.62, 0.23)], 16);
        c.paint(orange()).turned(at + Vec3::Z * 1.1, Vec3::Z, &[(0.0, 0.28), (0.1, 0.28)], 16);
        c.paint(dark());
        for k in 0..7 {
            let (s, z) = (k as f32 * TAU / 6.0).sin_cos();
            let out = if k == 6 { 0.0 } else { 0.15 };
            c.turned(at + v(s * out, z * out, 1.6), Vec3::Z, &[(0.0, 0.055), (0.04, 0.055)], 7);
        }
    });
    finish()
}

/// Two fat bombs on a rack at each flank of the transport.
pub(super) fn transport_bombs(c: &mut Clay) -> Finish {
    use apa::*;
    c.bevel = 0.05;
    c.both(|c| {
        c.paint(deep());
        c.slab(1.5, 2.5, &[(1.9, 1.66), (1.5, 1.8), (-1.9, 1.8), (-2.3, 1.66), (-1.9, 1.62), (1.5, 1.62)]);
        for z in [1.0, -1.35] {
            gunmetal(c).cuboid(v(2.24, 1.56, z), v(0.16, 0.14, 0.8));
            slung(c, v(2.24, 1.2, z - 0.95), 1.9, 0.3, red());
            c.bevel = 0.05;
            c.team().turned(v(2.24, 1.2, z - 0.1), Vec3::Z, &[(0.0, 0.31), (0.16, 0.31)], 14);
        }
    });
    finish()
}

/// The Scorpion's rocket, on a rail over the left of its turret: gone until the next is ready.
pub(super) fn scorpion_rocket(c: &mut Clay) -> Finish {
    use gla::*;
    let ring = v(0.0, 1.52, -0.1);
    let trunnion = v(-0.5, 2.5, -0.3);
    c.bevel = 0.02;
    c.moving(Motion::Turret(ring));
    c.metal(rgb(0.24, 0.18, 0.13));
    for (x, z) in [(-0.7, -0.6), (-0.3, -0.6), (-0.7, 0.1), (-0.3, 0.1)] {
        c.rod(v(x, 2.24, z), v(-0.5, 2.48, z), 0.045, 5);
    }
    c.moving(Motion::Barrel { pivot: ring, trunnion });
    c.paint(rust()).cuboid(v(-0.5, 2.5, -0.1), v(0.14, 0.1, 2.1));
    c.tube(v(-0.5, 2.74, 1.15));
    c.moving(Motion::Missile { pivot: ring, trunnion });
    missile(c, v(-0.5, 2.74, -1.15), Vec3::Z, 2.3, 0.17, green(), primer());
    finish()
}

/// Six more tubes round the six of the buggy's rack.
pub(super) fn buggy_racks(c: &mut Clay) -> Finish {
    use gla::*;
    let ring = v(0.0, 1.95, -1.3);
    c.moving(Motion::Barrel { pivot: ring, trunnion: v(0.0, 2.32, -1.3) });
    let mut tube = |x: f32, y: f32, tint: Vec3| {
        let at = v(x, y, -2.3);
        c.tube(at + Vec3::Z * 2.1);
        c.paint(tint);
        c.turned(at, Vec3::Z, &[(0.0, 0.145), (2.1, 0.145), (2.1, 0.115), (1.9, 0.11)], 10);
        c.paint(rust());
        c.turned(at + Vec3::Z * 1.75, Vec3::Z, &[(0.0, 0.1), (0.35, 0.1), (0.62, 0.01)], 8);
    };
    for s in [-1.0, 1.0] {
        tube(s * 0.66, 2.2, blue());
        tube(s * 0.66, 2.52, tan());
        tube(s * 0.17, 2.85, if s > 0.0 { green() } else { blue() });
    }
    c.metal(rgb(0.25, 0.2, 0.15));
    c.both(|c| {
        for z in [-1.95, -0.75] {
            c.cuboid(v(0.84, 2.36, z), v(0.06, 0.66, 0.1));
            c.rod(v(0.84, 2.66, z), v(0.3, 3.02, z), 0.035, 5);
            c.rod(v(0.3, 3.02, z), v(0.0, 3.02, z), 0.035, 5);
        }
    });
    finish()
}

/// Rods that come up round the cooling towers of the EU's power plant.
pub(super) fn control_rods(c: &mut Clay) -> Finish {
    use eu::*;
    c.bevel = 0.02;
    let rise = Readied { by: Vec3::NEG_Y * 2.9, ..Readied::ALL };
    for x in [-1.95, 1.95] {
        // Two collars round the tower hold them, both below the dark floor in its mouth.
        c.moving(Motion::Still);
        for y in [3.5, 4.3] {
            let ring = [(0.0, 1.0), (0.0, 1.7), (0.14, 1.7), (0.14, 1.0)];
            c.paint(dark()).turned(v(x, y, -1.95), Vec3::Y, &ring, 24);
        }
        for k in 0..6 {
            let (s, z) = ((k as f32 + 0.5) * TAU / 6.0).sin_cos();
            let foot = v(x + s * 1.66, 3.4, -1.95 + z * 1.66);
            c.moving(Motion::Still);
            c.paint(slate()).turned(foot, Vec3::Y, &[(0.0, 0.0), (0.0, 0.2), (1.7, 0.2), (1.8, 0.14)], 8);
            c.moving(Motion::Arms(rise));
            c.metal(rgb(0.55, 0.56, 0.58)).turned(foot + Vec3::Y * 1.6, Vec3::Y, &[(0.0, 0.1), (2.4, 0.1)], 8);
            c.glow().turned(foot + Vec3::Y * 4.0, Vec3::Y, &[(0.0, 0.13), (0.34, 0.13), (0.42, 0.06)], 8);
        }
    }
    done(finish())
}

/// Ears for the network center: a dish on a mast at the back for the first hack, a big one at the
/// front for the second.
pub(super) fn satellite_1(c: &mut Clay) -> Finish {
    use apa::*;
    c.bevel = 0.04;
    lattice(c, v(5.5, 3.2, -5.9), 1.0, 0.6, 3.2, 4);
    dish(c, v(5.5, 6.4, -5.9), 1.25, bone(), 0.6);
    done(finish())
}

pub(super) fn satellite_2(c: &mut Clay) -> Finish {
    use apa::*;
    c.bevel = 0.05;
    for x in [-6.5, 6.5] {
        c.paint(deep()).turned(v(x, G, 6.5), Vec3::Y, &[(0.0, 1.0), (0.3, 0.95), (0.35, 0.6), (2.3, 0.45)], 8);
        c.paint(red()).turned(v(x, G + 1.0, 6.5), Vec3::Y, &[(0.0, 0.6), (0.2, 0.58)], 8);
        dish(c, v(x, G + 2.3, 6.5), 1.45, steel(), if x < 0.0 { -0.4 } else { 0.5 });
    }
    done(finish())
}

/// Sheets of iron stood against wall `side` of the block `r`, which is `h` high and leans in by `lean`,
/// a post between every two; none before the doors from `gap.0` to `gap.1` along it. Sandbags on top.
fn armour(c: &mut Clay, r: [f32; 4], h: f32, lean: f32, side: usize, gap: (f32, f32), seed: u32) {
    wall(c, r, side, |c, len| {
        let n = (len / 1.55).round().max(1.0) as u32;
        let w = len / n as f32;
        let back = -(lean / h).atan();
        for k in 0..n {
            let x = (k as f32 + 0.5) * w - len / 2.0;
            if x + w * 0.4 > gap.0 && x - w * 0.4 < gap.1 {
                continue;
            }
            let high = h * (0.56 + 0.2 * scatter(seed + k));
            let tint = scrap(seed + k * 3 + 1);
            c.set(v(x, G, 0.16), turn(0.0, back, 0.06 * (scatter(seed + k + 9) - 0.5)), |c| {
                c.paint(tint).cuboid(v(0.0, high / 2.0, 0.0), v(w * 0.93, high, 0.1));
                c.paint(tint * 0.75);
                for y in [0.22, 0.78] {
                    c.cuboid(v(0.0, high * y, 0.08), v(w * 0.93, 0.16, 0.08));
                }
                c.metal(rgb(0.3, 0.24, 0.18));
                for (a, b) in [(-0.4, 0.22), (0.4, 0.22), (-0.4, 0.78), (0.4, 0.78)] {
                    c.cuboid(v(a * w, high * b, 0.13), v(0.1, 0.1, 0.05));
                }
            });
            // A strut against the wall.
            c.matte(wood() * 0.9);
            c.rod(v(x - w / 2.0, G, 1.0), v(x - w / 2.0, h * 0.72, 0.1 - lean * 0.72), 0.11, 5);
        }
        let n = ((len - 1.0) / 0.36) as u32;
        c.set(v(-(n as f32 - 1.0) * 0.18, h + 0.02, -lean - 0.28), FLAT, |c| bags(c, Vec3::ZERO, n, seed + 40));
    });
}

/// Two bag walls deep as a man's chest along +X from `at`.
fn breastwork(c: &mut Clay, at: Vec3, yaw: f32, n: u32, seed: u32) {
    c.set(at, turn(yaw, 0.0, 0.0), |c| {
        bags(c, Vec3::ZERO, n, seed);
        bags(c, v(0.18, 0.36, 0.02), n - 1, seed + 17);
    });
}

const NO_DOOR: (f32, f32) = (1.0, -1.0);

pub(super) fn fort_command(c: &mut Clay) -> Finish {
    let keep = [-6.8, 5.4, -7.6, 1.8];
    armour(c, keep, 4.9, 0.45, 0, (-1.3, 2.5), 3);
    for side in 1..4 {
        armour(c, keep, 4.9, 0.45, side, NO_DOOR, 20 * side as u32);
    }
    breastwork(c, v(-5.9, G, 3.2), 0.0, 8, 700);
    breastwork(c, v(2.6, G, 3.2), 0.0, 8, 730);
    done(gla::finish())
}

pub(super) fn fort_stash(c: &mut Clay) -> Finish {
    let shed = [-4.9, 1.4, -5.0, -1.2];
    armour(c, shed, 3.3, 0.25, 0, (-2.6, 0.0), 103);
    for side in 1..4 {
        armour(c, shed, 3.3, 0.25, side, NO_DOOR, 103 + 20 * side as u32);
    }
    breastwork(c, v(1.9, G, 5.3), 0.1, 7, 760);
    breastwork(c, v(-5.2, G, 1.4), PI / 2.0, 6, 780);
    done(gla::finish())
}

pub(super) fn fort_barracks(c: &mut Clay) -> Finish {
    let hut = [2.7, 6.1, 0.9, 4.0];
    armour(c, hut, 2.9, 0.22, 0, (-1.1, 0.2), 203);
    armour(c, hut, 2.9, 0.22, 1, NO_DOOR, 223);
    armour(c, hut, 2.9, 0.22, 2, NO_DOOR, 243);
    // Bags round the tents.
    breastwork(c, v(-5.4, G, -6.7), 0.0, 19, 800);
    breastwork(c, v(-5.6, G, -1.9), PI / 2.0, 12, 830);
    breastwork(c, v(2.0, G, -1.9), PI / 2.0, 12, 850);
    breastwork(c, v(-2.6, G, 6.2), 0.0, 9, 870);
    done(gla::finish())
}

pub(super) fn fort_factory(c: &mut Clay) -> Finish {
    let back = [-7.0, 6.8, -7.2, -3.6];
    for side in 1..4 {
        armour(c, back, 4.5, 0.3, side, NO_DOOR, 303 + 20 * side as u32);
    }
    // The open sides of the shed are walled with what there is, up to its doors.
    armour(c, [-6.9, -4.7, -3.0, 2.9], 4.6, 0.0, 3, NO_DOOR, 383);
    breastwork(c, v(-7.4, G, 4.2), 0.0, 7, 900);
    breastwork(c, v(3.2, G, 7.2), 0.0, 9, 920);
    done(gla::finish())
}

pub(super) fn fort_lab(c: &mut Clay) -> Finish {
    let base = [-7.0, 7.0, -7.0, 2.6];
    armour(c, base, 4.3, 0.35, 0, (-3.3, 3.3), 403);
    for side in 1..4 {
        armour(c, base, 4.3, 0.35, side, NO_DOOR, 403 + 20 * side as u32);
    }
    breastwork(c, v(-7.0, G, 7.4), 0.0, 10, 940);
    breastwork(c, v(3.6, G, 7.4), 0.0, 10, 960);
    done(gla::finish())
}

pub(super) fn fort_market(c: &mut Clay) -> Finish {
    let shop = [-4.8, 0.6, -4.9, -1.9];
    armour(c, shop, 3.8, 0.2, 0, (-2.6, 2.1), 503);
    for side in 1..4 {
        armour(c, shop, 3.8, 0.2, side, NO_DOOR, 503 + 20 * side as u32);
    }
    breastwork(c, v(-4.6, G, 5.0), 0.0, 9, 980);
    breastwork(c, v(1.6, G, 5.0), 0.0, 9, 990);
    done(gla::finish())
}

/// A camouflage net with corners `p` in order round it, which hangs through by `sag`: cords with rags
/// of cloth tied in, more than half of it; posts from the corners down to the heights `feet`.
fn net(c: &mut Clay, p: [Vec3; 4], sag: f32, feet: [f32; 4], seed: u32) {
    let at = |a: f32, b: f32| {
        let (lo, hi) = (p[0].lerp(p[1], a), p[3].lerp(p[2], a));
        let hang = (a * PI).sin() * (b * PI).sin();
        lo.lerp(hi, b) - Vec3::Y * sag * hang
    };
    c.matte(wood());
    for (p, foot) in p.into_iter().zip(feet) {
        if p.y - foot > 0.1 {
            c.rod(p.with_y(foot), p + Vec3::Y * 0.15, 0.07, 5);
        }
    }
    // From far off a few larger rags are all one sees of it.
    let rag = if c.far { 1.6 } else { 0.95 };
    let along = |q: Vec3| (p[0].distance(q) / rag).ceil().max(2.0) as usize;
    let (n, m) = (along(p[1]), along(p[3]));
    let (a, b) = (1.0 / n as f32, 1.0 / m as f32);
    c.matte(rgb(0.16, 0.15, 0.10));
    if !c.far {
        for k in 0..=n {
            let line = |j: usize| at(k as f32 * a, j as f32 / 4.0);
            c.wire(&[line(0), line(1), line(2), line(3), line(4)], 0.025, 3);
        }
        for k in 0..=m {
            let line = |j: usize| at(j as f32 / 4.0, k as f32 * b);
            c.wire(&[line(0), line(1), line(2), line(3), line(4)], 0.025, 3);
        }
    }
    let shades = [rgb(0.25, 0.28, 0.13), rgb(0.42, 0.34, 0.20), rgb(0.19, 0.22, 0.11), rgb(0.32, 0.25, 0.14)];
    for (k, j) in (0..n).flat_map(|k| (0..m).map(move |j| (k, j))) {
        let s = seed + (k * 31 + j * 7) as u32;
        if scatter(s) > 0.72 {
            continue;
        }
        let j4 = |i: u32| 0.3 * (scatter(s + 50 + i) - 0.5);
        let (x, z) = (k as f32, j as f32);
        let corner = |dx: f32, dz: f32, i: u32| {
            at(((x + dx + j4(i)) * a).clamp(0.0, 1.0), ((z + dz + j4(i + 4)) * b).clamp(0.0, 1.0)) + Vec3::Y * 0.03
        };
        c.matte(shades[(scatter(s + 3) * 3.99) as usize]);
        sheet(c, [corner(0.0, 0.0, 0), corner(1.0, 0.0, 1), corner(1.0, 1.0, 2), corner(0.0, 1.0, 3)], 0.03);
    }
}

/// A net from the top of wall `side` of the block `r`, `h` high, down to posts `low` high `out` from it.
fn lean_to(c: &mut Clay, r: [f32; 4], h: f32, side: usize, (out, low): (f32, f32), seed: u32) {
    wall(c, r, side, |c, len| {
        let x = len / 2.0 - 0.2;
        let p = [v(-x, h, -0.3), v(x, h, -0.3), v(x, low, out), v(-x, low, out)];
        net(c, p, 0.3, [h, h, 0.1, 0.1], seed);
    });
}

/// A net over the rectangle `r` at the height `y`, on posts from `foot` up.
fn over(c: &mut Clay, r: [f32; 4], y: f32, foot: f32, seed: u32) {
    let [x0, x1, z0, z1] = r;
    net(c, [v(x0, y, z0), v(x1, y + 0.3, z0), v(x1, y, z1), v(x0, y - 0.3, z1)], 0.4, [foot; 4], seed);
}

pub(super) fn nets_command(c: &mut Clay) -> Finish {
    let keep = [-6.8, 5.4, -7.6, 1.8];
    lean_to(c, keep, 5.2, 0, (2.9, 3.0), 1000);
    lean_to(c, keep, 5.2, 1, (2.3, 2.2), 1100);
    lean_to(c, keep, 5.2, 3, (1.9, 2.4), 1200);
    over(c, [-6.4, -1.2, -2.0, 1.3], 6.9, 4.9, 1300);
    done(gla::finish())
}

pub(super) fn nets_stash(c: &mut Clay) -> Finish {
    over(c, [-5.3, 1.8, -5.3, -0.9], 4.5, 3.0, 1400);
    lean_to(c, [-5.1, 1.6, -5.0, -1.1], 4.3, 0, (3.2, 2.9), 1500);
    done(gla::finish())
}

pub(super) fn nets_barracks(c: &mut Clay) -> Finish {
    over(c, [-5.7, 2.0, -6.7, -1.5], 4.5, G, 1600);
    over(c, [2.4, 6.4, 0.6, 4.3], 4.6, 2.9, 1700);
    done(gla::finish())
}

pub(super) fn nets_factory(c: &mut Clay) -> Finish {
    net(c, [v(-7.2, 6.2, -1.0), v(4.9, 6.3, -1.0), v(4.9, 5.1, 3.8), v(-7.2, 5.0, 3.8)], 0.25, [5.6, 5.6, G, G], 1800);
    net(
        c,
        [v(-7.2, 4.9, -7.3), v(4.0, 5.0, -7.3), v(4.9, 6.3, -1.0), v(-7.2, 6.2, -1.0)],
        0.4,
        [4.4, 4.4, 5.6, 5.6],
        1900,
    );
    done(gla::finish())
}

pub(super) fn nets_lab(c: &mut Clay) -> Finish {
    let base = [-5.4, 5.4, -7.0, 2.6];
    lean_to(c, base, 5.0, 0, (3.5, 4.5), 2000);
    lean_to(c, [-7.0, 7.0, -5.2, 1.0], 4.8, 1, (1.4, 2.4), 2100);
    lean_to(c, [-7.0, 7.0, -5.2, 1.0], 4.8, 3, (1.4, 2.4), 2200);
    done(gla::finish())
}

pub(super) fn nets_market(c: &mut Clay) -> Finish {
    over(c, [-4.9, 4.9, -1.7, 4.6], 4.0, G, 2300);
    done(gla::finish())
}

pub(super) fn nets_scud(c: &mut Clay) -> Finish {
    let rack = [-6.3, 4.0, -6.9, 2.9];
    lean_to(c, rack, 5.4, 1, (3.6, 2.6), 2400);
    lean_to(c, rack, 5.4, 3, (2.6, 2.6), 2500);
    lean_to(c, rack, 5.4, 2, (2.2, 2.6), 2600);
    done(gla::finish())
}

pub(super) fn nets_tunnel(c: &mut Clay) -> Finish {
    let p = [v(-3.1, 2.6, -3.2), v(3.1, 2.7, -3.2), v(2.2, 3.7, -2.3), v(-2.2, 3.7, -2.3)];
    net(c, p, 0.15, [G; 4], 2700);
    for s in [-1.0f32, 1.0] {
        let p = [v(s * 3.4, 1.9, -2.6), v(s * 3.4, 1.8, 2.3), v(s * 1.9, 3.4, 0.0), v(s * 2.1, 3.6, -2.2)];
        net(c, p, 0.15, [G, G, 1.2, 1.2], 2750 + (s * 20.0) as i32 as u32 % 97);
    }
    done(gla::finish())
}

pub(super) fn nets_site(c: &mut Clay) -> Finish {
    for k in 0..3 {
        let turned = turn(k as f32 * TAU / 3.0 + PI / 3.0, 0.0, 0.0);
        let p = [v(-2.4, 2.2, 4.9), v(2.4, 2.3, 4.9), v(1.5, 3.9, 2.6), v(-1.5, 3.8, 2.6)];
        net(c, p.map(|p| turned * p), 0.2, [G; 4], 2800 + k * 90);
    }
    done(gla::finish())
}
