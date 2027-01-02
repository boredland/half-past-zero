//! How a skirmish `Normal` and `Hard` attack: by the clock, as Zero Hour's scripts have them do.
//!
//! They train squads (`Rules::waves_of`), each for a task. Those that attack leave at a signal, go one
//! of the ways the map's author laid to the enemy (`MapDef::ways`) and then each for what of the enemy's is
//! worth most to it (`prize`) and near, seen or not, until they are dead; only then is the squad trained again. They never weigh
//! their chances and never turn back. Other squads answer what the enemy does: some are trained when it is
//! in the base, others when it has much of one kind, and go along with the next that attacks. A side may keep some of no squad as well (`Waves::extra`). `Hard` is given money as time goes by, and both for a new supply center.
//!
//! A mission's opponents don't play so (`Ai::command_army`).

use super::base::{Look, is_supply};
use super::{Ai, THINK_INTERVAL, base, near_base, other_starts, roles, stand_off, strength};
use crate::command::{Aim, CommandKind};
use crate::defs::{
    AbilityKind, Act, Armour, BuildingRole, Cause, Class, Def, DefId, Faction, Prey, Rules, Sort, Squad, Task, Timing,
    Waves,
};
use crate::entity::{Entity, EntityId, Order, PlayerId};
use crate::fixed::{Fx, Vec2};
use crate::map::{AiLevel, Side};
use crate::rng::Pcg32;
use crate::world::{TICKS_PER_SECOND, World};
use std::collections::BTreeMap;

/// How long the first of a squad to get somewhere wait for the rest.
const GATHER: u32 = 10 * TICKS_PER_SECOND;
/// How close to an enemy a carrier lets its men out.
const UNLOAD: Fx = Fx::from_int(45);
/// How long a squad waits at most for its men to get into its vehicles.
const BOARD: u32 = 60 * TICKS_PER_SECOND;

/// A squad there is, or that is being trained.
#[derive(Clone, Debug)]
pub(super) struct Band {
    /// Which of `Waves::squads`.
    squad: u16,
    units: Vec<EntityId>,
    stage: Stage,
    /// Whether it has had a tunnel between the bases, and one at the enemy's (`Squad::builds`).
    dug: [bool; 2],
    /// When it has its next trap.
    trap: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// Being trained; since when there are enough of them to go.
    Forming(Option<u32>),
    /// Complete, and at home.
    Ready,
    /// On its way to this point of its way, or past the last; since when somebody waits there.
    Away(u16, Option<u32>),
    /// Between the bases, for good (`Squad::sallies`).
    Out,
}

/// What a skirmish `Normal` or `Hard` keeps in mind of its waves.
#[derive(Clone, Debug, Default)]
pub(super) struct Campaign {
    bands: Vec<Band>,
    /// Whether an enemy has had a technology building, and a superweapon.
    tech: bool,
    weapon: bool,
    /// Whose time has come of the buildings it goes by (`Ai::wave_goals`), a bit each.
    pub(super) due: u64,
    /// How many of its gifts it has had, and of a building's money.
    gifts: u8,
    /// Whether it has had what every opponent is given as a skirmish begins (`Rules::start`).
    pub(super) started: bool,
    /// How many of each building it had last, and until when it puts up no other for one it has lost (`REBUILD`).
    had: Vec<(DefId, u16)>,
    lost: Vec<(DefId, u32)>,
    paid: Vec<(DefId, u8)>,
    /// Who it has been given money for that hack for it (`Ai::pay_hackers`).
    pub(super) hackers: Vec<EntityId>,
    /// Money it is to be given this second.
    pub(super) grant: i64,
    /// What the enemy has much of: soldiers, aircraft, tanks (`MUCH`).
    much: [bool; 3],
    /// Where it is about to build another supply center, and when it may look for the next place.
    pub(super) site: Option<Vec2>,
    next_site: u32,
    /// What its squads have marked a place for, until somebody is sent to build it.
    pub(super) marked: Vec<(DefId, Vec2)>,
    /// Buildings of nobody's that one of its men is at, and that have a trap by them.
    trapped: Vec<EntityId>,
}

/// How long it waits before it replaces a building. src: `RebuildDelayTimeSeconds` in Zero Hour's AIData.ini.
const REBUILD: u32 = 30 * TICKS_PER_SECOND;

impl Campaign {
    /// Notes which of its buildings, finished or not, are gone.
    fn count_losses(&mut self, look: &Look) {
        let (tick, rules) = (look.world.tick(), look.world.rules);
        let mut now: Vec<(DefId, u16)> = Vec::new();
        for def in look.mine.iter().filter(|e| rules.def(e.def).is_building()).map(|e| rules.kind(e.def)) {
            match now.iter_mut().find(|n| n.0 == def) {
                Some(n) => n.1 += 1,
                None => now.push((def, 1)),
            }
        }
        now.sort_unstable();
        self.lost.retain(|l| l.1 > tick);
        for &(def, n) in &self.had {
            if now.iter().find(|m| m.0 == def).map_or(0, |m| m.1) < n {
                self.lost.retain(|l| l.0 != def);
                self.lost.push((def, tick + REBUILD));
            }
        }
        self.had = now;
    }

    /// Whether it has just lost a building of `def`'s kind, and leaves that be for now.
    pub(super) fn mourns(&self, rules: &Rules, def: DefId) -> bool {
        self.lost.iter().any(|l| l.0 == rules.kind(def))
    }

