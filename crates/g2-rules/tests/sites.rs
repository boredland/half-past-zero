//! Where a building may be put up (`World::may_build`).

mod common;

use common::*;
use g2_rules::ids::*;
use g2_rules::{crater_ridge, rules};
use g2_sim::map::Heights;
use g2_sim::mission::Force;
use g2_sim::{Angle, CommandKind, Faction, Fx, MapDef, Reject, Vec2, World};

fn forces(more: &[Force]) -> Vec<Force> {
    let mut all = vec![Force::new(0, EU_CC, 80, 80), Force::new(0, EU_DOZER, 80, 115), Force::new(1, GLA_CC, 320, 320)];
    all.extend(more.iter().cloned());
    all
}

fn put(w: &mut World, x: i64, y: i64) -> Vec<Reject> {
    let builder = first(w, P0, EU_DOZER);
    order(w, P0, CommandKind::Build { builder, def: EU_POWER, pos: Vec2::from_int(x, y), facing: Angle(0) })
}

#[test]
fn only_in_sight() {
    let mut s = stage(&[Faction::Eu, Faction::Gla], forces(&[]));
    let w = &mut s.w;
    let credits = w.player(P0).credits;
    assert_eq!(put(w, 230, 200), vec![Reject::OutOfSight]);
    // Nor does it tell what lies there.
    assert_eq!(put(w, 320, 320), vec![Reject::OutOfSight]);
    assert_eq!(w.player(P0).credits, credits);
    let dozer = first(w, P0, EU_DOZER);
    walk(w, dozer, Vec2::from_int(200, 200));
    assert_eq!(put(w, 230, 200), vec![]);
    s.replays();
}

/// Of the enemy's only whom one sees; one's own drive out of the way.
#[test]
fn not_on_an_enemy() {
    let more = [Force::new(1, GLA_TECHNICAL, 130, 110), Force::new(0, EU_RANGER, 80, 145)];
    let mut w = stage(&[Faction::Eu, Faction::Gla], forces(&more)).w;
    w.step();
    let spot = w.entity(first(&w, P1, GLA_TECHNICAL)).unwrap().pos;
    let at = |w: &World, p: Vec2| w.may_build(P0, Some(first(w, P0, EU_DOZER)), EU_POWER, p, Angle(0));
    assert_eq!(at(&w, spot), Err(Reject::InvalidPlacement));
    assert_eq!(w.check_placement(EU_POWER, spot, Angle(0)), Ok(()), "but for the enemy");
    assert_eq!(at(&w, Vec2::from_int(80, 145)), Ok(()));
}

#[test]
fn not_at_the_edge_of_the_map() {
    let w = stage(&[Faction::Eu, Faction::Gla], forces(&[])).w;
    let [across, _] = rules().def(EU_POWER).body.unwrap();
    let at = |x: Fx| w.check_placement(EU_POWER, Vec2::new(x, Fx::from_int(150)), Angle(0));
    assert_eq!(at(across + Fx::from_int(7)), Err(Reject::InvalidPlacement));
    assert_eq!(at(across + Fx::from_int(8)), Ok(()));
}

/// The ground under it may differ by Zero Hour's 10, which is 2.5 of ours: a slope that rises 1 in
/// `per` along x, from 120 on.
#[test]
fn only_on_level_ground() {
    let slope = |per: i64| {
        let step = Fx::from_ratio(5, 2);
        let z = (0..161 * 161).map(|i| Fx::from_ratio(((i % 161) * 5 / 2 - 120).max(0), per)).collect();
        let map = MapDef { heights: Heights { step, w: 161, h: 161, z }, ..crater_ridge() };
        stage_on(map, &[Faction::Eu, Faction::Gla], &[], forces(&[])).w
    };
    let [half, _] = rules().def(EU_POWER).body.unwrap();
    let wide = (half + half).floor_int();
    let at = |w: &World, x| w.check_placement(EU_POWER, Vec2::from_int(x, 150), Angle(0));
    let steep = slope(wide * 2 / 6);
    assert_eq!((at(&steep, 90), at(&steep, 230)), (Ok(()), Err(Reject::TooSteep)));
    assert_eq!(at(&slope(wide), 230), Ok(()));
}

/// A plateau all of cliffs is in sight, but no bulldozer gets there.
#[test]
fn only_where_the_builder_gets_to() {
    let mut map = crater_ridge();
    let (w, h) = g2_sim::nav::Grid::dims(map.width, map.height);
    let ring = |x: i64, y: i64| {
        let off = (x - 130).abs().max((y - 100).abs());
        (24..30).contains(&off)
    };
    map.terrain = (0..w * h).map(|i| ring((i % w) as i64 * 2 + 1, (i / w) as i64 * 2 + 1)).collect();
    let mut w = stage_on(map, &[Faction::Eu, Faction::Gla], &[], forces(&[])).w;
    assert_eq!(put(&mut w, 130, 100), vec![Reject::NoWayThere]);
    assert_eq!(put(&mut w, 80, 145), vec![]);
}

/// The computer builds where nothing is level all the same, as Zero Hour's does.
#[test]
fn a_computer_makes_do_with_a_slope() {
    let step = Fx::from_ratio(5, 2);
    let z = (0..161 * 161).map(|i| Fx::from_int((i % 161) * 5 / 4)).collect();
    let map = MapDef { heights: Heights { step, w: 161, h: 161, z }, ..crater_ridge() };
    let sides = [(Faction::Gla, None), (Faction::Eu, Some(g2_sim::AiLevel::Normal))];
    let forces = vec![Force::new(0, GLA_CC, 80, 80), Force::new(1, EU_CC, 320, 320), Force::new(1, EU_DOZER, 320, 285)];
    let mut w = seated(map, &sides, forces).w;
    until(&mut w, 60 * S, "a plant", |w| !all(w, P1, EU_POWER).is_empty());
    assert_eq!(w.check_placement(EU_POWER, Vec2::from_int(230, 150), Angle(0)), Err(Reject::TooSteep));
}
