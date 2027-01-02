//! The target on the ground while a power, an ability or a guard is being aimed: a ring as wide as it
//! reaches, laid over the rise and fall of the ground, with a cross in its middle, and for a beam the way
//! it will burn. Red for what does harm, green for what helps its own, white for what looks or
//! guards, gray and still where it can't be used. Only its own player ever sees it.
//!
//! src: Zero Hour's radius cursors (`Power::circle`), which throb once a second.

use bevy::asset::RenderAssetUsages;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use g2_sim::Order;
use g2_sim::defs::{AbilityAim, AbilityKind, Cargo, PowerKind};

use crate::camera::RtsCamera;
use crate::ghost::HeldAt;
use crate::input::{ABILITY, ATTACK_MOVE, GUARD, GUARD_AIR, PowerAim, Selection};
use crate::rehearse::{Rehearse, Stage};
use crate::sim::{Sim, to_sim};

/// Stronger than the interface's own, which the light over the battlefield washes out.
const HARM: Color = Color::srgb(1.0, 0.06, 0.03);
const HELP: Color = Color::srgb(0.08, 1.0, 0.25);
const LOOK: Color = Color::srgb(0.92, 0.97, 1.0);
const REFUSED: Color = Color::srgb(0.35, 0.37, 0.40);

pub struct TargetPlugin;

impl Plugin for TargetPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, draw.after(crate::input::InputSet).after(crate::view::ViewSet))
            .add_systems(Update, gunship.after(crate::input::InputSet).after(crate::view::ViewSet))
            .add_systems(Rehearse, rehearse);
    }
}

/// What is aimed: where, how far it reaches, whether it may go there, and the beam's way.
#[derive(Component, Clone, PartialEq, Debug)]
pub struct Target {
    at: Vec3,
    reach: f32,
    color: Color,
    ok: bool,
    way: Vec<Vec3>,
    /// Only its edge, for one that stays.
    bare: bool,
}

/// One of the two circles of a gunship at work.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub struct Ship(g2_sim::EntityId, bool);

/// Draws it as if it were a quarter nearer than it is.
const OVER_ROOFS: f32 = 3e6;

/// It lies this far over the ground, as a building in hand does: over the paving.
const LIFT: f32 = 1.3;
/// Points round the ring, and rings from its middle to its edge.
const ROUND: usize = 96;
const RINGS: usize = 10;

fn of_power(sim: &Sim, slot: u8, at: Vec3) -> Option<Target> {
    let (world, me) = (&sim.world, sim.local);
    let power = world.power_in(me, slot)?;
    let armed = |d| world.rules.def(d).weapon().is_some();
    let color = match power.kind {
        PowerKind::Ambush { def, .. } if !armed(def) => LOOK,
        PowerKind::Raise { .. }
        | PowerKind::Scramble { .. }
        | PowerKind::Flyby(g2_sim::defs::Flyby { cargo: Cargo::Unit(_) | Cargo::Supplies(_), .. }) => HELP,
        PowerKind::Field(f) if f.hp > 0 || f.allies.iter().any(Option::is_some) => HELP,
        _ => HARM,
    };
    let spot = to_sim(at);
    let way = world.beam_path(me, slot, spot).into_iter().map(|p| sim.to_world(p)).collect();
    // At work a gunship is sent a new aim: what its guns reach from there.
    let reach = match power.kind {
        PowerKind::Gunship(g) if world.redirects(me, slot) => g.reticle,
        _ => power.circle,
    };
    Some(Target { at, reach: reach.to_f32(), color, ok: world.may_aim(me, slot, spot), way, bare: false })
}

