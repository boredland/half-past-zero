//! What becomes of called-in aircraft and the orbital cannon over typical defences: how many get to
//! drop, what they kill, how long the gunship lives. Prints a table; figures are in docs/ZERO_HOUR.md.
//!
//! cargo test --release -p g2-rules --test called_planes -- --ignored --nocapture

use std::collections::BTreeMap;

use g2_rules::{crater_ridge, rules};
use g2_sim::defs::UpgradeId;
use g2_sim::mission::{Campaign, Difficulty, Force, Goal, Mission, MissionId, Objective, Side};
use g2_sim::{AiLevel, CommandKind, DefId, EntityId, Faction, Order, PlayerId, Rules, Vec2, World};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const S: u32 = g2_sim::TICKS_PER_SECOND;
const SPOT: (i64, i64) = (200, 200);
/// What is aimed at, in hundredths of a turn and world units from the spot.
const TARGETS: &[(&str, i64, i64)] = &[
    ("GLA Barracks", 0, 0),
    ("APA Dragon Tank", 5, 16),
    ("APA Dragon Tank", 30, 16),
    ("APA Dragon Tank", 55, 16),
    ("APA Dragon Tank", 80, 16),
    ("GLA Rebel", 15, 20),
    ("GLA Rebel", 40, 20),
    ("GLA Rebel", 65, 20),
    ("GLA Rebel", 90, 20),
];
/// How far from the spot the defences stand.
const RING: i64 = 35;

#[derive(Clone, Copy, PartialEq)]
enum Hand {
    /// Aimed once and left alone.
    Once,
    /// A person who goes on to the next target within half a second.
    Aimed,
    /// A computer player's.
    Computer,
}

struct Case {
    side: Faction,
    general: Option<&'static str>,
    sciences: &'static [&'static str],
    power: &'static str,
    upgrade: Option<(&'static str, &'static str)>,
    hand: Hand,
}

#[derive(Default, Clone, Copy)]
struct Outcome {
    planes: u32,
    lost: u32,
    dropped: u32,
    killed: f64,
    burnt: f64,
    lived: f64,
}

fn def(name: &str) -> DefId {
    rules().find(name).unwrap_or_else(|| panic!("no {name}"))
}

fn at(turn: i64, r: i64) -> (i64, i64) {
    let a = turn as f64 / 100.0 * std::f64::consts::TAU;
    (SPOT.0 + (a.cos() * r as f64).round() as i64, SPOT.1 + (a.sin() * r as f64).round() as i64)
}

fn world(c: &Case, guns: (Faction, &str, i64), flares: bool, turn: i64, seed: u64) -> World {
    let base = rules();
    let computer = c.hand == Hand::Computer;
    let sides = vec![
        Side {
            faction: c.side,
            credits: if computer { 1_000 + 2_000 * flares as i64 } else { 50_000 },
            ai: computer.then_some(AiLevel::Normal),
            general: c.general.map(|g| {
                g2_sim::defs::GeneralId(base.generals.iter().position(|x| x.name == g).expect("a general") as u16)
            }),
            builds: computer.then_some(&[][..]),
        },
        Side { faction: guns.0, credits: 0, ai: None, general: None, builds: None },
    ];
    let mut all = vec![
        Force::new(0, base.command_center(c.side), 30, 370),
        Force::new(1, base.command_center(guns.0), 370, 30),
        Force::new(0, def("EU Tech Lab"), 30, 320),
    ];
    if c.side == Faction::Eu {
        for x in [70, 90, 110, 130, 150] {
            all.push(Force::new(0, def("EU Power Plant"), x, 380));
        }
        all.push(Force::new(0, def("EU Orbital Cannon"), 70, 340));
        all.push(Force::new(0, def("EU Airfield"), 60, 290));
    }
    if guns.0 != Faction::Gla {
        let plant = if guns.0 == Faction::Eu { "EU Power Plant" } else { "APA Power Plant" };
        for y in [60, 80, 100] {
            all.push(Force::new(1, def(plant), 380, y));
        }
    }
    all.extend(TARGETS.iter().map(|&(n, a, r)| {
        let (x, y) = at(a + turn, r);
        Force::new(1, def(n), x, y)
    }));
    for k in 0..guns.2 {
        let (x, y) = at(turn + 100 * k / guns.2, RING);
        all.push(Force::new(1, def(guns.1), x, y));
    }
    let mission = Mission {
        campaign: Campaign::HalfPastZero,
        key: "test",
        name: "Test",
        map: "Crater Ridge",
        briefing: "",
        sides: Box::leak(sides.into_boxed_slice()),
        forces: Box::leak(all.into_boxed_slice()),
        objectives: Box::leak(Box::new([Objective { text: "", goal: Goal::Survive { ticks: 9_000 * S } }])),
        triggers: &[],
    };
    let ranks: &'static [(u32, u32)] =
        Box::leak(vec![(0, c.sciences.len() as u32), (0, 0), (0, 0), (0, 0), (0, 0)].into_boxed_slice());
    let r: &'static Rules = Box::leak(Box::new(Rules { missions: Box::leak(Box::new([mission])), ranks, ..*base }));
    // Nobody of its own is near to see the spot.
    let mut s = r.missions[0].setup(crater_ridge(), seed, computer.then_some(AiLevel::Normal));
    s.options.fog = g2_sim::map::Fog::Explored;
    let mut w = World::with_mission(&s, r, MissionId(0), Difficulty::Normal);
    let research = |w: &mut World, (at, name): (&str, &str)| {
        let producer = w.entities().find(|e| e.owner == Some(P0) && e.def == def(at)).expect("its building").id;
        let upgrade = UpgradeId(r.upgrades.iter().position(|u| u.name == name).unwrap() as u16);
        w.submit(P0, CommandKind::Research { producer, upgrade });
        for _ in 0..240 * S {
            w.step();
            if w.player(P0).upgrades.contains(&upgrade) {
                break;
            }
        }
        assert!(w.player(P0).upgrades.contains(&upgrade), "{name}");
    };
    for name in c.sciences {
        let science = r.find_science(name).unwrap_or_else(|| panic!("no {name}"));
        w.submit(P0, CommandKind::BuyScience { science });
        (0..4).for_each(|_| w.step());
        assert!(w.player(P0).sciences.contains(&science), "{name}");
    }
    if flares {
        research(&mut w, ("EU Airfield", "Countermeasures"));
    }
    if let Some(upgrade) = c.upgrade {
        research(&mut w, upgrade);
    }
    w
}

