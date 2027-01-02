//! How soldiers die, by what killed them: shot, they go over backwards or forwards; a blast throws
//! them through the air, arms and legs flying; who burns runs about on fire before he drops;
//! the poisoned double up, turn green and sink down; who is run over lies flat.
//!
//! src: each of Zero Hour's soldiers has a `SlowDeathBehavior` for each of these
//! (AmericaInfantry.ini `ModuleTag_Death01` to `05`), the burning and the poisoned go on as
//! `FlamingInfantry` and `ToxicInfantry` (System.ini), and every weapon says with its `DeathType`
//! (Weapon.ini) which it is.
//!
//! A body is decoration, like a wreck. Where its parts are follows from the time since the kill and
//! the man's id alone (`Fall`), so it looks the same on every run.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;
use g2_sim::Def;
use g2_sim::defs::{AbilityKind, DamageKind};

use crate::models::{Limb, Motion};
use crate::procanim::{Drive, Joints, LOWERED, Moving, Pose, place, turn};
use crate::sim::{Sim, to_sim};
use crate::view::SimRef;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Death {
    Shot,
    Blown,
    Burnt,
    Poisoned,
    RunOver,
}

/// Whether what `def` leaves is a body.
pub fn falls(def: &Def) -> bool {
    def.is_unit() && def.armour == g2_sim::Armour::Infantry
}

impl Death {
    /// For `--dying`.
    pub fn named(name: &str) -> Option<Death> {
        Some(match name {
            "shot" => Death::Shot,
            "blown" => Death::Blown,
            "burnt" => Death::Burnt,
            "poisoned" => Death::Poisoned,
            "crushed" => Death::RunOver,
            _ => return None,
        })
    }

    /// How `man` dies of harm of this `kind`, done by a `killer` if that is still there.
    ///
    /// src: the `DeathType` of Zero Hour's weapons. It goes with the kind of damage but for a few:
    /// the Missile Defender's missiles and the Fire Base's shells merely kill, the MiG's missiles
    /// burn. A Terrorist isn't thrown by others' blasts, nor does he burn.
    pub fn of(kind: DamageKind, killer: Option<&Def>, man: &Def) -> Death {
        use DamageKind::*;
        let death = match (kind, killer.map(|d| d.name)) {
            (InfantryMissile, Some("EU Rocket Trooper")) | (Explosion, Some("EU Cannon Turret")) => Death::Shot,
            (JetMissile, Some("APA Fighter")) => Death::Burnt,
            (Flame | Microwave | ParticleBeam, _) => Death::Burnt,
            (Poison, _) => Death::Poisoned,
            (Crush, _) => Death::RunOver,
            (Explosion | Bomb | Mine | InfantryMissile | JetMissile | StealthJetMissile, _) => Death::Blown,
            _ => Death::Shot,
        };
        match death {
            Death::Blown | Death::Burnt if man.weapon().is_some_and(|w| w.suicidal) => Death::Shot,
            d => d,
        }
    }
}

/// How long one who was shot takes to fall, and how far he tips.
const FALL_SECS: f32 = 0.6;
const FALL: f32 = 1.45;
/// How long one run over takes to fall, and how thick he still is.
const CRUSH_SECS: f32 = 0.2;
const CRUSHED: f32 = 0.35;

/// How fast a blast throws a man and how steeply, each from a least by up to so much more, and how
/// fast he comes down again, metres a second each second.
///
/// src: `FlingForce` 8 and 3 on a `Mass` of 5 is 1.6 to 2.2 of Zero Hour's units a frame;
/// `FlingPitch` 60 and 10 degrees; `Gravity` -64 (GameData.ini).
const FLUNG: [f32; 2] = [12.0, 4.5];
const PITCH: [f32; 2] = [1.047, 0.175];
const GRAVITY: f32 = 16.0;
/// The height of his middle, about which he turns over on the way, and how high that lies.
const MIDDLE: f32 = 1.2;
const LIES: f32 = 0.25;

