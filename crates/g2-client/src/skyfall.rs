//! What generals' powers bring down from the sky and the simulation keeps (`World::drops`,
//! `World::blasts`): soldiers and tanks on parachutes, bombs falling, mines on their way; and the
//! lights on charges stuck to something, and the ring round a spot looked at from above. The orbital
//! cannon's beam is in `fx/shapes.rs`. Each is drawn from the simulation's own state every
//! frame, so nothing here can drift from it.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use g2_sim::defs::Cargo;
use g2_sim::{Fx, TICKS_PER_SECOND, Vec2 as SimVec2};

use crate::menu::MatchEntity;
use crate::rehearse::{Rehearse, Stage};
use crate::sim::Sim;
use crate::view::SUPPORT_HEIGHT;

pub struct SkyfallPlugin;

impl Plugin for SkyfallPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .add_systems(Update, (falling, doomed, charges, scans).after(crate::menu::MenuSet))
            .add_systems(Rehearse, rehearse);
    }
}

#[derive(Resource)]
struct Kit {
    canopy: Handle<Mesh>,
    cylinder: Handle<Mesh>,
    bomb: Handle<Mesh>,
    cloth: [Handle<StandardMaterial>; 3],
    dark: Handle<StandardMaterial>,
    glow: Handle<StandardMaterial>,
    bulb: Handle<Mesh>,
    red: Handle<StandardMaterial>,
    goods: Handle<Mesh>,
    ring: Handle<Mesh>,
}

fn setup(
    mut commands: Commands,
    meshes: Option<ResMut<Assets<Mesh>>>,
    materials: Option<ResMut<Assets<StandardMaterial>>>,
) {
    let (Some(mut meshes), Some(mut materials)) = (meshes, materials) else { return };
    let cloth = [(0.42, 0.45, 0.36), (0.45, 0.2, 0.17), (0.55, 0.45, 0.28)].map(|(r, g, b)| {
        materials.add(StandardMaterial {
            base_color: Color::srgb(r, g, b),
            perceptual_roughness: 0.95,
            double_sided: true,
            cull_mode: None,
            ..default()
        })
    });
    let mut light = |c: Color, alpha: f32| {
        materials.add(StandardMaterial {
            base_color: c.with_alpha(alpha),
            unlit: true,
            alpha_mode: AlphaMode::Add,
            cull_mode: None,
            ..default()
        })
    };
    let glow = light(Color::srgb(0.35, 0.8, 1.6), 0.32);
    let red = light(Color::srgb(3.0, 0.25, 0.12), 0.85);
    commands.insert_resource(Kit {
        canopy: meshes.add(canopy()),
        cylinder: meshes.add(Cylinder::new(1.0, 1.0)),
        bomb: meshes.add(Capsule3d::new(0.32, 1.3)),
        cloth,
        dark: materials.add(StandardMaterial {
            base_color: Color::srgb(0.13, 0.14, 0.13),
            perceptual_roughness: 0.6,
            ..default()
        }),
        glow,
        bulb: meshes.add(Sphere::new(0.45)),
        red,
        goods: meshes.add(Cuboid::new(1.5, 1.1, 1.5)),
        ring: meshes.add(Torus::new(0.985, 1.0)),
    });
}

fn rehearse(mut stage: Stage, kit: Option<Res<Kit>>, all: Res<Assets<StandardMaterial>>) {
    let Some(kit) = kit else { return };
    kit.cloth.iter().for_each(|m| stage.show(&kit.canopy, m, &all, true));
    stage.show(&kit.cylinder, &kit.dark, &all, true);
    [&kit.glow, &kit.red].iter().for_each(|m| stage.show(&kit.cylinder, m, &all, false));
}

