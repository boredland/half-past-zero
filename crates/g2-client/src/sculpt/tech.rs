//! What a map comes with that is of use to whoever holds it, oil derricks apart (`neutral.rs`): the
//! refinery, the hospital, the repair bay, the artillery platform and the reinforcement pad. They
//! are nobody's work in particular, so neither of a side's colours nor of its shapes; who holds one
//! shows by its flag and its bands.

use super::factory::chiller;
use super::kit::*;
use super::neutral::plain;
use super::tanks::{hatch, turn, v};
use super::town::{body, pane};
use super::yard::*;
use super::*;

fn cream() -> Vec3 {
    rgb(0.64, 0.61, 0.53)
}

fn iron_grey() -> Vec3 {
    rgb(0.30, 0.32, 0.33)
}

fn yellow() -> Vec3 {
    rgb(0.76, 0.55, 0.09)
}

fn oxide() -> Vec3 {
    rgb(0.46, 0.21, 0.12)
}

fn concrete(c: &mut Clay, shade: f32) -> &mut Clay {
    c.stuff(Slot::Concrete, Vec3::splat(shade), 0.2)
}

/// A line painted on the ground from `a` to `b`, `w` wide.
fn line(c: &mut Clay, y: f32, a: (f32, f32), b: (f32, f32), w: f32) {
    let (a, b) = (Vec2::from(a), Vec2::from(b));
    let n = (b - a).normalize().perp() * w / 2.0;
    c.set(v(0.0, y, 0.0), FLAT, |c| c.mark(&[a + n, b + n, b - n, a - n].map(|p| (p.x, p.y))));
}

/// A ring painted on the ground, from `r0` to `r1`, in `n` dashes with gaps between if `broken`.
fn ring(c: &mut Clay, at: Vec3, r0: f32, r1: f32, n: usize, broken: bool) {
    c.set(at, FLAT, |c| {
        for k in 0..n {
            let part = if broken { 0.6 } else { 1.0 };
            let [a, b] = [k as f32, k as f32 + part].map(|k| (k * TAU / n as f32).sin_cos());
            c.mark(&[(a.0 * r0, a.1 * r0), (a.0 * r1, a.1 * r1), (b.0 * r1, b.1 * r1), (b.0 * r0, b.1 * r0)]);
        }
    });
}

/// A lamp on a mast at `foot`, `h` high, its two heads toward `yaw`.
fn floodlight(c: &mut Clay, foot: Vec3, h: f32, yaw: f32) {
    c.metal(iron_grey());
    c.turned(foot, Vec3::Y, &[(0.0, 0.2), (0.2, 0.18), (0.22, 0.08), (h, 0.055)], 8);
    c.set(foot + Vec3::Y * h, turn(yaw, 0.0, 0.0), |c| {
        c.metal(iron_grey()).cuboid(Vec3::ZERO, v(0.9, 0.08, 0.1));
        for x in [-0.32, 0.32] {
            c.set(v(x, 0.04, 0.12), turn(0.0, 0.6, 0.0), |c| {
                c.paint(iron_grey() * 0.8).cuboid(Vec3::ZERO, v(0.42, 0.3, 0.2));
                c.glow().cuboid(v(0.0, 0.0, 0.1), v(0.34, 0.22, 0.04));
            });
        }
    });
}

/// A column of the still: a skirt, flanges, a domed head, and walkways round it at `decks`.
fn column(c: &mut Clay, at: Vec3, r: f32, h: f32, tint: Vec3, decks: &[f32]) {
    c.paint(tint);
    let mut rings = vec![(0.0, r * 1.18), (0.5, r * 1.18), (0.62, r)];
    for k in 1..4 {
        let y = 0.62 + (h - 0.62) * k as f32 / 4.0;
        rings.extend([(y, r), (y + 0.02, r * 1.07), (y + 0.12, r * 1.07), (y + 0.14, r)]);
    }
    rings.extend([(h, r), (h + r * 0.35, r * 0.82), (h + r * 0.55, r * 0.4), (h + r * 0.6, 0.12), (h + r + 0.3, 0.12)]);
    c.turned(at, Vec3::Y, &rings, 18);
    for &y in decks {
        c.metal(iron_grey());
        c.turned(
            at + Vec3::Y * y,
            Vec3::Y,
            &[(0.0, r * 0.95), (0.0, r + 0.55), (0.07, r + 0.55), (0.07, r * 0.95)],
            18,
        );
        if !c.far {
            c.paint(yellow());
            for up in [0.35, 0.65] {
                hoop(c, at + Vec3::Y * (y + up), Vec3::Y, r + 0.55, 0.05);
            }
            for k in 0..9 {
                let (s, z) = (k as f32 * TAU / 9.0).sin_cos();
                let foot = at + v(s * (r + 0.52), y, z * (r + 0.52));
                c.rod(foot, foot + Vec3::Y * 0.68, 0.025, 4);
            }
        }
    }
}

/// A tank on its side along X, on two saddles.
fn bullet(c: &mut Clay, at: Vec3, r: f32, l: f32, tint: Vec3) {
    concrete(c, 0.7);
    for s in [-0.3, 0.3] {
        c.cuboid(at + v(s * l, r * 0.35, 0.0), v(0.4, r * 0.8, r * 1.5));
    }
    c.paint(tint);
    let dome = r * 0.5;
    let rings = [
        (0.0, 0.0),
        (dome * 0.2, r * 0.55),
        (dome * 0.6, r * 0.88),
        (dome, r),
        (l - dome, r),
        (l - dome * 0.6, r * 0.88),
        (l - dome * 0.2, r * 0.55),
        (l, 0.0),
    ];
    let from = at + v(-l / 2.0, r * 1.35, 0.0);
    c.turned(from, Vec3::X, &rings, 18);
    c.team();
    hoop(c, from + Vec3::X * (l / 2.0 - 0.2), Vec3::X, r * 1.02, 0.4);
}

