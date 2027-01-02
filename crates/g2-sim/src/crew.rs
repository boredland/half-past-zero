//! The men at a building's weapon (`Def::crew`), as at Zero Hour's Stinger Site. They are no
//! entities, but each has his place, his hit points and, once dead, his own replacement. What is
//! aimed at the building with one of `Crew::passes` hits the nearest of them in its stead, a blast
//! reaches each whom it reaches, and the building fires with those who stand.
//!
//! src: `HiveStructureBody.cpp`, `SpawnBehavior.cpp`, `SpawnPointProductionExitUpdate.cpp`.

use crate::defs::{Burst, DamageKind, Resists, Weapon, resisted};
use crate::entity::{Entity, EntityId};
use crate::fire::{SICK_EVERY, Shot, Sick};
use crate::fixed::{Fx, Vec2};
use crate::world::{Event, World};

/// The most men a building has.
pub const MEN: usize = 3;

/// One of them. Part of the state hash.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Man {
    /// Hit points he has lost.
    pub lost: i32,
    /// The tick another takes his place; 0 while he stands.
    pub back: u32,
    pub sick: Option<Sick>,
}

impl Man {
    /// Him and `h`, mixed (`World::state_hash`).
    pub(crate) fn mix(&self, h: u64) -> u64 {
        let sick = self.sick.map_or([0; 3], |s| [s.damage as u64, s.next as u64, s.until as u64]);
        let all = [self.lost as u64, self.back as u64].into_iter().chain(sick);
        all.fold(h, |h, v| (h ^ v).wrapping_mul(0x0000_0100_0000_01b3).rotate_left(23))
    }
}

impl World {
    /// How many of `e`'s crew stand, and of how many.
    pub fn crew(&self, e: &Entity) -> Option<(i32, i32)> {
        let men = self.rules.def(e.def).crew?.at.len();
        Some(((0..men).filter(|&k| self.mans(e, k)).count() as i32, men as i32))
    }

    /// Whether man `k` of `e` stands. Nobody does before the building is finished.
    pub fn mans(&self, e: &Entity, k: usize) -> bool {
        let men = self.rules.def(e.def).crew.map_or(0, |c| c.at.len());
        k < men && e.hp > 0 && e.is_complete() && !e.is_hole() && e.men[k].back == 0
    }

    /// Whether nobody by himself fires a weapon of this `kind` at `e`, as the men it is for aren't
    /// there: flash bangs, and a sniper at one going up. At an empty one he keeps firing.
    ///
    /// src: `StingerSiteArmor`; `ActiveBody::estimateDamage`.
    pub(crate) fn nobody_there(&self, e: &Entity, kind: DamageKind) -> bool {
        self.crew(e).is_some_and(|c| c.0 == 0)
            && (kind == DamageKind::Stun || kind == DamageKind::Sniper && e.construction.is_some())
    }

    /// Whether `w` can do anything to `e` as it is now (`Weapon::harms_at`): a grenade that empties a
    /// house is thrown at one with men in it, and a sniper leaves a turret alone once nobody is in it.
    ///
    /// src: `WeaponTemplate::estimateWeaponTemplateDamage`.
    pub(crate) fn can_harm(&self, w: &Weapon, e: &Entity) -> bool {
        let (d, aloft) = (self.rules.def(e.def), self.aloft(e));
        if w.kind == DamageKind::Sniper && d.garrison.is_some_and(|g| g.sniped) && self.occupants(e.id).is_empty() {
            return false;
        }
        w.harms_at(d, aloft) || w.empties > 0 && w.targets.hits(aloft) && self.holed_up(e.id).is_some()
    }

    /// Where man `k` of `e` has his place.
    fn place_of(&self, e: &Entity, k: usize) -> Vec2 {
        let (at, ahead) = (self.rules.def(e.def).crew.unwrap().at[k], e.hull.ahead());
        e.pos + ahead.scale(at.y) + Vec2::new(ahead.y, Fx::ZERO - ahead.x).scale(at.x)
    }

    /// The man of `e` who stands nearest to `from`.
    pub(crate) fn nearest_man(&self, e: &Entity, from: Vec2) -> Option<u8> {
        let men = (0..MEN).filter(|&k| self.mans(e, k));
        men.min_by_key(|&k| (self.place_of(e, k).distance(from), k)).map(|k| k as u8)
    }

