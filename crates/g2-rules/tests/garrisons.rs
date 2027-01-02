//! Garrisons, through public commands only: infantry enter civilian buildings and transports,
//! fire out of buildings from their edge, can't be shot inside, die with what they are in, and
//! leave it neutral again once out.

mod common;

use common::*;
use g2_rules::ids::*;
use g2_rules::{crater_ridge, rules};
use g2_sim::command::{Aim, Reject};
use g2_sim::map::House;
use g2_sim::mission::Force;
use g2_sim::{AiLevel, Angle, CommandKind, EntityId, Faction, Fx, MapDef, Order, PlayerId, Vec2, World};

/// Crater Ridge with a town house in the middle.
fn town(sides: [Faction; 2], forces: &[Force]) -> Stage {
    town_of([Fx::from_ratio(27, 10); 2], sides, forces)
}

/// The same, its walls `body` from the middle and turned by 30 degrees.
fn town_of(body: [Fx; 2], sides: [Faction; 2], forces: &[Force]) -> Stage {
    let mut map: MapDef = crater_ridge();
    let facing = Angle::degrees(30);
    map.civilians = vec![House { at: Vec2::from_int(200, 200), radius: Fx::from_int(3), body, facing }];
    let cc = |f| rules().command_center(f);
    let mut all = vec![Force::new(0, cc(sides[0]), 60, 60), Force::new(1, cc(sides[1]), 340, 340)];
    all.extend_from_slice(forces);
    stage_on(map, &sides, &[], all)
}

fn garrison(w: &mut World, who: PlayerId, units: &[EntityId], container: EntityId) {
    assert_eq!(order(w, who, CommandKind::Garrison { units: units.to_vec(), container }), vec![]);
    until(w, 60 * S, "getting in", |w| {
        units.iter().all(|&u| w.entity(u).is_none_or(|e| e.inside.is_some() || e.order == Order::Idle))
    });
}

/// A map's houses are the civilian buildings that fit their footprint best, a thin tower the
/// smallest.
#[test]
fn a_maps_houses_become_buildings_by_size() {
    let r = rules();
    for (radius, def) in
        [(1, SHANTY), (2, SHANTY), (3, TOWN_HOUSE), (4, TOWN_HOUSE), (5, URBAN_BLOCK), (30, URBAN_BLOCK)]
    {
        assert_eq!(r.civilian_for(Fx::from_int(radius)), Some(def), "{radius}");
    }
}

/// A town house holds ten soldiers, and only infantry: an eleventh and a tank are refused. It
/// becomes its occupants' while they are inside and neutral again once they leave.
#[test]
fn infantry_take_a_civilian_building_up_to_its_capacity() {
    let forces = [Force::new(0, EU_RANGER, 180, 180).times(11), Force::new(0, EU_AEGIS, 215, 215)];
    let mut w = town([Faction::Eu, Faction::Gla], &forces).w;
    let (house, tank) = (first(&w, None, TOWN_HOUSE), first(&w, P0, EU_AEGIS));
    let into = CommandKind::Garrison { units: vec![tank], container: house };
    assert_eq!(order(&mut w, P0, into), vec![Reject::CannotGarrison]);
    let squad = all(&w, P0, EU_RANGER);
    garrison(&mut w, P0, &squad, house);
    let inside: Vec<_> = squad.iter().filter(|&&s| w.entity(s).unwrap().inside == Some(house)).copied().collect();
    assert_eq!((inside.len(), w.occupants(house).len()), (10, 10), "ten fit");
    assert_eq!(w.entity(house).unwrap().owner, Some(P0));
    assert_eq!(order(&mut w, P1, CommandKind::Evacuate { container: house }), vec![Reject::NotOwner]);
    assert_eq!(order(&mut w, P0, CommandKind::Evacuate { container: house }), vec![]);
    assert!(w.occupants(house).is_empty());
    assert_eq!(w.entity(house).unwrap().owner, None, "empty again, so neutral");
    for &s in &inside {
        let gap = w.entity(s).unwrap().pos.distance(w.entity(house).unwrap().pos);
        assert!(gap >= rules().def(TOWN_HOUSE).radius, "stepped out at {gap:?}, inside the walls");
    }
}

