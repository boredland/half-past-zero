//! A general's points, what they buy, and the
//! superweapons, each on a staged scene. Hit points and damage are in hundredths, distances a
//! quarter of Zero Hour's.

use g2_rules::{crater_ridge, rules};
use g2_sim::command::Reject;
use g2_sim::mission::{Difficulty, Force, Goal, Mission, MissionId, Objective, Side};
use g2_sim::world::{Event, INPUT_DELAY};
use g2_sim::{CommandKind, DefId, EntityId, Faction, Fx, Order, PlayerId, Rules, Vec2, World};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const S: u32 = g2_sim::TICKS_PER_SECOND;
/// Where most of it happens.
const SPOT: (i64, i64) = (200, 200);
/// Every rank at once, with points enough for anything.
const ALL: &[(u32, u32)] = &[(0, 30), (0, 0), (0, 0), (0, 0), (0, 0)];

fn def(name: &str) -> DefId {
    rules().find(name).unwrap_or_else(|| panic!("no {name}"))
}

/// `side` against the GLA (or, for the GLA itself, the EU) on Crater Ridge with `forces`, the
/// command centers in far corners and `ranks` for the match.
fn scene(side: Faction, ranks: &'static [(u32, u32)], forces: &[(u8, &str, i64, i64)]) -> World {
    scene_for(None, side, ranks, forces)
}

/// The same with a computer in player 0's seat that builds nothing, if `ai` says so.
fn scene_for(
    ai: Option<g2_sim::AiLevel>,
    side: Faction,
    ranks: &'static [(u32, u32)],
    forces: &[(u8, &str, i64, i64)],
) -> World {
    let base = rules();
    let other = if side == Faction::Gla { Faction::Eu } else { Faction::Gla };
    let seat = |faction| Side { faction, credits: 50_000, ai: None, general: None, builds: None };
    let mut all =
        vec![Force::new(0, base.command_center(side), 30, 370), Force::new(1, base.command_center(other), 370, 30)];
    all.extend(forces.iter().map(|&(seat, name, x, y)| Force::new(seat, def(name), x, y)));
    let mission = Mission {
        campaign: g2_sim::mission::Campaign::HalfPastZero,
        key: "test",
        name: "Test",
        map: "Crater Ridge",
        briefing: "",
        sides: Box::leak(vec![Side { ai, builds: ai.map(|_| &[][..]), ..seat(side) }, seat(other)].into_boxed_slice()),
        forces: Box::leak(all.into_boxed_slice()),
        objectives: Box::leak(
            vec![Objective { text: "", goal: Goal::Survive { ticks: 9_000 * S } }].into_boxed_slice(),
        ),
        triggers: &[],
    };
    let r: &'static Rules =
        Box::leak(Box::new(Rules { missions: Box::leak(vec![mission].into_boxed_slice()), ranks, ..*base }));
    let s = r.missions[0].setup(crater_ridge(), 1, None);
    World::with_mission(&s, r, MissionId(0), Difficulty::Normal)
}

fn all<'a>(w: &'a World, owner: PlayerId, name: &str) -> impl Iterator<Item = &'a g2_sim::Entity> + use<'a> {
    let def = def(name);
    w.entities().filter(move |e| e.owner == Some(owner) && e.def == def && e.hp > 0)
}

fn the(w: &World, owner: PlayerId, name: &str) -> EntityId {
    all(w, owner, name).next().unwrap_or_else(|| panic!("no {name}")).id
}

fn hp(w: &World, id: EntityId) -> i32 {
    w.entity(id).map_or(0, |e| e.hp / 100)
}

/// Gives `player`'s order and steps until it has run; why it was refused, if it was.
fn order(w: &mut World, player: PlayerId, kind: CommandKind) -> Option<Reject> {
    w.submit(player, kind);
    let mut refused = None;
    for _ in 0..=INPUT_DELAY {
        w.step();
        refused = refused.or(w.events().iter().find_map(|e| match e {
            Event::Rejected { reason, .. } => Some(*reason),
            _ => None,
        }));
    }
    refused
}

fn buy(w: &mut World, name: &str) -> Option<Reject> {
    let science = w.rules.find_science(name).unwrap_or_else(|| panic!("no {name}"));
    order(w, P0, CommandKind::BuyScience { science })
}

/// The slot of player 0's power `name`.
fn slot(w: &World, name: &str) -> u8 {
    let faction = w.player(P0).faction;
    w.rules.support_powers(faction, None).iter().position(|p| p.name == name).unwrap_or_else(|| panic!("no {name}"))
        as u8
}

fn fire(w: &mut World, name: &str, (x, y): (i64, i64)) -> Option<Reject> {
    let slot = slot(w, name);
    order(w, P0, CommandKind::Power { slot, at: Vec2::from_int(x, y) })
}

fn wait(w: &World, name: &str) -> Option<u32> {
    w.power_wait(P0, slot(w, name))
}

fn run(w: &mut World, seconds: u32) {
    (0..seconds * S).for_each(|_| w.step());
}

/// Every power sees its target: a scout of player 0's stands near it.
const EYES: (u8, &str, i64, i64) = (0, "EU Bulldozer", 200, 225);

/// Buys and uses `name` at the spot in one go.
fn use_new(w: &mut World, sciences: &[&str], name: &str) {
    for s in sciences {
        assert_eq!(buy(w, s), None, "{s}");
    }
    assert_eq!(fire(w, name, SPOT), None, "{name}");
}

/// A match starts at rank 1 with one point. What a victim was worth brings the next, up to the
/// fifth and its three points; a building under construction is worth nothing.
#[test]
fn kills_bring_ranks_and_points() {
    let ranks = rules().ranks;
    assert_eq!(ranks, [(0, 1), (800, 1), (1_500, 1), (2_500, 1), (5_000, 3)]);
    let mut w = scene(
        Faction::Eu,
        &[(0, 1), (25, 1), (100, 1), (125, 3)],
        &[(0, "EU Aegis Tank", 200, 200), (1, "GLA Technical", 225, 200), (1, "GLA Barracks", 200, 236)],
    );
    assert_eq!((w.match_rank(P0), w.player(P0).points), (1, 1));
    let mut ranked = Vec::new();
    let tank = the(&w, P0, "EU Aegis Tank");
    for _ in 0..60 * S {
        // It leaves the barracks alone until told.
        let next = w.entities().find(|e| e.owner == Some(P1) && e.def == def("GLA Barracks")).map(|e| e.id);
        if let Some(target) = next.filter(|_| w.entity(tank).unwrap().order == Order::Idle) {
            w.submit(P0, CommandKind::Attack { units: vec![tank], target });
        }
        w.step();
        ranked.extend(w.events().iter().filter_map(|e| match e {
            Event::Ranked { player: P0, rank } => Some(*rank),
            _ => None,
        }));
    }
    // 25 for the Technical, 100 for the barracks, which reaches the last two at once.
    assert_eq!((ranked, w.player(P0).skill, w.player(P0).points), (vec![2, 3, 4], 125, 6));
    assert_eq!((w.match_rank(P1), w.player(P1).skill), (1, 0));
}

