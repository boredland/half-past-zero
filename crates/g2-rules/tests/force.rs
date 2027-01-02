//! Orders beyond the plain ones, as Zero Hour has them: fire at a spot or at one's own, one man out of
//! many, scatter, and planes on guard.

mod common;

use common::*;
use g2_rules::ids::*;
use g2_rules::rules;
use g2_sim::command::Aim;
use g2_sim::entity::FlightPhase;
use g2_sim::mission::Force;
use g2_sim::world::Event;
use g2_sim::{CommandKind, DefId, EntityId, Faction, Fx, Order, Reject, Vec2, World};

fn scene(forces: &[(u8, DefId, i64, i64)]) -> Stage {
    let mut all = vec![Force::new(0, EU_CC, 40, 360), Force::new(1, GLA_CC, 360, 40)];
    all.extend(forces.iter().map(|&(p, d, x, y)| Force::new(p, d, x, y)));
    stage(&[Faction::Eu, Faction::Gla], all)
}

fn hp(w: &World, id: EntityId) -> i32 {
    w.entity(id).map_or(0, |e| e.hp)
}

/// Artillery shells a spot nobody is seen at, drives into reach first, and doesn't stop by itself.
/// Whoever stands there is hurt, of its own side too.
#[test]
fn a_spot_is_shelled_until_told_otherwise() {
    let mut s = scene(&[(0, EU_HOWITZER, 100, 200), (0, EU_RANGER, 200, 200), (0, EU_DOZER, 200, 320)]);
    let w = &mut s.w;
    let (gun, man) = (first(w, P0, EU_HOWITZER), first(w, P0, EU_RANGER));
    let (at, whole) = (w.entity(man).unwrap().pos, hp(w, man));
    assert_eq!(order(w, P0, CommandKind::AttackGround { units: vec![gun], at }), vec![]);
    until(w, 60 * S, "it hits him", |w| hp(w, man) < whole);
    let mut shots = 0;
    for _ in 0..40 * S {
        w.step();
        shots += w.events().iter().filter(|e| matches!(e, Event::Fired { shooter, .. } if *shooter == gun)).count();
    }
    assert!(shots > 1, "once more at least: {shots}");
    assert_eq!(w.entity(gun).unwrap().order, Order::AttackGround { at });
    assert_eq!(order(w, P0, CommandKind::Stop { units: vec![gun] }), vec![]);
    assert_eq!(w.entity(gun).unwrap().order, Order::Idle);
    // Somebody without a gun has nothing to fire there.
    let dozer = first(w, P0, EU_DOZER);
    assert_eq!(order(w, P0, CommandKind::AttackGround { units: vec![dozer], at }), vec![Reject::CannotAttack]);
    s.replays();
}

/// A plane drops its load on the spot and comes home.
#[test]
fn a_plane_bombs_a_spot_and_lands() {
    let mut s = scene(&[(0, EU_AIRFIELD, 100, 300), (0, EU_BOMBER, 110, 260), (1, GLA_BARRACKS, 230, 200)]);
    let w = &mut s.w;
    let (plane, target) = (first(w, P0, EU_BOMBER), first(w, P1, GLA_BARRACKS));
    let whole = hp(w, target);
    let at = w.entity(target).unwrap().pos;
    assert_eq!(order(w, P0, CommandKind::AttackGround { units: vec![plane], at }), vec![]);
    until(w, 90 * S, "the bomb", |w| hp(w, target) < whole);
    until(w, 90 * S, "home", |w| {
        w.entity(plane).unwrap().flight.is_some_and(|f| matches!(f.phase, FlightPhase::Parked { .. }))
    });
    s.replays();
}

