//! Salvage (`g2_sim::salvage`), through public commands: a vehicle the GLA destroys leaves a
//! crate, and what each of theirs makes of one.

mod common;

use common::*;
use g2_rules::ids::*;
use g2_rules::rules;
use g2_sim::defs::{DamageKind, HP_SCALE, Weapon};
use g2_sim::mission::Force;
use g2_sim::salvage::Find;
use g2_sim::world::Event;
use g2_sim::{AiLevel, CommandKind, DefId, EntityId, Faction, Fx, Vec2, World};

/// Three men with launchers, `more`, and `n` enemy bulldozers, which the men destroy.
fn scene(n: u32, enemy: (Faction, DefId), more: &[Force]) -> Stage {
    let mut forces =
        vec![Force::new(0, GLA_CC, 60, 330), Force::new(1, EU_CC, 340, 340), Force::new(0, GLA_RPG, 200, 170).times(3)];
    for k in 0..n {
        forces.push(Force::new(1, enemy.1, 190 + 25 * k as i64, 200));
    }
    forces.extend_from_slice(more);
    stage(&[Faction::Gla, enemy.0], forces)
}

const DOZER: (Faction, DefId) = (Faction::Eu, EU_DOZER);

/// Has `by` destroy every `def` of the enemy's.
fn destroy(w: &mut World, by: &[EntityId], def: DefId) {
    for it in all(w, P1, def) {
        if w.entity(it).is_some() {
            assert_eq!(order(w, P0, CommandKind::Attack { units: by.to_vec(), target: it }), vec![]);
            until(w, 60 * S, "destroyed", |w| w.entity(it).is_none());
        }
    }
}

/// Sends `unit` onto the first crate and returns what came of it.
fn take(w: &mut World, unit: EntityId) -> Find {
    let at = w.crates().first().expect("a crate").at;
    assert_eq!(order(w, P0, CommandKind::Move { units: vec![unit], target: at }), vec![]);
    for _ in 0..28 * S {
        w.step();
        for e in w.events() {
            if let Event::Salvaged { player, unit: u, found, .. } = *e {
                assert_eq!((player, u), (P0, unit));
                return found;
            }
        }
    }
    panic!("never got there");
}

/// Damage and range as Zero Hour writes them.
fn figures(w: Weapon) -> (f64, i64, u32) {
    (w.damage as f64 / HP_SCALE as f64, (w.range * Fx::from_int(4)).floor_int(), w.cooldown_ticks)
}

/// `def` next to two crates: what it fires with none, one and both.
fn arms(def: DefId) -> Vec<(Weapon, Option<Weapon>)> {
    let mut stage = scene(2, DOZER, &[Force::new(0, def, 200, 215)]);
    let w = &mut stage.w;
    let (men, unit) = (all(w, P0, GLA_RPG), first(w, P0, def));
    let hold = CommandKind::Hold { units: vec![unit] };
    assert_eq!(order(w, P0, hold), vec![]);
    destroy(w, &men, EU_DOZER);
    assert_eq!(w.crates().len(), 2);
    let now = |w: &World| {
        let e = w.entity(unit).unwrap();
        (w.weapon_of(e).unwrap(), w.second_of(e).map(|s| s.0))
    };
    let mut out = vec![now(w)];
    for level in 1..=2 {
        assert_eq!(take(w, unit), Find::Gear(level));
        out.push(now(w));
    }
    assert!(w.crates().is_empty());
    stage.replays();
    out
}

#[test]
fn every_gun_gets_better_twice() {
    let of = |def| arms(def).into_iter().map(|w| figures(w.0)).collect::<Vec<_>>();
    assert_eq!(of(GLA_TECHNICAL), [(10.0, 150, 6), (45.0, 150, 30), (50.0, 150, 30)]);
    assert_eq!(of(GLA_SCORPION), [(20.0, 150, 30), (25.0, 150, 30), (25.0, 150, 30)]);
    assert_eq!(of(GLA_SHRAPNEL_TANK), [(60.0, 170, 60), (60.0, 170, 45), (60.0, 170, 23)]);
    assert_eq!(of(GLA_MOBILE_CHEMIST), [(10.0, 100, 2), (12.5, 100, 2), (15.0, 100, 2)]);
    assert_eq!(of(GLA_ARTILLERY), [(300.0, 350, 300), (300.0, 450, 300), (400.0, 450, 300)]);
    let technical = arms(GLA_TECHNICAL);
    assert_eq!(
        technical.iter().map(|w| w.0.kind).collect::<Vec<_>>(),
        [DamageKind::Gatling, DamageKind::Gatling, DamageKind::Explosion]
    );
    // Against aircraft too.
    let truck: Vec<_> = arms(GLA_GUN_TRUCK).into_iter().map(|w| (figures(w.0), figures(w.1.unwrap()))).collect();
    assert_eq!(
        truck,
        [((10.0, 150, 3), (5.0, 350, 3)), ((8.0, 150, 2), (5.0, 350, 2)), ((8.0, 150, 1), (5.0, 350, 1))]
    );
}