/// Where crude goes in and petrol comes out: a still in its frame, a furnace under a tall stack, a
/// round gas holder on legs, tanks, and pipes between them all.
pub(super) fn refinery(c: &mut Clay) -> Finish {
    apron(c, [-7.0, 7.0, -6.45, 6.45], 0.7);
    drive(c, [-1.5, 1.7, 1.4, 6.4], 0.6);
    c.stuff(Slot::Concrete, Vec3::splat(0.55), 0.0);
    c.plan(G - 0.02, G + 0.04, 0.0, &oct([-6.6, -1.9, -0.4, 6.1], 0.3));
    // The still: a tall column, a stout one, and the steel frame between them.
    column(c, v(-3.6, G, -4.1), 0.95, 9.2, cream(), &[3.4, 6.2, 8.6]);
    column(c, v(-0.9, G, -4.4), 0.62, 6.6, cream() * 0.92, &[4.4]);
    lattice(c, v(-2.2, G, -2.7), 1.7, 1.7, 5.2, 4);
    c.metal(iron_grey());
    for y in [2.6, 5.2] {
        c.cuboid(v(-2.2, G + y, -2.7), v(2.1, 0.1, 2.1));
        rail(c, &[v(-3.2, G + y + 0.05, -1.7), v(-1.2, G + y + 0.05, -1.7), v(-1.2, G + y + 0.05, -3.5)], 0.6);
    }
    c.team();
    hoop(c, v(-3.6, G + 7.2, -4.1), Vec3::Y, 1.0, 0.7);
    c.metal(rgb(0.45, 0.46, 0.47));
    c.wire(
        &[v(-3.6, G + 10.4, -4.1), v(-3.6, G + 10.7, -3.4), v(-2.4, G + 10.0, -2.9), v(-2.4, G + 5.3, -2.9)],
        0.13,
        8,
    );
    c.wire(&[v(-0.9, G + 7.6, -4.4), v(-1.2, G + 7.8, -3.6), v(-1.9, G + 7.2, -2.6), v(-1.9, G + 5.3, -2.6)], 0.1, 7);
    // Condensers on top of the frame, their fans turning.
    chiller(c, v(-2.2, G + 5.24, -2.7), v(1.5, 0.75, 1.4), rgb(0.52, 0.53, 0.50));
    // The furnace: a steel box on legs, burners under it, its stack.
    let r = [1.5, 4.5, -5.7, -3.0];
    c.bevel = 0.05;
    c.metal(iron_grey());
    for (x, z) in [(1.7, -5.5), (4.3, -5.5), (4.3, -3.2), (1.7, -3.2)] {
        c.rod(v(x, G, z), v(x, G + 0.9, z), 0.1, 6);
    }
    c.paint(oxide());
    body(c, r, G + 0.8, G + 3.2);
    c.tapered(G + 3.15, r, G + 4.2, [2.4, 3.6, -4.95, -3.75]);
    c.bevel = 0.03;
    for side in 0..4 {
        wall(c, r, side, |c, len| {
            c.paint(oxide() * 0.7);
            for y in [1.35, 2.2, 3.05] {
                c.cuboid(v(0.0, G + y, 0.03), v(len, 0.12, 0.1));
            }
            c.glow();
            for k in 0..3 {
                c.cuboid(v((k as f32 - 1.0) * len * 0.28, G + 1.05, 0.02), v(0.28, 0.16, 0.08));
            }
        });
    }
    stack(c, v(3.0, G + 4.1, -4.35), 0.5, 6.0, rgb(0.62, 0.60, 0.56), oxide());
    // Gas in a ball on legs, a stair up its side.
    let ball = v(4.4, G + 2.75, 0.3);
    c.metal(iron_grey());
    for k in 0..8 {
        let at = |k: usize| (k as f32 * TAU / 8.0).sin_cos();
        let (a, b) = (at(k), at(k + 1));
        c.rod(v(ball.x + a.0 * 1.85, G, ball.z + a.1 * 1.85), ball + v(a.0 * 1.85, 0.0, a.1 * 1.85), 0.1, 6);
        c.rod(v(ball.x + a.0 * 1.85, G + 0.3, ball.z + a.1 * 1.85), ball + v(b.0 * 1.85, -0.6, b.1 * 1.85), 0.035, 4);
    }
    let r = 1.95;
    let round: Vec<_> = (0..=12).map(|k| (k as f32 * PI / 12.0).sin_cos()).map(|(s, z)| (r - z * r, s * r)).collect();
    c.stuff(Slot::Paint, rgb(0.72, 0.71, 0.66), 0.2).turned(ball - Vec3::Y * r, Vec3::Y, &round, 26);
    c.team();
    hoop(c, ball - Vec3::Y * 0.2, Vec3::Y, r * 1.015, 0.4);
    c.metal(iron_grey());
    let climb: Vec<_> = (0..=9)
        .map(|k| k as f32 / 9.0)
        .map(|t| (t, (0.3 + t * 2.2).sin_cos(), (r * r - (t * 3.6 - 1.75).powi(2)).max(0.1).sqrt() + 0.18))
        .map(|(t, (s, z), out)| ball + v(s * out, t * 3.6 - 1.75, z * out))
        .collect();
    c.wire(&climb, 0.06, 5);
    c.turned(ball + Vec3::Y * r * 0.97, Vec3::Y, &[(0.0, 0.5), (0.1, 0.5), (0.12, 0.2), (0.4, 0.2)], 10);
    // Two broad tanks in a basin, and the bottles beside them.
    vessel(c, v(-5.1, G, 0.9), 1.25, 2.5, rgb(0.58, 0.57, 0.52), oxide());
    c.team();
    hoop(c, v(-5.1, G + 1.5, 0.9), Vec3::Y, 1.29, 0.35);
    vessel(c, v(-5.1, G, 4.3), 1.35, 1.9, rgb(0.50, 0.52, 0.49), oxide());
    bullet(c, v(-2.9, G + 0.03, 5.0), 0.55, 2.2, cream());
    bullet(c, v(-2.9, G + 0.03, 3.2), 0.55, 2.2, cream());
    concrete(c, 0.62);
    for (at, size) in [
        (v(-4.25, G + 0.25, 6.05), v(4.7, 0.5, 0.16)),
        (v(-6.55, G + 0.25, 2.85), v(0.16, 0.5, 6.4)),
        (v(-1.95, G + 0.25, 2.85), v(0.16, 0.5, 6.4)),
        (v(-4.25, G + 0.25, -0.4), v(4.7, 0.5, 0.16)),
    ] {
        c.cuboid(at, size);
    }
    // The rack with the pipes, from the still past the tanks to the front.
    c.metal(iron_grey());
    for z in [-1.6, 1.2, 4.0] {
        for x in [-0.95, 0.35] {
            c.cuboid(v(x - 0.5, G + 1.1, z), v(0.12, 2.2, 0.12));
        }
        c.cuboid(v(-0.8, G + 2.2, z), v(1.6, 0.12, 0.16));
    }
    for (k, tint) in [cream(), oxide(), rgb(0.27, 0.38, 0.42), yellow()].into_iter().enumerate() {
        let x = -1.3 + k as f32 * 0.32;
        let end = 4.3 - k as f32 * 0.2;
        c.paint(tint);
        c.wire(&[v(x, G + 1.0, -3.6), v(x, G + 2.4, -3.0), v(x, G + 2.4, end), v(x, G + 0.4, end + 0.35)], 0.1, 8);
    }
    c.paint(cream());
    c.wire(&[v(-0.4, G + 2.62, 0.3), v(2.0, G + 2.62, 0.3), v(2.6, G + 2.3, 0.3)], 0.1, 7);
    c.paint(oxide());
    c.wire(&[v(-1.2, G + 2.62, -1.2), v(-1.2, G + 2.8, -4.3), v(1.6, G + 2.4, -4.3)], 0.1, 7);
    // Where they run it from.
    let r = [2.5, 6.3, 3.5, 5.7];
    c.bevel = 0.05;
    c.matte(cream() * 0.9);
    body(c, r, G - 0.02, 2.5);
    c.paint(iron_grey());
    body(c, grown(r, 0.18), 2.45, 2.7);
    c.bevel = 0.0;
    wall(c, r, 0, |c, _| {
        panes(c, -1.6, 0.3, 1.7, 0.75, 4, 3);
        door(c, 1.2, iron_grey());
    });
    wall(c, r, 1, |c, len| panes(c, -len * 0.35, len * 0.35, 1.7, 0.75, 3, 5));
    wall(c, r, 3, |c, len| panes(c, -len * 0.35, len * 0.35, 1.7, 0.75, 3, 7));
    c.bevel = 0.03;
    chiller(c, v(5.2, 2.7, 4.5), v(0.95, 0.5, 0.85), rgb(0.52, 0.53, 0.50));
    aerial(c, v(3.0, 2.7, 4.0), 1.4);
    for (k, (x, z)) in [(6.2, 2.9), (6.45, -1.9), (5.75, -2.0)].into_iter().enumerate() {
        barrel(c, x, z, [oxide(), rgb(0.27, 0.38, 0.46), rgb(0.22, 0.22, 0.21)][k]);
    }
    floodlight(c, v(6.4, G, -5.9), 4.2, -0.9);
    flag(c, v(1.95, G, 5.9), 5.6);
    Finish { dusty: 0.35, reach: 3.0, ..plain() }
}

