//! What the APA and its generals have from Zero Hour's China that nothing else here covers.

mod common;

use common::*;
use g2_rules::generals::CRITICAL_MASS;
use g2_rules::rules;
use g2_sim::command::{Aim, Reject};
use g2_sim::defs::{DamageKind, GeneralId, HP_SCALE, UpgradeId};
use g2_sim::entity::FlightPhase;
use g2_sim::mission::Force;
use g2_sim::world::{Cloud, Event, ShellSource};
use g2_sim::{CommandKind, DefId, EntityId, Faction, Fx, PlayerId, Vec2, World};

const V: fn(i64, i64) -> Vec2 = Vec2::from_int;

fn def(name: &str) -> DefId {
    rules().find(name).unwrap_or_else(|| panic!("no {name}"))
}

/// The APA, under `general` if any, against the EU: a command center of each in a corner, and `forces` by name.
fn scene(general: Option<GeneralId>, forces: &[(u8, &str, i64, i64)]) -> World {
    let mut all =
        vec![Force::new(0, def("APA Command Center"), 30, 370), Force::new(1, def("EU Command Center"), 370, 30)];
    all.extend(forces.iter().map(|&(who, name, x, y)| Force::new(who, def(name), x, y)));
    let mut s = stage(&[Faction::Apa, Faction::Eu], all);
    s.setup.players[0].general = general;
    World::with_mission(&s.setup, s.rules, g2_sim::mission::MissionId(0), g2_sim::mission::Difficulty::Normal)
}

/// `who`'s `name`, in their general's version.
fn the(w: &World, who: PlayerId, name: &str) -> EntityId {
    first(w, who, w.rules.own(w.player(who).general, def(name)))
}

fn hp(w: &World, id: EntityId) -> i32 {
    w.entity(id).map_or(0, |e| e.hp) / HP_SCALE
}

fn research(w: &mut World, name: &str) {
    let upgrade = UpgradeId(rules().upgrades.iter().position(|u| u.name == name).unwrap() as u16);
    let shop = |e: &&g2_sim::Entity| e.owner == Some(P0) && rules().def(e.def).researches.contains(&upgrade);
    let producer = w.entities().find(shop).unwrap_or_else(|| panic!("nobody researches {name}")).id;
    assert_eq!(order(w, P0, CommandKind::Research { producer, upgrade }), vec![]);
    until(w, 120 * S, name, |w| w.player(P0).upgrades.contains(&upgrade));
}

fn does(w: &mut World, unit: EntityId, name: &str, aim: Aim) -> Vec<Reject> {
    let d = rules().def(w.entity(unit).unwrap().def);
    let slot = d.abilities.iter().position(|a| a.name == name).unwrap_or_else(|| panic!("{} has no {name}", d.name));
    order(w, P0, CommandKind::Ability { units: vec![unit], slot: slot as u8, aim })
}

fn attack(w: &mut World, who: PlayerId, units: Vec<EntityId>, target: EntityId) {
    assert_eq!(order(w, who, CommandKind::Attack { units, target }), vec![]);
}

/// What `by` hit in the next `ticks`: when, with what and for how much.
fn hits(w: &mut World, by: EntityId, ticks: u32) -> Vec<(u32, DamageKind, i32)> {
    let mut out = Vec::new();
    for t in 0..ticks {
        w.step();
        out.extend(w.events().iter().filter_map(|e| match *e {
            Event::Hit { shooter, kind, damage, .. } if shooter == by => Some((t, kind, damage)),
            _ => None,
        }));
    }
    out
}

fn radiation(w: &World) -> Vec<Cloud> {
    w.clouds().iter().filter(|c| c.kind == DamageKind::Radiation).copied().collect()
}

/// A Gatling Turret fires at twice its rate from the second shot in a row and at three times from the sixth, a step
/// sooner than the tank.
#[test]
fn a_gatling_turret_spins_up() {
    let mut w = scene(
        None,
        &[
            (0, "APA Gatling Turret", 200, 200),
            (0, "APA Power Plant", 60, 300),
            (1, "EU Barracks", 240, 200),
            (0, "APA Tech Lab", 110, 300),
        ],
    );
    let (turret, target) = (the(&w, P0, "APA Gatling Turret"), the(&w, P1, "EU Barracks"));
    w.submit(P0, CommandKind::Attack { units: vec![turret], target });
    let plain = hits(&mut w, turret, 10 * S);
    let at: Vec<u32> = plain.iter().map(|h| h.0).collect();
    let gaps: Vec<u32> = at.windows(2).map(|p| p[1] - p[0]).take(9).collect();
    let (first, second, third) = (gaps[0], gaps[1], gaps[8]);
    assert!(first > second && second > third, "{gaps:?}");
    assert!(gaps[1..5].iter().all(|&g| g == second) && gaps[5..].iter().all(|&g| g == third), "{gaps:?}");
    research(&mut w, "Chain Guns");
    assert_eq!(hits(&mut w, turret, S)[0].2, plain[0].2 * 5 / 4, "Chain Guns are for it too");
}