/// A science takes a point, its rank, its side and the one before it, and is bought once.
#[test]
fn sciences_open_in_order() {
    let mut w = scene(Faction::Eu, &[(0, 2), (5_000, 1)], &[]);
    assert_eq!(buy(&mut w, "Paradrop 1"), Some(Reject::Locked), "rank 3");
    assert_eq!(buy(&mut w, "Sunstorm"), Some(Reject::Locked), "the APA's");
    assert_eq!(buy(&mut w, "Spy Drone"), None);
    assert_eq!(buy(&mut w, "Spy Drone"), Some(Reject::AlreadyResearched));
    assert_eq!(buy(&mut w, "Heavy Assault Laser"), None);
    assert_eq!(buy(&mut w, "Stealth Helicopter"), Some(Reject::NoPoint));
    let mut w = scene(Faction::Eu, ALL, &[]);
    assert_eq!(buy(&mut w, "Paradrop 2"), Some(Reject::Locked), "after the first");
    assert_eq!(buy(&mut w, "Paradrop 1"), None);
    assert_eq!(buy(&mut w, "Paradrop 2"), None);
}

/// A unit that costs a point can't be trained without it, and one that is trained for comes out
/// a veteran.
#[test]
fn points_buy_units_and_training() {
    let mut w = scene(Faction::Gla, ALL, &[(0, "GLA War Factory", 200, 200), (0, "GLA Supply Stash", 240, 200)]);
    let factory = the(&w, P0, "GLA War Factory");
    let train = |name| CommandKind::Train { producer: factory, def: def(name) };
    assert_eq!(order(&mut w, P0, train("GLA Shrapnel Tank")), Some(Reject::Locked));
    assert_eq!(buy(&mut w, "Shrapnel Tank"), None);
    assert_eq!(buy(&mut w, "Technical Training"), None);
    for name in ["GLA Shrapnel Tank", "GLA Technical"] {
        assert_eq!(order(&mut w, P0, train(name)), None);
    }
    // The GLA builds at half speed, and its door takes two seconds.
    run(&mut w, 36);
    let rank = |name| w.rank(w.entity(the(&w, P0, name)).unwrap());
    assert_eq!((rank("GLA Shrapnel Tank"), rank("GLA Technical")), (0, 1));
}

/// A bounty is a share of what the victim cost: 20% of a Bulldozer's 1,000.
#[test]
fn a_bounty_pays_for_kills() {
    let mut w = scene(Faction::Gla, ALL, &[(0, "GLA Scorpion Tank", 200, 200), (1, "EU Bulldozer", 225, 200)]);
    for n in ["Cash Bounty 1", "Cash Bounty 2", "Cash Bounty 3"] {
        assert_eq!(buy(&mut w, n), None);
    }
    let before = w.player(P0).credits;
    run(&mut w, 30);
    assert_eq!(all(&w, P1, "EU Bulldozer").count(), 0);
    assert_eq!(w.player(P0).credits - before, 200);
}

/// A bought power is ready at once, recharges after use, and can't be used without the command
/// center, though its time runs on meanwhile.
#[test]
fn a_power_needs_its_command_center() {
    let mut w = scene(Faction::Eu, ALL, &[EYES]);
    assert_eq!(fire(&mut w, "Spy Drone", SPOT), Some(Reject::PowerNotReady), "not bought");
    use_new(&mut w, &["Spy Drone"], "Spy Drone");
    let left = wait(&w, "Spy Drone").unwrap();
    assert!((89 * S..=90 * S).contains(&left), "{left}");
    assert_eq!(fire(&mut w, "Spy Drone", SPOT), Some(Reject::PowerNotReady));
    let cc = the(&w, P0, "EU Command Center");
    assert_eq!(order(&mut w, P0, CommandKind::Sell { building: cc }), None);
    assert_eq!(wait(&w, "Spy Drone"), None);
}

/// The drone hovers over ground never seen, hidden, and sees 62 around it.
#[test]
fn a_spy_drone_watches_unseen() {
    let mut w = scene(Faction::Eu, ALL, &[(1, "GLA Scorpion Tank", 210, 200)]);
    assert!(!w.vision(P0).is_explored(Vec2::from_int(200, 200)));
    use_new(&mut w, &["Spy Drone"], "Spy Drone");
    run(&mut w, 5);
    let drone = w.entity(the(&w, P0, "EU Spy Drone")).unwrap();
    assert_eq!(drone.pos, Vec2::from_int(200, 200));
    assert!(!w.sees(P1, drone));
    assert_eq!(drone.hp, 200 * 100);
    assert!(w.vision(P0).is_visible(Vec2::from_int(250, 200)) && !w.vision(P0).is_visible(Vec2::from_int(280, 200)));
}

/// Five, ten and twenty soldiers come down along the plane's path, the last twenty from two
/// planes.
#[test]
fn a_paradrop_brings_soldiers() {
    let mut brought = Vec::new();
    for level in 1..=3 {
        let mut w = scene(Faction::Eu, ALL, &[EYES]);
        let sciences = ["Paradrop 1", "Paradrop 2", "Paradrop 3"];
        use_new(&mut w, &sciences[..level], "Paradrop");
        let planes = all(&w, P0, "EU Cargo Plane").count();
        run(&mut w, 25);
        assert_eq!(all(&w, P0, "EU Cargo Plane").count(), 0, "gone home");
        let near = |e: &g2_sim::Entity| e.pos.distance(Vec2::from_int(200, 200)) < Fx::from_int(40);
        assert!(all(&w, P0, "EU Recon Trooper").all(near));
        brought.push((planes, all(&w, P0, "EU Recon Trooper").count()));
    }
    assert_eq!(brought, [(1, 5), (1, 10), (2, 20)]);
}

/// A plane shot down on the way brings nothing.
#[test]
fn a_plane_shot_down_drops_nothing() {
    let guns: Vec<_> = (0..10).map(|k| (1, "GLA Gun Truck", 150 + 6 * (k % 5), 230 + 8 * (k / 5))).collect();
    let mut w = scene(Faction::Eu, ALL, &[&[(0, "EU Spy Drone", 200, 200)], &guns[..]].concat());
    use_new(&mut w, &["Paradrop 1"], "Paradrop");
    run(&mut w, 25);
    assert_eq!(all(&w, P0, "EU Recon Trooper").count(), 0);
    assert_eq!(all(&w, P0, "EU Cargo Plane").count(), 0);
}

/// Six missiles of 200 bring down a power plant of 800, which a tank wouldn't in a minute.
#[test]
fn a_missile_strike_hits_the_spot() {
    let mut w = scene(Faction::Eu, ALL, &[EYES, (1, "GLA Barracks", 200, 200)]);
    let barracks = the(&w, P1, "GLA Barracks");
    use_new(&mut w, &["Missile Strike 1"], "Missile Strike");
    run(&mut w, 25);
    assert!(hp(&w, barracks) < 1_000 && all(&w, P0, "EU Strike Jet").count() == 0, "{}", hp(&w, barracks));
}

