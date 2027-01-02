//! What generals' points buy (`Science`) and the powers Zero Hour's rules bring: planes that drop
//! things, a beam, a gunship, shells drawn over an area (`PowerKind`). The older rules' powers are
//! in `world.rs`, whose `use_power` calls in here for these.

use crate::command::Reject;
use crate::defs::{
    BuildingRole, Cargo, DamageKind, DefId, Flyby, Gunship, Origin, Power, PowerKind, Residue, ScienceId, StatusKind,
};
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

/// `Order::Sortie`: it has let go of all it carried.
pub const DROPPED: u32 = u32::MAX;

/// A beam sent to another point again within this moves twice as fast; src: Zero Hour's
/// `DoubleClickToFastDriveDelay` and `ManualFastDrivingSpeed`.
const AGAIN: u32 = crate::world::TICKS_PER_SECOND / 2;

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
    /// When that was, and whether it was the second time in a moment (`AGAIN`).
    pub sent_at: u32,
    pub fast: bool,
    pub radius: Fx,
    /// Ticks it takes to grow to its radius, and to fade.
    pub swell: u32,
}

impl Beam {
    /// How wide it burns at `tick`.
    ///
    /// src: Zero Hour's `ParticleUplinkCannonUpdate`, whose laser widens over `WidthGrowTime` and decays over as long.
    pub fn width(&self, tick: u32) -> Fx {
        let since = tick.saturating_sub(self.from);
        let share = since.min(self.until.saturating_sub(tick)).min(self.swell);
        if self.swell == 0 { self.radius } else { Fx(self.radius.0 * share as i64 / self.swell as i64) }
    }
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
            || self.entities.iter().any(|e| e.owner == Some(player) && self.aims(e) == Some(slot))
    }

    /// The power slot whose gunship `e` is, while it can be aimed.
    pub fn aims(&self, e: &Entity) -> Option<u8> {
        match e.order {
            Order::Orbit { slot, .. } if e.hp > 0 => Some(slot),
            _ => None,
        }
    }

    /// Whether `player`'s power in `slot` is at work and takes a new aim (a beam, a gunship); if
    /// so it has `at` from now on.
    pub(crate) fn redirect(&mut self, player: PlayerId, slot: u8, at: Vec2) -> bool {
        if let Some(b) = self.beams.iter_mut().find(|b| (b.owner, b.slot) == (player, slot)) {
            b.fast = b.sent.is_some() && self.tick < b.sent_at + AGAIN;
            (b.sent, b.sent_at) = (Some(at), self.tick);
            return true;
        }
        let Some(PowerKind::Gunship(g)) = self.power_in(player, slot).map(|p| p.kind) else { return false };
        for e in self.entities.iter_mut().filter(|e| e.owner == Some(player) && e.hp > 0) {
            if let Order::Orbit { at: centre, aim, slot: s, .. } = &mut e.order
                && *s == slot
            {
                *aim = centre.step_toward(at, g.area - g.reticle);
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
                        lands: fired + flight,
                        blast,
                        on: None,
                        launch: flies.then_some(Lift { tick: fired, from, site }),
                        missile: false,
                        falls: None,
                    });
                }
            }
            PowerKind::Volley { .. } => self.call_volley(player, power, at),
            PowerKind::Flyby(f) => {
                // src: Zero Hour's `CREATE_AT_EDGE_NEAR_SOURCE`.
                let home = self.power_site(player, power).map(|s| s.1).or(self.start(player)).unwrap_or(at);
                let entry = self.nearest_edge(home);
                let along = heading(entry, at);
                let (side, far) = (perpendicular(along, f.gap), (self.map.width + self.map.height) * Fx::from_int(2));
                let speed = self.rules.def(f.def).speed().max(Fx::from_ratio(1, 64));
                for k in 0..f.planes as i64 {
                    // A wedge: one to this side, one to that, each pair further back.
                    let (rank, left) = ((k + 1) / 2, k % 2 == 0);
                    let aside = side.scale(Fx::from_int(if left { -rank } else { rank }));
                    let behind = f.gap * Fx::from_int(rank);
                    let off = (aside - along.scale(behind)).scale(Fx::from_ratio(f.converge as i64, 100));
                    let (from, aim) = (self.map.clamp(entry + aside), self.map.clamp(at + off));
                    let exit = edge_point(&self.map, aim, heading(from, aim), far);
                    let order = Order::Sortie { aim, exit, slot, dropped: 0, next: 0 };
                    let comes = f.delay_ticks + (behind / speed).floor_int() as u32;
                    self.bring_in(f.def, player, from, comes, order);
                }
            }
            PowerKind::Beam { delay_ticks, ticks, radius, length, swell, .. } => {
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
                    sent_at: 0,
                    fast: false,
                    radius,
                    swell,
                });
            }
            PowerKind::Gunship(g) => {
                // src: Zero Hour's `CREATE_AT_EDGE_FARTHEST_FROM_TARGET`.
                let (w, h) = (self.map.width, self.map.height);
                let corners = [(Fx::ZERO, Fx::ZERO), (w, Fx::ZERO), (Fx::ZERO, h), (w, h)];
                let from = corners.map(|(x, y)| Vec2::new(x, y)).into_iter().max_by_key(|c| c.distance(at)).unwrap();
                let order = Order::Orbit { at, aim: at, slot, until: 0, prey: None, spot: at, steady: 0 };
                self.bring_in(g.def, player, from, g.delay_ticks, order);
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
                        lands: tick + after,
                        blast,
                        on: None,
                        launch: None,
                        missile: false,
                        falls: None,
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

    /// A called plane on its way: it is over the edge of the map at `from` in so many ticks and does as
    /// `order` says. Until then it is out of everybody's reach.
    fn bring_in(&mut self, def: DefId, player: PlayerId, from: Vec2, ticks: u32, order: Order) {
        let id = self.spawn_owned(def, player, from);
        let tick = self.tick;
        let e = self.entities.get_mut(id).unwrap();
        (e.order, e.busy_until) = (order, tick + ticks);
    }

    /// Whether the called plane `e` isn't over the map yet; for how many ticks.
    pub fn outside(&self, e: &Entity) -> Option<u32> {
        let called = matches!(e.order, Order::Sortie { .. } | Order::Orbit { .. });
        Some(e.busy_until.saturating_sub(self.tick)).filter(|&t| called && t > 0)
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

    /// A plane's pass (`Order::Sortie`): straight at full speed over its aim, letting go of its load on the
    /// way, then on to the exit, where it leaves the map without counting as lost.
    pub(crate) fn fly_sortie(&mut self, id: EntityId) {
        let e = self.entities.get(id).unwrap();
        let Order::Sortie { aim, exit, slot, mut dropped, mut next } = e.order else { return };
        let (pos, owner, def, speed) = (e.pos, e.owner.unwrap(), e.def, self.speed_of(e));
        // Once past its aim it is nearer the exit than that.
        let over = pos == aim || pos.distance(exit) < aim.distance(exit);
        let now = pos.step_toward(if over { exit } else { aim }, speed);
        let e = self.entities.get_mut(id).unwrap();
        e.pos = now;
        if over && now == exit {
            // Gone home: removed now, so nothing counts it as a loss.
            self.entities.despawn(id);
            return;
        }
        if dropped == DROPPED {
            return;
        }
        if let Some(PowerKind::Flyby(f)) = self.power_in(owner, slot).map(|p| p.kind) {
            let left = if over { Fx::ZERO } else { now.distance(aim) };
            if let Some(s) = f.strafe.filter(|s| !over && left <= s.from && left > s.to)
                && self.tick.is_multiple_of(s.every_ticks.max(1))
            {
                let on = s.reach * ((s.from - left) / (s.from - s.to));
                let at = self.map.clamp(aim + heading(now, aim).scale(on));
                self.burst(id, owner, Some(def), at, s.blast.burst(), [None, None]);
                self.events.push(Event::Raked { shooter: id, from: now, at });
            }
            if over || dropped > 0 || left <= f.release {
                let full = |e: &Entity| {
                    let to_come = matches!(e.order, Order::Sortie { slot: s, dropped: 0, .. } if s == slot);
                    to_come && e.id != id && e.owner == Some(owner)
                };
                if dropped == 0 && f.fewer > 0 && !self.entities.iter().any(full) {
                    dropped = f.fewer;
                }
                if self.tick >= next {
                    let along = if aim.distance(exit) > Fx::ONE { heading(aim, exit) } else { heading(now, exit) };
                    for k in dropped..(dropped + f.together).min(f.count) {
                        self.let_go(owner, slot, f, k, now, aim, along);
                    }
                    (dropped, next) = (dropped + f.together, self.tick + f.every_ticks);
                }
                if dropped >= f.count {
                    dropped = DROPPED;
                }
            }
        } else if now == aim {
            match slot {
                crate::outfit::SUPPLIES => self.drop_supplies(owner, aim),
                crate::outfit::FLOWN_IN => self.drop_in(owner, aim, exit),
                _ => {}
            }
            dropped = DROPPED;
        }
        self.entities.get_mut(id).unwrap().order = Order::Sortie { aim, exit, slot, dropped, next };
    }

    /// A plane of `player`'s power in `slot`, at `from` and bound `along` over `aim`, lets go of piece `k`.
    #[allow(clippy::too_many_arguments)]
    fn let_go(&mut self, player: PlayerId, slot: u8, f: Flyby, k: u32, from: Vec2, aim: Vec2, along: Vec2) {
        let on = f.spacing * Fx::from_ratio(2 * k as i64 - (f.count as i64 - 1), 2);
        let mut off = |r: Fx| if r > Fx::ZERO { Fx(r.0 * (self.rng.below(2_001) as i64 - 1_000) / 1_000) } else { r };
        let (on, aside) = (on + off(f.strays[0]), off(f.strays[1]));
        let at = self.map.clamp(aim + along.scale(on) + perpendicular(along, aside));
        let tick = self.tick;
        let lands = tick + f.flies.map_or(f.fall_ticks, |m| m.ticks(from.distance(at)));
        match f.cargo {
            Cargo::Bomb(blast) => self.blasts.push(PendingBlast {
                shooter: POWER_SOURCE,
                owner: player,
                source: ShellSource::Power { player, slot },
                at,
                lands,
                blast,
                on: None,
                launch: f.flies.map(|_| Lift { tick, from, site: None }),
                missile: f.flies.is_some(),
                falls: f.flies.is_none().then_some((tick, from)),
            }),
            Cargo::Field(field) => {
                self.fields.push(PendingField { owner: player, slot, at, lands: lands + field.delay_ticks, field });
            }
            cargo => self.drops.push(PendingDrop { owner: player, slot, at, lands, cargo, rank: 0 }),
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
            let Some(PowerKind::Beam { ticks: whole, pulses, damage, kind, length, sway, speed, leaves, .. }) = kind
            else {
                continue;
            };
            let site = self.entities.get(b.site);
            let site = site.filter(|e| e.hp > 0 && e.selling.is_none() && e.owner == Some(b.owner));
            let Some(site) = site.filter(|_| tick < b.until) else { continue };
            // Without power it fades.
            if !site.works(self.rules) {
                b.until = b.until.min(tick.max(b.from) + b.swell);
            }
            if tick >= b.from && tick < b.until {
                let gone = tick - b.from;
                b.foot = match b.sent {
                    Some(to) => b.foot.step_toward(to, if b.fast { speed * Fx::from_int(2) } else { speed }),
                    None => {
                        let part = Fx::from_ratio(gone as i64, whole as i64);
                        self.map.clamp(winding(b.at, b.along, part, length, sway))
                    }
                };
                // Its pulses, spread evenly over the ticks.
                let pulse = |t: u32| t * pulses / whole;
                if pulse(gone + 1) > pulse(gone) {
                    self.burn(b, damage, kind, leaves);
                }
            }
            self.beams.push(b);
        }
    }

    fn burn(&mut self, b: Beam, damage: i32, kind: DamageKind, leaves: Option<Residue>) {
        let reach = b.width(self.tick);
        self.leave(b.owner, b.foot, leaves, None);
        for e in self.entities.iter() {
            if !self.hurts(e) || !e.about() {
                continue;
            }
            // By the middle of each, a man at a building's weapon like everybody else.
            let size = self.rules.def(e.def).crew.map_or(Fx::ZERO, |c| c.size);
            let men = |gap| (gap + size <= reach).then_some(damage);
            self.shots.extend(self.at_men(e, b.foot, men, Shot::spread(kind, POWER_SOURCE, b.owner, e.id, 0)));
            if e.pos.distance(b.foot) <= reach {
                let damage = crate::defs::resisted(damage, kind, self.resists_of(e));
                if damage > 0 {
                    self.shots.push(Shot::spread(kind, POWER_SOURCE, b.owner, e.id, damage));
                }
            }
        }
    }

    /// One tick of a gunship: to its circle, round it for its time while its guns fire, and away.
    ///
    /// src: Zero Hour's `SpectreGunshipUpdate::update`.
    pub(crate) fn circle(&mut self, id: EntityId) {
        let e = self.entities.get(id).unwrap();
        let Order::Orbit { at, aim, slot, until, .. } = e.order else { return };
        let (pos, owner, transit) = (e.pos, e.owner.unwrap(), self.speed_of(e));
        let pace = self.battered(e);
        let Some(PowerKind::Gunship(g)) = self.power_in(owner, slot).map(|p| p.kind) else { return };
        if until == 0 {
            let next = pos.step_toward(at, transit);
            let e = self.entities.get_mut(id).unwrap();
            e.pos = next;
            if let Order::Orbit { until, .. } = &mut e.order
                && next.distance(at) <= g.orbit
            {
                *until = self.tick + g.ticks;
            }
            return;
        }
        let out = pos - at;
        if self.tick >= until {
            // Straight on, off the map.
            let ahead = perpendicular(out, Fx::ONE);
            let far = (self.map.width + self.map.height) * Fx::from_int(2);
            let exit = edge_point(&self.map, pos, ahead, far);
            self.entities.get_mut(id).unwrap().order =
                Order::Sortie { aim: pos, exit, slot, dropped: DROPPED, next: 0 };
            return;
        }
        // Along the circle, then back onto it.
        let ahead = out + perpendicular(out, if pace { g.damaged } else { g.speed });
        let next = self.map.clamp(at + ahead.scale(g.orbit / ahead.length().max(Fx::ONE)));
        self.entities.get_mut(id).unwrap().pos = next;
        self.fire_guns(id, owner, g, at, aim);
    }

    /// The gunship's guns: the gatling gun without a break, the howitzer once that has been on one spot for
    /// long enough. What they go for is looked at again as often as the howitzer fires.
    fn fire_guns(&mut self, id: EntityId, owner: PlayerId, g: Gunship, at: Vec2, aim: Vec2) {
        let e = self.entities.get(id).unwrap();
        let (def, pos, tick) = (e.def, e.pos, self.tick);
        let Order::Orbit { mut prey, mut spot, mut steady, .. } = e.order else { return };
        let (d, human) = (self.rules.def(def), self.is_human(owner));
        let (Some(gatling), Some(howitzer)) = (d.weapon().map(|w| self.unit_weapon(e, w)), d.second) else { return };
        let howitzer = self.unit_weapon(e, howitzer);
        if tick.is_multiple_of(howitzer.cooldown_ticks.max(1)) {
            // Not what it has nearly under it.
            let clear = g.orbit * Fx::from_ratio(3, 4);
            let near = |to: Vec2, within: Fx| {
                self.entities
                    .iter()
                    .filter(|t| {
                        let td = self.rules.def(t.def);
                        self.hostile(owner, t.owner)
                            && t.hp > 0
                            && t.about()
                            && !self.aloft(t)
                            && gatling.harms(td)
                            && t.pos.distance(to) - td.radius <= within
                            && t.pos.distance(pos) > clear
                            && self.sees(owner, t)
                    })
                    .min_by_key(|t| (t.pos.distance(to) - self.rules.def(t.def).radius, t.id))
                    .map(|t| t.id)
            };
            // A person has to aim it; only the computer's looks round for itself.
            prey = near(aim, g.reticle);
            if prey.is_none() && !human {
                prey = near(at, g.area);
            }
            if steady > g.lag
                && let Some(shell) = howitzer.shell
            {
                let mut off = || Fx(g.strays.0 * (self.rng.below(2_001) as i64 - 1_000) / 1_000);
                let to = self.map.clamp(spot + Vec2::new(off(), off()));
                let lands = tick + howitzer.shell_ticks(shell, pos.distance(to));
                let source = ShellSource::Gun { def, deployed: false };
                self.shells.push(ShellInFlight {
                    shooter: id,
                    owner,
                    from: pos,
                    at: to,
                    fired: tick,
                    lands,
                    damage: howitzer.damage,
                    radius: shell.radius,
                    kind: howitzer.kind,
                    outer: howitzer.outer,
                    spares: howitzer.spares,
                    shock: howitzer.shock,
                    residue: shell.residue,
                    neutron: howitzer.neutron,
                    storm: howitzer.storm,
                    empties: howitzer.empties,
                    missile: howitzer.is_missile(),
                    source,
                });
                self.events.push(Event::Fired { shooter: id, from: pos, at: to, lands, source });
            }
        }
        let on = prey.and_then(|t| self.entities.get(t)).filter(|t| t.hp > 0 && t.about());
        // Between two looks it has nothing to fire at once its prey is dead.
        if prey.is_none() || on.is_some() {
            if let Some(t) = on
                && tick.is_multiple_of(gatling.cooldown_ticks.max(1))
            {
                let damage = gatling.damage_on(self.resists_of(t), false);
                self.shots.push(Shot::of(gatling.kind, id, owner, t.id, damage));
            }
            // The computer's own find is where it goes, a person's aim stays where it was put.
            let found = |t: &&Entity| !human && t.pos.distance(aim) - self.rules.def(t.def).radius > g.reticle;
            let to = on.filter(found).map_or(aim, |t| t.pos);
            if on.is_none() && tick.is_multiple_of(2) {
                self.events.push(Event::Raked { shooter: id, from: pos, at: spot });
            }
            steady = if spot.distance(to) < g.stride { steady + 1 } else { 0 };
            spot = spot.step_toward(to, g.stride);
        }
        if let Order::Orbit { prey: p, spot: s, steady: n, .. } = &mut self.entities.get_mut(id).unwrap().order {
            (*p, *s, *n) = (prey, spot, steady);
        }
    }

    /// What an electromagnetic pulse (`Field::emp`) does to `id`, whosever it is.
    pub(crate) fn pulse(&mut self, id: EntityId, owner: PlayerId, ticks: u32) {
        let tick = self.tick;
        let e = self.entities.get(id).unwrap();
        let d = self.rules.def(e.def);
        // What is called in is hardened; src: Zero Hour's `EMP_HARDENED`.
        if matches!(e.order, Order::Sortie { .. } | Order::Orbit { .. }) {
            return;
        }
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