/// The EU's tanks shoot `target` down.
fn shoot_down(w: &mut World, target: EntityId) {
    let units = all(w, P1, def("EU Aegis Tank"));
    attack(w, P1, units, target);
    until(w, 180 * S, "its end", |w| w.entity(target).is_none());
}

/// A power plant and a silo blow up and leave radiation, under every general.
#[test]
fn plants_and_silos_leave_radiation() {
    let of_china = |&g: &GeneralId| rules().general(g).faction == Faction::Apa;
    let generals = (0..rules().generals.len() as u16).map(GeneralId).filter(of_china).map(Some).chain([None]);
    for general in generals {
        for name in ["APA Power Plant", "APA Nuclear Silo"] {
            let mut forces = vec![(0, name, 200, 200), (0, "APA Crane", 200, 223)];
            forces.extend((0..12).map(|k| (1, "EU Aegis Tank", 145 + 10 * k, if k % 2 == 0 { 145 } else { 155 })));
            let mut w = scene(general, &forces);
            let (it, crane) = (the(&w, P0, name), the(&w, P0, "APA Crane"));
            let source = ShellSource::Blast { def: w.entity(it).unwrap().def };
            shoot_down(&mut w, it);
            let whole = hp(&w, crane);
            let radius = Fx::from_ratio(25, 2);
            let blast =
                |e: &Event| matches!(*e, Event::Landed { radius: r, source: s, .. } if (s, r) == (source, radius));
            until(&mut w, S, "the blast", |w| w.events().iter().any(blast));
            let left = radiation(&w);
            assert_eq!(left.len(), 1, "{general:?} {name}");
            assert_eq!((left[0].radius, left[0].damage), (radius, 15 * HP_SCALE));
            assert_eq!(left[0].until - left[0].from, 30 * S);
            run(&mut w, 2);
            assert!(hp(&w, crane) < whole, "{name}: whoever is beside it");
        }
    }
}

/// A transport's Gatling Cannon is a gun of its own: the one in its nose goes on firing. It finds what hides within
/// 200 (50 here), and Chain Guns are for it alone.
#[test]
fn a_transports_gatling_is_a_second_gun() {
    let name = "APA Air Transport (Gatling)";
    let mut w = scene(
        None,
        &[
            (0, name, 200, 200),
            (0, "APA Tech Lab", 60, 300),
            (0, "APA Power Plant", 110, 300),
            (1, "EU Barracks", 220, 200),
        ],
    );
    let (it, target) = (the(&w, P0, name), the(&w, P1, "EU Barracks"));
    let best =
        |hits: &[(u32, DamageKind, i32)], kind| hits.iter().filter(|h| h.1 == kind).map(|h| h.2).max().unwrap_or(0);
    attack(&mut w, P0, vec![it], target);
    let plain = hits(&mut w, it, 5 * S);
    let (nose, top) = (best(&plain, DamageKind::Vulcan), best(&plain, DamageKind::Gatling));
    assert!(nose > 0 && top > 0, "{nose} and {top}");
    assert_eq!(order(&mut w, P0, CommandKind::Move { units: vec![it], target: V(200, 330) }), vec![]);
    research(&mut w, "Chain Guns");
    attack(&mut w, P0, vec![it], target);
    until(&mut w, 60 * S, "both again", |w| hit(w, it, target));
    let chained = hits(&mut w, it, 5 * S);
    assert_eq!(best(&chained, DamageKind::Vulcan), nose);
    assert_eq!(best(&chained, DamageKind::Gatling), top * 5 / 4);

    for (name, finds) in [(name, true), ("APA Air Transport", false)] {
        let mut w = scene(None, &[(0, name, 200, 200), (1, "EU Sniper", 245, 200)]);
        let sniper = the(&w, P1, "EU Sniper");
        run(&mut w, 2);
        assert_eq!(w.vision(P0).detected.contains(&sniper), finds, "{name}");
    }
}

