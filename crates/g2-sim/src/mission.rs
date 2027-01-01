//! Missions: scripted matches. A mission places every side's starting forces itself (no
//! command center and constructor at each start, as a skirmish gives), lists objectives for
//! the player (slot 0, `PLAYER`) and runs triggers that spawn reinforcements and enemy waves,
//! hand out credits, wake an idle enemy seat's AI and say things. The player wins once every
//! objective is done and loses when an objective fails (something to protect is destroyed) or
//! everything they have is.
//!
//! An enemy's units can carry standing orders (`Script`): patrol a loop of points, guard an
//! area, or walk a route of points as a wave; the player's can be a convoy, that drives itself.
//! The mission drives them as squads, once a second, and the seat's AI (if it plays) leaves them
//! alone until their script ends. An enemy seat may be limited to a build list (`Side::builds`),
//! so its AI rebuilds and trains only from that. The difficulty (`Difficulty`) scales the enemy's
//! credits, its waves and the wait between its timed reinforcements, all in one place.
//!
//! Missions are content (`Rules::missions`, written in g2-rules); a match plays one when it
//! starts from `World::with_mission`, and the replay keeps its id and difficulty. Objectives
//! and triggers are checked once a tick, after combat, so what died this tick counts; their
//! state is part of the state hash, only in a mission, so other matches hash as before.

mod seat;

use crate::defs::{BuildingRole, DefId, Faction, GeneralId, Rules, StatusEffect, StatusKind};
use crate::entity::{Entity, EntityId, Order, PlayerId};
use crate::fixed::{Fx, Vec2};
use crate::map::{AiLevel, MapDef, MatchSetup, PlayerSetup};
use crate::world::{Event, TICKS_PER_SECOND, World};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct MissionId(pub u16);

/// The player's seat in every mission; every other seat is an enemy.
pub const PLAYER: PlayerId = PlayerId(0);
/// In place of a seat: a force of nobody's, vehicles left without a crew for whoever gets in first.
pub const NOBODY: u8 = u8::MAX;
/// The team every enemy seat is on when a mission has more than one.
const ENEMY_TEAM: u8 = 1;

/// A patrol or route leg some unit can't finish (stuck, or fighting on and on) is given up
/// after this long, and the squad moves on without waiting for it.
const LEG_TICKS: u32 = 90 * TICKS_PER_SECOND;
/// A guard chasing an enemy keeps at it until it is this far beyond the guarded area's edge itself;
/// then it walks back.
const LEASH: Fx = Fx::from_int(20);
/// A convoy has come to a point when all of it stands this near, and three times its own radius
/// for each: large ships need the room. `LEG_TICKS` after it set out it goes on regardless.
const CONVOY: Fx = Fx::from_int(22);
/// How far beside a wagon its ramps stand (`Action::Ramps`), from middle to middle.
const RAMPS: Fx = Fx::from_int(4);

/// How hard a mission plays. Only the enemy changes, and only in what `Difficulty`'s methods
/// scale: its credits, the size of the forces its triggers spawn, and the wait between its
/// timed reinforcements (`When::Every`). The percentages are placeholders, measured only
/// against the `Normal` AI in the player's seat (`g2-maps/tests/campaign.rs`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub enum Difficulty {
    Easy,
    #[default]
    Normal,
    Hard,
}

impl Difficulty {
    pub const ALL: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard];

    pub fn name(self) -> &'static str {
        match self {
            Difficulty::Easy => "Easy",
            Difficulty::Normal => "Normal",
            Difficulty::Hard => "Hard",
        }
    }

    pub fn from_name(s: &str) -> Option<Difficulty> {
        Difficulty::ALL.into_iter().find(|d| d.name().eq_ignore_ascii_case(s))
    }

    /// An enemy's starting credits, or credits a trigger gives it.
    pub fn credits(self, amount: i64) -> i64 {
        amount * [60, 100, 140][self as usize] / 100
    }

    /// The units of an enemy force a trigger spawns: at least one is always left.
    pub fn count(self, n: u8) -> u8 {
        ((n as u32 * [60, 100, 140][self as usize] + 50) / 100).clamp(1, u8::MAX as u32) as u8
    }

    /// The wait between an enemy's timed reinforcements.
    pub fn period(self, ticks: u32) -> u32 {
        (ticks as u64 * [140, 100, 75][self as usize] / 100).max(1) as u32
    }
}

/// Which campaign a mission belongs to. Each is played in order and has its own end. Two are ours: a
/// war seen from three sides, and the AntiOrcCoalition's, which ends with a film. The original games'
/// are one a side.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Campaign {
    HalfPastZero,
    AntiOrcCoalition,
    Generals(Faction),
    ZeroHour(Faction),
}

#[derive(Debug)]
pub struct Mission {
    /// Stable name the player's progress is saved under.
    pub key: &'static str,
    pub campaign: Campaign,
    pub name: &'static str,
    /// The map, as `g2_maps::resolve` takes it.
    pub map: &'static str,
    /// Read before the mission, on the briefing screen.
    pub briefing: &'static str,
    /// The seats, the player's first.
    pub sides: &'static [Side],
    /// Everything on the map at the start, spawned in this order.
    pub forces: &'static [Force],
    pub objectives: &'static [Objective],
    pub triggers: &'static [Trigger],
}

/// One seat. `ai` plays an enemy seat (`None`: it stands idle, its scripted units aside,
/// until a trigger wakes it with `Action::Wake`); the player's seat is the human's, or the
/// AI's at the level `Mission::setup` is given.
#[derive(Clone, Copy, Debug)]
pub struct Side {
    pub faction: Faction,
    pub credits: i64,
    pub ai: Option<AiLevel>,
    pub general: Option<GeneralId>,
    /// Everything this seat may build and train; `None`: all its faction offers. Its AI
    /// rebuilds and trains from this list only.
    pub builds: Option<&'static [DefId]>,
}

/// Standing orders a mission gives a group of an enemy's armed units.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Script {
    /// None: the seat's AI, if it plays, commands them as any other units.
    Hold,
    /// Loops the points, attack-moving from each to the next and from the last back to the
    /// first, so it fights what it meets on the way; the next leg starts once every unit is
    /// idle again (arrived, or back from a fight).
    Patrol(&'static [(i64, i64)]),
    /// Attack-moves along the points once, as a patrol's legs, then holds (`Hold`).
    Route(&'static [(i64, i64)]),
    /// Holds the area: fights what comes near, and a unit drawn out of it (idle out there, or
    /// more than `LEASH` beyond its edge in a chase) walks back in.
    Guard(Area),
    /// Drives along the points without stopping to fight, together: the next leg starts once all
    /// that are left have come to the point. The player's convoys follow it, armed or not. The
    /// player may order them about as well: whoever is left idle on the way drives on.
    Convoy(&'static [(i64, i64)]),
}

impl Script {
    fn points(self) -> &'static [(i64, i64)] {
        match self {
            Script::Patrol(p) | Script::Route(p) | Script::Convoy(p) => p,
            Script::Hold | Script::Guard(_) => &[],
        }
    }
}

/// `count` entities of `def` for seat `owner`, the first at `at` (whole world units) and the
/// rest in rings around it. A tag names the first one for objectives and triggers, and the
/// force's armed units as a squad for `Action::Order`.
#[derive(Clone, Copy, Debug)]
pub struct Force {
    pub owner: u8,
    pub def: DefId,
    pub at: (i64, i64),
    pub count: u8,
    pub tag: Option<u8>,
    pub script: Script,
}

impl Force {
    pub const fn new(owner: u8, def: DefId, x: i64, y: i64) -> Force {
        Force { owner, def, at: (x, y), count: 1, tag: None, script: Script::Hold }
    }

    pub const fn times(self, count: u8) -> Force {
        Force { count, ..self }
    }

    pub const fn tagged(self, tag: u8) -> Force {
        Force { tag: Some(tag), ..self }
    }

    pub const fn patrol(self, route: &'static [(i64, i64)]) -> Force {
        Force { script: Script::Patrol(route), ..self }
    }

    pub const fn guard(self, area: Area) -> Force {
        Force { script: Script::Guard(area), ..self }
    }

    pub const fn along(self, route: &'static [(i64, i64)]) -> Force {
        Force { script: Script::Route(route), ..self }
    }

    pub const fn convoy(self, route: &'static [(i64, i64)]) -> Force {
        Force { script: Script::Convoy(route), ..self }
    }

    /// Where its entities stand before the map clamps them: the first at `at`, the rest in
    /// rings around it, two world units apart at their edges.
    pub fn points(&self, rules: &Rules) -> impl Iterator<Item = Vec2> {
        let gap = rules.def(self.def).radius * Fx::from_int(2) + Fx::from_int(2);
        let at = Vec2::from_int(self.at.0, self.at.1);
        (0..self.count as u32).map(move |n| if n == 0 { at } else { at + crate::world::around(n - 1, gap) })
    }

    /// This force as a trigger spawns it at `d`: an enemy's scaled, the player's as written.
    pub fn at_difficulty(self, d: Difficulty) -> Force {
        if self.owner == PLAYER.0 { self } else { Force { count: d.count(self.count), ..self } }
    }
}

/// A circle on the map, in whole world units.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Area {
    pub at: (i64, i64),
    pub radius: i64,
}

