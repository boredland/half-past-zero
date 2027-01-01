//! The puffs' animations: how a cloud of smoke, a flame and a cloud of dust roll and come apart from
//! their first moment to their last. Our own fluid solver draws them beforehand (`fluid.rs`, a
//! few seconds a sheet) and `puffs.bin` holds the frames; here they are unpacked into textures, as
//! many frames to a sheet as a puff has steps in its life.
//!
//! Write them anew after changing the solver: `G2_BAKE=1 cargo test --release -p g2-client puffs`.

use bevy::asset::RenderAssetUsages;
use bevy::math::Affine2;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sheet {
    Smoke,
    Flame,
    Dust,
    /// The fire of a blast: the dust's frames, aglow. It has no upper side.
    Ball,
}

/// Pixels along each side of a frame.
pub const CELL: usize = 96;
/// Frames in a row, rows in a sheet, and frames in all.
const SIDE: usize = 4;
pub const FRAMES: usize = SIDE * SIDE;
/// How often a frame is halved for those who see it from afar: down to a dozen pixels.
const MIPS: usize = 4;

/// For each sheet in turn how much every pixel hides, frame by frame, and but for the flame how
/// much light falls on it, 127 being the average. A byte is what the pixels to the left and above
/// don't let one expect, which packs to a third.
static STORE: &[u8] = include_bytes!("puffs.bin");

const FRAME: usize = CELL * CELL;
const PLANE: usize = FRAME * FRAMES;

/// What `(x, y)` of a frame should be, going by its neighbours to the left and above.
fn guess(frame: &[u8], x: usize, y: usize) -> u8 {
    let get = |dx: usize, dy: usize| if x < dx || y < dy { 0 } else { frame[x - dx + CELL * (y - dy)] as i32 };
    let (left, up) = (get(1, 0), get(0, 1));
    (left + up - get(1, 1)).clamp(left.min(up), left.max(up)) as u8
}

fn unpack(packed: &[u8]) -> Vec<u8> {
    let mut out = packed.to_vec();
    for frame in out.as_chunks_mut::<FRAME>().0 {
        for i in 0..FRAME {
            frame[i] = frame[i].wrapping_add(guess(frame, i % CELL, i / CELL));
        }
    }
    out
}

impl Sheet {
    /// How much its pixels hide, and the light on them.
    fn planes(self) -> (Vec<u8>, Option<Vec<u8>>) {
        let plane = |k: usize| unpack(&STORE[k * PLANE..(k + 1) * PLANE]);
        match self {
            Sheet::Smoke => (plane(0), Some(plane(1))),
            Sheet::Flame => (plane(2), None),
            Sheet::Dust | Sheet::Ball => (plane(3), Some(plane(4))),
        }
    }

    /// The colours of every pixel, at full size.
    fn largest(self) -> Vec<[f32; 4]> {
        let (cover, light) = self.planes();
        // Hot where there is much of it, and redder where it thins out.
        let glow = |k: f32| [1.0, 0.45 + 0.55 * k, 0.25 + 0.75 * k];
        let pixel = |i: usize| {
            let there = cover[i] as f32 / 255.0;
            match &light {
                None => (glow(there), there),
                Some(light) => {
                    let lit = light[i] as f32 / 255.0;
                    // What is in the shade of a cloud is where a ball of fire has cooled.
                    if self == Sheet::Ball {
                        (glow(lit), there * (lit * lit * 4.4).min(1.8))
                    } else {
                        ([lit; 3], there)
                    }
                }
            }
        };
        let wide = CELL * SIDE;
        (0..wide * wide)
            .map(|k| {
                let (x, y) = (k % wide, k / wide);
                let i = (x / CELL + SIDE * (y / CELL)) * FRAME + x % CELL + CELL * (y % CELL);
                let ([r, g, b], a) = pixel(i);
                [r, g, b, a.min(1.0)]
            })
            .collect()
    }

