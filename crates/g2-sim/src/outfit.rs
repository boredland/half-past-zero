//! What Zero Hour's units are fitted out with and told to do besides fighting: refits and
//! drones, disguises, storming troops, cars with bombs in them, battle plans, scans from the
//! sky, and the hose that washes poison away. How an ability gets that far is in `ability.rs`.

use crate::command::Aim;
use crate::defs::{
    Ability, AbilityKind, Act, Blast, Brings, Cargo, DamageKind, Def, DefId, Flown, PLAN_CHANGE_TICKS, PLAN_TICKS,
    Plan, StatusEffect, StatusKind, Targets, Weapon,
};
use crate::entity::{DeployState, Entity, EntityId, Order, PlayerId, Route};
use crate::fire::Shot;
use crate::fixed::{Fx, Vec2};
use crate::powers::PendingDrop;
use crate::world::{Event, Lift, PendingBlast, SLACK, ShellSource, TICKS_PER_SECOND, World, around};

/// The slot of a plane that brings supplies (`Def::supplied_by`), and of its crates.
pub const SUPPLIES: u8 = u8::MAX;
/// The slot of a plane that brings vehicles to a pad (`Def::brings`), and of what hangs on the parachutes.
pub const FLOWN_IN: u8 = SUPPLIES - 1;
/// Ours: a parachute's time to the ground, as in powers.toml.
pub(crate) const PARACHUTE: u32 = 4 * TICKS_PER_SECOND;
/// How far apart several of one load come down.
const APART: Fx = Fx::from_int(8);
/// Ours: how long the crates take to come down.
const CRATE_TICKS: u32 = 3 * TICKS_PER_SECOND;
/// src: Zero Hour's `RevealDistanceFromTarget` (100 of its units).
const UNMASK: Fx = Fx::from_int(25);
/// src: `RequestAssistRange` of the Patriot's missile (200 of its units).
const ASSIST: Fx = Fx::from_int(50);
/// How long a gun counts as at work after a shot, for its neighbours.
const AT_WORK: u32 = TICKS_PER_SECOND;
/// How far from its vehicle a drone keeps (Zero Hour: anywhere within 35 of its units).
const DRONE_KEEPS: Fx = Fx::from_int(6);
/// How fast a drone goes to its vehicle to mend it (src: `BattleDronePanicLocomotor`, 140 a second), and from how
/// near it does (src: `SlavedUpdate::doRepairLogic`, 12).
const WELDS_AT: Fx = Fx::from_ratio(140, 4 * TICKS_PER_SECOND as i64);
const WELDS_FROM: Fx = Fx::from_int(3);
/// A bomb in a car goes off this near to what it is sent at, from its centre.
const CAR_REACH: Fx = Fx::from_ratio(9, 2);

/// A spot `owner` has a look at from above. Part of the state hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ping {
    pub owner: PlayerId,
    pub at: Vec2,
    pub radius: Fx,
    pub until: u32,
}

/// Which battle plans a player's labs have in force (`Plan`, in its order).
pub type Plans = [bool; 3];

impl Weapon {
    /// What a car with `blast` in it is armed with.
    pub(crate) fn car_bomb(blast: Blast) -> Weapon {
        Weapon {
            damage: blast.damage,
            range: CAR_REACH,
            cooldown_ticks: TICKS_PER_SECOND,
            shell: None,
            speed: None,
            near: None,
            targets: Targets::Ground,
            air_range: None,
            suicidal: true,
            splash: Fx::ZERO,
            kind: DamageKind::Explosion,
            outer: None,
            clip: None,
            spin: None,
            min_range: Fx::ZERO,
            missile: false,
            mark: None,
            jolt: 0,
            residue: None,
            storm: None,
            empties: 0,
            scatter: Fx::ZERO,
            scatter_infantry: Fx::ZERO,
            aim_ticks: 0,
            spares: blast.spares,
            shock: blast.shock,
            wave: None,
            air_damage: None,
            clears: None,
            jolt_radius: Fx::ZERO,
            thrust: None,
            neutron: Fx::ZERO,
            sends: None,
            rams: false,
        }
    }
}

/// Whether battle plans are for `d`: whatever fights on the ground (Zero Hour leaves dozers,
/// aircraft and drones out).
pub fn drilled(d: &Def) -> bool {
    d.is_unit() && !d.flies() && !d.is_constructor()
}

impl World {
    /// Percent of its hit points at which a drone mends its vehicle whatever that does.
    pub const DRONE_MENDS: i64 = 60;

    /// Spots being looked at from above.
    pub fn pings(&self) -> &[Ping] {
        &self.pings
    }

