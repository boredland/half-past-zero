//! The ways the computer's armies come by (`g2_sim::map::Way`), which an author would have drawn:
//! straight through the middle, round the side, and in from behind.

use g2_sim::map::Side;

use super::WORLD;
use super::grid::{P, Reach, Way, distance};
use super::places::Ground;
use super::roads::straightened;

/// How far from the enemy's start a way begins, and how far from the start it leads to it ends:
/// the armies gather there and look for something to shoot at from then on.
const LEAVE: i64 = 50 * WORLD;
const ARRIVE: i64 = 55 * WORLD;
/// Armies wait for their stragglers at each point, so there is one at least this often.
const LEG: i64 = 70 * WORLD;

/// The ways to `starts[0]` from `starts[1]`, over `ground` with everything built on it.
pub(super) fn to_first(ground: &Ground, starts: [P; 2]) -> Vec<(Side, Vec<P>)> {
    let [home, enemy] = starts;
    let n = ground.blocked.len();
    // What is near a way that is taken already costs more, but for the ends all of them share.
    let near = |ways: &[&Vec<usize>], width: i64| {
        let mut on = vec![false; n];
        ways.iter().for_each(|w| w.iter().for_each(|&i| on[i] = true));
        let far = distance(&on, ground.w);
        move |i: usize| {
            let p = ground.centre(i);
            let ends = p.far(home).min(p.far(enemy)) < 40 * WORLD;
            let off = far[i] as i64 * g2_sim::nav::CELL * WORLD / 5;
            if ends { 0 } else { (width - off).max(0) * 40 / width }
        }
    };
    let mut out = Vec::new();
    let straight = ground.reach(enemy);
    if straight.cost[ground.cell(home)].is_none() {
        return out;
    }
    let center = straight.way(ground.cell(home));
    let toll = near(&[&center], 60 * WORLD);
    let flank = ground.reach_for(enemy, &toll).way(ground.cell(home));
    // Behind the start as the enemy sees it, wherever there is room to come from.
    let back = Way::of(enemy.to(home).bearing());
    let behind = [(40, 0), (34, 24), (34, -24), (28, 0), (10, 40), (10, -40)]
        .map(|(a, s)| home.plus(back.go(a * WORLD, s * WORLD)))
        .into_iter()
        .find(|&p| ground.inside(p) && straight.cost[ground.cell(p)].is_some());
    let mut ways = vec![(Side::Center, center.clone()), (Side::Flank, flank.clone())];
    if let Some(p) = behind {
        let toll = near(&[&center, &flank], 45 * WORLD);
        let round = |i: usize| toll(i) + (50 * WORLD - ground.centre(i).far(home)).max(0) * 40 / (50 * WORLD);
        ways.push((Side::Back, ground.reach_for(enemy, round).way(ground.cell(p))));
    }
    for (side, way) in ways {
        let points: Vec<P> = way.into_iter().map(|i| ground.centre(i)).collect();
        let first = points.iter().position(|p| p.far(enemy) > LEAVE).unwrap_or(0);
        let last = points.iter().rposition(|p| p.far(home) > ARRIVE).unwrap_or(points.len() - 1);
        if first >= last {
            continue;
        }
        // Its corners, and spots on the way between those that are far apart: all where one can stand.
        let points = &points[first..=last];
        let corners = straightened(points, 7 * WORLD);
        let at: Vec<usize> = corners.iter().map(|c| points.iter().position(|p| p == c).unwrap()).collect();
        let mut line = Vec::new();
        for leg in at.windows(2) {
            let parts = (points[leg[0]].far(points[leg[1]]) / LEG + 1) as usize;
            line.extend((0..parts).map(|k| points[leg[0] + (leg[1] - leg[0]) * k / parts]));
        }
        line.push(points[points.len() - 1]);
        out.push((side, line));
    }
    out
}

/// Whether an army finds another way between the starts than the shortest, one that nowhere comes
/// within 12 world units of that but near its ends.
pub(super) fn two(ground: &Ground, starts: [P; 2]) -> bool {
    let [home, enemy] = starts.map(|s| ground.cell(s));
    let first = ground.reach(starts[1]);
    if first.cost[home].is_none() {
        return false;
    }
    let mut on = vec![false; ground.blocked.len()];
    first.way(home).into_iter().for_each(|i| on[i] = true);
    let far = distance(&on, ground.w);
    let closed = |i: usize| {
        let ends = starts.iter().any(|s| s.far(ground.centre(i)) < 45 * WORLD);
        !ends && (far[i] as i64) * g2_sim::nav::CELL / 5 < 12
    };
    let second = Reach::from(&[enemy], ground.w, on.len(), |i| (!ground.blocked[i] && !closed(i)).then_some(10));
    second.cost[home].is_some()
}
