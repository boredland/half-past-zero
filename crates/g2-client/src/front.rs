//! What the menus draw beyond plain UI: the imported alpha's general portraits when there is
//! an import, and a preview image of each skirmish map.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use g2_sim::{Faction, GeneralId};

/// The alpha general whose picture each of ours is shown with, by what they are known for.
fn alpha_general(name: &str) -> Option<&'static str> {
    Some(match name {
        "Zenith" => "EG_ExperimentalWeapons_01",
        "Prism" => "EG_Railgun_01",
        "Skyhammer" => "EG_Airforce_01",
        "Iron Tide" => "AG_Tank_01",
        "Ten Thousand" => "AG_Espionage_01",
        "Critical Mass" => "AG_Atomic_01",
        "Green Wind" => "GG_Toxin_01",
        "Mirage" => "GG_Marauder_01",
        "Short Fuse" => "GG_Engineer_01",
        _ => return None,
    })
}

/// The faction's "basic" general, shown when a slot has no general.
fn basic(faction: Faction) -> &'static str {
    match faction {
        Faction::Eu => "EG_Basic_01",
        Faction::Apa => "AG_Basic_01",
        // The alpha has no fourth side.
        Faction::Gla | Faction::Aoc => "GG_Basic_01",
    }
}

fn general_key(faction: Faction, general: Option<GeneralId>) -> &'static str {
    general.and_then(|g| alpha_general(g2_rules::rules().general(g).name)).unwrap_or_else(|| basic(faction))
}

/// The general's half-length portrait (`UserPortraits`), for the large tiles.
pub fn portrait(faction: Faction, general: Option<GeneralId>) -> String {
    format!("UserPortraits/{}_UP", general_key(faction, general))
}

/// A preview of skirmish map `name`: the map's own preview (`<name>.tga` beside an official
/// map, the picture the original game showed) or, for a map without one, a top-down sketch of
/// its terrain, resources and starts. `None` when the map can't be read.
pub fn map_preview(name: &str) -> Option<Image> {
    if let Some((_, folder)) = name.split_once(':')
        && let Some(entry) = g2_maps::catalogue(&g2_maps::vendored_root()).into_iter().find(|e| e.name == name)
    {
        let tga = entry.path.with_file_name(format!("{folder}.tga"));
        if let Some(image) = g2_maps::files::read(&tga).ok().and_then(|b| decode_tga(&b)) {
            return Some(image);
        }
    }
    if crate::sketch::is_random(name) {
        return g2_maps::load_file_named(&g2_maps::vendored_root(), name).ok().map(|file| miniature(&file));
    }
    let map = g2_maps::resolve(name).ok()?;
    Some(sketch(&map))
}

/// Where on that preview the map's starts are, from its top left corner, both sides 1 long.
pub fn map_starts(name: &str) -> Vec<bevy::math::Vec2> {
    g2_maps::resolve(name).map(|map| starts_of(&map)).unwrap_or_default()
}

pub fn starts_of(map: &g2_sim::MapDef) -> Vec<bevy::math::Vec2> {
    let (w, h) = (map.width.to_f32(), map.height.to_f32());
    map.spawns.iter().map(|p| bevy::math::Vec2::new(p.x.to_f32() / w, p.y.to_f32() / h)).collect()
}

/// Uncompressed or run-length 24/32-bit true-colour TGA (what the official map previews are),
/// as an sRGB image, top row first. Anything else is `None`.
fn decode_tga(b: &[u8]) -> Option<Image> {
    let (id_len, cmap, kind) = (*b.first()? as usize, *b.get(1)?, *b.get(2)?);
    let (w, h) =
        (u16::from_le_bytes([*b.get(12)?, *b.get(13)?]) as u32, u16::from_le_bytes([*b.get(14)?, *b.get(15)?]) as u32);
    let (bpp, desc) = (*b.get(16)? as usize, *b.get(17)?);
    if cmap != 0 || !matches!(kind, 2 | 10) || !matches!(bpp, 24 | 32) || w == 0 || h == 0 {
        return None;
    }
    let px = bpp / 8;
    let mut src = b.get(18 + id_len..)?;
    let n = (w * h) as usize;
    let mut pixels: Vec<[u8; 4]> = Vec::with_capacity(n);
    let read = |s: &[u8]| [s[2], s[1], s[0], if px == 4 { s[3] } else { 255 }];
    while pixels.len() < n {
        if kind == 2 {
            pixels.push(read(src.get(..px)?));
            src = &src[px..];
        } else {
            let head = *src.first()?;
            let count = (head & 0x7f) as usize + 1;
            src = &src[1..];
            if head & 0x80 != 0 {
                let p = read(src.get(..px)?);
                src = &src[px..];
                pixels.extend(std::iter::repeat_n(p, count));
            } else {
                for _ in 0..count {
                    pixels.push(read(src.get(..px)?));
                    src = &src[px..];
                }
            }
        }
    }
    pixels.truncate(n);
    // Bottom-up unless the descriptor's top-left bit says otherwise.
    let top_first = desc & 0x20 != 0;
    let mut data = Vec::with_capacity(n * 4);
    for y in 0..h {
        let row = if top_first { y } else { h - 1 - y };
        for x in 0..w {
            data.extend_from_slice(&pixels[(row * w + x) as usize]);
        }
    }
    Some(finish(w, h, data))
}

