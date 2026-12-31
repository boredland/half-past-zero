//! Stealth and detection, through public commands only: a stealth unit can't be seen, targeted
//! or attacked unless a detector of the enemy's has it in range or it just fired; base defences
//! detect and fire on their own while powered.

mod common;

use common::*;
use g2_rules::ids::*;
use g2_rules::rules;
use g2_sim::command::Reject;
use g2_sim::mission::Force;
use g2_sim::world::STEALTH_REVEAL_TICKS;
use g2_sim::{CommandKind, Faction, Fx, Order, Vec2};

/// Agent (a sniper of the GLA's, always hidden) against the EU.
fn agent(forces: &[Force]) -> Stage {
    let mut all = vec![Force::new(0, GLA_CC, 60, 60), Force::new(1, EU_CC, 340, 340)];
    all.extend_from_slice(forces);
    stage(&[Faction::Gla, Faction::Eu], all)
}

/// The Agent in plain view of an enemy tank is invisible to it: the tank doesn't engage, can't
/// be ordered to attack, and does no harm. Once the Agent fires, the tank shoots back.
#[test]
fn a_stealth_unit_is_unseen_until_it_fires() {
    let forces =
        [Force::new(0, GLA_AGENT, 171, 200), Force::new(1, EU_AEGIS, 205, 200), Force::new(1, EU_ROCKETS, 300, 210)];
    let mut w = agent(&forces).w;
    let (agent, tank, prey) = (first(&w, P0, GLA_AGENT), first(&w, P1, EU_AEGIS), first(&w, P1, EU_ROCKETS));
    run(&mut w, 5 * S);
    assert!(w.vision(P1).is_visible(w.entity(agent).unwrap().pos));
    assert!(!w.sees(P1, w.entity(agent).unwrap()), "hidden in plain view");
    let at = |target| CommandKind::Attack { units: vec![tank], target };
    assert_eq!(order(&mut w, P1, at(agent)), vec![Reject::CannotAttack]);
    let hp = w.entity(agent).unwrap().hp;
    assert_eq!(w.entity(tank).unwrap().order, Order::Idle, "the tank engaged what it can't see");
    // A soldier walks into the Agent's reach.
    order(&mut w, P1, CommandKind::Move { units: vec![prey], target: Vec2::from_int(215, 210) });
    run(&mut w, 15 * S);
    assert!(w.hidden(w.entity(agent).unwrap()), "he waits for the word");
    assert_eq!(order(&mut w, P0, CommandKind::Attack { units: vec![agent], target: prey }), vec![]);
    until(&mut w, 30 * S, "the Agent fires", |w| hit(w, agent, prey));
    assert!(w.sees(P1, w.entity(agent).unwrap()), "firing didn't give the Agent away");
    until(&mut w, 10 * S, "the tank fires back", |w| hit(w, tank, agent));
    assert!(w.entity(agent).is_none_or(|e| e.hp < hp));
}

/// A stealth unit is revealed from its shot for `STEALTH_REVEAL_TICKS`, then hidden again.
#[test]
fn a_stealth_unit_hides_again_after_its_reveal() {
    let mut w = agent(&[Force::new(0, GLA_AGENT, 200, 200), Force::new(1, EU_RANGER, 245, 200)]).w;
    let (agent, prey) = (first(&w, P0, GLA_AGENT), first(&w, P1, EU_RANGER));
    w.step();
    w.submit(P0, CommandKind::Attack { units: vec![agent], target: prey });
    until(&mut w, 20 * S, "he fires", |w| w.entity(agent).unwrap().revealed_until.is_some());
    assert!(w.entity(prey).is_none(), "one shot is enough for a soldier");
    let end = w.entity(agent).unwrap().revealed_until.unwrap();
    assert_eq!(end + 1, w.tick() + STEALTH_REVEAL_TICKS);
    until(&mut w, STEALTH_REVEAL_TICKS, "the end of it", |w| w.tick() + 1 == end);
    assert!(!w.hidden(w.entity(agent).unwrap()), "revealed until the end of its window");
    run(&mut w, 1);
    assert!(w.hidden(w.entity(agent).unwrap()), "still revealed after {STEALTH_REVEAL_TICKS} ticks");
}

/// A base defence detects stealth units in its range: a hidden enemy walking up to a Rocket
/// Turret is seen and shot, while one beyond the detection range stays hidden.
#[test]
fn a_turret_detects_and_shoots_stealth_units() {
    let detect = rules().def(EU_ROCKET_TURRET).detection.floor_int();
    let forces = [
        Force::new(1, EU_POWER, 340, 280),
        Force::new(1, EU_ROCKET_TURRET, 200, 200),
        Force::new(0, GLA_AGENT, 200 - detect - 10, 200),
    ];
    let mut w = agent(&forces).w;
    let (turret, agent) = (first(&w, P1, EU_ROCKET_TURRET), first(&w, P0, GLA_AGENT));
    run(&mut w, 2);
    assert!(w.entity(turret).unwrap().powered, "the turret has power");
    order(&mut w, P0, CommandKind::Stop { units: vec![agent] });
    assert!(!w.sees(P1, w.entity(agent).unwrap()), "beyond detection range, still hidden");
    w.submit(P0, CommandKind::Move { units: vec![agent], target: Vec2::from_int(170, 200) });
    until(&mut w, 30 * S, "found", |w| w.vision(P1).detected.contains(&agent));
    assert!(w.sees(P1, w.entity(agent).unwrap()));
    until(&mut w, 30 * S, "the turret fires at it", |w| hit(w, turret, agent));
}

