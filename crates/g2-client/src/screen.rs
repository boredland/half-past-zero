//! The screen of the APA's tower: a giant phone that runs through short clips and swipes from each
//! to the next (`sculpt::apa_buildings::tower`). The clips are drawn once, when a match first needs
//! them, onto one film: a row a clip, a column a frame, so that a swipe is no more than a window
//! that slides down a row. For every place that window stops at there is a mesh with its corner of
//! the film, as a track band has one a phase; a tower only changes between those. So its screens
//! are drawn by the engine's own material as any lamp is, no material changes while it plays, and
//! nothing is left to be made when the first tower goes up.

use std::f32::consts::{PI, TAU};

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::sim::Sim;
use crate::view::{Assets3d, SimRef};

/// The clips, in the order they are swiped through.
const CLIPS: [fn(&mut Cell, f32); 6] = [dancer, cat, tank, thumb, noodles, heart];
/// Frames of a clip, which end where they began, and how many are shown a second.
const FRAMES: usize = 20;
const RATE: f32 = 12.0;
/// How often a clip runs through before the next one.
const LOOPS: usize = 2;
/// Steps of a swipe, and how many it takes a second.
const SWIPE: usize = 9;
const SWIPE_RATE: f32 = 30.0;
/// Windows on the film a clip has, with those on the way to the next.
const STOPS: usize = FRAMES + SWIPE;

/// A frame is this many units wide and high, as phones are, and has this many pixels a unit.
const WIDE: f32 = 9.0;
const HIGH: f32 = 19.5;
const FINE: usize = 8;
const CELL: (usize, usize) = (WIDE as usize * FINE, (HIGH * FINE as f32) as usize);
/// How often the film is halved for those who see it from afar.
const MIPS: usize = 4;

/// How wide a screen is to its height.
pub const ASPECT: f32 = WIDE / HIGH;

/// Seconds a clip is on, with the swipe to the next.
const TURN: f32 = (LOOPS * FRAMES) as f32 / RATE + SWIPE as f32 / SWIPE_RATE;

/// Where every window's upper left corner lies on the film, and how much of it one shows.
pub fn windows() -> (Vec<Vec2>, Vec2) {
    let size = Vec2::new(1.0 / FRAMES as f32, 1.0 / CLIPS.len() as f32);
    let stop = |clip: usize, k: usize| {
        // All swipes begin and end on the first frame, and slow down toward the end.
        let (frame, on) = match k.checked_sub(FRAMES) {
            None => (k, 0.0),
            Some(step) => (0, 1.0 - (1.0 - (step + 1) as f32 / (SWIPE + 1) as f32).powi(3)),
        };
        Vec2::new(frame as f32, clip as f32 + on) * size
    };
    ((0..CLIPS.len()).flat_map(|c| (0..STOPS).map(move |k| stop(c, k))).collect(), size)
}

/// Which of `windows` is shown after `t` seconds.
fn shown(t: f32) -> usize {
    let t = t.rem_euclid(TURN * CLIPS.len() as f32);
    let clip = ((t / TURN) as usize).min(CLIPS.len() - 1);
    let on = t - clip as f32 * TURN;
    let frame = (on * RATE) as usize;
    let k = if frame < LOOPS * FRAMES {
        frame % FRAMES
    } else {
        FRAMES + (((on - (LOOPS * FRAMES) as f32 / RATE) * SWIPE_RATE) as usize).min(SWIPE - 1)
    };
    clip * STOPS + k
}

/// A screen's meshes, one for each of `windows`.
pub type Reel = std::sync::Arc<[Handle<Mesh>]>;

/// A screen on the battlefield: the root of what it stands on, and its meshes, one a window.
#[derive(Component)]
pub struct Screen {
    pub owner: Entity,
    pub reel: Reel,
}

/// Whether the screen on `e` is lit: not while it goes up, is sold, lies stunned or lacks power,
/// all of which keep it from helping anybody as well.
fn lit(world: &g2_sim::World, e: &g2_sim::Entity) -> bool {
    e.is_complete() && !e.stunned() && (e.powered || !world.rules.def(e.def).needs_power)
}

