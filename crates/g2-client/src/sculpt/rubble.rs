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
use plans::COLLAPSES;

mod plans;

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
/// Less than this of the owner's colour on a chunk, in square metres, isn't drawn as such.
const SCRAP: f32 = 1.5;

/// How a building comes apart.
struct Plan {
    /// What its walls are made of, seen where they broke.
    core: Vec3,
    /// How thick they are.
    thick: f32,
    /// Its slab sinks by this much, so that the scorch lies over it.
    pad: f32,
    /// How far round the middle nothing may come to lie, where a hole opens (`salvage::hole`): what
    /// falls there goes down it.
    pit: f32,
    cuts: Vec<Cut>,
    heap: Heap,
    gear: Vec<Gear>,
}

/// What only stands on a building at times, the gear of a lab's battle plans, and how it comes down.
struct Gear {
    /// When it is there, as in `Chunk::when`.
    when: u8,
    cuts: Vec<Cut>,
}

/// The bit of `Chunk::when` for a building with no plan on.
pub const NO_PLAN: u8 = 1 << 3;
/// All of them.
const ALWAYS: u8 = 0xf;

impl Gear {
    /// Whether a part that moves like `m` is of it. Without a plan, it is what sinks out of the way.
    fn takes(&self, m: Motion) -> bool {
        match m {
            Motion::Plan(s) if s.out => s.plans == self.when,
            Motion::Plan(s) => self.when == NO_PLAN && s.by != Vec3::ZERO,
            _ => false,
        }
    }
}

/// One chunk: what lies in any of these convex spaces and in none of an earlier chunk's.
struct Cut {
    spaces: Vec<Vec<Plane>>,
    go: Go,
    thick: Option<f32>,
    /// It is a gun on a ring about this, and goes from the way it last aimed.
    aims: Option<Vec3>,
    /// When it is there, as in `Chunk::when`.
    when: u8,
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
    /// It caves in: like `Drop`, but it stays as tilted as it fell, its lower side in the ground.
    Cave { lag: f32, to: (f32, f32), turn: Vec3, deck: f32 },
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
    /// Where their middle is, and how far they are strewn along `X` and `Z` against `reach`.
    at: (f32, f32),
    wide: (f32, f32),
    lag: f32,
    /// How high the lowest of them lie, over what came down first.
    over: f32,
    /// How large they are, against those of a factory.
    size: f32,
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
    /// What it starts turned about, if it does the way the building's gun last aimed.
    pub aims: Option<Vec3>,
    /// Whether it was there when the building came down: a bit for each battle plan that was more
    /// than half set up, and `NO_PLAN`. A silo whose missile is up has the first.
    pub when: u8,
    /// Its meshes, near and far, and whether they are in the owner's colour.
    pub meshes: Vec<(bool, [Mesh; 2])>,
}

/// Whether the building called `name` does.
pub fn falls(name: &str) -> bool {
    COLLAPSES.iter().any(|c| c.0 == name)
}

