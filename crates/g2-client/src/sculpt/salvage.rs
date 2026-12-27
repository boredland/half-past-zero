//! What the GLA makes of wrecks: its vehicles with the guns and plates they got out of salvage
//! crates, the crates themselves, and the hole a destroyed building of theirs leaves.
//!
//! Each vehicle here is the plain one and what was added to it, so the two can't drift apart; only
//! the technical has another gun altogether.

use super::gla_buildings::{ground, wood};
use super::gla_vehicles as gla;
use super::kit::gla::*;
use super::kit::*;
use super::tanks::{turn, v};
use super::yard::*;
use super::*;

const FRONT: Vec3 = Vec3::Z;

/// A finned rocket lying along z, its nose `long` ahead of `at`.
fn rocket(c: &mut Clay, at: Vec3, r: f32, long: f32, tint: Vec3) {
    c.paint(tint);
    c.turned(at, FRONT, &[(0.0, r * 0.7), (0.08, r), (long * 0.72, r), (long, 0.02)], 10);
    c.paint(primer());
    c.turned(at + FRONT * long * 0.62, FRONT, &[(0.0, r * 1.08), (0.12, r * 1.08)], 10);
    for k in 0..4 {
        c.set(at, Quat::from_rotation_z(PI / 4.0 + k as f32 * PI / 2.0), |c| {
            c.slab(-0.015, 0.015, &[(0.0, r), (0.45, r), (0.05, r * 2.3), (0.0, r * 2.3)]);
        });
    }
}

/// A cannon off a wreck in the bed, behind a tall shield.
pub(super) fn technical_1(c: &mut Clay) -> Finish {
    gla::technical_with(c, |c, post| {
        let trunnion = v(0.0, 1.9, -1.4);
        c.paint(primer());
        for s in [-1.0, 1.0] {
            c.set(v(s * 0.52, 1.95, -0.95), turn(s * 0.24, -0.14, 0.03 * s), |c| {
                c.cuboid(Vec3::ZERO, v(0.78, 1.0, 0.06))
            });
        }
        c.metal(rgb(0.2, 0.16, 0.12));
        c.both(|c| c.slab(0.2, 0.3, &[(-1.9, 1.35), (-1.0, 1.35), (-1.1, 2.0), (-1.6, 2.0)]));
        c.moving(Motion::Barrel { pivot: post, trunnion });
        c.paint(rust()).cuboid(v(0.0, 1.9, -1.75), v(0.36, 0.38, 0.8));
        c.paint(sand() * 0.85);
        c.turned(v(0.0, 1.9, -1.4), FRONT, &[(0.0, 0.2), (0.5, 0.18), (0.52, 0.11), (2.6, 0.095)], 14);
        c.metal(rgb(0.19, 0.17, 0.15));
        c.turned(
            v(0.0, 1.9, 1.1),
            FRONT,
            &[(0.0, 0.1), (0.03, 0.17), (0.16, 0.17), (0.18, 0.11), (0.24, 0.17), (0.4, 0.17), (0.4, 0.07)],
            12,
        );
        c.matte(sack()).turned(v(0.0, 1.9, -0.3), FRONT, &[(0.0, 0.13), (0.1, 0.16), (0.4, 0.14), (0.5, 0.11)], 10);
    })
}

/// Two rows of rockets on a frame.
pub(super) fn technical_2(c: &mut Clay) -> Finish {
    gla::technical_with(c, |c, post| {
        c.metal(rgb(0.24, 0.18, 0.13));
        c.both(|c| c.slab(0.5, 0.6, &[(-1.9, 1.3), (-1.0, 1.3), (-1.25, 2.1), (-1.65, 2.1)]));
        c.paint(rust()).cuboid(v(0.0, 1.35, -1.45), v(1.2, 0.12, 0.9));
        let trunnion = v(0.0, 2.1, -1.45);
        c.moving(Motion::Barrel { pivot: post, trunnion });
        for row in 0..2 {
            for col in 0..3 {
                let at = v((col as f32 - 1.0) * 0.36, 2.0 + row as f32 * 0.38, -2.35);
                c.paint([green(), tan(), blue(), sand(), green(), rust()][row * 3 + col]);
                c.turned(at, FRONT, &[(0.0, 0.17), (2.0, 0.17), (2.0, 0.135), (1.75, 0.13)], 10);
                c.paint(primer());
                c.turned(at + FRONT * 1.65, FRONT, &[(0.0, 0.11), (0.45, 0.11), (0.78, 0.01)], 8);
            }
        }
        c.metal(rgb(0.25, 0.2, 0.15));
        for z in [-2.05, -0.75] {
            c.cuboid(v(0.0, 2.19, z), v(1.2, 0.86, 0.08));
        }
        c.team().cuboid(v(0.0, 2.64, -1.4), v(0.9, 0.05, 0.6));
    })
}