    /// The first weapon `e` has as it is: its other one once switched over, or the bomb in it.
    pub(crate) fn first_weapon(&self, e: &Entity) -> Option<Weapon> {
        if let Some(blast) = e.rigged {
            return Some(Weapon::car_bomb(blast));
        }
        let d = self.rules.def(e.def);
        let set_up = e.deploy == DeployState::Deployed;
        let gear = self.gear_of(e);
        let other = gear.and_then(|g| g.other).or(d.other);
        let other = other.filter(|_| e.switched && (set_up || d.deploy.is_none()));
        let better = || self.rearmed(e).or(gear.and_then(|g| g.weapon)).filter(|_| !set_up);
        other.or_else(better).or(d.weapon_for(set_up))
    }

    /// How far `e` is with what it is busy with, as ticks left of how many: an act that takes
    /// time, being fitted out, a plan taking hold, or waiting for its next supplies.
    pub fn progress(&self, e: &Entity) -> Option<(u32, u32)> {
        let kinds = || (0..crate::defs::MAX_ABILITIES as u8).filter_map(|n| self.ability(e, n)).map(|a| a.kind);
        let (until, whole) = if let Some((what, until)) = e.fitting {
            let of = |k| match k {
                AbilityKind::Refit { into: d, ticks, .. } | AbilityKind::Drone { drone: d, ticks, .. } if d == what => {
                    Some(ticks)
                }
                AbilityKind::Fit { ticks, .. } if what == e.def => Some(ticks),
                _ => None,
            };
            (until, kinds().find_map(of)?)
        } else if let Some((_, until)) = e.plan.filter(|p| p.1 > self.tick) {
            (until, crate::defs::PLAN_TICKS)
        } else if let Some(left) = self.next_supplies(e) {
            (self.tick + left, self.rules.def(e.def).pays_every()?)
        } else {
            let Order::Cast { slot, .. } = e.order else { return None };
            let whole = match kinds().nth(slot as usize)? {
                AbilityKind::Act { ticks, .. } | AbilityKind::Clear { ticks, .. } => ticks,
                _ => return None,
            };
            (e.busy_until, whole)
        };
        (until > self.tick && whole > 0).then(|| ((until - self.tick).min(whole), whole))
    }

    /// Ticks until the next plane for `e` sets out (`Def::supplied_by`, `Def::brings`).
    pub fn next_supplies(&self, e: &Entity) -> Option<u32> {
        let d = self.rules.def(e.def);
        let flown = d.supplied_by.is_some() || d.brings.is_some() && e.owner.is_some();
        let every = d.pays_every().filter(|_| flown && e.is_complete())?;
        Some(every.saturating_sub(e.income_ticks))
    }

    /// What a pad that brings `loads` has flown in for `player`.
    pub fn flown_in(&self, player: PlayerId, loads: Brings) -> Option<Flown> {
        let p = self.player(player);
        let own = p.general.and_then(|g| self.rules.general(g).flown_in);
        own.or_else(|| loads.loads.iter().find(|l| l.0 == p.faction).map(|l| l.1))
    }

    /// The plane with a vehicle or two for the pad `id` sets out, over the nearest edge of the map
    /// and on across it.
    pub(crate) fn fly_in(&mut self, id: EntityId, player: PlayerId, load: Flown) {
        let at = self.entity(id).unwrap().pos;
        let (left, up) = (at.x, at.y);
        let (right, down) = (self.map.width - at.x, self.map.height - at.y);
        let least = left.min(right).min(up).min(down);
        let (near, far) = if least == left {
            (Vec2::new(Fx::ZERO, at.y), Vec2::new(self.map.width, at.y))
        } else if least == right {
            (Vec2::new(self.map.width, at.y), Vec2::new(Fx::ZERO, at.y))
        } else if least == up {
            (Vec2::new(at.x, Fx::ZERO), Vec2::new(at.x, self.map.height))
        } else {
            (Vec2::new(at.x, self.map.height), Vec2::new(at.x, Fx::ZERO))
        };
        self.launch(load.plane, player, near, at, far, FLOWN_IN);
    }

