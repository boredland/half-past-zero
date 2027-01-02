//! How a soldier stands and walks when his hands have nothing to do: his knees, what he does to pass
//! the time, his limp and his cheer.
//!
//! src: the `ConditionState`s of Zero Hour's soldiers (AmericaInfantry.ini and the others): standing,
//! a short clip over and over and now and then one of two longer ones (`AIRngr_STA 0 35`, `_IDA`, `_IDB`);
//! `REALLYDAMAGED` has its own clips for standing and walking (`_STB`, `_IDC`, `_RNB`);
//! `SPECIAL_CHEERING` (`_CHA`) is set for three seconds (`AIGroup::groupCheer`).

use std::f32::consts::TAU;

use crate::procanim::{Joints, Pose};
use crate::work::{Job, ease};

/// Radians a leg swings either way from the hip at a walk, and how far its knee bends as it comes
/// forward.
const LEG_SWING: f32 = 0.5;
const KNEE: f32 = 1.05;
/// How much of what his legs are shorter for, a stride apart, he goes down by; the rest is his
/// spring.
const SINKS: f32 = 0.55;
/// Thigh, and shin with the boot, as shares of the height of his hips.
const THIGH: f32 = 0.46;
const SHIN: f32 = 0.54;
/// Every so many seconds he may do something to pass the time.
const PASTIME: f32 = 9.0;
/// How long he cheers, and how many seconds after the first the last one starts.
pub const CHEER: f32 = 3.0;
pub const LATE: f32 = 0.5;

/// How much lower the hips, `hip` above the ground, are with the legs as `j` has them, so that the
/// longer one just stands on the ground.
fn sunk(j: &Joints, hip: f32) -> f32 {
    let long = |k: usize| THIGH * j.legs[k].cos() + SHIN * (j.legs[k] - j.knees[k]).cos();
    hip * (1.0 - long(0).max(long(1)))
}

/// A walk, `stride` radians into it.
fn walk(stride: f32, hurt: bool) -> Joints {
    let (sin, cos) = stride.sin_cos();
    // The knee bends while the leg comes forward.
    let knee = |fore: f32| 0.08 + KNEE * fore.max(0.0);
    let mut j =
        Joints { legs: [-LEG_SWING * sin, LEG_SWING * sin], knees: [knee(-cos), knee(cos)], ..Joints::default() };
    if hurt {
        // He drags the left leg, stiff, and comes down on the right one.
        j.legs[0] *= 0.45;
        j.knees[0] = 0.12 + 0.2 * (-cos).max(0.0);
        j.legs[1] = 0.8 * j.legs[1] + 0.06;
        j.lean = 0.1 * cos - 0.04;
        j.bow = 0.22 + 0.06 * cos;
    }
    j
}

/// What he does to pass the time at `t`, his own clock, standing idle for `idle` seconds: now and then
/// one of a few things, and never the middle of one.
fn pastime(t: f32, idle: f32, hurt: bool) -> Joints {
    let nth = (t / PASTIME).floor();
    let at = t - nth * PASTIME;
    // Any of them, in no order that shows.
    let pick = ((nth * 0.754_877_7).rem_euclid(1.0) * 8.0) as u32;
    let during = |a: f32, b: f32, gently: f32| ease(at, a, a + gently) - ease(at, b - gently, b);
    if at > idle {
        return Joints::default();
    }
    if hurt {
        // Holds his side.
        let bent = during(0.0, 4.0, 0.9);
        return if pick < 4 {
            Joints { bow: 0.25 * bent, twist: 0.25 * bent, ..Joints::default() }
        } else {
            Joints::default()
        };
    }
    match pick {
        // Looks round, left and then right.
        0 | 1 => {
            let twist = 0.6 * during(0.0, 2.0, 0.5) - 0.6 * during(2.0, 4.2, 0.6);
            Joints { twist, ..Joints::default() }
        }
        // Looks his gun over.
        2 | 3 => {
            let up = during(0.0, 3.2, 0.5);
            Joints { arms: 0.5 * up, dip: 0.4 * up, bow: 0.12 * up, twist: 0.1 * up, ..Joints::default() }
        }
        // Shakes one leg and then the other.
        4 => {
            let (left, right) = (during(0.0, 0.9, 0.4), during(0.9, 1.8, 0.4));
            let lean = 0.06 * (right - left);
            Joints { legs: [0.45 * left, 0.45 * right], knees: [0.95 * left, 0.95 * right], lean, ..Joints::default() }
        }
        // Goes down on his heels for a while.
        5 => {
            let down = during(0.0, 5.0, 0.7);
            Joints {
                legs: [1.05 * down, 0.75 * down],
                knees: [1.75 * down, 1.6 * down],
                bow: 0.3 * down,
                ..Joints::default()
            }
        }
        // Stretches.
        6 => {
            let up = during(0.0, 2.6, 0.9);
            Joints { arms: 1.5 * up, bow: -0.16 * up, ..Joints::default() }
        }
        _ => Joints::default(),
    }
}

