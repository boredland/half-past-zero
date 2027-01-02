//! What a unit does to one enemy with its hands (`AbilityKind::Act`): capturing and disabling
//! buildings, stealing money and vehicles, sabotage and charges. `ability.rs` walks it there;
//! while it is busy (`Entity::busy_until`) this keeps the time, and what everyone finished in a
//! tick is done together after the shots (`World::resolve_acts`).

use crate::defs::{AbilityKind, Act, BuildingRole, StatusEffect, StatusKind};
use crate::entity::{EntityId, Order, PlayerId, Route};
use crate::fixed::Fx;
use crate::world::{Event, PendingBlast, ShellSource, World};

impl World {
    /// Whether `act` can be done to `target` as it stands.
    pub(crate) fn can_do(&self, act: Act, target: EntityId) -> bool {
        self.entities.get(target).is_some_and(|t| t.hp > 0 && t.is_complete() && act.takes(self.rules.def(t.def)))
    }

    /// Whether `vehicle` stands about with its crew dead (`Act::Unman`), for any infantry to get
    /// into (`CommandKind::Garrison`).
    pub fn crewless(&self, vehicle: EntityId) -> bool {
        let left = |v: &crate::Entity| v.owner.is_none() && v.hp > 0 && self.rules.def(v.def).is_unit();
        // One without its rider is about to fall over.
        self.entities.get(vehicle).is_some_and(|v| left(v) && !self.ridden(v))
    }

    /// Whether one of `player`'s can do `act`, for which the target need not be an enemy's
    /// (`Act::any_side`), to `target`.
    pub(crate) fn open_to(&self, act: Act, player: PlayerId, target: EntityId) -> bool {
        match act {
            Act::Disguise => true,
            Act::Trap { .. } => {
                self.entities.get(target).is_some_and(|t| !self.hostile(player, t.owner) && t.trap.is_none())
            }
            Act::Capture => self.up_for_grabs(target),
            _ => self.crewless(target),
        }
    }

    /// Whether `building` is a derrick or the like that nobody holds, for whoever comes first.
    pub fn up_for_grabs(&self, building: EntityId) -> bool {
        let tech = |b: &crate::Entity| matches!(self.rules.def(b.def).role(), Some(BuildingRole::Tech(_)));
        self.entities.get(building).is_some_and(|b| b.owner.is_none() && b.hp > 0 && tech(b))
    }

    /// Whether `act` may be done to `target` though it is no enemy's (`open_to` says for whom).
    pub(crate) fn unowned_too(&self, act: Act, target: EntityId) -> bool {
        act.any_side() || act == Act::Capture && self.up_for_grabs(target)
    }

    /// Another tick of unit `id` being at something that takes `ticks`: whether it is done. A
    /// stealthy unit is seen at it, unless it is `Def::sly`.
    pub(crate) fn busy(&mut self, id: EntityId, ticks: u32) -> bool {
        let tick = self.tick;
        if !self.rules.def(self.entities.get(id).unwrap().def).sly {
            self.reveal(id);
        }
        let e = self.entities.get_mut(id).unwrap();
        e.route = Route::default();
        if e.busy_until == 0 {
            e.busy_until = tick + ticks;
        }
        tick >= e.busy_until
    }

    /// Whether unit `id` is packing up what it worked with, which comes before whatever it has been told since.
    ///
    /// src: Zero Hour's `HackInternetAIUpdate::aiDoCommand`, which keeps an order back until then, and only the last.
    pub(crate) fn packs_up(&mut self, id: EntityId) -> bool {
        let e = self.entities.get(id).unwrap();
        if e.packing == 0 {
            return false;
        }
        let (tick, abilities) = (self.tick, self.rules.def(e.def).abilities);
        let packs = |a: &crate::defs::Ability| match a.kind {
            AbilityKind::Earn { packs, .. } => Some(packs),
            _ => None,
        };
        if e.packing == u32::MAX {
            if matches!(e.order, Order::Cast { slot, .. } if abilities.get(slot as usize).and_then(packs).is_some()) {
                return false;
            }
            let ticks = abilities.iter().find_map(packs).unwrap_or(0);
            let until = tick + ticks / 2 + self.rng.below(ticks + 1);
            self.entities.get_mut(id).unwrap().packing = until;
        }
        let e = self.entities.get_mut(id).unwrap();
        if tick < e.packing {
            e.route = Route::default();
            return true;
        }
        e.packing = 0;
        false
    }

    /// One tick of `AbilityKind::Earn`.
    pub(crate) fn earn_step(&mut self, id: EntityId, ticks: u32, credits: [i64; 4], every: u32) {
        if !self.busy(id, ticks + every) {
            return;
        }
        let tick = self.tick;
        let credits = credits[self.rank(self.entities.get(id).unwrap()) as usize];
        let e = self.entities.get_mut(id).unwrap();
        e.busy_until = tick + every;
        let owner = e.owner.unwrap().0 as usize;
        self.players[owner].credits += credits;
        self.stats[owner].earned += credits;
        self.gain_experience(id, 1);
    }