/// The repair mends vehicles near the point by up to its level's figure, and nobody else.
#[test]
fn emergency_repair_mends_vehicles() {
    let forces = [(0, "GLA Scorpion Tank", 200, 200), (0, "GLA Rebel", 185, 200), (1, "EU Aegis Tank", 230, 200)];
    let mut w = scene(Faction::Gla, ALL, &forces);
    let (tank, man) = (the(&w, P0, "GLA Scorpion Tank"), the(&w, P0, "GLA Rebel"));
    assert_eq!(buy(&mut w, "Emergency Repair 1"), None);
    for _ in 0..30 * S {
        if hp(&w, tank) < 370 {
            break;
        }
        w.step();
    }
    let (before, soldier) = (hp(&w, tank), hp(&w, man));
    assert_eq!(fire(&mut w, "Emergency Repair", SPOT), None);
    let after = hp(&w, tank);
    assert!(after > before && after <= before + 100, "{before} to {after}");
    assert!(hp(&w, man) <= soldier);
}

/// The Fuel Air Bomb clears what stands within 25 of the point.
#[test]
fn a_fuel_air_bomb_levels_a_block() {
    let mut w = scene(
        Faction::Eu,
        ALL,
        &[EYES, (1, "APA Barracks", 200, 200), (1, "GLA Scorpion Tank", 180, 200), (1, "GLA Scorpion Tank", 150, 200)],
    );
    use_new(&mut w, &["Fuel Air Bomb"], "Fuel Air Bomb");
    run(&mut w, 25);
    assert_eq!((all(&w, P1, "APA Barracks").count(), all(&w, P1, "GLA Scorpion Tank").count()), (0, 1));
}

/// The Heavy Fuel Air Bomb comes with a shock wave, which the plain one lacks. Nobody near it lives to show that.
#[test]
fn a_heavy_fuel_air_bomb_has_a_shock_wave() {
    use g2_sim::defs::{Cargo, Flyby, PowerKind, Shock};
    let (_, p) = g2_rules::rules().support.iter().find(|(_, p)| p.name == "Fuel Air Bomb").unwrap();
    let shock = |k: PowerKind| match k {
        PowerKind::Flyby(Flyby { cargo: Cargo::Bomb(b), .. }) => b.shock,
        _ => panic!("no bomb"),
    };
    let [(_, heavy)] = p.better else { panic!("one better") };
    let wave = Shock { force: Fx::from_ratio(250, 4), radius: Fx::from_int(50), edge: 33 };
    assert_eq!((shock(p.kind), shock(*heavy)), (None, Some(wave)));
}

/// Leaflets hold everyone they reach for twenty seconds, unhurt.
#[test]
fn leaflets_stop_an_army() {
    let mut w = scene(Faction::Eu, ALL, &[EYES, (1, "GLA Scorpion Tank", 200, 200), (1, "GLA Rebel", 190, 200)]);
    let (tank, rebel) = (the(&w, P1, "GLA Scorpion Tank"), the(&w, P1, "GLA Rebel"));
    use_new(&mut w, &["Doomscroll"], "Doomscroll");
    let stunned = |w: &World| [tank, rebel].map(|e| w.entity(e).unwrap().stunned());
    let (mut held, mut full) = (0, 0);
    for _ in 0..60 * S {
        w.step();
        if stunned(&w) == [true, true] {
            held += 1;
            full = hp(&w, tank);
        }
    }
    assert!((20 * S - 1..=20 * S).contains(&held), "{held}");
    assert_eq!((full, stunned(&w)), (370, [false, false]));
}

/// A Radar Van that reads leaflets, or that a pulse has stopped, finds nobody until it goes on.
#[test]
fn a_stopped_van_finds_nobody() {
    // The first goes by either name.
    let leaflets = ["Leaflet Drop", "Doomscroll"].into_iter().find(|n| rules().find_science(n).is_some()).unwrap();
    for (side, name) in [(Faction::Eu, leaflets), (Faction::Apa, "Pulse Bomb")] {
        let eyes = if side == Faction::Eu { "EU Bulldozer" } else { "APA Crane" };
        let forces = [(0, eyes, 200, 225), (1, "GLA Radar Van", 200, 200), (0, "EU Sniper", 230, 190)];
        let mut w = scene(side, ALL, &forces);
        let (van, sniper) = (the(&w, P1, "GLA Radar Van"), the(&w, P0, "EU Sniper"));
        let found = |w: &World| w.sees(P1, w.entity(sniper).unwrap());
        run(&mut w, 1);
        assert!(found(&w));
        use_new(&mut w, &[name], name);
        let mut held = 0;
        for _ in 0..60 * S {
            w.step();
            held = if w.entity(van).unwrap().stunned() { held + 1 } else { 0 };
            assert!(held < 3 || !found(&w), "{name}");
            if held == 0 && w.tick() > 50 * S {
                assert!(found(&w), "{name}: it finds again");
            }
        }
    }
}

/// Flown by a person the gunship fires only where it is aimed: what stands within reach of the point, but outside its
/// small circle, is left alone until its aim is moved there. It circles for fifteen seconds and leaves.
#[test]
fn a_gunship_is_aimed_by_hand() {
    let forces = [EYES, (1, "GLA Barracks", 168, 200), (1, "GLA Supply Stash", 230, 200)];
    let mut w = scene(Faction::Eu, ALL, &forces);
    let (barracks, stash) = (the(&w, P1, "GLA Barracks"), the(&w, P1, "GLA Supply Stash"));
    use_new(&mut w, &["Gunship"], "Gunship");
    let (ship, slot) = (the(&w, P0, "EU Gunship"), slot(&w, "Gunship"));
    assert!(w.outside(w.entity(ship).unwrap()).is_some(), "on its way");
    assert!(w.redirects(P0, slot) && w.aims(w.entity(ship).unwrap()) == Some(slot), "it can be aimed from the start");
    let (mut there, mut on, mut shells) = (0, [0; 2], 0);
    for _ in 0..60 * S {
        w.step();
        if there == 5 * S {
            assert_eq!((on, shells > 5), ([0, 0], true), "nobody in the circle, and the howitzer follows");
            w.submit(P0, CommandKind::Power { slot, at: Vec2::from_int(230, 200) });
        }
        if let Some(e) = w.entity(ship)
            && let Order::Orbit { at, until: 1.., .. } = e.order
        {
            there += 1;
            // The side its guns are drawn on is turned to what it circles.
            let (ahead, to) = (e.hull.ahead(), at - e.pos);
            assert!(there < S || ahead.x * to.y - ahead.y * to.x > Fx::ZERO, "its back to {at:?} at {:?}", e.pos);
        }
        let hits = |id| w.events().iter().filter(|e| matches!(e, Event::Hit { target, .. } if *target == id)).count();
        on = [on[0] + hits(barracks), on[1] + hits(stash)];
        shells += w.events().iter().filter(|e| matches!(e, Event::Fired { .. })).count();
    }
    assert!((15 * S - 1..=15 * S + 1).contains(&there), "{there}");
    assert!(on[0] == 0 && on[1] > 10, "{on:?}");
    assert!(w.entity(ship).is_none(), "gone home");
}