    /// Whether it glows, and isn't lit.
    pub fn glows(self) -> bool {
        matches!(self, Sheet::Flame | Sheet::Ball)
    }
}

/// All frames of a sheet being put into one texture, a few rows a step. What is lit as the average shows
/// half a colour's strength, so that some of it can be brighter.
pub struct Making {
    sheet: Sheet,
    /// The colours of the size under way, each of which is half the one before.
    level: Vec<[f32; 4]>,
    size: usize,
    data: Vec<u8>,
}

/// Pixels written in a step.
const STEP: usize = 1 << 13;

impl Making {
    pub fn new(sheet: Sheet) -> Making {
        Making { sheet, level: Vec::new(), size: 0, data: Vec::new() }
    }

    pub fn finish(mut self) -> Image {
        loop {
            if let Some(image) = self.step() {
                return image;
            }
        }
    }

    /// The texture, once this was the last step.
    pub fn step(&mut self) -> Option<Image> {
        let wide = (CELL * SIDE) >> self.size;
        if self.level.is_empty() {
            self.level = self.sheet.largest();
            return None;
        }
        // Where this size begins in the data, in pixels.
        let begun: usize = (0..self.size).map(|m| ((CELL * SIDE) >> m).pow(2)).sum();
        let from = self.data.len() / 4 - begun;
        let now = &self.level[from..(from + STEP).min(wide * wide)];
        self.data.extend(now.iter().flat_map(|&[r, g, b, a]| Srgba::from(LinearRgba::new(r, g, b, a)).to_u8_array()));
        if from + now.len() < wide * wide {
            return None;
        }
        self.size += 1;
        if self.size < MIPS {
            self.level = halved(&self.level, wide / 2);
            return None;
        }
        let wide = (CELL * SIDE) as u32;
        let mut image = Image::new_uninit(
            Extent3d { width: wide, height: wide, depth_or_array_layers: 1 },
            TextureDimension::D2,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        );
        image.texture_descriptor.mip_level_count = MIPS as u32;
        image.data = Some(std::mem::take(&mut self.data));
        Some(image)
    }
}

/// `level` at half its size, which is `wide`. Colours count by how much they cover, or the clear rim
/// would tint the edges.
fn halved(level: &[[f32; 4]], wide: usize) -> Vec<[f32; 4]> {
    (0..wide * wide)
        .map(|k| {
            let (x, y) = (k % wide * 2, k / wide * 4 * wide);
            let four = [level[x + y], level[x + 1 + y], level[x + y + 2 * wide], level[x + 1 + y + 2 * wide]];
            let all: f32 = four.iter().map(|p| p[3] + 1e-3).sum();
            let of = |c: usize| four.iter().map(|p| p[c] * (p[3] + 1e-3)).sum::<f32>() / all;
            [of(0), of(1), of(2), four.iter().map(|p| p[3]).sum::<f32>() / 4.0]
        })
        .collect()
}

/// Where frame `k` lies in its sheet.
pub fn frame(k: usize) -> Affine2 {
    let share = 1.0 / SIDE as f32;
    Affine2::from_scale_angle_translation(
        Vec2::splat(share),
        0.0,
        Vec2::new((k % SIDE) as f32, (k / SIDE) as f32) * share,
    )
}

#[cfg(test)]
mod tests {
    use super::super::fluid::{self, DUST, FLAME, Frame, SMOKE, film, hides};
    use super::*;

    /// How much of its card the plain sprite hides: a frame may hide no more, or smoke would cover
    /// more of the battle than it did.
    fn plain() -> f32 {
        let sprite = super::super::puff_sprite();
        let alpha: Vec<f32> = sprite.data.unwrap().iter().skip(3).step_by(4).map(|&a| a as f32 / 255.0).collect();
        hides(&alpha)
    }

