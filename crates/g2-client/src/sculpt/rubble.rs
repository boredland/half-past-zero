//! Buildings that fall apart (`fx/collapse.rs`): a finished model cut along jagged lines into
//! chunks, each with the way it comes down. It is cut once, when the model is made for a match, so
//! that a kill only has to put the chunks where the building was.
//!
//! Where to cut, and how each chunk goes, is said a building at a time (`COLLAPSES`), as a factory
//! hall, a cooling tower and a tent have nothing in common there. The rest is worked out here: the
//! broken edges, the backs of walls that nobody saw before, and how deep a chunk settles, so that
//! what lies about never stands higher than `HIGH`.
//!
//! Everything but the owner's colour is folded into one material, so a chunk is one draw or two and
//! a building in ruins costs less than it did standing.

use super::tanks::v;
use super::yard::G;
use super::*;
use crate::fx::collapse::Way;

/// As high as rubble may lie, in drawn metres: a tank on it is seen as well as on the plain slabs
/// other wrecks leave.
pub const HIGH: f32 = 0.95;

/// How far a line of breakage strays, and the longest edge a face is left with along one, so that
/// it has corners to stray with; the plainer shape for far off gets fewer.
const JAGGED: f32 = 0.55;
const LONGEST: [f32; 2] = [1.7, 3.6];
/// Faces no longer than this either way aren't worth breaking.
const SMALL: f32 = 1.0;
/// Solids thinner than twice this are cut through and left at that; what is thicker is a shell and
/// gets a back.
const SHELL: f32 = 0.4;

/// How a building comes apart.
struct Plan {
    /// What its walls are made of, seen where they broke.
    core: Vec3,
    /// How thick they are.
    thick: f32,
    /// Its slab sinks by this much, so that the scorch lies over it.
    pad: f32,
    cuts: Vec<Cut>,
    heap: Heap,
}

/// One chunk: what lies in any of these convex spaces and in none of an earlier chunk's.
struct Cut {
    spaces: Vec<Vec<Plane>>,
    go: Go,
    thick: Option<f32>,
}

/// The side of a plane where `normal · p < at`.
#[derive(Clone, Copy)]
struct Plane {
    normal: Vec3,
    at: f32,
}

/// How a chunk goes, after `lag` seconds.
#[derive(Clone, Copy)]
enum Go {
    /// It tips over the foot of its side toward `toward`, an angle from `+Z` to `+X`. What stands
    /// on another goes with it, bent at `joint`.
    Tip { lag: f32, toward: f32, joint: Option<f32> },
    /// It drops, drifting by `to` and turning by `turn`; what was at height `deck` ends just over
    /// the ground, pressed to `flat` of its height.
    Drop { lag: f32, to: (f32, f32), turn: Vec3, deck: Option<f32>, flat: f32 },
    /// Cloth: the air goes out of it.
    Slump { lag: f32, to: (f32, f32) },
    /// It is pressed down to `to` of its height where it stands.
    Crush { lag: f32, to: f32 },
}

/// The broken bits that show as the dust clears: how many, how far out from the middle, and of
/// what colours.
struct Heap {
    n: u32,
    from: f32,
    reach: f32,
    lag: f32,
    /// How high the lowest of them lie, over what came down first.
    over: f32,
    tints: Vec<Vec3>,
}

/// A building's chunks, at the size it is drawn at its model's own radius.
pub struct Fall {
    pub chunks: Vec<Chunk>,
}

pub struct Chunk {
    pub way: Way,
    /// The point its meshes are laid out about.
    pub hub: Vec3,
    /// The box it comes to rest in.
    pub rest: (Vec3, Vec3),
    /// Its meshes, near and far, and whether they are in the owner's colour.
    pub meshes: Vec<(bool, [Mesh; 2])>,
}

/// Works out the plan of one building.
type Planned = fn() -> Plan;

/// The buildings that come apart; the others leave a few plain slabs (`view::spawn_wreck`).
const COLLAPSES: &[(&str, Planned)] =
    &[("EU War Factory", eu_war_factory), ("APA Power Plant", apa_power_plant), ("GLA Barracks", gla_barracks)];

/// Whether the building called `name` does.
pub fn falls(name: &str) -> bool {
    COLLAPSES.iter().any(|c| c.0 == name)
}

/// The chunks of `built`, the model called `name`, under `snow`, near and far.
pub(super) fn fall(name: &str, faction: Option<Faction>, built: &Built, snow: Option<[&Shape; 2]>) -> Option<Fall> {
    let plan = COLLAPSES.iter().find(|c| c.0 == name)?.1();
    let near = built.near.iter().map(|p| (p.slot, &p.shape)).chain(snow.map(|s| (Slot::Matte, s[0])));
    let far = built.near.iter().zip(&built.far).map(|(p, s)| (p.slot, s)).chain(snow.map(|s| (Slot::Matte, s[1])));
    let (near, far) = (carve(&plan, faction, near, LONGEST[0]), carve(&plan, faction, far, LONGEST[1]));
    let slab = 0..=plan.cuts.len();
    let mut chunks: Vec<Chunk> = slab.zip(near).zip(far).filter_map(|((k, n), f)| chunk(&plan, k, n, f)).collect();
    chunks.push(heap(&plan));
    Some(Fall { chunks })
}

