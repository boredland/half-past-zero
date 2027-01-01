//! Buildings coming down. The chunks a model was cut into beforehand (`sculpt/rubble.rs`) go each its
//! own way: walls tip over their feet, roofs drop, stacks break on the way down, tents lose their
//! air. No physics engine: where a chunk is, is worked out from nothing but the wreck's age, so it
//! stands still in a pause, runs with fast forward, and one come upon later lies as it would by then.
//! What differs from one building to the next, and the dust, come from the spot.

use super::*;
use crate::view::Wreck;

/// How fast things fall, in units a second each second. A little under the true 9.8 would look right
/// for something this size far away; a match wants it over sooner.
const FALL: f32 = 12.0;
/// How far a wall leans before it goes, radians.
const LEAN: f32 = 0.09;
const UPRIGHT: f32 = std::f32::consts::FRAC_PI_2;
/// Seconds after it is down that a chunk still stirs.
const REST: f32 = 0.9;

/// How a chunk comes down, `lag` seconds after the kill, in the model's frame.
#[derive(Clone, Copy, Debug)]
pub enum Way {
    /// The ground slab: it goes down by `by` under the dust.
    Stay { by: f32 },
    /// It tips about `axis` through `hinge`, `high` the height of what tips, and ends up `sunk` lower.
    /// What stood on another bends off it at `bend` and gets there later.
    Tip { lag: f32, hinge: Vec3, axis: Vec3, high: f32, sunk: f32, bend: Option<Vec3> },
    /// It drops by `to`, turning by `turn`, and is pressed to `flat` of its height as it lands.
    Drop { lag: f32, to: Vec3, turn: Vec3, flat: f32 },
    /// Cloth settles to `flat` of its height, drifting by `to`.
    Slump { lag: f32, to: Vec3, flat: f32 },
    /// It is pressed to `to` of its height.
    Crush { lag: f32, to: f32 },
    /// Broken bits come up out of the dust.
    Rise { lag: f32 },
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Way {
    /// How far something `high` has tipped `t` seconds in: slowly first, as whatever falls over does,
    /// and with a small bounce once it is down.
    fn tipped(high: f32, t: f32) -> f32 {
        let k = (2.2 * FALL / high.max(0.5)).sqrt();
        let down = Way::tip_secs(high);
        if t < down {
            // By `t` of a second a lean has grown this much.
            LEAN * ((k * t.max(0.0)).cosh() - 1.0)
        } else {
            let t = t - down;
            UPRIGHT - 0.07 * (t * 11.0).sin().abs() * (-6.0 * t).exp()
        }
    }

    fn tip_secs(high: f32) -> f32 {
        (1.0 + UPRIGHT / LEAN).acosh() / (2.2 * FALL / high.max(0.5)).sqrt()
    }

    fn drop_secs(by: f32) -> f32 {
        (2.0 * by.max(0.1) / FALL).sqrt()
    }

    /// When it hits the ground, if it does with any force.
    pub fn lands(&self) -> Option<f32> {
        match *self {
            Way::Tip { lag, high, bend, .. } => Some(lag + Way::tip_secs(high) + bend.map_or(0.0, |_| LATE)),
            Way::Drop { lag, to, .. } => Some(lag + Way::drop_secs(-to.y)),
            Way::Slump { lag, .. } => Some(lag + SLUMP * 0.7),
            Way::Stay { .. } | Way::Crush { .. } | Way::Rise { .. } => None,
        }
    }

    /// When it lies still.
    fn still(&self) -> f32 {
        match *self {
            Way::Stay { .. } => 2.0,
            Way::Slump { lag, .. } => lag + SLUMP * 1.5,
            Way::Crush { lag, .. } => lag + 1.0,
            Way::Rise { lag } => lag + 1.6,
            _ => self.lands().unwrap_or(0.0) + REST,
        }
    }

    /// Where a chunk laid out about `hub` is `age` seconds after the kill.
    pub fn pose(&self, hub: Vec3, age: f32) -> Transform {
        let age = age.min(self.still());
        let at = Transform::from_translation(hub);
        match *self {
            Way::Stay { by } => at.with_translation(hub - Vec3::Y * by * ease(age / 1.2)),
            Way::Tip { lag, hinge, axis, high, sunk, bend } => {
                let a = Way::tipped(high, age - lag);
                let turn = Quat::from_axis_angle(axis, a);
                let low = Vec3::Y * sunk * (a / UPRIGHT).powi(3);
                let Some(bend) = bend else {
                    return Transform::from_translation(hinge + turn * (hub - hinge) - low).with_rotation(turn);
                };
                let own = Quat::from_axis_angle(axis, Way::tipped(high, age - lag - LATE));
                let bend = hinge + turn * (bend - hinge) + own * (hub - bend);
                Transform::from_translation(bend - low).with_rotation(own)
            }
            Way::Drop { lag, to, turn, flat } => {
                let (t, down) = ((age - lag).max(0.0), Way::drop_secs(-to.y));
                let share = (t / down).min(1.0);
                let hop =
                    if t > down { 0.35 * ((t - down) * 9.0).sin().abs() * (-7.0 * (t - down)).exp() } else { 0.0 };
                let fallen = Vec3::new(to.x * share, to.y * share * share + hop, to.z * share);
                let pressed = 1.0 + (flat - 1.0) * ease((t - down * 0.85) / 0.25);
                Transform {
                    translation: hub + fallen,
                    rotation: Quat::from_scaled_axis(turn * share.powf(1.4)),
                    scale: Vec3::new(1.0, pressed, 1.0),
                }
            }
            Way::Slump { lag, to, flat } => {
                let t = ((age - lag) / SLUMP).max(0.0);
                let gone = ease(t);
                // It billows once more at the foot as the last air leaves.
                let puff = 0.09 * (t * 5.0).sin() * (-2.0 * t).exp() * gone;
                let wide = 1.0 + 0.12 * gone + puff;
                Transform {
                    translation: hub + to * gone,
                    rotation: Quat::from_rotation_z(0.10 * (gone * std::f32::consts::PI).sin()),
                    scale: Vec3::new(wide, 1.0 + (flat - 1.0) * gone + puff, wide),
                }
            }
            Way::Crush { lag, to } => at.with_scale(Vec3::new(1.0, 1.0 + (to - 1.0) * ease((age - lag) / 0.6), 1.0)),
            Way::Rise { lag } => at.with_scale(Vec3::new(1.0, ease((age - lag) / 1.4).max(0.01), 1.0)),
        }
    }

    /// The same a little off, so that no two buildings come down alike. The numbers run from -1 to 1.
    fn varied(self, [a, b, c]: [f32; 3]) -> Way {
        match self {
            Way::Tip { lag, hinge, axis, high, sunk, bend } => {
                // About the middle of the edge it goes over, which stays on the ground.
                let axis = Quat::from_rotation_y(b * 0.1) * axis;
                Way::Tip { lag: (lag + a * 0.12).max(0.0), hinge, axis, high: high * (1.0 + c * 0.08), sunk, bend }
            }
            Way::Drop { lag, to, turn, flat } => {
                let to = to + Vec3::new(b, 0.0, c) * 0.25;
                Way::Drop { lag: (lag + a * 0.08).max(0.0), to, turn: turn * (1.0 + b * 0.25), flat }
            }
            Way::Slump { lag, to, flat } => Way::Slump { lag: (lag + a * 0.15).max(0.0), to, flat },
            w => w,
        }
    }
}

/// How long cloth takes to settle.
const SLUMP: f32 = 1.3;
/// So many buildings coming down at once are drawn in full; more of them hide in each other's dust, and
/// make do with their plainer shapes and with less of it, and their pieces cast no shadows once they
/// lie, where nobody misses them: each piece that does is drawn twice. Until then a tower's long shadow
/// would be seen to go.
pub(crate) const CROWD: usize = 3;
/// How much later the upper part of what breaks on the way down lies there.
const LATE: f32 = 0.22;

/// On a chunk until it lies still: its way, what it is laid out about, and how much lower or higher the
/// ground is where it ends.
#[derive(Component)]
pub struct Chunk {
    way: Way,
    hub: Vec3,
    drop: f32,
    /// How far it is all turned, and about what.
    turned: (Quat, Vec3),
}

impl Collapse {
    fn height(&self, age: f32) -> f32 {
        self.tall.0 + (self.tall.1 - self.tall.0) * ease(age / 2.0)
    }