fn play(c: &Case, guns: (Faction, &str, i64), flares: bool, turn: i64, seed: u64) -> Outcome {
    let mut w = world(c, guns, flares, turn, seed);
    let slot = w.powers_of(P0).iter().position(|p| p.is_some_and(|p| p.name == c.power)).expect("the power") as u8;
    while w.power_wait(P0, slot) != Some(0) {
        w.step();
    }
    let names: Vec<DefId> = TARGETS.iter().map(|t| def(t.0)).collect();
    let group: Vec<(EntityId, f64, i32)> = w
        .entities()
        .filter(|e| e.owner == Some(P1) && names.contains(&e.def))
        .map(|e| (e.id, w.cost_of(e.def).credits as f64, e.hp))
        .collect();
    let worth: f64 = group.iter().map(|g| g.1).sum();
    let alive = |w: &World, id| w.entity(id).is_some_and(|e| e.hp > 0);
    let spot = Vec2::from_int(SPOT.0, SPOT.1);
    w.submit(P0, CommandKind::Power { slot, at: spot });
    let (mut o, mut planes, mut pieces) = (Outcome::default(), BTreeMap::new(), BTreeMap::new());
    let mut aim = spot;
    for t in 0..75 * S {
        w.step();
        let now: BTreeMap<EntityId, Vec2> = w
            .entities()
            .filter(|e| e.owner == Some(P0) && matches!(e.order, Order::Sortie { .. } | Order::Orbit { .. }))
            .filter(|e| e.hp > 0)
            .map(|e| (e.id, e.pos))
            .collect();
        // One that waits beyond the edge of the map doesn't count yet.
        o.lived += now.iter().filter(|(id, pos)| planes.get(*id) != Some(*pos)).count() as f64 / S as f64;
        o.planes += now.keys().filter(|id| !planes.contains_key(*id)).count() as u32;
        planes = now;
        // Two that go the same way at once are two.
        let mut falling = BTreeMap::new();
        for b in w.blasts().iter().filter(|b| b.owner == P0) {
            *falling.entry((b.at.x, b.at.y, b.lands)).or_insert(0) += 1;
        }
        for (piece, n) in falling {
            let most = pieces.entry(piece).or_insert(0);
            *most = n.max(*most);
        }
        if c.hand == Hand::Aimed && t % (S / 2) == 0 && w.redirects(P0, slot) {
            let next = group.iter().filter(|g| alive(&w, g.0)).filter_map(|g| w.entity(g.0)).map(|e| e.pos);
            if let Some(next) = next.min_by_key(|p| p.distance(aim)) {
                aim = next;
                w.submit(P0, CommandKind::Power { slot, at: aim });
            }
        }
    }
    o.lost = w.stats(P0).units_lost;
    o.dropped = pieces.values().sum();
    o.killed = group.iter().filter(|g| !alive(&w, g.0)).map(|g| g.1).sum::<f64>() / worth;
    let left = |g: &(EntityId, f64, i32)| w.entity(g.0).map_or(0, |e| e.hp.max(0)) as f64 / g.2 as f64;
    o.burnt = group.iter().map(|g| g.1 * (1.0 - left(g))).sum::<f64>() / worth;
    o
}