/// What was cut out for one chunk: its outside in one material, the owner's colour, and the backs and
/// broken edges.
#[derive(Default)]
struct Sheets {
    plain: Shape,
    team: Shape,
    back: Shape,
}

fn chunk(plan: &Plan, k: usize, near: Sheets, far: Sheets) -> Option<Chunk> {
    if near.plain.pos.is_empty() && near.team.pos.is_empty() {
        return None;
    }
    // The plainer shape says as well how far it reaches.
    let pos: Vec<Vec3> = [&far.plain, &far.team].into_iter().flat_map(|s| &s.pos).copied().collect();
    let (way, hub) = match plan.cuts.get(k) {
        Some(cut) => settle(cut.go, &pos),
        None => (Way::Stay { by: plan.pad }, Vec3::ZERO),
    };
    let end = way.pose(hub, f32::MAX);
    let rest = edges(pos.iter().map(|p| end.transform_point(*p - hub)));
    let mut meshes = Vec::new();
    // The plainer backs do for both: they are flat, dark and seldom seen from near by.
    let [mut a, mut b] = [near.plain, far.plain];
    a.join(&far.back);
    b.join(&far.back);
    for (team, near, far) in [(false, a, b), (true, near.team, far.team)] {
        if !near.pos.is_empty() {
            meshes.push((team, [near, far].map(|s| s.mesh(hub, Vec3::ONE))));
        }
    }
    Some(Chunk { way, hub, rest, meshes })
}

/// The box around `pos`.
fn edges(pos: impl Iterator<Item = Vec3>) -> (Vec3, Vec3) {
    pos.fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)))
}

/// `go` for a chunk with corners at `pos`: about which point, and how deep it has to settle to lie no
/// higher than it may.
fn settle(go: Go, pos: &[Vec3]) -> (Way, Vec3) {
    let (lo, hi) = edges(pos.iter().copied());
    let mid = (lo + hi) / 2.0;
    // From where to where it reaches, pressed to `flat` and turned about a point.
    let span = |turn: Quat, about: Vec3, flat: f32| {
        let (lo, hi) = edges(pos.iter().map(|p| turn * ((*p - about) * Vec3::new(1.0, flat, 1.0))));
        (lo.y, hi.y)
    };
    match go {
        Go::Tip { lag, toward, joint } => {
            let to = Vec3::new(toward.sin(), 0.0, toward.cos());
            let half = (hi - lo) / 2.0;
            // The edge it goes over: where the way out of the middle leaves its box.
            let reach = (half.x / to.x.abs().max(1e-4)).min(half.z / to.z.abs().max(1e-4));
            let foot = joint.map_or(lo.y, |_| 0.3);
            let hinge = (mid + to * reach).with_y(foot);
            let flat = Quat::from_axis_angle(Vec3::Y.cross(to), PI / 2.0);
            let sunk = (span(flat, hinge, 1.0).1 + hinge.y - HIGH).max(0.0);
            let bend = joint.map(|y| hinge.with_y(y));
            (Way::Tip { lag, hinge, axis: Vec3::Y.cross(to), high: hi.y - foot, sunk, bend }, mid.with_y(lo.y))
        }
        Go::Drop { lag, to, turn, deck, flat } => {
            let hub = mid.with_y(deck.unwrap_or(mid.y));
            let (mut turn, mut flat) = (turn, flat);
            let over = 0.42;
            // What still stands on a deck is pressed as flat and turned as little as it takes.
            while deck.is_some() && flat > 0.1 && over + span(Quat::from_scaled_axis(turn), hub, flat).1 > HIGH * 1.4 {
                (turn, flat) = (turn * 0.93, flat * 0.93);
            }
            let (low, top) = span(Quat::from_scaled_axis(turn), hub, flat);
            let y = if deck.is_some() { over } else { (-low).min(HIGH - top) };
            let to = Vec3::new(to.0, y - hub.y, to.1);
            (Way::Drop { lag, to, turn, flat }, hub)
        }
        Go::Slump { lag, to } => {
            let flat = (HIGH * 0.42 / (hi.y - lo.y)).min(0.3);
            (Way::Slump { lag, to: Vec3::new(to.0, 0.0, to.1), flat }, mid.with_y(lo.y))
        }
        Go::Crush { lag, to } => {
            (Way::Crush { lag, to: to.min((HIGH * 1.4 - lo.y) / (hi.y - lo.y)) }, mid.with_y(lo.y))
        }
    }
}

impl Shape {
    /// Takes in the triangles of `other`.
    fn join(&mut self, other: &Shape) {
        let n = self.pos.len() as u32;
        self.pos.extend(&other.pos);
        self.normal.extend(&other.normal);
        self.uv.extend(&other.uv);
        self.run.extend(&other.run);
        self.color.extend(&other.color);
        self.index.extend(other.index.iter().map(|i| i + n));
    }

    fn add(&mut self, c: &Corner) -> u32 {
        self.pos.push(c.at);
        self.normal.push(c.normal);
        self.uv.push(c.uv);
        self.run.push(c.run);
        self.color.push(c.color);
        self.pos.len() as u32 - 1
    }
}

#[derive(Clone, Copy)]
struct Corner {
    at: Vec3,
    normal: Vec3,
    uv: Vec2,
    run: [Vec3; 2],
    color: Vec3,
    /// How far lines of breakage stray here.
    stray: f32,
    /// Half the thinnest side of the solid it is on.
    bulk: f32,
    /// Which planes cut it out, a bit each.
    cut: u128,
    /// Its number in the shape it is from, unless it is new.
    from: Option<u32>,
}

