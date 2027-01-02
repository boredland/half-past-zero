//! Men who can be seen in what they are inside. The EU's cannon turret is open at the top, and
//! those in it stand around its gun, as in Zero Hour's Fire Base; everything else has a roof.
//!
//! The rules have them all in the middle. Only what is drawn, and where a shot is drawn from, moves.

use bevy::prelude::*;
use g2_sim::{Entity, Vec2 as SimVec2, World};

/// Where they stand, by the way the gun points: beside it and behind its shoulders, never before
/// the barrel. They go round with it.
const AROUND: [f32; 4] = [62.0, -62.0, 118.0, -118.0];

/// How far from the middle of `def`'s model its men stand, and how high; none where they are out
/// of sight.
fn walkway(def: &g2_sim::Def) -> Option<(f32, f32)> {
    let (r, up) = match def.name {
        "EU Cannon Turret" => crate::sculpt::CANNON_WALKWAY,
        _ => return None,
    };
    let s = def.radius.to_f32() / crate::sculpt::radius(crate::sculpt::model_of(def.name)?);
    Some((r * s, up * s))
}

/// What `e` stands in for all to see, if anything.
pub fn stands_in<'a>(world: &'a World, e: &Entity) -> Option<&'a Entity> {
    let c = world.entity(e.inside?)?;
    walkway(world.rules.def(c.def)).map(|_| c)
}

/// How far from the middle of what it stands in `e` is, its gun pointing `gun` radians on the map.
pub fn place(world: &World, e: &Entity, gun: f32) -> Option<Vec3> {
    let c = stands_in(world, e)?;
    let (r, up) = walkway(world.rules.def(c.def))?;
    let k = world.occupants(c.id).iter().position(|&o| o == e.id)?;
    let way = gun + AROUND[k % AROUND.len()].to_radians();
    Some(Vec3::new(way.sin() * r, up, way.cos() * r))
}

/// `at`, where the rules have shooter `e`, as it is drawn, and how much higher than the ground.
pub fn shoots_from(world: &World, e: &Entity, at: SimVec2) -> (SimVec2, f32) {
    let gun = stands_in(world, e).map_or(0.0, |c| crate::sim::radians(c.hull.plus(c.turret)));
    let Some(off) = place(world, e, gun) else { return (at, 0.0) };
    let fx = |v: f32| g2_sim::Fx::from_ratio((v * 1024.0) as i64, 1024);
    (at + SimVec2 { x: fx(off.x), y: fx(off.z) }, off.y)
}

/// Whose shot of a crew's the `nth` of a fight is: those who stand fire in turn (`Def::crew`, whose
/// men are in the order of the model's muzzles). Of anything else it stays the `nth`.
pub fn next_man(world: &World, shooter: g2_sim::EntityId, nth: u32) -> u32 {
    let Some(e) = world.entity(shooter) else { return nth };
    let standing: Vec<u32> = (0..g2_sim::crew::MEN).filter(|&k| world.mans(e, k)).map(|k| k as u32).collect();
    if standing.is_empty() { nth } else { standing[nth as usize % standing.len()] }
}

