//! What a match may only draw later is drawn once behind its loading page (`curtain.rs`). A graphics
//! card draws nothing before the shaders for it are compiled, and in a browser the whole game waits
//! for that: the first explosion of a match used to hold it up for a quarter of a second.
//!
//! What has to be compiled depends on the material's kind and settings, on what the mesh knows of each
//! of its points and on whether it throws a shadow (`Look`), not on colours or shapes. Everything that
//! stands on the battlefield as the match begins is found without help. Whoever makes a material that
//! first shows up later shows it to the `Stage` in a system of the schedule `Rehearse`, and brings a
//! material type of its own into the game by `material`. A test plays a battle and looks for what was
//! forgotten.
//!
//! The samples have no size, so they cover no pixel, and are gone before the page is. They are
//! meshes and nothing else: they make no sound, leave no mark, and the rules never hear of them.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bevy::camera::CameraUpdateSystems;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::ecs::schedule::ScheduleLabel;
use bevy::ecs::system::SystemParam;
use bevy::light::NotShadowCaster;
use bevy::pbr::MaterialPlugin;
use bevy::prelude::*;
use bevy::render::render_resource::PipelineCache;
use bevy::render::{Render, RenderApp, RenderSystems};

use crate::menu::{MatchEntity, Screen, Ui};

/// Run once a match, when its battlefield is there: its systems show what may join it.
#[derive(ScheduleLabel, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Rehearse;

/// The samples stay until so many frames in a row had nothing left to compile: the last of them are
/// drawn with everything.
const FRAMES: u32 = 4;
/// But no longer than this.
const LIMIT: Duration = Duration::from_secs(5);

pub fn plugin(app: &mut App) {
    app.init_resource::<Rehearsal>()
        .init_resource::<Compiling>()
        .add_systems(Rehearse, scan::<StandardMaterial>)
        .add_systems(PostUpdate, begin.run_if(crate::menu::scene_start).before(TransformSystems::Propagate))
        .add_systems(Update, lines.run_if(resource_exists::<GizmoConfigStore>))
        .add_systems(Last, end)
        .add_systems(PostUpdate, hold.before(CameraUpdateSystems));
    let compiling = app.world().resource::<Compiling>().clone();
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.insert_resource(compiling).add_systems(Render, count.in_set(RenderSystems::Cleanup));
    }
}

/// Brings material type `M` into the game, and what wears it into every rehearsal.
pub fn material<M: Material>(app: &mut App)
where
    M::Data: PartialEq + Eq + Hash + Clone,
{
    app.add_plugins(MaterialPlugin::<M>::default()).add_systems(Rehearse, scan::<M>);
    #[cfg(test)]
    app.add_systems(tests::Watch, scan::<M>);
}

/// All that tells one set of shaders from another.
#[derive(Clone, PartialEq, Debug)]
struct Look {
    kind: &'static str,
    settings: u64,
    alpha: AlphaMode,
    shadow: bool,
    /// What the mesh knows of a point. `None` once only the renderer has the mesh, as with the
    /// sculpted models, which are all alike.
    mesh: Option<Vec<&'static str>>,
}

impl Look {
    /// Whether nothing is left to compile for `other` after this one: shadows are drawn besides.
    fn covers(&self, other: &Look) -> bool {
        self.shadow >= other.shadow && *self == Look { shadow: self.shadow, ..other.clone() }
    }
}

/// What this match's rehearsal has shown, and since when it runs, if it still does.
#[derive(Resource, Default)]
pub struct Rehearsal {
    looks: Vec<Look>,
    since: Option<Duration>,
    ready: u32,
}

impl Rehearsal {
    pub fn runs(&self) -> bool {
        self.since.is_some()
    }
}

/// How many shaders the renderer waits for.
#[derive(Resource, Clone, Default)]
pub struct Compiling(Arc<AtomicUsize>);

impl Compiling {
    pub fn none(&self) -> bool {
        self.0.load(Ordering::Relaxed) == 0
    }
}

fn count(cache: Res<PipelineCache>, compiling: Res<Compiling>) {
    compiling.0.store(cache.waiting_pipelines().count(), Ordering::Relaxed);
}

#[derive(Component)]
struct Sample;

