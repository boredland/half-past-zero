//! What a match leaves to chance: the sides of those who play a random one, and the starts nobody
//! picked. Drawn as the match starts, on the machine that starts it, so its setup names everything
//! and a replay or another player's machine has nothing left to draw.

use g2_sim::rng::Pcg32;
use g2_sim::{AiLevel, Faction, GeneralId, MapDef, PlayerSetup, Vec2};

use crate::lobby::Pick;
use crate::models::TEAM_PALETTE;

/// Dice that fall otherwise every time.
pub fn dice() -> Pcg32 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static THROWS: AtomicU64 = AtomicU64::new(0);
    let now = crate::platform::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    Pcg32::new(now, THROWS.fetch_add(1, Ordering::Relaxed))
}

/// Everything one can play: each faction, plain and as each of its generals.
fn sides() -> Vec<(Faction, Option<GeneralId>)> {
    let generals = g2_rules::rules().generals.iter().enumerate();
    let generals = generals.map(|(i, g)| (g.faction, Some(GeneralId(i as u16))));
    Faction::ALL.into_iter().map(|f| (f, None)).chain(generals).collect()
}

/// The colour each of `rows` has as far as it is known: the one picked, else the one its side gets.
/// A random side without a pick shows none yet.
pub fn colours(rows: &[(Pick, Option<u8>)]) -> Vec<Option<usize>> {
    let known = |r: &&(Pick, Option<u8>)| !r.0.random || r.1.is_some();
    let mut slots = crate::models::team_slots(rows.iter().filter(known).map(|&(p, c)| (p.faction, c))).into_iter();
    rows.iter().map(|r| if known(&r) { slots.next() } else { None }).collect()
}

/// Gives those who play a random side one. Everyone's colour is settled with it, so whoever had one
/// before keeps it.
pub fn draw_sides(players: &mut [PlayerSetup], random: &[bool], dice: &mut Pcg32) {
    if !random.contains(&true) {
        return;
    }
    let picks = players.iter().zip(random);
    let picks = picks.map(|(p, &random)| (Pick { faction: p.faction, general: p.general, random }, p.colour));
    let shown = colours(&picks.collect::<Vec<_>>());
    let mut taken = [false; TEAM_PALETTE.len()];
    shown.iter().flatten().for_each(|&i| taken[i] = true);
    let all = sides();
    for ((p, &random), colour) in players.iter_mut().zip(random).zip(shown) {
        if random {
            (p.faction, p.general) = all[dice.below(all.len() as u32) as usize];
        }
        let colour = colour.unwrap_or_else(|| {
            let own = p.faction as usize;
            if taken[own] { taken.iter().position(|t| !t).unwrap_or(own) } else { own }
        });
        taken[colour] = true;
        p.colour = Some(colour as u8);
    }
}

/// Gives those without a start one of the map's: allies near each other and, where there are teams,
/// each side far from its enemies; else any. The onslaught comes last, far from everyone, or
/// without one if none is left.
pub fn draw_starts(players: &mut [PlayerSetup], map: &MapDef, dice: &mut Pcg32) {
    let mut order: Vec<usize> = (0..players.len()).filter(|&i| players[i].start.is_none()).collect();
    for i in (1..order.len()).rev() {
        order.swap(i, dice.below(i as u32 + 1) as usize);
    }
    let waves = |p: &PlayerSetup| p.ai == Some(AiLevel::Onslaught);
    order.sort_by_key(|&i| waves(&players[i]));
    let teams = players.iter().any(|p| p.team != 0);
    for i in order {
        let free = |s: &usize| players.iter().all(|p| p.start != Some(*s as u8));
        let free: Vec<usize> = (0..map.spawns.len()).filter(free).collect();
        if free.is_empty() {
            return;
        }
        let me = &players[i];
        let there = |allies: bool| -> Vec<Vec2> {
            let ally = |p: &PlayerSetup| me.team != 0 && p.team == me.team;
            players.iter().filter(|p| ally(p) == allies).filter_map(|p| Some(map.spawns[p.start? as usize])).collect()
        };
        let (allies, enemies) = (there(true), there(false));
        let gap = |s: usize, to: &[Vec2]| to.iter().map(|t| t.distance(map.spawns[s])).min();
        let start = if !allies.is_empty() {
            free.iter().copied().min_by_key(|&s| gap(s, &allies))
        } else if (teams || waves(me)) && !enemies.is_empty() {
            free.iter().copied().max_by_key(|&s| gap(s, &enemies))
        } else {
            Some(free[dice.below(free.len() as u32) as usize])
        };
        players[i].start = start.map(|s| s as u8);
    }
}

/// Lets go of picks that can't be: one there is not among `most`, and one an earlier row has.
pub fn untangle<'a>(picks: impl Iterator<Item = &'a mut Option<u8>>, most: usize) {
    let mut taken = Vec::new();
    for p in picks {
        match *p {
            Some(v) if v as usize >= most || taken.contains(&v) => *p = None,
            Some(v) => taken.push(v),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(team: u8) -> PlayerSetup {
        let (faction, starting_credits) = (Faction::Eu, 10_000);
        PlayerSetup { faction, starting_credits, ai: None, general: None, team, start: None, colour: None }
    }

    /// A map with starts at the corners of a wide field, 0 and 1 at the left, 2 and 3 at the right.
    fn corners() -> MapDef {
        let spawns = [(20, 20), (20, 80), (280, 20), (280, 80)].map(|(x, y)| Vec2::from_int(x, y));
        MapDef { spawns: spawns.into(), ..g2_rules::crater_ridge() }
    }

    /// Every side comes up, each with its own general or none, and whoever had a colour keeps it.
    #[test]
    fn random_sides_are_drawn_and_leave_the_others_their_colours() {
        let mut dice = Pcg32::new(1, 0);
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..200 {
            let mut p = [player(0), player(0), player(0)];
            p[1].colour = Some(6);
            draw_sides(&mut p, &[true, true, false], &mut dice);
            seen.insert((p[0].faction, p[0].general));
            assert!(p.iter().all(|p| p.general.is_none_or(|g| g2_rules::rules().general(g).faction == p.faction)));
            assert_eq!((p[2].faction, p[2].colour), (Faction::Eu, Some(Faction::Eu as u8)), "as the page showed it");
            assert_eq!(p[1].colour, Some(6), "as picked");
            assert!(p[0].colour != p[1].colour && p[0].colour != p[2].colour);
        }
        assert_eq!(seen.len(), sides().len());
    }

    /// Picked starts stay; a team starts on one side of the map, the other across from it.
    #[test]
    fn starts_are_drawn_by_team() {
        let map = corners();
        for seed in 0..50 {
            let mut p = [1, 2, 1, 2].map(player);
            draw_starts(&mut p, &map, &mut Pcg32::new(seed, 0));
            let left = p.each_ref().map(|p| p.start.unwrap() < 2);
            assert!(left[0] == left[2] && left[1] == left[3] && left[0] != left[1], "{left:?}");
            let mut p = [0, 0, 0].map(player);
            p[1].start = Some(3);
            draw_starts(&mut p, &map, &mut Pcg32::new(seed, 0));
            let mut starts = p.each_ref().map(|p| p.start.unwrap());
            assert_eq!(starts[1], 3);
            starts.sort();
            assert!(starts.windows(2).all(|w| w[0] != w[1]));
        }
    }

    #[test]
    fn picks_that_cannot_be_are_let_go() {
        let mut picks = [Some(1), Some(7), None, Some(1), Some(0)];
        untangle(picks.iter_mut(), 4);
        assert_eq!(picks, [Some(1), None, None, None, Some(0)]);
    }
}
