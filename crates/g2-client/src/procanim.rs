//! Moves the procedural models' parts (`models::Motion`) by what their sim entity is doing, as
//! `rig.rs` plays the alpha's clips on its models: soldiers walk at their unit's pace, shift
//! their weight standing, raise their guns at what they attack and kick when they fire (how they
//! fall is `death.rs`'s); treads run and wheels roll with the ground they cover; turrets turn to their
//! target, barrels lay to the elevation of their shot and kick back; a pumpjack nods while its
//! well pays; rotors, fans and radar feeds turn, cranes swing and flags fly in the wind.
//!
//! A pose is computed, not accumulated: from the sim tick (plus the frame's share of the next)
//! and a phase per sim entity, so a headless frame shows the same pose on every run. Only the
//! distance a vehicle has covered and its turret's bearing carry over from frame to frame, and
//! both follow the sim's positions and targets. Only the transforms of the parts already there
//! change (and a tread's mesh, swapped between a few pre-built phases of its run), so a moving
//! part costs a few multiplies a frame.

use std::f32::consts::TAU;

use bevy::prelude::*;
use g2_sim::entity::{DeployState, FlightPhase};
use g2_sim::{EntityId, Order};

use crate::alpha::Action;
use crate::haul::Haul;
use crate::models::{Also, Gear, Jack, Leaf, Limb, Motion, Readied, Rig, SOLDIER_HIP, Stage};
use crate::sim::{Sim, to_world};
use crate::surface::{TREAD_PHASES, TREAD_PITCH};
use crate::view::SimRef;
use crate::work::{Tool, Work};

/// A moving part: the root of the sim entity it belongs to, its place in the model at rest and
/// how it moves.
#[derive(Component)]
pub struct Moving {
    pub owner: Entity,
    pub rest: Transform,
    pub motion: Motion,
}

/// A track band's meshes, one per step of its run.
#[derive(Component)]
pub struct Tread {
    pub near: [Handle<Mesh>; TREAD_PHASES],
    /// The same links plainer, for a view from far off.
    pub far: [Handle<Mesh>; TREAD_PHASES],
}

/// A root's model state: what its parts show this frame (`pose`), its phase, and what carries
/// over between frames.
#[derive(Component)]
pub struct Drive {
    phase: f32,
    last: Option<Vec3>,
    seen: Option<f32>,
    /// How the hull rocks on its springs, and the shot that last rocked it.
    rock: Rock,
    /// How it lies on the ground, where it last stood and facing where that was looked up, and what it
    /// is drawn to there.
    lie: Rock,
    stood: Option<(Vec3, f32, Vec2)>,
    /// What tips a helicopter, and how it sways.
    hover: Rock,
    sway: Quat,
    shot: u32,
    /// Its speed over the last step, as a share of its top speed.
    pace: f32,
    /// When each of its twin cannon last fired, in sim seconds, the one on the `+X` side first.
    sides: [f32; 2],
    /// How fast its rotary guns turn, radians a second.
    spin: f32,
    /// How far off the front an idle lab's gun looks, radians (`idle_look`).
    look: f32,
    /// What a superweapon last sent on its way.
    salvo: Option<crate::arms::Salvo>,
    /// How far its model is from where it stands, in its own frame (`haul::berth`).
    berth: Vec3,
    /// Since when a soldier has had nothing to do, sim seconds.
    idle: Option<f32>,
    /// What it is, once it has been posed.
    pub def: Option<g2_sim::DefId>,
    pub pose: Pose,
}

/// A vehicle's springs: how far its hull tips at most, how hard it is pulled back level and how
/// much of its swing each frame of a thirtieth takes away, fore and aft and sideways.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Springs {
    limit: f32,
    pitch: (f32, f32),
    roll: (f32, f32),
    /// Whether a start or stop tips it.
    surges: bool,
    /// How fast a bump on its way sets it rocking at most, radians a frame.
    bounce: f32,
    /// How far its front wheels turn, radians, and whether it leans into its turns.
    lock: f32,
    leans: bool,
}

/// What `spring` makes of `def`, looked up once: asked for every vehicle in every frame.
fn springs(def: &g2_sim::Def) -> Option<Springs> {
    static ALL: std::sync::OnceLock<Vec<Option<Springs>>> = std::sync::OnceLock::new();
    let defs = g2_rules::rules().defs;
    match defs.element_offset(def) {
        Some(id) => ALL.get_or_init(|| defs.iter().map(spring).collect())[id],
        // One that a test made up.
        None => spring(def),
    }
}

/// The springs of `def`'s hull; none for what walks, flies or stands.
///
/// src: Zero Hour's locomotors: `AccelerationPitchLimit`, `PitchStiffness`, `PitchDamping`,
/// `RollStiffness`, `RollDamping` and `BounceAmount` (degrees a second), of each unit's own or of the
/// kind it is of. The Humvee's, which the Avenger shares, and the sentry's have no limit: only the
/// ground tips those. The bus's and the bomb truck's `ForwardAccelerationPitchFactor` is 0. The bike
/// has no stiffness sideways, as its clips lean it.
fn spring(def: &g2_sim::Def) -> Option<Springs> {
    use crate::fx::Gait;
    let has = |names: &[&str]| names.iter().any(|s| def.name.contains(s));
    let (lock, leans) = (lock(def), has(&["Cycle"]));
    let of = |limit: f32, pitch, roll| Springs {
        limit: limit.to_radians(),
        pitch,
        roll,
        surges: true,
        bounce: 0.0,
        lock,
        leans,
    };
    let bumpy =
        |bounce: f32, s: Springs| Springs { bounce: bounce.to_radians() / g2_sim::TICKS_PER_SECOND as f32, ..s };
    if !def.is_unit() || !matches!(Gait::of(def), Gait::Tracked | Gait::Wheeled) {
        return None;
    }
    Some(match () {
        _ if has(&["Fox", "Drone", "EU APC", "Assault APC"]) => of(0.0, (0.35, 0.96), (0.05, 0.96)),
        _ if has(&["Heavy Tank", "Colossus"]) => of(2.0, (0.05, 0.8), (0.05, 0.3)),
        _ if has(&["Battle Bus", "Bomb Truck"]) => Springs { surges: false, ..of(2.0, (0.05, 0.8), (0.025, 0.3)) },
        _ if has(&["Gun Truck"]) => of(3.0, (0.1, 0.85), (0.05, 0.3)),
        _ if has(&["Mobile Chemist"]) => bumpy(10.0, of(3.0, (0.05, 0.1), (0.02, 0.1))),
        _ if has(&["Radar Van"]) => bumpy(50.0, of(3.0, (0.1, 0.2), (0.05, 0.1))),
        _ if has(&["Harvester"]) => of(4.0, (0.2, 0.5), (0.05, 0.5)),
        _ if has(&["Technical"]) => bumpy(100.0, of(6.0, (0.5, 0.5), (0.5, 0.5))),
        _ if has(&["Buggy"]) => bumpy(200.0, of(5.0, (0.1, 0.1), (0.05, 0.1))),
        _ if has(&["Cycle"]) => of(5.0, (0.02, 0.1), (0.05, 0.3)),
        // The tanks', and as well the crane's, the nuclear gun's, the rocket launcher's and the
        // APA's two lorries'.
        _ => of(5.0, (0.05, 0.8), (0.025, 0.3)),
    })
}

/// How far the front wheels of `def` turn, radians.
///
/// src: Zero Hour's `FrontWheelTurnAngle`.
fn lock(def: &g2_sim::Def) -> f32 {
    let has = |names: &[&str]| names.iter().any(|s| def.name.contains(s));
    match () {
        _ if has(&["Rocket Artillery"]) => 35f32,
        _ if has(&["Troop Carrier", "Listening Post"]) => 30.0,
        _ => 22.0,
    }
    .to_radians()
}

/// How the ground lies under a vehicle of radius `r` at `at` facing `yaw`: nose up and its `+X` side
/// up, radians.
fn slope(ground: impl Fn(f32, f32) -> f32, at: Vec3, yaw: f32, r: f32) -> Vec2 {
    let (sin, cos) = yaw.sin_cos();
    let rise = |x: f32, z: f32, by: f32| {
        let up = ground(at.x + x * by, at.z + z * by) - ground(at.x - x * by, at.z - z * by);
        (up / (2.0 * by)).atan().clamp(-STEEPEST, STEEPEST)
    };
    Vec2::new(rise(sin, cos, r * 0.9), rise(cos, -sin, r * 0.5))
}

/// The most the ground tips a vehicle: what is steeper is the edge of a cliff.
const STEEPEST: f32 = 0.7;

/// How far a bike leans into a turn of `turning` radians a second at `speed` a second.
fn banked(speed: f32, turning: f32) -> f32 {
    (speed * turning / crate::view::FALL).atan().clamp(-0.6, 0.6)
}

/// How a helicopter tips with the way it flies.
struct Hover {
    springs: Springs,
    /// How far each metre a frame ahead or aside tips it, every frame.
    ahead: f32,
    aside: f32,
    /// How far it sways about, radians: its nose from side to side, and up and down.
    sways: Vec2,
}

/// The most a helicopter tips. In Zero Hour nothing keeps one that slides sideways from turning
/// over, but its helicopters hardly ever do.
const TIPS: f32 = 0.65;

/// How `def` tips; none for what has no rotor.
///
/// src: Zero Hour's locomotors: `PitchStiffness`, `PitchDamping`, `RollStiffness`, `RollDamping`,
/// `ForwardVelocityPitchFactor`, `LateralVelocityRollFactor`, `RudderCorrectionDegree` and
/// `ElevatorCorrectionDegree` (radians, whatever they are called) of the Comanche, the Chinook and
/// the Helix.
fn hover(def: &g2_sim::Def) -> Option<Hover> {
    if !def.is_unit() || !def.flies() || !crate::sculpt::rotored(def) {
        return None;
    }
    let (stiff, ahead, sways) = match def.name {
        n if n.starts_with("APA Air Transport") => (0.4, 0.2, Vec2::new(0.169, 0.103)),
        "EU Harvester" => (0.5, 0.1, Vec2::ZERO),
        _ => (0.5, 0.05, Vec2::ZERO),
    };
    let springs = Springs {
        limit: 0.0,
        pitch: (stiff, 0.9),
        roll: (0.1, 0.9),
        surges: false,
        bounce: 0.0,
        lock: 0.0,
        leans: false,
    };
    // Its distances are four times ours.
    Some(Hover { springs, ahead: ahead * 4.0, aside: 0.1 * 4.0, sways })
}

impl Hover {
    /// One frame of flying `way` (metres to its `+X` side and ahead), `r` being what its springs hold
    /// between two: how it lies now.
    fn step(&self, r: &mut Rock, way: Vec2) -> Vec2 {
        r.pull(&self.springs, Vec2::ZERO);
        let shown = r.at.clamp(Vec2::splat(-TIPS), Vec2::splat(TIPS));
        r.at += Vec2::new(-self.ahead * way.y, self.aside * way.x);
        shown
    }

    /// How it sways in frame `t` of the match.
    fn sway(&self, t: f32) -> Quat {
        // src: the Helix's `RudderCorrectionRate` and `ElevatorCorrectionRate`.
        let (yaw, pitch) = (self.sways.x * (t * 0.027).sin(), self.sways.y * (t * 0.016).cos());
        Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch)
    }
}

/// How a hull stands on its springs: nose up and right side up, radians, how fast each changes a
/// frame of a thirtieth, and where it stood a frame before.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Rock {
    at: Vec2,
    rate: Vec2,
    was: Vec2,
}

impl Rock {
    /// At rest at `at`.
    fn still(at: Vec2) -> Rock {
        Rock { at, rate: Vec2::ZERO, was: at }
    }

    fn step(&mut self, s: &Springs) {
        self.pull(s, Vec2::ZERO);
        self.at = self.at.clamp(Vec2::splat(-s.limit), Vec2::splat(s.limit));
    }

    /// One frame of being drawn to `goal`.
    fn pull(&mut self, s: &Springs, goal: Vec2) {
        self.was = self.at;
        let off = self.at - goal;
        self.rate -= Vec2::new(s.pitch.0, s.roll.0) * off + Vec2::new(s.pitch.1, s.roll.1) * self.rate;
        self.at += self.rate;
        if (self.at - goal).abs().max_element() < 1e-4 && self.rate.abs().max_element() < 1e-4 {
            (self.at, self.rate) = (goal, Vec2::ZERO);
        }
    }

    /// The hull's lean `share` of the way from the last frame to this one.
    fn lean(&self, share: f32) -> Quat {
        let at = self.was.lerp(self.at, share);
        Quat::from_rotation_x(-at.x) * Quat::from_rotation_z(at.y)
    }
}

/// What firing `w` pushes a hull with, radians a frame: tanks' guns and howitzers do.
///
/// src: Zero Hour's `WeaponRecoil`: 5 degrees, the Marauder's 10.
fn recoil(def: &g2_sim::Def, w: g2_sim::defs::Weapon) -> f32 {
    let gun = (w.speed.is_some() || w.shell.is_some()) && !w.is_missile() && !def.flies();
    if !gun {
        0.0
    } else if def.name.contains("Shrapnel") {
        10f32.to_radians()
    } else {
        5f32.to_radians()
    }
}

