//! Random maps: the same everywhere, the same for both players, and playable.

use g2_maps::MapFile;
use g2_maps::random::{Recipe, Scene, VERSION, turned};
use g2_rules::rules;
use g2_sim::defs::Faction;
use g2_sim::nav::{Grid, Obstacle};
use g2_sim::{Angle, Fx, MapDef, MatchSetup, PlayerSetup, Vec2, World};

#[test]
fn a_seed_gives_the_same_map_everywhere() {
    g2_maps::random::check_known().unwrap();
}

#[test]
fn names_lead_back_to_their_maps() {
    let recipe = Recipe::new(u64::MAX);
    assert_eq!(recipe.name(), format!("random:{VERSION}:18446744073709551615:400:2"));
    assert_eq!(Recipe::named(&recipe.name()), Ok(recipe));
    let made = g2_maps::resolve(&Recipe::new(3).name()).unwrap();
    assert_eq!(made.fingerprint(), Recipe::new(3).make().unwrap().def.fingerprint());
    assert_eq!(made.name, "random:2:3:400:2");
    for bad in [
        "random:1:3:400:2",
        "random:2:3:400:4",
        "random:2:3:500:2",
        "random:2:x:400:2",
        "random:2:03:400:2",
        "random:2:+3:400:2",
        "random:2:3",
    ] {
        assert!(g2_maps::resolve(bad).is_err(), "{bad}");
    }
}

/// What players tell each other: the code, the whole name or the bare seed lead to one map, and what
/// another version made is refused by name instead of becoming another map.
#[test]
fn codes_lead_to_the_same_map() {
    let recipe = Recipe::new(48_213);
    assert_eq!(recipe.code(), format!("{VERSION}-48213"));
    for text in [recipe.code(), format!(" {} ", recipe.code()), recipe.name(), "48213".into(), "048213".into()] {
        assert_eq!(Recipe::typed(&text), Ok(recipe), "{text}");
    }
    let old = [Recipe::typed("1-48213"), Recipe::named("random:1:48213:400:2"), Recipe::typed("random:1:48213:400:2")];
    for refused in old {
        assert!(refused.unwrap_err().contains("is from version 1 of the map generator"));
    }
    for bad in ["", "-", "2-", "-5", "2--5", "x", "2-7-1", "2-99999999999999999999999"] {
        assert!(Recipe::typed(bad).is_err(), "{bad}");
    }
    assert_eq!(recipe.scene(), recipe.make().unwrap().scene);
}

/// The second player has the first one's map, turned by half a turn: every position, height and
/// closed cell, to the last bit.
#[test]
fn both_halves_are_alike() {
    for seed in 1..=24 {
        let map = Recipe::new(seed).make().unwrap().def;
        let turn = |p: Vec2| turned(&map, p);
        let around = |a: Angle, b: Angle| a.plus(Angle(32_768)) == b;
        assert_eq!(turn(map.spawns[0]), map.spawns[1]);
        for pair in map.supply_piles.chunks(2) {
            assert_eq!((turn(pair[0].0), pair[0].1), pair[1], "seed {seed}");
        }
        for t in map.tech.chunks(2) {
            assert!(
                turn(t[0].at) == t[1].at && t[0].kind == t[1].kind && around(t[0].facing, t[1].facing),
                "seed {seed}"
            );
        }
        let half = map.civilians.len() / 2;
        assert_eq!(map.civilians.len(), half * 2);
        for h in &map.civilians {
            let twin = map.civilians.iter().find(|o| o.at == turn(h.at)).unwrap();
            assert!((h.radius, h.body) == (twin.radius, twin.body) && around(h.facing, twin.facing), "seed {seed}");
        }
        let z = &map.heights.z;
        assert!(z.iter().eq(z.iter().rev()), "seed {seed}: the relief");
        // The sim's grid has a row and a column past the edge.
        let (w, h) = Grid::dims(map.width, map.height);
        let closed = |x: usize, y: usize| map.terrain[y * w + x];
        for y in 0..h - 1 {
            for x in 0..w - 1 {
                let there = (w - 2 - x, h - 2 - y);
                assert_eq!(closed(x, y), closed(there.0, there.1), "seed {seed}: cell {x}, {y}");
                for of in [&map.water, &map.decks] {
                    let at = |x: usize, y: usize| of.get(y * w + x);
                    assert_eq!(at(x, y), at(there.0, there.1), "seed {seed}: water or bridge at {x}, {y}");
                }
            }
        }
        for way in map.ways.iter().filter(|w| w.to == 0) {
            let twin = map.ways.iter().find(|w| w.to == 1 && w.side == way.side).unwrap();
            assert!(way.points.iter().map(|&p| turn(p)).eq(twin.points.iter().copied()), "seed {seed}: {:?}", way.side);
        }
    }
}

