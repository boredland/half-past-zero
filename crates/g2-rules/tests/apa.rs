//! What the APA and its generals have from Zero Hour's China that nothing else here covers.

mod common;

use common::*;
use g2_rules::generals::{CRITICAL_MASS, IRON_TIDE, TEN_THOUSAND};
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
            (0, "APA War Factory", 110, 300),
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
            (0, "APA War Factory", 60, 300),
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
        if black {
            research(&mut w, "Black Napalm");
        }
        let it = the(&w, P0, "APA Air Transport");
        buy_bomb(&mut w, it);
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

/// The slots of `who`'s powers and sciences are theirs to buy from the start.
fn rich(general: GeneralId, forces: &[(u8, &str, i64, i64)]) -> World {
    let mut w = scene(Some(general), forces);
    let rules = Box::leak(Box::new(g2_sim::Rules {
        ranks: &[(0, 30), (0, 0), (0, 0), (0, 0), (0, 0)],
        missions: w.rules.missions,
        ..*rules()
    }));
    let mut setup = rules.missions[0].setup(g2_rules::crater_ridge(), 1, None);
    setup.players[0].general = Some(general);
    w = World::with_mission(&setup, rules, g2_sim::mission::MissionId(0), g2_sim::mission::Difficulty::Normal);
    w
}

fn drop_in(w: &mut World, sciences: &[&str], power: &str, unit: &str) -> Vec<EntityId> {
    for s in sciences {
        let science = w.rules.find_science(s).unwrap_or_else(|| panic!("no {s}"));
        assert_eq!(order(w, P0, CommandKind::BuyScience { science }), vec![]);
    }
    let p = w.player(P0);
    let slot = w.rules.support_powers(p.faction, p.general).iter().position(|p| p.name == power).unwrap() as u8;
    assert_eq!(order(w, P0, CommandKind::Power { slot, at: V(200, 200) }), vec![]);
    let unit = w.rules.own(w.player(P0).general, def(unit));
    until(w, 60 * S, "the first", |w| !all(w, P0, unit).is_empty());
    run(w, 10 * S);
    all(w, P0, unit)
}

/// A general's veterans are veterans however they come: by parachute, and inside a new carrier. The third Infantry
/// Drop brings eight and seven.
#[test]
fn whoever_comes_along_is_trained() {
    let spotter = [(0, "APA Crane", 200, 225)];
    let mut w = rich(IRON_TIDE, &spotter);
    let tanks = drop_in(&mut w, &["Tank Drop 1"], "Tank Drop", "APA Warlord Tank");
    assert!(!tanks.is_empty());
    assert!(tanks.iter().all(|&t| w.rank(w.entity(t).unwrap()) == 1));

    let mut w = rich(TEN_THOUSAND, &spotter);
    let three = ["Infantry Drop 1", "Infantry Drop 2", "Infantry Drop 3"];
    let men = drop_in(&mut w, &three, "Infantry Drop", "APA Red Guard");
    assert_eq!(men.len(), 15);
    assert!(men.iter().all(|&m| w.rank(w.entity(m).unwrap()) == 1));

    let mut w = scene(Some(TEN_THOUSAND), &[(0, "APA War Factory", 60, 330), (0, "APA Power Plant", 110, 330)]);
    let factory = the(&w, P0, "APA War Factory");
    for (name, rider, count) in
        [("APA Troop Carrier", "APA Red Guard", 8), ("APA Listening Post", "APA Tank Hunter", 3)]
    {
        let own = |n| rules().own(Some(TEN_THOUSAND), def(n));
        let it = train(&mut w, factory, own(name));
        let men = w.occupants(it);
        assert_eq!(men.len(), count, "{name}");
        for m in men {
            let e = w.entity(m).unwrap();
            assert_eq!((e.def, w.rank(e)), (own(rider), 1), "{name}");
        }
    }
}

