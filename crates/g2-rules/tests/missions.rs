//! Missions: every objective and trigger kind on small missions of their own on Crater Ridge,
//! and win and loss. The campaign, on its imported maps, is tested in g2-maps.

use g2_rules::ids::*;
use g2_rules::{crater_ridge, rules};
use g2_sim::command::Aim;
use g2_sim::mission::{
    Action, Area, Campaign, Difficulty, Force, Goal, Mission, MissionId, NOBODY, Objective, Script, Side, Status,
    Trigger, What, When,
};
use g2_sim::world::Event;
use g2_sim::{AiLevel, CommandKind, Faction, Fx, MatchSetup, PlayerId, Rules, World};

const ME: PlayerId = PlayerId(0);
const S: u32 = g2_sim::TICKS_PER_SECOND;

/// The rules with `missions` in place of the campaign.
fn with(missions: Vec<Mission>) -> &'static Rules {
    Box::leak(Box::new(Rules { missions: Box::leak(missions.into_boxed_slice()), ..*rules() }))
}

const SIDES: &[Side] = &[
    Side { faction: Faction::Eu, credits: 0, ai: None, general: None, builds: None },
    Side { faction: Faction::Gla, credits: 0, ai: None, general: None, builds: None },
];

fn mission(forces: &'static [Force], objectives: &'static [Objective], triggers: &'static [Trigger]) -> Mission {
    Mission {
        key: "test",
        campaign: Campaign::HalfPastZero,
        name: "Test",
        map: "Crater Ridge",
        briefing: "",
        sides: SIDES,
        forces,
        objectives,
        triggers,
    }
}

/// A world of the only mission in `r`, every seat idle (no AI anywhere: the player is a
/// human, and the enemy has none until a trigger wakes it).
fn start(r: &'static Rules) -> (World, MatchSetup) {
    start_at(r, Difficulty::Normal)
}

fn start_at(r: &'static Rules, d: Difficulty) -> (World, MatchSetup) {
    let m = &r.missions[0];
    let s = m.setup(crater_ridge(), 1, None);
    (World::with_mission(&s, r, MissionId(0), d), s)
}

fn run_until(w: &mut World, ticks: u32) {
    while w.tick() < ticks && w.winner().is_none() {
        w.step();
    }
}

fn status(w: &World) -> Vec<Status> {
    w.mission().unwrap().objectives.clone()
}

/// A mission's forces are its only entities besides the map's; no skirmish base appears.
#[test]
fn forces_replace_the_skirmish_start() {
    static FORCES: [Force; 3] =
        [Force::new(0, EU_AEGIS, 80, 80), Force::new(0, EU_RANGER, 100, 100).times(5), Force::new(1, GLA_CC, 320, 320)];
    static OBJ: [Objective; 1] = [Objective { text: "", goal: Goal::Survive { ticks: 1_000 } }];
    let r = with(vec![mission(&FORCES, &OBJ, &[])]);
    let (w, _) = start(r);
    let owned: Vec<_> = w.entities().filter(|e| e.owner.is_some()).map(|e| (e.owner.unwrap(), e.def)).collect();
    assert_eq!(owned.len(), 7);
    assert_eq!(owned.iter().filter(|&&(o, d)| o == ME && d == EU_RANGER).count(), 5);
    assert!(!owned.iter().any(|&(_, d)| d == EU_CC || d == GLA_WORKER), "no skirmish start");
}

/// Survive: done on its tick, and the mission is won the same tick, the enemy out.
#[test]
fn surviving_wins() {
    static FORCES: [Force; 2] = [Force::new(0, EU_AEGIS, 80, 80), Force::new(1, GLA_CC, 320, 320)];
    static OBJ: [Objective; 1] = [Objective { text: "", goal: Goal::Survive { ticks: 10 * S } }];
    let r = with(vec![mission(&FORCES, &OBJ, &[])]);
    let (mut w, _) = start(r);
    run_until(&mut w, 20 * S);
    assert_eq!(w.tick(), 10 * S + 1);
    assert_eq!(status(&w), [Status::Done]);
    assert_eq!(w.mission().unwrap().result, Some(true));
    assert_eq!(w.winner(), Some(ME));
    assert!(w.player(PlayerId(1)).defeated);
    assert!(!w.entities().any(|e| e.owner == Some(PlayerId(1))), "the losing side's assets go");
}

/// Destroy a tagged target and destroy all of a kind: an Aegis tank parked next to an idle
/// rabble squad and a worker kills both; the tagged one first is its own objective.
#[test]
fn destroy_objectives_fire_when_their_targets_are_gone() {
    static FORCES: [Force; 3] = [
        Force::new(0, EU_AEGIS, 200, 200).times(3),
        Force::new(1, GLA_REBEL, 215, 200).tagged(7),
        Force::new(1, GLA_WORKER, 200, 215),
    ];
    static OBJ: [Objective; 2] = [
        Objective { text: "", goal: Goal::Destroy { tag: 7 } },
        Objective { text: "", goal: Goal::DestroyAll { owner: 1, what: What::Units } },
    ];
    let r = with(vec![mission(&FORCES, &OBJ, &[])]);
    let (mut w, _) = start(r);
    let mut first_done = None;
    while w.tick() < 120 * S && w.winner().is_none() {
        w.step();
        if first_done.is_none() && status(&w)[0] == Status::Done {
            first_done = Some(w.tick());
            assert!(w.entities().any(|e| e.owner == Some(PlayerId(1))), "the worker outlives the tagged squad");
        }
    }
    assert!(first_done.is_some());
    assert_eq!(status(&w), [Status::Done, Status::Done]);
    assert_eq!(w.winner(), Some(ME));
}

/// Protect: losing the protected unit fails the mission at once.
#[test]
fn losing_a_protected_unit_fails() {
    static FORCES: [Force; 3] = [
        Force::new(0, EU_DOZER, 200, 200).tagged(1),
        Force::new(0, EU_RANGER, 60, 60),
        Force::new(1, GLA_SCORPION, 215, 200).times(2),
    ];
    static OBJ: [Objective; 2] = [
        Objective { text: "", goal: Goal::Survive { ticks: 600 * S } },
        Objective { text: "", goal: Goal::Protect { tag: 1 } },
    ];
    let r = with(vec![mission(&FORCES, &OBJ, &[])]);
    let (mut w, _) = start(r);
    run_until(&mut w, 120 * S);
    assert_eq!(status(&w), [Status::Active, Status::Failed]);
    assert_eq!(w.mission().unwrap().result, Some(false));
    assert_eq!(w.winner(), Some(PlayerId(1)));
    assert!(w.player(ME).defeated);
}

/// A protected unit that lives is done along with the rest.
#[test]
fn protect_is_done_with_the_rest() {
    static FORCES: [Force; 2] = [Force::new(0, EU_DOZER, 80, 80).tagged(1), Force::new(1, GLA_CC, 320, 320)];
    static OBJ: [Objective; 2] = [
        Objective { text: "", goal: Goal::Protect { tag: 1 } },
        Objective { text: "", goal: Goal::Survive { ticks: 3 * S } },
    ];
    let r = with(vec![mission(&FORCES, &OBJ, &[])]);
    let (mut w, _) = start(r);
    run_until(&mut w, 10 * S);
    assert_eq!(status(&w), [Status::Done, Status::Done]);
    assert_eq!(w.winner(), Some(ME));
}