/// A top-down sketch of `map` for maps without a preview of their own: dry ground with
/// impassable cells dark, supply piles light, oil wells black, and each start a ring.
fn sketch(map: &g2_sim::MapDef) -> Image {
    const N: u32 = 128;
    let (mw, mh) = (map.width.to_f32(), map.height.to_f32());
    let (gw, gh) = g2_sim::nav::Grid::dims(map.width, map.height);
    let mut data = Vec::with_capacity((N * N * 4) as usize);
    for y in 0..N {
        for x in 0..N {
            let (wx, wy) = ((x as f32 + 0.5) / N as f32 * mw, (y as f32 + 0.5) / N as f32 * mh);
            let n = crate::terrain::fbm(wx * 0.02, wy * 0.02, 3, 7);
            let mut c = [0.53 + n * 0.1, 0.42 + n * 0.08, 0.26 + n * 0.05];
            let cell = (wy as usize / g2_sim::nav::CELL as usize).min(gh - 1) * gw
                + (wx as usize / g2_sim::nav::CELL as usize).min(gw - 1);
            if map.terrain.get(cell).copied().unwrap_or(false) {
                c = [0.22, 0.19, 0.15];
            }
            let near = |p: g2_sim::Vec2, r: f32| (p.x.to_f32() - wx).hypot(p.y.to_f32() - wy) < r;
            if map.supply_piles.iter().any(|&(p, _)| near(p, 6.0)) {
                c = [0.85, 0.82, 0.70];
            }
            if map.tech.iter().any(|t| near(t.at, 5.0)) {
                c = [0.05, 0.05, 0.05];
            }
            if map.spawns.iter().any(|&p| near(p, 12.0) && !near(p, 9.0)) {
                c = [0.95, 0.95, 0.95];
            }
            data.extend_from_slice(&[(c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8, 255]);
        }
    }
    finish(N, N, data)
}

/// What marks the supplies on a `miniature`.
pub const SUPPLIES: [u8; 3] = [255, 214, 84];

/// A random map from above, small: its ground in its own colours, lit from the north-west so that the
/// cliffs show, with water, roads, bridges, supplies, buildings to capture and the starts.
pub fn miniature(file: &g2_maps::MapFile) -> Image {
    const N: usize = 256;
    let Some(map) = file.made.as_deref() else { return sketch(&file.to_map_def("")) };
    let (mw, mh) = (map.width.to_f32(), map.height.to_f32());
    let sage = g2_maps::SAGE_PER_WORLD as f32;
    let (sx, sy) = (mw * sage / N as f32, mh * sage / N as f32);
    // The map files count from the bottom up.
    let spot = |x: usize, y: usize| ((x as f32 + 0.5) * sx, (N as f32 - y as f32 - 0.5) * sy);
    let mut colours: Vec<Vec3> = Vec::with_capacity(N * N);
    for y in 0..N {
        for x in 0..N {
            let (px, py) = spot(x, y);
            let (i, j) = ((px / 10.0) as u32 + file.border, (py / 10.0) as u32 + file.border);
            let ground = crate::terrain::ground_tone(file.texture_class(i, j).unwrap_or(""));
            let at = |dx: f32, dy: f32| file.height_at(px + dx, py + dy);
            let slope = (at(8.0, -8.0) - at(-8.0, 8.0)) / 16.0;
            let wet = map.wet(g2_sim::Vec2::new(near(px / sage), near(mh - py / sage)));
            colours.push(if wet {
                Vec3::new(0.16, 0.38, 0.47)
            } else {
                ground * (0.86 - slope * 0.5).clamp(0.4, 1.15)
            });
        }
    }
    let mut line = |a: (f32, f32), b: (f32, f32), half: f32, colour: Vec3| {
        let to = |p: (f32, f32)| Vec2::new(p.0 / sx, N as f32 - p.1 / sy);
        let (a, b) = (to(a), to(b));
        let (low, high) = (a.min(b) - half - 1.0, a.max(b) + half + 1.0);
        let inside = |v: f32| v.clamp(0.0, N as f32 - 1.0) as usize;
        for y in inside(low.y)..=inside(high.y) {
            for x in inside(low.x)..=inside(high.x) {
                let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - a;
                let along = (p.dot(b - a) / (b - a).length_squared().max(0.01)).clamp(0.0, 1.0);
                let cover = (half + 0.5 - p.distance((b - a) * along)).clamp(0.0, 1.0);
                let c = &mut colours[y * N + x];
                *c = c.lerp(colour, cover);
            }
        }
    };
    for road in file.roads() {
        let paved = road.name.starts_with("TwoLane");
        line(road.a, road.b, 1.0, if paved { Vec3::new(0.50, 0.48, 0.43) } else { Vec3::new(0.80, 0.64, 0.38) });
    }
    for bridge in &file.bridges {
        line(bridge.a, bridge.b, 3.6, Vec3::new(0.14, 0.14, 0.14));
        line(bridge.a, bridge.b, 2.2, Vec3::new(0.78, 0.76, 0.72));
    }
    let mut data: Vec<u8> = Vec::with_capacity(N * N * 4);
    for c in colours {
        data.extend(c.to_array().map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8));
        data.push(255);
    }
    // Marks with a dark edge, or they drown in the ground.
    let mut mark = |p: g2_sim::Vec2, shape: &dyn Fn(Vec2) -> Option<[u8; 3]>| {
        let middle = Vec2::new(p.x.to_f32() / mw, p.y.to_f32() / mh) * N as f32;
        for dy in -12..=12 {
            for dx in -12..=12 {
                let at = middle.floor() + Vec2::new(dx as f32, dy as f32);
                if at.min_element() >= 0.0
                    && at.max_element() < N as f32
                    && let Some(c) = shape(Vec2::new(dx as f32, dy as f32))
                {
                    let i = (at.y as usize * N + at.x as usize) * 4;
                    data[i..i + 3].copy_from_slice(&c);
                }
            }
        }
    };
    let square = |inner: f32, c: [u8; 3]| {
        move |d: Vec2| {
            let far = d.abs().max_element();
            (far <= inner + 1.0).then_some(if far <= inner { c } else { [20, 20, 20] })
        }
    };
    map.tech.iter().for_each(|t| mark(t.at, &square(3.0, [120, 190, 235])));
    map.supply_piles.iter().for_each(|&(p, _)| mark(p, &square(2.0, SUPPLIES)));
    let ring = |d: Vec2| match d.length() {
        r if r < 5.0 || r > 9.5 => None,
        r if r < 6.0 || r > 8.5 => Some([20, 20, 20]),
        _ => Some([245, 245, 245]),
    };
    map.spawns.iter().for_each(|&p| mark(p, &ring));
    finish(N as u32, N as u32, data)
}