    /// Whether unit `u` may set `act` on `t`, as far as it is a charge: it carries so many, and sets no second
    /// one on the same thing.
    ///
    /// src: Zero Hour's `ActionManager`, and `MaxSpecialObjects` of its timed and its remote charges.
    pub fn may_charge(&self, u: EntityId, act: Act, t: EntityId) -> bool {
        let Act::Charge { fuse, .. } = act else { return true };
        let most = if fuse.is_some() { 10 } else { 8 };
        let set = || self.blasts.iter().filter(|b| b.shooter == u && b.on.is_some());
        set().all(|b| b.on != Some(t)) && set().filter(|b| (b.lands == u32::MAX) == fuse.is_none()).count() < most
    }

    /// Charges stuck to something go where it is and are lost with it; those waiting for the
    /// word are lost with who set them.
    pub(crate) fn carry_charges(&mut self) {
        let entities = &self.entities;
        let alive = |id: EntityId| entities.get(id).filter(|e| e.hp > 0);
        self.blasts.retain_mut(|b| {
            let Some(on) = b.on else { return true };
            let Some(e) = alive(on) else { return false };
            b.at = e.pos;
            b.lands != u32::MAX || alive(b.shooter).is_some()
        });
    }

    /// Everything finished this tick takes effect. Two players who would have the same thing
    /// in one tick both fail, so that it doesn't matter who was asked first.
    pub(crate) fn resolve_acts(&mut self) {
        let acts = core::mem::take(&mut self.acts);
        let taking = |a: &Act| matches!(a, Act::Capture | Act::Hijack | Act::Unman | Act::Rig { .. } | Act::Tow);
        let owner = |w: &World, id: EntityId| w.entities.get(id).and_then(|e| e.owner);
        let owners: Vec<Option<PlayerId>> = acts.iter().map(|a| owner(self, a.0)).collect();
        let contested = |k: usize| {
            taking(&acts[k].2)
                && acts.iter().zip(&owners).any(|(b, o)| b.1 == acts[k].1 && taking(&b.2) && *o != owners[k])
        };
        let clear: Vec<bool> = (0..acts.len()).map(|k| !contested(k)).collect();
        for (k, &(unit, target, act)) in acts.iter().enumerate() {
            // Both may be gone or changed hands by now: a unit shot while at it, a building
            // another of the same player's has just taken.
            let Some(player) = owner(self, unit).filter(|_| clear[k] && self.entities.get(unit).unwrap().hp > 0) else {
                continue;
            };
            let victim = owner(self, target);
            let free = act == Act::Hijack && self.crewless(target)
                || self.unowned_too(act, target) && self.open_to(act, player, target);
            if !free && !self.hostile(player, victim) || !self.can_do(act, target) {
                continue;
            }
            self.done(unit, player, target, victim, act);
        }
    }