/// A map's building may be much longer than wide: men get in at its end wall as well as at its
/// side, a tank drives round it and not through its ends, and flamethrowers reach it.
#[test]
fn a_long_house_is_as_long_as_its_walls() {
    let half = [Fx::from_int(3), Fx::from_int(14)];
    let forces = [
        // Off its end, off its side, and a tank beyond the far end.
        Force::new(0, EU_RANGER, 220, 235).times(2),
        Force::new(0, EU_RANGER, 180, 210).times(2),
        Force::new(0, EU_AEGIS, 217, 182),
        Force::new(1, APA_DRAGON, 270, 290).times(4),
    ];
    let mut w = town_of(half, [Faction::Eu, Faction::Apa], &forces).w;
    let (house, tank) = (first(&w, None, TOWN_HOUSE), first(&w, P0, EU_AEGIS));
    let squad = all(&w, P0, EU_RANGER);
    // The end wall lies about there, 12 along the way it faces (30 degrees from +y).
    let end = Vec2::from_int(206, 210);
    order(&mut w, P0, CommandKind::Move { units: vec![tank], target: Vec2::from_int(190, 218) });
    for _ in 0..30 * S {
        run(&mut w, 1);
        let gap = w.entity(tank).unwrap().pos.distance(end);
        assert!(gap > Fx::from_int(3), "the tank is in the house, {gap:?} from its end");
    }
    assert!(w.entity(tank).unwrap().pos.distance(Vec2::from_int(190, 218)) < Fx::from_int(4), "it got round");
    garrison(&mut w, P0, &squad, house);
    assert_eq!(w.occupants(house).len(), 4, "all got in");
    let dragons = all(&w, P1, APA_DRAGON);
    let near = Vec2::from_int(212, 222);
    assert_eq!(order(&mut w, P1, CommandKind::AttackMove { units: dragons, target: near }), vec![]);
    until(&mut w, 60 * S, "they are burnt out", |w| w.occupants(house).is_empty());
    run(&mut w, 1);
    assert_eq!(w.entity(house).unwrap().owner, None, "it is anybody's again");
}

/// Building beside a long house, its walls count and not a circle: there is room off its side
/// where there is none off its end.
#[test]
fn a_long_house_keeps_only_the_ground_within_its_walls() {
    let half = [Fx::from_int(3), Fx::from_int(14)];
    let w = town_of(half, [Faction::Eu, Faction::Apa], &[]).w;
    let at = w.entity(first(&w, None, TOWN_HOUSE)).unwrap().pos;
    let [wide, long] = rules().def(EU_POWER).body.unwrap();
    let off = half[0] + wide + long;
    let place = |deg| w.check_placement(EU_POWER, at + Angle::degrees(deg).ahead().scale(off), Angle(0));
    assert_eq!([place(30), place(210)], [Err(Reject::InvalidPlacement); 2], "off its ends");
    assert_eq!([place(120), place(300)], [Ok(()); 2], "off its sides");
}

/// Riflemen inside reach their range from the building's edge. They can't be targeted; the
/// building is shot instead.
#[test]
fn a_garrison_fires_from_the_edge_and_cannot_be_targeted() {
    let rifle = rules().def(EU_RANGER).weapon().unwrap().range;
    let edge = rules().def(TOWN_HOUSE).radius;
    // Out of a rifle's reach from the middle, within it from the wall.
    let far = 200 + (edge + rifle).floor_int() - 1;
    let forces = [
        Force::new(0, EU_RANGER, 185, 200),
        Force::new(1, GLA_WORKER, far, 200),
        Force::new(1, GLA_SCORPION, 200, 290),
    ];
    let mut w = town([Faction::Eu, Faction::Gla], &forces).w;
    let (house, squad) = (first(&w, None, TOWN_HOUSE), first(&w, P0, EU_RANGER));
    let (worker, tank) = (first(&w, P1, GLA_WORKER), first(&w, P1, GLA_SCORPION));
    garrison(&mut w, P0, &[squad], house);
    until(&mut w, 30 * S, "the garrison shoots the worker", |w| hit(w, squad, worker));
    order(&mut w, P1, CommandKind::Move { units: vec![tank], target: Vec2::from_int(200, 230) });
    until(&mut w, 60 * S, "the tank is there", |w| w.entity(tank).unwrap().pos.y < Fx::from_int(240));
    let at = CommandKind::Attack { units: vec![tank], target: squad };
    assert_eq!(order(&mut w, P1, at), vec![Reject::CannotAttack]);
    let hp = w.entity(squad).unwrap().hp;
    run(&mut w, 10 * S);
    assert_eq!(w.entity(squad).unwrap().hp, hp, "the soldier inside was hit");
    assert!(w.entity(house).unwrap().hp < rules().def(TOWN_HOUSE).hp, "the tank fired at the house");
}