/// Reach, and the area trigger: a unit ordered into the area completes the objective and
/// fires the trigger; any unit counts for an untagged area, only the tagged one for a tagged.
#[test]
fn reaching_an_area_completes_and_triggers() {
    static FORCES: [Force; 3] = [
        Force::new(0, EU_RANGER, 100, 100).tagged(1),
        Force::new(0, EU_RANGER, 100, 120),
        Force::new(1, GLA_CC, 320, 320),
    ];
    const SPOT: Area = Area { at: (160, 100), radius: 10 };
    static OBJ: [Objective; 1] = [Objective { text: "", goal: Goal::Reach { area: SPOT, tag: Some(1) } }];
    static TRIG: [Trigger; 1] =
        [Trigger { when: When::Entered { player: 0, area: SPOT }, then: &[Action::Say("in the area")] }];
    let r = with(vec![mission(&FORCES, &OBJ, &TRIG)]);
    let (mut w, _) = start(r);
    let untagged = w.entities().filter(|e| e.def == EU_RANGER).nth(1).unwrap().id;
    let tagged = w.mission().unwrap().tagged(1).unwrap();
    w.submit(ME, CommandKind::Move { units: vec![untagged], target: g2_sim::Vec2::from_int(160, 100) });
    run_until(&mut w, 30 * S);
    let run = w.mission().unwrap();
    assert_eq!(run.said.iter().map(|&(_, s)| s).collect::<Vec<_>>(), ["in the area"]);
    assert_eq!(status(&w), [Status::Active], "only the tagged unit completes it");
    w.submit(ME, CommandKind::Move { units: vec![tagged], target: g2_sim::Vec2::from_int(160, 100) });
    run_until(&mut w, 60 * S);
    assert_eq!(w.winner(), Some(ME));
}

/// Timed, destroyed and objective triggers: each fires once, in order; spawned waves attack
/// where told, credits arrive, messages are said on their tick.
#[test]
fn triggers_fire_once_and_carry_out_their_actions() {
    // The tagged squad stands out of the tanks' sight until the wave's tick has passed.
    static FORCES: [Force; 3] = [
        Force::new(0, EU_AEGIS, 100, 100).times(2),
        Force::new(1, GLA_REBEL, 160, 100).tagged(3),
        Force::new(1, GLA_CC, 330, 330),
    ];
    static OBJ: [Objective; 2] = [
        Objective { text: "", goal: Goal::Destroy { tag: 3 } },
        Objective { text: "", goal: Goal::Survive { ticks: 200 * S } },
    ];
    static TRIG: [Trigger; 3] = [
        Trigger {
            when: When::At(5 * S),
            then: &[
                Action::Say("wave"),
                Action::Spawn { forces: &[Force::new(1, GLA_TECHNICAL, 330, 300).times(2)], route: &[(200, 200)] },
                Action::Credits { player: 0, amount: 1_234 },
            ],
        },
        Trigger { when: When::Destroyed(3), then: &[Action::Say("tag gone")] },
        Trigger { when: When::Done(0), then: &[Action::Say("objective done")] },
    ];
    let r = with(vec![mission(&FORCES, &OBJ, &TRIG)]);
    let (mut w, _) = start(r);
    let mut produced = Vec::new();
    while w.tick() < 6 * S {
        w.step();
        produced.extend(w.events().iter().filter_map(|e| match *e {
            Event::Produced { player, def, .. } => Some((w.tick() - 1, player, def)),
            _ => None,
        }));
    }
    assert_eq!(produced, [(5 * S, PlayerId(1), GLA_TECHNICAL), (5 * S, PlayerId(1), GLA_TECHNICAL)]);
    assert_eq!(w.player(ME).credits, 1_234);
    let wave: Vec<_> = w.entities().filter(|e| e.def == GLA_TECHNICAL).collect();
    assert!(wave.iter().all(|e| matches!(e.order, g2_sim::Order::AttackMove { .. })), "the wave attacks");
    assert!(w.mission().unwrap().tagged(3).is_some_and(|id| w.entity(id).is_some()));
    let tanks: Vec<_> = w.entities().filter(|e| e.def == EU_AEGIS).map(|e| e.id).collect();
    w.submit(ME, CommandKind::AttackMove { units: tanks, target: g2_sim::Vec2::from_int(150, 100) });
    run_until(&mut w, 120 * S);
    let said: Vec<_> = w.mission().unwrap().said.iter().map(|&(_, s)| s).collect();
    assert_eq!(said, ["wave", "tag gone", "objective done"]);
    let (t_gone, t_done) = (w.mission().unwrap().said[1].0, w.mission().unwrap().said[2].0);
    assert_eq!(t_gone, t_done, "an objective done and its trigger on the same tick");
    assert_eq!(w.player(ME).credits, 1_234, "a trigger fires once");
}

/// The player loses when nothing of theirs is left, or when they surrender.
#[test]
fn losing_everything_or_surrendering_loses() {
    static FORCES: [Force; 2] = [Force::new(0, EU_RANGER, 200, 200), Force::new(1, GLA_SCORPION, 212, 200).times(3)];
    static OBJ: [Objective; 1] = [Objective { text: "", goal: Goal::Survive { ticks: 600 * S } }];
    let r = with(vec![mission(&FORCES, &OBJ, &[])]);
    let (mut w, _) = start(r);
    run_until(&mut w, 120 * S);
    assert_eq!(w.winner(), Some(PlayerId(1)));
    let (mut w, _) = start(r);
    w.submit(ME, CommandKind::Surrender);
    run_until(&mut w, 10);
    assert_eq!(w.mission().unwrap().result, Some(false));
}

/// The enemy's units tagged `tag`'s squad, in spawn order.
fn squad(w: &World, tag: u8) -> Vec<g2_sim::EntityId> {
    w.mission().unwrap().squads.iter().find(|s| s.tag == Some(tag)).unwrap().units.clone()
}

/// A patrol loops its points: a technical pair passes near every point, and after the last
/// comes back to the first, over and over.
#[test]
fn a_patrol_loops_its_points() {
    const LOOP: &[(i64, i64)] = &[(200, 200), (300, 200), (300, 300)];
    static FORCES: [Force; 3] = [
        Force::new(0, EU_DOZER, 60, 60),
        Force::new(1, GLA_TECHNICAL, 200, 200).times(2).tagged(5).patrol(LOOP),
        Force::new(1, GLA_CC, 340, 60),
    ];
    static OBJ: [Objective; 1] = [Objective { text: "", goal: Goal::Survive { ticks: 1_000 * S } }];
    let r = with(vec![mission(&FORCES, &OBJ, &[])]);
    let (mut w, _) = start(r);
    let lead = squad(&w, 5)[0];
    // Which point the lead is at, each time it comes within 8 of one.
    let mut visits: Vec<usize> = Vec::new();
    while w.tick() < 300 * S {
        w.step();
        let at = w.entity(lead).unwrap().pos;
        let near = LOOP.iter().position(|&(x, y)| at.distance(g2_sim::Vec2::from_int(x, y)) <= g2_sim::Fx::from_int(8));
        if let Some(i) = near
            && visits.last() != Some(&i)
        {
            visits.push(i);
        }
    }
    assert!(visits.len() >= 7, "two laps and more in 5 minutes: {visits:?}");
    for pair in visits.windows(2) {
        assert_eq!(pair[1], (pair[0] + 1) % LOOP.len(), "in order, and round again: {visits:?}");
    }
}

/// A patrol fights what it meets on a leg (an attack-move): a recon squad standing on its
/// loop is destroyed.
#[test]
fn a_patrol_engages_on_its_way() {
    const LOOP: &[(i64, i64)] = &[(150, 200), (300, 200)];
    static FORCES: [Force; 3] = [
        Force::new(0, EU_RANGER, 230, 200).tagged(1),
        Force::new(1, GLA_TECHNICAL, 150, 200).times(2).tagged(5).patrol(LOOP),
        Force::new(1, GLA_CC, 340, 60),
    ];
    static OBJ: [Objective; 2] = [
        Objective { text: "", goal: Goal::Protect { tag: 1 } },
        Objective { text: "", goal: Goal::Survive { ticks: 1_000 * S } },
    ];
    let r = with(vec![mission(&FORCES, &OBJ, &[])]);
    let (mut w, _) = start(r);
    run_until(&mut w, 120 * S);
    assert_eq!(w.mission().unwrap().result, Some(false), "the patrol killed the squad in its way");
}