/// The letter that shows where one is, upright in the current frame's XZ plane, read as `stencil` is.
fn letter_h(c: &mut Clay, h: f32) {
    let (w, t) = (h * 0.36, h * 0.1);
    for (x0, x1, z0, z1) in [(-w, -w + t * 2.0, -h / 2.0, h / 2.0), (w - t * 2.0, w, -h / 2.0, h / 2.0), (-w, w, -t, t)]
    {
        c.mark(&[(x0, z0), (x1, z0), (x1, z1), (x0, z1)]);
    }
}

/// A van with a light on its roof, its nose to `yaw`.
fn ambulance(c: &mut Clay, at: Vec3, yaw: f32) {
    c.set(at, turn(yaw, 0.0, 0.0), |c| {
        c.bevel = 0.06;
        c.matte(rgb(0.06, 0.06, 0.06));
        for (x, z) in [(-0.62, 1.05), (0.62, 1.05), (-0.62, -0.95), (0.62, -0.95)] {
            c.turned(v(x - 0.12, 0.33, z), Vec3::X, &[(0.0, 0.31), (0.03, 0.33), (0.21, 0.33), (0.24, 0.31)], 14);
        }
        c.paint(rgb(0.78, 0.78, 0.74));
        c.slab(-0.72, 0.72, &[(-1.6, 0.35), (1.7, 0.35), (1.72, 0.85), (1.2, 1.05), (0.85, 1.72), (-1.6, 1.8)]);
        glass(c);
        c.slab(-0.62, 0.62, &[(1.24, 1.06), (1.18, 1.02), (0.84, 1.62), (0.92, 1.66)]);
        c.both(|c| c.cuboid(v(0.71, 1.33, 0.62), v(0.05, 0.4, 0.55)));
        c.team();
        c.both(|c| c.cuboid(v(0.72, 0.92, -0.2), v(0.05, 0.2, 2.9)));
        c.bevel = 0.02;
        c.stuff(Slot::Glow, rgb(0.25, 0.5, 1.0), 0.0).cuboid(v(0.0, 1.86, 0.55), v(0.9, 0.14, 0.2));
        c.glow();
        c.both(|c| c.cuboid(v(0.5, 0.72, 1.72), v(0.24, 0.14, 0.05)));
    });
}