/// A house down to about a third of its hit points throws out who holds it, unharmed, and takes nobody in again.
#[test]
fn an_unsafe_house_holds_nobody() {
    let forces = [Force::new(0, GLA_REBEL, 185, 200).times(2), Force::new(1, APA_WARLORD, 200, 245).times(4)];
    let mut w = town([Faction::Gla, Faction::Apa], &forces).w;
    let house = first(&w, None, TOWN_HOUSE);
    let (squad, tanks) = (all(&w, P0, GLA_REBEL), all(&w, P1, APA_WARLORD));
    garrison(&mut w, P0, &squad, house);
    let full: Vec<i32> = squad.iter().map(|&s| w.entity(s).unwrap().hp).collect();
    assert_eq!(order(&mut w, P1, CommandKind::Attack { units: tanks, target: house }), vec![]);
    until(&mut w, 120 * S, "they come out", |w| w.occupants(house).is_empty());
    let e = w.entity(house).unwrap();
    let share = e.hp * 100 / rules().def(TOWN_HOUSE).hp;
    assert!(e.owner.is_none() && (15..=35).contains(&share), "{share}% left");
    let now: Vec<i32> = squad.iter().map(|&s| w.entity(s).unwrap().hp).collect();
    assert_eq!(now, full);
    let again = CommandKind::Garrison { units: squad, container: house };
    assert_eq!(order(&mut w, P0, again), vec![Reject::CannotGarrison]);
}

/// An empty house is left alone until somebody is told to fire at it; then it comes down.
#[test]
fn an_empty_house_is_shot_down_on_order() {
    let forces = [Force::new(0, APA_WARLORD, 200, 235).times(4), Force::new(1, GLA_SCORPION, 340, 300)];
    let mut w = town([Faction::Apa, Faction::Gla], &forces).w;
    let (house, tanks) = (first(&w, None, TOWN_HOUSE), all(&w, P0, APA_WARLORD));
    let full = w.entity(house).unwrap().hp;
    let there = CommandKind::AttackMove { units: tanks.clone(), target: Vec2::from_int(200, 225) };
    assert_eq!(order(&mut w, P0, there), vec![]);
    run(&mut w, 15 * S);
    assert_eq!(w.entity(house).unwrap().hp, full, "nobody told them to");
    // Who has never been there can't have it shot at.
    let far = CommandKind::Attack { units: vec![first(&w, P1, GLA_SCORPION)], target: house };
    assert_eq!(order(&mut w, P1, far), vec![Reject::CannotAttack]);
    assert_eq!(order(&mut w, P0, CommandKind::Attack { units: tanks.clone(), target: house }), vec![]);
    until(&mut w, 180 * S, "the house falls", |w| w.entity(house).is_none());
    run(&mut w, 2);
    assert!(tanks.iter().all(|&t| w.entity(t).unwrap().order == Order::Idle));
    assert_eq!(w.stats(P0).kills, 0, "nobody's loss is no kill");
}

