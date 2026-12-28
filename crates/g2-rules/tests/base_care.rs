//! Selling buildings and repairing: constructors mend buildings, units mend at the building
//! that trains them.

mod common;

use common::*;
use g2_rules::ids::*;
use g2_rules::rules;
use g2_sim::command::Aim;
use g2_sim::mission::Force;
use g2_sim::sale::SALE_TICKS;
use g2_sim::world::SELL_PERCENT;
use g2_sim::{Angle, CommandKind, EntityId, Faction, Order, Reject, Vec2, World};

/// P1's tank drives up to `target`, shoots it below `hp` and drives off again.
fn wound(w: &mut World, tank: EntityId, target: EntityId, hp: i32) {
    let (home, at) = (w.entity(tank).unwrap().pos, w.entity(target).unwrap().pos);
    order(w, P1, CommandKind::Move { units: vec![tank], target: at + Vec2::from_int(35, 35) });
    until(w, 3_000, "in sight", |w| w.sees(P1, w.entity(target).unwrap()));
    assert_eq!(order(w, P1, CommandKind::Attack { units: vec![tank], target }), vec![]);
    until(w, 9_000, "wounded", |w| w.entity(target).unwrap().hp < hp);
    order(w, P1, CommandKind::Move { units: vec![tank], target: home });
    run(w, 450);
}

#[test]
fn a_sold_building_pays_half_and_refunds_its_queue() {
    let forces =
        vec![Force::new(0, EU_CC, 80, 80), Force::new(0, EU_BARRACKS, 140, 80), Force::new(1, EU_CC, 320, 320)];
    let mut w = stage(&[Faction::Eu; 2], forces).w;
    let barracks = first(&w, P0, EU_BARRACKS);
    let (credits, price) = (w.player(P0).credits, w.cost_of(EU_BARRACKS).credits);
    order(&mut w, P0, CommandKind::Train { producer: barracks, def: EU_RANGER });
    assert_eq!(order(&mut w, P1, CommandKind::Sell { building: barracks }), vec![Reject::NotOwner]);
    assert_eq!(order(&mut w, P0, CommandKind::Sell { building: barracks }), vec![]);
    assert_eq!(w.player(P0).credits, credits, "the soldier in full, and nothing yet for the building");
    assert_eq!(
        order(&mut w, P0, CommandKind::Train { producer: barracks, def: EU_RANGER }),
        vec![Reject::CannotProduce]
    );
    assert_eq!(order(&mut w, P0, CommandKind::Sell { building: barracks }), vec![Reject::CannotSell]);
    run(&mut w, SALE_TICKS);
    assert!(w.entity(barracks).is_none(), "it comes down in six seconds");
    assert_eq!(w.player(P0).credits, credits + price * SELL_PERCENT / 100, "half its price");
    assert_eq!(order(&mut w, P0, CommandKind::Sell { building: barracks }), vec![Reject::NoSuchEntity]);
}

#[test]
fn foundations_and_units_cannot_be_sold() {
    let mut w = World::new(&skirmish([Faction::Eu; 2], 10_000), rules());
    let dozer = first(&w, P0, EU_DOZER);
    assert_eq!(order(&mut w, P0, CommandKind::Sell { building: dozer }), vec![Reject::CannotSell]);
    let pos = Vec2::from_int(130, 100);
    assert_eq!(order(&mut w, P0, CommandKind::Build { builder: dozer, def: EU_POWER, pos, facing: Angle(0) }), vec![]);
    let site = first(&w, P0, EU_POWER);
    assert_eq!(order(&mut w, P0, CommandKind::Sell { building: site }), vec![Reject::CannotSell]);
    assert!(w.entity(site).is_some());
}

/// Everyone inside a sold tunnel steps out, unless another tunnel of the network stands.
#[test]
fn selling_a_tunnel_lets_its_infantry_out() {
    let forces = vec![
        Force::new(0, GLA_CC, 80, 80),
        Force::new(0, GLA_TUNNEL, 140, 80),
        Force::new(0, GLA_TUNNEL, 200, 190),
        Force::new(0, GLA_REBEL, 140, 95),
        Force::new(1, EU_CC, 320, 320),
    ];
    let mut w = stage(&[Faction::Gla, Faction::Eu], forces).w;
    let (tunnels, squad) = (all(&w, P0, GLA_TUNNEL), first(&w, P0, GLA_REBEL));
    let (a, b) = (tunnels[0], tunnels[1]);
    order(&mut w, P0, CommandKind::Garrison { units: vec![squad], container: a });
    until(&mut w, 600, "getting in", |w| w.entity(squad).unwrap().inside == Some(a));
    order(&mut w, P0, CommandKind::Sell { building: a });
    assert_eq!(w.entity(squad).unwrap().inside, Some(b), "still in the network");
    order(&mut w, P0, CommandKind::Sell { building: b });
    let e = w.entity(squad).expect("the soldier lives");
    assert!(e.inside.is_none() && e.hp > 0);
}