/// Flown by a computer it looks round its big circle for itself.
#[test]
fn a_computers_gunship_finds_its_targets() {
    let forces = [EYES, (1, "GLA Barracks", 180, 200), (1, "GLA Supply Stash", 230, 200)];
    let mut w = scene_for(Some(g2_sim::AiLevel::Normal), Faction::Eu, ALL, &forces);
    let barracks = the(&w, P1, "GLA Barracks");
    use_new(&mut w, &["Gunship"], "Gunship");
    run(&mut w, 60);
    assert!(hp(&w, barracks) < 500, "{}", hp(&w, barracks));
}

/// Of a mob it hits the people, not the middle nobody sees.
#[test]
fn a_gunship_fires_at_a_mobs_people() {
    let mut w = scene_for(Some(g2_sim::AiLevel::Normal), Faction::Eu, ALL, &[EYES, (1, "GLA Angry Mob", 200, 200)]);
    let mob = the(&w, P1, "GLA Angry Mob");
    use_new(&mut w, &["Gunship"], "Gunship");
    let ship = the(&w, P0, "EU Gunship");
    let (mut middle, mut people) = (0, 0);
    for _ in 0..40 * S {
        let of_it: Vec<EntityId> = w.people_of(mob).map(|e| e.id).collect();
        w.step();
        for e in w.events() {
            if let Event::Hit { target, .. } = e {
                middle += (*target == mob) as u32;
                people += of_it.contains(target) as u32;
            }
        }
        if let Some(Order::Orbit { prey, .. }) = w.entity(ship).map(|e| e.order) {
            assert_ne!(prey, Some(mob));
        }
    }
    assert!(middle == 0 && people >= 5, "{middle} {people}");
    assert!(w.entity(mob).is_none(), "gone with the last of them");
}

/// An aim beyond the big circle goes as far as its edge, the small one inside it.
#[test]
fn a_gunships_aim_stays_in_its_circle() {
    let mut w = scene(Faction::Eu, ALL, &[EYES]);
    use_new(&mut w, &["Gunship"], "Gunship");
    assert_eq!(fire(&mut w, "Gunship", (300, 200)), None);
    let Order::Orbit { aim, .. } = w.entity(the(&w, P0, "EU Gunship")).unwrap().order else { panic!("no orbit") };
    assert!((aim.x.to_f32() - 243.75).abs() < 0.1 && aim.y == Fx::from_int(200), "{aim:?}");
}

/// A plane shot down on its run has let go of what it had by then, and no more; who goes after its flares misses it.
#[test]
fn planes_let_go_before_they_are_there() {
    let mut w = scene(Faction::Eu, ALL, &[EYES]);
    use_new(&mut w, &["Missile Strike 1"], "Missile Strike");
    let jet = the(&w, P0, "EU Strike Jet");
    let spot = Vec2::from_int(SPOT.0, SPOT.1);
    let mut let_go = Vec::new();
    for _ in 0..25 * S {
        let before = w.blasts().len();
        w.step();
        if let Some(e) = w.entity(jet).filter(|_| w.blasts().len() > before) {
            let_go.push((w.blasts().len() - before, (e.pos.distance(spot).to_f32() * 4.0).round() as i32));
        }
    }
    let [(2, a), (2, b), (2, c)] = let_go[..] else { panic!("{let_go:?}") };
    assert!((440..=446).contains(&a) && a - b == 64 && b - c == 64, "{let_go:?}");
}

/// 4,000 in twelve seconds (two to swell, two to fade) along an S, from two and a half seconds after the order; sent
/// elsewhere it creeps there. Without its building it goes out.
#[test]
fn the_orbital_cannon_burns_a_path() {
    let grid = [
        (0, "EU Orbital Cannon", 60, 300),
        (0, "EU Power Plant", 60, 260),
        (0, "EU Power Plant", 90, 260),
        (0, "EU Power Plant", 120, 260),
    ];
    let grid = [&grid[..], &[(0, "EU Tech Lab", 90, 330)], &[(1, "GLA Barracks", 200, 200)]].concat();
    let mut w = scene(Faction::Eu, ALL, &grid);
    assert_eq!(wait(&w, "Orbital Cannon"), Some(240 * S), "charges from when it stands");
    run(&mut w, 240);
    // What is shown while aiming: from one end of its way to the other.
    let slot = slot(&w, "Orbital Cannon");
    let shown = w.beam_path(P0, slot, Vec2::from_int(SPOT.0, SPOT.1));
    assert!(w.may_aim(P0, slot, Vec2::from_int(SPOT.0, SPOT.1)));
    assert!(!w.may_aim(P0, slot, Vec2::from_int(-5, 200)), "off the map");
    let whole = shown.first().unwrap().distance(*shown.last().unwrap()).to_f32();
    assert!((whole - 50.0).abs() < 0.3, "{whole}");
    assert_eq!(fire(&mut w, "Orbital Cannon", SPOT), None);
    run(&mut w, 2);
    assert_eq!(w.beams().len(), 1);
    assert_eq!(hp(&w, the(&w, P1, "GLA Barracks")), 1_000);
    // Its way through the point takes it over the barracks, 25 to either side of its middle.
    let (mut min, mut max) = (Fx::from_int(999), Fx::ZERO);
    for _ in 0..13 * S {
        w.step();
        if let Some(b) = w.beams().first() {
            let off = b.foot.distance(Vec2::from_int(200, 200));
            let beside = shown.iter().map(|p| p.distance(b.foot)).min().unwrap();
            assert!(beside < Fx::ONE, "it burns where it was shown to: {beside:?}");
            (min, max) = (min.min(off), max.max(off));
        }
    }
    assert!(min < Fx::from_int(3) && max > Fx::from_int(20) && max < Fx::from_int(30), "{min:?} {max:?}");
    assert_eq!((w.beams().len(), all(&w, P1, "GLA Barracks").count()), (0, 0));

    run(&mut w, 230);
    assert_eq!(fire(&mut w, "Orbital Cannon", SPOT), None);
    run(&mut w, 4);
    let share = w.beams()[0].width(w.tick()).to_f32() / w.beams()[0].radius.to_f32();
    assert!((0.6..0.9).contains(&share), "it swells for two seconds: {share}");
    let from = w.beams()[0].foot;
    let slot = w.powers_of(P0).iter().position(|p| p.is_some_and(|p| p.name == "Orbital Cannon")).unwrap() as u8;
    assert!(w.redirects(P0, slot) && !w.redirects(P1, slot));
    assert_eq!(fire(&mut w, "Orbital Cannon", (300, 200)), None);
    run(&mut w, 2);
    let gone = w.beams()[0].foot.distance(from);
    assert!(gone > Fx::from_int(9) && gone < Fx::from_int(13), "20 a second: {gone:?}");
    // Twice within half a second: twice as fast.
    let slow = w.beams()[0].foot;
    for _ in 0..2 {
        assert_eq!(fire(&mut w, "Orbital Cannon", (300, 200)), None);
    }
    let from = w.beams()[0].foot;
    run(&mut w, 1);
    let gone = w.beams()[0].foot.distance(from);
    assert!(from != slow && gone > Fx::from_int(9) && gone < Fx::from_int(11), "40 a second: {gone:?}");
    let site = the(&w, P0, "EU Orbital Cannon");
    order(&mut w, P0, CommandKind::Sell { building: site });
    assert!(w.beams().is_empty() && !w.redirects(P0, slot));
}