/// How long the burning and the poisoned keep on their feet, and how fast the burning run.
///
/// src: both `LifetimeUpdate` 3000 ms; `PanicHumanLocomotor` 25 of its units a second.
const ALIVE: f32 = 3.0;
const PANIC: f32 = 6.25;
/// How long the burning take to drop.
const DROPS: f32 = 0.7;

/// How long a body lies, and how long it then sinks until it is gone, seconds.
///
/// src: `SinkDelay` 3000 and `DestructionDelay` 8000 ms; 4500 and 9500 for the burning and the
/// poisoned, from when they are down; `SinkRate` 0.5 of its units a second.
const REST: f32 = 3.0;
const REST_LATE: f32 = 4.5;
const SINKS: f32 = 5.0;
const SINK_RATE: f32 = 0.125;

/// One man's fall: how he dies, and how he was when he did.
#[derive(Clone, Copy, Debug)]
pub struct Fall {
    pub how: Death,
    /// His own number, 0 to 1, for all in which one's end differs from another's.
    pub luck: f32,
    /// The way he faced.
    pub ahead: Vec3,
    pub pose: Pose,
    /// A burning man's turns as he runs: first to which side, and how wide; none where there is no
    /// room to run.
    pub run: Option<(f32, f32)>,
}

/// A body at one moment of its fall: how far its feet are from where they stood (up is above the
/// ground there), how it is turned and about which height above them, and how it holds itself.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    pub off: Vec3,
    pub turned: Quat,
    pub about: f32,
    pub pose: Pose,
    /// How thick he still is.
    pub thick: f32,
    /// How much he burns, 0 to 1.
    pub flames: f32,
}

