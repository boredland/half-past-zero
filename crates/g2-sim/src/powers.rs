//! What generals' points buy (`Science`) and the powers Zero Hour's rules bring: planes that drop
//! things, a beam, a gunship, shells drawn over an area (`PowerKind`). The older rules' powers are
//! in `world.rs`, whose `use_power` calls in here for these.

use crate::command::Reject;
use crate::defs::{BuildingRole, Cargo, DamageKind, DefId, Origin, Power, PowerKind, ScienceId, StatusKind};
use crate::entity::{Entity, EntityId, Order, PlayerId};
use crate::fire::Shot;
use crate::fixed::{Fx, Vec2};
use crate::world::{
    Event, Lift, POWER_SOURCE, PendingBlast, PendingField, ShellInFlight, ShellSource, World, edge_point, perpendicular,
};

/// Something coming down at `at` on tick `lands` that isn't a blast: a soldier on a parachute, a
/// load of mines, a building that surfaces. Part of the state hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PendingDrop {
    pub owner: PlayerId,
    pub slot: u8,
    pub at: Vec2,
    pub lands: u32,
    pub cargo: Cargo,
    /// The rank a pilot had, and has on the ground (`crate::bail`).
    pub rank: u8,
}

/// How far around its point a power that `reveal_ticks` lets its player see, and a beam around its foot on the
/// way; src: Zero Hour's `ViewObjectRange`, the same for all of them, and the Particle Cannon's `RevealRange`.
const REVEALS: Fx = Fx::from_ratio(250, 4);
const BEAM_REVEALS: Fx = Fx::from_ratio(50, 4);

/// A beam from the sky (`PowerKind::Beam`). Part of the state hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Beam {
    pub owner: PlayerId,
    pub slot: u8,
    /// The building that fires it: gone, so is the beam.
    pub site: EntityId,
    /// The point it was called to, and the direction of its path there.
    pub at: Vec2,
    pub along: Vec2,
    /// It burns from tick `from` until `until`.
    pub from: u32,
    pub until: u32,
    /// Where it burns now, and where its player has sent it since.
    pub foot: Vec2,
    pub sent: Option<Vec2>,
    pub radius: Fx,
}

impl World {
    /// Beams burning, or about to.
    pub fn beams(&self) -> &[Beam] {
        &self.beams
    }

    /// What support planes have let go of and is still in the air (bombs apart: `blasts`).
    pub fn drops(&self) -> &[PendingDrop] {
        &self.drops
    }

    /// Blasts on their way, bombs falling among them.
    pub fn blasts(&self) -> &[PendingBlast] {
        &self.blasts
    }

    /// `player`'s rank in this match (`Rules::ranks`), from 1; 0 under rules without them.
    pub fn match_rank(&self, player: PlayerId) -> u8 {
        let skill = self.player(player).skill;
        self.rules.ranks.iter().filter(|r| skill >= r.0).count() as u8
    }

    /// Whether `player` has the science `def` needs, if it needs one.
    pub fn unlocked(&self, player: PlayerId, def: DefId) -> bool {
        self.rules.def(def).science.is_none_or(|s| self.player(player).sciences.contains(&s))
    }

    /// Whether `player` could buy `science` now, and if not, why.
    pub fn can_buy(&self, player: PlayerId, science: ScienceId) -> Result<(), Reject> {
        let p = self.player(player);
        let s = self.rules.sciences.get(science.0 as usize).ok_or(Reject::Locked)?;
        if p.sciences.contains(&science) {
            return Err(Reject::AlreadyResearched);
        }
        let rank = self.rules.science_rank(science, p.general);
        let early = self.match_rank(player) < rank || s.after.is_some_and(|a| !p.sciences.contains(&a));
        if early || !self.science_open(player, science) {
            return Err(Reject::Locked);
        }
        if p.points == 0 { Err(Reject::NoPoint) } else { Ok(()) }
    }

    pub(crate) fn buy_science(&mut self, player: PlayerId, science: ScienceId) -> Result<(), Reject> {
        self.can_buy(player, science)?;
        self.players[player.0 as usize].points -= 1;
        self.learn(player, science);
        Ok(())
    }