    /// It is over `at`, and what it carries jumps, one behind the other on its way to `exit`.
    pub(crate) fn drop_in(&mut self, player: PlayerId, at: Vec2, exit: Vec2) {
        let pad =
            self.entities.iter().find(|e| self.rules.def(e.def).brings.is_some() && e.pos.distance(at) <= Fx::ONE);
        let brings = pad.and_then(|e| self.rules.def(e.def).brings);
        let Some(load) = brings.and_then(|b| self.flown_in(player, b)) else { return };
        for k in 0..load.count {
            let at = at.step_toward(exit, APART * Fx::from_int(k as i64));
            let lands = self.tick + PARACHUTE;
            self.drops.push(PendingDrop {
                owner: player,
                slot: FLOWN_IN,
                at,
                lands,
                cargo: Cargo::Unit(load.unit),
                rank: 0,
            });
        }
    }

    /// What `def` costs `player`: whoever holds a refinery pays less for what drives and flies.
    ///
    /// src: Zero Hour's `CostModifierUpgrade` with `EffectKindOf = VEHICLE`, which aircraft are too, and
    /// `Player::getProductionCostChangeBasedOnKindOf`, which counts the same change once.
    pub fn price(&self, player: PlayerId, def: DefId) -> i64 {
        let (d, list) = (self.rules.def(def), self.cost_of(def).credits);
        if !d.is_unit() || d.armour == crate::defs::Armour::Infantry {
            return list;
        }
        let ours = self.entities.iter().filter(|e| e.owner == Some(player) && e.hp > 0);
        let saves = ours.map(|e| self.rules.def(e.def).saves).max().unwrap_or(0);
        list * (100 - saves) / 100
    }

    /// Whether unit `id` has something to attack with.
    pub fn armed(&self, id: EntityId) -> bool {
        self.entity(id).is_some_and(|e| e.rigged.is_some() || self.rules.def(e.def).weapon().is_some())
    }

    /// The drone that follows `leader`.
    pub fn drone_of(&self, leader: EntityId) -> Option<EntityId> {
        self.entities.iter().find(|e| e.order == Order::Escort { leader } && e.hp > 0).map(|e| e.id)
    }

    /// Whether `e` is at work on mines, which know better than to go off under it.
    pub(crate) fn clearing(&self, e: &Entity) -> bool {
        let Order::Cast { slot, aim: Aim::Point(_) } = e.order else { return false };
        let a = self.rules.def(e.def).abilities.get(slot as usize);
        a.is_some_and(|a| matches!(a.kind, AbilityKind::Clear { .. }))
    }

    /// Whether `e` could use `kind` as things are with it, its price apart.
    pub fn fit_for(&self, e: &Entity, kind: AbilityKind) -> bool {
        match kind {
            AbilityKind::Refit { .. } => e.fitting.is_none(),
            AbilityKind::Fit { .. } => e.fitting.is_none() && !e.fitted,
            AbilityKind::Drone { .. } => e.fitting.is_none() && self.drone_of(e.id).is_none(),
            AbilityKind::Plan(plan) => e.plan.is_none_or(|p| p.0 != plan),
            AbilityKind::Drop => self.next_down(e.id).is_some(),
            _ => true,
        }
    }

    /// `use_ability`, for what this file is about.
    pub(crate) fn use_outfit(&mut self, id: EntityId, a: Ability, aim: Aim, player: PlayerId) {
        let tick = self.tick;
        let price = a.kind.price();
        self.players[player.0 as usize].credits -= price;
        self.stats[player.0 as usize].spent += price;
        let e = self.entities.get_mut(id).unwrap();
        match (a.kind, aim) {
            (AbilityKind::Switch, _) => {
                e.switched = !e.switched;
                // The magazine is changed.
                e.cooldown = e.cooldown.max(TICKS_PER_SECOND);
                e.clip_spent = 0;
            }
            (AbilityKind::Refit { into: what, ticks, .. } | AbilityKind::Drone { drone: what, ticks, .. }, _) => {
                e.fitting = Some((what, tick + ticks));
            }
            // It stays what it is.
            (AbilityKind::Fit { ticks, .. }, _) => e.fitting = Some((e.def, tick + ticks)),
            (AbilityKind::Scan { radius, ticks }, Aim::Point(at)) => {
                self.pings.push(Ping { owner: player, at, radius, until: tick + ticks });
            }
            (AbilityKind::Spy { ticks }, _) => self.players[player.0 as usize].spy_until = tick + ticks,
            (AbilityKind::Plan(plan), _) => self.set_plan(id, player, plan),
            (AbilityKind::Lay { count, spread, trip, blast, .. }, Aim::Point(at)) => {
                let source = ShellSource::Blast { def: e.def };
                self.strew(player, source, at, count, spread, trip, blast);
            }
            (AbilityKind::Salvo { count, every_ticks, spread, speed, mut blast, .. }, Aim::Point(at)) => {
                let (from, def) = (e.pos, e.def);
                let hotter = self.hotter(player, def);
                if let Some(c) = &mut blast.cloud {
                    c.damage = c.damage * hotter / 100;
                }
                for k in 0..count {
                    let spot = self.scatter(at, spread);
                    let fired = tick + 1 + k * every_ticks;
                    let flight = (from.distance(spot) / speed).floor_int().max(1) as u32;
                    self.blasts.push(PendingBlast {
                        shooter: id,
                        owner: player,
                        source: ShellSource::Blast { def },
                        at: spot,
                        under: false,
                        lands: fired + flight,
                        blast,
                        on: None,
                        launch: Some(Lift { tick: fired, from, site: None }),
                        missile: false,
                        falls: None,
                    });
                }
            }
            _ => {}
        }
    }

