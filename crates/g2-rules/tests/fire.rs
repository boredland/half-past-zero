//! Poison, fire and firestorms, and what empties a house (`g2_sim::fire`), through public commands.

mod common;

use common::*;
use g2_rules::{crater_ridge, rules};
use g2_sim::command::Aim;
use g2_sim::defs::{DamageKind, HP_SCALE, UpgradeId};
use g2_sim::map::House;
use g2_sim::mission::Force;
use g2_sim::world::Event;
use g2_sim::{Angle, CommandKind, DefId, EntityId, Faction, Fx, Vec2, World};

fn def(name: &str) -> DefId {
    rules().find(name).unwrap_or_else(|| panic!("no {name}"))
}

fn scene(sides: [Faction; 2], forces: &[(u8, &str, i64, i64)]) -> Stage {
    let mut map = crater_ridge();
    let (radius, body) = (Fx::from_int(3), [Fx::from_int(3); 2]);
    map.civilians = vec![House { at: Vec2::from_int(200, 200), radius, body, facing: Angle::degrees(0) }];
    let cc = |i: usize| rules().command_center(sides[i]);
    let mut all = vec![Force::new(0, cc(0), 30, 370), Force::new(1, cc(1), 370, 30)];
    all.extend(forces.iter().map(|&(who, name, x, y)| Force::new(who, def(name), x, y)));
    stage_on(map, &sides, &[], all)
}

fn hp(w: &World, id: EntityId) -> i32 {
    w.entity(id).map_or(0, |e| e.hp)
}

fn attack(w: &mut World, who: g2_sim::PlayerId, units: &[EntityId], target: EntityId) {
    assert_eq!(order(w, who, CommandKind::Attack { units: units.to_vec(), target }), vec![]);
}

const AG: [Faction; 2] = [Faction::Gla, Faction::Apa];

/// The Mobile Chemist's one hit goes on ten times a second for three seconds, and then a soldier with more hit
/// points than that lives.
#[test]
fn poison_works_on_in_a_soldier() {
    // Far off, the shot's edge only.
    let mut stage = scene(AG, &[(0, "GLA Mobile Chemist", 200, 100), (1, "APA Red Guard", 230, 100)]);
    let w = &mut stage.w;
    let (chemist, man) = (first(w, P0, def("GLA Mobile Chemist")), first(w, P1, def("APA Red Guard")));
    attack(w, P0, &[chemist], man);
    until(w, 20 * S, "the first hit", |w| w.entity(man).is_none_or(|e| e.sick.is_some()));
    let sick = w.entity(man).unwrap().sick.unwrap();
    assert_eq!(sick.damage, 10 * HP_SCALE);
    // The chemist is called off, and the poison kills him for it all the same.
    order(w, P0, CommandKind::Move { units: vec![chemist], target: Vec2::from_int(120, 60) });
    let mut kind = None;
    until(w, 3 * S + 1, "his death", |w| {
        let died = |e: &Event| match *e {
            Event::Hit { target, kind, killed: true, .. } if target == man => Some(kind),
            _ => None,
        };
        kind = kind.or(w.events().iter().find_map(died));
        w.entity(man).is_none()
    });
    assert_eq!(w.stats(P0).kills, 1);
    // And so he is seen to die of it.
    assert_eq!(kind, Some(DamageKind::Poison));
    stage.replays();
}

/// What is no soldier loses what hits it and nothing more.
#[test]
fn poison_does_not_stay_in_a_vehicle() {
    let mut stage = scene(AG, &[(0, "GLA Mobile Chemist", 200, 100), (1, "APA Warlord Tank", 220, 100)]);
    let w = &mut stage.w;
    let (chemist, tank) = (first(w, P0, def("GLA Mobile Chemist")), first(w, P1, def("APA Warlord Tank")));
    order(w, P1, CommandKind::Hold { units: vec![tank] });
    attack(w, P0, &[chemist], tank);
    until(w, 20 * S, "a hit", |w| hp(w, tank) < w.max_hp(w.entity(tank).unwrap()));
    assert!(w.entity(tank).unwrap().sick.is_none());
}

