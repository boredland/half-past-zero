//! Line of sight (`g2_sim::sight`): a direct-fire unit doesn't shoot through a ridge or a building;
//! it closes in until it sees its target, and on flat ground fires from its full range.

mod common;

use common::*;
use g2_rules::ids::*;
use g2_rules::{crater_ridge, rules};
use g2_sim::map::Heights;
use g2_sim::mission::Force;
use g2_sim::world::Event;
use g2_sim::{CommandKind, EntityId, Faction, Fx, MapDef, PlayerId, Vec2, World};

/// Crater Ridge with a ring of ridge 5 high (30 SAGE units) 22 to 27 from the GLA command
/// center at (320, 320), so a tank outside the ring can't see the building's centre over it.
fn ringed() -> MapDef {
    let mut map = crater_ridge();
    let (step, n) = (Fx::from_int(2), 201u32);
    let cc = Vec2::from_int(320, 320);
    let z = (0..n * n)
        .map(|i| {
            let p = Vec2::new(step * Fx::from_int((i % n) as i64), step * Fx::from_int((i / n) as i64));
            let d = p.distance(cc);
            if d >= Fx::from_int(22) && d <= Fx::from_int(27) { Fx::from_int(5) } else { Fx::ZERO }
        })
        .collect();
    map.heights = Heights { step, w: n, h: n, z };
    map
}

/// The tank's distance from the command center at its first hit, attacking from (290, 290).
fn first_shot_distance(map: MapDef) -> Fx {
    let forces = vec![Force::new(0, EU_AEGIS, 290, 290), Force::new(1, GLA_CC, 320, 320)];
    let mut w = stage_on(map, &[Faction::Eu, Faction::Gla], &[], forces).w;
    let (tank, cc) = (first(&w, P0, EU_AEGIS), first(&w, P1, GLA_CC));
    run(&mut w, S);
    assert_eq!(order(&mut w, P0, CommandKind::Attack { units: vec![tank], target: cc }), vec![]);
    until(&mut w, 60 * S, "the first shot", |w| hit(w, tank, cc));
    w.entity(tank).unwrap().pos.distance(w.entity(cc).unwrap().pos)
}

#[test]
fn a_tank_behind_a_ridge_closes_in_until_it_sees_its_target() {
    let flat = first_shot_distance(crater_ridge());
    let ringed = first_shot_distance(ringed());
    assert!(flat > Fx::from_int(40), "on flat ground it fires from its range: {flat:?}");
    assert!(ringed < Fx::from_int(30), "behind the ridge it fires only from on top of it: {ringed:?}");
}

/// An EU power plant at (200, 200), whoever's, and the `forces` about it.
fn behind_a_plant(sides: [Faction; 2], forces: &[(u8, &str, i64, i64)]) -> Stage {
    let def = |name: &str| rules().find(name).unwrap_or_else(|| panic!("no {name}"));
    let cc = |i: usize| rules().command_center(sides[i]);
    let mut all = vec![Force::new(0, cc(0), 30, 370), Force::new(1, cc(1), 370, 30)];
    all.extend(forces.iter().map(|&(who, name, x, y)| Force::new(who, def(name), x, y)));
    stage_on(crater_ridge(), &sides, &[], all)
}

fn of(w: &World, who: PlayerId, name: &str) -> EntityId {
    first(w, who, rules().find(name).unwrap())
}

const EA: [Faction; 2] = [Faction::Eu, Faction::Apa];

/// Told to attack what is behind a building, a tank drives round until it sees it; without the building it
/// fires from where it is.
#[test]
fn a_tank_drives_round_a_building() {
    for (plant, moves) in [(false, false), (true, true)] {
        let mut forces = vec![(0, "EU Aegis Tank", 200, 182), (1, "APA Warlord Tank", 200, 216)];
        if plant {
            forces.push((0, "EU Power Plant", 200, 200));
        }
        let mut stage = behind_a_plant(EA, &forces);
        let w = &mut stage.w;
        let (tank, foe) = (of(w, P0, "EU Aegis Tank"), of(w, P1, "APA Warlord Tank"));
        order(w, P1, CommandKind::Hold { units: vec![foe] });
        let from = w.entity(tank).unwrap().pos;
        order(w, P0, CommandKind::Attack { units: vec![tank], target: foe });
        until(w, 30 * S, "a shot", |w| {
            w.events().iter().any(|e| matches!(e, Event::Loosed { shooter, .. } if *shooter == tank))
        });
        let went = w.entity(tank).unwrap().pos.distance(from);
        assert_eq!(went > Fx::from_int(6), moves, "{went:?}");
        stage.replays();
    }
}

/// Somebody standing about leaves alone what is behind a building, whosever that is, and takes who is in the
/// open though he is further off. Howitzers fire over it.
#[test]
fn nobody_looks_through_a_building() {
    for owner in [0, 1] {
        let mut stage = behind_a_plant(
            EA,
            &[
                (0, "EU Recon Trooper", 187, 200),
                (0, "EU Howitzer", 150, 200),
                (owner, "EU Power Plant", 200, 200),
                (1, "APA Red Guard", 211, 200),
                (1, "APA Red Guard", 187, 224),
            ],
        );
        let w = &mut stage.w;
        let ranger = of(w, P0, "EU Recon Trooper");
        let men = all(w, P1, rules().find("APA Red Guard").unwrap());
        let (hidden, open) = (men[0], men[1]);
        order(w, P1, CommandKind::Hold { units: men.clone() });
        order(w, P0, CommandKind::Hold { units: vec![ranger] });
        let mut shot = std::collections::BTreeSet::new();
        for _ in 0..3 * S {
            w.step();
            shot.extend(w.events().iter().filter_map(|e| match *e {
                Event::Hit { shooter, target, .. } if shooter == ranger => Some(target),
                _ => None,
            }));
        }
        assert!(shot.contains(&open) && !shot.contains(&hidden), "{shot:?}");
        let gun = of(w, P0, "EU Howitzer");
        let at = w.entity(gun).unwrap().pos;
        order(w, P0, CommandKind::Attack { units: vec![gun], target: hidden });
        until(w, 20 * S, "a shell", |w| {
            w.events().iter().any(|e| matches!(e, Event::Fired { shooter, .. } if *shooter == gun))
        });
        assert!(w.entity(gun).unwrap().pos.distance(at) < Fx::from_int(2), "over the plant");
    }
}

/// A base defence sees no more through its neighbours, but over them what flies.
#[test]
fn a_turret_is_blind_behind_a_building() {
    for (plant, fires) in [(false, true), (true, false)] {
        let mut forces =
            vec![(0, "EU Power Plant", 60, 340), (0, "EU Rocket Turret", 200, 180), (1, "APA Warlord Tank", 200, 222)];
        if plant {
            forces.push((0, "EU Power Plant", 200, 200));
        }
        let mut stage = behind_a_plant(EA, &forces);
        let w = &mut stage.w;
        let (turret, foe) = (of(w, P0, "EU Rocket Turret"), of(w, P1, "APA Warlord Tank"));
        order(w, P1, CommandKind::Hold { units: vec![foe] });
        let mut fired = false;
        for _ in 0..4 * S {
            w.step();
            fired |= w.events().iter().any(|e| matches!(e, Event::Loosed { shooter, .. } if *shooter == turret));
        }
        assert_eq!(fired, fires);
    }
}