/// His cheer, `t` seconds into it: both fists and what is in them up, and off his feet.
fn cheer(t: f32) -> Joints {
    let up = ease(t, 0.0, 0.3) - ease(t, CHEER - 0.4, CHEER);
    let beat = (t * TAU / 0.75).sin();
    let (air, bent) = (beat.max(0.0) * up, (-beat).max(0.0) * up);
    Joints {
        arms: (1.9 + 0.35 * beat) * up,
        bow: (0.1 * bent - 0.08) * up,
        legs: [0.35 * bent + 0.1 * air, 0.3 * bent - 0.15 * air],
        knees: [0.7 * bent + 0.2 * air, 0.6 * bent + 0.35 * air],
        down: -0.22 * air,
        ..Joints::default()
    }
}

/// How one of `k` men in pose `p` holds himself, `t` his own clock and `stride` radians into his
/// walk, his hips `hip` high.
pub fn joints(p: &Pose, k: u8, t: f32, stride: f32, hip: f32) -> Joints {
    let mut j = p.joints;
    let mut sinks = 1.0;
    if let Some(since) = p.cheer {
        j = cheer(since - LATE * (k as f32 * 0.618).fract());
    } else if p.pace > 0.0 {
        let w = walk(stride, p.hurt);
        j = Joints {
            legs: [0, 1].map(|k| j.legs[k] + w.legs[k]),
            knees: w.knees,
            bow: j.bow + w.bow,
            lean: w.lean,
            ..j
        };
        sinks = SINKS;
    } else if p.work.is_none() && (p.idle > 0.0 || p.hurt) {
        j = if p.idle > 0.0 { pastime(t, p.idle, p.hurt) } else { j };
        if p.hurt {
            // Bent, his weight on the good leg.
            let breath = 0.04 * (t * 2.0).sin();
            j.bow += if p.aiming { 0.1 } else { 0.24 } + breath;
            j.lean -= 0.05;
            j.legs[0] += 0.14;
            j.knees[0] += 0.35;
            j.knees[1] += 0.12;
        }
    } else if p.work.is_none_or(|w| w.job == Job::Hack) {
        return j;
    }
    j.down += sinks * sunk(&j, hip);
    j
}