/// The chunks of `built`, the model called `name`, under `snow`, near and far.
pub(super) async fn fall(
    name: &str,
    faction: Option<Faction>,
    built: &Built,
    snow: Option<[&Shape; 2]>,
) -> Option<Fall> {
    let which = COLLAPSES.iter().position(|c| c.0 == name)?;
    let plan = COLLAPSES[which].1();
    let near = plan.stands(built).map(|(p, _)| (p.slot, &p.shape)).chain(snow.map(|s| (Slot::Matte, s[0])));
    let far = plan.stands(built).map(|(p, s)| (p.slot, s)).chain(snow.map(|s| (Slot::Matte, s[1])));
    let (near, far) = (
        carve(&plan, faction, near.collect(), false, stored(which, false)).await,
        carve(&plan, faction, far.collect(), true, stored(which, true)).await,
    );
    let mut chunks: Vec<Chunk> = Vec::new();
    for ((k, near), far) in (0..).zip(near).zip(far) {
        pause().await;
        let cut = plan.cuts.get(k);
        chunks.extend(chunk(&plan, cut, cut.map_or(ALWAYS, |c| c.when), near, far));
    }
    for gear in &plan.gear {
        let parts = || built.near.iter().zip(&built.far).filter(|(p, _)| gear.takes(p.motion));
        let near: Vec<(Slot, Shape)> = parts().map(|(p, _)| (p.slot, raised(&p.shape, p.motion))).collect();
        let far: Vec<(Slot, Shape)> = parts().map(|(p, s)| (p.slot, raised(s, p.motion))).collect();
        let near = carve_by(&plan, &gear.cuts, faction, near.iter().map(|(s, p)| (*s, p)).collect(), false, &[]).await;
        let far = carve_by(&plan, &gear.cuts, faction, far.iter().map(|(s, p)| (*s, p)).collect(), true, &[]).await;
        for ((k, near), far) in (0..).zip(near).zip(far) {
            pause().await;
            chunks.extend(chunk(&plan, gear.cuts.get(k), gear.when, near, far));
        }
    }
    chunks.push(heap(&plan));
    Some(Fall { chunks })
}

/// `shape`, a part that moves like `m`, as it is while its building has nothing to do: a lab's gun
/// points up.
fn raised(shape: &Shape, m: Motion) -> Shape {
    let mut shape = shape.clone();
    if let (Motion::Plan(_), Some((_, trunnion))) = (m, m.barrel()) {
        let up = Quat::from_rotation_x(-crate::procanim::PLAN_GUN_REST);
        shape.pos.iter_mut().for_each(|p| *p = trunnion + up * (*p - trunnion));
        shape.normal.iter_mut().for_each(|n| *n = up * *n);
        shape.run.iter_mut().flatten().for_each(|r| *r = up * *r);
    }
    shape
}

impl Plan {
    /// The pieces of `built` that always stand there, each with its plainer shape.
    fn stands<'a>(&'a self, built: &'a Built) -> impl Iterator<Item = (&'a Piece, &'a Shape)> {
        built.near.iter().zip(&built.far).filter(|(p, _)| !self.gear.iter().any(|g| g.takes(p.motion)))
    }
}

/// What was cut out for one chunk: its outside in one material, the owner's colour, and the backs and
/// broken edges.
#[derive(Default)]
struct Sheets {
    plain: Shape,
    team: Shape,
    back: Shape,
}

fn chunk(plan: &Plan, cut: Option<&Cut>, when: u8, near: Sheets, far: Sheets) -> Option<Chunk> {
    if near.plain.pos.is_empty() && near.team.pos.is_empty() {
        return None;
    }
    // The plainer shape says as well how far it reaches.
    let shape = if far.plain.pos.is_empty() && far.team.pos.is_empty() { &near } else { &far };
    let pos: Vec<Vec3> = [&shape.plain, &shape.team].into_iter().flat_map(|s| &s.pos).copied().collect();
    let ends = |(way, hub): (Way, Vec3)| {
        let end = way.pose(hub, f32::MAX);
        (way, hub, edges(pos.iter().map(|p| end.transform_point(*p - hub))))
    };
    let (mut way, mut hub, mut rest) = match cut {
        Some(cut) => ends(settle(cut.go, &pos, HIGH)),
        None => ends((Way::Stay { by: plan.pad }, Vec3::ZERO)),
    };
    if let Some(Cut { go: go @ (Go::Tip { .. } | Go::Drop { .. } | Go::Cave { .. }), .. }) = cut
        && Vec3::ZERO.clamp(rest.0, rest.1).xz().length() < plan.pit
    {
        (way, hub, rest) = ends(settle(*go, &pos, 0.1));
    }
    let mut meshes = Vec::new();
    let [mut a, mut b] = [near.plain, far.plain];
    a.join(&far.back);
    b.join(&far.back);
    let mut team = [near.team, far.team];
    // A scrap of the owner's colour isn't worth a draw of its own: it burned.
    if team[0].area() < SCRAP {
        for (all, scrap) in [&mut a, &mut b].into_iter().zip(&mut team) {
            scrap.color.iter_mut().for_each(|c| *c *= 0.2);
            all.join(scrap);
            *scrap = Shape::default();
        }
    }
    let [near, far] = team;
    for (team, near, far) in [(false, a, b), (true, near, far)] {
        if !near.pos.is_empty() {
            meshes.push((team, [near, far].map(|s| s.mesh(hub, Vec3::ONE))));
        }
    }
    Some(Chunk { way, hub, rest, aims: cut.and_then(|c| c.aims), when, meshes })
}