    pub(super) fn hash_into(&self, put: &mut impl FnMut(u64)) {
        let id = |e: EntityId| (e.index as u64) << 32 | e.generation as u64;
        for b in &self.bands {
            put(match b.stage {
                Stage::Forming(at) => at.map_or(0, |t| t as u64 + 1),
                Stage::Ready => 1 << 40,
                Stage::Out => 3 << 40,
                Stage::Away(leg, at) => (2 << 40) | (leg as u64) << 48 | at.map_or(0, |t| t as u64 + 1),
            });
            let trap = b.trap.map_or(0, |t| t as u64 + 1);
            put(b.squad as u64 | (b.dug[0] as u64) << 16 | (b.dug[1] as u64) << 17 | trap << 20);
            b.units.iter().for_each(|&e| put(id(e)));
        }
        let much = self.much.iter().enumerate().fold(0, |n, (i, &m)| n | (m as u64) << (i + 2));
        put(self.tech as u64
            | (self.weapon as u64) << 1
            | much
            | (self.gifts as u64) << 8
            | (self.next_site as u64) << 16);
        self.trapped.iter().for_each(|&e| put(id(e)));
        for &(d, p) in &self.marked {
            put(d.0 as u64);
            put(p.x.0 as u64);
            put(p.y.0 as u64);
        }
        put(self.due);
        for &(d, until) in &self.lost {
            put((d.0 as u64) << 32 | until as u64);
        }
        for &(d, n) in &self.had {
            put((d.0 as u64) << 16 | n as u64);
        }
        for &(d, n) in &self.paid {
            put((d.0 as u64) << 8 | n as u64);
        }
        if let Some(p) = self.site {
            put(p.x.0 as u64);
            put(p.y.0 as u64);
        }
    }

    /// Whether it is out with a squad.
    pub(super) fn away(&self, e: EntityId) -> bool {
        self.bands.iter().any(|b| matches!(b.stage, Stage::Away(..) | Stage::Out) && b.units.contains(&e))
    }
}

/// How many of a tunnel there may be for one more between the bases, and of a trap, in Zero Hour's "Build TN in CZ" and
/// "Demo Trap In CZ"; and how long after one trap the next may come, in its frames.
const TUNNELS: usize = 6;
const TRAPS: usize = 10;
const TRAP_EVERY: [u32; 2] = [90, 300];