    /// `player` has `science` from now on.
    pub(crate) fn learn(&mut self, player: PlayerId, science: ScienceId) {
        let p = &mut self.players[player.0 as usize];
        let at = p.sciences.partition_point(|&s| s < science);
        p.sciences.insert(at, science);
        // A power it brings can be used from now on; one it improves keeps its time.
        for (slot, power) in self.powers_of(player).into_iter().enumerate() {
            let ready = &mut self.players[player.0 as usize].power_ready[slot];
            if let Some(power) = power.filter(|p| p.science.is_some() && ready.is_none()) {
                *ready = Some(self.tick + power.first_ticks);
            }
        }
        self.events.push(Event::Learnt { player, science });
    }

    /// Units `player` trains as veterans (`Science::trains`).
    pub(crate) fn trained(&self, player: PlayerId, def: DefId) -> bool {
        self.player(player).sciences.iter().any(|&s| self.rules.names(self.rules.science(s).trains, def))
    }

    /// `by` destroyed `victim`'s finished `def`, of veterancy `rank`: its worth is their skill,
    /// which brings ranks and points, and their bounty is paid.
    ///
    /// src: Zero Hour's `Player::addSkillPointsForKill` (an object's `ExperienceValue` stands in
    /// for a missing `SkillPointValue`) and `Player::doBountyForKill`.
    pub(crate) fn reward(&mut self, by: PlayerId, victim: PlayerId, def: DefId, rank: u8, at: Vec2) {
        let Some(&(most, _)) = self.rules.ranks.last() else { return };
        if self.allied(by, victim) {
            return;
        }
        let before = self.match_rank(by);
        let percent = self.player(by).sciences.iter().map(|&s| self.rules.science(s).bounty).max().unwrap_or(0);
        let bounty = (self.cost_of(def).credits * percent + 99) / 100;
        let worth = self.rules.def(def).experience[rank as usize];
        let p = &mut self.players[by.0 as usize];
        p.skill = p.skill.saturating_add(worth).min(most);
        p.credits += bounty;
        self.stats[by.0 as usize].earned += bounty;
        if bounty > 0 {
            self.events.push(Event::Bounty { player: by, credits: bounty, at });
        }
        for rank in before..self.match_rank(by) {
            self.players[by.0 as usize].points += self.rules.ranks[rank as usize].1;
            self.events.push(Event::Ranked { player: by, rank: rank + 1 });
        }
    }

    /// `player`'s first finished building that `power` requires, and where it stands; of several
    /// superweapons, the one that is ready first.
    pub(crate) fn power_site(&self, player: PlayerId, power: &Power) -> Option<(EntityId, Vec2)> {
        let def = power.requires?;
        self.entities
            .iter()
            .filter(|e| e.owner == Some(player) && self.rules.kind(e.def) == def && e.hp > 0 && e.is_complete())
            .min_by_key(|e| (e.launch_at.unwrap_or(0), e.id))
            .map(|e| (e.id, e.pos))
    }

    /// Whether `player`'s power in `slot` is at work and would take a new aim: using it again
    /// sends the beam, or turns the gunship's guns, to another spot.
    pub fn redirects(&self, player: PlayerId, slot: u8) -> bool {
        self.beams.iter().any(|b| (b.owner, b.slot) == (player, slot))
            || self
                .entities
                .iter()
                .any(|e| e.owner == Some(player) && matches!(e.order, Order::Orbit { slot: s, .. } if s == slot))
    }

    /// Whether `player`'s power in `slot` is at work and takes a new aim (a beam, a gunship); if
    /// so it has `at` from now on.
    pub(crate) fn redirect(&mut self, player: PlayerId, slot: u8, at: Vec2) -> bool {
        if let Some(b) = self.beams.iter_mut().find(|b| (b.owner, b.slot) == (player, slot)) {
            b.sent = Some(at);
            return true;
        }
        let area = match self.power_in(player, slot).map(|p| p.kind) {
            Some(PowerKind::Gunship { area, .. }) => area,
            _ => return false,
        };
        for id in self.entities.ids() {
            let e = self.entities.get_mut(id).unwrap();
            if let Order::Orbit { at: centre, aim, slot: s, .. } = &mut e.order
                && e.owner == Some(player)
                && *s == slot
            {
                *aim = centre.step_toward(at, area);
                return true;
            }
        }
        false
    }