/// A town's hospital: three storeys of white walls and ribbon windows, a glazed hall with the way in
/// under a broad canopy, a place for a helicopter on the roof.
pub(super) fn hospital(c: &mut Clay) -> Finish {
    c.speck = 0.9;
    apron(c, [-10.1, 10.1, -6.1, 6.1], 0.8);
    drive(c, [-9.4, 9.4, 3.1, 5.7], 0.5);
    let (white, trim) = (rgb(0.72, 0.71, 0.66), rgb(0.34, 0.42, 0.44));
    let frame = rgb(0.62, 0.62, 0.58);
    let floor = 1.95;
    let storeys = |c: &mut Clay, r: [f32; 4], n: usize, seed: u32| {
        let top = G + 0.4 + n as f32 * floor;
        c.bevel = 0.05;
        concrete(c, 0.6);
        body(c, grown(r, 0.08), 0.1, G + 0.45);
        c.matte(white);
        body(c, r, G + 0.4, top);
        c.matte(white * 1.08);
        rim(c, &oct(r, 0.01), top - 0.1, 0.55, 0.24);
        c.stuff(Slot::Deck, Vec3::ONE, 0.2);
        body(c, grown(r, -0.12), top - 0.05, top + 0.06);
        c.bevel = 0.0;
        for side in 0..4usize {
            wall(c, r, side, |c, len| {
                let count = (len / 1.25) as u32;
                for f in 0..n as u32 {
                    let y = G + 1.5 + f as f32 * floor;
                    c.matte(trim);
                    c.cuboid(v(0.0, y - 0.72, 0.03), v(len - 0.1, 0.2, 0.1));
                    for k in 0..count {
                        let x = ((k as f32 + 0.5) / count as f32 - 0.5) * (len - 0.4);
                        pane(c, x, y, 0.85, 0.95, frame, seed + side as u32 * 100 + f * 17 + k);
                    }
                }
            });
        }
        c.bevel = 0.03;
        top + 0.06
    };
    let (left, right) = ([-9.2, -2.9, -5.2, 0.6], [2.9, 9.2, -5.2, 0.6]);
    let low = storeys(c, left, 3, 400);
    storeys(c, right, 3, 900);
    // The middle: a storey higher behind, and before it the hall behind glass.
    let mid = [-3.3, 3.3, -5.6, -0.2];
    let high = storeys(c, mid, 4, 1500);
    let hall = [-3.0, 3.0, -0.3, 2.5];
    c.bevel = 0.05;
    c.matte(white * 0.9);
    body(c, hall, G, G + 4.4);
    c.matte(white * 1.08);
    body(c, grown(hall, 0.16), G + 4.35, G + 4.75);
    c.bevel = 0.0;
    for side in [0usize, 1, 3] {
        wall(c, hall, side, |c, len| {
            let n = (len / 0.95) as u32;
            for f in 0..4u32 {
                for k in 0..n {
                    let x = ((k as f32 + 0.5) / n as f32 - 0.5) * (len - 0.3);
                    if side == 0 && f == 0 && x.abs() < 1.4 {
                        continue;
                    }
                    pane(c, x, G + 0.65 + f as f32 * 1.02, 0.76, 0.86, trim, 2000 + side as u32 * 50 + f * 9 + k);
                }
            }
        });
    }
    c.bevel = 0.03;
    // The way in, lit, and the canopy ambulances stop under.
    c.glow().cuboid(v(0.0, G + 0.95, 2.5), v(2.3, 1.7, 0.1));
    c.metal(trim * 0.8);
    for x in [-1.2, -0.4, 0.4, 1.2] {
        c.cuboid(v(x, G + 0.95, 2.56), v(0.09, 1.8, 0.1));
    }
    c.paint(white);
    c.cuboid(v(0.0, G + 2.35, 4.0), v(6.4, 0.3, 3.1));
    c.team();
    c.cuboid(v(0.0, G + 2.35, 5.58), v(6.42, 0.32, 0.08));
    c.metal(iron_grey());
    for x in [-2.9, 2.9] {
        c.rod(v(x, G, 5.2), v(x, G + 2.25, 5.2), 0.11, 8);
    }
    // Its sign, on the front above the hall.
    c.set(v(0.0, G + 6.75, -0.12), turn(0.0, PI / 2.0, 0.0), |c| {
        c.stuff(Slot::Paint, rgb(0.06, 0.20, 0.46), 0.0).cuboid(v(0.0, 0.0, 0.0), v(1.9, 0.14, 1.9));
        c.set(v(0.0, 0.07, 0.0), FLAT, |c| letter_h(c.stuff(Slot::Paint, rgb(0.85, 0.85, 0.82), 0.0), 1.35));
    });
    // The helicopter's place on the left wing.
    let deck = v(-6.05, low + 0.55, -2.3);
    c.metal(iron_grey());
    for (x, z) in [(-1.7, -1.7), (1.7, -1.7), (1.7, 1.7), (-1.7, 1.7)] {
        c.rod(v(deck.x + x, low - 0.1, deck.z + z), v(deck.x + x, deck.y, deck.z + z), 0.1, 6);
    }
    concrete(c, 0.42).turned(deck, Vec3::Y, &[(0.0, 2.75), (0.22, 2.75)], 32);
    c.team();
    hoop(c, deck + Vec3::Y * 0.06, Vec3::Y, 2.8, 0.16);
    c.paint(rgb(0.8, 0.8, 0.76));
    ring(c, deck + Vec3::Y * 0.225, 1.95, 2.15, 32, false);
    c.set(deck + Vec3::Y * 0.225, FLAT, |c| letter_h(c, 2.1));
    c.glow();
    for k in 0..12 {
        let (s, z) = (k as f32 * TAU / 12.0).sin_cos();
        c.turned(deck + v(s * 2.55, 0.22, z * 2.55), Vec3::Y, &[(0.0, 0.08), (0.08, 0.05)], 6);
    }
    // Plant on the other roofs, a lift's head, a dish.
    c.bevel = 0.04;
    c.matte(white * 0.92);
    body(c, [-1.3, 1.3, -4.6, -2.8], high - 0.05, high + 1.3);
    c.matte(white * 1.08);
    body(c, [-1.45, 1.45, -4.75, -2.65], high + 1.25, high + 1.42);
    c.bevel = 0.03;
    let plant = rgb(0.52, 0.53, 0.50);
    for (x, z) in [(4.4, -3.6), (6.1, -3.6), (7.8, -3.6)] {
        chiller(c, v(x, low, z), v(1.2, 0.8, 1.3), plant);
    }
    c.metal(plant);
    c.wire(&[v(3.6, low + 0.4, -1.5), v(8.3, low + 0.4, -1.5), v(8.3, low + 0.4, -2.8)], 0.17, 8);
    super::neutral::telly(c, v(2.4, high, -1.0), 0.3);
    aerial(c, v(-2.6, high, -4.9), 2.0);
    // Round it: ambulances, hedges, lamps.
    ambulance(c, v(-4.9, G + 0.03, 4.4), PI / 2.0);
    ambulance(c, v(6.6, G + 0.03, 4.5), -PI / 2.0);
    c.paint(rgb(0.8, 0.8, 0.76));
    for k in 0..5 {
        let x = 4.0 + k as f32 * 1.15;
        line(c, G + 0.035, (x, 3.2), (x, 3.7), 0.07);
    }
    for (x, w) in [(-6.2, 5.4), (6.2, 5.4)] {
        concrete(c, 0.75).cuboid(v(x, G + 0.14, 1.5), v(w, 0.28, 0.9));
        c.matte(rgb(0.16, 0.25, 0.09));
        for k in 0..6 {
            let x = x + ((k as f32 + 0.5) / 6.0 - 0.5) * (w - 0.3);
            let size = v(1.05, 0.75 + 0.25 * scatter(80 + k + (w * x) as u32), 0.8);
            c.lump(v(x, G + 0.5, 1.5), turn(k as f32, 0.0, 0.0), size, 9);
        }
    }
    floodlight(c, v(-9.5, G, 5.6), 3.6, 2.4);
    floodlight(c, v(9.5, G, 5.6), 3.6, -2.4);
    flag(c, v(-3.7, G, 5.6), 5.4);
    Finish { dusty: 0.25, reach: 2.5, ..plain() }
}

/// An arm on a post that reaches over the bay with a welder: folded back, so that nothing scrapes
/// along it.
fn arm(c: &mut Clay, foot: Vec3, yaw: f32) {
    c.set(foot, turn(yaw, 0.0, 0.0), |c| {
        c.bevel = 0.04;
        c.paint(iron_grey());
        c.turned(
            Vec3::ZERO,
            Vec3::Y,
            &[(0.0, 0.5), (0.18, 0.48), (0.2, 0.34), (0.9, 0.3), (0.92, 0.4), (1.1, 0.38)],
            14,
        );
        c.paint(yellow());
        c.cuboid(v(0.0, 1.3, 0.0), v(0.62, 0.42, 0.6));
        c.set(v(0.0, 1.4, 0.0), turn(0.0, 0.55, 0.0), |c| {
            c.cuboid(v(0.0, 0.75, 0.0), v(0.34, 1.6, 0.42));
            c.team().cuboid(v(0.0, 0.85, 0.0), v(0.38, 0.45, 0.46));
        });
        let elbow = v(0.0, 1.4 + 1.5 * 0.853, 1.5 * 0.523);
        c.metal(rgb(0.4, 0.41, 0.42)).rod(elbow - Vec3::X * 0.28, elbow + Vec3::X * 0.28, 0.24, 12);
        let wrist = elbow + v(0.0, -0.75, 0.95);
        c.paint(yellow()).rod(elbow, wrist, 0.15, 8);
        c.paint(iron_grey()).rod(wrist, wrist - Vec3::Y * 0.4, 0.1, 8);
        c.glow().turned(wrist - Vec3::Y * 0.5, Vec3::Y, &[(0.0, 0.03), (0.1, 0.07)], 6);
        c.matte(rgb(0.07, 0.07, 0.07));
        c.wire(
            &[v(-0.2, 1.0, -0.3), v(-0.24, 2.2, 0.2), elbow + v(-0.2, 0.25, 0.0), wrist + v(-0.1, 0.1, 0.0)],
            0.04,
            5,
        );
    });
}

