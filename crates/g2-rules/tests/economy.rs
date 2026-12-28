//! What makes and takes time in the economy: collectors' trips, factory doors, sales and power.

mod common;

use common::*;
use g2_rules::ids::*;
use g2_sim::mission::Force;
use g2_sim::world::Event;
use g2_sim::{AiLevel, CommandKind, DefId, Faction, Fx, GatherPhase, Order, Vec2, World};

/// A supply center, a pile `far` of Zero Hour's units away and a collector.
fn field(faction: Faction, depot: DefId, collector: DefId, far: i64) -> World {
    let all = vec![Force::new(1, EU_CC, 370, 370), Force::new(0, depot, 100, 200), Force::new(0, collector, 120, 170)];
    let mut map = g2_rules::crater_ridge();
    map.supply_piles = vec![(Vec2::from_int(100 + far / 4, 200), 30_000)];
    stage_on(map, &[faction, Faction::Eu], &[], all).w
}

/// Seconds from one delivery to the next, once they run.
fn trip(faction: Faction, depot: DefId, collector: DefId, far: i64) -> f32 {
    let mut w = field(faction, depot, collector, far);
    let pile = first(&w, None, SUPPLY_PILE);
    let units = all(&w, P0, collector);
    assert_eq!(order(&mut w, P0, CommandKind::Gather { units, pile }), vec![]);
    let mut at = Vec::new();
    while at.len() < 9 {
        w.step();
        at.extend(w.events().iter().filter(|e| matches!(e, Event::Delivered { .. })).map(|_| w.tick()));
    }
    (at[8] - at[2]) as f32 / 6.0 / S as f32
}

/// By a model of its locomotors and docks, to within 2 s. One collector alone, 300 and 600 from
/// its supply center.
#[test]
fn trips_take_as_long_as_in_zero_hour() {
    for (faction, depot, collector, want) in [
        (Faction::Eu, EU_SUPPLY, EU_HARVESTER, [24.0, 28.0]),
        (Faction::Apa, APA_SUPPLY, APA_HARVESTER, [21.0, 36.0]),
        (Faction::Gla, GLA_STASH, GLA_WORKER, [20.0, 44.0]),
    ] {
        let took = [300, 600].map(|far| trip(faction, depot, collector, far));
        assert!(took.iter().zip(want).all(|(t, w)| (t - w).abs() < 1.0), "{faction:?}: {took:?}, not {want:?}");
    }
}

/// Seconds until each of `units`, ordered at once, is out.
fn out(plants: usize, factory: DefId, units: &[DefId]) -> Vec<f32> {
    let mut all = vec![Force::new(1, EU_CC, 370, 370), Force::new(0, EU_CC, 60, 60), Force::new(0, factory, 200, 200)];
    all.extend((0..plants).map(|i| Force::new(0, EU_POWER, 60 + 40 * i as i64, 340)));
    let mut w = stage(&[Faction::Eu; 2], all).w;
    let producer = first(&w, P0, factory);
    for &def in units {
        w.submit(P0, CommandKind::Train { producer, def });
    }
    let mut at = Vec::new();
    while at.len() < units.len() {
        w.step();
        at.extend(w.events().iter().filter(|e| matches!(e, Event::Produced { .. })).map(|_| w.tick() as f32 / 30.0));
    }
    at
}

fn about(got: &[f32], want: &[f32]) {
    assert!(got.len() == want.len() && got.iter().zip(want).all(|(g, w)| (g - w).abs() < 0.3), "{got:?}, not {want:?}");
}

/// A tank waits 3.25 s for the War Factory's door and the next begins after it; the door has closed
/// by then. What is ready while it is open walks right out, and a barracks has none.
#[test]
fn factory_doors_take_their_time() {
    about(&out(1, EU_FACTORY, &[EU_AEGIS; 2]), &[13.25, 26.5]);
    about(&out(1, EU_FACTORY, &[EU_AEGIS, EU_SENTRY]), &[13.25, 26.5]);
    about(&out(1, EU_BARRACKS, &[EU_RANGER; 2]), &[5.0, 10.0]);
}

/// With no power at all everything takes twice as long, even while nothing draws any.
#[test]
fn without_any_power_work_goes_half_as_fast() {
    about(&out(0, EU_BARRACKS, &[EU_RANGER; 2]), &[10.0, 20.0]);
    about(&out(0, GLA_BARRACKS, &[GLA_REBEL; 2]), &[10.0, 20.0]);
}