/// Whether `player` sees the ground at `(x, 200)`.
fn seen(w: &World, player: PlayerId, x: i64) -> bool {
    w.vision(player).is_visible(Vec2::from_int(x, 200))
}

/// Whoever sends a missile sees 250 of Zero Hour's units around the point for 40 s, and the enemy learns nothing by it.
#[test]
fn a_strike_lifts_the_fog_for_who_sends_it() {
    let silo = [(0, "APA Nuclear Silo", 60, 300), (0, "APA Power Plant", 100, 300)];
    let mut w = scene(Faction::Apa, ALL, &silo);
    run(&mut w, 360);
    assert!(!seen(&w, P0, 200));
    assert_eq!(fire(&mut w, "Nuclear Missile", SPOT), None);
    assert!([145, 200, 255].iter().all(|&x| seen(&w, P0, x)), "at once");
    assert!(!seen(&w, P0, 130) && !seen(&w, P0, 270), "no farther");
    assert!(!seen(&w, P1, 200));
    run(&mut w, 39);
    assert!(seen(&w, P0, 200));
    // The fog takes five seconds to close.
    run(&mut w, 7);
    assert!(!seen(&w, P0, 200));
}

/// The cannon's beam shows 50 around itself wherever it is sent, beyond what the strike shows.
#[test]
fn a_beam_shows_its_way() {
    let grid = [
        (0, "EU Orbital Cannon", 60, 300),
        (0, "EU Power Plant", 60, 260),
        (0, "EU Power Plant", 90, 260),
        (0, "EU Power Plant", 120, 260),
    ];
    let mut w = scene(Faction::Eu, ALL, &grid);
    run(&mut w, 240);
    assert_eq!(fire(&mut w, "Orbital Cannon", SPOT), None);
    run(&mut w, 3);
    let start = w.beams()[0].foot;
    let away = start + (start - Vec2::from_int(SPOT.0, SPOT.1)).scale(Fx::from_int(3));
    let slot = slot(&w, "Orbital Cannon");
    assert_eq!(order(&mut w, P0, CommandKind::Power { slot, at: away }), None);
    let mut beyond = 0;
    for _ in 0..12 * S {
        w.step();
        let Some(b) = w.beams().first() else { break };
        assert!(w.vision(P0).is_visible(b.foot));
        beyond += u32::from(b.foot.distance(Vec2::from_int(SPOT.0, SPOT.1)) > Fx::from_int(63));
    }
    assert!(beyond > S, "it went out of the strike's own view: {beyond}");
    assert!(!w.vision(P1).is_visible(away));
}

/// Of the powers those that strike show their target, and not those that bring men or money.
#[test]
fn strikes_show_their_targets() {
    let shows = |f| -> Vec<_> {
        let powers = rules().support_powers(f, None);
        powers.iter().filter(|p| p.reveal_ticks > 0).map(|p| (p.name, p.reveal_ticks / S)).collect()
    };
    let gla = shows(Faction::Gla);
    assert_eq!(gla, [("Toxin Bomb", 30), ("Scud Storm", 40)]);
    assert!(shows(Faction::Eu).iter().all(|p| p.1 == 30 && p.0 != "Paradrop" && p.0 != "Emergency Repair"));
    assert!(shows(Faction::Apa).contains(&("Carpet Bombing", 40)));
}

/// A superweapon doesn't charge while its side is short of power.
#[test]
fn a_superweapon_needs_power_to_charge() {
    let mut w = scene(Faction::Apa, ALL, &[(0, "APA Nuclear Silo", 60, 300)]);
    let before = wait(&w, "Nuclear Missile").unwrap();
    run(&mut w, 10);
    assert_eq!(wait(&w, "Nuclear Missile"), Some(before));
    let mut w = scene(Faction::Apa, ALL, &[(0, "APA Nuclear Silo", 60, 300), (0, "APA Power Plant", 100, 300)]);
    let before = wait(&w, "Nuclear Missile").unwrap();
    run(&mut w, 10);
    assert_eq!(wait(&w, "Nuclear Missile"), Some(before - 10 * S));
}

/// One that is ready can't fire while its side is short of power, and can at once when there is enough again;
/// a beam fades with the power (Zero Hour's paused special powers and `ParticleUplinkCannonUpdate`).
#[test]
fn a_superweapon_needs_power_to_fire() {
    let grid = [
        (0, "EU Orbital Cannon", 60, 300),
        (0, "EU Power Plant", 60, 230),
        (0, "EU Power Plant", 130, 230),
        (0, "EU Tech Lab", 200, 340),
        (0, "EU Power Plant", 130, 300),
        EYES,
    ];
    let mut w = scene(Faction::Eu, ALL, &grid);
    run(&mut w, 241);
    assert_eq!(wait(&w, "Orbital Cannon"), Some(0));
    let plant = the(&w, P0, "EU Power Plant");
    order(&mut w, P0, CommandKind::Sell { building: plant });
    run(&mut w, 10);
    assert!(w.player(P0).power_supply < w.player(P0).power_drain);
    assert_eq!(fire(&mut w, "Orbital Cannon", SPOT), Some(Reject::PowerNotReady));
    let lab = the(&w, P0, "EU Tech Lab");
    order(&mut w, P0, CommandKind::Sell { building: lab });
    run(&mut w, 10);
    assert_eq!(wait(&w, "Orbital Cannon"), Some(0), "no time is lost");
    assert_eq!(fire(&mut w, "Orbital Cannon", SPOT), None);
    run(&mut w, 1);
    assert_eq!(w.beams().len(), 1);
    let plant = the(&w, P0, "EU Power Plant");
    order(&mut w, P0, CommandKind::Sell { building: plant });
    let (mut dark, mut wide) = (0, Fx::from_int(99));
    for _ in 0..15 * S {
        w.step();
        if w.entity(the(&w, P0, "EU Orbital Cannon")).unwrap().powered {
            continue;
        }
        if let Some(b) = w.beams().first() {
            dark += 1;
            assert!(b.width(w.tick()) <= wide, "narrower and narrower");
            wide = b.width(w.tick());
        }
    }
    assert!((1..=2 * S).contains(&dark), "{dark}");
    assert!(w.player(P0).power_supply < w.player(P0).power_drain);
}

/// The AntiOrcCoalition's superweapon at the left edge, with as many Generators as it needs.
const POND: [(u8, &str, i64, i64); 6] = [
    (0, "AOC Flamingo Pond", 60, 340),
    (0, "AOC Generator", 60, 60),
    (0, "AOC Generator", 60, 110),
    (0, "AOC Generator", 60, 160),
    (0, "AOC Generator", 60, 210),
    (0, "AOC Generator", 60, 260),
];