/// Ten Thousand's carrier mends 2% a second of what is beside it, 4% once Subliminal Messaging is there, and has it
/// fire a quarter faster.
#[test]
fn assault_carriers_cheer_those_beside_them() {
    for subliminal in [false, true] {
        let mut w = scene(
            Some(TEN_THOUSAND),
            &[
                (0, "APA Troop Carrier", 200, 200),
                (0, "APA Gatling Tank", 200, 210),
                (0, "APA Tech Lab", 60, 300),
                (0, "APA Power Plant", 110, 300),
                (1, "EU Barracks", 230, 215),
            ],
        );
        if subliminal {
            research(&mut w, "Subliminal Messaging");
        }
        // They are cheered on once a second.
        (0..S).for_each(|_| w.step());
        let d = rules().def(w.entity(the(&w, P0, "APA Troop Carrier")).unwrap().def);
        assert_eq!(d.aura.map(|a| (a.share, a.rate)), Some((2, 125)));
        let (tank, target) = (first(&w, P0, def("APA Gatling Tank")), the(&w, P1, "EU Barracks"));
        attack(&mut w, P0, vec![tank], target);
        let at: Vec<u32> = hits(&mut w, tank, 4 * S).iter().map(|h| h.0).collect();
        // 0.4 s over 1.25, then over 1.5.
        assert_eq!(at[1] - at[0], if subliminal { 8 } else { 9 }, "{at:?}");
    }
}

/// Ten Thousand's Air Transport takes eight soldiers and no vehicle, and only a bunker on top.
#[test]
fn their_transport_takes_eight_men() {
    let mut forces = vec![(0, "APA Air Transport", 200, 200), (0, "APA Dragon Tank", 200, 230)];
    forces.extend((0..9).map(|k| (0, "APA Red Guard", 170 + 6 * k, 215)));
    let mut w = scene(Some(TEN_THOUSAND), &forces);
    let (it, tank) = (the(&w, P0, "APA Air Transport"), the(&w, P0, "APA Dragon Tank"));
    let men = all(&w, P0, rules().own(Some(TEN_THOUSAND), def("APA Red Guard")));
    assert_eq!(
        order(&mut w, P0, CommandKind::Garrison { units: vec![tank], container: it }),
        vec![Reject::CannotGarrison]
    );
    order(&mut w, P0, CommandKind::Garrison { units: men, container: it });
    until(&mut w, 30 * S, "eight inside", |w| w.occupants(it).len() == 8);
    let names: Vec<_> = rules().def(w.entity(it).unwrap().def).abilities.iter().map(|a| a.name).collect();
    assert_eq!(names, ["Battle Bunker", "Napalm Bomb"]);
    let before = w.player(P0).credits;
    assert_eq!(does(&mut w, it, "Battle Bunker", Aim::Here), vec![]);
    assert_eq!(before - w.player(P0).credits, 500);
    run(&mut w, 20 * S);
    assert_eq!(rules().def(w.entity(it).unwrap().def).name, "APA Air Transport (Bunker)");
    assert_eq!(w.occupants(it).len(), 8);
}

/// Their Commando gets $1500 and disables a vehicle from 300 away for 20 s; anybody else's $1000, and 150.
#[test]
fn their_commando_is_better() {
    for (general, stolen, reaches) in [(None, 1_000, false), (Some(TEN_THOUSAND), 1_500, true)] {
        let mut w = scene(
            general,
            &[
                (0, "APA Commando", 200, 200),
                (0, "APA Crane", 255, 215),
                (1, "EU Aegis Tank", 268, 200),
                (1, "EU Supply Center", 200, 255),
            ],
        );
        let (him, depot) = (the(&w, P0, "APA Commando"), the(&w, P1, "EU Supply Center"));
        let tank = the(&w, P1, "EU Aegis Tank");
        let at = w.entity(him).unwrap().pos;
        assert_eq!(does(&mut w, him, "Disable Vehicle", Aim::Unit(tank)), vec![]);
        run(&mut w, 6 * S);
        assert_eq!(w.entity(tank).unwrap().stunned() && w.entity(him).unwrap().pos == at, reaches, "{general:?}");
        if reaches {
            until(&mut w, 21 * S, "its end", |w| !w.entity(tank).unwrap().stunned());
        }
        let before = w.player(P0).credits;
        assert_eq!(does(&mut w, him, "Steal Cash", Aim::Unit(depot)), vec![]);
        until(&mut w, 60 * S, "the money", |w| w.player(P0).credits > before);
        assert_eq!(w.player(P0).credits - before, stolen);
    }
}

