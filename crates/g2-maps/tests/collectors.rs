//! How often collectors on their way stand still, in scenes drawn by lot and in the computer's matches.

#[path = "../../g2-rules/tests/common/mod.rs"]
mod common;

use common::*;
use g2_rules::rules;
use g2_sim::mission::Force;
use g2_sim::{
    AiLevel, CommandKind, DefId, Entity, EntityId, Faction, Fx, GatherPhase, MatchSetup, Order, PlayerId, Vec2, World,
};

const SIDES: [(Faction, &str, &str, u8); 4] = [
    (Faction::Eu, "EU Harvester", "EU Supply Center", 3),
    (Faction::Apa, "APA Harvester", "APA Supply Center", 3),
    (Faction::Gla, "GLA Worker", "GLA Supply Stash", 6),
    (Faction::Aoc, "AOC Combine", "AOC Post Office", 3),
];

/// On its way to a pile or a depot.
fn travels(e: &Entity) -> bool {
    matches!(e.order, Order::Gather { phase: GatherPhase::ToPile | GatherPhase::ToDepot { .. }, .. })
}

/// One that stands still: where and since when, what it was to the road last and since when, and how
/// often that has changed.
struct Still {
    /// The pile it works.
    pile: EntityId,
    at: Vec2,
    since: u32,
    place: (&'static str, u32),
    flips: u32,
}

#[derive(Default)]
struct Watch {
    since: std::collections::BTreeMap<EntityId, Still>,
    /// When somebody was last at a pile or a depot, by whose, which and the pile.
    docked: std::collections::BTreeMap<(Option<PlayerId>, EntityId), u32>,
    /// Halts of 10 s, those with nobody of its own road at a dock, and those of 30 s.
    halts: [u32; 3],
    text: Vec<String>,
}

impl Watch {
    fn look(&mut self, w: &World) {
        for e in w.entities().filter(|e| w.rules.def(e.def).collector().is_some() && e.owner.is_some()) {
            let Order::Gather { pile, .. } = e.order else {
                self.since.remove(&e.id);
                continue;
            };
            let (now, place) = (w.tick(), w.road_place(e.id));
            if matches!(
                e.order,
                Order::Gather { phase: GatherPhase::Loading { .. } | GatherPhase::Unloading { .. }, .. }
            ) {
                self.docked.insert((e.owner, pile), now);
            }
            let new = || Still { pile, at: e.pos, since: now, place: (place, now), flips: 0 };
            let at = self.since.entry(e.id).or_insert_with(new);
            if at.place.0 != place {
                (at.place, at.flips) = ((place, now), at.flips + 1);
            }
            // Waiting for its turn beside the road is no halt, if that is what it does.
            let waits = place == "waits" && now - at.place.1 >= 2 * S;
            if at.pile != pile || !travels(e) || waits || e.hp <= 0 || e.pos.distance(at.at) >= Fx::from_int(3) {
                *at = new();
                continue;
            }
            let (still, flips) = (now - at.since, at.flips);
            if still != 10 * S && still != 30 * S {
                continue;
            }
            // It may have to wait for who was at the dock just now.
            let queues = self.docked.get(&(e.owner, pile)).is_some_and(|&t| w.tick() - t < 5 * S);
            if still == 30 * S {
                self.halts[2] += 1;
            } else {
                self.halts[0] += 1;
                self.halts[1] += u32::from(!queues);
            }
            let what = |o: &Entity| {
                let phase = match o.order {
                    Order::Gather { phase, pile } => format!("{phase:?} of {}", pile.index),
                    _ => "other".into(),
                };
                let (place, far) = (w.road_place(o.id), o.pos.distance(e.pos).to_f32());
                format!("{} P{} {place} {phase} {far:.1} off", o.id.index, o.owner.map_or(9, |p| p.0))
            };
            let near = w.entities().filter(|o| {
                o.id != e.id && w.rules.def(o.def).collector().is_some() && o.pos.distance(e.pos) < Fx::from_int(12)
            });
            let near: Vec<String> = near.map(what).collect();
            self.text.push(format!(
                "{}{} s at {}: {flips} changes, {} ({:.0} {:.0}) | {}",
                if queues { "queues " } else { "" },
                still / S,
                w.tick() / S,
                what(e),
                e.pos.x.to_f32(),
                e.pos.y.to_f32(),
                near.join("; ")
            ));
        }
    }
}

/// One after the other from `seed`, the same everywhere.
struct Lot(u64);

impl Lot {
    fn below(&mut self, n: i64) -> i64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % n as u64) as i64
    }
}

