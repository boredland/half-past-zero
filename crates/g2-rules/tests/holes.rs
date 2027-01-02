//! What is left of a destroyed building of the GLA (`g2_sim::holes`), through public commands: a
//! hole, out of which a worker puts it up again for nothing.

mod common;

use common::*;
use g2_rules::ids::*;
use g2_rules::rules;
use g2_sim::command::Reject;
use g2_sim::defs::HP_SCALE;
use g2_sim::holes::{HOLE_HP, WORKER_TICKS};
use g2_sim::mission::Force;
use g2_sim::{CommandKind, DefId, Entity, EntityId, Faction, Order, Vec2, World};

/// `def` of the GLA's in front of five men with rockets, which destroy it and then pull back.
fn razed(def: DefId, more: &[Force]) -> (Stage, EntityId, Vec<EntityId>) {
    let mut forces = vec![
        Force::new(0, GLA_CC, 60, 330),
        Force::new(1, EU_CC, 340, 340),
        Force::new(0, def, 200, 200),
        Force::new(1, EU_ROCKETS, 200, 160).times(if def == GLA_TUNNEL { 12 } else { 5 }),
    ];
    forces.extend_from_slice(more);
    let mut stage = stage(&[Faction::Gla, Faction::Eu], forces);
    let w = &mut stage.w;
    let (it, men) = (first(w, P0, def), all(w, P1, EU_ROCKETS));
    assert_eq!(order(w, P1, CommandKind::Attack { units: men.clone(), target: it }), vec![]);
    until(w, 120 * S, "destroyed", |w| w.entity(it).is_none());
    (stage, it, men)
}

fn back_off(w: &mut World, men: &[EntityId]) {
    let away = CommandKind::Move { units: men.to_vec(), target: Vec2::from_int(200, 100) };
    assert_eq!(order(w, P1, away), vec![]);
}

fn hole(w: &World) -> Option<&Entity> {
    w.entities().find(|e| e.hole.is_some())
}

fn worker(w: &World) -> Option<EntityId> {
    w.entities().find(|e| e.bound).map(|e| e.id)
}

#[test]
fn a_building_goes_up_again_out_of_its_hole() {
    let (mut stage, _, men) = razed(GLA_STASH, &[]);
    let w = &mut stage.w;
    let e = hole(w).expect("a hole");
    let (id, money) = (e.id, w.player(P0).credits);
    assert!(e.is_hole() && !e.is_complete() && e.pos == Vec2::from_int(200, 200));
    assert_eq!((w.max_hp(e), HOLE_HP), (500 * HP_SCALE, 500 * HP_SCALE));
    // Whoever destroyed the building goes on with the hole.
    assert!(men.iter().any(|&t| w.entity(t).unwrap().order == Order::Attack { target: id }));
    back_off(w, &men);
    let hurt = w.entity(id).unwrap().hp;
    run(w, 10 * S);
    assert!(w.entity(id).unwrap().hp > hurt || hurt == HOLE_HP, "it mends itself");
    assert!(worker(w).is_none());
    until(w, WORKER_TICKS, "a worker", |w| worker(w).is_some());
    let man = worker(w).unwrap();
    assert!(!w.entity(id).unwrap().is_hole());
    // Nobody's to command, not even their own player's.
    assert_eq!(
        order(w, P0, CommandKind::Move { units: vec![man], target: Vec2::from_int(100, 100) }),
        vec![Reject::NotOwner]
    );
    let took = until(w, 60 * S, "standing again", |w| hole(w).is_none());
    // A side without power stations builds at half speed.
    let build = 2 * rules().def(GLA_STASH).build_ticks;
    assert!((build..build + 5 * S).contains(&(took + 7)), "at its usual pace: {took} of {build}");
    let e = w.entity(id).unwrap();
    assert!(e.is_complete() && e.def == GLA_STASH && w.max_hp(e) == rules().def(GLA_STASH).hp);
    assert!(e.hp > w.max_hp(e) * 9 / 10);
    assert!(w.entity(man).is_none(), "the worker is gone");
    assert_eq!(all(w, P0, GLA_WORKER).len(), 0, "and the free one of a new stash doesn't come again");
    assert_eq!(w.player(P0).credits, money);
    stage.replays();
}

#[test]
fn a_hole_can_be_destroyed_for_good() {
    let (mut stage, _, _) = razed(GLA_BARRACKS, &[]);
    let w = &mut stage.w;
    until(w, 30 * S, "gone", |w| hole(w).is_none());
    run(w, 60 * S);
    assert_eq!(all(w, P0, GLA_BARRACKS), vec![]);
    // The hole counts for nothing.
    assert_eq!(w.stats(P0).buildings_lost, 1);
    stage.replays();
}

#[test]
fn it_starts_over_when_the_new_building_is_destroyed() {
    let (mut stage, _, men) = razed(GLA_TECH_LAB, &[]);
    let w = &mut stage.w;
    back_off(w, &men);
    until(w, 25 * S, "a worker", |w| worker(w).is_some());
    run(w, 3 * S);
    let (id, man) = (hole(w).unwrap().id, worker(w).unwrap());
    let mended = w.entity(id).unwrap().hole.unwrap().hp;
    assert_eq!(order(w, P1, CommandKind::Attack { units: men[..2].to_vec(), target: id }), vec![]);
    until(w, 90 * S, "bare again", |w| hole(w).is_none_or(|e| e.is_hole()));
    let e = hole(w).unwrap();
    assert_eq!((e.id, e.construction), (id, Some(0)));
    assert!(e.hp >= mended, "the hole took nothing of it: {} of {mended}", e.hp);
    assert!(w.entity(man).is_none());
    assert_eq!(e.hole.unwrap().until, w.tick() - 1 + WORKER_TICKS);
    stage.replays();
}