/// The box around `pos`.
fn edges(pos: impl Iterator<Item = Vec3>) -> (Vec3, Vec3) {
    pos.fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)))
}

/// `go` for a chunk with corners at `pos`: about which point, and how deep it has to settle to lie no
/// higher than `high`.
fn settle(go: Go, pos: &[Vec3], high: f32) -> (Way, Vec3) {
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
            let sunk = (span(flat, hinge, 1.0).1 + hinge.y - high).max(0.0);
            let bend = joint.map(|y| hinge.with_y(y));
            (Way::Tip { lag, hinge, axis: Vec3::Y.cross(to), high: hi.y - foot, sunk, bend }, mid.with_y(lo.y))
        }
        Go::Drop { lag, to, turn, deck, flat } => {
            let hub = mid.with_y(deck.unwrap_or(mid.y));
            let (mut turn, mut flat) = (turn, flat);
            let deck = deck.filter(|_| high == HIGH);
            let over = 0.42;
            // What still stands on a deck is pressed as flat and turned as little as it takes.
            while deck.is_some() && flat > 0.1 && over + span(Quat::from_scaled_axis(turn), hub, flat).1 > HIGH * 1.4 {
                (turn, flat) = (turn * 0.93, flat * 0.93);
            }
            let (low, top) = span(Quat::from_scaled_axis(turn), hub, flat);
            let y = if deck.is_some() { over } else { (-low).min(high - top) };
            let to = Vec3::new(to.0, y - hub.y, to.1);
            (Way::Drop { lag, to, turn, flat }, hub)
        }
        Go::Cave { lag, to, turn, deck } => {
            let hub = mid.with_y(deck);
            let turned = Quat::from_scaled_axis(turn);
            let high = if high == HIGH { HIGH * 1.35 } else { high };
            let mut flat = 0.8;
            // What stands on it is pressed until no more than its lower side has to go under.
            while flat > 0.15 && span(turned, hub, flat).1 > high + 0.45 {
                flat *= 0.9;
            }
            let y = (high - span(turned, hub, flat).1).min(0.42);
            (Way::Drop { lag, to: Vec3::new(to.0, y - hub.y, to.1), turn, flat }, hub)
        }
        Go::Slump { lag, to } => {
            let flat = (HIGH * 0.42 / (hi.y - lo.y)).min(0.3);
            // An awning comes down to the ground as well.
            let down = if lo.y > 0.8 { 0.35 - lo.y } else { 0.0 };
            (Way::Slump { lag, to: Vec3::new(to.0, down, to.1), flat }, mid.with_y(lo.y))
        }
        Go::Crush { lag, to } => {
            let foot = if lo.y > 0.8 { 0.3 } else { lo.y };
            (Way::Crush { lag, to: to.min((HIGH * 1.4 - foot) / (hi.y - foot)) }, mid.with_y(foot))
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

    /// In square metres.
    fn area(&self) -> f32 {
        let faces = self.index.as_chunks::<3>().0.iter().map(|t| t.map(|i| self.pos[i as usize]));
        faces.map(|[a, b, c]| (b - a).cross(c - a).length() / 2.0).sum()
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
    /// Works out how far lines of breakage stray at it.
    fn strays(&mut self) {
        self.stray = (noise3(self.at * 1.7 + 11.0) - 0.5) * JAGGED;
    }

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

/// Which chunk every triangle of a building goes to, or `BROKEN` for one that breaks, worked out
/// beforehand: for each of `COLLAPSES`, near and far, a count and that many bytes. Most triangles go
/// whole to one, and finding out which is most of the work. Write it anew after changing one of these
/// models or its plan: `G2_BAKE=1 cargo test --release -p g2-client stored`.
static SORTED: &[u8] = include_bytes!("sorted.bin");
const BROKEN: u8 = u8::MAX;

/// The stored chunks of the triangles of the `which`th building's near or far shape.
fn stored(which: usize, far: bool) -> &'static [u8] {
    let mut rest = SORTED;
    for _ in 0..which * 2 + far as usize {
        let Some((n, tail)) = rest.split_first_chunk::<4>() else { return &[] };
        rest = tail.get(u32::from_le_bytes(*n) as usize..).unwrap_or_default();
    }
    let Some((n, tail)) = rest.split_first_chunk::<4>() else { return &[] };
    tail.get(..u32::from_le_bytes(*n) as usize).unwrap_or_default()
}

/// A convex space with its chunk and the number of its first plane.
type Space<'a> = (usize, &'a [Plane], u32);

