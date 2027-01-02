//! A model sheet: chosen models on bare ground under the battlefield's sun, saved to a PNG
//! (`--screenshot FILE --models "EU Aegis Tank,GLA Scorpion Tank"`), for judging a model without
//! waiting for a match to be built around it. Each model stands there twice, seen from the
//! front and from behind, and with `--sides` from its two sides as well.
//!
//! With `{}` in FILE every model gets a picture to itself, named after it, and `--models all`
//! means everything in `sculpt::MODELS` that has what is asked for (snow, doors, a building site);
//! `--models list` only prints those names. `scripts/model-diff.py` compares such pictures, so
//! nothing in one may depend on any other model or on time.

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI};
use std::sync::{Arc, Mutex};

use bevy::asset::UntypedAssetId;
use bevy::camera::RenderTarget;
use bevy::core_pipeline::core_3d::{AlphaMask3d, Opaque3d};
use bevy::core_pipeline::prepass::{AlphaMask3dPrepass, Opaque3dPrepass};
use bevy::prelude::*;
use bevy::render::batching::{NoAutomaticBatching, sort_binned_render_phase};
use bevy::render::render_phase::{BinnedPhaseItem, ViewBinnedRenderPhases};
use bevy::render::render_resource::{PollType, TextureFormat};
use bevy::render::renderer::{RenderAdapterInfo, RenderDevice};
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;

use crate::models::Part;

/// What to stand on the sheet and how to look at it.
#[derive(Resource, Clone)]
pub struct Sheet {
    pub models: Vec<String>,
    pub size: (u32, u32),
    /// The camera's height above the horizon in degrees; the game's is 57.
    pub pitch: f32,
    /// How many models' radii apart they stand; smaller fills the picture more.
    pub zoom: f32,
    /// From the left and the right too.
    pub sides: bool,
    /// Every model in a picture of its own, the camera fitted to it.
    pub apart: bool,
    /// Show the plainer models of a zoomed-out view.
    pub far: bool,
    /// With the snow on them that lies there in winter.
    pub snow: bool,
    /// Show buildings going up, once at each of these shares of the work, instead of the finished
    /// model from two sides.
    pub built: Vec<f32>,
    /// Show buildings with their doors open, once at each of these shares of the way.
    pub doors: Vec<f32>,
    /// Show soldiers dying, once for each of these deaths so many seconds after the kill.
    pub dying: Vec<(crate::death::Death, f32)>,
    /// Show soldiers at work or standing about, once in each of these poses.
    pub working: Vec<crate::procanim::Pose>,
    /// Show a lab with its battle plans on: each of the three at each of these shares of the work.
    pub plans: Vec<f32>,
}

impl Sheet {
    /// The stages each model is shown at; none for its front and its back.
    fn stages(&self) -> &[f32] {
        [&self.built, &self.doors, &self.plans].into_iter().find(|s| !s.is_empty()).map_or(&[], |s| s)
    }

    /// How far each battle plan is set up on `copy` of a model.
    fn plan(&self, copy: usize) -> [f32; 3] {
        let n = self.plans.len().max(1);
        std::array::from_fn(|k| if k == copy / n { self.plans.get(copy % n).copied().unwrap_or(0.0) } else { 0.0 })
    }

    /// Whether `p` is to be seen on this sheet.
    fn shows(&self, p: &Part) -> bool {
        !p.motion.out_of_sight() || !self.plans.is_empty() && matches!(p.motion, crate::models::Motion::Plan(_))
    }

    /// How many of each model stand there.
    fn copies(&self) -> usize {
        match self.stages().len().max(self.dying.len()).max(self.working.len()) {
            0 if self.sides => 4,
            0 => 2,
            n if self.plans.is_empty() => n,
            n => 3 * n,
        }
    }

    /// Whether what this sheet is to show can be seen on the model called `name`.
    fn suits(&self, name: &str) -> bool {
        let def = crate::sculpt::def(name);
        if !self.built.is_empty() {
            def.is_some_and(|d| d.is_building())
        } else if !self.doors.is_empty() {
            let door = |p: &Part| matches!(p.motion, crate::models::Motion::Door { .. });
            def.is_some_and(|d| crate::models::parts_for(d).iter().any(door))
        } else if !self.dying.is_empty() || !self.working.is_empty() {
            def.is_some_and(crate::death::falls)
        } else if !self.plans.is_empty() {
            let gear = |p: &Part| matches!(p.motion, crate::models::Motion::Plan(_));
            def.is_some_and(|d| crate::models::parts_for(d).iter().any(gear))
        } else {
            !self.snow || crate::sculpt::model_of(name).is_some_and(crate::sculpt::holds_snow)
        }
    }
}

