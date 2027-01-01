//! What a soldier does with his hands besides fighting: a worker digs and sweeps for mines, riflemen
//! raise a flag over what they take, hackers sit down to their computers, the commandos lean in to
//! stick a charge on and strike with the knife, a flash bang and a petrol bomb are thrown.
//!
//! src: the `ConditionState`s of Zero Hour's soldiers: `ACTIVELY_CONSTRUCTING` (GLAInfantryWorker),
//! `UNPACKING` and `RAISING_FLAG` with a model of their own that has the flag (AIRngr_F_SKN), `UNPACKING`
//! and `FIRING_A` (ChinaInfantryHacker, ChinaInfantryBlackLotus), `UNPACKING` and `FIRING_B`
//! (AmericaInfantryColonelBurton: the charge, the knife), `FIRING_B` (AmericaInfantryRanger, the mob).
//!
//! What he is at, and for how long, is the sim's; the pose follows from that alone.

use bevy::prelude::*;
use g2_sim::defs::{AbilityKind, Act};
use g2_sim::{Def, Entity, Order};

use crate::procanim::{Joints, turn};
use crate::sim::Sim;

/// What a soldier has in his hands instead of his gun while he is at it; a flag is in three pieces:
/// his arms at the rope, the pole and the cloth.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Rope,
    Pole,
    Cloth,
    Computer,
    Charge,
    Knife,
    /// A grenade in the right hand, the gun meanwhile in the left.
    Grenade,
    Aside,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Job {
    /// Builds or repairs.
    Build,
    /// Looks for mines.
    Sweep,
    /// Takes a building.
    Flag,
    /// Hacks, sitting on the ground or on his feet.
    Hack,
    Tap,
    /// Sticks a charge on.
    Charge,
    /// Bends down to something, with nothing in his hands.
    Stoop,
    Knife,
    /// Throws a grenade.
    Throw,
    /// A crowd throws what it has; this was the shot so many.
    Pelt(u32),
}

impl Job {
    /// For `--working`.
    pub fn named(name: &str) -> Option<Job> {
        Some(match name {
            "build" => Job::Build,
            "sweep" => Job::Sweep,
            "flag" => Job::Flag,
            "hack" => Job::Hack,
            "tap" => Job::Tap,
            "charge" => Job::Charge,
            "stoop" => Job::Stoop,
            "knife" => Job::Knife,
            "throw" => Job::Throw,
            "pelt" => Job::Pelt(0),
            _ => return None,
        })
    }
}

/// How one looks on a model sheet who has been at `job` for `t` seconds.
#[cfg(not(target_arch = "wasm32"))]
pub fn posed(job: Job, t: f32) -> crate::procanim::Pose {
    let of = match job {
        Job::Flag => 23.0,
        Job::Knife => 0.833,
        Job::Throw | Job::Pelt(_) => THROW,
        _ => 5.5,
    };
    let work = Work { job, t, of };
    let aiming = matches!(job, Job::Throw | Job::Pelt(_));
    crate::procanim::Pose { t, fired: 1e3, unit: true, aiming, work: Some(work), joints: work.joints(t), ..default() }
}

/// What he is at, for how many seconds already and how many it takes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Work {
    pub job: Job,
    pub t: f32,
    pub of: f32,
}

/// How long it takes to set the pole up, before the cloth goes up it.
///
/// src: `UnpackTime` 3000 of `SpecialAbilityRangerCaptureBuilding`.
const SETS_UP: f32 = 3.0;
/// How far up the cloth goes.
const RAISED: f32 = 1.9;
/// How long a throw takes, and how long after one of a crowd the next throws.
const THROW: f32 = 0.7;
const NEXT: f32 = 0.25;
/// How far he tips his shovel down to the left.
const DIG: f32 = 0.55;
/// How far his hips go down as he sits, his legs forward and his knees up.
const SITS: f32 = 0.94;
const LEGS_OUT: f32 = 1.72;
const KNEES_UP: f32 = 0.85;