impl Drive {
    /// A fresh model of sim entity `id`. Golden-ratio steps put neighbouring ids far apart in
    /// a cycle, so squads side by side don't step in time.
    pub fn new(id: EntityId) -> Drive {
        let pose = Pose { fired: f32::INFINITY, ..Pose::default() };
        let phase = (id.index as f32 * 0.618_034).fract() * 30.0;
        Drive {
            phase,
            last: None,
            seen: None,
            rock: Rock::default(),
            lie: Rock::default(),
            stood: None,
            hover: Rock::default(),
            sway: Quat::IDENTITY,
            shot: 0,
            pace: 0.0,
            sides: [-1e3; 2],
            spin: 0.0,
            look: 0.0,
            salvo: None,
            berth: Vec3::ZERO,
            idle: None,
            def: None,
            pose,
        }
    }

    /// The hull's lean, by the ground and by its springs, `share` of the way through the frame.
    pub fn lean(&self, share: f32) -> Quat {
        self.sway * self.lie.lean(share) * self.rock.lean(share)
    }
}

/// What a model's moving parts show, in its own frame (+Z its front).
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Pose {
    /// Sim seconds plus the entity's phase.
    pub t: f32,
    /// Metres a second the unit walks; 0 standing.
    pub pace: f32,
    /// A soldier stands to fire, gun up.
    pub aiming: bool,
    /// The turret's bearing from the front.
    pub turret: f32,
    /// Radians the gun is laid above level; it moves toward its shot's at `ELEVATE_SPEED`.
    pub elevation: f32,
    /// Seconds since the gun last fired; large when it hasn't lately.
    pub fired: f32,
    /// Whether that is a tank's gun or a howitzer, whose barrel runs far back and slowly out again.
    pub cannon: bool,
    /// Of twin cannon: seconds since each last fired, the one on the `+X` side first.
    pub twin: Option<[f32; 2]>,
    /// How far its rotary guns have turned, radians.
    pub spun: f32,
    /// Metres the vehicle has driven forward (backing up runs it back).
    pub travel: f32,
    /// How far its front wheels are turned, toward `+X` if more than 0.
    pub steer: f32,
    /// Its missile is off its rail.
    pub spent: bool,
    /// A unit, whose rotors and fans always turn.
    pub unit: bool,
    /// Seconds it has been at work on something: what it builds, what is unloaded at it. Its cranes
    /// move by that.
    pub busy: f32,
    /// A building at work: complete and powered; a derrick, once somebody holds it.
    pub working: bool,
    /// Bearing the wind blows toward, from the model's +X toward its -Z (`fx::WIND`).
    pub wind: f32,
    /// How hard it blows, 0 to 1 (`fx::gust`).
    pub gust: f32,
    /// How much wind has blown so far (`fx::blown`).
    pub blown: f32,
    /// A crowd, whose people's knees don't bend.
    pub crowd: bool,
    /// How many of a crowd have fallen, of those its model shows.
    pub fallen: u8,
    /// How a soldier holds himself besides all that.
    pub joints: Joints,
    /// What a soldier does with his hands besides fighting.
    pub work: Option<Work>,
    /// Seconds he has stood with nothing to do; 0 when he has.
    pub idle: f32,
    /// So badly hurt that he limps.
    pub hurt: bool,
    /// Seconds since his side won, while he cheers.
    pub cheer: Option<f32>,
    /// What it carries, or what is left of a pile.
    pub haul: Haul,
    /// How far open the doors of its bays are, 0 to 1.
    pub doors: [f32; BAYS],
    /// How far open a superweapon is, and how many of its rockets have left.
    pub arms: crate::arms::Stance,
    /// How far each of a lab's battle plans is set up, 0 to 1, in the order of `Plan`.
    pub plans: [f32; 3],
    /// Seconds it has been at work: what a lab's dishes turn by, which stop where they are.
    pub worked: f32,
}

/// How far a soldier's joints are from where his walk or his aim has them, radians.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Joints {
    /// Bent forward from the hips.
    pub bow: f32,
    /// His legs swung forward, the left one first, and both apart; and how far the knees are bent.
    pub legs: [f32; 2],
    pub knees: [f32; 2],
    pub splay: f32,
    /// His arms raised.
    pub arms: f32,
    /// Arms and what they hold tipped down to the left.
    pub dip: f32,
    /// Turned to the left from the hips up.
    pub twist: f32,
    /// Leaning to the left, all but his legs.
    pub lean: f32,
    /// How much lower all of him is, metres.
    pub down: f32,
}

/// How many doors a building has at most: one a stand of an airfield.
const BAYS: usize = 4;

/// How far a folding door swings up, radians: not quite level.
const FOLDED: f32 = 1.45;

/// How far open a door is `secs` into the match, whose unit comes or last came out at the tick `at`.
fn swung(door: &g2_sim::defs::Door, at: u32, secs: f32) -> f32 {
    let ticks = secs * g2_sim::TICKS_PER_SECOND as f32 - at as f32;
    let opening = 1.0 + ticks / door.opens.max(1) as f32;
    let closing = 1.0 - (ticks - door.stays as f32) / door.closes.max(1) as f32;
    opening.min(closing).clamp(0.0, 1.0)
}

/// How high a lab's gun points while it has no target. The Strategy Center's rests at 45 degrees, which
/// from our camera is straight into the barrel.
pub const PLAN_GUN_REST: f32 = 0.3;
/// And which way, radians off the front: sideways, as the Strategy Center's (`NaturalTurretAngle`), so
/// that one sees how long it is.
pub const PLAN_GUN_SIDE: f32 = 1.15;
/// The work on Bombardment after which the gun is up, and only has to be laid.
const GUN_UP: f32 = 0.78;

/// Which way an idle lab's gun looks `t` seconds on, radians off where it rests: one way for a while,
/// then another (the Strategy Center's idle scan).
fn idle_look(t: f32) -> f32 {
    let n = (t / 3.5).floor() as i64 as u32;
    let k = (n.wrapping_mul(0x9e37_79b1).rotate_left(13).wrapping_mul(0x85eb_ca6b) >> 16) as f32 / 65_535.0;
    (k - 0.5) * 1.05
}

/// Which way the gun of a unit called `name` looks `t` seconds on while it has nothing to do, radians off
/// the front; `None` for one that keeps still.
///
/// src: Zero Hour's technical (`MinIdleScanAngle` 30, `MaxIdleScanAngle` 60, `MinIdleScanInterval` 5 s,
/// `MaxIdleScanInterval` 10 s) and its Sentry Drone (0 to 360 degrees, every 0.25 s once it is there).
fn scan(name: &str, t: f32) -> Option<f32> {
    let (every, least, most) = match name {
        "GLA Technical" => (7.5, 30.0f32, 60.0),
        "EU Sentry Drone" => (1.5, 0.0, 180.0),
        _ => return None,
    };
    let n = (t / every).floor() as i64 as u32;
    let k = n.wrapping_mul(0x9e37_79b1).rotate_left(13).wrapping_mul(0x85eb_ca6b) >> 16;
    let off = least + (most - least) * (k >> 1) as f32 / 32_767.0;
    Some(if k & 1 == 0 { off } else { -off }.to_radians())
}

/// Whether the gun of the lab `e` is on a target or lately was, and then points where the rules have
/// turned it: they keep it there between shots (`World::lay`).
pub fn lays(world: &g2_sim::World, e: &g2_sim::Entity) -> bool {
    let rests = world.rules.def(e.def).turret.map_or(0, |t| t.rests);
    e.laid > 0 && e.laid + rests >= world.tick()
}

/// How far the plans of the lab `e` are set up, 0 to 1, `ticks` into the match. One that is sold puts
/// them away before its walls come down.
fn plans(world: &g2_sim::World, e: &g2_sim::Entity, ticks: f32) -> [f32; 3] {
    if e.plan.is_none() {
        return [0.0; 3];
    }
    let (was, will) = (e.plan_parts(world.tick()), e.plan_parts(world.tick() + 1));
    let on = (ticks - world.tick() as f32).clamp(0.0, 1.0);
    let left = match world.standing_share(e) {
        Some(stands) => ((stands - 0.88) / 0.12).clamp(0.0, 1.0),
        None => 1.0,
    };
    std::array::from_fn(|k| {
        let out = was[k] as f32 + (will[k] as f32 - was[k] as f32) * on;
        out / g2_sim::defs::PLAN_TICKS as f32 * left
    })
}

/// Whether each of the doors of `e` is open, or on its way to be. A factory's opens for a unit about
/// to come out and stays open for a while after it. A plane's bay is open while it is on the ground
/// or coming down, and for one about to be put on its stand.
fn open_doors(world: &g2_sim::World, e: &g2_sim::Entity) -> [bool; BAYS] {
    let def = world.rules.def(e.def);
    let calls = def.door.zip(e.door).is_some_and(|(d, at)| {
        let tick = world.tick();
        (at.saturating_sub(d.opens)..=at + d.stays).contains(&tick)
    });
    let Some(hangar) = def.hangar else { return [calls; BAYS] };
    // Once out, a plane holds its own bay open, and not the next.
    let calls = calls && e.door.is_some_and(|at| world.tick() <= at);
    let mut open = [false; BAYS];
    let mut taken = [false; BAYS];
    for f in world.entities().filter(|p| p.hp > 0).filter_map(|p| p.flight).filter(|f| f.field == Some(e.id)) {
        taken[f.stand as usize] = true;
        open[f.stand as usize] = !matches!(f.phase, FlightPhase::Aloft { .. });
    }
    if let Some(next) = (0..hangar.stands as usize).find(|&k| !taken[k]) {
        open[next] = calls;
    }
    open
}

/// How many people the model of a crowd shows, however many it stands for (`Def::crowd`).
const CROWD: u8 = 6;

/// How many of a crowd's `CROWD` have fallen with `hp` of `max` hit points left: the last stands
/// as long as it has any.
fn fallen(hp: i32, max: i32) -> u8 {
    let (hp, max) = (hp.max(1) as i64, max.max(1) as i64);
    CROWD - ((hp * CROWD as i64 + max - 1) / max).clamp(1, CROWD as i64) as u8
}

/// Radians a second at most of what turns to a target without a turret in the rules, which have
/// their own rates for those (`g2_sim::defs::Turret`): the men on a roof, a gunship's guns.
const TURRET_SPEED: f32 = std::f32::consts::PI;
/// Radians a second a gun lays up or down: our own, so a howitzer reaches its longest shot's
/// 50 degrees in about a second, before its first shell (which takes its 2-6.5 s cooldown).
const ELEVATE_SPEED: f32 = 0.9;
/// The steepest a gun lays: about 70 degrees, a howitzer's limit; also the cap on a long
/// shell's arc.
pub const MAX_ELEVATION: f32 = 1.2;
/// How far before him a soldier plants a flag.
pub const POLE: f32 = 0.68;
/// Metres a soldier covers per stride cycle (a step with each foot).
const STRIDE: f32 = 1.6;
/// Radians a second the crank of a derrick's pump turns.
const PUMP_SPEED: f32 = 1.3;
/// Radians a sculpted soldier's gun points down while he isn't firing.
pub(crate) const LOWERED: f32 = 0.7;
/// Radians a worker bends down for a box.
const STOOP: f32 = 1.0;
/// Metres a gun kicks back when it fires, and seconds it takes to run out again.
const KICK: f32 = 0.35;
const KICK_SECS: f32 = 0.3;
/// Metres a tank's barrel runs back and seconds it takes to run out again.
///
/// src: Zero Hour's default `RecoilDamping`, `MaxRecoilDistance` (3 of its units) and
/// `RecoilSettleSpeed` (0.065 a frame).
const RECOIL: f32 = 0.75;
const RECOIL_SECS: f32 = 1.5;
/// Radians a second rotary barrels turn while they fire, and how fast they run up to that and down
/// again, `SPIN_HOLD` seconds after the last shot. Slow enough that six barrels are seen to turn
/// the way they do.
const SPIN: f32 = 14.0;
const SPIN_UP: f32 = 20.0;
const SPIN_DOWN: f32 = 7.0;
const SPIN_HOLD: f32 = 0.5;