#[test]
#[ignore = "a measurement"]
fn table() {
    use Faction::{Apa, Eu, Gla};
    let case = |side, sciences, power, hand| Case { side, general: None, sciences, power, upgrade: None, hand };
    let gunship = &["Gunship"][..];
    let cases = [
        ("Missile Strike 1", case(Eu, &["Missile Strike 1"], "Missile Strike", Hand::Once)),
        (
            "Missile Strike 3",
            case(Eu, &["Missile Strike 1", "Missile Strike 2", "Missile Strike 3"], "Missile Strike", Hand::Once),
        ),
        ("Fuel Air Bomb", case(Eu, &["Fuel Air Bomb"], "Fuel Air Bomb", Hand::Once)),
        (
            "Heavy Fuel Air Bomb",
            Case {
                upgrade: Some(("EU Tech Lab", "Heavy Fuel Air Bomb")),
                ..case(Eu, &["Fuel Air Bomb"], "Fuel Air Bomb", Hand::Once)
            },
        ),
        ("Gunship, left alone", case(Eu, gunship, "Gunship", Hand::Once)),
        ("Gunship, by hand", case(Eu, gunship, "Gunship", Hand::Aimed)),
        ("Gunship, computer's", case(Eu, gunship, "Gunship", Hand::Computer)),
        ("Orbital Cannon", case(Eu, &[], "Orbital Cannon", Hand::Once)),
        ("Orbital Cannon, by hand", case(Eu, &[], "Orbital Cannon", Hand::Aimed)),
        ("APA Carpet Bombing", case(Apa, &["Carpet Bombing"], "Carpet Bombing", Hand::Once)),
        ("Toxin Bomb", case(Gla, &["Toxin Bomb"], "Toxin Bomb", Hand::Once)),
    ];
    let guns = [
        (Gla, "", 0),
        (Eu, "EU Rocket Turret", 1),
        (Eu, "EU Rocket Turret", 3),
        (Apa, "APA Gatling Turret", 1),
        (Apa, "APA Gatling Turret", 3),
        (Gla, "GLA Rocket Site", 1),
        (Gla, "GLA Rocket Site", 3),
    ];
    let only = std::env::var("ONLY").unwrap_or_default();
    println!("| Power | Defence | Flares | Planes lost | Pieces dropped | Worth destroyed | Damage | In the air |");
    println!("|---|---|---|---|---|---|---|---|");
    for (name, c) in cases.iter().filter(|c| c.0.contains(&only)) {
        for g in guns {
            for flares in [false, true] {
                // How long the computer's lasts is no other matter than how long a person's does.
                let (own, armed) = (c.side == Eu && c.power != "Orbital Cannon", g.2 > 0);
                if flares && !(own && armed && c.hand != Hand::Computer) {
                    continue;
                }
                let runs: Vec<(i64, u64)> = (0..8).flat_map(|t| (1..=2).map(move |s| (t * 12 + 3, s))).collect();
                let all: Vec<Outcome> = std::thread::scope(|s| {
                    let jobs: Vec<_> = runs
                        .chunks(2)
                        .map(|part| {
                            s.spawn(move || part.iter().map(|&(t, s)| play(c, g, flares, t, s)).collect::<Vec<_>>())
                        })
                        .collect();
                    jobs.into_iter().flat_map(|j| j.join().unwrap()).collect()
                });
                let n = all.len() as f64;
                let sum = |f: fn(&Outcome) -> f64| all.iter().map(f).sum::<f64>();
                println!(
                    "| {name} | {} | {} | {:.0} % | {:.1} | {:.0} % | {:.0} % | {:.1} s |",
                    if g.2 == 0 { "none".into() } else { format!("{} x {}", g.2, g.1) },
                    if flares { "yes" } else { "no" },
                    100.0 * sum(|o| o.lost as f64) / sum(|o| o.planes as f64).max(1.0),
                    sum(|o| o.dropped as f64) / n,
                    100.0 * sum(|o| o.killed) / n,
                    100.0 * sum(|o| o.burnt) / n,
                    sum(|o| o.lived) / sum(|o| o.planes as f64).max(1.0),
                );
            }
        }
    }
}
