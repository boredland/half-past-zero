//! Bridge between the deterministic `g2_sim::World` and Bevy. The sim owns all game state;
//! Bevy only mirrors it for rendering and turns input into `CommandKind`s.

use bevy::prelude::*;
use g2_maps::MapFile;
use g2_rules::rules;
use g2_sim::{CommandKind, MapDef, MatchSetup, PlayerId, PlayerSetup, TICKS_PER_SECOND, World};

#[derive(Resource)]
pub struct Sim {
    pub world: World,
    pub setup: MatchSetup,
    /// Sim ticks per fixed step: 0 = paused, 1 = normal, up to 8× fast-forward.
    pub speed: u32,
    /// The parsed source map when playing an imported Generals / Zero Hour map; terrain, roads,
    /// water and trees are drawn from it. `None` for the built-in procedural map.
    pub source: Option<MapFile>,
    /// How the buildings on `source` are drawn.
    pub town: crate::town::Town,
    /// Draw the local player's fog of war. Off (`--reveal`) shows everything, for watching.
    pub fog: bool,
    /// Each player's index into `models::TEAM_PALETTE` (index = player).
    pub teams: Vec<usize>,
    /// Orders given since the sound last acknowledged them (drained every frame by `audio`).
    pub unheard_orders: u32,
    /// What `set_retaliation` last told the sim.
    pub retaliates: Option<bool>,
    /// The unit that answers the latest order and whether it was an attack, for the
    /// alpha's voice responses (drained by `audio`).
    pub answering: Option<(g2_sim::EntityId, bool)>,
    /// The kind of the local player's newest unit, which announces itself (drained by
    /// `audio`).
    pub rolled_out: Option<g2_sim::DefId>,
    /// A unit the player just selected, which answers (drained by `audio`).
    pub selected: Option<g2_sim::EntityId>,
    /// The player this client controls and sees through (0 unless joined over the network).
    pub local: PlayerId,
    /// A network match: orders go through the lockstep and the sim steps in time with the
    /// other player's machine. `None` for a match on this machine alone.
    pub online: Option<crate::net::Online>,
    /// A replay being watched: its orders are already in the world, and ours do nothing.
    pub playback: Option<Playback>,
    /// The building whose Sell button was pressed once; a second press sells it.
    pub selling: Option<g2_sim::EntityId>,
    /// The sheet generals' points are spent on is open.
    pub points_open: bool,
    /// The constructor whose menu shows the fake buildings instead of the real ones.
    pub fakes: Option<g2_sim::EntityId>,
    /// Vehicles coming out of their factories.
    pub exits: crate::leave::Exits,
    /// Who is held by a phone and not by a discharge.
    pub feeds: crate::fx::Feeds,
    /// The ground as it is drawn: the map's, levelled under buildings.
    pub land: crate::terrain::Land,
}

/// The replay behind a match being watched.
pub struct Playback {
    /// The tick it was recorded up to.
    pub length: u32,
    pub hashes: Vec<(u32, u64)>,
    /// The match left the recorded one: the replay is another version's.
    pub strayed: bool,
}

impl Sim {
    pub fn new(map: MapDef, source: Option<MapFile>, seed: u64, players: impl Into<Vec<PlayerSetup>>) -> Sim {
        Sim::start(MatchSetup { map, seed, players: players.into(), options: Default::default() }, source, None)
    }

    /// A match of mission `id` (`g2_sim::mission`) at `difficulty` on its own map, the local
    /// player in its player seat; `player` hands that seat to the AI (watching, headless shots).
    pub fn mission(
        id: g2_sim::MissionId,
        difficulty: g2_sim::mission::Difficulty,
        player: Option<g2_sim::AiLevel>,
        seed: u64,
    ) -> Result<Sim, String> {
        let m = rules().mission(id);
        let source =
            if m.map.contains(':') { Some(g2_maps::load_file_named(&g2_maps::vendored_root(), m.map)?) } else { None };
        let map = match &source {
            Some(file) => file.to_map_def(m.map),
            None => g2_maps::resolve(m.map)?,
        };
        Ok(Sim::start(m.setup(map, seed, player), source, Some((id, difficulty))))
    }

    pub(crate) fn start(
        setup: MatchSetup,
        source: Option<MapFile>,
        mission: Option<(g2_sim::MissionId, g2_sim::mission::Difficulty)>,
    ) -> Sim {
        let teams = crate::models::team_slots(setup.players.iter().map(|p| (p.faction, p.colour)));
        let size = Vec2::new(setup.map.width.to_f32(), setup.map.height.to_f32());
        let town = crate::town::Town::of(source.as_ref());
        Sim {
            land: crate::terrain::Land::new(size, source.as_ref(), &town),
            fog: setup.options.fog != g2_sim::Fog::Off,
            world: World::begin(&setup, rules(), mission),
            setup,
            speed: 1,
            town,
            source,
            teams,
            unheard_orders: 0,
            retaliates: None,
            answering: None,
            rolled_out: None,
            selected: None,
            local: PlayerId(0),
            online: None,
            playback: None,
            selling: None,
            points_open: false,
            fakes: None,
            exits: default(),
            feeds: default(),
        }
    }

    /// One tick of the world, with what the picture keeps of it.
    pub fn step(&mut self) {
        self.world.step();
        self.exits.observe(&self.world);
        self.feeds.observe(&self.world);
        self.level();
    }

    /// Levels the ground under what the local player has come to see since the last time.
    pub fn level(&mut self) {
        self.land.follow(&self.world, self.source.as_ref(), self.local, self.fog);
    }

    /// Whether the replay being watched has been shown to its end (or has gone astray).
    pub fn playback_over(&self) -> bool {
        self.playback.as_ref().is_some_and(|p| p.strayed || self.world.tick() >= p.length)
    }

    /// Team colour of `player`.
    pub fn team_color(&self, player: PlayerId) -> Color {
        crate::models::TEAM_PALETTE[self.teams[player.0 as usize]]
    }

    /// The local player's powers by slot (`World::powers_of`).
    pub fn powers(&self) -> Vec<Option<g2_sim::defs::Power>> {
        self.world.powers_of(self.local)
    }

    /// Ticks until the local player can use `slot` (0: now); `None` for an empty slot.
    pub fn power_wait(&self, slot: u8) -> Option<u32> {
        self.world.power_wait(self.local, slot)
    }

    /// Whether the local player can aim the power in `slot` now: it is ready, or at work and
    /// goes where it is sent.
    pub fn can_aim(&self, slot: u8) -> bool {
        self.power_wait(slot) == Some(0) || self.world.redirects(self.local, slot)
    }

    /// Whether the local player sees `e` right now: own entities always, what is nobody's once
    /// its spot is explored, enemies only where visible,
    /// and a stealthed enemy only while one of their detectors has it or it just fired. With
    /// the fog off every enemy shows, stealthed or not.
    pub fn sees(&self, e: &g2_sim::Entity) -> bool {
        let v = self.world.vision(self.local);
        !self.fog
            || match e.owner {
                Some(_) => self.world.sees(self.local, e),
                None => v.is_explored(e.pos),
            }
    }