impl Area {
    pub fn centre(self) -> Vec2 {
        Vec2::from_int(self.at.0, self.at.1)
    }

    pub fn contains(self, p: Vec2) -> bool {
        p.distance(self.centre()) <= Fx::from_int(self.radius)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Objective {
    pub text: &'static str,
    pub goal: Goal,
}

#[derive(Clone, Copy, Debug)]
pub enum Goal {
    /// Seat `owner` has nothing of `what` left.
    DestroyAll { owner: u8, what: What },
    /// The entity tagged `tag` is destroyed, or captured.
    Destroy { tag: u8 },
    /// Everything that starts out tagged `tag` (the first of each force) is destroyed, or captured.
    DestroyEach { tag: u8 },
    /// `need` of the convoy tagged `tag` stand in `area`. With fewer than that left it fails.
    Deliver { tag: u8, area: Area, need: u8 },
    /// The match reaches `ticks`.
    Survive { ticks: u32 },
    /// The entity tagged `tag` must live and stay its owner's: its loss fails the mission. Done with the rest.
    Protect { tag: u8 },
    /// All that is tagged `tag`, nobody's at first, is the player's. The loss of one fails the mission.
    Take { tag: u8 },
    /// The rest is done before the match reaches `ticks`: after that the mission is lost.
    Before { ticks: u32 },
    /// A unit of the player's (the one tagged, if `tag` is set) stands in `area`.
    Reach { area: Area, tag: Option<u8> },
    /// Seat `owner` has neither a unit nor a base building left in `area`.
    Clear { owner: u8, area: Area },
    /// Every wagon that `Action::Ramps` opened under `tag` is full.
    Board { tag: u8 },
    /// The town's opinion of the player (`Opinion`) stays above nothing until all that is tagged
    /// `statues` is destroyed. Each one that falls raises it, and so does the player's first `tower`.
    Opinion { statues: u8, tower: DefId },
    /// No unit of seat `owner`'s gets to one of the `exits`. Done once the match has reached `after`
    /// and none of them is left. Until `radios` the player hears where each of them is.
    Stop { owner: u8, exits: &'static [Area], after: u32, radios: u32 },
    /// No superweapon of seat `owner`'s is at work: without power, or gone.
    Outage { owner: u8 },
}

impl Goal {
    /// Whether it holds until the rest is done, rather than being done itself.
    fn lasts(self) -> bool {
        matches!(self, Goal::Protect { .. } | Goal::Before { .. })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum What {
    /// Base buildings: not a civilian building held, nor a bunker a unit turned into.
    Buildings,
    Units,
    Everything,
}

/// Carries out `then` in order, the first tick `when` holds: once, or for `When::Every` and
/// `When::Between`, as often as it says.
#[derive(Clone, Copy, Debug)]
pub struct Trigger {
    pub when: When,
    pub then: &'static [Action],
}

impl Trigger {
    /// Whether it only sends the player somebody: those come as often on every difficulty.
    fn helps(&self) -> bool {
        let mut spawned = self.then.iter().filter_map(|a| match a {
            Action::Spawn { forces, .. } => Some(*forces),
            _ => None,
        });
        spawned.clone().next().is_some() && spawned.all(|f| f.iter().all(|f| f.owner == PLAYER.0))
    }
}

#[derive(Clone, Copy, Debug)]
pub enum When {
    /// On this tick.
    At(u32),
    /// A unit of seat `player` stands in `area`.
    Entered { player: u8, area: Area },
    /// The entity tagged so is destroyed, or captured.
    Destroyed(u8),
    /// Objective `n` is done.
    Done(u8),
    /// The player holds a civilian building in `area`: somebody of theirs is inside.
    Held(Area),
    /// At least `n` of all that starts out tagged `tag` are destroyed, or captured.
    Fallen { tag: u8, n: u8 },
    /// The town's opinion of the player (`Goal::Opinion`) is below that, and not yet settled.
    Disliked(u8),
    /// Train `train` stands at that station of its line.
    Stopped { train: u8, station: u8 },
    /// `ticks` after objective `done` was.
    After { done: u8, ticks: u32 },
    /// Every `every` ticks (scaled by the difficulty, unless it only helps the player) once objective `done` is, `times` times in all,
    /// until objective `until` is done too.
    Between { done: u8, until: u8, every: u32, times: u16 },
    /// Timed reinforcements: at `from`, then every `every` ticks (scaled by the difficulty,
    /// `Difficulty::period`, unless it only helps the player), `times` times in all, and only while the entity tagged
    /// `while_alive` (a gate, a depot) stands, if one is named.
    Every { from: u32, every: u32, times: u16, while_alive: Option<u8> },
}

#[derive(Clone, Copy, Debug)]
pub enum Action {
    /// Spawns `forces` on open ground (an enemy's scaled by the difficulty). Their armed units
    /// with a script of their own follow it; the rest, with a `route`, attack-move along it
    /// together as one squad (`Script::Route`) at the slowest one's pace.
    Spawn { forces: &'static [Force], route: &'static [(i64, i64)] },
    /// A message on the player's screen.
    Say(&'static str),
    /// Credits for seat `player` (an enemy's scaled by the difficulty).
    Credits { player: u8, amount: i64 },
    /// The squads tagged `tag` take up `script`, from its first point.
    Order { tag: u8, script: Script },
    /// An idle enemy seat's AI starts playing at `level`: from here on it builds, trains and
    /// attacks as in a skirmish, with what the seat has (and `Side::builds`).
    Wake { player: u8, level: AiLevel },
    /// Sends the train, which waits on a line that ends, to that station of it.
    Train { train: u8, station: u8 },
    /// Puts ramps (`def`, the player's) up at those cars of the train where it stands, for units to
    /// get in by (`Goal::Board`). They stay behind when it leaves.
    Ramps { train: u8, cars: &'static [u8], def: DefId, tag: u8 },
    /// Whoever got in by the ramps tagged so gets out where those cars of the train stand now.
    Unload { train: u8, cars: &'static [u8], tag: u8 },
    /// The player gets their side's power of that name, if they haven't bought it, and one more use
    /// of it at `at`.
    Strike { power: &'static str, at: (i64, i64) },
    /// Seat `player` has the upgrade of that name from now on, as if it had researched it.
    Upgrade { player: u8, name: &'static str },
    /// What stands about tagged `tag` without an owner is seat `player`'s from now on.
    Join { tag: u8, player: u8 },
    /// Every building seat `player` has stops for `ticks`, as under an electromagnetic pulse: its
    /// defences, its power and what it trains.
    Stun { player: u8, ticks: u32 },
    /// Seat `player` fires its superweapon, if it has one ready, at the dearest lot of the player's
    /// that it sees in `area`. The rest of the time it waits.
    Fire { player: u8, area: Area },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Active,
    Done,
    Failed,
}

/// A group of an enemy's armed units the mission drives by its `script`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Squad {
    /// The force tag it was spawned with, for `Action::Order`.
    pub tag: Option<u8>,
    pub owner: PlayerId,
    pub script: Script,
    /// Its live units; the fallen are dropped once a second.
    pub units: Vec<EntityId>,
    /// Patrol and route: the index of the point the next leg goes to.
    pub leg: u16,
    /// The tick the current leg was ordered.
    pub since: u32,
}

/// What a town thinks of the player, out of `Opinion::MOST` (`Goal::Opinion`): it falls by itself,
/// the faster the better it is. The figures are those of Zero Hour's Coburg.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opinion {
    pub points: u8,
    /// The tick it last fell, or began.
    pub since: u32,
    /// How many statues it has been raised for, and whether for a tower.
    pub fallen: u8,
    pub tower: bool,
}

impl Opinion {
    pub const MOST: u8 = 100;

    fn new(d: Difficulty) -> Opinion {
        let points = [60, 50, 40][d as usize];
        Opinion { points, since: 0, fallen: 0, tower: false }
    }

    /// What one statue is worth.
    fn statue(d: Difficulty) -> u8 {
        [40, 22, 15][d as usize]
    }

    /// The seconds until it falls by another point.
    fn lasts(self) -> u32 {
        const SECONDS: [(u8, u32); 9] =
            [(70, 3), (60, 4), (50, 5), (40, 7), (30, 9), (20, 12), (15, 15), (10, 20), (5, 30)];
        SECONDS.iter().find(|s| self.points >= s.0).map_or(60, |s| s.1)
    }

    fn raise(&mut self, by: u8) {
        self.points = (self.points + by).min(Opinion::MOST);
    }
}

/// A mission in play. Everything but `said` is part of the state hash.
#[derive(Clone, Debug)]
pub struct Run {
    pub id: MissionId,
    pub def: &'static Mission,
    pub difficulty: Difficulty,
    /// Per objective, in the mission's order.
    pub objectives: Vec<Status>,
    /// Per objective: the tick it was done. Follows from the rest, so it isn't hashed.
    pub done_at: Vec<Option<u32>>,
    /// Per trigger: how many times it has fired.
    pub fired: Vec<u16>,
    /// Tagged entities, in spawn order.
    pub tags: Vec<(u8, EntityId)>,
    /// Squads with standing orders, in spawn order.
    pub squads: Vec<Squad>,
    /// What the town thinks of the player, in a mission with `Goal::Opinion`.
    pub opinion: Option<Opinion>,
    /// `Some(true)` won, `Some(false)` lost.
    pub result: Option<bool>,
    /// Every message said, with its tick. Output only: nothing reads it back.
    pub said: Vec<(u32, &'static str)>,
}

impl Run {
    /// The entity tagged `tag`, while it lives.
    pub fn tagged(&self, tag: u8) -> Option<EntityId> {
        self.tags.iter().find(|&&(t, _)| t == tag).map(|&(_, e)| e)
    }
}

impl Mission {
    /// The match this mission is played as: its seats, the player's played by `player` (a
    /// human for `None`), the enemies by their own AI levels (or idle). With two enemies or more
    /// they are one team, so they fight only the player. The difficulty is applied when the match
    /// starts (`World::with_mission`).
    pub fn setup(&self, map: MapDef, seed: u64, player: Option<AiLevel>) -> MatchSetup {
        let players = self
            .sides
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let ai = if i == PLAYER.0 as usize { player } else { s.ai };
                PlayerSetup {
                    faction: s.faction,
                    starting_credits: s.credits,
                    ai,
                    general: s.general,
                    team: if i != PLAYER.0 as usize && self.sides.len() > 2 { ENEMY_TEAM } else { 0 },
                    start: None,
                    colour: None,
                }
            })
            .collect();
        MatchSetup { map, seed, players, options: Default::default() }
    }

    /// Where each side first stands: the first force placed for it, or brought in later. Its
    /// start, where the map has none for it.
    pub fn homes(&self) -> Vec<Option<Vec2>> {
        let later = self.triggers.iter().flat_map(|t| t.then).flat_map(|a| match *a {
            Action::Spawn { forces, .. } => forces,
            _ => &[],
        });
        let first = |i| {
            let mut all = self.forces.iter().chain(later.clone());
            all.find(|f| f.owner as usize == i).map(|f| Vec2::from_int(f.at.0, f.at.1))
        };
        (0..self.sides.len()).map(first).collect()
    }

    /// Whether `setup` seats this mission's sides: one player per side, of its faction.
    pub fn seats(&self, setup: &[PlayerSetup]) -> bool {
        setup.len() == self.sides.len() && setup.iter().zip(self.sides).all(|(p, s)| p.faction == s.faction)
    }
}

impl World {
    /// The mission in play, if any.
    pub fn mission(&self) -> Option<&Run> {
        self.mission.as_ref()
    }

    /// Whether unit `id` follows a mission script, so its seat's AI leaves it alone.
    pub fn scripted(&self, id: EntityId) -> bool {
        self.mission
            .as_ref()
            .is_some_and(|m| m.squads.iter().any(|s| s.script != Script::Hold && s.units.contains(&id)))
    }

    /// Spawns the mission's starting forces; called once, from `with_mission`. Their scripts
    /// start on the first second's update, once the grid stands.
    pub(crate) fn start_mission(&mut self, id: MissionId, difficulty: Difficulty) {
        let def = &self.rules.missions[id.0 as usize];
        let mut run = Run {
            id,
            def,
            difficulty,
            objectives: vec![Status::Active; def.objectives.len()],
            done_at: vec![None; def.objectives.len()],
            fired: vec![0; def.triggers.len()],
            tags: Vec::new(),
            squads: Vec::new(),
            opinion: def
                .objectives
                .iter()
                .any(|o| matches!(o.goal, Goal::Opinion { .. }))
                .then(|| Opinion::new(difficulty)),
            result: None,
            said: Vec::new(),
        };
        for f in def.forces {
            self.spawn_force(f, false, &mut run);
        }
        // The setup holds the mission's own credits; the difficulty scales the enemy's here,
        // so the replay's setup stays the mission's.
        for p in self.players.iter_mut().skip(1) {
            p.credits = difficulty.credits(p.credits);
        }
        self.mission = Some(run);
    }

    /// Spawns `f`, recording its tag and, for a script, its armed units as a squad; returns the
    /// entities and that squad's index. `live` (from a trigger) places units on free ground and
    /// announces them as produced; the starting forces go exactly where the mission puts them,
    /// before any grid exists.
    fn spawn_force(&mut self, f: &Force, live: bool, run: &mut Run) -> (Vec<EntityId>, Option<usize>) {
        let owner = PlayerId(f.owner);
        let d = self.rules.def(f.def);
        if f.owner == NOBODY {
            let left = f.points(self.rules).collect::<Vec<_>>().into_iter().map(|at| {
                let (hp, at) = (d.hp, self.map.clamp(at));
                self.entities.spawn(|id| Entity { owner: None, ..Self::blank_entity(id, f.def, hp, at) })
            });
            let left: Vec<EntityId> = left.collect();
            run.tags.extend(f.tag.iter().flat_map(|&t| left.iter().map(move |&id| (t, id))));
            return (left, None);
        }
        let mut out = Vec::with_capacity(f.count as usize);
        for at in f.points(self.rules) {
            let at = self.map.clamp(at);
            let at = if live && d.is_unit() { self.grid_of(d).0.free_point(at) } else { at };
            let id = self.spawn_owned(f.def, owner, at);
            if live && d.is_unit() {
                self.events.push(Event::Produced { player: owner, def: f.def, at });
            }
            out.push(id);
        }
        if let (Some(tag), Some(&first)) = (f.tag, out.first()) {
            run.tags.push((tag, first));
        }
        let led = d.is_unit() && (d.weapon().is_some() || matches!(f.script, Script::Convoy(_)));
        let squad = (led && f.script != Script::Hold).then(|| {
            run.squads.push(Squad {
                tag: f.tag,
                owner,
                script: f.script,
                units: out.clone(),
                leg: 0,
                since: self.tick,
            });
            run.squads.len() - 1
        });
        (out, squad)
    }

    /// Checks objectives, then fires triggers, then drives the squads (once a second), then
    /// settles the result. Runs after combat and before defeat, so what was destroyed this tick
    /// (hp ≤ 0) counts as gone.
    pub(crate) fn update_mission(&mut self) {
        let Some(mut run) = self.mission.take() else { return };
        if run.result.is_none() {
            self.listen(&run);
            self.judge(&mut run);
            self.check_objectives(&mut run);
            for (i, t) in run.def.triggers.iter().enumerate() {
                let limit = match t.when {
                    When::Every { times, .. } | When::Between { times, .. } => times,
                    _ => 1,
                };
                if run.fired[i] < limit && self.holds(&run, t, run.fired[i]) {
                    run.fired[i] += 1;
                    for a in t.then {
                        self.act(&mut run, *a);
                    }
                }
            }
            if self.tick.is_multiple_of(TICKS_PER_SECOND) {
                for s in &mut run.squads {
                    self.drive(s);
                }
                if self.is_ai(PLAYER) {
                    self.board(&mut run);
                    self.sweep(&mut run);
                    self.seize(&run);
                }
            }
            // The player is out when they surrender or nothing of theirs is left standing.
            let beaten = self.players[PLAYER.0 as usize].defeated
                || !self.entities.iter().any(|e| {
                    let d = self.rules.def(e.def);
                    let holds_out = d.is_base() || (d.is_unit() && !d.is_support_jet() && d.speed() > Fx::ZERO);
                    e.owner == Some(PLAYER) && e.hp > 0 && holds_out
                });
            let failed = beaten || run.objectives.contains(&Status::Failed);
            let all_done =
                run.def.objectives.iter().zip(&run.objectives).all(|(o, s)| *s == Status::Done || o.goal.lasts());
            if failed {
                run.result = Some(false);
            } else if all_done && !run.objectives.is_empty() {
                run.result = Some(true);
                for (o, s) in run.def.objectives.iter().zip(run.objectives.iter_mut()) {
                    if o.goal.lasts() {
                        *s = Status::Done;
                    }
                }
            }
            // The losing side is out, as a surrender: its assets go in this tick's cleanup.
            if let Some(won) = run.result {
                for i in 0..self.players.len() {
                    let out = if won { i != PLAYER.0 as usize } else { i == PLAYER.0 as usize };
                    if out && !self.players[i].defeated {
                        self.players[i].defeated = true;
                        self.stats[i].defeated_at = Some(self.tick);
                    }
                }
            }
        }
        self.mission = Some(run);
    }

    /// Where car `car` of train `train` is.
    fn car_at(&self, train: u8, car: u8) -> crate::train::Car {
        let along = self.trains()[train as usize].along;
        self.map.trains[train as usize].cars_at(along).nth(car as usize).unwrap()
    }

    /// Gives squad `s` its next orders, by its script. Orders are set directly, as a wave's
    /// spawn sets them: the mission is the seat's script, not a player, so nothing is logged.
    fn drive(&mut self, s: &mut Squad) {
        s.units.retain(|&u| self.entities.get(u).is_some_and(|e| e.hp > 0));
        if s.units.is_empty() {
            return;
        }
        let points = s.script.points();
        match s.script {
            Script::Hold => {}
            Script::Patrol(_) | Script::Route(_) => {
                let idle = s.units.iter().all(|&u| self.entities.get(u).unwrap().order == Order::Idle);
                if !idle && self.tick < s.since + LEG_TICKS {
                    return;
                }
                if s.leg as usize >= points.len() {
                    // A route walked to its end: the seat's AI (or its guard) takes over.
                    s.script = Script::Hold;
                    return;
                }
                let (x, y) = points[s.leg as usize];
                self.attack_move(&s.units, Vec2::from_int(x, y));
                s.leg += 1;
                if matches!(s.script, Script::Patrol(_)) && s.leg as usize == points.len() {
                    s.leg = 0;
                }
                s.since = self.tick;
            }
            Script::Convoy(_) => {
                let Some(&(x, y)) = points.get(s.leg as usize) else { return };
                let to = Vec2::from_int(x, y);
                let there = |w: &World, u: EntityId| {
                    let e = w.entities.get(u).unwrap();
                    e.pos.distance(to) <= CONVOY + w.rules.def(e.def).radius * Fx::from_int(3)
                };
                if self.tick - s.since >= LEG_TICKS || s.units.iter().all(|&u| there(self, u)) {
                    s.leg += 1;
                    s.since = self.tick;
                    if let Some(&(x, y)) = points.get(s.leg as usize) {
                        self.drive_on(&s.units, Vec2::from_int(x, y));
                    }
                    return;
                }
                let idle = |&u: &EntityId| self.entities.get(u).unwrap().order == Order::Idle && !there(self, u);
                let behind: Vec<EntityId> = s.units.iter().copied().filter(idle).collect();
                if !behind.is_empty() {
                    self.drive_on(&behind, to);
                }
            }
            Script::Guard(area) => {
                let reach = Fx::from_int(area.radius) + LEASH;
                let mut back: Vec<EntityId> = Vec::new();
                let mut walk: Vec<EntityId> = Vec::new();
                for &u in &s.units {
                    let e = self.entities.get(u).unwrap();
                    match e.order {
                        Order::Idle if !area.contains(e.pos) => back.push(u),
                        // By where it is itself, and further out than it goes for what it sees from inside
                        // (`world::ACQUIRE`): measured at its target, it turned back from one who waits out
                        // there, saw him again from the middle, and so on for ever.
                        Order::AttackMove { engaged: Some(_), .. } | Order::Attack { .. }
                            if e.pos.distance(area.centre()) > reach =>
                        {
                            walk.push(u)
                        }
                        _ => {}
                    }
                }
                // Out of it and idle: back in, fighting on the way. Dragged off by a chase:
                // back without stopping to fight, so the chase ends.
                if !back.is_empty() {
                    self.attack_move(&back, area.centre());
                }
                if !walk.is_empty() {
                    self.drive_on(&walk, area.centre());
                }
            }
        }
    }

    /// `units` go to `to` together, in formation, at the slowest one's pace, and fight nobody.
    fn drive_on(&mut self, units: &[EntityId], to: Vec2) {
        let pace = self.group_pace(units);
        for (u, dest) in self.formation(units, to) {
            let e = self.entities.get_mut(u).unwrap();
            e.order = Order::Move { target: dest, pace };
            e.home = None;
        }
    }

    /// `units` attack-move to `to` together, in formation, at the slowest one's pace.
    fn attack_move(&mut self, units: &[EntityId], to: Vec2) {
        let pace = self.group_pace(units);
        for (u, dest) in self.formation(units, to) {
            let e = self.entities.get_mut(u).unwrap();
            e.order = Order::AttackMove { dest, pace, engaged: None };
            e.home = None;
        }
    }

    /// Whether the entity tagged `tag` stands, still with the seat it was placed for: a building
    /// captured is lost to its side as surely as one destroyed.
    fn alive(&self, run: &Run, tag: u8) -> bool {
        run.tagged(tag).is_some_and(|id| self.kept(run, tag, id))
    }

    /// Whether `id`, tagged `tag`, stands, still with the seat it was placed for.
    fn kept(&self, run: &Run, tag: u8, id: EntityId) -> bool {
        let spawned = run.def.triggers.iter().flat_map(|t| t.then).flat_map(|a| match a {
            Action::Spawn { forces, .. } => *forces,
            _ => &[],
        });
        let owner = run.def.forces.iter().chain(spawned).find(|f| f.tag == Some(tag)).map(|f| PlayerId(f.owner));
        self.entities.get(id).is_some_and(|e| e.hp > 0 && e.owner == owner)
    }

    /// What is left of the convoy tagged `tag`, and how many of those stand in `area`; `None`
    /// before it has set out.
    fn convoy(&self, run: &Run, tag: u8, area: Area) -> Option<(usize, usize)> {
        let mut squads = run.squads.iter().filter(|s| s.tag == Some(tag)).peekable();
        squads.peek()?;
        let left: Vec<_> =
            squads.flat_map(|s| &s.units).filter_map(|&u| self.entities.get(u)).filter(|e| e.hp > 0).collect();
        Some((left.len(), left.iter().filter(|e| area.contains(e.pos)).count()))
    }

    /// How far objective `i` of the mission in play is, for one that counts: done, of how many.
    pub fn objective_count(&self, i: usize) -> Option<(usize, usize)> {
        let run = self.mission.as_ref()?;
        match run.def.objectives.get(i)?.goal {
            Goal::DestroyEach { tag } => Some(self.fallen(run, tag)),
            Goal::Opinion { .. } => run.opinion.map(|o| (o.points as usize, Opinion::MOST as usize)),
            Goal::Take { tag } => {
                let all = run.tags.iter().filter(|t| t.0 == tag);
                let ours = |t: &&(u8, EntityId)| self.entities.get(t.1).is_some_and(|e| e.owner == Some(PLAYER));
                Some((all.clone().filter(ours).count(), all.count()))
            }
            Goal::Deliver { tag, area, need } => {
                Some((self.convoy(run, tag, area).map_or(0, |c| c.1.min(need as usize)), need as usize))
            }
            Goal::Board { tag } => {
                let mut ramps = run.tags.iter().filter(|t| t.0 == tag).map(|t| t.1).peekable();
                ramps.peek()?;
                let (mut taken, mut all) = (0, 0);
                for r in ramps {
                    let places = self.rules.def(self.entities.get(r)?.def).garrison?.capacity as usize;
                    taken += places - self.garrison_room(PLAYER, r)? as usize;
                    all += places;
                }
                Some((taken, all))
            }
            _ => None,
        }
    }

    /// The ticks left for objective `i` of the mission in play, if it has to be done by then.
    pub fn objective_left(&self, i: usize) -> Option<u32> {
        match self.mission.as_ref()?.def.objectives.get(i)?.goal {
            Goal::Before { ticks } => Some(ticks.saturating_sub(self.tick)),
            _ => None,
        }
    }

    /// Whether a live unit of `player` (or the entity tagged `tag`) stands in `area`.
    fn in_area(&self, run: &Run, player: PlayerId, area: Area, tag: Option<u8>) -> bool {
        match tag {
            Some(t) => {
                run.tagged(t).and_then(|id| self.entities.get(id)).is_some_and(|e| e.hp > 0 && area.contains(e.pos))
            }
            None => self.entities.iter().any(|e| {
                e.owner == Some(player) && e.hp > 0 && self.rules.def(e.def).is_unit() && area.contains(e.pos)
            }),
        }
    }

    /// Of all that starts out tagged `tag`: how many are destroyed or captured, and how many there were.
    fn fallen(&self, run: &Run, tag: u8) -> (usize, usize) {
        let all = run.tags.iter().filter(|t| t.0 == tag);
        (all.clone().filter(|t| !self.kept(run, tag, t.1)).count(), all.count())
    }

    /// Seat `owner`'s units that are out on the map.
    fn units_of(&self, owner: u8) -> impl Iterator<Item = &Entity> {
        self.entities.iter().filter(move |e| {
            let d = self.rules.def(e.def);
            e.owner == Some(PlayerId(owner)) && e.hp > 0 && d.is_unit() && !d.is_support_jet() && e.inside.is_none()
        })
    }

    /// `Action::Fire`. What of its own stands beside the target counts against it.
    fn fire(&mut self, seat: PlayerId, area: Area) {
        let least = 1_500;
        let launcher = |p: &crate::defs::Power| {
            p.requires.is_some_and(|r| self.rules.def(r).role() == Some(BuildingRole::Superweapon))
        };
        let all = self.powers_of(seat);
        let found = all.into_iter().enumerate().find_map(|(i, p)| Some((i as u8, p.filter(launcher)?)));
        let Some((slot, power)) = found.filter(|f| self.power_wait(seat, f.0) == Some(0)) else { return };
        let there = self.entities.iter().filter(|e| e.hp > 0 && e.inside.is_none() && !self.aloft(e));
        let (theirs, ours): (Vec<&Entity>, Vec<&Entity>) =
            there.filter(|e| e.owner.is_some_and(|o| o.0 < NOBODY)).partition(|e| e.owner == Some(PLAYER));
        let worth = |all: &[&Entity], at: Vec2| {
            let near = all.iter().filter(|e| e.pos.distance(at) <= power.circle);
            near.map(|e| self.rules.def(e.def).cost.credits).sum::<i64>()
        };
        let at = theirs
            .iter()
            .filter(|e| area.contains(e.pos) && self.sees(seat, e))
            .map(|e| (worth(&theirs, e.pos) - worth(&ours, e.pos), e.pos))
            .filter(|t| t.0 >= least)
            .max_by_key(|&(w, p)| (w, p.x, p.y));
        if let Some((_, at)) = at {
            let _ = self.use_power(seat, slot, at);
        }
    }

    /// Whoever must not get out and has the radio on is heard, and seen (`Goal::Stop`).
    fn listen(&mut self, run: &Run) {
        if !self.tick.is_multiple_of(TICKS_PER_SECOND) {
            return;
        }
        for (o, s) in run.def.objectives.iter().zip(&run.objectives) {
            let Goal::Stop { owner, radios, .. } = o.goal else { continue };
            if *s == Status::Active && self.tick < radios {
                let heard: Vec<EntityId> = self.units_of(owner).map(|e| e.id).collect();
                for id in heard {
                    self.bug(PLAYER, id, 2 * TICKS_PER_SECOND);
                }
            }
        }
    }

    /// The town makes up its mind about the player.
    fn judge(&self, run: &mut Run) {
        let goals = run.def.objectives.iter().zip(&run.objectives);
        let goal = goals.filter(|g| *g.1 == Status::Active).find_map(|(o, _)| match o.goal {
            Goal::Opinion { statues, tower } => Some((statues, tower)),
            _ => None,
        });
        let (Some((statues, tower)), Some(mut o)) = (goal, run.opinion) else { return };
        let fallen = self.fallen(run, statues).0 as u8;
        for _ in o.fallen..fallen {
            o.raise(Opinion::statue(run.difficulty));
        }
        o.fallen = o.fallen.max(fallen);
        let built = |e: &Entity| e.owner == Some(PLAYER) && e.def == tower && e.hp > 0 && e.construction.is_none();
        if !o.tower && self.entities.iter().any(built) {
            o.tower = true;
            o.raise(10);
        }
        if self.tick >= o.since + o.lasts() * TICKS_PER_SECOND {
            o.points = o.points.saturating_sub(1);
            o.since = self.tick;
        }
        run.opinion = Some(o);
    }

    fn check_objectives(&self, run: &mut Run) {
        for (i, o) in run.def.objectives.iter().enumerate() {
            if run.objectives[i] != Status::Active {
                continue;
            }
            let now = match o.goal {
                Goal::DestroyAll { owner, what } => {
                    let left = self.entities.iter().any(|e| {
                        let d = self.rules.def(e.def);
                        let unit = d.is_unit() && !d.is_support_jet();
                        let counts = match what {
                            What::Buildings => d.is_base(),
                            What::Units => unit,
                            What::Everything => d.is_base() || unit,
                        };
                        e.owner == Some(PlayerId(owner)) && e.hp > 0 && counts
                    });
                    (!left).then_some(Status::Done)
                }
                Goal::Destroy { tag } => (!self.alive(run, tag)).then_some(Status::Done),
                Goal::DestroyEach { tag } => {
                    let left = run.tags.iter().any(|&(t, id)| t == tag && self.kept(run, tag, id));
                    (!left).then_some(Status::Done)
                }
                Goal::Deliver { tag, area, need } => match self.convoy(run, tag, area) {
                    Some((_, there)) if there >= need as usize => Some(Status::Done),
                    Some((left, _)) if left < need as usize => Some(Status::Failed),
                    _ => None,
                },
                Goal::Survive { ticks } => (self.tick >= ticks).then_some(Status::Done),
                Goal::Protect { tag } => (!self.alive(run, tag)).then_some(Status::Failed),
                Goal::Take { tag } => {
                    let mut all = run.tags.iter().filter(|t| t.0 == tag).map(|t| self.entities.get(t.1));
                    match all.clone().all(|e| e.is_some_and(|e| e.hp > 0)) {
                        false => Some(Status::Failed),
                        true => all.all(|e| e.is_some_and(|e| e.owner == Some(PLAYER))).then_some(Status::Done),
                    }
                }
                Goal::Before { ticks } => (self.tick >= ticks).then_some(Status::Failed),
                Goal::Reach { area, tag } => self.in_area(run, PLAYER, area, tag).then_some(Status::Done),
                Goal::Clear { owner, area } => {
                    let left = self.entities.iter().any(|e| {
                        let d = self.rules.def(e.def);
                        e.owner == Some(PlayerId(owner))
                            && e.hp > 0
                            && area.contains(e.pos)
                            && (d.is_unit() || d.is_base())
                    });
                    (!left).then_some(Status::Done)
                }
                Goal::Board { tag } => {
                    let mut ramps = run.tags.iter().filter(|t| t.0 == tag).peekable();
                    let full = ramps.peek().is_some() && ramps.all(|t| self.garrison_room(PLAYER, t.1) == Some(0));
                    full.then_some(Status::Done)
                }
                Goal::Stop { owner, exits, after, .. } => {
                    if self.units_of(owner).any(|e| exits.iter().any(|x| x.contains(e.pos))) {
                        Some(Status::Failed)
                    } else {
                        (self.tick >= after && self.units_of(owner).next().is_none()).then_some(Status::Done)
                    }
                }
                Goal::Outage { owner } => {
                    let big = |e: &&Entity| self.rules.def(e.def).role() == Some(BuildingRole::Superweapon);
                    let mut all = self.entities.iter().filter(|e| e.owner == Some(PlayerId(owner))).filter(big);
                    (self.tick > 1 && !all.any(|e| e.hp > 0 && e.works(self.rules))).then_some(Status::Done)
                }
                Goal::Opinion { statues, .. } => {
                    let (fallen, all) = self.fallen(run, statues);
                    match run.opinion {
                        _ if fallen == all => Some(Status::Done),
                        Some(o) if o.points == 0 => Some(Status::Failed),
                        _ => None,
                    }
                }
            };
            if let Some(s) = now {
                run.objectives[i] = s;
                run.done_at[i] = (s == Status::Done).then_some(self.tick);
            }
        }
    }

    /// Whether `when` holds now, for a trigger that has fired `fired` times.
    fn holds(&self, run: &Run, t: &Trigger, fired: u16) -> bool {
        let wait = |e: u32| if t.helps() { e } else { run.difficulty.period(e) } as u64;
        match t.when {
            When::At(t) => self.tick >= t,
            When::Entered { player, area } => self.in_area(run, PlayerId(player), area, None),
            When::Destroyed(tag) => !self.alive(run, tag),
            When::Fallen { tag, n } => self.fallen(run, tag).0 >= n as usize,
            When::Disliked(below) => {
                let settled =
                    |g: (&Objective, &Status)| matches!(g.0.goal, Goal::Opinion { .. }) && *g.1 != Status::Active;
                run.opinion.is_some_and(|o| o.points < below)
                    && !run.def.objectives.iter().zip(&run.objectives).any(settled)
            }
            When::Done(n) => run.objectives.get(n as usize) == Some(&Status::Done),
            When::After { done, ticks } => {
                run.done_at.get(done as usize).copied().flatten().is_some_and(|t| self.tick >= t + ticks)
            }
            When::Between { done, until, every, .. } => {
                let since = run.done_at.get(done as usize).copied().flatten();
                let due = |t: u32| self.tick as u64 >= t as u64 + wait(every) * (fired as u64 + 1);
                since.is_some_and(due) && run.objectives.get(until as usize) != Some(&Status::Done)
            }
            When::Held(area) => self.entities.iter().any(|e| {
                let role = self.rules.def(e.def).role();
                e.owner == Some(PLAYER) && role == Some(crate::defs::BuildingRole::Civilian) && area.contains(e.pos)
            }),
            When::Stopped { train, station } => self.at_station(train as usize, station as usize),
            When::Every { from, every, while_alive, .. } => {
                let due = from as u64 + wait(every) * fired as u64;
                self.tick as u64 >= due && while_alive.is_none_or(|t| self.alive(run, t))
            }
        }
    }

    fn act(&mut self, run: &mut Run, a: Action) {
        let d = run.difficulty;
        match a {
            Action::Say(text) => run.said.push((self.tick, text)),
            Action::Credits { player, amount } => {
                let amount = if player == PLAYER.0 { amount } else { d.credits(amount) };
                self.players[player as usize].credits += amount;
            }
            Action::Spawn { forces, route } => {
                let mut wave: Vec<EntityId> = Vec::new();
                for f in forces {
                    let (ids, squad) = self.spawn_force(&f.at_difficulty(d), true, run);
                    match squad {
                        Some(i) => {
                            let mut s = run.squads[i].clone();
                            self.drive(&mut s);
                            run.squads[i] = s;
                        }
                        None => wave.extend(ids.into_iter().filter(|&id| {
                            let d = self.rules.def(self.entities.get(id).unwrap().def);
                            d.is_unit() && d.weapon().is_some()
                        })),
                    }
                }
                if route.is_empty() || wave.is_empty() {
                    return;
                }
                let owner = self.entities.get(wave[0]).unwrap().owner.unwrap();
                let mut s =
                    Squad { tag: None, owner, script: Script::Route(route), units: wave, leg: 0, since: self.tick };
                self.drive(&mut s);
                run.squads.push(s);
            }
            Action::Order { tag, script } => {
                for i in 0..run.squads.len() {
                    if run.squads[i].tag == Some(tag) {
                        let mut s = run.squads[i].clone();
                        (s.script, s.leg, s.since) = (script, 0, self.tick);
                        // A new leg starts at once, whatever the squad was doing.
                        for &u in &s.units {
                            if let Some(e) = self.entities.get_mut(u) {
                                e.order = Order::Idle;
                            }
                        }
                        self.drive(&mut s);
                        run.squads[i] = s;
                    }
                }
            }
            Action::Train { train, station } => self.send_train(train as usize, station as usize),
            Action::Ramps { train, cars, def, tag } => {
                for &c in cars {
                    // Beside the car, on the inside of the line's bend: clear of the rails.
                    let car = self.car_at(train, c);
                    let along = car.front - car.back;
                    let aside = Vec2::new(-along.y, along.x).scale(RAMPS / along.length().max(Fx::ONE));
                    let at = self.map.clamp(car.middle() + aside);
                    let at = if self.map.walkable(at) { at } else { self.map.clamp(car.middle() - aside) };
                    let ramp = self.spawn_owned(def, PLAYER, at);
                    self.entities.get_mut(ramp).unwrap().hull = along.bearing();
                    run.tags.push((tag, ramp));
                }
            }
            Action::Unload { train, cars, tag } => {
                let ramps: Vec<EntityId> = run.tags.iter().filter(|t| t.0 == tag).map(|t| t.1).collect();
                for (&c, ramp) in cars.iter().zip(ramps) {
                    let at = self.map.clamp(self.car_at(train, c).middle());
                    if let Some(e) = self.entities.get_mut(ramp) {
                        e.pos = at;
                        self.evacuate(ramp);
                        self.entities.despawn(ramp);
                    }
                }
                run.tags.retain(|t| t.0 != tag);
            }
            Action::Strike { power, at } => {
                let at = Vec2::from_int(at.0, at.1);
                let p = self.player(PLAYER);
                let all = self.rules.support_powers(p.faction, p.general);
                let Some(slot) = all.iter().position(|p| p.name == power) else { return };
                if self.power_in(PLAYER, slot as u8).is_none()
                    && let Some(science) = all[slot].science
                {
                    self.learn(PLAYER, science);
                }
                if let Some(power) = self.power_in(PLAYER, slot as u8) {
                    self.look_at_strike(PLAYER, &power, at);
                    let _ = self.call(PLAYER, slot as u8, &power, at);
                }
            }
            Action::Fire { player, area } => self.fire(PlayerId(player), area),
            // An AI already playing keeps what it has learnt; a second trigger may wake it too.
            Action::Wake { player, level } => {
                self.ai[player as usize].get_or_insert_with(|| crate::ai::Ai::new(PlayerId(player), level, true));
            }
            Action::Upgrade { player, name } => {
                let id = self.rules.upgrades.iter().position(|u| u.name == name);
                let id = id.map(|i| crate::defs::UpgradeId(i as u16));
                if let Some(id) = id.filter(|id| !self.player(PlayerId(player)).upgrades.contains(id)) {
                    self.finish_research(PlayerId(player), id);
                }
            }
            Action::Join { tag, player } => {
                let all: Vec<EntityId> = run.tags.iter().filter(|t| t.0 == tag).map(|t| t.1).collect();
                for id in all {
                    if self.entities.get(id).is_some_and(|e| e.hp > 0 && e.owner.is_none()) {
                        self.hand_over(id, Some(PlayerId(player)));
                    }
                }
            }
            Action::Stun { player, ticks } => {
                let (tick, rules) = (self.tick, self.rules);
                let stun = StatusEffect { kind: StatusKind::Stun, percent: 0, ticks };
                let theirs = |e: &&mut Entity| e.owner == Some(PlayerId(player)) && rules.def(e.def).is_building();
                self.entities.iter_mut().filter(theirs).for_each(|e| e.add_status(stun, tick));
            }
        }
    }
}

/// Checks a mission's content against the rules and its map: seats exist, every force
/// stands on walkable ground inside the map, buildings don't overlap each other or terrain,
/// every tag and objective a goal or trigger names exists, every script's points (patrols,
/// routes, guarded areas) lie on open ground clear of the mission's buildings, only an
/// enemy's armed units carry a script, every squad an order names exists, and only an idle
/// seat is woken. Tests run it on every shipped mission.
pub fn validate(rules: &Rules, m: &Mission, map: &MapDef) -> Result<(), String> {
    let seats = m.sides.len();
    // A map of the original campaigns has no starts, and needs none.
    if seats < 2 || seats > if map.spawns.len() < 2 { 8 } else { map.spawns.len() } {
        return Err(format!("{}: {seats} sides", m.name));
    }
    if m.sides[PLAYER.0 as usize].builds.is_some() {
        return Err(format!("{}: the player builds what their faction offers", m.name));
    }
    for (i, s) in m.sides.iter().enumerate() {
        let wrong = s.builds.unwrap_or(&[]).iter().find(|&&d| rules.def(d).faction.is_some_and(|f| f != s.faction));
        if let Some(&d) = wrong {
            return Err(format!("{}: seat {i} may build {}, not its faction's", m.name, rules.def(d).name));
        }
    }
    let actions = || m.triggers.iter().flat_map(|t| t.then);
    let all_forces = m.forces.iter().chain(actions().flat_map(|a| match a {
        Action::Spawn { forces, .. } => *forces,
        _ => &[],
    }));
    // What stands on the map from the start: supply piles, derricks and their like, and houses.
    let statics: Vec<(Vec2, Fx)> = map
        .supply_piles
        .iter()
        .map(|&(p, _)| (p, rules.def(rules.supply_pile()).radius))
        .chain(map.tech.iter().map(|t| (t.at, rules.def(rules.tech(t.kind)).radius)))
        .collect();
    let clear = |p: Vec2, r: Fx, of: &[(Vec2, Fx)]| of.iter().all(|&(q, qr)| q.distance(p) >= qr + r);
    let off_houses = |p: Vec2, r: Fx| map.civilians.iter().all(|h| h.distance(p) >= r);
    // Buildings first, so units are checked against every one of them.
    let mut buildings: Vec<(Vec2, Fx)> = Vec::new();
    for f in all_forces.clone().filter(|f| rules.def(f.def).is_building()) {
        let d = rules.def(f.def);
        let at = Vec2::from_int(f.at.0, f.at.1);
        let r = d.radius;
        let inside = at.x - r >= Fx::ZERO && at.y - r >= Fx::ZERO && at.x + r <= map.width && at.y + r <= map.height;
        let room = clear(at, r, &buildings) && clear(at, r, &statics) && off_houses(at, r);
        if !inside || !room || map.terrain_within(at, r) || f.count != 1 {
            return Err(format!("{}: {} at {:?} can't stand there", m.name, d.name, f.at));
        }
        buildings.push((at, r));
    }
    // A unit starts clear of every building's footprint by the pathfinder's clearance, so it
    // never starts on a blocked cell; so does every point a script sends units to.
    let blocked: Vec<(Vec2, Fx)> =
        buildings.iter().chain(&statics).map(|&(p, r)| (p, r + Fx::from_int(crate::nav::CLEARANCE))).collect();
    let open = |(x, y): (i64, i64)| {
        let p = Vec2::from_int(x, y);
        map.contains(p)
            && map.walkable(p)
            && clear(p, Fx::ZERO, &blocked)
            && off_houses(p, Fx::from_int(crate::nav::CLEARANCE))
    };
    let there = |q: (i64, i64), floats: bool| if floats { map.wet(Vec2::from_int(q.0, q.1)) } else { open(q) };
    let script_ok = |s: Script, floats: bool| match s {
        Script::Hold => true,
        Script::Patrol(p) => p.len() >= 2 && p.iter().all(|&q| there(q, floats)),
        Script::Route(p) | Script::Convoy(p) => !p.is_empty() && p.iter().all(|&q| there(q, floats)),
        Script::Guard(a) => a.radius > 0 && there(a.at, floats),
    };
    let mut tags = Vec::new();
    let mut squads = Vec::new();
    let ramps = |t: u8| actions().any(|a| matches!(*a, Action::Ramps { tag, .. } if tag == t));
    let halts = |train: u8, station: u8| {
        map.trains.get(train as usize).is_some_and(|t| t.open && (station as usize) < t.stations.len())
    };
    let has_cars = |train: u8, cars: &[u8]| {
        map.trains.get(train as usize).is_some_and(|t| cars.iter().all(|&c| (c as usize) < t.cars.len()))
    };
    for f in all_forces {
        let d = rules.def(f.def);
        // Nobody's: vehicles without a crew, and buildings that wait for somebody.
        let left = f.owner == NOBODY && d.armour != crate::defs::Armour::Infantry;
        if f.owner as usize >= seats && !left || f.count == 0 || left && f.script != Script::Hold {
            return Err(format!("{}: force {:?}", m.name, f));
        }
        if !left && d.faction.is_some_and(|fa| fa != m.sides[f.owner as usize].faction) {
            return Err(format!("{}: {} for a {:?} seat", m.name, d.name, m.sides[f.owner as usize].faction));
        }
        if d.is_unit() {
            for p in f.points(rules) {
                let there = if d.floats { map.wet(p) } else { map.walkable(p) };
                if !map.contains(p) || !there || !clear(p, d.radius, &blocked) {
                    return Err(format!("{}: a {} of {:?} lands off open ground at {p:?}", m.name, d.name, f.at));
                }
            }
        }
        if f.script != Script::Hold {
            let convoy = matches!(f.script, Script::Convoy(_));
            let able = d.is_unit() && (convoy || d.weapon().is_some() && f.owner != PLAYER.0);
            if !able || !script_ok(f.script, d.floats) {
                return Err(format!("{}: the script of {} at {:?}: {:?}", m.name, d.name, f.at, f.script));
            }
            squads.extend(f.tag);
        }
        tags.extend(f.tag);
    }
    let tag_ok = |t: u8| tags.contains(&t);
    for o in m.objectives {
        let ok = match o.goal {
            Goal::Destroy { tag } | Goal::DestroyEach { tag } | Goal::Protect { tag } => tag_ok(tag),
            Goal::Take { tag } => {
                let mut all = m.forces.iter().filter(|f| f.tag == Some(tag)).peekable();
                all.peek().is_some()
                    && all.all(|f| f.owner == NOBODY && matches!(rules.def(f.def).role(), Some(BuildingRole::Tech(_))))
            }
            Goal::Before { ticks } => ticks > 0,
            // As many as are needed set out, all at once.
            Goal::Deliver { tag, area, need } => {
                let mut convoys = m.forces.iter().chain(actions().flat_map(|a| match a {
                    Action::Spawn { forces, .. } => *forces,
                    _ => &[],
                }));
                need > 0
                    && area.radius > 0
                    && convoys.any(|f| {
                        let last = f.script.points().last().map(|&(x, y)| Vec2::from_int(x, y));
                        f.tag == Some(tag)
                            && matches!(f.script, Script::Convoy(_))
                            && f.count >= need
                            && last.is_some_and(|p| area.contains(p))
                    })
            }
            Goal::Reach { tag, area } => tag.is_none_or(tag_ok) && map.walkable(area.centre()),
            Goal::DestroyAll { owner, .. } => (owner as usize) < seats && owner != PLAYER.0,
            Goal::Survive { .. } => true,
            Goal::Clear { owner, area } => {
                let enemy = (owner as usize) < seats && owner != PLAYER.0;
                enemy && m.forces.iter().any(|f| f.owner == owner && area.contains(Vec2::from_int(f.at.0, f.at.1)))
            }
            Goal::Board { tag } => ramps(tag),
            Goal::Stop { owner, exits, .. } => {
                (owner as usize) < seats && owner != PLAYER.0 && !exits.is_empty() && exits.iter().all(|x| x.radius > 0)
            }
            Goal::Outage { owner } => {
                let big = |f: &Force| rules.def(f.def).role() == Some(BuildingRole::Superweapon);
                owner != PLAYER.0 && m.forces.iter().any(|f| f.owner == owner && big(f))
            }
            Goal::Opinion { statues, tower } => tag_ok(statues) && rules.def(tower).is_building(),
        };
        if !ok {
            return Err(format!("{}: objective {:?}", m.name, o.text));
        }
    }
    for t in m.triggers {
        let ok = match t.when {
            When::Destroyed(tag) => tag_ok(tag),
            When::Fallen { tag, n } => n > 0 && m.forces.iter().filter(|f| f.tag == Some(tag)).count() >= n as usize,
            When::Disliked(below) => {
                below <= Opinion::MOST && m.objectives.iter().any(|o| matches!(o.goal, Goal::Opinion { .. }))
            }
            When::Done(n) | When::After { done: n, .. } => (n as usize) < m.objectives.len(),
            When::Entered { player, .. } => (player as usize) < seats,
            When::At(_) => true,
            When::Between { done, until, every, times } => {
                let n = m.objectives.len();
                (done as usize) < n && (until as usize) < n && every > 0 && times > 0
            }
            When::Held(area) => map.civilians.iter().any(|h| area.contains(h.at)),
            When::Stopped { train, station } => halts(train, station),
            When::Every { every, times, while_alive, .. } => every > 0 && times > 0 && while_alive.is_none_or(tag_ok),
        };
        if !ok {
            return Err(format!("{}: trigger {:?}", m.name, t.when));
        }
    }
    for a in actions() {
        let ok = match *a {
            // A route drives an enemy's wave: the player's reinforcements are theirs to command.
            Action::Spawn { forces, route } => {
                let way = |f: &Force| route.iter().all(|&q| there(q, rules.def(f.def).floats));
                forces.iter().all(way) && (route.is_empty() || forces.iter().all(|f| f.owner != PLAYER.0))
            }
            Action::Order { tag, script } => {
                squads.contains(&tag) && (script_ok(script, false) || script_ok(script, true))
            }
            Action::Wake { player, .. } => {
                player != PLAYER.0 && m.sides.get(player as usize).is_some_and(|s| s.ai.is_none())
            }
            Action::Fire { player, area } => {
                player != PLAYER.0 && (player as usize) < seats && area.radius > 0 && map.contains(area.centre())
            }
            Action::Credits { player, .. } | Action::Stun { player, .. } => (player as usize) < seats,
            Action::Upgrade { player, name } => {
                (player as usize) < seats && rules.upgrades.iter().any(|u| u.name == name)
            }
            Action::Join { tag, player } => {
                let mut all = m.forces.iter().filter(|f| f.tag == Some(tag)).peekable();
                (player as usize) < seats && all.peek().is_some() && all.all(|f| f.owner == NOBODY)
            }
            Action::Say(_) => true,
            Action::Train { train, station } => halts(train, station),
            Action::Ramps { train, cars, def, .. } => has_cars(train, cars) && rules.def(def).garrison.is_some(),
            Action::Unload { train, cars, tag } => has_cars(train, cars) && ramps(tag),
            Action::Strike { power, at } => {
                map.contains(Vec2::from_int(at.0, at.1)) && rules.support.iter().any(|p| p.1.name == power)
            }
        };
        if !ok {
            return Err(format!("{}: action {a:?}", m.name));
        }
    }
    if m.objectives.iter().all(|o| o.goal.lasts()) {
        return Err(format!("{}: nothing to do but protect: it can't be won", m.name));
    }
    Ok(())
}