/// A guard holds its area: guards standing outside it walk in; guards that engage a squad
/// walking past break off once it is beyond the leash, and stand in the area again.
#[test]
fn a_guard_returns_to_its_area() {
    const POST: Area = Area { at: (200, 200), radius: 10 };
    static FORCES: [Force; 4] = [
        Force::new(0, EU_APC, 225, 200).tagged(1),
        Force::new(1, GLA_TECHNICAL, 200, 200).times(2).tagged(5).guard(POST),
        Force::new(1, GLA_TECHNICAL, 120, 320).tagged(6).guard(POST),
        Force::new(1, GLA_CC, 340, 60),
    ];
    static OBJ: [Objective; 1] = [Objective { text: "", goal: Goal::Survive { ticks: 1_000 * S } }];
    let r = with(vec![mission(&FORCES, &OBJ, &[])]);
    let (mut w, _) = start(r);
    let decoy = w.mission().unwrap().tagged(1).unwrap();
    let guards: Vec<_> = squad(&w, 5).into_iter().chain(squad(&w, 6)).collect();
    w.submit(ME, CommandKind::Move { units: vec![decoy], target: g2_sim::Vec2::from_int(390, 200) });
    let mut engaged = false;
    while w.tick() < 120 * S {
        w.step();
        engaged |= guards.iter().any(
            |&g| matches!(w.entity(g).unwrap().order, g2_sim::Order::AttackMove { engaged: Some(t), .. } if t == decoy),
        );
    }
    assert!(engaged, "the guards fought the passing squad");
    assert!(w.entity(decoy).is_some(), "and let it go once out of reach");
    for &g in &guards {
        let e = w.entity(g).unwrap();
        // Or up against those who fill it.
        let off = e.pos.distance(POST.centre());
        assert!(off < g2_sim::Fx::from_int(POST.radius + 4), "every guard in the area: {:?}", e.pos);
        assert_eq!(e.order, g2_sim::Order::Idle);
    }
}

/// An enemy waits at the edge of what guards go after: they drive up to him and fight, or stay at home, but
/// don't turn back and set off again for ever.
#[test]
fn guards_do_not_turn_in_circles() {
    const POST: Area = Area { at: (200, 200), radius: 25 };
    static OBJ: [Objective; 1] = [Objective { text: "", goal: Goal::Survive { ticks: 1_000 * S } }];
    let mut fought = 0;
    for apart in [40, 50, 60, 70, 80] {
        let forces = vec![
            Force::new(0, EU_AEGIS, POST.at.0 + apart, 200).tagged(1),
            Force::new(1, GLA_TECHNICAL, 200, 200).times(2).tagged(5).guard(POST),
            Force::new(1, GLA_RPG, 205, 195).tagged(5).guard(POST),
            Force::new(1, GLA_CC, 340, 60),
        ];
        let base = with(vec![mission(Vec::leak(forces), &OBJ, &[])]);
        // Nobody falls.
        let mut defs = base.defs.to_vec();
        defs.iter_mut().for_each(|d| d.hp *= 1_000);
        let r: &'static Rules = Box::leak(Box::new(Rules { defs: Vec::leak(defs), ..*base }));
        let (mut w, _) = start(r);
        let enemy = w.mission().unwrap().tagged(1).unwrap();
        let whole = w.entity(enemy).unwrap().hp;
        let guards = squad(&w, 5);
        run_until(&mut w, 20 * S);
        let mut driven = vec![Fx::ZERO; guards.len()];
        while w.tick() < 80 * S {
            let before: Vec<_> = guards.iter().map(|&g| w.entity(g).unwrap().pos).collect();
            w.step();
            for ((d, &g), p) in driven.iter_mut().zip(&guards).zip(before) {
                *d += w.entity(g).unwrap().pos.distance(p);
            }
        }
        assert!(driven.iter().all(|&d| d < Fx::from_int(40)), "{apart} away: {driven:?}");
        fought += (w.entity(enemy).unwrap().hp < whole) as u32;
    }
    assert!((1..5).contains(&fought), "fought {fought} of them: some are near enough, some are not");
}

/// A wave with a route walks it point by point, and its squad is done once the last is
/// reached (left to the seat's AI, if it has one).
#[test]
fn a_wave_walks_its_route() {
    const ROUTE: &[(i64, i64)] = &[(300, 100), (300, 300), (100, 300)];
    static FORCES: [Force; 2] = [Force::new(0, EU_DOZER, 60, 60), Force::new(1, GLA_CC, 340, 60)];
    static OBJ: [Objective; 1] = [Objective { text: "", goal: Goal::Survive { ticks: 1_000 * S } }];
    static TRIG: [Trigger; 1] = [Trigger {
        when: When::At(S),
        then: &[Action::Spawn { forces: &[Force::new(1, GLA_TECHNICAL, 200, 100).times(3)], route: ROUTE }],
    }];
    let r = with(vec![mission(&FORCES, &OBJ, &TRIG)]);
    let (mut w, _) = start(r);
    run_until(&mut w, 2 * S);
    let wave: Vec<_> = w.entities().filter(|e| e.def == GLA_TECHNICAL).map(|e| e.id).collect();
    let mut reached = 0;
    while w.tick() < 400 * S && reached < ROUTE.len() {
        w.step();
        let (x, y) = ROUTE[reached];
        if w.entity(wave[0]).unwrap().pos.distance(g2_sim::Vec2::from_int(x, y)) <= g2_sim::Fx::from_int(10) {
            reached += 1;
        }
    }
    assert_eq!(reached, ROUTE.len(), "every point in order");
    let end = w.tick() + 10 * S;
    run_until(&mut w, end);
    let s = &w.mission().unwrap().squads[0];
    assert_eq!(s.script, Script::Hold, "the route is done");
    assert!(!w.scripted(wave[0]));
}

/// Timed reinforcements: every period (scaled by the difficulty), as many times as set, its
/// gate standing.
#[test]
fn reinforcements_come_on_time() {
    static FORCES: [Force; 3] = [
        Force::new(0, EU_DOZER, 60, 60),
        Force::new(1, GLA_BARRACKS, 340, 340).tagged(9),
        Force::new(1, GLA_CC, 340, 60),
    ];
    static OBJ: [Objective; 1] = [Objective { text: "", goal: Goal::Survive { ticks: 1_000 * S } }];
    static TRIG: [Trigger; 1] = [Trigger {
        when: When::Every { from: 10 * S, every: 20 * S, times: 4, while_alive: Some(9) },
        then: &[Action::Spawn { forces: &[Force::new(1, GLA_REBEL, 300, 340)], route: &[] }],
    }];
    let r = with(vec![mission(&FORCES, &OBJ, &TRIG)]);
    let ticks = |d: Difficulty| {
        let (mut w, _) = start_at(r, d);
        let mut at = Vec::new();
        while w.tick() < 200 * S {
            w.step();
            at.extend(w.events().iter().filter(|e| matches!(e, Event::Produced { .. })).map(|_| w.tick() - 1));
        }
        at
    };
    assert_eq!(ticks(Difficulty::Normal), [10 * S, 30 * S, 50 * S, 70 * S]);
    assert_eq!(ticks(Difficulty::Hard), [10 * S, 25 * S, 40 * S, 55 * S], "three quarters of the wait");
    assert_eq!(ticks(Difficulty::Easy), [10 * S, 38 * S, 66 * S, 94 * S], "seven fifths of it");
}

/// Reinforcements stop when their gate falls.
#[test]
fn reinforcements_stop_with_their_gate() {
    static FORCES: [Force; 3] = [
        Force::new(0, EU_AEGIS, 60, 60).times(3),
        Force::new(1, GLA_ROCKET_SITE, 100, 60).tagged(9),
        Force::new(1, GLA_CC, 340, 340),
    ];
    static OBJ: [Objective; 1] = [Objective { text: "", goal: Goal::Survive { ticks: 1_000 * S } }];
    static TRIG: [Trigger; 1] = [Trigger {
        when: When::Every { from: 60 * S, every: 30 * S, times: 5, while_alive: Some(9) },
        then: &[Action::Spawn { forces: &[Force::new(1, GLA_REBEL, 300, 300)], route: &[] }],
    }];
    let r = with(vec![mission(&FORCES, &OBJ, &TRIG)]);
    let (mut w, _) = start(r);
    let site = w.mission().unwrap().tagged(9).unwrap();
    let tanks: Vec<_> = w.entities().filter(|e| e.def == EU_AEGIS).map(|e| e.id).collect();
    w.submit(ME, CommandKind::Attack { units: tanks, target: site });
    run_until(&mut w, 200 * S);
    assert!(w.entity(site).is_none(), "the tanks razed the site before the first reinforcement");
    assert_eq!(w.mission().unwrap().fired[0], 0, "and none came after");
}