    /// Whether `e` is drawn: what the local player sees, plus enemy buildings it remembers,
    /// but no unit inside a building or vehicle (the container stands for it), nor the middle of a mob. Buildings don't
    /// move, so a remembered one stands where it was seen. One destroyed out of sight stays
    /// drawn as a ghost (`view::sync_entities`) until the spot is seen again.
    pub fn shows(&self, e: &g2_sim::Entity) -> bool {
        e.about() && (self.sees(e) || self.remembers(e.id) || self.guise(e).is_some())
    }

    /// What an enemy unit in disguise passes for with the local player.
    fn guise(&self, e: &g2_sim::Entity) -> Option<g2_sim::DefId> {
        e.disguise.and_then(|_| if self.sees(e) { None } else { self.world.seen_as(self.local, e) })
    }

    /// Whether the local player takes `e` for something else.
    pub fn fooled_by(&self, e: &g2_sim::Entity) -> bool {
        self.guise(e).is_some()
    }

    /// Whether `e` is an enemy's, as far as the local player knows: not a house whose holders
    /// keep quiet about it.
    pub fn theirs(&self, e: &g2_sim::Entity) -> bool {
        self.world.hostile(self.local, e.owner) && !self.keeps_quiet(e)
    }

    /// Whether `e` is a house that looks empty to the local player and isn't.
    pub fn keeps_quiet(&self, e: &g2_sim::Entity) -> bool {
        self.fog && self.world.secret(self.local, e)
    }

    /// Whose `e` looks to be and what: one in disguise passes for a unit of the side that has such,
    /// the local player's own if that is theirs. A fake building looks like a real one to everybody
    /// (`knows_fake`).
    pub fn looks(&self, e: &g2_sim::Entity) -> (g2_sim::DefId, Option<g2_sim::PlayerId>) {
        if self.keeps_quiet(e) {
            return (e.def, None);
        }
        let Some(def) = self.guise(e) else { return (self.world.passes_for(e), e.owner) };
        let side = self.world.rules.def(def).faction;
        let has = |p: &g2_sim::PlayerId| Some(self.world.player(*p).faction) == side;
        let all = (0..self.world.players().len() as u8).map(g2_sim::PlayerId);
        (def, Some([self.local].into_iter().chain(all).find(has).unwrap_or(self.local)))
    }

    /// Whether `e` is a fake building and the local player's own side's or nobody's, who know it for one.
    pub fn knows_fake(&self, e: &g2_sim::Entity) -> bool {
        self.world.rules.def(e.def).fakes.is_some() && !self.world.hostile(self.local, e.owner)
    }

    /// Whether the local player's fog still remembers entity `id` (an enemy building, possibly
    /// since destroyed). Always false with the fog off.
    pub fn remembers(&self, id: g2_sim::EntityId) -> bool {
        self.fog && self.world.vision(self.local).memory.contains_key(&id)
    }

    /// The local player's fog cells for drawing, row-major on the sim's fog grid: 0 never
    /// explored, 1 explored but not visible now, 2 visible. All 2 with the fog off.
    pub fn fog_states(&self, out: &mut Vec<u8>) {
        let v = self.world.vision(self.local);
        out.clear();
        out.extend((0..v.h).flat_map(|y| (0..v.w).map(move |x| (x, y))).map(|(x, y)| match v.cell_state(x, y) {
            _ if !self.fog => 2,
            (_, true) => 2,
            (true, false) => 1,
            (false, false) => 0,
        }));
    }

    /// Whether a computer plays the local player's side, and someone only watches.
    pub fn spectating(&self) -> bool {
        self.world.is_ai(self.local)
    }

    /// Whether the spot `at` is in sight.
    pub fn sees_spot(&self, at: g2_sim::Vec2) -> bool {
        !self.fog || self.world.vision(self.local).is_visible(at)
    }

    /// Whether it is winter on the map: snow lies on what stands there.
    pub fn snowy(&self) -> bool {
        self.source.as_ref().is_some_and(MapFile::snowy)
    }

    /// Whether the local player has explored world point `(x, z)` (always, with the fog off).
    pub fn explored_at(&self, x: f32, z: f32) -> bool {
        let v = self.world.vision(self.local);
        let c = g2_sim::fog::CELL as f32;
        let (cx, cy) = ((x / c).floor() as i32, (z / c).floor() as i32);
        !self.fog || ((0..v.w).contains(&cx) && (0..v.h).contains(&cy) && v.cell_state(cx, cy).0)
    }

    /// Players with 5,000 credits and no general; the second is always the AI. Shared by the
    /// client's test modules.
    #[cfg(test)]
    pub fn players(factions: [g2_sim::Faction; 2], spectate: bool) -> [PlayerSetup; 2] {
        [
            PlayerSetup {
                faction: factions[0],
                starting_credits: 5_000,
                ai: spectate.then_some(g2_sim::AiLevel::Easy),
                general: None,
                team: 0,
                start: None,
                colour: None,
            },
            PlayerSetup {
                faction: factions[1],
                starting_credits: 5_000,
                ai: Some(g2_sim::AiLevel::Easy),
                general: None,
                team: 0,
                start: None,
                colour: None,
            },
        ]
    }

    pub fn order(&mut self, kind: CommandKind) {
        if self.world.is_ai(self.local) || self.playback.is_some() {
            return;
        }
        let what = if let CommandKind::Under(k) = &kind { k } else { &kind };
        self.answering = match what {
            CommandKind::Move { units, .. } => units.first().map(|&u| (u, false)),
            CommandKind::Attack { units, .. }
            | CommandKind::AttackMove { units, .. }
            | CommandKind::AttackGround { units, .. }
            | CommandKind::ForceAttack { units, .. } => units.first().map(|&u| (u, true)),
            _ => self.answering,
        };
        match &mut self.online {
            Some(net) => net.order(kind),
            None => {
                self.world.submit(self.local, kind);
            }
        }
        self.unheard_orders += 1;
    }

    /// Tells the sim what the settings say about striking back, where it does otherwise. No order anyone
    /// would hear.
    pub fn set_retaliation(&mut self, on: bool) {
        let spectates = self.world.is_ai(self.local) || self.playback.is_some();
        if spectates || on == self.retaliates.unwrap_or(!self.world.player(self.local).forgiving) {
            return;
        }
        self.retaliates = Some(on);
        let kind = CommandKind::Retaliate { on };
        match &mut self.online {
            Some(net) => net.order(kind),
            None => {
                self.world.submit(self.local, kind);
            }
        }
    }

    /// Whether the sim may take its next step: always off the network; online, once the other
    /// player's orders for it are in. `first`: the first step of this fixed update.
    pub fn may_step(&mut self, first: bool) -> bool {
        match &mut self.online {
            Some(net) => net.ready(&mut self.world, &self.setup, first),
            None => true,
        }
    }

