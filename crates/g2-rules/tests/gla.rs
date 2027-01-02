//! What the GLA's own buildings and men do in Zero Hour and nobody else's: traps, the saboteur, the
//! sneak attack's quakes, houses held in secret.

mod common;

use common::*;
use g2_rules::{crater_ridge, rules};
use g2_sim::command::Aim;
use g2_sim::defs::{AbilityKind, Act, HP_SCALE, Sabotaged, UpgradeId};
use g2_sim::map::House;
use g2_sim::mission::Force;
use g2_sim::world::Event;
use g2_sim::{Angle, CommandKind, DefId, EntityId, Faction, Fx, Vec2, World};

use Faction::{Apa, Eu, Gla};

fn def(name: &str) -> DefId {
    rules().find(name).unwrap_or_else(|| panic!("no {name}"))
}

fn forces(sides: [Faction; 2], more: &[(u8, &str, i64, i64)]) -> Vec<Force> {
    let cc = |side: Faction| rules().command_center(side);
    let mut all = vec![Force::new(0, cc(sides[0]), 30, 370), Force::new(1, cc(sides[1]), 370, 30)];
    all.extend(more.iter().map(|&(who, name, x, y)| Force::new(who, def(name), x, y)));
    all
}

fn scene(sides: [Faction; 2], more: &[(u8, &str, i64, i64)]) -> World {
    stage(&sides, forces(sides, more)).w
}

fn the(w: &World, who: g2_sim::PlayerId, name: &str) -> EntityId {
    first(w, who, def(name))
}

fn hp(w: &World, id: EntityId) -> i32 {
    w.entity(id).map_or(0, |e| e.hp / HP_SCALE)
}

fn does(w: &mut World, unit: EntityId, name: &str, aim: Aim) -> Vec<g2_sim::command::Reject> {
    let d = rules().def(w.entity(unit).unwrap().def);
    let slot = d.abilities.iter().position(|a| a.name == name).unwrap_or_else(|| panic!("{} has no {name}", d.name));
    let owner = w.entity(unit).unwrap().owner.unwrap();
    order(w, owner, CommandKind::Ability { units: vec![unit], slot: slot as u8, aim })
}

/// A trap told to wait for orders lets an enemy drive past; told back, or to go off, it does, a
/// second later.
#[test]
fn a_trap_on_command_lets_enemies_pass() {
    for back in [true, false] {
        let mut w = scene([Gla, Eu], &[(0, "GLA Demo Trap", 200, 200), (1, "EU Fox LRV", 200, 260)]);
        let (trap, car) = (the(&w, P0, "GLA Demo Trap"), the(&w, P1, "EU Fox LRV"));
        assert_eq!(does(&mut w, trap, "Only on Command", Aim::Here), vec![]);
        walk(&mut w, car, Vec2::from_int(200, 207));
        run(&mut w, 3 * S);
        assert!(w.entity(trap).is_some() && w.entity(car).is_some());
        let which = if back { "Only on Command" } else { "Set Off" };
        assert_eq!(does(&mut w, trap, which, Aim::Here), vec![]);
        let took = until(&mut w, 3 * S, "the blast", |w| w.entity(car).is_none());
        assert!((S - 10..=S + 2).contains(&took), "{took}");
    }
}

/// Zero Hour's trap takes a second from its end to its blast, however it ends. Whom it hurts knows from then on
/// that there are hidden things about, which is what makes the computer send detectors along.
#[test]
fn a_trap_goes_off_a_second_late() {
    let mut w = scene([Gla, Eu], &[(0, "GLA Demo Trap", 200, 200), (1, "EU Fox LRV", 200, 207)]);
    let trap = the(&w, P0, "GLA Demo Trap");
    until(&mut w, S, "the trap", |w| w.entity(trap).is_none());
    let took = until(&mut w, 2 * S, "the blast", |w| all(w, P1, def("EU Fox LRV")).is_empty());
    assert!((S - 2..=S).contains(&took), "{took}");
    assert!(w.player(P1).hit_by_stealth);
}