    /// `player` has used `power` at `at`: they see what becomes of it.
    pub(crate) fn look_at_strike(&mut self, player: PlayerId, power: &Power, at: Vec2) {
        if power.reveal_ticks > 0 {
            let until = self.tick + power.reveal_ticks;
            self.looks.push(crate::outfit::Ping { owner: player, at, radius: REVEALS, until });
        }
    }

    /// What strikes let their players see: around their points, and around a beam's foot while it burns.
    pub(crate) fn strike_sight(&self) -> impl Iterator<Item = (PlayerId, Vec2, Fx)> + '_ {
        let burning = self.beams.iter().filter(|b| self.tick >= b.from);
        let looks = self.looks.iter().map(|l| (l.owner, l.at, l.radius));
        looks.chain(burning.map(|b| (b.owner, b.foot, BEAM_REVEALS)))
    }

    /// Whether `player`'s power in `slot` can be used at `at` (or sent there while it is at work), were it ready.
    pub fn may_aim(&self, player: PlayerId, slot: u8, at: Vec2) -> bool {
        if !self.map.contains(at) {
            return false;
        }
        if self.redirects(player, slot) {
            return true;
        }
        let Some(power) = self.power_in(player, slot) else { return false };
        if !power.blind && !self.vision(player).is_explored(at) {
            return false;
        }
        match power.kind {
            PowerKind::Volley { origin: Origin::Water, .. } => self.torpedo_run(player, at).is_some(),
            // The point has to be open ground (walkable, no water, cliff or bridge deck within a
            // unit's radius); the others stand as near as they can.
            PowerKind::Ambush { def, .. } => {
                let d = self.rules.def(def);
                d.flies() || (self.map.walkable(at) && !self.map.terrain_within(at, d.radius))
            }
            PowerKind::Raise { def, .. } => self.may_build(player, None, def, at, crate::fixed::Angle(0)).is_ok(),
            PowerKind::CashHack { .. } => self.hacked_at(player, at).is_some(),
            _ => true,
        }
    }

    /// Whose supply center a cash hack at `at` would empty.
    fn hacked_at(&self, player: PlayerId, at: Vec2) -> Option<PlayerId> {
        self.entities
            .iter()
            .filter(|e| {
                let d = self.rules.def(e.def);
                d.role() == Some(BuildingRole::SupplyCenter)
                    && self.hostile(player, e.owner)
                    && e.hp > 0
                    && e.pos.distance(at) <= d.radius
                    && self.sees(player, e)
            })
            .min_by_key(|e| (e.pos.distance(at), e.id))?
            .owner
    }

    /// The way a beam from `player`'s power in `slot` would burn if it were aimed at `at` now, from its start to its
    /// end; empty for a power without one.
    pub fn beam_path(&self, player: PlayerId, slot: u8, at: Vec2) -> Vec<Vec2> {
        const STEPS: i64 = 48;
        if let Some(b) = self.beams.iter().find(|b| (b.owner, b.slot) == (player, slot)) {
            return vec![b.foot, at];
        }
        let Some(power) = self.power_in(player, slot) else { return Vec::new() };
        let (PowerKind::Beam { length, sway, .. }, Some((_, from))) = (power.kind, self.power_site(player, &power))
        else {
            return Vec::new();
        };
        let along = heading(from, at);
        (0..=STEPS).map(|k| self.map.clamp(winding(at, along, Fx::from_ratio(k, STEPS), length, sway))).collect()
    }

    /// Uses `power` (one of the kinds this file is for) in `slot` at `at`.
    pub(crate) fn call(&mut self, player: PlayerId, slot: u8, power: &Power, at: Vec2) -> Result<(), Reject> {
        let (tick, source) = (self.tick, ShellSource::Power { player, slot });
        match power.kind {
            PowerKind::Shelling { shells, delay_ticks, every_ticks, speed, spread, blast } => {
                let base = self.power_site(player, power);
                let from = base.map_or(at, |s| s.1);
                // One alone is on its way at once.
                let site = base.map(|b| b.0).filter(|_| shells > 1);
                for k in 0..shells {
                    let spot = self.scatter(at, spread);
                    let fired = tick + delay_ticks + k * every_ticks;
                    let flies = speed > Fx::ZERO;
                    let flight = if flies { (from.distance(spot) / speed).floor_int().max(1) as u32 } else { 0 };
                    self.blasts.push(PendingBlast {
                        shooter: POWER_SOURCE,
                        owner: player,
                        source,
                        at: spot,
                        under: false,
                        lands: fired + flight,
                        blast,
                        on: None,
                        launch: flies.then_some(Lift { tick: fired, from, site }),
                    });
                }
            }
            PowerKind::Volley { .. } => self.call_volley(player, power, at),
            PowerKind::Flyby { def, planes, gap, count, spacing, .. } => {
                let (entry, exit) = self.flight_line(player, at);
                let line = exit - entry;
                let run = (spacing * Fx::from_int(count as i64 - 1)).0 / 2;
                let back = if line.length() < Fx::ONE { Vec2::ZERO } else { line.scale(Fx(run) / line.length()) };
                let side = perpendicular(line, gap);
                for k in 0..planes {
                    // Side by side, centred on the line.
                    let offset = side.scale(Fx::from_ratio(2 * k as i64 - (planes as i64 - 1), 2));
                    self.launch(def, player, entry + offset, at + offset - back, exit + offset, slot);
                }
            }
            PowerKind::Beam { delay_ticks, ticks, radius, length, .. } => {
                let (site, from) = self.power_site(player, power).ok_or(Reject::PowerNotReady)?;
                let along = heading(from, at);
                self.beams.push(Beam {
                    owner: player,
                    slot,
                    site,
                    at,
                    along,
                    from: tick + delay_ticks,
                    until: tick + delay_ticks + ticks,
                    foot: self.map.clamp(at - along.scale(length / Fx::from_int(2))),
                    sent: None,
                    radius,
                });
            }
            PowerKind::Gunship { def, .. } => {
                let (entry, _) = self.flight_line(player, at);
                let id = self.spawn_owned(def, player, entry);
                self.entities.get_mut(id).unwrap().order = Order::Orbit { at, aim: at, slot, until: 0 };
            }
            PowerKind::CashHack { credits } => {
                let victim = Some(self.hacked_at(player, at).ok_or(Reject::InvalidTarget)?);
                self.steal(player, victim, credits);
            }
            PowerKind::Raise { def, delay_ticks, quakes } => {
                self.may_build(player, None, def, at, crate::fixed::Angle(0)).map_err(|_| Reject::InvalidTarget)?;
                let lands = tick + delay_ticks;
                self.drops.push(PendingDrop { owner: player, slot, at, lands, cargo: Cargo::Unit(def), rank: 0 });
                for &(after, blast) in quakes {
                    self.blasts.push(PendingBlast {
                        shooter: POWER_SOURCE,
                        owner: player,
                        source: ShellSource::Blast { def },
                        at,
                        under: false,
                        lands: tick + after,
                        blast,
                        on: None,
                        launch: None,
                    });
                }
            }
            PowerKind::Scramble { radius } => {
                for e in self.entities.iter_mut() {
                    let d = self.rules.def(e.def);
                    let near = e.pos.distance(at) - d.radius <= radius;
                    if e.owner == Some(player) && d.is_unit() && !d.flies() && e.hp > 0 && near {
                        e.scrambled = true;
                    }
                }
            }
            _ => unreachable!("world.rs has this one"),
        }
        Ok(())
    }

    /// A spot drawn at random within `r` of `at`, on the map.
    pub(crate) fn scatter(&mut self, at: Vec2, r: Fx) -> Vec2 {
        if r <= Fx::ZERO {
            return at;
        }
        loop {
            let (x, y) = (self.rng.below(2_001) as i64 - 1_000, self.rng.below(2_001) as i64 - 1_000);
            if x * x + y * y <= 1_000_000 {
                return self.map.clamp(at + Vec2::new(Fx(r.0 * x / 1_000), Fx(r.0 * y / 1_000)));
            }
        }
    }

    /// A plane of `player`'s power in `slot`, over `from` and heading for `exit`, lets go of its
    /// load.
    pub(crate) fn let_go(&mut self, player: PlayerId, slot: u8, from: Vec2, exit: Vec2, kind: PowerKind) {
        let PowerKind::Flyby { count, every_ticks, spacing, fall_ticks, cargo, .. } = kind else { return };
        let line = exit - from;
        let step = if line.length() < Fx::ONE { Vec2::ZERO } else { line.scale(spacing / line.length()) };
        for k in 0..count {
            let at = self.map.clamp(from + step.scale(Fx::from_int(k as i64)));
            let lands = self.tick + 1 + k * every_ticks + fall_ticks;
            match cargo {
                Cargo::Bomb(blast) => self.blasts.push(PendingBlast {
                    shooter: POWER_SOURCE,
                    owner: player,
                    source: ShellSource::Power { player, slot },
                    at,
                    under: false,
                    lands,
                    blast,
                    on: None,
                    launch: None,
                }),
                Cargo::Field(field) => {
                    self.fields.push(PendingField { owner: player, slot, at, lands: lands + field.delay_ticks, field });
                }
                _ => self.drops.push(PendingDrop { owner: player, slot, at, lands, cargo, rank: 0 }),
            }
        }
    }

    /// What comes down this tick: men step out on the nearest open ground, a building stands if
    /// nothing has taken its place meanwhile, mines are strewn.
    pub(crate) fn land_drops(&mut self) {
        let tick = self.tick;
        let (due, later): (Vec<_>, Vec<_>) =
            core::mem::take(&mut self.drops).into_iter().partition(|d| d.lands <= tick);
        self.drops = later;
        for d in due {
            if self.players[d.owner.0 as usize].defeated {
                continue;
            }
            match d.cargo {
                Cargo::Supplies(credits) => {
                    let Some(depot) = self.supplied(d.owner, d.at) else { continue };
                    self.players[d.owner.0 as usize].credits += credits;
                    self.stats[d.owner.0 as usize].earned += credits;
                    self.events.push(Event::Delivered { player: d.owner, depot, credits });
                }
                Cargo::Unit(def) if self.rules.def(def).is_building() => {
                    if self.check_placement(def, d.at, crate::fixed::Angle(0)).is_ok() {
                        let id = self.spawn_owned(def, d.owner, d.at);
                        self.level_ground(id);
                        let def = self.entities.get(id).unwrap().def;
                        self.stats[d.owner.0 as usize].buildings_built += 1;
                        self.events.push(Event::Completed { player: d.owner, def, at: d.at });
                    }
                }
                Cargo::Unit(def) => {
                    let at = self.nav.free_point(d.at);
                    let id = self.spawn_owned(def, d.owner, at);
                    let def = self.entities.get(id).unwrap().def;
                    if d.slot == crate::bail::BAILED {
                        self.events.push(Event::GotOut { unit: id });
                        self.promote(id, d.rank);
                        continue;
                    }
                    self.stats[d.owner.0 as usize].units_built += 1;
                    self.drill(id, d.owner);
                    // As it comes out of a factory.
                    if d.slot == crate::outfit::FLOWN_IN {
                        self.man(id, d.owner);
                    }
                    self.events.push(Event::Produced { player: d.owner, def, at });
                }
                Cargo::Mines { count, spread, trip, blast } => {
                    let source = ShellSource::Power { player: d.owner, slot: d.slot };
                    self.strew(d.owner, source, d.at, count, spread, trip, blast);
                }
                Cargo::Bomb(_) | Cargo::Field(_) => unreachable!("have lists of their own"),
            }
        }
    }

    /// What a building has yet to fire of a volley waits while it doesn't work, as a Scud Storm's rockets do in
    /// Zero Hour: the building fires them itself, one by one.
    pub(crate) fn hold_volleys(&mut self) {
        let (tick, entities, rules) = (self.tick, &self.entities, self.rules);
        let held =
            |site: Option<EntityId>| site.and_then(|s| entities.get(s)).is_some_and(|e| e.hp > 0 && !e.works(rules));
        for l in self.launches.iter_mut().filter(|l| held(l.site)) {
            l.at_tick += 1;
        }
        for b in self.blasts.iter_mut() {
            if let Some(l) = b.launch.as_mut().filter(|l| l.tick >= tick && held(l.site)) {
                l.tick += 1;
                b.lands += 1;
            }
        }
    }

    /// Beams move and burn, until their time is up or what sends them is gone or doesn't work.
    pub(crate) fn update_beams(&mut self) {
        let tick = self.tick;
        for mut b in core::mem::take(&mut self.beams) {
            let kind = self.power_in(b.owner, b.slot).map(|p| p.kind);
            let Some(PowerKind::Beam { pulses, damage, kind, length, sway, speed, .. }) = kind else { continue };
            if tick >= b.until
                || self.entities.get(b.site).is_none_or(|e| {
                    e.hp <= 0 || e.selling.is_some() || !e.works(self.rules) || e.owner != Some(b.owner)
                })
            {
                continue;
            }
            if tick >= b.from {
                let (gone, whole) = (tick - b.from, b.until - b.from);
                b.foot = match b.sent {
                    Some(to) => b.foot.step_toward(to, speed),
                    None => {
                        let part = Fx::from_ratio(gone as i64, whole as i64);
                        self.map.clamp(winding(b.at, b.along, part, length, sway))
                    }
                };
                // Its pulses, spread evenly over the ticks.
                let pulse = |t: u32| t * pulses / whole;
                if pulse(gone + 1) > pulse(gone) {
                    self.burn(b, damage, kind);
                }
            }
            self.beams.push(b);
        }
    }

    fn burn(&mut self, b: Beam, damage: i32, kind: DamageKind) {
        for e in self.entities.iter() {
            let d = self.rules.def(e.def);
            let near = self.hurts(e) && e.inside.is_none() && !self.aloft(e);
            if near && e.pos.distance(b.foot) - d.radius <= b.radius {
                let damage = crate::defs::resisted(damage, kind, self.resists_of(e));
                if damage > 0 {
                    self.shots.push(Shot::spread(kind, POWER_SOURCE, b.owner, e.id, damage));
                }
            }
        }
    }

    /// One tick of a gunship: to its circle, round it for its time while its guns fire, and away.
    pub(crate) fn circle(&mut self, id: EntityId, at: Vec2, aim: Vec2, slot: u8, until: u32) {
        let e = self.entities.get(id).unwrap();
        let (pos, owner, transit) = (e.pos, e.owner.unwrap(), self.rules.def(e.def).speed());
        let Some(PowerKind::Gunship { ticks, area, orbit, speed, .. }) = self.power_in(owner, slot).map(|p| p.kind)
        else {
            return;
        };
        if until == 0 {
            let next = pos.step_toward(at, transit);
            let until = if next.distance(at) <= orbit { self.tick + ticks } else { 0 };
            let e = self.entities.get_mut(id).unwrap();
            (e.pos, e.order) = (next, Order::Orbit { at, aim, slot, until });
            return;
        }
        let out = pos - at;
        let r = out.length().max(Fx::ONE);
        if self.tick >= until {
            let far = (self.map.width + self.map.height) * Fx::from_int(2);
            let exit = edge_point(&self.map, pos, out.scale(Fx::ONE / r), far);
            self.entities.get_mut(id).unwrap().order = Order::Sortie { aim: pos, exit, slot, dropped: true };
            return;
        }
        // Along the circle, then back onto it.
        let ahead = out + perpendicular(out, speed);
        let next = self.map.clamp(at + ahead.scale(orbit / ahead.length().max(Fx::ONE)));
        self.entities.get_mut(id).unwrap().pos = next;
        self.fire_guns(id, owner, at, aim, area);
    }

    fn fire_guns(&mut self, id: EntityId, owner: PlayerId, at: Vec2, aim: Vec2, area: Fx) {
        let e = self.entities.get(id).unwrap();
        let (d, def, pos, tick) = (self.rules.def(e.def), e.def, e.pos, self.tick);
        for w in d.weapon().into_iter().chain(d.second) {
            let w = self.unit_weapon(e, w);
            if !tick.is_multiple_of(w.cooldown_ticks.max(1)) {
                continue;
            }
            let target = self
                .entities
                .iter()
                .filter(|t| {
                    let td = self.rules.def(t.def);
                    self.hostile(owner, t.owner)
                        && t.hp > 0
                        && t.inside.is_none()
                        && !self.aloft(t)
                        && w.harms(td)
                        && t.pos.distance(at) - td.radius <= area
                        && self.sees(owner, t)
                })
                .min_by_key(|t| (t.pos.distance(aim), t.id));
            let Some(t) = target else { continue };
            let (target, tpos) = (t.id, t.pos);
            let Some(shell) = w.shell else {
                self.shots.push(Shot::of(w.kind, id, owner, target, w.damage_on(self.resists_of(t), false)));
                continue;
            };
            let lands = tick + w.shell_ticks(shell, pos.distance(tpos));
            let source = ShellSource::Gun { def, deployed: false };
            self.shells.push(ShellInFlight {
                shooter: id,
                owner,
                from: pos,
                at: tpos,
                under: false,
                fired: tick,
                lands,
                damage: w.damage,
                radius: shell.radius,
                kind: w.kind,
                outer: w.outer,
                spares: w.spares,
                shock: w.shock,
                residue: shell.residue,
                neutron: w.neutron,
                storm: w.storm,
                empties: w.empties,
                missile: w.is_missile(),
                source,
            });
            self.events.push(Event::Fired { shooter: id, from: pos, at: tpos, lands, source });
        }
    }

    /// What an electromagnetic pulse (`Field::emp`) does to `id`, whosever it is.
    pub(crate) fn pulse(&mut self, id: EntityId, owner: PlayerId, ticks: u32) {
        let tick = self.tick;
        let e = self.entities.get(id).unwrap();
        let d = self.rules.def(e.def);
        if self.aloft(e) {
            // Not enough to push it past what an `i32` holds once scaled.
            let all = self.max_hp(e).max(e.hp).saturating_mul(2);
            self.shots.push(Shot::spread(DamageKind::Bomb, POWER_SOURCE, owner, id, all));
        } else if d.is_building() || d.armour != crate::defs::Armour::Infantry {
            let stun = crate::defs::StatusEffect { kind: StatusKind::Stun, percent: 0, ticks };
            self.entities.get_mut(id).unwrap().add_status(stun, tick);
        }
    }

    /// What `id` does, or what is done to it, gives it away for a while, if it is a stealth unit.
    ///
    /// src: Zero Hour's `StealthUpdate::update`, which starts `StealthDelay` over as long as it may not hide.
    pub(crate) fn reveal(&mut self, id: EntityId) {
        let Some(e) = self.entities.get(id).filter(|e| self.stealthy(e)) else { return };
        let until = self.tick + self.rules.def(e.def).hides_after;
        self.entities.get_mut(id).unwrap().revealed_until = Some(until);
    }

    /// Whether `e` is a stealth unit, by nature or for good by a power (`PowerKind::Scramble`).
    pub(crate) fn stealthy(&self, e: &Entity) -> bool {
        e.scrambled || self.rules.def(e.def).stealth
    }
}