/// The spaces of `cuts` in the order they take their share.
fn spaces(cuts: &[Cut]) -> Vec<Space<'_>> {
    let mut bit = 0;
    let mut spaces = Vec::new();
    for (k, planes) in cuts.iter().enumerate().flat_map(|(k, c)| c.spaces.iter().map(move |s| (k, s))) {
        spaces.push((k, &planes[..], bit));
        bit += planes.len() as u32;
    }
    spaces
}

/// Where a face goes.
enum Share {
    /// Whole to this chunk.
    Whole(usize),
    /// It breaks along the sides of the `n`th space: what is `inner` goes to that one's chunk, `rest`
    /// is still to be dealt out.
    Broken { n: usize, inner: Vec<Corner>, rest: Vec<Vec<Corner>> },
}

/// Where `face` goes, given that none of the first `from` spaces has any of it; the chunk after the
/// last takes what is left.
fn share(spaces: &[Space], slab: usize, face: &[Corner], from: usize) -> Share {
    // Small ones go whole to where their middle is.
    if (0..face.len()).all(|k| face[k].at.distance(face[(k + 1) % face.len()].at) < SMALL) {
        let mid = face.iter().map(|c| c.at).sum::<Vec3>() / face.len() as f32;
        let within = |s: &&Space| s.1.iter().all(|p| p.normal.dot(mid) < p.at);
        return Share::Whole(spaces.iter().skip(from).find(within).map_or(slab, |s| s.0));
    }
    for (n, &(chunk, planes, bit)) in spaces.iter().enumerate().skip(from) {
        let mut crossed = false;
        let out = planes.iter().any(|p| {
            let beyond = face.iter().filter(|c| c.beyond(p) > 0.0).count();
            crossed |= beyond > 0;
            beyond == face.len()
        });
        if out {
            continue;
        }
        if !crossed {
            return Share::Whole(chunk);
        }
        let mut inner = face.to_vec();
        let mut rest = Vec::new();
        for (j, p) in planes.iter().enumerate() {
            let [within, beyond] = part(&inner, p, bit + j as u32);
            if beyond.len() > 2 {
                rest.push(beyond);
            }
            inner = within;
            if inner.len() < 3 {
                break;
            }
        }
        // Otherwise they don't meet after all.
        if inner.len() > 2 {
            return Share::Broken { n, inner, rest };
        }
    }
    Share::Whole(slab)
}

/// The corners of `shape`, not yet coloured and with no stray.
fn corners(shape: &Shape) -> Vec<Corner> {
    let corner = |k: usize| Corner {
        at: shape.pos[k],
        normal: shape.normal[k],
        uv: shape.uv[k],
        run: shape.run[k],
        color: shape.color[k],
        stray: 0.0,
        bulk: shape.bulk.get(k).copied().unwrap_or(0.0),
        cut: 0,
        from: Some(k as u32),
    };
    (0..shape.pos.len()).map(corner).collect()
}