/// The Scorpion's longer, thicker gun over its own.
fn scorpion_gun(c: &mut Clay) {
    let z = -0.1;
    c.paint(primer());
    c.turned(v(0.0, 1.95, z + 1.2), FRONT, &[(0.0, 0.25), (0.45, 0.25), (0.5, 0.17), (3.4, 0.15)], 14);
    c.metal(rgb(0.4, 0.33, 0.25));
    for k in 0..3 {
        c.turned(v(0.0, 1.95, z + 1.9 + k as f32 * 0.55), FRONT, &[(0.0, 0.2), (0.1, 0.2)], 12);
    }
    c.metal(rgb(0.19, 0.17, 0.15));
    c.turned(
        v(0.0, 1.95, z + 4.5),
        FRONT,
        &[(0.0, 0.15), (0.03, 0.25), (0.2, 0.25), (0.22, 0.16), (0.32, 0.16), (0.34, 0.25), (0.55, 0.24), (0.55, 0.1)],
        14,
    );
    c.paint(blue());
    c.set(v(0.0, 2.24, z + 1.3), turn(0.0, 0.0, 0.04), |c| c.cuboid(Vec3::ZERO, v(0.6, 0.06, 0.7)));
}

pub(super) fn scorpion_1(c: &mut Clay) -> Finish {
    let f = tanks::scorpion(c);
    scorpion_gun(c);
    f
}

/// And two rockets on rails beside the turret.
pub(super) fn scorpion_2(c: &mut Clay) -> Finish {
    let f = tanks::scorpion(c);
    scorpion_gun(c);
    let z = -0.1;
    c.both(|c| {
        c.metal(rgb(0.24, 0.18, 0.13));
        c.cuboid(v(1.38, 2.06, z + 0.15), v(0.12, 0.12, 1.7));
        c.rod(v(0.9, 1.95, z + 0.1), v(1.4, 2.05, z + 0.1), 0.06, 6);
        rocket(c, v(1.38, 2.28, z - 0.8), 0.15, 2.1, green());
    });
    f
}

/// The shrapnel tank with a longer gun and a second drum to feed it.
fn shrapnel_gun(c: &mut Clay) {
    let z = -0.2;
    c.paint(primer());
    c.turned(v(0.0, 2.02, z + 1.4), FRONT, &[(0.0, 0.42), (0.3, 0.42), (0.36, 0.3), (1.1, 0.29)], 16);
    c.metal(rgb(0.24, 0.18, 0.13));
    c.turned(
        v(0.0, 2.02, z + 3.3),
        FRONT,
        &[(0.0, 0.3), (0.5, 0.27), (0.9, 0.42), (1.15, 0.46), (1.15, 0.36), (0.8, 0.2)],
        16,
    );
    c.metal(rgb(0.27, 0.2, 0.15));
    c.turned(v(-0.42, 2.44, z + 0.5), FRONT, &[(0.0, 0.26), (0.05, 0.32), (0.6, 0.32), (0.65, 0.26)], 10);
}

pub(super) fn shrapnel_1(c: &mut Clay) -> Finish {
    let f = gla::shrapnel_tank(c);
    shrapnel_gun(c);
    f
}

/// Two more barrels beside it.
pub(super) fn shrapnel_2(c: &mut Clay) -> Finish {
    let f = gla::shrapnel_tank(c);
    shrapnel_gun(c);
    let z = -0.2;
    c.both(|c| {
        c.paint(rust());
        c.cuboid(v(0.55, 2.06, z + 1.25), v(0.4, 0.42, 0.9));
        c.metal(rgb(0.21, 0.17, 0.13));
        c.turned(
            v(0.58, 2.08, z + 1.6),
            FRONT,
            &[(0.0, 0.16), (1.7, 0.14), (1.95, 0.23), (2.15, 0.25), (2.15, 0.17), (1.9, 0.1)],
            12,
        );
    });
    f
}

