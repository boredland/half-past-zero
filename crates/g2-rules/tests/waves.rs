//! The skirmish's Normal and Hard opponents, which attack in Zero Hour's waves (`opponent.toml`).

use g2_rules::generals::{PRISM, ZENITH};
use g2_rules::ids::*;
use g2_rules::{crater_ridge, rules};
use g2_sim::command::Aim;
use g2_sim::defs::{Cause, GeneralId, Prey, Squad, Task, Timing, Waves};
use g2_sim::map::{Side, Way};
use g2_sim::world::Event;
use g2_sim::{AiLevel, DefId, EntityId, Faction, Fx, MatchSetup, Order, PlayerId, PlayerSetup, Rules, Vec2, World};

const S: u32 = g2_sim::TICKS_PER_SECOND;
const US: PlayerId = PlayerId(0);
const FOE: PlayerId = PlayerId(1);

/// We are the EU and do nothing.
fn setup(faction: Faction, general: Option<GeneralId>, level: AiLevel) -> MatchSetup {
    let seat = |faction, ai, general| PlayerSetup {
        faction,
        starting_credits: 10_000,
        ai,
        general,
        team: 0,
        start: None,
        colour: None,
    };
    MatchSetup {
        map: crater_ridge(),
        seed: 1,
        players: vec![seat(Faction::Eu, None, None), seat(faction, Some(level), general)],
        options: Default::default(),
    }
}

/// Every side and general has waves, of units it can train: each wave has a squad that leaves, a general's from the third on, and what a
/// squad can't go without has a building that makes it.
#[test]
fn every_side_can_train_its_squads() {
    let r = rules();
    let generals = r.generals.iter().enumerate().map(|(i, g)| (g.faction, Some(GeneralId(i as u16))));
    for (f, g) in Faction::ALL.into_iter().map(|f| (f, None)).chain(generals) {
        for hard in [false, true] {
            let (timing, waves) = r.waves_of(hard, f, g).unwrap();
            // Zenith's first two on Hard only guard.
            for w in if g.is_some() { 2 } else { 0 }..timing.leaves.len() {
                let of = |s: &&g2_sim::defs::Squad| s.cause == Cause::Wave(w as u8) && s.task != Task::Guard;
                assert!(waves.squads.iter().filter(of).count() > 0, "{f:?} {g:?} hard {hard}: none in wave {}", w + 1);
            }
            for &(def, least, _) in waves.squads.iter().flat_map(|s| s.units) {
                let own = r.own(g, def);
                let made = |d: usize| r.defs[d].is_building() && r.offers_for(g, DefId(d as u16)).contains(&own);
                let bare = g.is_some_and(|g| r.general(g).without.contains(&def));
                let maker = !bare && (0..r.defs.len()).any(made);
                if least > 0 && !maker {
                    println!(
                        "on paper only, {f:?} {:?} hard {hard}: {}",
                        g.map(|g| r.general(g).name),
                        r.def(def).name
                    );
                }
                assert!(least == 0 || maker || g.is_some(), "{f:?} hard {hard}: {}", r.def(def).name);
            }
        }
    }
}

/// Nobody comes before the first signal after the first wave has begun, at three minutes on Normal;
/// then they do (the GLA's last, as its first Scorpion gets its rocket before the squads get theirs), and an idle player is beaten though nobody ever went looking for them.
#[test]
fn normal_comes_at_the_signal_and_finishes_it() {
    let finish = |f: Faction| {
        let mut w = World::new(&setup(f, None, AiLevel::Normal), rules());
        let mut first = None;
        while w.winner().is_none() && w.tick() < 20 * 60 * S {
            w.step();
            if w.events().iter().any(|e| matches!(e, Event::Hit { victim: Some(US), .. })) {
                first.get_or_insert(w.tick() / S);
            }
        }
        let first = first.unwrap();
        println!("{f:?}: first hit at {first} s, won by {:?} at {} s", w.winner(), w.tick() / S);
        assert!((180..330).contains(&first), "{f:?} first hit at {first} s");
        assert_eq!(w.winner(), Some(FOE), "{f:?}");
    };
    std::thread::scope(|s| Faction::ALL.map(|f| s.spawn(move || finish(f))).map(|t| t.join().unwrap()));
}

