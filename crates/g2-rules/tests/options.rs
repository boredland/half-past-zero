//! What a match is set up with (`MatchOptions`, starts and colours) does what it says, and a replay
//! keeps it.

mod common;

use common::skirmish;
use g2_rules::rules;
use g2_sim::replay::DecodeError;
use g2_sim::{Faction, Fog, MatchOptions, PlayerId, Replay, Superweapons, World, verify_replay};

/// Whoever picked a start has it, the others those left over, bases and all.
#[test]
fn a_picked_start_is_where_the_base_stands() {
    let mut s = skirmish([Faction::Eu, Faction::Gla], 10_000);
    s.players[0].start = Some(1);
    let w = World::new(&s, rules());
    for (p, start) in [(PlayerId(0), 1), (PlayerId(1), 0)] {
        assert_eq!(w.start(p), Some(s.map.spawns[start]));
        let center = w.entities().find(|e| e.owner == Some(p)).unwrap();
        assert_eq!(center.pos, s.map.spawns[start]);
    }
}

/// Knowing the map shows the ground, not the enemy, and is still no more than that later on.
#[test]
fn a_known_map_shows_no_enemies() {
    let mut s = skirmish([Faction::Eu, Faction::Gla], 10_000);
    let far = s.map.spawns[1];
    let known = |s: &g2_sim::MatchSetup| {
        let mut w = World::new(s, rules());
        for _ in 0..30 {
            w.step();
        }
        let v = w.vision(PlayerId(0));
        (v.is_explored(far), v.is_visible(far), v.memory.len())
    };
    assert_eq!(known(&s), (false, false, 0));
    s.options.fog = Fog::Explored;
    assert_eq!(known(&s), (true, false, 0));
}

/// A replay keeps all of it and plays the same match; one that makes no sense is refused.
#[test]
fn a_replay_keeps_the_setup() {
    let mut s = skirmish([Faction::Eu, Faction::Gla], 10_000);
    s.options = MatchOptions { outages: false, superweapons: Superweapons::None, fog: Fog::Explored, speed: 150 };
    (s.players[0].start, s.players[1].colour) = (Some(1), Some(6));
    let mut w = World::new(&s, rules());
    for _ in 0..90 {
        w.step();
    }
    let replay = w.replay(&s);
    let back = Replay::decode(&replay.encode()).unwrap();
    assert_eq!(back, replay);
    assert_eq!((back.options, &back.players), (s.options, &s.players));
    assert_eq!(verify_replay(&back, s.map.clone(), rules()), Ok(w.state_hash()));

    assert!(back.check(&s.map, rules()).is_ok());
    for starts in [[Some(1), Some(1)], [Some(2), None]] {
        let mut bad = back.clone();
        (bad.players[0].start, bad.players[1].start) = (starts[0], starts[1]);
        assert!(bad.check(&s.map, rules()).is_err(), "{starts:?}");
    }
    let mut bad = back;
    bad.options.speed = 7;
    assert_eq!(Replay::decode(&bad.encode()), Err(DecodeError::BadTag(7)));
}