    /// Writes the match so far as a replay that `g2-tools verify` can re-simulate.
    pub fn save_replay(&self, path: &str) -> std::io::Result<()> {
        std::fs::write(path, self.world.replay(&self.setup).encode())
    }

    /// Rendered height of what units stand on at world `(x, z)`: the imported map's terrain or
    /// bridge deck, or 0 on the built-in map. The sim itself is flat; this only places models
    /// and the cursor.
    pub fn ground_y(&self, x: f32, z: f32) -> f32 {
        self.surface(x, z, self.land.levelled(Vec2::new(x, z)))
    }

    /// How high a `d` would stand at `p`, facing `facing`.
    pub fn floor(&self, d: &g2_sim::Def, p: g2_sim::Vec2, facing: g2_sim::Angle) -> f32 {
        let Some(source) = self.source.as_ref().filter(|_| !d.shore) else { return self.to_world(p).y };
        self.land.floor(source, &crate::terrain::Foot::of(d, None, p, facing))
    }

    /// The same before the latest `changes` to the ground.
    pub fn ground_before(&self, changes: &[crate::terrain::Change], x: f32, z: f32) -> f32 {
        self.surface(x, z, self.land.before(changes, Vec2::new(x, z)))
    }

    fn surface(&self, x: f32, z: f32, levelled: Option<f32>) -> f32 {
        self.deck_y(x, z).unwrap_or_else(|| self.beneath(x, z, levelled))
    }

    fn beneath(&self, x: f32, z: f32, levelled: Option<f32>) -> f32 {
        let Some(m) = &self.source else { return 0.0 };
        let ground = levelled.unwrap_or_else(|| m.ground_y(x, z));
        m.water_over(x, z, ground).unwrap_or(ground)
    }

    /// How high the deck of a bridge that stands is over world `(x, z)`.
    pub fn deck_y(&self, x: f32, z: f32) -> Option<f32> {
        let m = self.source.as_ref().filter(|m| !m.bridges.is_empty())?;
        let stands = |k: usize| self.world.bridge(k as u16).is_none_or(|b| !b.down);
        m.decks_y(x, z).find(|d| stands(d.0)).map(|d| d.1)
    }

    /// The height of the ground or the water there, under a bridge or not.
    pub fn floor_y(&self, x: f32, z: f32) -> f32 {
        self.beneath(x, z, self.land.levelled(Vec2::new(x, z)))
    }

    /// The height one stands at there, `under` the deck above or on top.
    pub fn level_y(&self, x: f32, z: f32, under: bool) -> f32 {
        if under { self.floor_y(x, z) } else { self.ground_y(x, z) }
    }

    /// The height of what `p` is on or over: the deck there, unless it is well below that.
    pub fn below(&self, p: Vec3) -> f32 {
        match self.deck_y(p.x, p.z) {
            Some(deck) if p.y < deck - DECK => self.floor_y(p.x, p.z),
            Some(deck) => deck,
            None => self.floor_y(p.x, p.z),
        }
    }

    /// Sim position → rendered position, `under` the bridge there or on it.
    pub fn spot(&self, p: g2_sim::Vec2, under: bool) -> Vec3 {
        let p = to_world(p);
        p.with_y(self.level_y(p.x, p.z, under))
    }

    /// Where `e` stands.
    pub fn foot(&self, e: &g2_sim::Entity) -> Vec3 {
        self.spot(e.pos, self.world.beneath(e))
    }

    /// Height of the water at world `(x, z)`, where there is some: what boats are drawn on, a bridge above
    /// them or not.
    pub fn water_y(&self, x: f32, z: f32) -> Option<f32> {
        let map = self.source.as_ref()?;
        match self.land.levelled(Vec2::new(x, z)) {
            Some(ground) => map.water_over(x, z, ground),
            None => map.water_y(x, z),
        }
    }

    /// Whether what stands at `p` stands on open water: no crater, no scorch, no wreck stays there.
    pub fn over_water(&self, p: g2_sim::Vec2) -> bool {
        let (x, z) = (p.x.to_f32(), p.y.to_f32());
        self.water_y(x, z).is_some_and(|y| self.ground_y(x, z) <= y)
    }

    /// The way a shore building at `p` is turned: its slip to the water it launches boats into, by a
    /// quarter at a time, as the box it stands on is square to the map.
    pub fn quay(&self, d: &g2_sim::Def, p: g2_sim::Vec2) -> Quat {
        let Some(to) = d.shore.then(|| self.world.slipway(d, p)).flatten() else { return Quat::IDENTITY };
        let quarter = std::f32::consts::FRAC_PI_2;
        let yaw = (to.x - p.x).to_f32().atan2((to.y - p.y).to_f32());
        Quat::from_rotation_y((yaw / quarter).round() * quarter)
    }

    /// Sim position → rendered position on the ground.
    pub fn to_world(&self, p: g2_sim::Vec2) -> Vec3 {
        let flat = to_world(p);
        Vec3::new(flat.x, self.ground_y(flat.x, flat.z), flat.z)
    }
}

/// Fixed-point sim position → Bevy world on the flat sim plane (sim x → +X, sim y → +Z, Y = 0).
/// Use `Sim::to_world` to place things on the rendered terrain.
pub fn to_world(p: g2_sim::Vec2) -> Vec3 {
    Vec3::new(p.x.to_f32(), 0.0, p.y.to_f32())
}

/// Bevy ground point → sim position, snapped to whole world units. Snapping keeps recorded
/// commands independent of float rounding in the camera ray.
pub fn to_sim(p: Vec3) -> g2_sim::Vec2 {
    g2_sim::Vec2::from_int(p.x.round() as i64, p.z.round() as i64)
}

/// Sim positions at the start of the current tick, for interpolating between ticks.
/// Then the way each faced, and its turret from there.
#[derive(Resource, Default)]
pub struct Previous(
    pub std::collections::BTreeMap<g2_sim::EntityId, g2_sim::Vec2>,
    pub std::collections::BTreeMap<g2_sim::EntityId, [g2_sim::Angle; 2]>,
);

impl Previous {
    /// Radians `e` faces, and its turret points from there, `alpha` of the way through the tick.
    pub fn bearings(&self, e: &g2_sim::Entity, alpha: f32) -> [f32; 2] {
        let was = self.1.get(&e.id).copied().unwrap_or([e.hull, e.turret]);
        [0, 1].map(|k| {
            let now = [e.hull, e.turret][k];
            (was[k].0 as f32 + was[k].off(now) as f32 * alpha) / 65_536.0 * std::f32::consts::TAU
        })
    }
}

/// The local player's deliveries since the HUD last drained this: `(depot, credits)`. Sim events
/// only live for one step and a frame can run several, so they are gathered here every step.
#[derive(Resource, Default)]
pub struct Deliveries(pub Vec<(g2_sim::EntityId, i64)>);

