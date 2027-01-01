//! Fog of war over the ground: a sheet just above it that is black where the local player has
//! never been and half dark where nobody of theirs looks now. The sim keeps the fog in cells of 8
//! units; they go into a small texture, one texel each, which the shader (`fog.wesl`) samples so
//! smoothly that no cell shows. What stands on the ground and grows there is drawn with the same
//! shader, so that it is as dark as the ground at its foot.

use bevy::asset::RenderAssetUsages;
use bevy::camera::primitives::Aabb;
use bevy::image::{ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::{PrimitiveTopology, VertexAttributeValues};
use bevy::pbr::MaterialExtension;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat};
use bevy::shader::ShaderRef;

use super::{Land, Layout, Tile};
use crate::sim::Sim;

/// How dark it is where the player has never been, where nobody looks now, and in sight.
const DARK: [f32; 3] = [1.0, 0.5, 0.0];
/// Seconds that all of the dark takes to lift, and to fall again.
const LIFTS: f32 = 0.5;
const FALLS: f32 = 1.6;
/// How far the sheet hangs down over the edge of the ground.
const HEM: f32 = 3.0;

pub(super) const SHADER: &str = "embedded://g2_client/terrain/fog.wesl";

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub(super) struct Fogged {
    /// Size of the playable area, and between which distances from it the dusk falls.
    #[uniform(100)]
    map: Vec4,
    /// Size in world units of what the texture covers; and 1 for the sheet itself, 0 for what is to
    /// be darkened.
    #[uniform(100)]
    cells: Vec4,
    #[texture(101)]
    #[sampler(102)]
    dark: Handle<Image>,
    /// What plants sway in (`sway.rs`).
    #[texture(103, filterable = false, visibility(vertex))]
    wind: Handle<Image>,
}

impl MaterialExtension for Fogged {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn vertex_shader() -> ShaderRef {
        super::sway::SHADER.into()
    }

    // The shadow has to move with the plant.
    fn prepass_vertex_shader() -> ShaderRef {
        super::sway::SHADER.into()
    }
}

/// The fog as it is drawn at the moment, a value per cell of the sim's.
#[derive(Component)]
pub(super) struct Fog {
    dark: Vec<f32>,
    image: Handle<Image>,
}

impl Fog {
    /// The fog of a new match, and the material extensions of its sheet and of what it darkens.
    pub fn new(layout: &Layout, sim: &Sim, wind: &Handle<Image>, images: &mut Assets<Image>) -> (Fog, [Fogged; 2]) {
        let v = sim.world.vision(sim.local);
        let mut states = Vec::new();
        sim.fog_states(&mut states);
        let dark: Vec<f32> = states.iter().map(|&s| DARK[s as usize]).collect();
        let size = Extent3d { width: v.w as u32, height: v.h as u32, depth_or_array_layers: 1 };
        // Kept here too, to be written again.
        let mut image =
            Image::new(size, TextureDimension::D2, bytes(&dark), TextureFormat::R8Unorm, RenderAssetUsages::default());
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
        let image = images.add(image);
        let (from, to) = layout.dusk_falls();
        let cell = g2_sim::fog::CELL as f32;
        let material = |sheet: f32| Fogged {
            map: Vec4::new(layout.width, layout.height, from, to),
            cells: Vec4::new(v.w as f32 * cell, v.h as f32 * cell, sheet, 0.0),
            dark: image.clone(),
            wind: wind.clone(),
        };
        let materials = [material(1.0), material(0.0)];
        (Fog { dark, image }, materials)
    }
}

fn bytes(dark: &[f32]) -> Vec<u8> {
    dark.iter().map(|d| (d * 255.0).round() as u8).collect()
}

/// Brings `dark` nearer to what `states` (`Sim::fog_states`) call for, by as much as `seconds` allow.
/// Whether anything changed.
fn fade(dark: &mut [f32], states: &[u8], seconds: f32) -> bool {
    let mut changed = false;
    for (d, &s) in dark.iter_mut().zip(states) {
        let to = DARK[s as usize];
        if *d != to {
            *d = to.clamp(*d - seconds / LIFTS, *d + seconds / FALLS);
            changed = true;
        }
    }
    changed
}