    /// Fittings that are ready: the unit is what it was refitted as, or its drone takes off.
    pub(crate) fn finish_fittings(&mut self) {
        let tick = self.tick;
        for id in self.entities.ids() {
            let e = self.entities.get(id).unwrap();
            let Some((what, _)) = e.fitting.filter(|f| f.1 <= tick && e.hp > 0) else { continue };
            let Some(player) = e.owner else { continue };
            let (at, max, fake) = (e.pos, self.max_hp(e), self.rules.def(e.def).fakes.is_some());
            let all = (0..crate::defs::MAX_ABILITIES as u8).filter_map(|n| self.ability(e, n));
            let fits = all.filter(|_| what == e.def).find_map(|a| match a.kind {
                AbilityKind::Fit { what, .. } => Some(what),
                _ => None,
            });
            if let Some(fitting) = fits {
                self.entities.get_mut(id).unwrap().fitting = None;
                self.fit(id, player, fitting);
                self.events.push(Event::Fitted { player, unit: id, what, at });
                continue;
            }
            self.entities.get_mut(id).unwrap().fitting = None;
            if self.rules.def(what).is_support_jet() {
                let drone = self.spawn_owned(what, player, at);
                self.entities.get_mut(drone).unwrap().order = Order::Escort { leader: id };
            } else if fake {
                self.become_real(id, player, what);
                continue;
            } else {
                let what = self.rules.own(self.player(player).general, what);
                let e = self.entities.get_mut(id).unwrap();
                e.def = what;
                e.ability_at = [0; crate::defs::MAX_ABILITIES];
                self.raise_hp(id, max);
            }
            self.events.push(Event::Fitted { player, unit: id, what, at });
        }
    }

    /// The fake `id` of `player`'s is the building `real` from now on, as if it had just been built.
    ///
    /// src: Zero Hour's `ReplaceObjectUpgrade`, which puts a new one there and calls its `onBuildComplete`.
    fn become_real(&mut self, id: EntityId, player: PlayerId, real: DefId) {
        let def = self.rules.own(self.player(player).general, real);
        let e = self.entities.get_mut(id).unwrap();
        (e.def, e.experience, e.income_ticks) = (def, 0, 0);
        e.ability_at = [0; crate::defs::MAX_ABILITIES];
        let at = e.pos;
        let whole = self.max_hp(self.entities.get(id).unwrap());
        self.entities.get_mut(id).unwrap().hp = whole;
        self.stats[player.0 as usize].buildings_built += 1;
        self.events.push(Event::Completed { player, def, at });
        self.bring_along(id, false);
    }

    /// What `e` is to whoever doesn't know better: the building a fake is one of, as its player would have
    /// it.
    pub fn passes_for(&self, e: &Entity) -> DefId {
        self.def_passes_for(e.def, e.owner)
    }

    /// `passes_for` of a `def` of `owner`'s.
    pub fn def_passes_for(&self, def: DefId, owner: Option<PlayerId>) -> DefId {
        let general = owner.and_then(|o| self.player(o).general);
        self.rules.def(def).fakes.map_or(def, |real| self.rules.own(general, real))
    }

    /// Takes `hp` from `id`, whoever it is, for tests.
    #[doc(hidden)]
    pub fn hurt(&mut self, id: EntityId, hp: i32) {
        self.entities.get_mut(id).unwrap().hp -= hp;
    }

    /// Whether the drone `e` is at its vehicle to mend it, or on its way down to it: at once when that has 60%
    /// of its hit points or less, and all the way up while it neither fights nor drives.
    ///
    /// src: Zero Hour's `SlavedUpdate` (`RepairWhenBelowHealth%`, then attack, scout and repair in that order).
    pub fn welds(&self, e: &Entity) -> bool {
        let Order::Escort { leader } = e.order else { return false };
        let Some(l) = self.entity(leader).filter(|l| l.hp > 0) else { return false };
        let (hp, most) = (l.hp as i64, self.max_hp(l) as i64);
        let free = l.order.target().is_none() && l.vel == Vec2::ZERO;
        self.rules.def(e.def).mends > 0 && (hp * 100 <= most * Self::DRONE_MENDS || (free && hp < most))
    }