/// A crane mends a building at 2% of its hit points a second, two no faster than one, and
/// stops when it is whole; a whole building needs no one.
#[test]
fn a_constructor_mends_a_damaged_building() {
    let forces = vec![
        Force::new(0, APA_BARRACKS, 80, 80),
        Force::new(0, APA_CRANE, 80, 110).times(2),
        Force::new(1, GLA_CC, 320, 320),
        Force::new(1, GLA_SHRAPNEL_TANK, 280, 280),
    ];
    let mut w = stage(&[Faction::Apa, Faction::Gla], forces).w;
    let (post, cranes) = (first(&w, P0, APA_BARRACKS), all(&w, P0, APA_CRANE));
    let mend = CommandKind::Repair { units: cranes.clone(), target: post };
    assert_eq!(order(&mut w, P0, mend.clone()), vec![Reject::CannotRepair]);
    let max = w.max_hp(w.entity(post).unwrap());
    let tank = first(&w, P1, GLA_SHRAPNEL_TANK);
    wound(&mut w, tank, post, max / 2);
    assert_eq!(order(&mut w, P0, mend), vec![]);
    // At a corner of the barracks' box the middles are further apart than at its side.
    let corner = |d| {
        let [wide, long] = rules().def(d).body.unwrap();
        Vec2::new(wide, long).length()
    };
    let near = corner(APA_BARRACKS) + corner(APA_CRANE);
    until(&mut w, 900, "at work", |w| {
        cranes.iter().all(|&d| w.entity(d).unwrap().pos.distance(w.entity(post).unwrap().pos) <= near)
    });
    // Up to the wall, out of a turn.
    run(&mut w, 30);
    let before = w.entity(post).unwrap().hp;
    run(&mut w, 150);
    assert_eq!(w.entity(post).unwrap().hp - before, 5 * (max * 2 / 100), "five seconds at 2%, one crane's worth");
    until(&mut w, 1_500, "whole again", |w| w.entity(post).unwrap().hp == max);
    w.step();
    assert!(cranes.iter().all(|&c| w.entity(c).unwrap().order == Order::Idle), "done");
}

/// A constructor with nothing to do for five seconds mends a damaged building within 37 of it by itself,
/// but none farther away, and none while it holds its ground.
#[test]
fn an_idle_constructor_mends_what_is_near() {
    for (faction, def, post) in [(Faction::Eu, EU_DOZER, EU_BARRACKS), (Faction::Gla, GLA_WORKER, GLA_BARRACKS)] {
        let forces = vec![
            Force::new(0, post, 80, 80),
            Force::new(0, def, 80, 180),
            Force::new(1, GLA_CC, 320, 320),
            Force::new(1, GLA_SHRAPNEL_TANK, 280, 280),
        ];
        let mut s = stage(&[faction, Faction::Gla], forces);
        let w = &mut s.w;
        let (post, dozer) = (first(w, P0, post), first(w, P0, def));
        let max = w.max_hp(w.entity(post).unwrap());
        let tank = first(w, P1, GLA_SHRAPNEL_TANK);
        wound(w, tank, post, max / 2);
        walk(w, dozer, Vec2::from_int(80, 125));
        run(w, 12 * S);
        assert_eq!(w.entity(dozer).unwrap().order, Order::Idle, "too far away");
        walk(w, dozer, Vec2::from_int(80, 112));
        order(w, P0, CommandKind::Hold { units: vec![dozer] });
        run(w, 12 * S);
        assert!(!matches!(w.entity(dozer).unwrap().order, Order::Repair { .. }), "told to stay");
        order(w, P0, CommandKind::Stop { units: vec![dozer] });
        run(w, 4 * S);
        assert_eq!(w.entity(dozer).unwrap().order, Order::Idle, "not at once");
        run(w, 2 * S);
        assert_eq!(w.entity(dozer).unwrap().order, Order::Repair { target: post });
        until(w, 90 * S, "whole again", |w| w.entity(post).unwrap().hp == max);
        s.replays();
    }
}

