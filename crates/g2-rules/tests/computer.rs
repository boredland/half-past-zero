//! What the computer does in a skirmish beside its waves: its points, its powers, empty vehicles, the hurt, what its
//! big vehicles are fitted with and what a squad goes for first.

mod common;

use common::*;
use g2_rules::ids::*;
use g2_rules::{crater_ridge, rules};
use g2_sim::command::Aim;
use g2_sim::defs::{Cause, GeneralId, Prey, Squad, Task, Timing, Waves};
use g2_sim::mission::Force;
use g2_sim::world::Event;
use g2_sim::{AiLevel, CommandKind, DefId, EntityId, Faction, Fx, MatchSetup, Order, PlayerSetup, Rules, Vec2, World};

/// P0 and the computer's P1 on `level`, with `forces` only, but playing on as in a skirmish.
fn against(sides: [Faction; 2], level: AiLevel, forces: Vec<Force>) -> World {
    let mut w = seated(crater_ridge(), &[(sides[0], None), (sides[1], Some(level))], forces).w;
    w.as_in_a_skirmish(level);
    w
}

/// The same by rules of the test's own.
fn by(rules: &'static Rules, sides: [Faction; 2], forces: Vec<Force>) -> World {
    let s = seated(crater_ridge(), &[(sides[0], None), (sides[1], Some(AiLevel::Hard))], forces);
    let rules: &'static Rules = Box::leak(Box::new(Rules { missions: s.rules.missions, ..*rules }));
    let mut w =
        World::with_mission(&s.setup, rules, g2_sim::mission::MissionId(0), g2_sim::mission::Difficulty::Normal);
    w.as_in_a_skirmish(AiLevel::Hard);
    w
}

/// Rules by which Hard's `faction` has only this one squad, which leaves at once.
fn only(faction: Faction, squad: Squad) -> &'static Rules {
    let timing = Timing { trains: &[0], leaves: &[0], strict: true, tech: 0, weapon: 0 };
    let waves = Waves {
        faction,
        generals: &[],
        every: &[S],
        expansion: 0,
        expands: 3_600 * S,
        income: 100,
        extra: 0,
        gifts: &[],
        pays: &[],
        loads: false,
        squads: Box::leak(Box::new([squad])),
    };
    let waves: &'static [Waves] = Box::leak(Box::new([waves]));
    Box::leak(Box::new(Rules { waves: [rules().waves[0], (timing, waves)], ..*rules() }))
}

fn squad(units: &'static [(DefId, u32, u32)], prey: Prey) -> Squad {
    Squad {
        cause: Cause::Wave(0),
        task: Task::Attack,
        side: None,
        wait: 0,
        refills: false,
        prey,
        fitted: None,
        builds: &[],
        sallies: false,
        units,
    }
}

fn hp(w: &World, id: EntityId) -> i32 {
    w.entity(id).map_or(0, |e| e.hp)
}

/// An Agent shoots the crew of its tank, far from its base; somebody is trained who walks there and drives on with it.
/// src: "Alert Unmanned" teams in SkirmishScripts.scb.
#[test]
fn the_computer_mans_an_empty_vehicle() {
    for level in [AiLevel::Normal, AiLevel::Hard] {
        let forces = vec![
            Force::new(0, GLA_CC, 80, 80),
            Force::new(0, GLA_AGENT, 200, 200),
            Force::new(1, EU_CC, 320, 320),
            Force::new(1, EU_BARRACKS, 320, 280),
            Force::new(1, EU_FOX, 230, 200),
        ];
        let mut w = against([Faction::Gla, Faction::Eu], level, forces);
        let (agent, car) = (first(&w, P0, GLA_AGENT), first(&w, P1, EU_FOX));
        let slot = rules().def(GLA_AGENT).abilities.iter().position(|a| a.name == "Kill Vehicle Crew").unwrap() as u8;
        order(&mut w, P0, CommandKind::Ability { units: vec![agent], slot, aim: Aim::Unit(car) });
        until(&mut w, 60 * S, "an empty car", |w| w.crewless(car));
        until(&mut w, 180 * S, "somebody in it", |w| w.entity(car).is_some_and(|c| c.owner == Some(P1)));
    }
}