impl Corner {
    fn to(&self, o: &Corner, t: f32) -> Corner {
        Corner {
            at: self.at.lerp(o.at, t),
            normal: self.normal.lerp(o.normal, t).normalize_or(self.normal),
            uv: self.uv.lerp(o.uv, t),
            run: self.run,
            color: self.color.lerp(o.color, t),
            stray: self.stray + (o.stray - self.stray) * t,
            bulk: self.bulk,
            cut: self.cut & o.cut,
            from: None,
        }
    }

    /// How far beyond `p` it is; less than nothing within.
    fn beyond(&self, p: &Plane) -> f32 {
        p.normal.dot(self.at) - p.at + self.stray
    }
}

/// Parts the convex `face` along `p`, the `bit`th plane of all: what is within it and what is beyond.
fn part(face: &[Corner], p: &Plane, bit: u32) -> [Vec<Corner>; 2] {
    let (mut within, mut beyond) = (Vec::with_capacity(face.len() + 1), Vec::with_capacity(face.len() + 1));
    for (k, a) in face.iter().enumerate() {
        let b = &face[(k + 1) % face.len()];
        let (da, db) = (a.beyond(p), b.beyond(p));
        if da <= 0.0 { &mut within } else { &mut beyond }.push(*a);
        if (da <= 0.0) != (db <= 0.0) {
            let mut c = a.to(b, da / (da - db));
            c.cut |= 1 << (bit % 128);
            within.push(c);
            beyond.push(c);
        }
    }
    [within, beyond]
}

/// `shapes` dealt out to the chunks of `plan`, the last being what is left.
fn carve<'a>(
    plan: &Plan,
    faction: Option<Faction>,
    shapes: impl Iterator<Item = (Slot, &'a Shape)>,
    longest: f32,
) -> Vec<Sheets> {
    let mut out: Vec<Sheets> = (0..=plan.cuts.len()).map(|_| Sheets::default()).collect();
    // Every space with its chunk and the number of its first plane.
    let mut bit = 0;
    let mut spaces: Vec<(usize, &[Plane], u32)> = Vec::new();
    for (k, planes) in plan.cuts.iter().enumerate().flat_map(|(k, c)| c.spaces.iter().map(move |s| (k, s))) {
        spaces.push((k, planes, bit));
        bit += planes.len() as u32;
    }
    for (slot, shape) in shapes {
        // On the others the colour of a vertex multiplies the slot's own.
        let own = matches!(slot, Slot::Paint | Slot::Metal | Slot::Matte | Slot::Glass | Slot::Team);
        let tone = crate::models::color(faction, slot).to_linear();
        let tone = match slot {
            // The lights go out.
            Slot::Glow => rgb(0.10, 0.11, 0.12),
            _ if own => Vec3::ONE,
            _ => Vec3::new(tone.red, tone.green, tone.blue),
        };
        let corner = |i: u32| {
            let k = i as usize;
            let at = shape.pos[k];
            let soot = 0.88 - 0.6 * ((noise3(at * 0.45 + 5.0) - 0.28) * 2.4).clamp(0.0, 1.0);
            Corner {
                at,
                normal: shape.normal[k],
                uv: shape.uv[k],
                run: shape.run[k],
                color: shape.color[k] * tone * if slot == Slot::Team { 1.0 } else { soot },
                stray: (noise3(at * 1.7 + 11.0) - 0.5) * JAGGED,
                bulk: shape.bulk.get(k).copied().unwrap_or(0.0),
                cut: 0,
                from: Some(i),
            }
        };
        let corners: Vec<Corner> = (0..shape.pos.len() as u32).map(corner).collect();
        // Where each corner went, by chunk.
        let mut place: BTreeMap<(usize, u32), u32> = BTreeMap::new();
        let mut give = |chunk: usize, face: &[Corner]| {
            // The slab lies bare in the end, so it takes the most soot.
            let bare = if chunk == plan.cuts.len() { 0.78 } else { 1.0 };
            let charred = |c: &Corner| Corner { color: c.color * bare, ..*c };
            let sheets = &mut out[chunk];
            let to = if slot == Slot::Team { &mut sheets.team } else { &mut sheets.plain };
            let i: Vec<u32> = face
                .iter()
                .map(|c| match c.from {
                    Some(from) => *place.entry((chunk, from)).or_insert_with(|| to.add(&charred(c))),
                    None => to.add(&charred(c)),
                })
                .collect();
            to.index.extend((1..i.len() - 1).flat_map(|k| [i[0], i[k], i[k + 1]]));
            let cut = plan.cuts.get(chunk).filter(|c| !matches!(c.go, Go::Crush { .. } | Go::Slump { .. }));
            if let Some(cut) = cut {
                back(&mut sheets.back, face, plan, cut.thick.unwrap_or(plan.thick));
            }
        };
        let mut todo: Vec<(Vec<Corner>, usize)> = Vec::new();
        for t in shape.index.as_chunks::<3>().0 {
            todo.push((t.map(|i| corners[i as usize]).to_vec(), 0));
            'faces: while let Some((face, from)) = todo.pop() {
                // Small ones go whole to where their middle is.
                if (0..face.len()).all(|k| face[k].at.distance(face[(k + 1) % face.len()].at) < SMALL) {
                    let mid = face.iter().map(|c| c.at).sum::<Vec3>() / face.len() as f32;
                    let within = |s: &&(usize, &[Plane], u32)| s.1.iter().all(|p| p.normal.dot(mid) < p.at);
                    let chunk = spaces.iter().skip(from).find(within).map_or(plan.cuts.len(), |s| s.0);
                    give(chunk, &face);
                    continue;
                }
                for (n, &(chunk, planes, bit)) in spaces.iter().enumerate().skip(from) {
                    let mut crossed = false;
                    let mut out = false;
                    for p in planes {
                        let beyond = face.iter().filter(|c| c.beyond(p) > 0.0).count();
                        out |= beyond == face.len();
                        crossed |= beyond > 0;
                    }
                    if out {
                        continue;
                    }
                    if !crossed {
                        give(chunk, &face);
                        continue 'faces;
                    }
                    let mut inner = face.clone();
                    let mut rest = Vec::new();
                    for (j, p) in planes.iter().enumerate() {
                        let [within, beyond] = part(&inner, p, bit + j as u32);
                        if beyond.len() > 2 {
                            rest.push((beyond, n + 1));
                        }
                        inner = within;
                        if inner.len() < 3 {
                            break;
                        }
                    }
                    if inner.len() < 3 {
                        // They don't meet after all.
                        continue;
                    }
                    if let Some(halves) = halved(&face, longest) {
                        todo.extend(halves.map(|h| (h, n)));
                        continue 'faces;
                    }
                    give(chunk, &inner);
                    todo.extend(rest);
                    continue 'faces;
                }
                give(plan.cuts.len(), &face);
            }
        }
    }
    out
}