/// The EU's computer has its men ride to the attack, and so has Zenith's; Prism's walk, as the scripts of
/// Zero Hour's Laser General never load anybody.
#[test]
fn the_eus_men_ride_to_the_attack() {
    // With a few starts, as in one of them they may fall before they are in.
    let rides = |general, more: i64| {
        // Against somebody who lasts until its men attack, with the second wave.
        let mut s = setup(Faction::Eu, general, AiLevel::Normal);
        s.players[0].ai = Some(AiLevel::Normal);
        s.players.iter_mut().for_each(|p| p.starting_credits += more);
        let mut w = World::new(&s, rules());
        let mut most = 0;
        while w.winner().is_none() && w.tick() < 10 * 60 * S {
            w.step();
            let aboard = |e: &&g2_sim::Entity| {
                e.owner == Some(FOE)
                    && e.inside.and_then(|c| w.entity(c)).is_some_and(|c| rules().kind(c.def) == EU_FOX)
            };
            most = most.max(w.entities().filter(aboard).count());
        }
        most
    };
    for (general, ride) in [(None, true), (Some(ZENITH), true), (Some(PRISM), false)] {
        let n: Vec<_> = (0..4).map(|k| rides(general, 200 * k)).collect();
        println!("{general:?}: {n:?}");
        assert_eq!(n.iter().any(|&n| n > 0), ride, "{general:?}: {n:?}");
    }
}

/// Hard is given its money at Zero Hour's times, the GLA half of it at first and of all that only its share
/// (`income`); Normal none.
#[test]
fn hard_is_given_money() {
    let gifts = |f, level| {
        let mut w = World::new(&setup(f, None, level), rules());
        let mut seen = Vec::new();
        while w.tick() < 200 * S {
            let before = w.player(FOE).credits;
            w.step();
            let more = w.player(FOE).credits - before;
            if more > 2_500 {
                seen.push((w.tick() / S, more / 1_000));
            }
        }
        seen
    };
    assert_eq!(gifts(Faction::Eu, AiLevel::Hard), [(40, 10), (190, 10)]);
    assert_eq!(gifts(Faction::Gla, AiLevel::Hard), [(40, 3), (190, 6)]);
    assert_eq!(gifts(Faction::Eu, AiLevel::Normal), []);
}

/// The computer's GLA is paid only part of what a Worker brings (`income`, ours), and so is the AntiOrcCoalition
/// on Hard; the EU and the APA all of it. A person has no waves, and so no such share.
#[test]
fn the_computers_gla_and_hards_aoc_earn_less() {
    let first = |faction, level| {
        let mut w = World::new(&setup(faction, None, level), rules());
        while w.tick() < 180 * S {
            w.step();
            for e in w.events() {
                if let Event::Delivered { player: FOE, credits, .. } = e {
                    return *credits;
                }
            }
        }
        panic!("{faction:?} brought nothing home");
    };
    for level in [AiLevel::Normal, AiLevel::Hard] {
        for f in Faction::ALL {
            let hard = level == AiLevel::Hard;
            let share = rules().waves_of(hard, f, None).unwrap().1.income;
            assert_eq!(share < 100, f == Faction::Gla || hard && f == Faction::Aoc, "{f:?} {level:?}");
            let load = first(f, level);
            let whole = rules().defs.iter().filter(|d| d.faction == Some(f)).filter_map(|d| d.collector());
            assert!(whole.map(|c| c.capacity * share / 100).any(|l| l == load), "{f:?} {level:?}: {load}");
        }
    }
    // Against its own kind it needs no evening out.
    let mut s = setup(Faction::Gla, None, AiLevel::Normal);
    s.players[0].faction = Faction::Gla;
    let mut w = World::new(&s, rules());
    let paid = loop {
        w.step();
        let load = w.events().iter().find_map(|e| match e {
            Event::Delivered { player: FOE, credits, .. } => Some(*credits),
            _ => None,
        });
        if let Some(l) = load {
            break l;
        }
        assert!(w.tick() < 180 * S);
    };
    assert_eq!(paid, 75);
    // Every general like their side.
    for (i, g) in rules().generals.iter().enumerate() {
        for hard in [false, true] {
            let share = rules().waves_of(hard, g.faction, Some(GeneralId(i as u16))).unwrap().1.income;
            assert_eq!(share, rules().waves_of(hard, g.faction, None).unwrap().1.income, "{} {hard}", g.name);
        }
    }
}