/// In a skirmish points go on what is on one of a side's two lists, and on nothing else; which it is changes
/// from match to match.
/// src: `SkillSet1` and `SkillSet2` of each side in Default/AIData.ini.
#[test]
fn points_are_spent_by_a_list() {
    // Everybody is a five star general with points to spare from the start.
    let ranks = &[(0, 20), (0, 0), (0, 0), (0, 0), (0, 0)];
    let r: &'static Rules = Box::leak(Box::new(Rules { ranks, ..*rules() }));
    let generals = r.generals.iter().enumerate().map(|(i, g)| (g.faction, Some(GeneralId(i as u16))));
    for (faction, general) in Faction::ALL.into_iter().map(|f| (f, None)).chain(generals) {
        let lists = r.studies_of(faction, general);
        assert!(!lists.is_empty(), "{faction:?} {general:?}");
        let mut met = vec![false; lists.len()];
        for seed in 0..12 {
            let seat = |ai, general| PlayerSetup {
                faction,
                starting_credits: 10_000,
                ai,
                general,
                team: 0,
                start: None,
                colour: None,
            };
            let players = vec![seat(None, None), seat(Some(AiLevel::Easy), general)];
            let setup = MatchSetup { map: crater_ridge(), seed, players, options: Default::default() };
            let mut w = World::new(&setup, r);
            run(&mut w, 15 * S);
            let has = &w.player(P1).sciences;
            // Nothing comes out of the water on a dry map.
            let like = lists.iter().position(|l| {
                let dry = |s: &&_| r.science(**s).name != "Torpedo Run";
                l.iter().filter(dry).all(|s| has.contains(s)) && has.iter().all(|s| l.contains(s))
            });
            let like = like.unwrap_or_else(|| {
                let names: Vec<_> = has.iter().map(|&s| r.science(s).name).collect();
                panic!("{faction:?} {general:?}: {names:?}")
            });
            met[like] = true;
        }
        // Some have the same on both, in another order.
        let same = lists.iter().any(|l| l != &lists[0] && l.iter().all(|s| lists[0].contains(s)));
        assert!(same || met.iter().all(|&m| m), "{faction:?} {general:?}: {met:?}");
    }
}

/// Hard keeps a strike for the second its squads leave, every thirty; Normal uses it when it is ready.
/// src: the "Launch" scripts of SkirmishScripts.scb, which ask for `_LAUNCH_ATTACK` on Hard.
#[test]
fn hard_strikes_when_its_squads_leave() {
    let ranks = &[(0, 20), (0, 0), (0, 0), (0, 0), (0, 0)];
    // A first list of nothing but that strike, and no units.
    let strike = rules()
        .sciences
        .iter()
        .position(|s| s.name == "Artillery Barrage 1")
        .map(|i| g2_sim::defs::ScienceId(i as u16));
    let list: &'static [_] = Box::leak(Box::new([strike.unwrap()]));
    let studies = g2_sim::defs::Studies { faction: Faction::Apa, generals: &[], lists: Box::leak(Box::new([list])) };
    let base = only(Faction::Apa, squad(&[(APA_RED_GUARD, 1, 1)], Prey::Dear));
    let studies: &'static [_] = Box::leak(Box::new([studies]));
    let every = &[30 * S];
    let waves: &'static [Waves] = Box::leak(Box::new([Waves { every, ..base.waves[1].1[0] }]));
    for hard in [true, false] {
        let timing = base.waves[1].0;
        let level = if hard { AiLevel::Hard } else { AiLevel::Normal };
        // Its men see where to.
        let forces = vec![
            Force::new(0, GLA_CC, 80, 80),
            Force::new(0, GLA_FACTORY, 130, 80),
            Force::new(1, APA_CC, 320, 320),
            Force::new(1, APA_LISTENING_POST, 110, 130),
        ];
        let s = seated(crater_ridge(), &[(Faction::Gla, None), (Faction::Apa, Some(level))], forces);
        let missions = s.rules.missions;
        let r: &'static Rules =
            Box::leak(Box::new(Rules { ranks, studies, waves: [(timing, waves); 2], missions, ..*base }));
        let (id, normal) = (g2_sim::mission::MissionId(0), g2_sim::mission::Difficulty::Normal);
        let mut w = World::with_mission(&s.setup, r, id, normal);
        w.as_in_a_skirmish(level);
        let mut at = Vec::new();
        while w.tick() < 900 * S {
            w.step();
            let used = w.events().iter().any(|e| matches!(e, Event::PowerUsed { player: P1, .. }));
            at.extend(used.then(|| w.tick() % (30 * S)));
        }
        let waits = |t: &u32| *t <= 2 * S;
        assert!(!at.is_empty(), "{level:?} never used it");
        if hard {
            assert!(at.iter().all(waits), "{at:?}");
        } else {
            assert!(!at.iter().all(waits), "{at:?}");
        }
    }
}

