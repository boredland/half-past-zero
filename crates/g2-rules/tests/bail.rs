//! Who lives when something of the EU's is destroyed: pilots, and the men in a building.

use g2_rules::ids::*;
use g2_rules::rules;
use g2_sim::command::{Aim, CommandKind, Reject};
use g2_sim::entity::{EntityId, Order};
use g2_sim::mission::Force;
use g2_sim::world::World;
use g2_sim::{AiLevel, Faction, Vec2};

mod common;
use common::*;

fn pilots(w: &World) -> Vec<EntityId> {
    all(w, P0, rules().find("EU Pilot").unwrap())
}

/// The EU's `victim`, of `rank`, destroyed by APA tanks.
fn lost(victim: Force, rank: u8) -> World {
    let def = victim.def;
    let mut w = stage(
        &[Faction::Eu, Faction::Apa],
        vec![victim, Force::new(0, EU_CC, 60, 340), Force::new(1, APA_WARLORD, 235, 200).times(6)],
    )
    .w;
    let id = first(&w, P0, def);
    w.promote(id, rank);
    until(&mut w, 60 * S, "the end of it", |w| w.entity(id).is_none());
    w
}

/// A vehicle with a rank leaves its pilot, who has that rank and can't be harmed for two seconds; one without
/// leaves nobody.
#[test]
fn a_pilot_gets_out_with_his_rank() {
    let fox = || Force::new(0, EU_FOX, 200, 200);
    assert_eq!(pilots(&lost(fox(), 0)), vec![], "a recruit");
    for rank in [1, 3] {
        let mut w = lost(fox(), rank);
        let pilot = pilots(&w)[0];
        let e = w.entity(pilot).unwrap();
        assert_eq!((w.rank(e), e.unharmed()), (rank, true));
        let whole = e.hp;
        run(&mut w, 2 * S - 2);
        assert_eq!(w.entity(pilot).unwrap().hp, whole);
        until(&mut w, 20 * S, "his end", |w| w.entity(pilot).is_none());
    }
}

/// Who flew comes down on a parachute.
#[test]
fn a_helicopters_pilot_comes_down_by_parachute() {
    let forces = vec![
        Force::new(0, EU_LONGBOW, 200, 200),
        Force::new(0, EU_CC, 60, 340),
        Force::new(1, APA_GATLING, 230, 200).times(4),
    ];
    let mut w = stage(&[Faction::Eu, Faction::Apa], forces).w;
    let id = first(&w, P0, EU_LONGBOW);
    w.promote(id, 2);
    until(&mut w, 60 * S, "the end of it", |w| w.entity(id).is_none());
    assert_eq!((pilots(&w).len(), w.drops().len()), (0, 1));
    until(&mut w, 5 * S, "his landing", |w| !pilots(w).is_empty());
    assert_eq!(w.rank(w.entity(pilots(&w)[0]).unwrap()), 2);
}

/// A tank that runs a vehicle over leaves nobody alive in it.
#[test]
fn nobody_gets_out_of_what_was_run_over() {
    let forces =
        vec![Force::new(0, EU_FOX, 200, 200), Force::new(0, EU_CC, 60, 340), Force::new(1, APA_HEAVY_TANK, 240, 200)];
    let mut w = stage(&[Faction::Eu, Faction::Apa], forces).w;
    let (fox, tank) = (first(&w, P0, EU_FOX), first(&w, P1, APA_HEAVY_TANK));
    w.promote(fox, 3);
    w.step();
    let mut crushed = false;
    for _ in 0..20 * S {
        order(&mut w, P1, CommandKind::Move { units: vec![tank], target: Vec2::from_int(160, 200) });
        crushed |= w.events().iter().any(|e| matches!(e, g2_sim::world::Event::RunOver { man, .. } if *man == fox));
        if w.entity(fox).is_none() {
            break;
        }
    }
    assert!(w.entity(fox).is_none());
    assert_eq!(pilots(&w).is_empty(), crushed);
}

