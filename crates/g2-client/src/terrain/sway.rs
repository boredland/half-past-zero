//! Plants sway in the wind the flags fly from (`fx::WIND`), and on the match's clock: they stand
//! still while it does, and a still frame shows them the same on every run. How far a point of a
//! plant gives is in the alpha of its vertex colour (`Shape::sway`); the shader (`sway.wesl`)
//! moves it by that when it draws the plant and when it draws its shadow.
//!
//! The wind goes to the shader as a tiny texture, not as a uniform of the material: a changed
//! material has Bevy extract every mesh drawn with it again, each frame the whole forest. A
//! texture is written in place.

use std::f32::consts::TAU;

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::fx;
use crate::sim::Sim;

pub(super) const SHADER: &str = "embedded://g2_client/terrain/sway.wesl";

/// Radians a second the three waves run in a lull, and how much faster in a full gust: the whole
/// plant along the wind, across it, and its leaves (as fast as a flag's cloth).
const WAVES: [(f32, f32); 3] = [(1.0, 0.9), (1.5, 1.5), (4.0, 5.0)];

/// The wind as the shader reads it, in two texels.
#[derive(Component)]
pub(super) struct Wind {
    now: [f32; 8],
    pub image: Handle<Image>,
}

impl Wind {
    pub fn new(images: &mut Assets<Image>) -> Wind {
        let now = wind(0.0);
        let size = Extent3d { width: 2, height: 1, depth_or_array_layers: 1 };
        // Kept here too, to be written again.
        let usages = RenderAssetUsages::default();
        let image = Image::new(size, TextureDimension::D2, bytes(&now), TextureFormat::Rgba32Float, usages);
        Wind { now, image: images.add(image) }
    }
}

/// Where the wind blows to (x, z) and how hard (`fx::gust`), then how far each wave has run, `t`
/// seconds into the match.
fn wind(t: f32) -> [f32; 8] {
    let to = fx::WIND.xz().normalize();
    let [along, across, leaves] = WAVES.map(|(lull, gust)| (lull * t + gust * fx::blown(t)).rem_euclid(TAU));
    [to.x, to.y, fx::gust(t), 0.0, along, across, leaves, 0.0]
}

fn bytes(wind: &[f32; 8]) -> Vec<u8> {
    wind.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// Lets the wind blow on with the match.
pub(super) fn blow(
    sim: Res<Sim>,
    fixed: Res<Time<Fixed>>,
    mut winds: Query<&mut Wind>,
    mut images: ResMut<Assets<Image>>,
) {
    let now = wind(crate::rig::sim_seconds(&sim, &fixed));
    for mut w in &mut winds {
        if w.now != now
            && let Some(mut image) = images.get_mut(&w.image)
        {
            image.data = Some(bytes(&now));
            w.now = now;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The waves run on steadily, an hour into the match as at its start, and faster in a gust.
    #[test]
    fn the_waves_never_jump() {
        const FRAME: f32 = 1.0 / 60.0;
        for from in [0.0, 600.0, 3600.0] {
            for i in 0..3600 {
                let t = from + i as f32 * FRAME;
                let (a, b) = (wind(t), wind(t + FRAME));
                assert!((0.0..=1.0).contains(&a[2]));
                for (k, (lull, gust)) in WAVES.into_iter().enumerate() {
                    let ran = (b[4 + k] - a[4 + k]).rem_euclid(TAU) / FRAME;
                    // `blown` leaves out the clamp of `gust`, and an hour in f32 has its grain.
                    let (least, most) = (lull - 0.1 * gust - 0.2, lull + 1.1 * gust + 0.2);
                    assert!((least..most).contains(&ran), "wave {k} runs {ran} a second at {t}");
                }
            }
        }
    }
}
