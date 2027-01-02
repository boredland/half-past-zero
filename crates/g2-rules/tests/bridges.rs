//! Destructible bridges, through public commands only: fire brings a deck down, what stands on
//! it dies, routes go round by another bridge, and a constructor repairs it.

mod common;

use common::*;
use g2_rules::generals::SHORT_FUSE;
use g2_rules::ids::*;
use g2_rules::rules;
use g2_sim::mission::{Campaign, Difficulty, Force, Mission, MissionId, Side};
use g2_sim::world::Event;
use g2_sim::{CommandKind, EntityId, Faction, Fx, Order, Rules, Vec2, World};

/// An EU tank and dozer west of the river.
fn west(more: &[Force]) -> Stage {
    let mut forces = vec![
        Force::new(0, EU_CC, 60, 60),
        Force::new(0, EU_AEGIS, 150, 200),
        Force::new(0, EU_DOZER, 150, 230),
        Force::new(1, GLA_CC, 350, 60),
    ];
    forces.extend_from_slice(more);
    stage_on(river(), &[Faction::Eu, Faction::Gla], &[], forces)
}

/// Walks `u` to `to` and returns the furthest south (largest y) it went.
fn round(w: &mut World, u: EntityId, to: Vec2) -> Fx {
    assert_eq!(order(w, P0, CommandKind::Move { units: vec![u], target: to }), vec![]);
    let mut south = Fx::ZERO;
    until(w, 240 * S, "arrival", |w| {
        let e = w.entity(u).unwrap();
        south = south.max(e.pos.y);
        e.order == Order::Idle
    });
    assert!(w.entity(u).unwrap().pos.distance(to) < Fx::from_int(6), "{u:?} reached {to:?}");
    south
}

#[test]
fn a_bridge_falls_to_fire_routes_go_round_and_a_constructor_repairs_it() {
    let mut w = west(&[Force::new(0, EU_RANGER, 200, 200)]).w;
    let (tank, squad) = (first(&w, P0, EU_AEGIS), first(&w, P0, EU_RANGER));
    // Over the near bridge and back while it stands: the short way.
    assert!(round(&mut w, tank, Vec2::from_int(250, 200)) < Fx::from_int(230));
    assert!(round(&mut w, tank, Vec2::from_int(150, 200)) < Fx::from_int(230));
    walk(&mut w, squad, Vec2::from_int(200, 200));
    assert_eq!(w.bridge_at(w.entity(squad).unwrap().pos), Some(0), "the squad stands on the deck");

    w.submit(P0, CommandKind::AttackBridge { units: vec![tank], bridge: 0 });
    let mut fell = false;
    until(&mut w, 30 * 600, "the bridge falling", |w| {
        fell |= w.events().iter().any(|e| matches!(e, Event::BridgeDown { bridge: 0, .. }));
        fell
    });
    assert!(w.bridge(0).unwrap().down && w.bridge(0).unwrap().hp == 0);
    assert!(w.entity(squad).is_none(), "the squad on the deck fell with it");
    assert_eq!(w.bridge(1).unwrap().hp, 200_000, "the other bridge is untouched");
    w.step();
    assert_eq!(w.entity(tank).unwrap().order, Order::Idle, "nothing left to fire at");
    // Across now means round by the far bridge.
    assert!(round(&mut w, tank, Vec2::from_int(250, 200)) > Fx::from_int(340), "went round by the south bridge");

    // A dozer repairs it from the near end; the deck opens once it is done.
    let dozer = first(&w, P0, EU_DOZER);
    w.submit(P0, CommandKind::RepairBridge { units: vec![dozer], bridge: 0 });
    let mut up = false;
    until(&mut w, 30 * 240, "the repair", |w| {
        up |= w.events().iter().any(|e| matches!(e, Event::BridgeUp { bridge: 0 }));
        up
    });
    assert_eq!(w.bridge(0).unwrap().hp, 200_000);
    assert!(round(&mut w, tank, Vec2::from_int(150, 200)) < Fx::from_int(230), "the short way again");
}