/// The three generals' Shadow Tanks stop a vehicle nobody pointed out to them, the APA's own wait to be told.
#[test]
fn generals_shadow_tanks_need_no_telling() {
    for general in [None, Some(IRON_TIDE), Some(TEN_THOUSAND), Some(CRITICAL_MASS)] {
        let mut w = scene(general, &[(0, "APA Shadow Tank", 200, 200), (1, "EU Bulldozer", 235, 200)]);
        let it = the(&w, P1, "EU Bulldozer");
        let stopped = (0..10 * S).any(|_| {
            w.step();
            w.entity(it).unwrap().stunned()
        });
        assert_eq!(stopped, general.is_some(), "{general:?}");
    }
}

/// Tactical Nukes, from the silo: a Fighter's missile hits everybody within 50 for 150 and leaves radiation.
#[test]
fn tactical_nukes_are_small_nukes() {
    let mut w = scene(
        Some(CRITICAL_MASS),
        &[
            (0, "APA Airfield", 120, 200),
            (0, "APA Nuclear Silo", 60, 270),
            (0, "APA Power Plant", 60, 330),
            (0, "APA Power Plant", 110, 330),
            (0, "APA Crane", 260, 225),
            (1, "EU Barracks", 260, 170),
            (1, "EU Aegis Tank", 276, 170),
        ],
    );
    research(&mut w, "Tactical Nukes");
    let at = rules().own(Some(CRITICAL_MASS), def("APA Nuclear Silo"));
    let upgrade = UpgradeId(rules().upgrades.iter().position(|u| u.name == "Tactical Nukes").unwrap() as u16);
    assert!(rules().def(at).researches.contains(&upgrade));
    let (field, target, tank) = (the(&w, P0, "APA Airfield"), the(&w, P1, "EU Barracks"), the(&w, P1, "EU Aegis Tank"));
    let whole = hp(&w, tank);
    let plane = train(&mut w, field, rules().own(Some(CRITICAL_MASS), def("APA Fighter")));
    attack(&mut w, P0, vec![plane], target);
    until(&mut w, 60 * S, "the glow", |w| !radiation(w).is_empty());
    let c = radiation(&w)[0];
    assert_eq!((c.radius, c.damage, c.until - c.from), (Fx::from_ratio(25, 2), 15 * HP_SCALE, 30 * S));
    run(&mut w, 2);
    assert!(hp(&w, tank) < whole - 50, "{} of {whole}", hp(&w, tank));
}

/// A Tank Hunter sticks TNT to a tank, which takes it along, and runs; 10 s later it does 500 to that and 150 to
/// whoever is near, their own side too.
#[test]
fn tnt_rides_along() {
    let mut w =
        scene(None, &[(0, "APA Tank Hunter", 200, 200), (1, "EU Bulldozer", 206, 200), (0, "APA Crane", 206, 238)]);
    let (him, theirs) = (the(&w, P0, "APA Tank Hunter"), the(&w, P1, "EU Bulldozer"));
    let ours = the(&w, P0, "APA Crane");
    order(&mut w, P0, CommandKind::Hold { units: vec![him] });
    assert_eq!(does(&mut w, him, "TNT", Aim::Unit(theirs)), vec![]);
    let set = until(&mut w, 10 * S, "the charge", |w| w.blasts().iter().any(|b| b.on == Some(theirs)));
    assert!(set < 3 * S);
    let b = w.blasts()[0];
    assert_eq!((b.lands - w.tick()).div_ceil(S), 10);
    assert_eq!((b.blast.damage, b.blast.outer.map(|o| o.damage)), (500 * HP_SCALE, Some(150 * HP_SCALE)));
    assert_eq!(does(&mut w, him, "TNT", Aim::Unit(theirs)), vec![Reject::AbilityNotReady]);
    let from = w.entity(him).unwrap().pos;
    w.submit(P1, CommandKind::Move { units: vec![theirs], target: V(206, 230) });
    run(&mut w, 9 * S);
    assert!(w.entity(him).unwrap().pos.distance(from) > Fx::from_int(20), "he runs");
    let hp = |w: &World, e| w.entity(e).map(|e| e.hp);
    let whole = hp(&w, ours);
    assert!(hp(&w, theirs).is_some());
    until(&mut w, 3 * S, "the blast", |w| w.blasts().is_empty());
    run(&mut w, 1);
    assert!(hp(&w, theirs).is_none(), "500 is more than it has");
    assert!(hp(&w, ours) < whole, "nor does it spare his own side");
}

