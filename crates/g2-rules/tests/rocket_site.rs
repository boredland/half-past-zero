//! The men of a GLA Rocket Site, and those in an EU Cannon Turret (`g2_sim::crew`).

mod common;

use common::*;
use g2_rules::rules;
use g2_sim::command::Aim;
use g2_sim::defs::{DamageKind, HP_SCALE, resisted};
use g2_sim::mission::Force;
use g2_sim::world::Event;
use g2_sim::{CommandKind, DefId, EntityId, Faction, Vec2, World};

fn def(name: &str) -> DefId {
    rules().find(name).unwrap_or_else(|| panic!("no {name}"))
}

/// Player 0's `mine` and player 1's `theirs` around a spot in the middle.
fn scene(sides: [Faction; 2], mine: &[(&str, i64, i64)], theirs: &[(&str, i64, i64)]) -> World {
    let all = [(0, mine), (1, theirs)];
    let forces = all.iter().flat_map(|(p, f)| f.iter().map(move |&(n, x, y)| Force::new(*p, def(n), x, y)));
    let far = [Force::new(0, def("GLA Command Center"), 30, 370), Force::new(1, def("GLA Command Center"), 370, 30)];
    stage(&sides, far.into_iter().chain(forces).collect()).w
}

const GE: [Faction; 2] = [Faction::Gla, Faction::Eu];
const GA: [Faction; 2] = [Faction::Gla, Faction::Apa];
const SITE: &str = "GLA Rocket Site";

/// A site at 200, 200 and who attacks it.
fn manned(sides: [Faction; 2], theirs: &[(&str, i64, i64)]) -> (World, EntityId, Vec<EntityId>) {
    let mut w = scene(sides, &[(SITE, 200, 200)], theirs);
    let site = first(&w, P0, def(SITE));
    let armed = |e: &&g2_sim::Entity| {
        e.owner == Some(P1) && rules().def(e.def).is_unit() && rules().def(e.def).weapon().is_some()
    };
    let units: Vec<_> = w.entities().filter(armed).map(|e| e.id).collect();
    assert_eq!(order(&mut w, P1, CommandKind::Attack { units: units.clone(), target: site }), vec![]);
    (w, site, units)
}

fn men(w: &World, site: EntityId) -> i32 {
    w.entity(site).and_then(|e| w.crew(e)).map_or(0, |c| c.0)
}

fn hp(w: &World, id: EntityId) -> i32 {
    w.entity(id).map_or(0, |e| e.hp) / HP_SCALE
}

/// What each man lost, in the files' hit points; 100 for a dead one.
fn lost(w: &World, site: EntityId) -> Vec<i32> {
    let e = w.entity(site).unwrap();
    e.men.iter().map(|m| if m.back != 0 { 100 } else { m.lost / HP_SCALE }).collect()
}

/// The man on the right stands nearest to one who comes from there.
#[test]
fn a_sniper_hits_the_nearest_man_and_not_the_site() {
    let (mut w, site, _) = manned(GE, &[("EU Sniper", 262, 200)]);
    let mut fell = Vec::new();
    for _ in 0..30 * S {
        w.step();
        fell.extend(w.events().iter().filter_map(|e| match *e {
            Event::ManDown { building, man, kind: DamageKind::Sniper, .. } if building == site => Some(man),
            _ => None,
        }));
        if fell.len() == 3 {
            break;
        }
    }
    assert_eq!((fell[0], men(&w, site)), (2, 0), "{fell:?}");
    assert_eq!(hp(&w, site), 1_000);
    // With nobody left his shots do nothing.
    run(&mut w, 10 * S);
    assert_eq!(hp(&w, site), 1_000);
}

/// Rifles take the men first, and then the building at half their damage.
#[test]
fn rifles_kill_the_men_and_then_hurt_the_site() {
    let (mut w, site, _) =
        manned(GA, &[("APA Red Guard", 200, 228), ("APA Red Guard", 206, 228), ("APA Red Guard", 194, 228)]);
    let whole = hp(&w, site);
    until(&mut w, 60 * S, "three deaths", |w| {
        assert!(men(w, site) == 0 || hp(w, site) == whole, "it was hit with {} men left", men(w, site));
        men(w, site) == 0
    });
    run(&mut w, 10 * S);
    assert!(hp(&w, site) < whole);
}