/// A parachute's canopy of radius 1: twelve gores, each bulging between its cords, the top open.
fn canopy() -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    const GORES: usize = 12;
    const STEPS: usize = 5;
    let mut pos: Vec<[f32; 3]> = Vec::new();
    let mut index: Vec<u32> = Vec::new();
    let around = GORES * 2;
    for ring in 0..=STEPS {
        let a = 0.12 + (1.45 - 0.12) * ring as f32 / STEPS as f32;
        for k in 0..around {
            let bulge = if k % 2 == 0 { 0.93 } else { 1.0 };
            let t = k as f32 / around as f32 * std::f32::consts::TAU;
            let r = a.sin() * bulge;
            pos.push([t.sin() * r, a.cos() * 0.62, t.cos() * r]);
        }
    }
    for ring in 0..STEPS {
        for k in 0..around {
            let n = |r: usize, k: usize| (r * around + k % around) as u32;
            let (a, b, c, d) = (n(ring, k), n(ring, k + 1), n(ring + 1, k), n(ring + 1, k + 1));
            index.extend([a, c, b, b, c, d]);
        }
    }
    let uv = vec![[0.0, 0.0]; pos.len()];
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(index))
        .with_computed_smooth_normals()
}

/// Something falling, by where and when it lands: the simulation has no other name for it.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
struct Falling {
    at: SimVec2,
    /// A bomb's: when it was let go and where (`PendingBlast::falls`).
    from: Option<(u32, SimVec2)>,
    lands: u32,
    chute: bool,
    /// Crates, not a man, under the parachute.
    goods: bool,
    /// The unit under it, and whose.
    unit: Option<(g2_sim::DefId, g2_sim::PlayerId)>,
}

/// How long a thing is seen falling.
fn fall(chute: bool) -> f32 {
    if chute { 4.0 } else { 0.9 }
}

impl Falling {
    /// How long it is seen falling.
    fn falls(&self) -> f32 {
        let all = |(since, _)| (self.lands.saturating_sub(since)) as f32 / TICKS_PER_SECOND as f32;
        self.from.map_or(fall(self.chute), all).max(0.1)
    }
}

/// How high above the ground something `left` seconds from landing is.
fn height(chute: bool, left: f32, whole: f32) -> f32 {
    let part = (left / whole).clamp(0.0, 1.0);
    // A parachute sinks evenly; a bomb starts level with its plane and gathers speed.
    SUPPORT_HEIGHT * if chute { part } else { 1.0 - (1.0 - part).powi(2) }
}

/// What is in the air now and near enough to landing to be seen.
fn in_the_air(sim: &Sim) -> Vec<Falling> {
    let w = &sim.world;
    let vision = w.vision(sim.local);
    let near = |f: &Falling| {
        let left = f.lands.saturating_sub(w.tick()) as f32 / TICKS_PER_SECOND as f32;
        left > 0.0 && left <= f.falls() && (!sim.fog || vision.is_visible(f.at))
    };
    let drops = w.drops().iter().filter_map(|d| match d.cargo {
        // A tunnel comes from below.
        Cargo::Unit(def) if w.rules.def(def).is_building() => None,
        cargo => {
            let goods = matches!(cargo, Cargo::Supplies(_));
            let unit = match cargo {
                Cargo::Unit(def) => Some((w.rules.own(w.player(d.owner).general, def), d.owner)),
                _ => None,
            };
            let chute = goods || matches!(cargo, Cargo::Unit(_));
            Some(Falling { at: d.at, from: None, lands: d.lands, chute, goods, unit })
        }
    });
    // A blast with a flight of its own is drawn as the shell it is (`Event::Fired`).
    // What shakes the ground over a tunnel comes from below.
    let power = |s| matches!(s, g2_sim::world::ShellSource::Power { .. });
    let bombs = w.blasts().iter().filter(|b| b.launch.is_none() && power(b.source));
    let bombs = bombs.filter(|b| b.shooter == g2_sim::world::POWER_SOURCE);
    let bombs =
        bombs.map(|b| Falling { at: b.at, from: b.falls, lands: b.lands, chute: false, goods: false, unit: None });
    drops.chain(bombs).filter(near).collect()
}

/// Seconds since the last step of the simulation, for what moves between two.
fn since(sim: &Sim, fixed: &Time<Fixed>) -> f32 {
    if sim.speed == 0 { 0.0 } else { fixed.overstep_fraction() / TICKS_PER_SECOND as f32 }
}

