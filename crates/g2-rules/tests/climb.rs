//! The EU's Commando, the GLA's Saboteur and the Combat Cycle get over cliffs; everybody else has to go round.
//! src: `Surfaces = CLIFF` of ColonelBurtonCliffLocomotor, SaboteurCliffLocomotor and CombatBikeCliffLocomotor in
//! Locomotor.ini; `Locomotor::moveTowardsPositionClimb`; `Pathfinder::examineNeighboringCells`.

mod common;

use common::*;
use g2_rules::crater_ridge;
use g2_rules::ids::*;
use g2_rules::rules;
use g2_sim::map::Heights;
use g2_sim::mission::Force;
use g2_sim::nav::Grid;
use g2_sim::{CommandKind, DefId, Faction, Fx, Order, Vec2, World};

/// A field with cliff where `cliff` says so of a point, and as high at each as `height` says.
fn field(cliff: impl Fn(i64, i64) -> bool, height: impl Fn(i64) -> i64, forces: &[Force]) -> World {
    let mut map = crater_ridge();
    let (w, h) = Grid::dims(map.width, map.height);
    let centre = |i: usize| Grid::centre((i % w) as i32, (i / w) as i32);
    map.terrain = (0..w * h).map(centre).map(|c| cliff(c.x.floor_int(), c.y.floor_int())).collect();
    map.cliffs = map.terrain.clone();
    let z = (0..201 * 201).map(|i| Fx::from_int(height(i % 201 * 2))).collect();
    map.heights = Heights { step: Fx::from_int(2), w: 201, h: 201, z };
    let mut all = vec![Force::new(0, EU_CC, 30, 370), Force::new(1, GLA_CC, 30, 30)];
    all.extend_from_slice(forces);
    stage_on(map, &[Faction::Eu, Faction::Gla], &[], all).w
}

/// A cliff right across the map, twice as high as it is wide.
fn wall(forces: &[Force]) -> World {
    field(|x, _| (190..210).contains(&x), |x| (x - 190).clamp(0, 20) * 2, forces)
}

fn at(w: &World, def: DefId) -> Vec2 {
    w.entities().find(|e| e.def == def).unwrap().pos
}

fn go(w: &mut World, units: &[(u8, DefId)], to: Vec2) {
    for &(p, d) in units {
        let player = g2_sim::PlayerId(p);
        let units = all(w, player, d);
        assert_eq!(order(w, player, CommandKind::Move { units, target: to }), vec![]);
    }
}

#[test]
fn three_get_over_a_cliff_and_the_others_do_not() {
    for (p, def, over) in [
        (0, EU_COMMANDO, true),
        (1, GLA_SABOTEUR, true),
        (1, GLA_CYCLE, true),
        (0, EU_RANGER, false),
        (1, GLA_AGENT, false),
        (1, GLA_TECHNICAL, false),
    ] {
        let mut w = wall(&[Force::new(p, def, 170, 200)]);
        let unit = first(&w, g2_sim::PlayerId(p), def);
        go(&mut w, &[(p, def)], Vec2::from_int(240, 200));
        until(&mut w, 120 * S, "there", |w| w.entity(unit).unwrap().order == Order::Idle);
        let x = at(&w, def).x.floor_int();
        assert_eq!(x > 230, over, "{def:?} at {x}");
        assert!(over || x < 192, "{def:?} at {x}");
    }
}

/// The cliff goes up two for every one, so those who climb by hand get on at an eighth of their 20 a second. The
/// Combat Cycle rides up at its 120.
#[test]
fn hands_are_slow_and_wheels_are_not() {
    for (p, def, second) in [(0, EU_COMMANDO, 20.0 / 8.0), (1, GLA_SABOTEUR, 20.0 / 8.0), (1, GLA_CYCLE, 120.0)] {
        let mut w = wall(&[Force::new(p, def, 150, 200)]);
        go(&mut w, &[(p, def)], Vec2::from_int(240, 200));
        until(&mut w, 30 * S, "on the cliff", |w| at(w, def).x > Fx::from_int(195));
        let from = at(&w, def);
        run(&mut w, 15);
        let went = at(&w, def).distance(from).to_f32();
        // Four of the original's units to one of ours.
        let want = second / 4.0 / 2.0;
        assert!((went - want).abs() < want * 0.1, "{def:?}: {went}, not {want}");
    }
}

/// Whoever rides the Combat Cycle, it gets over, with a Terrorist at half the speed.
/// src: `CombatBikeCliffLocomotor` and `CombatBikeTerroristCliffLocomotor` in Locomotor.ini.
#[test]
fn a_cycle_climbs_with_every_rider() {
    let riders = rules().def(GLA_CYCLE).riders;
    assert_eq!(riders.len(), 7);
    for &(rider, cycle) in riders {
        let climb = rules().def(cycle).climbs.expect("climbs");
        let slow = if rider == GLA_TERRORIST { 2 } else { 1 };
        assert_eq!(climb.speed[0].0 * slow, rules().def(GLA_CYCLE).climbs.unwrap().speed[0].0, "{rider:?}");
        let mut w = wall(&[Force::new(1, cycle, 170, 200)]);
        let unit = first(&w, P1, cycle);
        go(&mut w, &[(1, cycle)], Vec2::from_int(240, 200));
        until(&mut w, 60 * S, "there", |w| w.entity(unit).unwrap().order == Order::Idle);
        assert!(at(&w, cycle).x > Fx::from_int(230), "{rider:?}");
    }
}

/// Along a cliff a step counts nearly eight times, so there they go beside it.
#[test]
fn nobody_climbs_along_a_cliff() {
    let strip = |x: i64, y: i64| (120..280).contains(&x) && (196..206).contains(&y);
    let mut w = field(strip, |_| 0, &[Force::new(0, EU_COMMANDO, 110, 200)]);
    let unit = first(&w, P0, EU_COMMANDO);
    go(&mut w, &[(0, EU_COMMANDO)], Vec2::from_int(290, 200));
    let mut on = 0;
    until(&mut w, 120 * S, "there", |w| {
        on += w.on_cliff(at(w, EU_COMMANDO)) as u32;
        w.entity(unit).unwrap().order == Order::Idle
    });
    assert!(at(&w, EU_COMMANDO).x > Fx::from_int(280));
    // Its corner at most.
    assert!(on < S / 2, "{on} ticks on the cliff");
}

/// A group goes where all of it can, and each to where it can get itself.
#[test]
fn a_group_goes_where_the_others_can() {
    let mut w = wall(&[Force::new(0, EU_COMMANDO, 170, 200), Force::new(0, EU_RANGER, 165, 205).times(3)]);
    let units: Vec<_> = [all(&w, P0, EU_COMMANDO), all(&w, P0, EU_RANGER)].concat();
    let target = Vec2::from_int(200, 200);
    assert_eq!(order(&mut w, P0, CommandKind::Move { units: units.clone(), target }), vec![]);
    until(&mut w, 60 * S, "there", |w| units.iter().all(|&u| w.entity(u).unwrap().order == Order::Idle));
    assert!(units.iter().all(|&u| !w.on_cliff(w.entity(u).unwrap().pos)));
}