    /// Whether it has yet to give off some of its dust.
    pub fn falls(&self) -> bool {
        !self.puffs.is_empty()
    }
}

impl Chunk {
    fn place(&self, age: f32) -> Transform {
        let mut tf = self.way.pose(self.hub, age);
        let (turned, about) = self.turned;
        tf.translation = about + turned * (tf.translation - about);
        tf.rotation = turned * tf.rotation;
        tf.translation.y += self.drop * ease(age / self.way.lands().unwrap_or(1.0));
        tf
    }
}

/// On the wreck they all hang on: the dust still to come, the next last.
#[derive(Component)]
pub struct Collapse {
    /// Where the building stood. The copies a house of a map's stands in fall one by one, but are one.
    pub at: SimVec2,
    /// Whether its pieces go on casting shadows once they lie still.
    shaded: bool,
    puffs: Vec<Puff>,
    /// How far it was stretched upward, and how far its rubble is: a high house leaves no higher one.
    tall: (f32, f32),
    radius: f32,
}

/// One puff of dust, given off `at` seconds after the kill.
#[derive(Clone, Copy)]
struct Puff {
    at: f32,
    from: Vec3,
    vel: Vec3,
    life: f32,
    size: (f32, f32),
}

/// Puts the chunks of `fall` where a building stood, `root` its place on the ground and `aim` the way
/// its gun was turned, if it has one, and has them come down; only those that were there with these
/// `plans` on (`rubble::Chunk::when`); `of` is where the building stood that this
/// is a copy of, and `dress` makes what draws a chunk. `wreck` keeps the time and takes them away in the
/// end.
pub(crate) fn spawn(
    c: &mut Commands,
    sim: &Sim,
    fall: &crate::sculpt::rubble::Fall,
    (root, aim, plans): (Transform, f32, u8),
    (of, at, radius, shaded): (SimVec2, SimVec2, f32, bool),
    wreck: Wreck,
    dress: impl Fn(&mut ChildSpawnerCommands, usize, Chunk, Transform),
) {
    let mut rng = Rng::at(at, 0xc011);
    let age = wreck.age;
    let ground = |p: Vec3| (sim.ground_y(p.x, p.z) - root.translation.y).clamp(-1.5, 1.5);
    let scale = root.scale.x;
    let chunks: Vec<(usize, Chunk)> = fall
        .chunks
        .iter()
        .enumerate()
        .filter(|(_, c)| c.when & plans != 0)
        .map(|(k, c)| {
            let way = c.way.varied(std::array::from_fn(|_| rng.range(-1.0, 1.0)));
            let turned = c.aims.map_or((Quat::IDENTITY, Vec3::ZERO), |about| (Quat::from_rotation_y(aim), about));
            let lies = root.transform_point(turned.1 + turned.0 * ((c.rest.0 + c.rest.1) / 2.0 - turned.1));
            let drop = if way.lands().is_some() { ground(lies) / scale } else { 0.0 };
            (k, Chunk { way, hub: c.hub, drop, turned })
        })
        .collect();
    let mut puffs = Vec::new();
    let all = chunks
        .iter()
        .map(|c| fall.chunks[c.0].rest)
        .fold(0.0f32, |r, (lo, hi)| r.max(lo.abs().max(hi.abs()).xz().max_element()));
    // What is blown out from under it as it gives way; less of it from a gun or a trap.
    let small = (all / 7.0).clamp(0.4, 1.0);
    for k in 0..9 {
        let out = Quat::from_rotation_y((k as f32 + rng.next()) / 9.0 * std::f32::consts::TAU) * Vec3::Z;
        puffs.push(Puff {
            at: rng.range(0.35, 0.9),
            from: out * all * 0.45 + Vec3::Y * 0.6,
            vel: out * rng.range(5.0, 8.0) * small + Vec3::Y * 0.6,
            life: rng.range(2.0, 3.2),
            size: (1.6 * small, 5.2 * small),
        });
    }
    // Then a cloud wherever something heavy comes down.
    for (k, chunk) in &chunks {
        let Some(at) = chunk.way.lands() else { continue };
        let (lo, hi) = fall.chunks[*k].rest;
        let (mid, half) = ((lo + hi) / 2.0, (hi - lo) / 2.0);
        let wide = (half.x * half.z).sqrt();
        if wide < 0.5 {
            continue;
        }
        for _ in 0..if wide > 1.6 { 2 } else { 1 } {
            let off = Vec3::new(rng.range(-1.0, 1.0) * half.x, 0.3, rng.range(-1.0, 1.0) * half.z);
            let out = (mid + off).with_y(0.0).normalize_or(Vec3::X);
            let size = (wide * 0.7).clamp(0.9, 2.2);
            puffs.push(Puff {
                at: at + rng.range(-0.04, 0.1),
                from: mid.with_y(0.0) + off,
                vel: out * rng.range(1.5, 4.0) + Vec3::Y * rng.range(1.0, 2.4),
                life: rng.range(1.8, 3.4),
                size: (size, size * rng.range(2.4, 3.2)),
            });
        }
    }
    puffs.sort_by(|a, b| b.at.total_cmp(&a.at));
    let mut tf = root;
    wreck.sink(&mut tf);
    let tall = (root.scale.y, root.scale.y.min(root.scale.x.max(1.0)));
    let collapse = Collapse { at: of, shaded, puffs, tall, radius };
    tf.scale.y = collapse.height(age);
    c.spawn((crate::menu::MatchEntity, tf, Visibility::default(), wreck, collapse)).with_children(|c| {
        for (k, chunk) in chunks {
            let tf = chunk.place(age);
            dress(c, k, chunk, tf);
        }
    });
}

/// Moves what is coming down and lets the dust fly. Runs after `view::age_wrecks`, whose clock it goes
/// by.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fall(
    mut commands: Commands,
    sim: Res<Sim>,
    palette: Option<Res<Palette>>,
    level: Option<Res<crate::quality::Level>>,
    far: Res<crate::view::FarView>,
    mut wrecks: Query<(&mut Wreck, &mut Collapse, &mut Transform, Ref<Children>), Without<Chunk>>,
    mut chunks: Query<(&Chunk, &mut Transform)>,
    drawn: Query<&Children, With<Chunk>>,
) {
    let Some(palette) = palette else { return };
    let mut s = Spawner { c: &mut commands, p: &palette };
    // One in so many puffs, larger for it, where the picture is to be cheap or small.
    let every = match level.map_or(crate::quality::Level::High, |l| *l) {
        crate::quality::Level::High if !far.0 => 1,
        crate::quality::Level::Low => 3,
        _ => 2,
    };
    let crowd = wrecks.iter().filter(|w| w.1.falls()).count().div_ceil(CROWD).max(1);
    for (mut wreck, mut collapse, mut root, parts) in &mut wrecks {
        if collapse.tall.0 != collapse.tall.1 {
            root.scale.y = collapse.height(wreck.age);
        }
        for &part in &parts {
            let Ok((chunk, mut tf)) = chunks.get_mut(part) else { continue };
            tf.set_if_neq(chunk.place(wreck.age));
            if wreck.age > chunk.way.still() {
                s.c.entity(part).remove::<Chunk>();
                for &mesh in drawn.get(part).into_iter().flatten().filter(|_| !collapse.shaded) {
                    s.c.entity(mesh).insert(NotShadowCaster);
                }
            }
        }
        let scale = root.scale.x;
        while let Some(p) = collapse.puffs.pop_if(|p| p.at <= wreck.age) {
            let since = wreck.age - p.at;
            if since >= p.life || !collapse.puffs.len().is_multiple_of(every * crowd) {
                continue;
            }
            let from = root.transform_point(p.from);
            let fade = ground_dust(&sim, from.x, from.z);
            // Walls are walls wherever they stand; only over snow is it white.
            let fade = if fade == Fade::Steam { fade } else { Fade::Dust };
            let more = scale * (every as f32).sqrt();
            let puff = Particle {
                age: 0.0,
                life: p.life,
                vel: root.rotation * p.vel,
                drag: 1.7,
                gravity: -0.35,
                size: (Vec3::splat(p.size.0 * more), Vec3::splat(p.size.1 * more)),
                fade,
                spin: 0.4,
                ground: 0.0,
            };
            s.card(from, puff, since);
        }
        // Somebody builds here: the ground is cleared.
        if wreck.age < wreck.life - crate::view::SINK_SECS && built_on(&sim, root.translation, collapse.radius) {
            wreck.age = wreck.life - crate::view::SINK_SECS;
        }
    }
}