/// For looking something up in the picture's own resolution.
fn near(v: f32) -> g2_sim::Fx {
    g2_sim::Fx::from_ratio((v * 64.0) as i64, 64)
}

fn finish(w: u32, h: u32, data: Vec<u8>) -> Image {
    let mut image = Image::new(
        Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every general maps to a portrait the alpha ships (checked against the archived install
    /// when it is present; skipped otherwise).
    #[test]
    fn every_general_has_an_alpha_portrait() {
        let Some(dir) = std::env::var_os("G2_ALPHA_DIR") else { return };
        let images = std::path::Path::new(&dir).join("UTFWinAssets/images");
        let rules = g2_rules::rules();
        let generals = (0..rules.generals.len()).map(|i| GeneralId(i as u16));
        for (f, g) in generals.map(|g| (rules.general(g).faction, Some(g))).chain(Faction::ALL.map(|f| (f, None))) {
            let rel = portrait(f, g);
            assert!(images.join(format!("{rel}.png")).is_file(), "{f:?} {g:?}: no {rel}.png");
        }
    }

    /// An official map's preview is its own TGA, decoded the right way up; Crater Ridge, which
    /// has none, gets a sketch.
    #[test]
    fn map_previews_load() {
        let tga = map_preview("zh:Tournament Desert").expect("an official preview");
        assert_eq!(tga.texture_descriptor.size.width, 128);
        let sketch = map_preview("Crater Ridge").expect("a sketch");
        assert_eq!(sketch.texture_descriptor.size.width, 128);
    }
}