/// A building being sold pays nothing if it is destroyed before it is down.
#[test]
fn a_building_shot_while_it_is_sold_pays_nothing() {
    let all = vec![
        Force::new(0, EU_CC, 60, 60),
        Force::new(0, EU_POWER, 200, 200),
        Force::new(1, EU_CC, 370, 370),
        Force::new(1, EU_AEGIS, 235, 200).times(8),
    ];
    let mut w = stage(&[Faction::Eu; 2], all).w;
    let plant = first(&w, P0, EU_POWER);
    until(&mut w, 60 * S, "nearly down", |w| w.entity(plant).unwrap().hp < 30_000);
    let credits = w.player(P0).credits;
    order(&mut w, P0, CommandKind::Sell { building: plant });
    until(&mut w, 5 * S, "its end", |w| w.entity(plant).is_none());
    run(&mut w, 8 * S);
    assert_eq!(w.player(P0).credits, credits);
}

/// A field with piles `at` from its supply center, each of one load, and a collector on its way to the first.
fn piles(at: &[i64]) -> World {
    let all =
        vec![Force::new(1, EU_CC, 370, 370), Force::new(0, EU_SUPPLY, 40, 200), Force::new(0, EU_HARVESTER, 60, 170)];
    let mut map = g2_rules::crater_ridge();
    map.supply_piles = at.iter().map(|&x| (Vec2::from_int(40 + x / 4, 200), 600)).collect();
    let mut w = stage_on(map, &[Faction::Eu; 2], &[], all).w;
    let (units, pile) = (all_of(&w), w.nearest_pile(Vec2::from_int(40, 200)).unwrap());
    assert_eq!(order(&mut w, P0, CommandKind::Gather { units, pile }), vec![]);
    w
}

fn all_of(w: &World) -> Vec<g2_sim::EntityId> {
    all(w, P0, EU_HARVESTER)
}

/// What the collectors bring in `secs`, and the last thing the first of them does.
fn brings(w: &mut World, secs: u32) -> (i64, Order) {
    let mut sum = 0;
    for _ in 0..secs * S {
        w.step();
        sum +=
            w.events().iter().map(|e| if let Event::Delivered { credits, .. } = e { *credits } else { 0 }).sum::<i64>();
    }
    (sum, w.entity(all_of(w)[0]).unwrap().order)
}

const WAITS: fn(Order) -> bool = |o| matches!(o, Order::Gather { phase: GatherPhase::Waiting, .. });

/// Its pile used up, a collector goes on to the next within 700 and waits at home if there is none:
/// one farther off it takes only when sent.
#[test]
fn a_collector_looks_for_the_next_pile_nearby_only() {
    let mut w = piles(&[300, 1_000]);
    // Seen or not, it is too far.
    let (sum, order) = brings(&mut w, 60);
    assert_eq!((sum, WAITS(order)), (600, true), "{order:?}");
    let truck = all_of(&w)[0];
    let depot = first(&w, P0, EU_SUPPLY);
    assert!(w.entity(truck).unwrap().pos.distance(w.entity(depot).unwrap().pos) < Fx::from_int(30));
    // Sent there it goes, and comes back to wait.
    let pile = w.nearest_pile(Vec2::from_int(40, 200)).unwrap();
    assert_eq!(common::order(&mut w, P0, CommandKind::Gather { units: vec![truck], pile }), vec![]);
    let (sum, order) = brings(&mut w, 90);
    assert_eq!((sum, WAITS(order)), (600, true), "{order:?}");
}

/// Within 700 it needs no order, once somebody of ours has seen the pile.
#[test]
fn a_collector_goes_on_to_a_pile_we_have_seen() {
    let mut w = piles(&[300, 600]);
    assert_eq!(brings(&mut w, 100).0, 1_200);
}

/// The computer's looks twice as far, and needn't have seen it.
#[test]
fn the_computers_collectors_look_farther() {
    let goes = |far: i64| {
        let all = vec![
            Force::new(0, EU_CC, 370, 370),
            Force::new(1, EU_SUPPLY, 30, 200),
            Force::new(1, EU_HARVESTER, 40, 170),
        ];
        let mut map = g2_rules::crater_ridge();
        map.supply_piles = vec![(Vec2::from_int(30 + far / 4, 200), 600)];
        let mut w = seated(map, &[(Faction::Eu, None), (Faction::Eu, Some(AiLevel::Normal))], all).w;
        run(&mut w, 5 * S);
        let truck = first(&w, P1, EU_HARVESTER);
        matches!(w.entity(truck).unwrap().order, Order::Gather { phase: GatherPhase::ToPile, .. })
    };
    assert_eq!([1_000, 1_350, 1_500].map(goes), [true, true, false]);
}