/// How one looks on a model sheet (`--working`) who does `what`, `t` seconds into it.
pub fn posed(what: &str, t: f32) -> Option<Pose> {
    let p = Pose { t, fired: 1e3, unit: true, ..Pose::default() };
    Some(match what {
        "walk" => Pose { pace: 4.0, ..p },
        "limp" => Pose { pace: 2.5, hurt: true, ..p },
        "hurt" => Pose { hurt: true, ..p },
        "idle" => Pose { idle: 1e3, ..p },
        "cheer" => Pose { cheer: Some(t), ..p },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Limb, Motion, Part, parts_for};
    use crate::procanim::place;
    use bevy::prelude::*;

    fn standing() -> Pose {
        Pose { fired: 1e3, unit: true, ..default() }
    }

    /// All but the mob, which is a button: its people go by themselves.
    fn men() -> Vec<(&'static str, Vec<Part>)> {
        let rules = g2_rules::rules();
        rules
            .defs
            .iter()
            .filter(|d| crate::death::falls(d) && d.people.is_none())
            .map(|d| (d.name, parts_for(d)))
            .collect()
    }

    /// Where his shin `limb` and the sole under it are: the knee and the lowest point below it.
    fn shin(parts: &[Part], left: bool, p: &Pose) -> (Vec3, Vec3) {
        let find = |p: &&Part| match p.motion {
            Motion::Soldier { k: 0, limb: Limb::LeftShin(_), .. } => left,
            Motion::Soldier { k: 0, limb: Limb::RightShin(_), .. } => !left,
            _ => false,
        };
        let part = parts.iter().find(find).expect("a shin");
        let Motion::Soldier { limb: Limb::LeftShin(knee) | Limb::RightShin(knee), feet, .. } = part.motion else {
            unreachable!()
        };
        let rest = part.transform();
        let now = place(part.motion, &rest, p);
        let moved = |at: Vec3| now.transform_point(rest.compute_affine().inverse().transform_point3(at));
        (moved(knee), moved(Vec3::new(knee.x, feet.y, knee.z)))
    }

    /// Each has shins that hang from his knees, and walks with a foot on the ground and the other
    /// off it.
    #[test]
    fn knees_bend_and_feet_stay_on_the_ground() {
        for (name, parts) in men() {
            let hip = parts
                .iter()
                .find_map(|p| if let Motion::Soldier { hip, .. } = p.motion { Some(hip) } else { None })
                .unwrap();
            let (mut lifts, mut bends) = (0.0f32, 0.0f32);
            for k in 0..40 {
                let pose = Pose { t: k as f32 * 0.05, pace: 4.0, ..standing() };
                let sides = [true, false].map(|left| shin(&parts, left, &pose));
                let soles = sides.map(|(_, sole)| sole.y / hip);
                let low = soles[0].min(soles[1]);
                assert!((-0.08..0.12).contains(&low), "{name} {k}: {soles:?}");
                lifts = lifts.max(soles[0].max(soles[1]));
                let (knee, sole) = sides[0];
                bends = bends.max(((knee.z - sole.z) / hip).abs());
            }
            assert!(lifts > 0.15, "{name} lifts his feet {lifts}");
            assert!(bends > 0.2, "{name}'s shin swings {bends}");
        }
    }

    /// Nobody crawls. src: Zero Hour's Pathfinder runs upright (`AIPFDR_RNA`), and is hidden only while
    /// standing still.
    #[test]
    fn everybody_walks_upright() {
        for (name, parts) in men() {
            let head = |pose: &Pose| {
                let tops = parts.iter().filter(|p| matches!(p.motion, Motion::Soldier { k: 0, limb: Limb::Body, .. }));
                tops.map(|p| place(p.motion, &p.transform(), pose).translation.y).fold(0.0, f32::max)
            };
            let stands = head(&standing());
            for k in 0..20 {
                let walks = head(&Pose { t: k as f32 * 0.07, pace: 4.0, ..standing() });
                assert!(walks > 0.8 * stands, "{name}: {walks} of {stands}");
            }
        }
    }

    /// Nothing he does to pass the time begins or ends with a jerk, he does several things, and
    /// one who has only just stopped doesn't start in the middle of one.
    #[test]
    fn he_passes_the_time_smoothly() {
        let at = |t: f32, idle: f32| joints(&Pose { idle, ..standing() }, 0, t, 0.0, 1.0);
        let parts = |j: &Joints| [j.bow, j.legs[0], j.legs[1], j.knees[0], j.knees[1], j.arms, j.dip, j.twist, j.down];
        let mut seen = [0.0f32; 9];
        for k in 0..20_000 {
            let t = k as f32 / 60.0;
            let (a, b) = (parts(&at(t, 1e3)), parts(&at(t + 1.0 / 60.0, 1e3)));
            for ((a, b), seen) in a.iter().zip(&b).zip(&mut seen) {
                assert!((a - b).abs() < 0.12, "a jerk at {t}");
                *seen = seen.max(a.abs());
            }
            assert_eq!(at(t, t.rem_euclid(PASTIME) - 0.01).legs, [0.0; 2]);
        }
        assert!(seen.iter().all(|&s| s > 0.05), "{seen:?}");
    }

    /// At 35 % of his hit points he is bent and limps: the left leg hardly swings.
    #[test]
    fn the_hurt_limp() {
        let most = |hurt: bool, k: usize| {
            let of = |n: i32| walk(n as f32 * 0.1, hurt).legs[k].abs();
            (0..63).map(of).fold(0.0, f32::max)
        };
        assert!((most(false, 0) - most(false, 1)).abs() < 0.01);
        assert!(most(true, 0) < 0.6 * most(true, 1));
        let j = joints(&Pose { hurt: true, ..standing() }, 0, 0.0, 0.0, 1.0);
        assert!(j.bow > 0.15 && j.knees[0] > j.knees[1]);
    }

    /// In a match: a trooper shot at by rebels limps once he is down to 35 %, and when he has fallen and
    /// with him his side, they cheer, for as long as `CHEER` says.
    #[test]
    fn a_match_shows_who_is_hurt_and_who_has_won() {
        use crate::procanim::{Drive, drive};
        use crate::view::SimRef;
        let forces = ["0:EU Recon Trooper@200,200", "1:GLA Rebel@212,200", "1:GLA Rebel@212,206"];
        let forces = forces.iter().map(|f| crate::scene::force(f).unwrap()).collect();
        let sides = [g2_sim::Faction::Eu, g2_sim::Faction::Gla];
        let mut sim = crate::scene::set("Crater Ridge", sides, 1, forces).unwrap();
        (sim.fog, sim.speed) = (false, 0);
        let ids: Vec<_> = sim.world.entities().filter_map(|e| Some((e.id, e.owner?.0))).collect();
        let mut app = App::new();
        app.insert_resource(sim)
            .init_resource::<Time<Fixed>>()
            .init_resource::<Time<Real>>()
            .add_systems(Update, drive);
        let roots: Vec<_> = ids
            .iter()
            .map(|&(id, side)| {
                (id, side, app.world_mut().spawn((SimRef(id), Transform::default(), Drive::new(id))).id())
            })
            .collect();
        let mut limped = false;
        for _ in 0..3000 {
            app.world_mut().resource_mut::<crate::sim::Sim>().world.step();
            app.update();
            let sim = app.world().resource::<crate::sim::Sim>();
            for &(id, _, root) in &roots {
                let Some(e) = sim.world.entity(id) else { continue };
                let pose = app.world().get::<Drive>(root).unwrap().pose;
                assert_eq!(pose.hurt, e.hp as i64 * 100 <= sim.world.max_hp(e) as i64 * 35);
                limped |= pose.hurt;
                assert_eq!(pose.cheer.is_some(), sim.world.winner().is_some());
            }
            if sim.world.winner().is_some() {
                break;
            }
        }
        assert!(limped, "nobody was hurt");
        assert_eq!(app.world().resource::<crate::sim::Sim>().world.winner(), Some(g2_sim::PlayerId(1)));
        app.world_mut().resource_mut::<Time<Real>>().advance_by(std::time::Duration::from_secs_f32(CHEER + 2.0));
        app.update();
        let (_, _, rebel) = roots.iter().find(|r| r.1 == 1).unwrap();
        assert_eq!(app.world().get::<Drive>(*rebel).unwrap().pose.cheer, None);
    }

    /// He cheers for three seconds with his arms up, off the ground at times, and then stands as
    /// before.
    #[test]
    fn a_cheer_ends() {
        assert!((0..30).any(|k| cheer(k as f32 * 0.1).down < -0.15));
        assert!(cheer(1.0).arms > 1.0);
        for t in [-0.1, 0.0, CHEER, CHEER + 5.0] {
            let j = cheer(t);
            assert!(j.arms.abs() < 1e-4 && j.down.abs() < 1e-4, "{t}: {j:?}");
        }
    }
}