/// Shells that fall beside an empty house hurt it too.
#[test]
fn what_goes_off_beside_a_house_hurts_it() {
    // A lookout for the gun.
    let forces = [
        Force::new(0, APA_THUNDERFIST, 200, 135),
        Force::new(0, APA_CRANE, 170, 175),
        Force::new(1, GLA_WORKER, 200, 194),
    ];
    let mut w = town([Faction::Apa, Faction::Gla], &forces).w;
    let (house, gun, man) = (first(&w, None, TOWN_HOUSE), first(&w, P0, APA_THUNDERFIST), first(&w, P1, GLA_WORKER));
    let full = w.entity(house).unwrap().hp;
    assert_eq!(order(&mut w, P0, CommandKind::Attack { units: vec![gun], target: man }), vec![]);
    until(&mut w, 60 * S, "the house is hit", |w| w.entity(house).unwrap().hp < full);
}

/// Tanks firing at a held house leave it be once those inside have gone.
#[test]
fn nobody_goes_on_firing_at_a_house_that_was_left() {
    let forces = [Force::new(0, GLA_REBEL, 185, 200).times(2), Force::new(1, APA_WARLORD, 200, 245).times(2)];
    let mut w = town([Faction::Gla, Faction::Apa], &forces).w;
    let house = first(&w, None, TOWN_HOUSE);
    let (squad, tanks) = (all(&w, P0, GLA_REBEL), all(&w, P1, APA_WARLORD));
    garrison(&mut w, P0, &squad, house);
    order(&mut w, P1, CommandKind::Attack { units: tanks.clone(), target: house });
    let full = rules().def(TOWN_HOUSE).hp;
    until(&mut w, 60 * S, "they fire", |w| w.entity(house).unwrap().hp < full * 9 / 10);
    order(&mut w, P0, CommandKind::Evacuate { container: house });
    let aims = |w: &World| tanks.iter().any(|&t| w.entity(t).unwrap().order.target() == Some(house));
    assert!(!aims(&w));
    // What was in the air still hits it.
    run(&mut w, 2 * S);
    let left = w.entity(house).unwrap().hp;
    run(&mut w, 10 * S);
    assert_eq!(w.entity(house).unwrap().hp, left);
}

/// Who is inside something as it is destroyed: nobody in a bunker is hurt, a troop carrier's men lose a tenth
/// of their hit points, a bus wreck's their lives.
#[test]
fn some_get_out_of_a_wreck() {
    for (hold, man, foe, lost) in [
        (APA_BUNKER, APA_RED_GUARD, EU_AEGIS, Some(0)),
        (APA_TROOP_CARRIER, APA_RED_GUARD, EU_AEGIS, Some(10)),
        (EU_APC, EU_RANGER, APA_WARLORD, Some(10)),
        (rules().find("GLA Battle Bus Wreck").unwrap(), GLA_REBEL, APA_WARLORD, None),
    ] {
        let side = |d| rules().def(d).faction.unwrap();
        // The tanks are too close to turn on the men before they are counted.
        // An empty wreck is gone in a second.
        let beside = if lost.is_none() { 189 } else { 180 };
        let forces = [
            Force::new(0, hold, 200, 120),
            Force::new(0, man, beside, 120).times(2),
            Force::new(1, foe, 200, 160).times(4),
        ];
        let mut w = town([side(hold), side(foe)], &forces).w;
        let (box_, men, tanks) = (first(&w, P0, hold), all(&w, P0, man), all(&w, P1, foe));
        garrison(&mut w, P0, &men, box_);
        assert_eq!(w.occupants(box_).len(), 2);
        order(&mut w, P1, CommandKind::Attack { units: tanks, target: box_ });
        // A tank may have hit one on the way in, and a carrier heals.
        let mut before = Vec::new();
        until(&mut w, 180 * S, "its end", |w| {
            let stands = w.entity(box_).is_some();
            if stands {
                before = men.iter().map(|&m| w.entity(m).unwrap().hp).collect();
            }
            !stands
        });
        for (&m, had) in men.iter().zip(before) {
            let left = w.entity(m).map(|e| (e.hp, w.max_hp(e)));
            assert_eq!(left, lost.map(|l| left.map_or((0, 0), |l2| (had - l2.1 * l / 100, l2.1))), "{hold:?}");
        }
    }
}