/// Every shot since the view last drained this, gathered per step like `Deliveries`.
#[derive(Resource, Default)]
pub struct Hits(pub Vec<Shot>);

/// Each entity's last shot: the tick it fired, where at and which it was, counted from the first
/// of the fight, so the view can aim and kick its gun (`procanim.rs`) and fire its barrels in turn
/// (`fx.rs`), base defences included, which keep no target in their order. Gathered per step like
/// `Deliveries`, and kept for `FIRE_MEMORY_TICKS`. The guns on top of a tank (`Def::guns`) fire by
/// themselves and are counted by themselves, second.
#[derive(Resource, Default)]
pub struct Fire(pub Shots, pub Shots, Standing);

/// The finished buildings that would fall apart (`sculpt::rubble`): as they stood before the last
/// step, for what it destroyed, and after it.
#[derive(Default)]
struct Standing(
    std::collections::BTreeMap<g2_sim::EntityId, Stood>,
    std::collections::BTreeMap<g2_sim::EntityId, Stood>,
);

/// How a building stood: whose it was, the way it faced, how far from that its gun was turned,
/// radians, and which battle plans were set up (`rubble::Chunk::when`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Stood {
    pub def: g2_sim::DefId,
    pub owner: Option<PlayerId>,
    pub facing: f32,
    pub aim: f32,
    pub plans: u8,
}

type Shots = std::collections::BTreeMap<g2_sim::EntityId, (u32, g2_sim::Vec2, u32)>;

/// How long a shot is remembered: a defence keeps facing where it last fired for this long.
pub const FIRE_MEMORY_TICKS: u32 = 3 * TICKS_PER_SECOND;

impl Fire {
    /// Records the shots of `world`'s last step and forgets the old ones. A shell's blast
    /// (`splash`) is no shot of the victim's neighbours' shooter, whose `Fired` it already was.
    pub fn observe(&mut self, world: &World) {
        use g2_sim::world::Event;
        let tick = world.tick();
        for e in world.events() {
            match *e {
                Event::Hit { shooter, at, splash: false, .. }
                | Event::Fired { shooter, at, .. }
                | Event::Sprayed { shooter, at, .. }
                | Event::Loosed { shooter, at, .. } => {
                    let gun = world.entity(shooter).map(|s| world.rules.def(s.def));
                    let top =
                        matches!(*e, Event::Hit { kind, .. } if gun.is_some_and(|d| crate::fx::from_top(d, kind)));
                    let shots = if top { &mut self.1 } else { &mut self.0 };
                    let nth = shots.get(&shooter).map_or(0, |s| s.2.wrapping_add(1));
                    shots.insert(shooter, (tick, at, nth));
                }
                _ => {}
            }
        }
        let whole = |e: &&g2_sim::Entity| {
            let falls = || crate::sculpt::rubble::falls(world.rules.def(e.def).name);
            e.is_complete() && e.selling.is_none() && !e.is_hole() && falls()
        };
        let plans = |e: &g2_sim::Entity| {
            if crate::arms::up(world, e) {
                return 1;
            }
            let out = e.plan_parts(tick).map(|t| u8::from(t * 2 > g2_sim::defs::PLAN_TICKS));
            let out = out[0] | out[1] << 1 | out[2] << 2;
            if out == 0 { crate::sculpt::rubble::NO_PLAN } else { out }
        };
        // A lab's gun is where the rules have it, and without a target it rests sideways.
        let aim = |e: &g2_sim::Entity| match e.plan {
            Some(_) if crate::procanim::lays(world, e) => radians(e.turret),
            Some(_) => crate::procanim::PLAN_GUN_SIDE,
            None => 0.0,
        };
        let stand = world
            .entities()
            .filter(whole)
            .map(|e| (e.id, Stood { def: e.def, owner: e.owner, facing: facing(e), aim: aim(e), plans: plans(e) }));
        let now = stand.collect();
        self.2.0 = std::mem::replace(&mut self.2.1, now);
        self.0.retain(|_, (t, ..)| *t + FIRE_MEMORY_TICKS >= tick);
        self.1.retain(|_, (t, ..)| *t + FIRE_MEMORY_TICKS >= tick);
    }

    /// How `id`, that was destroyed at `at`, stood. Its gun still lay on what it last shot at, as a
    /// defence's does (`procanim.rs`).
    fn stood(&self, id: g2_sim::EntityId, at: g2_sim::Vec2) -> Option<Stood> {
        let stood = *self.2.0.get(&id)?;
        let aim = self.0.get(&id).map_or(stood.aim, |&(_, target, _)| {
            let to = to_world(target) - to_world(at);
            to.x.atan2(to.z) - stood.facing
        });
        Some(Stood { aim, ..stood })
    }

    /// Which shot of the fight `id`'s last one was.
    fn nth(&self, id: g2_sim::EntityId) -> Option<u32> {
        self.0.get(&id).map(|s| s.2)
    }
}

/// Sounds the local player should hear, gathered per step like `Deliveries` (see
/// `audio::sim_cues`); the sound drains it every frame. Apps without sound (headless renders,
/// tests) never drain it, so it keeps only the newest `HEARD_MAX`.
#[derive(Resource, Default)]
pub struct Heard(pub Vec<(crate::audio::Cue, Option<g2_sim::Vec2>)>);

/// Far more than a frame can play (`audio::VOICES_PER_FRAME` per kind).
const HEARD_MAX: usize = 256;

/// Where `--record` saves the match when the app exits.
#[derive(Resource)]
pub struct RecordTo(pub String);

/// The player's choice about striking back reaches the match, as it begins and when it changes.
pub fn tell_retaliation(settings: Res<crate::settings::Settings>, sim: Option<ResMut<Sim>>) {
    if let Some(mut sim) = sim {
        sim.bypass_change_detection().set_retaliation(settings.retaliate);
    }
}

/// Saves the match on any app exit: the menu's Quit, closing the window, Ctrl-C.
pub fn save_replay_on_exit(mut exits: MessageReader<AppExit>, sim: Res<Sim>, to: Res<RecordTo>) {
    if exits.read().next().is_some() {
        match sim.save_replay(&to.0) {
            Ok(()) => info!("replay saved to {} ({} ticks)", to.0, sim.world.tick()),
            Err(e) => error!("could not save replay to {}: {e}", to.0),
        }
    }
}

