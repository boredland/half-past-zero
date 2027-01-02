//! Oil derricks, through public commands only: nobody's until a rifleman captures one, then they pay
//! whoever holds them, for as long as they stand.

mod common;

use common::*;
use g2_rules::ids::*;
use g2_rules::{crater_ridge, rules};
use g2_sim::command::{Aim, Reject};
use g2_sim::defs::{HP_SCALE, Tech, UpgradeId};
use g2_sim::map::TechSite;
use g2_sim::mission::Force;
use g2_sim::world::Event;
use g2_sim::{AiLevel, Angle, CommandKind, EntityId, Faction, Order, PlayerId, Vec2, World};

/// The EU against the GLA with one derrick in the middle, and a man of each side's beside it.
fn field() -> World {
    let mut map = crater_ridge();
    map.tech = vec![TechSite { kind: Tech::Derrick, at: Vec2::from_int(200, 200), facing: Angle::degrees(30) }];
    let cc = |f| rules().command_center(f);
    let forces = vec![
        Force::new(0, cc(Faction::Eu), 60, 60),
        Force::new(0, EU_BARRACKS, 60, 120),
        Force::new(0, EU_TECH_LAB, 120, 60),
        Force::new(0, EU_RANGER, 200, 190),
        Force::new(1, cc(Faction::Gla), 340, 340),
        Force::new(1, GLA_BARRACKS, 340, 280),
        Force::new(1, GLA_REBEL, 340, 240),
    ];
    stage_on(map, &[Faction::Eu, Faction::Gla], &[], forces).w
}

fn learn(w: &mut World, who: PlayerId, name: &str) {
    let upgrade = UpgradeId(rules().upgrades.iter().position(|u| u.name == name).unwrap() as u16);
    let teaches = |e: &&g2_sim::Entity| e.owner == Some(who) && rules().def(e.def).researches.contains(&upgrade);
    let producer = w.entities().find(teaches).unwrap().id;
    assert_eq!(order(w, who, CommandKind::Research { producer, upgrade }), vec![]);
    until(w, 90 * S, name, |w| w.player(who).upgrades.contains(&upgrade));
}

fn capture(w: &mut World, who: PlayerId, man: EntityId, derrick: EntityId) -> Vec<Reject> {
    order(w, who, CommandKind::Ability { units: vec![man], slot: 0, aim: Aim::Unit(derrick) })
}

/// What `who` is paid by derricks in the next `secs`.
fn paid(w: &mut World, who: PlayerId, secs: u32) -> Vec<i64> {
    let mut out = Vec::new();
    for _ in 0..secs * S {
        w.step();
        out.extend(w.events().iter().filter_map(|e| match *e {
            Event::Pumped { player, credits, .. } if player == who => Some(credits),
            _ => None,
        }));
    }
    out
}

/// 1000 for the first to capture it and 200 every 12 s from then on, 20 more with Supply Lines; to the
/// next who takes it only the 200.
#[test]
fn a_derrick_pays_whoever_holds_it() {
    let mut w = field();
    let (derrick, man) = (first(&w, None, DERRICK), first(&w, P0, EU_RANGER));
    assert_eq!(capture(&mut w, P0, man, derrick), vec![Reject::AbilityNotReady]);
    assert_eq!(paid(&mut w, P0, 15), vec![], "nobody's yet");
    learn(&mut w, P0, "Capture Building");
    assert_eq!(capture(&mut w, P0, man, derrick), vec![]);
    let before = w.player(P0).credits;
    until(&mut w, 40 * S, "the capture", |w| w.entity(derrick).unwrap().owner == Some(P0));
    assert_eq!(w.player(P0).credits, before + 1_000);
    assert_eq!(paid(&mut w, P0, 37), vec![200; 3]);
    learn(&mut w, P0, "Supply Lines");
    assert!(paid(&mut w, P0, 25).iter().all(|&c| c == 220));

    learn(&mut w, P1, "Capture Building");
    order(&mut w, P0, CommandKind::Move { units: vec![man], target: Vec2::from_int(60, 180) });
    run(&mut w, 40 * S);
    let rebel = first(&w, P1, GLA_REBEL);
    walk(&mut w, rebel, Vec2::from_int(200, 212));
    assert_eq!(capture(&mut w, P1, rebel, derrick), vec![]);
    until(&mut w, 60 * S, "the second capture", |w| w.entity(derrick).unwrap().owner == Some(P1));
    assert_eq!(paid(&mut w, P1, 13), vec![200], "no more for taking it");
    assert_eq!(paid(&mut w, P0, 13), vec![]);
}