/// Nothing is hashed for bridges nobody touched, and a match with a fallen bridge replays.
#[test]
fn bridges_replay_and_hash_only_once_hurt() {
    let mut s = west(&[]);
    let mut plain = s.setup.clone();
    plain.map.bridges.clear();
    let bare = World::with_mission(&plain, s.rules, MissionId(0), Difficulty::Normal);
    assert_eq!(s.w.state_hash(), bare.state_hash());
    let tank = first(&s.w, P0, EU_AEGIS);
    s.w.submit(P0, CommandKind::AttackBridge { units: vec![tank], bridge: 0 });
    until(&mut s.w, 600 * S, "the bridge falling", |w| w.bridge(0).unwrap().down);
    s.replays();
}

/// On the valley's map: a tank west of its bridge and one in the valley to the south of it.
fn gorge(more: &[Force]) -> Stage {
    let mut forces = vec![
        Force::new(0, EU_CC, 60, 60),
        Force::new(0, EU_AEGIS, 150, 200),
        Force::new(0, EU_AEGIS, 200, 240),
        Force::new(1, GLA_CC, 350, 60),
    ];
    forces.extend_from_slice(more);
    stage_on(valley(), &[Faction::Eu, Faction::Gla], &[], forces)
}

/// Sends `unit` to `to` on the ground, under the bridge if that is above it.
fn below(w: &mut World, unit: EntityId, to: Vec2) {
    let kind = CommandKind::Move { units: vec![unit], target: to };
    assert_eq!(order(w, P0, CommandKind::Under(Box::new(kind))), vec![]);
}

/// What is on a bridge leaves it by its ends, to get to the ground right beside it too, and gets onto it
/// by them.
#[test]
fn a_deck_is_left_and_reached_by_its_ends() {
    let mut w = gorge(&[]).w;
    let tank = all(&w, P0, EU_AEGIS)[0];
    for (to, up) in [(200, true), (214, false), (200, true), (186, false)] {
        let to = Vec2::from_int(200, to);
        assert_eq!(order(&mut w, P0, CommandKind::Move { units: vec![tank], target: to }), vec![]);
        let e = w.entity(tank).unwrap();
        let (mut last, mut on) = (e.pos, w.bridge_of(e));
        until(&mut w, 60 * S, "arrival", |w| {
            let e = w.entity(tank).unwrap();
            if w.bridge_of(e) != on {
                let by_end = e.pos.x < Fx::from_int(184) || e.pos.x > Fx::from_int(216);
                assert!(by_end, "through the railing at {:?}", e.pos);
                on = w.bridge_of(e);
            }
            if on.is_some() {
                assert!((e.pos.y - Fx::from_int(200)).abs() <= Fx::from_int(6), "in the railing at {:?}", e.pos);
            }
            assert!(e.pos.distance(last) < Fx::from_int(3), "no jump");
            last = e.pos;
            e.order == Order::Idle
        });
        let e = w.entity(tank).unwrap();
        assert!(e.pos.distance(to) < Fx::from_int(3), "{:?} for {to:?}", e.pos);
        assert_eq!(w.bridge_of(e).is_some(), up);
        assert_eq!(w.beneath(e), !up);
    }
}