/// The triangle `face` in two if its longest edge is too long to break along.
fn halved(face: &[Corner], longest: f32) -> Option<[Vec<Corner>; 2]> {
    let &[a, b, c] = face else { return None };
    let edges = [(a, b, c), (b, c, a), (c, a, b)];
    let (a, b, c) = edges.into_iter().max_by(|x, y| x.0.at.distance(x.1.at).total_cmp(&y.0.at.distance(y.1.at)))?;
    if a.at.distance(b.at) < longest {
        return None;
    }
    let mut mid = a.to(&b, 0.5);
    mid.stray = (noise3(mid.at * 1.7 + 11.0) - 0.5) * JAGGED;
    Some([vec![a, mid, c], vec![mid, b, c]])
}

/// The back of `face`, if it is part of something thick, and the edge where it broke off.
fn back(to: &mut Shape, face: &[Corner], plan: &Plan, thick: f32) {
    let bulk = face.iter().map(|c| c.bulk).fold(f32::MAX, f32::min);
    if bulk < SHELL || thick <= 0.0 {
        return;
    }
    let flat = newell(face.iter().map(|c| c.at));
    let deep = thick.min(bulk * 0.7);
    let tint = |p: Vec3, k: f32| plan.core * k * (0.55 + 0.7 * noise3(p * 1.3 + 3.0));
    let under =
        |c: &Corner| Corner { at: c.at - c.normal * deep, normal: -flat, color: tint(c.at, 0.8), run: c.run, ..*c };
    let i: Vec<u32> = face.iter().map(|c| to.add(&under(c))).collect();
    to.index.extend((1..i.len() - 1).flat_map(|k| [i[0], i[k + 1], i[k]]));
    for (k, a) in face.iter().enumerate() {
        let b = &face[(k + 1) % face.len()];
        if a.cut & b.cut == 0 {
            continue;
        }
        let out = (b.at - a.at).cross(flat).normalize_or_zero();
        if out == Vec3::ZERO {
            continue;
        }
        let quad = [*a, under(a), under(b), *b].map(|c| Corner {
            normal: out,
            color: tint(c.at, 1.25),
            run: [a.at - b.at, flat],
            ..c
        });
        let i = quad.map(|c| to.add(&c));
        to.index.extend([i[0], i[1], i[2], i[0], i[2], i[3]]);
    }
}