    /// A drone's tick: beside its vehicle, a little ahead of it when that attacks something. It
    /// shoots at what is in reach, mends the vehicle, and goes with it.
    pub(crate) fn escort(&mut self, id: EntityId, leader: EntityId) {
        let tick = self.tick;
        let e = self.entities.get(id).unwrap();
        let (d, pos, owner) = (self.rules.def(e.def), e.pos, e.owner.unwrap());
        let Some(l) = self.entities.get(leader).filter(|l| l.hp > 0 && l.owner == Some(owner)) else {
            self.entities.get_mut(id).unwrap().hp = 0;
            return;
        };
        let front = l.order.target().and_then(|t| self.entities.get(t));
        let centre = front.map_or(l.pos, |t| l.pos.step_toward(t.pos, DRONE_KEEPS));
        let round = (tick / (3 * TICKS_PER_SECOND)).wrapping_add(id.index);
        let post = self.map.clamp(centre + around(round % 6, DRONE_KEEPS));
        let (most, welds) = (self.max_hp(l), self.welds(e));
        let there = pos.distance(l.pos) - self.rules.def(l.def).radius <= WELDS_FROM;
        let (post, speed) = if welds { (l.pos, WELDS_AT) } else { (post, self.speed_of(e)) };
        if welds && there && tick.is_multiple_of(TICKS_PER_SECOND) {
            let l = self.entities.get_mut(leader).unwrap();
            l.hp = (l.hp + d.mends).min(most);
        }
        let e = self.entities.get_mut(id).unwrap();
        e.pos = pos.step_toward(post, speed);
        e.cooldown = e.cooldown.saturating_sub(1);
        if let Some(w) = d.weapon()
            && let Some(t) = self.enemy_in_band(id, owner, pos, w, Fx::ZERO)
        {
            self.engage(id, t, w, Fx::ZERO);
        }
    }

    /// A storming carrier's tick (`Act::Storm`) within reach of `target`: whoever inside is whole
    /// gets out and goes at it.
    pub(crate) fn storm(&mut self, id: EntityId, target: EntityId) {
        let c = self.entities.get(id).unwrap();
        let (at, r) = (c.place(), self.rules.def(c.def).radius);
        for (k, u) in self.occupants(id).into_iter().enumerate() {
            let rider = self.entities.get(u).unwrap();
            let ur = self.rules.def(rider.def).radius;
            if rider.hp < self.max_hp(rider) || !self.armed(u) {
                continue;
            }
            let spot = self.nav.free_beside(self.map.clamp(at.at + around(k as u32, r + ur + SLACK)), at);
            let e = self.entities.get_mut(u).unwrap();
            (e.inside, e.pos, e.under, e.route) = (None, spot.at, spot.under, Route::default());
            (e.order, e.carrier) = (Order::Attack { target }, Some(id));
        }
    }

    /// Whether unit `id` came out of a carrier to storm something and goes back to it now: its
    /// work is done, or it has lost half its hit points.
    ///
    /// src: Zero Hour's `MembersGetHealedAtLifeRatio` (0.5).
    pub(crate) fn heads_back(&mut self, id: EntityId) {
        let e = self.entities.get(id).unwrap();
        let Some(carrier) = e.carrier else { return };
        let there = self.entity(carrier).is_some_and(|c| c.hp > 0 && c.owner == e.owner);
        let order = match e.order {
            _ if !there => None,
            Order::Idle => Some(Order::Garrison { container: carrier }),
            Order::Attack { .. } if e.hp as i64 * 2 < self.max_hp(e) as i64 => {
                Some(Order::Garrison { container: carrier })
            }
            _ => return,
        };
        let e = self.entities.get_mut(id).unwrap();
        e.carrier = None;
        e.order = order.unwrap_or(e.order);
    }

    /// One in disguise about to strike shows itself.
    pub(crate) fn unmask(&mut self, id: EntityId) {
        let e = self.entities.get(id).unwrap();
        let Some(target) = e.order.target() else { return };
        let near = self.entity(target).is_some_and(|t| t.pos.distance(e.pos) - self.rules.def(t.def).radius <= UNMASK);
        if e.disguise.is_some() && near {
            self.entities.get_mut(id).unwrap().disguise = None;
        }
    }