/// Every superweapon needs power, whoever the general, but the GLA's, who have none. The Flamingo Pond without
/// it doesn't charge, and once ready doesn't launch.
#[test]
fn a_pond_needs_power() {
    let ready = |w: &World| wait(w, "The Flamboyance").unwrap();
    for d in rules().defs.iter().filter(|d| d.role() == Some(g2_sim::BuildingRole::Superweapon)) {
        assert_eq!(d.needs_power, d.faction != Some(Faction::Gla), "{}", d.name);
    }
    for charged in [false, true] {
        let mut w = scene(Faction::Aoc, ALL, &POND);
        (0..if charged { ready(&w) } else { S }).for_each(|_| w.step());
        assert!(w.entity(the(&w, P0, "AOC Flamingo Pond")).unwrap().powered);
        let generator = the(&w, P0, "AOC Generator");
        order(&mut w, P0, CommandKind::Sell { building: generator });
        run(&mut w, 10);
        assert!(w.player(P0).power_supply < w.player(P0).power_drain);
        let left = ready(&w);
        run(&mut w, 20);
        assert_eq!(ready(&w), left, "it charges on");
        assert_eq!(left <= 1, charged);
        assert_eq!(fire(&mut w, "The Flamboyance", SPOT), Some(Reject::PowerNotReady));
    }
}

/// The missile does 3,500 where it lands and less and less out to 300 at 52, and the ground
/// there kills those who stay on it.
#[test]
fn a_nuclear_missile_falls_off_with_distance() {
    let mut w = scene(
        Faction::Apa,
        ALL,
        &[
            (0, "APA Nuclear Silo", 60, 300),
            (0, "APA Power Plant", 100, 300),
            (1, "GLA Command Center", 200, 200),
            (1, "GLA Supply Stash", 243, 200),
            (1, "GLA Rebel", 200, 266),
        ],
    );
    let (cc, stash, rebel) = (
        all(&w, P1, "GLA Command Center").find(|e| e.pos.x == Fx::from_int(200)).unwrap().id,
        the(&w, P1, "GLA Supply Stash"),
        the(&w, P1, "GLA Rebel"),
    );
    run(&mut w, 360);
    assert_eq!(fire(&mut w, "Nuclear Missile", SPOT), None);
    for _ in 0..30 * S {
        w.step();
        if hp(&w, cc) < 5_000 {
            break;
        }
    }
    // A command center shrugs a fifth of any explosion off.
    assert_eq!(hp(&w, cc), 2_200);
    let taken = 2_000 - hp(&w, stash);
    assert!((1_500..2_000).contains(&taken) || hp(&w, stash) == 0, "{taken}");
    assert_eq!(hp(&w, rebel), 120, "out of reach");
}

/// Nine missiles come down around the point and leave poison.
#[test]
fn a_scud_storm_scatters() {
    let mut w = scene(Faction::Gla, ALL, &[(0, "GLA Scud Storm", 60, 300), (1, "EU Barracks", 200, 200)]);
    assert_eq!(wait(&w, "Scud Storm"), Some(300 * S));
    run(&mut w, 300);
    assert_eq!(fire(&mut w, "Scud Storm", SPOT), None);
    let (mut fired, mut landed) = (0, Vec::new());
    for _ in 0..20 * S {
        w.step();
        for e in w.events() {
            match e {
                Event::Fired { .. } => fired += 1,
                Event::Landed { at, .. } => landed.push(*at),
                _ => {}
            }
        }
    }
    assert_eq!((fired, landed.len()), (9, 9));
    let off = |p: &Vec2| p.distance(Vec2::from_int(200, 200));
    assert!(landed.iter().all(|p| off(p) <= Fx::from_int(30)), "{landed:?}");
    assert!(landed.iter().any(|p| off(p) > Fx::from_int(8)), "{landed:?}");
    assert_eq!((w.clouds().len(), all(&w, P1, "EU Barracks").count()), (9, 0));
}

/// Mines lie unseen until an enemy drives over them; each goes off once.
#[test]
fn cluster_mines_wait_for_wheels() {
    let forces = [(0, "APA Crane", 200, 225), (1, "GLA Scorpion Tank", 120, 200)];
    let mut w = scene(Faction::Apa, ALL, &forces);
    let tank = the(&w, P1, "GLA Scorpion Tank");
    use_new(&mut w, &["Cluster Mines"], "Cluster Mines");
    run(&mut w, 25);
    let laid = w.mines().len();
    assert!(laid > 40, "{laid}");
    order(&mut w, P1, CommandKind::Move { units: vec![tank], target: Vec2::from_int(280, 200) });
    run(&mut w, 25);
    assert!(hp(&w, tank) < 370, "{}", hp(&w, tank));
    assert!(w.mines().len() < laid);
}

/// A worker digs mines up without setting one off, 1.2 s each.
#[test]
fn workers_clear_mines() {
    let mut w = scene(Faction::Apa, ALL, &[(0, "APA Crane", 200, 225), (1, "GLA Worker", 160, 200)]);
    let worker = the(&w, P1, "GLA Worker");
    use_new(&mut w, &["Cluster Mines"], "Cluster Mines");
    run(&mut w, 25);
    let laid = w.mines().len();
    let aim = g2_sim::command::Aim::Point(Vec2::from_int(200, 200));
    assert_eq!(order(&mut w, P1, CommandKind::Ability { units: vec![worker], slot: 0, aim }), None);
    run(&mut w, 30);
    let left = w.mines().len();
    assert!(left < laid - 10, "{left} of {laid}");
    assert_eq!(hp(&w, worker), 100);
    run(&mut w, 170);
    assert_eq!((w.mines().len(), w.entity(worker).unwrap().order), (0, g2_sim::Order::Idle));
}

/// Carpet bombs fall in a line along the bomber's way; an artillery barrage's shells all around.
#[test]
fn bombers_and_guns_reach_the_point() {
    for (sciences, power, bombs) in [
        (&["Carpet Bombing"][..], "Carpet Bombing", 10),
        (&["Artillery Barrage 1"][..], "Artillery Barrage", 12),
        (&["Artillery Barrage 1", "Artillery Barrage 2"][..], "Artillery Barrage", 24),
        (&["Artillery Barrage 1", "Artillery Barrage 2", "Artillery Barrage 3"][..], "Artillery Barrage", 36),
    ] {
        let mut w = scene(Faction::Apa, ALL, &[(0, "APA Crane", 200, 225), (1, "APA Barracks", 200, 200)]);
        use_new(&mut w, sciences, power);
        let mut landed = 0;
        for _ in 0..25 * S {
            w.step();
            landed += w.events().iter().filter(|e| matches!(e, Event::Landed { .. })).count();
        }
        assert_eq!(landed, bombs, "{power}");
        assert_eq!(all(&w, P1, "APA Barracks").count(), 0, "{power}");
    }
}