/// From 0 at `a` to 1 at `b`, starting and ending gently.
pub fn ease(t: f32, a: f32, b: f32) -> f32 {
    let x = ((t - a) / (b - a)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// What `def` is at while it uses an ability of this kind; none for what takes no time or isn't done
/// by hand.
pub fn job(def: &Def, kind: AbilityKind) -> Option<Job> {
    let hacks = if def.name == "APA Commando" { Job::Tap } else { Job::Hack };
    let job = match kind {
        _ if !crate::death::falls(def) => return None,
        AbilityKind::Act { ticks: 0, .. } => return None,
        AbilityKind::Act { act, range, .. } => match act {
            // From afar it is hacked, at arm's length it is a flag.
            Act::Capture if range.to_f32() > 10.0 => hacks,
            Act::Capture => Job::Flag,
            Act::Disable { .. } | Act::Steal { .. } => hacks,
            Act::Charge { .. } => Job::Charge,
            Act::Knife { .. } => Job::Knife,
            Act::Bug { .. } | Act::Trap { .. } | Act::Sabotage { .. } => Job::Stoop,
            _ => return None,
        },
        AbilityKind::Earn { .. } => hacks,
        AbilityKind::Clear { .. } => Job::Sweep,
        _ => return None,
    };
    Some(job)
}

/// What `e`, standing, is at: `busy`, its order is carried out here; `fired` seconds after its
/// shot number `nth`, if it still aims.
pub fn of(sim: &Sim, e: &Entity, alpha: f32, busy: bool, aiming: Option<(f32, u32)>) -> Option<Work> {
    let def = sim.world.rules.def(e.def);
    if !crate::death::falls(def) {
        return None;
    }
    let secs = |ticks: f32| ticks / g2_sim::TICKS_PER_SECOND as f32;
    if let Order::Cast { slot, .. } = e.order {
        let kind = def.abilities.get(slot as usize)?.kind;
        let left = e.busy_until.checked_sub(sim.world.tick()).filter(|_| e.busy_until > 0)?;
        let whole = match kind {
            AbilityKind::Act { ticks, .. } | AbilityKind::Clear { ticks, .. } => ticks,
            AbilityKind::Earn { ticks, every, .. } => ticks + every,
            _ => return None,
        };
        let t = secs(whole.saturating_sub(left) as f32 + alpha);
        return Some(Work { job: job(def, kind)?, t, of: secs(whole as f32) });
    }
    if busy && matches!(e.order, Order::Construct { .. } | Order::Repair { .. }) {
        return Some(Work { job: Job::Build, t: 1.0, of: 1.0 });
    }
    let (fired, nth) = aiming?;
    if def.crowd > 0 {
        return Some(Work { job: Job::Pelt(nth), t: fired, of: THROW });
    }
    (def.name == "EU Recon Trooper" && e.switched).then_some(Work { job: Job::Throw, t: fired, of: THROW })
}

/// How far an arm has swung forward `t` seconds after it let go: over at once, and slowly back.
fn thrown(t: f32) -> f32 {
    if t < 0.0 { 0.0 } else { ease(t, 0.0, 0.14) - ease(t, 0.3, THROW) }
}

impl Work {
    /// What he has in his hands for it.
    pub fn tools(&self) -> &'static [Tool] {
        match self.job {
            Job::Flag => &[Tool::Rope, Tool::Pole, Tool::Cloth],
            Job::Tap => &[Tool::Computer],
            Job::Charge => &[Tool::Charge],
            Job::Knife => &[Tool::Knife],
            Job::Throw => &[Tool::Grenade, Tool::Aside],
            Job::Build | Job::Sweep | Job::Hack | Job::Stoop | Job::Pelt(_) => &[],
        }
    }

    /// How far round his shoulders the arms with `tool` are turned forward and down.
    pub fn arms(&self, tool: Tool) -> f32 {
        match tool {
            // Hand over hand.
            Tool::Rope => 0.6 * (1.0 - ease(self.t, 0.0, SETS_UP)) + 0.16 * (self.t * 5.0).sin() * self.hoists(),
            Tool::Charge => 0.05 * (self.t * 7.0).sin(),
            // Raised, and down into him.
            Tool::Knife => -0.9 * ease(self.t, 0.0, self.of * 0.5) + 1.5 * ease(self.t, self.of * 0.6, self.of * 0.85),
            Tool::Grenade => 1.9 * thrown(self.t),
            _ => 0.0,
        }
    }

    /// Whether the cloth is on its way up.
    fn hoists(&self) -> f32 {
        ease(self.t, SETS_UP - 0.5, SETS_UP) - ease(self.t, self.of - 0.5, self.of)
    }

    /// How far man `k` of a crowd has swung his arm.
    pub fn pelts(&self, k: u8) -> f32 {
        let Job::Pelt(nth) = self.job else { return 0.0 };
        // Those with something to throw are every other one, and take turns.
        if k % 2 == 1 {
            return 0.0;
        }
        let before = (nth % 3 + 3 - k as u32 / 2) % 3;
        1.5 * thrown(self.t + before as f32 * NEXT)
    }

    /// How he holds himself at it, `clock` seconds into his own time.
    pub fn joints(&self, clock: f32) -> Joints {
        let start = ease(self.t, 0.0, 0.5);
        match self.job {
            // Digs in, and throws it aside.
            Job::Build => {
                let beat = clock * 4.2;
                let (legs, knees) = ([0.3, -0.12], [0.5, 0.2]);
                Joints {
                    bow: 0.5 + 0.3 * beat.sin(),
                    twist: 0.35 * (beat - 0.9).sin(),
                    dip: DIG,
                    legs,
                    knees,
                    ..default()
                }
            }
            Job::Sweep => {
                Joints { bow: 0.5 * start, twist: 0.6 * (clock * 2.4).sin() * start, dip: DIG * start, ..default() }
            }
            Job::Flag => Joints { bow: 0.25 * (1.0 - ease(self.t, 1.0, SETS_UP)) * start, ..default() },
            Job::Hack => {
                let down = ease(self.t, 0.0, 1.2);
                let nods = 0.04 * (clock * 1.7).sin();
                let legs = [LEGS_OUT * down, (LEGS_OUT - 0.1) * down];
                let knees = [KNEES_UP * down, (KNEES_UP - 0.15) * down];
                Joints { bow: (0.16 + nods) * down, legs, knees, splay: 0.16 * down, down: SITS * down, ..default() }
            }
            Job::Tap => Joints { bow: (0.22 + 0.03 * (clock * 1.7).sin()) * start, ..default() },
            Job::Charge => Joints {
                bow: 0.5 * start,
                legs: [0.5 * start, -0.3 * start],
                knees: [0.75 * start, 0.3 * start],
                ..default()
            },
            Job::Stoop => Joints {
                bow: 0.8 * start,
                legs: [0.8 * start, 0.35 * start],
                knees: [1.3 * start, 1.15 * start],
                ..default()
            },
            Job::Knife => {
                let strikes = ease(self.t, self.of * 0.55, self.of * 0.85);
                Joints {
                    bow: 0.45 * strikes,
                    legs: [0.5 * strikes, -0.4 * strikes],
                    knees: [0.55 * strikes, 0.1 * strikes],
                    ..default()
                }
            }
            Job::Throw => Joints { twist: 0.5 * thrown(self.t) - 0.25, ..default() },
            Job::Pelt(_) => Joints::default(),
        }
    }

    /// Where the pole or the cloth on it, at `rest`, is now: it is set up from lying before him, then
    /// the cloth goes up and flies as the wind blows (`Pose::wind`).
    pub fn flag(&self, tool: Tool, rest: &Transform, foot: Vec3, wind: f32, clock: f32) -> Transform {
        let lies = Quat::from_rotation_x(1.35 * (1.0 - ease(self.t, 0.0, SETS_UP)));
        let mut tf = *rest;
        if tool == Tool::Cloth {
            let up = ((self.t - SETS_UP) / (self.of - SETS_UP).max(0.1)).clamp(0.0, 1.0);
            tf.translation.y -= RAISED * (1.0 - up);
            tf = turn(&tf, foot, Quat::from_rotation_y(wind + 0.16 * (clock * 4.3).sin()));
        }
        turn(&tf, foot, lies)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Limb, Motion, parts_for};
    use crate::procanim::{Drive, drive, place};
    use crate::view::SimRef;
    use g2_sim::command::Aim;
    use g2_sim::{CommandKind, PlayerId, TICKS_PER_SECOND};

    fn tools(def: &Def) -> Vec<Tool> {
        let tool = |m| match m {
            Motion::Soldier { limb: Limb::Tool(tool, _), .. } => Some(tool),
            _ => None,
        };
        parts_for(def).iter().filter_map(|p| tool(p.motion)).collect()
    }

    /// Whoever puts his gun away for something has that in his model, and nobody has what he never
    /// uses.
    #[test]
    fn everyone_has_what_he_works_with() {
        let mut jobs = Vec::new();
        for def in g2_rules::rules().defs.iter().filter(|d| crate::death::falls(d)) {
            // A general's own version of him may do what the others' don't; the model is one.
            let same = g2_rules::rules().defs.iter().filter(|d| d.name == def.name);
            let mut wants: Vec<Job> = same.flat_map(|d| d.abilities).filter_map(|a| job(def, a.kind)).collect();
            if def.name == "EU Recon Trooper" {
                wants.push(Job::Throw);
            }
            let has = tools(def);
            let needs: Vec<Tool> =
                wants.iter().flat_map(|&job| Work { job, t: 0.0, of: 1.0 }.tools()).copied().collect();
            for tool in &needs {
                assert!(has.contains(tool), "{} has no {tool:?}", def.name);
            }
            for tool in &has {
                assert!(needs.contains(tool), "{} never uses {tool:?}", def.name);
            }
            jobs.extend(wants);
        }
        for job in [Job::Sweep, Job::Flag, Job::Hack, Job::Tap, Job::Charge, Job::Knife, Job::Stoop] {
            assert!(jobs.contains(&job), "nobody does {job:?}");
        }
    }

    /// He has his gun or what he works with in his hands, never both; and nothing he holds jumps
    /// while he is at it.
    #[test]
    fn hands_hold_one_thing() {
        for def in g2_rules::rules().defs.iter().filter(|d| crate::death::falls(d)) {
            for job in def.abilities.iter().filter_map(|a| job(def, a.kind)) {
                let of = posed(job, 0.0).work.unwrap().of;
                let mut before: Option<Vec<Transform>> = None;
                for k in 0..=(of * 60.0) as u32 {
                    let pose = posed(job, k as f32 / 60.0);
                    let all = parts_for(def);
                    let now: Vec<_> = all.iter().map(|p| place(p.motion, &p.transform(), &pose)).collect();
                    let shown = |f: fn(Limb) -> bool| {
                        let is = |m| matches!(m, Motion::Soldier { limb, .. } if f(limb));
                        all.iter().zip(&now).any(|(p, tf)| is(p.motion) && tf.scale != Vec3::ZERO)
                    };
                    let (gun, tool) = (shown(|l| matches!(l, Limb::Arms(_))), shown(|l| matches!(l, Limb::Tool(..))));
                    assert!(!(gun && tool), "{} {job:?}: both", def.name);
                    for (a, b) in before.iter().flatten().zip(&now) {
                        let far = a.translation.distance(b.translation);
                        assert!(far < 0.4, "{} {job:?}: {far} at {k}", def.name);
                    }
                    before = Some(now);
                }
            }
        }
    }

    /// In a match: the commando sets a charge and strikes with the knife, the saboteur sits at his
    /// computer for as long as he earns, the worker digs while he builds; on the way there each walks as
    /// ever, and when it is done he has his gun again.
    #[test]
    fn what_they_do_in_a_match_is_seen() {
        use g2_rules::ids::*;
        use g2_sim::Faction;
        use g2_sim::mission::{Campaign, Difficulty, Force, Goal, Mission, MissionId, Objective, Side};
        let base = g2_rules::rules();
        let id = |n: &str| base.find(n).unwrap();
        let side = |faction| Side { faction, credits: 50_000, ai: None, general: None, builds: None };
        let forces = vec![
            Force::new(0, EU_CC, 60, 60),
            Force::new(0, id("EU Commando"), 300, 300),
            Force::new(0, id("APA Saboteur"), 100, 100),
            Force::new(0, GLA_WORKER, 130, 100),
            Force::new(1, GLA_CC, 340, 340),
            Force::new(1, GLA_STASH, 300, 330),
        ];
        let mission = Mission {
            campaign: Campaign::HalfPastZero,
            key: "test",
            name: "Test",
            map: "Crater Ridge",
            briefing: "",
            sides: Box::leak(Box::new([side(Faction::Eu), side(Faction::Gla)])),
            forces: Box::leak(forces.into_boxed_slice()),
            objectives: Box::leak(Box::new([Objective { text: "", goal: Goal::Survive { ticks: 100_000 } }])),
            triggers: &[],
        };
        let missions = Box::leak(Box::new([mission]));
        let rules: &'static g2_sim::Rules = Box::leak(Box::new(g2_sim::Rules { missions, ..*base }));
        let setup = rules.missions[0].setup(g2_rules::crater_ridge(), 1, None);
        let players = Sim::players([Faction::Eu, Faction::Gla], false).map(|p| g2_sim::PlayerSetup { ai: None, ..p });
        let mut sim = Sim::new(g2_rules::crater_ridge(), None, 1, players);
        sim.world = g2_sim::World::with_mission(&setup, rules, MissionId(0), Difficulty::Normal);
        (sim.fog, sim.speed) = (false, 0);
        let find = |sim: &Sim, def| sim.world.entities().find(|e| e.def == def).unwrap().id;
        let (burton, hacker, worker) =
            (find(&sim, id("EU Commando")), find(&sim, id("APA Saboteur")), find(&sim, GLA_WORKER));
        let stash = find(&sim, GLA_STASH);
        let slot =
            |def: &str, name: &str| rules.def(id(def)).abilities.iter().position(|a| a.name == name).unwrap() as u8;
        let charge = slot("EU Commando", "Timed Charge");
        let cash = slot("APA Saboteur", "Hack for Cash");
        let cast = |unit, slot, aim| CommandKind::Ability { units: vec![unit], slot, aim };
        sim.world.submit(PlayerId(0), cast(burton, charge, Aim::Unit(stash)));
        sim.world.submit(PlayerId(0), cast(hacker, cash, Aim::Here));
        sim.world.submit(
            PlayerId(0),
            CommandKind::Build {
                builder: worker,
                def: GLA_BARRACKS,
                pos: crate::sim::to_sim(Vec3::new(150.0, 0.0, 130.0)),
                facing: g2_sim::Angle(0),
            },
        );
        let mut app = App::new();
        app.insert_resource(sim).init_resource::<Time<Fixed>>().add_systems(Update, drive);
        let roots = [burton, hacker, worker]
            .map(|id| app.world_mut().spawn((SimRef(id), Transform::default(), Drive::new(id))).id());
        let mut seen: [Vec<Option<Job>>; 3] = default();
        let (mut longest, mut walked) = (0.0f32, false);
        for _ in 0..30 * TICKS_PER_SECOND {
            let mut sim = app.world_mut().resource_mut::<Sim>();
            let before = sim.world.entities().map(|e| (e.id, e.pos)).collect();
            sim.world.step();
            app.insert_resource(crate::sim::Previous(before, default()));
            app.update();
            for (k, r) in roots.iter().enumerate() {
                let pose = app.world().get::<Drive>(*r).unwrap().pose;
                let job = pose.work.map(|w| w.job);
                walked |= k == 0 && pose.pace > 0.0;
                assert!(pose.pace == 0.0 || job.is_none(), "works on his way");
                if k == 0 {
                    longest = longest.max(pose.work.map_or(0.0, |w| w.t));
                }
                if seen[k].last() != Some(&job) {
                    seen[k].push(job);
                }
            }
        }
        assert!(walked);
        assert_eq!(seen[0], [None, Some(Job::Charge), None]);
        assert!((5.0..=5.6).contains(&longest), "{longest}");
        assert_eq!(seen[1].last(), Some(&Some(Job::Hack)), "{:?}", seen[1]);
        assert!(seen[2].contains(&Some(Job::Build)), "{:?}", seen[2]);
    }
}