/// Under a high deck the ground goes on: nobody on it gets onto the bridge, and who is on the bridge is
/// neither pushed nor run over.
#[test]
fn what_goes_under_a_bridge_stays_on_the_ground() {
    let mut s = gorge(&[Force::new(0, EU_RANGER, 200, 200)]);
    let w = &mut s.w;
    let (tank, man) = (all(w, P0, EU_AEGIS)[1], first(w, P0, EU_RANGER));
    let stood = w.entity(man).unwrap().pos;
    below(w, tank, Vec2::from_int(200, 160));
    let mut under = 0;
    until(w, 60 * S, "arrival", |w| {
        let e = w.entity(tank).unwrap();
        assert_eq!(w.bridge_of(e), None, "on the bridge at {:?}", e.pos);
        assert!((e.pos.x - Fx::from_int(200)).abs() < Fx::from_int(4), "straight through: {:?}", e.pos);
        under += e.under as u32;
        e.order == Order::Idle
    });
    assert!(under > 20, "{under} ticks under it");
    assert!(w.entity(tank).unwrap().pos.y < Fx::from_int(165));
    // And it stops there, right below him.
    below(w, tank, stood);
    until(w, 60 * S, "arrival", |w| w.entity(tank).unwrap().order == Order::Idle);
    run(w, 3 * S);
    let (t, m) = (w.entity(tank).unwrap(), w.entity(man).unwrap());
    assert!(t.pos.distance(stood) < Fx::from_int(2) && t.under, "{:?}", t.pos);
    assert_eq!((m.pos, m.under, w.bridge_of(m)), (stood, false, Some(0)), "the man above hasn't moved");
    s.replays();
}

/// Two tanks above one another keep their places, as do two that meet there.
#[test]
fn above_and_below_nobody_is_in_the_way() {
    let mut w = gorge(&[]).w;
    let [over, low] = all(&w, P0, EU_AEGIS)[..] else { panic!() };
    let mid = Vec2::from_int(200, 200);
    below(&mut w, low, mid);
    until(&mut w, 60 * S, "arrival", |w| w.entity(low).unwrap().order == Order::Idle);
    let stood = w.entity(low).unwrap().pos;
    let sent = w.tick();
    walk(&mut w, over, Vec2::from_int(250, 200));
    let took = w.tick() - sent;
    assert_eq!(w.entity(low).unwrap().pos, stood, "nobody pushed it");
    walk(&mut w, over, mid);
    run(&mut w, 3 * S);
    let (a, b) = (w.entity(over).unwrap(), w.entity(low).unwrap());
    assert!(a.pos.distance(b.pos) < Fx::from_int(3), "one above the other");
    assert_eq!((b.pos, w.bridge_of(a), w.bridge_of(b)), (stood, Some(0), None));
    // As fast as with nobody below.
    let mut w = gorge(&[]).w;
    let sent = w.tick();
    let over = all(&w, P0, EU_AEGIS)[0];
    walk(&mut w, over, Vec2::from_int(250, 200));
    assert_eq!(w.tick() - sent, took);
}

/// The fall kills who is on the bridge, and nobody under it: they drive on where it was.
#[test]
fn a_fall_kills_who_is_above() {
    let mut w = gorge(&[Force::new(0, EU_DOZER, 150, 230), Force::new(0, EU_RANGER, 210, 200)]).w;
    let [over, low] = all(&w, P0, EU_AEGIS)[..] else { panic!() };
    let man = first(&w, P0, EU_RANGER);
    below(&mut w, low, Vec2::from_int(200, 200));
    walk(&mut w, over, Vec2::from_int(190, 200));
    until(&mut w, 60 * S, "arrival", |w| w.entity(low).unwrap().order == Order::Idle);
    let hp = w.entity(low).unwrap().hp;
    w.damage_bridge(0, i32::MAX, P1);
    w.step();
    w.step();
    assert!(w.entity(over).is_none() && w.entity(man).is_none());
    let e = w.entity(low).unwrap();
    assert_eq!((e.hp, e.under), (hp, false));
    walk(&mut w, low, Vec2::from_int(200, 160));
    walk(&mut w, low, Vec2::from_int(200, 200));
    // Once it is up again, it is over the tank that stands there.
    let dozer = first(&w, P0, EU_DOZER);
    w.submit(P0, CommandKind::RepairBridge { units: vec![dozer], bridge: 0 });
    until(&mut w, 240 * S, "the repair", |w| !w.bridge(0).unwrap().down);
    w.step();
    let e = w.entity(low).unwrap();
    assert!(e.under && w.bridge_of(e).is_none());
}