/// From how many on of its soldiers, aircraft and tanks the enemy has much of them, and under how many no longer.
/// src: "China CT - WATCH Infantry", "Air" and "Tank" in Zero Hour's SkirmishScripts.scb.
const MUCH: [(Sort, usize, usize); 3] = [(Sort::Soldiers, 25, 10), (Sort::Aircraft, 5, 4), (Sort::Tanks, 15, 8)];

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

    /// How much of its money it is paid, in percent (`Waves::income`): all of it if there are only its own kind
    /// to fight, where nothing has to be evened out.
    pub(crate) fn income(&self, world: &World) -> i64 {
        self.orders(world).filter(|_| self.meets_others(world)).map_or(100, |(_, waves)| waves.income)
    }

    /// How many units it keeps beside its squads (`Waves::extra`), on the same terms.
    pub(super) fn extra(&self, world: &World) -> usize {
        self.orders(world).filter(|_| self.meets_others(world)).map_or(0, |(_, waves)| waves.extra)
    }

    /// Whether it has another kind than its own to fight.
    fn meets_others(&self, world: &World) -> bool {
        let me = world.player(self.player).faction;
        let other = |i: usize| world.hostile(self.player, Some(PlayerId(i as u8))) && world.players()[i].faction != me;
        (0..world.players().len()).any(other)
    }

    fn now(&self, world: &World, timing: &Timing) -> Now {
        let c = &self.campaign;
        let clock = world.tick() + if c.tech { timing.tech } else { 0 } + if c.weapon { timing.weapon } else { 0 };
        Now { clock, wave: timing.leaves.iter().rposition(|&t| t <= clock).map(|w| w as u8) }
    }

    /// The enemy it goes for: whoever still in the match started nearest.
    pub(super) fn enemy(&self, world: &World, home: Vec2) -> Option<PlayerId> {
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
        self.campaign.count_losses(look);
        let theirs = |e: &&Entity| e.is_complete() && world.known_foe(me, e);
        self.campaign.tech |= world.entities().filter(theirs).any(|e| base::is_tech(rules, e.def));
        self.campaign.weapon |=
            world.entities().filter(theirs).any(|e| rules.def(e.def).role() == Some(BuildingRole::Superweapon));
        let now = self.now(world, &timing);
        while let Some(gift) = waves.gifts.get(self.campaign.gifts as usize).filter(|g| g.0 <= now.clock) {
            self.campaign.grant += gift.1 * self.income(world) / 100;
            self.campaign.gifts += 1;
        }
        let enemy = self.enemy(world, look.home);
        for (i, &(sort, many, few)) in MUCH.iter().enumerate() {
            let n = enemy.map_or(0, |foe| self.has(world, foe, sort));
            let much = &mut self.campaign.much[i];
            *much = n >= if *much { few } else { many };
        }
        self.come_due(look, now.clock);
        self.expand(look, waves, now.clock);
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
        self.mark(look, waves);
    }

    /// How many of `sort` player `foe` has.
    pub(super) fn has(&self, world: &World, foe: PlayerId, sort: Sort) -> usize {
        world.entities().filter(|e| e.owner == Some(foe) && e.hp > 0 && is_of(world.rules, e.def, sort)).count()
    }

    /// Whether `unit` is to have `drone` with it in a skirmish: only who goes along to answer what the enemy has much of
    /// does, one that shoots for many soldiers, one with missiles for many tanks, and one that looks about for what is
    /// hidden.
    /// src: "USA CT - Infantry Build BDrones", "Tank Build Hellfires" and "Stealth Build Scout Drones" in
    /// SkirmishScripts.scb. ("USA Guard Base Outer wth Drones" asks for one in four of a team that never has four.)
    pub(super) fn wants_drone(&self, world: &World, unit: EntityId, drone: DefId) -> bool {
        let Some((_, waves)) = self.orders(world) else { return false };
        let joins = |b: &&Band| waves.squads[b.squad as usize].task == Task::Join && b.units.contains(&unit);
        let d = world.rules.def(drone);
        let [soldiers, _, tanks] = self.campaign.much;
        self.campaign.bands.iter().any(|b| joins(&b))
            && match d.weapon() {
                None => world.player(self.player).hit_by_stealth,
                Some(w) if w.missile => tanks,
                Some(_) => soldiers,
            }
    }

    /// As a skirmish begins it is given money (`Rules::start`).
    pub(super) fn start_money(&mut self, world: &World) {
        if (self.waves || self.teams) && !self.campaign.started {
            self.campaign.started = true;
            let side = world.player(self.player).faction;
            let gift = world.rules.start.iter().find(|s| s.0 == side).map_or(0, |s| s.1);
            self.campaign.grant += gift * self.income(world) / 100;
        }
    }

    /// In a skirmish it is given money for each new hacker (`defs::Hackers`).
    pub(super) fn pay_hackers(&mut self, look: &Look) {
        let (world, rules) = (look.world, look.world.rules);
        if !self.waves && !self.teams {
            return;
        }
        let paid = world.player(self.player).general.is_none_or(|g| !rules.hackers.unpaid.contains(&g));
        let gift = if paid { rules.hackers.gift * self.income(world) / 100 } else { 0 };
        let now: Vec<_> = look.mine.iter().filter(|e| base::hacks(rules.def(e.def))).map(|e| e.id).collect();
        let new = now.iter().filter(|e| !self.campaign.hackers.contains(e)).count();
        self.campaign.grant += new as i64 * gift;
        self.campaign.hackers = now;
    }

    /// Notes which buildings' time has come (`Ai::wave_goals`). They are wanted from then on, whatever
    /// becomes of the money: Zero Hour's scripts put a building on the list once and for all.
    fn come_due(&mut self, look: &Look, clock: u32) {
        let world = look.world;
        let credits = world.player(self.player).credits;
        for (i, g) in self.wave_goals(look).iter().enumerate() {
            // What is bought out of a surplus first needs what it can't be built without.
            let can = g.spare == 0 || g.def.is_some_and(|d| world.has_needs(self.player, d));
            if clock >= g.from * TICKS_PER_SECOND && credits >= g.spare && can {
                self.campaign.due |= 1 << i;
            }
        }
    }

    /// Whether this is when the squads leave that wait for the signal.
    pub(super) fn sets_out(&self, world: &World) -> bool {
        self.orders(world).is_some_and(|(timing, waves)| {
            let wave = self.now(world, &timing).wave;
            wave.is_some_and(|w| world.tick() % waves.every[w as usize] < THINK_INTERVAL)
        })
    }

    /// What `u` is to be refitted as, of what it can: `Some(None)` for nothing. `None` where no script says, as for
    /// who attacks by no clock.
    ///
    /// Half of the big tanks get a gatling gun once the enemy has many soldiers or aircraft, and half a speaker
    /// once it has many tanks. `ordered`: what others have been told to become just now. src: "China CT - Overlords Build Gattlings" and "Build Prop". (There only those of a team that
    /// something else has joined, and with the Nuke general all of it.)
    pub(super) fn refit(&self, look: &Look, u: &Entity, into: &[DefId], ordered: &[DefId]) -> Option<Option<DefId>> {
        let (world, rules) = (look.world, look.world.rules);
        let (_, waves) = self.orders(world)?;
        let band = self.campaign.bands.iter().find(|b| b.units.contains(&u.id));
        if let Some(fitted) = band.and_then(|b| waves.squads[b.squad as usize].fitted) {
            return Some(into.iter().copied().find(|&i| rules.counts_as(i, fitted)));
        }
        if rules.def(u.def).armour != Armour::Heavy {
            return None;
        }
        let [soldiers, aircraft, tanks] = self.campaign.much;
        let all = look.mine.iter().filter(|e| rules.kind(e.def) == rules.kind(u.def)).count();
        let half = |i: DefId| {
            let worn = look.mine.iter().filter(|e| e.def == i || e.fitting.is_some_and(|f| f.0 == i)).count();
            (worn + ordered.iter().filter(|&&o| o == i).count()) * 2 < all
        };
        let armed = |i: DefId| rules.def(i).guns.iter().any(|g| g.is_some());
        let of = |gun: bool| into.iter().copied().find(|&i| armed(i) == gun && half(i));
        let gatling = || (soldiers || aircraft).then(|| of(true)).flatten();
        let speaker = || tanks.then(|| of(false)).flatten();
        Some(gatling().or_else(speaker))
    }

    /// Whether `u` is on an errand of its own with a squad (`hands`), and if so whether it is at the enemy's: there
    /// it does what it is for, and until then nothing.
    pub(super) fn errand(&self, look: &Look, u: &Entity) -> Option<bool> {
        let (world, rules) = (look.world, look.world.rules);
        let (_, waves) = self.orders(world)?;
        let b = self.campaign.bands.iter().find(|b| b.units.contains(&u.id))?;
        let squad = &waves.squads[b.squad as usize];
        if !alone(squad) || !hands(rules.def(u.def)) {
            return None;
        }
        let way = squad.side.and_then(|side| self.way(world, look.home, side)).map_or(0, |w| w.len());
        Some(matches!(b.stage, Stage::Away(leg, _) if leg as usize > way))
    }

    /// Whether some squad of its own takes one of `def` by itself: nobody else trains or sends one then.
    pub(super) fn has_errand(&self, world: &World, def: DefId) -> bool {
        let Some((_, waves)) = self.orders(world) else { return false };
        let rules = world.rules;
        let squads = waves.squads.iter().filter(|s| alone(s) && hands(rules.def(def)));
        squads.flat_map(|s| s.units).any(|u| rules.kind(u.0) == rules.kind(def))
    }

    /// Notes what is to be built where its squads and its men at the map's buildings are: somebody is sent for it
    /// (`Ai::build`).
    ///
    /// src: Zero Hour's `AIPlayer::buildSpecificBuildingNearestTeam`, which puts it on the list of what its workers build.
    fn mark(&mut self, look: &Look, waves: &Waves) {
        let (world, me, rules) = (look.world, self.player, look.world.rules);
        let general = world.player(me).general;
        let tick = world.tick();
        let enemy = self.enemy(world, look.home);
        let trap = |d: DefId| rules.def(d).blast.is_some();
        let theirs: Vec<&Entity> = world.entities().filter(|e| enemy.is_some() && e.owner == enemy).collect();
        let marked = self.campaign.marked.clone();
        let have = |d: DefId| look.owned(d) + marked.iter().filter(|m| m.0 == d).count();
        let mut new = Vec::new();
        for b in self.campaign.bands.iter_mut().filter(|b| matches!(b.stage, Stage::Away(..))) {
            let builds = waves.squads[b.squad as usize].builds;
            let Some(e) = b.units.first().and_then(|&e| world.entity(e)).filter(|_| !builds.is_empty()) else {
                continue;
            };
            let between = world.map.contested(e.pos);
            for def in builds.iter().map(|&d| rules.own(general, d)) {
                if trap(def) {
                    if between && b.trap.is_none() && have(def) < TRAPS {
                        let mut rng = Pcg32::new((tick as u64) << 32 | e.id.index as u64, me.0 as u64);
                        b.trap = Some(tick + TRAP_EVERY[0] + rng.below(TRAP_EVERY[1] - TRAP_EVERY[0] + 1));
                    }
                    if b.trap.is_some_and(|t| t <= tick) {
                        b.trap = None;
                        new.push((def, e.pos));
                    }
                    continue;
                }
                if between && !b.dug[0] && have(def) <= TUNNELS {
                    b.dug[0] = true;
                    new.push((def, e.pos));
                }
                if !b.dug[1] && near_base(world, &theirs, e.pos) {
                    b.dug[1] = true;
                    new.push((def, e.pos));
                }
            }
        }
        // By a building somebody is taking over, once there is a factory. src: "Demo Trap By Tech Bldg".
        let taken: Vec<EntityId> = (look.mine.iter())
            .filter_map(|e| match e.order {
                Order::Cast { aim: Aim::Unit(t), .. } if world.up_for_grabs(t) => Some((e, t)),
                _ => None,
            })
            .filter(|&(e, t)| {
                world.entity(t).is_some_and(|t| t.pos.distance(e.pos) <= rules.def(t.def).radius + UNLOAD)
            })
            .map(|(_, t)| t)
            .collect();
        let makes = look.mine.iter().filter(|e| rules.def(e.def).is_constructor()).map(|e| e.def).next();
        let traps = makes.and_then(|m| {
            let offers = world.offers_of(me, m);
            offers.into_iter().find(|&d| trap(d) && rules.def(d).is_battery() && world.has_needs(me, d))
        });
        self.campaign.trapped.retain(|t| taken.contains(t));
        for &t in &taken {
            if let Some(def) = traps.filter(|_| !self.campaign.trapped.contains(&t)) {
                self.campaign.trapped.push(t);
                new.push((def, world.entity(t).unwrap().pos));
            }
        }
        self.campaign.marked.extend(new);
    }

    /// How many of its army belong to no squad.
    pub(super) fn loose(&self, look: &Look) -> usize {
        let held = |e: EntityId| self.campaign.bands.iter().any(|b| b.units.contains(&e));
        look.mine.iter().filter(|e| self.fit(look.world, e) && !held(e.id)).count()
    }

    /// Looks for a place for another supply center once the enemy has more of what brings money, or it is
    /// itself short of it: Zero Hour's scripts ask for 7,000 and later 12,000 credits at most. Or once
    /// the piles it has run low. It is given the money for it.
    fn expand(&mut self, look: &Look, waves: &Waves, clock: u32) {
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
        // Whatever goes on earning counts.
        let line = |e: &Entity| earns_there(rules.def(e.def));
        let theirs = world.entities().filter(|e| e.owner == enemy && line(e)).count();
        let lines = look.mine.iter().filter(|e| line(e)).count();
        let more = (theirs >= 2 && lines <= 1)
            || (credits <= 7_000 && lines <= 3 && clock >= 240 * TICKS_PER_SECOND)
            || (credits <= 12_000 && lines <= 5 && clock >= 590 * TICKS_PER_SECOND);
        if let Some(pile) = self.new_pile(look, more) {
            self.campaign.site = Some(pile);
            self.campaign.next_site = tick + waves.expands;
            self.campaign.grant += waves.expansion;
        }
    }

    /// Whether a unit is one for a squad: it fights, or has those with it who do, and no other part of
    /// the AI sees to it.
    fn fit(&self, world: &World, e: &Entity) -> bool {
        let d = world.rules.def(e.def);
        d.is_unit()
            && (d.fights() || carries(world, e) || self.has_errand(world, e.def))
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
        let enemy = self.enemy(world, look.home);
        let theirs = || world.entities().filter(|e| enemy.is_some() && e.owner == enemy && e.hp > 0);
        let wanted = |s: &Squad| {
            let w = match s.cause {
                Cause::Wave(w) => w as usize,
                Cause::Crewless => return world.entities().any(|e| world.crewless(e.id)),
                Cause::Has(sort, n) => return theirs().filter(|e| is_of(rules, e.def, sort)).count() >= n as usize,
                Cause::Invaded(sort, n) => {
                    let inside = |e: &&Entity| is_of(rules, e.def, sort) && near_base(world, look.mine, e.pos);
                    return theirs().filter(inside).count() >= n as usize;
                }
            };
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
                !matches!(b.stage, Stage::Away(..) | Stage::Out)
                    || b.units.iter().filter_map(|&e| world.entity(e)).any(|e| {
                        rules.def(e.def).jet.is_none()
                            && (rules.def(e.def).fights() || carries(world, e) || hands(rules.def(e.def)))
                            && s.units.iter().any(|&(def, ..)| kind(e.def, def))
                    })
            };
            let at = bands.iter().position(|b| b.squad == i as u16 && lasts(b));
            let joins = |b: &Band| waves.squads[b.squad as usize].task == Task::Join;
            match at {
                None if s.task == Task::Join && bands.iter().any(joins) => {}
                None if wanted(s) => {
                    let can = |def: DefId| self.trainable(look, rules.own(general, def));
                    let whole = s.units.iter().all(|&(def, least, _)| least == 0 || can(def) || !armed(def));
                    // Zero Hour begins no team it can't train all of; a wave's went by less until now.
                    let whole = whole && (s.task != Task::Join || s.units.iter().all(|&(def, ..)| can(def)));
                    if whole && s.units.iter().any(|&(def, ..)| can(def)) {
                        let (units, stage) = (Vec::new(), Stage::Forming(None));
                        bands.push(Band { squad: i as u16, units, stage, dug: [false; 2], trap: None });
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
                Some(k) if s.refills && bands[k].stage == Stage::Ready && wanted(s) => {
                    bands[k].stage = Stage::Forming(None);
                }
                _ => {}
            }
        }
        // Answers first, then the latest wave's, and of those in the order they are listed.
        bands.sort_by_key(|b| match waves.squads[b.squad as usize].cause {
            Cause::Wave(w) => (1, std::cmp::Reverse(w), b.squad),
            _ => (0, std::cmp::Reverse(0), b.squad),
        });
        for e in look.mine.iter().filter(|e| self.fit(world, e)) {
            let gone = rules.def(e.def).jet.is_some();
            if bands
                .iter()
                .any(|b| b.units.contains(&e.id) && !(gone && matches!(b.stage, Stage::Away(..) | Stage::Out)))
            {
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
        // What each can't go without comes before what any would like as well.
        // src: Zero Hour's `AIPlayer::buildSpecificAITeam` puts a team's required units at the head of its orders.
        let mut asked: BTreeMap<(usize, DefId), i64> = BTreeMap::new();
        for least in [true, false] {
            let forming = self.campaign.bands.iter().enumerate();
            for (k, b) in forming.filter(|(_, b)| matches!(b.stage, Stage::Forming(_))) {
                let s = &waves.squads[b.squad as usize];
                // An answer to the enemy comes whole.
                let least = least && matches!(s.cause, Cause::Wave(_));
                for &(def, fewest, most) in s.units {
                    let def = rules.own(general, def);
                    let like = |e: &EntityId| world.entity(*e).is_some_and(|e| rules.kind(e.def) == rules.kind(def));
                    let asked = asked.entry((k, def)).or_default();
                    let want = if least { fewest } else { most } as i64;
                    let mut n = want - b.units.iter().filter(|e| like(e)).count() as i64 - *asked;
                    *asked += n.max(0);
                    if let Some(c) = coming.iter_mut().find(|c| c.0 == def) {
                        let taken = n.min(c.1).max(0);
                        (n, c.1) = (n - taken, c.1 - taken);
                    }
                    if n > 0 {
                        lacking.push((def, n));
                    }
                }
            }
        }
        lacking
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
            world.entities().filter(|e| world.known_foe(me, e) && e.hp > 0 && world.sees(me, e)).collect();
        self.use_charges(world, mine, &seen, out);
        let now = self.now(world, &timing);
        let broke = now.wave.is_some() && !base::earning(world, me, mine);
        if broke && army.is_empty() {
            self.leave_houses(world, mine, out);
            return;
        }
        let signal = self.sets_out(world);
        let mut bands = std::mem::take(&mut self.campaign.bands);
        // Those of no squad stay, unless one that is being trained takes them on or they are its `extra`.
        let spare: Vec<EntityId> = army
            .iter()
            .filter(|e| !bands.iter().any(|b| b.units.contains(&e.id)) && self.fit(world, e))
            .map(|e| e.id)
            .collect();
        // Who is to join the next that attacks does.
        let mut along: Vec<EntityId> = Vec::new();
        // Nobody goes along with who is sent alone.
        let leads = |b: &Band| {
            let s = &waves.squads[b.squad as usize];
            s.task == Task::Attack && !alone(s)
        };
        let attacks = |b: &Band| leads(b) && b.stage == Stage::Ready;
        if signal && bands.iter().any(attacks) {
            let joins = |b: &Band| waves.squads[b.squad as usize].task == Task::Join && b.stage == Stage::Ready;
            for b in bands.extract_if(.., |b| joins(b)) {
                along.extend(b.units);
            }
            if self.extra(world) > 0 {
                along.extend(spare.iter().copied());
            }
        }
        for b in &mut bands {
            let task = waves.squads[b.squad as usize].task;
            let leaves = match task {
                Task::Guard | Task::Join => false,
                Task::Rush | Task::Board => b.stage == Stage::Ready,
                Task::Attack | Task::Raid => b.stage == Stage::Ready && signal,
            };
            if leaves {
                b.stage = Stage::Away(0, None);
                if leads(b) {
                    b.units.append(&mut along);
                }
            }
        }
        self.sally(world, waves, &mut bands, army, home, out);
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
                if waves.loads && s.task == Task::Attack {
                    self.leave_wrecks(world, &units, out);
                    let since = waits.unwrap_or(world.tick());
                    if leg == 0 && world.tick() < since + BOARD && self.load_up(world, &units, out) {
                        b.stage = Stage::Away(0, Some(since));
                        continue;
                    }
                }
                // Who has men along lets them out where the enemy is; they are of the squad then.
                for &c in units.iter().filter(|e| carries(world, e) && !world.rules.def(e.def).fights()) {
                    let near = |e: &&&Entity| e.pos.distance(c.pos) - world.rules.def(e.def).radius <= UNLOAD;
                    let lets_out = world.rules.def(c.def).garrison.is_some_and(|g| !g.fires);
                    if lets_out && seen.iter().filter(|e| !world.rules.def(e.def).flies()).any(|e| near(&e)) {
                        // Who is on the way out already isn't told again.
                        let men: Vec<_> =
                            mine.iter().filter(|m| m.inside == Some(c.id) && m.leaves.is_none()).collect();
                        if !men.is_empty() {
                            b.units.extend(men.iter().map(|m| m.id));
                            out.push(CommandKind::Evacuate { container: c.id });
                        }
                    }
                }
                let (leg, waits) = self.march(world, s, &units, (leg, waits), home, out);
                b.stage = Stage::Away(leg, waits);
            }
        }
        let out_there = |b: &Band| matches!(b.stage, Stage::Away(..) | Stage::Out);
        let gone = |e: &Entity| bands.iter().any(|b| out_there(b) && b.units.contains(&e.id));
        let guards: Vec<&Entity> = army.iter().copied().filter(|e| !gone(e)).collect();
        self.campaign.bands = bands;
        if broke {
            // Nothing left to wait for.
            let idle: Vec<&Entity> = guards.iter().copied().filter(|e| e.order == Order::Idle).collect();
            self.hunt(world, &idle, Prey::Dear, home, out);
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

    /// Guards that go out to the enemy's artillery once there is some between the bases, and stay there.
    /// src: "Guard CZ from Artillery" in SkirmishScripts.scb; the script that is to bring them back runs only once, before that.
    fn sally(
        &self,
        world: &World,
        waves: &Waves,
        bands: &mut [Band],
        army: &[&Entity],
        home: Vec2,
        out: &mut Vec<CommandKind>,
    ) {
        let map = &world.map;
        let enemy = self.enemy(world, home);
        let mut guns = world.entities().filter(|e| {
            let d = world.rules.def(e.def);
            let far = d.weapon().or(d.deploy.map(|s| s.weapon)).is_some_and(|w| w.min_range > Fx::ZERO);
            enemy.is_some() && e.owner == enemy && e.hp > 0 && d.is_unit() && !d.flies() && far && map.contested(e.pos)
        });
        let sallies = |b: &Band| waves.squads[b.squad as usize].sallies;
        let any = guns.next().is_some();
        let middle = || {
            let n = Fx::from_int(map.zone.len().max(1) as i64);
            let sum = map.zone.iter().fold(Vec2::new(Fx::ZERO, Fx::ZERO), |s, &p| s + p);
            if !map.zone.is_empty() {
                return Vec2::new(sum.x / n, sum.y / n);
            }
            let theirs = enemy.and_then(|p| world.start(p)).or_else(|| self.enemy_base(world, home));
            theirs.map_or(home, |s| home.step_toward(s, home.distance(s) / Fx::from_int(2)))
        };
        for b in bands.iter_mut().filter(|b| sallies(b)) {
            if b.stage == Stage::Ready && any {
                b.stage = Stage::Out;
            }
            if b.stage == Stage::Out {
                let idle = army.iter().filter(|e| e.order == Order::Idle && b.units.contains(&e.id));
                let units: Vec<EntityId> = idle.map(|e| e.id).collect();
                if !units.is_empty() {
                    out.push(CommandKind::Guard { units, what: Aim::Point(map.clamp(middle())) });
                }
            }
        }
    }

    /// The men among `units` get into the vehicles among them, as many as there is room for; whether
    /// anybody is still on the way in.
    ///
    /// src: `TEAM_LOAD_TRANSPORTS`, with which Zero Hour's "USA Attack Enemy Base" scripts begin.
    fn load_up(&self, world: &World, units: &[&Entity], out: &mut Vec<CommandKind>) -> bool {
        let bound = |e: &Entity| match e.order {
            Order::Garrison { container } => units.iter().any(|c| c.id == container).then_some(container),
            _ => None,
        };
        let mut boards = units.iter().any(|e| bound(e).is_some());
        let mut men = units.iter().filter(|e| world.rules.def(e.def).can_garrison() && bound(e).is_none());
        for c in units.iter().filter(|c| world.rules.def(c.def).is_unit() && !failing(world, c)) {
            let Some(room) = world.garrison_room(self.player, c.id) else { continue };
            let coming = units.iter().filter(|e| bound(e) == Some(c.id)).count();
            let on: Vec<EntityId> = men.by_ref().take((room as usize).saturating_sub(coming)).map(|e| e.id).collect();
            if !on.is_empty() {
                boards = true;
                out.push(CommandKind::Garrison { units: on, container: c.id });
            }
        }
        boards
    }

    /// Men get out of a vehicle that is nearly done for, and go on with the squad.
    ///
    /// src: Zero Hour's "USA Leave Transports": with less than a quarter of its health.
    fn leave_wrecks(&self, world: &World, units: &[&Entity], out: &mut Vec<CommandKind>) {
        for c in units.iter().filter(|c| failing(world, c)) {
            if !world.occupants(c.id).is_empty() {
                out.push(CommandKind::Evacuate { container: c.id });
            }
        }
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
        let way = squad.side.and_then(|side| self.way(world, home, side)).unwrap_or(&[]);
        let prey = if squad.task == Task::Raid { Prey::Supply } else { squad.prey };
        if squad.task == Task::Board {
            let rest = self.board(world, units, out);
            self.hunt(world, &rest, prey, home, out);
            return (1, None);
        }
        if leg as usize > way.len() {
            self.hunt(world, units, prey, home, out);
            return (leg, None);
        }
        if idle.is_empty() {
            return (leg, waits);
        }
        let middle = middle(units);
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
        self.hunt(world, &idle, prey, home, out);
        (way.len() as u16 + 1, None)
    }

    /// The points of the way round `side` to the enemy.
    fn way<'a>(&self, world: &'a World, home: Vec2, side: Side) -> Option<&'a [Vec2]> {
        let enemy = self.enemy(world, home)?;
        world.map.ways.iter().find(|w| w.to == enemy.0 && w.side == side).map(|w| &w.points[..])
    }

    /// Each of `units` gets into the nearest thing on the map with nobody in it, one into each; returns those for
    /// whom there is none.
    fn board<'a>(&self, world: &World, units: &[&'a Entity], out: &mut Vec<CommandKind>) -> Vec<&'a Entity> {
        let bound = |e: &&Entity| match e.order {
            Order::Garrison { container } if world.crewless(container) => Some(container),
            _ => None,
        };
        let mut taken: Vec<EntityId> = units.iter().filter_map(bound).collect();
        let mut rest = Vec::new();
        for &u in units.iter().filter(|e| bound(e).is_none()) {
            let free = world.entities().filter(|v| world.crewless(v.id) && !taken.contains(&v.id));
            let free = free.filter(|v| {
                world.admits(v.id, u.id)
                    && world.nav.same_area(world.nav.free_point(v.pos), world.nav.free_point(u.pos))
            });
            match free.min_by_key(|v| (v.pos.distance(u.pos), v.id)) {
                Some(v) => {
                    taken.push(v.id);
                    out.push(CommandKind::Garrison { units: vec![u.id], container: v.id });
                }
                None => rest.push(u),
            }
        }
        rest
    }

    /// What `u` lets fall on whom it is over, if it is one who flies and that is ready: its slot.
    fn bomb(&self, world: &World, u: &Entity) -> Option<u8> {
        let d = world.rules.def(u.def);
        let upgrades = &world.player(self.player).upgrades;
        let ready = d.abilities.iter().enumerate().position(|(slot, a)| {
            matches!(a.kind, AbilityKind::Salvo { .. })
                && (a.bought.is_none() || u.fitted)
                && u.ability_at[slot] <= world.tick()
                && a.needs.is_none_or(|n| upgrades.contains(&n))
        });
        ready.filter(|_| d.flies()).map(|slot| slot as u8)
    }

    /// Each of `units` goes for what is worth most to it (`prize`) and near: Zero Hour's hunt sees everything,
    /// and looks for something better every second. Who has a bomb drops it there.
    fn hunt(&self, world: &World, units: &[&Entity], first: Prey, home: Vec2, out: &mut Vec<CommandKind>) {
        let side = world.player(self.player).faction;
        let there = |e: &&Entity| {
            let d = world.rules.def(e.def);
            world.known_foe(self.player, e)
                && e.hp > 0
                && e.inside.is_none()
                && e.sent.is_none()
                && !d.flies()
                && !d.floats
        };
        let prey: Vec<(i64, &Entity)> =
            world.entities().filter(there).map(|e| (prize(world.rules, world.passes_for(e), first, side), e)).collect();
        // Who goes for the same one goes together.
        let mut after: Vec<(EntityId, Vec<&Entity>)> = Vec::new();
        let mut lost: Vec<&Entity> = Vec::new();
        for &u in units {
            let d = world.rules.def(u.def);
            let hits = |t: &Entity| base::guns(d).any(|w| w.harms(world.rules.def(t.def)));
            let score = |&(prize, t): &(i64, &Entity)| {
                let far = t.pos.distance(u.pos);
                ((prize - far.floor_int() / FARTHER).max(1), prize, std::cmp::Reverse((far, t.id)))
            };
            let armed = base::guns(d).next().is_some();
            let Some((_, t)) = prey.iter().filter(|p| !armed || hits(p.1)).max_by_key(|p| score(p)) else {
                lost.push(u);
                continue;
            };
            match after.iter_mut().find(|a| a.0 == t.id) {
                Some(a) => a.1.push(u),
                None => after.push((t.id, vec![u])),
            }
        }
        for (target, units) in after {
            let t = world.entity(target).unwrap();
            if world.attackable(self.player, target) {
                let mut units = units;
                units.retain(|u| {
                    let bomb = self.bomb(world, u);
                    if let Some(slot) = bomb {
                        out.push(CommandKind::Ability { units: vec![u.id], slot, aim: Aim::Point(t.pos) });
                    }
                    bomb.is_none()
                });
                let (armed, others): (Vec<&Entity>, Vec<&Entity>) =
                    units.into_iter().partition(|e| world.rules.def(e.def).fights());
                let units: Vec<EntityId> =
                    armed.iter().filter(|e| e.order != (Order::Attack { target })).map(|e| e.id).collect();
                if !units.is_empty() {
                    out.push(CommandKind::Attack { units, target });
                }
                let others = others.into_iter().filter(|e| e.order == Order::Idle);
                send(world, others, t.pos, out);
                continue;
            }
            // Out of sight: there, fighting whoever is in the way.
            let idle: Vec<&Entity> = units.into_iter().filter(|e| e.order == Order::Idle).collect();
            if !idle.is_empty() {
                let to = stand_off(t.pos, world.rules.def(t.def).radius, middle(&idle));
                send(world, idle.into_iter(), to, out);
            }
        }
        let idle: Vec<&Entity> = lost.into_iter().filter(|e| e.order == Order::Idle).collect();
        if idle.is_empty() {
            return;
        }
        if let Some(to) =
            self.enemy_base(world, home).or_else(|| other_starts(world, self.player, home).first().copied())
        {
            send(world, idle.into_iter(), to, out);
        }
    }
}

