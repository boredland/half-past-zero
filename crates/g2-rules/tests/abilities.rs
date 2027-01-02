//! What single units of the EU do on command, or by themselves, as Zero Hour's: guided missiles, charges,
//! washing an area, the sentry's gun and the laser of the Heavy Assault Laser.

use g2_rules::ids::*;
use g2_rules::rules;
use g2_sim::command::{Aim, CommandKind, Reject};
use g2_sim::defs::{HP_SCALE, UpgradeId};
use g2_sim::entity::{DeployState, EntityId, Order};
use g2_sim::mission::Force;
use g2_sim::world::World;
use g2_sim::{Faction, Fx, Vec2};

mod common;
use common::*;

fn scene(forces: Vec<Force>) -> World {
    stage(&[Faction::Eu, Faction::Apa], forces).w
}

fn cast(w: &mut World, unit: EntityId, slot: u8, aim: Aim) -> Vec<Reject> {
    order(w, P0, CommandKind::Ability { units: vec![unit], slot, aim })
}

fn apart(w: &World, a: EntityId, b: EntityId) -> i64 {
    w.entity(a).unwrap().pos.distance(w.entity(b).unwrap().pos).floor_int()
}

/// The rocket trooper's guided missiles: once he is within 50 (Zero Hour's 200) and has aimed for a second, two a
/// second of 40 at a vehicle or aircraft, not at soldiers or buildings.
#[test]
fn rocket_troopers_guide_their_missiles() {
    let forces = vec![
        Force::new(0, EU_ROCKETS, 200, 200),
        Force::new(1, APA_HEAVY_TANK, 270, 200),
        Force::new(1, APA_RED_GUARD, 200, 100),
        Force::new(1, APA_POWER, 130, 200),
    ];
    let mut w = scene(forces);
    let (man, tank) = (first(&w, P0, EU_ROCKETS), first(&w, P1, APA_HEAVY_TANK));
    for def in [APA_RED_GUARD, APA_POWER] {
        let t = first(&w, P1, def);
        assert_eq!(cast(&mut w, man, 0, Aim::Unit(t)), vec![Reject::InvalidTarget], "{}", rules().def(def).name);
    }
    assert_eq!(cast(&mut w, man, 0, Aim::Unit(tank)), vec![]);
    let mut shots = Vec::new();
    for _ in 0..30 * S {
        w.step();
        if w.entity(man).is_none() {
            break;
        }
        if hit(&w, man, tank) {
            shots.push(w.tick());
        }
    }
    assert!(shots.len() > 2, "{shots:?}");
    assert!(shots.windows(2).all(|p| p[1] - p[0] <= S / 2 + 1), "{shots:?}");
}

/// The laser lets go of who gets further than 62 (Zero Hour's 250) away.
#[test]
fn the_laser_lets_go_of_who_gets_away() {
    let mut w = scene(vec![Force::new(0, EU_ROCKETS, 200, 200), Force::new(1, APA_HARVESTER, 235, 200)]);
    let (man, truck) = (first(&w, P0, EU_ROCKETS), first(&w, P1, APA_HARVESTER));
    assert_eq!(cast(&mut w, man, 0, Aim::Unit(truck)), vec![]);
    order(&mut w, P1, CommandKind::Move { units: vec![truck], target: Vec2::from_int(330, 200) });
    until(&mut w, 30 * S, "him to let go", |w| !matches!(w.entity(man).unwrap().order, Order::Cast { .. }));
    assert!(w.entity(truck).is_none() || apart(&w, man, truck) >= 60);
}

/// The Heavy Assault Laser's point defence burns a soldier within its 16 (Zero Hour's 65) for 100 a second,
/// of which half gets through to him.
#[test]
fn a_point_laser_burns_soldiers() {
    let guard = rules().def(EU_LASER).guard.unwrap();
    assert_eq!((guard.burns, guard.ticks), (100 * HP_SCALE, S));
    let forces = vec![Force::new(0, EU_LASER, 200, 200), Force::new(1, APA_RED_GUARD, 212, 200)];
    let mut w = scene(forces);
    let (tank, man) = (first(&w, P0, EU_LASER), first(&w, P1, APA_RED_GUARD));
    let burnt = until(&mut w, 5 * S, "the laser", |w| w.entity(man).is_none());
    assert!(burnt <= 3 * S, "{burnt}");
    assert!(w.entity(tank).is_some());
}