/// One man gets out, of a carrier or of a house, and the others stay; a stranger can't call him. With the last
/// the house is nobody's again.
#[test]
fn one_man_gets_out() {
    let forces = [Force::new(0, EU_APC, 150, 120), Force::new(0, EU_ROCKETS, 140, 110).times(2)];
    let mut s = town([Faction::Eu, Faction::Gla], &forces);
    let w = &mut s.w;
    let (apc, house, men) = (first(w, P0, EU_APC), first(w, None, TOWN_HOUSE), all(w, P0, EU_ROCKETS));
    for container in [apc, house] {
        garrison(w, P0, &men, container);
        let out = |man| CommandKind::LetOut { units: vec![man], container };
        assert_eq!(order(w, P1, out(men[0])), vec![Reject::CannotGarrison]);
        assert_eq!(order(w, P0, out(men[0])), vec![]);
        assert_eq!(w.occupants(container), men[1..]);
        assert_eq!(order(w, P0, out(men[0])), vec![Reject::CannotGarrison], "out already");
        assert_eq!(w.entity(container).unwrap().owner, Some(P0));
        assert_eq!(order(w, P0, out(men[1])), vec![]);
        // The next through a carrier's door a quarter of a second after him.
        run(w, 8);
        assert!(w.occupants(container).is_empty());
    }
    assert_eq!(w.entity(house).unwrap().owner, None);
    s.replays();
}

/// A troop carrier's passengers ride along and get out where it stops.
#[test]
fn an_apc_carries_infantry() {
    let forces = [Force::new(0, EU_APC, 150, 120), Force::new(0, EU_ROCKETS, 140, 110).times(2)];
    let mut w = town([Faction::Eu, Faction::Gla], &forces).w;
    let (apc, squad) = (first(&w, P0, EU_APC), all(&w, P0, EU_ROCKETS));
    garrison(&mut w, P0, &squad, apc);
    assert!(squad.iter().all(|&s| w.entity(s).unwrap().inside == Some(apc)));
    let dest = Vec2::from_int(250, 150);
    walk(&mut w, apc, dest);
    for &s in &squad {
        assert_eq!(w.entity(s).unwrap().pos, w.entity(apc).unwrap().pos, "a passenger was left behind");
    }
    assert_eq!(order(&mut w, P0, CommandKind::Evacuate { container: apc }), vec![]);
    until(&mut w, 3 * S, "everyone out", |w| w.occupants(apc).is_empty());
    for &s in &squad {
        let e = w.entity(s).unwrap();
        assert!(e.inside.is_none() && e.pos.distance(dest) < Fx::from_int(15));
    }
}

/// What drives gets into a long wagon from whichever side it comes, its ends too, instead of driving round it.
#[test]
fn vehicles_get_into_a_wagon_from_any_side() {
    let round = [(150, 120), (110, 120), (130, 140), (130, 100)];
    let drones = round.map(|(x, y)| Force::new(0, EU_SENTRY, x, y));
    let forces = [&[Force::new(0, EU_WAGON, 130, 120)][..], &drones].concat();
    let mut w = town([Faction::Eu, Faction::Gla], &forces).w;
    let (wagon, drones) = (first(&w, P0, EU_WAGON), all(&w, P0, EU_SENTRY));
    for d in drones {
        assert_eq!(order(&mut w, P0, CommandKind::Garrison { units: vec![d], container: wagon }), vec![]);
        until(&mut w, 15 * S, "the drone inside", |w| w.entity(d).unwrap().inside == Some(wagon));
    }
}

/// Five men ride in a Fox and fire out of it at what it is sent for; a sixth stays out, and they die with it.
#[test]
fn men_fire_out_of_a_fox() {
    let forces = [
        Force::new(0, EU_FOX, 150, 120),
        Force::new(0, EU_ROCKETS, 140, 110).times(6),
        Force::new(1, APA_POWER, 220, 120),
        Force::new(1, APA_WARLORD, 300, 300).times(9),
    ];
    let mut w = town([Faction::Eu, Faction::Apa], &forces).w;
    let (fox, squad, plant) = (first(&w, P0, EU_FOX), all(&w, P0, EU_ROCKETS), first(&w, P1, APA_POWER));
    w.submit(P0, CommandKind::Garrison { units: squad.clone(), container: fox });
    run(&mut w, 15 * S);
    let inside = w.occupants(fox);
    assert_eq!(inside.len(), 5, "a sixth got in, or one of the five didn't");
    order(&mut w, P0, CommandKind::Attack { units: vec![fox], target: plant });
    let mut fired = Vec::new();
    until(&mut w, 30 * S, "all five to fire", |w| {
        fired.extend(inside.iter().copied().filter(|&m| hit(w, m, plant)));
        inside.iter().all(|m| fired.contains(m))
    });
    let tanks = all(&w, P1, APA_WARLORD);
    order(&mut w, P1, CommandKind::Attack { units: tanks, target: fox });
    until(&mut w, 120 * S, "the Fox's end", |w| w.entity(fox).is_none());
    assert!(inside.iter().all(|&m| w.entity(m).is_none()), "somebody got out of the wreck");
}