#[test]
fn another_worker_goes_on_where_the_last_one_died() {
    let (mut stage, _, men) = razed(GLA_TECH_LAB, &[Force::new(1, EU_SNIPER, 320, 215)]);
    let w = &mut stage.w;
    back_off(w, &men);
    let squad = all(w, P1, EU_SNIPER);
    until(w, 40 * S, "a worker", |w| worker(w).is_some());
    run(w, 2 * S);
    let (id, man) = (hole(w).unwrap().id, worker(w).unwrap());
    // He needs no order once he sees him.
    let near = CommandKind::Move { units: squad.clone(), target: Vec2::from_int(235, 215) };
    assert_eq!(order(w, P1, near), vec![]);
    until(w, 60 * S, "the worker's death", |w| w.entity(man).is_none());
    let done = w.entity(id).unwrap().construction.expect("not finished yet");
    assert!(done > 0);
    let away = CommandKind::Move { units: squad, target: Vec2::from_int(320, 215) };
    assert_eq!(order(w, P1, away), vec![]);
    run(w, WORKER_TICKS - S);
    assert_eq!((worker(w), w.entity(id).unwrap().construction), (None, Some(done)));
    until(w, 5 * S, "the next", |w| worker(w).is_some());
    run(w, S);
    assert!(w.entity(id).unwrap().construction > Some(done));
    stage.replays();
}

#[test]
fn what_is_taken_down_or_unfinished_leaves_none() {
    let mut stage = stage(
        &[Faction::Gla, Faction::Eu],
        vec![
            Force::new(0, GLA_CC, 60, 330),
            Force::new(0, GLA_STASH, 100, 200),
            Force::new(0, GLA_WORKER, 200, 215),
            Force::new(0, GLA_DEMO_TRAP, 260, 200),
            Force::new(1, EU_CC, 340, 340),
            Force::new(1, EU_ROCKETS, 200, 145).times(6),
        ],
    );
    let w = &mut stage.w;
    let (stash, man, men) = (first(w, P0, GLA_STASH), first(w, P0, GLA_WORKER), all(w, P1, EU_ROCKETS));
    assert_eq!(order(w, P0, CommandKind::Sell { building: stash }), vec![]);
    until(w, 10 * S, "sold", |w| w.entity(stash).is_none());
    assert!(hole(w).is_none());
    let build = CommandKind::Build {
        builder: man,
        def: GLA_STASH,
        pos: Vec2::from_int(200, 200),
        facing: g2_sim::fixed::Angle(0),
    };
    assert_eq!(order(w, P0, build), vec![]);
    let site = first(w, P0, GLA_STASH);
    // They may well have begun by themselves.
    order(w, P1, CommandKind::Attack { units: men, target: site });
    until(w, 30 * S, "the site gone", |w| w.entity(site).is_none());
    assert!(hole(w).is_none());
}

/// Its player can call a rebuilding off, gets nothing for it, and the hole begins anew. No other
/// worker can help.
#[test]
fn a_rebuilding_called_off_pays_nothing() {
    let (mut stage, _, men) = razed(GLA_STASH, &[Force::new(0, GLA_WORKER, 220, 240)]);
    let w = &mut stage.w;
    back_off(w, &men);
    let id = hole(w).unwrap().id;
    let helper = all(w, P0, GLA_WORKER)[0];
    let help = CommandKind::Construct { units: vec![helper], site: id };
    assert_eq!(order(w, P0, CommandKind::CancelConstruction { site: id }), vec![Reject::NoSuchEntity]);
    assert_eq!(order(w, P0, CommandKind::Sell { building: id }), vec![Reject::CannotSell]);
    until(w, 25 * S, "a worker", |w| worker(w).is_some());
    assert_eq!(order(w, P0, help), vec![Reject::NoSuchEntity]);
    let money = w.player(P0).credits;
    assert_eq!(order(w, P0, CommandKind::CancelConstruction { site: id }), vec![]);
    assert!(w.entity(id).unwrap().is_hole() && worker(w).is_none());
    assert_eq!(w.player(P0).credits, money);
}

/// A tunnel's two defenders come with it once.
#[test]
fn a_tunnel_comes_back_without_its_defenders() {
    let (mut stage, _, men) = razed(GLA_TUNNEL, &[]);
    let w = &mut stage.w;
    back_off(w, &men);
    until(w, 60 * S, "standing again", |w| hole(w).is_none());
    let tunnel = first(w, P0, GLA_TUNNEL);
    assert!(w.occupants(tunnel).is_empty());
}

/// Every building of the GLA's but the fakes, the traps, the sneak attack's tunnel and what a bus leaves, and nobody else's.
#[test]
fn which_leave_a_hole() {
    for d in rules().defs.iter().filter(|d| d.is_building()) {
        let not = ["GLA Demo Trap", "GLA Blast Trap", "GLA Sneak Tunnel", "GLA Battle Bus Wreck"];
        let own = d.faction == Some(Faction::Gla) && !not.contains(&d.name) && d.fakes.is_none();
        assert_eq!(d.rebuilt.is_some(), own, "{}", d.name);
    }
}