/// Which of `e`'s crew aren't at their places, a bit for each: the dead, and everybody while it goes up.
pub fn missing(e: &Entity) -> u8 {
    if e.construction.is_some() || e.is_hole() {
        return !0;
    }
    e.men.iter().enumerate().fold(0, |gone, (k, m)| gone | u8::from(m.back != 0) << k)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Motion;
    use crate::procanim::{Pose, place as place_part};
    use g2_rules::rules;
    use g2_sim::mission::{Difficulty, Force, Goal, Mission, MissionId, Objective, Side};
    use g2_sim::{CommandKind, EntityId, Faction, PlayerId, Rules};

    /// The EU's turret with four men in it, and they.
    fn manned() -> (World, Vec<EntityId>) {
        let id = |n: &str| rules().find(n).unwrap();
        let man = |x| Force::new(0, id("EU Recon Trooper"), x, 180);
        let forces = vec![
            Force::new(0, id("EU Cannon Turret"), 200, 200),
            man(190),
            man(195),
            man(200),
            man(205),
            Force::new(1, id("GLA Command Center"), 340, 340),
        ];
        let side = |faction| Side { faction, credits: 0, ai: None, general: None, builds: None };
        let mission = Mission {
            campaign: g2_sim::mission::Campaign::HalfPastZero,
            key: "test",
            name: "Test",
            map: "Crater Ridge",
            briefing: "",
            sides: Box::leak(Box::new([side(Faction::Eu), side(Faction::Gla)])),
            forces: Box::leak(forces.into_boxed_slice()),
            objectives: Box::leak(Box::new([Objective { text: "", goal: Goal::Survive { ticks: 100_000 } }])),
            triggers: &[],
        };
        let rules: &'static Rules = Box::leak(Box::new(Rules { missions: Box::leak(Box::new([mission])), ..*rules() }));
        let setup = rules.missions[0].setup(g2_rules::crater_ridge(), 1, None);
        let mut w = World::with_mission(&setup, rules, MissionId(0), Difficulty::Normal);
        let of = |w: &World, n: &str| w.entities().filter(|e| e.def == id(n)).map(|e| e.id).collect::<Vec<_>>();
        let (turret, men) = (of(&w, "EU Cannon Turret")[0], of(&w, "EU Recon Trooper"));
        w.submit(PlayerId(0), CommandKind::Garrison { units: men.clone(), container: turret });
        (0..600).for_each(|_| w.step());
        assert_eq!(w.occupants(turret).len(), 4);
        (w, men)
    }

    /// Each has a place of his own, within the walls and clear of the gun wherever it points.
    #[test]
    fn four_men_stand_around_the_gun() {
        let (w, men) = manned();
        let r = rules().def(rules().find("EU Cannon Turret").unwrap()).radius.to_f32();
        for k in 0..8 {
            let gun = k as f32 * std::f32::consts::FRAC_PI_4;
            let barrel = Vec3::new(gun.sin(), 0.0, gun.cos());
            let at: Vec<Vec3> = men.iter().map(|&m| place(&w, w.entity(m).unwrap(), gun).unwrap()).collect();
            for (i, a) in at.iter().enumerate() {
                assert!(a.with_y(0.0).length() < r * 0.7 && a.y > 0.0, "{a}");
                assert!(a.with_y(0.0).normalize().dot(barrel) < 0.6, "before the barrel: {a}");
                assert!(at[..i].iter().all(|b| a.distance(*b) > 1.2), "{at:?}");
            }
        }
    }

    /// His shot starts where he is drawn, not in the middle of the turret.
    #[test]
    fn a_shot_starts_at_the_man() {
        let (w, men) = manned();
        for &m in &men {
            let e = w.entity(m).unwrap();
            let (from, up) = shoots_from(&w, e, e.pos);
            let c = stands_in(&w, e).unwrap();
            let off = place(&w, e, crate::sim::radians(c.hull.plus(c.turret))).unwrap();
            let gap = crate::sim::to_world(from) - crate::sim::to_world(e.pos);
            assert!(gap.distance(off.with_y(0.0)) < 0.01 && up == off.y && gap.length() > 1.0, "{gap} {off}");
        }
    }

    /// A Rocket Site's men fire from their own launchers, whoever has fallen; he isn't drawn.
    #[test]
    fn a_dead_man_of_a_site_neither_shows_nor_fires() {
        let id = |n: &str| rules().find(n).unwrap();
        let (mut w, _) = manned();
        let turret = w.entities().find(|e| e.def == id("EU Cannon Turret")).unwrap().id;
        assert_eq!(next_man(&w, turret, 7), 7, "no crew");
        let mut site = w.entity(turret).unwrap().clone();
        assert_eq!(missing(&site), 0);
        (site.men[0].back, site.men[2].back) = (900, 1_000);
        assert_eq!(missing(&site), 0b101);
        w.step();
        let site = rules().def(id("GLA Rocket Site"));
        let places = site.crew.unwrap().at;
        let s = site.radius.to_f32();
        let mut men = 0;
        for p in crate::models::parts_for(site) {
            let Motion::Soldier { k, feet, .. } = p.motion else { continue };
            let pose = Pose { missing: 0b101, ..Pose::default() };
            let shown = place_part(p.motion, &p.transform(), &pose).scale != Vec3::ZERO;
            assert_eq!(shown, k == 1, "man {k}");
            // Where the rules have him.
            let at = places[k as usize];
            let off = Vec2::new(feet.x, feet.z).distance(Vec2::new(at.x.to_f32(), at.y.to_f32()));
            assert!(off < s * 0.03, "man {k} stands at {feet}, in the rules at {at:?}");
            men |= 1 << k;
        }
        assert_eq!(men, 0b111);
    }
}