/// Ground a tank rolls on to and rolls off again as good as new: a pit under a grating, lifting rails,
/// and at its corners arms with welders, tools and gas.
pub(super) fn repair_bay(c: &mut Clay) -> Finish {
    apron(c, [-4.7, 4.7, -4.7, 4.7], 1.0);
    c.speck = 0.7;
    c.stuff(Slot::Concrete, Vec3::splat(0.5), 0.0);
    c.plan(G - 0.02, G + 0.03, 0.0, &oct([-2.9, 2.9, -4.5, 4.5], 0.5));
    // Its edges, marked, and where to stop.
    for x in [-2.75, 2.75] {
        c.set(v(x, 0.0, 0.0), turn(PI / 2.0, 0.0, 0.0), |c| stripes(c, -4.0, 4.0, 0.0, 0.3, yellow()));
    }
    c.team();
    for (a, b) in
        [((-1.9, 3.9), (0.0, 3.2)), ((1.9, 3.9), (0.0, 3.2)), ((-1.9, -3.9), (0.0, -3.2)), ((1.9, -3.9), (0.0, -3.2))]
    {
        line(c, G + 0.035, a, b, 0.3);
    }
    // The pit, lit from below.
    c.matte(rgb(0.04, 0.04, 0.04)).cuboid(v(0.0, G + 0.03, 0.0), v(1.5, 0.03, 4.8));
    c.glow();
    for z in [-1.8, -0.6, 0.6, 1.8] {
        c.cuboid(v(0.0, G + 0.045, z), v(0.9, 0.02, 0.14));
    }
    c.metal(rgb(0.42, 0.43, 0.43));
    for k in 0..21 {
        c.cuboid(v(0.0, G + 0.06, -2.4 + k as f32 * 0.24), v(1.5, 0.05, 0.06));
    }
    for x in [-0.8, 0.8] {
        c.cuboid(v(x, G + 0.06, 0.0), v(0.14, 0.08, 5.0));
    }
    // Rails that lift what stands on them.
    c.paint(iron_grey());
    for x in [-1.55, 1.55] {
        c.tapered(G, [x - 0.36, x + 0.36, -2.6, 2.6], G + 0.14, [x - 0.32, x + 0.32, -2.3, 2.3]);
    }
    arm(c, v(3.75, G, 2.9), -PI * 0.72);
    arm(c, v(-3.75, G, -2.9), PI * 0.28);
    // Tools in cabinets, a bench, bottles of gas, a hose on its reel.
    c.bevel = 0.04;
    c.paint(rgb(0.50, 0.14, 0.09)).cuboid(v(-3.95, G + 0.65, 1.9), v(0.75, 1.3, 1.7));
    c.metal(rgb(0.6, 0.6, 0.58));
    for (k, y) in [0.3, 0.6, 0.9, 1.15].into_iter().enumerate() {
        c.cuboid(v(-3.56, G + y, 1.9 + if k % 2 == 0 { 0.0 } else { 0.02 }), v(0.05, 0.04, 1.3));
    }
    c.paint(iron_grey());
    c.cuboid(v(-3.9, G + 0.85, 3.7), v(0.85, 0.1, 1.3));
    for (x, z) in [(-4.2, 3.2), (-3.6, 3.2), (-3.6, 4.2), (-4.2, 4.2)] {
        c.rod(v(x, G, z), v(x, G + 0.8, z), 0.05, 5);
    }
    c.paint(yellow()).cuboid(v(-3.9, G + 1.05, 3.6), v(0.45, 0.3, 0.5));
    for (k, tint) in [rgb(0.15, 0.32, 0.45), oxide(), rgb(0.55, 0.55, 0.52)].into_iter().enumerate() {
        let at = v(3.6 + (k % 2) as f32 * 0.42, G, -3.9 + k as f32 * 0.38);
        c.paint(tint).turned(at, Vec3::Y, &[(0.0, 0.17), (1.15, 0.17), (1.3, 0.1), (1.35, 0.06), (1.5, 0.06)], 10);
    }
    c.paint(rgb(0.25, 0.33, 0.24)).cuboid(v(3.95, G + 0.5, -2.2), v(0.9, 0.9, 1.2));
    c.metal(iron_grey());
    louvre(c, 3.95, G + 0.5, 0.6, 0.5);
    c.matte(rgb(0.07, 0.07, 0.07)).turned(v(3.4, G + 0.75, -2.2), Vec3::X, &[(0.0, 0.36), (0.12, 0.36)], 16);
    // Spare wheels.
    c.matte(rgb(0.07, 0.07, 0.07));
    for k in 0..3 {
        c.turned(v(3.9, G + k as f32 * 0.26, 0.6), Vec3::Y, &[(0.0, 0.42), (0.04, 0.5), (0.2, 0.5), (0.24, 0.42)], 16);
    }
    floodlight(c, v(-4.2, G, -4.2), 3.0, PI / 4.0);
    floodlight(c, v(4.2, G, 4.2), 3.0, -PI * 0.75);
    flag(c, v(-4.25, G, -0.6), 4.6);
    Finish { dusty: 0.45, reach: 2.0, ..plain() }
}

