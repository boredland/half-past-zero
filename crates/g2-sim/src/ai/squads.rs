//! How a skirmish `Normal` and `Hard` attack: by the clock, as Zero Hour's scripts have them do.
//!
//! They train squads (`Rules::waves_of`), each for a task. Those that attack leave at a signal, go one
//! of the ways the map's author laid to the enemy (`MapDef::ways`) and then for whatever of the enemy's is
//! nearest, seen or not, until they are dead; only then is the squad trained again. They never weigh
//! their chances and never turn back. Beside them stand a few units picked against what the enemy has,
//! who leave with the next squad. `Hard` is given money as time goes by, and both for a new supply center.
//!
//! A mission's opponents don't play so (`Ai::command_army`).

use super::base::{Look, is_supply};
use super::{Ai, THINK_INTERVAL, base, near_base, other_starts, roles, stand_off, strength};
use crate::command::CommandKind;
use crate::defs::{BuildingRole, DefId, Squad, Task, Timing, Waves};
use crate::entity::{Entity, EntityId, Order, PlayerId};
use crate::fixed::{Fx, Vec2};
use crate::map::{AiLevel, Side};
use crate::world::{TICKS_PER_SECOND, World};

/// How many units it keeps beside its squads: about what one of Zero Hour's teams against one kind
/// of enemy comes to.
pub(super) const SPARE: usize = 8;
/// How long the first of a squad to get somewhere wait for the rest.
const GATHER: u32 = 10 * TICKS_PER_SECOND;
/// How close to an enemy a carrier lets its men out.
const UNLOAD: Fx = Fx::from_int(45);

/// A squad there is, or that is being trained.
#[derive(Clone, Debug)]
pub(super) struct Band {
    /// Which of `Waves::squads`.
    squad: u16,
    units: Vec<EntityId>,
    stage: Stage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// Being trained; since when there are enough of them to go.
    Forming(Option<u32>),
    /// Complete, and at home.
    Ready,
    /// On its way to this point of its way, or past the last; since when somebody waits there.
    Away(u16, Option<u32>),
}

/// What a skirmish `Normal` or `Hard` keeps in mind of its waves.
#[derive(Clone, Debug, Default)]
pub(super) struct Campaign {
    bands: Vec<Band>,
    /// Whether an enemy has had a technology building, and a superweapon.
    tech: bool,
    weapon: bool,
    /// How many of its gifts it has had, and of a building's money.
    gifts: u8,
    paid: Vec<(DefId, u8)>,
    /// Money it is to be given this second.
    pub(super) grant: i64,
    /// Where it is about to build another supply center, and when it may look for the next place.
    pub(super) site: Option<Vec2>,
    next_site: u32,
}

impl Campaign {
    pub(super) fn hash_into(&self, put: &mut impl FnMut(u64)) {
        let id = |e: EntityId| (e.index as u64) << 32 | e.generation as u64;
        for b in &self.bands {
            put(match b.stage {
                Stage::Forming(at) => at.map_or(0, |t| t as u64 + 1),
                Stage::Ready => 1 << 40,
                Stage::Away(leg, at) => (2 << 40) | (leg as u64) << 48 | at.map_or(0, |t| t as u64 + 1),
            });
            put(b.squad as u64);
            b.units.iter().for_each(|&e| put(id(e)));
        }
        put(self.tech as u64 | (self.weapon as u64) << 1 | (self.gifts as u64) << 8 | (self.next_site as u64) << 16);
        for &(d, n) in &self.paid {
            put((d.0 as u64) << 8 | n as u64);
        }
        if let Some(p) = self.site {
            put(p.x.0 as u64);
            put(p.y.0 as u64);
        }
    }

    fn holds(&self, e: EntityId) -> bool {
        self.bands.iter().any(|b| b.units.contains(&e))
    }

    /// Whether it is out with a squad.
    pub(super) fn away(&self, e: EntityId) -> bool {
        self.bands.iter().any(|b| matches!(b.stage, Stage::Away(..)) && b.units.contains(&e))
    }
}

/// A clock's time for the waves, and which one is on.
struct Now {
    clock: u32,
    wave: Option<u8>,
}

impl Ai {
    /// The figures it plays by, if it is one who attacks in waves.
    pub(super) fn orders(&self, world: &World) -> Option<(Timing, &'static Waves)> {
        let p = world.player(self.player);
        self.waves.then(|| world.rules.waves_of(self.level == AiLevel::Hard, p.faction, p.general)).flatten()
    }