/// Barrels of a gun truck, a pair a row at height `y` and `x` off the middle.
fn barrels(c: &mut Clay, x: f32, y: f32) {
    c.both(|c| {
        c.metal(rgb(0.13, 0.13, 0.14));
        c.cuboid(v(x, y, -1.35), v(0.17, 0.2, 1.0));
        c.turned(v(x, y, -0.9), FRONT, &[(0.0, 0.085), (0.75, 0.08), (0.77, 0.05), (2.25, 0.045), (2.4, 0.09)], 8);
    });
}

/// Heavier barrels in jackets, another pair over them.
pub(super) fn gun_truck_1(c: &mut Clay) -> Finish {
    let f = gla::gun_truck(c);
    barrels(c, 0.22, 2.54);
    c.both(|c| {
        c.paint(primer()).cuboid(v(0.66, 2.05, -1.35), v(0.2, 0.56, 0.6));
        c.metal(rgb(0.36, 0.29, 0.21));
        for y in [1.86, 2.2, 2.54] {
            c.turned(v(0.22, y, -0.1), FRONT, &[(0.0, 0.1), (0.7, 0.1)], 8);
        }
    });
    f
}

/// Ten in all, and a chute from a bin of belts.
pub(super) fn gun_truck_2(c: &mut Clay) -> Finish {
    let f = gun_truck_1(c);
    barrels(c, 0.62, 2.0);
    barrels(c, 0.62, 2.36);
    c.paint(tan()).cuboid(v(0.0, 2.45, -2.1), v(1.1, 0.7, 0.55));
    c.matte(rgb(0.45, 0.35, 0.14));
    c.both(|c| c.wire(&[v(0.35, 2.8, -2.0), v(0.5, 2.95, -1.7), v(0.6, 2.6, -1.3)], 0.07, 6));
    f
}

fn toxin() -> Vec3 {
    rgb(0.38, 0.62, 0.12)
}

/// Another nozzle and a pressure bottle for it.
fn nozzle(c: &mut Clay, x: f32) {
    let at = v(x, 2.72, 0.35);
    c.metal(rgb(0.24, 0.2, 0.16));
    c.turned(
        at,
        FRONT,
        &[(0.0, 0.12), (0.4, 0.12), (0.42, 0.07), (1.35, 0.07), (1.4, 0.15), (1.8, 0.24), (1.8, 0.19), (1.45, 0.07)],
        10,
    );
    c.paint(toxin()).turned(at + FRONT * 1.68, FRONT, &[(0.0, 0.14), (0.02, 0.0)], 8);
    c.turned(at - FRONT * 0.75, FRONT, &[(0.0, 0.05), (0.08, 0.17), (0.6, 0.17), (0.68, 0.05)], 10);
}

pub(super) fn chemist_1(c: &mut Clay) -> Finish {
    let f = gla::chemist(c);
    nozzle(c, 0.42);
    c.moving(Motion::Still);
    c.paint(toxin()).turned(v(0.45, 2.75, -1.9), FRONT, &[(0.0, 0.1), (0.08, 0.2), (1.1, 0.2), (1.2, 0.1)], 10);
    f
}

pub(super) fn chemist_2(c: &mut Clay) -> Finish {
    let f = gla::chemist(c);
    nozzle(c, 0.42);
    nozzle(c, -0.42);
    c.moving(Motion::Still);
    c.both(|c| {
        c.paint(toxin()).turned(v(0.45, 2.75, -1.9), FRONT, &[(0.0, 0.1), (0.08, 0.2), (1.1, 0.2), (1.2, 0.1)], 10);
        c.metal(rgb(0.3, 0.22, 0.14));
        for z in [-1.7, -0.95] {
            c.turned(v(0.45, 2.75, z), FRONT, &[(0.0, 0.23), (0.07, 0.23)], 10);
        }
    });
    f
}