/// The difficulty scales, from one place, the enemy's starting credits and credits a trigger
/// gives it, the size of the forces its triggers spawn, and nothing of the player's.
#[test]
fn difficulty_scales_the_enemy() {
    static SIDES2: [Side; 2] = [
        Side { faction: Faction::Eu, credits: 5_000, ai: None, general: None, builds: None },
        Side { faction: Faction::Gla, credits: 2_000, ai: None, general: None, builds: None },
    ];
    static FORCES: [Force; 2] = [Force::new(0, EU_DOZER, 60, 60), Force::new(1, GLA_CC, 340, 340)];
    static OBJ: [Objective; 1] = [Objective { text: "", goal: Goal::Survive { ticks: 1_000 * S } }];
    static TRIG: [Trigger; 1] = [Trigger {
        when: When::At(S),
        then: &[
            Action::Spawn {
                forces: &[Force::new(1, GLA_REBEL, 300, 300).times(5), Force::new(0, EU_RANGER, 100, 100).times(5)],
                route: &[],
            },
            Action::Credits { player: 1, amount: 1_000 },
            Action::Credits { player: 0, amount: 1_000 },
        ],
    }];
    let r = with(vec![Mission { sides: &SIDES2, ..mission(&FORCES, &OBJ, &TRIG) }]);
    let at = |d: Difficulty| {
        let (mut w, _) = start_at(r, d);
        run_until(&mut w, 2 * S);
        let count = |def| w.entities().filter(|e| e.def == def).count();
        (w.player(ME).credits, w.player(PlayerId(1)).credits, count(EU_RANGER), count(GLA_REBEL))
    };
    assert_eq!(at(Difficulty::Normal), (6_000, 3_000, 5, 5));
    assert_eq!(at(Difficulty::Easy), (6_000, 1_800, 5, 3));
    assert_eq!(at(Difficulty::Hard), (6_000, 4_200, 5, 7));
}

/// A side's build list limits what its seat may build and train, the AI's orders too.
#[test]
fn a_build_list_limits_the_seat() {
    static SIDES2: [Side; 2] = [
        Side { faction: Faction::Eu, credits: 0, ai: None, general: None, builds: None },
        Side { faction: Faction::Gla, credits: 5_000, ai: None, general: None, builds: Some(&[GLA_REBEL]) },
    ];
    static FORCES: [Force; 3] =
        [Force::new(0, EU_DOZER, 60, 60), Force::new(1, GLA_BARRACKS, 340, 300), Force::new(1, GLA_WORKER, 300, 340)];
    static OBJ: [Objective; 1] = [Objective { text: "", goal: Goal::Survive { ticks: 1_000 * S } }];
    let r = with(vec![Mission { sides: &SIDES2, ..mission(&FORCES, &OBJ, &[]) }]);
    let (w, _) = start(r);
    assert_eq!(w.offers_of(PlayerId(1), GLA_BARRACKS), [GLA_REBEL]);
    assert!(w.offers_of(PlayerId(1), GLA_WORKER).is_empty(), "builds nothing");
    assert_eq!(w.offers_of(ME, EU_DOZER), r.def(EU_DOZER).builds, "the player's are their faction's");
}

/// An idle seat plays from the moment a trigger wakes it: before, its credits stay unspent;
/// after, its AI builds with them. Its scripted squads keep their script.
#[test]
fn a_trigger_hands_a_seat_to_the_ai() {
    static SIDES2: [Side; 2] = [
        Side { faction: Faction::Eu, credits: 0, ai: None, general: None, builds: None },
        Side { faction: Faction::Gla, credits: 3_000, ai: None, general: None, builds: None },
    ];
    const LOOP: &[(i64, i64)] = &[(200, 300), (300, 200)];
    static FORCES: [Force; 4] = [
        Force::new(0, EU_DOZER, 60, 60),
        Force::new(1, GLA_CC, 320, 320),
        Force::new(1, GLA_WORKER, 300, 340),
        Force::new(1, GLA_REBEL, 200, 300).times(2).tagged(5).patrol(LOOP),
    ];
    static OBJ: [Objective; 1] = [Objective { text: "", goal: Goal::Survive { ticks: 1_000 * S } }];
    static TRIG: [Trigger; 1] =
        [Trigger { when: When::At(60 * S), then: &[Action::Wake { player: 1, level: AiLevel::Easy }] }];
    let r = with(vec![Mission { sides: &SIDES2, ..mission(&FORCES, &OBJ, &TRIG) }]);
    let (mut w, _) = start(r);
    run_until(&mut w, 59 * S);
    assert!(!w.is_ai(PlayerId(1)));
    assert_eq!(w.player(PlayerId(1)).credits, 3_000, "idle: nothing bought");
    run_until(&mut w, 120 * S);
    assert!(w.is_ai(PlayerId(1)));
    assert!(w.player(PlayerId(1)).credits < 3_000, "the AI spends");
    assert!(w.scripted(squad(&w, 5)[0]), "the patrol keeps patrolling");
}

/// `validate` checks the scripts: points on open ground clear of the mission's buildings, a
/// squad an order names, an enemy's armed units only, and a woken seat that was idle.
#[test]
fn validation_covers_scripts() {
    let check = |forces: &'static [Force], triggers: &'static [Trigger]| {
        static OBJ: [Objective; 1] = [Objective { text: "", goal: Goal::Survive { ticks: S } }];
        let m = mission(forces, &OBJ, triggers);
        g2_sim::mission::validate(rules(), &m, &crater_ridge())
    };
    static OK: [Force; 2] = [
        Force::new(0, EU_DOZER, 60, 60),
        Force::new(1, GLA_REBEL, 200, 200).tagged(5).patrol(&[(200, 200), (250, 250)]),
    ];
    assert_eq!(check(&OK, &[]), Ok(()));
    static OFF_MAP: [Force; 1] = [Force::new(1, GLA_REBEL, 200, 200).patrol(&[(200, 200), (900, 250)])];
    assert!(check(&OFF_MAP, &[]).is_err(), "a patrol point off the map");
    static IN_BUILDING: [Force; 2] = [
        Force::new(1, GLA_CC, 300, 300),
        Force::new(1, GLA_REBEL, 200, 200).guard(Area { at: (300, 300), radius: 20 }),
    ];
    assert!(check(&IN_BUILDING, &[]).is_err(), "a guard post inside a building");
    static ON_PILE: [Force; 1] = [Force::new(1, GLA_REBEL, 200, 200).along(&[(130, 60)])];
    assert!(check(&ON_PILE, &[]).is_err(), "a route point on a supply pile");
    static PLAYERS: [Force; 1] = [Force::new(0, EU_RANGER, 200, 200).patrol(&[(200, 200), (250, 250)])];
    assert!(check(&PLAYERS, &[]).is_err(), "the player's units take no script");
    static UNARMED: [Force; 1] = [Force::new(1, GLA_WORKER, 200, 200).patrol(&[(200, 200), (250, 250)])];
    assert!(check(&UNARMED, &[]).is_err(), "nor do unarmed ones");
    static ORDER: [Trigger; 1] = [Trigger {
        when: When::At(S),
        then: &[Action::Order { tag: 6, script: Script::Guard(Area { at: (200, 200), radius: 10 }) }],
    }];
    assert!(check(&OK, &ORDER).is_err(), "an order for a squad that doesn't exist");
    static WAKE: [Trigger; 1] =
        [Trigger { when: When::At(S), then: &[Action::Wake { player: 0, level: AiLevel::Easy }] }];
    assert!(check(&OK, &WAKE).is_err(), "the player's seat is not the mission's to wake");
    static GATE: [Trigger; 1] = [Trigger {
        when: When::Every { from: 0, every: S, times: 2, while_alive: Some(42) },
        then: &[Action::Say("")],
    }];
    assert!(check(&OK, &GATE).is_err(), "a gate tag that doesn't exist");
}