/// A computer that faces the GLA sends its snipers along before the first trap has gone off, for want of unarmed
/// detectors: they see it in time. Against others they stay until somebody unseen has shot.
#[test]
fn the_computers_snipers_look_out_for_traps() {
    for (enemy, goes) in [(Gla, true), (Apa, false)] {
        let mut all_of_it = forces([enemy, Eu], &[(1, "EU Sniper", 340, 60)]);
        all_of_it.push(Force::new(1, def("EU Aegis Tank"), 330, 70).times(4));
        let mut w = seated(crater_ridge(), &[(enemy, None), (Eu, Some(g2_sim::AiLevel::Normal))], all_of_it).w;
        let (sniper, tanks) = (the(&w, P1, "EU Sniper"), all(&w, P1, def("EU Aegis Tank")));
        let to = Vec2::from_int(60, 200);
        assert_eq!(order(&mut w, P1, CommandKind::AttackMove { units: tanks.clone(), target: to }), vec![]);
        let mut along = false;
        for _ in 0..5 * S {
            w.step();
            let order = w.entity(sniper).unwrap().order;
            along |= matches!(order, g2_sim::Order::Guard { ward: Some(u), .. } if tanks.contains(&u));
        }
        assert_eq!(along, goes, "{enemy:?}");
    }
}

/// The Rocket Site's rockets do 20 on the ground and 30 in the air; AP Rockets make that 25 and 30.
#[test]
fn a_rocket_site_hits_aircraft_harder() {
    let mut w = scene([Gla, Eu], &[(0, "GLA Rocket Site", 200, 200), (0, "GLA Black Market", 60, 300)]);
    let site = the(&w, P0, "GLA Rocket Site");
    let figures = |w: &World| {
        let gun = w.weapon_of(w.entity(site).unwrap()).unwrap();
        (gun.damage / HP_SCALE, gun.air_damage.map(|d| d / HP_SCALE))
    };
    assert_eq!(figures(&w), (20, Some(30)));
    let upgrade = UpgradeId(rules().upgrades.iter().position(|u| u.name == "AP Rockets").unwrap() as u16);
    let market = the(&w, P0, "GLA Black Market");
    assert_eq!(order(&mut w, P0, CommandKind::Research { producer: market, upgrade }), vec![]);
    until(&mut w, 90 * S, "research", |w| w.player(P0).upgrades.contains(&upgrade));
    assert_eq!(figures(&w), (25, Some(30)));
}

/// A destroyed Scud Storm leaves Zero Hour's medium pool of toxin: 2 each half second within 80, for
/// half a minute.
#[test]
fn a_destroyed_scud_storm_leaks() {
    let mut w = scene([Gla, Eu], &[(0, "GLA Scud Storm", 200, 200), (1, "EU Aegis Tank", 200, 255)]);
    let storm = the(&w, P0, "GLA Scud Storm");
    assert_eq!(order(&mut w, P0, CommandKind::Sell { building: storm }), vec![]);
    until(&mut w, 20 * S, "the sale", |w| w.entity(storm).is_none());
    run(&mut w, 2);
    assert!(w.clouds().is_empty(), "sold");

    let mut all_of_it = forces([Gla, Eu], &[(0, "GLA Scud Storm", 200, 200)]);
    all_of_it.push(Force::new(1, def("EU Aegis Tank"), 200, 250).times(8));
    let mut w = stage(&[Gla, Eu], all_of_it).w;
    let (storm, tanks) = (the(&w, P0, "GLA Scud Storm"), all(&w, P1, def("EU Aegis Tank")));
    assert_eq!(order(&mut w, P1, CommandKind::Attack { units: tanks, target: storm }), vec![]);
    until(&mut w, 300 * S, "its end", |w| w.entity(storm).is_none());
    run(&mut w, 2);
    let cloud = w.clouds().first().expect("toxin");
    assert_eq!((cloud.radius, cloud.damage), (Fx::from_int(20), 2 * HP_SCALE));
    run(&mut w, 29 * S);
    assert!(!w.clouds().is_empty());
    run(&mut w, 2 * S);
    assert!(w.clouds().is_empty());
}

/// What a saboteur does in each building there is, as in Zero Hour: nothing to labs, markets and
/// drop zones.
#[test]
fn what_sabotage_does_where() {
    let takes = |name: &str| rules().def(def(name)).sabotaged();
    for (name, what) in [
        ("EU Supply Center", Some(Sabotaged::Robbed)),
        ("AOC Post Office", Some(Sabotaged::Robbed)),
        ("APA Power Plant", Some(Sabotaged::Dark)),
        ("AOC Generator", Some(Sabotaged::Dark)),
        ("GLA Command Center", Some(Sabotaged::Recharges)),
        ("AOC Dugout", Some(Sabotaged::Recharges)),
        ("EU Tech Lab", Some(Sabotaged::Recharges)),
        ("APA Nuclear Silo", Some(Sabotaged::Recharges)),
        ("AOC Flamingo Pond", Some(Sabotaged::Recharges)),
        ("APA Network Center", Some(Sabotaged::Offline)),
        ("EU Airfield", Some(Sabotaged::Stops)),
        ("AOC Garage", Some(Sabotaged::Stops)),
        ("APA Tech Lab", None),
        ("AOC Think Shed", None),
        ("AOC Crowdfunder", None),
        ("EU Supply Drop Zone", None),
        ("GLA Black Market", None),
        ("GLA Tunnel Network", None),
        ("EU Rocket Turret", None),
    ] {
        assert_eq!(takes(name), what, "{name}");
    }
    let mut w = scene([Gla, Eu], &[(0, "GLA Saboteur", 200, 200), (1, "EU Supply Drop Zone", 230, 200)]);
    let (man, zone) = (the(&w, P0, "GLA Saboteur"), the(&w, P1, "EU Supply Drop Zone"));
    assert_ne!(does(&mut w, man, "Sabotage Building", Aim::Unit(zone)), vec![]);
}