    /// `act` was done to `target`, for those this file is about.
    pub(crate) fn outfit_done(&mut self, unit: EntityId, player: PlayerId, target: EntityId, act: Act) {
        let def = self.entities.get(target).unwrap().def;
        match act {
            // The blow lands with the next tick's shots.
            Act::Knife { damage } => {
                let damage = crate::defs::resisted(
                    damage,
                    DamageKind::Melee,
                    self.resists_of(self.entities.get(target).unwrap()),
                );
                self.shots.push(Shot::of(DamageKind::Melee, unit, player, target, damage));
            }
            Act::Disguise => {
                let e = self.entities.get_mut(unit).unwrap();
                e.disguise = Some(def);
                // It lets go of whatever it was firing at from where it stands.
                if matches!(e.order, Order::AttackMove { dest, .. } if dest == e.pos) {
                    e.order = Order::Idle;
                }
            }
            Act::Rig { blast } => self.entities.get_mut(target).unwrap().rigged = Some(blast),
            _ => {}
        }
    }

    /// Plan `plan` is on its way at lab `id`; one it had is put away first, and the army has to
    /// be told.
    fn set_plan(&mut self, id: EntityId, player: PlayerId, plan: Plan) {
        let tick = self.tick;
        let e = self.entities.get(id).unwrap();
        let had = e.plan;
        let whole = self.max_hp(e);
        let parts = e.plan_parts(tick);
        let e = self.entities.get_mut(id).unwrap();
        e.plan_had = parts;
        e.plan = Some((plan, tick + PLAN_TICKS * if had.is_some() { 2 } else { 1 }));
        self.raise_hp(id, whole);
        if had.is_none() {
            return;
        }
        let rules = self.rules;
        for e in self.entities.iter_mut().filter(|e| e.owner == Some(player) && drilled(rules.def(e.def))) {
            e.add_status(StatusEffect { kind: StatusKind::Stun, percent: 0, ticks: PLAN_CHANGE_TICKS }, tick);
        }
    }

    /// The plan `e` has in force.
    pub fn plan_at(&self, e: &Entity) -> Option<Plan> {
        e.plan.filter(|p| p.1 <= self.tick && e.hp > 0).map(|p| p.0)
    }

    /// `player`'s battle plans in force, as the last tick left them.
    pub fn plans(&self, player: PlayerId) -> Plans {
        self.plans.get(player.0 as usize).copied().unwrap_or_default()
    }

    /// Finds every player's plans. One that takes hold now doubles its lab's hit points.
    pub(crate) fn update_plans(&mut self) {
        let mut plans = vec![Plans::default(); self.players.len()];
        for id in self.entities.ids() {
            let e = self.entities.get(id).unwrap();
            let (Some((plan, from)), Some(owner)) = (e.plan, e.owner) else { continue };
            if from > self.tick || e.hp <= 0 {
                continue;
            }
            plans[owner.0 as usize][plan as usize] = true;
            if from == self.tick && plan == Plan::Hold {
                let e = self.entities.get_mut(id).unwrap();
                e.hp = e.hp.saturating_mul(2);
            }
        }
        self.plans = plans;
    }

    /// What goes on by itself: plants switched over wear out, hoses wash poison away, a crew's
    /// dead are replaced, looks from above end.
    pub(crate) fn update_outfits(&mut self) {
        let tick = self.tick;
        self.pings.retain(|p| p.until > tick);
        self.looks.retain(|p| p.until > tick);
        self.sweep_bugs();
        let second = tick.is_multiple_of(TICKS_PER_SECOND);
        for id in self.entities.ids() {
            let e = self.entities.get(id).unwrap();
            let d = self.rules.def(e.def);
            if e.hp <= 0 || !e.is_complete() || e.inside.is_some() {
                continue;
            }
            if let (Some((_, wear)), true, true) = (d.overcharge, e.switched, second) {
                let lost = (self.max_hp(e) as i64 * wear as i64 / 100) as i32;
                if e.hp > lost {
                    self.entities.get_mut(id).unwrap().hp -= lost;
                } else {
                    self.go_off(id);
                }
                continue;
            }
            let (pos, washes) = (e.pos, d.cleans > Fx::ZERO && e.vel == Vec2::ZERO && !e.stunned());
            if e.crew_lost > 0 && tick >= e.crew_back {
                self.entities.get_mut(id).unwrap().crew_lost = 0;
            }
            if washes {
                let end = tick + TICKS_PER_SECOND;
                for c in self.clouds.iter_mut().filter(|c| c.from <= tick && c.until > end && foul(c.kind)) {
                    if c.at.distance(pos) - c.radius <= d.cleans {
                        c.until = end;
                        self.events.push(Event::Washed { unit: id, at: c.at });
                    }
                }
            }
        }
    }