/// It is no part of its holder's base: it can't be sold, doesn't keep them in the match, and is
/// nobody's again once they are out of it.
#[test]
fn a_derrick_outlives_its_holder() {
    let mut w = field();
    let (derrick, man) = (first(&w, None, DERRICK), first(&w, P0, EU_RANGER));
    learn(&mut w, P0, "Capture Building");
    capture(&mut w, P0, man, derrick);
    until(&mut w, 40 * S, "the capture", |w| w.entity(derrick).unwrap().owner == Some(P0));
    assert_eq!(w.sale_price(derrick), None);
    assert!(!rules().def(DERRICK).counts_for_victory());
    assert_eq!(order(&mut w, P0, CommandKind::Surrender), vec![]);
    run(&mut w, 2);
    assert_eq!(w.entity(derrick).expect("it went with its holder").owner, None);
    assert_eq!(paid(&mut w, P0, 13), vec![]);
}

/// Nobody fires at a free one without being told to; it can be destroyed, and then it is gone.
#[test]
fn a_free_derrick_is_shot_only_on_orders() {
    let mut w = field();
    let (derrick, man) = (first(&w, None, DERRICK), first(&w, P0, EU_RANGER));
    run(&mut w, 10 * S);
    assert_eq!(w.entity(derrick).unwrap().hp, 2_000 * HP_SCALE);
    assert_eq!(order(&mut w, P0, CommandKind::Attack { units: vec![man], target: derrick }), vec![]);
    run(&mut w, 20 * S);
    assert!(w.entity(derrick).unwrap().hp < 2_000 * HP_SCALE);
}

/// A person's man goes only for one in sight, the computer's for any.
#[test]
fn the_computer_needs_no_sight_of_a_derrick() {
    // Easy sends nobody itself.
    for (ai, goes) in [(None, false), (Some(AiLevel::Easy), true)] {
        let mut map = crater_ridge();
        map.tech = vec![TechSite { kind: Tech::Derrick, at: Vec2::from_int(60, 350), facing: Angle(0) }];
        let forces = vec![
            Force::new(1, rules().command_center(Faction::Eu), 60, 60),
            Force::new(1, EU_BARRACKS, 60, 120),
            Force::new(1, EU_RANGER, 60, 170),
            Force::new(0, rules().command_center(Faction::Gla), 340, 340),
        ];
        let mut w = seated(map, &[(Faction::Gla, None), (Faction::Eu, ai)], forces).w;
        learn(&mut w, P1, "Capture Building");
        let (derrick, man) = (first(&w, None, DERRICK), first(&w, P1, EU_RANGER));
        assert!(!w.sees(P1, w.entity(derrick).unwrap()));
        capture(&mut w, P1, man, derrick);
        let sent = Order::Cast { slot: 0, aim: Aim::Unit(derrick) };
        assert_eq!(w.entity(man).unwrap().order == sent, goes, "{ai:?}");
    }
}

/// The computer has its riflemen capture those on its side of the map, Easy excepted.
#[test]
fn the_computer_captures_derricks() {
    for (level, wants) in [(AiLevel::Easy, false), (AiLevel::Normal, true), (AiLevel::Hard, true)] {
        let mut setup = skirmish([Faction::Eu, Faction::Apa], 10_000);
        setup.players[1].ai = Some(level);
        let mut w = World::new(&setup, rules());
        let mut held = 0;
        for _ in 0..12 * 60 * S {
            w.step();
            held = held.max(all(&w, P1, DERRICK).len());
            if held == 2 {
                break;
            }
        }
        assert_eq!(held > 0, wants, "{level:?} held {held}");
    }
}

/// From an oil field's worth of wells on, the computer puts by what it costs to learn how before it trains anybody
/// else: out of what happened to be left it might never.
#[test]
fn the_computer_saves_up_to_capture_many() {
    for (wells, saves) in [(7i64, false), (8, true)] {
        let mut map = crater_ridge();
        let site =
            |i: i64| TechSite { kind: Tech::Derrick, at: Vec2::from_int(40 + 20 * i, 160), facing: Angle::degrees(0) };
        map.tech = (0..wells).map(site).collect();
        // The first seat of a mission is a person's.
        let forces = vec![
            Force::new(0, rules().command_center(Faction::Gla), 340, 340),
            Force::new(1, rules().command_center(Faction::Eu), 60, 60),
            Force::new(1, EU_BARRACKS, 60, 120),
            Force::new(1, EU_FACTORY, 120, 60),
            // With nobody who earns it would sell them again.
            Force::new(1, EU_SUPPLY, 20, 60),
            Force::new(1, EU_HARVESTER, 20, 90),
        ];
        let mut s = seated(map, &[(Faction::Gla, None), (Faction::Eu, Some(AiLevel::Normal))], forces);
        // Too little to learn it, enough for a man.
        s.setup.players[1].starting_credits = 900;
        let mut w = World::with_mission(&s.setup, s.rules, g2_sim::MissionId(0), g2_sim::mission::Difficulty::Normal);
        let mut trained = false;
        for _ in 0..10 * S {
            w.step();
            // The command center's constructors come out of another purse.
            trained |= [EU_BARRACKS, EU_FACTORY].iter().any(|&f| !w.entity(first(&w, P1, f)).unwrap().queue.is_empty());
        }
        assert_eq!(trained, !saves, "{wells} wells");
    }
}