    /// What `e`'s crew makes of the armour of the building: while a man stands, what passes to him
    /// meets his, and without one some of it does nothing.
    pub(crate) fn manned_resists(&self, e: &Entity) -> Option<&'static Resists> {
        let c = self.rules.def(e.def).crew?;
        Some(if self.crew(e)?.0 > 0 { c.manned } else { c.empty })
    }

    /// The shots at those of `e`'s men whom something spread about `at` reaches, `shot` but for its
    /// damage: what `harm` says for how far from him, edge or middle (`Crew::size`), it is.
    pub(crate) fn at_men(&self, e: &Entity, at: Vec2, harm: impl Fn(Fx) -> Option<i32>, shot: Shot) -> Vec<Shot> {
        let Some(c) = self.rules.def(e.def).crew else { return Vec::new() };
        let men = (0..MEN).filter(|&k| self.mans(e, k));
        men.filter_map(|k| {
            let damage = harm(self.place_of(e, k).distance(at) - c.size)?;
            Some(Shot { damage: resisted(damage, shot.kind, c.resists), man: Some(k as u8), ..shot })
        })
        .filter(|s| s.damage > 0)
        .collect()
    }

    /// `at_men` for a `burst`.
    pub(crate) fn burst_at_men(&self, e: &Entity, at: Vec2, burst: Burst, shot: Shot) -> Vec<Shot> {
        self.at_men(e, at, |gap| burst.at(gap), Shot { kind: burst.kind, ..shot })
    }

    /// Who takes `shot` instead of the building it is at, if anybody does, and `None` if it ends
    /// there. A hit whose shooter is gone stays with the building, as in the original.
    pub(crate) fn pass_on(&mut self, shot: Shot) -> Option<Shot> {
        let Some(e) = self.entities.get(shot.target).filter(|e| e.hp > 0) else {
            return Some(shot).filter(|s| s.man.is_none());
        };
        let d = self.rules.def(e.def);
        let from = self.entities.get(shot.shooter).map(|s| s.pos);
        if let Some(c) = d.crew {
            if let Some(k) = shot.man {
                self.hurt_man(&shot, k as usize);
                return None;
            }
            if shot.after || !c.passes.contains(&shot.kind) {
                return Some(shot);
            }
            if let Some(k) = from.and_then(|from| self.nearest_man(e, from)) {
                self.hurt_man(&shot, k as usize);
                return None;
            }
            // Nobody is left. It was measured by a man's armour if the last fell only now.
            let share = |r: &Resists| r[shot.kind as usize].max(0) as i64;
            let damage = match self.crew_fell(e) {
                true => (shot.damage as i64 * share(c.empty) / share(c.manned).max(1)) as i32,
                false => shot.damage,
            };
            return Some(Shot { damage, ..shot });
        }
        // Of the men in a turret one takes a sniper's shot for it.
        if shot.kind == DamageKind::Sniper && d.garrison.is_some_and(|g| g.sniped) && from.is_some() {
            let Some(man) = self.occupants(shot.target).into_iter().find(|&m| self.entities.get(m).unwrap().hp > 0)
            else {
                return Some(shot);
            };
            let his = self.resists_of(self.entities.get(man).unwrap())[shot.kind as usize];
            let damage = (shot.damage as i64 * his as i64 / d.resists[shot.kind as usize].max(1) as i64) as i32;
            return Some(Shot { target: man, damage, ..shot });
        }
        Some(shot)
    }

    /// Whether the last of `e`'s men fell this very tick.
    fn crew_fell(&self, e: &Entity) -> bool {
        let back = self.rules.def(e.def).crew.map_or(0, |c| c.back_ticks);
        e.men.iter().any(|m| m.back == self.tick() + back)
    }

    fn hurt_man(&mut self, shot: &Shot, k: usize) {
        let tick = self.tick();
        let Some(e) = self.entities.get(shot.target).filter(|e| self.mans(e, k)) else { return };
        let (def, victim, at) = (e.def, e.owner, self.place_of(e, k));
        let d = self.rules.def(def);
        let c = d.crew.unwrap();
        let m = &mut self.entities.get_mut(shot.target).unwrap().men[k];
        m.lost += shot.damage;
        let dead = m.lost >= c.hp;
        if dead {
            *m = Man { back: tick + c.back_ticks, ..Man::default() };
        } else if shot.kind == DamageKind::Poison && !shot.after && shot.damage > 0 {
            m.sick = Some(Sick::new(m.sick, shot, tick));
        }
        if !shot.after {
            self.call_avengers(shot.target, shot.shooter);
        }
        // A stealth general's men are seen once hit; a net hides whoever is under it.
        if d.stealth && d.shows_hit {
            self.reveal(shot.target);
        }
        let Shot { shooter, by, target, damage, kind, splash, .. } = *shot;
        self.caught_unseen(shooter, by, victim, damage);
        let killed = false;
        self.events.push(Event::Hit { shooter, target, at, damage, kind, killed, splash, target_def: def, by, victim });
        if dead {
            self.events.push(Event::ManDown { building: target, man: k as u8, shooter, kind, at });
        }
    }

    /// The men of `id`, which `shooter` has just destroyed, die with it: of nothing in particular
    /// (`SpawnBehavior::onDie`).
    pub(crate) fn crew_dies(&mut self, building: EntityId, shooter: EntityId) {
        let e = self.entities.get(building).unwrap();
        let Some(c) = self.rules.def(e.def).crew.filter(|_| e.is_complete()) else { return };
        let kind = DamageKind::SmallArms;
        let down = (0..c.at.len()).filter(|&k| e.men[k].back == 0).map(|k| {
            let at = self.place_of(e, k);
            Event::ManDown { building, man: k as u8, shooter, kind, at }
        });
        let down: Vec<_> = down.collect();
        self.events.extend(down);
    }

    /// The dead are replaced, each when his time is up, and the poisoned lose some more.
    pub(crate) fn update_crews(&mut self) {
        let tick = self.tick();
        for id in self.entities.ids() {
            let e = self.entities.get(id).unwrap();
            if self.rules.def(e.def).crew.is_none() || e.men == [Man::default(); MEN] {
                continue;
            }
            // Those of one that goes up again are new.
            if !e.is_complete() && e.selling.is_none() || e.is_hole() {
                self.entities.get_mut(id).unwrap().men = Default::default();
                continue;
            }
            let men = &mut self.entities.get_mut(id).unwrap().men;
            for (k, m) in men.iter_mut().enumerate() {
                if m.back != 0 && tick >= m.back {
                    *m = Man::default();
                }
                let Some(s) = &mut m.sick else { continue };
                if tick >= s.next {
                    let shot = Shot::spread(DamageKind::Poison, s.by, s.owner, id, s.damage);
                    self.shots.push(Shot { after: true, man: Some(k as u8), ..shot });
                    s.next = tick + SICK_EVERY;
                }
                if tick >= s.until {
                    m.sick = None;
                }
            }
        }
    }
}