/// A Saboteur at work in the open packs up before they leave, 2.6 to 7.7 s; told to while still unpacking, they go
/// at once.
#[test]
fn a_saboteur_packs_up_first() {
    for (works, least, most) in [(12 * S, 5 * S / 2, 8 * S), (3 * S, 0, S)] {
        let mut w = scene(None, &[(0, "APA Saboteur", 200, 200)]);
        let him = the(&w, P0, "APA Saboteur");
        assert_eq!(does(&mut w, him, "Hack for Cash", Aim::Here), vec![]);
        run(&mut w, works);
        let at = w.entity(him).unwrap().pos;
        order(&mut w, P0, CommandKind::Move { units: vec![him], target: V(230, 200) });
        let earned = w.player(P0).credits;
        let took = until(&mut w, 20 * S, "their leaving", |w| w.entity(him).unwrap().pos != at);
        assert!((least..=most).contains(&took), "{took} ticks");
        assert_eq!(w.player(P0).credits, earned, "nothing more meanwhile");
    }
}

/// The Pulse Bomb stops its owner's buildings and vehicles as it does the enemy's, and brings down their aircraft.
#[test]
fn a_pulse_takes_no_sides() {
    let mut w = rich(
        IRON_TIDE,
        &[
            (0, "APA Barracks", 200, 225),
            (0, "APA Gatling Tank", 190, 200),
            (0, "APA Air Transport", 215, 200),
            (1, "EU Barracks", 200, 170),
        ],
    );
    let science = w.rules.find_science("Pulse Bomb").unwrap();
    assert_eq!(order(&mut w, P0, CommandKind::BuyScience { science }), vec![]);
    let p = w.player(P0);
    let slot = w.rules.support_powers(p.faction, p.general).iter().position(|p| p.name == "Pulse Bomb").unwrap() as u8;
    assert_eq!(order(&mut w, P0, CommandKind::Power { slot, at: V(200, 200) }), vec![]);
    let things = [the(&w, P0, "APA Barracks"), the(&w, P0, "APA Gatling Tank"), the(&w, P1, "EU Barracks")];
    until(&mut w, 60 * S, "the pulse", |w| things.iter().all(|&t| w.entity(t).unwrap().stunned()));
    run(&mut w, 2);
    assert!(all(&w, P0, rules().own(Some(IRON_TIDE), def("APA Air Transport"))).is_empty());
}

/// A Saboteur's computer gets into what can be captured: no turret, bunker, tower or Network Center.
#[test]
fn some_buildings_cant_be_shut_down() {
    for (name, open) in [
        ("EU Power Plant", true),
        ("EU Tech Lab", true),
        ("GLA Scud Storm", true),
        ("EU Rocket Turret", false),
        ("EU Cannon Turret", false),
        ("APA Bunker", false),
        ("APA Feed Tower", false),
        ("APA Network Center", false),
    ] {
        let mut w = scene(None, &[(0, "APA Saboteur", 200, 200), (1, name, 230, 200)]);
        let (him, it) = (the(&w, P0, "APA Saboteur"), the(&w, P1, name));
        let want = if open { vec![] } else { vec![Reject::InvalidTarget] };
        assert_eq!(does(&mut w, him, "Disable Building", Aim::Unit(it)), want, "{name}");
    }
}