/// The EU's hurt men go to the barracks they stand by; those of the others stay where they are.
/// src: `AutoFindHealingUpdate`, which only the USA's infantry has.
#[test]
fn hurt_men_of_the_computers_eu_go_to_the_barracks() {
    for (side, barracks, man, heals) in
        [(Faction::Eu, EU_BARRACKS, EU_RANGER, true), (Faction::Apa, APA_BARRACKS, APA_RED_GUARD, false)]
    {
        let cc = rules().command_center(side);
        let forces = vec![
            Force::new(0, GLA_CC, 80, 80),
            Force::new(0, GLA_REBEL, 280, 210),
            Force::new(1, cc, 320, 320),
            Force::new(1, barracks, 320, 270),
            Force::new(1, man, 280, 240),
        ];
        let mut w = against([Faction::Gla, side], AiLevel::Easy, forces);
        let (rebel, man) = (first(&w, P0, GLA_REBEL), first(&w, P1, man));
        let full = w.max_hp(w.entity(man).unwrap());
        order(&mut w, P0, CommandKind::Attack { units: vec![rebel], target: man });
        until(&mut w, 60 * S, "a wound", |w| hp(w, man) < full * 3 / 4);
        // It shoots back, or the rebel gives up.
        order(&mut w, P0, CommandKind::Move { units: vec![rebel], target: Vec2::from_int(90, 90) });
        let mut whole = false;
        for _ in 0..90 * S {
            w.step();
            whole |= hp(&w, man) == full;
        }
        assert_eq!(whole, heals, "{side:?}");
    }
}

/// Half of the big tanks get a gatling gun against many soldiers, half a speaker against many tanks, and none
/// gets anything against few.
/// src: "China CT - Overlords Build Gattlings" and "Build Prop" in SkirmishScripts.scb.
#[test]
fn big_tanks_are_fitted_against_what_the_enemy_has() {
    for (enemy, n, gatlings, speakers) in
        [(GLA_REBEL, 30, 2, 0), (GLA_SCORPION, 20, 0, 2), (GLA_REBEL, 5, 0, 0), (GLA_SCORPION, 5, 0, 0)]
    {
        let forces = vec![
            Force::new(0, GLA_CC, 80, 80),
            Force::new(0, enemy, 120, 120).times(n),
            Force::new(1, APA_CC, 320, 320),
            Force::new(1, APA_HEAVY_TANK, 300, 260).times(4),
        ];
        let mut w = against([Faction::Gla, Faction::Apa], AiLevel::Normal, forces);
        run(&mut w, 60 * S);
        let have = |def| all(&w, P1, def).len();
        assert_eq!(
            (have(APA_HEAVY_TANK_GATLING), have(APA_HEAVY_TANK_SPEAKER)),
            (gatlings, speakers),
            "{n} of {enemy:?}"
        );
    }
}