/// `shapes`, near by or `far` off, dealt out to the chunks of `plan`, the last being what is left. Only
/// those for far off get backs: these do for both, being flat, dark and seldom seen from near by.
async fn carve(
    plan: &Plan,
    faction: Option<Faction>,
    shapes: Vec<(Slot, &Shape)>,
    far: bool,
    stored: &[u8],
) -> Vec<Sheets> {
    carve_by(plan, &plan.cuts, faction, shapes, far, stored).await
}

/// The same, along other `cuts`.
async fn carve_by(
    plan: &Plan,
    cuts: &[Cut],
    faction: Option<Faction>,
    shapes: Vec<(Slot, &Shape)>,
    far: bool,
    stored: &[u8],
) -> Vec<Sheets> {
    let slab = cuts.len();
    let mut out: Vec<Sheets> = (0..=slab).map(|_| Sheets::default()).collect();
    let mut stored = stored.iter();
    let spaces = spaces(cuts);
    for (slot, shape) in shapes {
        pause().await;
        // On the others the colour of a vertex multiplies the slot's own.
        let own = matches!(slot, Slot::Paint | Slot::Metal | Slot::Matte | Slot::Glass | Slot::Team);
        let tone = crate::models::color(faction, slot).to_linear();
        let tone = match slot {
            // The lights go out.
            Slot::Glow => rgb(0.10, 0.11, 0.12),
            Slot::Screen => rgb(0.03, 0.035, 0.045),
            _ if own => Vec3::ONE,
            _ => Vec3::new(tone.red, tone.green, tone.blue),
        };
        let mut corners = corners(shape);
        // What is buried in other solids left corners behind that no triangle uses.
        let mut used = vec![false; corners.len()];
        shape.index.iter().for_each(|&i| used[i as usize] = true);
        for c in corners.iter_mut().zip(used).filter_map(|(c, used)| used.then_some(c)) {
            let soot = 0.88 - 0.6 * ((noise3(c.at * 0.45 + 5.0) - 0.28) * 2.4).clamp(0.0, 1.0);
            c.color *= tone * if slot == Slot::Team { 1.0 } else { soot };
        }
        // The chunk each corner went to last, and its number there.
        let mut place = vec![(usize::MAX, 0); corners.len()];
        let mut give = |chunk: usize, face: &[Corner]| {
            // The slab lies bare in the end, so it takes the most soot.
            let bare = if chunk == slab { 0.78 } else { 1.0 };
            let charred = |c: &Corner| Corner { color: c.color * bare, ..*c };
            let sheets = &mut out[chunk];
            let to = if slot == Slot::Team { &mut sheets.team } else { &mut sheets.plain };
            let i: Vec<u32> = face
                .iter()
                .map(|c| match c.from {
                    Some(from) => {
                        let place = &mut place[from as usize];
                        if place.0 != chunk {
                            *place = (chunk, to.add(&charred(c)));
                        }
                        place.1
                    }
                    None => to.add(&charred(c)),
                })
                .collect();
            to.index.extend((1..i.len() - 1).flat_map(|k| [i[0], i[k], i[k + 1]]));
            let cut = cuts.get(chunk).filter(|c| !matches!(c.go, Go::Crush { .. } | Go::Slump { .. }));
            if let Some(cut) = cut.filter(|_| far) {
                back(&mut sheets.back, face, plan, cut.thick.unwrap_or(plan.thick));
            }
        };
        let mut todo: Vec<(Vec<Corner>, usize)> = Vec::new();
        let mut close: Vec<Space> = Vec::new();
        for (k, t) in shape.index.as_chunks::<3>().0.iter().enumerate() {
            if k % STEP == STEP - 1 {
                pause().await;
            }
            let mut face = t.map(|i| corners[i as usize]);
            if let Some(&chunk) = stored.next()
                && chunk != BROKEN
                && chunk as usize <= slab
            {
                give(chunk as usize, &face);
                continue;
            }
            face.iter_mut().for_each(Corner::strays);
            // What is broken off it needn't look further than it does itself, however its edges stray.
            close.clear();
            close.extend(spaces.iter().filter(|s| {
                let off = |p: &Plane| face.iter().all(|c| p.normal.dot(c.at) - p.at > JAGGED / 2.0);
                !s.1.iter().any(off)
            }));
            todo.push((face.to_vec(), 0));
            while let Some((face, from)) = todo.pop() {
                match share(&close, slab, &face, from) {
                    Share::Whole(chunk) => give(chunk, &face),
                    Share::Broken { n, inner, rest } => match halved(&face, LONGEST[far as usize]) {
                        Some(halves) => todo.extend(halves.map(|h| (h, n))),
                        None => {
                            give(close[n].0, &inner);
                            todo.extend(rest.into_iter().map(|r| (r, n + 1)));
                        }
                    },
                }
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
    mid.strays();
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
            let size =
                Vec3::new(0.35 + 1.1 * r(1) * r(1), 0.12 + 0.3 * r(2), 0.3 + 0.8 * r(3)) * (1.5 - 0.6 * r(0)) * h.size;
            let up = (0.45 * (1.0 - r(0)) * r(4) + 0.02) * h.size * if h.from > 0.0 { 0.6 } else { 1.0 };
            // Only where the building itself lies is there anything to lie on.
            let over = h.over * ((h.reach * 0.75 - out) / 1.5).clamp(0.0, 1.0);
            let at = Vec3::new(h.at.0 + a.sin() * out * h.wide.0, up + over * r(8), h.at.1 + a.cos() * out * h.wide.1);
            let turn = Quat::from_euler(EulerRot::YXZ, a * 5.0, (r(5) - 0.5) * 1.1, (r(6) - 0.5) * 1.1);
            // One in six is a beam or a bar.
            let size = if k % 6 == 0 { Vec3::new(0.12, 0.12, 1.2 + 1.4 * r(3)) * h.size } else { size };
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
    Chunk { way: Way::Rise { lag: h.lag }, hub: Vec3::ZERO, rest, aims: None, when: ALWAYS, meshes }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `job` for every one of `COLLAPSES`, a few at a time.
    fn each<T: Send>(job: impl Fn(&(&'static str, plans::Planned)) -> T + Sync) -> Vec<T> {
        let mut out = Vec::new();
        for some in COLLAPSES.chunks(8) {
            std::thread::scope(|s| {
                let jobs: Vec<_> = some.iter().map(|c| s.spawn(|| job(c))).collect();
                out.extend(jobs.into_iter().map(|j| j.join().unwrap()));
            });
        }
        out
    }

    /// Every chunk of every plan is there, lies no higher than rubble may once it is down, and stays
    /// about where the building was; together they are the whole building and cost no more draws.
    #[test]
    fn buildings_come_apart_and_lie_low() {
        let wrong = each(|&(name, plan)| {
            let mut wrong = Vec::new();
            let mut check = |ok: bool, what: String| {
                if !ok {
                    wrong.push(format!("{name}: {what}"));
                }
            };
            let k = model_of(name).unwrap_or_else(|| panic!("no {name}")) as usize;
            let (built, plan) = (built(k), plan());
            let tall = built.near.iter().flat_map(|p| &p.shape.pos).map(|p| p.y).fold(0.0, f32::max);
            let whole: f32 = plan.stands(&built).map(|(p, _)| p.shape.area()).sum();
            let stands = plan.stands(&built).map(|(p, _)| (p.slot, &p.shape)).collect();
            let cut = now(carve(&plan, faction(k as u16), stands, false, &[]));
            let dealt: f32 = cut.iter().map(|s| s.plain.area() + s.team.area()).sum();
            check((dealt / whole - 1.0).abs() < 0.01, format!("{dealt} of {whole} square metres"));
            // A strip here and there has nothing left to take where two halls meet.
            let empty = |s: &&Sheets| s.plain.pos.is_empty() && s.team.pos.is_empty();
            let missing = cut.iter().filter(empty).count();
            check(missing <= 2, format!("{missing} cuts come out empty"));
            let fall = now(fall(name, faction(k as u16), &built, None)).unwrap();
            let count = |far: usize| -> usize {
                let mesh = |m: &(bool, [Mesh; 2])| m.1[far].indices().map_or(0, |i| i.len() / 3);
                fall.chunks.iter().flat_map(|c| &c.meshes).map(mesh).sum()
            };
            // With the gear of whichever of its plans, or none.
            let draws = |when: u32| -> usize {
                fall.chunks.iter().filter(|c| c.when & 1 << when != 0).map(|c| c.meshes.len()).sum()
            };
            let draws = (0..4).map(draws).max().unwrap();
            for gear in &plan.gear {
                let there = fall.chunks.iter().filter(|c| c.when == gear.when).count();
                check(there == gear.cuts.len(), format!("{there} of {} pieces of {:b}", gear.cuts.len(), gear.when));
            }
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
            check(draws <= 48, format!("{draws} draws"));
            for (k, c) in fall.chunks.iter().enumerate() {
                let (lo, hi) = c.rest;
                // Fittings on a roof may stick out a little further.
                check(hi.y < HIGH * 1.6, format!("chunk {k} of {:b} lies {} high", c.when, hi.y));
                let reach = lo.abs().max(hi.abs()).xz().max_element();
                let far = (radius(k_of(name)) * 2.1).max(radius(k_of(name)) + tall);
                check(reach < far, format!("chunk {k} ends {reach} away"));
                // Where it stood when it all began.
                let start = c.way.pose(c.hub, 0.0);
                let jumps = !matches!(c.way, Way::Rise { .. }) && start.translation.distance(c.hub) > 1e-3;
                check(!jumps, format!("chunk {k} jumps"));
            }
            wrong
        });
        let wrong: Vec<String> = wrong.into_iter().flatten().collect();
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// The stored chunks are what the plans say today; with `G2_BAKE` set, they are written anew.
    #[test]
    fn the_stored_chunks_are_the_plans_own() {
        let sort = |&(name, plan): &(&str, plans::Planned), far: bool| -> Vec<u8> {
            let plan = plan();
            let slab = plan.cuts.len();
            assert!(slab < BROKEN as usize, "{name}: too many cuts");
            let spaces = spaces(&plan.cuts);
            let mut to = Vec::new();
            let built = built(model_of(name).unwrap() as usize);
            let shapes: Vec<&Shape> = plan.stands(&built).map(|(p, s)| if far { s } else { &p.shape }).collect();
            for shape in shapes {
                let corners = corners(shape);
                to.extend(shape.index.as_chunks::<3>().0.iter().map(|t| {
                    let mut face = t.map(|i| corners[i as usize]);
                    face.iter_mut().for_each(Corner::strays);
                    match share(&spaces, slab, &face, 0) {
                        Share::Whole(chunk) => chunk as u8,
                        Share::Broken { .. } => BROKEN,
                    }
                }));
            }
            to
        };
        let sorted: Vec<Vec<u8>> = each(|c| [sort(c, false), sort(c, true)]).into_iter().flatten().collect();
        if std::env::var_os("G2_BAKE").is_some() {
            let bytes: Vec<u8> =
                sorted.iter().flat_map(|c| [&(c.len() as u32).to_le_bytes()[..], c].concat()).collect();
            std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/src/sculpt/sorted.bin"), bytes).unwrap();
            return;
        }
        for (k, sorted) in sorted.iter().enumerate() {
            let name = COLLAPSES[k / 2].0;
            let stored = stored(k / 2, k % 2 == 1);
            // A machine that rounds otherwise may see a triangle or two on the other side of a line.
            let off = stored.iter().zip(sorted).filter(|(a, b)| a != b).count();
            assert!(
                stored.len() == sorted.len() && off <= sorted.len() / 500,
                "{name} has changed ({off} triangles): run G2_BAKE=1 cargo test --release -p g2-client stored"
            );
        }
    }

    fn k_of(name: &str) -> u16 {
        model_of(name).unwrap()
    }
}