/// From 0 at `a` to 1 at `b`, starting and ending gently.
fn ease(t: f32, a: f32, b: f32) -> f32 {
    let x = ((t - a) / (b - a)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

impl Fall {
    /// Another number of his, from 0 to 1.
    fn chance(&self, k: u32) -> f32 {
        (self.luck * 97.31 + k as f32 * 0.618_034).fract()
    }

    /// The way he is thrown, or falls.
    fn away(&self) -> Vec3 {
        let a = match self.how {
            // Any way at all: Zero Hour's `calcRandomForce`.
            Death::Blown => self.chance(1) * TAU,
            // On his face or on his back, one as likely as the other, and not quite straight.
            Death::Shot => (if self.chance(1) < 0.5 { PI } else { 0.0 }) + (self.chance(2) - 0.5) * 1.1,
            Death::RunOver => PI + (self.chance(2) - 0.5) * 1.1,
            Death::Burnt | Death::Poisoned => (self.chance(2) - 0.5) * 0.8,
        };
        Quat::from_rotation_y(a) * self.ahead
    }

    /// How a blast throws him: how fast along the ground and up, and how long he is in the air.
    fn flight(&self) -> (f32, f32, f32) {
        let v = FLUNG[0] + FLUNG[1] * self.chance(3);
        let pitch = PITCH[0] + PITCH[1] * self.chance(4);
        let up = v * pitch.sin();
        (v * pitch.cos(), up, 2.0 * up / GRAVITY)
    }

    /// Until when he is on his feet or in the air, and how long he then lies.
    fn down(&self) -> (f32, f32) {
        match self.how {
            Death::Shot | Death::RunOver => (0.0, REST),
            Death::Blown => (self.flight().2, REST),
            Death::Burnt | Death::Poisoned => (ALIVE, REST_LATE),
        }
    }

    /// When he is gone.
    pub fn over(&self) -> f32 {
        let (down, rest) = self.down();
        down + rest + SINKS
    }

    /// Where a burning man is after running for `t` seconds, and how far he has turned: a curve to
    /// one side, then one to the other.
    fn runs(&self, t: f32) -> (Vec3, f32) {
        let Some((side, r)) = self.run else { return (Vec3::ZERO, 0.0) };
        let arc = |t: f32, side: f32, yaw: f32| {
            let (ahead, a) = (Quat::from_rotation_y(yaw) * self.ahead, t * PANIC / r);
            let left = Vec3::Y.cross(ahead) * side;
            (ahead * r * a.sin() + left * r * (1.0 - a.cos()), yaw + a * side)
        };
        let half = ALIVE * (0.35 + 0.3 * self.chance(5));
        let (first, yaw) = arc(t.min(half), side, 0.0);
        if t <= half {
            return (first, yaw);
        }
        let (then, yaw) = arc(t - half, -side, yaw);
        (first + then, yaw)
    }

    /// How he is `age` seconds after he was killed.
    pub fn at(&self, age: f32) -> Moment {
        let (down, rest) = self.down();
        let sunk = ((age - down - rest).max(0.0) * SINK_RATE).min(1.2);
        let over = |far: f32| Quat::from_axis_angle(Vec3::Y.cross(self.away()), far);
        // He no longer fires, nor walks unless he runs; otherwise he falls as he was.
        let still = Pose {
            fired: 1e3,
            joints: Joints::default(),
            work: None,
            idle: 0.0,
            hurt: false,
            cheer: None,
            ..self.pose
        };
        let haul = |gone: f32| crate::haul::Haul { stoop: self.pose.haul.stoop * (1.0 - gone), ..self.pose.haul };
        let m = Moment { off: Vec3::ZERO, turned: Quat::IDENTITY, about: 0.0, pose: still, thick: 1.0, flames: 0.0 };
        let mut m = match self.how {
            Death::Shot => {
                let t = (age / FALL_SECS).clamp(0.0, 1.0);
                let forward = self.away().dot(self.ahead) > 0.0;
                // He gives at the hips as he goes over.
                let bow = (t * PI).sin() * if forward { 0.5 } else { 0.35 };
                let arms = if forward { 0.5 } else { -0.3 } * t;
                let joints = Joints { bow, arms, splay: 0.12 * t, ..default() };
                Moment { turned: over(FALL * t * t), pose: Pose { joints, haul: haul(t), ..still }, ..m }
            }
            Death::RunOver => {
                let t = (age / CRUSH_SECS).clamp(0.0, 1.0).powi(2);
                // What was his front to his back is up and down now.
                let thick = 1.0 - (1.0 - CRUSHED) * t;
                Moment { turned: over(FALL * t), pose: Pose { haul: haul(t), ..still }, thick, ..m }
            }
            Death::Blown => {
                let (along, up, lands) = self.flight();
                let t = age.min(lands);
                // Once over in the air, and down on his back or his face.
                let far = (FALL + TAU) * (t / lands);
                let high = (up * t - GRAVITY * t * t / 2.0).max(0.0) + (LIES - MIDDLE) * ease(t, lands * 0.5, lands);
                // He slides on a little, and goes limp.
                let slide = along * 0.12 * (1.0 - (-(age - t) * 6.0).exp());
                let limp = ease(age, lands, lands + 0.25);
                let beat = age * 11.0 + self.luck * TAU;
                let joints = Joints {
                    bow: 0.3 * beat.sin() * (1.0 - limp),
                    legs: [0.9 * beat.sin() * (1.0 - limp) + 0.2 * limp, -0.9 * beat.cos() * (1.0 - limp)],
                    splay: 0.25,
                    arms: (LOWERED + 1.0 + 0.7 * (beat * 0.8).sin()) * (1.0 - limp) + 0.4 * limp,
                    ..default()
                };
                let pose = Pose { pace: 0.0, aiming: false, haul: haul(1.0), joints, ..still };
                let off = self.away() * (along * t + slide) + Vec3::Y * high;
                Moment { off, turned: over(far), about: MIDDLE, pose, ..m }
            }
            Death::Burnt => {
                let t = age.min(ALIVE);
                let (off, yaw) = self.runs(t);
                let drops = ((age - ALIVE) / DROPS).clamp(0.0, 1.0);
                let beat = age * 9.0 + self.luck * TAU;
                // Down on his face, he rolls from side to side a few times.
                let rolls = (age - ALIVE - DROPS).max(0.0);
                let roll = 0.9 * (rolls * 4.0).sin() * (1.0 - rolls / 2.5).max(0.0);
                let joints = Joints {
                    bow: (0.25 + 0.2 * beat.sin()) * (1.0 - drops),
                    arms: (LOWERED + 0.9 + 0.5 * (beat * 1.3).sin()) * (1.0 - drops) + 0.6 * drops,
                    splay: 0.15 * drops,
                    legs: [0.3 * (rolls * 7.0).sin() * (1.0 - rolls / 2.5).max(0.0); 2],
                    ..default()
                };
                let pace = if drops > 0.0 { 0.0 } else { PANIC };
                let pose =
                    Pose { t: self.pose.t + t, pace, aiming: false, haul: haul((age * 4.0).min(1.0)), joints, ..still };
                let turned = Quat::from_rotation_y(yaw);
                let tip = Quat::from_axis_angle(Vec3::Y.cross(self.ahead), FALL * drops * drops);
                let roll = Quat::from_axis_angle(self.ahead, roll);
                let flames = 1.0 - ease(age, ALIVE + 1.0, ALIVE + REST_LATE);
                Moment { off, turned: turned * roll * tip, pose, flames, ..m }
            }
            Death::Poisoned => {
                // Hands to his throat, bent double, swaying on his feet; then down.
                let bent = ease(age, 0.0, 0.7);
                let drops = ((age - ALIVE + 0.8) / 0.8).clamp(0.0, 1.0);
                let sways = (1.0 - drops) * bent;
                let beat = age * 3.4 + self.luck * TAU;
                let joints = Joints {
                    bow: (0.85 + 0.15 * (beat * 2.3).sin() * sways) * bent * (1.0 - drops),
                    legs: [0.25 * beat.sin() * sways, -0.25 * beat.sin() * sways],
                    splay: 0.12 * bent,
                    arms: 0.45 * bent,
                    ..default()
                };
                let aside = Quat::from_axis_angle(self.ahead, 0.14 * beat.cos() * sways);
                let pose = Pose { pace: 0.0, aiming: false, haul: haul(bent), joints, ..still };
                Moment { turned: over(FALL * drops * drops) * aside, pose, ..m }
            }
        };
        m.off.y -= sunk;
        m
    }

    /// Where his part `limb`, at `rest` in `model` (the placement of his model as he died), is at
    /// moment `m`; `ground` is how much higher the ground is where he is now.
    fn part(&self, m: &Moment, model: &Transform, motion: Motion, rest: &Transform, ground: f32) -> Transform {
        let Motion::Soldier { feet, .. } = motion else { return *model * *rest };
        let mut local = place(motion, rest, &m.pose);
        local.scale.z *= m.thick;
        let feet = model.transform_point(feet);
        let mut tf = turn(&(*model * local), feet + Vec3::Y * m.about, m.turned);
        tf.translation += m.off + Vec3::Y * ground;
        tf
    }
}

/// A soldier's part where he fell.
#[derive(Component)]
pub struct Fallen {
    since: f32,
    fall: Fall,
    model: Transform,
    motion: Motion,
    rest: Transform,
    /// How high the ground was there; it may be levelled under him.
    ground: f32,
}

/// How far a burning man may run about: as wide as a turn of his is, and how near a wall he comes.
const TURNS: [f32; 2] = [2.6, 1.3];
const KEEPS_OFF: f32 = 0.8;

/// Whether a burning man at `feet` can run as `fall` has him, past water, walls and the map's edge.
fn room(sim: &Sim, fall: &Fall, feet: Vec3, walls: &[(Vec3, f32)]) -> bool {
    (1..=12).all(|k| {
        let at = feet + fall.runs(k as f32 / 12.0 * ALIVE).0;
        let spot = to_sim(at);
        let clear = |&(wall, r): &(Vec3, f32)| (wall - at).with_y(0.0).length() > r + KEEPS_OFF;
        sim.world.map.walkable(spot)
            && !sim.over_water(spot)
            && (sim.ground_y(at.x, at.z) - feet.y).abs() < 2.5
            && walls.iter().all(clear)
    })
}

/// Leaves the parts of each soldier who went out of the sim in plain sight (a soldier leaves
/// it by dying, or when his side is out) where he stood, taken off the root `view.rs` is about
/// to despawn, to fall (`lay_bodies`).
#[allow(clippy::type_complexity)]
pub fn leave_bodies(
    mut commands: Commands,
    sim: Res<Sim>,
    fixed: Res<Time<Fixed>>,
    hits: Res<crate::sim::Hits>,
    assets: Option<Res<crate::view::Assets3d>>,
    parts: Query<(Entity, &Moving, &Transform, &GlobalTransform, &InheritedVisibility)>,
    roots: Query<(&SimRef, &Drive)>,
) {
    let now = crate::rig::sim_seconds(&sim, &fixed);
    let mut last: Option<(Entity, u8, Fall)> = None;
    for (e, m, local, global, visible) in &parts {
        let Motion::Soldier { k, feet, .. } = m.motion else { continue };
        let Ok((r, d)) = roots.get(m.owner) else { continue };
        // One of a building's crew: the building stays, and his parts with it for who comes after him.
        let manned = hits.0.iter().find_map(|s| match *s {
            crate::sim::Shot::ManDown { building, man, how, .. } if (building, man) == (r.0, k) => Some(how),
            _ => None,
        });
        let stays = manned.is_none() && (sim.world.entity(r.0).is_some() || sim.remembers(r.0));
        if stays || !visible.get() || local.scale == Vec3::ZERO {
            continue;
        }
        if hits.0.iter().any(|s| matches!(*s, crate::sim::Shot::Left { man, .. } if man == r.0)) {
            continue;
        }
        let model = Transform::from_matrix((global.affine() * local.compute_affine().inverse()).into());
        let fall = last.filter(|&(owner, man, _)| (owner, man) == (m.owner, k)).map(|l| l.2).unwrap_or_else(|| {
            let hit = manned.or_else(|| {
                hits.0.iter().find_map(|s| match *s {
                    crate::sim::Shot::Hit { on: Some(on), death: Some(how), .. } if on == r.0 => Some(how),
                    _ => None,
                })
            });
            let faces = if d.pose.unit { 0.0 } else { d.pose.turret };
            let ahead = (model.rotation * Quat::from_rotation_y(faces) * Vec3::Z).with_y(0.0).normalize_or(Vec3::Z);
            let luck = (r.0.index as f32 * 0.618_034 + k as f32 * 0.381_966).fract();
            // Who wasn't hit has set himself off, or his side is out.
            let bomb = d.def.is_some_and(|d| {
                let def = sim.world.rules.def(d);
                let sets_off = |a: &g2_sim::defs::Ability| matches!(a.kind, AbilityKind::Detonate { .. });
                def.weapon().is_some_and(|w| w.suicidal) || def.abilities.iter().any(sets_off)
            });
            let how = hit.unwrap_or(if bomb { Death::Blown } else { Death::Shot });
            let mut fall = Fall { how, luck, ahead, pose: d.pose, run: None };
            if how == Death::Burnt {
                let feet = model.transform_point(feet);
                let near = |e: &g2_sim::Entity| {
                    let d = sim.world.rules.def(e.def);
                    let (at, r) = (crate::sim::to_world(e.pos), d.radius.to_f32());
                    (!d.is_unit() && (at - feet).with_y(0.0).length() < r + 15.0).then_some((at, r * 0.8))
                };
                let walls: Vec<_> = sim.world.entities().filter_map(near).collect();
                let side = if fall.chance(6) < 0.5 { 1.0 } else { -1.0 };
                let ways = TURNS.iter().flat_map(|&r| [(side, r), (-side, r)]).map(Some);
                fall.run = ways.clone().find(|&run| room(&sim, &Fall { run, ..fall }, feet, &walls)).flatten();
            }
            fall
        });
        last = Some((m.owner, k, fall));
        let stood = model.transform_point(feet);
        let ground = sim.ground_y(stood.x, stood.z);
        let body = if manned.is_some() { commands.entity(e).clone_and_spawn().id() } else { e };
        let mut part = commands.entity(body);
        part.remove::<(ChildOf, Moving)>().insert((
            crate::menu::MatchEntity,
            global.compute_transform(),
            Fallen { since: now, fall, model, motion: m.motion, rest: m.rest, ground },
        ));
        if let Some(skin) = assets.as_ref().and_then(|a| skin(fall.how, a)) {
            part.insert(MeshMaterial3d(skin.clone()));
        }
    }
}

/// What he is all covered in who dies like this, if it shows.
///
/// src: `CIBURN_SKN` and `CITOXDTH_SKN`, charred and green, stand in for the man himself.
pub(crate) fn skin(how: Death, assets: &crate::view::Assets3d) -> Option<&Handle<StandardMaterial>> {
    match how {
        Death::Burnt => Some(&assets.rubble),
        Death::Poisoned => Some(&assets.sickly),
        _ => None,
    }
}

/// Part `motion` at `rest` of the `nth` man on a model sheet, `age` seconds after he was killed; he
/// stays where he is but for the height.
#[cfg(not(target_arch = "wasm32"))]
pub fn posed(how: Death, age: f32, nth: u32, motion: Motion, rest: &Transform) -> Transform {
    let luck = (nth as f32 * 0.618_034 + 0.3).fract();
    let pose = Pose { fired: 1e3, unit: true, ..default() };
    let fall = Fall { how, luck, ahead: Vec3::Z, pose, run: None };
    let mut m = fall.at(age);
    m.off *= Vec3::Y;
    fall.part(&m, &Transform::IDENTITY, motion, rest, 0.0)
}

/// What a dying man gives off this frame, for `fx.rs`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Throe {
    /// He burns, so much.
    Aflame(f32),
    /// Fumes come off him.
    Foul,
    /// He hits the ground.
    Lands,
}

/// Has each fallen soldier go on falling, lie, sink and go.
pub fn lay_bodies(
    mut commands: Commands,
    sim: Res<Sim>,
    fixed: Res<Time<Fixed>>,
    living: Option<ResMut<crate::fx::Living>>,
    mut bodies: Query<(Entity, &Fallen, &mut Transform)>,
    mut before: Local<f32>,
) {
    let now = crate::rig::sim_seconds(&sim, &fixed);
    let then = std::mem::replace(&mut *before, now);
    let mut throes = Vec::new();
    // All of a man's parts are over one spot.
    let mut spot = (Vec2::NAN, 0.0);
    for (e, f, mut tf) in &mut bodies {
        let age = now - f.since;
        if !(0.0..f.fall.over()).contains(&age) {
            commands.entity(e).despawn();
            continue;
        }
        let m = f.fall.at(age);
        let Motion::Soldier { feet, limb, .. } = f.motion else { continue };
        let feet = f.model.transform_point(feet);
        let at = feet + m.off;
        if spot.0 != at.xz() {
            spot = (at.xz(), sim.ground_y(at.x, at.z));
        }
        let ground = spot.1 - f.ground;
        tf.set_if_neq(f.fall.part(&m, &f.model, f.motion, &f.rest, ground));
        if limb != Limb::Body {
            continue;
        }
        // About his chest, standing or lying.
        let chest = at + Vec3::Y * (ground + m.about) + m.turned * (Vec3::Y * (1.4 - m.about));
        let (down, _) = f.fall.down();
        match f.fall.how {
            Death::Burnt if m.flames > 0.0 => throes.push((chest, Throe::Aflame(m.flames))),
            Death::Poisoned if age < ALIVE => throes.push((chest, Throe::Foul)),
            Death::Blown if age >= down && then - f.since < down => throes.push((chest, Throe::Lands)),
            _ => {}
        }
    }
    if let Some(mut living) = living {
        living.throes = throes;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::parts_for;

    const ALL: [Death; 5] = [Death::Shot, Death::Blown, Death::Burnt, Death::Poisoned, Death::RunOver];

    fn def(name: &str) -> &'static Def {
        let rules = g2_rules::rules();
        rules.def(rules.find(name).unwrap_or_else(|| panic!("no {name}")))
    }

    fn fall(how: Death, luck: f32) -> Fall {
        let pose = Pose { fired: 1e3, unit: true, ..default() };
        Fall { how, luck, ahead: Vec3::Z, pose, run: (how == Death::Burnt).then_some((1.0, TURNS[0])) }
    }

    /// The exceptions are the original's weapons whose `DeathType` isn't their damage's usual one.
    #[test]
    fn what_kills_says_how_they_die() {
        let man = def("EU Recon Trooper");
        let of = |kind, by: &str| Death::of(kind, Some(def(by)), man);
        assert_eq!(of(DamageKind::SmallArms, "GLA Rebel"), Death::Shot);
        assert_eq!(of(DamageKind::ArmourPiercing, "APA Warlord Tank"), Death::Shot);
        assert_eq!(of(DamageKind::InfantryMissile, "GLA RPG Trooper"), Death::Blown);
        assert_eq!(of(DamageKind::InfantryMissile, "EU Rocket Trooper"), Death::Shot);
        assert_eq!(of(DamageKind::Flame, "APA Dragon Tank"), Death::Burnt);
        assert_eq!(of(DamageKind::JetMissile, "APA Fighter"), Death::Burnt);
        assert_eq!(of(DamageKind::JetMissile, "EU Fighter"), Death::Blown);
        assert_eq!(of(DamageKind::Poison, "GLA Mobile Chemist"), Death::Poisoned);
        assert_eq!(of(DamageKind::Crush, "APA Warlord Tank"), Death::RunOver);
        // Whoever fired is gone.
        assert_eq!(Death::of(DamageKind::Explosion, None, man), Death::Blown);
        let bomb = def("GLA Terrorist");
        assert_eq!(Death::of(DamageKind::Explosion, None, bomb), Death::Shot);
        assert_eq!(Death::of(DamageKind::Poison, None, bomb), Death::Poisoned);
    }

    /// Everybody of every side ends lying on the ground, neither in it nor above it, however he died.
    #[test]
    fn everyone_ends_lying_on_the_ground() {
        let mut off = Vec::new();
        for def in g2_rules::rules().defs.iter().filter(|d| falls(d)) {
            for how in ALL {
                for luck in [0.05, 0.4, 0.77] {
                    let f = fall(how, luck);
                    let (down, rest) = f.down();
                    let m = f.at(down + rest * 0.9);
                    let (mut low, mut high) = (f32::MAX, f32::MIN);
                    for p in parts_for(def) {
                        // What one holds out before him as he falls may go into the ground, or stick up.
                        let held = p.at.z > 0.35;
                        if held || !matches!(p.motion, Motion::Soldier { limb: Limb::Body, .. }) {
                            continue;
                        }
                        let y = f.part(&m, &Transform::IDENTITY, p.motion, &p.transform(), 0.0).translation.y;
                        (low, high) = (low.min(y), high.max(y));
                    }
                    if low < -0.35 || high > 1.0 {
                        off.push(format!("{} {how:?} {luck}: {low} to {high}", def.name));
                    }
                }
            }
        }
        assert!(off.is_empty(), "{off:#?}");
    }

    /// Nobody jumps: from one frame to the next each part goes no further than a man thrown does.
    #[test]
    fn nobody_jumps_as_he_falls() {
        let mut parts = parts_for(def("EU Recon Trooper"));
        parts.retain(|p| !p.motion.out_of_sight());
        for how in ALL {
            let f = fall(how, 0.3);
            let mut before: Option<Vec<Vec3>> = None;
            for k in 0..(f.over() * 60.0) as u32 {
                let m = f.at(k as f32 / 60.0);
                let at = |p: &crate::models::Part| {
                    f.part(&m, &Transform::IDENTITY, p.motion, &p.transform(), 0.0).translation
                };
                let now: Vec<Vec3> = parts.iter().map(at).collect();
                if let Some(before) = before {
                    let far = now.iter().zip(&before).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max);
                    assert!(far < 0.75, "{how:?}: {far} at {}", k as f32 / 60.0);
                }
                before = Some(now);
            }
        }
    }

    /// A blast throws a man up and away; the burning run, and neither the shot nor the poisoned do.
    #[test]
    fn only_some_leave_where_they_stood() {
        let farthest = |how| {
            let f = fall(how, 0.3);
            (0..200).map(|k| f.at(k as f32 * 0.05).off).fold(Vec3::ZERO, |m, o| m.max(o.abs().with_x(o.xz().length())))
        };
        let blown = farthest(Death::Blown);
        assert!(blown.y > 2.5 && blown.x > 5.0, "{blown}");
        assert!(farthest(Death::Burnt).x > 2.5);
        for how in [Death::Shot, Death::Poisoned, Death::RunOver] {
            assert_eq!(farthest(how).x, 0.0, "{how:?}");
        }
    }

    /// A body lies as low or high as the ground does now, when that has been levelled for a building since
    /// he fell.
    #[test]
    fn a_body_goes_with_the_ground() {
        let name = "random:2:7:400:2";
        let file = g2_maps::load_file_named(&g2_maps::vendored_root(), name).unwrap();
        let players = Sim::players([g2_sim::Faction::Eu, g2_sim::Faction::Gla], true);
        let mut sim = Sim::new(file.to_map_def(name), Some(file), 1, players);
        sim.fog = false;
        let base = sim.to_world(sim.world.map.spawns[0]);
        let spots: Vec<Vec3> = (0..1600)
            .map(|k| base + Vec3::new((k % 40) as f32 * 2.0 - 40.0, 0.0, (k / 40) as f32 * 2.0 - 40.0))
            .map(|p| p.with_y(sim.ground_y(p.x, p.z)))
            .collect();
        let moved = |sim: &Sim| spots.iter().copied().find(|p| (sim.ground_y(p.x, p.z) - p.y).abs() > 0.3);
        let fell = loop {
            sim.step();
            assert!(sim.world.tick() < 4 * 60 * g2_sim::TICKS_PER_SECOND, "nothing was levelled");
            if let Some(at) = moved(&sim) {
                break at;
            }
        };
        let now = sim.ground_y(fell.x, fell.z);
        let mut app = App::new();
        app.insert_resource(sim).init_resource::<Time<Fixed>>().add_systems(Update, lay_bodies);
        let since = crate::rig::sim_seconds(app.world().resource::<Sim>(), app.world().resource::<Time<Fixed>>()) - 3.0;
        let parts = parts_for(def("EU Recon Trooper"));
        let body = parts.iter().find(|p| matches!(p.motion, Motion::Soldier { limb: Limb::Body, .. })).unwrap();
        let mut lies = |ground: f32| {
            let model = Transform::from_translation(fell.with_y(ground));
            let (motion, rest) = (body.motion, body.transform());
            let fallen = Fallen { since, fall: fall(Death::Shot, 0.3), model, motion, rest, ground };
            let e = app.world_mut().spawn((fallen, Transform::default())).id();
            app.update();
            app.world().get::<Transform>(e).unwrap().translation
        };
        let (before, after) = (lies(fell.y), lies(now));
        assert!(before.distance(after) < 1e-3, "{before} is not {after}");
    }
}