/// The side's own flying transports that guard always get the gatling gun.
/// src: "China Helix Guard Upgrade" in SkirmishScripts.scb.
#[test]
fn a_transport_gets_what_its_squad_is_to_have() {
    for (fitted, into) in
        [(APA_TRANSPORT_GATLING, APA_TRANSPORT_GATLING), (APA_TRANSPORT_SPEAKER, APA_TRANSPORT_SPEAKER)]
    {
        let guards = Squad { task: Task::Guard, fitted: Some(fitted), ..squad(&[(APA_TRANSPORT, 2, 2)], Prey::Dear) };
        let forces = vec![
            Force::new(0, GLA_CC, 80, 80),
            Force::new(1, APA_CC, 320, 320),
            Force::new(1, APA_FACTORY, 260, 320),
            Force::new(1, APA_AIRFIELD, 320, 260),
            Force::new(1, APA_TRANSPORT, 300, 240).times(2),
        ];
        let mut w = by(only(Faction::Apa, guards), [Faction::Gla, Faction::Apa], forces);
        until(&mut w, 120 * S, "both fitted", |w| all(w, P1, into).len() == 2);
    }
}

/// One that attacks has a bomb bought for it, flies over what it is after and drops it there.
/// src: "China Behavior: Helix Attack" in SkirmishScripts.scb (`TEAM_HUNT_WITH_COMMAND_BUTTON`).
#[test]
fn an_attacking_transport_drops_its_bomb() {
    let one: &'static [(DefId, u32, u32)] = &[(APA_TRANSPORT, 1, 1)];
    let r = only(Faction::Apa, squad(one, Prey::Power));
    let forces = vec![
        Force::new(0, EU_CC, 80, 80),
        Force::new(0, EU_POWER, 150, 150),
        Force::new(1, APA_CC, 320, 320),
        Force::new(1, APA_FACTORY, 260, 320),
        Force::new(1, APA_AIRFIELD, 320, 260),
        Force::new(1, APA_TRANSPORT, 300, 240),
    ];
    let mut w = by(r, [Faction::Eu, Faction::Apa], forces);
    // It has bought its bomb by the time the plant has fallen to its guns, and drops it on what is next.
    until(&mut w, 180 * S, "the bomb", |w| {
        let theirs: Vec<_> = w.entities().filter(|e| e.owner == Some(P0)).map(|e| e.pos).collect();
        let hits = |at: Vec2| theirs.iter().any(|p| p.distance(at) < Fx::from_int(15));
        w.blasts().iter().any(|b| b.owner == P1 && b.blast.cloud.is_some() && hits(b.at))
    });
}

/// A squad sent for the power goes past the rest to the plant, one sent for the supplies to the supply center; one
/// sent for what is dear does neither.
/// src: "USA Power Priority", "USA Supply Lines Priority" and "USA Tank Priority" in SkirmishScripts.scb.
#[test]
fn a_squad_goes_for_its_prey_first() {
    for (prey, first_hit) in [(Prey::Power, EU_POWER), (Prey::Supply, EU_SUPPLY), (Prey::Dear, EU_TECH_LAB)] {
        let forces = vec![
            Force::new(0, EU_CC, 80, 80),
            Force::new(0, EU_POWER, 40, 240),
            Force::new(0, EU_SUPPLY, 240, 40),
            Force::new(0, EU_TECH_LAB, 125, 125),
            Force::new(1, GLA_CC, 320, 320),
            Force::new(1, GLA_FACTORY, 270, 320),
            Force::new(1, GLA_SCORPION, 280, 280).times(3),
        ];
        let mut w = by(only(Faction::Gla, squad(&[(GLA_SCORPION, 3, 3)], prey)), [Faction::Eu, Faction::Gla], forces);
        let mut hurt = None;
        until(&mut w, 180 * S, "a hit", |w| {
            hurt = w.entities().find(|e| e.owner == Some(P0) && e.hp < w.max_hp(e)).map(|e| e.def);
            hurt.is_some()
        });
        assert_eq!(hurt, Some(first_hit), "{prey:?}");
    }
}

