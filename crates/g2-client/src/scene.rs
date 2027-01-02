//! A scene set by flags for a picture or a clip (`--stand`, `--order`): whatever one wants to look
//! at, standing where it is put on a real map, with orders given at their ticks. Nobody else plays.

use g2_sim::mission::{Campaign, Difficulty, Force, Goal, Mission, Objective, Side};
use g2_sim::{CommandKind, Faction, MissionId, PlayerId, Rules};

use crate::sim::Sim;

/// `--stand PLAYER:NAME@X,Z`, comma or not: what stands there as the scene begins.
pub fn force(v: &str) -> Result<Force, String> {
    let bad = || format!("--stand expects PLAYER:NAME@X,Z, got {v:?}");
    let (owner, rest) = v.split_once(':').ok_or_else(bad)?;
    let (name, at) = rest.rsplit_once('@').ok_or_else(bad)?;
    let (x, z) = at.split_once(',').ok_or_else(bad)?;
    let n = |s: &str| s.trim().parse::<i64>().map_err(|_| bad());
    let def = g2_rules::rules().find(name).ok_or_else(|| format!("--stand: there is no {name:?}"))?;
    let owner = owner.parse().ok().filter(|o| *o < 2).ok_or_else(bad)?;
    Ok(Force::new(owner, def, n(x)?, n(z)?))
}

/// An order of the scene: at tick `at` the `nth` entity of `name` (from 0) uses its ability
/// called `what`, researches the upgrade called that, is sold (`Sell`), a superweapon fires at a spot
/// (`Fire@X,Z`), or a unit drives to a place (`Move@X,Z`) or under the bridge there (`Under@X,Z`).
#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    at: u32,
    name: String,
    nth: usize,
    what: String,
}

/// `--order TICK:NAME[#N]:ABILITY`.
pub fn order(v: &str) -> Result<Order, String> {
    let bad = || format!("--order expects TICK:NAME[#N]:ABILITY, got {v:?}");
    let [at, name, what] = v.split(':').collect::<Vec<_>>()[..] else { return Err(bad()) };
    let (name, nth) = name.split_once('#').unwrap_or((name, "1"));
    let nth = nth.parse::<usize>().ok().filter(|n| *n > 0).ok_or_else(bad)? - 1;
    let d = g2_rules::rules().find(name).ok_or_else(|| format!("--order: there is no {name:?}"))?;
    let def = g2_rules::rules().def(d);
    let known = def.abilities.iter().any(|a| a.name == what) || upgrade(def, what).is_some();
    if what != "Sell" && target(what).is_none() && way(what).is_none() && !known {
        return Err(format!("--order: {name} has no {what:?}"));
    }
    Ok(Order { at: at.parse().map_err(|_| bad())?, name: name.to_owned(), nth, what: what.to_owned() })
}

/// Where `what` sends somebody, and whether that is under a bridge.
fn way(what: &str) -> Option<(g2_sim::Vec2, bool)> {
    let (how, at) = what.split_once('@')?;
    let (x, z) = at.split_once(',')?;
    let at = g2_sim::Vec2::from_int(x.trim().parse().ok()?, z.trim().parse().ok()?);
    matches!(how, "Move" | "Under").then_some((at, how == "Under"))
}

/// Where an order to fire sends it.
fn target(what: &str) -> Option<g2_sim::Vec2> {
    let (x, z) = what.strip_prefix("Fire@")?.split_once(',')?;
    Some(g2_sim::Vec2::from_int(x.trim().parse().ok()?, z.trim().parse().ok()?))
}

/// The upgrade called `what`, if `def` researches it.
fn upgrade(def: &g2_sim::Def, what: &str) -> Option<g2_sim::defs::UpgradeId> {
    def.researches.iter().copied().find(|&u| g2_rules::rules().upgrade(u).name == what)
}

