//! What is shut down, by a microwave, interference, a hacker, a pulse, phones or a change of plans, neither finds
//! what hides nor charges or fires a superweapon (`Entity::works`). As in Zero Hour, where only what is being
//! carried goes on while it is disabled.

mod common;

use common::*;
use g2_rules::ids::*;
use g2_rules::rules;
use g2_sim::command::Reject;
use g2_sim::defs::{AbilityKind, PowerKind};
use g2_sim::mission::Force;
use g2_sim::world::Event;
use g2_sim::{BuildingRole, CommandKind, DefId, EntityId, Faction, Fx, Vec2, World};

fn defs(which: impl Fn(&g2_sim::Def) -> bool) -> Vec<DefId> {
    let ids = (0..rules().defs.len()).map(|i| DefId(i as u16));
    ids.filter(|&d| which(rules().def(d))).collect()
}

/// As many plants as player 0 can need, along the top edge.
fn plants(side: Faction) -> Vec<Force> {
    let plant = |d: &g2_sim::Def| d.faction == Some(side) && d.role() == Some(BuildingRole::PowerPlant);
    let kind = defs(plant).first().copied();
    kind.map_or(vec![], |d| (0..6).map(|i| Force::new(0, d, 60 + 52 * i, 30)).collect())
}

/// `def` of player 0's in the middle, the forces `more` and what belongs to it.
fn against(def: DefId, enemy: Faction, more: &[Force]) -> World {
    let side = rules().def(def).faction.unwrap_or(Faction::Eu);
    let mut forces = vec![
        Force::new(0, rules().command_center(side), 40, 340),
        Force::new(1, rules().command_center(enemy), 360, 340),
        Force::new(0, def, 200, 200),
    ];
    forces.extend(plants(side));
    forces.extend_from_slice(more);
    stage(&[side, enemy], forces).w
}

fn found(w: &World) -> bool {
    all(w, P1, GLA_AGENT).iter().any(|id| w.vision(P0).detected.contains(id))
}

/// Every building that finds what hides, under every general, against a microwave; every vehicle that does and can be
/// jammed, against a Shadow Tank. They find the Agent beside them before and after, and not while they are shut
/// down, though they still see the ground.
#[test]
fn what_is_shut_down_finds_nobody() {
    // Soldiers and aircraft take no interference.
    let jammed = |d: &g2_sim::Def| d.is_building() || !d.flies() && d.armour != g2_sim::defs::Armour::Infantry;
    let finders = defs(|d| d.detection > Fx::ZERO && d.faction.is_some() && jammed(d));
    let (mut buildings, mut vehicles) = (0, 0);
    for def in finders {
        let d = rules().def(def);
        let r = d.radius.floor_int();
        let (enemy, tank) = if d.is_building() { (Faction::Eu, EU_RAILGUN) } else { (Faction::Apa, APA_SHADOW) };
        let forces =
            [Force::new(1, tank, 200, 200 + r + 35).times(4), Force::new(1, GLA_AGENT, 200 - r - 8, 200).times(5)];
        let mut w = against(def, enemy, &forces);
        let it = first(&w, P0, def);
        run(&mut w, 2);
        assert!(found(&w), "{} finds the Agent", d.name);
        w.submit(P1, CommandKind::Attack { units: all(&w, P1, tank), target: it });
        let mut stunned = 0;
        for _ in 0..12 * S {
            w.step();
            let Some(e) = w.entity(it) else { break };
            if e.stunned() {
                stunned += 1;
                // What it found last tick counts for this one.
                assert!(stunned < 3 || !found(&w), "{} finds while it is shut down", d.name);
                assert!(w.vision(P0).is_visible(e.pos), "{} sees", d.name);
            }
        }
        if stunned < 3 {
            assert!(!d.is_building() || d.stealth, "{} can be attacked", d.name);
            continue;
        }
        *(if d.is_building() { &mut buildings } else { &mut vehicles }) += 1;
        if d.is_building() && !all(&w, P1, GLA_AGENT).is_empty() {
            for t in all(&w, P1, tank) {
                w.submit(P1, CommandKind::Move { units: vec![t], target: Vec2::from_int(360, 300) });
            }
            until(&mut w, 60 * S, d.name, |w| found(w) || all(w, P1, GLA_AGENT).is_empty());
        }
    }
    assert!(buildings >= 6 && vehicles >= 3, "{buildings} buildings, {vehicles} vehicles");
}

/// A hacker shuts a building down as well, and a new plan holds the army up for a while.
#[test]
fn a_hacker_and_a_new_plan_do_the_same() {
    let slot = |def: DefId, which: fn(&AbilityKind) -> bool| {
        rules().def(def).abilities.iter().position(|a| which(&a.kind)).unwrap() as u8
    };
    let near = [Force::new(1, APA_SABOTEUR, 200, 232), Force::new(1, GLA_AGENT, 175, 200)];
    let mut w = against(AOC_EAVESDROPPER, Faction::Apa, &near);
    let (it, hacker) = (first(&w, P0, AOC_EAVESDROPPER), first(&w, P1, APA_SABOTEUR));
    let hack = slot(APA_SABOTEUR, |k| matches!(k, AbilityKind::Act { act: g2_sim::defs::Act::Disable { .. }, .. }));
    w.submit(P1, CommandKind::Ability { units: vec![hacker], slot: hack, aim: g2_sim::command::Aim::Unit(it) });
    until(&mut w, 60 * S, "the hack", |w| w.entity(it).unwrap().stunned());
    run(&mut w, 2);
    assert!(!found(&w));

    let near = [Force::new(0, EU_TECH_LAB, 60, 200), Force::new(1, GLA_AGENT, 175, 200)];
    let mut w = against(EU_SENTRY, Faction::Gla, &near);
    let (it, lab) = (first(&w, P0, EU_SENTRY), first(&w, P0, EU_TECH_LAB));
    let plan = |w: &mut World, which| {
        let slot = rules().def(EU_TECH_LAB).abilities.iter().position(|a| a.name == which).unwrap() as u8;
        w.submit(P0, CommandKind::Ability { units: vec![lab], slot, aim: g2_sim::command::Aim::Here });
    };
    plan(&mut w, "Bombardment");
    run(&mut w, 10 * S);
    assert!(found(&w));
    plan(&mut w, "Hold the Line");
    until(&mut w, 5 * S, "the change", |w| w.entity(it).unwrap().stunned());
    run(&mut w, 2);
    assert!(w.entity(it).unwrap().stunned() && !found(&w));
    until(&mut w, 20 * S, "used to it", found);
}