/// Destroy each: every tagged target has to go, and the count follows them.
#[test]
fn every_target_has_to_go() {
    static FORCES: [Force; 4] = [
        Force::new(0, EU_AEGIS, 200, 200).times(3),
        Force::new(1, GLA_REBEL, 215, 200).tagged(7),
        Force::new(1, GLA_REBEL, 185, 200).tagged(7),
        Force::new(1, GLA_CC, 340, 60),
    ];
    static OBJ: [Objective; 1] = [Objective { text: "", goal: Goal::DestroyEach { tag: 7 } }];
    let r = with(vec![mission(&FORCES, &OBJ, &[])]);
    let (mut w, _) = start(r);
    let mut counts = vec![w.objective_count(0)];
    while w.tick() < 120 * S && w.winner().is_none() {
        w.step();
        if counts.last() != Some(&w.objective_count(0)) {
            counts.push(w.objective_count(0));
        }
    }
    assert_eq!(counts.first(), Some(&Some((0, 2))));
    assert_eq!(counts.last(), Some(&Some((2, 2))));
    assert_eq!(w.winner(), Some(ME));
}

const ROAD: &[(i64, i64)] = &[(150, 200), (200, 250), (250, 250)];
const TOWN: Area = Area { at: (250, 250), radius: 30 };
static LORRIES: [Force; 2] =
    [Force::new(0, AOC_AID_TRUCK, 100, 150).times(4).tagged(3).convoy(ROAD), Force::new(1, GLA_CC, 340, 60)];
static BRING: [Objective; 1] = [Objective { text: "", goal: Goal::Deliver { tag: 3, area: TOWN, need: 3 } }];

/// The mission's sides with the coalition in the player's seat, whose convoys those are.
fn coalition(forces: &'static [Force], triggers: &'static [Trigger]) -> Mission {
    const SIDES: &[Side] = &[
        Side { faction: Faction::Aoc, credits: 0, ai: None, general: None, builds: None },
        Side { faction: Faction::Gla, credits: 0, ai: None, general: None, builds: None },
    ];
    Mission { sides: SIDES, ..mission(forces, &BRING, triggers) }
}

/// A convoy drives its road by itself, unarmed and the player's; enough of it there and it is
/// delivered.
#[test]
fn a_convoy_delivers_itself() {
    let r = with(vec![coalition(&LORRIES, &[])]);
    assert_eq!(g2_sim::mission::validate(r, &r.missions[0], &crater_ridge()), Ok(()));
    let (mut w, _) = start(r);
    assert_eq!(w.objective_count(0), Some((0, 3)));
    run_until(&mut w, 120 * S);
    assert_eq!(status(&w), [Status::Done]);
    assert_eq!(w.winner(), Some(ME));
}

/// With fewer left than are needed, it has failed.
#[test]
fn a_convoy_lost_fails() {
    static FORCES: [Force; 3] = [LORRIES[0], LORRIES[1], Force::new(1, GLA_SCORPION, 200, 230).times(6)];
    let r = with(vec![coalition(&FORCES, &[])]);
    let (mut w, _) = start(r);
    run_until(&mut w, 120 * S);
    assert_eq!(status(&w), [Status::Failed]);
    assert_eq!(w.mission().unwrap().result, Some(false));
}

/// A stun silences a seat's buildings, and no longer than it says; a trigger can come some time
/// after an objective is done.
#[test]
fn a_stun_silences_the_defences() {
    static FORCES: [Force; 3] =
        [Force::new(0, EU_DOZER, 60, 60), Force::new(1, GLA_ROCKET_SITE, 200, 230), Force::new(1, GLA_CC, 340, 60)];
    static OBJ: [Objective; 2] = [
        Objective { text: "", goal: Goal::Survive { ticks: 2 * S } },
        Objective { text: "", goal: Goal::Survive { ticks: 600 * S } },
    ];
    // The tank comes once the stun is on.
    const TANK: Trigger = Trigger {
        when: When::At(S),
        then: &[Action::Spawn { forces: &[Force::new(0, EU_AEGIS, 200, 200)], route: &[] }],
    };
    static LOUD: [Trigger; 1] = [TANK];
    static HUSH: [Trigger; 3] = [
        TANK,
        Trigger { when: When::At(0), then: &[Action::Stun { player: 1, ticks: 10 * S }] },
        Trigger { when: When::After { done: 0, ticks: 3 * S }, then: &[Action::Say("beep")] },
    ];
    let hurt_at = |triggers: &'static [Trigger]| {
        let r = with(vec![mission(&FORCES, &OBJ, triggers)]);
        let (mut w, _) = start(r);
        run_until(&mut w, S + 2);
        let tank = w.entities().find(|e| e.def == EU_AEGIS).unwrap().id;
        let whole = w.entity(tank).unwrap().hp;
        while w.tick() < 60 * S && w.entity(tank).is_some_and(|e| e.hp == whole) {
            w.step();
        }
        let said = w.mission().unwrap().said.first().map(|s| s.0);
        (w.tick(), said)
    };
    let (loud, _) = hurt_at(&LOUD);
    let (hushed, said) = hurt_at(&HUSH);
    assert!(loud < 8 * S, "it fires at {loud}");
    assert!((10 * S..60 * S).contains(&hushed), "held back until {hushed}");
    assert!(said.is_some_and(|t| (5 * S..=5 * S + 1).contains(&t)), "{said:?}");
}

/// What a convoy, a delivery and a stun need of their mission.
#[test]
fn validation_covers_convoys() {
    let check = |m: Mission| g2_sim::mission::validate(rules(), &m, &crater_ridge());
    static FEW: [Force; 1] = [Force::new(0, AOC_AID_TRUCK, 100, 150).times(2).tagged(3).convoy(ROAD)];
    assert!(check(coalition(&FEW, &[])).is_err(), "fewer set out than have to arrive");
    static SHORT: [Force; 1] = [Force::new(0, AOC_AID_TRUCK, 100, 150).times(4).tagged(3).convoy(&[(150, 200)])];
    assert!(check(coalition(&SHORT, &[])).is_err(), "it doesn't go there");
    static NOBODY: [Trigger; 1] = [Trigger { when: When::At(S), then: &[Action::Stun { player: 5, ticks: S }] }];
    assert!(check(coalition(&LORRIES, &NOBODY)).is_err(), "a stun for a seat that isn't there");
    static LATE: [Trigger; 1] = [Trigger { when: When::After { done: 4, ticks: S }, then: &[Action::Say("late")] }];
    assert!(check(coalition(&LORRIES, &LATE)).is_err(), "after an objective that isn't there");
}

/// Crater Ridge with an engine and two wagons on a straight line that ends, a station at 150 and
/// one at 300.
fn railway() -> g2_sim::MapDef {
    use g2_sim::train::{Point, TrainDef};
    use g2_sim::{Fx, Vec2};
    let point = |along: i64| Point { at: Vec2::from_int(40 + along, 200), along: Fx::from_int(along), under: false };
    let line = [0, 60, 150, 300].map(point).to_vec();
    let mut map = crater_ridge();
    map.trains = vec![TrainDef {
        line,
        cars: vec![Fx::from_int(5); 3],
        open: true,
        stations: vec![Fx::from_int(150), Fx::from_int(300)],
    }];
    map
}

const WAGON: u8 = 9;
static CREW: [Force; 3] =
    [Force::new(0, EU_RANGER, 160, 190).times(7), Force::new(0, EU_AEGIS, 160, 215), Force::new(1, GLA_CC, 340, 60)];
static RIDE: [Objective; 2] = [
    Objective { text: "", goal: Goal::Board { tag: WAGON } },
    Objective { text: "", goal: Goal::Survive { ticks: 600 * S } },
];
static TIMETABLE: [Trigger; 4] = [
    Trigger { when: When::At(S), then: &[Action::Train { train: 0, station: 0 }] },
    Trigger {
        when: When::Stopped { train: 0, station: 0 },
        then: &[Action::Ramps { train: 0, cars: &[1], def: EU_WAGON, tag: WAGON }],
    },
    Trigger { when: When::Done(0), then: &[Action::Train { train: 0, station: 1 }] },
    Trigger {
        when: When::Stopped { train: 0, station: 1 },
        then: &[Action::Unload { train: 0, cars: &[1], tag: WAGON }],
    },
];