/// Normal's AntiOrcCoalition keeps units of no squad, picked against the enemy (`extra`, ours): Gamers, whom none
/// of its squads has. Nobody else does.
#[test]
fn normals_aoc_keeps_a_few_extra() {
    for hard in [false, true] {
        for f in Faction::ALL {
            let extra = rules().waves_of(hard, f, None).unwrap().1.extra;
            assert_eq!(extra > 0, !hard && f == Faction::Aoc, "{f:?} {hard}");
        }
    }
    let gamer = rules().find("AOC Gamer").unwrap();
    let mut w = World::new(&setup(Faction::Aoc, None, AiLevel::Normal), rules());
    while !w.entities().any(|e| e.owner == Some(FOE) && e.def == gamer) {
        assert!(w.tick() < 15 * 60 * S, "no Gamer in a quarter of an hour");
        w.step();
    }
}

/// A squad goes the way the map has for it, not straight.
#[test]
fn squads_go_the_maps_ways() {
    let mut s = setup(Faction::Eu, None, AiLevel::Normal);
    let (us, them) = (s.map.spawns[0], s.map.spawns[1]);
    // Along two sides of the box the two starts lie in.
    let corner = Vec2::new(us.x, them.y);
    s.map.ways = vec![Way { to: 0, side: Side::Center, points: vec![corner, us] }];
    let passes = |s: &MatchSetup| {
        let mut w = World::new(s, rules());
        let mut near = 0;
        while w.tick() < 240 * S {
            w.step();
            let there = |e: &&g2_sim::Entity| e.owner == Some(FOE) && e.pos.distance(corner) < Fx::from_int(25);
            near = near.max(w.entities().filter(there).count());
        }
        near
    };
    assert!(passes(&s) >= 3, "{}", passes(&s));
    s.map.ways.clear();
    assert_eq!(passes(&s), 0);
}

/// A squad that guards stays: the carrier storms nobody across the map, and no fighter flies there. Its men
/// don't go along with those who attack.
#[test]
fn guards_stay_at_home() {
    let s = setup(Faction::Apa, None, AiLevel::Normal);
    let (us, them) = (s.map.spawns[0], s.map.spawns[1]);
    let mut w = World::new(&s, rules());
    let (mut carriers, mut fighters) = (0, 0);
    while w.winner().is_none() && w.tick() < 10 * 60 * S {
        w.step();
        for e in w.entities().filter(|e| e.owner == Some(FOE) && [APA_TROOP_CARRIER, APA_FIGHTER].contains(&e.def)) {
            *if e.def == APA_FIGHTER { &mut fighters } else { &mut carriers } += 1;
            let at = format!("{} at {} s", rules().def(e.def).name, w.tick() / S);
            assert!(e.pos.distance(them) < e.pos.distance(us), "{at}");
        }
    }
    assert!(carriers > 0 && fighters > 0, "{carriers} {fighters}");
}

/// Hard with only these squads, all of one wave that is on from the start, and with `free` to be had at once.
fn only(faction: Faction, squads: &[Squad], free: DefId) -> &'static Rules {
    let r = rules();
    let mut defs = r.defs.to_vec();
    (defs[free.0 as usize].needs, defs[free.0 as usize].science) = (&[], None);
    let (timing, waves) = r.waves_of(true, faction, None).unwrap();
    let timing = Timing { trains: &[0], leaves: &[0], ..timing };
    let squads = Vec::leak(squads.to_vec());
    let waves = Waves { every: &[30 * S], squads, gifts: &[], ..*waves };
    let waves = [r.waves[0], (timing, &*Vec::leak(vec![waves]))];
    Box::leak(Box::new(Rules { defs: Vec::leak(defs), waves, ..*r }))
}

/// Whether one of `def` gets nearer to us than to its own base within ten minutes.
fn reaches_us(r: &'static Rules, faction: Faction, def: DefId) -> bool {
    let s = setup(faction, None, AiLevel::Hard);
    let (us, them) = (s.map.spawns[0], s.map.spawns[1]);
    let mut w = World::new(&s, r);
    while w.tick() < 10 * 60 * S {
        w.step();
        if w.entities().any(|e| e.def == def && e.pos.distance(us) < e.pos.distance(them)) {
            return true;
        }
    }
    false
}

/// Artillery that fires only set up goes with its squad as others do. It stood at home for good.
#[test]
fn artillery_that_sets_up_goes_along() {
    let units = &[(APA_SUNSTORM, 1, 1)];
    let squad = Squad {
        cause: Cause::Wave(0),
        task: Task::Attack,
        side: None,
        wait: 0,
        refills: false,
        units,
        fitted: None,
        builds: &[],
        sallies: false,
        prey: Prey::Dear,
    };
    let r = only(Faction::Apa, &[squad], APA_SUNSTORM);
    assert!(reaches_us(r, Faction::Apa, APA_SUNSTORM));
}