/// An ability that is aimed at the ground; one that is done to somebody has no target of its own.
fn of_ability(sim: &Sim, sel: &Selection, slot: u8, at: Vec3) -> Option<Target> {
    let world = &sim.world;
    let mut kinds = sel.0.iter().filter_map(|&id| world.ability(world.entity(id)?, slot));
    let kind = kinds.find(|a| matches!(a.kind.aim(), AbilityAim::At(_) | AbilityAim::Down))?.kind;
    let (reach, color) = match kind {
        AbilityKind::Scan { radius, .. } | AbilityKind::Clear { radius, .. } => (radius.to_f32(), LOOK),
        AbilityKind::Wash { radius } => (radius.to_f32(), HELP),
        AbilityKind::Lay { spread, .. } => (spread.to_f32(), HARM),
        AbilityKind::Salvo { spread, blast, .. } => ((spread + blast.radius).to_f32(), HARM),
        AbilityKind::Taint { weapon, .. } => (weapon.splash.to_f32(), HARM),
        AbilityKind::Drop => (6.0, HELP),
        _ => (6.0, HARM),
    };
    Some(Target { at, reach, color, ok: world.map.contains(to_sim(at)), way: Vec::new(), bare: false })
}

/// Guarding reaches as far as the farthest gun does from there, and the bit they follow beyond.
fn of_guard(sim: &Sim, sel: &Selection, at: Vec3, air: bool) -> Option<Target> {
    let world = &sim.world;
    let guns = crate::input::guards(sim, &sel.0, air);
    let range = guns.iter().filter_map(|&id| world.rules.def(world.entity(id)?.def).weapon()).map(|w| w.range).max();
    let reach = (range? + g2_sim::world::GUARD).to_f32();
    Some(Target { at, reach, color: LOOK, ok: world.map.contains(to_sim(at)), way: Vec::new(), bare: false })
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn draw(
    mut commands: Commands,
    sim: Res<Sim>,
    (aim, sel, held): (Res<PowerAim>, Res<Selection>, Option<Res<HeldAt>>),
    ui: Option<Res<crate::menu::Ui>>,
    time: Res<Time>,
    window: Query<&Window, With<PrimaryWindow>>,
    cam: Query<(&Camera, &GlobalTransform), With<RtsCamera>>,
    panels: crate::hud::Panels,
    (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
    mut drawn: Query<(Entity, &mut Target, &mut Transform, &Mesh3d, &MeshMaterial3d<StandardMaterial>), Without<Ship>>,
) {
    let cursor = || {
        let window = window.single().ok()?;
        if crate::hud::over_hud(&panels, window.cursor_position()?) {
            return None;
        }
        crate::input::cursor_ground(&sim, window, cam.single().ok()?)
    };
    let want = aim.0.filter(|_| crate::menu::playing(ui)).and_then(|aim| {
        let at = held.map(|h| h.0).or_else(cursor)?;
        match aim {
            GUARD | GUARD_AIR => of_guard(&sim, &sel, at, aim == GUARD_AIR),
            // An order like any other, without a reach.
            ATTACK_MOVE => None,
            a if a >= ABILITY => of_ability(&sim, &sel, a - ABILITY, at),
            slot => of_power(&sim, slot, at),
        }
    });
    let Some(want) = want else {
        for (e, ..) in &drawn {
            commands.entity(e).despawn();
        }
        return;
    };
    // Brighter and back, once a second.
    let throb = if want.ok { 0.8 - 0.2 * (time.elapsed_secs() * std::f32::consts::TAU).cos() } else { 0.6 };
    let color = if want.ok { want.color } else { REFUSED };
    if let Ok((_, mut now, mut tf, mesh, material)) = drawn.single_mut() {
        if let Some(mut m) = materials.get_mut(&material.0) {
            m.base_color = color.with_alpha(throb);
        }
        if *now != want {
            tf.translation = want.at;
            if let Some(mut m) = meshes.get_mut(&mesh.0) {
                *m = lay(&sim, &want);
            }
            *now = want;
        }
        return;
    }
    let material = materials.add(paint(color.with_alpha(throb)));
    commands.spawn((
        crate::menu::MatchEntity,
        Mesh3d(meshes.add(lay(&sim, &want))),
        MeshMaterial3d(material),
        Transform::from_translation(want.at),
        NotShadowCaster,
        NotShadowReceiver,
        want,
    ));
}

/// While the player's gunship is at work, where it can be aimed and where it is: both circles lie there until it
/// leaves, as Zero Hour's `AttackAreaDecal` and `TargetingReticleDecal` do.
fn gunship(
    mut commands: Commands,
    sim: Res<Sim>,
    (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
    mut drawn: Query<(Entity, &Ship, &mut Target, &mut Transform, &Mesh3d)>,
) {
    let mut want = Vec::new();
    let (world, me) = (&sim.world, sim.local);
    for e in world.entities().filter(|e| e.owner == Some(me) && world.aims(e).is_some()) {
        let Order::Orbit { at, aim, slot, .. } = e.order else { continue };
        let Some(PowerKind::Gunship(g)) = world.power_in(me, slot).map(|p| p.kind) else { continue };
        let circle = |at, reach: g2_sim::Fx, bare| {
            let (at, reach) = (sim.to_world(at), reach.to_f32());
            (Ship(e.id, bare), Target { at, reach, color: HARM, ok: true, way: Vec::new(), bare })
        };
        want.extend([circle(at, g.area, true), circle(aim, g.reticle, false)]);
    }
    for (entity, ship, mut now, mut tf, mesh) in &mut drawn {
        let Some(k) = want.iter().position(|w| w.0 == *ship) else {
            commands.entity(entity).despawn();
            continue;
        };
        let (_, next) = want.swap_remove(k);
        if *now != next {
            tf.translation = next.at;
            if let Some(mut m) = meshes.get_mut(&mesh.0) {
                *m = lay(&sim, &next);
            }
            *now = next;
        }
    }
    for (ship, t) in want {
        let mut look = paint(t.color.with_alpha(if t.bare { 0.55 } else { 0.9 }));
        if !t.bare {
            // Over the building it is aimed at, whose roof would hide it.
            look.depth_bias = OVER_ROOFS;
        }
        commands.spawn((
            crate::menu::MatchEntity,
            Mesh3d(meshes.add(lay(&sim, &t))),
            MeshMaterial3d(materials.add(look)),
            Transform::from_translation(t.at),
            NotShadowCaster,
            NotShadowReceiver,
            ship,
            t,
        ));
    }
}

fn paint(base_color: Color) -> StandardMaterial {
    StandardMaterial {
        base_color,
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        fog_enabled: false,
        // After the fog of war's sheet, which would hide it where nobody has been: some may be aimed there.
        depth_bias: 1e4,
        ..default()
    }
}

fn rehearse(mut stage: Stage, mut materials: ResMut<Assets<StandardMaterial>>) {
    let mesh = stage.meshes.add(sheet(vec![[0.0; 3]; 3], vec![[1.0; 4]; 3], vec![0, 1, 2]));
    let paint = materials.add(paint(REFUSED));
    stage.show(&mesh, &paint, &materials, false);
}

/// Strips of the target, each point on the ground with how strongly it shows there.
struct Strips<'a> {
    sim: &'a Sim,
    at: Vec3,
    points: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    faces: Vec<u32>,
}

impl Strips<'_> {
    /// A band between two lines of as many points, `alpha` at the one and at the other.
    fn band(&mut self, lines: [&[Vec2]; 2], alpha: [f32; 2], lift: f32) {
        let first = self.points.len() as u32;
        for (line, a) in lines.iter().zip(alpha) {
            for p in *line {
                let y = self.sim.ground_y(self.at.x + p.x, self.at.z + p.y) - self.at.y;
                self.points.push([p.x, y + LIFT + lift, p.y]);
                self.colors.push([1.0, 1.0, 1.0, a]);
            }
        }
        let n = lines[0].len() as u32;
        for k in first..first + n - 1 {
            self.faces.extend([k, k + 1, k + n, k + 1, k + n + 1, k + n]);
        }
    }

    fn ring(&mut self, inner: f32, outer: f32, alpha: [f32; 2], lift: f32) {
        let round = |r: f32| -> Vec<Vec2> {
            (0..=ROUND).map(|k| Vec2::from_angle(k as f32 / ROUND as f32 * std::f32::consts::TAU) * r).collect()
        };
        self.band([&round(inner), &round(outer)], alpha, lift);
    }

    /// A line `wide` across through `points`.
    fn line(&mut self, points: &[Vec2], wide: f32, lift: f32) {
        let aside = |k: usize| {
            let (a, b) = (points[k.saturating_sub(1)], points[(k + 1).min(points.len() - 1)]);
            (b - a).normalize_or_zero().perp() * wide / 2.0
        };
        let side = |s: f32| -> Vec<Vec2> { points.iter().enumerate().map(|(k, p)| *p + aside(k) * s).collect() };
        self.band([&side(-1.0), &side(1.0)], [1.0; 2], lift);
    }
}

fn lay(sim: &Sim, t: &Target) -> Mesh {
    let mut s = Strips { sim, at: t.at, points: Vec::new(), colors: Vec::new(), faces: Vec::new() };
    let r = t.reach;
    let edge = (r * 0.025).clamp(0.45, 0.8);
    // A faint fill that grows toward the edge, and the edge itself.
    let shade = |k: usize| 0.10 + 0.22 * (k as f32 / RINGS as f32).powi(3);
    for k in 0..if t.bare { 0 } else { RINGS } {
        let at = |k: usize| (r - edge) * k as f32 / RINGS as f32;
        s.ring(at(k), at(k + 1), [shade(k), shade(k + 1)], 0.0);
    }
    s.ring(r - edge, r, [1.0; 2], 0.0);
    // Marks across the edge at the four winds, and a cross with an open middle.
    let gap = (r * 0.06).clamp(0.6, 1.6);
    for k in 0..4 {
        let way = Vec2::from_angle(k as f32 * std::f32::consts::FRAC_PI_2);
        let (a, b) = (r * 0.86, r + edge * 3.0);
        s.line(&[way * a, way * (a + b) / 2.0, way * b], edge * 1.4, 0.05);
        if !t.bare {
            s.line(&[way * gap, way * gap * 3.5], edge, 0.05);
        }
    }
    if t.way.len() > 1 {
        let way: Vec<Vec2> = t.way.iter().map(|p| (*p - t.at).xz()).collect();
        s.line(&way, 0.9, 0.1);
        // Its head, where the beam ends.
        let (tip, before) = (way[way.len() - 1], way[way.len() - 2]);
        let on = (tip - before).normalize_or_zero();
        for turn in [2.5, -2.5] {
            s.line(&[tip + Vec2::from_angle(turn).rotate(on) * 3.5, tip], 0.9, 0.1);
        }
    }
    sheet(s.points, s.colors, s.faces)
}

fn sheet(points: Vec<[f32; 3]>, colors: Vec<[f32; 4]>, faces: Vec<u32>) -> Mesh {
    let up = vec![[0.0, 1.0, 0.0]; points.len()];
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, up)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(faces))
}