/// A coast battery's gun come inland: a drum of concrete with a parapet, and on it a turret that can
/// turn all the way round.
pub(super) fn artillery_platform(c: &mut Clay) -> Finish {
    apron(c, [-3.65, 3.65, -4.0, 4.0], 0.9);
    // The drum: battered walls, a dark joint, the deck and the parapet round it.
    c.bevel = 0.07;
    let drum = |c: &mut Clay, rings: &[(f32, f32)]| {
        c.set(v(0.0, G, 0.0), turn(PI / 8.0, 0.0, 0.0), |c| c.turned(Vec3::ZERO, Vec3::Y, rings, 8));
    };
    drum(concrete(c, 0.78), &[(-0.02, 3.65), (1.5, 3.3)]);
    drum(concrete(c, 0.45), &[(1.48, 3.2), (1.62, 3.2)]);
    drum(concrete(c, 0.86), &[(1.6, 3.42), (1.85, 3.42)]);
    let deck = G + 1.85;
    drum(c.stuff(Slot::Deck, Vec3::ONE, 0.3), &[(1.83, 3.0), (1.89, 3.0)]);
    for k in 0..8usize {
        c.set(v(0.0, 0.0, 0.0), turn(k as f32 * PI / 4.0, 0.0, 0.0), |c| {
            // Open behind, where the stairs come up.
            if k != 4 {
                concrete(c, 0.82);
                c.slab(-1.22, 1.22, &[(2.72, deck), (3.16, deck), (3.0, deck + 0.5), (2.78, deck + 0.5)]);
            }
            if k % 2 == 1 {
                c.set(v(0.0, G + 0.8, 3.22), turn(0.0, -0.24, 0.0), |c| {
                    c.team().cuboid(Vec3::ZERO, v(1.7, 0.42, 0.07));
                });
            } else if k != 4 {
                c.paint(rgb(0.08, 0.08, 0.08)).cuboid(v(0.0, G + 0.95, 3.12), v(1.0, 0.22, 0.2));
            }
        });
    }
    // Stairs and a steel door at the back.
    concrete(c, 0.7);
    for k in 0..6 {
        let (y, z) = (G + 0.3 * (k + 1) as f32, -3.95 + k as f32 * 0.22);
        c.cuboid(v(0.9, y / 2.0 + G / 2.0, z), v(1.1, y - G + 0.02, 0.24));
    }
    c.paint(iron_grey()).cuboid(v(-0.6, G + 0.72, -3.24), v(0.95, 1.35, 0.3));
    c.glow().cuboid(v(-0.6, G + 1.5, -3.3), v(0.4, 0.07, 0.2));
    // Shells in the open, ready, and sandbags at the corners.
    for s in [-1.0, 1.0] {
        c.paint(rgb(0.31, 0.32, 0.22)).cuboid(v(s * 2.25, deck + 0.12, -1.35), v(0.55, 0.24, 1.3));
        for k in 0..5 {
            let at = v(s * 2.25, deck + 0.24, -1.85 + k as f32 * 0.25);
            c.paint(rgb(0.42, 0.41, 0.27)).turned(at, Vec3::Y, &[(0.0, 0.1), (0.42, 0.1), (0.6, 0.05), (0.68, 0.0)], 9);
        }
    }
    bags(c, v(3.0, G, 3.3), 4, 61);
    bags(c, v(-3.0, G, 3.3), 4, 67);
    crate_(c, v(-2.95, G, -3.3), 0.3, 0.75, rgb(0.32, 0.33, 0.22));
    crate_(c, v(-3.05, G + 0.68, -3.3), 0.1, 0.55, rgb(0.36, 0.35, 0.24));
    flag(c, v(-3.9, G, -2.4), 5.2);

    let hub = v(0.0, deck, 0.0);
    c.metal(rgb(0.36, 0.37, 0.37)).turned(hub, Vec3::Y, &[(0.0, 1.95), (0.1, 1.92), (0.16, 1.72), (0.2, 1.7)], 28);
    c.moving(Motion::Turret(hub));
    c.set(hub + Vec3::Y * 0.2, FLAT, |c| {
        let steel = rgb(0.36, 0.38, 0.34);
        c.bevel = 0.06;
        c.paint(iron_grey()).turned(Vec3::ZERO, Vec3::Y, &[(0.0, 1.62), (0.16, 1.58)], 28);
        // The house: a wedge in front, square behind, its roof falling away to both sides.
        let half = [(0.62, 1.75), (1.35, 0.85), (1.45, -0.6), (1.2, -1.75)];
        c.paint(steel);
        c.plan_both(0.14, 0.95, -0.04, &half);
        c.plan_both(0.92, 1.7, 0.42, &half.map(|(x, z)| (x + 0.04, z)));
        c.paint(steel * 0.75).plan_both(1.68, 1.8, 0.1, &half.map(|(x, z)| (x * 0.62, z * 0.62)));
        c.both(|c| {
            c.team();
            c.set(v(1.47, 0.56, -0.05), turn(0.03, 0.0, 0.0), |c| c.cuboid(Vec3::ZERO, v(0.07, 0.42, 1.0)));
            c.paint(steel * 0.8);
            c.set(v(1.4, 0.55, -1.2), turn(0.2, 0.0, 0.0), |c| c.cuboid(Vec3::ZERO, v(0.12, 0.6, 0.7)));
            c.metal(iron_grey());
            for z in [-0.55, 0.45] {
                c.rod(v(1.42, 0.98, z), v(1.42, 1.12, z), 0.03, 4);
            }
            c.rod(v(1.42, 1.12, -0.55), v(1.42, 1.12, 0.45), 0.03, 4);
        });
        hatch(c, v(-0.42, 1.8, -0.35), 0.28, steel);
        // The rangefinder across the roof.
        c.paint(steel * 0.85).turned(
            v(-1.4, 1.95, 0.3),
            Vec3::X,
            &(0..=7).map(|k| (k as f32 * 0.4, 0.12)).collect::<Vec<_>>(),
            10,
        );
        for x in [-1.48, 1.48] {
            c.cuboid(v(x, 1.95, 0.3), v(0.3, 0.34, 0.36));
            glass(c).cuboid(v(x, 1.95, 0.5), v(0.2, 0.2, 0.05));
            c.paint(steel * 0.85);
        }
        aerial(c, v(0.75, 1.75, -0.95), 1.3);
        // Its door and the empties' chute behind.
        c.paint(steel * 0.7).cuboid(v(0.35, 0.78, -1.78), v(0.7, 1.05, 0.1));
        c.cuboid(v(-0.55, 0.5, -1.82), v(0.5, 0.35, 0.3));
    });
    let trunnion = hub + v(0.0, 1.2, 0.55);
    c.moving(Motion::Barrel { pivot: hub, trunnion });
    c.set(trunnion, FLAT, |c| {
        let steel = rgb(0.36, 0.38, 0.34);
        c.bevel = 0.05;
        c.paint(steel * 0.8);
        c.slab(-0.42, 0.42, &[(0.2, -0.4), (1.25, -0.36), (1.45, -0.15), (1.45, 0.2), (1.2, 0.42), (0.2, 0.42)]);
        c.metal(rgb(0.45, 0.46, 0.47));
        for y in [-0.27, 0.3] {
            c.turned(v(0.0, y, 1.2), Vec3::Z, &[(0.0, 0.11), (1.25, 0.11), (1.27, 0.07), (1.7, 0.07)], 10);
        }
        c.paint(steel);
        let bore =
            [(1.4, 0.25), (2.2, 0.23), (2.22, 0.18), (3.9, 0.15), (3.92, 0.2), (4.05, 0.2), (4.07, 0.145), (4.7, 0.14)];
        c.turned(Vec3::ZERO, Vec3::Z, &bore, 16);
        c.paint(yellow()).turned(Vec3::ZERO, Vec3::Z, &[(3.3, 0.172), (3.45, 0.17)], 16);
        gunmetal(c).turned(Vec3::ZERO, Vec3::Z, &[(4.6, 0.13), (5.25, 0.13), (5.25, 0.09), (5.0, 0.085)], 14);
        c.paint(iron_grey());
        for z in [4.72, 4.95, 5.18] {
            c.cuboid(v(0.0, 0.0, z), v(0.52, 0.34, 0.1));
        }
    });
    c.moving(Motion::Still);
    Finish { dusty: 0.45, reach: 2.5, ..plain() }
}