/// Broken bits of the building strewn over its ground.
fn heap(plan: &Plan) -> Chunk {
    let h = &plan.heap;
    let bits = |far: bool| {
        let mut shape = Shape::default();
        for k in (0..h.n).filter(|k| !far || k % 3 == 0) {
            let r = |n: u32| scatter(k * 17 + n + 4001);
            // More of it toward the middle, and larger.
            let out = h.from + (h.reach - h.from) * r(0).powf(0.8);
            let a = k as f32 * 2.399_963;
            let size = Vec3::new(0.35 + 1.1 * r(1) * r(1), 0.12 + 0.3 * r(2), 0.3 + 0.8 * r(3)) * (1.5 - 0.6 * r(0));
            let up = (0.45 * (1.0 - r(0)) * r(4) + 0.02) * if h.from > 0.0 { 0.6 } else { 1.0 };
            // Only where the building itself lies is there anything to lie on.
            let over = h.over * ((h.reach * 0.75 - out) / 1.5).clamp(0.0, 1.0);
            let at = Vec3::new(a.sin() * out, up + over * r(8), a.cos() * out);
            let turn = Quat::from_euler(EulerRot::YXZ, a * 5.0, (r(5) - 0.5) * 1.1, (r(6) - 0.5) * 1.1);
            // One in six is a beam or a bar.
            let size = if k % 6 == 0 { Vec3::new(0.12, 0.12, 1.2 + 1.4 * r(3)) } else { size };
            let tint = h.tints[k as usize % h.tints.len()] * (0.6 + 0.6 * r(7));
            for (n, u, w) in [
                (Vec3::Y, Vec3::Z, Vec3::X),
                (Vec3::X, Vec3::Y, Vec3::Z),
                (Vec3::NEG_X, Vec3::Z, Vec3::Y),
                (Vec3::Z, Vec3::X, Vec3::Y),
                (Vec3::NEG_Z, Vec3::Y, Vec3::X),
            ] {
                let quad = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
                let i = quad.map(|(p, q)| {
                    let at = at + turn * ((n + u * p + w * q) * size / 2.0);
                    let shade = tint * (0.55 + 0.45 * (at.y / 0.6).clamp(0.0, 1.0));
                    shape.push(at, turn * n, turn * n, shade)
                });
                shape.index.extend([i[0], i[1], i[2], i[0], i[2], i[3]]);
            }
        }
        shape
    };
    let shapes = [false, true].map(bits);
    let rest = edges(shapes[0].pos.iter().copied());
    let meshes = vec![(false, shapes.map(|s| s.mesh(Vec3::ZERO, Vec3::ONE)))];
    Chunk { way: Way::Rise { lag: h.lag }, hub: Vec3::ZERO, rest, meshes }
}

// ---- Where to cut ----

/// The box over `[x0, x1, z0, z1]` from `y0` up to `y1`.
fn boxed([x0, x1, z0, z1]: [f32; 4], y0: f32, y1: f32) -> Vec<Plane> {
    [(Vec3::X, x1), (Vec3::NEG_X, -x0), (Vec3::Z, z1), (Vec3::NEG_Z, -z0), (Vec3::Y, y1), (Vec3::NEG_Y, -y0)]
        .into_iter()
        .filter(|p| p.1.abs() < FAR)
        .map(|(normal, at)| Plane { normal, at })
        .collect()
}

/// Further than anything reaches.
const FAR: f32 = 90.0;

/// The part of the round thing at `(x, z)`, `r` in radius, between two angles from `+Z` to `+X`.
fn sector(x: f32, z: f32, r: f32, (from, to): (f32, f32), y0: f32, y1: f32) -> Vec<Plane> {
    let mut planes = boxed([x - r, x + r, z - r, z + r], y0, y1);
    let at = Vec3::new(x, 0.0, z);
    for (a, side) in [(from, -1.0), (to, 1.0)] {
        // Off the line itself to the right or the left.
        let normal = Vec3::new(a.cos(), 0.0, -a.sin()) * side;
        planes.push(Plane { normal, at: normal.dot(at) });
    }
    planes
}

fn cut(space: Vec<Plane>, go: Go) -> Cut {
    Cut { spaces: vec![space], go, thick: None }
}

fn tip(lag: f32, toward: f32) -> Go {
    Go::Tip { lag, toward: toward.to_radians(), joint: None }
}

/// A roof that comes down flat: what was at height `deck` ends just over the ground.
fn roof(lag: f32, deck: f32, turn: Vec3) -> Go {
    Go::Drop { lag, to: (0.0, 0.0), turn, deck: Some(deck), flat: 0.6 }
}

/// The four walls round `[x0, x1, z0, z1]`, each `t` deep, from `y0` to `y1`: they go outward, the
/// front first.
fn walls([x0, x1, z0, z1]: [f32; 4], t: f32, y0: f32, y1: f32, lags: [f32; 4]) -> [Cut; 4] {
    let [front, right, behind, left] = lags;
    [
        cut(boxed([x0, x1, z1 - t, z1 + 0.6], y0, y1), tip(front, 0.0)),
        cut(boxed([x0, x1, z0 - 0.6, z0 + t], y0, y1), tip(behind, 180.0)),
        cut(boxed([x1 - t, x1 + 0.6, z0, z1], y0, y1), tip(right, 90.0)),
        cut(boxed([x0 - 0.6, x0 + t, z0, z1], y0, y1), tip(left, 270.0)),
    ]
}

/// A chimney at `(x, z)`: it goes over and breaks at height `y` on the way.
fn chimney(x: f32, z: f32, r: f32, y: f32, lag: f32, toward: f32) -> [Cut; 2] {
    let ground = [x - r, x + r, z - r, z + r];
    let toward = toward.to_radians();
    [
        cut(boxed(ground, 0.4, y), Go::Tip { lag, toward, joint: None }),
        cut(boxed(ground, y, FAR), Go::Tip { lag, toward, joint: Some(y) }),
    ]
}

/// `space` as far as the plane `normal · p = at` only. A slanted one keeps what breaks there from
/// being a neat rectangle; what is beyond it is left for the next cut.
fn bitten(mut space: Vec<Plane>, normal: Vec3, at: f32) -> Vec<Plane> {
    if at < FAR {
        space.push(Plane { normal: normal.normalize(), at: at / normal.length() });
    }
    space
}