/// A mender near by stops it.
#[test]
fn healing_stops_poison() {
    let g = rules().def(def("GLA Rebel"));
    assert_eq!(g.burns, 0);
    let mut stage = scene(
        [Faction::Apa, Faction::Gla],
        &[(0, "APA Feed Tower", 215, 100), (0, "APA Red Guard", 224, 100), (1, "GLA Mobile Chemist", 262, 100)],
    );
    let w = &mut stage.w;
    let (man, chemist) = (first(w, P0, def("APA Red Guard")), first(w, P1, def("GLA Mobile Chemist")));
    attack(w, P1, &[chemist], man);
    until(w, 20 * S, "poison", |w| w.entity(man).is_none_or(|e| e.sick.is_some()));
    let until_ = w.entity(man).expect("he lives yet").sick.unwrap().until;
    order(w, P1, CommandKind::Move { units: vec![chemist], target: Vec2::from_int(390, 60) });
    until(w, 2 * S, "it to end", |w| w.entity(man).is_none_or(|e| e.sick.is_none()));
    assert!(w.tick() < until_ || w.entity(man).is_none());
}

/// Flames set a tank alight once they have taken twenty hit points off it, for five seconds, and it loses three of
/// them, against its armour, every half second.
#[test]
fn what_is_flamed_burns_on() {
    let mut stage =
        scene([Faction::Apa, Faction::Eu], &[(0, "APA Dragon Tank", 200, 100), (1, "EU Bulldozer", 212, 100)]);
    let w = &mut stage.w;
    let (dragon, dozer) = (first(w, P0, def("APA Dragon Tank")), first(w, P1, def("EU Bulldozer")));
    let full = hp(w, dozer);
    attack(w, P0, &[dragon], dozer);
    until(w, 20 * S, "it burns", |w| w.entity(dozer).is_none_or(|e| e.burning()));
    let lost = full - hp(w, dozer);
    assert!((20 * HP_SCALE..40 * HP_SCALE).contains(&lost), "{lost}");
    order(w, P0, CommandKind::Move { units: vec![dragon], target: Vec2::from_int(60, 60) });
    let share = rules().def(def("EU Bulldozer")).resists[DamageKind::Flame as usize];
    let each = 3 * HP_SCALE * share / 100;
    // It is flamed in passing for a while yet.
    let (mut last, mut flamed, mut times) = (hp(w, dozer), w.tick(), 0);
    until(w, 30 * S, "it goes out", |w| {
        let now = hp(w, dozer);
        if last - now > each {
            (flamed, times) = (w.tick(), 0);
        } else if now < last {
            times += 1;
        }
        last = now;
        w.entity(dozer).is_none_or(|e| !e.burning())
    });
    assert!(w.tick() - flamed <= 5 * S && times <= 10, "{} ticks, {times} times", w.tick() - flamed);
    assert!(times >= 4, "it burned on by itself: {times} times");
}

/// One Thunderfist leaves burning ground; three whose shells fall together set off a firestorm, which grows and
/// goes out again.
#[test]
fn three_shells_make_a_firestorm() {
    for n in [1, 3] {
        let mut forces = vec![(1, "EU Command Center", 330, 330), (1, "EU Barracks", 200, 120)];
        forces.extend(
            [(0, "APA Thunderfist", 185, 60), (0, "APA Thunderfist", 200, 60), (0, "APA Thunderfist", 215, 60)]
                .iter()
                .take(n),
        );
        let mut stage = scene([Faction::Apa, Faction::Eu], &forces);
        let w = &mut stage.w;
        let (guns, target) = (all(w, P0, def("APA Thunderfist")), first(w, P1, def("EU Barracks")));
        attack(w, P0, &guns, target);
        let mut widest = Fx::ZERO;
        let mut fires = 0;
        for _ in 0..12 * S {
            w.step();
            fires += w.events().iter().filter(|e| matches!(e, Event::Landed { .. })).count();
            for c in w.clouds().iter().filter(|c| c.kind == DamageKind::Flame && c.from <= w.tick()) {
                widest = widest.max(c.reach(w.tick()));
            }
        }
        assert!(fires >= 2 * n, "{fires} shells");
        let grew = widest * Fx::from_int(4);
        if n == 1 {
            assert_eq!(grew, Fx::from_int(30));
        } else {
            assert!(grew > Fx::from_int(85) && grew <= Fx::from_int(90), "{grew:?}");
        }
        stage.replays();
    }
}

