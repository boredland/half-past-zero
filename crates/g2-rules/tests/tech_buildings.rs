//! The buildings a map comes with that whoever captures them has the use of, oil derricks apart
//! (`derricks.rs`): refinery, hospital, repair bay, artillery platform and reinforcement pad. Through
//! public commands only.

mod common;

use common::*;
use g2_rules::ids::*;
use g2_rules::{crater_ridge, generals, rules};
use g2_sim::command::Aim;
use g2_sim::defs::{HP_SCALE, Tech, UpgradeId};
use g2_sim::map::TechSite;
use g2_sim::mission::Force;
use g2_sim::{AiLevel, Angle, CommandKind, DefId, EntityId, Faction, PlayerId, Vec2, World};

fn site(kind: Tech, x: i64, y: i64) -> TechSite {
    TechSite { kind, at: Vec2::from_int(x, y), facing: Angle(0) }
}

/// The EU against the GLA on open ground, `tech` on it and `more` of either side's.
fn field(tech: Vec<TechSite>, more: Vec<Force>) -> World {
    let mut map = crater_ridge();
    map.tech = tech;
    let cc = |f| rules().command_center(f);
    let mut forces = vec![
        Force::new(0, cc(Faction::Eu), 60, 60),
        Force::new(0, EU_BARRACKS, 60, 120),
        Force::new(0, EU_FACTORY, 120, 60),
        Force::new(0, EU_POWER, 30, 30),
        Force::new(0, EU_RANGER, 200, 170),
        Force::new(1, cc(Faction::Gla), 340, 340),
        Force::new(1, GLA_BARRACKS, 340, 280),
    ];
    forces.extend(more);
    stage_on(map, &[Faction::Eu, Faction::Gla], &[], forces).w
}

fn learn(w: &mut World, who: PlayerId, name: &str) {
    let upgrade = UpgradeId(rules().upgrades.iter().position(|u| u.name == name).unwrap() as u16);
    let teaches = |e: &&g2_sim::Entity| e.owner == Some(who) && rules().def(e.def).researches.contains(&upgrade);
    let producer = w.entities().find(teaches).unwrap().id;
    assert_eq!(order(w, who, CommandKind::Research { producer, upgrade }), vec![]);
    until(w, 90 * S, name, |w| w.player(who).upgrades.contains(&upgrade));
}

/// The EU's rifleman takes the one `def` there is.
fn taken(w: &mut World, def: DefId) -> EntityId {
    let building = first(w, None, def);
    let (at, near) = (w.entity(building).unwrap().pos, |&e: &EntityId| w.entity(e).unwrap().pos);
    let man = all(w, P0, EU_RANGER).into_iter().min_by_key(|e| near(e).distance(at)).unwrap();
    if !w.player(P0).upgrades.iter().any(|&u| rules().upgrade(u).name == "Capture Building") {
        learn(w, P0, "Capture Building");
    }
    let capture = CommandKind::Ability { units: vec![man], slot: 0, aim: Aim::Unit(building) };
    assert_eq!(order(w, P0, capture), vec![]);
    until(w, 60 * S, "the capture", |w| w.entity(building).unwrap().owner == Some(P0));
    building
}

/// A tenth off what drives and flies, once however many there are, and nothing off soldiers and buildings.
#[test]
fn a_refinery_makes_vehicles_cheaper() {
    let mut w = field(vec![site(Tech::Refinery, 200, 220), site(Tech::Refinery, 300, 100)], vec![]);
    let list = |d| rules().def(d).cost.credits;
    assert_eq!(w.price(P0, EU_AEGIS), list(EU_AEGIS));
    taken(&mut w, REFINERY);
    for d in [EU_AEGIS, EU_DOZER, EU_FIGHTER] {
        assert_eq!(w.price(P0, d), list(d) * 9 / 10, "{}", rules().def(d).name);
    }
    for d in [EU_RANGER, EU_POWER] {
        assert_eq!(w.price(P0, d), list(d));
    }
    assert_eq!(w.price(P1, GLA_SCORPION), list(GLA_SCORPION), "the other side's");

    let (cc, before) = (first(&w, P0, EU_CC), w.player(P0).credits);
    assert_eq!(order(&mut w, P0, CommandKind::Train { producer: cc, def: EU_DOZER }), vec![]);
    w.step();
    assert_eq!(w.player(P0).credits, before - list(EU_DOZER) * 9 / 10);

    let second = first(&w, None, REFINERY);
    let man = first(&w, P0, EU_RANGER);
    walk(&mut w, man, Vec2::from_int(270, 130));
    assert_eq!(w.entity(second).unwrap().owner, None);
    taken(&mut w, REFINERY);
    assert_eq!(w.price(P0, EU_AEGIS), list(EU_AEGIS) * 9 / 10, "one is as good as two");
}

