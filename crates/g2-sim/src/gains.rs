//! What a player's research makes of their units and buildings (`Effect`), beyond the figures
//! `World::unit_weapon` and `World::max_hp` see to.

use crate::defs::{Aura, DamageKind, Effect, Resists, Weapon};
use crate::entity::{Entity, EntityId, PlayerId};
use crate::fixed::{Fx, Vec2};
use crate::rng::Pcg32;
use crate::world::World;

impl World {
    pub(crate) fn gains(&self, e: &Entity) -> impl Iterator<Item = Effect> + '_ {
        let def = e.def;
        let mastered = self.mastered(e).into_iter().flat_map(|u| self.rules.upgrade(u).effects.iter());
        let mastered = mastered.filter(move |&&(d, _)| self.rules.counts_as(def, d)).map(|&(_, x)| x);
        e.owner.into_iter().flat_map(move |o| self.effects(o, def)).chain(mastered)
    }

    /// What share of each kind of damage `e` takes.
    pub fn resists_of(&self, e: &Entity) -> &'static Resists {
        if let Some(r) = self.rules.def(e.def).rebuilt.filter(|_| e.is_hole()) {
            return r.resists;
        }
        if let Some(r) = self.gear_of(e).and_then(|g| g.resists) {
            return r;
        }
        let better = self.gains(e).filter_map(|x| if let Effect::Resists(r) = x { Some(r) } else { None });
        let d = self.rules.def(e.def);
        better.last().map_or(d.resists, |r| d.resists_bettered.unwrap_or(r))
    }

    /// How far `e` goes in a tick, whole and badly damaged.
    fn speeds_of(&self, e: &Entity) -> (Fx, Fx) {
        let d = self.rules.def(e.def);
        self.gains(e).fold((d.speed(), d.damaged_speed), |best, x| match x {
            Effect::Speed { speed, damaged } if speed > best.0 => (speed, damaged),
            _ => best,
        })
    }

    /// How far `e` goes in a tick.
    pub fn speed_of(&self, e: &Entity) -> Fx {
        let (whole, damaged) = self.speeds_of(e);
        if self.battered(e) { damaged } else { self.mob_pace(e, whole) }
    }

    /// How far `e` would go in a tick if it were whole: what a group sets its pace by, so that one
    /// damaged unit falls back instead of holding up the rest.
    pub(crate) fn full_speed_of(&self, e: &Entity) -> Fx {
        self.speeds_of(e).0
    }

    /// Whether `e` is so badly damaged that it is slowed down: 35% of its hit points or less (Zero
    /// Hour's `UnitReallyDamagedThreshold` and `MovementPenaltyDamageState`).
    pub fn battered(&self, e: &Entity) -> bool {
        e.hp as i64 * 100 <= self.max_hp(e) as i64 * 35
    }

    /// How fast the plane `e` flies to an attack and home.
    pub(crate) fn jet_speeds(&self, e: &Entity) -> Option<[Fx; 2]> {
        let jet = self.rules.def(e.def).jet?;
        Some(if self.battered(e) { jet.damaged } else { [jet.attack_speed, jet.return_speed] })
    }

    /// Whether `e` lets what comes near pass until it is told to fire: artillery always does, and
    /// who is hidden, so as not to give itself away. One hidden by a general's power needn't mind.
    pub(crate) fn waits(&self, e: &Entity) -> bool {
        use crate::defs::Unasked;
        let d = self.rules.def(e.def);
        match d.unasked {
            Unasked::Never => true,
            Unasked::Hidden => false,
            Unasked::InSight => {
                let own = d.stealth
                    || d.stealth_by.is_some_and(|u| e.owner.is_some_and(|o| self.player(o).upgrades.contains(&u)));
                own && self.hidden(e)
            }
        }
    }

    pub fn aura_of(&self, e: &Entity) -> Option<Aura> {
        let mut aura = self.rules.def(e.def).aura?;
        for x in self.gains(e) {
            if let Effect::Aura { share, rate } = x {
                aura.share = aura.share * share / 100;
                aura.rate += rate;
            }
        }
        Some(aura)
    }

    /// `e`'s second weapon as its def or research has it, and whether it leads.
    pub fn second_of(&self, e: &Entity) -> Option<(Weapon, bool)> {
        let d = self.rules.def(e.def);
        let added = || {
            self.gains(e)
                .find_map(|x| if let Effect::Second { weapon, leads } = x { Some((*weapon, leads)) } else { None })
        };
        let own = d.second.map(|w| (w, d.second_leads)).or_else(added);
        own.map(|(w, leads)| (self.gear_of(e).and_then(|g| g.second).unwrap_or(w), leads))
    }

    /// The weapon research has put in place of `e`'s first.
    pub(crate) fn rearmed(&self, e: &Entity) -> Option<Weapon> {
        self.gains(e).filter_map(|x| if let Effect::Weapon(w) = x { Some(*w) } else { None }).last()
    }

    /// What a `def` of `player`'s leaves on the ground harms, in percent of normal (`Effect::Clouds`).
    pub(crate) fn hotter(&self, player: PlayerId, def: crate::DefId) -> i32 {
        let more =
            self.effects(player, def).map(|x| if let Effect::Clouds { percent, .. } = x { percent - 100 } else { 0 });
        100 + more.sum::<i32>()
    }

    /// Hit points `e` regains a second by research.
    pub(crate) fn mending(&self, e: &Entity) -> i32 {
        self.gains(e).map(|x| if let Effect::Mend { hp } = x { hp } else { 0 }).sum()
    }

    /// What a load of `e`'s is worth on top of what it carries.
    pub(crate) fn bonus_load(&self, e: &Entity) -> i64 {
        self.gains(e).map(|x| if let Effect::Load { credits } = x { credits } else { 0 }).sum()
    }

    /// What `e` learns, in percent of normal.
    pub(crate) fn learning(&self, e: &Entity) -> u32 {
        let more: i32 =
            self.gains(e).map(|x| if let Effect::Experience { percent } = x { percent - 100 } else { 0 }).sum();
        (100 + more).max(0) as u32
    }

    /// Whether `e` goes up when it is destroyed no longer.
    pub(crate) fn made_safe(&self, e: &Entity) -> bool {
        self.gains(e).any(|x| x == Effect::Safe)
    }

    /// What its hits do to whoever is in a building, and with what.
    pub(crate) fn busts(&self, e: &Entity, kind: DamageKind) -> Option<(i32, DamageKind)> {
        self.gains(e).find_map(|x| if let Effect::Busts { damage, .. } = x { Some((damage, kind)) } else { None })
    }

    /// Where whoever fires at `target` now aims: behind it, and hits nothing, while it attacks and a little
    /// longer. What was fired before that still finds it.
    ///
    /// src: Zero Hour's `JetAIUpdate::getSneakyTargetingOffset`, asked in `WeaponTemplate::fireWeaponTemplate`.
    pub(crate) fn eluded(&self, target: EntityId) -> Option<Vec2> {
        let t = self.entity(target).filter(|t| self.tick() < t.eludes && self.aloft(t))?;
        let (behind, _) = self.rules.def(t.def).jet?.eludes?;
        Some(t.pos - Vec2::new(behind, Fx::ZERO).turned(t.hull))
    }

    /// Whether the missile `shooter` fires at `target` this tick goes after its flares. Drawn as a
    /// stray shot is (`World::stray`), so the order in which units fire makes no difference.
    pub(crate) fn evades(&mut self, target: EntityId, shooter: EntityId) -> bool {
        let tick = self.tick();
        let Some(t) = self.entity(target).filter(|t| self.aloft(t)) else { return false };
        let flares = self.gains(t).find_map(|x| match x {
            Effect::Evade { percent, ticks, again } => Some((percent, ticks, again)),
            _ => None,
        });
        let Some((share, lasts, again)) = flares else { return false };
        // What is left of them: all, until the first that goes after one.
        let since = t.flares.filter(|f| again.is_none_or(|a| tick < f + lasts + a));
        if since.is_some_and(|f| tick >= f + lasts) {
            return false;
        }
        let seed = (tick as u64) << 32 | shooter.index as u64;
        let lured = (Pcg32::new(seed, target.index as u64).below(100) as i32) < share;
        if lured {
            self.entities.get_mut(target).unwrap().flares = since.or(Some(tick));
        }
        lured
    }

    pub(crate) fn has(&self, player: PlayerId, upgrade: crate::defs::UpgradeId) -> bool {
        self.player(player).upgrades.contains(&upgrade)
    }
}