#[test]
fn matches_with_stealth_replay_exactly() {
    let forces =
        [Force::new(0, GLA_AGENT, 200, 200), Force::new(1, EU_AEGIS, 260, 200), Force::new(1, EU_RANGER, 262, 210)];
    let mut s = agent(&forces);
    let (agent, prey) = (first(&s.w, P0, GLA_AGENT), first(&s.w, P1, EU_RANGER));
    order(&mut s.w, P0, CommandKind::Attack { units: vec![agent], target: prey });
    run(&mut s.w, 20 * S);
    assert!(s.w.entity(prey).is_none());
    s.replays();
}

/// What can't be hidden: everything else is seen as soon as it stands in sight.
#[test]
fn an_ordinary_unit_is_seen_in_the_open() {
    let mut w = agent(&[Force::new(0, GLA_REBEL, 200, 200), Force::new(1, EU_AEGIS, 200, 235)]).w;
    run(&mut w, 2);
    let rebel = w.entity(first(&w, P0, GLA_REBEL)).unwrap();
    assert!(w.sees(P1, rebel) && !w.hidden(rebel) && rebel.pos.x > Fx::ZERO);
}

/// Each building that finds what hides and needs power, every general's own versions included.
fn powered_finders() -> Vec<g2_sim::DefId> {
    let r = rules();
    let ids = (0..r.defs.len()).map(|i| g2_sim::DefId(i as u16));
    ids.filter(|&d| r.def(d).needs_power && r.def(d).detection > Fx::ZERO).collect()
}

/// `finder` of player 1's at the middle, with `plants` power plants and a superweapon that draws 10, and an Agent
/// `away` from it.
fn watched(finder: g2_sim::DefId, plants: usize, big: bool, away: i64) -> Stage {
    let r = rules();
    let side = r.def(finder).faction.unwrap();
    let of = |role| {
        let ids = (0..r.defs.len()).map(|i| g2_sim::DefId(i as u16));
        ids.into_iter().find(|&d| r.def(d).faction == Some(side) && r.def(d).role() == Some(role)).unwrap()
    };
    let mut forces = vec![
        Force::new(0, GLA_CC, 60, 60),
        Force::new(1, r.command_center(side), 340, 340),
        Force::new(1, finder, 200, 200),
        Force::new(0, GLA_AGENT, 200 - away, 200),
    ];
    let plant = of(g2_sim::BuildingRole::PowerPlant);
    forces.extend((0..plants).map(|i| Force::new(1, plant, 60 + 70 * i as i64, 340)));
    if big {
        forces.push(Force::new(1, of(g2_sim::BuildingRole::Superweapon), 340, 200));
    }
    stage(&[Faction::Gla, side], forces)
}

/// How many plants `finder` alone needs.
fn plants_for(finder: g2_sim::DefId) -> usize {
    let r = rules();
    let power = |d| match r.def(d).class {
        g2_sim::defs::Class::Building { power, .. } => power,
        _ => 0,
    };
    let s = watched(finder, 1, false, 50);
    let gives = s.w.player(P1).power_supply;
    ((-power(finder) + gives - 1) / gives) as usize
}

/// What needs power finds nobody while its owner is short of it, though it sees as far as ever, and does again once
/// there is enough: the EU's turrets as much as the AntiOrcCoalition's Eavesdropper, whoever the general.
#[test]
fn finding_what_hides_takes_power() {
    let all = powered_finders();
    let names: Vec<_> = all.iter().map(|&d| rules().def(d).name).collect();
    for name in ["EU Rocket Turret", "EU Laser Turret", "APA Gatling Turret", "AOC Eavesdropper"] {
        assert!(names.contains(&name), "{name}: {names:?}");
    }
    for finder in all {
        let (name, n) = (rules().def(finder).name, plants_for(finder));
        let agent = |w: &g2_sim::World| w.entity(first(w, P0, GLA_AGENT)).cloned().unwrap();
        // The superweapon takes the power; once it is sold there is enough again.
        let mut w = watched(finder, n, true, 40).w;
        run(&mut w, 5 * S);
        assert!(!w.entity(first(&w, P1, finder)).unwrap().powered, "{name}");
        assert!(w.vision(P1).is_visible(agent(&w).pos), "{name} still sees the ground");
        assert!(!w.sees(P1, &agent(&w)), "{name} finds the Agent without power");
        let big = w.entities().find(|e| rules().def(e.def).role() == Some(g2_sim::BuildingRole::Superweapon));
        let big = big.unwrap().id;
        assert_eq!(order(&mut w, P1, CommandKind::Sell { building: big }), vec![]);
        until(&mut w, 30 * S, name, |w| w.vision(P1).detected.contains(&agent(w).id));
        // The other way round: there is enough until a plant is sold, and nobody finds the Agent who then comes.
        let far = rules().def(finder).detection.floor_int() + 15;
        let mut w = watched(finder, n, false, far).w;
        run(&mut w, 2);
        assert!(w.entity(first(&w, P1, finder)).unwrap().powered, "{name}");
        let plant = w.entities().find(|e| rules().def(e.def).role() == Some(g2_sim::BuildingRole::PowerPlant));
        let plant = plant.unwrap().id;
        assert_eq!(order(&mut w, P1, CommandKind::Sell { building: plant }), vec![]);
        until(&mut w, 30 * S, name, |w| !w.entity(first(w, P1, finder)).unwrap().powered);
        let him = agent(&w).id;
        w.submit(P0, CommandKind::Move { units: vec![him], target: Vec2::from_int(165, 200) });
        for _ in 0..20 * S {
            w.step();
            assert!(!w.sees(P1, &agent(&w)), "{name} still finds the Agent");
        }
        assert!(
            agent(&w).pos.distance(Vec2::from_int(200, 200)) < rules().def(finder).detection,
            "{name}: he is there"
        );
    }
}