/// On what goes when the next model takes the sheet.
#[derive(Component)]
struct Stood;

pub fn run(mut sheet: Sheet, path: String) -> AppExit {
    let listed = sheet.models == ["list"];
    if listed || sheet.models == ["all"] {
        sheet.models = crate::sculpt::names().filter(|n| sheet.suits(n)).map(str::to_string).collect();
    }
    if listed {
        sheet.models.iter().for_each(|m| println!("{m}"));
        return AppExit::Success;
    }
    if let Some(m) = sheet.models.iter().find(|m| crate::sculpt::model_of(m).is_none()) {
        eprintln!("--models: there is no {m:?}");
        return AppExit::error();
    }
    // What each picture shows, and where it goes.
    let pages: Vec<(Sheet, String)> = if sheet.apart {
        let page = |m: &String| (Sheet { models: vec![m.clone()], ..sheet.clone() }, path.replace("{}", m));
        sheet.models.iter().map(page).collect()
    } else {
        vec![(sheet.clone(), path)]
    };
    for (_, path) in &pages {
        if let Err(e) = std::fs::remove_file(path)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!("can't replace {path}: {e}");
            return AppExit::error();
        }
    }
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(crate::look::offscreen())
            .disable::<WinitPlugin>()
            .disable::<bevy::audio::AudioPlugin>(),
    )
    .add_plugins(crate::site::plugin)
    .init_resource::<crate::view::Surfaces>()
    .insert_resource(pages[0].0.clone())
    .add_systems(Startup, (crate::view::setup_scene, crate::look::reflect, stock, lay_ground, stand).chain());
    let frames = crate::thumbs::count(&mut app);
    if sheet.apart {
        let turns = Turns::default();
        app.insert_resource(turns.clone());
        let render = app.sub_app_mut(RenderApp);
        render.insert_resource(turns).add_systems(
            Render,
            (
                // The prepass leaves the normals that the pass after it lights.
                take_turns::<Opaque3dPrepass>(|k| k.asset_id).after(sort_binned_render_phase::<Opaque3dPrepass>),
                take_turns::<AlphaMask3dPrepass>(|k| k.asset_id).after(sort_binned_render_phase::<AlphaMask3dPrepass>),
                take_turns::<Opaque3d>(|k| k.asset_id).after(sort_binned_render_phase::<Opaque3d>),
                take_turns::<AlphaMask3d>(|k| k.asset_id).after(sort_binned_render_phase::<AlphaMask3d>),
            )
                .in_set(RenderSystems::PhaseSort),
        );
    }
    app.finish();
    app.cleanup();
    let mut apps = std::mem::take(app.sub_apps_mut());
    let mut image = Image::new_target_texture(sheet.size.0, sheet.size.1, TextureFormat::Rgba8UnormSrgb, None);
    image.asset_usage = bevy::asset::RenderAssetUsages::RENDER_WORLD;
    let target: RenderTarget = apps.main.world_mut().resource_mut::<Assets<Image>>().add(image).into();
    let camera = apps
        .main
        .world_mut()
        .spawn((crate::look::camera_bundle(), target.clone(), look_at(&pages[0].0)))
        // The sheet shows what a phone's browser would, which has no ambient occlusion pass.
        .remove::<(bevy::pbr::ScreenSpaceAmbientOcclusion, bevy::pbr::DistanceFog, bevy::post_process::effect_stack::Vignette)>()
        .id();
    let frame = |apps: &mut bevy::app::SubApps| {
        apps.update();
        let device = apps.main.world().resource::<RenderDevice>().clone();
        device.wgpu_device().poll(PollType::Wait { submission_index: None, timeout: None }).expect("GPU poll failed");
    };
    frame(&mut apps);
    if sheet.apart {
        let card = apps.main.world().resource::<RenderAdapterInfo>();
        println!("drawn by {}, {} {}", card.name, card.driver, card.driver_info);
    }
    for (page, path) in pages {
        let mut framing = String::new();
        if page.apart {
            let world = apps.main.world_mut();
            let (stands, room) = fitted(&page);
            framing = format!(" framed {room}");
            world.entity_mut(camera).insert(stands);
            world.insert_resource(page);
            world.run_system_cached(stock).expect("the model's meshes can't be made");
            world.run_system_cached(stand).expect("the model can't be stood on the sheet");
            world.run_system_cached(line_up).expect("the parts can't be lined up");
        }
        frame(&mut apps);
        // Shaders load in the background: on a busy machine two frames can go by with nothing drawn.
        for _ in 0..600 {
            frame(&mut apps);
            if frames.complete() > 1 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        apps.main
            .world_mut()
            .spawn(Screenshot::image(target.as_image().unwrap().clone()))
            .observe(save_to_disk(path.clone()));
        let saved = (0..30).any(|_| {
            frame(&mut apps);
            std::path::Path::new(&path).exists()
        });
        if !saved {
            eprintln!("screenshot was not written to {path}");
            return AppExit::error();
        }
        // How it was framed: pictures of two framings can't be laid over each other.
        println!("saved {path}{framing}");
    }
    AppExit::Success
}