/// A train comes when called, stops at its station, is loaded with men and vehicles alike, leaves
/// when it is full, and sets them down where it stops next; a replay does the same.
#[test]
fn a_train_takes_an_army_along() {
    let r = with(vec![mission(&CREW, &RIDE, &TIMETABLE)]);
    let map = railway();
    assert_eq!(g2_sim::mission::validate(r, &r.missions[0], &map), Ok(()));
    let s = r.missions[0].setup(map, 1, None);
    let mut w = World::with_mission(&s, r, MissionId(0), Difficulty::Normal);
    let before = w.trains()[0].along;
    run_until(&mut w, S);
    assert_eq!(w.trains()[0].along, before, "it waits to be called");
    run_until(&mut w, 30 * S);
    assert!(w.at_station(0, 0) && w.trains()[0].speed == g2_sim::Fx::ZERO);
    assert_eq!(w.objective_count(0), Some((0, 8)));
    let wagon = w.entities().find(|e| e.def == EU_WAGON).expect("its ramps are out").id;
    let army = |w: &World| -> Vec<_> {
        w.entities().filter(|e| e.def == EU_RANGER || e.def == EU_AEGIS).map(|e| e.id).collect()
    };
    assert_eq!(army(&w).len(), 8);
    // All but the tank: it stays.
    let men: Vec<_> = army(&w).into_iter().filter(|&u| w.entity(u).unwrap().def == EU_RANGER).collect();
    w.submit(ME, CommandKind::Garrison { units: men, container: wagon });
    run_until(&mut w, 60 * S);
    assert_eq!(w.objective_count(0), Some((7, 8)));
    assert!(w.at_station(0, 0), "one place is free");
    w.submit(ME, CommandKind::Garrison { units: army(&w), container: wagon });
    run_until(&mut w, 120 * S);
    assert_eq!(status(&w)[0], Status::Done);
    assert!(w.at_station(0, 1));
    assert!(!w.entities().any(|e| e.def == EU_WAGON), "its ramps are in");
    for u in army(&w) {
        let e = w.entity(u).unwrap();
        assert!(e.inside.is_none() && e.pos.x.to_f32() > 270.0, "{:?} at {:?}", r.def(e.def).name, e.pos);
    }
    assert_eq!(army(&w).len(), 8, "nobody falls under the train");
    assert_eq!(g2_sim::verify_replay(&w.replay(&s), s.map.clone(), r), Ok(w.state_hash()));
}

/// The computer in the player's seat gets on by itself.
#[test]
fn the_computer_takes_the_train() {
    let r = with(vec![mission(&CREW, &RIDE, &TIMETABLE)]);
    let s = r.missions[0].setup(railway(), 1, Some(AiLevel::Easy));
    let mut w = World::with_mission(&s, r, MissionId(0), Difficulty::Normal);
    run_until(&mut w, 120 * S);
    assert_eq!(status(&w)[0], Status::Done);
}

/// An area is clear when the enemy's soldiers, vehicles and buildings there are gone, whatever they
/// have elsewhere; and triggers can come between two objectives, or once a building is held.
#[test]
fn clearing_an_area_starts_the_clock() {
    const YARD: Area = Area { at: (200, 200), radius: 30 };
    static FORCES: [Force; 4] = [
        Force::new(0, EU_AEGIS, 180, 200).times(3),
        Force::new(1, GLA_REBEL, 215, 200).times(2),
        Force::new(1, GLA_REBEL, 330, 80),
        Force::new(1, GLA_CC, 340, 60),
    ];
    static OBJ: [Objective; 2] = [
        Objective { text: "", goal: Goal::Clear { owner: 1, area: YARD } },
        Objective { text: "", goal: Goal::Survive { ticks: 60 * S } },
    ];
    static TICKING: [Trigger; 1] =
        [Trigger { when: When::Between { done: 0, until: 1, every: 5 * S, times: 3 }, then: &[Action::Say("tick")] }];
    let r = with(vec![mission(&FORCES, &OBJ, &TICKING)]);
    let (mut w, _) = start(r);
    w.step();
    assert_eq!(status(&w)[0], Status::Active);
    run_until(&mut w, 50 * S);
    assert_eq!(status(&w)[0], Status::Done);
    assert_eq!(w.mission().unwrap().said.len(), 3);
}

/// Where the map has no start for a side, it starts at the first thing placed for it, in a replay
/// too; an ordinary match there is refused.
#[test]
fn a_mission_needs_no_starts() {
    let r = with(vec![mission(&CREW, &RIDE, &TIMETABLE)]);
    let mut map = railway();
    map.spawns.clear();
    assert_eq!(g2_sim::mission::validate(r, &r.missions[0], &map), Ok(()));
    let s = r.missions[0].setup(map, 1, None);
    let mut w = World::with_mission(&s, r, MissionId(0), Difficulty::Normal);
    assert_eq!(w.start(ME), Some(g2_sim::Vec2::from_int(160, 190)));
    run_until(&mut w, 5 * S);
    let mut replay = w.replay(&s);
    assert_eq!(replay.check(&s.map, r), Ok(()));
    replay.mission = None;
    assert!(replay.check(&s.map, r).is_err());
}

/// The battleships' three shells reach the far corner of the map, and then they load for 25 seconds.
#[test]
fn a_battleship_reaches_across_the_map() {
    static FORCES: [Force; 3] =
        [Force::new(0, EU_BATTLESHIP, 60, 60), Force::new(0, EU_RANGER, 80, 80), Force::new(1, GLA_CC, 330, 330)];
    static OBJ: [Objective; 1] = [Objective { text: "", goal: Goal::Survive { ticks: 600 * S } }];
    let r = with(vec![mission(&FORCES, &OBJ, &[])]);
    let (mut w, s) = start(r);
    w.step();
    let find = |w: &World, def| w.entities().find(|e| e.def == def).map(|e| (e.id, e.pos, e.hp)).unwrap();
    let ship = find(&w, EU_BATTLESHIP).0;
    let (_, at, whole) = find(&w, GLA_CC);
    let fire = |w: &mut World| {
        w.submit(ME, CommandKind::Ability { units: vec![ship], slot: 0, aim: Aim::Point(at) });
        let until = w.tick() + 20 * S;
        run_until(w, until);
        find(w, GLA_CC).2
    };
    let once = fire(&mut w);
    assert!(once < whole, "no shell got there");
    assert_eq!(fire(&mut w), once, "it is still loading");
    let until = w.tick() + 6 * S;
    run_until(&mut w, until);
    assert!(fire(&mut w) < once);
    assert_eq!(g2_sim::verify_replay(&w.replay(&s), s.map.clone(), r), Ok(w.state_hash()));
}

/// Ships that lie at anchor don't hold the field: without anyone ashore the mission is lost.
#[test]
fn ships_alone_do_not_hold_out() {
    static FORCES: [Force; 3] = [
        Force::new(0, EU_BATTLESHIP, 60, 60),
        Force::new(0, EU_RANGER, 300, 300),
        Force::new(1, GLA_SCORPION, 310, 300).times(3),
    ];
    static OBJ: [Objective; 1] = [Objective { text: "", goal: Goal::Survive { ticks: 600 * S } }];
    let r = with(vec![mission(&FORCES, &OBJ, &[])]);
    let (mut w, _) = start(r);
    run_until(&mut w, 60 * S);
    assert_eq!(w.mission().unwrap().result, Some(false));
}

/// The computer in the player's seat clears the road before the convoy comes: alone it would be lost.
#[test]
fn the_computer_sweeps_the_road() {
    static ROAD: [(i64, i64); 2] = [(200, 200), (320, 200)];
    static FORCES: [Force; 3] = [
        Force::new(0, EU_AEGIS, 90, 200).times(24),
        Force::new(1, GLA_SCORPION, 200, 205).times(4),
        Force::new(1, GLA_CC, 340, 60),
    ];
    static OBJ: [Objective; 1] =
        [Objective { text: "", goal: Goal::Deliver { tag: 4, area: Area { at: (320, 200), radius: 20 }, need: 3 } }];
    static LORRIES: [Trigger; 1] = [Trigger {
        when: When::At(60 * S),
        then: &[Action::Spawn {
            forces: &[Force::new(0, EU_AID_LORRY, 80, 200).times(4).tagged(4).convoy(&ROAD)],
            route: &[],
        }],
    }];
    let r = with(vec![mission(&FORCES, &OBJ, &LORRIES)]);
    let play = |ai| {
        let s = r.missions[0].setup(crater_ridge(), 1, ai);
        let mut w = World::with_mission(&s, r, MissionId(0), Difficulty::Normal);
        run_until(&mut w, 240 * S);
        w.mission().unwrap().result
    };
    assert_eq!(play(Some(AiLevel::Easy)), Some(true));
    assert_ne!(play(None), Some(true));
}

