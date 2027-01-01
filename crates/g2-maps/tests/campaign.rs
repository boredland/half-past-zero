//! The campaign: every mission valid on its map, its bases powered, and won by the `Normal` AI in the player's seat
//! on Easy and Normal.

use std::io::Write;

use g2_rules::rules;
use g2_sim::mission::{Action, Difficulty, Goal};
use g2_sim::{AiLevel, PlayerId, World};

const S: u32 = g2_sim::TICKS_PER_SECOND;

/// Whether the player wins mission `key` at `d` with the AI at `level` in their seat, and the
/// second it ends (35 minutes at most).
fn play(key: &str, d: Difficulty, level: AiLevel) -> (Option<bool>, u32) {
    play_seed(key, d, level, 1)
}

fn play_seed(key: &str, d: Difficulty, level: AiLevel, seed: u64) -> (Option<bool>, u32) {
    let r = rules();
    let id = r.find_mission(key).unwrap();
    let m = r.mission(id);
    let s = m.setup(g2_maps::resolve(m.map).unwrap(), seed, Some(level));
    let mut w = World::with_mission(&s, r, id, d);
    while w.winner().is_none() && w.tick() < 35 * 60 * S {
        w.step();
    }
    let run = w.mission().unwrap();
    assert!(run.fired.iter().any(|&f| f > 0), "{key}: its triggers fire");
    (run.result, w.tick() / S)
}

/// Every mission's forces, goals and triggers fit its map, and no side starts short of power.
#[test]
fn the_campaign_is_valid_and_powered() {
    let r = rules();
    let mut wrong = Vec::new();
    for m in r.missions {
        let map = g2_maps::resolve(m.map).unwrap();
        wrong.extend(g2_sim::mission::validate(r, m, &map).err());
        let s = m.setup(map, 1, None);
        let w = World::with_mission(&s, r, r.find_mission(m.key).unwrap(), Difficulty::Normal);
        for (i, p) in w.players().iter().enumerate() {
            if p.power_drain > p.power_supply {
                wrong.push(format!("{}: seat {i} has {} power for {}", m.name, p.power_supply, p.power_drain));
            }
        }
        assert!(!m.triggers.iter().flat_map(|t| t.then).any(|a| matches!(a, Action::Say(""))));
        assert!(m.objectives.iter().any(|o| !matches!(o.goal, Goal::Protect { .. })));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The `Normal` AI in the player's seat wins every mission on Easy and Normal; Hard is played
/// and reported, not required. Each seed's course is fixed, but any change of the rules may turn one into
/// another: a mission lost is played with two more, and has to be won with both.
#[test]
fn the_normal_ai_wins_every_mission() {
    let runs: Vec<_> = rules()
        .missions
        .iter()
        .flat_map(|m| Difficulty::ALL.map(|d| (m.key, d, std::thread::spawn(move || play(m.key, d, AiLevel::Normal)))))
        .collect();
    let (mut lost, mut again) = (Vec::new(), Vec::new());
    for (key, d, run) in runs {
        let (result, secs) = run.join().unwrap();
        println!("{key} on {}: {result:?} at {}:{:02}", d.name(), secs / 60, secs % 60);
        if d == Difficulty::Hard || result == Some(true) {
            continue;
        }
        let won = |seed| play_seed(key, d, AiLevel::Normal, seed).0 == Some(true);
        if won(2) && won(3) {
            again.push(format!("{key} on {}", d.name()));
        } else {
            lost.push(format!("{key} on {}", d.name()));
        }
    }
    // Past the test harness, which keeps what a passing test prints to itself.
    let names = if again.is_empty() { "none".into() } else { again.join(", ") };
    writeln!(std::io::stderr(), "missions lost with seed 1 and won with 2 and 3: {names}").unwrap();
    assert!(lost.is_empty(), "not won: {}", lost.join(", "));
}

/// These missions are meant to take some thought: the `Easy` AI, which sends whoever is
/// idle straight at the enemy, wins none of them on Normal or Hard within ten minutes.
#[test]
fn a_rush_does_not_win_the_later_missions() {
    let runs: Vec<_> = [
        "youve-got-mail",
        "signed-for",
        "strait-talk",
        "aid-and-abet",
        "mind-the-gap",
        "meals-on-wheels",
        "snow-business",
        "oils-well",
        "fresh-air",
    ]
    .into_iter()
    .flat_map(|key| {
        [Difficulty::Normal, Difficulty::Hard]
            .map(|d| (key, d, std::thread::spawn(move || play(key, d, AiLevel::Easy))))
    })
    .collect();
    let mut won = Vec::new();
    for (key, d, run) in runs {
        let (result, secs) = run.join().unwrap();
        println!("{key} on {}: {result:?} at {}:{:02}", d.name(), secs / 60, secs % 60);
        if result == Some(true) && secs < 10 * 60 {
            won.push(format!("{key} on {}", d.name()));
        }
    }
    assert!(won.is_empty(), "rushed: {}", won.join(", "));
}

/// No supply center is begun where an enemy stands, seen or not: in Burnt Orchards the AI once spent the villagers'
/// 8,000 credits on five stashes at the enemy's door, each shot within a second.
#[test]
fn no_supply_center_goes_up_at_the_enemys_door() {
    let r = rules();
    let id = r.find_mission("burnt-orchards").unwrap();
    let m = r.mission(id);
    let s = m.setup(g2_maps::resolve(m.map).unwrap(), 1, Some(AiLevel::Normal));
    let mut w = World::with_mission(&s, r, id, Difficulty::Normal);
    let mut sites = std::collections::BTreeSet::new();
    let mut lost = 0;
    while w.winner().is_none() && w.tick() < 10 * 60 * S {
        w.step();
        let standing = |id| w.entity(id).is_some_and(|e| e.hp > 0);
        lost += sites.iter().filter(|&&id| !standing(id)).count();
        sites = w
            .entities()
            .filter(|e| e.owner == Some(PlayerId(0)) && !e.is_complete() && r.def(e.def).name == "GLA Supply Stash")
            .map(|e| e.id)
            .collect();
    }
    assert!(lost <= 1, "{lost} stashes shot before they stood");
}