/// Where the camera stands to see a sheet of several.
fn look_at(sheet: &Sheet) -> Transform {
    let (reach, _) = row(sheet);
    let aspect = sheet.size.0 as f32 / sheet.size.1 as f32;
    let half = (crate::look::FOV_DEGREES.to_radians() / 2.0).tan();
    let distance = reach / (half * aspect) * 1.02;
    let away = Quat::from_rotation_x(-sheet.pitch.to_radians()) * Vec3::Z * distance;
    let at = Vec3::Y * 1.5;
    Transform::from_translation(at + away).looking_at(at, Vec3::Y)
}

/// Where it stands to see all of the one model on `sheet`, however tall, and what it went by.
fn fitted(sheet: &Sheet) -> (Transform, String) {
    let (reach, _) = row(sheet);
    let [r, top] = room(sheet, &sheet.models[0]);
    let half = (crate::look::FOV_DEGREES.to_radians() / 2.0).tan();
    let aspect = sheet.size.0 as f32 / sheet.size.1 as f32;
    let turn = Quat::from_rotation_x(-sheet.pitch.to_radians());
    let at = Vec3::Y * top / 2.0;
    let corners = [-1.0, 1.0].into_iter().flat_map(|z| [0.0, top].map(|y| Vec3::new(reach, y, z * r)));
    let far = |p: Vec3| {
        let p = turn.inverse() * (p - at);
        p.z + (p.x.abs() / aspect).max(p.y.abs()) / half
    };
    let distance = corners.map(far).fold(0.0, f32::max) * 1.02;
    let from = Transform::from_translation(at + turn * Vec3::Z * distance).looking_at(at, Vec3::Y);
    (from, format!("{r:.2}x{top:.2}"))
}

/// How far the model called `name` reaches from its middle and how high, both rounded up to the
/// next of a few sizes: a small change to it leaves the camera where it was.
fn room(sheet: &Sheet, name: &str) -> [f32; 2] {
    let parts = match (crate::sculpt::def(name), crate::sculpt::model_of(name)) {
        (Some(def), _) => crate::models::parts_for(def),
        (None, Some(model)) => own_parts(name, model),
        _ => Vec::new(),
    };
    let seen = || parts.iter().filter(|p| sheet.shows(p));
    let low = seen().map(|p| p.at.y - p.size.y / 2.0).fold(f32::MAX, f32::min).max(0.0);
    let wide = seen().map(|p| (p.at.xz().abs() + p.size.xz() / 2.0).length()).fold(0.1, f32::max);
    let top = seen().map(|p| p.at.y + p.size.y / 2.0 - low).fold(0.1, f32::max);
    // The crane and the scaffolding (`site.rs`).
    let (wide, top) = if sheet.built.is_empty() { (wide, top) } else { (wide * 1.2, top + 6.0) };
    [wide, top].map(|v| 1.2f32.powf((v.ln() / 1.2f32.ln()).ceil()))
}

fn own_box(name: &str) -> Option<[f32; 3]> {
    crate::sculpt::body(crate::sculpt::model_of(name)?)
}

/// The parts of one that stands for no def: a house or a landmark, or another look of something
/// somebody has.
fn own_parts(name: &str, model: u16) -> Vec<Part> {
    match own_box(name) {
        Some(own) => crate::sculpt::parts_in(model, own),
        None => crate::sculpt::parts_for(model, crate::sculpt::radius(model)),
    }
}

/// Half the width of the row, and where along it each copy of each model stands: front and
/// back, or its stages.
fn row(sheet: &Sheet) -> (f32, Vec<(usize, usize, f32)>) {
    let (mut x, mut out) = (0.0, Vec::new());
    for (k, name) in sheet.models.iter().enumerate() {
        let r = sheet.zoom
            * match (crate::sculpt::def(name), own_box(name)) {
                _ if sheet.apart => room(sheet, name)[0],
                (_, Some([x, z, _])) => x.hypot(z) * 0.9,
                (Some(d), _) => d.radius.to_f32() * if d.is_building() { 1.45 } else { 1.75 },
                _ => crate::sculpt::model_of(name).map_or(5.0, crate::sculpt::radius) * 1.4,
            };
        for copy in 0..sheet.copies() {
            out.push((k, copy, x + r));
            x += 2.0 * r;
        }
    }
    out.iter_mut().for_each(|(.., at)| *at -= x / 2.0);
    (x / 2.0, out)
}

