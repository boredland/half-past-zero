//! Rules every side has alike, as Zero Hour's data gives them: what a building sells for and who
//! can't take it, who mends whom, what hides for how long, how one gets out of a carrier.

mod common;

use common::*;
use g2_rules::ids::*;
use g2_rules::{crater_ridge, generals, rules};
use g2_sim::defs::Act;
use g2_sim::mission::Force;
use g2_sim::{CommandKind, DefId, EntityId, Faction, Fx, Order, PlayerId, Reject, Vec2, World};

const P2: PlayerId = PlayerId(2);

fn hidden(w: &World, id: EntityId) -> bool {
    w.hidden(w.entity(id).unwrap())
}

/// P1's shrapnel tanks shoot `target` below `hp`, one after another if it defends itself, and drive off.
fn wound(w: &mut World, target: EntityId, hp: i32) {
    for t in 0..300 * S {
        if w.entity(target).unwrap().hp < hp {
            break;
        }
        assert!(t + 1 < 300 * S, "not wounded");
        let tank = first(w, P1, GLA_SHRAPNEL_TANK);
        if t % S == 0 && !matches!(w.entity(tank).unwrap().order, Order::Attack { .. }) {
            let sees = w.sees(P1, w.entity(target).unwrap());
            let to = w.entity(target).unwrap().pos + Vec2::from_int(35, 35);
            let units = vec![tank];
            w.submit(
                P1,
                if sees { CommandKind::Attack { units, target } } else { CommandKind::Move { units, target: to } },
            );
        }
        w.step();
    }
    let units = all(w, P1, GLA_SHRAPNEL_TANK);
    order(w, P1, CommandKind::Move { units, target: Vec2::from_int(300, 300) });
    run(w, 15 * S);
}

/// src: `RefundValue` of the supply buildings and the tunnel; the AOC's is ours, at China's share.
#[test]
fn supply_buildings_and_tunnels_sell_for_their_own_figure() {
    let figures =
        [(EU_SUPPLY, 400), (APA_SUPPLY, 450), (GLA_STASH, 650), (GLA_TUNNEL, 100), (AOC_SUPPLY, 450), (EU_POWER, 400)];
    for (def, pays) in figures {
        let forces = vec![Force::new(0, EU_CC, 80, 80), Force::new(0, def, 150, 150), Force::new(1, GLA_CC, 320, 320)];
        let mut w = stage(&[Faction::Eu, Faction::Gla], forces).w;
        let building = first(&w, P0, def);
        assert_eq!(w.sale_price(building), Some(pays), "{}", rules().def(def).name);
        let before = w.player(P0).credits;
        assert_eq!(order(&mut w, P0, CommandKind::Sell { building }), vec![]);
        until(&mut w, 10 * S, "gone", |w| w.entity(building).is_none());
        assert_eq!(w.player(P0).credits, before + pays);
    }
}

/// src: `IMMUNE_TO_CAPTURE` on the tunnel, the Sneak Attack's, the Palace and the Internet Center.
#[test]
fn some_buildings_cannot_be_taken() {
    for d in [GLA_TUNNEL, GLA_TECH_LAB, EU_ROCKET_TURRET] {
        assert!(!Act::Capture.takes(rules().def(d)), "{}", rules().def(d).name);
    }
    for d in [EU_TECH_LAB, APA_TECH_LAB, GLA_BLACK_MARKET, GLA_SCUD, EU_DROP_ZONE] {
        assert!(Act::Capture.takes(rules().def(d)), "{}", rules().def(d).name);
    }
}