/// Lets the drawn fog follow the player's.
pub(super) fn update(
    sim: Res<Sim>,
    time: Res<Time<Real>>,
    mut states: Local<Vec<u8>>,
    mut fogs: Query<&mut Fog>,
    mut images: ResMut<Assets<Image>>,
) {
    for mut fog in &mut fogs {
        sim.fog_states(&mut states);
        let fog = fog.bypass_change_detection();
        if fade(&mut fog.dark, &states, time.delta_secs())
            && let Some(mut image) = images.get_mut(&fog.image)
        {
            image.data = Some(bytes(&fog.dark));
        }
    }
}

/// The sheet: on the same points as the ground's, over the water, with a hem round it. It lies in tiles
/// as the ground does.
#[derive(Component)]
pub(super) struct Sheet {
    /// How high the water stands at each of the ground's points, where it does.
    water: Vec<f32>,
    /// The lowest and the highest point of all of it.
    bounds: [Vec3; 2],
}

/// A tile of the sheet, on the ground's points and one more row of them all round.
#[derive(Component, Clone, Copy)]
pub(super) struct SheetTile(pub Tile);

impl Sheet {
    pub fn over<'a>(land: &Land, water: impl Iterator<Item = &'a Mesh>) -> Sheet {
        let mut wet = vec![f32::MIN; land.across * land.down];
        // The water's meshes have the same points. The sheet lies on them, or they would cover it.
        for mesh in water {
            let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
                continue;
            };
            for &[x, y, z] in points {
                let [i, j] = [x, z].map(|v| ((v + land.margin) / land.cell).round() as usize);
                let top = &mut wet[j * land.across + i];
                *top = top.max(y);
            }
        }
        let mut sheet = Sheet { water: wet, bounds: [Vec3::ZERO; 2] };
        let all = (0..land.down + 2).flat_map(|j| (0..land.across + 2).map(move |i| (i, j)));
        let (lo, hi) = all
            .map(|(i, j)| sheet.point(land, i, j))
            .fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
        sheet.bounds = [lo, hi];
        sheet
    }

    pub fn tiles(&self, land: &Land) -> Vec<Tile> {
        Tile::all(land.across + 2, land.down + 2)
    }

    /// The row of points all round hangs down as a hem, or the ground's own edge would show below the
    /// sheet's.
    fn point(&self, land: &Land, i: usize, j: usize) -> Vec3 {
        let (x, z) = (i.clamp(1, land.across) - 1, j.clamp(1, land.down) - 1);
        let out = Vec2::new(i as f32 - 1.0 - x as f32, j as f32 - 1.0 - z as f32);
        let p = land.at(x, z) + out * 0.05;
        let drop = if out == Vec2::ZERO { 0.0 } else { HEM };
        let top = land.top(x, z).max(self.water[z * land.across + x]);
        Vec3::new(p.x, top + 0.25 - drop, p.y)
    }

    /// The mesh of `tile`, and how far it reaches.
    pub fn mesh(&self, land: &Land, tile: Tile) -> (Mesh, Aabb) {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        let bounds = self.shape(&mut mesh, land, tile);
        mesh.insert_indices(tile.faces());
        (mesh, bounds)
    }

    /// Lays the `mesh` of `tile` over the ground as it is now.
    pub fn shape(&self, mesh: &mut Mesh, land: &Land, tile: Tile) -> Aabb {
        let mut points: Vec<Vec3> = tile.0.points().map(|(i, j)| self.point(land, i, j)).collect();
        let (lo, hi) = points.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), &p| (lo.min(p), hi.max(p)));
        // What is clear is drawn in the order of how far off the middle of each mesh is. Two points that
        // no face has put the middle of every tile where that of the whole sheet is: it is drawn before
        // or after what is on it as one.
        points.extend(self.bounds);
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, points);
        Aabb::from_min_max(lo, hi)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The dark lifts quickly and falls slowly, never past what the sim says, and stops there.
    #[test]
    fn the_dark_follows_the_sim() {
        let states = [2, 1, 0, 1];
        let mut dark = [1.0, 0.0, 1.0, 0.5];
        assert!(fade(&mut dark, &states, 0.1));
        assert!((dark[0] - 0.8).abs() < 1e-5 && (dark[1] - 0.0625).abs() < 1e-5, "{dark:?}");
        assert_eq!(dark[2..], [1.0, 0.5]);
        for _ in 0..20 {
            fade(&mut dark, &states, 0.1);
        }
        assert_eq!(dark, [0.0, 0.5, 1.0, 0.5]);
        assert!(!fade(&mut dark, &states, 0.1), "it writes the texture for nothing");
    }
}