/// A hacker takes what a supply center's owner has, up to the level's sum; nothing else will do.
#[test]
fn a_cash_hack_empties_a_supply_center() {
    let forces = [(0, "APA Crane", 200, 225), (1, "GLA Supply Stash", 200, 200), (1, "GLA Barracks", 160, 200)];
    let mut w = scene(Faction::Apa, ALL, &forces);
    let before = w.players().iter().map(|p| p.credits).collect::<Vec<_>>();
    assert_eq!(buy(&mut w, "Cash Hack 1"), None);
    assert_eq!(fire(&mut w, "Cash Hack", (160, 200)), Some(Reject::InvalidTarget));
    use_new(&mut w, &["Cash Hack 2"], "Cash Hack");
    let after: Vec<_> = w.players().iter().map(|p| p.credits).collect();
    assert_eq!(after, [before[0] + 2_000, before[1] - 2_000]);
}

/// Frenzied units do a tenth more damage for ten seconds.
#[test]
fn a_frenzy_adds_to_the_damage() {
    let mut w = scene(Faction::Apa, ALL, &[(0, "APA Warlord Tank", 200, 200), (1, "APA Bunker", 235, 200)]);
    let tank = the(&w, P0, "APA Warlord Tank");
    let shot = |w: &World| {
        w.events().iter().find_map(|e| match e {
            Event::Hit { shooter, damage, .. } if *shooter == tank => Some(*damage),
            _ => None,
        })
    };
    let next = |w: &mut World| {
        (0..10 * S)
            .find_map(|_| {
                w.step();
                shot(w)
            })
            .expect("a shot")
    };
    let plain = next(&mut w);
    use_new(&mut w, &["Frenzy 1"], "Frenzy");
    let frenzied = next(&mut w);
    assert_eq!(frenzied, plain * 110 / 100);
    run(&mut w, 11);
    assert_eq!(next(&mut w), plain);
}

/// The pulse stops vehicles and buildings for half a minute and drops aircraft; men go on.
#[test]
fn a_pulse_bomb_stops_machines() {
    let mut w = scene(
        Faction::Apa,
        ALL,
        &[
            (0, "APA Crane", 200, 225),
            (1, "GLA Scorpion Tank", 200, 200),
            (1, "GLA Rebel", 190, 200),
            (1, "GLA War Factory", 230, 200),
            (1, "EU Longbow", 200, 190),
        ],
    );
    let machines = [the(&w, P1, "GLA Scorpion Tank"), the(&w, P1, "GLA War Factory")];
    use_new(&mut w, &["Pulse Bomb"], "Pulse Bomb");
    let mut held = 0;
    for _ in 0..60 * S {
        w.step();
        held += machines.iter().all(|&m| w.entity(m).unwrap().stunned()) as u32;
    }
    assert!((30 * S - 1..=30 * S).contains(&held), "{held}");
    assert_eq!(all(&w, P1, "EU Longbow").count(), 0);
    assert_eq!(hp(&w, the(&w, P1, "GLA Rebel")), 120);
}

/// Four, eight and sixteen rebels stand up around the point at once.
#[test]
fn an_ambush_springs_up() {
    for (level, count) in [(1, 4), (2, 8), (3, 16)] {
        let mut w = scene(Faction::Gla, ALL, &[(0, "GLA Worker", 200, 225)]);
        use_new(&mut w, &["Rebel Ambush 1", "Rebel Ambush 2", "Rebel Ambush 3"][..level], "Rebel Ambush");
        assert_eq!(all(&w, P0, "GLA Rebel").count(), count);
    }
}

/// The Toxin Bomb leaves a cloud that lasts a minute.
#[test]
fn a_toxin_bomb_lingers() {
    let mut w = scene(Faction::Gla, ALL, &[(0, "GLA Worker", 200, 275), (1, "EU Recon Trooper", 260, 200)]);
    assert_eq!(buy(&mut w, "Toxin Bomb"), None);
    assert_eq!(fire(&mut w, "Toxin Bomb", (200, 250)), None);
    run(&mut w, 25);
    assert_eq!(w.clouds().len(), 1);
    // Well outside the blast, within the cloud.
    assert_eq!(all(&w, P1, "EU Recon Trooper").count(), 1, "80 away");
    run(&mut w, 60);
    assert!(w.clouds().is_empty());
}

/// Five seconds after the call a tunnel stands at the point, a way out of the network.
#[test]
fn a_sneak_attack_opens_a_tunnel() {
    let forces = [(0, "GLA Worker", 200, 225), (0, "GLA Tunnel Network", 60, 330), (0, "GLA RPG Trooper", 80, 330)];
    let mut w = scene(Faction::Gla, ALL, &forces);
    let (tunnel, man) = (the(&w, P0, "GLA Tunnel Network"), the(&w, P0, "GLA RPG Trooper"));
    assert_eq!(order(&mut w, P0, CommandKind::Garrison { units: vec![man], container: tunnel }), None);
    use_new(&mut w, &["Sneak Attack"], "Sneak Attack");
    run(&mut w, 4);
    assert_eq!(all(&w, P0, "GLA Sneak Tunnel").count(), 0);
    run(&mut w, 1);
    let tunnel = the(&w, P0, "GLA Sneak Tunnel");
    // Who went into the first tunnel comes out of the second.
    assert_eq!(order(&mut w, P0, CommandKind::Evacuate { container: tunnel }), None);
    let out = all(&w, P0, "GLA RPG Trooper").filter(|e| e.pos.distance(Vec2::from_int(200, 200)) < Fx::from_int(20));
    assert_eq!(out.count(), 1);
}

/// The ground heaves as it comes up, and throws a tank that stands there.
#[test]
fn a_sneak_attack_throws_who_stands_there() {
    let mut w = scene(Faction::Gla, ALL, &[(0, "GLA Worker", 200, 225), (1, "APA Warlord Tank", 210, 200)]);
    let tank = the(&w, P1, "APA Warlord Tank");
    use_new(&mut w, &["Sneak Attack"], "Sneak Attack");
    let (at, mut flew) = (w.entity(tank).unwrap().pos, 0);
    for _ in 0..4 * S {
        w.step();
        flew += w.entity(tank).unwrap().thrown.is_some() as u32;
    }
    assert!(flew > S / 2 && w.entity(tank).unwrap().pos.x > at.x, "{flew}");
}

/// Scrambled units are hidden for good: a shot gives one away, and then it hides again.
#[test]
fn scrambled_units_stay_hidden() {
    let mut w = scene(Faction::Gla, ALL, &[(0, "GLA Scorpion Tank", 200, 200), (1, "EU Bulldozer", 226, 200)]);
    let tank = the(&w, P0, "GLA Scorpion Tank");
    order(&mut w, P0, CommandKind::Stop { units: vec![tank] });
    use_new(&mut w, &["GPS Scrambler"], "GPS Scrambler");
    let hidden = |w: &World| w.hidden(w.entity(tank).unwrap());
    let mut seen = 0;
    for _ in 0..40 * S {
        w.step();
        seen += !hidden(&w) as u32;
    }
    assert!(seen > 0, "it fired");
    assert_eq!(all(&w, P1, "EU Bulldozer").count(), 0);
    assert!(hidden(&w));
}