/// Sends a saboteur in and waits until he is gone.
fn sabotage(w: &mut World, name: &str) -> EntityId {
    let (man, target) = (the(w, P0, "GLA Saboteur"), the(w, P1, name));
    assert_eq!(does(w, man, "Sabotage Building", Aim::Unit(target)), vec![]);
    until(w, 30 * S, "sabotage", |w| w.entity(man).is_none());
    target
}

/// The Network Center and the hackers in it stop for 15 s; a factory for 30.
#[test]
fn sabotage_stops_a_network_center_for_less_time() {
    let mut w = scene(
        [Gla, Apa],
        &[
            (0, "GLA Saboteur", 200, 200),
            (1, "APA Network Center", 235, 200),
            (1, "APA Saboteur", 235, 230),
            (1, "APA Power Plant", 330, 60),
            (1, "APA Power Plant", 330, 100),
        ],
    );
    let (center, hacker) = (the(&w, P1, "APA Network Center"), the(&w, P1, "APA Saboteur"));
    assert_eq!(order(&mut w, P1, CommandKind::Garrison { units: vec![hacker], container: center }), vec![]);
    until(&mut w, 30 * S, "getting in", |w| w.entity(hacker).unwrap().inside.is_some());
    let earned = |w: &mut World| {
        let before = w.player(P1).credits;
        run(w, 10 * S);
        w.player(P1).credits - before
    };
    assert!(earned(&mut w) > 0);
    sabotage(&mut w, "APA Network Center");
    assert!(w.entity(center).unwrap().stunned());
    assert_eq!(earned(&mut w), 0);
    let left = until(&mut w, 10 * S, "its return", |w| !w.entity(center).unwrap().stunned());
    assert!((5 * S - 2..=5 * S + 2).contains(&left), "{left}");
    assert!(earned(&mut w) > 0);

    let mut w = scene([Gla, Apa], &[(0, "GLA Saboteur", 200, 200), (1, "APA Barracks", 230, 200)]);
    let barracks = sabotage(&mut w, "APA Barracks");
    let took = until(&mut w, 40 * S, "its return", |w| !w.entity(barracks).unwrap().stunned());
    assert!((30 * S - 2..=30 * S + 2).contains(&took), "{took}");
}

/// What a command center charges starts over, its own ability and its player's powers, and it goes on
/// working.
#[test]
fn sabotage_starts_a_command_centers_powers_over() {
    let near = [(0, "GLA Saboteur", 340, 60), (1, "EU Power Plant", 300, 300)];
    let mut w = scene([Gla, Eu], &near);
    let cc = the(&w, P1, "EU Command Center");
    let spy = rules().def(def("EU Command Center")).abilities[0].cooldown_ticks;
    sabotage(&mut w, "EU Command Center");
    let e = w.entity(cc).unwrap();
    assert!(!e.stunned());
    assert!(e.ability_at[0] + 2 >= w.tick() + spy, "{} at {}", e.ability_at[0], w.tick());
}

/// The superweapon's wait starts over.
#[test]
fn sabotage_starts_a_superweapon_over() {
    let near = [
        (0, "GLA Saboteur", 200, 200),
        (1, "APA Nuclear Silo", 240, 200),
        (1, "APA Power Plant", 330, 60),
        (1, "APA Power Plant", 330, 100),
    ];
    let mut w = scene([Gla, Apa], &near);
    let silo = the(&w, P1, "APA Nuclear Silo");
    run(&mut w, 20 * S);
    let before = w.entity(silo).unwrap().launch_at.unwrap();
    sabotage(&mut w, "APA Nuclear Silo");
    let after = w.entity(silo).unwrap().launch_at.unwrap();
    assert!(after > before + 15 * S, "{before} {after}");
}