/// On its way to an attack and for two seconds after nobody hits a bomber, whatever they fire; one that only passes
/// over them is shot down, and so is a fighter that attacks.
#[test]
fn a_bomber_cannot_be_hit_in_its_attack() {
    for (def, attacks) in [(EU_BOMBER, true), (EU_BOMBER, false), (EU_FIGHTER, true)] {
        let mut s = scene(&[
            // Without one it would break up once its bomb is gone.
            (0, EU_AIRFIELD, 100, 330),
            (0, def, 105, 295),
            // It sees the target for the plane.
            (0, EU_DOZER, 225, 165),
            (1, GLA_BARRACKS, 200, 200),
            (1, APA_GATLING, 170, 225),
            (1, GLA_ROCKET_SITE, 205, 240),
            (1, GLA_RPG, 190, 225),
            (1, GLA_RPG, 175, 245),
        ]);
        let w = &mut s.w;
        let (plane, target) = (first(w, P0, def), first(w, P1, GLA_BARRACKS));
        let at = w.entity(target).unwrap().pos;
        let go = match attacks {
            true => CommandKind::Attack { units: vec![plane], target },
            false => CommandKind::Move { units: vec![plane], target: at },
        };
        assert_eq!(order(w, P0, go), vec![]);
        let (mut whole, mut shots) = (w.entity(plane).unwrap().hp, 0);
        let most = whole;
        // Until the bomb has fallen and two seconds on; the others are long hit by then.
        let mut left = None;
        for _ in 0..30 * S {
            w.step();
            let gone = w.entity(plane).is_none_or(|e| e.clip_spent > 0);
            left = if gone { left.or(Some(2 * S)) } else { left };
            left = left.map(|l| l - 1);
            shots += w.events().iter().filter(|e| matches!(e, Event::Loosed { target: Some(t), .. } | Event::Hit { target: t, .. } if *t == plane)).count();
            whole = whole.min(hp(w, plane));
            if left == Some(0) {
                break;
            }
        }
        assert!(shots > 5, "they fire at it: {shots}");
        let sneaks = def == EU_BOMBER && attacks;
        assert_eq!(whole == most, sneaks, "{whole} of {most}");
        if sneaks {
            until(w, 30 * S, "a hit on the way home", |w| hp(w, plane) < most);
        }
        s.replays();
    }
}

/// An own building falls to one's own tank only by that order, and it earns nothing.
#[test]
fn ones_own_can_be_attacked_on_purpose() {
    let mut s = scene(&[(0, EU_AEGIS, 170, 200), (0, EU_POWER, 200, 200), (1, GLA_BARRACKS, 300, 300)]);
    let w = &mut s.w;
    let (tank, target, other) = (first(w, P0, EU_AEGIS), first(w, P0, EU_POWER), first(w, P1, GLA_BARRACKS));
    let units = vec![tank];
    assert_eq!(order(w, P0, CommandKind::Attack { units: units.clone(), target }), vec![Reject::CannotAttack]);
    let force = |target| CommandKind::ForceAttack { units: units.clone(), target };
    assert_eq!(order(w, P0, force(other)), vec![Reject::CannotAttack], "an enemy is attacked as ever");
    assert_eq!(order(w, P0, force(tank)), vec![Reject::CannotAttack], "not itself");
    assert_eq!(order(w, P0, force(target)), vec![]);
    until(w, 120 * S, "it falls", |w| hp(w, target) <= 0);
    run(w, 2);
    let e = w.entity(tank).unwrap();
    assert_eq!((e.order, e.experience, w.stats(P0).kills), (Order::Idle, 0, 0));
    s.replays();
}

/// One man gets out of a full carrier, the others stay; a stranger can't call him.
#[test]
fn one_man_gets_out() {
    let mut s = scene(&[(0, EU_APC, 200, 200), (0, EU_RANGER, 210, 190), (0, EU_ROCKETS, 210, 210)]);
    let w = &mut s.w;
    let (apc, man, other) = (first(w, P0, EU_APC), first(w, P0, EU_RANGER), first(w, P0, EU_ROCKETS));
    order(w, P0, CommandKind::Garrison { units: vec![man, other], container: apc });
    until(w, 30 * S, "aboard", |w| w.occupants(apc).len() == 2);
    let out = CommandKind::LetOut { units: vec![man], container: apc };
    assert_eq!(order(w, P1, out.clone()), vec![Reject::CannotGarrison]);
    assert_eq!(order(w, P0, out.clone()), vec![]);
    run(w, S);
    assert_eq!(w.occupants(apc), vec![other]);
    assert_eq!(order(w, P0, out), vec![Reject::CannotGarrison], "he is out already");
    s.replays();
}