/// Where samples are shown.
#[derive(SystemParam)]
pub struct Stage<'w, 's> {
    commands: Commands<'w, 's>,
    rehearsal: ResMut<'w, Rehearsal>,
    pub meshes: ResMut<'w, Assets<Mesh>>,
}

impl Stage<'_, '_> {
    /// Has `mesh` drawn in `worn`, one of `all`, and with `shadow` its shadow too, unless something
    /// drawn the same way was shown already. It is scaled to nothing; for a shader that places its
    /// points by itself, show a mesh whose corners are all one point.
    pub fn show<M: Material>(&mut self, mesh: &Handle<Mesh>, worn: &Handle<M>, all: &Assets<M>, shadow: bool)
    where
        M::Data: Hash,
    {
        let (Some(points), Some(material)) = (self.meshes.get(mesh), all.get(worn)) else { return };
        let mut settings = DefaultHasher::new();
        material.bind_group_data().hash(&mut settings);
        let look = Look {
            kind: std::any::type_name::<M>(),
            settings: settings.finish(),
            alpha: material.alpha_mode(),
            shadow,
            mesh: points.try_attributes().ok().map(|all| all.map(|(a, _)| a.name).collect()),
        };
        if self.rehearsal.looks.iter().any(|l| l.covers(&look)) {
            return;
        }
        self.rehearsal.looks.push(look);
        let mut sample = self.commands.spawn((
            Sample,
            MatchEntity,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(worn.clone()),
            Transform::from_scale(Vec3::ZERO),
            NoFrustumCulling,
        ));
        if !shadow {
            sample.insert(NotShadowCaster);
        }
    }
}

/// Shows what is on the battlefield already, much of it out of view: its water, say.
#[allow(clippy::type_complexity)]
fn scan<M: Material>(
    mut stage: Stage,
    all: Res<Assets<M>>,
    there: Query<(&Mesh3d, &MeshMaterial3d<M>, Has<NotShadowCaster>), Without<Sample>>,
) where
    M::Data: Hash,
{
    for (mesh, worn, unshaded) in &there {
        stage.show(&mesh.0, &worn.0, &all, !unshaded);
    }
}

/// Every match is rehearsed, those that start without a loading page (online, a saved game) as well;
/// the battlefield behind the main menu is not.
fn begin(world: &mut World) {
    let starts = matches!(world.resource::<Ui>().screen, Screen::Starting | Screen::Match);
    let now = world.resource::<Time<Real>>().elapsed();
    *world.resource_mut::<Rehearsal>() = Rehearsal { since: starts.then_some(now), ..default() };
    if starts {
        world.run_schedule(Rehearse);
    }
}

/// The cameras wait out the game's very first frame: the sky (`sky.rs`) is on the graphics card only
/// after it, and all they saw would be compiled once without a sky and right away again with one.
fn hold(mut cameras: Query<&mut Camera, With<Camera3d>>, mut frame: Local<u32>) {
    if *frame < 2 {
        cameras.iter_mut().for_each(|mut c| c.is_active = *frame > 0);
        *frame += 1;
    }
}

/// The lines round what is selected, in the two ways they are drawn, clear and without length.
fn lines(mut gizmos: Gizmos, rehearsal: Res<Rehearsal>) {
    if rehearsal.runs() {
        gizmos.line(Vec3::ZERO, Vec3::ZERO, Color::NONE);
        gizmos.linestrip([Vec3::ZERO; 3], Color::NONE);
    }
}