/// Two hold the house in the middle; what each of these does to them, and how long the house's hit points hold.
#[test]
fn houses_are_emptied() {
    for (side, who, clears) in [
        (Faction::Eu, "EU Railgun Tank", true),
        (Faction::Eu, "EU Recon Trooper", true),
        (Faction::Apa, "APA Dragon Tank", true),
        (Faction::Gla, "GLA Mobile Chemist", true),
        (Faction::Eu, "EU Fox LRV", false),
    ] {
        let mut forces = vec![(0, who, 160, 200), (1, "APA Red Guard", 212, 200), (1, "APA Red Guard", 212, 206)];
        if who == "EU Recon Trooper" {
            forces.extend([(0, "EU Barracks", 60, 320), (0, "EU Power Plant", 90, 340)]);
        }
        let mut stage = scene([side, Faction::Apa], &forces);
        let w = &mut stage.w;
        let unit = first(w, P0, def(who));
        let men = all(w, P1, def("APA Red Guard"));
        let house = w.entities().find(|e| e.owner.is_none() && w.rules.def(e.def).garrison.is_some()).unwrap().id;
        order(w, P0, CommandKind::Hold { units: vec![unit] });
        order(w, P1, CommandKind::Garrison { units: men.clone(), container: house });
        until(w, 20 * S, "them in it", |w| w.occupants(house).len() == 2);
        if who == "EU Recon Trooper" {
            let shop = first(w, P0, def("EU Barracks"));
            let upgrade = UpgradeId(rules().upgrades.iter().position(|u| u.name == "Flash Bangs").unwrap() as u16);
            assert_eq!(order(w, P0, CommandKind::Research { producer: shop, upgrade }), vec![]);
            until(w, 120 * S, "flash bangs", |w| w.player(P0).upgrades.contains(&upgrade));
            let d = rules().def(def(who));
            let slot = d.abilities.iter().position(|a| a.name == "Flash Bangs").unwrap() as u8;
            assert_eq!(order(w, P0, CommandKind::Ability { units: vec![unit], slot, aim: Aim::Here }), vec![]);
        }
        attack(w, P0, &[unit], house);
        let before = hp(w, house);
        for _ in 0..20 * S {
            if w.occupants(house).is_empty() || w.entity(unit).is_none() {
                break;
            }
            w.step();
        }
        let left = men.iter().filter(|&&m| w.entity(m).is_some()).count();
        assert_eq!(left == 0, clears, "{who}: {left} left");
        if clears && who != "EU Railgun Tank" {
            assert_eq!(hp(w, house), before, "{who}: the house is whole");
        }
    }
}

/// The slot of the Dragon Tank's wall.
fn wall(who: DefId) -> u8 {
    rules().def(who).abilities.iter().position(|a| a.name == "Fire Wall").expect("a wall") as u8
}