    fn now(&self, world: &World, timing: &Timing) -> Now {
        let c = &self.campaign;
        let clock = world.tick() + if c.tech { timing.tech } else { 0 } + if c.weapon { timing.weapon } else { 0 };
        Now { clock, wave: timing.leaves.iter().rposition(|&t| t <= clock).map(|w| w as u8) }
    }

    /// The time its base is built by.
    pub(super) fn wave_clock(&self, world: &World) -> u32 {
        self.orders(world).map_or(world.tick(), |(timing, _)| self.now(world, &timing).clock)
    }

    /// The enemy it goes for: whoever still in the match started nearest.
    fn enemy(&self, world: &World, home: Vec2) -> Option<PlayerId> {
        (0..world.players().len() as u8)
            .map(PlayerId)
            .filter(|&p| world.hostile(self.player, Some(p)) && !world.player(p).defeated)
            .min_by_key(|&p| (world.start(p).map_or(Fx::from_int(10_000), |s| s.distance(home)), p))
    }

    /// Before anything is built or trained: what time it is for the waves, its gifts, where the
    /// next supply center goes, and who belongs to which squad.
    pub(super) fn muster(&mut self, look: &Look) {
        let world = look.world;
        let Some((timing, waves)) = self.orders(world) else { return };
        let (me, rules) = (self.player, world.rules);
        let theirs = |e: &&Entity| e.is_complete() && world.hostile(me, e.owner);
        self.campaign.tech |= world.entities().filter(theirs).any(|e| base::is_tech(rules, e.def));
        self.campaign.weapon |=
            world.entities().filter(theirs).any(|e| rules.def(e.def).role() == Some(BuildingRole::Superweapon));
        let now = self.now(world, &timing);
        while let Some(gift) = waves.gifts.get(self.campaign.gifts as usize).filter(|g| g.0 <= now.clock) {
            self.campaign.grant += gift.1;
            self.campaign.gifts += 1;
        }
        self.expand(look, &timing, waves, now.clock);
        if let Some(def) = self.plan(look).want
            && let Some(&(_, pays)) = waves.pays.iter().find(|p| rules.kind(p.0) == rules.kind(def))
        {
            let have = look.owned(def);
            let paid = match self.campaign.paid.iter().position(|p| p.0 == def) {
                Some(i) => &mut self.campaign.paid[i].1,
                None => {
                    self.campaign.paid.push((def, 0));
                    &mut self.campaign.paid.last_mut().unwrap().1
                }
            };
            if have >= *paid as usize
                && let Some(credits) = pays.get(*paid as usize)
            {
                *paid += 1;
                self.campaign.grant += credits;
            }
        }
        self.enlist(look, &timing, waves, &now);
    }

    /// Looks for a place for another supply center once the enemy has more of them or there is money
    /// to spare, as Zero Hour's does, or once the piles it has run low; and is given the money for it.
    fn expand(&mut self, look: &Look, timing: &Timing, waves: &Waves, clock: u32) {
        let (world, me, rules) = (look.world, self.player, look.world.rules);
        let tick = world.tick();
        let near = |c: &Entity, p: Vec2| c.pos.distance(p) - rules.def(c.def).radius <= base::SUPPLY_REACH;
        if let Some(p) = self.campaign.site
            && (tick >= self.campaign.next_site || look.mine.iter().any(|c| is_supply(rules.def(c.def)) && near(c, p)))
        {
            self.campaign.site = None;
        }
        let ours = look.mine.iter().filter(|c| is_supply(rules.def(c.def)) && c.is_complete()).count();
        let standing = |role| look.mine.iter().any(|e| e.is_complete() && rules.def(e.def).role() == Some(role));
        if tick < self.campaign.next_site || ours == 0 || !standing(BuildingRole::Factory) {
            return;
        }
        let credits = world.player(me).credits;
        let enemy = self.enemy(world, look.home);
        let theirs = world.entities().filter(|e| e.owner == enemy && is_supply(rules.def(e.def))).count();
        let more = (theirs >= 2 && ours <= 1)
            || (credits >= 7_000 && ours <= 3 && clock >= 240 * TICKS_PER_SECOND)
            || (credits >= 12_000 && ours <= 5 && clock >= 590 * TICKS_PER_SECOND);
        if let Some(pile) = self.new_pile(look, more) {
            self.campaign.site = Some(pile);
            self.campaign.next_site = tick + timing.expands;
            self.campaign.grant += waves.expansion;
        }
    }