/// Two points a second for every soldier, or every vehicle on the ground, wherever they are.
#[test]
fn they_heal_the_whole_side() {
    for (kind, def) in [(Tech::Hospital, HOSPITAL), (Tech::RepairBay, REPAIR_BAY)] {
        // After a brush with a few rebels, too far from everything else to be told of it.
        let more = vec![
            Force::new(0, EU_RANGER, 60, 350).times(4),
            Force::new(0, EU_FOX, 100, 350).times(2),
            Force::new(1, GLA_REBEL, 80, 330).times(5),
        ];
        let mut w = field(vec![site(kind, 200, 220)], more);
        until(&mut w, 60 * S, "the end of the rebels", |w| all(w, P1, GLA_REBEL).is_empty());
        run(&mut w, 10 * S);
        let hurt = |w: &World, d| {
            let lost = |&e: &EntityId| rules().def(d).hp - w.entity(e).unwrap().hp;
            all(w, P0, d).into_iter().max_by_key(lost).map(|e| (e, w.entity(e).unwrap().hp)).unwrap()
        };
        let (man, car) = (hurt(&w, EU_RANGER), hurt(&w, EU_FOX));
        assert!(rules().def(EU_RANGER).hp - man.1 > 25 * HP_SCALE && rules().def(EU_FOX).hp - car.1 > 25 * HP_SCALE);
        run(&mut w, 5 * S);
        let hp = |w: &World, e: (EntityId, i32)| w.entity(e.0).unwrap().hp;
        assert_eq!((hp(&w, man), hp(&w, car)), (man.1, car.1), "nobody's yet");
        taken(&mut w, def);
        let before = (hp(&w, man), hp(&w, car));
        run(&mut w, 10 * S);
        let healed = ((hp(&w, man) - before.0) / HP_SCALE, (hp(&w, car) - before.1) / HP_SCALE);
        assert_eq!(healed, if kind == Tech::Hospital { (20, 0) } else { (0, 20) }, "{kind:?}");
    }
}

/// It is nobody's and quiet until it is captured; then it shells whoever of the enemy comes in reach.
#[test]
fn a_platform_fires_for_its_holder() {
    let more = vec![Force::new(1, GLA_BARRACKS, 200, 290), Force::new(1, GLA_SCORPION, 250, 260)];
    let mut w = field(vec![site(Tech::Artillery, 200, 210)], more);
    let tank = first(&w, P1, GLA_SCORPION);
    order(&mut w, P1, CommandKind::Hold { units: vec![tank] });
    let full = w.entity(tank).unwrap().hp;
    run(&mut w, 20 * S);
    assert_eq!(w.entity(tank).unwrap().hp, full, "nobody's yet");
    taken(&mut w, ARTILLERY_PLATFORM);
    until(&mut w, 120 * S, "its end", |w| w.entity(tank).is_none());
    let huts = all(&w, P1, GLA_BARRACKS);
    let hp = |w: &World| huts.iter().map(|&h| w.entity(h).map_or(0, |e| e.hp)).sum::<i32>();
    let before = hp(&w);
    run(&mut w, 20 * S);
    assert_eq!(hp(&w), before, "it leaves buildings alone unless it is told to");
    let near = huts.iter().copied().find(|&h| w.entity(h).unwrap().pos.x == g2_sim::Fx::from_int(200)).unwrap();
    let gun = first(&w, P0, ARTILLERY_PLATFORM);
    assert!(w.sees(P0, w.entity(near).unwrap()));
    assert_eq!(order(&mut w, P0, CommandKind::Attack { units: vec![gun], target: near }), vec![]);
    run(&mut w, 20 * S);
    assert!(hp(&w) < before);
}