/// When each mesh of the model on the sheet is drawn, for the renderer.
#[derive(Resource, Clone, Default)]
struct Turns(Arc<Mutex<HashMap<UntypedAssetId, usize>>>);

/// Gives the parts of the models their turns, in the order they come in.
fn line_up(mut commands: Commands, turns: Res<Turns>, roots: Query<&Children, With<Stood>>, parts: Query<&Mesh3d>) {
    let mut turns = turns.0.lock().unwrap();
    turns.clear();
    for children in &roots {
        for (k, part) in children.iter().enumerate() {
            let Ok(mesh) = parts.get(part) else { continue };
            turns.insert(mesh.id().untyped(), k + 1);
            // Its draw could not be moved out of a batch.
            commands.entity(part).insert(NoAutomaticBatching);
        }
    }
}

/// Draws the parts by their turns. Where two faces of a model lie in one plane, or cross, some
/// pixels are as deep on both, and the one drawn last shows. The engine draws in the order of ids
/// it hands out as it goes, which hang on whatever was on the sheets before.
fn take_turns<P: BinnedPhaseItem>(
    mesh: fn(&P::BinKey) -> UntypedAssetId,
) -> impl Fn(Res<Turns>, ResMut<ViewBinnedRenderPhases<P>>) {
    move |turns, mut phases| {
        let turns = turns.0.lock().unwrap();
        let turn = |key: &P::BinKey| turns.get(&mesh(key)).copied().unwrap_or(0);
        for phase in phases.values_mut() {
            phase.unbatchable_meshes.sort_by(|(_, a), _, (_, b), _| turn(a).cmp(&turn(b)));
        }
    }
}

/// How `copy` is turned if it is there for a side: the third shows one, the fourth the other.
fn side(sheet: &Sheet, copy: usize) -> Option<f32> {
    [None, None, Some(FRAC_PI_2), Some(-FRAC_PI_2)]
        .get(copy)
        .copied()
        .flatten()
        .filter(|_| sheet.stages().is_empty() && sheet.dying.is_empty() && sheet.working.is_empty())
}

fn lay_ground(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // The sheet is small: a coarser shadow map does, and a software renderer has far less to fill.
    commands.insert_resource(bevy::light::DirectionalLightShadowMap { size: 2048 });
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(600.0, 600.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.50, 0.42, 0.28),
            perceptual_roughness: 0.95,
            ..default()
        })),
    ));
}

/// Makes the meshes of the sheet's models, and lets those of the sheet before go.
fn stock(
    sheet: Res<Sheet>,
    mut assets: ResMut<crate::view::Assets3d>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    assets.stock_only(&sheet.models, sheet.snow, &mut meshes, &mut materials, &mut images);
}