/// A player defeated while holding a civilian building leaves it standing and neutral, and
/// holding one doesn't keep them in.
#[test]
fn a_defeated_players_building_turns_neutral() {
    let mut w = town([Faction::Gla, Faction::Eu], &[Force::new(1, EU_RANGER, 185, 200)]).w;
    let (house, squad) = (first(&w, None, TOWN_HOUSE), first(&w, P1, EU_RANGER));
    garrison(&mut w, P1, &[squad], house);
    assert_eq!(order(&mut w, P1, CommandKind::Surrender), vec![]);
    run(&mut w, 2);
    assert_eq!(w.entity(house).expect("the house was removed with its holder").owner, None);
    assert!(w.occupants(house).is_empty() && w.player(P1).defeated);
}

#[test]
fn matches_with_garrisons_replay_exactly() {
    let mut s = town([Faction::Eu, Faction::Gla], &[Force::new(0, EU_RANGER, 185, 185)]);
    let (house, squad) = (first(&s.w, None, TOWN_HOUSE), first(&s.w, P0, EU_RANGER));
    garrison(&mut s.w, P0, &[squad], house);
    run(&mut s.w, 5 * S);
    assert_eq!(order(&mut s.w, P0, CommandKind::Evacuate { container: house }), vec![]);
    run(&mut s.w, 5 * S);
    assert!(s.replays().commands.iter().any(|c| matches!(c.kind, CommandKind::Garrison { .. })));
}

/// A Hard AI keeps three men with rockets and another in each of its first two cannon turrets, and
/// trains those it lacks, as Zero Hour's does. Easy leaves them empty (and so does Normal, which in a
/// mission plays as Hard).
#[test]
fn hard_mans_its_cannon_turrets() {
    for level in [AiLevel::Easy, AiLevel::Hard] {
        let forces = vec![
            Force::new(1, rules().command_center(Faction::Eu), 60, 60),
            Force::new(1, EU_POWER, 60, 110),
            Force::new(1, EU_BARRACKS, 110, 60),
            Force::new(1, EU_CANNON_TURRET, 110, 110),
            Force::new(1, EU_CANNON_TURRET, 135, 85),
            Force::new(1, EU_CANNON_TURRET, 85, 135),
            // Money comes in: without any, everyone goes out for a last attack.
            Force::new(1, EU_SUPPLY, 100, 75),
            Force::new(1, EU_HARVESTER, 120, 75),
            // An army that can spare them, and some of the men.
            Force::new(1, EU_AEGIS, 150, 110).times(14),
            Force::new(1, EU_ROCKETS, 95, 95).times(2),
            Force::new(0, rules().command_center(Faction::Gla), 340, 340),
        ];
        let mut w = seated(crater_ridge(), &[(Faction::Gla, None), (Faction::Eu, Some(level))], forces).w;
        let turrets = all(&w, P1, EU_CANNON_TURRET);
        let crews = |w: &World| -> Vec<[usize; 2]> {
            let count = |t, def| w.occupants(t).into_iter().filter(|&m| w.entity(m).unwrap().def == def).count();
            turrets.iter().map(|&t| [count(t, EU_ROCKETS), count(t, EU_RANGER)]).collect()
        };
        run(&mut w, 150 * S);
        let want = if level == AiLevel::Hard { [[3, 1], [3, 1], [0, 0]] } else { [[0, 0]; 3] };
        assert_eq!(crews(&w), want, "{level:?}");
        // They stay in there.
        run(&mut w, 60 * S);
        assert_eq!(crews(&w), want, "{level:?}, later");
    }
}