fn buy_bomb(w: &mut World, it: EntityId) {
    assert_eq!(does(w, it, "Napalm Bomb", Aim::Here), vec![]);
    run(w, 20 * S);
    assert!(w.entity(it).unwrap().fitted);
}

/// Each Air Transport's bomb is paid for by itself, $800 and 20 s, and stays when a gun is added.
#[test]
fn every_transport_buys_its_own_bomb() {
    let mut w = scene(None, &[(0, "APA Air Transport", 200, 200), (0, "APA Air Transport", 200, 260)]);
    let both = all(&w, P0, def("APA Air Transport"));
    let here = Aim::Point(V(200, 200));
    assert_eq!(does(&mut w, both[0], "Napalm Bomb", here), vec![Reject::InvalidTarget], "there is none yet");
    let before = w.player(P0).credits;
    buy_bomb(&mut w, both[0]);
    assert_eq!(before - w.player(P0).credits, 800);
    assert!(!w.entity(both[1]).unwrap().fitted);
    assert_eq!(does(&mut w, both[0], "Gatling Gun", Aim::Here), vec![]);
    run(&mut w, 21 * S);
    assert_eq!(rules().def(w.entity(both[0]).unwrap().def).name, "APA Air Transport (Gatling)");
    assert_eq!(does(&mut w, both[0], "Napalm Bomb", here), vec![]);
    until(&mut w, 20 * S, "the fire", |w| !w.clouds().is_empty());
    assert_eq!(does(&mut w, both[1], "Napalm Bomb", here), vec![Reject::InvalidTarget]);
}

/// Chain Guns are worked on where the Gatling Tanks are made.
#[test]
fn chain_guns_come_from_the_war_factory() {
    let chain = UpgradeId(rules().upgrades.iter().position(|u| u.name == "Chain Guns").unwrap() as u16);
    let apa = rules().defs.iter().filter(|d| d.faction == Some(Faction::Apa) && d.researches.contains(&chain));
    let at: Vec<_> = apa.map(|d| d.name).collect();
    assert!(!at.is_empty() && at.iter().all(|n| *n == "APA War Factory"), "{at:?}");
}

/// A computer player with money to spare buys it as well.
#[test]
fn the_computer_buys_the_bomb() {
    let forces = vec![
        Force::new(1, def("APA Command Center"), 30, 370),
        Force::new(1, def("APA Air Transport"), 80, 340),
        Force::new(0, def("EU Command Center"), 370, 30),
    ];
    let sides = [(Faction::Eu, None), (Faction::Apa, Some(g2_sim::AiLevel::Normal))];
    let mut w = seated(g2_rules::crater_ridge(), &sides, forces).w;
    until(&mut w, 120 * S, "the bomb", |w| {
        w.entities().any(|e| e.fitted && rules().def(e.def).name.starts_with("APA Air Transport"))
    });
}

/// Subliminal Messaging is for who has speakers: a computer's Troop Carriers without any are no reason to buy it.
#[test]
fn the_computer_pays_for_no_speakers_it_hasnt_got() {
    let subliminal = UpgradeId(rules().upgrades.iter().position(|u| u.name == "Subliminal Messaging").unwrap() as u16);
    let asked = |name: &'static str| {
        let forces = vec![
            Force::new(1, def("APA Command Center"), 30, 370),
            Force::new(1, def("APA Power Plant"), 70, 370),
            Force::new(1, def("APA Tech Lab"), 30, 320),
            Force::new(1, def(name), 80, 330).times(3),
            Force::new(0, def("EU Command Center"), 370, 30),
        ];
        let sides = [(Faction::Eu, None), (Faction::Apa, Some(g2_sim::AiLevel::Normal))];
        let mut w = seated(g2_rules::crater_ridge(), &sides, forces).w;
        (0..240 * S).any(|_| {
            w.step();
            w.researched_or_queued(P1, subliminal)
        })
    };
    assert!(asked("APA Heavy Tank (Speaker)"));
    assert!(!asked("APA Troop Carrier"));
}