/// A mission hands out an upgrade, once however often it is given.
#[test]
fn an_upgrade_is_handed_out() {
    static FORCES: [Force; 2] = [Force::new(0, EU_SENTRY, 80, 80), Force::new(1, GLA_CC, 320, 320)];
    static OBJ: [Objective; 1] = [Objective { text: "", goal: Goal::Survive { ticks: 60 * S } }];
    const GUN: Action = Action::Upgrade { player: 0, name: "Sentry Drone Gun" };
    static GIVEN: [Trigger; 1] = [Trigger { when: When::At(1), then: &[GUN, GUN] }];
    let r = with(vec![mission(&FORCES, &OBJ, &GIVEN)]);
    let (mut w, _) = start(r);
    assert!(w.player(ME).upgrades.is_empty());
    run_until(&mut w, 5);
    assert_eq!(w.player(ME).upgrades.len(), 1);
    static WRONG: [Trigger; 1] =
        [Trigger { when: When::At(1), then: &[Action::Upgrade { player: 0, name: "Bigger Hats" }] }];
    let m = mission(&FORCES, &OBJ, &WRONG);
    assert!(g2_sim::mission::validate(r, &m, &crater_ridge()).is_err());
}

/// The enemy's reinforcements come more often the harder it is; the player's own always as written.
#[test]
fn help_comes_as_often_on_every_difficulty() {
    static FORCES: [Force; 3] =
        [Force::new(0, EU_CC, 80, 80), Force::new(1, GLA_CC, 320, 320), Force::new(1, GLA_ROCKET_SITE, 340, 280)];
    static OBJ: [Objective; 1] = [Objective { text: "", goal: Goal::Survive { ticks: 600 * S } }];
    const fn every(then: &'static [Action]) -> Trigger {
        Trigger { when: When::Every { from: 0, every: 20 * S, times: 50, while_alive: None }, then }
    }
    static BOTH: [Trigger; 2] = [
        every(&[Action::Spawn { forces: &[Force::new(0, EU_RANGER, 100, 60)], route: &[] }]),
        every(&[Action::Spawn { forces: &[Force::new(1, GLA_REBEL, 300, 340)], route: &[] }]),
    ];
    let r = with(vec![mission(&FORCES, &OBJ, &BOTH)]);
    let count = |d| {
        let (mut w, _) = start_at(r, d);
        run_until(&mut w, 90 * S);
        [EU_RANGER, GLA_REBEL].map(|def| w.entities().filter(|e| e.def == def).count())
    };
    let [easy, hard] = [Difficulty::Easy, Difficulty::Hard].map(count);
    assert_eq!(easy[0], hard[0]);
    assert!(easy[1] < hard[1], "{easy:?} {hard:?}");
}

/// The computer in the player's seat sends the others ahead and the commando to lay the charge, and
/// then takes them where they are to go.
#[test]
fn the_computer_brings_the_commando_through() {
    static FORCES: [Force; 6] = [
        Force::new(0, EU_COMMANDO, 100, 200).tagged(1),
        Force::new(0, EU_SNIPER, 106, 204).times(3),
        Force::new(1, GLA_BARRACKS, 200, 200).tagged(2),
        Force::new(1, GLA_REBEL, 190, 210).times(2),
        Force::new(1, GLA_CC, 340, 60),
        Force::new(0, EU_SENTRY, 100, 190),
    ];
    static OBJ: [Objective; 3] = [
        Objective { text: "", goal: Goal::Destroy { tag: 2 } },
        Objective { text: "", goal: Goal::Reach { area: Area { at: (260, 220), radius: 10 }, tag: Some(1) } },
        Objective { text: "", goal: Goal::Protect { tag: 1 } },
    ];
    let r = with(vec![mission(&FORCES, &OBJ, &[])]);
    let s = r.missions[0].setup(crater_ridge(), 1, Some(AiLevel::Normal));
    let mut w = World::with_mission(&s, r, MissionId(0), Difficulty::Normal);
    run_until(&mut w, 240 * S);
    assert_eq!(status(&w), [Status::Done; 3]);
}

/// Silos that are nobody's are neither fired at nor lost: whoever has been taught goes in and takes
/// them, here the computer in the player's seat, once their guard is dead.
#[test]
fn silos_are_taken_not_shot() {
    static FORCES: [Force; 6] = [
        Force::new(0, EU_CC, 60, 60),
        Force::new(0, EU_AEGIS, 200, 190).times(6),
        Force::new(0, EU_RANGER, 170, 200).times(3),
        Force::new(1, GLA_REBEL, 260, 205).times(2),
        Force::new(NOBODY, ROCKET_SILO, 260, 230).tagged(4),
        Force::new(1, GLA_CC, 340, 60),
    ];
    static OBJ: [Objective; 2] = [
        Objective { text: "", goal: Goal::Take { tag: 4 } },
        Objective { text: "", goal: Goal::Before { ticks: 300 * S } },
    ];
    static TAUGHT: [Trigger; 1] =
        [Trigger { when: When::At(1), then: &[Action::Upgrade { player: 0, name: "Capture Building" }] }];
    let r = with(vec![mission(&FORCES, &OBJ, &TAUGHT)]);
    let s = r.missions[0].setup(crater_ridge(), 7, Some(AiLevel::Normal));
    let mut w = World::with_mission(&s, r, MissionId(0), Difficulty::Normal);
    run_until(&mut w, 30 * S);
    assert_eq!(w.objective_left(1), Some(270 * S), "the clock shows what is left");
    while w.tick() < 290 * S && w.mission().unwrap().result.is_none() {
        w.step();
    }
    assert_eq!(status(&w), [Status::Done, Status::Done]);
    let silo = w.entities().find(|e| e.def == ROCKET_SILO).unwrap();
    assert_eq!((silo.owner, silo.hp), (Some(ME), r.def(ROCKET_SILO).hp), "taken whole");
}

/// Too late is lost.
#[test]
fn the_deadline_fails() {
    static FORCES: [Force; 3] = [
        Force::new(0, EU_CC, 60, 60),
        Force::new(NOBODY, ROCKET_SILO, 260, 230).tagged(4),
        Force::new(1, GLA_CC, 340, 60),
    ];
    static OBJ: [Objective; 2] = [
        Objective { text: "", goal: Goal::Take { tag: 4 } },
        Objective { text: "", goal: Goal::Before { ticks: 20 * S } },
    ];
    let r = with(vec![mission(&FORCES, &OBJ, &[])]);
    let (mut w, _) = start(r);
    run_until(&mut w, 19 * S);
    assert_eq!(status(&w), [Status::Active, Status::Active]);
    run_until(&mut w, 21 * S);
    assert_eq!(w.mission().unwrap().result, Some(false));
}

/// A village without an owner joins whoever calls on it, buildings and tanks alike, and works.
#[test]
fn a_village_joins() {
    static FORCES: [Force; 5] = [
        Force::new(0, EU_FOX, 60, 60),
        Force::new(NOBODY, GLA_BARRACKS, 200, 200).tagged(4),
        Force::new(NOBODY, GLA_SCORPION, 220, 220).times(3).tagged(4),
        Force::new(1, GLA_CC, 340, 60),
        Force::new(1, GLA_REBEL, 215, 235),
    ];
    static OBJ: [Objective; 1] = [Objective { text: "", goal: Goal::Survive { ticks: 600 * S } }];
    static JOIN: [Trigger; 1] = [Trigger {
        when: When::At(20 * S),
        then: &[Action::Join { tag: 4, player: 0 }, Action::Credits { player: 0, amount: 1_000 }],
    }];
    let r = with(vec![mission(&FORCES, &OBJ, &JOIN)]);
    let (mut w, s) = start(r);
    let mine = |w: &World| w.entities().filter(|e| e.owner == Some(ME) && e.def != EU_FOX && e.hp > 0).count();
    run_until(&mut w, 19 * S);
    assert_eq!(mine(&w), 0);
    let whole = |w: &World| {
        w.entities().filter(|e| [GLA_BARRACKS, GLA_SCORPION].contains(&e.def) && e.hp == r.def(e.def).hp).count()
    };
    assert_eq!(whole(&w), 4, "nobody fires at it");
    run_until(&mut w, 21 * S);
    assert_eq!(mine(&w), 4);
    let hut = w.entities().find(|e| e.def == GLA_BARRACKS).unwrap().id;
    w.submit(ME, CommandKind::Train { producer: hut, def: GLA_REBEL });
    run_until(&mut w, 60 * S);
    assert!(w.entities().any(|e| e.def == GLA_REBEL && e.owner == Some(ME)));
    assert_eq!(g2_sim::verify_replay(&w.replay(&s), s.map.clone(), r), Ok(w.state_hash()));
}