/// A Hard AI keeps five Tank Hunters in each bunker, up to four of them, as Zero Hour's does, and
/// leaves its Red Guards out of it. With an army too small to spare anyone it leaves them empty.
#[test]
fn hard_mans_its_bunkers() {
    for tanks in [2, 14] {
        let forces = vec![
            Force::new(1, rules().command_center(Faction::Apa), 60, 60),
            Force::new(1, APA_POWER, 60, 110),
            Force::new(1, APA_BARRACKS, 110, 60),
            Force::new(1, APA_BUNKER, 110, 110),
            Force::new(1, APA_BUNKER, 130, 95),
            Force::new(1, APA_BUNKER, 95, 130),
            Force::new(1, APA_BUNKER, 75, 140),
            Force::new(1, APA_BUNKER, 140, 75),
            Force::new(1, APA_SUPPLY, 100, 75),
            Force::new(1, APA_HARVESTER, 120, 75),
            Force::new(1, APA_WARLORD, 150, 110).times(tanks),
            Force::new(1, APA_RED_GUARD, 95, 95).times(4),
            // Two short of four crews.
            Force::new(1, APA_TANK_HUNTER, 85, 95).times(18),
            Force::new(0, rules().command_center(Faction::Gla), 340, 340),
        ];
        let sides = [(Faction::Gla, None), (Faction::Apa, Some(AiLevel::Hard))];
        let mut w = seated(crater_ridge(), &sides, forces).w;
        let bunkers: Vec<_> = all(&w, P1, APA_BUNKER).into_iter().take(5).collect();
        let crews = |w: &World| -> Vec<usize> { bunkers.iter().map(|&b| w.occupants(b).len()).collect() };
        if tanks == 2 {
            run(&mut w, 10 * S);
            assert_eq!(crews(&w), [0; 5]);
            continue;
        }
        until(&mut w, 300 * S, "full bunkers", |w| crews(w) == [5, 5, 5, 5, 0]);
        let hunters = |w: &World, b| w.occupants(b).into_iter().all(|m| w.entity(m).unwrap().def == APA_TANK_HUNTER);
        assert!(bunkers.iter().all(|&b| hunters(&w, b)));
    }
}

/// The EU's Harvester carries eight, a vehicle counting for three, and lets its Recon Troopers down on
/// ropes: one on each at a time, the others stay aboard, and what it has collected is lost.
#[test]
fn a_harvester_lets_men_down_on_ropes() {
    let rocket = EU_ROCKETS;
    let (lifter, spot) = (rules().find("EU Harvester").unwrap(), Vec2::from_int(250, 150));
    let forces = [
        Force::new(0, lifter, 150, 120),
        Force::new(0, EU_RANGER, 140, 110).times(7),
        Force::new(0, rocket, 140, 130).times(2),
    ];
    let mut stage = town([Faction::Eu, Faction::Gla], &forces);
    let w = &mut stage.w;
    let (lift, men, others) = (first(w, P0, lifter), all(w, P0, EU_RANGER), all(w, P0, rocket));
    let drop = CommandKind::Ability { units: vec![lift], slot: 0, aim: Aim::Point(spot) };
    assert_eq!(order(w, P0, drop.clone()), vec![Reject::AbilityNotReady], "nobody aboard");
    garrison(w, P0, &[&men[..], &others[..1]].concat(), lift);
    assert_eq!(w.occupants(lift).len(), 8);
    assert_eq!(
        order(w, P0, CommandKind::Garrison { units: vec![others[1]], container: lift }),
        vec![Reject::CannotGarrison]
    );
    assert_eq!(order(w, P0, drop), vec![]);
    until(w, 20 * S, "the first rope", |w| w.rope_drops().iter().any(|d| !d.men.is_empty()));
    let begun = w.tick();
    let on = |w: &World| w.rope_drops().first().map_or(0, |d| d.men.len());
    let mut most = 0;
    until(w, 20 * S, "the last man down", |w| {
        most = most.max(on(w));
        w.entity(lift).unwrap().order == Order::Idle
    });
    let took = w.tick() - begun;
    assert!((100 + 27..=100 + 18 + 45).contains(&took), "{took}");
    assert!(most >= 5, "{most} on the ropes at once");
    for &m in &men {
        let m = w.entity(m).unwrap();
        assert!(m.inside.is_none() && m.pos.distance(spot) < Fx::from_int(8), "{:?}", m.pos);
    }
    assert_eq!(w.occupants(lift), vec![others[0]]);
    assert!(w.rope_drops().is_empty());
    stage.replays();
}