/// A war factory mends every ground vehicle of its side's, whoever built it, a friend's too; a
/// barracks every soldier, but its own player's alone.
#[test]
fn any_factory_mends_any_vehicle() {
    let sides = [Faction::Apa, Faction::Gla, Faction::Eu];
    let forces = vec![
        Force::new(0, APA_CC, 40, 40),
        Force::new(0, APA_FACTORY, 110, 110),
        Force::new(0, GLA_BARRACKS, 60, 110),
        Force::new(0, EU_AEGIS, 110, 160),
        Force::new(0, EU_RANGER, 60, 160),
        Force::new(2, EU_CC, 360, 40),
        Force::new(2, EU_FOX, 150, 160),
        Force::new(2, EU_ROCKETS, 190, 160),
        Force::new(1, GLA_CC, 360, 360),
        Force::new(1, GLA_SHRAPNEL_TANK, 300, 300).times(4),
    ];
    let mut s = stage_on(crater_ridge(), &sides, &[1, 2, 1], forces);
    let w = &mut s.w;
    let (factory, barracks) = (first(w, P0, APA_FACTORY), first(w, P0, GLA_BARRACKS));
    let hurt = [(P0, EU_AEGIS), (P0, EU_RANGER), (P2, EU_FOX), (P2, EU_ROCKETS)].map(|(p, d)| {
        let id = first(w, p, d);
        let full = w.entity(id).unwrap().hp;
        wound(w, id, full);
        (p, id, full)
    });
    let [tank, man, guest, stranger] = hurt;
    let sent = |w: &mut World, (p, id, _): (PlayerId, EntityId, i32), target| {
        order(w, p, CommandKind::Repair { units: vec![id], target })
    };
    assert_eq!(sent(w, tank, barracks), vec![Reject::CannotRepair]);
    assert_eq!(sent(w, man, factory), vec![Reject::CannotRepair]);
    assert_eq!(sent(w, stranger, barracks), vec![Reject::CannotRepair], "a friend's barracks");
    for (who, at) in [(tank, factory), (guest, factory), (man, barracks)] {
        assert_eq!(sent(w, who, at), vec![]);
        until(w, 60 * S, "mended", |w| w.entity(who.1).unwrap().hp == who.2);
    }
    s.replays();
}

/// A helicopter mends at any airfield of its side's, by as much a second as a plane on its stand.
#[test]
fn a_helicopter_mends_at_any_airfield() {
    let forces = vec![
        Force::new(0, APA_CC, 40, 40),
        Force::new(0, APA_AIRFIELD, 110, 110),
        Force::new(0, EU_LONGBOW, 110, 180),
        Force::new(1, GLA_CC, 360, 360),
        Force::new(1, GLA_RPG, 130, 220),
    ];
    let mut w = stage(&[Faction::Apa, Faction::Gla], forces).w;
    let (field, heli, man) = (first(&w, P0, APA_AIRFIELD), first(&w, P0, EU_LONGBOW), first(&w, P1, GLA_RPG));
    let full = w.entity(heli).unwrap().hp;
    assert_eq!(order(&mut w, P1, CommandKind::Attack { units: vec![man], target: heli }), vec![]);
    until(&mut w, 30 * S, "a hit", |w| w.entity(heli).unwrap().hp < full * 3 / 4);
    assert_eq!(order(&mut w, P0, CommandKind::Repair { units: vec![heli], target: field }), vec![]);
    until(&mut w, 60 * S, "the first of it", |w| {
        matches!(w.entity(heli).unwrap().order, Order::Repair { .. })
            && w.entity(heli).unwrap().pos.distance(w.entity(field).unwrap().pos) < Fx::from_int(40)
    });
    run(&mut w, 3 * S);
    let before = w.entity(heli).unwrap().hp;
    run(&mut w, S);
    assert_eq!(w.entity(heli).unwrap().hp - before, 10 * g2_sim::defs::HP_SCALE);
}