    /// Whether a unit is one for a squad: it fights, or has those with it who do, and no other part of
    /// the AI sees to it.
    fn fit(&self, world: &World, e: &Entity) -> bool {
        let d = world.rules.def(e.def);
        d.is_unit()
            && (d.fights() || carries(world, e))
            && !d.is_constructor()
            && !roles::apart(d)
            && e.hp > 0
            && e.inside.is_none()
            && e.sent.is_none()
            && !posted(world, e)
            && !world.scripted(e.id)
    }

    /// Whether something that stands trains `def`, now or once what it is busy with is done.
    fn trainable(&self, look: &Look, def: DefId) -> bool {
        let (world, me) = (look.world, self.player);
        world.unlocked(me, def)
            && world.has_needs(me, def)
            && look.mine.iter().any(|f| f.is_complete() && world.offers_of(me, f.def).contains(&def))
    }

    /// Keeps the squads' lists: the dead come off, new ones are begun, and whoever has come out of a
    /// factory joins one that still wants somebody like that.
    fn enlist(&mut self, look: &Look, timing: &Timing, waves: &Waves, now: &Now) {
        let (world, rules) = (look.world, look.world.rules);
        let general = world.player(self.player).general;
        let mut bands = std::mem::take(&mut self.campaign.bands);
        for b in &mut bands {
            // Whoever holds a house stays there, and so does who is sent to a turret or a bunker.
            b.units.retain(|&e| {
                world.entity(e).is_some_and(|e| {
                    let housed = e.inside.and_then(|h| world.entity(h)).is_some_and(|h| rules.def(h.def).is_building());
                    e.owner == Some(self.player) && e.hp > 0 && !housed && !posted(world, e)
                })
            });
        }
        bands.retain(|b| matches!(b.stage, Stage::Forming(_)) || !b.units.is_empty());
        let wanted = |s: &Squad| {
            let w = s.wave as usize;
            if timing.strict {
                now.wave.unwrap_or(0) as usize == w
            } else {
                timing.trains[w] <= now.clock && now.wave.unwrap_or(0) as usize <= w
            }
        };
        // One that waits for its gun is neither trained nor waited for.
        let armed = |def: DefId| {
            let gun = rules.def(rules.own(general, def)).armed_by;
            gun.is_none_or(|g| world.player(self.player).upgrades.contains(&g))
        };
        let kind = |e: DefId, def: DefId| rules.kind(e) == rules.kind(rules.own(general, def));
        let count = |b: &Band, def: DefId| {
            b.units.iter().filter(|&&e| world.entity(e).is_some_and(|e| kind(e.def, def))).count() as u32
        };
        let enough = |b: &Band| {
            let s = &waves.squads[b.squad as usize];
            !b.units.is_empty() && s.units.iter().all(|&(def, least, _)| count(b, def) >= least || !armed(def))
        };
        for (i, s) in waves.squads.iter().enumerate() {
            // One that went is over once those it was made of are dead, whoever went along. Planes come home by
            // themselves.
            let lasts = |b: &Band| {
                !matches!(b.stage, Stage::Away(..))
                    || b.units.iter().filter_map(|&e| world.entity(e)).any(|e| {
                        rules.def(e.def).jet.is_none()
                            && (rules.def(e.def).fights() || carries(world, e))
                            && s.units.iter().any(|&(def, ..)| kind(e.def, def))
                    })
            };
            let at = bands.iter().position(|b| b.squad == i as u16 && lasts(b));
            match at {
                None if wanted(s) => {
                    let can = |def: DefId| self.trainable(look, rules.own(general, def));
                    let whole = s.units.iter().all(|&(def, least, _)| least == 0 || can(def) || !armed(def));
                    if whole && s.units.iter().any(|&(def, ..)| can(def)) {
                        bands.push(Band { squad: i as u16, units: Vec::new(), stage: Stage::Forming(None) });
                    }
                }
                // Its wave is over: it goes as it is, or its people join another.
                Some(k) if !wanted(s) && matches!(bands[k].stage, Stage::Forming(_)) => {
                    if enough(&bands[k]) {
                        bands[k].stage = Stage::Ready;
                    } else {
                        bands.remove(k);
                    }
                }
                _ => {}
            }
        }
        // The latest wave's first, and of those in the order they are listed.
        bands.sort_by_key(|b| (std::cmp::Reverse(waves.squads[b.squad as usize].wave), b.squad));
        for e in look.mine.iter().filter(|e| self.fit(world, e)) {
            let gone = rules.def(e.def).jet.is_some();
            if bands.iter().any(|b| b.units.contains(&e.id) && !(gone && matches!(b.stage, Stage::Away(..)))) {
                continue;
            }
            let room = bands.iter_mut().find(|b| {
                let s = &waves.squads[b.squad as usize];
                matches!(b.stage, Stage::Forming(_))
                    && s.units.iter().any(|&(def, _, most)| kind(e.def, def) && count(b, def) < most)
            });
            if let Some(b) = room {
                b.units.push(e.id);
            }
        }
        for b in &mut bands {
            let Stage::Forming(since) = b.stage else { continue };
            let s = &waves.squads[b.squad as usize];
            let full = s.units.iter().all(|&(def, _, most)| count(b, def) >= most || !armed(def));
            let since = if enough(b) { since.or(Some(world.tick())) } else { None };
            let waited = since.is_some_and(|t| world.tick() >= t + s.wait);
            b.stage = if full || waited { Stage::Ready } else { Stage::Forming(since) };
        }
        self.campaign.bands = bands;
    }

