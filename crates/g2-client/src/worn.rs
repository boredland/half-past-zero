//! What a unit or building shows of what its owner has bought: a launcher, pods, plates, nets, each a
//! model of its own put onto the plain one (`sculpt/extras.rs`). And which of several looks one has
//! that comes in more than one.

use std::sync::OnceLock;

use g2_sim::defs::UpgradeId;
use g2_sim::{Def, DefId, Entity, World};

use crate::models::{Motion, Part};

/// What puts it on.
#[derive(Clone, Copy, PartialEq, Debug)]
enum By {
    /// Its owner has bought the upgrade of this name.
    Bought(&'static str),
    /// It has itself been given what it can be (`AbilityKind::Fit`), or nearly has.
    Fitted,
}

/// The def's name, what puts it on, and the model.
///
/// src: the `WEAPONSET_PLAYER_UPGRADE` and `..._UPGRADED` states in Zero Hour's draw modules. Its
/// composite armour, chain guns and the like show nothing there either.
const ALL: &[(&str, By, &str)] = &[
    ("EU Fox LRV", By::Bought("TOW Missile"), "EU Fox LRV +TOW"),
    ("EU Sentry Drone", By::Bought("Sentry Drone Gun"), "EU Sentry Drone +Gun"),
    ("EU Longbow", By::Bought("Rocket Pods"), "EU Longbow +Pods"),
    ("APA Air Transport", By::Bought("Air Transport Bomb"), "APA Air Transport +Bombs"),
    ("APA Air Transport (Gatling)", By::Bought("Air Transport Bomb"), "APA Air Transport +Bombs"),
    ("APA Air Transport (Speaker)", By::Bought("Air Transport Bomb"), "APA Air Transport +Bombs"),
    ("APA Air Transport (Bunker)", By::Bought("Air Transport Bomb"), "APA Air Transport +Bombs"),
    ("GLA Scorpion Tank", By::Bought("Scorpion Rocket"), "GLA Scorpion Tank +Rocket"),
    ("GLA Rocket Buggy", By::Bought("Buggy Ammo"), "GLA Rocket Buggy +Racks"),
    ("EU Power Plant", By::Fitted, "EU Power Plant +Rods"),
    ("APA Network Center", By::Bought("Satellite Hack 1"), "APA Network Center +Dish"),
    ("APA Network Center", By::Bought("Satellite Hack 2"), "APA Network Center +Dishes"),
    ("GLA Command Center", By::Bought(FORT), "GLA Command Center +Fort"),
    ("GLA Supply Stash", By::Bought(FORT), "GLA Supply Stash +Fort"),
    ("GLA Barracks", By::Bought(FORT), "GLA Barracks +Fort"),
    ("GLA War Factory", By::Bought(FORT), "GLA War Factory +Fort"),
    ("GLA Tech Lab", By::Bought(FORT), "GLA Tech Lab +Fort"),
    ("GLA Black Market", By::Bought(FORT), "GLA Black Market +Fort"),
    ("GLA Command Center", By::Fitted, "GLA Command Center +Nets"),
    ("GLA Supply Stash", By::Fitted, "GLA Supply Stash +Nets"),
    ("GLA Barracks", By::Fitted, "GLA Barracks +Nets"),
    ("GLA War Factory", By::Fitted, "GLA War Factory +Nets"),
    ("GLA Tech Lab", By::Fitted, "GLA Tech Lab +Nets"),
    ("GLA Black Market", By::Fitted, "GLA Black Market +Nets"),
    ("GLA Scud Storm", By::Fitted, "GLA Scud Storm +Nets"),
    ("GLA Tunnel Network", By::Fitted, "GLA Tunnel Network +Nets"),
    ("GLA Rocket Site", By::Fitted, "GLA Rocket Site +Nets"),
];
const FORT: &str = "Fortified Structures";

/// What the technical comes on: the first is its plain model.
const CHASSIS: [&str; 3] = ["GLA Technical", "GLA Technical +Open", "GLA Technical +Lorry"];

/// The models the def called `name` may have on.
pub fn names(name: &str) -> impl Iterator<Item = &'static str> {
    let name = crate::sculpt::real(name);
    ALL.iter().filter(move |w| w.0 == name).map(|w| w.2)
}