/// One Commando goes round to the enemy's base by himself and blows something up there, and leaves alone what he
/// passes. Nobody else trains him.
/// src: the "Burton" teams of waves 4 and 5 in SkirmishScripts.scb.
#[test]
fn a_hero_goes_alone() {
    let one: &'static [(DefId, u32, u32)] = &[(EU_COMMANDO, 1, 1)];
    let forces = vec![
        Force::new(0, GLA_CC, 80, 80),
        Force::new(0, GLA_STASH, 110, 60),
        Force::new(0, GLA_BARRACKS, 60, 110),
        Force::new(1, EU_CC, 320, 320),
        Force::new(1, EU_BARRACKS, 320, 270),
        Force::new(1, EU_TECH_LAB, 270, 320),
        Force::new(1, EU_POWER, 350, 350).times(2),
    ];
    let mut w = by(only(Faction::Eu, squad(one, Prey::Dear)), [Faction::Gla, Faction::Eu], forces);
    let mut most = 0;
    until(&mut w, 400 * S, "a charge at the enemy's", |w| {
        most = most.max(all(w, P1, EU_COMMANDO).len());
        w.entities().any(|e| e.owner == Some(P0) && e.hp > 0 && e.hp < w.max_hp(e) / 2)
            || w.entities().filter(|e| e.owner == Some(P0)).count() < 3
    });
    assert_eq!(most, 1);
}

/// Where a Rebel gets to, a Worker builds a tunnel between the bases and one at the enemy's, and traps in between.
/// src: "Build TN in CZ", "Build TN at Enemy Base" and "Demo Trap In CZ" in SkirmishScripts.scb.
#[test]
fn tunnels_and_traps_follow_a_rebel() {
    let one: &'static [(DefId, u32, u32)] = &[(GLA_REBEL, 1, 1)];
    for builds in [&[][..], &[GLA_TUNNEL, GLA_DEMO_TRAP]] {
        let forces = vec![
            Force::new(0, EU_CC, 80, 80),
            Force::new(1, GLA_CC, 320, 320),
            Force::new(1, GLA_BARRACKS, 320, 270),
            Force::new(1, GLA_FACTORY, 270, 320),
            Force::new(1, GLA_WORKER, 290, 290).times(3),
        ];
        let band = Squad { builds, ..squad(one, Prey::Dear) };
        let mut w = by(only(Faction::Gla, band), [Faction::Eu, Faction::Gla], forces);
        let (mut between, mut theirs, mut traps) = (false, false, false);
        for _ in 0..300 * S {
            w.step();
            let (ours, others) = (w.map.spawns[1], w.map.spawns[0]);
            let away = |p: Vec2| p.distance(ours) > Fx::from_int(90);
            let own = |d| w.entities().filter(move |e| e.owner == Some(P1) && e.def == d);
            let near = |p: Vec2| p.distance(others) < Fx::from_int(100);
            between |= own(GLA_TUNNEL).any(|e| away(e.pos) && !near(e.pos));
            theirs |= own(GLA_TUNNEL).any(|e| near(e.pos));
            traps |= own(GLA_DEMO_TRAP).any(|e| away(e.pos));
        }
        assert_eq!(
            (between, theirs, traps),
            if builds.is_empty() { (false, false, false) } else { (true, true, true) }
        );
    }
}

/// Guards go out between the bases once there is artillery of the enemy's, and stay there when it is gone. Others
/// keep to the base.
/// src: "Guard CZ from Artillery" in SkirmishScripts.scb.
#[test]
fn guards_go_out_to_artillery() {
    let two: &'static [(DefId, u32, u32)] = &[(EU_LONGBOW, 2, 2)];
    for (sallies, gun, goes) in
        [(true, GLA_ARTILLERY, true), (true, GLA_SCORPION, false), (false, GLA_ARTILLERY, false)]
    {
        let guards = Squad { task: Task::Guard, sallies, ..squad(two, Prey::Dear) };
        let forces = vec![
            Force::new(0, GLA_CC, 80, 80),
            Force::new(0, gun, 180, 180),
            Force::new(1, EU_CC, 320, 320),
            // Without an income it would throw in all it has.
            Force::new(1, EU_DROP_ZONE, 350, 340),
            // It begins no squad it can't train.
            Force::new(1, EU_AIRFIELD, 280, 340),
            Force::new(1, EU_POWER, 360, 300).times(2),
            Force::new(1, EU_LONGBOW, 320, 280).times(2),
        ];
        let mut w = by(only(Faction::Eu, guards), [Faction::Gla, Faction::Eu], forces);
        run(&mut w, 90 * S);
        let bows = all(&w, P1, EU_LONGBOW);
        assert!(!bows.is_empty(), "{gun:?}");
        let out = bows.iter().all(|&b| w.map.contested(w.entity(b).unwrap().pos));
        assert_eq!(out, goes, "{gun:?} {sallies}");
    }
}