/// A friend's men get into an empty carrier; with somebody in it, it is shut to them, and so are
/// its side's buildings always.
#[test]
fn a_friends_carrier_takes_one_while_it_is_empty() {
    let forces = vec![
        Force::new(0, GLA_CC, 40, 40),
        Force::new(0, EU_APC, 150, 150),
        Force::new(0, GLA_TUNNEL, 200, 100),
        Force::new(2, EU_CC, 360, 40),
        Force::new(2, EU_RANGER, 165, 150).times(2),
        Force::new(1, GLA_CC, 360, 360),
    ];
    let mut s = stage_on(crater_ridge(), &[Faction::Gla, Faction::Gla, Faction::Eu], &[1, 2, 1], forces);
    let w = &mut s.w;
    let (apc, tunnel, men) = (first(w, P0, EU_APC), first(w, P0, GLA_TUNNEL), all(w, P2, EU_RANGER));
    let get_in = |unit, container| CommandKind::Garrison { units: vec![unit], container };
    assert_eq!(order(w, P2, get_in(men[0], tunnel)), vec![Reject::CannotGarrison]);
    assert_eq!(w.garrison_room(P1, apc), None, "an enemy's");
    assert_eq!(order(w, P2, get_in(men[0], apc)), vec![]);
    until(w, 30 * S, "aboard", |w| w.entity(men[0]).unwrap().inside == Some(apc));
    assert_eq!(order(w, P2, get_in(men[1], apc)), vec![Reject::CannotGarrison], "somebody sits in it");
    assert!(w.garrison_room(P0, apc).is_some_and(|r| r > 0), "its own player's may still");
    assert_eq!(order(w, P0, CommandKind::Evacuate { container: apc }), vec![]);
    until(w, 2 * S, "out", |w| w.entity(men[0]).unwrap().inside.is_none());
    s.replays();
}

/// One leaves a carrier after another (`ExitDelay`), a tunnel all at once.
#[test]
fn a_carriers_men_get_out_one_by_one() {
    let leave = |hold: DefId| {
        let forces = vec![
            Force::new(0, GLA_CC, 40, 40),
            Force::new(0, hold, 150, 150),
            Force::new(0, EU_RANGER, 175, 150).times(4),
            Force::new(1, GLA_CC, 360, 360),
        ];
        let mut s = stage(&[Faction::Gla, Faction::Gla], forces);
        let w = &mut s.w;
        let (container, men) = (first(w, P0, hold), all(w, P0, EU_RANGER));
        assert_eq!(order(w, P0, CommandKind::Garrison { units: men, container }), vec![]);
        until(w, 60 * S, &rules().def(hold).name, |w| w.occupants(container).len() == 4);
        w.submit(P0, CommandKind::Evacuate { container });
        let mut out = Vec::new();
        for t in 0..3 * S {
            let before = w.occupants(container).len();
            w.step();
            let now = w.occupants(container).len();
            out.extend(std::iter::repeat_n(t, before - now));
        }
        s.replays();
        out.windows(2).map(|p| p[1] - p[0]).collect::<Vec<_>>()
    };
    assert_eq!(leave(EU_APC), vec![8; 3], "a quarter of a second");
    assert_eq!(leave(APA_TRANSPORT), vec![3; 3], "a tenth");
    assert_eq!(leave(GLA_TUNNEL), vec![0; 3]);
}

/// A sniper is hidden the moment he stands, a Sentry Drone two seconds after it stopped.
/// src: `StealthDelay` 0 and 2000.
#[test]
fn what_hides_standing_waits_for_it() {
    for (d, after) in [(EU_SNIPER, 0), (EU_SENTRY, 2 * S)] {
        let forces = vec![Force::new(0, EU_CC, 40, 40), Force::new(0, d, 150, 150), Force::new(1, GLA_CC, 360, 360)];
        let mut w = stage(&[Faction::Eu, Faction::Gla], forces).w;
        let id = first(&w, P0, d);
        run(&mut w, 5 * S);
        assert!(hidden(&w, id));
        assert_eq!(order(&mut w, P0, CommandKind::Move { units: vec![id], target: Vec2::from_int(190, 150) }), vec![]);
        run(&mut w, S);
        assert!(!hidden(&w, id), "on its way");
        let (mut last, mut since) = (w.entity(id).unwrap().pos, 0);
        let took = loop {
            w.step();
            let at = w.entity(id).unwrap().pos;
            since = if at == last { since + 1 } else { 0 };
            last = at;
            if hidden(&w, id) {
                break since;
            }
            assert!(since < 10 * S, "never");
        };
        assert!(took + 3 >= after && took <= after + 3, "{}: {took} ticks", rules().def(d).name);
    }
}