/// Gives those of `orders` whose tick has come.
pub fn give(orders: &[Order], sim: &mut Sim) {
    let world = &mut sim.world;
    let now = world.tick();
    for o in orders.iter().filter(|o| o.at == now) {
        let named = world.entities().filter(|e| world.rules.def(e.def).name == o.name);
        let Some((id, Some(owner), def)) = named.map(|e| (e.id, e.owner, e.def)).nth(o.nth) else {
            eprintln!("--order: no {} #{} at tick {}", o.name, o.nth + 1, o.at);
            continue;
        };
        let slot = world.rules.def(def).abilities.iter().position(|a| a.name == o.what);
        // The power that `def` is for.
        let power =
            || world.powers_of(owner).iter().position(|p| p.is_some_and(|p| p.requires == Some(world.rules.kind(def))));
        let fires = target(&o.what).zip(power());
        let kind = match slot {
            _ if let Some((at, slot)) = fires => CommandKind::Power { slot: slot as u8, at },
            Some(slot) => CommandKind::Ability { units: vec![id], slot: slot as u8, aim: g2_sim::command::Aim::Here },
            None if let Some((target, under)) = way(&o.what) => {
                let kind = CommandKind::Move { units: vec![id], target };
                if under { CommandKind::Under(Box::new(kind)) } else { kind }
            }
            None => match upgrade(world.rules.def(def), &o.what) {
                Some(upgrade) => CommandKind::Research { producer: id, upgrade },
                None => CommandKind::Sell { building: id },
            },
        };
        world.submit(owner, kind);
    }
}

/// The match on `map` with just `forces` in it.
pub fn set(map: &str, factions: [Faction; 2], seed: u64, forces: Vec<Force>) -> Result<Sim, String> {
    let (def, source) = crate::net::resolve_map(map)?;
    let side = |faction| Side { faction, credits: 50_000, ai: None, general: None, builds: None };
    let goal = Goal::Survive { ticks: u32::MAX };
    // Rules and missions live as long as the program, and it sets one scene.
    let mission = Mission {
        campaign: Campaign::HalfPastZero,
        key: "scene",
        name: "Scene",
        map: map.to_owned().leak(),
        briefing: "",
        sides: Box::leak(Box::new(factions.map(side))),
        forces: forces.leak(),
        objectives: Box::leak(Box::new([Objective { text: "", goal }])),
        triggers: &[],
    };
    let missions: &'static [Mission] = Box::leak(Box::new([mission]));
    let rules: &'static Rules = Box::leak(Box::new(Rules { missions, ..*g2_rules::rules() }));
    let setup = missions[0].setup(def, seed, None);
    let world = g2_sim::World::with_mission(&setup, rules, MissionId(0), Difficulty::Normal);
    // `world` takes the place of its own, which would want a start for everybody.
    let mut map = setup.map.clone();
    map.spawns.resize(map.spawns.len().max(setup.players.len()), g2_sim::Vec2::from_int(20, 20));
    let mut sim = Sim::new(map, source, seed, setup.players.clone());
    sim.world = world;
    sim.local = PlayerId(0);
    Ok(sim)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scene_stands_as_the_flags_say_and_takes_orders() {
        let forces = ["0:EU Tech Lab@90,90", "0:EU Power Plant@150,90", "1:GLA Technical@340,340"];
        let forces = forces.map(|f| force(f).unwrap()).to_vec();
        let mut sim = set("Crater Ridge", [Faction::Eu, Faction::Gla], 1, forces).unwrap();
        let orders = [order("3:EU Tech Lab:Hold the Line").unwrap(), order("5:EU Power Plant#1:Sell").unwrap()];
        let standing =
            |sim: &Sim, name| sim.world.entities().filter(|e| sim.world.rules.def(e.def).name == name).count();
        assert_eq!(standing(&sim, "EU Tech Lab"), 1);
        assert_eq!(standing(&sim, "GLA Technical"), 1);
        for _ in 0..400 {
            give(&orders, &mut sim);
            sim.step();
        }
        let lab = sim.world.entities().find(|e| sim.world.rules.def(e.def).name == "EU Tech Lab").unwrap();
        assert_eq!(lab.plan.map(|p| p.0), Some(g2_sim::defs::Plan::Hold));
        assert_eq!(standing(&sim, "EU Power Plant"), 0);
        for bad in ["EU Tech Lab@1,1", "2:EU Tech Lab@1,1", "0:Nothing@1,1", "0:EU Tech Lab@1"] {
            assert!(force(bad).is_err(), "{bad}");
        }
        assert!(order("3:EU Tech Lab:Storm").is_err());
    }
}