/// The plates of a Battle Bus stay on its wreck, whose own armour is another.
#[test]
fn a_battle_bus_gets_plates() {
    let mut stage = scene(2, DOZER, &[Force::new(0, GLA_BATTLE_BUS, 200, 230)]);
    let w = &mut stage.w;
    let (men, bus) = (all(w, P0, GLA_RPG), first(w, P0, GLA_BATTLE_BUS));
    let takes = |w: &World| w.resists_of(w.entity(bus).unwrap())[DamageKind::SmallArms as usize];
    destroy(w, &men, EU_DOZER);
    let mut got = vec![takes(w)];
    for level in 1..=2 {
        assert_eq!(take(w, bus), Find::Gear(level));
        got.push(takes(w));
    }
    assert_eq!(got, [25, 20, 15]);
    assert_eq!(order(w, P0, CommandKind::Attack { units: men, target: bus }).len(), 1, "one's own");
    // The enemy sees to it.
    let mut stage =
        scene(1, DOZER, &[Force::new(0, GLA_BATTLE_BUS, 200, 215), Force::new(1, EU_ROCKETS, 200, 290).times(12)]);
    let w = &mut stage.w;
    let (men, bus) = (all(w, P0, GLA_RPG), first(w, P0, GLA_BATTLE_BUS));
    destroy(w, &men, EU_DOZER);
    take(w, bus);
    assert_eq!(order(w, P0, CommandKind::Move { units: vec![bus], target: Vec2::from_int(200, 260) }), vec![]);
    until(w, 120 * S, "a wreck", |w| !all(w, P0, GLA_BUS_WRECK).is_empty());
    let wreck = w.entity(first(w, P0, GLA_BUS_WRECK)).unwrap();
    assert_eq!((wreck.gear, w.resists_of(wreck)[DamageKind::ArmourPiercing as usize]), (1, 81));
    stage.replays();
}

/// Whoever can't fit it to anything rises a rank one time in four, below the last one, and gets
/// $25 to $75 for it otherwise.
#[test]
fn others_learn_or_sell() {
    let (mut ranks, mut sales) = (0, 0);
    for k in 0..6 {
        let more = [Force::new(0, GLA_REBEL, 185 + 3 * k, 214)];
        let mut stage = scene(4, DOZER, &more);
        let w = &mut stage.w;
        let (men, rebel) = (all(w, P0, GLA_RPG), first(w, P0, GLA_REBEL));
        destroy(w, &men, EU_DOZER);
        while !w.crates().is_empty() {
            let (rank, money) = (w.rank(w.entity(rebel).unwrap()), w.player(P0).credits);
            match take(w, rebel) {
                Find::Rank => {
                    ranks += 1;
                    assert_eq!(w.rank(w.entity(rebel).unwrap()), rank + 1);
                }
                Find::Credits(c) => {
                    sales += 1;
                    assert!((25..=75).contains(&c), "{c}");
                    assert_eq!(w.player(P0).credits, money + c);
                }
                Find::Gear(_) => panic!("a rebel has nothing to fit it to"),
            }
        }
    }
    assert!(ranks >= 1 && sales > ranks, "{ranks} and {sales}");
}

/// Only the GLA's own leave crates, of what drives, and they don't lie there for ever.
#[test]
fn who_leaves_one() {
    let left = |def: DefId| {
        let faction = rules().def(def).faction.unwrap();
        let mut stage = scene(1, (faction, def), &[Force::new(0, GLA_REBEL, 190, 175).times(3)]);
        let w = &mut stage.w;
        let men = [all(w, P0, GLA_RPG), all(w, P0, GLA_REBEL)].concat();
        destroy(w, &men, def);
        w.crates().len()
    };
    assert_eq!([EU_DOZER, EU_FOX, APA_HARVESTER, GLA_RADAR_VAN].map(left), [1; 4]);
    assert_eq!([EU_RANGER, GLA_WORKER, EU_LONGBOW].map(left), [0; 3]);
    // Nobody else's.
    let mut stage = stage(
        &[Faction::Gla, Faction::Eu],
        vec![
            Force::new(0, GLA_CC, 60, 330),
            Force::new(0, GLA_RADAR_VAN, 200, 200),
            Force::new(1, EU_CC, 340, 340),
            Force::new(1, EU_ROCKETS, 200, 170).times(3),
        ],
    );
    let w = &mut stage.w;
    until(w, 60 * S, "destroyed", |w| all(w, P0, GLA_RADAR_VAN).is_empty());
    assert!(w.crates().is_empty());
    // Left alone.
    let mut stage = scene(1, DOZER, &[]);
    let w = &mut stage.w;
    let men = all(w, P0, GLA_RPG);
    destroy(w, &men, EU_DOZER);
    let lies = until(w, 40 * S, "gone", |w| w.crates().is_empty());
    assert!((30 * S - INPUT..=35 * S).contains(&lies), "{lies}");
}

const INPUT: u32 = g2_sim::world::INPUT_DELAY + 1;

/// A computer player goes for its crates.
#[test]
fn a_computer_player_uses_them() {
    let mut setup = skirmish([Faction::Gla, Faction::Apa], 10_000);
    setup.players.iter_mut().for_each(|p| p.ai = Some(AiLevel::Hard));
    let mut w = World::new(&setup, rules());
    let (mut left, mut gear) = (0, 0);
    let mut before = 0;
    for _ in 0..12 * 60 * S {
        w.step();
        left += w.crates().len().saturating_sub(before);
        before = w.crates().len();
        gear += w.events().iter().filter(|e| matches!(e, Event::Salvaged { .. })).count();
    }
    assert!(left >= 3 && gear >= 1, "{gear} of {left}");
}