/// The Dragon Tank drives up and lays a wall of fire over 120 degrees, as far off as it was told, which creeps on
/// outward for four seconds; it goes on until it is told something else, and burns friend and foe.
#[test]
fn a_wall_of_fire() {
    let d = def("APA Dragon Tank");
    let mut stage = scene(
        [Faction::Apa, Faction::Eu],
        &[(0, "APA Dragon Tank", 200, 80), (0, "APA Red Guard", 206, 119), (1, "EU Recon Trooper", 194, 119)],
    );
    let w = &mut stage.w;
    let (tank, own, foe) = (first(w, P0, d), first(w, P0, def("APA Red Guard")), first(w, P1, def("EU Recon Trooper")));
    for (p, u) in [(P0, own), (P1, foe)] {
        order(w, p, CommandKind::Hold { units: vec![u] });
    }
    let at = Vec2::from_int(200, 110);
    let lay = CommandKind::Ability { units: vec![tank], slot: wall(d), aim: Aim::Point(at) };
    assert_eq!(order(w, P0, lay), vec![]);
    until(w, 20 * S, "the first flame", |w| !w.clouds().is_empty());
    let from = w.entity(tank).unwrap().pos;
    let far = from.distance(at);
    let reach = rules().def(d).radius + Fx::from_ratio(25, 4);
    assert!(far <= reach && far > reach - Fx::from_int(1), "{far:?} of {reach:?}");
    // Every flame lands that far off; one every other tick, to both sides.
    let (mut shots, mut sides) = (0, [0; 2]);
    for _ in 0..10 * S {
        w.step();
        for e in w.events() {
            if let Event::Hit { target, shooter, .. } = *e {
                assert!(target != tank || shooter == foe, "it is proof against its own");
            }
            let Event::Sprayed { shooter, at: spot, .. } = *e else { continue };
            assert_eq!(shooter, tank);
            shots += 1;
            assert!((spot.distance(from) - far).abs() < Fx::from_ratio(1, 4));
            let off = (at - from).bearing().off((spot - from).bearing());
            assert!(off.abs() <= Angle::degrees(61).0 as i32, "{off}");
            sides[(off > 0) as usize] = sides[(off > 0) as usize].max(off.abs());
        }
    }
    assert_eq!(shots, 10 * S / 2);
    assert!(sides.iter().all(|&s| s >= Angle::degrees(55).0 as i32), "{sides:?}");
    assert!(w.entity(own).is_none() && w.entity(foe).is_none(), "both burn");
    // As many as were laid in four seconds, the oldest a hundred of the original's units further out.
    assert!((58..=60).contains(&w.clouds().len()), "{}", w.clouds().len());
    let out = w.clouds().iter().map(|c| c.at.distance(from) - far).max().unwrap();
    assert!((23..=25).contains(&out.floor_int()), "{out:?}");
    // Told to stop, it does, and the fire goes out.
    order(w, P0, CommandKind::Stop { units: vec![tank] });
    for _ in 0..4 * S + 1 {
        w.step();
        assert!(!w.events().iter().any(|e| matches!(e, Event::Sprayed { .. })));
    }
    assert!(w.clouds().is_empty());
    stage.replays();
}

/// Black Napalm makes the flames and what they leave a quarter hotter.
#[test]
fn black_napalm_heats_the_wall() {
    let d = def("APA Dragon Tank");
    let mut stage = scene(
        [Faction::Apa, Faction::Eu],
        &[
            (0, "APA Dragon Tank", 200, 80),
            (0, "APA War Factory", 80, 330),
            (0, "APA Power Plant", 60, 290),
            (0, "APA Tech Lab", 110, 290),
        ],
    );
    let w = &mut stage.w;
    let tank = first(w, P0, d);
    let aim = Aim::Point(Vec2::from_int(200, 100));
    let lay = CommandKind::Ability { units: vec![tank], slot: wall(d), aim };
    assert_eq!(order(w, P0, lay), vec![]);
    until(w, 20 * S, "the first flame", |w| !w.clouds().is_empty());
    assert_eq!(w.clouds()[0].damage, 4 * HP_SCALE);
    let upgrade = UpgradeId(rules().upgrades.iter().position(|u| u.name == "Black Napalm").unwrap() as u16);
    let shop = w
        .entities()
        .find(|e| e.owner == Some(P0) && rules().def(e.def).researches.contains(&upgrade))
        .expect("somebody researches it")
        .id;
    assert_eq!(order(w, P0, CommandKind::Research { producer: shop, upgrade }), vec![]);
    until(w, 120 * S, "it", |w| w.player(P0).upgrades.contains(&upgrade));
    w.step();
    w.step();
    assert_eq!(w.clouds().last().unwrap().damage, 5 * HP_SCALE);
}