/// What starts on a deck, or gets out of something on one or under one, is on that level; blasts reach as far
/// as the deck is high.
#[test]
fn who_gets_out_is_where_the_carrier_is() {
    let bus = [Force::new(0, EU_APC, 190, 200), Force::new(0, EU_RANGER, 200, 200)];
    let mut w = gorge(&bus).w;
    let (bus, man) = (first(&w, P0, EU_APC), first(&w, P0, EU_RANGER));
    w.step();
    assert_eq!(w.bridge_of(w.entity(man).unwrap()), Some(0), "set down on the deck");
    for low in [false, true] {
        let at = Vec2::from_int(200, 200);
        assert_eq!(order(&mut w, P0, CommandKind::Garrison { units: vec![man], container: bus }), vec![]);
        until(&mut w, 60 * S, "getting in", |w| w.entity(man).unwrap().inside.is_some());
        if low {
            below(&mut w, bus, at)
        } else {
            walk(&mut w, bus, at)
        }
        until(&mut w, 60 * S, "arrival", |w| w.entity(bus).unwrap().order == Order::Idle);
        assert_eq!(order(&mut w, P0, CommandKind::Evacuate { container: bus }), vec![]);
        run(&mut w, S);
        let (b, m) = (w.entity(bus).unwrap(), w.entity(man).unwrap());
        assert_eq!((b.under, m.inside, m.under), (low, None, low));
        assert_eq!(w.bridge_of(m).is_some(), !low);
    }
}

/// Two columns that meet on a narrow bridge get past each other.
#[test]
fn who_meets_on_a_bridge_gets_by() {
    for (unit, n) in [(EU_AEGIS, 3), (EU_AEGIS, 4), (EU_RANGER, 2)] {
        let mut forces = vec![Force::new(0, EU_CC, 60, 60), Force::new(1, GLA_CC, 350, 60)];
        for i in 0..n {
            let (x, y) = (i / 2 * 9, 196 + i % 2 * 8);
            forces.extend([Force::new(0, unit, 150 - x, y), Force::new(0, unit, 250 + x, y)]);
        }
        let mut w = stage_on(valley(), &[Faction::Eu, Faction::Gla], &[], forces).w;
        let at = |w: &World, u: EntityId| w.entity(u).unwrap().pos.x;
        let (east, west): (Vec<_>, Vec<_>) =
            all(&w, P0, unit).into_iter().partition(|&u| at(&w, u) < Fx::from_int(200));
        w.submit(P0, CommandKind::Move { units: east.clone(), target: Vec2::from_int(270, 200) });
        w.submit(P0, CommandKind::Move { units: west.clone(), target: Vec2::from_int(130, 200) });
        until(&mut w, 40 * S, "everybody over", |w| {
            east.iter().all(|&u| at(w, u) > Fx::from_int(225)) && west.iter().all(|&u| at(w, u) < Fx::from_int(175))
        });
    }
}

/// Two who stand abreast on a bridge and fill it hold a friend up for a few seconds, not for good.
#[test]
fn who_stands_on_a_bridge_does_not_close_it() {
    // The only way over the river.
    let mut map = river();
    let other = map.bridges.pop().unwrap();
    for c in other.cells {
        (map.terrain[c as usize], map.decks[c as usize]) = (true, false);
    }
    let forces = vec![
        Force::new(0, EU_CC, 60, 60),
        Force::new(1, GLA_CC, 350, 60),
        Force::new(0, APA_SUNSTORM, 150, 200),
        Force::new(0, APA_SUNSTORM, 200, 196),
        Force::new(0, APA_SUNSTORM, 200, 204),
    ];
    let mut w = stage_on(map, &[Faction::Eu, Faction::Gla], &[], forces).w;
    let [goes, ref stand @ ..] = all(&w, P0, APA_SUNSTORM)[..] else { panic!() };
    w.submit(P0, CommandKind::Hold { units: stand.to_vec() });
    w.submit(P0, CommandKind::Move { units: vec![goes], target: Vec2::from_int(260, 200) });
    until(&mut w, 60 * S, "the other over", |w| w.entity(goes).unwrap().pos.x > Fx::from_int(230));
    assert!(stand.iter().all(|&u| w.entity(u).unwrap().pos.distance(Vec2::from_int(200, 200)) < Fx::from_int(9)));
}