/// Where what hangs on parachutes comes down: a broad pad with a target on it, lamps all round, and in
/// one corner the hut of those who call the plane.
pub(super) fn reinforcement_pad(c: &mut Clay) -> Finish {
    let (x, z) = (9.05, 6.1);
    apron(c, [-x, x, -z, z], 1.3);
    c.speck = 0.7;
    c.stuff(Slot::Concrete, Vec3::splat(0.42), 0.0);
    c.plan(G - 0.02, G + 0.03, 0.0, &oct([-x + 0.7, x - 0.7, -z + 0.7, z - 0.7], 1.1));
    let y = G + 0.035;
    // The target, chevrons that point at it, and a border.
    c.team();
    ring(c, v(0.0, y, 0.0), 3.55, 4.1, 40, false);
    ring(c, v(0.0, y, 0.0), 0.0, 0.75, 20, false);
    c.paint(rgb(0.80, 0.79, 0.74));
    ring(c, v(0.0, y, 0.0), 2.1, 2.45, 24, true);
    for a in 0..4 {
        let (s, z) = (a as f32 * PI / 2.0).sin_cos();
        line(c, y, (s * 1.0, z * 1.0), (s * 3.4, z * 3.4), 0.14);
    }
    c.paint(yellow());
    for s in [-1.0, 1.0] {
        for k in 0..3 {
            let x = s * (4.9 + k as f32 * 0.85);
            line(c, y, (x, 0.0), (x + s * 0.75, 1.3), 0.32);
            line(c, y, (x, 0.0), (x + s * 0.75, -1.3), 0.32);
        }
    }
    for s in [-1.0, 1.0] {
        stripes(c, -5.6, 5.6, s * (z - 0.42), 0.34, yellow());
        c.set(v(s * (x - 0.42), 0.0, 0.0), turn(PI / 2.0, 0.0, 0.0), |c| stripes(c, -3.6, 3.6, 0.0, 0.34, yellow()));
    }
    // Lamps let into the edge.
    for k in 0..28 {
        let t = k as f32 / 28.0 * 4.0;
        let along = t.fract() * 2.0 - 1.0;
        let at = match t as usize {
            0 => v(along * (x - 1.5), G, z - 0.16),
            1 => v(x - 0.16, G, -along * (z - 1.5)),
            2 => v(-along * (x - 1.5), G, -z + 0.16),
            _ => v(-x + 0.16, G, along * (z - 1.5)),
        };
        c.paint(iron_grey() * 0.6).turned(at, Vec3::Y, &[(0.0, 0.14), (0.08, 0.11)], 8);
        c.glow().turned(at + Vec3::Y * 0.08, Vec3::Y, &[(0.0, 0.08), (0.07, 0.06), (0.1, 0.0)], 8);
    }
    // The hut, its beacon turning, and a dish that finds the plane.
    let r = [-8.3, -5.9, -5.3, -3.7];
    c.bevel = 0.05;
    c.paint(rgb(0.33, 0.37, 0.27));
    body(c, r, G, 2.25);
    c.paint(iron_grey());
    body(c, grown(r, 0.12), 2.2, 2.42);
    c.bevel = 0.0;
    wall(c, r, 0, |c, _| {
        door(c, 0.65, iron_grey());
        panes(c, -1.0, 0.0, 1.55, 0.6, 2, 12);
    });
    wall(c, r, 1, |c, _| panes(c, -0.5, 0.5, 1.55, 0.6, 2, 14));
    c.bevel = 0.03;
    c.team().cuboid(v(-7.1, 1.05, -3.68), v(0.9, 0.3, 0.08));
    dish(c, v(-7.6, 2.42, -4.6), 0.7, cream(), 0.8);
    aerial(c, v(-6.3, 2.42, -5.0), 2.0);
    // What the last loads came in: crates, a folded canopy, drums.
    crate_(c, v(7.9, G, -5.0), 0.2, 0.95, rgb(0.42, 0.33, 0.20));
    crate_(c, v(7.0, G, -5.3), -0.3, 0.75, rgb(0.33, 0.35, 0.21));
    crate_(c, v(7.85, G + 0.86, -5.05), -0.1, 0.65, rgb(0.33, 0.35, 0.21));
    c.matte(rgb(0.62, 0.60, 0.52));
    for (k, (x, z)) in [(7.6, -3.9), (8.2, -3.7), (7.9, -3.5)].into_iter().enumerate() {
        c.lump(v(x, G + 0.2, z), turn(k as f32, 0.0, 0.0), v(0.95, 0.45, 0.75), 9);
    }
    barrel(c, -8.3, 5.0, oxide());
    barrel(c, -7.6, 5.3, rgb(0.27, 0.38, 0.46));
    for (sx, sz, yaw) in [(1.0, 1.0, -2.2), (-1.0, 1.0, 2.2), (1.0, -1.0, -0.9), (-1.0, -1.0, 0.9)] {
        floodlight(c, v(sx * 8.65, G, sz * 5.6), 3.4, yaw);
    }
    sock(c, v(8.5, G, 4.4), 2.8, rgb(0.72, 0.25, 0.08));
    flag(c, v(-8.75, G, 3.6), 5.0);
    Finish { dusty: 0.45, reach: 2.0, ..plain() }
}