    fn done(&mut self, unit: EntityId, player: PlayerId, target: EntityId, victim: Option<PlayerId>, act: Act) {
        let tick = self.tick;
        let (at, def) = {
            let t = self.entities.get(target).unwrap();
            (t.pos, t.def)
        };
        let learns = self.rules.def(self.entities.get(unit).unwrap().def).learns;
        match act {
            Act::Trap { blast } => self.entities.get_mut(target).unwrap().trap = Some((player, blast)),
            Act::Capture if self.spring_trap(target, Some(unit)) => return,
            Act::Capture => {
                self.hand_over(target, Some(player));
                self.took(target, player);
                self.gain_experience(unit, learns);
            }
            Act::Hijack => {
                self.hand_over(target, Some(player));
                self.spend(unit);
            }
            Act::Unman if self.ridden(self.entities.get(target).unwrap()) => {
                self.unseat(target, player, unit, crate::defs::DamageKind::Sniper)
            }
            Act::Unman => self.hand_over(target, None),
            Act::Tow => self.hand_over(target, Some(player)),
            Act::Bug { ticks } => self.bug(player, target, ticks),
            Act::Rig { .. } if !self.crewless(target) => return,
            Act::Rig { .. } => {
                self.outfit_done(unit, player, target, act);
                self.hand_over(target, Some(player));
                self.spend(unit);
            }
            Act::Knife { .. } | Act::Disguise => self.outfit_done(unit, player, target, act),
            Act::Storm => {}
            Act::Disable { ticks, .. } => self.stun(target, ticks),
            Act::Steal { credits } => {
                self.steal(player, victim, credits);
                self.gain_experience(unit, learns);
            }
            Act::Sabotage { ticks, network, credits } => {
                use crate::defs::Sabotaged;
                match self.rules.def(def).sabotaged() {
                    Some(Sabotaged::Robbed) => self.steal(player, victim, credits),
                    Some(Sabotaged::Dark) => {
                        let plants: Vec<EntityId> = self
                            .entities
                            .iter()
                            .filter(|e| {
                                e.owner == victim && self.rules.def(e.def).role() == Some(BuildingRole::PowerPlant)
                            })
                            .map(|e| e.id)
                            .collect();
                        for p in plants {
                            self.stun(p, ticks);
                        }
                    }
                    Some(Sabotaged::Recharges) => self.recharge(target),
                    Some(Sabotaged::Offline) => {
                        for who in self.occupants(target).into_iter().chain([target]) {
                            self.stun(who, network);
                        }
                    }
                    Some(Sabotaged::Stops) => self.stun(target, ticks),
                    // src: Zero Hour's `SabotageFakeBuilding`.
                    Some(Sabotaged::Destroyed) => self.go_off(target),
                    None => {}
                }
                self.spend(unit);
            }
            Act::Charge { fuse, blast, flees } => {
                let lands = fuse.map_or(u32::MAX, |f| tick + f);
                let source = ShellSource::Blast { def: self.entities.get(unit).unwrap().def };
                self.blasts.push(PendingBlast {
                    shooter: unit,
                    owner: player,
                    source,
                    at,
                    lands,
                    blast,
                    on: Some(target),
                    launch: None,
                });
                let e = self.entities.get(unit).unwrap();
                if flees > Fx::ZERO && e.steps.is_empty() {
                    let far = at.distance(e.pos) + flees;
                    let target = self.map.clamp(crate::powers::beyond(at, e.pos, far));
                    let pace = self.speed_of(e);
                    self.give(unit, Order::Move { target, pace });
                }
            }
        }
        self.events.push(Event::Done { player, unit, target, at, act });
    }

    /// Every power and ability that hangs on building `id` starts charging again from now.
    ///
    /// src: Zero Hour's `SabotageCommandCenterCrateCollide` and `SabotageSuperweaponCrateCollide`.
    fn recharge(&mut self, id: EntityId) {
        let (tick, e) = (self.tick, self.entities.get(id).unwrap());
        let (Some(owner), d, kind) = (e.owner, self.rules.def(e.def), self.rules.kind(e.def)) else { return };
        for (slot, p) in self.powers_of(owner).into_iter().enumerate() {
            let Some(p) = p.filter(|p| p.requires == Some(kind)) else { continue };
            let ready = tick + p.cooldown_ticks;
            if d.role() == Some(BuildingRole::Superweapon) {
                self.entities.get_mut(id).unwrap().launch_at = Some(ready);
            } else if let Some(at) = &mut self.players[owner.0 as usize].power_ready[slot] {
                *at = ready;
            }
        }
        let e = self.entities.get_mut(id).unwrap();
        for (at, a) in e.ability_at.iter_mut().zip(d.abilities).filter(|(_, a)| a.cooldown_ticks > 0) {
            *at = tick + a.cooldown_ticks;
        }
    }

    fn stun(&mut self, id: EntityId, ticks: u32) {
        let tick = self.tick;
        self.entities.get_mut(id).unwrap().add_status(StatusEffect { kind: StatusKind::Stun, percent: 0, ticks }, tick);
    }

    pub(crate) fn steal(&mut self, player: PlayerId, victim: Option<PlayerId>, credits: i64) {
        let Some(v) = victim else { return };
        let from = &mut self.players[v.0 as usize].credits;
        let taken = credits.min(*from).max(0);
        *from -= taken;
        self.players[player.0 as usize].credits += taken;
        self.stats[player.0 as usize].earned += taken;
        self.stats[v.0 as usize].stolen += taken;
    }

    /// `unit` is used up in what it did: gone, but not lost to anyone, and without the blast it
    /// may have in it.
    fn spend(&mut self, unit: EntityId) {
        let e = self.entities.get_mut(unit).unwrap();
        (e.hp, e.owner) = (0, None);
    }

    /// `id` changes sides: whoever is in it gets out, what it was making or doing is dropped.
    pub(crate) fn hand_over(&mut self, id: EntityId, to: Option<PlayerId>) {
        // Whoever rides it goes along.
        match to.and_then(|_| self.rider_of(id)).filter(|_| self.ridden(self.entities.get(id).unwrap())) {
            Some(rider) => self.entities.get_mut(rider).unwrap().owner = to,
            None => self.evacuate(id),
        }
        if to.is_none() {
            self.abandon(id);
        }
        let e = self.entities.get_mut(id).unwrap();
        e.owner = to;
        e.order = Order::Idle;
        e.home = None;
        e.rally = None;
        e.queue.clear();
        e.route = Route::default();
        e.busy_until = 0;
        e.fitting = None;
    }
}