/// With no supply center left it waits with its load, and takes it to the next one that is built.
#[test]
fn a_loaded_collector_waits_for_a_supply_center() {
    let all = vec![
        Force::new(1, EU_CC, 370, 370),
        Force::new(0, EU_CC, 60, 330),
        Force::new(0, EU_POWER, 100, 340),
        Force::new(0, EU_SUPPLY, 40, 200),
        Force::new(0, EU_DOZER, 60, 260),
        Force::new(0, EU_HARVESTER, 60, 170),
    ];
    let mut map = g2_rules::crater_ridge();
    map.supply_piles = vec![(Vec2::from_int(115, 200), 6_000)];
    let mut w = stage_on(map, &[Faction::Eu; 2], &[], all).w;
    let (truck, depot) = (all_of(&w)[0], first(&w, P0, EU_SUPPLY));
    let pile = w.nearest_pile(Vec2::from_int(40, 200)).unwrap();
    assert_eq!(common::order(&mut w, P0, CommandKind::Gather { units: vec![truck], pile }), vec![]);
    until(&mut w, 60 * S, "a load", |w| w.entity(truck).unwrap().cargo == 600);
    assert_eq!(common::order(&mut w, P0, CommandKind::Sell { building: depot }), vec![]);
    let (sum, order) = brings(&mut w, 30);
    assert_eq!((sum, WAITS(order)), (0, true), "{order:?}");
    let builder = first(&w, P0, EU_DOZER);
    let pos = Vec2::from_int(70, 270);
    let build = CommandKind::Build { builder, def: EU_SUPPLY, pos, facing: g2_sim::Angle(0) };
    assert_eq!(common::order(&mut w, P0, build), vec![]);
    assert!(brings(&mut w, 90).0 > 0);
}

/// Supplies come a box of 75 at a time, one every 1.2 s for the Harvester, which stands there as long again after the
/// last. Called away it keeps what it has, and with the last box of a pile it leaves at once.
#[test]
fn a_collector_loads_box_by_box() {
    let at = |credits| {
        let all = vec![
            Force::new(1, EU_CC, 370, 370),
            Force::new(0, EU_CC, 60, 330),
            Force::new(0, EU_SUPPLY, 40, 200),
            Force::new(0, EU_HARVESTER, 60, 170),
        ];
        let mut map = g2_rules::crater_ridge();
        map.supply_piles = vec![(Vec2::from_int(115, 200), credits)];
        let mut w = stage_on(map, &[Faction::Eu; 2], &[], all).w;
        let truck = all_of(&w)[0];
        let pile = w.nearest_pile(Vec2::from_int(40, 200)).unwrap();
        assert_eq!(common::order(&mut w, P0, CommandKind::Gather { units: vec![truck], pile }), vec![]);
        until(&mut w, 60 * S, "the first box", |w| w.entity(truck).unwrap().cargo > 0);
        (w, truck, pile)
    };
    let loads = |w: &World, truck| {
        matches!(w.entity(truck).unwrap().order, Order::Gather { phase: GatherPhase::Loading { .. }, .. })
    };
    let (mut w, truck, pile) = at(6_000);
    for boxes in 1..=8 {
        assert!(loads(&w, truck));
        assert_eq!(
            (w.entity(truck).unwrap().cargo, w.entity(pile).unwrap().resource),
            (75 * boxes, 6_000 - 75 * boxes)
        );
        run(&mut w, 36);
    }
    assert!(w.entity(truck).unwrap().cargo == 600 && !loads(&w, truck), "off with it");

    let (mut w, truck, _) = at(6_000);
    run(&mut w, 40);
    common::order(&mut w, P0, CommandKind::Stop { units: vec![truck] });
    run(&mut w, 5 * S);
    assert_eq!(w.entity(truck).unwrap().cargo, 150);

    let (mut w, truck, pile) = at(200);
    run(&mut w, 72);
    assert_eq!(w.entity(truck).unwrap().cargo, 200);
    assert!(w.entity(pile).is_none() && !loads(&w, truck));
}

/// A Worker, whose time doesn't come out even in boxes, takes all of it.
#[test]
fn a_worker_loads_as_long_as_he_should() {
    let all = vec![
        Force::new(1, EU_CC, 370, 370),
        Force::new(0, GLA_CC, 60, 330),
        Force::new(0, GLA_STASH, 40, 200),
        Force::new(0, GLA_WORKER, 60, 170),
    ];
    let mut map = g2_rules::crater_ridge();
    map.supply_piles = vec![(Vec2::from_int(115, 200), 6_000)];
    let mut w = stage_on(map, &[Faction::Gla, Faction::Eu], &[], all).w;
    let worker = w.entities().find(|e| e.def == GLA_WORKER).unwrap().id;
    let pile = w.nearest_pile(Vec2::from_int(40, 200)).unwrap();
    assert_eq!(common::order(&mut w, P0, CommandKind::Gather { units: vec![worker], pile }), vec![]);
    let loads =
        |w: &World| matches!(w.entity(worker).unwrap().order, Order::Gather { phase: GatherPhase::Loading { .. }, .. });
    until(&mut w, 60 * S, "his turn", loads);
    let from = w.tick();
    until(&mut w, 10 * S, "off with it", |w| !loads(w));
    assert_eq!(w.entity(worker).unwrap().cargo, 75);
    let whole = w.rules.def(GLA_WORKER).collector().unwrap().load_ticks;
    assert!((w.tick() - from).abs_diff(whole) <= 1, "{} of {whole}", w.tick() - from);
}