/// Boosters strapped to the missile: it goes farther.
fn boosters(c: &mut Clay) {
    for s in [-1.0, 1.0] {
        rocket(c, v(0.15 + s * 0.48, 2.42, -2.1), 0.14, 2.9, if s > 0.0 { green() } else { sand() });
    }
    c.metal(rgb(0.3, 0.24, 0.17));
    for z in [-1.5, 0.1] {
        c.cuboid(v(0.15, 2.42, z), v(1.2, 0.08, 0.1));
    }
}

pub(super) fn artillery_1(c: &mut Clay) -> Finish {
    let f = gla::artillery(c);
    boosters(c);
    f
}

/// And a bigger head on it.
pub(super) fn artillery_2(c: &mut Clay) -> Finish {
    let f = gla::artillery(c);
    boosters(c);
    c.paint(primer());
    c.turned(
        v(0.15, 2.49, 1.0),
        FRONT,
        &[(0.0, 0.35), (0.35, 0.52), (1.1, 0.52), (1.5, 0.4), (1.95, 0.16), (2.1, 0.0)],
        18,
    );
    c.metal(rgb(0.42, 0.34, 0.26));
    for z in [0.35, 0.95] {
        c.turned(v(0.15, 2.49, 1.0 + z), FRONT, &[(0.0, 0.54), (0.09, 0.54)], 18);
    }
    f
}

/// Sheets of steel along a bus from `y0` to `y1`, `n` a side, no two alike.
fn plates(c: &mut Clay, (y0, y1): (f32, f32), n: usize, seed: u32, soot: f32) {
    let w = 6.2 / n as f32;
    for s in [-1.0, 1.0] {
        for k in 0..n {
            let own = seed + k as u32 * 7 + if s > 0.0 { 50 } else { 0 };
            let tint = [rust(), blue(), green(), primer(), tan(), sand()][(scatter(own) * 5.99) as usize];
            let z = -3.0 + w * (k as f32 + 0.5);
            c.set(v(s * 1.36, (y0 + y1) / 2.0, z), turn(s * PI / 2.0, 0.0, 0.05 * (scatter(own ^ 3) - 0.5)), |c| {
                c.paint(tint * soot).cuboid(Vec3::ZERO, v(w - 0.06, y1 - y0, 0.09));
                c.metal(rgb(0.36, 0.3, 0.24) * soot);
                for (a, b) in [(-0.42, -0.36), (0.42, -0.36), (-0.42, 0.36), (0.42, 0.36)] {
                    c.cuboid(v(a * w, b * (y1 - y0), 0.06), v(0.09, 0.09, 0.05));
                }
            });
        }
    }
}

pub(super) fn bus_1(c: &mut Clay) -> Finish {
    let f = gla::battle_bus(c);
    plates(c, (0.35, 1.2), 5, 500, 1.0);
    f
}

/// Another row over the windows, and one across the screen.
pub(super) fn bus_2(c: &mut Clay) -> Finish {
    let f = gla::battle_bus(c);
    plates(c, (0.35, 1.2), 5, 500, 1.0);
    plates(c, (1.98, 2.62), 4, 540, 1.0);
    c.paint(rust() * 0.9);
    c.set(v(0.0, 2.05, 3.72), turn(0.0, -0.12, 0.02), |c| {
        for y in [-0.2, 0.22] {
            c.cuboid(v(0.0, y, 0.0), v(1.9, 0.26, 0.08));
        }
    });
    f
}

/// As the wreck lies.
fn tilted(c: &mut Clay, f: impl FnOnce(&mut Clay)) {
    c.within(Affine3A::from_rotation_translation(turn(0.0, 0.035, 0.07), v(0.0, -0.42, 0.0)), f);
}

pub(super) fn wreck_1(c: &mut Clay) -> Finish {
    let f = gla::bus_wreck(c);
    tilted(c, |c| plates(c, (0.5, 1.3), 5, 500, 0.4));
    f
}

pub(super) fn wreck_2(c: &mut Clay) -> Finish {
    let f = gla::bus_wreck(c);
    tilted(c, |c| {
        plates(c, (0.5, 1.3), 5, 500, 0.4);
        plates(c, (1.5, 2.1), 4, 540, 0.4);
    });
    f
}