#[cfg(test)]
mod tests {
    use super::*;
    use g2_sim::Faction;

    fn app(faction: Faction) -> (App, Vec3) {
        let mut sim = Sim::new(g2_rules::crater_ridge(), None, 1, Sim::players([faction, Faction::Gla], false));
        sim.world.step();
        let home = sim.world.entities().find(|e| e.owner == Some(sim.local)).unwrap().pos;
        let home = sim.to_world(home);
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .insert_resource(sim)
            .init_resource::<PowerAim>()
            .init_resource::<Selection>()
            .insert_resource(HeldAt(home))
            .add_systems(Update, draw);
        (app, home)
    }

    fn shown(app: &mut App) -> Option<Target> {
        app.update();
        app.world_mut().query::<&Target>().iter(app.world()).next().cloned()
    }

    /// Whoever guards is shown how far from there; put away, nothing stays on the ground.
    #[test]
    fn a_target_comes_with_the_aim_and_goes_with_it() {
        let (mut app, home) = app(Faction::Gla);
        assert_eq!(shown(&mut app), None);
        let (sim, squads) = crate::select::tests::sim_with_units();
        app.insert_resource(sim).insert_resource(Selection(squads));
        app.insert_resource(PowerAim(Some(GUARD)));
        let t = shown(&mut app).expect("a target");
        assert!(t.ok && t.at == home && t.color == LOOK && t.reach > 40.0, "{t:?}");
        let away = home + Vec3::X * 20.0;
        app.insert_resource(HeldAt(away));
        assert_eq!(shown(&mut app).unwrap().at, away, "it follows the pointer");
        app.insert_resource(HeldAt(Vec3::splat(-50.0)));
        assert!(!shown(&mut app).unwrap().ok, "off the map");
        app.insert_resource(PowerAim(None));
        assert_eq!(shown(&mut app), None);
    }

