//! Every bridge on every map: how high its deck is, whether the ground beside and under it can be walked,
//! and what its railings do to the ways between the places of that map. One line for each bridge and one for
//! each map, as Markdown tables. Names of random maps may follow.
use g2_sim::nav::{CELL, Grid};
use g2_sim::{Fx, MapDef, Vec2};
use std::collections::BTreeMap;

/// How long the way from `a` to `b` is, if there is one.
fn way(grid: &Grid, a: Vec2, b: Vec2) -> Option<f32> {
    let near = Fx::from_int(6);
    let way = grid.find(a, b, |c| c.at.distance(b) <= near)?;
    let all: Vec<Vec2> = std::iter::once(a).chain(way).collect();
    (*all.last()?).distance(b).le(&near).then(|| all.windows(2).map(|w| w[0].distance(w[1]).to_f32()).sum())
}

/// Places on `map` units go between: starts, supplies, what can be captured, and houses.
fn places(map: &MapDef) -> Vec<Vec2> {
    let fixed = map.spawns.iter().copied().chain(map.supply_piles.iter().map(|p| p.0));
    let all: Vec<Vec2> = fixed.chain(map.tech.iter().map(|t| t.at)).collect();
    if all.len() >= 2 {
        return all;
    }
    // A mission's map: a grid of spots over it.
    let (w, h) = (map.width.floor_int(), map.height.floor_int());
    (1..6).flat_map(|y| (1..6).map(move |x| Vec2::from_int(w * x / 6, h * y / 6))).collect()
}

fn main() {
    let root = g2_maps::vendored_root();
    let mut names: Vec<String> = g2_maps::catalogue(&root).into_iter().map(|e| e.name).collect();
    names.extend(std::env::args().skip(1));
    let (mut bridges, mut maps) = (Vec::new(), Vec::new());
    for name in names {
        let Ok(file) = g2_maps::load_file_named(&root, &name) else { continue };
        if file.bridges.is_empty() {
            continue;
        }
        let def = file.to_map_def(&name);
        let (w, h) = Grid::dims(def.width, def.height);
        let (per, wh) = (g2_maps::SAGE_PER_WORLD as f32, def.height.to_f32());
        let mut count: BTreeMap<u32, u8> = BTreeMap::new();
        def.bridges.iter().flat_map(|b| &b.cells).for_each(|&c| *count.entry(c).or_default() += 1);
        let crossing = count.values().filter(|&&c| c > 1).count();
        for (k, (b, road)) in def.bridges.iter().zip(&file.bridges).enumerate() {
            let len = b.a.distance(b.b).to_f32();
            let (a, z) = (glam(b.a), glam(b.b));
            let (dx, dy) = ((z.0 - a.0) / len, (z.1 - a.1) / len);
            let (mut low, mut high, mut open, mut top) = (0, 0, 0, 0f32);
            for &c in &b.cells {
                let (x, y) = (c as usize % w, c as usize / w);
                let (px, py) = ((x as i64 * CELL + 1) as f32, (y as i64 * CELL + 1) as f32);
                let (sx, sy) = (px * per, (wh - py) * per);
                let clear = file.deck_of(road, sx, sy).unwrap_or_default() - file.height_at(sx, sy);
                top = top.max(clear);
                let along = (px - a.0) * dx + (py - a.1) * dy;
                if along < 2.0 || along > len - 2.0 {
                    continue;
                }
                if b.gap.binary_search(&c).is_err() {
                    *(if clear < 10.0 { &mut low } else { &mut high }) += 1;
                }
                let beside = [(x + 1, y), (x.wrapping_sub(1), y), (x, y + 1), (x, y.wrapping_sub(1))];
                let free =
                    |&(x, y): &(usize, usize)| x < w && y < h && !def.decks[y * w + x] && !def.terrain[y * w + x];
                open += usize::from(beside.iter().any(free));
            }
            let (dry, wet) = (low + high, b.gap.len());
            bridges.push(format!(
                "| {name} | {k} {} | {len:.0} × {:.0} | {top:.0} | {wet} | {dry} ({high}) | {open} |",
                road.name,
                b.width.to_f32(),
            ));
        }
        // As it was, as it is, and with the railings but no way under.
        let before = Grid::new(def.width, def.height, &[], &def.terrain);
        let now = Grid::of_map(&def, &[]);
        let solid = Grid::of_map(&MapDef { heights: Default::default(), ..def.clone() }, &[]);
        let places: Vec<Vec2> = places(&def).into_iter().map(|p| before.free_point(p)).collect();
        let (mut pairs, mut cut, mut split, mut longer, mut shorter) = (0, 0, 0, 0, 0);
        let (mut most, mut least) = (1f32, 1f32);
        let mut across = Vec::new();
        for (i, &p) in places.iter().enumerate() {
            for (j, &q) in places.iter().enumerate().skip(i + 1) {
                let Some(was) = way(&before, p, q) else { continue };
                pairs += 1;
                split += usize::from(way(&solid, p, q).is_none());
                let Some(is) = way(&now, p, q) else {
                    cut += 1;
                    across.push(format!("{i}–{j}"));
                    continue;
                };
                (most, least) = (most.max(is / was), least.min(is / was));
                longer += usize::from(is > was * 1.03);
                shorter += usize::from(is < was * 0.97);
            }
        }
        maps.push(format!(
            "| {name} | {} | {crossing} | {pairs} | {split} | {cut} {} | {longer} (×{most:.2}) | {shorter} (×{least:.2}) |",
            def.bridges.len(),
            across.join(" "),
        ));
    }
    println!(
        "| map | bridge | size | highest, SAGE units over ground | cells over water or cliff | over dry ground (≥ 10 high) | cells with an open side |"
    );
    println!("|---|---|---|---|---|---|---|\n{}\n", bridges.join("\n"));
    println!(
        "| map | bridges | cells two share | ways between places | gone with sides only | gone now | longer now | shorter now |"
    );
    println!("|---|---|---|---|---|---|---|---|\n{}", maps.join("\n"));
}

fn glam(p: Vec2) -> (f32, f32) {
    (p.x.to_f32(), p.y.to_f32())
}