/// Mirage's rebels are seen while they are hit (`TAKING_DAMAGE`), the Agent isn't.
#[test]
fn a_hit_gives_some_away() {
    let rebel = rules().own(Some(generals::MIRAGE), GLA_REBEL);
    for (d, shows) in [(rebel, true), (GLA_AGENT, false)] {
        let forces = vec![
            Force::new(0, GLA_CC, 40, 40),
            Force::new(0, d, 185, 200),
            Force::new(1, EU_CC, 360, 360),
            Force::new(1, EU_POWER, 340, 280),
            Force::new(1, EU_ROCKET_TURRET, 200, 200),
        ];
        let mut w = stage(&[Faction::Gla, Faction::Eu], forces).w;
        let (id, turret) = (first(&w, P0, d), first(&w, P1, EU_ROCKET_TURRET));
        order(&mut w, P0, CommandKind::Hold { units: vec![id] });
        for _ in 0..20 * S {
            w.step();
            if hit(&w, turret, id) {
                break;
            }
        }
        // He has only just been hit: his own first shot would give either of them away.
        assert_eq!(w.entity(id).unwrap().revealed_until.is_some(), shows, "{}", rules().def(d).name);
    }
}

/// Everybody sees a superweapon that stands, and no other building (`ShroudRevealToAllRange`).
#[test]
fn a_superweapon_is_no_secret() {
    for (d, seen) in [(APA_SILO, true), (EU_ORBITAL_CANNON, true), (GLA_SCUD, true), (AOC_POND, true), (APA_CC, false)]
    {
        let forces = vec![Force::new(0, EU_CC, 40, 40), Force::new(1, d, 300, 300)];
        let mut w = stage(&[Faction::Eu, Faction::Apa], forces).w;
        run(&mut w, 2);
        let at = w.entity(first(&w, P1, d)).unwrap().pos;
        assert_eq!(w.vision(P0).is_visible(at), seen, "{}", rules().def(d).name);
        assert!(!w.vision(P0).is_visible(at + Vec2::from_int(25, 0)));
    }
}

/// A Rocket Buggy that has fired part of its magazine has it full again 6.1 s after the last shot.
/// src: `AutoReloadWhenIdle = 6100`.
#[test]
fn a_magazine_fills_up_in_peace() {
    let forces =
        vec![Force::new(0, GLA_CC, 40, 40), Force::new(0, GLA_ROCKET_BUGGY, 150, 150), Force::new(1, EU_CC, 205, 150)];
    let mut s = stage(&[Faction::Gla, Faction::Eu], forces);
    let w = &mut s.w;
    let (buggy, target) = (first(w, P0, GLA_ROCKET_BUGGY), first(w, P1, EU_CC));
    w.submit(P0, CommandKind::Attack { units: vec![buggy], target });
    until(w, 30 * S, "a first rocket", |w| w.entity(buggy).unwrap().clip_spent == 1);
    w.submit(P0, CommandKind::Move { units: vec![buggy], target: Vec2::from_int(60, 150) });
    run(w, S);
    let spent = w.entity(buggy).unwrap().clip_spent;
    assert!(spent > 0);
    run(w, 4 * S);
    assert_eq!(w.entity(buggy).unwrap().clip_spent, spent, "not yet");
    run(w, 2 * S);
    assert_eq!(w.entity(buggy).unwrap().clip_spent, 0);
    s.replays();
}

/// An Emperor with a speaker mends itself by it, a hundredth of its health a second.
#[test]
fn a_speaker_helps_who_carries_it() {
    let forces = vec![
        Force::new(0, APA_CC, 40, 40),
        Force::new(0, APA_HEAVY_TANK_SPEAKER, 120, 120),
        Force::new(0, APA_HEAVY_TANK, 120, 290),
        Force::new(1, GLA_CC, 360, 360),
        Force::new(1, GLA_SHRAPNEL_TANK, 300, 300).times(4),
    ];
    let mut w = stage(&[Faction::Apa, Faction::Gla], forces).w;
    for (d, mends) in [(APA_HEAVY_TANK_SPEAKER, true), (APA_HEAVY_TANK, false)] {
        let id = first(&w, P0, d);
        let full = w.entity(id).unwrap().hp;
        order(&mut w, P0, CommandKind::Stop { units: vec![id] });
        wound(&mut w, id, full * 3 / 4);
        let before = w.entity(id).unwrap().hp;
        run(&mut w, 2 * S);
        assert_eq!(w.entity(id).unwrap().hp > before, mends, "{}", rules().def(d).name);
    }
}
