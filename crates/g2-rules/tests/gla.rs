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

/// A scene with the first side under `general`.
fn under(general: &str, sides: [Faction; 2], more: &[(u8, &str, i64, i64)]) -> World {
    let g = rules().generals.iter().position(|g| g.name == general).unwrap() as u16;
    let mut s = stage(&sides, forces(sides, more));
    s.setup.players[0].general = Some(g2_sim::defs::GeneralId(g));
    World::with_mission(&s.setup, s.rules, g2_sim::mission::MissionId(0), g2_sim::mission::Difficulty::Normal)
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

/// A Technical takes five soldiers along, who don't fire; a tenth of their hit points is what they
/// lose with it.
#[test]
fn a_technical_carries_five() {
    let mut all_of_it = forces([Gla, Eu], &[(0, "GLA Technical", 200, 200)]);
    all_of_it.push(Force::new(0, def("GLA Rebel"), 200, 215).times(6));
    all_of_it.push(Force::new(1, def("EU Aegis Tank"), 200, 260).times(3));
    let mut w = stage(&[Gla, Eu], all_of_it).w;
    let (car, men) = (the(&w, P0, "GLA Technical"), all(&w, P0, def("GLA Rebel")));
    order(&mut w, P0, CommandKind::Garrison { units: men, container: car });
    until(&mut w, 20 * S, "five aboard", |w| w.occupants(car).len() == 5);
    assert!(!rules().def(def("GLA Technical")).garrison.unwrap().fires);
    let aboard = w.occupants(car);
    let tanks = all(&w, P1, def("EU Aegis Tank"));
    order(&mut w, P1, CommandKind::Attack { units: tanks.clone(), target: car });
    // Some were hit on the way in.
    let of = |w: &World| aboard.iter().map(|&m| hp(w, m)).collect::<Vec<_>>();
    let before = of(&w);
    until(&mut w, 60 * S, "its end", |w| w.entity(car).is_none());
    assert_eq!(of(&w), before.iter().map(|b| b - 12).collect::<Vec<_>>());
}

/// Both bombs fit into one truck, whichever comes first, and it goes off at a word.
#[test]
fn a_bomb_truck_takes_both_bombs() {
    for (first_bomb, then) in [("High Explosive Bomb", "Bio Bomb"), ("Bio Bomb", "High Explosive Bomb")] {
        let mut w = scene([Gla, Eu], &[(0, "GLA Bomb Truck", 200, 200), (1, "EU War Factory", 200, 222)]);
        let (truck, goal) = (the(&w, P0, "GLA Bomb Truck"), the(&w, P1, "EU War Factory"));
        for bomb in [first_bomb, then] {
            assert_eq!(does(&mut w, truck, bomb, Aim::Here), vec![]);
            until(&mut w, 8 * S, bomb, |w| w.entity(truck).unwrap().fitting.is_none());
        }
        assert_eq!(w.player(P0).credits, 49_000);
        assert_eq!(w.entity(truck).unwrap().def, def("GLA Bomb Truck (Both Bombs)"));
        let before = hp(&w, goal);
        assert_eq!(does(&mut w, truck, "Detonate Now", Aim::Here), vec![]);
        run(&mut w, 3);
        assert!(w.entity(truck).is_none() && hp(&w, goal) < before);
        let c = w.clouds()[0];
        assert_eq!((c.radius, c.damage), (Fx::from_int(20), 2 * HP_SCALE));
    }
}

/// The poison in a truck's bomb is the worse for Anthrax Beta.
#[test]
fn anthrax_beta_makes_the_bio_bomb_worse() {
    let near = [(0, "GLA Bomb Truck (Bio)", 200, 200), (0, "GLA Tech Lab", 60, 300)];
    let mut w = scene([Gla, Eu], &near);
    let (truck, lab) = (the(&w, P0, "GLA Bomb Truck (Bio)"), the(&w, P0, "GLA Tech Lab"));
    let upgrade = UpgradeId(rules().upgrades.iter().position(|u| u.name == "Anthrax Beta").unwrap() as u16);
    assert_eq!(order(&mut w, P0, CommandKind::Research { producer: lab, upgrade }), vec![]);
    until(&mut w, 90 * S, "research", |w| w.player(P0).upgrades.contains(&upgrade));
    assert_eq!(does(&mut w, truck, "Detonate Now", Aim::Here), vec![]);
    run(&mut w, 2);
    assert_eq!(w.clouds()[0].damage, 5 * HP_SCALE / 2);
}

/// Green Wind's truck starts with the plain bomb, and can only have the other one with poison, which Anthrax Beta
/// makes worse from the start.
#[test]
fn green_winds_truck_starts_plain() {
    let r = rules();
    let g = r.generals.iter().position(|g| g.name == "Green Wind").unwrap() as u16;
    let own = |name| r.def(r.own(Some(g2_sim::defs::GeneralId(g)), def(name)));
    let truck = own("GLA Bomb Truck");
    assert_eq!(truck.blast.unwrap().cloud, None);
    let names: Vec<_> = truck.abilities.iter().map(|a| a.name).collect();
    assert_eq!(names, ["Disguise", "Detonate Now", "Bio Bomb"]);
    assert_eq!(own("GLA Bomb Truck (Bio)").blast.unwrap().cloud.unwrap().damage, 2 * HP_SCALE);
}

/// A Mobile Chemist poisons the ground at a spot for as long as it is left to, 2 each fifth of a second
/// within 75. Afterwards it stays poisoned ten times as long, and after a few shots not at all.
#[test]
fn contaminated_ground_stays_so() {
    let spot = Vec2::from_int(200, 200);
    for seconds in [3, 1, 0] {
        let mut w = scene([Gla, Eu], &[(0, "GLA Mobile Chemist", 200, 210), (1, "EU Recon Trooper", 200, 188)]);
        let (car, man) = (the(&w, P0, "GLA Mobile Chemist"), the(&w, P1, "EU Recon Trooper"));
        assert_eq!(does(&mut w, car, "Contaminate Ground", Aim::Point(spot)), vec![]);
        until(&mut w, 10 * S, "the first of it", |w| {
            w.events().iter().any(|e| matches!(*e, Event::Sprayed { shooter, .. } if shooter == car))
        });
        let whole = hp(&w, man);
        run(&mut w, seconds * S);
        assert!(w.clouds().is_empty(), "not before it stops");
        if seconds == 3 {
            assert!(hp(&w, man) < whole, "{whole}");
        }
        order(&mut w, P0, CommandKind::Stop { units: vec![car] });
        run(&mut w, 2);
        if seconds == 0 {
            assert!(w.clouds().is_empty());
            continue;
        }
        let c = w.clouds()[0];
        assert_eq!((c.radius, c.damage), (Fx::from_int(20), 2 * HP_SCALE));
        let stays = (c.until - c.from) as i64 - (seconds * 10 * S) as i64;
        assert!((0..=6 * 10).contains(&stays), "{seconds}: {stays} more");
    }
}

/// Destroyed, it leaves a small pool of it.
#[test]
fn a_mobile_chemist_leaks() {
    let mut all_of_it = forces([Gla, Eu], &[(0, "GLA Mobile Chemist", 200, 200)]);
    all_of_it.push(Force::new(1, def("EU Aegis Tank"), 200, 235).times(3));
    let mut w = stage(&[Gla, Eu], all_of_it).w;
    let (car, tanks) = (the(&w, P0, "GLA Mobile Chemist"), all(&w, P1, def("EU Aegis Tank")));
    order(&mut w, P1, CommandKind::Attack { units: tanks, target: car });
    until(&mut w, 30 * S, "its end", |w| w.entity(car).is_none());
    run(&mut w, 2);
    let c = w.clouds()[0];
    assert_eq!((c.radius, c.damage, c.until - c.from), (Fx::from_int(3), 2 * HP_SCALE, 10 * S));
}

/// At the top rank it sprays what Anthrax Beta gives it, and has nothing more of the research then.
#[test]
fn a_heroic_chemist_has_the_stronger_toxin() {
    let near = [(0, "GLA Mobile Chemist", 200, 200), (0, "GLA Tech Lab", 60, 300)];
    let mut w = scene([Gla, Eu], &near);
    let (car, lab) = (the(&w, P0, "GLA Mobile Chemist"), the(&w, P0, "GLA Tech Lab"));
    let harm = |w: &World| w.weapon_of(w.entity(car).unwrap()).unwrap().damage;
    w.promote(car, 2);
    let elite = harm(&w);
    w.promote(car, 1);
    let heroic = harm(&w);
    assert!(heroic - elite >= 5 * HP_SCALE / 2, "{elite} {heroic}");
    let upgrade = UpgradeId(rules().upgrades.iter().position(|u| u.name == "Anthrax Beta").unwrap() as u16);
    order(&mut w, P0, CommandKind::Research { producer: lab, upgrade });
    until(&mut w, 90 * S, "research", |w| w.player(P0).upgrades.contains(&upgrade));
    assert_eq!(harm(&w), heroic);
}

/// Whoever rides in a Battle Bus loses half of their hit points when it is destroyed the first time. The
/// wreck is gone a second after the last has left it.
#[test]
fn a_battle_bus_shakes_its_riders() {
    let mut all_of_it = forces([Gla, Eu], &[(0, "GLA Battle Bus", 200, 200), (0, "GLA Rebel", 200, 215)]);
    all_of_it.push(Force::new(1, def("EU Aegis Tank"), 200, 235).times(4));
    let mut w = stage(&[Gla, Eu], all_of_it).w;
    let (bus, man) = (the(&w, P0, "GLA Battle Bus"), the(&w, P0, "GLA Rebel"));
    let tanks = all(&w, P1, def("EU Aegis Tank"));
    order(&mut w, P0, CommandKind::Garrison { units: vec![man], container: bus });
    until(&mut w, 20 * S, "aboard", |w| w.entity(man).unwrap().inside.is_some());
    order(&mut w, P1, CommandKind::Attack { units: tanks.clone(), target: bus });
    let before = hp(&w, man);
    until(&mut w, 60 * S, "its first end", |w| w.entity(bus).is_none());
    assert_eq!(before - hp(&w, man), 60);
    order(&mut w, P1, CommandKind::Move { units: tanks, target: Vec2::from_int(200, 380) });
    let wreck = the(&w, P0, "GLA Battle Bus Wreck");
    run(&mut w, 6 * S);
    assert!(w.entity(wreck).is_some(), "somebody is in it");
    let lost = w.stats(P0).buildings_lost;
    order(&mut w, P0, CommandKind::Evacuate { container: wreck });
    let took = until(&mut w, 3 * S, "its second end", |w| w.entity(wreck).is_none());
    assert!((S - 8..=S + 2).contains(&took), "{took}");
    assert_eq!(w.stats(P0).buildings_lost, lost);
}

/// A Terrorist shot down by riflemen takes nobody with him; one that is blown up does.
#[test]
fn a_terrorist_shot_dead_does_not_go_off() {
    for (killer, off, goes_off) in [("EU Recon Trooper", 22, false), ("EU Howitzer", 40, true)] {
        let near = [(0, "GLA Terrorist", 200, 200), (0, "GLA Radar Van", 200, 208), (1, killer, 200, 200 + off)];
        let mut w = scene([Gla, Eu], &near);
        let (man, gun) = (the(&w, P0, "GLA Terrorist"), the(&w, P1, killer));
        order(&mut w, P0, CommandKind::Hold { units: vec![man] });
        order(&mut w, P1, CommandKind::Attack { units: vec![gun], target: man });
        let mut blown = false;
        until(&mut w, 60 * S, "his end", |w| w.entity(man).is_none());
        for _ in 0..3 {
            w.step();
            blown |= w.events().iter().any(
                |e| matches!(*e, Event::Landed { source: g2_sim::world::ShellSource::Blast { def: d }, .. } if d == def("GLA Terrorist")),
            );
        }
        assert_eq!(blown, goes_off, "{killer}");
    }
}

/// What a Rebel learns from a building taken, and how soon he can lay the next trap.
#[test]
fn rebels_learn_and_lay_traps_as_there() {
    let r = rules();
    let learns = ["GLA Rebel", "EU Recon Trooper", "APA Red Guard", "APA Commando"].map(|n| r.def(def(n)).learns);
    assert_eq!(learns, [12, 15, 4, 20]);
    let trap = r.def(def("GLA Rebel")).abilities.iter().find(|a| a.name == "Booby Trap").unwrap();
    assert_eq!(trap.cooldown_ticks, 15 * S / 2);
}

fn upgrade(name: &str) -> UpgradeId {
    UpgradeId(rules().upgrades.iter().position(|u| u.name == name).unwrap() as u16)
}

fn learn(w: &mut World, producer: &str, name: &str) {
    let (producer, upgrade) = (the(w, P0, producer), upgrade(name));
    assert_eq!(order(w, P0, CommandKind::Research { producer, upgrade }), vec![], "{name}");
    until(w, 90 * S, name, |w| w.player(P0).upgrades.contains(&upgrade));
}

/// What `unit`'s first weapon does to the ground and to aircraft.
fn harm(w: &World, unit: EntityId) -> (i32, Option<i32>) {
    let gun = w.weapon_of(w.entity(unit).unwrap()).unwrap();
    (gun.damage, gun.air_damage)
}

/// AP Rockets better the Scorpion's rocket and not its gun.
#[test]
fn ap_rockets_better_the_scorpions_rocket() {
    let near = [(0, "GLA Scorpion Tank", 200, 200), (0, "GLA War Factory", 60, 300), (0, "GLA Black Market", 130, 330)];
    let mut w = scene([Gla, Eu], &near);
    let tank = the(&w, P0, "GLA Scorpion Tank");
    learn(&mut w, "GLA War Factory", "Scorpion Rocket");
    let rocket = |w: &World| {
        let e = w.entity(tank).unwrap();
        w.second_of(e).map(|(g, _)| w.unit_weapon(e, g).damage / HP_SCALE)
    };
    assert_eq!((harm(&w, tank).0, rocket(&w)), (20 * HP_SCALE, Some(100)));
    learn(&mut w, "GLA Black Market", "AP Rockets");
    assert_eq!((harm(&w, tank).0, rocket(&w)), (20 * HP_SCALE, Some(125)));
}

/// What their command center grants in Zero Hour two of the generals have from the start: Green Wind the
/// poison of the shells and the worse one of everything, Short Fuse the traps in buildings.
#[test]
fn some_research_is_the_generals_from_the_start() {
    let near = [(0, "GLA Scorpion Tank", 200, 200), (0, "GLA Mobile Chemist", 230, 200)];
    let w = under("Green Wind", [Gla, Eu], &near);
    let tank = w.entity(the(&w, P0, "GLA Toxin Tank")).unwrap();
    assert_eq!(w.second_of(tank), None, "its rocket is researched");
    let pool = w.weapon_of(tank).unwrap().residue.expect("poison");
    assert_eq!((pool.radius, pool.damage), (Fx::from_ratio(15, 8), 5 * HP_SCALE / 2));
    let chemist = general_def("Green Wind", "GLA Mobile Chemist");
    assert_eq!(harm(&w, first(&w, P0, chemist)).0, 25 * HP_SCALE / 2);

    let w = under("Short Fuse", [Gla, Eu], &[]);
    assert_eq!(w.player(P0).upgrades, [upgrade("Booby Trap")]);
    assert!(scene([Gla, Eu], &[]).player(P0).upgrades.is_empty());
}

fn general_def(general: &str, name: &str) -> DefId {
    let g = rules().generals.iter().position(|g| g.name == general).unwrap() as u16;
    rules().own(Some(g2_sim::defs::GeneralId(g)), def(name))
}

/// Green Wind's strongest toxin: 40 a rocket on the ground, 50 in the air, and 20.5 from the chemist.
#[test]
fn the_strongest_toxin_is_as_there() {
    let near = [
        (0, "GLA Rocket Site", 200, 200),
        (0, "GLA Mobile Chemist", 230, 240),
        (0, "GLA RPG Trooper", 200, 240),
        (0, "GLA Tech Lab", 60, 300),
        (0, "GLA Black Market", 130, 330),
    ];
    let mut w = under("Green Wind", [Gla, Eu], &near);
    let find = |w: &World, name| first(w, P0, general_def("Green Wind", name));
    let (site, car, man) = (find(&w, "GLA Rocket Site"), find(&w, "GLA Mobile Chemist"), find(&w, "GLA RPG Trooper"));
    let lab = find(&w, "GLA Tech Lab");
    assert_eq!(harm(&w, site), (20 * HP_SCALE, Some(30 * HP_SCALE)));
    let u = upgrade("Stronger Toxins");
    assert_eq!(order(&mut w, P0, CommandKind::Research { producer: lab, upgrade: u }), vec![]);
    until(&mut w, 90 * S, "research", |w| w.player(P0).upgrades.contains(&u));
    assert_eq!(harm(&w, site), (40 * HP_SCALE, Some(50 * HP_SCALE)));
    assert_eq!((harm(&w, car).0, harm(&w, man).0), (41 * HP_SCALE / 2, 52 * HP_SCALE));
    learn(&mut w, "GLA Black Market", "AP Rockets");
    assert_eq!((harm(&w, site), harm(&w, man).0), ((50 * HP_SCALE, Some(50 * HP_SCALE)), 65 * HP_SCALE));
}

/// Green Wind's Terrorist leaves poison whatever he dies of, and blows up as anybody's does.
#[test]
fn green_winds_terrorist_always_leaves_poison() {
    for (killer, off, goes_off) in [("EU Recon Trooper", 26, false), ("EU Howitzer", 40, true)] {
        let near = [(0, "GLA Terrorist", 200, 200), (0, "GLA Radar Van", 200, 212), (1, killer, 200, 200 + off)];
        let mut w = under("Green Wind", [Gla, Eu], &near);
        let man = first(&w, P0, general_def("Green Wind", "GLA Terrorist"));
        let gun = the(&w, P1, killer);
        order(&mut w, P0, CommandKind::Hold { units: vec![man] });
        order(&mut w, P1, CommandKind::Attack { units: vec![gun], target: man });
        until(&mut w, 60 * S, "his end", |w| w.entity(man).is_none());
        let blasts = w.blasts().iter().filter(|b| b.shooter == man).count();
        assert_eq!(blasts, 1 + goes_off as usize, "{killer}");
        run(&mut w, 2);
        let pool = w.clouds()[0];
        assert_eq!((pool.radius, pool.damage), (Fx::from_ratio(15, 8), 5 * HP_SCALE / 2));
    }
}

/// Short Fuse's own, as their command sets have them: who has a button to go up with, and what goes off when
/// they are merely destroyed. The bus leaves its wreck first, which has the button too.
#[test]
fn who_of_short_fuses_goes_up() {
    let own = |name: &str| rules().def(general_def("Short Fuse", name));
    let button = |name: &str| {
        let a = own(name).abilities.iter().find(|a| a.name == "Self-destruct")?;
        let AbilityKind::Detonate { blast } = a.kind else { panic!() };
        Some(blast.map_or(0, |b| b.damage / HP_SCALE))
    };
    let shot = |name: &str| own(name).blast_by.and_then(|_| own(name).blast).map_or(0, |b| b.damage / HP_SCALE);
    for (name, on_command, destroyed) in [
        ("GLA Worker", Some(500), 50),
        ("GLA Rebel", Some(500), 50),
        ("GLA Agent", Some(500), 50),
        ("GLA Scorpion Tank", Some(500), 50),
        ("GLA Tunnel Network", Some(500), 50),
        ("GLA Rocket Artillery", Some(500), 500),
        ("GLA Rocket Site", Some(1400), 500),
        ("GLA Battle Bus", Some(0), 0),
        ("GLA Battle Bus Wreck", Some(500), 50),
        ("GLA Combat Cycle", None, 500),
        ("GLA Angry Mob", None, 0),
        ("GLA Command Center", None, 0),
        ("GLA Terrorist", None, 0),
    ] {
        assert_eq!((button(name), shot(name)), (on_command, destroyed), "{name}");
    }
}

/// On command it goes up once, not as if shot besides.
#[test]
fn self_destruction_is_one_blast() {
    let near = [(0, "GLA Tunnel Network", 200, 200), (0, "GLA Tech Lab", 60, 300)];
    let mut w = under("Short Fuse", [Gla, Eu], &near);
    let of = |w: &World, name| first(w, P0, general_def("Short Fuse", name));
    let (producer, u) = (of(&w, "GLA Tech Lab"), upgrade("Demolitions"));
    assert_eq!(order(&mut w, P0, CommandKind::Research { producer, upgrade: u }), vec![]);
    until(&mut w, 90 * S, "research", |w| w.player(P0).upgrades.contains(&u));
    let tunnel = of(&w, "GLA Tunnel Network");
    assert_eq!(does(&mut w, tunnel, "Self-destruct", Aim::Here), vec![]);
    until(&mut w, S, "its end", |w| w.entity(tunnel).is_none());
    let blasts: Vec<_> = w.blasts().iter().map(|b| b.blast.damage / HP_SCALE).collect();
    assert_eq!(blasts, [500]);
}

/// Short Fuse's Agent lays charges of both sorts, one to a building, and sets off those without a clock.
#[test]
fn short_fuses_agent_lays_charges() {
    let near = [(0, "GLA Agent", 200, 200), (1, "EU Barracks", 200, 250), (1, "EU Power Plant", 260, 200)];
    let mut w = under("Short Fuse", [Gla, Eu], &near);
    let (man, house, plant) = (
        first(&w, P0, general_def("Short Fuse", "GLA Agent")),
        the(&w, P1, "EU Barracks"),
        the(&w, P1, "EU Power Plant"),
    );
    let set = |w: &World| w.blasts().iter().filter(|b| b.on.is_some()).count();
    assert_eq!(does(&mut w, man, "Remote Charge", Aim::Unit(house)), vec![]);
    until(&mut w, 60 * S, "the first", |w| set(w) == 1);
    for again in ["Remote Charge", "Timed Charge"] {
        assert_ne!(does(&mut w, man, again, Aim::Unit(house)), vec![], "{again}: it has one");
    }
    assert_eq!(does(&mut w, man, "Remote Charge", Aim::Unit(plant)), vec![]);
    until(&mut w, 60 * S, "the second", |w| set(w) == 2);
    run(&mut w, 30 * S);
    assert_eq!(set(&w), 2, "they wait");
    order(&mut w, P0, CommandKind::Move { units: vec![man], target: Vec2::from_int(330, 300) });
    run(&mut w, 15 * S);
    let whole = hp(&w, house);
    assert_eq!(does(&mut w, man, "Detonate Charges", Aim::Here), vec![]);
    run(&mut w, 3);
    assert!(hp(&w, house) < whole && set(&w) == 0);
}

/// Mirage's Hijacker stays hidden on the move, anybody else's only standing still.
#[test]
fn mirages_hijacker_walks_unseen() {
    for (general, unseen) in [("Mirage", true), ("Short Fuse", false)] {
        // Short Fuse has none to train: one of the side's own.
        let d = general_def(general, "GLA Hijacker");
        let near = [(0, "GLA Hijacker", 200, 200)];
        let mut w = under(general, [Gla, Eu], &near);
        let man = first(&w, P0, d);
        run(&mut w, S);
        assert!(w.hidden(w.entity(man).unwrap()));
        order(&mut w, P0, CommandKind::Move { units: vec![man], target: Vec2::from_int(300, 200) });
        run(&mut w, S);
        assert_eq!(w.hidden(w.entity(man).unwrap()), unseen, "{general}");
    }
}

/// With the hit points of each.
const FAKES: [(&str, i32); 5] =
    [("Command Center", 1250), ("Barracks", 125), ("Supply Stash", 250), ("War Factory", 500), ("Black Market", 125)];

/// A fake is a quarter of the real one's price, and the rest makes it real. No rule takes it for one.
#[test]
fn a_fake_is_a_quarter_of_the_price() {
    let r = rules();
    for (name, left) in FAKES {
        let (fake, real) = (r.def(def(&format!("GLA Fake {name}"))), def(&format!("GLA {name}")));
        let AbilityKind::Refit { into, credits, .. } = fake.abilities[0].kind else { panic!("{name}") };
        assert_eq!((into, fake.fakes, fake.like), (real, Some(real), None), "{name}");
        let whole = r.def(real).cost.credits;
        assert_eq!((fake.cost.credits * 4, credits), (whole, whole * 3 / 4), "{name}");
        assert_eq!(fake.hp, left * HP_SCALE, "{name}");
        assert_eq!((fake.body, fake.radius), (r.def(real).body, r.def(real).radius));
        assert!(fake.produces.is_empty() && fake.researches.is_empty() && fake.income.is_none(), "{name}");
        assert!(fake.rebuilt.is_none() && fake.counts_for_victory() && !r.names(&[real], def(fake.name)), "{name}");
    }
}

/// A fake stash doesn't open the War Factory and brings no Worker; paid for, it is a stash in full health,
/// with its Worker, and everything that takes one is open.
#[test]
fn a_fake_becomes_real() {
    let mut w = scene([Gla, Eu], &[(0, "GLA Fake Supply Stash", 200, 200)]);
    let (stash, factory) = (the(&w, P0, "GLA Fake Supply Stash"), def("GLA War Factory"));
    run(&mut w, 5);
    assert!(!w.has_needs(P0, factory) && all(&w, P0, def("GLA Worker")).is_empty());
    let before = w.player(P0).credits;
    assert_eq!(does(&mut w, stash, "Become Real", Aim::Here), vec![]);
    assert_eq!(before - w.player(P0).credits, 1_125);
    let took = until(&mut w, 12 * S, "the real one", |w| w.entity(stash).unwrap().def == def("GLA Supply Stash"));
    assert!((10 * S - 2..=10 * S + 2).contains(&took), "{took}");
    assert_eq!(hp(&w, stash), 2_000);
    assert_eq!(all(&w, P0, def("GLA Worker")).len(), 1);
    assert!(w.has_needs(P0, factory));
}

/// What a fake has in it goes off as it is destroyed or as its owner says so, 200 within 50 and 50 within
/// 200, at its own side too; not as it is sold, nor while it goes up.
#[test]
fn a_fake_is_a_bomb() {
    let near = [
        (0, "GLA Fake Barracks", 200, 200),
        (1, "EU Aegis Tank", 200, 217),
        (0, "GLA Scorpion Tank", 235, 200),
        (0, "GLA Worker", 60, 370),
    ];
    let hurt = |w: &World, name: &str, who| {
        let e = w.entity(the(w, who, name)).unwrap();
        (w.max_hp(e) - e.hp) / HP_SCALE
    };
    let mut w = scene([Gla, Eu], &near);
    let fake = the(&w, P0, "GLA Fake Barracks");
    assert_eq!(does(&mut w, fake, "Blow Up", Aim::Here), vec![]);
    run(&mut w, 3);
    assert!(w.entity(fake).is_none());
    assert!(hurt(&w, "EU Aegis Tank", P1) > 0 && hurt(&w, "GLA Scorpion Tank", P0) > 0);

    let mut w = scene([Gla, Eu], &near);
    let fake = the(&w, P0, "GLA Fake Barracks");
    assert_eq!(order(&mut w, P0, CommandKind::Sell { building: fake }), vec![]);
    until(&mut w, 20 * S, "the sale", |w| w.entity(fake).is_none());
    run(&mut w, 3);
    assert_eq!(hurt(&w, "GLA Scorpion Tank", P0), 0);
}

/// Sabotage finds it out the hard way.
///
/// src: `SabotageFakeBuilding`.
#[test]
fn a_sabotaged_fake_goes_off() {
    let near =
        [(0, "GLA Saboteur", 200, 200), (1, "GLA Fake War Factory", 235, 200), (0, "GLA Scorpion Tank", 200, 230)];
    let mut w = scene([Gla, Gla], &near);
    let fake = sabotage(&mut w, "GLA Fake War Factory");
    run(&mut w, 3);
    assert!(w.entity(fake).is_none());
    assert!(hp(&w, the(&w, P0, "GLA Scorpion Tank")) < rules().def(def("GLA Scorpion Tank")).hp / HP_SCALE);
}

/// A general's fake looks like their own version of the building, and becomes that.
#[test]
fn a_fake_is_its_generals_own() {
    let mut w = under("Mirage", [Gla, Eu], &[(0, "GLA Fake Barracks", 200, 200)]);
    let (fake, own) = (the(&w, P0, "GLA Fake Barracks"), general_def("Mirage", "GLA Barracks"));
    assert_eq!(w.passes_for(w.entity(fake).unwrap()), own);
    assert_eq!(does(&mut w, fake, "Become Real", Aim::Here), vec![]);
    until(&mut w, 12 * S, "the real one", |w| w.entity(fake).unwrap().def == own);
}

/// The cycle of `w`'s first side.
fn cycle(w: &World) -> EntityId {
    w.entities().find(|e| e.owner == Some(P0) && w.ridden(e)).expect("no cycle").id
}

/// Has the first side's `who` get on its cycle and waits for that.
fn mount(w: &mut World, who: &str) -> (EntityId, EntityId) {
    let (bike, rider) = (cycle(w), the(w, P0, who));
    assert_eq!(order(w, P0, CommandKind::Garrison { units: vec![rider], container: bike }), vec![]);
    until(w, 30 * S, "the change", |w| w.entity(rider).unwrap().inside == Some(bike));
    (bike, rider)
}

/// A cycle has the weapon of who rides it, who throws the one before off, and the Terrorist's is slower.
/// Who isn't on the original's list stays on foot.
///
/// src: `RiderChangeContain`.
#[test]
fn a_cycle_is_what_its_rider_makes_it() {
    let gun =
        |w: &World, id| w.weapon_of(w.entity(id).unwrap()).map(|g| (g.damage / HP_SCALE, g.range.to_f32() as i32));
    for (who, arms) in [
        ("GLA Worker", None),
        ("GLA RPG Trooper", Some((40, 43))),
        ("GLA Agent", Some((180, 56))),
        ("GLA Terrorist", Some((700, 3))),
        ("GLA Hijacker", None),
        ("GLA Saboteur", None),
    ] {
        let mut w = scene([Gla, Eu], &[(0, "GLA Combat Cycle", 200, 200), (0, who, 210, 200)]);
        run(&mut w, 1);
        let bike = cycle(&w);
        let rebel = w.rider_of(bike).unwrap();
        assert_eq!(w.entity(rebel).unwrap().def, def("GLA Rebel"));
        assert_eq!(gun(&w, bike), Some((8, 37)));
        let (_, rider) = mount(&mut w, who);
        assert_eq!(gun(&w, bike), arms, "{who}");
        assert_eq!((w.rider_of(bike), w.entity(rebel).unwrap().inside), (Some(rider), None));
        let fast = rules().def(w.entity(bike).unwrap().def).speed();
        assert_eq!(fast < rules().def(def("GLA Combat Cycle")).speed(), who == "GLA Terrorist");
        assert_eq!(w.entity(bike).unwrap().owner, Some(P0));
    }
    let mut w = scene([Gla, Eu], &[(0, "GLA Combat Cycle", 200, 200), (0, "GLA Angry Mob", 210, 200)]);
    run(&mut w, 1);
    assert!(!w.admits(cycle(&w), the(&w, P0, "GLA Angry Mob")));
}

/// A rider brings his rank to the cycle and has the cycle's when he gets off. That takes a standing cycle,
/// and it is gone a second and a half later, harming nobody.
#[test]
fn a_cycle_left_alone_falls_over() {
    let mut w = scene([Gla, Eu], &[(0, "GLA Combat Cycle", 200, 200), (0, "GLA Agent", 210, 200)]);
    run(&mut w, 1);
    w.promote(the(&w, P0, "GLA Agent"), 2);
    let (bike, agent) = mount(&mut w, "GLA Agent");
    assert_eq!(w.rank(w.entity(bike).unwrap()), 2);
    w.promote(bike, 1);
    order(&mut w, P0, CommandKind::Move { units: vec![bike], target: Vec2::from_int(260, 200) });
    run(&mut w, S);
    let off = CommandKind::Evacuate { container: bike };
    assert_eq!(order(&mut w, P0, off.clone()), vec![g2_sim::command::Reject::CannotGarrison]);
    until(&mut w, 20 * S, "a stop", |w| w.entity(bike).unwrap().vel == Vec2::ZERO);
    assert_eq!(order(&mut w, P0, off), vec![]);
    let man = w.entity(agent).unwrap();
    assert_eq!((man.inside, w.rank(man), w.entity(bike).unwrap().owner), (None, 3, None));
    assert!(!w.crewless(bike));
    let took = until(&mut w, 3 * S, "the fall", |w| w.entity(bike).is_none());
    assert!((S..=3 * S / 2 + 2).contains(&took), "{took}");
}

/// The Terrorist's cycle goes up as he would, with 700 within 20 and 100 within 50; shot down it just falls,
/// and he with it either way.
#[test]
fn a_terrorist_rides_a_bomb() {
    let near = [(0, "GLA Combat Cycle", 200, 200), (0, "GLA Terrorist", 210, 200), (1, "APA Heavy Tank", 260, 200)];
    let mut w = scene([Gla, Apa], &near);
    run(&mut w, 1);
    let (bike, man) = mount(&mut w, "GLA Terrorist");
    let tank = the(&w, P1, "APA Heavy Tank");
    let full = hp(&w, tank);
    assert_eq!(order(&mut w, P0, CommandKind::Attack { units: vec![bike], target: tank }), vec![]);
    until(&mut w, 20 * S, "the blast", |w| w.entity(bike).is_none());
    run(&mut w, 3);
    assert!(w.entity(man).is_none());
    assert!(full - hp(&w, tank) >= 300, "{} of {full}", hp(&w, tank));

    let mut w = scene([Gla, Apa], &[near[0], near[1], (1, "APA Red Guard", 222, 200), (1, "APA Red Guard", 222, 206)]);
    run(&mut w, 1);
    let bike = mount(&mut w, "GLA Terrorist").0;
    // Else it goes for those who hit it.
    order(&mut w, P0, CommandKind::Hold { units: vec![bike] });
    until(&mut w, 60 * S, "the end", |w| w.entity(bike).is_none());
    assert!(w.blasts().iter().all(|b| b.shooter != bike));
    run(&mut w, 3);
    assert!(all(&w, P0, def("GLA Terrorist")).is_empty());
}

/// An Agent shoots the rider off a standing cycle, which falls over, and a moving one is wrecked under him.
///
/// src: `DAMAGE_KILLPILOT` in `ActiveBody::attemptDamage`.
#[test]
fn an_agent_shoots_a_rider_down() {
    for moving in [false, true] {
        let mut w = scene([Gla, Gla], &[(0, "GLA Agent", 200, 200), (1, "GLA Combat Cycle", 240, 200)]);
        run(&mut w, 1);
        let bike = w.entities().find(|e| e.owner == Some(P1) && w.ridden(e)).unwrap().id;
        let man = w.rider_of(bike).unwrap();
        let agent = the(&w, P0, "GLA Agent");
        if moving {
            order(&mut w, P1, CommandKind::Move { units: vec![bike], target: Vec2::from_int(190, 260) });
            run(&mut w, S / 2);
        }
        let slot = rules()
            .def(def("GLA Agent"))
            .abilities
            .iter()
            .position(|a| matches!(a.kind, AbilityKind::Act { act: Act::Unman, .. }));
        order(&mut w, P0, CommandKind::Ability { units: vec![agent], slot: slot.unwrap() as u8, aim: Aim::Unit(bike) });
        until(&mut w, 20 * S, "his death", |w| w.entity(man).is_none());
        run(&mut w, 2);
        assert_eq!(w.entity(bike).is_some(), !moving);
        run(&mut w, 2 * S);
        assert!(w.entity(bike).is_none() && all(&w, None, def("GLA Combat Cycle")).is_empty());
    }
}

/// Short Fuse's comes with a Terrorist, Mirage's with a Phantom whom nobody sees.
#[test]
fn a_generals_cycle_has_a_rider_of_its_own() {
    for (general, rider, hides) in [
        ("Short Fuse", "GLA Terrorist", false),
        ("Mirage", "GLA Phantom", true),
        ("Green Wind", "GLA Toxin Rebel", false),
    ] {
        let mut w = under(general, [Gla, Eu], &[(0, "GLA Combat Cycle", 200, 200)]);
        run(&mut w, 4 * S);
        let bike = cycle(&w);
        let man = w.entity(w.rider_of(bike).unwrap()).unwrap();
        assert_eq!(rules().def(man.def).name, rider, "{general}");
        assert_eq!(w.hidden(w.entity(bike).unwrap()), hides, "{general}");
        assert_eq!(all(&w, P0, man.def).len(), 1);
    }
}

fn people(w: &World) -> Vec<EntityId> {
    all(w, P0, def("GLA Angry Mob")).first().map_or(Vec::new(), |&m| w.people_of(m).map(|e| e.id).collect())
}

/// Has the enemy's tanks shoot at `who` until he is dead.
fn shoot(w: &mut World, who: EntityId) {
    let guns = all(w, P1, def("APA Gatling Tank"));
    order(w, P1, CommandKind::Attack { units: guns, target: who });
    until(w, 30 * S, "his end", |w| w.entity(who).is_none());
}

/// A mob begins with five, and every five seconds another comes until they are ten: four with pistols, three
/// with stones and three with petrol bombs. They go together, and nobody gives one of them orders.
#[test]
fn a_mob_is_ten_people() {
    let mut w = scene([Gla, Eu], &[(0, "GLA Angry Mob", 200, 200)]);
    run(&mut w, 2);
    assert_eq!(people(&w).len(), 5);
    run(&mut w, 6 * S);
    assert_eq!(people(&w).len(), 6);
    run(&mut w, 60 * S);
    let count = |name| all(&w, P0, def(name)).len();
    let arms = ["GLA Mob (Pistol)", "GLA Mob (Rock)", "GLA Mob (Petrol Bomb)"].map(count);
    assert_eq!(arms, [4, 3, 3]);
    let mob = the(&w, P0, "GLA Angry Mob");
    assert_eq!(hp(&w, mob), 500);
    let (one, to) = (people(&w)[0], Vec2::from_int(300, 260));
    let go = |who| CommandKind::Move { units: vec![who], target: to };
    order(&mut w, P0, go(one));
    run(&mut w, 2 * S);
    assert!(w.entity(one).unwrap().pos.distance(w.entity(mob).unwrap().pos) < Fx::from_int(12), "off alone");
    assert_eq!(order(&mut w, P0, go(mob)), vec![]);
    for _ in 0..40 * S {
        w.step();
        let at = w.entity(mob).unwrap().pos;
        assert!(w.people_of(mob).all(|e| e.pos.distance(at) < Fx::from_int(30)), "they have lost each other");
    }
    assert_eq!(people(&w).len(), 10);
    assert!(w.people_of(mob).all(|e| e.pos.distance(to) < Fx::from_int(15)));
}

/// Nobody can aim at the mob as such, only at its people. Who falls is replaced half a minute later.
#[test]
fn who_falls_of_a_mob_is_replaced() {
    let mut w = scene([Gla, Eu], &[(0, "GLA Angry Mob", 200, 200), (1, "APA Gatling Tank", 200, 300)]);
    run(&mut w, 40 * S);
    let (mob, tank) = (the(&w, P0, "GLA Angry Mob"), the(&w, P1, "APA Gatling Tank"));
    w.promote(tank, 3);
    assert_eq!(people(&w).len(), 10);
    let go = |y| CommandKind::Move { units: vec![tank], target: Vec2::from_int(200, y) };
    assert_eq!(order(&mut w, P1, go(228)), vec![]);
    let (mut lost, mut came, mut last) = (Vec::new(), Vec::new(), 10);
    for _ in 0..120 * S {
        w.step();
        let now = people(&w).len();
        if now < last && lost.is_empty() {
            // It can't be aimed at the mob as such, and is called off.
            w.submit(P1, CommandKind::Attack { units: vec![tank], target: mob });
            w.submit(P1, go(380));
        }
        assert_ne!(w.entity(tank).and_then(|t| t.order.target()), Some(mob));
        lost.extend((now..last).map(|_| w.tick()));
        came.extend((last..now).map(|_| w.tick()));
        last = now;
    }
    assert!(!lost.is_empty() && last == 10 && lost.len() == came.len(), "{lost:?} {came:?}");
    assert!((30 * S..=30 * S + 2).contains(&(came[0] - lost[0])), "{lost:?} {came:?}");
    assert!(lost.iter().zip(&came).all(|(l, c)| c - l >= 30 * S), "{lost:?} {came:?}");
}

/// With its last one the mob is gone, and only then does the enemy count it, once.
#[test]
fn a_mob_ends_with_its_last() {
    let tanks =
        [(1, "APA Gatling Tank", 200, 228), (1, "APA Gatling Tank", 215, 228), (1, "APA Gatling Tank", 185, 228)];
    let mut w = scene([Gla, Eu], &[&[(0, "GLA Angry Mob", 200, 200)], &tanks[..]].concat());
    run(&mut w, 1);
    all(&w, P1, def("APA Gatling Tank")).into_iter().for_each(|t| w.promote(t, 3));
    let mob = the(&w, P0, "GLA Angry Mob");
    while let Some(&one) = people(&w).first() {
        assert_eq!(w.stats(P1).kills, 0);
        assert!(w.entity(mob).is_some());
        shoot(&mut w, one);
    }
    run(&mut w, 2);
    assert!(w.entity(mob).is_none());
    assert_eq!((w.stats(P1).kills, w.stats(P0).units_lost), (1, 1));
}

/// Those with petrol bombs keep them; everybody else gets a rifle.
#[test]
fn a_mob_gets_rifles() {
    let near = [(0, "GLA Angry Mob", 200, 200), (0, "GLA Black Market", 60, 300), (0, "GLA Tech Lab", 130, 330)];
    let mut w = scene([Gla, Eu], &near);
    run(&mut w, 30 * S);
    let maker = rules().defs.iter().find(|d| d.researches.contains(&upgrade("Arm the Mob"))).unwrap().name;
    let gun = |w: &World, name| {
        let g = w.weapon_of(w.entity(the(w, P0, name)).unwrap()).unwrap();
        (g.damage / HP_SCALE, g.cooldown_ticks, g.shell.is_some())
    };
    assert_eq!(gun(&w, "GLA Mob (Pistol)"), (10, 8, false));
    assert_eq!(gun(&w, "GLA Mob (Rock)"), (40, 15, true));
    let bottle = gun(&w, "GLA Mob (Petrol Bomb)");
    learn(&mut w, maker, "Arm the Mob");
    assert_eq!(gun(&w, "GLA Mob (Pistol)"), (20, 8, false));
    assert_eq!(gun(&w, "GLA Mob (Rock)"), (20, 8, false));
    assert_eq!(gun(&w, "GLA Mob (Petrol Bomb)"), bottle);
}