/// Sets each root's `Pose` from its sim entity: its action as `rig.rs` reads it (a unit that
/// moved over the last step walks), the target its order or last shot says, and how far it
/// went since the last frame. A root whose entity is gone, or out of sight, keeps its last pose,
/// as `view.rs` keeps a remembered building's look.
pub fn drive(
    sim: Res<Sim>,
    fixed: Res<Time<Fixed>>,
    prev: Option<Res<crate::sim::Previous>>,
    fire: Option<Res<crate::sim::Fire>>,
    mut roots: Query<(&SimRef, &Transform, &mut Drive)>,
    real: Option<Res<Time<Real>>>,
    mut over: Local<Option<f32>>,
) {
    let world = &sim.world;
    // The rules' time stands still once a side has won; its soldiers cheer by our own.
    let clock = real.map_or(0.0, |r| r.elapsed_secs());
    let won = world.winner().map(|_| clock - *over.get_or_insert(clock));
    if won.is_none() {
        *over = None;
    }
    let won = won.filter(|t| *t < crate::stance::CHEER + 2.0 * crate::stance::LATE);
    let now = crate::rig::sim_seconds(&sim, &fixed);
    // The supply centers something is being unloaded at.
    let unloads = |e: &g2_sim::Entity| match e.order {
        g2_sim::Order::Gather { phase: g2_sim::entity::GatherPhase::Unloading { depot, .. }, .. } => Some(depot),
        _ => None,
    };
    let unloading: Vec<EntityId> = sim.world.entities().filter_map(unloads).collect();
    let tick_secs = 1.0 / g2_sim::TICKS_PER_SECOND as f32;
    for (r, tf, mut d) in &mut roots {
        let Some(e) = world.entity(r.0).filter(|e| sim.sees(e) || e.disguise.is_some()) else {
            // A lab that is out of sight as the match is loaded stands as it was last seen.
            if d.seen.is_none()
                && let Some(seen) = world.vision(sim.local).memory.get(&r.0)
            {
                d.pose.plans = seen.parts.map(|p| p as f32 / g2_sim::defs::PLAN_TICKS as f32);
                (d.pose.turret, d.pose.elevation) = (PLAN_GUN_SIDE, PLAN_GUN_REST);
            }
            continue;
        };
        let def = world.rules.def(e.def);
        // A lab has its gun for one of its plans.
        let plans = plans(world, e, now / tick_secs);
        let plan_gun = def.other.filter(|_| e.plan.is_some());
        let shot = fire.as_ref().and_then(|f| f.0.get(&r.0)).copied();
        let fired = shot.map_or(1e3, |(tick, ..)| now - tick as f32 * tick_secs);
        let lays = plan_gun.is_some() && lays(world, e);
        // A lab gets no order to fire: it is known what its gun is being turned onto.
        let found = e.laying.filter(|_| lays).and_then(|t| world.entity(t));
        let aimed =
            aim_target(&sim, r.0).or_else(|| found.map(|t| (to_world(t.pos), crate::view::flight_height(&sim, t))));
        let target = aimed.map(|(at, _)| at).or_else(|| shot.map(|(_, at, _)| to_world(at)));
        let aim = target.map(|at| {
            let local = tf.rotation.inverse() * (at - tf.translation);
            local.x.atan2(local.z)
        });
        // A gun lays for the weapon it has now: packed, a Thunderfist's direct-fire cannon
        // holds it about level; set up, its howitzer raises it.
        let weapon = def.weapon_for(e.deploy == DeployState::Deployed).or(plan_gun);
        let lift = match (target, weapon) {
            (Some(at), Some(w)) => {
                let (here, there) = (tf.translation.with_y(0.0), at.with_y(0.0));
                let ground = |p: Vec3| sim.ground_y(p.x, p.z);
                let air = aimed.map_or(0.0, |(_, h)| h);
                elevation(here.distance(there), ground(there) + air - ground(here), w)
            }
            // Between two shots it stays as it is.
            _ if lays && d.seen.is_some() => d.pose.elevation,
            // Seen for the first time in such a pause, as after loading a game, as if for half its range.
            (_, Some(w)) if lays => elevation(w.range.to_f32() / 2.0, 0.0, w),
            _ if plan_gun.is_some() => PLAN_GUN_REST,
            _ => 0.0,
        };
        // Forward distance since the last frame; the first frame after spawning covers none.
        let at = tf.translation;
        let forward = tf.rotation * Vec3::Z;
        let travel = d.last.map_or(0.0, |before| (at - before).dot(forward));
        d.last = Some(at);
        // A turret seen for the first time is already on its target (a frame rendered mid-
        // fight), and its gun laid; after that they swing at their rates over the sim time
        // passed.
        let want = aim.unwrap_or(0.0);
        let (turret, elevation) = match d.seen {
            None => (want, lift),
            Some(then) => {
                let secs = (now - then).max(0.0);
                let step = secs * TURRET_SPEED;
                let delta = (want - d.pose.turret + std::f32::consts::PI).rem_euclid(TAU) - std::f32::consts::PI;
                let lay = ELEVATE_SPEED * secs;
                (
                    d.pose.turret + delta.clamp(-step, step),
                    d.pose.elevation + (lift - d.pose.elevation).clamp(-lay, lay),
                )
            }
        };
        // One the rules turn is where they have it; a vehicle without one has turned as a whole.
        let alpha = if sim.speed == 0 { 1.0 } else { fixed.overstep_fraction() };
        let turret = match (&prev, def.turret) {
            (Some(p), Some(_)) => p.bearings(e, alpha)[1],
            (None, Some(_)) => crate::sim::Previous::default().bearings(e, 1.0)[1],
            (_, None) if def.is_unit() && e.flight.is_none() => 0.0,
            _ => turret,
        };
        // An idle gun looks about.
        let works = e.owner.is_some() && e.is_complete() && e.works(world.rules);
        let turret = if plan_gun.is_some() {
            let idle = !lays && works && plans[0] >= 1.0;
            let rest = if lays { 0.0 } else { PLAN_GUN_SIDE };
            let want = rest + if idle { idle_look(now + d.phase) } else { 0.0 };
            d.look = d.seen.map_or(want, |then| {
                let step = (now - then).max(0.0) * if lays { 4.0 } else { 0.6 };
                d.look + (want - d.look).clamp(-step, step)
            });
            turret + d.look
        } else if let Some(look) = scan(def.name, now + d.phase).filter(|_| def.turret.is_some()) {
            let idle = aim.is_none() && !self::lays(world, e) && e.is_complete();
            let want = if idle { look } else { 0.0 };
            d.look = d.seen.map_or(want, |then| {
                let step = (now - then).max(0.0) * if idle { 1.6 } else { 5.0 };
                d.look + (want - d.look).clamp(-step, step)
            });
            turret + d.look
        } else {
            turret
        };
        let worked = match d.seen {
            None => now + d.phase,
            Some(then) => d.pose.worked + if works { (now - then).max(0.0) } else { 0.0 },
        };
        // The hull rocks by the frames that went by: back from a shot, and as it starts and stops.
        let frame = |t: f32| (t / tick_secs + 1e-3).floor();
        let frames = d.seen.map_or(0.0, |then| frame(now) - frame(then)).clamp(0.0, 10.0) as u32;
        let springs = springs(def);
        // How far it turned over the last step, and drove.
        let turning = prev.as_ref().map_or(0.0, |p| p.bearings(e, 1.0)[0] - p.bearings(e, 0.0)[0]);
        let gone = prev.as_ref().and_then(|p| p.0.get(&r.0)).map_or(Vec3::ZERO, |&b| to_world(e.pos) - to_world(b));
        let went = gone.length();
        if let Some(h) = hover(def).filter(|_| e.sent.is_none()) {
            let gone = gone / sim.speed.max(1) as f32;
            // One that turns on its own on an airfield leans by `view::interpolate`.
            let aside = if e.flight.is_some() { 0.0 } else { gone.dot(Vec3::new(forward.z, 0.0, -forward.x)) };
            let way = Vec2::new(aside, gone.dot(forward));
            for _ in 0..frames {
                let at = h.step(&mut d.hover, way);
                d.lie = Rock { at, was: d.lie.at, rate: Vec2::ZERO };
            }
            if h.sways != Vec2::ZERO {
                let up = (crate::view::flight_height(&sim, e) / crate::view::FLIGHT_HEIGHT).clamp(0.0, 1.0);
                d.sway = Quat::IDENTITY.slerp(h.sway(frame(now)), up);
            }
        }
        let mut steer = d.pose.steer;
        if let Some(s) = &springs {
            let yaw = forward.x.atan2(forward.z);
            let moved = |(was, way, _): (Vec3, f32, Vec2)| was.distance_squared(at) > 1e-6 || (way - yaw).abs() > 1e-3;
            if d.stood.is_none_or(moved) {
                let lies = slope(|x, z| sim.ground_y(x, z), at, yaw, def.radius.to_f32());
                d.stood = Some((at, yaw, lies));
                if d.seen.is_none() {
                    d.lie = Rock::still(lies);
                }
            }
            let mut goal = d.stood.map_or(Vec2::ZERO, |s| s.2);
            if s.leans {
                let second = g2_sim::TICKS_PER_SECOND as f32;
                goal.y -= banked(went * second, turning * second);
            }
            // Zero Hour's `WHEEL_SMOOTHNESS`: a tenth of the way a frame.
            let turned =
                if turning.abs() < 1e-4 { 0.0 } else { turning.signum() * if travel < 0.0 { -1.0 } else { 1.0 } };
            steer += (turned * s.lock - steer) * (1.0 - 0.9f32.powi(frames as i32));
            for k in 0..frames {
                let pace = went / def.speed().to_f32().max(1e-3);
                let bump = s.bounce * pace.min(1.0);
                if pace > 0.1 && d.lie.rate.x.abs() < bump / 4.0 && d.lie.rate.y.abs() < bump / 8.0 {
                    let tick = frame(now) as u32 - k;
                    let odd = (tick ^ r.0.index).wrapping_mul(0x9e37_79b1) >> 30;
                    let way = |bit: u32| if odd & bit == 0 { -1.0 } else { 1.0 };
                    d.lie.rate += Vec2::new(way(1), way(2) / 2.0) * bump;
                }
                d.lie.pull(s, goal);
            }
        }
        if let (Some(s), true) = (&springs, frames > 0) {
            let turned = |bearing: f32| Vec2::new(bearing.cos(), bearing.sin());
            if let (Some((tick, at, _)), Some(w)) = (shot, weapon)
                && tick != d.shot
            {
                d.shot = tick;
                let local = tf.rotation.inverse() * (to_world(at) - tf.translation);
                d.rock.rate += turned(local.x.atan2(local.z)) * recoil(def, w);
            }
            // A start or stop tips it as far as it goes; a little slower or faster, not at all.
            let top = def.speed().to_f32();
            let pace = went / (sim.speed.max(1) as f32 * top.max(1e-3));
            let jump = (pace - d.pace).clamp(-1.0, 1.0);
            if s.surges && jump.abs() > 0.3 {
                d.rock.rate.x += jump * s.limit;
            }
            d.pace = pace;
            for _ in 0..frames {
                d.rock.step(s);
            }
        }
        // Of twin cannon each runs back by itself.
        let cannon = weapon.is_some_and(|w| recoil(def, w) > 0.0);
        let mut twin = None;
        if cannon && crate::fx::twin(e.def) {
            if let Some((_, _, nth)) = shot {
                d.sides[(crate::fx::muzzle(e.def, nth, crate::sculpt::Arm::Gun).at.x < 0.0) as usize] = now - fired;
            }
            twin = Some(d.sides.map(|at| now - at));
        }
        // Rotary guns are quick to run up and slow to run down.
        let secs = d.seen.map_or(0.0, |then| (now - then).clamp(0.0, 0.5));
        // Those on top of a tank turn as they fire, not as its cannon does.
        let top = fire.as_ref().and_then(|f| f.1.get(&r.0)).map_or(1e3, |s| now - s.0 as f32 * tick_secs);
        let turned = if crate::fx::hits_from_top(def) { top } else { fired };
        let (want, by) = if turned < SPIN_HOLD { (SPIN, SPIN_UP) } else { (0.0, SPIN_DOWN) };
        d.spin += (want - d.spin).clamp(-by * secs, by * secs);
        let spun = (d.pose.spun + d.spin * secs).rem_euclid(TAU);
        // Doors go at the rules' speed; one seen for the first time is where it is going.
        let mut doors = d.pose.doors;
        if let Some(door) = def.door {
            for (at, open) in doors.iter_mut().zip(open_doors(world, e)) {
                let ticks = if open { door.opens } else { door.closes };
                *at = match (d.seen, e.door) {
                    (Some(then), _) => {
                        let step = (now - then).max(0.0) / (ticks.max(1) as f32 * tick_secs);
                        (*at + if open { step } else { -step }).clamp(0.0, 1.0)
                    }
                    (None, Some(tick)) if def.hangar.is_none() => swung(&door, tick, now),
                    (None, _) => f32::from(open),
                };
            }
        }
        let seen = d.seen.replace(now).is_some();
        d.def = Some(e.def);
        let mut busy = false;
        let (pace, aiming) = if def.is_unit() {
            let moved = prev.as_ref().and_then(|p| p.0.get(&r.0)).map(|&b| (to_world(e.pos) - to_world(b)).length());
            match crate::rig::action(&sim, r.0, moved) {
                Action::Moving => {
                    let per_tick = match e.order {
                        // The badly damaged fall behind.
                        Order::Move { pace, .. } | Order::AttackMove { pace, .. } => {
                            pace.min(world.speed_of(e)).to_f32()
                        }
                        _ => world.speed_of(e).to_f32(),
                    };
                    (per_tick * g2_sim::TICKS_PER_SECOND as f32, false)
                }
                Action::Attacking => {
                    busy = true;
                    (0.0, aim.is_some())
                }
                // Whoever fires from inside has no order to.
                _ => (0.0, e.inside.is_some() && aim.is_some()),
            }
        } else {
            (0.0, false)
        };
        // On his way he only walks.
        let shots = aiming.then(|| (fired, shot.map_or(0, |s| s.2)));
        let work = (pace == 0.0).then(|| crate::work::of(&sim, e, alpha, busy, shots)).flatten();
        // Whoever walks, aims, works or carries isn't idle.
        let rests = pace == 0.0 && !aiming && !busy && work.is_none() && e.inside.is_none();
        d.idle = rests.then(|| d.idle.unwrap_or(if seen { now } else { f32::MIN }));
        let cheer =
            won.filter(|_| e.owner.is_some_and(|o| world.won(o))).map(|t| t - crate::stance::LATE * d.phase.fract());
        let pace = if cheer.is_some() { 0.0 } else { pace };
        let working = e.owner.is_some() && e.is_complete() && e.powered;
        let busy = !e.is_complete() || !e.queue.is_empty() || unloading.contains(&e.id);
        let secs = d.seen.map_or(0.0, |then| (now - then).max(0.0));
        let wind = tf.rotation.inverse() * crate::fx::WIND;
        d.berth = tf.rotation.inverse() * crate::haul::berth(&sim, e, alpha);
        let weapon = def.role() == Some(g2_sim::BuildingRole::Superweapon);
        if weapon {
            d.salvo = crate::arms::Salvo::of(world, e, d.salvo);
        }
        // And what is put on a building comes out of it.
        let arms = weapon.then(|| crate::arms::stance(world, e, d.salvo, now / tick_secs)).flatten();
        let arms = arms.unwrap_or_else(|| crate::arms::Stance { open: crate::worn::out(world, e), left: 0 });
        d.pose = Pose {
            haul: crate::haul::of(&sim, e, tf, alpha),
            t: now + d.phase,
            pace,
            aiming,
            turret,
            elevation,
            fired,
            cannon,
            twin,
            spun,
            travel: d.pose.travel + travel,
            steer,
            // A rocket beside a gun has its own time to be ready in.
            spent: if e.second_at > 0 { e.second_at > world.tick() } else { e.cooldown > 0 },
            unit: def.is_unit(),
            doors,
            arms,
            plans,
            worked,
            busy: d.pose.busy + if busy { secs } else { 0.0 },
            working,
            wind: (-wind.z).atan2(wind.x),
            gust: crate::fx::gust(now),
            blown: crate::fx::blown(now),
            crowd: def.crowd > 0,
            fallen: if def.crowd > 0 { fallen(e.hp, world.max_hp(e)) } else { 0 },
            joints: work.map_or_else(Joints::default, |w| w.joints(now + d.phase)),
            work: work.filter(|_| cheer.is_none()),
            idle: d.idle.map_or(0.0, |since| now - since),
            hurt: world.battered(e),
            cheer,
        };
    }
}