/// The ground between the bases is what the map's author drew, else what is a third of the way from any start.
#[test]
fn the_ground_between_the_bases() {
    let at = Vec2::from_int;
    let mut map = crater_ridge();
    assert!(map.contested(at(200, 200)) && map.contested(at(300, 60)));
    assert!(!map.contested(at(130, 130)) && !map.contested(at(300, 300)));
    // A hook.
    map.zone = [(0, 0), (100, 0), (100, 20), (20, 20), (20, 100), (0, 100)].map(|(x, y)| at(x, y)).to_vec();
    assert!(map.contested(at(90, 10)) && map.contested(at(10, 90)));
    assert!(!map.contested(at(90, 90)) && !map.contested(at(200, 200)));
}

/// One without a command center puts the new one up in its base, wherever the first of its units has got to.
#[test]
fn a_new_command_center_goes_up_in_the_base() {
    for level in [AiLevel::Easy, AiLevel::Normal, AiLevel::Hard] {
        let forces = vec![
            Force::new(0, GLA_CC, 80, 80),
            Force::new(1, EU_RANGER, 60, 340),
            Force::new(1, EU_SUPPLY, 320, 320),
            Force::new(1, EU_BARRACKS, 320, 270),
            Force::new(1, EU_FACTORY, 270, 320),
            Force::new(1, EU_POWER, 350, 350).times(2),
            Force::new(1, EU_DOZER, 300, 300),
        ];
        let mut w = against([Faction::Gla, Faction::Eu], level, forces);
        until(&mut w, 120 * S, "a command center", |w| !all(w, P1, EU_CC).is_empty());
        let at = w.entity(first(&w, P1, EU_CC)).unwrap().pos;
        assert!(at.distance(Vec2::from_int(320, 320)) < Fx::from_int(120), "{level:?}: {at:?}");
    }
}

/// Hackers stay at home and hack for money, however well the computer knows what there is to switch off.
/// src: "China Behavior - Hack Idle" in SkirmishScripts.scb.
#[test]
fn hackers_only_bring_in_money() {
    for level in [AiLevel::Normal, AiLevel::Hard] {
        let forces = vec![
            Force::new(0, GLA_CC, 80, 80),
            Force::new(0, GLA_FACTORY, 130, 80),
            Force::new(1, APA_CC, 320, 320),
            Force::new(1, APA_LISTENING_POST, 110, 130),
            Force::new(1, APA_SABOTEUR, 320, 280).times(2),
        ];
        let mut w = against([Faction::Gla, Faction::Apa], level, forces);
        let (hackers, home) = (all(&w, P1, APA_SABOTEUR), Vec2::from_int(320, 320));
        for _ in 0..60 * S {
            w.step();
            for &h in &hackers {
                let e = w.entity(h).unwrap();
                assert!(!matches!(e.order, Order::Cast { aim: Aim::Unit(_), .. }), "{level:?}: {:?}", e.order);
                assert!(e.pos.distance(home) < Fx::from_int(80), "{level:?}");
            }
        }
    }
}

/// Every opponent is given its side's money as a skirmish begins, on any level, a person nothing; the GLA on Hard only
/// its share of it.
/// src: "USA Give AI money to cover bug", "China ..." and "GLA ..." in SkirmishScripts.scb.
#[test]
fn a_skirmish_begins_with_money() {
    let given = |faction, level, foe| {
        let mut setup = skirmish([foe, faction], 10_000);
        setup.players[1].ai = Some(level);
        let mut w = World::new(&setup, rules());
        run(&mut w, 2 * S);
        assert_eq!(w.stats(P0).given, 0);
        w.stats(P1).given
    };
    for level in [AiLevel::Easy, AiLevel::Normal, AiLevel::Hard] {
        assert_eq!(given(Faction::Eu, level, Faction::Apa), 2_200);
        assert_eq!(given(Faction::Apa, level, Faction::Eu), 1_600);
        assert_eq!(given(Faction::Gla, level, Faction::Gla), 200);
    }
    assert!(given(Faction::Gla, AiLevel::Hard, Faction::Eu) < 200);
}