fn def(name: &str) -> DefId {
    rules().find(name).unwrap_or_else(|| panic!("no {name}"))
}

/// Several piles and supply centers of two allies, and orders in between: to another pile, to some
/// spot and back, a supply center sold.
fn scene(side: usize, seed: u64, secs: u32) -> (Watch, i64) {
    let (faction, truck, depot, n) = SIDES[side];
    let (truck, depot) = (def(truck), def(depot));
    let mut lot = Lot(seed * 7_919 + 13);
    (0..8).for_each(|_| _ = lot.below(2));
    let mut taken: Vec<(i64, i64)> = Vec::new();
    let mut spot = |lot: &mut Lot| {
        loop {
            let p = (130 + lot.below(140), 130 + lot.below(140));
            if taken.iter().all(|t| (t.0 - p.0).pow(2) + (t.1 - p.1).pow(2) >= 34 * 34) {
                taken.push(p);
                return p;
            }
        }
    };
    let mut map = g2_rules::crater_ridge();
    map.tech.clear();
    map.supply_piles = (0..2 + lot.below(2))
        .map(|_| {
            let (x, y) = spot(&mut lot);
            (Vec2::from_int(x, y), 4_000 + 2_000 * lot.below(10))
        })
        .collect();
    let mut forces = Vec::new();
    for player in [0, 0, 1] {
        let (x, y) = spot(&mut lot);
        forces.push(Force::new(player, depot, x, y));
        forces.push(Force::new(player, truck, x + 14, y).times(n));
    }
    let mut w = stage_on(map, &[faction; 2], &[1, 1], forces).w;
    w.step();
    let piles: Vec<EntityId> = w.entities().filter(|e| e.resource > 0).map(|e| e.id).collect();
    let mut watch = Watch::default();
    for t in 0..secs * S {
        if t % (12 * S) == 0 {
            let player = PlayerId(lot.below(2) as u8);
            let units: Vec<EntityId> = all(&w, player, truck);
            let pile = piles[lot.below(piles.len() as i64) as usize];
            let some: Vec<EntityId> = units.iter().copied().filter(|_| lot.below(3) == 0).collect();
            if t == 0 {
                for p in [P0, P1] {
                    for u in all(&w, p, truck) {
                        let pile = piles[lot.below(piles.len() as i64) as usize];
                        w.submit(p, CommandKind::Gather { units: vec![u], pile });
                    }
                }
            } else if t == 120 * S {
                w.submit(P0, CommandKind::Sell { building: first(&w, P0, depot) });
            } else if lot.below(2) == 0 && !some.is_empty() {
                w.submit(player, CommandKind::Gather { units: some, pile });
            } else if !some.is_empty() {
                let target = Vec2::from_int(130 + lot.below(140), 130 + lot.below(140));
                w.submit(player, CommandKind::Move { units: some, target });
            }
            let idle: Vec<EntityId> =
                units.into_iter().filter(|&u| w.entity(u).unwrap().order == Order::Idle).collect();
            if !idle.is_empty() {
                w.submit(player, CommandKind::Gather { units: idle, pile });
            }
        }
        w.step();
        watch.look(&w);
    }
    let earned = w.stats(P0).earned + w.stats(P1).earned;
    (watch, earned)
}

