//! Draws the ground anew where it has been levelled (`land.rs`), and sets what stands or lies on it up
//! or down with it: plants and junk, tracks, craters, wrecks. Everything else asks for the ground's
//! height in every frame.

use bevy::camera::primitives::Aabb;
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;

use super::fog::{Sheet, SheetTile};
use super::{ClutterChunk, Scenery, Tile, shape, water};
use crate::sim::Sim;
use crate::view::Wreck;

/// Lies on the ground where it was put, and goes up and down with it.
#[derive(Component)]
pub struct Lying;

type Loose = Or<(With<Lying>, With<Scenery>, With<crate::fx::Mark>, With<Wreck>)>;

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn settle(
    mut sim: ResMut<Sim>,
    mut meshes: ResMut<Assets<Mesh>>,
    tiles: Query<(&Tile, &Mesh3d)>,
    sheets: Query<&Sheet>,
    mut covers: Query<(&SheetTile, &Mesh3d, &mut Aabb)>,
    waters: Query<(&water::Surface, &Mesh3d)>,
    chunks: Query<&ClutterChunk>,
    mut loose: Query<(&mut Transform, Option<&mut Wreck>, Has<Scenery>), Loose>,
    living: Option<ResMut<crate::fx::Living>>,
) {
    if !sim.land.changed() {
        return;
    }
    let changes = sim.land.take_changes();
    let sim = &*sim;
    let land = &sim.land;
    let any = |p: Vec2| changes.iter().any(|c| land.concerns(c, p));
    for (tile, mesh) in &tiles {
        if changes.iter().any(|c| c.patch.meets(tile.0))
            && let Some(mut mesh) = meshes.get_mut(&mesh.0)
        {
            shape(&mut mesh, land, *tile);
        }
    }
    let Ok(sheet) = sheets.single() else { return };
    for (tile, mesh, mut bounds) in &mut covers {
        // Its points are one on from the ground's.
        if changes.iter().any(|c| c.patch.meets(tile.0.0))
            && let Some(mut mesh) = meshes.get_mut(&mesh.0)
        {
            *bounds = sheet.shape(&mut mesh, land, tile.0);
        }
    }
    for (surface, mesh) in &waters {
        if meshes.get(&mesh.0).is_some_and(|m| surface.is_over(m, any))
            && let Some(mut mesh) = meshes.get_mut(&mesh.0)
        {
            surface.sound(&mut mesh, land);
        }
    }
    // How much higher what stands at `p` does now, on a deck or by the water as well, and how much higher
    // the land there is.
    let risen = |p: Vec2| if any(p) { sim.ground_y(p.x, p.y) - sim.ground_before(&changes, p.x, p.y) } else { 0.0 };
    let grown = |p: Vec2| {
        let natural = || {
            let size = Vec2::new(sim.world.map.width.to_f32(), sim.world.map.height.to_f32());
            super::land::natural(sim.source.as_ref(), size, p)
        };
        let is = |y: Option<f32>| y.unwrap_or_else(natural);
        if any(p) { is(land.levelled(p)) - is(land.before(&changes, p)) } else { 0.0 }
    };
    for chunk in &chunks {
        let moved: Vec<(usize, f32)> = chunk.items.iter().enumerate().map(|(k, i)| (k, grown(i.0))).collect();
        if moved.iter().all(|m| m.1 == 0.0) {
            continue;
        }
        let Some(mut mesh) = meshes.get_mut(&chunk.mesh) else { continue };
        let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION) else {
            continue;
        };
        for (k, by) in moved.into_iter().filter(|m| m.1 != 0.0) {
            // An item's points come one after the other, as it was made.
            let own = &chunk.indices[chunk.items[k].2.clone()];
            let (Some(&first), Some(&last)) = (own.iter().min(), own.iter().max()) else { continue };
            points[first as usize..=last as usize].iter_mut().for_each(|p| p[1] += by);
        }
    }
    for (mut tf, wreck, grows) in &mut loose {
        let at = tf.translation.xz();
        let by = if grows { grown(at) } else { risen(at) };
        if by != 0.0 {
            tf.translation.y += by;
            if let Some(mut wreck) = wreck {
                wreck.ground += by;
            }
        }
    }
    if let Some(mut living) = living {
        living.settle(risen);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::{FoggedMaterial, GroundMaterial, WaterMaterial, spawn_terrain};

    /// Every point of the land, its darkness, its water and its junk, and where each plant stands.
    fn drawn(app: &mut App) -> Vec<Vec3> {
        let world = app.world_mut();
        let mut out: Vec<Vec3> =
            world.query_filtered::<&Transform, With<Scenery>>().iter(world).map(|t| t.translation).collect();
        let handles: Vec<Handle<Mesh>> = world
            .query_filtered::<&Mesh3d, (Without<Scenery>, Without<water::Surface>)>()
            .iter(world)
            .map(|m| m.0.clone())
            .collect();
        let waters: Vec<Handle<Mesh>> =
            world.query_filtered::<&Mesh3d, With<water::Surface>>().iter(world).map(|m| m.0.clone()).collect();
        let meshes = world.resource::<Assets<Mesh>>();
        // The water and how deep it is, where it isn't under the ground.
        for mesh in waters {
            let mesh = meshes.get(&mesh).unwrap();
            let points = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
            let Some(VertexAttributeValues::Float32x4(deep)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR) else { panic!() };
            out.extend(points.iter().zip(deep).filter(|(_, d)| d[0] > 0.0).map(|(p, d)| Vec3::new(p[0], d[0], p[2])));
        }
        for mesh in handles {
            let mesh = meshes.get(&mesh).unwrap();
            out.extend(
                mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap().iter().map(|&p| Vec3::from(p)),
            );
            // The ground's and the water's know more of each point.
            for of in [Mesh::ATTRIBUTE_NORMAL] {
                out.extend(
                    mesh.attribute(of).and_then(|a| a.as_float3()).unwrap_or_default().iter().map(|&p| Vec3::from(p)),
                );
            }
        }
        out
    }

    /// A match in which a base is built: in the end everything drawn lies just as it would if the ground
    /// had been level before any of it was put there.
    #[test]
    fn all_that_is_drawn_goes_with_the_ground() {
        for name in ["random:2:7:400:2", "gen:Golden Oasis"] {
            let file = g2_maps::load_file_named(&g2_maps::vendored_root(), name).unwrap();
            let players = Sim::players([g2_sim::Faction::Eu, g2_sim::Faction::Gla], true);
            let mut sim = Sim::new(file.to_map_def(name), Some(file), 1, players);
            sim.fog = false;
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, AssetPlugin::default()))
                .init_asset::<Mesh>()
                .init_asset::<Image>()
                .init_asset::<GroundMaterial>()
                .init_asset::<WaterMaterial>()
                .init_asset::<FoggedMaterial>()
                .insert_resource(sim);
            let world = app.world_mut();
            let (spawn, settle) = (world.register_system(spawn_terrain), world.register_system(settle));
            world.run_system(spawn).unwrap();
            let mark = world.resource::<Sim>().world.map.spawns[0];
            let mark = world.resource::<Sim>().to_world(mark) + Vec3::new(9.0, 0.0, 9.0);
            let before = world.resource::<Sim>().ground_y(mark.x, mark.z);
            let crater = world.spawn((crate::fx::Mark, Transform::from_translation(mark.with_y(before + 0.07)))).id();
            let (mut times, start) = (Vec::new(), world.resource::<Sim>().land.version);
            for _ in 0..4 * 60 * g2_sim::TICKS_PER_SECOND {
                world.resource_mut::<Sim>().step();
                let changed = world.resource::<Sim>().land.changed();
                let begun = std::time::Instant::now();
                world.run_system(settle).unwrap();
                if changed {
                    times.push(begun.elapsed());
                }
            }
            times.sort();
            println!(
                "{name}: {} floors laid, {:?} each, {:?} at most",
                times.len(),
                times[times.len() / 2],
                times[times.len() - 1]
            );
            let sim = world.resource::<Sim>();
            assert!(sim.land.version > start + 3, "nothing was built");
            let now = sim.ground_y(mark.x, mark.z);
            assert!((world.get::<Transform>(crater).unwrap().translation.y - now - 0.07).abs() < 1e-3);
            world.despawn(crater);
            let settled = drawn(&mut app);
            let world = app.world_mut();
            let all: Vec<Entity> =
                world.query_filtered::<Entity, With<crate::menu::MatchEntity>>().iter(world).collect();
            all.into_iter().for_each(|e| _ = world.despawn(e));
            world.run_system(spawn).unwrap();
            let fresh = drawn(&mut app);
            assert_eq!(settled.len(), fresh.len(), "{name}");
            let off = settled.iter().zip(&fresh).filter(|(a, b)| a.distance(**b) > 2e-3);
            let off: Vec<_> = off.take(5).collect();
            assert!(off.is_empty(), "{name}: {off:?}");
        }
    }
}