    /// What its squads still lack, those first that are trained first; what is in training
    /// already taken off.
    pub(super) fn lacking(&self, look: &Look) -> Vec<(DefId, i64)> {
        let (world, rules) = (look.world, look.world.rules);
        let Some((_, waves)) = self.orders(world) else { return Vec::new() };
        let general = world.player(self.player).general;
        let mut coming: Vec<(DefId, i64)> = Vec::new();
        for u in look.mine.iter().flat_map(|e| &e.queue).filter_map(|p| p.unit()) {
            let n = rules.def(u).batch.max(1) as i64;
            match coming.iter_mut().find(|c| c.0 == u) {
                Some(c) => c.1 += n,
                None => coming.push((u, n)),
            }
        }
        let mut lacking = Vec::new();
        for b in self.campaign.bands.iter().filter(|b| matches!(b.stage, Stage::Forming(_))) {
            for &(def, _, most) in waves.squads[b.squad as usize].units {
                let def = rules.own(general, def);
                let like = |e: &EntityId| world.entity(*e).is_some_and(|e| rules.kind(e.def) == rules.kind(def));
                let mut n = most as i64 - b.units.iter().filter(|e| like(e)).count() as i64;
                if let Some(c) = coming.iter_mut().find(|c| c.0 == def) {
                    let taken = n.min(c.1);
                    (n, c.1) = (n - taken, c.1 - taken);
                }
                if n > 0 {
                    lacking.push((def, n));
                }
            }
        }
        lacking
    }

    /// How many of its army belong to no squad.
    pub(super) fn spare(&self, look: &Look) -> usize {
        look.mine.iter().filter(|e| self.fit(look.world, e) && !self.campaign.holds(e.id)).count()
    }