/// He gives a vehicle of his own side's as many ranks as he has and is gone; not one that has them all,
/// nor an enemy's, a plane or a builder.
#[test]
fn a_pilot_gives_his_rank_to_a_vehicle() {
    let pilot = rules().find("EU Pilot").unwrap();
    let forces = vec![
        Force::new(0, pilot, 200, 200).times(2),
        Force::new(0, EU_AEGIS, 215, 200),
        Force::new(0, EU_DOZER, 200, 225),
        Force::new(0, EU_LONGBOW, 200, 170),
        Force::new(1, GLA_TECHNICAL, 160, 230),
    ];
    let mut w = stage(&[Faction::Eu, Faction::Gla], forces).w;
    let men = pilots(&w);
    w.promote(men[0], 2);
    w.promote(men[1], 1);
    let takes = |w: &mut World, man: EntityId, t: EntityId| {
        order(w, P0, CommandKind::Ability { units: vec![man], slot: 0, aim: Aim::Unit(t) }).is_empty()
    };
    for (who, def) in [(P0, EU_DOZER), (P0, EU_LONGBOW), (P1, GLA_TECHNICAL)] {
        let t = first(&w, who, def);
        assert!(!takes(&mut w, men[0], t), "{}", rules().def(def).name);
    }
    let tank = first(&w, P0, EU_AEGIS);
    assert!(takes(&mut w, men[0], tank));
    until(&mut w, 20 * S, "him to get in", |w| w.entity(men[0]).is_none());
    assert_eq!(w.rank(w.entity(tank).unwrap()), 2);
    assert!(takes(&mut w, men[1], tank));
    until(&mut w, 20 * S, "the other to get in", |w| w.entity(men[1]).is_none());
    assert_eq!(w.rank(w.entity(tank).unwrap()), 3);
    assert_eq!(w.stats(P0).units_lost, 0);
}

/// He rides along in a transport and goes into no building.
#[test]
fn a_pilot_goes_into_no_building() {
    let pilot = rules().find("EU Pilot").unwrap();
    let forces = vec![
        Force::new(0, pilot, 200, 200),
        Force::new(0, EU_FOX, 200, 220),
        Force::new(0, GLA_TUNNEL, 240, 220),
        Force::new(0, APA_BUNKER, 160, 220),
    ];
    let w = stage(&[Faction::Eu, Faction::Gla], forces).w;
    let man = pilots(&w)[0];
    assert!(w.admits(first(&w, P0, EU_FOX), man));
    let houses: Vec<EntityId> = w
        .entities()
        .filter(|e| w.rules.def(e.def).is_building() && w.rules.def(e.def).garrison.is_some())
        .map(|e| e.id)
        .collect();
    assert!(!houses.is_empty());
    assert!(houses.iter().all(|&h| !w.admits(h, man)));
}

/// The computer's pilot, on any level, looks for a vehicle near him that isn't badly damaged.
#[test]
fn the_computers_pilot_finds_a_vehicle() {
    let pilot = rules().find("EU Pilot").unwrap();
    for (level, percent, found) in [(AiLevel::Easy, 100, true), (AiLevel::Hard, 60, true), (AiLevel::Hard, 40, false)] {
        let forces = vec![
            // By its base the tank stays where it is.
            Force::new(1, EU_CC, if found { 200 } else { 60 }, if found { 240 } else { 340 }),
            Force::new(1, pilot, 200, 200),
            Force::new(1, EU_AEGIS, 212, 200),
            Force::new(0, GLA_CC, 340, 60),
        ];
        let sides = [(Faction::Gla, None), (Faction::Eu, Some(level))];
        let mut w = seated(g2_rules::crater_ridge(), &sides, forces).w;
        let (man, tank) = (first(&w, P1, pilot), first(&w, P1, EU_AEGIS));
        w.promote(man, 1);
        let max = w.max_hp(w.entity(tank).unwrap());
        w.hurt(tank, max * (100 - percent) / 100);
        run(&mut w, 20 * S);
        assert_eq!(w.entity(man).is_none(), found, "{level:?} {percent}");
        if let Some(m) = w.entity(man) {
            assert!(matches!(m.order, Order::Move { .. }) || m.pos.x < Vec2::from_int(200, 200).x, "he walks home");
        }
    }
}