/// Let down on a held house each man takes on two: with the second he falls himself, and who finds
/// nobody left moves in.
#[test]
fn men_on_ropes_storm_a_house() {
    let lifter = rules().find("EU Harvester").unwrap();
    for (foes, left, holds) in [(3, 2, true), (1, 3, true), (0, 3, true), (5, 1, true), (8, 0, false)] {
        let forces = [
            Force::new(0, lifter, 150, 120),
            Force::new(0, EU_RANGER, 140, 110).times(3),
            Force::new(1, GLA_REBEL, 215, 215).times(foes.max(1)),
        ];
        let mut stage = town([Faction::Eu, Faction::Gla], &forces);
        let w = &mut stage.w;
        let (lift, men, rebels) = (first(w, P0, lifter), all(w, P0, EU_RANGER), all(w, P1, GLA_REBEL));
        let house = w.entities().find(|e| e.body.is_some() && e.owner.is_none()).unwrap().id;
        garrison(w, P0, &men, lift);
        if foes > 0 {
            garrison(w, P1, &rebels, house);
        }
        // Somebody has to see it; the lifter does from afar.
        let kind = CommandKind::Ability { units: vec![lift], slot: 0, aim: Aim::Unit(house) };
        assert_eq!(order(w, P0, kind), vec![]);
        until(w, 40 * S, "the last man down", |w| {
            w.entity(lift).is_none_or(|l| l.order == Order::Idle) && w.rope_drops().is_empty()
        });
        run(w, 2);
        let alive = men.iter().filter(|&&m| w.entity(m).is_some()).count();
        assert_eq!(alive, left, "{foes} inside");
        let ours = w.entity(house).unwrap().owner == Some(P0);
        assert_eq!(ours, holds, "{foes} inside");
        assert_eq!(w.occupants(house).len(), if holds { left } else { foes as usize - 6 }, "{foes} inside");
        stage.replays();
    }
}

/// Shot down with men on its ropes, those stand on the ground, and whoever is still aboard is lost.
#[test]
fn a_lifter_lost_over_the_drop() {
    let lifter = rules().find("EU Harvester").unwrap();
    let forces = [
        Force::new(0, lifter, 150, 120),
        Force::new(0, EU_RANGER, 140, 110).times(8),
        Force::new(1, EU_ROCKETS, 285, 150).times(12),
    ];
    let mut stage = town([Faction::Eu, Faction::Eu], &forces);
    let w = &mut stage.w;
    let (lift, men) = (first(w, P0, lifter), all(w, P0, EU_RANGER));
    garrison(w, P0, &men, lift);
    order(w, P0, CommandKind::Ability { units: vec![lift], slot: 0, aim: Aim::Point(Vec2::from_int(250, 150)) });
    // On the ropes or down already when it was last seen.
    let mut roped = Vec::new();
    until(w, 20 * S, "its loss", |w| {
        let lost = w.entity(lift).is_none();
        if !lost {
            let on = |m: &EntityId| w.rope_drops().iter().any(|d| d.men.iter().any(|r| r.man == *m));
            let down = |m: &EntityId| w.entity(*m).is_some_and(|e| e.inside.is_none());
            roped = men.iter().copied().filter(|m| on(m) || down(m)).collect();
        }
        lost
    });
    assert!((1..8).contains(&roped.len()) && w.rope_drops().is_empty(), "{roped:?}");
    for &m in &men {
        assert_eq!(w.entity(m).is_some_and(|e| e.inside.is_none()), roped.contains(&m));
    }
    stage.replays();
}