/// What entity `id` attacks, by its order: where it stands and how high it flies.
fn aim_target(sim: &Sim, id: EntityId) -> Option<(Vec3, f32)> {
    let t = sim.world.entity(sim.world.entity(id)?.aims_at(sim.world.tick())?)?;
    Some((to_world(t.pos), crate::view::flight_height(sim, t)))
}

/// Radians above level a gun of weapon `w` lays to hit a point `run` away across the ground and
/// `rise` above its own ground: for a shell, the angle it leaves at on the curve `fx.rs` draws, so
/// the barrel points along the shell's first stretch; for direct fire, the line from muzzle to
/// target, as the tracer runs. Never below level nor past `MAX_ELEVATION`.
pub fn elevation(run: f32, rise: f32, w: g2_sim::defs::Weapon) -> f32 {
    use crate::fx::{SHELL_LAND, SHELL_MUZZLE, TRACER_HIT, TRACER_MUZZLE};
    let slope = match w.shell {
        Some(s) => {
            let land = rise + SHELL_LAND - SHELL_MUZZLE;
            match s.arc {
                Some(a) => {
                    let share = a.percent[0] as f32 / 100.0;
                    (land.max(0.0) + a.heights[0].to_f32()) / (share * run).max(1.0)
                }
                None => {
                    // The view draws a shell from the tick it was fired, one more than it flies.
                    let ticks = w.shell_ticks(s, g2_sim::Fx::from_ratio((run * 256.0) as i64, 256)) + 1;
                    crate::fx::launch_slope(run, ticks as f32 / g2_sim::TICKS_PER_SECOND as f32, land)
                }
            }
        }
        None => (rise + TRACER_HIT - TRACER_MUZZLE) / run.max(1.0),
    };
    slope.atan().clamp(0.0, MAX_ELEVATION)
}

/// Puts every moving part where its root's `Pose` has it, and a tread on the mesh of its run.
/// Parts at rest are left untouched, so they cost nothing downstream, and the gear of a battle plan that
/// isn't out isn't drawn.
#[allow(clippy::type_complexity)]
pub fn pose_parts(
    far: Option<Res<crate::view::FarView>>,
    roots: Query<&Drive>,
    mut parts: Query<(&Moving, &mut Transform, Option<&mut Visibility>, Option<(&Tread, &mut Mesh3d)>)>,
) {
    let far = far.is_some_and(|f| f.0);
    for (m, mut tf, visible, tread) in &mut parts {
        let Ok(d) = roots.get(m.owner) else { continue };
        tf.set_if_neq(place(m.motion, &m.rest, &d.pose));
        // What isn't there costs nothing to draw.
        if let (true, Some(mut visible)) = (m.motion.comes_and_goes(), visible) {
            let there = tf.scale != Vec3::ZERO;
            visible.set_if_neq(if there { Visibility::Inherited } else { Visibility::Hidden });
        }
        if let Some((tread, mut mesh)) = tread {
            let want = &if far { &tread.far } else { &tread.near }[tread_phase(d.pose.travel)];
            if mesh.0 != *want {
                mesh.0 = want.clone();
            }
        }
    }
}

/// Which of a tread's `TREAD_PHASES` meshes shows it `travel` metres along: one step per
/// `TREAD_PITCH / TREAD_PHASES` driven, backwards when backing up.
pub fn tread_phase(travel: f32) -> usize {
    let step = TREAD_PITCH / TREAD_PHASES as f32;
    ((travel / step).floor() as i64).rem_euclid(TREAD_PHASES as i64) as usize
}

/// Where a part that moves by `motion` and sits at `rest` is in pose `p`.
pub fn place(motion: Motion, rest: &Transform, p: &Pose) -> Transform {
    match motion {
        Motion::Still | Motion::Tread | Motion::Rider => *rest,
        Motion::Spin { pivot, rate } if p.unit || p.working => {
            turn(rest, pivot, Quat::from_rotation_y((p.t * rate).rem_euclid(TAU)))
        }
        Motion::Spin { .. } => *rest,
        Motion::Prop { pivot, rate } => turn(rest, pivot, Quat::from_rotation_z((p.t * rate).rem_euclid(TAU))),
        Motion::Slew { pivot, swing, rate } => turn(rest, pivot, Quat::from_rotation_y(swing * (p.busy * rate).sin())),
        Motion::Pump { .. } if !p.working => *rest,
        Motion::Pump { beam, axle, tail, throw, limb } => {
            let at = (p.t * PUMP_SPEED).rem_euclid(TAU);
            let rock = (throw * at.sin() / tail).asin();
            match limb {
                Jack::Crank => turn(rest, axle, Quat::from_rotation_x(at)),
                Jack::Beam => turn(rest, beam, Quat::from_rotation_x(rock)),
                Jack::Rod => {
                    let head = rest.translation.z - beam.z;
                    Transform { translation: rest.translation - Vec3::Y * head * rock.sin(), ..*rest }
                }
                Jack::Link => {
                    let pin = |at: f32| axle + throw * Vec3::new(0.0, at.sin(), -at.cos());
                    let end = |rock: f32| beam + tail * Vec3::new(0.0, rock.sin(), -rock.cos());
                    let (was, is) = (end(0.0) - pin(0.0), end(rock) - pin(at));
                    let tilt = Quat::from_rotation_arc(was.normalize(), is.normalize());
                    let laid = turn(rest, pin(0.0), tilt);
                    Transform { translation: laid.translation + pin(at) - pin(0.0), ..laid }
                }
            }
        }
        Motion::Turret(pivot) => turn(rest, pivot, Quat::from_rotation_y(p.turret)),
        Motion::Barrel { pivot, trunnion } => {
            // Back along the bore, then laid about the trunnion, then turned with the turret.
            let back = Transform { translation: rest.translation - Vec3::Z * run_back(p, trunnion.x), ..*rest };
            let laid = turn(&back, trunnion, Quat::from_rotation_x(-p.elevation));
            turn(&laid, pivot, Quat::from_rotation_y(p.turret))
        }
        Motion::Rotary { hub, mount } => {
            let spun = turn(rest, hub, Quat::from_rotation_z(p.spun));
            match mount {
                Some((pivot, trunnion)) => place(Motion::Barrel { pivot, trunnion }, &spun, p),
                None => spun,
            }
        }
        Motion::Flag { pole, k, len } => flag(rest, pole, k, len, p),
        Motion::Wheel(radius) => {
            Transform { rotation: Quat::from_rotation_x((p.travel / radius).rem_euclid(TAU)) * rest.rotation, ..*rest }
        }
        Motion::Steered { radius, way } => {
            let rolled = place(Motion::Wheel(radius), rest, p);
            Transform { rotation: Quat::from_rotation_y(p.steer * way) * rolled.rotation, ..rolled }
        }
        Motion::Missile { .. } if p.spent => Transform { scale: Vec3::ZERO, ..*rest },
        Motion::Missile { pivot, trunnion } => place(Motion::Barrel { pivot, trunnion }, rest, p),
        Motion::Soldier { k, feet, hip, limb } => soldier(rest, k, feet, hip, limb, p),
        Motion::Haul(gear) => haul(rest, gear, p),
        Motion::Door { bay, leaf } => door(rest, leaf, p.doors[bay as usize]),
        Motion::Plan(stage) => staged(rest, &stage, p),
        Motion::Arms(part) => readied(rest, &part, &p.arms),
    }
}

/// Part `gear` of a load and its lifting gear (`haul.rs`).
fn haul(rest: &Transform, gear: Gear, p: &Pose) -> Transform {
    let h = &p.haul;
    let gone = Transform { scale: Vec3::ZERO, ..*rest };
    let swing = Quat::from_rotation_y(h.swing);
    // Where the line runs down from, and how far off that the hook is: it swings a little.
    let top = |r: Rig| match r.foot {
        Some(foot) => foot + swing * (r.top - foot - Vec3::Z * h.reach),
        None => r.top,
    };
    let sway = 0.035 * h.drop;
    let down = Vec3::new(sway * (p.t * 2.1).sin(), -h.drop, sway * (p.t * 1.7).cos());
    let hanging = |r: Rig| Transform {
        translation: top(r) + swing * (rest.translation - r.top) + down,
        rotation: swing * rest.rotation,
        scale: rest.scale,
    };
    // Shares are whole numbers of things but for rounding.
    let there = |k: u8, of: u8| h.full * of as f32 > k as f32 + 0.01;
    match gear {
        Gear::Load { k, of } if there(k, of) => *rest,
        Gear::Slung { k, of, .. } if there(k, of) => {
            Transform { translation: rest.translation + if h.whole { down } else { Vec3::ZERO }, ..*rest }
        }
        Gear::Slung { k, of, rig } if h.hung && (k == 0 || there(k - 1, of)) => {
            // It comes up under the middle, no further than its place, and slides over to that.
            let low = Vec3::new(rest.translation.x, rig.top.y - SLING, rig.top.z) + down;
            let low = low.with_y(low.y.min(rest.translation.y));
            Transform { translation: low.lerp(rest.translation, h.stow), ..*rest }
        }
        Gear::Load { .. } | Gear::Slung { .. } => gone,
        Gear::Line(r) => {
            let (from, long) = (top(r), rest.scale.y);
            let to = from + down - Vec3::Y * long;
            let run = to - from;
            Transform {
                translation: from + run / 2.0,
                rotation: Quat::from_rotation_arc(Vec3::NEG_Y, run.normalize_or(Vec3::NEG_Y)),
                scale: rest.scale.with_y(run.length()),
            }
        }
        Gear::Hook(r) => hanging(r),
        Gear::Held(r) if h.hung => hanging(r),
        Gear::Held(_) => gone,
        Gear::Boom(r) => turn(rest, r.foot.unwrap_or(r.top), swing),
        Gear::Slide(r) => {
            let long = rest.scale.z;
            let out = Transform {
                translation: rest.translation - Vec3::Z * h.reach / 2.0,
                scale: rest.scale.with_z(long + h.reach),
                ..*rest
            };
            turn(&out, r.foot.unwrap_or(r.top), swing)
        }
    }
}