/// A strip of wall that goes over toward `toward` and breaks at height `y` on the way.
fn buckling(space: Vec<Plane>, y: f32, lag: f32, toward: f32) -> [Cut; 2] {
    let toward = toward.to_radians();
    let lower = bitten(space.clone(), Vec3::Y, y);
    [
        cut(lower, Go::Tip { lag, toward, joint: None }),
        cut(space, Go::Tip { lag: lag + 0.03, toward: toward + 0.12, joint: Some(y) }),
    ]
}

/// Steel and glass: the roof falls in, bay by bay, the walls follow it outward with their frames, the
/// gate drops, and the stacks and the control tower are the last to go.
fn eu_war_factory() -> Plan {
    let mut cuts = Vec::new();
    for (z, lag, toward) in [(-7.0, 1.0, 235.0), (-5.55, 1.45, 285.0), (-4.1, 0.8, 300.0)] {
        cuts.extend(chimney(-8.35, z, 0.72, 4.4, lag, toward));
    }
    // The control tower: its base gives way under the cab.
    cuts.push(cut(
        boxed([4.4, 8.4, -8.3, -4.2], 4.62, FAR),
        Go::Drop { lag: 1.35, to: (1.6, 1.2), turn: v(0.75, 0.2, -0.95), deck: None, flat: 1.0 },
    ));
    cuts.push(cut(boxed([3.7, 9.0, -9.0, -2.9], 4.0, FAR), roof(1.4, 4.4, v(0.10, 0.0, -0.14))));
    cuts.extend(walls([3.8, 8.6, -8.6, -3.1], 1.0, 0.45, 4.0, [1.35, 1.2, 1.6, 1.75]));
    // The jib crane, boom and all.
    cuts.push(Cut {
        spaces: vec![boxed([6.4, 8.4, -2.7, -0.6], 0.4, FAR), boxed([3.85, 9.5, -3.0, 4.6], 2.0, FAR)],
        go: tip(0.75, 80.0),
        thick: None,
    });
    // The gate: its lintel breaks in the middle, the pillars go to the sides.
    for (x0, x1, lag, turn) in [(-9.0, -2.0, 0.7, v(0.35, 0.0, 0.16)), (-2.0, 3.9, 0.85, v(0.5, 0.0, -0.2))] {
        cuts.push(cut(
            boxed([x0, x1, 2.7, 7.6], 5.1, FAR),
            Go::Drop { lag, to: (0.0, 1.3), turn, deck: None, flat: 0.8 },
        ));
    }
    cuts.push(cut(boxed([-8.0, -5.7, 2.5, 6.4], 0.45, 5.2), tip(1.0, 300.0)));
    cuts.push(cut(boxed([1.7, 4.1, 2.5, 6.4], 0.45, 5.2), tip(1.15, 40.0)));
    cuts.push(cut(boxed([-6.2, 2.2, 4.3, 6.4], 0.45, 5.2), tip(0.6, 0.0)));
    // The hall.
    // Its roof breaks along the ridge and folds in, no two bays alike.
    let hall = [-8.2, 4.1, -8.2, 3.4];
    for (z, slant, ridge, left, right) in [
        (-4.6, 0.25, -1.2, (0.42, v(-0.14, 0.10, -0.19)), (0.55, v(-0.05, -0.12, 0.17))),
        (-0.7, -0.3, -2.9, (0.10, v(0.14, -0.14, -0.13)), (0.22, v(-0.12, 0.08, 0.27))),
        (FAR, 0.0, -1.7, (0.36, v(0.20, 0.06, -0.25)), (0.28, v(0.08, -0.16, 0.16))),
    ] {
        let bay = bitten(boxed(hall, 5.0, FAR), v(slant, 0.0, 1.0), z);
        cuts.push(cut(bitten(bay.clone(), v(1.0, 0.0, 0.3), ridge), roof(left.0, 6.5, left.1)));
        cuts.push(cut(bay, roof(right.0, 6.5, right.1)));
    }
    // Its walls go in strips that broke on a slant; every other one buckles on the way.
    let side = |x0: f32, x1: f32| boxed([x0, x1, -7.0, 2.9], 0.45, 5.0);
    let (left, right) = (side(-8.4, -6.6), side(2.4, 4.0));
    cuts.extend(buckling(bitten(left.clone(), v(0.0, 0.4, 1.0), -2.6), 2.3, 0.60, 262.0));
    cuts.push(cut(left, tip(0.42, 280.0)));
    cuts.push(cut(bitten(right.clone(), v(0.0, -0.45, 1.0), -4.4), tip(0.80, 96.0)));
    cuts.extend(buckling(right, 2.7, 0.50, 84.0));
    let behind = boxed([-8.2, 3.8, -8.2, -6.6], 0.45, 5.0);
    cuts.extend(buckling(bitten(behind.clone(), v(1.0, 0.5, 0.0), -3.2), 2.6, 0.62, 188.0));
    cuts.push(cut(bitten(behind.clone(), v(1.0, -0.35, 0.0), 0.2), tip(0.45, 176.0)));
    cuts.extend(buckling(behind, 1.9, 0.75, 170.0));
    // Whatever stands about the yard.
    cuts.push(cut(boxed([-FAR, FAR, -FAR, FAR], 0.42, FAR), Go::Crush { lag: 0.5, to: 0.35 }));
    let (grey, slate, pale) = (rgb(0.40, 0.41, 0.41), rgb(0.22, 0.24, 0.26), rgb(0.55, 0.55, 0.53));
    Plan {
        core: rgb(0.42, 0.41, 0.39),
        thick: 0.28,
        pad: 0.27,
        cuts,
        heap: Heap {
            n: 230,
            from: 0.0,
            reach: 8.6,
            lag: 0.7,
            over: 0.25,
            tints: vec![grey, slate, grey, pale, rgb(0.42, 0.40, 0.36), slate, rgb(0.55, 0.30, 0.08)],
        },
    }
}