/// Stands the sheet's models on the ground, in place of those that stood there.
fn stand(
    mut commands: Commands,
    sheet: Res<Sheet>,
    before: Query<Entity, With<Stood>>,
    mut assets: ResMut<crate::view::Assets3d>,
    mut meshes: ResMut<Assets<Mesh>>,
    materials: Res<Assets<StandardMaterial>>,
    mut rising: ResMut<Assets<crate::site::RisingMaterial>>,
) {
    before.iter().for_each(|e| commands.entity(e).despawn());
    let (_, places) = row(&sheet);
    for (k, copy, x) in places {
        let Some(def) = crate::sculpt::def(&sheet.models[k]) else {
            let Some(model) = crate::sculpt::model_of(&sheet.models[k]) else { continue };
            let mut parts = own_parts(&sheet.models[k], model);
            parts.extend(
                own_box(&sheet.models[k]).and_then(|own| crate::sculpt::snow_in(model, own)).filter(|_| sheet.snow),
            );
            let faction = crate::sculpt::faction(model);
            let (team, vehicle) = (faction.map_or(0, |f| f as usize), sheet.models[k].contains(" +"));
            let turned = Quat::from_rotation_y(side(&sheet, copy).unwrap_or(if copy == 1 { PI + 0.45 } else { 0.4 }));
            commands
                .spawn((Stood, Transform::from_xyz(x, 0.0, 0.0).with_rotation(turned), Visibility::Visible))
                .with_children(|s| {
                    for (mut mesh, material, tf) in crate::view::still_parts(&assets, &parts, faction, team, vehicle) {
                        if sheet.far {
                            mesh = assets.far_mesh(&mesh);
                        }
                        s.spawn((mesh, material, tf));
                    }
                });
            continue;
        };
        let faction = def.faction;
        let team = faction.map_or(0, |f| f as usize);
        let snow = crate::sculpt::snow_for(def.name, def.radius.to_f32()).filter(|_| sheet.snow);
        let vehicle = def.is_unit() && def.armour != g2_sim::Armour::Infantry;
        let shown: Vec<Part> = crate::models::parts_for(def).into_iter().filter(|p| sheet.shows(p)).collect();
        let part = |p| crate::view::part_bundle(&assets, faction, team, vehicle, p);
        let mut model: Vec<_> = shown.iter().map(part).collect();
        let open = sheet.doors.get(copy).copied();
        let pose = crate::procanim::Pose {
            doors: [open.unwrap_or(0.0); 4],
            plans: sheet.plan(copy),
            elevation: crate::procanim::PLAN_GUN_REST,
            ..default()
        };
        for (part, (.., tf)) in shown.iter().zip(&mut model) {
            if matches!(part.motion, crate::models::Motion::Door { .. } | crate::models::Motion::Plan(_)) {
                *tf = crate::procanim::place(part.motion, tf, &pose);
            }
        }
        let dying = sheet.dying.get(copy).copied();
        if let Some((how, age)) = dying {
            let shown = crate::models::parts_for(def).into_iter().filter(|p| !p.motion.out_of_sight());
            for (part, (_, material, tf)) in shown.zip(&mut model) {
                *tf = crate::death::posed(how, age, copy as u32, part.motion, tf);
                if let Some(skin) = crate::death::skin(how, &assets) {
                    material.0 = skin.clone();
                }
            }
        }
        let working = sheet.working.get(copy).copied();
        if let Some(pose) = working {
            // With what he only has in his hands for this.
            let parts = crate::models::parts_for(def);
            model = parts.iter().map(|p| crate::view::part_bundle(&assets, faction, team, false, p)).collect();
            let pose = crate::procanim::Pose { crowd: def.crowd > 0, ..pose };
            for (part, (.., tf)) in parts.iter().zip(&mut model) {
                *tf = crate::procanim::place(part.motion, tf, &pose);
            }
            model.retain(|(.., tf)| tf.scale != Vec3::ZERO);
        }
        model.extend(crate::view::still_parts(&assets, snow.as_slice(), faction, team, false));
        let done = sheet.built.get(copy).copied();
        let back = sheet.stages().is_empty() && dying.is_none() && working.is_none() && copy == 1;
        let yaw = if back { PI + 0.65 } else { 0.6 };
        let yaw = if def.is_building() { yaw * 0.6 + if back { 1.9 } else { 0.0 } } else { yaw };
        let yaw = side(&sheet, copy).unwrap_or(yaw);
        // What flies is brought down to where the camera looks.
        let low =
            crate::models::parts_for(def).iter().map(|p| p.at.y - p.size.y / 2.0).fold(f32::MAX, f32::min).max(0.0);
        if let Some(done) = done {
            let (top, slab) = assets.site(def, faction, &mut meshes);
            let [dark, lit] = assets.screen();
            model.iter_mut().filter(|part| part.1.0 == *lit).for_each(|part| part.1.0 = dark.clone());
            let mut wardrobe = crate::site::Wardrobe { worn: Vec::new(), done, top, slab, ground: 0.0 };
            let mut wear = |layer, base: &_| MeshMaterial3d(wardrobe.wear(layer, base, &materials, &mut rising));
            let turned = Transform::from_xyz(x, 0.0, 0.0).with_rotation(Quat::from_rotation_y(yaw));
            commands.spawn((Stood, turned, Visibility::Visible)).with_children(|s| {
                for (mesh, material, tf) in model {
                    s.spawn((mesh, wear(crate::sculpt::site::Layer::Walls, &material.0), tf));
                }
                for (layer, part, mesh) in assets.site_pieces(def.name) {
                    let material = wear(*layer, &assets.material(faction, team, part.slot));
                    s.spawn((Mesh3d(mesh.clone()), material, part.transform()));
                }
            });
            continue;
        }
        commands
            .spawn((
                Stood,
                Transform::from_xyz(x, -low, 0.0).with_rotation(Quat::from_rotation_y(yaw)),
                Visibility::Visible,
            ))
            .with_children(|s| {
                for (mut mesh, material, tf) in model {
                    if sheet.far {
                        mesh = assets.far_mesh(&mesh);
                    }
                    s.spawn((mesh, material, tf));
                }
            });
    }
}