/// A shock wave throws who stands at the edge of a deck over its railing, down to the ground beside it.
#[test]
fn who_is_thrown_off_a_deck_lies_beside_it() {
    let forces = vec![
        Force::new(0, GLA_CC, 60, 60),
        Force::new(1, APA_CC, 350, 60),
        Force::new(0, GLA_DEMO_TRAP, 200, 190),
        Force::new(1, APA_HEAVY_TANK, 200, 203),
    ];
    let side = |faction, general| Side { faction, credits: 0, ai: None, general, builds: None };
    let mission = Mission {
        campaign: Campaign::HalfPastZero,
        key: "test",
        name: "Test",
        map: "Crater Ridge",
        briefing: "",
        sides: Box::leak(Box::new([side(Faction::Gla, Some(SHORT_FUSE)), side(Faction::Apa, None)])),
        forces: Box::leak(forces.into_boxed_slice()),
        objectives: &[],
        triggers: &[],
    };
    // So light that it flies some way.
    let mut defs = rules().defs.to_vec();
    defs[APA_HEAVY_TANK.0 as usize].mass = 15;
    let missions = Box::leak(Box::new([mission]));
    let rules: &'static Rules = Box::leak(Box::new(Rules { missions, defs: defs.leak(), ..*rules() }));
    let mut w =
        World::with_mission(&rules.missions[0].setup(valley(), 1, None), rules, MissionId(0), Difficulty::Normal);
    // The trap goes off by itself, with an enemy that near.
    w.step();
    let tank = first(&w, P1, APA_HEAVY_TANK);
    let e = w.entity(tank).unwrap();
    assert_eq!(w.bridge_of(e), Some(0), "{:?}", e.pos);
    until(&mut w, 3 * S, "the blast", |w| w.entity(tank).unwrap().thrown.is_some());
    until(&mut w, 10 * S, "it lies still", |w| w.entity(tank).unwrap().thrown.is_none());
    let e = w.entity(tank).unwrap();
    assert!(w.bridge_of(e).is_none() && e.pos.y > Fx::from_int(205), "{:?} on {:?}", e.pos, w.bridge_of(e));
}

/// A mob goes over a bridge and under it together: nobody of it strays onto the other level, in the way there
/// or standing, and its middle is in nobody's way.
#[test]
fn a_mob_keeps_to_one_level() {
    let forces = vec![Force::new(0, EU_CC, 60, 60), Force::new(1, GLA_CC, 350, 60), Force::new(1, GLA_MOB, 260, 200)];
    let mut s = stage_on(valley(), &[Faction::Eu, Faction::Gla], &[], forces);
    let w = &mut s.w;
    let mob = first(w, P1, GLA_MOB);
    run(w, 30 * S);
    let people = |w: &World| w.people_of(mob).map(|e| (e.pos, w.bridge_of(e).is_some(), e.under)).collect::<Vec<_>>();
    assert_eq!(people(w).len(), 10);
    let mid = Vec2::from_int(200, 200);
    for (to, low, up) in [(mid, false, true), (Vec2::from_int(200, 260), false, false), (mid, true, false)] {
        let go = CommandKind::Move { units: vec![mob], target: to };
        let go = if low { CommandKind::Under(Box::new(go)) } else { go };
        assert_eq!(order(w, P1, go), vec![]);
        until(w, 120 * S, "arrival", |w| w.entity(mob).unwrap().order == Order::Idle);
        run(w, 15 * S);
        let now = people(w);
        assert_eq!(now.len(), 10, "nobody is given up");
        assert!(now.iter().all(|p| p.1 == up), "all on one level: {now:?}");
        assert!(now.iter().all(|p| p.0.distance(to) < Fx::from_int(15)), "{now:?} for {to:?}");
        assert!(!low || now.iter().any(|p| p.2), "{now:?}");
    }
    s.replays();
}