/// Concrete: the reactor's lid falls into its drum, the barrel roof beside it caves in, and last the
/// cooling tower buckles at the waist and goes down in shards of its own shell.
fn apa_power_plant() -> Plan {
    let mut cuts = Vec::new();
    let turn = |k: f32| (k * 120.0 + 20.0).to_radians();
    let (x, z) = (-1.9, -1.9);
    // The upper half, tilting in as it comes down.
    for k in 0..3 {
        let out = turn(k as f32 + 0.5);
        let dir = v(out.sin(), 0.0, out.cos());
        cuts.push(Cut {
            spaces: vec![sector(x, z, 3.2, (turn(k as f32), turn(k as f32 + 1.0)), 3.3, FAR)],
            go: Go::Drop {
                lag: 1.15 + 0.12 * k as f32,
                to: (dir.x * 0.9, dir.z * 0.9),
                turn: Vec3::Y.cross(dir) * (0.95 + 0.15 * k as f32),
                deck: None,
                flat: 0.8,
            },
            thick: Some(0.15),
        });
    }
    // The lower half opens like a peel.
    for k in 0..4 {
        let turn = |k: f32| (k * 90.0 + 65.0).to_radians();
        let lag = [0.95, 1.2, 1.05, 1.3][k];
        cuts.push(Cut {
            spaces: vec![sector(x, z, 3.2, (turn(k as f32), turn(k as f32 + 1.0)), G + 0.1, 3.5)],
            go: Go::Tip { lag, toward: turn(k as f32 + 0.5), joint: None },
            thick: Some(0.18),
        });
    }
    // The reactor.
    cuts.push(cut(
        boxed([0.3, 4.9, -4.7, -0.1], 2.6, FAR),
        Go::Drop { lag: 0.1, to: (0.1, 0.0), turn: v(0.22, 0.4, -0.3), deck: None, flat: 0.75 },
    ));
    for k in 0..3 {
        let turn = |k: f32| (k * 120.0 - 25.0).to_radians();
        let lag = [0.35, 0.5, 0.65][k];
        cuts.push(cut(
            sector(2.5, -2.3, 2.5, (turn(k as f32), turn(k as f32 + 1.0)), G + 0.1, 2.7),
            Go::Tip { lag, toward: turn(k as f32 + 0.5), joint: None },
        ));
    }
    cuts.extend(chimney(4.1, 0.4, 0.5, 3.0, 0.7, 75.0));
    // The turbine hall under its barrel roof.
    for (x0, x1, lag, turn) in [(-4.6, -1.4, 0.4, v(0.1, 0.0, 0.16)), (-1.4, 1.9, 0.25, v(-0.12, 0.0, -0.12))] {
        cuts.push(cut(
            boxed([x0, x1, 1.0, 4.3], 1.9, FAR),
            Go::Drop { lag, to: (0.0, 0.0), turn, deck: Some(2.75), flat: 0.55 },
        ));
    }
    cuts.extend(walls([-4.1, 1.4, 1.2, 4.0], 0.7, G + 0.12, 1.95, [0.5, 0.6, 0.75, 0.65]));
    // Tank, pipes, rails.
    cuts.push(cut(
        boxed([2.2, 4.6, 2.3, 4.5], G + 0.1, FAR),
        Go::Drop { lag: 0.55, to: (0.5, 0.4), turn: v(0.5, 0.0, -1.1), deck: None, flat: 1.0 },
    ));
    cuts.push(cut(boxed([-FAR, FAR, -FAR, FAR], G + 0.1, FAR), Go::Crush { lag: 0.45, to: 0.35 }));
    let (deep, bone, steel) = (rgb(0.17, 0.19, 0.18), rgb(0.44, 0.42, 0.36), rgb(0.28, 0.30, 0.28));
    Plan {
        core: rgb(0.40, 0.38, 0.34),
        thick: 0.24,
        pad: 0.27,
        cuts,
        heap: Heap {
            n: 130,
            from: 0.0,
            reach: 6.6,
            lag: 0.8,
            over: 0.0,
            tints: vec![bone, deep, bone * 0.8, steel, rgb(0.42, 0.40, 0.36), rgb(0.34, 0.10, 0.06)],
        },
    }
}