/// Every model besides its own that the def called `name` may show, in stock before one is seen.
pub fn stock(name: &str) -> impl Iterator<Item = &'static str> {
    names(name).chain(CHASSIS.into_iter().skip(1).filter(move |_| name == CHASSIS[0]))
}

/// What puts it on and its model, for each thing a def may have on, by `DefId`: asked for all there is
/// in every frame.
fn known(def: DefId) -> &'static [(Option<UpgradeId>, u16)] {
    type Known = Vec<(Option<UpgradeId>, u16)>;
    static KNOWN: OnceLock<Vec<Known>> = OnceLock::new();
    let rules = g2_rules::rules();
    let of = |d: &Def| -> Known {
        // A fake has on what the real one would.
        let own = ALL.iter().filter(|w| w.0 == crate::sculpt::real(d.name));
        let id = |by| match by {
            By::Bought(name) => {
                let k = rules.upgrades.iter().position(|u| u.name == name);
                Some(UpgradeId(k.unwrap_or_else(|| panic!("no upgrade is called {name}")) as _))
            }
            By::Fitted => None,
        };
        own.map(|w| (id(w.1), crate::sculpt::model_of(w.2).expect("it has a model"))).collect()
    };
    KNOWN.get_or_init(|| rules.defs.iter().map(of).collect()).get(def.0 as usize).map_or(&[], |k| k)
}

/// What `e` has on, a bit for each thing its def may have: nothing on a building site or a hole, nor on
/// what is passed off as something else.
pub fn on(world: &World, e: &Entity) -> u8 {
    let all = known(e.def);
    if all.is_empty() || !e.is_complete() || e.is_hole() || e.disguise.is_some() {
        return 0;
    }
    let bought = |u| e.owner.is_some_and(|o| world.player(o).upgrades.contains(&u));
    let has = |by: Option<UpgradeId>| by.map_or_else(|| e.fitted || rising(world, e).is_some(), bought);
    all.iter().enumerate().filter(|(_, w)| has(w.0)).fold(0, |bits, (k, _)| bits | 1 << k)
}

/// How far a plant's control rods have come up, 0 to 1, as the work on them ends.
///
/// src: Zero Hour's `RodsExtendTime`, 0.6 s. There they start once the work is done.
fn rising(world: &World, e: &Entity) -> Option<f32> {
    const EXTEND: u32 = 18;
    let (_, done) = e.fitting.filter(|f| f.0 == e.def)?;
    let left = done.saturating_sub(world.tick());
    (left <= EXTEND).then_some(1.0 - left as f32 / EXTEND as f32)
}

/// How far what moves on what `e` has on is out.
pub fn out(world: &World, e: &Entity) -> f32 {
    rising(world, e).unwrap_or(1.0)
}

/// The parts of what something of the kind `def` has on, for those `on`, at radius `r`.
pub fn parts(def: DefId, on: u8, r: f32) -> impl Iterator<Item = Part> {
    let worn = known(def).iter().enumerate().filter(move |(k, _)| on >> k & 1 == 1);
    worn.flat_map(move |(_, w)| crate::sculpt::parts_for(w.1, r))
}