/// A damaged one doesn't go to be repaired unasked: only a building's damage is work.
#[test]
fn an_idle_constructor_leaves_its_own_damage() {
    let forces = vec![
        Force::new(0, EU_CC, 80, 80),
        Force::new(0, EU_DOZER, 80, 112),
        Force::new(1, GLA_CC, 320, 320),
        Force::new(1, GLA_SHRAPNEL_TANK, 280, 280),
    ];
    let mut w = stage(&[Faction::Eu, Faction::Gla], forces).w;
    let (dozer, tank) = (first(&w, P0, EU_DOZER), first(&w, P1, GLA_SHRAPNEL_TANK));
    let (max, at) = (w.max_hp(w.entity(dozer).unwrap()), w.entity(dozer).unwrap().pos);
    wound(&mut w, tank, dozer, max);
    run(&mut w, 12 * S);
    let e = w.entity(dozer).unwrap();
    assert!(e.hp < max);
    assert_eq!((e.pos, e.order), (at, Order::Idle));
}

/// With nothing to mend it clears the enemy's mines, once its side sees them, and comes to no harm.
#[test]
fn an_idle_constructor_clears_mines() {
    let forces = vec![
        Force::new(0, EU_CC, 40, 40),
        Force::new(0, EU_DOZER, 200, 100),
        Force::new(1, AOC_CC, 370, 370),
        Force::new(1, AOC_BABUSHKA, 200, 240),
    ];
    let mut s = stage(&[Faction::Eu, Faction::Aoc], forces);
    let w = &mut s.w;
    let (dozer, drone) = (first(w, P0, EU_DOZER), first(w, P1, AOC_BABUSHKA));
    let slot = rules().def(AOC_BABUSHKA).abilities.iter().position(|a| a.name == "Lay Mines").unwrap() as u8;
    let aim = Aim::Point(Vec2::from_int(200, 200));
    assert_eq!(order(w, P1, CommandKind::Ability { units: vec![drone], slot, aim }), vec![]);
    until(w, 10 * S, "mines", |w| !w.mines().is_empty());
    walk(w, drone, Vec2::from_int(340, 340));
    walk(w, dozer, Vec2::from_int(200, 170));
    let full = w.entity(dozer).unwrap().hp;
    until(w, 60 * S, "the mines cleared", |w| w.mines().is_empty());
    assert_eq!(w.entity(dozer).unwrap().hp, full);
    s.replays();
}

/// A damaged tank mends in about 5 s at a war factory, and nowhere else.
#[test]
fn a_tank_mends_at_the_war_factory() {
    let forces = vec![
        Force::new(0, APA_BARRACKS, 60, 80),
        Force::new(0, APA_FACTORY, 110, 120),
        Force::new(0, APA_WARLORD, 160, 160),
        Force::new(1, GLA_CC, 320, 320),
        Force::new(1, GLA_SHRAPNEL_TANK, 280, 280),
    ];
    let mut w = stage(&[Faction::Apa, Faction::Gla], forces).w;
    let (tank, enemy) = (first(&w, P0, APA_WARLORD), first(&w, P1, GLA_SHRAPNEL_TANK));
    let max = w.max_hp(w.entity(tank).unwrap());
    wound(&mut w, enemy, tank, max * 3 / 4);
    let at = |target| CommandKind::Repair { units: vec![tank], target };
    let (barracks, factory) = (first(&w, P0, APA_BARRACKS), first(&w, P0, APA_FACTORY));
    assert_eq!(order(&mut w, P0, at(barracks)), vec![Reject::CannotRepair]);
    assert_eq!(order(&mut w, P0, at(factory)), vec![]);
    let took = until(&mut w, 900, "mended", |w| w.entity(tank).unwrap().hp == max);
    assert!(took >= 30, "over a few seconds, not at once: {took} ticks");
    run(&mut w, 3);
    assert!(!matches!(w.entity(tank).unwrap().order, Order::Repair { .. }), "done");
}

/// Both commands survive the replay file and replay to the same state.
#[test]
fn sales_and_repairs_replay_exactly() {
    let forces = vec![
        Force::new(0, EU_CC, 80, 80),
        Force::new(0, EU_DOZER, 80, 120),
        Force::new(0, EU_SUPPLY, 150, 100),
        Force::new(1, EU_CC, 320, 320),
    ];
    let mut s = stage(&[Faction::Eu; 2], forces);
    let (cc, dozer, supply) = (first(&s.w, P0, EU_CC), first(&s.w, P0, EU_DOZER), first(&s.w, P0, EU_SUPPLY));
    order(&mut s.w, P0, CommandKind::Repair { units: vec![dozer], target: cc });
    order(&mut s.w, P0, CommandKind::Sell { building: supply });
    run(&mut s.w, 200);
    assert!(s.w.entity(supply).is_none());
    s.replays();
}