    /// Sends the squads out and on, and has everybody else defend the base.
    pub(super) fn lead(
        &mut self,
        world: &World,
        mine: &[&Entity],
        army: &[&Entity],
        home: Option<Vec2>,
        out: &mut Vec<CommandKind>,
    ) {
        let me = self.player;
        let (Some(home), Some((timing, waves))) = (home, self.orders(world)) else { return };
        let seen: Vec<&Entity> =
            world.entities().filter(|e| world.hostile(me, e.owner) && e.hp > 0 && world.sees(me, e)).collect();
        self.use_charges(world, mine, &seen, out);
        let now = self.now(world, &timing);
        let broke = now.wave.is_some() && !base::earning(world, me, mine);
        if broke && army.is_empty() {
            self.leave_houses(world, mine, out);
            return;
        }
        let signal = now.wave.is_some_and(|w| world.tick() % waves.every[w as usize] < THINK_INTERVAL);
        let mut bands = std::mem::take(&mut self.campaign.bands);
        let mut spare: Vec<EntityId> = army
            .iter()
            .filter(|e| !bands.iter().any(|b| b.units.contains(&e.id)) && self.fit(world, e))
            .map(|e| e.id)
            .collect();
        for b in &mut bands {
            let task = waves.squads[b.squad as usize].task;
            let leaves = match task {
                Task::Guard => false,
                Task::Rush => b.stage == Stage::Ready,
                Task::Attack | Task::Raid => b.stage == Stage::Ready && signal,
            };
            if leaves {
                b.stage = Stage::Away(0, None);
                if task == Task::Attack {
                    b.units.append(&mut spare);
                }
            }
        }
        for b in &mut bands {
            if let Stage::Away(leg, waits) = b.stage {
                let s = &waves.squads[b.squad as usize];
                let carrier = |e: &&&Entity| !world.rules.def(e.def).fights() && e.inside.is_none();
                let units: Vec<&Entity> = army
                    .iter()
                    .chain(mine.iter().filter(carrier))
                    .copied()
                    .filter(|e| b.units.contains(&e.id))
                    .collect();
                // Who has men along lets them out where the enemy is; they are of the squad then.
                for &c in units.iter().filter(|e| carries(world, e) && !world.rules.def(e.def).fights()) {
                    let near = |e: &&&Entity| e.pos.distance(c.pos) - world.rules.def(e.def).radius <= UNLOAD;
                    let lets_out = world.rules.def(c.def).garrison.is_some_and(|g| !g.fires);
                    if lets_out && seen.iter().filter(|e| !world.rules.def(e.def).flies()).any(|e| near(&e)) {
                        b.units.extend(mine.iter().filter(|m| m.inside == Some(c.id)).map(|m| m.id));
                        out.push(CommandKind::Evacuate { container: c.id });
                    }
                }
                let (leg, waits) = self.march(world, s, &units, (leg, waits), home, out);
                b.stage = Stage::Away(leg, waits);
            }
        }
        let gone = |e: &Entity| bands.iter().any(|b| matches!(b.stage, Stage::Away(..)) && b.units.contains(&e.id));
        let guards: Vec<&Entity> = army.iter().copied().filter(|e| !gone(e)).collect();
        self.campaign.bands = bands;
        if broke {
            // Nothing left to wait for.
            let idle: Vec<&Entity> = guards.iter().copied().filter(|e| e.order == Order::Idle).collect();
            self.hunt(world, &idle, home, out);
            return;
        }
        let threat = seen.iter().filter(|e| strength(world, e) > 0 && !world.rules.def(e.def).floats);
        let threat = threat.filter(|e| near_base(world, mine, e.pos)).min_by_key(|e| (e.pos.distance(home), e.id));
        if let Some(t) = threat {
            let free = guards
                .iter()
                .filter(|e| !matches!(e.order, Order::Attack { .. } | Order::AttackMove { engaged: Some(_), .. }));
            let units: Vec<EntityId> = free.map(|e| e.id).collect();
            if !units.is_empty() {
                out.push(CommandKind::AttackMove { units, target: t.pos });
            }
            return;
        }
        let strayed = |e: &&&Entity| e.order == Order::Idle && !near_base(world, mine, e.pos);
        let strayed: Vec<EntityId> = guards.iter().filter(strayed).map(|e| e.id).collect();
        if !strayed.is_empty() {
            out.push(CommandKind::AttackMove { units: strayed, target: home });
        }
        let idle: Vec<&Entity> = guards.iter().copied().filter(|e| spare.contains(&e.id)).collect();
        self.occupy(world, mine, &idle, home, out);
    }

    /// Takes a squad on along its way once those who go before have waited a little for the rest, and
    /// after that sends it hunting. Returns where on its way it is now, and since when somebody waits.
    fn march(
        &self,
        world: &World,
        squad: &Squad,
        units: &[&Entity],
        (leg, waits): (u16, Option<u32>),
        home: Vec2,
        out: &mut Vec<CommandKind>,
    ) -> (u16, Option<u32>) {
        let tick = world.tick();
        let idle: Vec<&Entity> = units.iter().copied().filter(|e| e.order == Order::Idle).collect();
        if idle.is_empty() {
            return (leg, waits);
        }
        let middle = middle(units);
        let way = squad.side.and_then(|side| self.way(world, home, side)).unwrap_or(&[]);
        // From the point nearest to it on; `leg` counts from 1 once it is on its way.
        if leg == 0 && !way.is_empty() {
            let first = (0..way.len()).min_by_key(|&i| (way[i].distance(middle), i)).unwrap();
            send(world, units.iter().copied(), way[first], out);
            return (first as u16 + 1, None);
        }
        if leg != 0 && (leg as usize) <= way.len() {
            let since = waits.unwrap_or(tick);
            if idle.len() * 2 < units.len() && tick < since + GATHER {
                return (leg, Some(since));
            }
            if let Some(&target) = way.get(leg as usize) {
                let free = units.iter().filter(|e| !matches!(e.order, Order::AttackMove { engaged: Some(_), .. }));
                // Zero Hour's follow the way as a team; to its beginning and at its end each goes by itself.
                let units: Vec<EntityId> = free.map(|e| e.id).collect();
                if !units.is_empty() {
                    out.push(CommandKind::March { units, target, fights: true });
                }
                return (leg + 1, None);
            }
        }
        if squad.task != Task::Raid || !self.raid(world, &idle, out) {
            self.hunt(world, &idle, home, out);
        }
        (way.len() as u16 + 1, None)
    }