fn falling(
    mut commands: Commands,
    sim: Res<Sim>,
    kit: Option<Res<Kit>>,
    assets: Option<Res<crate::view::Assets3d>>,
    fixed: Res<Time<Fixed>>,
    mut drawn: Query<(Entity, &Falling, &mut Transform)>,
) {
    let Some(kit) = kit else { return };
    let mut now = in_the_air(&sim);
    let place = |f: &Falling| {
        let left = f.lands.saturating_sub(sim.world.tick()) as f32 / TICKS_PER_SECOND as f32 - since(&sim, &fixed);
        let sway = if f.chute { (left * 2.1 + f.at.x.to_f32()).sin() * 0.12 } else { 0.0 };
        let (to, up) = (sim.to_world(f.at), height(f.chute, left, f.falls()));
        let Some((_, from)) = f.from else {
            return Transform::from_translation(to + Vec3::Y * up).with_rotation(Quat::from_rotation_z(sway));
        };
        // It keeps the way of the plane it fell from, less and less of it, and noses down.
        let (from, gone) = (crate::sim::to_world(from), 1.0 - (left / f.falls()).clamp(0.0, 1.0));
        let along = crate::sim::to_world(f.at) - from;
        let nose = Quat::from_rotation_y(along.x.atan2(along.z)) * Quat::from_rotation_x(gone * 1.2);
        Transform::from_translation(to - along * (1.0 - gone).powf(1.3) + Vec3::Y * up).with_rotation(nose)
    };
    for (e, f, mut tf) in &mut drawn {
        match now.iter().position(|n| n == f) {
            Some(k) => {
                now.swap_remove(k);
                *tf = place(f);
            }
            None => commands.entity(e).despawn(),
        }
    }
    for f in now {
        let cloth = &kit.cloth[(f.at.x.floor_int().unsigned_abs() % 3) as usize];
        commands.spawn((MatchEntity, f, place(&f), Visibility::default())).with_children(|c| {
            if !f.chute {
                c.spawn((Mesh3d(kit.bomb.clone()), MeshMaterial3d(kit.dark.clone())));
                return;
            }
            // A vehicle hangs from the middle of its roof on one three times as wide.
            let man = |u: g2_sim::DefId| sim.world.rules.def(u).armour == g2_sim::Armour::Infantry;
            let (wide, hook) = if f.unit.is_some_and(|(u, _)| !man(u)) { (3.0, 2.4) } else { (1.0, 1.5) };
            let over = hook + 2.1 * wide;
            c.spawn((
                Mesh3d(kit.canopy.clone()),
                MeshMaterial3d(cloth.clone()),
                Transform::from_xyz(0.0, over, 0.0).with_scale(Vec3::splat(2.0 * wide)),
            ));
            for k in 0..4 {
                let a = (k as f32 + 0.5) * std::f32::consts::FRAC_PI_2;
                let (rim, man) = (Vec3::new(a.sin() * wide * 1.85, over + 0.1, a.cos() * wide * 1.85), Vec3::Y * hook);
                c.spawn((
                    Mesh3d(kit.cylinder.clone()),
                    MeshMaterial3d(kit.dark.clone()),
                    NotShadowCaster,
                    Transform::from_translation((rim + man) / 2.0)
                        .with_rotation(Quat::from_rotation_arc(Vec3::Y, (rim - man).normalize()))
                        .with_scale(Vec3::new(0.025, rim.distance(man), 0.025)),
                ));
            }
            if let Some((unit, owner)) = f.unit {
                let Some(assets) = &assets else { return };
                let (def, side) = (sim.world.rules.def(unit), sim.world.player(owner).faction);
                if man(unit) {
                    let mut parts = crate::models::parts_for(def);
                    parts.retain(|p| crate::procanim::hanging(p).is_some());
                    let team = sim.teams[owner.0 as usize];
                    let drawn = crate::view::still_parts(assets, &parts, Some(side), team, false);
                    for ((mesh, paint, _), p) in drawn.into_iter().zip(&parts) {
                        c.spawn((mesh, paint, crate::procanim::hanging(p).unwrap()));
                    }
                    return;
                }
                for part in crate::view::still_model(assets, def, Some(side), sim.teams[owner.0 as usize]) {
                    c.spawn(part);
                }
                return;
            }
            if f.goods {
                let at = Transform::from_xyz(0.0, 0.75, 0.0).with_rotation(Quat::from_rotation_y(0.4));
                c.spawn((Mesh3d(kit.goods.clone()), MeshMaterial3d(kit.cloth[2].clone()), at));
                for wide in [Vec3::new(1.03, 1.03, 0.12), Vec3::new(0.12, 1.03, 1.03)] {
                    let strap = at.with_scale(wide);
                    c.spawn((Mesh3d(kit.goods.clone()), MeshMaterial3d(kit.dark.clone()), strap));
                }
            }
        });
    }
}