/// The way from `from` to `at`, one long.
fn heading(from: Vec2, at: Vec2) -> Vec2 {
    let line = at - from;
    if line.length() < Fx::ONE { Vec2::from_int(1, 0) } else { line.scale(Fx::ONE / line.length()) }
}

/// Where a beam is `part` of the way (0 to 1) along its S through `at`.
fn winding(at: Vec2, along: Vec2, part: Fx, length: Fx, sway: Fx) -> Vec2 {
    at + along.scale(length * (part - Fx::from_ratio(1, 2))) + perpendicular(along, sway * wave(part))
}

/// One turn of a sine over `t` from 0 to 1, starting downwards. Exact in fixed point, by
/// Bhaskara's approximation (never more than 0.2% of the amplitude off).
fn wave(t: Fx) -> Fx {
    let half = Fx::from_ratio(1, 2);
    let (u, sign) = if t < half { (t * Fx::from_int(2), -Fx::ONE) } else { ((t - half) * Fx::from_int(2), Fx::ONE) };
    let hump = u * (Fx::ONE - u) * Fx::from_int(4);
    sign * (hump * Fx::from_int(4) / (Fx::from_int(5) - hump))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wave_goes_down_then_up() {
        let at = |n, d| wave(Fx::from_ratio(n, d)).to_f32();
        for (n, d, want) in [(0, 1, 0.0), (1, 4, -1.0), (1, 2, 0.0), (3, 4, 1.0), (1, 1, 0.0), (1, 12, -0.5)] {
            assert!((at(n, d) - want).abs() < 0.003, "{n}/{d}: {}", at(n, d));
        }
    }
}