/// Recruits run out of a building that is destroyed; none out of a building site, or one that is sold.
#[test]
fn men_run_out_of_a_building() {
    for (def, men) in [(EU_POWER, 2), (EU_TECH_LAB, 4), (EU_CC, 10), (EU_CANNON_TURRET, 0)] {
        let forces = vec![Force::new(0, def, 200, 200), Force::new(0, EU_DOZER, 60, 340)];
        let mut w = stage(&[Faction::Eu, Faction::Apa], forces).w;
        let id = first(&w, P0, def);
        let all_of_it = w.entity(id).unwrap().hp;
        w.hurt(id, all_of_it);
        run(&mut w, 2);
        assert!(w.entity(id).is_none());
        let out = all(&w, P0, EU_RANGER);
        assert_eq!(out.len(), men, "{}", rules().def(def).name);
        assert!(out.iter().all(|&m| w.rank(w.entity(m).unwrap()) == 0));
    }
    let mut w = stage(&[Faction::Eu, Faction::Apa], vec![Force::new(0, EU_POWER, 200, 200)]).w;
    let id = first(&w, P0, EU_POWER);
    assert_eq!(order(&mut w, P0, CommandKind::Sell { building: id }), vec![]);
    until(&mut w, 20 * S, "the sale", |w| w.entity(id).is_none());
    assert_eq!(all(&w, P0, EU_RANGER), vec![]);
}

/// The Hijacker sits in a vehicle whose crew can get out: both have the higher of their ranks, nobody can take it
/// from him in turn, and he is there again when it is destroyed. Of one without, he is a part for good.
#[test]
fn a_hijacker_gets_out_of_what_he_took() {
    let steal = |w: &mut World, by, thief, prey| {
        order(w, by, CommandKind::Ability { units: vec![thief], slot: 0, aim: Aim::Unit(prey) })
    };
    for (what, mine, its) in [(EU_FOX, 2, 0), (EU_FOX, 0, 1), (EU_FOX, 0, 0), (GLA_TECHNICAL, 1, 0)] {
        let forces = vec![
            Force::new(0, GLA_HIJACKER, 208, 200),
            Force::new(0, GLA_CC, 60, 340),
            Force::new(1, what, 225, 200),
            Force::new(1, GLA_HIJACKER, 340, 200),
            Force::new(1, EU_AEGIS, 370, 40).times(4),
        ];
        let mut w = stage(&[Faction::Gla, Faction::Eu], forces).w;
        let (thief, prey, other) = (first(&w, P0, GLA_HIJACKER), first(&w, P1, what), first(&w, P1, GLA_HIJACKER));
        w.promote(thief, mine);
        w.promote(prey, its);
        assert_eq!(steal(&mut w, P0, thief, prey), vec![]);
        until(&mut w, 10 * S, &format!("the theft of {what:?}"), |w| w.entity(prey).unwrap().owner == Some(P0));
        run(&mut w, 2);
        assert!(w.entity(thief).is_none());
        assert_eq!(w.rank(w.entity(prey).unwrap()), mine.max(its));
        assert_eq!(steal(&mut w, P1, other, prey), vec![Reject::InvalidTarget], "not twice");
        let tanks = all(&w, P1, EU_AEGIS);
        order(&mut w, P1, CommandKind::Attack { units: tanks, target: prey });
        until(&mut w, 60 * S, "the end of it", |w| w.entity(prey).is_none());
        let out: Vec<_> = all(&w, P0, GLA_HIJACKER)
            .iter()
            .map(|&m| w.entity(m).unwrap())
            .map(|m| (w.rank(m), m.unharmed()))
            .collect();
        assert_eq!(out, if what == EU_FOX { vec![(mine.max(its), false)] } else { vec![] });
        assert_eq!(pilots(&w), vec![]);
    }
}

/// Nor can he take what has somebody in it.
#[test]
fn a_hijacker_leaves_full_vehicles_alone() {
    let forces = vec![
        Force::new(0, GLA_HIJACKER, 200, 200),
        Force::new(0, GLA_CC, 60, 340),
        Force::new(1, EU_FOX, 225, 200),
        Force::new(1, EU_RANGER, 235, 205),
        Force::new(1, EU_CC, 340, 60),
    ];
    let mut w = stage(&[Faction::Gla, Faction::Eu], forces).w;
    let (thief, fox, man) = (first(&w, P0, GLA_HIJACKER), first(&w, P1, EU_FOX), first(&w, P1, EU_RANGER));
    order(&mut w, P1, CommandKind::Garrison { units: vec![man], container: fox });
    until(&mut w, 10 * S, "his getting in", |w| w.entity(man).unwrap().inside == Some(fox));
    let steal = CommandKind::Ability { units: vec![thief], slot: 0, aim: Aim::Unit(fox) };
    assert_eq!(order(&mut w, P0, steal), vec![Reject::InvalidTarget]);
}