/// The light on a charge, by what it is stuck to.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
struct Bulb(g2_sim::EntityId);

/// A trap in its last second, which is no longer one of the match's things.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
struct Doomed(g2_sim::EntityId);

/// Keeps a trap that is about to go off where it stood.
fn doomed(
    mut commands: Commands,
    sim: Res<Sim>,
    assets: Option<Res<crate::view::Assets3d>>,
    drawn: Query<(Entity, &Doomed)>,
) {
    let Some(assets) = assets else { return };
    let w = &sim.world;
    let now: Vec<_> = w
        .blasts()
        .iter()
        .filter_map(|b| match b.source {
            g2_sim::world::ShellSource::Blast { def } if w.rules.def(def).blast_delay > 0 => Some((def, b)),
            _ => None,
        })
        .filter(|(_, b)| b.on.is_none() && (!sim.fog || w.vision(sim.local).is_visible(b.at)))
        .collect();
    for (e, d) in &drawn {
        if !now.iter().any(|(_, b)| b.shooter == d.0) {
            commands.entity(e).despawn();
        }
    }
    for (def, b) in now {
        if drawn.iter().any(|(_, d)| d.0 == b.shooter) {
            continue;
        }
        let side = w.player(b.owner).faction;
        let at = Transform::from_translation(sim.to_world(b.at));
        commands.spawn((MatchEntity, Doomed(b.shooter), at, Visibility::default())).with_children(|c| {
            for part in crate::view::still_model(&assets, w.rules.def(def), Some(side), sim.teams[b.owner.0 as usize]) {
                c.spawn(part);
            }
        });
    }
}

/// Whether a charge's light is lit `t` seconds into the match, `left` seconds before it goes off
/// (`None`: when it is told to): once a second, and ever faster over the last five.
fn lit(t: f32, left: Option<f32>) -> bool {
    let rate = left.map_or(1.0, |l| 1.0 + (5.0 - l.clamp(0.0, 5.0)));
    (t * rate).fract() < 0.45
}

/// A red light blinks over whatever carries a charge the player can see, and where a trap is about to go off.
fn charges(
    mut commands: Commands,
    sim: Res<Sim>,
    kit: Option<Res<Kit>>,
    fixed: Res<Time<Fixed>>,
    mut drawn: Query<(Entity, &Bulb, &mut Transform, &mut Visibility)>,
) {
    let Some(kit) = kit else { return };
    let w = &sim.world;
    let t = w.tick() as f32 / TICKS_PER_SECOND as f32 + since(&sim, &fixed);
    let seen = |id| w.entity(id).filter(|e| sim.sees(e));
    let on: Vec<(g2_sim::EntityId, Vec3, u32)> = w
        .blasts()
        .iter()
        .filter_map(|b| match b.source {
            _ if b.on.is_some() => b.on.and_then(seen).map(|e| (e.id, crate::view::overlay_anchor(&sim, e), b.lands)),
            // A trap that is gone but has yet to go off.
            g2_sim::world::ShellSource::Blast { def }
                if w.rules.def(def).blast_delay > 0 && (!sim.fog || w.vision(sim.local).is_visible(b.at)) =>
            {
                Some((b.shooter, sim.to_world(b.at) + Vec3::Y * 2.4, b.lands))
            }
            _ => None,
        })
        .collect();
    for (entity, bulb, mut tf, mut vis) in &mut drawn {
        let first = on.iter().filter(|c| c.0 == bulb.0).min_by_key(|c| c.2);
        let Some(&(_, at, lands)) = first else {
            commands.entity(entity).despawn();
            continue;
        };
        tf.translation = at;
        let left = (lands != u32::MAX).then(|| lands.saturating_sub(w.tick()) as f32 / TICKS_PER_SECOND as f32);
        vis.set_if_neq(if lit(t, left) { Visibility::Inherited } else { Visibility::Hidden });
    }
    let mut new: Vec<Bulb> = Vec::new();
    for &(what, at, _) in &on {
        let bulb = Bulb(what);
        if new.contains(&bulb) || drawn.iter().any(|(_, b, ..)| *b == bulb) {
            continue;
        }
        new.push(bulb);
        commands.spawn((
            MatchEntity,
            bulb,
            Mesh3d(kit.bulb.clone()),
            MeshMaterial3d(kit.red.clone()),
            NotShadowCaster,
            Transform::from_translation(at),
        ));
    }
}