/// Every side's superweapon is shut down with a microwave: one that is ready doesn't fire, it loses no time, and what
/// it has yet to fire waits. The orbital beam goes out; a nuclear missile that is off is off.
#[test]
fn a_stunned_superweapon_waits() {
    for side in Faction::ALL {
        let def = defs(|d| d.faction == Some(side) && d.role() == Some(BuildingRole::Superweapon))[0];
        let name = rules().def(def).name;
        let r = rules().def(def).radius.floor_int();
        let tanks = Force::new(1, EU_RAILGUN, 200, 200 + r + 25).times(4);
        let mut w = against(def, Faction::Eu, &[tanks]);
        let it = first(&w, P0, def);
        let slot = (0..w.powers_of(P0).len() as u8).find(|&s| !w.launchers(P0, s).is_empty()).unwrap_or_else(|| {
            run(&mut w, 1);
            (0..w.powers_of(P0).len() as u8).find(|&s| !w.launchers(P0, s).is_empty()).unwrap()
        });
        let wait = |w: &World| w.launchers(P0, slot)[0].1;
        let attack = |w: &mut World| {
            let units = all(w, P1, EU_RAILGUN);
            w.submit(P1, CommandKind::Attack { units, target: it });
        };
        let retreat = |w: &mut World| {
            let units = all(w, P1, EU_RAILGUN);
            w.submit(P1, CommandKind::Move { units, target: Vec2::from_int(200, 200 + r + 90) });
        };
        let stunned = |w: &World| w.entity(it).unwrap().stunned();
        let use_it = |w: &mut World| order(w, P0, CommandKind::Power { slot, at: Vec2::from_int(330, 200) });

        // While it charges.
        run(&mut w, 5 * S);
        attack(&mut w);
        until(&mut w, 60 * S, name, stunned);
        assert!(w.entity(it).unwrap().powered, "{name}: the microwave alone stops it");
        run(&mut w, 1);
        let left = wait(&w);
        run(&mut w, 5 * S);
        assert_eq!(wait(&w), left, "{name} charges on");
        retreat(&mut w);
        until(&mut w, 60 * S, name, |w| !stunned(w));
        run(&mut w, 30 * S);
        let rest = wait(&w);
        run(&mut w, rest);

        // Once it is ready.
        assert_eq!(wait(&w), 0, "{name}");
        attack(&mut w);
        let after = until(&mut w, 60 * S, name, stunned);
        run(&mut w, 2);
        assert_eq!(use_it(&mut w), vec![Reject::PowerNotReady], "{name} fires");
        retreat(&mut w);
        until(&mut w, 60 * S, name, |w| !stunned(w));
        assert!(wait(&w) <= 2, "{name} is ready as before");
        run(&mut w, 30 * S);

        // While it fires: the order comes some seconds before the stun.
        attack(&mut w);
        run(&mut w, after.saturating_sub(5 * S));
        assert!(!stunned(&w), "{name}");
        assert_eq!(use_it(&mut w), vec![], "{name}");
        let kind = w.power_in(P0, slot).unwrap().kind;
        let volley = match kind {
            PowerKind::Shelling { shells, .. } if shells > 1 => Some(shells),
            PowerKind::Volley { count, .. } => Some(count),
            _ => None,
        };
        let (mut early, mut held, mut late, mut landed) = (0, 0, 0, 0);
        let mut known: Vec<EntityId> = Vec::new();
        let mut since = 0;
        for t in 0..90 * S {
            w.step();
            let flock: Vec<EntityId> = all(&w, P0, AOC_FLAMBOYANT).into_iter().filter(|i| !known.contains(i)).collect();
            let fired = w
                .events()
                .iter()
                .filter(|e| matches!(e, Event::Fired { shooter, .. } if *shooter == g2_sim::world::POWER_SOURCE));
            let off = fired.count() as u32 + flock.len() as u32;
            known.extend(flock);
            landed += w.events().iter().filter(|e| matches!(e, Event::Landed { .. })).count() as u32;
            if stunned(&w) {
                since += 1;
                held += if since > 1 { off } else { 0 };
                assert!(since <= 2 * S + 1 || w.beams().is_empty(), "{name}'s beam doesn't fade");
            } else if since == 0 {
                early += off;
            } else {
                late += off;
            }
            if t == 30 * S {
                assert!(since > 5 * S, "{name} is stunned");
                retreat(&mut w);
            }
        }
        match volley {
            Some(n) => {
                assert!(early > 0 && late > 0, "{name}: {early} before, {late} after");
                assert_eq!((held, early + late), (0, n), "{name}: {early} before, {late} after");
                assert_eq!(landed, n, "{name}");
            }
            None if matches!(kind, PowerKind::Shelling { .. }) => assert_eq!(landed, 1, "{name}"),
            None => assert!(w.beams().is_empty()),
        }
    }
}