/// What the view draws for combat.
#[derive(Clone, Copy, Debug)]
pub enum Shot {
    /// A hit on a target at `at`; `tracer` for direct fire (a shell's hits are its blast).
    /// `look` is the shooter's weapon as drawn, `None` when nothing fired it directly; `air`
    /// is how high up the shooter and the target are.
    Hit {
        from: g2_sim::Vec2,
        at: g2_sim::Vec2,
        killed: bool,
        tracer: bool,
        target: Option<g2_sim::DefId>,
        look: Option<crate::fx::Look>,
        air: (f32, f32),
        /// What fired it, for where its muzzle is, and the entity it hit.
        gun: Option<g2_sim::DefId>,
        /// It was a gun on top of it that did.
        top: bool,
        on: Option<g2_sim::EntityId>,
        /// Which shot of its fight it was, for which of its barrels fired it, and the way the shooter
        /// faced, radians.
        nth: u32,
        hull: f32,
        /// It was run over.
        crushed: bool,
        /// A soldier it killed falls like this.
        death: Option<crate::death::Death>,
        /// How the building it destroyed stood there, if that one falls apart.
        stood: Option<Stood>,
    },
    /// A tank's shell or a rocket a `gun` fired at `target`, `ticks` in the air in all and `done`
    /// of it behind it. `flash`: it left the muzzle just now.
    Loosed {
        gun: g2_sim::DefId,
        from: g2_sim::Vec2,
        at: g2_sim::Vec2,
        target: Option<g2_sim::EntityId>,
        ticks: u32,
        done: f32,
        flash: bool,
        air: (f32, f32),
        /// The way what fired it faces, radians.
        hull: f32,
        /// Which shot of its fight it was, for which of its barrels fired it.
        nth: u32,
    },
    /// What a `gun` had loosed went off at `at`, on `target` or on the ground.
    Struck { gun: g2_sim::DefId, at: g2_sim::Vec2, target: Option<g2_sim::EntityId> },
    /// A shell from `from` to `at`, in the air for `flight` more ticks, `done` of its whole flight
    /// (0 at the muzzle) already behind it.
    Shell {
        from: g2_sim::Vec2,
        at: g2_sim::Vec2,
        flight: u32,
        done: f32,
        look: crate::fx::Look,
        arc: Option<g2_sim::defs::Arc>,
        /// What fired it, unless a power did.
        gun: Option<g2_sim::DefId>,
        /// How high up that was and the way it faced, radians.
        stand: (f32, f32),
    },
    /// A shell landed at `at`; its blast has `radius`, and harms a little as far as `wide`.
    Blast { at: g2_sim::Vec2, radius: g2_sim::Fx, wide: g2_sim::Fx, look: crate::fx::Look },
    /// A unit turned into a bunker at `at` (the Battle Bus digging in).
    DigIn { at: g2_sim::Vec2 },
    /// A vehicle ran over a man, or another vehicle, at `at`; the `Hit` comes with it.
    RunOver { at: g2_sim::Vec2 },
    /// `man` got into what stands at `at` for good: he is gone, but not dead.
    Left { man: g2_sim::EntityId, at: g2_sim::Vec2 },
    /// An area power took effect at `at` over `radius`: against the enemy (`hostile`), as leaflets
    /// or, with `pulse`, an electromagnetic one, or for the player's own units (a pulse of light).
    Field { at: g2_sim::Vec2, radius: g2_sim::Fx, hostile: bool, pulse: bool },
}

/// How thick a bridge's deck is.
pub const DECK: f32 = 0.8;

/// How high up `e` is for a shot at it or from it.
pub fn height_of(world: &g2_sim::World, e: &g2_sim::Entity) -> f32 {
    // What is under a bridge is as far below where `Sim::to_world` puts it.
    if world.aloft(e) { crate::view::cruise(world.rules.def(e.def), e.id) } else { -world.depth(e).to_f32() }
}

/// The way `e` faces, radians.
pub fn facing(e: &g2_sim::Entity) -> f32 {
    radians(e.hull)
}

pub fn radians(a: g2_sim::Angle) -> f32 {
    a.0 as f32 / 65_536.0 * std::f32::consts::TAU
}

/// How high up `id` is and the way it faces, if it is still there.
pub fn stand(world: &World, id: g2_sim::EntityId) -> (f32, f32) {
    world.entity(id).map_or((0.0, 0.0), |e| (height_of(world, e), facing(e)))
}

impl Shot {
    /// Something fired straight from `from` to `at` that does no harm there.
    fn line(from: g2_sim::Vec2, at: g2_sim::Vec2, look: crate::fx::Look, gun: Option<g2_sim::DefId>) -> Shot {
        let (killed, tracer, target, look, air) = (false, true, None, Some(look), (0.0, 0.0));
        let (top, nth, hull, crushed, death, stood) = (false, 0, 0.0, false, None, None);
        Shot::Hit { from, at, killed, tracer, target, look, air, gun, top, on: None, nth, hull, crushed, death, stood }
    }

    /// The building `id` at `at` came down without being hit.
    fn gone(fire: &Fire, id: g2_sim::EntityId, at: g2_sim::Vec2) -> Option<Shot> {
        let stood = fire.stood(id, at)?;
        let (killed, tracer, target, look, air) = (true, false, Some(stood.def), None, (0.0, 0.0));
        let (gun, top, on, nth, hull, crushed, stood) = (None, false, Some(id), 0, 0.0, false, Some(stood));
        Some(Shot::Hit {
            from: at,
            at,
            killed,
            tracer,
            target,
            look,
            air,
            gun,
            top,
            on,
            nth,
            hull,
            crushed,
            death: None,
            stood,
        })
    }

    /// `b` as it is `now`: how far it has flown and whether its muzzle flash still shows.
    pub fn bolt(world: &World, b: &g2_sim::world::Bolt, nth: u32) -> Shot {
        let (now, ticks) = (world.tick(), (b.lands - b.fired).max(1));
        let up = |id| world.entity(id).map_or(0.0, |e| height_of(world, e));
        let (from, lift) =
            world.entity(b.shooter).map_or((b.from, 0.0), |s| crate::crew::shoots_from(world, s, b.from));
        Shot::Loosed {
            gun: b.def,
            from,
            at: b.at,
            target: b.target,
            ticks,
            done: ((now - b.fired) as f32 / ticks as f32).min(0.95),
            flash: now - b.fired < 4,
            air: (up(b.shooter) + lift, b.target.map_or(0.0, up)),
            hull: world.entity(b.shooter).map_or(0.0, facing),
            nth,
        }
    }
}

pub struct SimPlugin;

impl Plugin for SimPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Time::<Fixed>::from_hz(TICKS_PER_SECOND as f64))
            .init_resource::<Previous>()
            .init_resource::<Deliveries>()
            .init_resource::<Hits>()
            .init_resource::<Fire>()
            .init_resource::<Heard>()
            .init_resource::<crate::alerts::Alerts>()
            .add_systems(PreUpdate, keep_pace.run_if(resource_exists::<Sim>))
            .add_systems(FixedUpdate, step_sim);
    }
}

/// How long a tick lasts in a match at `speed` percent.
pub fn tick_time(speed: u8) -> std::time::Duration {
    std::time::Duration::from_secs_f64(100.0 / (TICKS_PER_SECOND * speed as u32) as f64)
}

/// The clock runs at the speed the match was set up with (`MatchOptions::speed`).
fn keep_pace(sim: Res<Sim>, mut fixed: ResMut<Time<Fixed>>) {
    let tick = tick_time(sim.setup.options.speed);
    if fixed.timestep() != tick {
        fixed.set_timestep(tick);
    }
}