/// Everybody moves four of their own radii away from the middle of them all.
#[test]
fn they_scatter() {
    let at = [(195, 195), (205, 195), (200, 206)];
    let mut s = scene(&at.map(|(x, y)| (0, EU_ROCKETS, x, y)));
    let w = &mut s.w;
    let men = all(w, P0, EU_ROCKETS);
    let before: Vec<Vec2> = men.iter().map(|&m| w.entity(m).unwrap().pos).collect();
    let sum = before.iter().fold(Vec2::ZERO, |s, &p| s + p);
    let middle = Vec2::new(sum.x / Fx::from_int(3), sum.y / Fx::from_int(3));
    assert_eq!(order(w, P0, CommandKind::Scatter { units: men.clone() }), vec![]);
    until(w, 20 * S, "there", |w| men.iter().all(|&m| w.entity(m).unwrap().order == Order::Idle));
    let far = rules().def(EU_ROCKETS).radius * Fx::from_int(4);
    for (&m, from) in men.iter().zip(before) {
        let to = w.entity(m).unwrap().pos;
        assert!((to.distance(from) - far).abs() < Fx::from_int(1), "{:?} of {far:?}", to.distance(from));
        assert!(to.distance(middle) > from.distance(middle) + far - Fx::from_int(1), "away from the others");
    }
    s.replays();
}

/// A fighter on guard circles over its post, goes for what flies there, comes home for more and is back
/// at its post by itself.
#[test]
fn a_fighter_keeps_watch() {
    let mut s = scene(&[(0, EU_AIRFIELD, 60, 300), (0, EU_FIGHTER, 60, 260)]);
    let w = &mut s.w;
    let plane = first(w, P0, EU_FIGHTER);
    let post = Vec2::from_int(180, 220);
    let what = Aim::Point(post);
    assert_eq!(order(w, P0, CommandKind::GuardAir { units: vec![plane], what }), vec![]);
    let near = |w: &World| w.entity(plane).unwrap().pos.distance(post) < Fx::from_int(60);
    until(w, 60 * S, "at its post", near);
    for _ in 0..40 * S {
        w.step();
        assert!(near(w), "it wandered off");
    }
    assert!(w.entity(plane).unwrap().flight.unwrap().aloft(), "no rest");
    s.replays();
}

/// Told to watch the sky alone it leaves a tank be; on plain guard it doesn't. Out of missiles it goes
/// home to load, and returns.
#[test]
fn a_guard_against_aircraft_spares_the_ground() {
    for air in [true, false] {
        let mut s = scene(&[
            (0, EU_AIRFIELD, 60, 300),
            (0, EU_FIGHTER, 60, 260),
            (1, GLA_SCORPION, 190, 220),
            (1, GLA_SCORPION, 175, 240),
            (1, GLA_SCORPION, 200, 205),
        ]);
        let w = &mut s.w;
        let (plane, tanks) = (first(w, P0, EU_FIGHTER), all(w, P1, GLA_SCORPION));
        let health = |w: &World| tanks.iter().map(|&t| hp(w, t)).sum::<i32>();
        let (whole, what) = (health(w), Aim::Point(Vec2::from_int(180, 220)));
        let units = vec![plane];
        let kind = if air { CommandKind::GuardAir { units, what } } else { CommandKind::Guard { units, what } };
        assert_eq!(order(w, P0, kind), vec![]);
        run(w, 30 * S);
        assert_eq!(health(w) < whole, !air);
        if !air {
            let parked =
                |w: &World| matches!(w.entity(plane).unwrap().flight.unwrap().phase, FlightPhase::Parked { .. });
            until(w, 60 * S, "home for more", parked);
            until(w, 60 * S, "off again", |w| w.entity(plane).unwrap().flight.unwrap().aloft());
            assert!(matches!(w.entity(plane).unwrap().order, Order::Guard { .. }));
        }
        s.replays();
    }
}

/// Only fighters can be told to watch the sky alone.
#[test]
fn a_bomber_does_not_guard_the_sky() {
    let mut w = scene(&[(0, EU_AIRFIELD, 60, 300), (0, EU_BOMBER, 60, 260)]).w;
    let (units, what) = (vec![first(&w, P0, EU_BOMBER)], Aim::Point(Vec2::from_int(180, 220)));
    let kind = CommandKind::GuardAir { units, what };
    assert_eq!(order(&mut w, P0, kind), vec![Reject::CannotAttack]);
}