/// `own`, the parts of a technical or what it has made of one, put on the chassis that number `nth`
/// comes on: three look alike in nothing but their gun.
pub fn on_chassis(def: &Def, nth: u32, own: Vec<Part>) -> Vec<Part> {
    let name = CHASSIS[nth as usize % CHASSIS.len()];
    if def.name != CHASSIS[0] || name == CHASSIS[0] {
        return own;
    }
    let gun = |p: &Part| matches!(p.motion, Motion::Turret(_) | Motion::Barrel { .. });
    let model = crate::sculpt::model_of(name).expect("it has a model");
    let below = crate::sculpt::parts_for(model, def.radius.to_f32()).into_iter().filter(|p| !gun(p));
    below.chain(own.into_iter().filter(gun)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_bought_is_put_on() {
        let forces = [
            "0:EU Fox LRV@90,90",
            "0:EU Power Plant@150,90",
            "0:EU Tech Lab@150,150",
            "0:EU War Factory@90,150",
            "1:GLA Command Center@340,340",
            "1:GLA Tech Lab@340,290",
        ];
        let forces = forces.map(|s| crate::scene::force(s).unwrap()).to_vec();
        let sides = [g2_sim::Faction::Eu, g2_sim::Faction::Gla];
        let mut sim = crate::scene::set("Crater Ridge", sides, 1, forces).unwrap();
        let on = |sim: &crate::sim::Sim, name: &str| {
            let e = sim.world.entities().find(|e| sim.world.rules.def(e.def).name == name).unwrap();
            on(&sim.world, e)
        };
        let all = ["EU Fox LRV", "EU Power Plant", "GLA Command Center"];
        assert_eq!(all.map(|n| on(&sim, n)), [0, 0, 0]);
        let orders =
            ["3:EU War Factory:TOW Missile", "3:EU Power Plant:Control Rods", "40:GLA Tech Lab:Fortified Structures"];
        let orders = orders.map(|o| crate::scene::order(o).unwrap());
        let mut seen = vec![[0; 3]];
        for _ in 0..1000 {
            crate::scene::give(&orders, &mut sim);
            sim.step();
            let now = all.map(|n| on(&sim, n));
            if seen.last() != Some(&now) {
                seen.push(now);
            }
        }
        // The rods show a little before the work on them ends, which the research takes as long as.
        assert_eq!(seen, [[0, 0, 0], [0, 1, 0], [1, 1, 0], [1, 1, 1]]);
    }

    /// Every row names a def, and nothing it puts on is left over.
    #[test]
    fn every_add_on_goes_on_something() {
        let rules = g2_rules::rules();
        for (def, by, _) in ALL {
            let d = rules.defs.iter().position(|d| d.name == *def).unwrap_or_else(|| panic!("no {def}"));
            let r = rules.defs[d].radius.to_f32();
            let n = known(DefId(d as _)).len();
            assert!(n > 0 && (0..n).all(|k| parts(DefId(d as _), 1 << k, r).next().is_some()), "{def}");
            if *by == By::Fitted {
                use g2_sim::defs::AbilityKind;
                let fits = |a: &g2_sim::defs::Ability| matches!(a.kind, AbilityKind::Fit { .. });
                // Perhaps only a general's own.
                let mut own = rules.defs.iter().filter(|d| d.name == *def);
                assert!(own.any(|d| d.abilities.iter().any(fits)), "{def} can't be fitted");
            }
        }
    }

    #[test]
    fn a_technical_keeps_its_gun_whatever_it_drives_on() {
        let def = crate::sculpt::def("GLA Technical").unwrap();
        let own = || crate::models::parts_for(def);
        let guns =
            |parts: &[Part]| parts.iter().filter(|p| p.motion.barrel().is_some()).map(|p| p.at).collect::<Vec<_>>();
        let all = [0, 1, 2].map(|k| on_chassis(def, k, own()));
        assert!(all.iter().all(|p| guns(p) == guns(&own()) && !guns(p).is_empty()));
        let hull = |p: &[Part]| p.iter().filter(|p| p.motion == Motion::Still).map(|p| p.size).collect::<Vec<_>>();
        assert!(hull(&all[0]) != hull(&all[1]) && hull(&all[1]) != hull(&all[2]));
        let scorpion = crate::sculpt::def("GLA Scorpion Tank").unwrap();
        let own = crate::models::parts_for(scorpion);
        assert_eq!(on_chassis(scorpion, 1, own.clone()).len(), own.len());
    }
}