    /// While a gunship is there both its circles lie on the ground, the small one where it is aimed, and the aim in hand
    /// is as wide as that; they go with it, and nobody else sees them.
    #[test]
    fn a_gunship_shows_its_circles() {
        let (mut app, _) = app(Faction::Eu);
        app.add_systems(Update, gunship);
        let (sim, ship, spot) = crate::select::tests::sim_with_gunship();
        let (middle, me) = (sim.to_world(spot), sim.local);
        let Order::Orbit { slot, .. } = sim.world.entity(ship).unwrap().order else { panic!() };
        app.insert_resource(sim);
        let circles = |app: &mut App| {
            app.update();
            let w = app.world_mut();
            let mut all: Vec<_> = w.query::<(&Ship, &Target)>().iter(w).map(|(_, t)| (t.reach, t.bare, t.at)).collect();
            all.sort_by(|a, b| a.0.total_cmp(&b.0));
            all
        };
        assert_eq!(circles(&mut app), [(6.25, false, middle), (50.0, true, middle)]);
        let mut sim = app.world_mut().resource_mut::<Sim>();
        let to = spot + g2_sim::Vec2::from_int(20, 5);
        sim.world.submit(me, g2_sim::CommandKind::Power { slot, at: to });
        (0..=g2_sim::world::INPUT_DELAY).for_each(|_| sim.world.step());
        let to = sim.to_world(to);
        assert_eq!(circles(&mut app), [(6.25, false, to), (50.0, true, middle)]);
        assert_eq!(of_power(app.world().resource::<Sim>(), slot, to).unwrap().reach, 6.25);
        app.world_mut().resource_mut::<Sim>().local = g2_sim::PlayerId(1 - me.0);
        assert!(circles(&mut app).is_empty(), "the enemy learns nothing by it");
        let mut sim = app.world_mut().resource_mut::<Sim>();
        sim.local = me;
        while sim.world.entity(ship).is_some_and(|e| sim.world.aims(e).is_some()) {
            sim.world.step();
        }
        assert!(circles(&mut app).is_empty());
    }