/// Every science leads somewhere: to a unit, a power, a level, a training or a bounty, all of its
/// side; and every side's powers start with ones it can buy.
#[test]
fn every_science_does_something() {
    let r = rules();
    for (i, s) in r.sciences.iter().enumerate() {
        let id = g2_sim::defs::ScienceId(i as u16);
        let units = r.defs.iter().filter(|d| d.science == Some(id));
        assert!(units.clone().all(|d| d.faction == s.faction), "{}", s.name);
        let powers = r.support.iter().filter(|(_, p)| p.science == Some(id) || p.levels.iter().any(|l| l.0 == id));
        assert!(powers.clone().all(|(f, _)| s.faction.is_none_or(|g| g == *f)), "{}", s.name);
        let used = units.count() + powers.count() + s.trains.len() + s.bounty as usize;
        assert!(used > 0, "{} does nothing", s.name);
        assert!((1..=5).contains(&s.rank));
    }
}

/// A match with all of it going on replays to the same hash.
#[test]
fn a_replay_with_powers_holds() {
    use g2_sim::{MatchSetup, PlayerSetup};
    let base = rules();
    let r: &'static Rules = Box::leak(Box::new(Rules { ranks: ALL, ..*base }));
    let players = [Faction::Apa, Faction::Eu]
        .map(|faction| PlayerSetup {
            faction,
            starting_credits: 50_000,
            ai: None,
            general: None,
            team: 0,
            start: None,
            colour: None,
        })
        .to_vec();
    let setup = MatchSetup { map: crater_ridge(), seed: 7, players, options: Default::default() };
    let mut w = World::new(&setup, r);
    let at = w.start(P0).unwrap() + Vec2::from_int(30, 0);
    let id = |n: &str| r.find_science(n).unwrap();
    for s in ["Artillery Barrage 1", "Cluster Mines", "Pulse Bomb", "Frenzy 1"] {
        w.submit(P0, CommandKind::BuyScience { science: id(s) });
    }
    (0..5).for_each(|_| w.step());
    for (slot, p) in w.powers_of(P0).into_iter().enumerate() {
        if p.is_some() && w.power_wait(P0, slot as u8) == Some(0) {
            w.submit(P0, CommandKind::Power { slot: slot as u8, at });
        }
    }
    (0..40 * S).for_each(|_| w.step());
    let bytes = w.replay(&setup).encode();
    let back = g2_sim::Replay::decode(&bytes).unwrap();
    assert_eq!(g2_sim::verify_replay(&back, crater_ridge(), r).unwrap(), w.state_hash());
}

/// Each Attack 'Ems comes in from the edge and does a jet's six bombs' worth; shot down it does
/// nothing, and it is nobody's loss.
#[test]
fn attack_ems_fly_in_and_can_be_shot_down() {
    for level in 1..=3 {
        let forces = [(0, "AOC Tractor", 200, 225), (1, "GLA Tech Lab", 200, 200)];
        let mut w = scene(Faction::Aoc, ALL, &forces);
        let goal = the(&w, P1, "GLA Tech Lab");
        let full = hp(&w, goal);
        let sciences = ["Attack 'Ems 1", "Attack 'Ems 2", "Attack 'Ems 3"];
        use_new(&mut w, &sciences[..level], "Attack 'Ems");
        let mut landed = 0;
        for _ in 0..15 * S {
            w.step();
            landed += w.events().iter().filter(|e| matches!(e, Event::Landed { .. })).count();
        }
        assert_eq!(landed, level);
        assert!(hp(&w, goal) < full, "level {level}");
        assert_eq!((w.stats(P0).units_lost, all(&w, P0, "AOC Attack 'Ems").count()), (0, 0));
    }
    let mut forces = vec![(0, "AOC Tractor", 200, 225), (1, "GLA Barracks", 200, 200)];
    forces.extend((0..6).map(|i| (1, "GLA Rocket Site", 130 + 12 * i, 270 - 12 * i)));
    let mut w = scene(Faction::Aoc, ALL, &forces);
    use_new(&mut w, &["Attack 'Ems 1"], "Attack 'Ems");
    let mut landed = 0;
    for _ in 0..15 * S {
        w.step();
        landed += w.events().iter().filter(|e| matches!(e, Event::Landed { .. })).count();
    }
    assert_eq!((landed, all(&w, P0, "AOC Attack 'Ems").count()), (0, 0));
}

/// The Flamboyance leaves its Pond one by one; the rest never does once that is gone.
#[test]
fn a_flamboyance_needs_its_pond() {
    for stands in [true, false] {
        let mut forces = POND.to_vec();
        forces.push((1, "GLA Command Center", 200, 200));
        let mut w = scene(Faction::Aoc, ALL, &forces);
        let pond = the(&w, P0, "AOC Flamingo Pond");
        let wait = wait(&w, "The Flamboyance").expect("a pond");
        assert_eq!(wait, 300 * S);
        (0..wait).for_each(|_| w.step());
        assert_eq!(fire(&mut w, "The Flamboyance", SPOT), None);
        let mut landed = 0;
        for t in 0..20 * S {
            if !stands && t == 4 * S {
                order(&mut w, P0, CommandKind::Sell { building: pond });
            }
            w.step();
            landed += w.events().iter().filter(|e| matches!(e, Event::Landed { .. })).count();
        }
        assert!(if stands { landed == 8 } else { (1..8).contains(&landed) }, "{landed}, stands: {stands}");
    }
}

/// Eight drones, each at another enemy as far as there are any, far from all that is its own.
#[test]
fn a_cobweb_goes_for_what_is_there() {
    let mut forces = vec![(0, "AOC Eavesdropper", 200, 262)];
    forces.extend((0..4).map(|i| (1, "GLA Technical", 190 + 6 * i, 200)));
    let mut w = scene(Faction::Aoc, ALL, &forces);
    let there = Vec2::from_int(200, 200);
    let slot = slot(&w, "Cobweb");
    assert_eq!(buy(&mut w, "Cobweb"), None);
    assert_eq!(order(&mut w, P0, CommandKind::Power { slot, at: there }), None);
    let mut most = 0;
    for _ in 0..10 * S {
        w.step();
        most = most.max(all(&w, P0, "AOC FPV Drone").count());
    }
    assert!(most >= 3, "{most} at once");
    assert_eq!(all(&w, P1, "GLA Technical").count(), 0);
}

/// What the target shows: a power that isn't blind only where its player has been, men only on open ground.
#[test]
fn a_power_can_only_be_aimed_where_it_works() {
    let w = scene(Faction::Gla, ALL, &[(0, "GLA Scud Storm", 60, 300)]);
    let may = |w: &World, name: &str, x, y| w.may_aim(P0, slot(w, name), Vec2::from_int(x, y));
    assert!(may(&w, "Scud Storm", 200, 200), "blind");
    assert!(!may(&w, "Rebel Ambush", 60, 330), "not bought");
    let mut w = w;
    assert_eq!(buy(&mut w, "Rebel Ambush 1"), None);
    assert!(may(&w, "Rebel Ambush", 60, 335) && !may(&w, "Rebel Ambush", 200, 200), "only where they have been");
}