/// A fall is the end of a mob on the bridge, and one loss; of one below it nobody is hurt.
#[test]
fn a_fall_takes_a_mob_as_one() {
    for low in [false, true] {
        let mut w = gorge(&[Force::new(1, GLA_MOB, 200, if low { 260 } else { 200 })]).w;
        let mob = first(&w, P1, GLA_MOB);
        run(&mut w, 2 * S);
        if low {
            let go = CommandKind::Move { units: vec![mob], target: Vec2::from_int(200, 200) };
            assert_eq!(order(&mut w, P1, CommandKind::Under(Box::new(go))), vec![]);
        }
        run(&mut w, 30 * S);
        let (before, lost) = (w.people_of(mob).count(), w.stats(P1).units_lost);
        w.damage_bridge(0, i32::MAX, P0);
        w.step();
        w.step();
        assert_eq!(w.entity(mob).is_some(), low);
        assert_eq!(w.people_of(mob).count(), if low { before } else { 0 });
        assert_eq!(w.stats(P1).units_lost - lost, !low as u32);
    }
}

/// What is called in on a deck gets who is on it.
#[test]
fn a_called_strike_hits_the_deck() {
    const ALL: &[(u32, u32)] = &[(0, 30), (0, 0), (0, 0), (0, 0), (0, 0)];
    let eu = [("Missile Strike 1", "Missile Strike"), ("Fuel Air Bomb", "Fuel Air Bomb"), ("Gunship", "Gunship")];
    let apa = [("Carpet Bombing", "Carpet Bombing"), ("Pulse Bomb", "Pulse Bomb")];
    let each = eu.map(|p| (Faction::Eu, p)).into_iter().chain(apa.map(|p| (Faction::Apa, p)));
    for (side, (science, power)) in each {
        let centre = if side == Faction::Eu { EU_CC } else { APA_CC };
        let forces = vec![
            Force::new(0, centre, 60, 60),
            Force::new(0, if side == Faction::Eu { EU_RANGER } else { APA_RED_GUARD }, 200, 160),
            Force::new(1, GLA_CC, 350, 60),
            Force::new(1, GLA_SCORPION, 200, 200),
        ];
        let stage = stage_on(valley(), &[side, Faction::Gla], &[], forces);
        let rules: &'static Rules = Box::leak(Box::new(Rules { ranks: ALL, ..*stage.rules }));
        let mut w = World::with_mission(&stage.setup, rules, MissionId(0), Difficulty::Normal);
        let science = rules.find_science(science).unwrap();
        assert_eq!(order(&mut w, P0, CommandKind::BuyScience { science }), vec![]);
        let slot = w.powers_of(P0).iter().position(|p| p.is_some_and(|p| p.name == power)).unwrap() as u8;
        until(&mut w, 900 * S, "the power", |w| w.power_wait(P0, slot) == Some(0));
        let tank = first(&w, P1, GLA_SCORPION);
        let hp = w.entity(tank).unwrap().hp;
        assert_eq!(w.bridge_of(w.entity(tank).unwrap()), Some(0));
        assert_eq!(order(&mut w, P0, CommandKind::Power { slot, at: Vec2::from_int(200, 200) }), vec![]);
        until(&mut w, 60 * S, power, |w| w.entity(tank).is_none_or(|e| e.hp < hp || e.stunned()));
    }
}