/// Gatlings, jets and what goes off outside hurt the building and hardly those in it.
#[test]
fn what_the_bags_keep_off() {
    let men = rules().def(def(SITE)).crew.unwrap();
    let takes = |kind| resisted(100, kind, men.resists);
    use DamageKind::*;
    assert_eq!([Gatling, Vulcan, JetMissile].map(takes), [0; 3]);
    assert_eq!([Explosion, ArmourPiercing, InfantryMissile, ParticleBeam].map(takes), [10; 4]);
    assert_eq!([Flame, Poison, SmallArms, Stun].map(takes), [100; 4]);
    assert_eq!([Laser, Radiation, Microwave, Bomb, StealthJetMissile].map(takes), [25; 5]);
    assert_eq!([Sniper, Crush].map(takes), [200; 2]);

    let (mut w, site, _) = manned(
        GA,
        &[
            ("APA Gatling Tank", 200, 235),
            ("APA Gatling Tank", 190, 235),
            ("APA Gatling Tank", 210, 235),
            ("APA Minigunner", 206, 232),
        ],
    );
    until(&mut w, 120 * S, "half of it gone", |w| {
        assert_eq!(lost(w, site), [0; 3]);
        hp(w, site) < 500
    });
}

/// Each man has his own half minute.
#[test]
fn the_dead_are_replaced_one_by_one() {
    let (mut w, site, units) = manned(GE, &[("EU Sniper", 262, 200)]);
    let mut fell = Vec::new();
    while fell.len() < 2 {
        w.step();
        let down = |e: &&Event| matches!(**e, Event::ManDown { building, .. } if building == site);
        if w.events().iter().any(|e| down(&e)) {
            fell.push(w.tick());
        }
        assert!(w.tick() < 60 * S);
    }
    assert!(fell[1] >= fell[0] + S);
    w.submit(P1, CommandKind::Move { units, target: Vec2::from_int(330, 200) });
    for (n, at) in fell.iter().enumerate() {
        until(&mut w, 40 * S, "another man", |w| men(w, site) == n as i32 + 2);
        assert!(w.tick().abs_diff(at + 30 * S) <= 2, "{} after {at}", w.tick());
    }
}

/// A blast reaches those it reaches, by their own armour, and a stray one too.
#[test]
fn flames_and_blasts_reach_the_men() {
    let (mut w, site, _) = manned(GA, &[("APA Dragon Tank", 200, 222)]);
    until(&mut w, 60 * S, "a burnt man", |w| men(w, site) < 3);
    assert!(hp(&w, site) < 1_000 && hp(&w, site) > 0);
    let (mut w, site, _) = manned(GE, &[("EU Aegis Tank", 200, 240)]);
    run(&mut w, 15 * S);
    assert!(hp(&w, site) < 900 && men(&w, site) == 3, "{} {:?}", hp(&w, site), lost(&w, site));
}

/// Flash bangs do the building no harm and its men a lot.
#[test]
fn flash_bangs_clear_the_men() {
    let mut w = scene(
        GE,
        &[(SITE, 200, 200)],
        &[("EU Recon Trooper", 290, 200), ("EU Recon Trooper", 290, 205), ("EU Barracks", 330, 90)],
    );
    let (site, squad) = (first(&w, P0, def(SITE)), all(&w, P1, def("EU Recon Trooper")));
    let upgrade =
        g2_sim::defs::UpgradeId(rules().upgrades.iter().position(|u| u.name == "Flash Bangs").unwrap() as u16);
    let barracks = first(&w, P1, def("EU Barracks"));
    assert_eq!(order(&mut w, P1, CommandKind::Research { producer: barracks, upgrade }), vec![]);
    until(&mut w, 90 * S, "flash bangs", |w| w.player(P1).upgrades.contains(&upgrade));
    let slot =
        rules().def(def("EU Recon Trooper")).abilities.iter().position(|a| a.name == "Flash Bangs").unwrap() as u8;
    assert_eq!(order(&mut w, P1, CommandKind::Ability { units: squad.clone(), slot, aim: Aim::Here }), vec![]);
    let there = Vec2::from_int(200, 200);
    assert_eq!(order(&mut w, P1, CommandKind::AttackMove { units: squad.clone(), target: there }), vec![]);
    until(&mut w, 60 * S, "the site in view", |w| w.sees(P1, w.entity(site).unwrap()));
    w.submit(P1, CommandKind::Attack { units: squad, target: site });
    until(&mut w, 60 * S, "a dead man", |w| men(w, site) < 3);
    assert_eq!(hp(&w, site), 1_000);
}