fn end(
    mut commands: Commands,
    mut rehearsal: ResMut<Rehearsal>,
    compiling: Res<Compiling>,
    time: Res<Time<Real>>,
    samples: Query<Entity, With<Sample>>,
) {
    let Some(since) = rehearsal.since else { return };
    rehearsal.ready = if compiling.none() { rehearsal.ready + 1 } else { 0 };
    if rehearsal.ready > FRAMES || time.elapsed() - since > LIMIT {
        samples.iter().for_each(|e| commands.entity(e).despawn());
        rehearsal.since = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::render::render_resource::AsBindGroup;
    use bevy::time::TimeUpdateStrategy;
    use g2_rules::rules;
    use g2_sim::mission::{Campaign, Difficulty, Force, Goal, Mission, MissionId, Objective, Side};
    use g2_sim::{AiLevel, Faction, PlayerSetup, Rules, World as Game};

    use crate::sim::Sim;

    /// Shows what is worn now, and nothing by way of rehearsal.
    #[derive(ScheduleLabel, Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub struct Watch;

    /// The game as it is in a window, with no picture made, `sim` just begun.
    fn app(sim: Sim) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), bevy::gizmos::GizmoPlugin))
            .init_asset::<Mesh>()
            .init_asset::<Image>()
            .init_asset::<StandardMaterial>()
            .init_asset::<bevy::mesh::skinning::SkinnedMeshInverseBindposes>()
            .insert_resource(sim)
            .insert_resource(Ui { screen: Screen::Match, ..default() })
            .init_resource::<crate::input::Placement>()
            .init_resource::<crate::input::PowerAim>()
            .init_resource::<crate::input::Selection>()
            .init_resource::<crate::feedback::Marks>()
            .add_plugins((
                crate::sim::SimPlugin,
                crate::terrain::TerrainPlugin,
                crate::view::ViewPlugin,
                crate::skyfall::SkyfallPlugin,
                crate::ghost::GhostPlugin,
                crate::target::TargetPlugin,
                plugin,
            ))
            .add_systems(Watch, scan::<StandardMaterial>)
            .add_systems(PostUpdate, bevy::camera::visibility::calculate_bounds)
            .insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
        app
    }

    fn looks(app: &mut App) -> Vec<Look> {
        std::mem::take(&mut app.world_mut().resource_mut::<Rehearsal>().looks)
    }

    /// Two armies at each other's throats in the middle of our own map, each with a base that builds.
    fn battle() -> Sim {
        const EACH: [&[&str]; 2] = [
            &["EU Aegis Tank", "EU Recon Trooper", "EU Longbow", "EU Howitzer", "EU Fox LRV"],
            &["GLA Technical", "GLA Scorpion Tank", "GLA Toxin Tank", "GLA Rocket Buggy", "GLA Rebel"],
        ];
        let id = |n: &str| rules().find(n).unwrap_or_else(|| panic!("there is no {n}"));
        let line = |side: usize| {
            let at = move |k: usize| (100 + 14 * k as i64, 170 + 26 * side as i64);
            EACH[side].iter().enumerate().map(move |(k, n)| Force::new(side as u8, id(n), at(k).0, at(k).1).times(3))
        };
        let bases = [(0, "EU Command Center", (60, 60)), (1, "GLA Command Center", (340, 340))];
        let bases = bases.map(|(o, n, (x, y))| Force::new(o, id(n), x, y));
        let forces: Vec<Force> = bases.into_iter().chain(line(0)).chain(line(1)).collect();
        let side = |faction| Side { faction, credits: 500_000, ai: Some(AiLevel::Hard), general: None, builds: None };
        let mission = Mission {
            campaign: Campaign::HalfPastZero,
            key: "test",
            name: "Test",
            map: "Crater Ridge",
            briefing: "",
            sides: Box::leak(Box::new([side(Faction::Eu), side(Faction::Gla)])),
            forces: Box::leak(forces.into_boxed_slice()),
            objectives: Box::leak(Box::new([Objective { text: "", goal: Goal::Survive { ticks: 1_000_000 } }])),
            triggers: &[],
        };
        let rules: &'static Rules = Box::leak(Box::new(Rules { missions: Box::leak(Box::new([mission])), ..*rules() }));
        let setup = rules.missions[0].setup(g2_rules::crater_ridge(), 1, Some(AiLevel::Hard));
        let players = Sim::players([Faction::Eu, Faction::Gla], true).map(|p| PlayerSetup { ..p });
        let mut sim = Sim::new(g2_rules::crater_ridge(), None, 1, players);
        sim.world = Game::with_mission(&setup, rules, MissionId(0), Difficulty::Normal);
        (sim.fog, sim.speed) = (false, 4);
        sim
    }

    /// A battle, a building going up, one about to be placed and a power about to be aimed wear nothing
    /// that wasn't rehearsed, and there is no material in the game that no sample wore.
    #[test]
    fn nothing_in_a_match_is_drawn_that_was_not_rehearsed() {
        let mut app = app(battle());
        app.update();
        let shown = looks(&mut app);
        let known = |l: &Look| shown.iter().any(|s| s.covers(l));
        app.insert_resource(crate::ghost::HeldAt(Vec3::new(80.0, 0.0, 80.0)));
        app.insert_resource(crate::input::Placement(rules().find("EU Barracks")));
        let power = app.world().resource::<Sim>().powers().iter().position(Option::is_some).unwrap();
        app.insert_resource(crate::input::PowerAim(Some(power as u8)));
        for _ in 0..500 {
            app.update();
            app.world_mut().run_schedule(Watch);
        }
        let worn = looks(&mut app);
        let new: Vec<_> = worn.iter().filter(|l| !known(l)).collect();
        assert!(new.is_empty(), "show these to the `Stage` where they are made (`rehearse.rs`): {new:#?}");
        // It was a battle, and there was something to aim.
        let has = |alpha: AlphaMode| worn.iter().any(|l| l.alpha == alpha);
        assert!(has(AlphaMode::Add) && has(AlphaMode::Blend) && has(AlphaMode::Mask(0.5)), "{worn:#?}");
        assert!(app.world_mut().query::<&crate::target::Target>().iter(app.world()).count() == 1);
        let all = app.world().resource::<Assets<StandardMaterial>>();
        for (_, m) in all.iter() {
            let mut settings = DefaultHasher::new();
            m.bind_group_data().hash(&mut settings);
            let (settings, alpha) = (settings.finish(), m.alpha_mode);
            assert!(shown.iter().any(|s| (s.settings, s.alpha) == (settings, alpha)), "no sample wears {m:#?}");
        }
    }

    /// Each material type the game has is seen in the rehearsal of a match on a map with water, and
    /// comes into the game by `material`.
    #[test]
    fn every_type_of_material_is_rehearsed() {
        let map = "zh:Bitter Winter";
        let file = g2_maps::load_file_named(&g2_maps::vendored_root(), map).unwrap();
        let sim = Sim::new(file.to_map_def(map), Some(file), 1, Sim::players([Faction::Apa, Faction::Aoc], false));
        let mut app = app(sim);
        app.update();
        let shown = looks(&mut app);
        let mut kinds: Vec<&str> = shown.iter().map(|l| l.kind).collect();
        kinds.sort();
        kinds.dedup();
        let mut folders = vec![std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")];
        let mut brought = 1;
        while let Some(folder) = folders.pop() {
            for path in std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()) {
                if path.is_dir() {
                    folders.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("rehearse.rs") {
                    let text = std::fs::read_to_string(&path).unwrap();
                    assert!(!text.contains("MaterialPlugin::<"), "{path:?}: use `rehearse::material`");
                    brought += text.matches("rehearse::material::<").count();
                }
            }
        }
        assert_eq!(kinds.len(), brought, "a type has no sample: {kinds:#?}");
    }

    /// The samples leave once nothing is left to compile, and never come before the main menu.
    #[test]
    fn the_samples_come_and_go() {
        let sim = || Sim::new(g2_rules::crater_ridge(), None, 1, Sim::players([Faction::Eu, Faction::Gla], false));
        let mut app = app(sim());
        let count = |app: &mut App| {
            app.update();
            let mut all = app.world_mut().query::<(&Sample, &Transform)>();
            assert!(all.iter(app.world()).all(|(_, tf)| tf.scale == Vec3::ZERO), "one could be seen");
            all.iter(app.world()).count()
        };
        app.world().resource::<Compiling>().0.store(3, Ordering::Relaxed);
        let first = count(&mut app);
        assert!((10..60).contains(&first), "{first}");
        assert_eq!((0..20).map(|_| count(&mut app)).min(), Some(first), "still compiling");
        app.world().resource::<Compiling>().0.store(0, Ordering::Relaxed);
        let left: Vec<usize> = (0..FRAMES + 2).map(|_| count(&mut app)).collect();
        assert_eq!((left[0], left[left.len() - 1]), (first, 0));
        assert!(!app.world().resource::<Rehearsal>().runs());
        let mut menu = self::app(sim());
        menu.insert_resource(Ui::default());
        assert_eq!(count(&mut menu), 0);
    }
}