/// A part that a battle plan brings out, or that makes way for one (`models::Stage`).
fn staged(rest: &Transform, s: &Stage, p: &Pose) -> Transform {
    let share = s.share(p.plans);
    let smooth = |from: f32, to: f32| {
        let t = ((share - from) / (to - from).max(1e-3)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let done = smooth(s.span.0, s.span.1);
    let away = if s.out { 1.0 - done } else { done };
    // What is stowed, or has sunk out of the way, isn't there.
    if away >= 1.0 && (s.out || s.by != Vec3::ZERO) {
        return Transform { scale: Vec3::ZERO, ..*rest };
    }
    let laid = smooth(GUN_UP, 1.0);
    let mut tf = *rest;
    if let Also::Barrel(trunnion) = s.also {
        let up = std::f32::consts::FRAC_PI_2;
        tf.translation -= Vec3::Z * run_back(p, trunnion.x);
        tf = turn(&tf, trunnion, Quat::from_rotation_x(-(up + (p.elevation - up) * laid)));
    }
    if away > 0.0 {
        let size = Vec3::ONE.lerp(s.size, away);
        tf.translation = s.pivot + (tf.translation - s.pivot) * size;
        tf.scale *= size;
        tf = turn(&tf, s.pivot, Quat::from_scaled_axis(s.tilt * away));
        tf.translation += s.by * away;
    }
    match s.also {
        Also::Turret | Also::Barrel(_) => turn(&tf, s.pivot, Quat::from_rotation_y(p.turret * laid)),
        Also::Sweep(hub, rate) => turn(&tf, hub, Quat::from_rotation_y((p.worked * rate).rem_euclid(TAU))),
        Also::Nothing => tf,
    }
}

/// Part of a superweapon that stands as `arms` says.
fn readied(rest: &Transform, r: &Readied, arms: &crate::arms::Stance) -> Transform {
    let t = ((arms.open - r.span.0) / (r.span.1 - r.span.0).max(1e-3)).clamp(0.0, 1.0);
    let away = 1.0 - t * t * (3.0 - 2.0 * t);
    // A rocket that is down is under the ground.
    if r.rocket.is_some_and(|k| k < arms.left || away >= 1.0) {
        return Transform { scale: Vec3::ZERO, ..*rest };
    }
    let size = Vec3::ONE.lerp(r.size, away);
    let small =
        Transform { translation: r.pivot + (rest.translation - r.pivot) * size, scale: rest.scale * size, ..*rest };
    let mut tf = turn(&small, r.pivot, Quat::from_scaled_axis(r.tilt * away));
    tf.translation += r.by * away;
    tf
}

/// How far below the top of its line, reeled in, the middle of what hangs on the lifter's hook is.
pub const SLING: f32 = 0.7;

/// Part of a door that is `open` of the way open, 0 to 1.
fn door(rest: &Transform, leaf: Leaf, open: f32) -> Transform {
    if open <= 0.0 {
        return *rest;
    }
    match leaf {
        Leaf::Slide { by, full } => {
            Transform { translation: rest.translation + by * (open / full.max(1e-3)).min(1.0), ..*rest }
        }
        Leaf::Fold { hinge, half, lower } => {
            let up = FOLDED * open;
            if !lower {
                return turn(rest, hinge, Quat::from_rotation_x(-up));
            }
            // Its top goes out with the upper's foot, its own foot straight up the mouth.
            let (sin, cos) = up.sin_cos();
            let foot = hinge - Vec3::Y * half;
            let shut = turn(rest, foot, Quat::from_rotation_x(up));
            let by = Vec3::new(0.0, half * (1.0 - cos), half * sin);
            Transform { translation: shut.translation + by, ..shut }
        }
    }
}

/// `tf` turned by `q` about `pivot`. No turn leaves it exactly as it is, so a part at rest
/// keeps its rest transform to the bit and `pose_parts` doesn't touch it.
pub(crate) fn turn(tf: &Transform, pivot: Vec3, q: Quat) -> Transform {
    if q == Quat::IDENTITY {
        return *tf;
    }
    Transform { translation: pivot + q * (tf.translation - pivot), rotation: q * tf.rotation, scale: tf.scale }
}

/// Segment `k` of a flag on a pole through `pole`, each segment `len` long: a chain from the
/// pole streaming downwind (`Pose::wind`), every joint swinging a little further than the one
/// before it in a wave that runs out to the fly, faster and wider in a gust; in a lull the
/// cloth sags toward the pole.
fn flag(rest: &Transform, pole: Vec3, k: u8, len: f32, p: &Pose) -> Transform {
    // Radians the wave has run: 4 a second in a lull, 9 in a full gust.
    let run = 4.0 * p.t + 5.0 * p.blown;
    let swing = 0.12 + 0.22 * p.gust;
    let sag = Quat::from_rotation_z(-(1.0 - p.gust) * 0.7);
    let joint = |j: u8| {
        let yaw = p.wind + swing * (j as f32 + 1.0) * (run - j as f32 * 0.9).sin();
        Quat::from_rotation_y(yaw) * sag
    };
    let start = (0..k).fold(pole, |at, j| at + joint(j) * Vec3::X * len);
    let q = joint(k);
    Transform { translation: start + q * Vec3::X * (len / 2.0), rotation: q * rest.rotation, scale: rest.scale }
}

/// How far back a barrel is whose trunnion is `x` to the side.
fn run_back(p: &Pose, x: f32) -> f32 {
    let fired = match p.twin {
        // What twin cannon share stays where it is.
        Some(_) if x == 0.0 => return 0.0,
        Some(sides) => sides[(x < 0.0) as usize],
        None => p.fired,
    };
    if !p.cannon {
        KICK * kick(fired)
    } else if fired < 0.0 {
        0.0
    } else {
        RECOIL * (1.0 - fired / RECOIL_SECS).max(0.0)
    }
}

/// Leans every hull as its springs have it, and holds a lifter over its dock.
pub fn rock_hulls(
    fixed: Res<Time<Fixed>>,
    roots: Query<(&Drive, &Children)>,
    mut hulls: Query<&mut Transform, With<crate::view::Body>>,
    mut legs: Query<&mut Transform, (With<crate::view::Outriggers>, Without<crate::view::Body>)>,
) {
    for (d, children) in &roots {
        for &c in children {
            if let Ok(mut tf) = legs.get_mut(c) {
                // They stand on the ground, whatever the hull does on its springs.
                let lean = d.lie.lean(fixed.overstep_fraction());
                if tf.rotation != lean {
                    tf.rotation = lean;
                }
            }
            if let Ok(mut tf) = hulls.get_mut(c) {
                let lean = d.lean(fixed.overstep_fraction());
                if tf.rotation != lean {
                    tf.rotation = lean;
                }
                if tf.translation != d.berth {
                    tf.translation = d.berth;
                }
            }
        }
    }
}

/// How far back a gun is, as a share of `KICK`, `s` seconds after it fired: all the way at
/// once, then running out again.
fn kick(s: f32) -> f32 {
    if s < 0.0 { 0.0 } else { (1.0 - s / KICK_SECS).max(0.0).powi(2) }
}

/// Soldier `k`'s part `limb`: walking, legs swing from the hip and the body bobs and leans
/// into the stride; standing, the body shifts its weight a little; attacking, the rifle comes
/// up to the shoulder, kicks as it fires, and the whole soldier faces the target. His squad
/// mates step and sway out of time with him.
fn soldier(rest: &Transform, k: u8, feet: Vec3, hip: f32, limb: Limb, p: &Pose) -> Transform {
    let t = p.t + k as f32 * 0.37;
    if k > 0 && k >= CROWD - p.fallen {
        return Transform { scale: Vec3::ZERO, ..*rest };
    }
    let shown = match limb {
        Limb::Arms(_) => !p.haul.hands && p.work.is_none_or(|w| w.tools().is_empty()),
        Limb::Tool(tool, _) => p.work.is_some_and(|w| w.tools().contains(&tool)),
        Limb::Hold(_) => p.haul.hands,
        Limb::Parcel(_) => p.haul.boxed,
        _ => true,
    };
    if !shown {
        return Transform { scale: Vec3::ZERO, ..*rest };
    }
    if let (Limb::Tool(tool @ (Tool::Pole | Tool::Cloth), _), Some(work)) = (limb, p.work) {
        return work.flag(tool, rest, feet + Vec3::Z * POLE, p.wind, t);
    }
    // Longer legs take longer steps.
    let stride = TAU * t * p.pace / (STRIDE * hip / SOLDIER_HIP);
    let j = crate::stance::joints(p, k, t, stride, hip);
    let leg = match limb {
        Limb::LeftLeg | Limb::LeftShin(_) => Some((1.0, j.legs[0])),
        Limb::RightLeg | Limb::RightShin(_) => Some((-1.0, j.legs[1])),
        _ => None,
    };
    let mut tf = match limb {
        Limb::LeftShin(knee) => turn(rest, knee, Quat::from_rotation_x(j.knees[0])),
        Limb::RightShin(knee) => turn(rest, knee, Quat::from_rotation_x(j.knees[1])),
        _ => *rest,
    };
    if let Limb::Hold(shoulder) | Limb::Parcel(shoulder) = limb {
        // Down to the ground in front of him as he bends, the rest is his back's.
        tf = turn(&tf, feet + Vec3::Y * shoulder, Quat::from_rotation_x(p.haul.stoop * 0.35));
    }
    let bow = p.haul.stoop * STOOP + j.bow;
    if let Limb::Arms(shoulder) = limb {
        if p.aiming {
            tf.translation -= Vec3::Z * 0.4 * KICK * kick(p.fired);
        } else {
            tf = turn(&tf, feet + Vec3::Y * shoulder, Quat::from_rotation_x(LOWERED));
        }
        let down = p.work.map_or(0.0, |w| w.pelts(k)) - j.arms;
        if down != 0.0 {
            tf = turn(&tf, feet + Vec3::Y * shoulder, Quat::from_rotation_x(down));
        }
    }
    if let (Limb::Arms(shoulder), true) = (limb, j.dip != 0.0) {
        tf = turn(&tf, feet + Vec3::Y * shoulder, Quat::from_rotation_z(-j.dip));
    }
    if let (Limb::Tool(tool, shoulder), Some(work)) = (limb, p.work) {
        tf = turn(&tf, feet + Vec3::Y * shoulder, Quat::from_rotation_x(work.arms(tool)));
    }
    if leg.is_none() && (bow, j.twist) != (0.0, 0.0) {
        let bent = Quat::from_rotation_y(j.twist) * Quat::from_rotation_x(bow);
        tf = turn(&tf, feet + Vec3::Y * hip, bent);
    }
    if let Some((side, swing)) = leg
        && (swing, j.splay) != (0.0, 0.0)
    {
        let hip = Vec3::new(rest.translation.x, feet.y + hip, rest.translation.z);
        tf = turn(&tf, hip, Quat::from_rotation_z(side * j.splay) * Quat::from_rotation_x(-swing));
    }
    if p.pace > 0.0 {
        if leg.is_none() {
            // Leaning into the walk.
            tf = turn(&tf, feet + Vec3::Y * hip, Quat::from_rotation_x(0.12));
        }
    } else if leg.is_none() {
        let sway = 0.035 * (t * 1.1).sin();
        tf = turn(&tf, feet, Quat::from_rotation_z(sway));
        tf.translation.y += 0.015 * (t * 2.3).sin();
    }
    if leg.is_none() && j.lean != 0.0 {
        tf = turn(&tf, feet + Vec3::Y * hip, Quat::from_rotation_z(-j.lean));
    }
    if p.aiming {
        let gun = match limb {
            Limb::Launcher => Some(Vec3::ZERO),
            _ => None,
        };
        if let Some(up) = gun {
            tf.translation += up - Vec3::Z * 0.4 * KICK * kick(p.fired);
        }
    }
    tf.translation.y -= j.down;
    tf
}

/// Where a part of a soldier is who hangs in the straps of a parachute, his feet at the origin: his
/// arms up at them, his legs loose. `None` for what he hasn't on him.
pub fn hanging(p: &crate::models::Part) -> Option<Transform> {
    let Motion::Soldier { k: 0, feet, hip, limb } = p.motion else { return None };
    let (rest, hips) = (p.transform(), feet + Vec3::Y * hip);
    let tf = match limb {
        Limb::Hold(_) | Limb::Parcel(_) => return None,
        Limb::Arms(shoulder) => turn(&rest, feet + Vec3::Y * shoulder, Quat::from_rotation_x(-1.2)),
        Limb::LeftLeg => turn(&rest, hips, Quat::from_rotation_x(-0.35)),
        Limb::RightLeg => turn(&rest, hips, Quat::from_rotation_x(0.2)),
        _ => rest,
    };
    Some(Transform { translation: tf.translation - feet, ..tf })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_idle_technical_looks_to_either_side() {
        let all: Vec<f32> = (0..200).map(|k| scan("GLA Technical", k as f32 * 7.5).unwrap().to_degrees()).collect();
        assert!(all.iter().all(|a| (29.9..60.1).contains(&a.abs())), "{all:?}");
        assert!(all.iter().filter(|a| **a > 0.0).count().abs_diff(100) < 30);
        assert!(scan("GLA Gun Truck", 1.0).is_none());
    }
    use crate::models::Part;

    /// Every part of every model, at rest transform.
    fn all_parts() -> Vec<Part> {
        let mut out = Vec::new();
        for def in g2_rules::rules().defs {
            out.extend(crate::models::parts_for(def));
            out.extend(crate::models::scaffold(def.radius.to_f32() * 1.75, 7.0));
        }
        out
    }

    /// A unit that stands, has driven nowhere, has no target and hasn't fired holds its rest
    /// pose: legs, wheels, treads, turrets, barrels, all of it; only a soldier's weight shift
    /// moves him, never his legs. Its rotors still turn; an idle building's fans, dish and
    /// pumpjack don't. A walking soldier swings his legs from the hip, opposite ways.
    #[test]
    fn a_standing_unit_holds_its_rest_pose() {
        let still = Pose { t: 12.3, fired: 1e3, unit: true, ..Pose::default() };
        let idle = Pose { unit: false, ..still };
        for p in all_parts() {
            let rest = p.transform();
            let at = place(p.motion, &rest, &still);
            match p.motion {
                Motion::Spin { .. } => assert_eq!(place(p.motion, &rest, &idle), rest, "{p:?} turns idle"),
                Motion::Prop { .. } | Motion::Slew { .. } | Motion::Flag { .. } => {}
                Motion::Soldier { limb: Limb::Body | Limb::Launcher, .. } => {
                    // The shift is a small lean about the feet, so a taller figure (a hero)
                    // moves its head further: the limit is a soldier's, scaled by height.
                    let tall = (rest.translation.y / 1.4).max(1.0);
                    assert!((at.translation - rest.translation).length() < 0.06 * tall, "{p:?} shifts too far: {at:?}");
                }
                Motion::Soldier { limb: Limb::Arms(_), .. } => {
                    // Down while he stands, and as modelled while he takes aim.
                    assert!(at.rotation.angle_between(rest.rotation) > 0.5, "{p:?} is held up: {at:?}");
                    let aimed = place(p.motion, &rest, &Pose { aiming: true, ..still });
                    let off = (aimed.translation - rest.translation).length();
                    assert!(off < 0.09 && aimed.rotation.angle_between(rest.rotation) < 0.06, "{p:?}: {aimed:?}");
                }
                // It has nothing with it, but would show it in its place.
                Motion::Soldier { limb: Limb::Hold(_) | Limb::Parcel(_) | Limb::Tool(..), .. }
                | Motion::Haul(Gear::Load { .. } | Gear::Slung { .. } | Gear::Held(_)) => {
                    assert_eq!(at.scale, Vec3::ZERO, "{p:?} shows")
                }
                Motion::Haul(_) => {
                    let off = at.translation.distance(rest.translation);
                    assert!(off < 1e-3 && at.rotation.angle_between(rest.rotation) < 1e-3, "{p:?} moves: {at:?}");
                }
                // Its plan isn't set up.
                Motion::Plan(Stage { out: true, .. }) => assert_eq!(at.scale, Vec3::ZERO, "{p:?} shows"),
                // Stowed until it is nearly ready, then as modelled.
                Motion::Arms(_) => {
                    let ready = crate::arms::Stance { open: 1.0, left: 0 };
                    let at = place(p.motion, &rest, &Pose { arms: ready, ..still });
                    let off = at.translation.distance(rest.translation) + at.scale.distance(rest.scale);
                    assert!(off < 1e-3 && at.rotation.angle_between(rest.rotation) < 1e-3, "{p:?} is off: {at:?}");
                }
                _ => assert_eq!(at, rest, "{p:?} moves standing"),
            }
        }
        let walk = Pose { pace: 2.0, ..still };
        let legs: Vec<f32> = all_parts()
            .into_iter()
            .filter_map(|p| match p.motion {
                Motion::Soldier { limb: Limb::LeftLeg | Limb::RightLeg, .. } => {
                    Some(place(p.motion, &p.transform(), &walk).rotation.to_euler(EulerRot::XYZ).0)
                }
                _ => None,
            })
            .collect();
        assert!(legs.chunks(2).all(|pair| pair[0] * pair[1] < 0.0), "legs swing opposite ways: {legs:?}");
    }

    /// The tread under a tank that hasn't moved is on its first phase, and it steps on with the
    /// distance driven: one phase per `TREAD_PITCH / TREAD_PHASES`, so twice the speed runs it
    /// twice as fast, backwards when backing up. A wheel turns by the distance over its radius,
    /// its top going forward.
    #[test]
    fn treads_and_wheels_run_with_the_distance_driven() {
        let step = TREAD_PITCH / TREAD_PHASES as f32;
        assert_eq!(tread_phase(0.0), 0);
        assert_eq!(tread_phase(step * 1.5), 1);
        assert_eq!(tread_phase(step * 3.5), 3, "three times the distance, three times the run");
        assert_eq!(tread_phase(-step * 0.5), TREAD_PHASES - 1, "backing up runs it back");
        assert_eq!(tread_phase(TREAD_PITCH + step * 0.5), 0, "one link on, the same look");
        let wheel =
            crate::models::parts_for(g2_rules::rules().defs.iter().find(|d| d.name == "GLA Technical").unwrap())
                .into_iter()
                .find(|p| matches!(p.motion, Motion::Wheel(_)))
                .unwrap();
        let Motion::Wheel(radius) = wheel.motion else { unreachable!() };
        let rest = wheel.transform();
        let pose = |travel: f32| Pose { travel, ..Pose::default() };
        assert_eq!(place(wheel.motion, &rest, &pose(0.0)), rest);
        // A quarter turn forward: the wheel's top point is now at its front.
        let top = |tf: Transform| tf.rotation * (rest.rotation.inverse() * Vec3::Y);
        let quarter = top(place(wheel.motion, &rest, &pose(radius * std::f32::consts::FRAC_PI_2)));
        assert!(quarter.z > 0.99, "rolled forward: {quarter:?}");
        let back = top(place(wheel.motion, &rest, &pose(-radius * std::f32::consts::FRAC_PI_2)));
        assert!(back.z < -0.99, "rolled back: {back:?}");
    }

    /// A shell's gun points the way its shell leaves, whatever the range, and never past the
    /// steepest it can go; a direct-fire gun lays along the line to its target, about level on
    /// flat ground.
    #[test]
    fn a_gun_points_where_its_shell_goes() {
        let rules = g2_rules::rules();
        let mut guns = 0;
        for def in rules.defs.iter() {
            let Some(w) = def.weapon_for(true).filter(|w| w.shell.is_some_and(|s| s.arc.is_some())) else { continue };
            let arc = w.shell.unwrap().arc.unwrap();
            let near = w.min_range.to_f32().max(4.0);
            for k in 0..=10 {
                let run = near + (w.range.to_f32() - near) * k as f32 / 10.0;
                let e = elevation(run, 0.0, w);
                let first = arc.heights[0].to_f32() / (run * arc.percent[0] as f32 / 100.0);
                assert!((0.3..=MAX_ELEVATION).contains(&e), "{}: {e} at {run}", def.name);
                assert!((e - first.atan().min(MAX_ELEVATION)).abs() < 0.01, "{}: {e} at {run}", def.name);
            }
            guns += 1;
        }
        assert!(guns >= 4, "the howitzer, Thunderfist, Sunstorm and rocket artillery: {guns}");
        let tank = rules.def(rules.find("EU Aegis Tank").unwrap()).weapon().unwrap();
        assert!(elevation(40.0, 0.0, tank) < 0.05, "a tank's gun about level");
        assert!(elevation(20.0, 16.5, tank) > 0.6, "raised at a helicopter overhead");
        assert_eq!(elevation(30.0, -20.0, tank), 0.0, "never below level");
    }

    /// A tank's shot rocks its hull back off the target, nose up when it fires ahead, never past
    /// its springs' limit, and it comes to rest level again; so does every vehicle's.
    #[test]
    fn a_shot_rocks_the_hull_and_it_settles() {
        let mut rocked = 0;
        for def in g2_rules::rules().defs {
            let Some(s) = springs(def).filter(|s| s.limit > 0.0) else { continue };
            for push in [Vec2::X, Vec2::Y, -Vec2::X] {
                let mut r = Rock { rate: push * 5f32.to_radians(), ..Rock::default() };
                r.step(&s);
                let tip = r.at.dot(push);
                assert!(tip > 0.01 && tip <= s.limit + 1e-6, "{}: {tip}", def.name);
                for _ in 0..600 {
                    r.step(&s);
                    assert!(r.at.abs().max_element() <= s.limit + 1e-6, "{}", def.name);
                }
                assert_eq!(r.at, Vec2::ZERO, "{} never settles", def.name);
            }
            rocked += 1;
        }
        assert!(rocked >= 15, "{rocked}");
        let ahead = Rock { at: Vec2::X * 0.05, was: Vec2::X * 0.05, ..Rock::default() };
        assert!((ahead.lean(1.0) * Vec3::Z).y > 0.0, "nose up");
        let right = Rock { at: Vec2::Y * 0.05, was: Vec2::Y * 0.05, ..Rock::default() };
        assert!((right.lean(1.0) * Vec3::X).y > 0.0, "the side it fires to comes up");
    }

    /// A vehicle lies as its ground does, whichever way it faces: nose up going uphill, one side up
    /// along the slope, and no steeper than `STEEPEST` at a cliff. Every vehicle comes to lie that way.
    #[test]
    fn a_vehicle_lies_as_the_ground_does() {
        use std::f32::consts::{FRAC_PI_2, PI};
        let hill = |x: f32, _z: f32| x * 0.3;
        let up = 0.3f32.atan();
        for (yaw, nose, side) in [(FRAC_PI_2, up, 0.0), (-FRAC_PI_2, -up, 0.0), (0.0, 0.0, up), (PI, 0.0, -up)] {
            let lies = slope(hill, Vec3::new(40.0, 0.0, 7.0), yaw, 3.0);
            assert!(lies.distance(Vec2::new(nose, side)) < 1e-3, "{yaw}: {lies:?}");
            for def in g2_rules::rules().defs {
                let Some(s) = springs(def) else { continue };
                let mut r = Rock::default();
                for _ in 0..900 {
                    r.pull(&s, lies);
                }
                let ahead = Quat::from_rotation_y(yaw) * r.lean(1.0) * Vec3::Z;
                assert!((ahead.y - nose.sin()).abs() < 1e-2, "{} at {yaw}: {ahead:?}", def.name);
            }
        }
        let cliff = |x: f32, _z: f32| if x > 0.0 { 20.0 } else { 0.0 };
        assert_eq!(slope(cliff, Vec3::ZERO, FRAC_PI_2, 3.0).x, STEEPEST);
    }

    /// The front wheels of what drives on wheels turn with its steering, the rest don't, and each
    /// still rolls; a combine steers with its rear wheels, the other way.
    #[test]
    fn front_wheels_steer() {
        let rules = g2_rules::rules();
        let mut cars = 0;
        // What stands still for good, as the train's wagon, needn't.
        let drives = |d: &&g2_sim::Def| d.is_unit() && d.speed() > g2_sim::Fx::ZERO;
        for def in rules.defs.iter().filter(drives).filter(|d| crate::fx::Gait::of(d) == crate::fx::Gait::Wheeled) {
            let parts = crate::models::parts_for(def);
            let steers: Vec<_> = parts.iter().filter(|p| matches!(p.motion, Motion::Steered { .. })).collect();
            assert!(!steers.is_empty(), "{} can't steer", def.name);
            for p in steers {
                let Motion::Steered { way, .. } = p.motion else { unreachable!() };
                assert_eq!(way < 0.0, p.at.z < 0.0, "{}: {p:?}", def.name);
                let rest = p.transform();
                let turned = place(p.motion, &rest, &Pose { steer: 0.4, ..Pose::default() });
                // Its axle swings round: to the front's right, the hub's outer face turns back.
                let axle = |tf: Transform| tf.rotation * (rest.rotation.inverse() * Vec3::X);
                assert!((axle(turned).z + (0.4 * way).sin()).abs() < 1e-3, "{}: {turned:?}", def.name);
                assert_eq!(turned.translation, rest.translation);
                let rolled = place(p.motion, &rest, &Pose { travel: 0.3, ..Pose::default() });
                assert!(rolled.rotation.angle_between(rest.rotation) > 0.1, "{} rolls", def.name);
            }
            cars += 1;
        }
        assert!(cars >= 12, "{cars}");
    }

    /// The rocket artillery's missile is gone from its rail from the shot until it has loaded anew.
    #[test]
    fn a_fired_missile_is_off_its_rail() {
        let rules = g2_rules::rules();
        let def = rules.def(rules.find("GLA Rocket Artillery").unwrap());
        let mut parts = 0;
        for p in crate::models::parts_for(def).iter().filter(|p| matches!(p.motion, Motion::Missile { .. })) {
            let rest = p.transform();
            assert_eq!(place(p.motion, &rest, &Pose { spent: true, ..Pose::default() }).scale, Vec3::ZERO);
            assert_eq!(place(p.motion, &rest, &Pose { fired: 1e3, ..Pose::default() }), rest);
            parts += 1;
        }
        assert!(parts > 0);
    }

    /// A bike leans into its turn: turning toward `+X` its head goes there, further the faster it is.
    #[test]
    fn a_bike_leans_into_its_turn() {
        assert_eq!(banked(10.0, 0.0), 0.0);
        let lean = Rock::still(Vec2::new(0.0, -banked(15.0, 1.5))).lean(1.0);
        assert!((lean * Vec3::Y).x > 0.1, "its head goes the way it turns: {:?}", lean * Vec3::Y);
        assert!(banked(10.0, 1.0) > banked(5.0, 1.0));
    }

    /// A helicopter flying ahead holds its nose down, one that slides sideways lifts that side, and
    /// one that stands still hangs level again; Zero Hour's Comanche flies 9 degrees nose down.
    #[test]
    fn a_helicopter_noses_down_as_it_flies() {
        let rules = g2_rules::rules();
        for name in ["EU Longbow", "EU Harvester", "APA Air Transport", "EU Stealth Helicopter"] {
            let def = rules.def(rules.find(name).unwrap());
            let (h, mut r) = (hover(def).unwrap(), Rock::default());
            let top = def.speed().to_f32();
            let run = |r: &mut Rock, way: Vec2| (0..300).map(|_| h.step(r, way)).last().unwrap();
            let ahead = run(&mut r, Vec2::Y * top);
            assert!((-TIPS..-0.1).contains(&ahead.x) && ahead.y.abs() < 1e-3, "{name}: {ahead:?}");
            if name == "EU Longbow" {
                assert!((ahead.x.to_degrees() + 9.2).abs() < 0.3, "{ahead:?}");
            }
            assert!((Rock::still(ahead).lean(1.0) * Vec3::Z).y < -0.1, "{name}'s nose is down");
            assert!(run(&mut r, Vec2::X * top * 0.1).y > 0.01, "{name}");
            assert!(run(&mut r, Vec2::ZERO).length() < 1e-3, "{name} hangs level");
        }
        assert!(hover(rules.def(rules.find("EU Fighter").unwrap())).is_none(), "a jet has no rotor");
    }

    /// A man under a parachute is a whole soldier, his hands above his head.
    #[test]
    fn a_parachutist_holds_on() {
        let rules = g2_rules::rules();
        let parts = crate::models::parts_for(rules.def(rules.find("EU Recon Trooper").unwrap()));
        let arms = |p: &&Part| matches!(p.motion, Motion::Soldier { k: 0, limb: Limb::Arms(_), .. });
        let p = parts.iter().find(arms).unwrap();
        assert!(hanging(p).unwrap().translation.y > p.at.y + 0.1, "{:?}", hanging(p));
        assert!(parts.iter().filter_map(hanging).count() >= 4);
    }

    /// A crane swings with the work its building has done, and stands while there is none.
    #[test]
    fn cranes_stand_without_work() {
        let crane = |p: &Part| matches!(p.motion, Motion::Slew { .. });
        let p = all_parts().into_iter().find(crane).unwrap();
        let rest = p.transform();
        let at = |t: f32, busy: f32| place(p.motion, &rest, &Pose { t, busy, ..Pose::default() });
        assert_eq!(at(3.0, 2.0), at(9.0, 2.0), "nothing goes on");
        assert_ne!(at(3.0, 2.0), at(3.0, 2.5));
    }

    /// A laid barrel pitches up about its breech, its muzzle rising by its length times the
    /// sine of the elevation, and still turns with the turret; firing kicks it back along its
    /// bore. The breech stays where it was.
    #[test]
    fn a_laid_barrel_pitches_about_its_breech() {
        let (pivot, trunnion, len) = (Vec3::new(0.0, 1.5, -1.0), Vec3::new(0.0, 2.0, -0.5), 3.0);
        let motion = Motion::Barrel { pivot, trunnion };
        let rest = Transform::from_translation(trunnion + Vec3::Z * len / 2.0);
        let laid = Pose { elevation: 0.8, fired: 1e3, ..Pose::default() };
        let at = place(motion, &rest, &laid);
        let muzzle = |tf: Transform| tf.translation + tf.rotation * Vec3::Z * len / 2.0;
        let breech = |tf: Transform| tf.translation - tf.rotation * Vec3::Z * len / 2.0;
        assert!((muzzle(at).y - muzzle(rest).y - len * 0.8f32.sin()).abs() < 1e-3);
        assert!(breech(at).distance(trunnion) < 1e-3, "{} vs {trunnion}", breech(at));
        let fired = place(motion, &rest, &Pose { fired: 0.0, ..laid });
        let back = at.translation - fired.translation;
        assert!((back.length() - KICK).abs() < 1e-3 && back.y > 0.0, "kicked back along the bore: {back}");
        let run = |fired: f32| {
            place(motion, &rest, &Pose { fired, cannon: true, ..laid }).translation.distance(at.translation)
        };
        assert!(
            (run(0.0) - RECOIL).abs() < 1e-3 && run(0.7) > 0.3 && run(RECOIL_SECS) < 1e-3,
            "a cannon's runs out slowly"
        );
    }

    /// Of twin cannon only the one that fired runs back, and rotary barrels turn about their own
    /// middle, wherever the gun points.
    #[test]
    fn twin_guns_move_by_themselves() {
        let pivot = Vec3::new(0.0, 1.5, 0.0);
        let rest = |x: f32| Transform::from_xyz(x, 2.0, 2.0);
        let p = Pose { cannon: true, twin: Some([0.0, 1e3]), ..Pose::default() };
        let back = |x: f32| {
            let motion = Motion::Barrel { pivot, trunnion: Vec3::new(x, 2.0, 0.5) };
            rest(x).translation.distance(place(motion, &rest(x), &p).translation)
        };
        assert!((back(0.4) - RECOIL).abs() < 1e-3 && back(-0.4) == 0.0 && back(0.0) == 0.0);
        let hub = Vec3::new(1.0, 2.0, 0.0);
        let motion = Motion::Rotary { hub, mount: Some((pivot, Vec3::new(0.0, 2.0, 0.5))) };
        let p = Pose { turret: 1.0, elevation: 0.3, spun: 0.0, fired: 1e3, ..Pose::default() };
        let still = place(motion, &rest(1.0), &p);
        let spun = place(motion, &rest(1.0), &Pose { spun: 2.0, ..p });
        assert!(still.translation.distance(spun.translation) < 1e-3);
        assert!((still.rotation * Vec3::Z).distance(spun.rotation * Vec3::Z) < 1e-3);
        assert!((still.rotation * Vec3::X).angle_between(spun.rotation * Vec3::X) > 1.9);
    }

    /// A sculpted gun turns about a point in its rear half, so that laying it
    /// raises the muzzle and doesn't drop the breech through the deck.
    #[test]
    fn a_sculpted_gun_pivots_near_its_breech() {
        let mut guns: Vec<(crate::models::Prim, Vec3, f32, f32)> = Vec::new();
        for p in crate::sculpt::all_parts() {
            let (Motion::Barrel { trunnion, .. } | Motion::Rotary { mount: Some((_, trunnion)), .. }) = p.motion else {
                continue;
            };
            // Twin cannon and what they share lie on one axis.
            let trunnion = trunnion.with_x(0.0);
            let (back, front) = (p.at.z - p.size.z / 2.0, p.at.z + p.size.z / 2.0);
            match guns.last_mut().filter(|g| g.1 == trunnion) {
                Some(g) => (g.2, g.3) = (g.2.min(back), g.3.max(front)),
                None => guns.push((p.prim, trunnion, back, front)),
            }
        }
        assert!(guns.len() >= 10, "{} guns", guns.len());
        for (prim, trunnion, back, front) in guns {
            let along = (trunnion.z - back) / (front - back);
            assert!((-0.2..0.5).contains(&along), "{prim:?} turns {along} of the way along");
        }
    }

    /// A flag's segments join end to end from the pole and fly downwind, out toward where the
    /// wind blows; they move from one moment to the next, and the same moment gives the same
    /// cloth.
    #[test]
    fn flags_fly_downwind_in_one_piece() {
        let def = g2_rules::rules().defs.iter().find(|d| d.name == "EU Barracks").unwrap();
        let parts = crate::models::parts_for(def);
        let cloth: Vec<&Part> = parts.iter().filter(|p| matches!(p.motion, Motion::Flag { .. })).collect();
        assert!(cloth.len() >= 4, "the yard flag and the masts' are cloth strips");
        for wind in [0.0, 1.0, -2.5] {
            let p = Pose { t: 7.0, wind, gust: 0.8, ..Pose::default() };
            let mut end: Option<Vec3> = None;
            let first = cloth[0].motion;
            let same_pole = |c: &&&Part| matches!((c.motion, first), (Motion::Flag { pole: a, .. }, Motion::Flag { pole: b, .. }) if a == b);
            for part in cloth.iter().filter(same_pole) {
                let Motion::Flag { pole, k, len } = part.motion else { unreachable!() };
                let tf = place(part.motion, &part.transform(), &p);
                let dir = tf.rotation * Vec3::X;
                let start = tf.translation - dir * len / 2.0;
                assert!(start.distance(end.unwrap_or(pole)) < 1e-3, "segment {k} joins the last");
                end = Some(tf.translation + dir * len / 2.0);
                let downwind = Vec3::new(wind.cos(), 0.0, -wind.sin());
                assert!(dir.with_y(0.0).normalize().dot(downwind) > 0.5, "segment {k} flies downwind: {dir}");
            }
            assert!(end.is_some());
        }
        let flag = cloth[cloth.len() - 1];
        let at = |t: f32| place(flag.motion, &flag.transform(), &Pose { t, gust: 0.5, ..Pose::default() });
        assert_ne!(at(1.0), at(1.3), "it waves");
        assert_eq!(at(1.0), at(1.0));
    }

    /// A flag waves no faster an hour into the match than at its start, as gusts come and go.
    #[test]
    fn flags_wave_at_one_speed_all_match() {
        let motion = Motion::Flag { pole: Vec3::ZERO, k: 0, len: 1.0 };
        let at = |t: f32| {
            let p = Pose { t, gust: crate::fx::gust(t), blown: crate::fx::blown(t), ..Pose::default() };
            place(motion, &Transform::IDENTITY, &p).rotation
        };
        // The most the cloth turns in a 60th of a second, over a minute from `from`.
        let fastest = |from: f32| {
            (0..3600)
                .map(|i| from + i as f32 / 60.0)
                .map(|t| at(t).angle_between(at(t + 1.0 / 60.0)))
                .fold(0.0, f32::max)
        };
        for from in [0.0, 600.0, 3600.0] {
            let turn = fastest(from);
            // 9 radians a second on a swing of 0.34, and a little for the sag.
            assert!((0.01..0.07).contains(&turn), "{turn} radians a frame from {from} s");
        }
    }

    /// A shutter's slats run up behind each other into the lintel, and the halves of a folding door
    /// stay joined, the lower's foot in the mouth, until it lies over it.
    #[test]
    fn doors_open_all_the_way() {
        let slat = |k: f32| Leaf::Slide { by: Vec3::Y * (5.0 - k), full: (5.0 - k) / 4.5 };
        let up = |k: f32, open| door(&Transform::from_xyz(0.0, k, 0.0), slat(k), open).translation.y;
        assert_eq!([up(0.5, 0.0), up(0.5, 1.0), up(3.5, 1.0)], [0.5, 5.0, 5.0]);
        assert!((up(0.5, 0.2) - 1.4).abs() < 1e-4 && (up(3.5, 0.2) - 4.4).abs() < 1e-4, "they rise together");
        let (hinge, half) = (Vec3::new(1.0, 3.0, 2.0), 1.4);
        for open in [0.0, 0.3, 0.7, 1.0] {
            let end = |lower, y: f32| {
                let tf = Transform::from_translation(hinge - Vec3::Y * half * (0.5 + f32::from(lower)));
                door(&tf, Leaf::Fold { hinge, half, lower }, open).transform_point(Vec3::Y * half * y)
            };
            assert!(end(false, 0.5).distance(hinge) < 1e-4);
            assert!(end(false, -0.5).distance(end(true, 0.5)) < 1e-4, "joined at {open}");
            let foot = end(true, -0.5);
            assert!((foot.z - hinge.z).abs() < 1e-4, "{foot}");
            assert!(open < 1.0 || foot.y > hinge.y - 0.4, "{foot}");
        }
    }

    /// Every building whose units wait for its door has one to show, but for the drones' field.
    #[test]
    fn doors_are_where_the_rules_have_them() {
        for d in g2_rules::rules().defs.iter().filter(|d| d.is_building()) {
            let parts = crate::models::parts_for(d);
            let bays: std::collections::BTreeSet<u8> = parts
                .iter()
                .filter_map(|p| if let Motion::Door { bay, .. } = p.motion { Some(bay) } else { None })
                .collect();
            let want = match (d.door, d.hangar) {
                _ if d.name == "AOC Drone Meadow" => 0,
                (None, _) => 0,
                (Some(_), None) => 1,
                (Some(_), Some(h)) => h.stands,
            };
            assert_eq!(bays, (0..want).collect(), "{}", d.name);
        }
    }

    /// A factory's door is shut until a unit is about to come out, open as it does, and shut again
    /// after. Of an airfield's, each is open while its plane is on the ground.
    #[test]
    fn doors_open_for_who_comes_out() {
        use g2_rules::ids::*;
        use g2_sim::mission::{Difficulty, Force, Goal, Mission, MissionId, Objective, Side};
        use g2_sim::{CommandKind, Faction, PlayerId, Rules};
        let side = |faction| Side { faction, credits: 50_000, ai: None, general: None, builds: None };
        let forces = vec![
            Force::new(0, EU_CC, 60, 60),
            Force::new(0, EU_POWER, 60, 110),
            Force::new(0, EU_POWER, 90, 110),
            Force::new(0, EU_FACTORY, 120, 60),
            Force::new(0, EU_AIRFIELD, 180, 60),
            Force::new(1, GLA_CC, 340, 340),
        ];
        let mission = Mission {
            campaign: g2_sim::mission::Campaign::HalfPastZero,
            key: "test",
            name: "Test",
            map: "Crater Ridge",
            briefing: "",
            sides: Box::leak(Box::new([side(Faction::Eu), side(Faction::Gla)])),
            forces: Box::leak(forces.into_boxed_slice()),
            objectives: Box::leak(Box::new([Objective { text: "", goal: Goal::Survive { ticks: 100_000 } }])),
            triggers: &[],
        };
        let rules: &'static Rules =
            Box::leak(Box::new(Rules { missions: Box::leak(Box::new([mission])), ..*g2_rules::rules() }));
        let setup = rules.missions[0].setup(g2_rules::crater_ridge(), 1, None);
        let world = g2_sim::World::with_mission(&setup, rules, MissionId(0), Difficulty::Normal);
        let players = Sim::players([Faction::Eu, Faction::Gla], false).map(|p| g2_sim::PlayerSetup { ai: None, ..p });
        let mut sim = Sim::new(g2_rules::crater_ridge(), None, 1, players);
        (sim.world, sim.fog, sim.speed) = (world, false, 0);
        let find = |sim: &Sim, def| sim.world.entities().find(|e| e.def == def).unwrap().id;
        let (factory, field) = (find(&sim, EU_FACTORY), find(&sim, EU_AIRFIELD));
        let jet = rules.find("EU Fighter").unwrap();
        for (producer, def) in [(factory, EU_AEGIS), (field, jet)] {
            sim.world.submit(PlayerId(0), CommandKind::Train { producer, def });
        }
        let mut app = App::new();
        app.insert_resource(sim).init_resource::<Time<Fixed>>().add_systems(Update, drive);
        let roots =
            [factory, field].map(|id| app.world_mut().spawn((SimRef(id), Transform::default(), Drive::new(id))).id());
        let step = |app: &mut App| {
            app.world_mut().resource_mut::<Sim>().world.step();
            app.update();
            roots.map(|r| app.world().get::<Drive>(r).unwrap().pose.doors)
        };
        let there = |app: &App, def| app.world().resource::<Sim>().world.entities().any(|e| e.def == def);
        let opens = |def| rules.def(def).door.unwrap();
        // Until something comes out, and how long before that its door began to move.
        for (which, def, building) in [(0, EU_AEGIS, EU_FACTORY), (1, jet, EU_AIRFIELD)] {
            let mut moving = 0;
            let mut was = 0.0;
            for t in 0.. {
                assert!(t < 3000, "{} never comes", rules.def(def).name);
                let doors = step(&mut app)[which];
                assert!(doors[0] >= was, "it only opens");
                assert!(which == 0 || doors[1..] == [0.0; 3], "{doors:?}");
                moving += u32::from(doors[0] > 0.0);
                was = doors[0];
                if there(&app, def) {
                    break;
                }
            }
            assert!(was > 0.99, "open as it comes out: {was}");
            assert!(which == 1 || moving.abs_diff(opens(building).opens) <= 2, "{moving}");
            // The factory's comes first, and its door shuts while the airfield's opens.
            if which == 0 {
                let d = opens(building);
                for _ in 0..d.stays + d.closes / 2 {
                    step(&mut app);
                }
                let half = step(&mut app)[0][0];
                assert!((0.4..0.6).contains(&half), "{half}");
                for _ in 0..d.closes / 2 + 2 {
                    step(&mut app);
                }
                assert_eq!(step(&mut app)[0], [0.0; BAYS]);
            }
        }
        // The plane keeps its door open for as long as it stands there.
        for _ in 0..600 {
            assert_eq!(step(&mut app)[1], [1.0, 0.0, 0.0, 0.0]);
        }
        let plane = find(app.world().resource::<Sim>(), jet);
        let target = g2_sim::Vec2::from_int(240, 240);
        let order = CommandKind::Move { units: vec![plane], target };
        app.world_mut().resource_mut::<Sim>().world.submit(PlayerId(0), order);
        let gone = (0..900).any(|_| step(&mut app)[1] == [0.0; BAYS]);
        assert!(gone, "shut while it is away");
    }

    /// A scene (`scene.rs`) seen by `local`, and what draws the lab in it.
    fn lab_scene(forces: &[&str], local: u8) -> (App, EntityId, Entity) {
        let forces = forces.iter().map(|f| crate::scene::force(f).unwrap()).collect();
        let sides = [g2_sim::Faction::Eu, g2_sim::Faction::Gla];
        let mut sim = crate::scene::set("Crater Ridge", sides, 1, forces).unwrap();
        (sim.local, sim.speed) = (g2_sim::PlayerId(local), 0);
        let lab = sim.world.entities().find(|e| e.def == g2_rules::ids::EU_TECH_LAB).unwrap().id;
        let mut app = App::new();
        app.insert_resource(sim).init_resource::<Time<Fixed>>().add_systems(Update, drive);
        let root = app.world_mut().spawn((SimRef(lab), Transform::default(), Drive::new(lab))).id();
        (app, lab, root)
    }

    /// Takes the match `ticks` on, `orders` given at theirs, and draws every one of them: the plans as
    /// they were shown.
    fn shown(app: &mut App, root: Entity, ticks: u32, orders: &[crate::scene::Order]) -> Vec<[f32; 3]> {
        let step = |_| {
            let mut sim = app.world_mut().resource_mut::<Sim>();
            crate::scene::give(orders, &mut sim);
            sim.world.step();
            app.update();
            app.world().get::<Drive>(root).unwrap().pose.plans
        };
        (0..ticks).map(step).collect()
    }

    const LAB: [&str; 3] = ["0:EU Tech Lab@200,200", "0:EU Power Plant@150,200", "1:GLA Command Center@340,340"];

    /// A lab brings out what belongs to its plan and puts it away again at an even pace, and drawn
    /// afresh in the middle of it, as after loading a game, it stands there just the same.
    #[test]
    fn a_lab_sets_up_its_plans() {
        let orders = ["0:EU Tech Lab:Bombardment", "300:EU Tech Lab:Search and Destroy", "860:EU Tech Lab:Sell"];
        let orders = orders.map(|o| crate::scene::order(o).unwrap());
        let (mut app, lab, root) = lab_scene(&LAB, 0);
        let all = shown(&mut app, root, 850, &orders);
        for (k, pair) in all.windows(2).enumerate() {
            for (a, b) in pair[0].iter().zip(pair[1]) {
                assert!((a - b).abs() < 0.006, "tick {k}: {pair:?}");
            }
            assert!(pair[0].iter().filter(|p| **p > 0.0).count() <= 1, "one at a time: {pair:?}");
        }
        assert!((all[105][0] - 0.5).abs() < 0.02, "{:?}", all[105]);
        assert_eq!((all[280], all[849]), ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]));
        assert!((all[405][0] - 0.5).abs() < 0.02 && (all[615][2] - 0.5).abs() < 0.02, "{:?} {:?}", all[405], all[615]);
        // Another one of it, made now.
        let fresh = app.world_mut().spawn((SimRef(lab), Transform::default(), Drive::new(lab))).id();
        app.update();
        let pose = |app: &App, e| app.world().get::<Drive>(e).unwrap().pose.plans;
        assert_eq!(pose(&app, root), pose(&app, fresh));
        // Sold, it puts the radar away before it goes down itself.
        let sale = shown(&mut app, root, 75, &orders);
        let stands = app.world().resource::<Sim>().world.entity(lab);
        assert!(stands.is_some_and(|e| e.selling.is_some()) && sale[74] == [0.0; 3], "{:?}", sale[74]);
    }

    /// An enemy sees a lab change its plan only while they see the lab; out of their sight it stands as
    /// they last saw it, and is drawn so after loading a game as well.
    #[test]
    fn a_lab_in_the_fog_keeps_the_look_it_had() {
        let scout = "1:GLA Technical@214,226";
        let forces: Vec<&str> = LAB.into_iter().chain([scout]).collect();
        let orders = ["0:EU Tech Lab:Hold the Line", "700:EU Tech Lab:Search and Destroy"];
        let orders = orders.map(|o| crate::scene::order(o).unwrap());
        let (mut app, lab, root) = lab_scene(&forces, 1);
        assert_eq!(shown(&mut app, root, 300, &orders)[299], [0.0, 1.0, 0.0], "in plain sight");
        {
            let world = &mut app.world_mut().resource_mut::<Sim>().world;
            let unit = world.entities().find(|e| world.rules.def(e.def).name == "GLA Technical").unwrap().id;
            let target = g2_sim::Vec2::from_int(330, 320);
            world.submit(g2_sim::PlayerId(1), g2_sim::CommandKind::Move { units: vec![unit], target });
        }
        shown(&mut app, root, 390, &orders);
        let sim = app.world().resource::<Sim>();
        assert!(!sim.sees(sim.world.entity(lab).unwrap()), "the scout has left");
        assert_eq!(shown(&mut app, root, 600, &orders)[599], [0.0, 1.0, 0.0], "as it was last seen");
        assert_eq!(app.world().resource::<Sim>().world.entity(lab).unwrap().plan_parts(1290)[2], 210, "it has changed");
        let fresh = app.world_mut().spawn((SimRef(lab), Transform::default(), Drive::new(lab))).id();
        app.update();
        assert_eq!(app.world().get::<Drive>(fresh).unwrap().pose.plans, [0.0, 1.0, 0.0]);
    }

    /// The gun of a lab points at what the rules have it fire at, raised, from before the first shot and
    /// on through the pauses between shots.
    #[test]
    fn a_labs_gun_stays_on_its_target() {
        let forces: Vec<&str> = LAB.into_iter().chain(["1:APA Bunker@200,290"]).collect();
        let orders = [crate::scene::order("0:EU Tech Lab:Bombardment").unwrap()];
        let (mut app, lab, root) = lab_scene(&forces, 0);
        shown(&mut app, root, 300, &orders);
        let mut shots = 0;
        for tick in 0..480 {
            shown(&mut app, root, 1, &orders);
            let world = &app.world().resource::<Sim>().world;
            let Some(e) = world.entity(lab).filter(|e| lays(world, e)) else { continue };
            let fires =
                |v: &g2_sim::world::Event| matches!(v, g2_sim::world::Event::Fired { shooter, .. } if *shooter == lab);
            shots += world.events().iter().filter(|v| fires(v)).count();
            let pose = &app.world().get::<Drive>(root).unwrap().pose;
            if shots > 0 {
                let off = (pose.turret - crate::sim::radians(e.turret)).sin().abs();
                assert!(off < 0.05 && pose.elevation > 0.25, "{tick}: {off} off, {} up", pose.elevation);
            }
        }
        assert!(shots >= 2, "{shots} shots");
    }

    /// A lab's plan works without power, as in Zero Hour (`Def::needs_power`), so its radar turns on.
    #[test]
    fn a_radar_turns_without_power() {
        let orders = ["0:EU Tech Lab:Search and Destroy", "300:EU Power Plant:Sell"];
        let orders = orders.map(|o| crate::scene::order(o).unwrap());
        let (mut app, _, root) = lab_scene(&LAB, 0);
        let worked = |app: &App| app.world().get::<Drive>(root).unwrap().pose.worked;
        shown(&mut app, root, 250, &orders);
        let then = worked(&app);
        shown(&mut app, root, 30, &orders);
        assert!((worked(&app) - then - 1.0).abs() < 0.05, "it turns");
        shown(&mut app, root, 230, &orders);
        let then = worked(&app);
        shown(&mut app, root, 30, &orders);
        let sim = app.world().resource::<Sim>();
        assert!(!sim.world.entities().any(|e| e.def == g2_rules::ids::EU_POWER), "sold");
        assert!((worked(&app) - then - 1.0).abs() < 0.05, "it still turns");
    }

    /// `sim` with all of the view on it.
    fn drawn(sim: Sim) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<Image>()
            .insert_resource(sim)
            .init_resource::<crate::sim::Previous>()
            .init_resource::<crate::sim::Hits>()
            .add_plugins(crate::view::ViewPlugin);
        app
    }

    /// `forces` on a map with the match stopped.
    fn standing(forces: &[&str]) -> Sim {
        let forces = forces.iter().map(|f| crate::scene::force(f).unwrap()).collect();
        let mut sim =
            crate::scene::set("Crater Ridge", [g2_sim::Faction::Eu, g2_sim::Faction::Gla], 1, forces).unwrap();
        (sim.fog, sim.speed) = (false, 0);
        sim
    }

    /// What stands still is not written again each frame, or every part of it would be placed and sent to the
    /// graphics card anew.
    #[test]
    fn who_stands_still_is_left_alone() {
        #[derive(Resource, Default)]
        struct Moved(usize, usize);
        type Placed = Or<(With<SimRef>, With<crate::view::Body>)>;
        let mut app = drawn(standing(&["1:GLA Technical@100,100", "0:EU Recon Trooper@140,100"]));
        app.init_resource::<Moved>().add_systems(
            PostUpdate,
            |mut n: ResMut<Moved>, all: Query<Ref<Transform>, Placed>| {
                *n = Moved(all.iter().filter(|t| t.is_changed()).count(), all.iter().count());
            },
        );
        for _ in 0..5 {
            app.update();
        }
        let n = app.world().resource::<Moved>();
        assert!(n.1 > 3, "{}", n.1);
        assert_eq!(n.0, 0, "of {}", n.1);
    }

    /// The mirror of a match at one tick shows every moving part in the same place however
    /// many frames were drawn before it, and a tick later, with the sim stepped, the parts of
    /// running fans and walking squads have moved. Poses come from the tick, not from frames.
    #[test]
    fn poses_come_from_the_tick_not_from_frames_drawn() {
        use g2_sim::{Faction, PlayerSetup};
        let make = |frames: usize| {
            let players = Sim::players([Faction::Eu, Faction::Gla], false).map(|p| PlayerSetup { ai: None, ..p });
            let mut sim = Sim::new(g2_rules::crater_ridge(), None, 1, players);
            sim.fog = false;
            sim.speed = 0;
            for _ in 0..30 {
                sim.world.step();
            }
            let mut app = drawn(sim);
            for _ in 0..frames {
                app.update();
            }
            app
        };
        let poses = |app: &mut App| {
            let mut out: Vec<(EntityId, [f32; 7])> = app
                .world_mut()
                .query::<(&Moving, &Transform)>()
                .iter(app.world())
                .map(|(m, tf)| (m.owner, tf))
                .collect::<Vec<_>>()
                .into_iter()
                .map(|(owner, tf)| {
                    let id = app.world().get::<SimRef>(owner).unwrap().0;
                    let (t, r) = (tf.translation, tf.rotation);
                    (id, [t.x, t.y, t.z, r.x, r.y, r.z, r.w])
                })
                .collect();
            out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.partial_cmp(&b.1).unwrap()));
            out
        };
        let (mut once, mut often) = (make(2), make(9));
        let first = poses(&mut once);
        assert!(!first.is_empty(), "the starting forces have moving parts");
        assert_eq!(first, poses(&mut often), "the same tick, the same poses");
        once.world_mut().resource_mut::<Sim>().world.step();
        once.update();
        assert_ne!(first, poses(&mut once), "a tick later, something has moved");
    }
}