/// What the computer's P1 researches within ten seconds, before any Harvester is back, with `forces` and `credits` in hand.
fn bought(faction: Faction, level: AiLevel, credits: i64, forces: Vec<Force>) -> Vec<&'static str> {
    let mut s = seated(crater_ridge(), &[(Faction::Apa, None), (faction, Some(level))], forces);
    s.setup.players[1].starting_credits = credits;
    // Nothing is given to it on top: not at the start, nor for the next building or supply center.
    let waves = s.rules.waves.map(|(timing, waves)| {
        let none = waves.iter().map(|w| Waves { pays: &[], expansion: 0, ..*w }).collect::<Vec<_>>();
        (timing, &*none.leak())
    });
    let rules: &'static Rules = Box::leak(Box::new(Rules { start: &[], waves, ..*s.rules }));
    let mut w =
        World::with_mission(&s.setup, rules, g2_sim::mission::MissionId(0), g2_sim::mission::Difficulty::Normal);
    w.as_in_a_skirmish(level);
    let mut seen = Vec::new();
    while w.tick() < 10 * S {
        w.step();
        for (i, u) in rules.upgrades.iter().enumerate() {
            if !seen.contains(&u.name) && w.researched_or_queued(P1, g2_sim::defs::UpgradeId(i as u16)) {
                seen.push(u.name);
            }
        }
    }
    seen
}

/// What it researches goes by Zero Hour's lists: with two Foxes and 1,500 in hand the TOW Missile, with one it waits; what
/// is only on Hard's list is never bought on Normal.
/// src: "USA Upgrade to TOW" and "China Upgrade Nuke Tanks" in SkirmishScripts.scb.
#[test]
fn upgrades_are_bought_by_a_list() {
    let base = |foxes: i64| {
        let mut forces = vec![
            Force::new(0, APA_CC, 80, 80),
            Force::new(1, EU_CC, 320, 320),
            Force::new(1, EU_POWER, 350, 320),
            Force::new(1, EU_FACTORY, 320, 280),
            // Nothing else to spend it on first.
            Force::new(1, EU_BARRACKS, 280, 320),
            Force::new(1, EU_SUPPLY, 350, 360),
            Force::new(1, EU_DOZER, 300, 350).times(2),
            Force::new(1, EU_HARVESTER, 330, 360).times(3),
        ];
        forces.extend((0..foxes).map(|i| Force::new(1, EU_FOX, 340 + 10 * i, 290)));
        forces
    };
    assert!(!bought(Faction::Eu, AiLevel::Normal, 1_600, base(1)).contains(&"TOW Missile"));
    assert!(!bought(Faction::Eu, AiLevel::Normal, 1_400, base(2)).contains(&"TOW Missile"));
    assert!(bought(Faction::Eu, AiLevel::Normal, 1_600, base(2)).contains(&"TOW Missile"));

    let heavy = || {
        let mut forces = vec![
            Force::new(0, APA_CC, 80, 80),
            Force::new(1, APA_CC, 320, 320),
            Force::new(1, APA_POWER, 350, 320),
            Force::new(1, APA_POWER, 350, 350),
            Force::new(1, APA_TECH_LAB, 320, 280),
            Force::new(1, APA_SILO, 280, 320),
        ];
        forces.extend((0..3).map(|i| Force::new(1, APA_HEAVY_TANK, 340 + 15 * i, 290)));
        forces
    };
    let on = |level| bought(Faction::Apa, level, 20_000, heavy());
    assert!(!on(AiLevel::Normal).contains(&"Nuclear Tanks"));
    assert!(on(AiLevel::Hard).contains(&"Nuclear Tanks"));
}