/// The tunnel of a sneak attack shakes the ground as it comes up: 10 within 35, then twice 50 within
/// 50, the caller's own too. Destroyed it leaves no hole.
#[test]
fn a_sneak_attack_shakes_the_ground() {
    let r = rules();
    let power = r.support.iter().find(|(_, p)| p.name == "Sneak Attack").unwrap().1;
    let g2_sim::defs::PowerKind::Raise { def: tunnel, delay_ticks, quakes } = power.kind else { panic!() };
    assert_eq!(r.def(tunnel).rebuilt, None);
    let all: Vec<_> = quakes.iter().map(|(at, b)| (*at, b.damage / HP_SCALE, (b.radius.0 * 4) >> 16)).collect();
    assert_eq!(all, [(1, 10, 35), (S, 50, 50), (S * 5 / 2, 50, 50)]);
    assert!(delay_ticks > S * 5 / 2);
}

fn town(sides: [Faction; 2], more: &[(u8, &str, i64, i64)]) -> World {
    let mut map = g2_rules::crater_ridge();
    let body = [Fx::from_ratio(27, 10); 2];
    map.civilians = vec![House { at: Vec2::from_int(200, 200), radius: Fx::from_int(3), body, facing: Angle(0) }];
    stage_on(map, &sides, &[], forces(sides, more)).w
}

fn holds(w: &mut World, who: &[EntityId]) -> EntityId {
    let house = first(w, None, def("Town House"));
    let owner = w.entity(who[0]).unwrap().owner.unwrap();
    assert_eq!(order(w, owner, CommandKind::Garrison { units: who.to_vec(), container: house }), vec![]);
    until(w, 30 * S, "getting in", |w| who.iter().all(|&u| w.entity(u).unwrap().inside.is_some()));
    house
}

/// A house only snipers hold stays nobody's to those they shoot at, who don't shoot back. With one
/// rifleman in it, or a detector near, it is an enemy's.
#[test]
fn snipers_hold_a_house_in_secret() {
    let shot_at = |more: &[(u8, &str, i64, i64)], also: &str| {
        let mut near = vec![(0, "EU Sniper", 200, 190)];
        near.extend((0..8).map(|k| (1, "GLA Rebel", 186 + 4 * k, 223)));
        let mut w = town([Eu, Gla], &[&near, more].concat());
        let mut men = all(&w, P0, def("EU Sniper"));
        if !also.is_empty() {
            men.push(the(&w, P0, also));
        }
        let house = holds(&mut w, &men);
        let (mut lost, mut back) = (false, false);
        for _ in 0..12 * S {
            w.step();
            lost |= all(&w, P1, def("GLA Rebel")).len() < 8;
            back |= w.events().iter().any(|e| matches!(*e, Event::Hit { target, .. } if target == house));
        }
        let e = w.entity(house).unwrap();
        assert_eq!(e.owner, Some(P0));
        (lost, back, w.secret(P1, e), w.secret(P0, e))
    };
    assert_eq!(shot_at(&[], ""), (true, false, true, false));
    assert_eq!(shot_at(&[(0, "EU Recon Trooper", 195, 190)], "EU Recon Trooper"), (true, true, false, false));
    let (_, back, secret, _) = shot_at(&[(1, "GLA Radar Van", 215, 245), (1, "GLA Technical", 190, 240)], "");
    assert!(back && !secret);
}

/// Somebody who suspects can have it fired at all the same, as any empty house.
#[test]
fn a_secret_house_can_be_fired_at_on_suspicion() {
    let mut w = town([Eu, Gla], &[(0, "EU Sniper", 200, 190), (1, "GLA Scorpion Tank", 200, 240)]);
    let (sniper, tank) = (the(&w, P0, "EU Sniper"), the(&w, P1, "GLA Scorpion Tank"));
    let house = holds(&mut w, &[sniper]);
    let before = hp(&w, house);
    assert!(w.looks_unclaimed(P1, w.entity(house).unwrap()));
    assert_eq!(order(&mut w, P1, CommandKind::Attack { units: vec![tank], target: house }), vec![]);
    run(&mut w, 10 * S);
    assert!(hp(&w, house) < before);
}

/// Everybody the saboteur's act can be aimed at is a building of somebody's side.
#[test]
fn only_sides_buildings_are_sabotaged() {
    let act = rules().def(def("GLA Saboteur")).abilities.iter().find_map(|a| match a.kind {
        AbilityKind::Act { act: act @ Act::Sabotage { .. }, .. } => Some(act),
        _ => None,
    });
    assert!(rules().defs.iter().filter(|d| act.unwrap().takes(d)).all(|d| d.is_building() && d.faction.is_some()));
}