/// Both sides the computer's, on a map of the game's.
fn matchup(map: &str, side: usize, secs: u32) -> (Watch, i64) {
    let mut setup: MatchSetup = skirmish([SIDES[side].0; 2], g2_sim::defs::START_CREDITS);
    setup.map = g2_maps::resolve(map).unwrap();
    setup.players.iter_mut().for_each(|p| p.ai = Some(AiLevel::Hard));
    let mut w = World::new(&setup, rules());
    let mut watch = Watch::default();
    while w.tick() < secs * S && w.winner().is_none() {
        w.step();
        watch.look(&w);
    }
    let earned = w.stats(P0).earned + w.stats(P1).earned;
    (watch, earned)
}

/// Runs `job` for each of `n` on six threads; the results in their order.
fn share<R: Send>(n: usize, job: impl Fn(usize) -> R + Sync) -> Vec<R> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= n {
                        return;
                    }
                    let r = job(i);
                    done.lock().unwrap().push((i, r));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}

fn report(what: &str, runs: &[(String, Watch, i64)]) {
    let sum = |k: usize| runs.iter().map(|r| r.1.halts[k]).sum::<u32>();
    let earned: i64 = runs.iter().map(|r| r.2).sum();
    println!(
        "{what}: {} halts of 10 s, {} with nobody of theirs at a dock, {} of 30 s; earned {earned}",
        sum(0),
        sum(1),
        sum(2)
    );
    if std::env::var("DETAIL").is_ok() {
        for (name, watch, _) in runs {
            watch.text.iter().for_each(|t| println!("  {name}: {t}"));
        }
    }
}

/// Whoever they meet and wherever they come from, collectors on their way get on, unless they queue
/// at a dock.
#[test]
fn collectors_get_on() {
    const SEEDS: usize = 12;
    let runs = share(SEEDS * SIDES.len(), |k| scene(k / SEEDS, (k % SEEDS) as u64, 240).0);
    let halts = runs.iter().enumerate().flat_map(|(k, w)| {
        let name = format!("{:?} {}", SIDES[k / SEEDS].0, k % SEEDS);
        w.text.iter().filter(|t| !t.starts_with("queues")).map(move |t| format!("{name}: {t}"))
    });
    let halts: Vec<String> = halts.collect();
    assert!(halts.is_empty(), "{} stood still:\n{}", halts.len(), halts.join("\n"));
}

/// `SEEDS=60 DETAIL=1 cargo test --release -p g2-maps --test collectors scenes -- --ignored --nocapture`.
#[test]
#[ignore = "prints, doesn't check"]
fn scenes() {
    let seeds: usize = std::env::var("SEEDS").map_or(60, |s| s.parse().unwrap());
    for (side, (faction, ..)) in SIDES.iter().enumerate() {
        let runs = share(seeds, |seed| {
            let (watch, earned) = scene(side, seed as u64, 240);
            (format!("{faction:?} {seed}"), watch, earned)
        });
        report(&format!("{faction:?}, {seeds} scenes of 4 min"), &runs);
    }
}

/// The same for the computer's matches on maps of the game's, each side against itself on Hard.
#[test]
#[ignore = "prints, doesn't check"]
fn matches() {
    const MAPS: [&str; 5] =
        ["zh:Tournament Desert", "gen:Alpine Assault", "zh:Winding River", "zh:Tournament City", "zh:Tournament Urban"];
    let all = share(MAPS.len() * SIDES.len(), |k| {
        let (map, side) = (MAPS[k % MAPS.len()], k / MAPS.len());
        let (watch, earned) = matchup(map, side, 720);
        (map.to_string(), watch, earned)
    });
    for (side, runs) in all.chunks(MAPS.len()).enumerate() {
        report(&format!("{:?}, {} matches of 12 min", SIDES[side].0, runs.len()), runs);
    }
}