/// What is wrong with a map to play on by the sim's own measures, if anything.
fn fault(map: &MapDef) -> Option<String> {
    let r = rules();
    let player = |faction| PlayerSetup {
        faction,
        starting_credits: 10_000,
        ai: None,
        general: None,
        team: 0,
        start: None,
        colour: None,
    };
    let players = vec![player(Faction::Eu), player(Faction::Eu)];
    let world = World::new(&MatchSetup { map: map.clone(), seed: 1, players, options: Default::default() }, r);
    // Everything that stands there from the start.
    let around = |def: &g2_sim::Def, at: Vec2, facing: Angle| Obstacle {
        at,
        radius: def.radius,
        half: def.body.unwrap_or([Fx::ZERO; 2]),
        ahead: facing.ahead(),
    };
    let pile = r.def(g2_rules::ids::SUPPLY_PILE);
    let mut stands: Vec<(Obstacle, &str)> =
        map.supply_piles.iter().map(|p| (around(pile, p.0, Angle(0)), "supplies")).collect();
    stands.extend(map.tech.iter().map(|t| (around(r.def(r.tech(t.kind)), t.at, t.facing), "a building to capture")));
    stands.extend(
        map.civilians
            .iter()
            .map(|h| (Obstacle { at: h.at, radius: h.radius, half: h.body, ahead: h.facing.ahead() }, "a house")),
    );
    let obstacles: Vec<Obstacle> = stands.iter().map(|s| s.0).collect();
    // With every bridge down: they can be shot.
    let mut terrain = map.terrain.clone();
    map.bridges.iter().flat_map(|b| &b.gap).for_each(|&i| terrain[i as usize] = true);
    let grid = Grid::new(map.width, map.height, &obstacles, &terrain);
    let gets = |from: Vec2, to: Vec2, near: Fx| {
        let way = grid.find(from, to, |c| c.distance(to) <= near);
        way.and_then(|w| w.last().copied()).is_some_and(|p| p.distance(to) <= near + Fx::ONE)
    };
    for (i, &start) in map.spawns.iter().enumerate() {
        let (x, y) = grid.cell(start);
        if grid.blocked(x, y) || !gets(start, map.spawns[1 - i], Fx::from_int(2)) {
            return Some(format!("start {i} doesn't reach the other"));
        }
        for (o, what) in &stands {
            if !gets(start, o.at, Vec2::new(o.half[0], o.half[1]).length().max(o.radius) + Fx::from_int(5)) {
                return Some(format!("start {i} doesn't reach {what} at {:?}", o.at));
            }
        }
        let spots = (-10..=10).flat_map(|y| (-10..=10).map(move |x| Vec2::from_int(x * 6, y * 6)));
        let spots = spots.filter(|p| p.length() <= Fx::from_int(60));
        let sites = spots.filter(|&p| world.check_placement(g2_rules::ids::EU_FACTORY, start + p, Angle(0)).is_ok());
        // Scorched Earth, the tightest of the two-player maps we import, has 68.
        let sites = sites.count();
        if sites < 55 {
            return Some(format!("start {i} has room for a factory in only {sites} spots"));
        }
    }
    // And with them up they lead from one side to the other.
    let grid = Grid::new(map.width, map.height, &obstacles, &map.terrain);
    for b in &map.bridges {
        let way = grid.find(b.a, b.b, |c| c.distance(b.b) <= Fx::from_int(2)).unwrap_or_default();
        let long: Fx = std::iter::once(b.a)
            .chain(way.iter().copied())
            .zip(&way)
            .map(|(a, &b)| a.distance(b))
            .fold(Fx::ZERO, |sum, d| sum + d);
        if way.is_empty() || long > b.a.distance(b.b) * Fx::from_int(2) {
            return Some("a bridge leads nowhere".to_owned());
        }
        if !map.wet(Vec2::new((b.a.x + b.b.x) / Fx::from_int(2), (b.a.y + b.b.y) / Fx::from_int(2))) {
            return Some("a bridge stands on dry land".to_owned());
        }
    }
    if map.ways.len() != 6 || map.ways.iter().any(|w| w.points.iter().any(|&p| !map.walkable(p))) {
        return Some("the armies have no way".to_owned());
    }
    None
}