/// The APA's Gatling Turret finds an Agent within 200 (50 here) of it and shoots him, whoever the general, and does
/// neither without power.
#[test]
fn a_gatling_turret_finds_what_hides() {
    let r = rules();
    let own: Vec<_> = (0..r.generals.len() as u16)
        .map(g2_sim::defs::GeneralId)
        .filter(|&g| r.general(g).faction == Faction::Apa)
        .map(|g| r.own(Some(g), APA_GATLING_TURRET))
        .chain([APA_GATLING_TURRET])
        .collect();
    assert_eq!(own.len(), 4);
    for turret in own {
        assert_eq!(r.def(turret).detection, Fx::from_int(50), "{}", r.def(turret).name);
        for (plants, away, dies) in [(1, 45, true), (1, 60, false), (0, 45, false)] {
            let mut w = watched(turret, plants, false, away).w;
            run(&mut w, 20 * S);
            assert_eq!(all(&w, P0, GLA_AGENT).is_empty(), dies, "{plants} plants, {away} away");
        }
    }
}

/// What needs none goes on finding while its owner is short.
#[test]
fn what_needs_no_power_finds_without() {
    let mut s = watched(AOC_EAVESDROPPER, 0, false, 40);
    run(&mut s.w, 2);
    assert!(!s.w.sees(P1, s.w.entity(first(&s.w, P0, GLA_AGENT)).unwrap()));
    let forces = vec![
        Force::new(0, GLA_CC, 60, 60),
        Force::new(1, AOC_CC, 340, 340),
        Force::new(1, AOC_EAVESDROPPER, 330, 60),
        Force::new(1, AOC_DOORSTOP, 200, 200),
        Force::new(0, GLA_AGENT, 160, 200),
    ];
    let mut w = stage(&[Faction::Gla, Faction::Aoc], forces).w;
    run(&mut w, 2);
    assert!(w.player(P1).power_supply < w.player(P1).power_drain);
    assert!(w.sees(P1, w.entity(first(&w, P0, GLA_AGENT)).unwrap()), "a Doorstop runs on its own battery");
}

/// An ally sees whom a building with power finds, and no longer once that is short of it. The ally's own power
/// is no matter.
#[test]
fn allies_share_what_power_finds() {
    let p2 = g2_sim::PlayerId(2);
    for plants in [0, 1] {
        let mut forces = vec![
            Force::new(0, GLA_CC, 60, 60),
            Force::new(1, AOC_CC, 340, 340),
            Force::new(2, EU_CC, 60, 340),
            Force::new(1, AOC_EAVESDROPPER, 200, 200),
            Force::new(2, EU_ROCKET_TURRET, 340, 60),
            Force::new(0, GLA_AGENT, 160, 200),
        ];
        forces.extend((0..plants).map(|_| Force::new(1, AOC_POWER, 340, 250)));
        let sides = [Faction::Gla, Faction::Aoc, Faction::Eu];
        let mut map = g2_rules::crater_ridge();
        map.spawns.push(Vec2::from_int(60, 340));
        let mut w = stage_on(map, &sides, &[0, 1, 1], forces).w;
        run(&mut w, 2);
        let agent = w.entity(first(&w, P0, GLA_AGENT)).unwrap();
        assert_eq!((w.sees(P1, agent), w.sees(p2, agent)), (plants == 1, plants == 1));
    }
}

/// A match in which the power comes and goes replays to the same state.
#[test]
fn finding_with_and_without_power_replays() {
    let mut s = watched(AOC_EAVESDROPPER, 1, true, 40);
    let big = first(&s.w, P1, AOC_POND);
    run(&mut s.w, 3 * S);
    assert_eq!(order(&mut s.w, P1, CommandKind::Sell { building: big }), vec![]);
    run(&mut s.w, 10 * S);
    assert!(s.w.sees(P1, s.w.entity(first(&s.w, P0, GLA_AGENT)).unwrap()));
    s.replays();
}