    /// What players see by satellites, plans and other people's eyes.
    pub(crate) fn extra_sight(&self) -> crate::fog::Extra {
        let tick = self.tick;
        let mut x = crate::fog::Extra {
            spots: (self.pings.iter().map(|p| (p.owner, p.at, p.radius)))
                .chain(self.bugged())
                .chain(self.strike_sight())
                .collect(),
            taps: self.players.iter().map(|p| (false, p.spy_until > tick)).collect(),
            ..Default::default()
        };
        for e in self.entities.iter().filter(|e| e.hp > 0 && e.is_complete()) {
            let (d, Some(owner)) = (self.rules.def(e.def), e.owner) else { continue };
            if e.sent.is_some() {
                x.sights.insert(e.id, (Fx::ZERO, Fx::ZERO));
                continue;
            }
            let who = &mut x.taps[owner.0 as usize];
            if let Some(t) = d.taps.filter(|_| e.works(self.rules)) {
                let has = |u| self.player(owner).upgrades.contains(&u);
                who.0 |= has(t.first);
                who.1 |= has(t.second) && tick % t.every < t.ticks;
            }
            let sight = || crate::fog::sight(self.rules, e.def, true);
            if self.plan_at(e) == Some(Plan::Search) {
                let far = sight() * Fx::from_int(2);
                x.sights.insert(e.id, (far, far));
            } else if self.plans(owner)[Plan::Search as usize] && drilled(d) {
                x.sights.insert(e.id, (sight() * Fx::from_ratio(crate::defs::PLAN_RANGE as i64, 100), d.detection));
            }
        }
        x
    }

    /// How many of `e`'s crew stand, and of how many.
    pub fn crew(&self, e: &Entity) -> Option<(i32, i32)> {
        let c = self.rules.def(e.def).crew?;
        Some(((c.men * c.hp - e.crew_lost + c.hp - 1).max(0) / c.hp, c.men))
    }

    /// `(building, damage to its men)` this tick.
    pub(crate) fn hurt_crews(&mut self) {
        let tick = self.tick;
        for (id, damage) in core::mem::take(&mut self.crew_hits) {
            let Some(before) = self.entity(id).and_then(|e| self.crew(e)) else { continue };
            let c = self.rules.def(self.entity(id).unwrap().def).crew.unwrap();
            let e = self.entities.get_mut(id).unwrap();
            e.crew_lost = (e.crew_lost + damage).min(c.men * c.hp);
            if self.crew(self.entity(id).unwrap()).unwrap().0 < before.0 {
                self.entities.get_mut(id).unwrap().crew_back = tick + c.back_ticks;
            }
        }
    }

    /// What a gun like `id` nearby is firing at, for one with nothing in its own reach
    /// (`Def::assist`).
    pub(crate) fn call_for_help(&self, id: EntityId, w: Weapon) -> Option<EntityId> {
        let (e, tick) = (self.entity(id)?, self.tick);
        let kind = self.rules.kind(e.def);
        let calls = self.entities.iter().filter(|o| {
            o.id != id && o.owner == e.owner && self.rules.kind(o.def) == kind && o.pos.distance(e.pos) <= ASSIST
        });
        let targets = calls.filter_map(|o| o.aim.filter(|a| a.1 > tick).map(|a| a.0));
        let owner = e.owner?;
        targets
            .filter(|&t| {
                self.live_enemy(owner, t).is_some_and(|t| {
                    let (d, aloft) = (self.rules.def(t.def), self.aloft(t));
                    let gap = t.pos.distance(e.pos) - d.radius;
                    self.sees(owner, t) && w.range_vs(aloft).is_some_and(|r| gap <= r) && w.harms_at(d, aloft)
                })
            })
            .min()
    }

    /// Gun `id` has just fired at `target`: those like it may help.
    pub(crate) fn at_work(&mut self, id: EntityId, target: EntityId) {
        let until = self.tick + AT_WORK;
        self.entities.get_mut(id).unwrap().aim = Some((target, until));
    }

    /// The plane with what building `id` earns sets out.
    pub(crate) fn send_supplies(&mut self, id: EntityId, player: PlayerId, plane: DefId) {
        let at = self.entity(id).unwrap().pos;
        let (entry, exit) = self.flight_line(player, at);
        self.launch(plane, player, entry, at, exit, SUPPLIES);
    }