/// A town's opinion falls by itself and loses the mission at nothing; a statue on the ground and the
/// first tower raise it, and with the last statue gone it is settled.
#[test]
fn a_town_makes_up_its_mind() {
    static FORCES: [Force; 6] = [
        Force::new(0, EU_DOZER, 60, 60),
        Force::new(0, EU_AEGIS, 300, 170).times(4),
        Force::new(0, EU_AEGIS, 200, 176).times(4),
        Force::new(1, GLA_STATUE, 200, 200).tagged(1),
        Force::new(1, GLA_STATUE, 300, 200).tagged(1),
        Force::new(1, GLA_CC, 340, 60),
    ];
    static OBJ: [Objective; 2] = [
        Objective { text: "", goal: Goal::Opinion { statues: 1, tower: EU_POWER } },
        Objective { text: "", goal: Goal::Survive { ticks: 3_600 * S } },
    ];
    static SAYS: [Trigger; 2] = [
        Trigger { when: When::Disliked(30), then: &[Action::Say("low")] },
        Trigger { when: When::Fallen { tag: 1, n: 1 }, then: &[Action::Say("one")] },
    ];
    let r = with(vec![mission(&FORCES, &OBJ, &SAYS)]);
    let points = |w: &World| w.mission().unwrap().opinion.unwrap().points;
    let (mut w, _) = start(r);
    assert_eq!((points(&w), w.objective_count(0)), (50, Some((50, 100))));
    // Left alone it goes down, and says so on the way.
    while w.winner().is_none() && w.tick() < 1_800 * S {
        let before = points(&w);
        w.step();
        assert!(points(&w) <= before);
    }
    assert_eq!((status(&w)[0], w.mission().unwrap().result), (Status::Failed, Some(false)));
    assert_eq!(w.mission().unwrap().said.iter().map(|s| s.1).collect::<Vec<_>>(), ["low"]);

    let (mut w, _) = start(r);
    let statues: Vec<_> = w.entities().filter(|e| e.def == GLA_STATUE).map(|e| e.id).collect();
    let tanks: Vec<_> = w.entities().filter(|e| e.def == EU_AEGIS).map(|e| e.id).collect();
    for (i, &target) in statues.iter().enumerate() {
        w.submit(ME, CommandKind::Attack { units: tanks.clone(), target });
        let mut before = 0;
        while w.entity(target).is_some() && w.tick() < 300 * S {
            before = points(&w);
            w.step();
        }
        w.step();
        if i == 0 {
            assert!((before + 20..=before + 22).contains(&points(&w)), "{before} to {}", points(&w));
        }
    }
    assert_eq!(status(&w), [Status::Done, Status::Active]);
}

/// Whoever is to be stopped is heard, and so seen, until the radios go off; one of them at the way
/// out loses the mission, and with all of them gone in time it is won.
#[test]
fn nobody_gets_out() {
    const ROAD: &[(i64, i64)] = &[(200, 200), (300, 200)];
    const OUT: &[Area] = &[Area { at: (300, 200), radius: 20 }];
    static FORCES: [Force; 1] = [Force::new(0, EU_DOZER, 60, 60)];
    static LORRY: [Trigger; 1] = [Trigger {
        when: When::At(S),
        then: &[Action::Spawn { forces: &[Force::new(1, GLA_GENERATOR, 100, 200).convoy(ROAD)], route: &[] }],
    }];
    static GUARD: [Force; 2] = [Force::new(0, EU_DOZER, 60, 60), Force::new(0, EU_AEGIS, 200, 190).times(6)];
    static OBJ: [Objective; 1] =
        [Objective { text: "", goal: Goal::Stop { owner: 1, exits: OUT, after: 5 * S, radios: 3 * S } }];
    let r = with(vec![mission(&FORCES, &OBJ, &LORRY), mission(&GUARD, &OBJ, &LORRY)]);
    for m in r.missions {
        assert_eq!(g2_sim::mission::validate(r, m, &crater_ridge()), Ok(()));
    }
    let (mut w, _) = start(r);
    run_until(&mut w, 2 * S + 5);
    let lorry = w.entities().find(|e| e.def == GLA_GENERATOR).expect("on its way");
    assert!(w.sees(PlayerId(0), lorry), "by radio, far from anybody");
    run_until(&mut w, 8 * S);
    let lorry = w.entities().find(|e| e.def == GLA_GENERATOR).unwrap();
    assert!(!w.sees(PlayerId(0), lorry), "the radio is off");
    run_until(&mut w, 60 * S);
    assert_eq!(w.mission().unwrap().result, Some(false));

    let s = r.missions[1].setup(crater_ridge(), 1, None);
    let mut w = World::with_mission(&s, r, MissionId(1), Difficulty::Normal);
    run_until(&mut w, 60 * S);
    assert_eq!(w.mission().unwrap().result, Some(true));
}

/// A cannon without power is an objective done; with it, it fires at what its seat sees in its area,
/// and at nothing outside it.
#[test]
fn a_cannon_fires_while_it_has_power() {
    const NEAR: Area = Area { at: (300, 300), radius: 60 };
    static FIRE: [Trigger; 1] = [Trigger {
        when: When::Every { from: S, every: S, times: 2_000, while_alive: None },
        then: &[Action::Fire { player: 1, area: NEAR }],
    }];
    static OBJ: [Objective; 2] = [
        Objective { text: "", goal: Goal::Outage { owner: 1 } },
        Objective { text: "", goal: Goal::Survive { ticks: 3_600 * S } },
    ];
    const BASE: [Force; 4] = [
        Force::new(1, EU_ORBITAL_CANNON, 340, 100),
        Force::new(1, EU_POWER, 340, 200),
        Force::new(1, EU_POWER, 340, 230),
        Force::new(0, APA_CC, 60, 330),
    ];
    // One who sees them, unarmed.
    const EYE: Force = Force::new(1, EU_DOZER, 300, 330);
    static THERE: [Force; 6] = [BASE[0], BASE[1], BASE[2], BASE[3], EYE, Force::new(0, APA_CRANE, 300, 300).times(2)];
    static AWAY: [Force; 6] = [BASE[0], BASE[1], BASE[2], BASE[3], EYE, Force::new(0, APA_CRANE, 200, 300).times(2)];
    static DARK: [Force; 3] = [BASE[0], BASE[3], EYE];
    let side = |m: Mission| Mission {
        sides: Box::leak(Box::new([
            Side { faction: Faction::Apa, credits: 0, ai: None, general: None, builds: None },
            Side { faction: Faction::Eu, credits: 0, ai: None, general: None, builds: None },
        ])),
        ..m
    };
    let fired = |forces: &'static [Force]| {
        let r = with(vec![side(mission(forces, &OBJ, &FIRE))]);
        let (mut w, _) = start(r);
        let slot = w.powers_of(PlayerId(1)).iter().position(|p| p.as_ref().is_some_and(|p| p.name == "Orbital Cannon"));
        let mut at = None;
        while at.is_none() && w.tick() < 300 * S {
            let ready = slot.is_some_and(|s| w.power_wait(PlayerId(1), s as u8) == Some(0));
            w.step();
            let still = slot.is_some_and(|s| w.power_wait(PlayerId(1), s as u8) == Some(0));
            at = (ready && !still).then_some(w.tick() / S);
        }
        (at.is_some(), status(&w)[0])
    };
    assert_eq!(fired(&THERE), (true, Status::Active));
    assert_eq!(fired(&AWAY), (false, Status::Active));
    assert_eq!(fired(&DARK), (false, Status::Done));
}