/// One rocket for each man every two seconds.
#[test]
fn only_those_who_stand_fire() {
    for left in [3, 2, 0] {
        let (mut w, site, units) = manned(GE, &[("EU Sniper", 262, 200), ("EU Barracks", 160, 200)]);
        until(&mut w, 20 * S, "his deaths", |w| men(w, site) == left);
        assert_eq!(order(&mut w, P1, CommandKind::Move { units, target: Vec2::from_int(330, 200) }), vec![]);
        let fired = (0..10 * S).fold(0, |sum, _| {
            w.step();
            let loosed = |e: &&Event| matches!(**e, Event::Loosed { shooter, .. } if shooter == site);
            sum + w.events().iter().filter(loosed).count() as i32
        });
        assert!(men(&w, site) == left && fired.abs_diff(5 * left) <= left as u32, "{fired} rockets of {left} men");
    }
}

/// It is the men who find what hides near the site.
#[test]
fn nobody_looks_out_of_an_empty_site() {
    let (mut w, site, units) = manned(
        GE,
        &[("EU Sniper", 262, 200), ("EU Sniper", 262, 206), ("EU Sniper", 262, 194), ("APA Commando", 200, 246)],
    );
    let spy = first(&w, P1, def("APA Commando"));
    let found = |w: &World| w.sees(P0, w.entity(spy).unwrap());
    assert!(found(&w));
    until(&mut w, 40 * S, "nobody", |w| {
        assert!(w.entity(spy).is_some());
        men(w, site) == 0
    });
    w.submit(P1, CommandKind::Move { units, target: Vec2::from_int(330, 200) });
    run(&mut w, 8 * S);
    assert!(!found(&w));
    until(&mut w, 31 * S, "another", |w| men(w, site) > 0);
    run(&mut w, 2);
    assert!(found(&w));
}

/// Those of a site come with it, not before.
#[test]
fn a_site_going_up_has_no_men() {
    let mut w = scene(GE, &[("GLA Worker", 200, 240), ("GLA Barracks", 90, 330)], &[]);
    let worker = first(&w, P0, def("GLA Worker"));
    let build = CommandKind::Build {
        builder: worker,
        def: def(SITE),
        pos: Vec2::from_int(200, 200),
        facing: Default::default(),
    };
    assert_eq!(order(&mut w, P0, build), vec![]);
    until(&mut w, 20 * S, "a start", |w| !all(w, P0, def(SITE)).is_empty());
    let site = first(&w, P0, def(SITE));
    assert_eq!(men(&w, site), 0);
    until(&mut w, 60 * S, "the site", |w| w.entity(site).unwrap().is_complete());
    assert_eq!(men(&w, site), 3);
}

/// A sniper hits one of the men in a Cannon Turret, and has no use for an empty one.
#[test]
fn a_sniper_picks_men_off_a_cannon_turret() {
    let guns = [("EU Cannon Turret", 200, 200), ("EU Recon Trooper", 195, 170), ("EU Recon Trooper", 205, 170)];
    let mut w = scene([Faction::Eu, Faction::Gla], &guns, &[("GLA Agent", 258, 200)]);
    let (turret, squad) = (first(&w, P0, def("EU Cannon Turret")), all(&w, P0, def("EU Recon Trooper")));
    assert_eq!(order(&mut w, P0, CommandKind::Garrison { units: squad, container: turret }), vec![]);
    until(&mut w, 20 * S, "them in it", |w| w.occupants(turret).len() == 2);
    let whole = hp(&w, turret);
    let agent = first(&w, P1, def("GLA Agent"));
    assert_eq!(order(&mut w, P1, CommandKind::Attack { units: vec![agent], target: turret }), vec![]);
    until(&mut w, 40 * S, "both dead", |w| {
        assert!(w.occupants(turret).is_empty() || hp(w, turret) == whole);
        w.occupants(turret).is_empty() || w.entity(agent).is_none()
    });
    assert!(w.occupants(turret).is_empty(), "the Agent died first");
    // He leaves an empty one alone.
    run(&mut w, 5 * S);
    assert_eq!(hp(&w, turret), whole);
    assert_eq!(
        order(&mut w, P1, CommandKind::Attack { units: vec![agent], target: turret }),
        vec![g2_sim::command::Reject::CannotAttack]
    );
}