/// Whether a road leads from one start to the other.
fn joined(file: &MapFile, map: &MapDef) -> bool {
    type P = (f32, f32);
    // A bridge is a piece of road too.
    let pieces: Vec<(P, P)> = file.roads().iter().chain(&file.bridges).map(|r| (r.a, r.b)).collect();
    let starts = [0, 1].map(|s| (map.spawns[s].x.to_f32() * 6.0, (map.height - map.spawns[s].y).to_f32() * 6.0));
    // How far a piece is from a point. The roads end at the command centre's edge.
    let off = |(a, b): (P, P), p: P| {
        let (x, y) = (b.0 - a.0, b.1 - a.1);
        let t = (((p.0 - a.0) * x + (p.1 - a.1) * y) / (x * x + y * y).max(1.0)).clamp(0.0, 1.0);
        (a.0 + x * t - p.0).hypot(a.1 + y * t - p.1)
    };
    let meet = |p: P, q: P| (p.0 - q.0).hypot(p.1 - q.1) < 6.0;
    let mut seen: Vec<bool> = pieces.iter().map(|&r| off(r, starts[0]) < 130.0).collect();
    let mut open: Vec<usize> = (0..pieces.len()).filter(|&k| seen[k]).collect();
    while let Some(k) = open.pop() {
        if off(pieces[k], starts[1]) < 130.0 {
            return true;
        }
        let (a, b) = pieces[k];
        for (j, &(c, d)) in pieces.iter().enumerate() {
            if !seen[j] && [(a, c), (a, d), (b, c), (b, d)].iter().any(|&(p, q)| meet(p, q)) {
                seen[j] = true;
                open.push(j);
            }
        }
    }
    false
}

#[test]
fn a_hundred_seeds_in_a_row_can_be_played() {
    let made: Vec<(u64, Scene, usize, Option<String>)> = std::thread::scope(|s| {
        let part = |k: u64| (0..100).filter(move |seed| seed % 4 == k);
        let one = |seed: u64| {
            let made = Recipe::new(seed).make().unwrap();
            let (scene, misses, wrong) = (made.scene, made.misses.len(), fault(&made.def));
            let file = made.into_file();
            let apart =
                || (!joined(&file, file.made.as_ref().unwrap())).then(|| "no road between the starts".to_owned());
            (seed, scene, misses, wrong.or_else(apart))
        };
        let runs: Vec<_> = (0..4).map(|k| s.spawn(move || part(k).map(one).collect::<Vec<_>>())).collect();
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
    });
    let faults: Vec<_> = made.iter().filter_map(|m| Some((m.0, m.1, m.3.as_ref()?))).collect();
    assert!(faults.is_empty(), "{faults:#?}");
    let again = made.iter().filter(|m| m.2 > 0).count();
    println!("{again} of 100 seeds took more than one attempt");
    assert!(again < 40, "{again} of 100 seeds took more than one attempt");
    for scene in Scene::ALL {
        assert!(made.iter().filter(|m| m.1 == scene).count() >= 8, "hardly any {scene:?}");
    }
}

/// What the client draws is what the sim plays on: the houses are the same, and so, to a hand's
/// breadth, is the ground.
#[test]
fn the_picture_shows_the_same_map() {
    for seed in 1..=12 {
        let mut file = g2_maps::load_file_named(std::path::Path::new(""), &Recipe::new(seed).name()).unwrap();
        let def = *file.made.take().unwrap();
        assert_eq!(file.world_size(), (def.width.to_f32(), def.height.to_f32()));
        assert_eq!(file.bridges.len(), def.bridges.len());
        for (i, _) in def.water.iter().enumerate().filter(|w| *w.1) {
            let w = Grid::dims(def.width, def.height).0;
            let c = Grid::centre((i % w) as i32, (i / w) as i32);
            assert!(file.water_y(c.x.to_f32(), c.y.to_f32()).is_some(), "seed {seed}: dry at {c:?}");
        }
        for (i, _) in def.decks.iter().enumerate().filter(|d| *d.1) {
            let w = Grid::dims(def.width, def.height).0;
            let c = Grid::centre((i % w) as i32, (i / w) as i32);
            let (x, y) = file.to_sage(c.x.to_f32(), c.y.to_f32());
            assert!(file.bridge_deck_at(x, y).is_some(), "seed {seed}: no bridge at {c:?}");
        }
        let houses: Vec<_> = file.buildings().iter().map(|b| b.house).collect();
        assert_eq!(houses, def.civilians, "seed {seed}");
        for y in (0..=400).step_by(8) {
            for x in (0..=400).step_by(8) {
                let (seen, played) = (
                    file.water_y(x as f32, y as f32).unwrap_or_else(|| file.ground_y(x as f32, y as f32)),
                    def.heights.ground(Vec2::from_int(x, y)),
                );
                assert!((seen - played.to_f32()).abs() < 0.02, "seed {seed} at {x}, {y}: {seen} and {played:?}");
            }
        }
    }
}