    /// Every power has a circle of a sensible size, and those that strike are red.
    #[test]
    fn every_power_has_its_circle() {
        let rules = g2_rules::rules();
        for f in Faction::ALL {
            for p in rules.support_powers(f, None) {
                let r = p.circle.to_f32();
                assert!((7.0..=63.0).contains(&r), "{}: {r}", p.name);
            }
        }
    }

    /// The ring is as wide as said, lies on the ground, and the beam's way is drawn with it.
    #[test]
    fn it_lies_on_the_ground() {
        let (app, home) = app(Faction::Eu);
        let sim = app.world().resource::<Sim>();
        let way = (-5..=5).map(|k| home + Vec3::X * k as f32 * 5.0).collect();
        let t = Target { at: home, reach: 20.0, color: HARM, ok: true, way, bare: false };
        let mesh = lay(sim, &t);
        let points = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
        let far = points.iter().map(|p| Vec2::new(p[0], p[2]).length()).fold(0.0, f32::max);
        assert!((25.0..27.0).contains(&far), "to the end of the way: {far}");
        for p in points {
            let over = home.y + p[1] - sim.ground_y(home.x + p[0], home.z + p[2]);
            assert!((LIFT - 0.01..LIFT + 0.2).contains(&over), "{over}");
        }
    }
}