/// Whether a building goes up or stands on the rubble of one of radius `r` at `at`; a hole doesn't count.
pub fn built_on(sim: &Sim, at: Vec3, r: f32) -> bool {
    let rules = sim.world.rules;
    sim.world.entities().any(|e| {
        let def = rules.def(e.def);
        def.is_building() && !e.is_hole() && {
            let off = sim.to_world(e.pos).xz().distance(at.xz());
            // A finished one as near as that may be a neighbour from before.
            off < (def.radius.to_f32() + r) * if e.is_complete() { 0.7 } else { 0.95 }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whatever its way, a chunk starts where it stood, never jumps, and ends up lying still.
    #[test]
    fn chunks_come_down_without_a_jump() {
        let (hub, axis) = (Vec3::new(2.0, 0.3, 1.0), Vec3::X);
        let hinge = Vec3::new(2.0, 0.3, 1.5);
        for way in [
            Way::Stay { by: 0.3 },
            Way::Tip { lag: 0.3, hinge, axis, high: 5.0, sunk: 0.4, bend: None },
            Way::Tip { lag: 0.3, hinge, axis, high: 5.0, sunk: 0.4, bend: Some(Vec3::new(2.0, 3.0, 1.5)) },
            Way::Drop { lag: 0.2, to: Vec3::new(1.0, -5.0, 0.0), turn: Vec3::X, flat: 0.6 },
            Way::Slump { lag: 0.1, to: Vec3::X, flat: 0.2 },
            Way::Crush { lag: 0.1, to: 0.4 },
        ] {
            let mut last = way.pose(hub, 0.0);
            assert!(
                last.translation.distance(hub) < 1e-4 && last.rotation.angle_between(Quat::IDENTITY) < 1e-3,
                "{way:?}"
            );
            for k in 1..=300 {
                let now = way.pose(hub, k as f32 / 60.0);
                let (gone, turned) =
                    (now.translation.distance(last.translation), now.rotation.angle_between(last.rotation));
                assert!(gone < 0.35 && turned < 0.15, "{way:?} jumps {gone} and {turned} at frame {k}");
                last = now;
            }
            assert_eq!(way.pose(hub, 5.0), way.pose(hub, 60.0), "{way:?} still moves");
        }
    }
}