/// A crate of whatever could be got out of a wreck: a gun, plates, a wheel, tied down.
pub(super) fn crate_of_parts(c: &mut Clay) -> Finish {
    c.bevel = 0.03;
    c.matte(wood());
    for s in [-1.0, 1.0] {
        c.cuboid(v(0.0, 0.12, s * 0.75), v(2.3, 0.14, 0.24));
    }
    for k in 0..7 {
        c.matte(wood() * (1.1 + 0.5 * scatter(k + 800)));
        c.cuboid(v(-0.96 + k as f32 * 0.32, 0.23, 0.0), v(0.29, 0.08, 1.9));
    }
    for s in [-1.0, 1.0] {
        for y in 0..3 {
            c.matte(wood() * (1.0 + 0.6 * scatter(820 + y * 3 + (s > 0.0) as u32)));
            c.cuboid(v(0.0, 0.42 + y as f32 * 0.27, s * 0.92), v(2.2, 0.23, 0.07));
            c.cuboid(v(s * 1.08, 0.42 + y as f32 * 0.27, 0.0), v(0.07, 0.23, 1.8));
        }
        for z in [-0.9, 0.9] {
            c.matte(wood() * 0.8).cuboid(v(s * 1.06, 0.65, z), v(0.16, 0.95, 0.16));
        }
    }
    // What is in it stands out over the edge.
    gunmetal(c).turned(
        v(-0.75, 0.75, -0.5),
        v(0.75, 0.42, 0.55),
        &[(0.0, 0.16), (0.7, 0.15), (0.72, 0.09), (1.9, 0.08), (1.95, 0.15), (2.15, 0.15), (2.15, 0.06)],
        10,
    );
    c.paint(blue()).set(v(0.35, 1.0, -0.45), turn(0.3, 0.9, 0.2), |c| c.cuboid(Vec3::ZERO, v(1.0, 0.06, 0.8)));
    c.paint(primer()).set(v(-0.45, 1.0, 0.4), turn(-0.4, -0.7, 0.1), |c| c.cuboid(Vec3::ZERO, v(0.8, 0.06, 0.8)));
    c.matte(rgb(0.10, 0.095, 0.09));
    let tyre = [(0.0, 0.3), (0.04, 0.42), (0.2, 0.42), (0.24, 0.3), (0.24, 0.2), (0.0, 0.2), (0.0, 0.3)];
    c.turned(v(0.45, 0.8, 0.45), v(0.3, 1.0, 0.25), &tyre, 14);
    // A lamp on a stick, so it isn't overlooked.
    c.metal(rgb(0.3, 0.24, 0.17)).rod(v(1.0, 0.9, 0.85), v(1.0, 1.75, 0.85), 0.04, 5);
    c.glow().lump(v(1.0, 1.82, 0.85), FLAT, v(0.26, 0.3, 0.26), 8);
    finish()
}