    /// The points of the way round `side` to the enemy.
    fn way<'a>(&self, world: &'a World, home: Vec2, side: Side) -> Option<&'a [Vec2]> {
        let enemy = self.enemy(world, home)?;
        world.map.ways.iter().find(|w| w.to == enemy.0 && w.side == side).map(|w| &w.points[..])
    }

    /// `units` go for the enemy's collectors and where those unload; whether there are any.
    fn raid(&self, world: &World, units: &[&Entity], out: &mut Vec<CommandKind>) -> bool {
        let at = middle(units);
        let prey = world.entities().filter(|e| {
            let d = world.rules.def(e.def);
            world.hostile(self.player, e.owner)
                && e.hp > 0
                && e.inside.is_none()
                && (is_supply(d) || d.collector().is_some() && !d.is_constructor())
        });
        let Some(prey) = prey.min_by_key(|e| (e.pos.distance(at), e.id)) else { return false };
        if world.attackable(self.player, prey.id) {
            out.push(CommandKind::Attack { units: units.iter().map(|e| e.id).collect(), target: prey.id });
        } else {
            send(world, units.iter().copied(), stand_off(prey.pos, world.rules.def(prey.def).radius, at), out);
        }
        true
    }

    /// `units` go for whatever of the enemy's on the ground is nearest: Zero Hour's hunt sees everything.
    fn hunt(&self, world: &World, units: &[&Entity], home: Vec2, out: &mut Vec<CommandKind>) {
        if units.is_empty() {
            return;
        }
        let at = middle(units);
        let there = |e: &&Entity| {
            let d = world.rules.def(e.def);
            world.hostile(self.player, e.owner)
                && e.hp > 0
                && e.inside.is_none()
                && e.sent.is_none()
                && !d.flies()
                && !d.floats
        };
        let prey = world.entities().filter(there).min_by_key(|e| (e.pos.distance(at), e.id));
        let target = match prey {
            Some(e) => Some(stand_off(e.pos, world.rules.def(e.def).radius, at)),
            None => self.enemy_base(world, home).or_else(|| other_starts(world, self.player, home).first().copied()),
        };
        if let Some(target) = target {
            send(world, units.iter().copied(), target, out);
        }
    }
}

/// Whether it is on its way into a turret or a bunker (`Ai::man_turrets`).
fn posted(world: &World, e: &Entity) -> bool {
    let Order::Garrison { container } = e.order else { return false };
    world.entity(container).is_some_and(|c| base::takes_men(world.rules.def(c.def)))
}

/// Whether there is somebody inside `e`, or it is one they shoot from.
fn carries(world: &World, e: &Entity) -> bool {
    world.rules.def(e.def).garrison.is_some_and(|g| g.fires || world.entities().any(|m| m.inside == Some(e.id)))
}

/// Has `units` fight their way to `target`; the unarmed just go.
fn send<'a>(world: &World, units: impl Iterator<Item = &'a Entity>, target: Vec2, out: &mut Vec<CommandKind>) {
    let (armed, others): (Vec<&Entity>, Vec<&Entity>) = units.partition(|e| world.rules.def(e.def).fights());
    let ids = |units: Vec<&Entity>| units.iter().map(|e| e.id).collect::<Vec<EntityId>>();
    if !armed.is_empty() {
        out.push(CommandKind::AttackMove { units: ids(armed), target });
    }
    if !others.is_empty() {
        out.push(CommandKind::Move { units: ids(others), target });
    }
}

/// The middle of some units; there is at least one.
fn middle(units: &[&Entity]) -> Vec2 {
    let sum = units.iter().fold(Vec2::new(Fx::ZERO, Fx::ZERO), |s, e| s + e.pos);
    let n = Fx::from_int(units.len().max(1) as i64);
    Vec2::new(sum.x / n, sum.y / n)
}