/// Whether only one goes in `s`.
fn alone(s: &Squad) -> bool {
    s.units.iter().map(|u| u.2).sum::<u32>() == 1
}

/// Whether `d` does something to the enemy's with its hands that it can be sent out alone for.
fn hands(d: &Def) -> bool {
    d.is_unit()
        && d.armour == Armour::Infantry
        && d.abilities.iter().any(|a| match a.kind {
            AbilityKind::Act { act, .. } => matches!(
                act,
                Act::Charge { .. } | Act::Sabotage { .. } | Act::Unman | Act::Disable { .. } | Act::Steal { .. }
            ),
            _ => false,
        })
        && !d.abilities.iter().any(|a| matches!(a.kind, AbilityKind::Earn { .. }))
}

/// Whether money comes in at the building `d`.
fn earns_there(d: &Def) -> bool {
    d.is_building() && (is_supply(d) || d.income.is_some() || d.garrison.is_some_and(|g| g.earn.is_some()))
}

/// Whether `def` is one of a sort. What Zero Hour's lists name one by one is told by armour and guns here.
fn is_of(rules: &Rules, def: DefId, sort: Sort) -> bool {
    let d = rules.def(def);
    let rolls = d.is_unit() && d.fights() && !d.flies() && !d.floats && d.armour != Armour::Infantry;
    let shoots_up = || base::guns(d).any(|w| w.targets.hits(true));
    match sort {
        Sort::Soldiers => d.is_unit() && d.fights() && d.armour == Armour::Infantry,
        Sort::Tanks => rolls && d.armour == Armour::Heavy,
        Sort::Vehicles => rolls && (d.armour == Armour::Light || shoots_up()),
        Sort::Aircraft => d.is_unit() && d.fights() && d.flies(),
        Sort::Defences => d.role() == Some(BuildingRole::Tunnel) || d.is_battery() && d.blast.is_none(),
    }
}