/// The hole: a shaft shored up with timber in the middle of what the building was, a ladder out of
/// it, rubble thrown up around.
pub(super) fn hole(c: &mut Clay) -> Finish {
    ground(c, 5.6);
    let soot = rgb(0.22, 0.17, 0.12);
    // The rim of earth, higher at the back.
    c.bevel = 0.0;
    let n = 26;
    for k in 0..n {
        let a = k as f32 * TAU / n as f32;
        let (s, z) = a.sin_cos();
        let up = 0.55 + 0.45 * (1.0 - z) / 2.0 + 0.35 * scatter(k + 900);
        c.matte(rgb(0.33, 0.25, 0.16) * (0.75 + 0.45 * scatter(k + 930)));
        c.lump(
            v(s * 2.75, G + up * 0.25, z * 2.75),
            turn(a, 0.0, 0.0),
            v(1.0 + 0.5 * scatter(k + 960), up * 1.5, 1.5),
            8,
        );
    }
    // The dark of the shaft, and the timber round it.
    c.matte(rgb(0.012, 0.01, 0.008));
    c.turned(v(0.0, G - 0.02, 0.0), Vec3::Y, &[(0.0, 2.35), (0.16, 2.35)], 20);
    c.bevel = 0.02;
    for k in 0..4 {
        c.set(v(0.0, G, 0.0), turn(k as f32 * PI / 2.0, 0.0, 0.0), |c| {
            c.matte(wood() * (0.9 + 0.4 * scatter(k + 990)));
            c.cuboid(v(0.0, 0.32, 1.95), v(4.5, 0.32, 0.34));
            c.cuboid(v(0.0, 0.05, 1.8), v(4.0, 0.3, 0.2));
        });
    }
    // A frame over it with a rope and a bucket, and the ladder.
    c.matte(wood() * 1.1);
    for s in [-1.0, 1.0] {
        c.rod(v(s * 1.9, G, -1.95), v(s * 0.12, 3.6, -0.5), 0.13, 6);
        c.rod(v(s * 1.9, G, 1.2), v(s * 0.12, 3.6, -0.3), 0.11, 6);
    }
    c.rod(v(-0.6, 3.5, -0.4), v(0.6, 3.5, -0.4), 0.12, 6);
    c.matte(sack()).rod(v(0.0, 3.4, -0.4), v(0.0, 1.3, -0.4), 0.035, 4);
    c.metal(rust()).turned(v(0.0, 0.85, -0.4), Vec3::Y, &[(0.0, 0.25), (0.5, 0.34), (0.5, 0.28), (0.06, 0.2)], 10);
    c.matte(wood() * 1.3);
    for x in [0.75, 1.25] {
        c.rod(v(x, 0.0, 1.2), v(x, 1.9, 2.3), 0.055, 5);
    }
    for k in 0..5 {
        let t = k as f32 / 5.0 + 0.1;
        c.rod(v(0.75, 1.9 * t, 1.2 + 1.1 * t), v(1.25, 1.9 * t, 1.2 + 1.1 * t), 0.04, 4);
    }
    // What is left of the walls: burnt stumps, iron, beams sticking out.
    for (k, (x, z, w, h, d)) in [
        (-4.3, -3.6, 1.7, 1.5, 0.45),
        (-4.6, -2.4, 0.45, 1.0, 1.4),
        (4.2, -4.1, 1.2, 0.9, 0.45),
        (4.7, 1.0, 0.45, 1.25, 1.6),
        (-3.6, 4.3, 1.5, 0.65, 0.45),
    ]
    .into_iter()
    .enumerate()
    {
        let k = k as u32;
        c.matte(tan() * (0.45 + 0.3 * scatter(k + 1010)));
        c.set(v(x, G + h / 2.0 - 0.05, z), turn(0.0, 0.08, 0.1 * (scatter(k + 1020) - 0.5)), |c| {
            c.cuboid(Vec3::ZERO, v(w, h, d))
        });
        c.matte(soot * 0.5).rod(v(x, G, z + 0.3), v(x + 0.8, G + h + 0.7, z - 0.3), 0.08, 5);
    }
    for k in 0..16 {
        let a = scatter(k + 1040) * TAU;
        let r = 3.5 + 1.7 * scatter(k + 1060);
        let s = 0.22 + 0.4 * scatter(k + 1080);
        c.matte([tan() * 0.7, soot, sand() * 0.6][k as usize % 3]);
        c.set(v(a.sin() * r, G + s * 0.3, a.cos() * r), turn(a * 3.0, 0.3, 0.2), |c| {
            c.cuboid(Vec3::ZERO, v(s * 1.4, s * 0.7, s))
        });
    }
    for (k, (x, z)) in [(3.4, 3.7), (-1.3, -4.4), (-4.5, 1.2)].into_iter().enumerate() {
        c.paint([rust(), blue() * 0.6, primer() * 0.7][k]);
        let yaw = k as f32 * 1.3;
        c.set(v(x, G + 0.12, z), turn(yaw, 0.08, 0.05), |c| {
            c.sheet((14, 1), 0.04, |u, t| v(1.9 * (u - 0.5), 0.05 * (u * TAU * 5.0).sin(), 1.3 * (t - 0.5)))
        });
    }
    // Whose it is.
    c.team();
    c.sheet((4, 3), 0.03, |u, t| v(0.15 + 1.1 * u, 3.5 - 0.7 * t - 0.1 * u, -0.4 + 0.08 * (u * 5.0).sin()));
    bags(c, v(2.6, G, -3.4), 5, 1100);
    // Freshly turned: dust would cover the dark of the shaft.
    Finish { dusty: 0.12, ..finish() }
}