/// A sentry with its gun sets up for a second before it fires and packs up for one before it drives; it learns
/// nothing.
#[test]
fn a_sentry_sets_up_first() {
    let forces = vec![
        Force::new(0, EU_SENTRY, 200, 200),
        Force::new(0, EU_FACTORY, 60, 330),
        Force::new(0, EU_POWER, 90, 300),
        Force::new(1, APA_RED_GUARD, 320, 200),
    ];
    let mut w = scene(forces);
    let (drone, man) = (first(&w, P0, EU_SENTRY), first(&w, P1, APA_RED_GUARD));
    assert!(rules().def(EU_SENTRY).veterancy.is_none());
    let gun = rules().upgrades.iter().position(|u| u.name == "Sentry Drone Gun").unwrap();
    // Without its gun it never sets up.
    order(&mut w, P1, CommandKind::Move { units: vec![man], target: Vec2::from_int(232, 200) });
    until(&mut w, 60 * S, "him", |w| w.entity(man).unwrap().order == Order::Idle);
    assert_eq!(w.entity(drone).unwrap().deploy, DeployState::Packed);
    let producer = first(&w, P0, EU_FACTORY);
    assert_eq!(order(&mut w, P0, CommandKind::Research { producer, upgrade: UpgradeId(gun as u16) }), vec![]);
    until(&mut w, 90 * S, "its gun", |w| w.player(P0).upgrades.contains(&UpgradeId(gun as u16)));
    // Hidden, it fires at nobody by itself.
    run(&mut w, 3 * S);
    assert_eq!(w.entity(drone).unwrap().deploy, DeployState::Packed);
    assert_eq!(order(&mut w, P0, CommandKind::Attack { units: vec![drone], target: man }), vec![]);
    until(&mut w, 2 * S, "it to set up", |w| matches!(w.entity(drone).unwrap().deploy, DeployState::Deploying(_)));
    let whole = w.entity(man).unwrap().hp;
    run(&mut w, S - 3);
    assert_eq!(w.entity(man).unwrap().hp, whole, "it fired while it set up");
    until(&mut w, 10 * S, "its shots", |w| w.entity(man).is_none_or(|m| m.hp < whole));
    let at = w.entity(drone).unwrap().pos;
    order(&mut w, P0, CommandKind::Move { units: vec![drone], target: Vec2::from_int(150, 200) });
    run(&mut w, S / 2);
    assert_eq!(w.entity(drone).unwrap().pos, at, "it drove before it had packed up");
    until(&mut w, 10 * S, "it to drive", |w| w.entity(drone).unwrap().pos != at);
}

/// The commando sets one charge on a building, of whichever kind, eight remote ones in all, and gets away from each.
#[test]
fn a_commando_has_so_many_charges() {
    let mut forces = vec![Force::new(0, EU_COMMANDO, 200, 200)];
    forces.extend((0..9).map(|i| Force::new(1, APA_POWER, 90 + 40 * (i % 3) * 2, 120 + 40 * (i / 3) * 2)));
    let mut w = scene(forces);
    let man = first(&w, P0, EU_COMMANDO);
    let plants = all(&w, P1, APA_POWER);
    assert_eq!(plants.len(), 9);
    for (k, &p) in plants.iter().enumerate() {
        // He sees what he is sent to.
        let at = w.entity(p).unwrap().pos;
        walk(&mut w, man, at + Vec2::from_int(0, 24));
        let out = cast(&mut w, man, 1, Aim::Unit(p));
        if k == 8 {
            assert_eq!(out, vec![Reject::InvalidTarget], "the ninth");
            break;
        }
        assert_eq!(out, vec![], "{k}");
        until(&mut w, 90 * S, "the charge", |w| w.blasts().len() == k + 1);
        assert!(matches!(w.entity(man).unwrap().order, Order::Move { .. }), "he stays beside it");
        until(&mut w, 30 * S, "him to be off", |w| w.entity(man).unwrap().order == Order::Idle);
        assert!(apart(&w, man, p) >= 20, "{}", apart(&w, man, p));
        for slot in [0, 1] {
            assert_eq!(cast(&mut w, man, slot, Aim::Unit(p)), vec![Reject::InvalidTarget], "two on one");
        }
    }
}

/// An APC sent to clean up drives to what is poisoned around the spot, one after the other, and back to the spot.
#[test]
fn an_apc_cleans_up_an_area() {
    let gone = |sent: bool| {
        let forces = vec![
            Force::new(0, EU_APC, 200, 240),
            Force::new(1, GLA_BOMB_TRUCK_BIO, 200, 110),
            Force::new(1, GLA_BOMB_TRUCK_BIO, 275, 190),
        ];
        let mut w = stage(&[Faction::Eu, Faction::Gla], forces).w;
        for truck in all(&w, P1, GLA_BOMB_TRUCK_BIO) {
            let hp = w.entity(truck).unwrap().hp;
            w.hurt(truck, hp);
        }
        until(&mut w, S, "the poison", |w| w.clouds().len() == 2);
        let (apc, spot) = (first(&w, P0, EU_APC), Vec2::from_int(210, 180));
        if sent {
            assert_eq!(cast(&mut w, apc, 3, Aim::Point(spot)), vec![]);
        }
        let took = until(&mut w, 60 * S, "it to be gone", |w| w.clouds().is_empty());
        if sent {
            until(&mut w, 60 * S, "it to come back", |w| w.entity(apc).unwrap().order == Order::Idle);
            assert!(w.entity(apc).unwrap().pos.distance(spot) < Fx::from_int(7));
        }
        took
    };
    let (sent, left) = (gone(true), gone(false));
    assert!(sent * 4 < left * 3, "{sent} {left}");
}

/// The computer's rocket troopers guide their missiles when they attack, not when they guard the base: else no
/// attack gets through to it any more.
#[test]
fn the_computer_guides_missiles_in_its_attacks_only() {
    let mut setup = skirmish([Faction::Eu, Faction::Eu], 8_000);
    setup.players.iter_mut().for_each(|p| p.ai = Some(g2_sim::AiLevel::Normal));
    let mut w = World::new(&setup, rules());
    let homes = [P0, P1].map(|p| w.entity(first(&w, p, EU_CC)).unwrap().pos);
    let (mut near, mut far) = (0, 0);
    while w.winner().is_none() && w.tick() < 20 * 60 * S {
        w.step();
        for e in w.entities().filter(|e| e.def == EU_ROCKETS && matches!(e.order, Order::Cast { slot: 0, .. })) {
            let home = homes[e.owner.unwrap().0 as usize];
            *if e.pos.distance(home) < Fx::from_int(70) { &mut near } else { &mut far } += 1;
        }
    }
    println!("{near} {far}");
    assert!(far > 0 && near * 10 < far, "{near} near home, {far} on their way");
}