/// A fat green rocket over its shaft, a grin painted round its nose, in a scaffold of whatever was at
/// hand; and beside it the vats of what it is filled with, on hoses.
pub(super) fn rocket_silo(c: &mut Clay) -> Finish {
    apron(c, [-4.3, 4.3, -4.4, 4.4], 0.9);
    let green = rgb(0.24, 0.40, 0.20);
    let shaft = v(0.5, G, 0.4);
    // The collar, striped for danger, and the dark under the engine.
    c.bevel = 0.05;
    concrete(c, 0.62).turned(shaft, Vec3::Y, &[(0.0, 3.0), (0.45, 2.8), (0.55, 2.5), (0.55, 1.75), (0.1, 1.75)], 28);
    for k in 0..14 {
        c.paint(if k % 2 == 0 { yellow() } else { rgb(0.08, 0.08, 0.08) });
        c.set(shaft + Vec3::Y * 0.55, turn(k as f32 * TAU / 14.0, 0.0, 0.0), |c| {
            c.cuboid(v(0.0, 0.03, 2.15), v(0.92, 0.06, 0.55));
        });
    }
    c.matte(rgb(0.02, 0.03, 0.02)).turned(shaft + Vec3::Y * 0.12, Vec3::Y, &[(0.0, 1.8), (0.04, 1.8)], 24);
    // The rocket: a bell, a body, a team band, a blunt nose.
    let foot = shaft + Vec3::Y * 0.5;
    c.metal(iron_grey()).turned(foot, Vec3::Y, &[(0.0, 0.85), (0.5, 0.5), (0.9, 0.45)], 18);
    c.paint(green);
    let r = 1.12;
    let hull = [
        (0.8, r * 0.85),
        (1.1, r),
        (5.4, r),
        (6.3, r * 0.93),
        (7.1, r * 0.72),
        (7.7, r * 0.42),
        (8.0, 0.1),
        (8.05, 0.0),
    ];
    c.turned(foot, Vec3::Y, &hull, 24);
    c.team().turned(foot + Vec3::Y * 2.3, Vec3::Y, &[(0.0, r + 0.02), (0.7, r + 0.02)], 24);
    c.paint(cream()).turned(foot + Vec3::Y * 4.3, Vec3::Y, &[(0.0, r + 0.02), (0.16, r + 0.02)], 24);
    for k in 0..4 {
        c.set(foot, turn(PI / 4.0 + k as f32 * PI / 2.0, 0.0, 0.0), |c| {
            c.paint(oxide()).tapered(0.25, [-0.06, 0.06, 0.85, 2.0], 2.7, [-0.06, 0.06, 0.95, 1.15]);
        });
    }
    // The grin: two rows of teeth on a red gum, toward the front, and a small mean eye either side.
    let mouth = foot + Vec3::Y * 5.0;
    for k in 0..9 {
        let a = (k as f32 - 4.0) * 0.24;
        c.set(mouth, turn(a, 0.0, 0.0), |c| {
            c.matte(rgb(0.42, 0.05, 0.05)).cuboid(v(0.0, 0.0, r + 0.0), v(0.3, 0.62, 0.06));
            c.matte(rgb(0.85, 0.82, 0.70));
            c.cuboid(v(0.0, 0.2, r + 0.03), v(0.19, 0.2, 0.05));
            c.cuboid(v(0.0, -0.2, r + 0.03), v(0.19, 0.2, 0.05));
        });
    }
    for a in [-0.62, 0.62] {
        c.set(mouth + Vec3::Y * 0.78, turn(a, 0.0, 0.0), |c| {
            c.matte(rgb(0.85, 0.82, 0.70)).cuboid(v(0.0, 0.0, r + 0.01), v(0.42, 0.24, 0.06));
            c.matte(rgb(0.04, 0.04, 0.04)).cuboid(v(0.0, -0.02, r + 0.04), v(0.14, 0.16, 0.05));
        });
    }
    // The scaffold behind it: poles, planks, a ladder, and arms that hold the thing upright.
    let back = v(0.5, G, -2.9);
    c.metal(oxide());
    for (x, z) in [(-1.1, -0.7), (1.1, -0.7), (1.1, 0.7), (-1.1, 0.7)] {
        c.rod(back + v(x, 0.0, z), back + v(x, 7.4, z), 0.09, 6);
    }
    for k in 0..4 {
        let y = 1.2 + k as f32 * 1.9;
        c.metal(oxide());
        for z in [-0.7, 0.7] {
            c.rod(back + v(-1.1, y, z), back + v(1.1, y, z), 0.06, 5);
            c.rod(back + v(-1.1, y - 1.1, z), back + v(1.1, y, z), 0.045, 5);
        }
        c.matte(rgb(0.36, 0.26, 0.15));
        for p in 0..4 {
            c.cuboid(back + v(-0.05 + 0.05 * (p % 2) as f32, y + 0.08, -0.52 + p as f32 * 0.35), v(2.5, 0.07, 0.3));
        }
    }
    c.metal(iron_grey());
    for y in [3.2, 5.1] {
        for x in [-0.75, 0.75] {
            c.rod(back + v(x, y, 0.6), back + v(x * 1.25, y, 2.9), 0.08, 6);
        }
    }
    for s in [-0.22, 0.22] {
        c.rod(back + v(1.35 + s, 0.0, 1.0), back + v(1.35 + s, 6.9, 0.8), 0.035, 4);
    }
    for k in 0..15 {
        let y = 0.4 + k as f32 * 0.44;
        c.rod(back + v(1.13, y, 1.0 - 0.029 * y), back + v(1.57, y, 1.0 - 0.029 * y), 0.025, 4);
    }
    // The vats, their brew glowing under a lid that does not fit.
    for (k, (x, z, h)) in [(-3.2, 1.9, 1.7), (-3.2, -0.3, 2.1), (-3.0, -2.6, 1.5)].into_iter().enumerate() {
        let at = v(x, G, z);
        c.paint([cream() * 0.8, oxide(), cream() * 0.7][k]);
        c.turned(at, Vec3::Y, &[(0.0, 0.92), (0.1, 0.98), (h, 0.98), (h + 0.04, 0.84), (h - 0.2, 0.84)], 18);
        c.glow().turned(at + Vec3::Y * (h - 0.18), Vec3::Y, &[(0.0, 0.84), (0.04, 0.84)], 16);
        c.metal(iron_grey());
        for y in [0.4, h - 0.35] {
            hoop(c, at + Vec3::Y * y, Vec3::Y, 1.0, 0.1);
        }
        c.set(at + v(0.3, h + 0.16, 0.25), turn(0.4, 0.22, 0.0), |c| {
            c.turned(Vec3::ZERO, Vec3::Y, &[(0.0, 0.8), (0.06, 0.8)], 14);
        });
        c.matte(rgb(0.07, 0.07, 0.07));
        c.wire(
            &[at + v(0.95, 0.5, 0.0), at + v(1.5, 0.15, 0.2), v(-1.0, G + 0.9, 0.5), v(-0.5, G + 2.6, 0.4)],
            0.09,
            8,
        );
    }
    floodlight(c, v(3.9, G, -3.9), 3.4, -PI / 4.0);
    floodlight(c, v(3.9, G, 3.9), 2.8, -PI * 0.75);
    flag(c, v(3.7, G, 0.3), 4.6);
    Finish { dusty: 0.6, reach: 2.0, ..plain() }
}