/// The ring round a spot being looked at from above, by where and until when.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
struct Scan(SimVec2, u32);

/// What the player's side scans is ringed on the ground, a second ring sweeping out across it.
fn scans(
    mut commands: Commands,
    sim: Res<Sim>,
    kit: Option<Res<Kit>>,
    fixed: Res<Time<Fixed>>,
    mut drawn: Query<(Entity, &Scan, &mut Transform, Has<Sweep>)>,
) {
    let Some(kit) = kit else { return };
    let w = &sim.world;
    let t = w.tick() as f32 / TICKS_PER_SECOND as f32 + since(&sim, &fixed);
    let ours = |p: g2_sim::PlayerId| p == sim.local || w.allied(p, sim.local);
    // A bugged building is ringed as well, close by.
    let bugs = w.bugs().iter().filter_map(|b| {
        let e = w.entity(b.on)?;
        let radius = w.rules.def(e.def).radius + Fx::from_int(2);
        Some(g2_sim::outfit::Ping { owner: b.owner, at: e.pos, radius, until: b.until })
    });
    let on: Vec<_> = w.pings().iter().copied().chain(bugs).filter(|p| ours(p.owner)).collect();
    let place = |p: &g2_sim::outfit::Ping, sweep: bool| {
        let part = if sweep { (t * 0.6).fract() } else { 1.0 };
        let r = p.radius.to_f32() * part.max(0.02);
        Transform::from_translation(sim.to_world(p.at) + Vec3::Y * 1.2).with_scale(Vec3::new(r, 12.0, r))
    };
    for (e, s, mut tf, sweep) in &mut drawn {
        match on.iter().find(|p| Scan(p.at, p.until) == *s) {
            Some(p) => *tf = place(p, sweep),
            None => commands.entity(e).despawn(),
        }
    }
    for p in &on {
        let s = Scan(p.at, p.until);
        if drawn.iter().any(|(_, d, ..)| *d == s) {
            continue;
        }
        for sweep in [false, true] {
            let look = (Mesh3d(kit.ring.clone()), MeshMaterial3d(kit.glow.clone()), NotShadowCaster);
            let mut ring = commands.spawn((MatchEntity, s, look, place(p, sweep)));
            if sweep {
                ring.insert(Sweep);
            }
        }
    }
}

/// The ring that runs from the middle to the edge of a scan.
#[derive(Component)]
struct Sweep;

#[cfg(test)]
mod tests {
    use super::*;

    /// A charge blinks slowly while it waits and faster as its time comes.
    #[test]
    fn a_charge_blinks_faster_toward_the_end() {
        let blinks = |left: Option<f32>| {
            let on: Vec<bool> = (0..1000).map(|k| lit(k as f32 / 100.0, left)).collect();
            on.windows(2).filter(|w| !w[0] && w[1]).count()
        };
        assert_eq!(blinks(None), blinks(Some(8.0)));
        assert!(blinks(Some(0.5)) > 3 * blinks(Some(8.0)));
    }

    /// What falls leaves its plane's height and is on the ground when it lands.
    #[test]
    fn it_falls_from_the_plane_to_the_ground() {
        for chute in [false, true] {
            assert_eq!(height(chute, fall(chute), fall(chute)), SUPPORT_HEIGHT);
            assert_eq!(height(chute, 0.0, fall(chute)), 0.0);
            let mut last = f32::MAX;
            for k in (0..=20).rev() {
                let h = height(chute, fall(chute) * k as f32 / 20.0, fall(chute));
                assert!(h < last, "falls");
                last = h;
            }
        }
    }

    /// A canopy is a skin over real numbers, wide at the rim.
    #[test]
    fn a_canopy_is_whole() {
        let m = canopy();
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) = m.attribute(Mesh::ATTRIBUTE_POSITION) else {
            panic!("no positions")
        };
        assert!(p.iter().flatten().all(|v| v.is_finite()));
        assert!(p.iter().any(|v| v[0].hypot(v[2]) > 0.98));
        assert!(m.indices().unwrap().iter().all(|i| i < p.len()));
    }
}