/// Cloth, poles and mud brick: the air goes out of the tents, the hut's dome falls in and its walls
/// crumble outward, and the lookout goes over on its long legs. The middle stays clear, where the hole
/// is.
fn gla_barracks() -> Plan {
    let mut cuts = Vec::new();
    // The lookout, roof and all, away from the yard; it breaks at its first floor.
    let lookout = [-6.9, -2.9, 2.5, 6.4];
    cuts.push(cut(boxed(lookout, 0.4, 1.9), Go::Tip { lag: 0.55, toward: 5.4, joint: None }));
    cuts.push(cut(boxed(lookout, 1.9, 5.05), Go::Tip { lag: 0.55, toward: 5.4, joint: Some(1.9) }));
    cuts.push(cut(
        boxed(lookout, 5.05, FAR),
        Go::Drop { lag: 0.35, to: (-2.6, 2.9), turn: v(1.0, 0.5, 0.75), deck: None, flat: 1.0 },
    ));
    // The hut.
    cuts.push(cut(
        boxed([2.2, 6.6, 0.4, 4.4], 2.45, FAR),
        Go::Drop { lag: 0.1, to: (0.2, 0.0), turn: v(0.16, 0.3, -0.2), deck: Some(2.75), flat: 0.5 },
    ));
    cuts.extend(walls([2.75, 6.05, 0.95, 3.95], 0.75, 0.42, 2.45, [0.35, 0.45, 0.6, 0.5]));
    // The tents, the big one from one pole to the other.
    cuts.push(cut(boxed([-5.6, -1.9, -7.2, -1.2], 0.4, FAR), Go::Slump { lag: 0.2, to: (-0.4, -0.5) }));
    cuts.push(cut(boxed([-1.9, 2.0, -7.2, -1.9], 0.4, FAR), Go::Slump { lag: 0.45, to: (0.3, -0.5) }));
    cuts.push(cut(boxed([2.0, 7.4, -6.6, -0.6], 0.4, FAR), Go::Slump { lag: 0.05, to: (0.4, -0.3) }));
    cuts.push(cut(boxed([-7.6, -3.0, -1.2, 2.5], 0.4, FAR), Go::Slump { lag: 0.6, to: (-0.4, 0.0) }));
    cuts.push(cut(boxed([0.7, 4.6, 5.9, 6.9], 1.3, FAR), tip(0.7, 25.0)));
    cuts.push(cut(boxed([-FAR, FAR, -FAR, FAR], 0.5, FAR), Go::Crush { lag: 0.3, to: 0.4 }));
    let (mud, wood, rust) = (rgb(0.45, 0.34, 0.22), rgb(0.30, 0.21, 0.13), rgb(0.36, 0.20, 0.12));
    Plan {
        core: rgb(0.40, 0.29, 0.18),
        thick: 0.34,
        pad: 0.2,
        cuts,
        heap: Heap {
            n: 170,
            from: 4.1,
            reach: 9.0,
            lag: 0.5,
            over: 0.0,
            tints: vec![mud, mud * 0.8, wood, mud, rust, rgb(0.50, 0.40, 0.27)],
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every chunk of every plan is there, lies no higher than rubble may once it is down, and stays
    /// about where the building was; together they are the whole building and cost no more draws.
    #[test]
    fn buildings_come_apart_and_lie_low() {
        for (name, plan) in COLLAPSES {
            let k = model_of(name).unwrap_or_else(|| panic!("no {name}")) as usize;
            let built = built(k);
            let fall = fall(name, faction(k as u8), &built, None).unwrap();
            assert_eq!(fall.chunks.len(), plan().cuts.len() + 2, "{name}: a cut comes out empty");
            let area = |s: &Shape| -> f32 {
                let t = s.index.as_chunks::<3>().0.iter().map(|t| t.map(|i| s.pos[i as usize]));
                t.map(|[a, b, c]| (b - a).cross(c - a).length() / 2.0).sum()
            };
            let whole: f32 = built.near.iter().map(|p| area(&p.shape)).sum();
            let cut = carve(&plan(), faction(k as u8), built.near.iter().map(|p| (p.slot, &p.shape)), 1.0);
            let dealt: f32 = cut.iter().map(|s| area(&s.plain) + area(&s.team)).sum();
            assert!((dealt / whole - 1.0).abs() < 0.01, "{name}: {dealt} of {whole} square metres");
            let count = |far: usize| -> usize {
                let mesh = |m: &(bool, [Mesh; 2])| m.1[far].indices().map_or(0, |i| i.len() / 3);
                fall.chunks.iter().flat_map(|c| &c.meshes).map(mesh).sum()
            };
            let draws: usize = fall.chunks.iter().map(|c| c.meshes.len()).sum();
            let stood = |s: &[&Shape]| -> usize { s.iter().map(|s| s.index.len() / 3).sum() };
            println!(
                "{name}: {} chunks, {draws} draws, {} triangles, {} far; it stood with {} draws, {} and {}",
                fall.chunks.len(),
                count(0),
                count(1),
                built.near.len(),
                stood(&built.near.iter().map(|p| &p.shape).collect::<Vec<_>>()),
                stood(&built.far.iter().collect::<Vec<_>>()),
            );
            assert!(draws <= 45, "{name}: {draws} draws");
            for (k, c) in fall.chunks.iter().enumerate() {
                let (lo, hi) = c.rest;
                // Fittings on a roof may stick out a little further.
                assert!(hi.y < HIGH * 1.6, "{name}: chunk {k} lies {} high", hi.y);
                let reach = lo.abs().max(hi.abs()).xz().max_element();
                assert!(reach < radius(k_of(name)) * 2.1, "{name}: chunk {k} ends {reach} away");
                // Where it stood when it all began.
                let start = c.way.pose(c.hub, 0.0);
                assert!(
                    matches!(c.way, Way::Rise { .. }) || start.translation.distance(c.hub) < 1e-3,
                    "{name}: chunk {k} jumps"
                );
            }
        }
    }

    fn k_of(name: &str) -> u8 {
        model_of(name).unwrap()
    }
}