/// Every two minutes from its capture on, a plane drops a tank.
#[test]
fn a_pad_is_sent_a_tank_now_and_then() {
    let mut w = field(vec![site(Tech::Pad, 200, 220)], vec![]);
    run(&mut w, 100 * S);
    let pad = taken(&mut w, REINFORCEMENT_PAD);
    assert_eq!(all(&w, P0, EU_AEGIS).len(), 0);
    let left = w.next_supplies(w.entity(pad).unwrap()).unwrap();
    assert!(left > 119 * S, "it starts over: {left}");
    run(&mut w, 119 * S);
    assert_eq!((all(&w, P0, EU_AEGIS).len(), w.drops().len()), (0, 0));
    until(&mut w, 40 * S, "the tank", |w| all(w, P0, EU_AEGIS).len() == 1);
    let tank = w.entity(first(&w, P0, EU_AEGIS)).unwrap().pos;
    assert!(tank.distance(Vec2::from_int(200, 220)) < g2_sim::Fx::from_int(3), "{tank:?}");
    until(&mut w, 130 * S, "the next", |w| all(w, P0, EU_AEGIS).len() == 2);
}

/// Every side and every general gets something they have, with the crew it always has.
#[test]
fn every_general_is_sent_something_of_theirs() {
    let brings = rules().def(REINFORCEMENT_PAD).brings.unwrap();
    assert_eq!(brings.loads.len(), Faction::ALL.len());
    for (side, load) in brings.loads {
        assert_eq!(rules().def(load.unit).faction, Some(*side));
    }
    for g in rules().generals {
        let sides = brings.loads.iter().find(|l| l.0 == g.faction).unwrap().1;
        let load = g.flown_in.unwrap_or(sides);
        assert_eq!(rules().def(load.unit).faction, Some(g.faction), "{}", g.name);
        assert!(!g.without.contains(&load.unit), "{} does without a {}", g.name, rules().def(load.unit).name);
    }

    let mut setup = skirmish([Faction::Gla, Faction::Apa], 10_000);
    setup.players[0].general = Some(generals::SHORT_FUSE);
    setup.players[1].general = Some(generals::TEN_THOUSAND);
    let w = World::new(&setup, rules());
    let load = |p| w.flown_in(p, brings).map(|l| (l.unit, l.count));
    assert_eq!((load(P0), load(P1)), (Some((GLA_CYCLE, 2)), Some((APA_TROOP_CARRIER, 1))));
}

/// Pad and repair bay are flat ground, which a tank drives over; round a hospital it goes.
#[test]
fn flat_ones_are_driven_over() {
    for (kind, over) in [(Tech::Pad, true), (Tech::RepairBay, true), (Tech::Hospital, false)] {
        let mut w = field(vec![site(kind, 260, 200)], vec![Force::new(0, EU_FOX, 220, 200)]);
        let car = first(&w, P0, EU_FOX);
        order(&mut w, P0, CommandKind::Move { units: vec![car], target: Vec2::from_int(300, 200) });
        let mut off = g2_sim::Fx::ZERO;
        for _ in 0..12 * S {
            w.step();
            off = off.max((w.entity(car).unwrap().pos.y - g2_sim::Fx::from_int(200)).abs());
        }
        let there = w.entity(car).unwrap().pos;
        assert!(there.distance(Vec2::from_int(300, 200)) < g2_sim::Fx::from_int(3), "{kind:?}: {there:?}");
        assert_eq!(off < g2_sim::Fx::from_int(2), over, "{kind:?}: {off:?} off its line");
    }
}

/// The computer goes for all of them.
#[test]
fn the_computer_captures_them() {
    let mut setup = skirmish([Faction::Eu, Faction::Apa], 10_000);
    let kinds = [Tech::Refinery, Tech::Hospital, Tech::RepairBay, Tech::Artillery, Tech::Pad];
    let at = [(380, 240), (240, 380), (300, 240), (230, 300), (375, 180)];
    setup.map.tech = kinds.into_iter().zip(at).map(|(k, (x, y))| site(k, x, y)).collect();
    setup.players[1].ai = Some(AiLevel::Hard);
    let mut w = World::new(&setup, rules());
    let held = |w: &World| kinds.iter().filter(|&&k| all(w, P1, rules().tech(k)).len() == 1).count();
    let mut most = 0;
    for _ in 0..12 * 60 * S {
        w.step();
        most = most.max(held(&w));
        if most == kinds.len() {
            break;
        }
    }
    assert!(most >= 4, "it held {most} of {}", kinds.len());
}