/// A Shadow Tank's beam stops what drives and nothing in the air.
#[test]
fn the_beam_reaches_nothing_in_the_air() {
    for (name, stops) in [("EU Longbow", false), ("EU Aegis Tank", true)] {
        let mut w = scene(None, &[(0, "APA Shadow Tank", 200, 200), (1, name, 235, 200)]);
        let (tank, target) = (the(&w, P0, "APA Shadow Tank"), the(&w, P1, name));
        let refused = order(&mut w, P0, CommandKind::Attack { units: vec![tank], target });
        assert_eq!(refused, if stops { vec![] } else { vec![Reject::CannotAttack] }, "{name}");
    }
}

/// Black Napalm gives a Fighter another missile, whose rack is full again in 2 s, not 8, and which leaves hotter
/// fire; Critical Mass's goes on with the missile it has.
#[test]
fn black_napalm_arms_the_fighter() {
    for (general, kind) in [(None, DamageKind::Explosion), (Some(CRITICAL_MASS), DamageKind::JetMissile)] {
        let mut w = scene(
            general,
            &[
                (0, "APA Airfield", 120, 200),
                (0, "APA War Factory", 60, 250),
                (0, "APA Power Plant", 60, 310),
                (1, "EU Barracks", 260, 200),
                (0, "APA Crane", 260, 225),
            ],
        );
        research(&mut w, "Black Napalm");
        let (field, target) = (the(&w, P0, "APA Airfield"), the(&w, P1, "EU Barracks"));
        let fighter = w.rules.own(general, def("APA Fighter"));
        let plane = train(&mut w, field, fighter);
        attack(&mut w, P0, vec![plane], target);
        let mut seen = None;
        until(&mut w, 60 * S, "a hit", |w| {
            let of = |e: &Event| match *e {
                Event::Hit { shooter, kind, .. } if shooter == plane => Some(kind),
                _ => None,
            };
            seen = seen.or(w.events().iter().find_map(of));
            seen.is_some()
        });
        assert_eq!(seen, Some(kind), "{general:?}");
        run(&mut w, 2);
        let fire = w.clouds().iter().filter(|c| c.kind == DamageKind::Flame).map(|c| c.damage).max();
        assert_eq!(fire, general.is_none().then_some(15 * HP_SCALE / 2));
        // Home, and how long it stands there before the rack is full.
        let mut took = 0;
        until(&mut w, 90 * S, "its return", |w| match w.entity(plane).unwrap().flight.unwrap().phase {
            FlightPhase::Parked { loaded } => {
                took = loaded.saturating_sub(w.tick());
                true
            }
            _ => false,
        });
        let want = if general.is_none() { 2 } else { 8 } * S;
        assert!(took.abs_diff(want) <= 2, "{took} ticks, not {want}");
    }
}

/// Black Napalm makes the fire under a transport's bomb half as hot again.
#[test]
fn black_napalm_heats_the_transports_bomb() {
    let fire = |black: bool| {
        let mut w = scene(
            None,
            &[
                (0, "APA Air Transport", 200, 200),
                (0, "APA Airfield", 60, 200),
                (0, "APA War Factory", 60, 250),
                (0, "APA Power Plant", 60, 310),
            ],
        );
        research(&mut w, "Air Transport Bomb");
        if black {
            research(&mut w, "Black Napalm");
        }
        let it = the(&w, P0, "APA Air Transport");
        assert_eq!(does(&mut w, it, "Napalm Bomb", Aim::Point(V(200, 200))), vec![]);
        until(&mut w, 20 * S, "the fire", |w| !w.clouds().is_empty());
        w.clouds()[0].damage
    };
    assert_eq!((fire(false), fire(true)), (100 * HP_SCALE, 150 * HP_SCALE));
}

/// A Sunstorm that is destroyed leaks a little radiation and doesn't blow up.
#[test]
fn a_sunstorm_leaks() {
    let mut forces = vec![(0, "APA Sunstorm", 200, 200)];
    forces.extend((0..6).map(|k| (1, "EU Aegis Tank", 175 + 10 * k, 165)));
    let mut w = scene(None, &forces);
    let it = the(&w, P0, "APA Sunstorm");
    let source = ShellSource::Blast { def: w.entity(it).unwrap().def };
    shoot_down(&mut w, it);
    for _ in 0..3 {
        let blast = |e: &Event| matches!(*e, Event::Landed { source: s, .. } if s == source);
        assert!(!w.events().iter().any(blast));
        w.step();
    }
    let left = radiation(&w);
    assert_eq!(left.len(), 1);
    assert_eq!((left[0].radius, left[0].damage), (Fx::from_ratio(15, 4), 10 * HP_SCALE));
}