/// Whether `me` and everyone allied with them are out of the match.
fn side_beaten(world: &World, me: PlayerId) -> bool {
    (0..world.players().len())
        .map(|i| PlayerId(i as u8))
        .all(|p| world.player(p).defeated || (p != me && !world.allied(me, p)))
}

fn step_sim(
    mut sim: ResMut<Sim>,
    mut prev: ResMut<Previous>,
    mut deliveries: ResMut<Deliveries>,
    mut hits: ResMut<Hits>,
    mut fire: ResMut<Fire>,
    mut heard: ResMut<Heard>,
    mut alerts: ResMut<crate::alerts::Alerts>,
) {
    if sim.speed == 0 {
        // Online only once it is over: another player's game may still need the last turns.
        let Sim { online, world, setup, .. } = &mut *sim;
        if let Some(net) = online {
            net.serve(world, setup);
        }
        return;
    }
    // Snapshot once per fixed step, so with fast-forward the render interpolates across all of
    // this step's sim ticks instead of only the last one.
    prev.0 = sim.world.entities().map(|e| (e.id, e.pos)).collect();
    prev.1 = sim.world.entities().map(|e| (e.id, [e.hull, e.turret])).collect();
    let me = sim.local;
    // Online, a step beyond the first only catches up with the others; there is no
    // fast-forward (`speed` stays 1, and `+` is refused in `input`).
    let steps = if sim.online.is_some() { 2 } else { sim.speed };
    for i in 0..steps {
        if !sim.may_step(i == 0) {
            break;
        }
        sim.step();
        // Beaten online, with nobody left on the own side to tell, one sees the rest of the match.
        if sim.online.is_some() && sim.fog && side_beaten(&sim.world, me) {
            sim.fog = false;
        }
        let mut rolled_out = None;
        for e in sim.world.events() {
            match *e {
                g2_sim::world::Event::Delivered { player, depot, credits } if player == me => {
                    deliveries.0.push((depot, credits));
                }
                g2_sim::world::Event::Pumped { player, derrick, credits } if player == me => {
                    deliveries.0.push((derrick, credits));
                }
                g2_sim::world::Event::Salvaged {
                    player, unit, found: g2_sim::salvage::Find::Credits(credits), ..
                } if player == me => deliveries.0.push((unit, credits)),
                g2_sim::world::Event::Produced { player, def, .. } if player == me => rolled_out = Some(def),
                _ => {}
            }
        }
        if rolled_out.is_some() {
            sim.rolled_out = rolled_out;
        }
        fire.observe(&sim.world);
        collect_shots(&sim.world, &fire, &mut hits);
        alerts.observe(&sim.world, me);
        heard.0.extend(crate::audio::sim_cues(&sim));
        if heard.0.len() > HEARD_MAX {
            let over = heard.0.len() - HEARD_MAX;
            heard.0.drain(..over);
        }
        let Sim { playback, world, .. } = &mut *sim;
        if let Some(p) = playback {
            p.strayed = crate::saves::strayed(world, &p.hashes);
        }
        if sim.world.winner().is_some() || sim.playback_over() {
            sim.speed = 0;
            break;
        }
    }
}

/// Where and how high up is what `e` has a laser on for its missiles (`Act::Lock`).
fn locks_on(world: &g2_sim::World, e: &g2_sim::Entity) -> Option<(g2_sim::Vec2, f32)> {
    use g2_sim::defs::{AbilityKind, Act};
    let g2_sim::Order::Cast { slot, aim: g2_sim::command::Aim::Unit(t) } = e.order else { return None };
    let a = world.rules.def(e.def).abilities.get(slot as usize)?;
    let AbilityKind::Act { act: Act::Lock { .. }, .. } = a.kind else { return None };
    world.entity(t).map(|t| (t.pos, height_of(world, t)))
}