/// Its Strategy Center holds the line, and nothing else.
/// src: "USA Use Battle Plans" in SkirmishScripts.scb (`Command_InitiateBattlePlanHoldTheLine`).
#[test]
fn the_computer_holds_the_line() {
    let forces = vec![
        Force::new(0, GLA_CC, 80, 80),
        Force::new(1, EU_CC, 320, 320),
        Force::new(1, EU_POWER, 350, 320),
        Force::new(1, EU_TECH_LAB, 320, 280),
    ];
    let mut w = against([Faction::Gla, Faction::Eu], AiLevel::Normal, forces);
    let lab = first(&w, P1, EU_TECH_LAB);
    until(&mut w, 20 * S, "a plan", |w| w.entity(lab).unwrap().plan.is_some());
    assert_eq!(w.entity(lab).unwrap().plan.unwrap().0, g2_sim::defs::Plan::Hold);
}

/// Its first Cold Fusion Reactor gets its rods at once, whether it is short of power or not.
/// src: "USA Upgrade Power Plant - N" in SkirmishScripts.scb.
#[test]
fn the_first_plant_gets_its_rods() {
    let forces = vec![Force::new(0, GLA_CC, 80, 80), Force::new(1, EU_CC, 320, 320), Force::new(1, EU_POWER, 350, 320)];
    let mut w = against([Faction::Gla, Faction::Eu], AiLevel::Normal, forces);
    let plant = first(&w, P1, EU_POWER);
    until(&mut w, 40 * S, "rods", |w| w.entity(plant).unwrap().fitted);
}

/// The computer's Normal trains no Black Lotus, whatever it has in hand: in Zero Hour only Hard's fourth and fifth
/// waves bring one.
/// src: "China H 4TH Wave Lotus" and "China H 5TH Wave Lotus" in SkirmishScripts.scb.
#[test]
fn normal_trains_no_heroes() {
    let forces = vec![
        Force::new(0, EU_CC, 80, 80),
        Force::new(1, APA_CC, 320, 320),
        Force::new(1, APA_POWER, 350, 320),
        Force::new(1, APA_POWER, 350, 350),
        Force::new(1, APA_BARRACKS, 320, 280),
        Force::new(1, APA_TECH_LAB, 280, 320),
    ];
    let mut s = seated(crater_ridge(), &[(Faction::Eu, None), (Faction::Apa, Some(AiLevel::Normal))], forces);
    s.setup.players[1].starting_credits = 50_000;
    let mut w =
        World::with_mission(&s.setup, s.rules, g2_sim::mission::MissionId(0), g2_sim::mission::Difficulty::Normal);
    w.as_in_a_skirmish(AiLevel::Normal);
    while w.tick() < 180 * S {
        w.step();
        let hero = |e: &g2_sim::Entity| {
            e.owner == Some(P1) && (e.def == APA_COMMANDO || e.queue.iter().any(|p| p.unit() == Some(APA_COMMANDO)))
        };
        assert!(!w.entities().any(hero), "at {}", w.tick() / S);
    }
}

/// A building it has lost it replaces only after half a minute.
/// src: `RebuildDelayTimeSeconds` in AIData.ini, `AISkirmishPlayer::processBaseBuilding`.
#[test]
fn a_lost_building_is_missed_for_half_a_minute() {
    let forces = vec![
        Force::new(0, GLA_CC, 80, 80),
        Force::new(0, GLA_RPG, 290, 250).times(8),
        Force::new(1, EU_CC, 320, 320),
        Force::new(1, EU_POWER, 350, 320),
        Force::new(1, EU_SUPPLY, 350, 350),
        Force::new(1, EU_BARRACKS, 320, 280),
        Force::new(1, EU_FACTORY, 280, 340),
    ];
    let mut w = against([Faction::Gla, Faction::Eu], AiLevel::Normal, forces);
    let lost = first(&w, P1, EU_BARRACKS);
    let men = all(&w, P0, GLA_RPG);
    order(&mut w, P0, CommandKind::Attack { units: men, target: lost });
    until(&mut w, 60 * S, "gone", |w| w.entity(lost).is_none_or(|e| e.hp <= 0));
    let took = until(&mut w, 120 * S, "another", |w| !all(w, P1, EU_BARRACKS).is_empty());
    assert!(took >= 30 * S, "{} s", took / S);
}