/// What a squad can't go without is trained before what others would like more of: a Battle Bus came last of all, and
/// the eight men who were to ride in it waited for good.
#[test]
fn the_fewest_come_first() {
    let squad = |units| Squad {
        cause: Cause::Wave(0),
        task: Task::Guard,
        side: None,
        wait: 0,
        refills: false,
        units,
        fitted: None,
        builds: &[],
        sallies: false,
        prey: Prey::Dear,
    };
    let squads = [squad(&[(GLA_SCORPION, 1, 40)]), squad(&[(GLA_BATTLE_BUS, 1, 1)])];
    let mut w = World::new(&setup(Faction::Gla, None, AiLevel::Hard), only(Faction::Gla, &squads, GLA_BATTLE_BUS));
    let count = |w: &World, def| w.entities().filter(|e| e.def == def).count();
    while count(&w, GLA_BATTLE_BUS) == 0 && w.tick() < 6 * 60 * S {
        w.step();
    }
    assert_eq!(count(&w, GLA_BATTLE_BUS), 1);
}

/// The APA's reactors stand where no building of its own, and nobody at work there, is in the heart of their blast.
#[test]
fn reactors_stand_apart() {
    let r = rules();
    let s = setup(Faction::Apa, None, AiLevel::Hard);
    let mut w = World::new(&s, r);
    while w.winner().is_none() && w.tick() < 8 * 60 * S {
        w.step();
    }
    let base: Vec<_> = w.entities().filter(|e| e.owner == Some(FOE) && r.def(e.def).is_base()).collect();
    let plants: Vec<_> = base.iter().filter(|e| e.def == APA_POWER).collect();
    assert!(plants.len() >= 2, "{}", plants.len());
    let heart = r.def(APA_POWER).blast.unwrap().radius;
    for p in plants {
        for b in base.iter().filter(|b| b.id != p.id) {
            let gap = p.pos.distance(b.pos) - r.def(p.def).radius - r.def(b.def).radius;
            assert!(gap > heart, "{} {gap:?} off", r.def(b.def).name);
        }
    }
}

/// Tank Hunters are trained when there are tanks in the base, and for nothing else.
#[test]
fn an_alarm_is_answered() {
    let hunters = |foe: Option<AiLevel>, credits| {
        let mut s = setup(Faction::Apa, None, AiLevel::Normal);
        (s.players[0].faction, s.players[0].ai) = (Faction::Gla, foe);
        s.players.iter_mut().for_each(|p| p.starting_credits = credits);
        let mut w = World::new(&s, rules());
        while w.winner().is_none() && w.tick() < 15 * 60 * S {
            w.step();
            if w.entities().any(|e| e.owner == Some(FOE) && e.def == APA_TANK_HUNTER) {
                return Some(w.tick() / S);
            }
        }
        None
    };
    assert_eq!(hunters(None, 10_000), None);
    // With some starts his tanks level the barracks first.
    let starts = [10_000, 9_000, 8_000, 7_000, 6_000];
    let seen = starts.map(|credits| hunters(Some(AiLevel::Hard), credits));
    println!("{seen:?}");
    assert!(seen.iter().any(|s| s.is_some()));
}