/// Turns the last step's combat events into `Shot`s for the view. A shell's blast is drawn at
/// its landing, so its hits get no tracer of their own. A bus that ends as a wreck throws up dust
/// where it comes to rest. `fire` has seen the step already.
pub fn collect_shots(world: &g2_sim::World, fire: &Fire, hits: &mut Hits) {
    let tick = world.tick();
    let nth = |id| fire.nth(id).unwrap_or(0);
    hits.0.extend(world.bolts().iter().filter(|b| b.fired + 1 == tick).map(|b| Shot::bolt(world, b, nth(b.shooter))));
    let down = |e: &&g2_sim::Entity| e.busy_until == tick && world.rules.def(e.def).crumbles > 0;
    hits.0.extend(world.entities().filter(down).map(|e| Shot::DigIn { at: e.pos }));
    // Who guides missiles holds a laser on the target all the while.
    for e in world.entities().filter(|e| e.busy_until > 0 && tick.is_multiple_of(3)) {
        if let Some((target, air)) = locks_on(world, e) {
            let mut line = Shot::line(e.pos, target, crate::fx::Look::Ray { jam: false }, Some(e.def));
            if let Shot::Hit { hull, air: heights, .. } = &mut line {
                (*hull, *heights) = (facing(e), (0.0, air));
            }
            hits.0.push(line);
        }
    }
    for e in world.events() {
        match *e {
            g2_sim::world::Event::Hit { shooter, target, at, damage, kind, killed, splash, target_def, .. } => {
                let s = world.entity(shooter);
                let (from, up) = s.map_or((at, 0.0), |s| crate::crew::shoots_from(world, s, s.pos));
                let top = s.is_some_and(|s| crate::fx::from_top(world.rules.def(s.def), kind));
                let nth = if top { fire.1.get(&shooter).map_or(0, |s| s.2) } else { nth(shooter) };
                let look = if s
                    .is_some_and(|s| damage == 0 && world.rules.def(s.def).second.is_some_and(|w| w.mark.is_some()))
                {
                    Some(crate::fx::Look::Ray { jam: false })
                } else {
                    s.map(|s| crate::fx::Look::of_hit(world, s, kind))
                };
                let man = Some(world.rules.def(target_def)).filter(|d| killed && crate::death::falls(d));
                let target_up = world
                    .entity(target)
                    .map_or(crate::view::cruise(world.rules.def(target_def), target), |t| height_of(world, t));
                hits.0.push(Shot::Hit {
                    from,
                    at,
                    killed,
                    tracer: !splash,
                    target: killed.then_some(target_def),
                    look,
                    air: (s.map_or(0.0, |s| height_of(world, s)) + up, target_up),
                    gun: s.map(|s| s.def),
                    top,
                    on: Some(target),
                    nth,
                    hull: s.map_or(0.0, facing),
                    crushed: world
                        .events()
                        .iter()
                        .any(|e| matches!(*e, g2_sim::world::Event::RunOver { man, .. } if man == target)),
                    death: man.map(|d| crate::death::Death::of(kind, s.map(|s| world.rules.def(s.def)), d)),
                    stood: fire.stood(target, at).filter(|_| killed),
                })
            }
            g2_sim::world::Event::Raked { shooter, from, at } => {
                let plane = world.entity(shooter);
                let mut shot = Shot::line(from, at, crate::fx::Look::Bullets { heavy: true }, plane.map(|p| p.def));
                if let (Shot::Hit { air, hull, nth: n, .. }, Some(p)) = (&mut shot, plane) {
                    (*air, *hull, *n) = ((height_of(world, p), 0.0), facing(p), tick / 2);
                }
                hits.0.push(shot);
            }
            g2_sim::world::Event::Fired { shooter, from, at, lands, source } => hits.0.push(Shot::Shell {
                from,
                at,
                flight: lands.saturating_sub(tick) + 1,
                done: 0.0,
                look: crate::fx::Look::of_shell(world, source),
                arc: crate::fx::arc(world, source),
                gun: crate::fx::gun_of(source),
                stand: stand(world, shooter),
            }),
            g2_sim::world::Event::Sprayed { shooter, from, at } => {
                if let Some(s) = world.entity(shooter) {
                    let mut line = Shot::line(from, at, crate::fx::Look::of_unit(world, s), Some(s.def));
                    if let Shot::Hit { hull, .. } = &mut line {
                        *hull = facing(s);
                    }
                    hits.0.push(line);
                }
            }
            g2_sim::world::Event::Struck { def, target, at } => hits.0.push(Shot::Struck { gun: def, at, target }),
            g2_sim::world::Event::Landed { at, radius, source } => {
                let look = crate::fx::Look::of_shell(world, source);
                hits.0.push(Shot::Blast { at, radius, wide: crate::fx::reach_of(world, source).max(radius), look })
            }
            // A round through a driver's window; the vehicle itself takes no harm.
            g2_sim::world::Event::Done { unit, at, act: g2_sim::defs::Act::Unman, .. } => {
                if let Some(s) = world.entity(unit) {
                    hits.0.push(Shot::line(s.pos, at, crate::fx::Look::of_unit(world, s), Some(s.def)));
                }
            }
            // A building that is set off, or a fake one sabotaged, comes down as one that is shot, and its
            // own blast follows.
            g2_sim::world::Event::AbilityUsed { unit: id, at, .. } if world.entity(id).is_none() => {
                hits.0.extend(Shot::gone(fire, id, at))
            }
            g2_sim::world::Event::Done { unit, target: id, at, act: g2_sim::defs::Act::Sabotage { .. }, .. }
                if world.entity(id).is_none() =>
            {
                hits.0.push(Shot::Left { man: unit, at });
                hits.0.extend(Shot::gone(fire, id, at));
            }
            g2_sim::world::Event::Done {
                unit,
                at,
                act: g2_sim::defs::Act::Hijack | g2_sim::defs::Act::Rig { .. } | g2_sim::defs::Act::Sabotage { .. },
                ..
            } => hits.0.push(Shot::Left { man: unit, at }),
            g2_sim::world::Event::Washed { unit, at } => {
                if let Some(u) = world.entity(unit) {
                    hits.0.push(Shot::line(u.pos, at, crate::fx::Look::Hose, Some(u.def)));
                }
            }
            // Dust where one is dug up, and where a vehicle has been fitted out.
            g2_sim::world::Event::Cleared { at, .. }
            | g2_sim::world::Event::Fitted { at, .. }
            | g2_sim::world::Event::Salvaged { at, found: g2_sim::salvage::Find::Gear(_), .. } => {
                hits.0.push(Shot::DigIn { at })
            }
            // A point defence's laser meets the missile short of what it was meant for.
            g2_sim::world::Event::Intercepted { from, at, .. } => {
                hits.0.push(Shot::line(from, at, crate::fx::Look::Beam { rail: false }, None))
            }
            g2_sim::world::Event::RunOver { at, .. } => hits.0.push(Shot::RunOver { at }),
            g2_sim::world::Event::HitByTrain { target, def, at, .. } => {
                let man = crate::death::falls(world.rules.def(def));
                if man {
                    hits.0.push(Shot::RunOver { at });
                }
                hits.0.push(Shot::Hit {
                    from: at,
                    at,
                    killed: true,
                    tracer: false,
                    target: Some(def),
                    look: None,
                    air: (0.0, 0.0),
                    gun: None,
                    on: Some(target),
                    nth: 0,
                    hull: 0.0,
                    crushed: true,
                    death: man.then_some(crate::death::Death::RunOver),
                    stood: None,
                    top: false,
                });
            }
            g2_sim::world::Event::Transformed { at, .. } => {
                let look = crate::fx::Look::Strike { toxic: false, nuke: false, missile: false };
                let radius = g2_sim::Fx::from_int(3);
                hits.0.push(Shot::Blast { at, radius, wide: radius, look })
            }
            g2_sim::world::Event::FieldLanded { player, slot, at, radius, hostile } => {
                let pulse = crate::fx::is_pulse(world, player, slot);
                hits.0.push(Shot::Field { at, radius, hostile, pulse })
            }
            g2_sim::world::Event::BridgeHit { from, at, damage, .. } => {
                let look = crate::fx::Look::Cannon { heavy: damage >= 80 * g2_sim::defs::HP_SCALE };
                hits.0.push(Shot::line(from, at, look, None))
            }
            // The deck goes down in a string of blasts along its length.
            g2_sim::world::Event::BridgeDown { bridge, .. } => {
                if let Some(b) = world.map.bridges.get(bridge as usize) {
                    for k in 0..5 {
                        let at = b.a + (b.b - b.a).scale(g2_sim::Fx::from_ratio(1 + 2 * k, 10));
                        let look = crate::fx::Look::Strike { toxic: false, nuke: false, missile: false };
                        hits.0.push(Shot::Blast { at, radius: b.width, wide: b.width, look });
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use g2_rules::crater_ridge;
    use g2_sim::Faction;

    /// Only what stands finished falls apart: not a building site, nor what is being sold.
    #[test]
    fn a_building_falls_apart_only_while_it_stands_finished() {
        let players = Sim::players([Faction::Gla, Faction::Eu], false)
            .map(|p| PlayerSetup { ai: Some(g2_sim::AiLevel::Normal), ..p });
        let mut sim = Sim::new(crater_ridge(), None, 1, players);
        let def = rules().find("GLA Barracks").unwrap();
        let mut fire = Fire::default();
        let mut run = |sim: &mut Sim, until: fn(&g2_sim::Entity) -> bool| {
            for _ in 0..TICKS_PER_SECOND * 600 {
                sim.world.step();
                fire.observe(&sim.world);
                if let Some(e) = sim.world.entities().find(|e| e.def == def && until(e)) {
                    return (e.id, fire.2.1.get(&e.id).copied());
                }
            }
            panic!("timed out");
        };
        assert_eq!(run(&mut sim, |e| !e.is_complete()).1, None);
        let (id, stood) = run(&mut sim, |e| e.is_complete());
        assert_eq!(
            stood,
            Some(Stood {
                def,
                owner: Some(PlayerId(0)),
                facing: facing(sim.world.entity(id).unwrap()),
                aim: 0.0,
                plans: crate::sculpt::rubble::NO_PLAN
            })
        );
        sim.world.submit(PlayerId(0), g2_sim::CommandKind::Sell { building: id });
        assert_eq!(run(&mut sim, |e| e.selling.is_some()).1, None);
    }

    #[test]
    fn clicks_snap_to_whole_units() {
        assert_eq!(to_sim(Vec3::new(123.4, 0.0, 76.6)), g2_sim::Vec2::from_int(123, 77));
    }

    /// Plays through the real Bevy schedule with human orders issued between frames and a speed
    /// change mid-match, then checks the client's saved replay re-simulates to the same state.
    #[test]
    fn a_match_played_through_the_client_replays_exactly() {
        use bevy::time::TimeUpdateStrategy;
        use g2_rules::ids::*;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(16)))
            .insert_resource(Sim::new(crater_ridge(), None, 4, Sim::players([Faction::Gla, Faction::Apa], false)))
            .add_plugins(SimPlugin);
        let run = |app: &mut App, frames: u32| {
            for _ in 0..frames {
                app.update();
            }
        };
        run(&mut app, 20);
        {
            let mut sim = app.world_mut().resource_mut::<Sim>();
            let me = sim.local;
            let worker = sim.world.entities().find(|e| e.owner == Some(me) && e.def == GLA_WORKER).unwrap().id;
            sim.order(CommandKind::Build {
                builder: worker,
                def: GLA_STASH,
                pos: to_sim(Vec3::new(110.3, 0.0, 79.8)),
                facing: g2_sim::Angle(0),
            });
            sim.speed = 4;
        }
        run(&mut app, 600);
        {
            let mut sim = app.world_mut().resource_mut::<Sim>();
            let me = sim.local;
            let stash = sim.world.entities().find(|e| e.owner == Some(me) && e.def == GLA_STASH).unwrap();
            assert!(stash.is_complete(), "stash finished during the x4 burst");
            let stash = stash.id;
            sim.order(CommandKind::Train { producer: stash, def: GLA_WORKER });
            sim.order(CommandKind::Train { producer: stash, def: GLA_WORKER });
            sim.speed = 1;
        }
        run(&mut app, 60);
        let sim = app.world().resource::<Sim>();
        let me = sim.local;
        let stash = sim.world.entities().find(|e| e.owner == Some(me) && e.def == GLA_STASH).unwrap();
        assert_eq!(stash.queue.len(), 2, "both training orders were accepted");
        let path = std::env::temp_dir().join(format!("g2-client-test-{}.g2rp", std::process::id()));
        sim.save_replay(path.to_str().unwrap()).unwrap();
        let replay = g2_sim::Replay::decode(&std::fs::read(&path).unwrap()).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(replay.commands.len(), 3);
        assert_eq!(g2_sim::verify_replay(&replay, crater_ridge(), rules()), Ok(sim.world.state_hash()));
    }

    /// Every shell and rocket in the air was handed to the view once, on the tick it was fired.
    #[test]
    fn everything_loosed_is_drawn_once() {
        let id = rules().find_mission("iron-dragon").unwrap();
        let mut sim = Sim::mission(id, g2_sim::mission::Difficulty::Normal, Some(g2_sim::AiLevel::Normal), 1).unwrap();
        let (mut loosed, mut drawn, mut struck) = (0, 0, 0);
        for _ in 0..700 {
            sim.world.step();
            let mut hits = Hits::default();
            collect_shots(&sim.world, &Fire::default(), &mut hits);
            loosed += sim.world.events().iter().filter(|e| matches!(e, g2_sim::world::Event::Loosed { .. })).count();
            drawn += hits.0.iter().filter(|s| matches!(s, Shot::Loosed { flash: true, .. })).count();
            struck += hits.0.iter().filter(|s| matches!(s, Shot::Struck { .. })).count();
        }
        assert!(loosed > 10 && struck > 10, "{loosed} loosed, {struck} struck");
        assert_eq!(drawn, loosed);
    }

    /// Runs the real Bevy schedule (no renderer) for `secs` of virtual time.
    fn ticks_after(speed: u32, secs: u32) -> u32 {
        use bevy::time::TimeUpdateStrategy;
        let frame = std::time::Duration::from_millis(10);
        let mut app = App::new();
        let mut sim = Sim::new(crater_ridge(), None, 1, Sim::players([Faction::Eu, Faction::Gla], true));
        sim.speed = speed;
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(frame))
            .insert_resource(sim)
            .add_plugins(SimPlugin);
        for _ in 0..secs * 100 {
            app.update();
        }
        app.world().resource::<Sim>().world.tick()
    }

    #[test]
    fn fixed_update_drives_the_sim_at_30_hz_and_scales_with_speed() {
        let normal = ticks_after(1, 4);
        assert!((118..=120).contains(&normal), "{normal} ticks in 4 s");
        let fast = ticks_after(8, 4);
        assert!((8 * 118..=8 * 120).contains(&fast), "{fast} ticks in 4 s at x8");
        assert_eq!(ticks_after(0, 2), 0, "paused");
    }

    /// At ×8 a fixed step runs eight sim ticks; every local delivery in them still reaches the
    /// HUD queue. The sim is deterministic, so a reference world stepped one tick at a time from
    /// the same setup gives the exact deliveries to expect over the same ticks.
    #[test]
    fn every_local_delivery_is_collected_at_fast_forward() {
        use bevy::time::TimeUpdateStrategy;
        let mut app = App::new();
        let mut sim = Sim::new(crater_ridge(), None, 1, Sim::players([Faction::Eu, Faction::Gla], true));
        sim.speed = 8;
        let me = sim.local;
        let mut reference = World::new(&sim.setup, rules());
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(10)))
            .insert_resource(sim)
            .add_plugins(SimPlugin);
        let mut collected = Vec::new();
        for _ in 0..2_000 {
            app.update();
            collected.append(&mut app.world_mut().resource_mut::<Deliveries>().0);
        }
        let ticks = app.world().resource::<Sim>().world.tick();
        let mut expected = Vec::new();
        while reference.tick() < ticks {
            reference.step();
            for e in reference.events() {
                if let g2_sim::world::Event::Delivered { player, depot, credits } = *e
                    && player == me
                {
                    expected.push((depot, credits));
                }
            }
        }
        // 2,000 frames of 10 ms at ×8 and 30 Hz ≈ 4,800 ticks, about 2.7 minutes of match time.
        assert!(ticks > 4_700, "ran {ticks} ticks");
        assert!(!expected.is_empty(), "the AI delivered nothing in {ticks} ticks");
        assert_eq!(collected, expected);
    }
}