    /// It is over `at`: its crates come down.
    pub(crate) fn drop_supplies(&mut self, player: PlayerId, at: Vec2) {
        let zone = self.supplied(player, at);
        let Some((credits, _)) = zone.and_then(|z| self.rules.def(self.entity(z)?.def).income) else { return };
        let lands = self.tick + CRATE_TICKS;
        self.drops.push(PendingDrop {
            owner: player,
            slot: SUPPLIES,
            at,
            lands,
            cargo: Cargo::Supplies(credits),
            rank: 0,
        });
    }

    /// `player`'s building at `at` that a plane supplies.
    pub(crate) fn supplied(&self, player: PlayerId, at: Vec2) -> Option<EntityId> {
        let mut all = self.entities.iter().filter(|e| e.owner == Some(player) && e.hp > 0);
        all.find(|e| self.rules.def(e.def).supplied_by.is_some() && e.pos.distance(at) <= Fx::ONE).map(|e| e.id)
    }

    /// A constructor's tick of clearing mines around `at`: the nearest is dug up in `ticks`; idle
    /// once none is left. They don't go off under it (`spring_mines`).
    pub(crate) fn clear_step(&mut self, id: EntityId, at: Vec2, radius: Fx, ticks: u32, speed: Fx) -> (Vec2, bool) {
        let e = self.entities.get(id).unwrap();
        let (pos, owner, r) = (e.pos, e.owner.unwrap(), self.rules.def(e.def).radius);
        let laid = self.laid(owner, at, radius);
        let Some(spot) = laid.into_iter().min_by_key(|m| (m.distance(pos), m.x, m.y)) else {
            return (pos, true);
        };
        let (p, arrived) = self.approach(id, spot, r, speed);
        if !arrived {
            self.entities.get_mut(id).unwrap().busy_until = 0;
            return (p, false);
        }
        if self.busy(id, ticks) {
            self.entities.get_mut(id).unwrap().busy_until = 0;
            // One a spot: of several, the first laid.
            if let Some(k) = self.mines.iter().position(|m| m.at == spot && self.hostile(owner, Some(m.owner))) {
                self.mines.remove(k);
            } else {
                let tick = self.tick;
                if let Some(k) = self.minefields.iter().position(|f| f.at == spot && self.hostile(owner, Some(f.owner)))
                {
                    self.minefields[k].clear(tick);
                }
            }
            self.events.push(Event::Cleared { player: owner, unit: id, at: spot });
        }
        (p, false)
    }

    /// A tick of washing what is foul around `at`, within `radius` and its own reach of it: it drives up to the
    /// nearest and stands until that is gone (`outfit_ticks`), then goes to the next, in the end back to `at`.
    ///
    /// src: Zero Hour's `CleanupAreaPower` and `CleanupHazardUpdate`; done within 25 of the point.
    pub(crate) fn wash_step(&mut self, id: EntityId, at: Vec2, radius: Fx, speed: Fx) -> (Vec2, bool) {
        let e = self.entities.get(id).unwrap();
        let (pos, reach) = (e.pos, self.rules.def(e.def).cleans);
        let left = self.clouds.iter().filter(|c| c.from <= self.tick && c.until > self.tick && foul(c.kind));
        let next = left
            .filter(|c| c.at.distance(at) - c.radius <= radius + reach)
            .min_by_key(|c| (c.at.distance(pos), c.at.x, c.at.y))
            .map(|c| (c.at, c.radius));
        let Some((spot, r)) = next else {
            let (p, _) = self.approach(id, at, Fx::ZERO, speed);
            return (p, p.distance(at) < Fx::from_ratio(25, 4));
        };
        if spot.distance(pos) - r <= reach {
            self.entities.get_mut(id).unwrap().route = Route::default();
            return (pos, false);
        }
        (self.approach(id, spot, (r + reach - SLACK).max(Fx::ZERO), speed).0, false)
    }

    /// What `e` looks like to `viewer`: one in disguise, to an enemy who hasn't seen through it,
    /// is what it pretends to be. `None`: not to be seen at all.
    pub fn seen_as(&self, viewer: PlayerId, e: &Entity) -> Option<DefId> {
        if self.sees(viewer, e) {
            return Some(e.def);
        }
        e.disguise.filter(|_| e.hp > 0 && e.inside.is_none() && self.vision(viewer).is_visible(e.pos))
    }
}

/// What is washed away (`Def::cleans`).
fn foul(k: DamageKind) -> bool {
    matches!(k, DamageKind::Poison | DamageKind::Radiation)
}