/// The APA's computer trains Saboteurs before its squads: two on Easy and four on Normal once it has a Network Center,
/// twelve on Hard once it has a Tech Lab. They work at home, and it is given $750 for each, but for two of its generals.
#[test]
fn hackers_come_before_the_squads() {
    /// Since when it might train them, when the first came, the most at a time, how many in all, how often it was given
    /// that much, and whether one ever went for anything.
    #[derive(Debug, Default)]
    struct Seen {
        ready: Option<u32>,
        first: Option<u32>,
        most: usize,
        all: Vec<EntityId>,
        paid: usize,
        strayed: bool,
    }
    let play = |level, general, credits| {
        let mut s = setup(Faction::Apa, general, level);
        s.players[0].ai = Some(level);
        // Easy's center comes so late that the EU's Easy has lost by then.
        s.players[0].faction = if level == AiLevel::Easy { Faction::Apa } else { Faction::Eu };
        s.players.iter_mut().for_each(|p| p.starting_credits = credits);
        let mut w = World::new(&s, rules());
        let (mut seen, needs) = (Seen::default(), if level == AiLevel::Hard { APA_TECH_LAB } else { APA_NETWORK });
        while w.winner().is_none() && seen.ready.is_none_or(|t| w.tick() < t + 300 * S) && w.tick() < 30 * 60 * S {
            let before = w.stats(FOE).given;
            w.step();
            seen.paid += (w.stats(FOE).given - before == 750) as usize;
            let ours = || w.entities().filter(|e| e.owner == Some(FOE) && e.hp > 0);
            if ours().any(|e| e.is_complete() && rules().kind(e.def) == needs) {
                seen.ready = seen.ready.or(Some(w.tick()));
            }
            let now: Vec<_> = ours().filter(|e| rules().kind(e.def) == APA_SABOTEUR).collect();
            seen.first = seen.first.or((!now.is_empty()).then_some(w.tick()));
            seen.most = seen.most.max(now.len());
            seen.strayed |= now.iter().any(|e| matches!(e.order, Order::Cast { aim: Aim::Unit(_), .. }));
            let new: Vec<_> = now.iter().map(|e| e.id).filter(|e| !seen.all.contains(e)).collect();
            seen.all.extend(new);
        }
        seen
    };
    let general = |name| rules().generals.iter().position(|g| g.name == name).map(|i| GeneralId(i as u16));
    let cases = [
        (AiLevel::Easy, None, 2, true),
        (AiLevel::Normal, None, 4, true),
        (AiLevel::Hard, None, 12, true),
        (AiLevel::Normal, general("Ten Thousand"), 4, true),
        (AiLevel::Normal, general("Iron Tide"), 4, false),
        (AiLevel::Normal, general("Critical Mass"), 4, false),
    ];
    std::thread::scope(|s| {
        for (level, general, most, paid) in cases {
            let all = [6_000, 9_000, 12_000].map(|c| s.spawn(move || play(level, general, c)));
            s.spawn(move || {
                let seen = all.map(|h| h.join().unwrap());
                let what = format!("{level:?} {general:?}: {seen:#?}");
                println!("{what}");
                assert!(seen.iter().any(|s| s.most == most), "{what}");
                for s in &seen {
                    assert!(s.most <= most && !s.strayed, "{what}");
                    assert!(s.first.is_none_or(|t| s.ready.is_some_and(|r| r < t)), "{what}");
                    // Now and then another gift falls on the same second.
                    let n = s.all.len();
                    assert!(if paid { s.paid <= n && s.paid + 1 >= n } else { s.paid == 0 }, "{what}");
                }
            });
        }
    });
}

/// In a skirmish Hard has its bunkers early and its cannon turrets after the money at 6:30, and
/// fills both; Normal builds one cannon turret and leaves it empty.
#[test]
fn hard_fills_its_bunkers_and_cannon_turrets() {
    // When it first had a building with `crew` men in it, and the most of those buildings it had.
    let first = |f: Faction, level, post: DefId, crew: usize| {
        let mut s = setup(f, None, level);
        // Somebody who lasts, and lets it last.
        s.players[0].ai = Some(level);
        // The EU's Hard has the money for one in some matches only.
        s.seed = if f == Faction::Eu { 9 } else { 1 };
        let mut w = World::new(&s, rules());
        let (mut full, mut most) = (None, 0);
        while w.winner().is_none() && w.tick() < 12 * 60 * S {
            w.step();
            if w.tick().is_multiple_of(S) {
                let stand = |e: &&g2_sim::Entity| e.owner == Some(FOE) && e.def == post && e.is_complete();
                let posts: Vec<_> = w.entities().filter(stand).map(|e| e.id).collect();
                most = most.max(posts.len());
                if posts.iter().any(|&p| w.occupants(p).len() >= crew) {
                    full.get_or_insert(w.tick() / S);
                }
            }
        }
        println!("{f:?} {level:?}: {most}, manned at {full:?} s, over at {} s", w.tick() / S);
        (full, most)
    };
    std::thread::scope(|s| {
        let apa = s.spawn(|| first(Faction::Apa, AiLevel::Hard, APA_BUNKER, 5));
        let eu = s.spawn(|| first(Faction::Eu, AiLevel::Hard, EU_CANNON_TURRET, 4));
        let normal = s.spawn(|| first(Faction::Eu, AiLevel::Normal, EU_CANNON_TURRET, 1));
        let (apa, eu, normal) = (apa.join().unwrap(), eu.join().unwrap(), normal.join().unwrap());
        assert!(apa.0.is_some_and(|t| t < 240) && apa.1 >= 2, "{apa:?}");
        assert!(eu.0.is_some_and(|t| t > 390) && eu.1 >= 1, "{eu:?}");
        assert!(normal.0.is_none() && normal.1 >= 1, "{normal:?}");
    });
}