/// Runs the clips, and turns the screens on and off. One out of sight stays as it was last seen.
pub fn play(
    sim: Res<Sim>,
    fixed: Res<Time<Fixed>>,
    assets: Res<Assets3d>,
    roots: Query<&SimRef>,
    mut screens: Query<(&Screen, &mut Mesh3d, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let now = crate::rig::sim_seconds(&sim, &fixed);
    for (screen, mut mesh, mut material) in &mut screens {
        let Ok(id) = roots.get(screen.owner).map(|r| r.0) else { continue };
        let Some(e) = sim.world.entity(id).filter(|e| sim.sees(e)) else { continue };
        let on = lit(&sim.world, e);
        let [dark, light] = assets.screen();
        material.set_if_neq(MeshMaterial3d(if on { light } else { dark }.clone()));
        if on {
            // Towers side by side are at different places in it.
            let own = (id.index as f32 * 0.618_034).fract() * TURN * CLIPS.len() as f32;
            mesh.set_if_neq(Mesh3d(screen.reel[shown(now + own)].clone()));
        }
    }
}

/// A screen that is off, and one that shows `film`.
pub fn materials(film: Option<Handle<Image>>) -> [StandardMaterial; 2] {
    let glass = |roughness, reflectance| StandardMaterial {
        base_color: Color::srgb(0.03, 0.035, 0.045),
        perceptual_roughness: roughness,
        reflectance,
        ..default()
    };
    // As bright as it takes to look lit in full sun.
    let light = LinearRgba::rgb(0.95, 0.95, 0.95);
    [glass(0.08, 0.6), StandardMaterial { emissive: light, emissive_texture: film, ..glass(0.35, 0.3) }]
}

/// All clips in one texture.
pub fn film() -> Image {
    let (wide, high) = (CELL.0 * FRAMES, CELL.1 * CLIPS.len());
    let mut data = vec![255; wide * high * 4];
    for (row, clip) in CLIPS.iter().enumerate() {
        for frame in 0..FRAMES {
            let t = frame as f32 / FRAMES as f32;
            let mut cell = Cell::new();
            clip(&mut cell, t);
            buttons(&mut cell, t, row);
            for (y, line) in cell.0.chunks(CELL.0).enumerate() {
                let at = ((row * CELL.1 + y) * wide + frame * CELL.0) * 4;
                for (to, c) in data[at..at + CELL.0 * 4].as_chunks_mut::<4>().0.iter_mut().zip(line) {
                    *to = [byte(c.x), byte(c.y), byte(c.z), 255];
                }
            }
        }
    }
    let mut from = 0;
    for m in 1..MIPS {
        let (w, h) = (wide >> (m - 1), high >> (m - 1));
        for y in 0..high >> m {
            for x in 0..wide >> m {
                let at = [(0, 0), (1, 0), (0, 1), (1, 1)]
                    .map(|(a, b)| from + (((y * 2 + b).min(h - 1)) * w + (x * 2 + a).min(w - 1)) * 4);
                // Light adds up in squares, near enough.
                let mean = |c: usize| {
                    let sum: u32 = at.iter().map(|&i| (data[i + c] as u32).pow(2)).sum();
                    (sum as f32 / 4.0).sqrt() as u8
                };
                let texel = [mean(0), mean(1), mean(2), 255];
                data.extend(texel);
            }
        }
        from += w * h * 4;
    }
    let mut image = Image::new_uninit(
        Extent3d { width: wide as u32, height: high as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = MIPS as u32;
    image.data = Some(data);
    // After the last clip comes the first again.
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

fn byte(c: f32) -> u8 {
    (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// One frame as it is drawn, row by row in sRGB; places on it are in units from its upper left.
struct Cell(Vec<Vec3>);

const fn rgb(r: f32, g: f32, b: f32) -> Vec3 {
    Vec3::new(r, g, b)
}

fn at(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

const WHITE: Vec3 = rgb(1.0, 1.0, 1.0);
const INK: Vec3 = rgb(0.06, 0.05, 0.09);

/// How far `p` is from the line from `a` to `b`.
fn off_line(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let along = ((p - a).dot(b - a) / (b - a).length_squared().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + (b - a) * along)
}

impl Cell {
    fn new() -> Cell {
        Cell(vec![Vec3::ZERO; CELL.0 * CELL.1])
    }

    /// Every pixel by its place.
    fn fill(&mut self, color: impl Fn(Vec2) -> Vec3) {
        for (k, c) in self.0.iter_mut().enumerate() {
            *c = color((Vec2::new((k % CELL.0) as f32, (k / CELL.0) as f32) + 0.5) / FINE as f32);
        }
    }

    /// From `top` down to `foot`.
    fn sky(&mut self, top: Vec3, foot: Vec3) {
        self.fill(|p| top.lerp(foot, p.y / HIGH));
    }

    /// What lies nearer than nothing by `far`, all of it within `lo` and `hi`.
    fn shape(&mut self, lo: Vec2, hi: Vec2, color: Vec3, alpha: f32, far: impl Fn(Vec2) -> f32) {
        let fine = FINE as f32;
        let span = |lo: f32, hi: f32, n: usize| {
            ((lo * fine - 1.0).max(0.0) as usize)..((hi * fine + 2.0).max(0.0) as usize).min(n)
        };
        for y in span(lo.y, hi.y, CELL.1) {
            for x in span(lo.x, hi.x, CELL.0) {
                let p = (Vec2::new(x as f32, y as f32) + 0.5) / fine;
                let there = (0.5 - far(p) * fine).clamp(0.0, 1.0) * alpha;
                let c = &mut self.0[y * CELL.0 + x];
                *c = c.lerp(color, there);
            }
        }
    }

    fn disc(&mut self, mid: Vec2, r: f32, color: Vec3) {
        self.haze(mid, r, color, 1.0);
    }

    fn haze(&mut self, mid: Vec2, r: f32, color: Vec3, alpha: f32) {
        self.shape(mid - r, mid + r, color, alpha, |p| p.distance(mid) - r);
    }

    /// A line from `a` to `b` with round ends.
    fn limb(&mut self, a: Vec2, b: Vec2, r: f32, color: Vec3) {
        self.shape(a.min(b) - r, a.max(b) + r, color, 1.0, |p| off_line(p, a, b) - r);
    }

    /// A box round `mid`, half as large as `half`, its corners rounded by `r`.
    fn plate(&mut self, mid: Vec2, half: Vec2, r: f32, color: Vec3) {
        self.shape(mid - half, mid + half, color, 1.0, |p| {
            let q = (p - mid).abs() - half + r;
            q.max(Vec2::ZERO).length() + q.max_element().min(0.0) - r
        });
    }

    /// A convex shape, its corners given clockwise as they are seen.
    fn patch(&mut self, corners: &[Vec2], color: Vec3) {
        let lo = corners.iter().copied().fold(Vec2::MAX, Vec2::min);
        let hi = corners.iter().copied().fold(Vec2::MIN, Vec2::max);
        self.shape(lo, hi, color, 1.0, |p| {
            let side = |k: usize| {
                let (a, b) = (corners[k], corners[(k + 1) % corners.len()]);
                (p - a).dot((b - a).perp().normalize_or_zero())
            };
            (0..corners.len()).map(|k| -side(k)).fold(f32::MIN, f32::max)
        });
    }

    /// A heart `r` from its middle to its side.
    fn heart(&mut self, mid: Vec2, r: f32, color: Vec3, alpha: f32) {
        self.shape(mid - r * 1.1, mid + r * 1.2, color, alpha, |p| {
            let p = Vec2::new((p.x - mid.x).abs(), p.y - mid.y) / r;
            let d = p - at(0.47, -0.3);
            let lobe = d.length() - 0.53;
            // Its side leaves the lobe where it touches it.
            let point = ((d.x + d.y) * 0.707 - 0.53).max((d.x - d.y) * 0.707).max(-d.y);
            lobe.min(point) * r
        });
    }
}

/// What lies over every clip: buttons down the right side, hearts that rise from them, who posted it
/// and how far along it is.
fn buttons(c: &mut Cell, t: f32, row: usize) {
    let glow = |k: f32| 0.5 - 0.5 * (k * TAU).cos();
    for k in 0..3 {
        let way = (t + k as f32 / 3.0).fract();
        let sway = ((way * 1.5 + k as f32 * 0.37) * TAU).sin() * 0.45;
        let tint = [rgb(1.0, 0.18, 0.36), rgb(1.0, 0.45, 0.6), rgb(1.0, 0.3, 0.2)][k];
        c.heart(at(7.6 + sway, 9.6 - way * 7.6), 0.55 + 0.4 * way, tint, (3.0 * (1.0 - way)).min(1.0));
    }
    c.heart(at(7.95, 10.9), 0.82 + 0.14 * glow(t * 3.0), rgb(1.0, 0.16, 0.32), 1.0);
    c.plate(at(7.95, 13.0), at(0.75, 0.55), 0.4, WHITE);
    c.patch(&[at(7.5, 13.3), at(8.1, 13.3), at(7.45, 14.0)], WHITE);
    c.patch(&[at(7.9, 14.75), at(8.8, 15.4), at(7.9, 16.05)], WHITE);
    c.limb(at(7.25, 15.75), at(7.9, 15.4), 0.2, WHITE);
    let own = [rgb(1.0, 0.85, 0.2), rgb(0.3, 0.9, 1.0), rgb(1.0, 0.4, 0.3)][row % 3];
    c.disc(at(1.25, 16.7), 0.72, WHITE);
    c.disc(at(1.25, 16.7), 0.55, own);
    c.plate(at(3.6, 16.4), at(1.35, 0.2), 0.2, WHITE);
    c.plate(at(3.2 + 0.4 * (row % 2) as f32, 17.1), at(0.95 + 0.4 * (row % 2) as f32, 0.16), 0.16, WHITE);
    c.plate(at(4.5, 18.3), at(3.9, 0.1), 0.1, rgb(0.45, 0.45, 0.5));
    c.limb(at(0.7, 18.3), at(0.7 + 7.6 * t, 18.3), 0.14, WHITE);
}

/// Somebody dances under the disco's lights.
fn dancer(c: &mut Cell, t: f32) {
    c.sky(rgb(0.35, 0.05, 0.55), rgb(1.0, 0.22, 0.55));
    for (k, tint) in [rgb(0.2, 0.85, 1.0), rgb(1.0, 0.85, 0.25)].into_iter().enumerate() {
        let from = at(2.0 + 5.0 * k as f32, -1.0);
        let to = 4.5 + 2.4 * ((t + 0.5 * k as f32) * TAU).sin();
        let ends = [from + at(0.2, 0.0), at(to + 1.7, 16.5), at(to - 1.7, 16.5), from - at(0.2, 0.0)];
        let mut lit = Cell(c.0.clone());
        lit.patch(&ends, tint);
        c.0.iter_mut().zip(lit.0).for_each(|(a, b)| *a = a.lerp(b, 0.4));
    }
    c.shape(at(0.0, 14.0), at(9.0, 17.6), rgb(0.22, 0.03, 0.35), 1.0, |p| {
        (((p - at(4.2, 15.6)) / at(3.9, 1.2)).length() - 1.0) * 1.5
    });
    let beat = (t * 2.0 * TAU).sin();
    let dip = (t * 4.0 * TAU).cos() * 0.3;
    let hip = at(4.2 + 0.75 * beat, 11.3 + dip);
    let neck = at(4.2 - 0.35 * beat, 7.6 + dip);
    let (skin, coat, legs) = (rgb(1.0, 0.78, 0.6), rgb(1.0, 0.86, 0.1), rgb(0.1, 0.12, 0.35));
    for side in [-1.0, 1.0] {
        let foot = at(4.2 + side * 1.35, 15.5 - 0.7 * (side * beat).max(0.0));
        let knee = at((hip.x + foot.x) / 2.0 + side * (0.55 + 0.3 * dip), (hip.y + foot.y) / 2.0);
        c.limb(hip + at(side * 0.4, 0.0), knee, 0.55, legs);
        c.limb(knee, foot, 0.48, legs);
        c.limb(foot, foot + at(side * 0.5, 0.0), 0.38, WHITE);
    }
    c.limb(hip, neck + at(0.0, 0.6), 1.05, coat);
    for side in [-1.0, 1.0] {
        let up = side * beat;
        let elbow = neck + at(side * 1.9, 0.6 - 0.9 * up);
        let hand = elbow + at(side * 0.5, -1.9 * up - 0.2);
        c.limb(neck + at(side * 0.7, 0.35), elbow, 0.45, coat);
        c.limb(elbow, hand, 0.4, coat);
        c.disc(hand, 0.5, skin);
    }
    let head = neck + at(-0.25 * beat, -1.35);
    c.disc(head, 1.2, skin);
    c.shape(head - 1.35, head + at(1.35, -0.1), rgb(0.15, 0.08, 0.12), 1.0, |p| {
        (p.distance(head) - 1.3).max(p.y - head.y + 0.35)
    });
}

/// A cat in dark glasses nods along and drums with its paws.
fn cat(c: &mut Cell, t: f32) {
    c.sky(rgb(0.05, 0.75, 0.72), rgb(0.55, 0.95, 0.65));
    for k in 0..5 {
        let y = (k as f32 + t) * 4.0 - 1.0;
        c.shape(at(0.0, y - 3.0), at(9.0, y + 3.0), rgb(0.02, 0.62, 0.62), 1.0, |p| {
            (p.y - y - (p.x - 4.5) * 0.35).abs() - 0.75
        });
    }
    let (fur, dark, pale) = (rgb(1.0, 0.58, 0.14), rgb(0.86, 0.38, 0.05), rgb(1.0, 0.93, 0.82));
    let nod = 0.45 * (t * 4.0 * TAU).sin();
    let tilt = 0.5 * (t * 2.0 * TAU).sin();
    let head = at(4.3 + tilt * 0.5, 8.6 + nod);
    c.limb(at(4.3, 12.5), at(4.3, 16.5), 2.3, fur);
    c.limb(at(4.3, 13.2), at(4.3, 16.5), 1.3, pale);
    for side in [-1.0, 1.0] {
        let tip = head + at(side * 2.5, -4.0);
        let mut ear = [head + at(side * 0.7, -2.4), tip, head + at(side * 2.9, -0.8)];
        let mut inner = [head + at(side * 1.2, -2.3), tip + at(-side * 0.1, 0.9), head + at(side * 2.4, -1.2)];
        if side < 0.0 {
            ear.reverse();
            inner.reverse();
        }
        c.patch(&ear, fur);
        c.patch(&inner, rgb(1.0, 0.62, 0.62));
    }
    c.disc(head, 3.0, fur);
    for x in [-0.8, 0.0, 0.8] {
        c.limb(head + at(x, -2.6), head + at(x * 0.8, -1.8), 0.2, dark);
    }
    for side in [-1.0, 1.0] {
        c.disc(head + at(side * 0.7, 1.35), 0.95, pale);
    }
    c.limb(head + at(-2.7, -0.55), head + at(2.7, -0.55), 0.22, INK);
    for side in [-1.0, 1.0] {
        c.plate(head + at(side * 1.3, -0.2), at(1.12, 0.78), 0.4, INK);
        c.limb(head + at(side * 1.3 - 0.5, 0.0), head + at(side * 1.3 - 0.1, -0.6), 0.13, rgb(0.6, 0.8, 1.0));
    }
    c.disc(head + at(0.0, 0.85), 0.35, rgb(0.9, 0.3, 0.35));
    for side in [-1.0, 1.0] {
        let up = (side * (t * 4.0 * TAU).sin()).max(0.0);
        c.disc(at(4.3 + side * 1.8, 15.6 - 1.7 * up), 0.95, pale);
    }
}

/// A tank races into the sunset, its nose up over every bump.
fn tank(c: &mut Cell, t: f32) {
    c.sky(rgb(0.98, 0.35, 0.18), rgb(1.0, 0.82, 0.3));
    c.disc(at(4.5, 6.2), 2.7, rgb(1.0, 0.95, 0.6));
    c.fill_below(rgb(0.72, 0.2, 0.25), |x| 9.6 - 1.1 * ((x / WIDE + t) * TAU).sin());
    c.fill_below(rgb(0.45, 0.12, 0.2), |x| 11.4 - 0.7 * ((x / WIDE + t * 2.0) * TAU).sin());
    c.fill_below(rgb(0.86, 0.6, 0.3), |_| 13.6);
    for k in 0..3 {
        let x = 9.0 - (t * 3.0 + k as f32).rem_euclid(3.0) * 4.5 + 1.0;
        c.limb(at(x, 15.0), at(x + 1.4, 15.0), 0.2, rgb(1.0, 0.85, 0.55));
    }
    let hop = (t * 2.0 * TAU).sin();
    let mid = at(4.0, 12.3 - 0.45 * hop.max(0.0));
    let nose = Vec2::from_angle(-0.13 * (t * 2.0 * TAU + 0.6).sin());
    let on = |x: f32, y: f32| mid + nose.rotate(at(x, y));
    for k in 0..4 {
        let age = (t * 4.0 + k as f32 / 4.0).fract();
        c.haze(at(1.4 - 2.4 * age, 13.4 - 1.4 * age), 0.4 + 1.1 * age, rgb(1.0, 0.92, 0.75), 0.9 * (1.0 - age));
    }
    let (paint, shade) = (rgb(0.2, 0.42, 0.22), rgb(0.11, 0.26, 0.14));
    c.limb(on(0.6, -2.3), on(4.3, -2.75), 0.3, shade);
    c.patch(&[on(-1.5, -3.2), on(0.9, -3.2), on(1.6, -1.5), on(-1.9, -1.5)], paint);
    c.patch(&[on(-2.9, -1.7), on(2.5, -1.7), on(3.2, -0.5), on(-3.2, -0.5)], paint);
    c.limb(on(-2.4, 0.4), on(2.4, 0.4), 0.95, INK);
    for k in 0..4 {
        let hub = on(-2.25 + 1.5 * k as f32, 0.45);
        c.disc(hub, 0.6, rgb(0.55, 0.55, 0.5));
        let spoke = Vec2::from_angle(t * 3.0 * PI) * 0.45;
        c.limb(hub - spoke, hub + spoke, 0.12, INK);
    }
    c.limb(on(-1.3, -3.2), on(-1.3, -5.4), 0.09, INK);
    let wave = 0.35 * (t * 3.0 * TAU).sin();
    c.patch(&[on(-1.35, -4.3), on(-3.4, -5.1 + wave), on(-1.35, -5.4)], rgb(0.95, 0.12, 0.12));
}

/// A great thumb goes up before the rays of a rising sun.
fn thumb(c: &mut Cell, t: f32) {
    let mid = at(4.3, 9.4);
    c.fill(|p| {
        let d = p - mid;
        // A sixteenth of a turn a loop brings the next ray to where this one was.
        let ray = (d.y.atan2(d.x) / TAU * 8.0 + t).rem_euclid(1.0);
        let edge = ((0.25 - (ray - 0.5).abs()) * d.length() * 5.0 + 0.5).clamp(0.0, 1.0);
        rgb(0.85, 0.06, 0.08).lerp(rgb(1.0, 0.75, 0.15), edge)
    });
    let k = 1.0 + 0.09 * (t * 2.0 * TAU).sin();
    let lean = Vec2::from_angle(0.12 * (t * TAU).sin());
    let on = |x: f32, y: f32| mid + lean.rotate(at(x, y)) * k;
    let (skin, line) = (rgb(1.0, 0.86, 0.68), rgb(0.35, 0.05, 0.08));
    for (wide, tint) in [(0.32, line), (0.0, skin)] {
        c.limb(on(-1.0, 0.2), on(0.2, -3.6), 0.85 * k + wide, tint);
        c.limb(on(-1.1, 1.0), on(-0.9, 2.6), 1.3 * k + wide, tint);
        for f in 0..4 {
            let y = 0.0 + 1.08 * f as f32;
            c.limb(on(-0.2, y), on(1.9 - 0.18 * f as f32, y), 0.62 * k + wide, tint);
        }
    }
    for f in 1..4 {
        let y = 1.08 * f as f32 - 0.54;
        c.limb(on(0.2, y), on(2.0, y), 0.09, line);
    }
    c.limb(on(-2.9, 0.2), on(-2.9, 3.4), 0.85 * k, rgb(0.12, 0.3, 0.2));
}

/// Noodles are pulled out of a steaming bowl and let down again.
fn noodles(c: &mut Cell, t: f32) {
    c.sky(rgb(0.16, 0.3, 0.78), rgb(0.3, 0.62, 0.98));
    for k in 0..3 {
        let age = (t + k as f32 / 3.0).fract();
        let x = 2.2 + 2.0 * k as f32 + 0.4 * ((age + 0.2 * k as f32) * TAU).sin();
        c.haze(at(x, 10.0 - 7.5 * age), 0.7 + 0.9 * age, WHITE, 0.55 * (PI * age).sin());
    }
    let lift = 0.5 - 0.5 * (t * TAU).cos();
    let top = 9.6 - 4.2 * lift;
    c.shape(at(0.4, 9.6), at(8.2, 12.6), rgb(0.62, 0.2, 0.08), 1.0, |p| {
        (((p - at(4.3, 11.1)) / at(3.7, 1.2)).length() - 1.0) * 1.6
    });
    for k in 0..7 {
        let x = 2.9 + 0.45 * k as f32;
        let sway = |y: f32| x + 0.18 * (y * 1.6 + k as f32 + t * 2.0 * TAU).sin();
        let mut y = top;
        while y < 11.2 {
            c.limb(
                at(sway(y), y),
                at(sway(y + 0.6), y + 0.6),
                0.2,
                if k % 2 == 0 { rgb(1.0, 0.87, 0.4) } else { rgb(1.0, 0.76, 0.25) },
            );
            y += 0.6;
        }
    }
    c.disc(at(6.6, 11.0), 0.85, WHITE);
    c.disc(at(6.6, 11.0), 0.42, rgb(1.0, 0.65, 0.1));
    for y in [0.0, 0.75] {
        c.limb(at(1.9, top + 0.1 + y * 0.4), at(8.8, top - 2.2 + y), 0.2, rgb(0.35, 0.13, 0.08));
    }
    let bowl = rgb(0.9, 0.13, 0.12);
    c.shape(at(0.2, 11.0), at(8.5, 15.6), bowl, 1.0, |p| {
        (((p - at(4.3, 11.2)) / at(4.0, 4.0)).length() * 4.0 - 4.0)
            .max(11.2 + 0.9 * (1.0 - ((p.x - 4.3) / 4.0).powi(2)).max(0.0).sqrt() - p.y)
    });
    c.plate(at(4.3, 15.4), at(1.7, 0.45), 0.2, bowl * 0.75);
    for k in 0..4 {
        c.disc(at(1.9 + 1.6 * k as f32, 13.2 - 0.25 * ((k as f32 - 1.5).abs() - 1.5)), 0.36, rgb(1.0, 0.9, 0.7));
    }
}

/// A heart beats, and rings go out from it.
fn heart(c: &mut Cell, t: f32) {
    let mid = at(4.3, 9.2);
    let rings = [rgb(0.10, 0.06, 0.32), rgb(0.42, 0.10, 0.62)];
    c.fill(|p| {
        let d = p.distance(mid) / 5.2 - t;
        let edge = (((d.rem_euclid(1.0) - 0.5).abs() - 0.25) * 5.2 * FINE as f32 + 0.5).clamp(0.0, 1.0);
        rings[0].lerp(rings[1], edge)
    });
    // Twice in quick succession, then a rest.
    let beat = |from: f32| (1.0 - (t * 2.0 - from).rem_euclid(1.0) * 3.5).max(0.0);
    let r = 2.9 + 0.75 * beat(0.0).max(0.7 * beat(0.28));
    c.heart(mid, r + 0.35, WHITE, 1.0);
    c.heart(mid, r, rgb(1.0, 0.12, 0.3), 1.0);
    c.disc(mid + at(-0.45, -0.42) * r, r * 0.17, rgb(1.0, 0.65, 0.72));
}

impl Cell {
    /// All below the line that `top` gives.
    fn fill_below(&mut self, color: Vec3, top: impl Fn(f32) -> f32) {
        self.shape(at(0.0, 0.0), at(WIDE, HIGH), color, 1.0, |p| top(p.x) - p.y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every clip runs through and is swiped to the next, the last to the first; a swipe only ever
    /// goes on, and no window reaches further than one clip past the film's end.
    #[test]
    fn a_screen_goes_through_all_clips() {
        let (windows, size) = windows();
        assert_eq!(windows.len(), CLIPS.len() * STOPS);
        let whole = TURN * CLIPS.len() as f32;
        let steps: Vec<usize> = (0..(whole * 60.0) as usize).map(|k| shown(k as f32 / 60.0 + 1e-4)).collect();
        for k in 0..windows.len() {
            assert!(steps.contains(&k), "window {k} is never shown");
        }
        for w in steps.windows(2) {
            assert!(windows[w[1]].y >= windows[w[0]].y, "back from {} to {}", w[0], w[1]);
        }
        assert!(windows.iter().all(|w| w.y + size.y < 1.0 + size.y));
        assert_eq!(shown(whole + 0.01), shown(0.01));
    }

    /// A clip moves from frame to frame, its end no further from its start than any two frames in
    /// between are apart, and no two clips look alike.
    #[test]
    fn clips_move_and_close() {
        let image = film();
        let data = image.data.as_ref().unwrap();
        let wide = CELL.0 * FRAMES;
        let cell = |clip: usize, frame: usize| -> Vec<u8> {
            (0..CELL.1)
                .flat_map(|y| {
                    let at = ((clip * CELL.1 + y) * wide + frame * CELL.0) * 4;
                    data[at..at + CELL.0 * 4].to_vec()
                })
                .collect()
        };
        let apart =
            |a: &[u8], b: &[u8]| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b) as f32).sum::<f32>() / a.len() as f32;
        for clip in 0..CLIPS.len() {
            let frames: Vec<_> = (0..FRAMES).map(|k| cell(clip, k)).collect();
            let steps: Vec<f32> = frames.windows(2).map(|w| apart(&w[0], &w[1])).collect();
            let (least, most) =
                (steps.iter().fold(f32::MAX, |a, &b| a.min(b)), steps.iter().fold(0.0f32, |a, &b| a.max(b)));
            assert!(least > 0.5, "clip {clip} stands still: {least}");
            let close = apart(&frames[FRAMES - 1], &frames[0]);
            assert!(close < most * 1.2, "clip {clip} jumps at its end: {close} against {most}");
            assert!(apart(&frames[0], &cell((clip + 1) % CLIPS.len(), 0)) > 20.0, "clip {clip} looks like the next");
        }
        if let Some(path) = std::env::var_os("G2_FILM") {
            let raw = data[..wide * CELL.1 * CLIPS.len() * 4].to_vec();
            std::fs::write(path, raw).unwrap();
        }
    }
}