/// How far off a target has to be to count for one less. src: Zero Hour's `AttackPriorityDistanceModifier`
/// (100 of its units).
pub(super) const FARTHER: i64 = 25;

/// What a squad of `side` on the hunt goes for first. Where the money comes in is last of all, but for who hunts
/// just that.
/// src: the "Tank Priority" sets in Zero Hour's SkirmishScripts.scb, which Normal's and Hard's teams go by, "Supply Lines
/// Priority" and "Power Priority"; what they don't name counts for 1.
fn prize(rules: &Rules, def: DefId, first: Prey, side: Faction) -> i64 {
    let d = rules.def(def);
    let role = d.role();
    let works = [BuildingRole::Factory, BuildingRole::Superweapon];
    let works = role.is_some_and(|r| works.contains(&r));
    match first {
        Prey::Dear => {}
        Prey::Supply => {
            let earns = d.abilities.iter().any(|a| matches!(a.kind, AbilityKind::Earn { .. }));
            return match role {
                _ if d.collector().is_some() || earns => 150,
                _ if earns_there(d) => 148,
                None => 1,
                Some(BuildingRole::PowerPlant) => 35,
                _ if works => 27,
                _ => 26,
            };
        }
        Prey::Power => {
            return match role {
                _ if d.is_constructor() && d.collector().is_none() || d.is_unit() && base::finds(d) => 27,
                None => 1,
                Some(BuildingRole::PowerPlant) if side == Faction::Apa => 32,
                Some(BuildingRole::PowerPlant) => 150,
                Some(BuildingRole::Tunnel) => 29,
                _ if d.is_battery() && d.blast.is_none() => 29,
                Some(BuildingRole::Factory) => 28,
                Some(BuildingRole::Superweapon) => 27,
                Some(BuildingRole::Lab) if base::is_tech(rules, def) => 27,
                _ => 26,
            };
        }
    }
    match d.class {
        Class::Unit { constructor, collector, .. } => match d.armour {
            _ if d.unique || base::finds(d) => 30,
            _ if d.flies() || d.floats => 1,
            _ if collector.is_some() || d.armour == Armour::Infantry => 27,
            _ if constructor || d.armour == Armour::Heavy || d.weapon().is_some_and(|w| w.min_range > Fx::ZERO) => 29,
            _ => 28,
        },
        Class::Building { role, .. } => match role {
            _ if d.is_battery() && d.blast.is_none() => 29,
            BuildingRole::Tunnel => 29,
            BuildingRole::SupplyCenter => 1,
            BuildingRole::Lab if !base::is_tech(rules, def) => 1,
            BuildingRole::PowerPlant | BuildingRole::Factory | BuildingRole::Lab | BuildingRole::Superweapon => 27,
            _ => 26,
        },
        _ => 1,
    }
}

/// Whether it is on its way into a turret or a bunker (`Ai::man_turrets`).
fn posted(world: &World, e: &Entity) -> bool {
    let Order::Garrison { container } = e.order else { return false };
    world.entity(container).is_some_and(|c| base::takes_men(world.rules.def(c.def)))
}

/// Whether it has less than a quarter of its health left.
fn failing(world: &World, e: &Entity) -> bool {
    e.hp as i64 * 4 < world.max_hp(e) as i64
}

/// Whether there is somebody inside `e`, or it is one they shoot from.
fn carries(world: &World, e: &Entity) -> bool {
    !world.ridden(e)
        && world.rules.def(e.def).garrison.is_some_and(|g| g.fires || world.entities().any(|m| m.inside == Some(e.id)))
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