    /// The bytes of `frames` before they are packed: what they hide, and the light on them.
    fn bytes(frames: &[Frame]) -> (Vec<u8>, Vec<u8>) {
        let cover: Vec<u8> = frames.iter().flat_map(|f| &f.cover).map(|c| (c * 255.0) as u8).collect();
        let light = frames.iter().flat_map(|f| {
            let all: f32 = f.cover.iter().sum();
            let mean = f.light.iter().zip(&f.cover).map(|(l, c)| l * c).sum::<f32>() / all;
            f.light.iter().map(move |l| (l / mean * 127.5) as u8)
        });
        (cover, light.collect())
    }

    /// Light where next to nothing is seen is left out, and comes out like its neighbours'.
    fn pack(plane: &[u8], cover: Option<&[u8]>) -> Vec<u8> {
        let mut seen = plane.to_vec();
        let mut out = vec![0; plane.len()];
        for f in 0..plane.len() / FRAME {
            let at = f * FRAME;
            for i in 0..FRAME {
                let guess = guess(&seen[at..at + FRAME], i % CELL, i / CELL);
                if cover.is_some_and(|c| c[at + i] < 3) {
                    seen[at + i] = guess;
                }
                out[at + i] = seen[at + i].wrapping_sub(guess);
            }
        }
        out
    }

    /// The stored frames are what the solver draws today; with `G2_BAKE` set, they are written anew.
    #[test]
    fn the_stored_puffs_are_the_solvers_own() {
        let plain = plain();
        let recipes: [(fluid::Recipe, f32); 3] = [(SMOKE, 0.25), (FLAME, 0.8), (DUST, 0.15)];
        let sheets: Vec<(Vec<u8>, Vec<u8>)> = std::thread::scope(|s| {
            let job = |(r, less): (fluid::Recipe, f32)| {
                s.spawn(move || bytes(&film(&r, |age| plain * (1.0 - less * age * age))))
            };
            recipes.map(job).into_iter().map(|j| j.join().unwrap()).collect()
        });
        let [smoke, flame, dust] = &sheets[..] else { unreachable!() };
        let planes = [
            pack(&smoke.0, None),
            pack(&smoke.1, Some(&smoke.0)),
            pack(&flame.0, None),
            pack(&dust.0, None),
            pack(&dust.1, Some(&dust.0)),
        ];
        if std::env::var_os("G2_BAKE").is_some() {
            std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/src/fx/puffs.bin"), planes.concat()).unwrap();
            return;
        }
        assert_eq!(STORE.len(), PLANE * planes.len());
        for (k, plane) in planes.iter().enumerate() {
            let (now, stored) = (unpack(plane), unpack(&STORE[k * PLANE..(k + 1) * PLANE]));
            // As another machine rounds, a pixel may come out a little different.
            let off = now.iter().zip(&stored).filter(|(a, b)| a.abs_diff(**b) > 6).count();
            assert!(
                off * 1000 < PLANE,
                "plane {k}: {off} pixels have changed: run G2_BAKE=1 cargo test --release -p g2-client puffs"
            );
        }
    }

    /// No frame shows its edges, and none hides more than the plain sprite does.
    #[test]
    fn a_puff_ends_before_its_card_and_hides_no_more_than_the_plain_one() {
        let plain = plain();
        for sheet in [Sheet::Smoke, Sheet::Flame, Sheet::Dust] {
            let (cover, _) = sheet.planes();
            for (f, frame) in cover.as_chunks::<FRAME>().0.iter().enumerate() {
                for (i, &c) in frame.iter().enumerate() {
                    let (x, y) = (i % CELL, i / CELL);
                    let rim = x.min(y).min(CELL - 1 - x).min(CELL - 1 - y);
                    assert!(rim > 0 || c == 0, "{sheet:?} {f}: {c} at {x}, {y}");
                }
                let hidden = frame.iter().map(|&c| c as f32 / 255.0).sum::<f32>() / FRAME as f32;
                assert!(hidden <= plain * 1.01, "{sheet:?} {f} hides {hidden}, the plain sprite {plain}");
            }
        }
    }
}
