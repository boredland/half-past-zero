//! The interface's icons (docs/STYLE.md, "Interface"): class silhouettes and its own signs,
//! drawn into small images once at startup, and what a control looks like in each state. The
//! shapes are ours; nothing is traced from the alpha's HUD.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use g2_sim::defs::{Armour, Blast, BuildingRole, DamageKind, Def, GeneralId, PowerKind, Tech, Weapon};
use g2_sim::{Class, Faction};

use crate::theme::{ACCENT, veil};

const ICON: u32 = 64;

/// A local player's own colour: EU teal, APA red, GLA sand and AOC sunflower, as the team palette (`models.rs`),
/// lifted to read on a dark surface.
pub(crate) fn trim(f: Faction) -> Color {
    match f {
        Faction::Eu => super::TEAL,
        Faction::Apa => Color::srgb(0.90, 0.26, 0.18),
        Faction::Gla => Color::srgb(0.90, 0.72, 0.34),
        Faction::Aoc => Color::srgb(0.98, 0.80, 0.16),
    }
}

/// A button face's look, by state.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Face {
    Idle,
    /// Under the cursor, or a support power that is ready.
    Hover,
    /// Held down, or the slot being placed or the power being aimed.
    Pressed,
    /// Nothing to do now: a slot the player can't afford, a power not available.
    Off,
    /// An empty slot.
    Empty,
}

impl Face {
    /// The control's fill and edge.
    pub(crate) fn colors(self) -> (Color, Color) {
        match self {
            Face::Idle => (veil(0.15), veil(0.2)),
            Face::Hover => (veil(0.27), ACCENT),
            Face::Pressed => (ACCENT.with_alpha(0.14), ACCENT),
            Face::Off => (veil(0.07), veil(0.12)),
            Face::Empty => (veil(0.03), veil(0.08)),
        }
    }
}

/// Silhouettes for the selection portrait, the build buttons and the support powers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Icon {
    Infantry,
    Vehicle,
    Aircraft,
    Dozer,
    Collector,
    Hq,
    Factory,
    Power,
    Supply,
    Derrick,
    Lab,
    Defense,
    Missile,
    Building,
    Barrage,
    Repair,
    Cloak,
    Recon,
    Upgrade,
    Duck,
    Star,
    Fire,
    /// A satellite that looks down.
    Satellite,
    /// A cogwheel broken in two.
    Sabotage,
    /// A grenade that flashes.
    Grenade,
    /// Shells side by side.
    Shells,
    /// Poison.
    Toxin,
    /// Many small rockets on their way.
    Rockets,
    /// The cloud of a nuclear bomb.
    Nuke,
    /// Two coils and a spark between them.
    Overcharge,
    /// A man in the sights.
    Crew,
    /// Somebody who would not be recognised.
    Mask,
    /// A car with a charge on its roof.
    CarBomb,
    /// A hook on a cable.
    Hook,
    /// A man on a rope.
    Rope,
    /// A phone with a heart on its screen.
    Phone,
    /// A big gun raised on its mount.
    Howitzer,
    /// A plate that holds.
    Shield,
    /// A dish on a mast that sends.
    Radar,
    /// A mine in the ground.
    Mine,
    /// A charge with a clock on it.
    Timer,
    /// A charge that waits for its signal.
    Remote,
    /// It goes off.
    Blast,
    /// A tank that stands still, struck by a bolt.
    Shock,
    /// A missile in a sight.
    Guided,
    /// A hose that washes.
    Wash,
    /// A steering wheel.
    Wheel,
    // The generals' emblems, in their order (`of_general`).
    Zenith,
    Prism,
    Skyhammer,
    IronTide,
    TenThousand,
    CriticalMass,
    GreenWind,
    Mirage,
    ShortFuse,
    HiveMind,
    LongShot,
    OpenSecret,
    // The interface's own signs, plain where the silhouettes above carry an outline.
    Menu,
    Pause,
    Bolt,
    Down,
    Up,
    Left,
    Right,
    Check,
    Cross,
    /// A dish struck through: no link.
    Unlinked,
}

const ICONS: [Icon; 69] = [
    Icon::Infantry,
    Icon::Vehicle,
    Icon::Aircraft,
    Icon::Dozer,
    Icon::Collector,
    Icon::Hq,
    Icon::Factory,
    Icon::Power,
    Icon::Supply,
    Icon::Derrick,
    Icon::Lab,
    Icon::Defense,
    Icon::Missile,
    Icon::Building,
    Icon::Barrage,
    Icon::Repair,
    Icon::Cloak,
    Icon::Recon,
    Icon::Upgrade,
    Icon::Duck,
    Icon::Star,
    Icon::Fire,
    Icon::Satellite,
    Icon::Sabotage,
    Icon::Grenade,
    Icon::Shells,
    Icon::Toxin,
    Icon::Rockets,
    Icon::Nuke,
    Icon::Overcharge,
    Icon::Crew,
    Icon::Mask,
    Icon::CarBomb,
    Icon::Hook,
    Icon::Rope,
    Icon::Phone,
    Icon::Howitzer,
    Icon::Shield,
    Icon::Radar,
    Icon::Mine,
    Icon::Timer,
    Icon::Remote,
    Icon::Blast,
    Icon::Shock,
    Icon::Guided,
    Icon::Wash,
    Icon::Wheel,
    Icon::Zenith,
    Icon::Prism,
    Icon::Skyhammer,
    Icon::IronTide,
    Icon::TenThousand,
    Icon::CriticalMass,
    Icon::GreenWind,
    Icon::Mirage,
    Icon::ShortFuse,
    Icon::HiveMind,
    Icon::LongShot,
    Icon::OpenSecret,
    Icon::Menu,
    Icon::Pause,
    Icon::Bolt,
    Icon::Down,
    Icon::Up,
    Icon::Left,
    Icon::Right,
    Icon::Check,
    Icon::Cross,
    Icon::Unlinked,
];

impl Icon {
    /// One of the interface's own signs: tinted by whoever shows it, so it has no outline.
    fn is_sign(self) -> bool {
        self as usize >= Icon::Menu as usize
    }

    /// The emblem of one of the generals (`g2_rules::ids::generals`).
    pub(crate) fn of_general(id: GeneralId) -> Icon {
        let last = Icon::OpenSecret as usize;
        ICONS.get(Icon::Zenith as usize + id.0 as usize).copied().filter(|&i| i as usize <= last).unwrap_or(Icon::Star)
    }

    /// What a def is at a glance: infantry before collector (GLA workers gather on foot), then
    /// the vehicle's job, a building's role.
    pub(crate) fn of_def(def: &Def) -> Icon {
        match def.class {
            Class::Unit { .. } if def.armour == Armour::Infantry => Icon::Infantry,
            Class::Unit { collector: Some(_), .. } => Icon::Collector,
            Class::Unit { constructor: true, .. } => Icon::Dozer,
            Class::Unit { flies: true, .. } => Icon::Aircraft,
            Class::Unit { .. } => Icon::Vehicle,
            Class::Building { role, .. } => match role {
                BuildingRole::CommandCenter => Icon::Hq,
                BuildingRole::SupplyCenter => Icon::Supply,
                BuildingRole::PowerPlant => Icon::Power,
                BuildingRole::Factory => Icon::Factory,
                BuildingRole::Lab => Icon::Lab,
                BuildingRole::Defense => Icon::Defense,
                BuildingRole::Superweapon => Icon::Missile,
                BuildingRole::Tech(Tech::Derrick | Tech::Refinery) => Icon::Derrick,
                BuildingRole::Tech(Tech::Hospital | Tech::RepairBay) => Icon::Repair,
                BuildingRole::Tech(Tech::Artillery) => Icon::Defense,
                BuildingRole::Tech(Tech::Pad) => Icon::Supply,
                BuildingRole::Tech(Tech::Silo) => Icon::Missile,
                BuildingRole::Civilian | BuildingRole::Bunker | BuildingRole::Tunnel | BuildingRole::Fake => {
                    Icon::Building
                }
            },
            Class::SupplyPile => Icon::Supply,
        }
    }

    /// The weapon a unit switches to, by what it does that its first does not.
    pub(crate) fn of_weapon(w: &Weapon) -> Icon {
        let cloud = w.shell.and_then(|s| s.residue).or(w.residue).map(|c| c.kind);
        match cloud {
            _ if w.empties > 0 => Icon::Grenade,
            _ if w.neutron > g2_sim::Fx::ZERO => Icon::Shells,
            Some(DamageKind::Poison) => Icon::Toxin,
            _ => Icon::Missile,
        }
    }

    /// What a unit lets go of on command, by what it leaves: fire, fallout, or nothing.
    pub(crate) fn of_bomb(b: &Blast) -> Icon {
        match b.cloud.map(|c| c.kind) {
            Some(DamageKind::Flame) => Icon::Fire,
            Some(DamageKind::Radiation) => Icon::Nuke,
            _ => Icon::Rockets,
        }
    }

    pub(crate) fn of_power(kind: &PowerKind) -> Icon {
        match kind {
            PowerKind::Beam { .. } => Icon::Barrage,
            // An area power: a blast for one that hits the enemy, the cross for one that helps.
            PowerKind::Field(f) if f.emp || f.enemies.iter().any(Option::is_some) => Icon::Barrage,
            PowerKind::Field(_) => Icon::Repair,
            // One alone is a drone that looks about.
            PowerKind::Ambush { count: 1, .. } => Icon::Recon,
            PowerKind::Ambush { .. } => Icon::Infantry,
            PowerKind::Flyby(g2_sim::defs::Flyby { cargo: g2_sim::defs::Cargo::Unit(_), .. }) => Icon::Infantry,
            PowerKind::Flyby(g2_sim::defs::Flyby { cargo: g2_sim::defs::Cargo::Field(f), .. }) if !f.emp => Icon::Phone,
            PowerKind::Flyby(_) | PowerKind::Gunship(_) => Icon::Aircraft,
            PowerKind::Volley { origin: g2_sim::defs::Origin::There, .. } => Icon::Aircraft,
            PowerKind::Volley { origin: g2_sim::defs::Origin::Water, .. } => Icon::Duck,
            PowerKind::Shelling { .. } | PowerKind::Volley { .. } => Icon::Missile,
            PowerKind::Scramble { .. } => Icon::Cloak,
            PowerKind::Raise { .. } => Icon::Building,
            PowerKind::CashHack { .. } => Icon::Supply,
        }
    }
}

#[derive(Resource)]
pub(crate) struct HudArt {
    /// By `Icon as usize`.
    icons: Vec<Handle<Image>>,
}

impl HudArt {
    pub(crate) fn icon(&self, i: Icon) -> Handle<Image> {
        self.icons[i as usize].clone()
    }
}

/// Draws every icon once.
pub(crate) fn make(mut commands: Commands, images: Option<ResMut<Assets<Image>>>) {
    let Some(mut images) = images else { return };
    let draw = |i: Icon| {
        paint(ICON, |p| match shape(i, p) {
            d if i.is_sign() => [1.0, 1.0, 1.0, 0.5 - d],
            d => silhouette(d, p),
        })
    };
    let icons = ICONS.iter().map(|&i| images.add(draw(i))).collect();
    commands.insert_resource(HudArt { icons });
}

fn paint(side: u32, f: impl Fn(Vec2) -> [f32; 4]) -> Image {
    let mut data = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let c = f(Vec2::new(x as f32 + 0.5, y as f32 + 0.5));
            data.extend(c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8));
        }
    }
    let mut image = Image::new(
        Extent3d { width: side, height: side, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = bevy::image::ImageSampler::linear();
    image
}

/// A light silhouette, shaded darker toward its foot, with a soft dark outline, from a signed
/// distance (negative inside) in the icon's 64-pixel space.
fn silhouette(d: f32, p: Vec2) -> [f32; 4] {
    let fill = (0.5 - d).clamp(0.0, 1.0);
    let a = fill.max((2.2 - d).clamp(0.0, 1.0) * 0.8);
    let shade = 1.0 - 0.3 * p.y / ICON as f32;
    let c = if a > 0.0 { shade * fill / a } else { 0.0 };
    [c, c, c, a]
}

fn circle(p: Vec2, c: Vec2, r: f32) -> f32 {
    p.distance(c) - r
}

/// A box of half-size `h` about `c` with corners rounded by `r`.
fn rect(p: Vec2, c: Vec2, h: Vec2, r: f32) -> f32 {
    let q = (p - c).abs() - h + Vec2::splat(r);
    q.max(Vec2::ZERO).length() + q.x.max(q.y).min(0.0) - r
}

/// A capsule from `a` to `b`, radius `r`.
fn seg(p: Vec2, a: Vec2, b: Vec2, r: f32) -> f32 {
    let (pa, ba) = (p - a, b - a);
    let h = (pa.dot(ba) / ba.dot(ba)).clamp(0.0, 1.0);
    (pa - ba * h).length() - r
}

/// Any simple polygon (Inigo Quilez's exact polygon distance).
fn poly(p: Vec2, v: &[Vec2]) -> f32 {
    let mut d = (p - v[0]).length_squared();
    let mut s = 1.0;
    let mut j = v.len() - 1;
    for i in 0..v.len() {
        let (e, w) = (v[j] - v[i], p - v[i]);
        let b = w - e * (w.dot(e) / e.dot(e)).clamp(0.0, 1.0);
        d = d.min(b.length_squared());
        let c = [p.y >= v[i].y, p.y < v[j].y, e.x * w.y > e.y * w.x];
        if c.iter().all(|&c| c) || c.iter().all(|&c| !c) {
            s = -s;
        }
        j = i;
    }
    s * d.sqrt()
}

fn union(ds: &[f32]) -> f32 {
    ds.iter().copied().fold(f32::MAX, f32::min)
}

/// `a` with `b` cut out of it.
fn minus(a: f32, b: f32) -> f32 {
    a.max(-b)
}

/// The icon shapes, in a 64-pixel square, y down, standing on about y = 56.
fn shape(icon: Icon, p: Vec2) -> f32 {
    let v = Vec2::new;
    match icon {
        Icon::Star => {
            let tip = |k: usize| {
                let (s, c) = (k as f32 * std::f32::consts::PI / 5.0).sin_cos();
                let r = if k.is_multiple_of(2) { 27.0 } else { 11.5 };
                v(32.0 + s * r, 33.0 - c * r)
            };
            poly(p, &std::array::from_fn::<_, 10, _>(tip))
        }
        Icon::Satellite => {
            // Its body between two panels, its dish turned down, and what it sends.
            let (sin, cos) = (-0.35f32).sin_cos();
            let d = p - v(32.0, 22.0);
            let m = v(d.x * cos + d.y * sin, d.y * cos - d.x * sin);
            let q = v(m.x.abs(), m.y);
            let bars = ((q.x - 19.5).abs() - 3.3).abs() - 0.8;
            let panel = minus(rect(q, v(19.5, 0.0), v(9.5, 8.0), 0.5), bars.min(q.y.abs() - 0.8));
            let wave = |r: f32| {
                let w = m - v(0.0, 17.0);
                ((w.length() - r).abs() - 1.7).max(w.x.abs() - w.y * 0.8)
            };
            union(&[
                rect(q, v(0.0, -1.0), v(6.0, 9.0), 1.5),
                rect(q, v(0.0, 0.0), v(11.0, 1.5), 0.0),
                panel,
                circle(q, v(0.0, 18.0), 8.5).max(q.y - 16.0),
                wave(11.0),
                wave(18.0),
            ])
        }
        Icon::Sabotage => {
            // A cogwheel broken in two, its halves apart.
            let half = |c: Vec2, side: f32| {
                let q = p - c;
                let turn = std::f32::consts::FRAC_PI_4;
                let (sin, cos) = ((q.y.atan2(q.x) + turn / 2.0).rem_euclid(turn) - turn / 2.0).sin_cos();
                let tooth = rect(v(cos, sin) * q.length(), v(21.0, 0.0), v(5.0, 4.2), 1.0);
                let wheel = minus(circle(p, c, 18.5).min(tooth), circle(p, c, 7.0));
                // The break runs in a zigzag from top to bottom.
                let crack = q.x + q.y * 0.35 + ((q.y / 9.0).rem_euclid(2.0) - 1.0).abs() * 7.0 - 3.5;
                wheel.max(side * crack * 0.75)
            };
            half(v(27.0, 35.0), 1.0).min(half(v(37.0, 29.0), -1.0))
        }
        Icon::Grenade => {
            let ray = |x: f32, y: f32, k: f32| seg(p, v(x, y), v(x, y) + v(x - 29.0, y - 36.0).normalize() * k, 1.7);
            union(&[
                minus(
                    rect(p, v(29.0, 41.0), v(9.5, 17.0), 3.0),
                    union(&[rect(p, v(29.0, 35.0), v(10.0, 1.3), 0.0), rect(p, v(29.0, 47.0), v(10.0, 1.3), 0.0)]),
                ),
                rect(p, v(29.0, 19.0), v(5.5, 4.0), 1.0),
                seg(p, v(30.0, 14.0), v(40.0, 15.0), 1.9),
                seg(p, v(40.0, 15.0), v(42.0, 28.0), 1.9),
                minus(circle(p, v(18.5, 15.5), 5.5), circle(p, v(18.5, 15.5), 2.7)),
                ray(51.0, 27.0, 7.0),
                ray(51.0, 41.0, 8.0),
                ray(49.0, 53.0, 7.0),
                ray(9.0, 31.0, 5.0),
                ray(9.0, 42.0, 5.0),
                ray(11.0, 53.0, 5.0),
            ])
        }
        Icon::Shells => {
            let shell = |x: f32, top: f32| {
                let q = v((p.x - x).abs(), p.y);
                let nose = [v(-1.0, top), v(1.5, top), v(5.0, top + 7.0), v(6.8, top + 16.0), v(-1.0, top + 16.0)];
                let case = rect(q, v(0.0, (top + 76.0) / 2.0), v(6.8, (40.0 - top) / 2.0), 0.5);
                poly(q, &nose).min(case).min(rect(q, v(0.0, 58.0), v(7.8, 1.8), 0.5))
            };
            shell(13.0, 18.0).min(shell(32.0, 5.0)).min(shell(51.0, 18.0))
        }
        Icon::Toxin => {
            // A skull over crossed bones.
            let q = v((p.x - 32.0).abs(), p.y);
            let skull = circle(q, v(0.0, 22.0), 16.0).min(rect(q, v(0.0, 37.0), v(9.0, 6.5), 2.5));
            let holes = union(&[
                circle(q, v(6.5, 24.0), 4.3),
                poly(q, &[v(-1.0, 29.0), v(0.0, 29.0), v(2.4, 34.0), v(-1.0, 34.0)]),
                rect(q, v(0.0, 42.0), v(1.0, 3.5), 0.0),
                rect(q, v(5.0, 42.0), v(1.0, 3.5), 0.0),
            ]);
            let bone = |k: f32| {
                let (a, b) = (v(32.0 - 23.0 * k, 43.0), v(32.0 + 23.0 * k, 57.0));
                let end = |c: Vec2| circle(p, c + v(0.0, -3.0), 3.4).min(circle(p, c + v(0.0, 3.0), 3.4));
                union(&[seg(p, a, b, 2.3), end(a), end(b)])
            };
            minus(bone(1.0).min(bone(-1.0)), skull - 2.5).min(minus(skull, holes))
        }
        Icon::Rockets => {
            // Up to the right, one behind the other, each on its trail.
            let a = std::f32::consts::FRAC_1_SQRT_2;
            let rocket = |c: Vec2| {
                let d = p - c;
                let m = v((d.x * a + d.y * a).abs(), (d.y - d.x) * a);
                union(&[
                    poly(m, &[v(-1.0, -12.0), v(3.4, -5.0), v(3.4, 9.0), v(-1.0, 9.0)]),
                    poly(m, &[v(2.0, 2.0), v(7.5, 9.0), v(7.5, 12.0), v(2.0, 9.5)]),
                    seg(m, v(0.0, 14.5), v(0.0, 19.0), 1.6),
                ])
            };
            rocket(v(19.0, 20.0)).min(rocket(v(36.0, 32.0))).min(rocket(v(49.0, 17.0))).min(rocket(v(21.0, 49.0)))
        }
        Icon::Nuke => {
            let q = v((p.x - 32.0).abs(), p.y);
            let cap = union(&[
                circle(q, v(0.0, 16.0), 12.0),
                circle(q, v(13.0, 20.0), 9.5),
                rect(q, v(0.0, 25.0), v(17.0, 4.5), 4.0),
            ]);
            let stem = poly(q, &[v(-1.0, 32.5), v(5.5, 32.5), v(5.0, 42.0), v(11.0, 53.0), v(-1.0, 53.0)]);
            let foot = union(&[
                circle(q, v(13.0, 54.0), 5.0),
                circle(q, v(22.0, 56.0), 3.5),
                rect(q, v(0.0, 56.0), v(20.0, 3.0), 1.0),
            ]);
            union(&[cap, stem, foot])
        }
        Icon::Overcharge => {
            let q = v((p.x - 32.0).abs(), p.y);
            let coil =
                (0..5).map(|i| rect(q, v(21.5, 19.0 + 8.0 * i as f32), v(7.5, 2.7), 2.5)).fold(f32::MAX, f32::min);
            union(&[
                coil,
                rect(q, v(21.5, 34.0), v(3.6, 20.0), 0.5),
                circle(q, v(21.5, 10.0), 5.5),
                rect(p, v(32.0, 57.0), v(30.0, 2.8), 1.0),
                poly(p, &[v(35.0, 12.0), v(25.0, 31.0), v(31.5, 31.0), v(28.0, 48.0), v(39.0, 26.0), v(32.5, 26.0)]),
            ])
        }
        Icon::Crew => {
            let (q, c) = (v((p.x - 32.0).abs(), p.y), v(32.0, 32.0));
            let man =
                circle(q, v(0.0, 25.0), 6.0).min(rect(q, v(0.0, 43.0), v(11.5, 10.0), 6.0).max(circle(p, c, 17.5)));
            let m = (p - c).abs();
            union(&[
                circle(p, c, 22.0).abs() - 2.0,
                seg(m, v(20.0, 0.0), v(28.0, 0.0), 1.9),
                seg(m, v(0.0, 20.0), v(0.0, 28.0), 1.9),
                man,
            ])
        }
        Icon::Mask => {
            // A woollen mask with a slit for the eyes.
            let q = v((p.x - 32.0).abs(), p.y);
            let head = circle(q, v(0.0, 25.0), 19.0).min(rect(q, v(0.0, 36.0), v(17.0, 15.0), 6.0));
            let slit = rect(q, v(0.0, 25.0), v(14.0, 5.5), 5.0);
            let eyes = circle(q, v(6.5, 25.0), 2.7);
            let mouth = rect(q, v(0.0, 41.0), v(5.0, 1.6), 1.5);
            let neck = poly(q, &[v(-1.0, 53.0), v(15.0, 53.0), v(25.0, 60.0), v(-1.0, 60.0)]);
            union(&[minus(head, minus(slit, eyes).min(mouth)), neck])
        }
        Icon::CarBomb => {
            let q = v((p.x - 32.0).abs(), p.y);
            let body = union(&[
                rect(p, v(32.0, 45.0), v(28.0, 6.5), 3.0),
                poly(p, &[v(13.0, 40.0), v(20.0, 28.0), v(43.0, 28.0), v(51.0, 40.0)]),
            ]);
            let glass = poly(p, &[v(18.5, 38.5), v(22.5, 31.0), v(30.5, 31.0), v(30.5, 38.5)])
                .min(poly(p, &[v(33.5, 38.5), v(33.5, 31.0), v(41.5, 31.0), v(46.0, 38.5)]));
            let wheel = circle(q, v(16.5, 51.0), 6.5);
            let stick = |x: f32| rect(p, v(x, 20.0), v(3.0, 6.0), 1.2);
            let spark = |x: f32, y: f32| seg(p, v(48.0, 7.0) + v(x, y) * 3.0, v(48.0, 7.0) + v(x, y) * 6.0, 1.2);
            union(&[
                minus(minus(body, glass), wheel - 1.8),
                minus(wheel, circle(q, v(16.5, 51.0), 2.4)),
                stick(24.5),
                stick(32.0),
                stick(39.5),
                seg(p, v(39.5, 13.0), v(45.5, 8.0), 1.2),
                spark(1.0, 0.0).min(spark(0.7, 0.7)).min(spark(0.7, -0.7)).min(spark(0.0, -1.0)).min(spark(0.0, 1.0)),
            ])
        }
        Icon::Hook => {
            let c = v(32.0, 42.0);
            let bow = (circle(p, c, 12.0).abs() - 4.0).max((32.0 - p.x).min(42.0 - p.y));
            union(&[
                rect(p, v(32.0, 7.0), v(1.6, 7.0), 0.5),
                minus(circle(p, v(32.0, 18.0), 7.0), circle(p, v(32.0, 18.0), 2.8)),
                seg(p, v(32.0, 24.0), v(32.0, 30.0), 3.8),
                bow,
                poly(p, &[v(12.5, 43.0), v(27.5, 43.0), v(19.0, 31.0)]),
            ])
        }
        // A man on a rope over a roof.
        Icon::Rope => union(&[
            rect(p, v(32.0, 14.0), v(1.6, 11.0), 1.0),
            circle(p, v(32.0, 23.0), 6.0),
            poly(p, &[v(24.0, 31.0), v(40.0, 31.0), v(37.0, 47.0), v(27.0, 47.0)]),
            poly(p, &[v(10.0, 60.0), v(32.0, 50.0), v(54.0, 60.0)]),
        ]),
        Icon::Phone => {
            let heart = |c: Vec2, r: f32| {
                let q = v((p.x - c.x).abs(), p.y - c.y);
                union(&[
                    circle(q, v(r * 0.52, 0.0), r * 0.6),
                    poly(q, &[v(-1.0, -r * 0.2), v(r * 1.0, r * 0.35), v(0.0, r * 1.5), v(-1.0, r * 1.5)]),
                ])
            };
            union(&[
                minus(rect(p, v(25.0, 34.0), v(15.0, 26.0), 4.5), rect(p, v(25.0, 33.0), v(11.5, 19.5), 1.5)),
                heart(v(25.0, 28.0), 8.0),
                heart(v(51.0, 14.0), 7.0),
            ])
        }
        Icon::Howitzer => {
            let (butt, muzzle) = (v(20.0, 44.0), v(52.0, 12.0));
            let wheel = minus(circle(p, v(23.0, 46.0), 11.5), circle(p, v(23.0, 46.0), 3.0));
            let barrel = union(&[
                seg(p, butt, muzzle, 3.0),
                seg(p, butt, v(35.0, 29.0), 5.0),
                // The brake at its muzzle.
                seg(p, v(50.0, 14.0), v(53.0, 11.0), 5.0),
            ]);
            union(&[
                minus(barrel, circle(p, v(23.0, 46.0), 13.5)),
                wheel,
                seg(p, v(30.0, 53.0), v(57.0, 57.0), 2.6),
                rect(p, v(32.0, 59.0), v(27.0, 1.8), 0.5),
            ])
        }
        Icon::Shield => {
            let q = v((p.x - 32.0).abs(), p.y);
            let plate = |s: f32| {
                let at = |x: f32, y: f32| v(x * s, 32.0 + (y - 32.0) * s);
                poly(q, &[at(-1.0, 5.0), at(23.0, 11.0), at(23.0, 31.0), at(18.0, 44.0), at(9.0, 53.5), at(-1.0, 59.0)])
            };
            // A rim round a plate in two halves.
            minus(plate(1.0), minus(plate(0.82), minus(plate(0.68), rect(p, v(32.0, 32.0), v(1.4, 30.0), 0.0))))
        }
        Icon::Radar => {
            // A bowl looking up to the right, its feed, its mast, and what it sends.
            let bowl = minus(circle(p, v(25.0, 26.0), 19.0), circle(p, v(36.0, 15.0), 20.0));
            let c = v(40.0, 11.0);
            let wave = |r: f32| {
                let q = p - c;
                (q.length() - r).abs().max((q.x.abs() - q.y.abs()).abs() * 0.5 - r * 0.22).max(-q.x).max(q.y) - 1.7
            };
            union(&[
                bowl,
                seg(p, v(22.0, 29.0), c, 1.6),
                circle(p, c, 3.4),
                wave(9.0),
                wave(16.0),
                poly(p, &[v(19.0, 42.0), v(27.0, 43.5), v(34.0, 58.0), v(11.0, 58.0)]),
            ])
        }
        Icon::Mine => {
            let q = v((p.x - 32.0).abs(), p.y);
            union(&[
                poly(q, &[v(-1.0, 32.0), v(15.0, 32.0), v(25.0, 43.0), v(25.0, 50.0), v(-1.0, 50.0)]),
                rect(p, v(32.0, 27.0), v(8.0, 3.0), 1.0),
                seg(q, v(0.0, 24.0), v(0.0, 13.0), 1.8),
                seg(q, v(3.0, 24.0), v(10.0, 14.0), 1.8),
                seg(q, v(7.0, 56.5), v(28.0, 56.5), 2.0),
            ])
        }
        Icon::Timer | Icon::Remote => {
            let stick = |x: f32| rect(p, v(x, 42.0), v(6.0, 16.0), 2.0);
            let sticks = union(&[stick(18.0), stick(32.0), stick(46.0)]);
            let tape = rect(p, v(32.0, 42.0), v(22.0, 2.0), 0.0);
            if icon == Icon::Timer {
                let c = v(32.0, 25.0);
                let hands = union(&[seg(p, c, v(32.0, 15.5), 1.5), seg(p, c, v(39.0, 28.0), 1.5)]);
                let face = minus(circle(p, c, 17.0), minus(circle(p, c, 13.0), hands));
                minus(minus(sticks, tape), circle(p, c, 19.0)).min(face)
            } else {
                let wave = |r: f32| {
                    let q = v((p.x - 32.0).abs(), p.y - 11.0);
                    (q.length() - r).abs().max(q.y.abs() - q.x * 0.8) - 1.6
                };
                union(&[
                    minus(sticks, tape),
                    seg(p, v(32.0, 27.0), v(32.0, 11.0), 1.6),
                    circle(p, v(32.0, 11.0), 3.4),
                    wave(10.0),
                    wave(17.0),
                ])
            }
        }
        Icon::Blast => {
            let burst = |k: f32| {
                let tip = |i: usize| {
                    let (s, c) = (i as f32 * std::f32::consts::PI / 9.0 + 0.15).sin_cos();
                    let r = [28.0, 15.0, 23.0, 15.0][i % 4] * k;
                    v(32.0 + s * r, 32.0 - c * r)
                };
                poly(p, &std::array::from_fn::<_, 18, _>(tip))
            };
            minus(burst(1.0), burst(0.5))
        }
        Icon::Guided => {
            // The corners of a sight, a missile on its way up into them.
            let q = v((p.x - 32.0).abs(), (p.y - 32.0).abs());
            let corner = seg(q, v(27.0, 15.0), v(27.0, 27.0), 2.2).min(seg(q, v(15.0, 27.0), v(27.0, 27.0), 2.2));
            let a = std::f32::consts::FRAC_1_SQRT_2;
            let d = p - v(32.0, 32.0);
            let m = v((d.x * a + d.y * a).abs(), (d.y - d.x) * a);
            union(&[
                corner,
                poly(m, &[v(-1.0, -21.0), v(3.0, -15.0), v(4.0, -9.0), v(4.0, 14.0), v(-1.0, 14.0)]),
                poly(m, &[v(3.0, 5.0), v(10.5, 13.0), v(10.5, 18.0), v(3.0, 14.0)]),
                poly(m, &[v(3.0, -8.0), v(8.5, -2.5), v(3.0, -2.5)]),
            ])
        }
        Icon::Wash => {
            let drop = |c: Vec2, r: f32| {
                let q = v((p.x - c.x).abs(), p.y - c.y);
                circle(q, v(0.0, 0.0), r).min(poly(q, &[v(-1.0, -r * 2.3), v(r * 0.92, -r * 0.4), v(-1.0, 0.0)]))
            };
            union(&[
                // The hose, its nozzle, the jet and what comes down.
                seg(p, v(6.0, 46.0), v(14.0, 29.0), 3.4),
                poly(p, &[v(10.0, 27.0), v(28.0, 13.0), v(32.0, 20.0), v(17.0, 34.0)]),
                seg(p, v(35.0, 14.0), v(56.0, 9.0), 1.9),
                seg(p, v(36.0, 19.0), v(57.0, 21.0), 1.9),
                drop(v(33.0, 43.0), 5.5),
                drop(v(50.0, 38.0), 5.5),
                drop(v(44.0, 56.0), 5.5),
            ])
        }
        Icon::Wheel => {
            let c = v(32.0, 32.0);
            let q = v((p.x - 32.0).abs(), p.y);
            union(&[
                minus(circle(p, c, 27.0), circle(p, c, 21.0)),
                circle(p, c, 7.5),
                poly(q, &[v(-1.0, 27.0), v(24.0, 25.0), v(24.0, 31.0), v(-1.0, 36.0)]),
                seg(p, c, v(32.0, 55.0), 3.4),
            ])
        }
        Icon::Shock => {
            let bolt = |k: f32| {
                let m = v(46.0, 19.0);
                let at = |x: f32, y: f32| m + (v(x, y) - v(32.0, 32.0)) * k;
                poly(
                    p,
                    &[at(38.0, 4.0), at(13.0, 36.0), at(29.0, 36.0), at(25.0, 60.0), at(52.0, 25.0), at(35.0, 25.0)],
                )
            };
            minus(shape(Icon::Vehicle, p - v(-4.0, 5.0)), bolt(0.72) - 3.2).min(bolt(0.72))
        }
        // Three tongues of flame over a burning line.
        Icon::Fire => {
            let tongue = |x: f32, top: f32, r: f32| {
                let y = 50.0 - r;
                union(&[circle(p, v(x, y), r), poly(p, &[v(x - r, y), v(x - r * 0.1, top), v(x + r, y)])])
            };
            minus(
                union(&[tongue(14.0, 22.0, 8.5), tongue(32.0, 5.0, 12.0), tongue(50.0, 22.0, 8.5)]),
                union(&[circle(p, v(32.0, 43.0), 5.0), poly(p, &[v(27.0, 43.0), v(31.5, 29.0), v(37.0, 43.0)])]),
            )
            .min(rect(p, v(32.0, 56.0), v(27.0, 2.5), 1.0))
        }
        // A ring in orbit and the beam below it.
        Icon::Zenith => union(&[
            minus(circle(p, v(32.0, 18.0), 14.0), circle(p, v(32.0, 18.0), 9.0)),
            circle(p, v(32.0, 18.0), 4.0),
            poly(p, &[v(29.0, 35.0), v(35.0, 35.0), v(46.0, 59.0), v(18.0, 59.0)]),
        ]),
        // A ray in on one side, three out on the other.
        Icon::Prism => union(&[
            minus(
                poly(p, &[v(30.0, 10.0), v(53.0, 52.0), v(7.0, 52.0)]),
                poly(p, &[v(30.0, 21.0), v(44.0, 46.5), v(16.0, 46.5)]),
            ),
            seg(p, v(3.0, 38.0), v(16.0, 33.0), 1.6),
            seg(p, v(46.0, 29.0), v(61.0, 22.0), 1.6),
            seg(p, v(48.0, 33.0), v(61.0, 31.0), 1.6),
            seg(p, v(50.0, 37.0), v(61.0, 40.0), 1.6),
        ]),
        // A hammer with wings.
        Icon::Skyhammer => {
            let q = v((p.x - 32.0).abs(), p.y);
            union(&[
                rect(p, v(32.0, 17.0), v(10.0, 8.0), 2.0),
                rect(p, v(32.0, 40.0), v(3.0, 19.0), 1.5),
                poly(q, &[v(12.0, 14.0), v(30.0, 8.0), v(27.0, 17.0), v(12.0, 21.0)]),
                poly(q, &[v(12.0, 23.0), v(26.0, 20.0), v(22.0, 28.0), v(9.0, 28.5)]),
            ])
        }
        // A tank head-on, two guns in its turret.
        Icon::IronTide => {
            let q = v((p.x - 32.0).abs(), p.y);
            union(&[
                rect(q, v(20.0, 46.0), v(6.0, 11.0), 2.5),
                poly(q, &[v(-1.0, 35.0), v(16.0, 35.0), v(12.5, 50.0), v(-1.0, 50.0)]),
                minus(
                    poly(q, &[v(-1.0, 17.0), v(12.0, 17.0), v(17.0, 32.0), v(-1.0, 32.0)]),
                    minus(circle(q, v(6.0, 25.0), 4.4), circle(q, v(6.0, 25.0), 1.8)),
                ),
            ])
        }
        // One in front, and those behind.
        Icon::TenThousand => {
            let q = v((p.x - 32.0).abs(), p.y);
            let man = |c: Vec2, s: f32| {
                union(&[circle(q, c, 6.5 * s), rect(q, c + v(0.0, 20.0 * s), v(10.0, 11.5) * s, 6.0 * s)])
            };
            let front = man(v(0.0, 21.0), 1.25);
            front.min(minus(man(v(19.0, 17.0), 1.0), front - 3.0))
        }
        // The sign for what radiates.
        Icon::CriticalMass => {
            let q = p - v(32.0, 33.0);
            let sixth = std::f32::consts::FRAC_PI_3;
            // The angle to the nearest blade's middle: up left, up right and down.
            let off = (q.y.atan2(q.x) + sixth / 2.0).rem_euclid(2.0 * sixth) - sixth;
            let r = q.length();
            let blade = (r - 27.0).max(9.0 - r).max((off.abs() - sixth / 2.0) * r.max(1.0));
            blade.min(r - 5.0)
        }
        // A drop of it.
        Icon::GreenWind => {
            let drop = union(&[
                circle(p, v(32.0, 40.0), 17.0),
                poly(p, &[v(32.0, 5.0), v(46.6, 31.5), v(32.0, 40.0), v(17.4, 31.5)]),
            ]);
            let gleam = minus(circle(p, v(32.0, 40.0), 11.5), circle(p, v(35.5, 37.0), 11.5));
            minus(drop, gleam)
        }
        // An eye that sees nothing.
        Icon::Mirage => {
            let lens = circle(p, v(32.0, 52.0), 32.0).max(circle(p, v(32.0, 14.0), 32.0));
            let eye = minus(lens, minus(circle(p, v(32.0, 33.0), 9.5), circle(p, v(32.0, 33.0), 4.5)));
            let (a, b) = (v(12.0, 55.0), v(52.0, 11.0));
            minus(eye, seg(p, a, b, 5.0)).min(seg(p, a, b, 2.2))
        }
        // A bomb whose fuse is lit.
        Icon::ShortFuse => {
            let spark = |k: f32| {
                let (s, c) = (k * std::f32::consts::FRAC_PI_3).sin_cos();
                seg(p, v(52.0, 13.0) + v(s, c) * 3.5, v(52.0, 13.0) + v(s, c) * 8.0, 1.2)
            };
            union(&[
                minus(
                    circle(p, v(27.0, 40.0), 18.0),
                    minus(circle(p, v(27.0, 40.0), 13.0), circle(p, v(30.5, 43.5), 14.5)),
                ),
                poly(p, &[v(33.0, 19.0), v(43.0, 26.5), v(39.0, 32.0), v(29.0, 24.0)]),
                seg(p, v(38.0, 23.0), v(45.0, 15.0), 1.6),
                spark(0.0).min(spark(1.0)).min(spark(2.0)).min(spark(3.0)).min(spark(4.0)).min(spark(5.0)),
            ])
        }
        // It floats, and looks past you.
        Icon::Duck => union(&[
            minus(circle(p, v(24.0, 18.0), 11.0), circle(p, v(20.0, 15.5), 2.4)),
            poly(p, &[v(14.5, 16.0), v(14.5, 23.5), v(3.0, 23.0), v(4.0, 19.0)]),
            poly(
                p,
                &[
                    v(14.0, 31.0),
                    v(33.0, 24.0),
                    v(42.0, 32.0),
                    v(59.0, 24.0),
                    v(56.0, 40.0),
                    v(47.0, 49.0),
                    v(20.0, 49.0),
                    v(11.0, 41.0),
                ],
            ),
            seg(p, v(6.0, 57.0), v(58.0, 57.0), 2.0),
        ]),
        // Four propellers on a comb of the hive.
        Icon::HiveMind => {
            let q = v((p.x - 32.0).abs(), (p.y - 32.0).abs());
            let comb = |r: f32| q.y.max(q.x * 0.866 + q.y * 0.5) - r;
            union(&[
                minus(comb(13.0), minus(comb(8.5), comb(4.0))),
                seg(q, v(8.0, 8.0), v(20.0, 20.0), 2.2),
                minus(
                    circle(q, v(20.0, 20.0), 9.5),
                    minus(circle(q, v(20.0, 20.0), 6.5), circle(q, v(20.0, 20.0), 2.6)),
                ),
            ])
        }
        // An arc from here to there, and there is a cross.
        Icon::LongShot => {
            let ring = minus(circle(p, v(32.0, 50.0), 25.5), circle(p, v(32.0, 50.0), 21.0));
            let arc = ring.max(p.y - 48.0).max(p.x - 47.0);
            union(&[
                arc,
                poly(p, &[v(39.0, 27.5), v(49.0, 20.5), v(55.5, 40.0)]),
                seg(p, v(50.0, 47.0), v(61.0, 58.0), 2.2),
                seg(p, v(61.0, 47.0), v(50.0, 58.0), 2.2),
                rect(p, v(9.0, 53.5), v(7.0, 3.0), 1.0),
            ])
        }
        // Whoever that is behind the newspaper.
        Icon::OpenSecret => {
            let paper = rect(p, v(32.0, 43.0), v(24.0, 16.0), 2.0);
            let fold = seg(p, v(32.0, 26.0), v(32.0, 60.0), 1.0);
            let eyes = circle(p, v(23.0, 38.0), 3.8).min(circle(p, v(41.0, 38.0), 3.8));
            let lines = union(&[
                seg(p, v(13.0, 49.0), v(27.0, 49.0), 1.2),
                seg(p, v(37.0, 49.0), v(51.0, 49.0), 1.2),
                seg(p, v(13.0, 54.0), v(24.0, 54.0), 1.2),
                seg(p, v(37.0, 54.0), v(48.0, 54.0), 1.2),
            ]);
            union(&[
                minus(paper, fold.min(eyes).min(lines)),
                poly(p, &[v(21.0, 21.0), v(23.5, 8.0), v(40.5, 8.0), v(43.0, 21.0)]),
                rect(p, v(32.0, 21.5), v(19.0, 2.6), 2.5),
            ])
        }
        Icon::Infantry => union(&[
            circle(p, v(30.0, 13.0), 6.0),
            rect(p, v(30.0, 29.0), v(7.0, 10.0), 3.0),
            seg(p, v(27.0, 38.0), v(23.0, 55.0), 3.5),
            seg(p, v(33.0, 38.0), v(38.0, 55.0), 3.5),
            seg(p, v(18.0, 27.0), v(52.0, 21.0), 1.8),
            seg(p, v(30.0, 23.0), v(42.0, 26.0), 2.8),
        ]),
        Icon::Vehicle => {
            let wheels = union(&[14.0, 24.0, 34.0, 44.0, 54.0].map(|x| circle(p, v(x, 48.0), 2.4)));
            union(&[
                minus(rect(p, v(32.0, 48.0), v(26.0, 6.0), 5.5), wheels),
                poly(p, &[v(9.0, 42.0), v(55.0, 42.0), v(51.0, 34.0), v(15.0, 34.0)]),
                rect(p, v(28.0, 29.0), v(10.0, 5.5), 3.0),
                seg(p, v(36.0, 28.0), v(60.0, 26.0), 1.8),
            ])
        }
        Icon::Aircraft => union(&[
            poly(p, &[v(32.0, 4.0), v(36.0, 14.0), v(36.0, 50.0), v(32.0, 58.0), v(28.0, 50.0), v(28.0, 14.0)]),
            poly(p, &[v(32.0, 20.0), v(60.0, 42.0), v(60.0, 46.0), v(32.0, 38.0), v(4.0, 46.0), v(4.0, 42.0)]),
            poly(p, &[v(32.0, 46.0), v(44.0, 57.0), v(44.0, 60.0), v(32.0, 56.0), v(20.0, 60.0), v(20.0, 57.0)]),
        ]),
        Icon::Dozer => union(&[
            rect(p, v(36.0, 49.0), v(18.0, 5.5), 5.0),
            rect(p, v(37.0, 38.0), v(15.0, 7.0), 2.0),
            minus(rect(p, v(42.0, 25.0), v(8.0, 7.0), 1.5), rect(p, v(43.0, 24.0), v(5.0, 3.5), 0.5)),
            poly(p, &[v(4.0, 30.0), v(12.0, 32.0), v(12.0, 55.0), v(4.0, 55.0)]),
            seg(p, v(12.0, 44.0), v(24.0, 40.0), 2.2),
            seg(p, v(30.0, 31.0), v(30.0, 20.0), 1.5),
        ]),
        Icon::Collector => {
            let hubs = union(&[14.0, 32.0, 51.0].map(|x| circle(p, v(x, 48.0), 2.0)));
            union(&[
                minus(
                    poly(p, &[v(42.0, 24.0), v(54.0, 24.0), v(60.0, 34.0), v(60.0, 44.0), v(42.0, 44.0)]),
                    poly(p, &[v(46.0, 27.0), v(53.0, 27.0), v(57.0, 34.0), v(46.0, 34.0)]),
                ),
                rect(p, v(23.0, 40.0), v(18.0, 4.0), 1.0),
                rect(p, v(14.0, 30.0), v(7.0, 6.0), 0.8),
                rect(p, v(30.0, 30.0), v(7.0, 6.0), 0.8),
                rect(p, v(22.0, 19.0), v(7.0, 5.0), 0.8),
                minus(union(&[14.0, 32.0, 51.0].map(|x| circle(p, v(x, 48.0), 5.5))), hubs),
            ])
        }
        Icon::Hq => {
            let windows = union(&[16.0, 26.0, 38.0, 48.0].map(|x| rect(p, v(x, 46.0), v(2.5, 2.5), 0.0)));
            union(&[
                minus(rect(p, v(32.0, 46.0), v(26.0, 8.0), 1.0), windows),
                rect(p, v(32.0, 34.0), v(18.0, 6.0), 1.0),
                rect(p, v(30.0, 24.0), v(9.0, 5.0), 1.0),
                seg(p, v(40.0, 24.0), v(40.0, 6.0), 1.4),
                minus(circle(p, v(22.0, 14.0), 6.0), circle(p, v(25.0, 11.0), 6.0)),
                seg(p, v(22.0, 14.0), v(26.0, 20.0), 1.2),
            ])
        }
        Icon::Factory => union(&[
            minus(rect(p, v(30.0, 44.0), v(24.0, 10.0), 1.0), rect(p, v(26.0, 49.0), v(8.0, 6.0), 0.0)),
            poly(
                p,
                &[
                    v(6.0, 34.0),
                    v(6.0, 26.0),
                    v(18.0, 18.0),
                    v(18.0, 26.0),
                    v(30.0, 18.0),
                    v(30.0, 26.0),
                    v(42.0, 18.0),
                    v(42.0, 26.0),
                    v(54.0, 26.0),
                    v(54.0, 34.0),
                ],
            ),
            rect(p, v(50.0, 16.0), v(3.5, 12.0), 0.5),
        ]),
        Icon::Power => {
            let tower = |x: f32| {
                poly(
                    p,
                    &[
                        v(x - 10.0, 54.0),
                        v(x - 6.0, 36.0),
                        v(x - 7.0, 22.0),
                        v(x + 7.0, 22.0),
                        v(x + 6.0, 36.0),
                        v(x + 10.0, 54.0),
                    ],
                )
            };
            union(&[tower(20.0), tower(44.0), circle(p, v(22.0, 13.0), 5.0), circle(p, v(30.0, 9.0), 4.0)])
        }
        Icon::Supply => {
            let crate_at =
                |x: f32, y: f32| minus(rect(p, v(x, y), v(11.0, 8.0), 1.0), rect(p, v(x, y), v(1.0, 8.0), 0.0));
            union(&[crate_at(19.0, 46.0), crate_at(43.0, 46.0), crate_at(31.0, 29.0)])
        }
        Icon::Derrick => union(&[
            rect(p, v(32.0, 55.0), v(26.0, 3.0), 0.5),
            seg(p, v(24.0, 54.0), v(34.0, 22.0), 2.0),
            seg(p, v(44.0, 54.0), v(34.0, 22.0), 2.0),
            seg(p, v(10.0, 26.0), v(56.0, 18.0), 2.8),
            poly(p, &[v(4.0, 22.0), v(14.0, 20.0), v(16.0, 36.0), v(8.0, 38.0)]),
            circle(p, v(52.0, 30.0), 5.0),
            seg(p, v(9.0, 36.0), v(9.0, 54.0), 1.2),
        ]),
        Icon::Lab => union(&[
            circle(p, v(32.0, 42.0), 17.0).max(p.y - 42.0),
            rect(p, v(32.0, 47.0), v(24.0, 5.0), 1.0),
            seg(p, v(40.0, 28.0), v(50.0, 8.0), 1.4),
            circle(p, v(50.0, 8.0), 3.0),
        ]),
        Icon::Defense => union(&[
            poly(p, &[v(12.0, 56.0), v(52.0, 56.0), v(46.0, 42.0), v(18.0, 42.0)]),
            circle(p, v(32.0, 36.0), 10.0),
            seg(p, v(38.0, 32.0), v(60.0, 20.0), 2.6),
        ]),
        Icon::Missile => union(&[
            poly(p, &[v(32.0, 3.0), v(38.0, 14.0), v(38.0, 44.0), v(26.0, 44.0), v(26.0, 14.0)]),
            poly(p, &[v(26.0, 32.0), v(17.0, 48.0), v(26.0, 45.0)]),
            poly(p, &[v(38.0, 32.0), v(47.0, 48.0), v(38.0, 45.0)]),
            rect(p, v(32.0, 55.0), v(22.0, 3.0), 0.5),
        ]),
        Icon::Building => {
            let holes = union(&[
                rect(p, v(32.0, 51.0), v(4.0, 6.0), 0.0),
                rect(p, v(20.0, 42.0), v(3.5, 3.5), 0.0),
                rect(p, v(44.0, 42.0), v(3.5, 3.5), 0.0),
            ]);
            union(&[
                minus(rect(p, v(32.0, 44.0), v(20.0, 12.0), 0.5), holes),
                poly(p, &[v(6.0, 32.0), v(32.0, 10.0), v(58.0, 32.0)]),
            ])
        }
        Icon::Barrage => {
            let shell = |x: f32, y: f32| {
                poly(p, &[v(x, y + 30.0), v(x + 5.0, y + 22.0), v(x + 5.0, y), v(x - 5.0, y), v(x - 5.0, y + 22.0)])
            };
            union(&[shell(16.0, 16.0), shell(32.0, 6.0), shell(48.0, 16.0)])
        }
        Icon::Repair => union(&[rect(p, v(32.0, 32.0), v(7.0, 22.0), 2.0), rect(p, v(32.0, 32.0), v(22.0, 7.0), 2.0)]),
        Icon::Cloak | Icon::Recon => {
            let lens = circle(p, v(32.0, 64.0), 40.0).max(circle(p, v(32.0, 0.0), 40.0));
            let eye = union(&[minus(lens, circle(p, v(32.0, 32.0), 8.0)), circle(p, v(32.0, 32.0), 4.5)]);
            if icon == Icon::Cloak {
                union(&[
                    minus(eye, seg(p, v(14.0, 50.0), v(50.0, 14.0), 4.5)),
                    seg(p, v(14.0, 50.0), v(50.0, 14.0), 2.2),
                ])
            } else {
                eye
            }
        }
        Icon::Upgrade => {
            let chevron = |y: f32| {
                poly(
                    p,
                    &[
                        v(32.0, y),
                        v(54.0, y + 22.0),
                        v(44.0, y + 22.0),
                        v(32.0, y + 10.0),
                        v(20.0, y + 22.0),
                        v(10.0, y + 22.0),
                    ],
                )
            };
            union(&[chevron(8.0), chevron(28.0)])
        }
        Icon::Menu => union(&[18.0, 32.0, 46.0].map(|y| seg(p, v(13.0, y), v(51.0, y), 3.2))),
        Icon::Pause => union(&[22.0, 42.0].map(|x| rect(p, v(x, 32.0), v(5.5, 18.0), 2.5))),
        Icon::Bolt => {
            poly(p, &[v(36.0, 5.0), v(13.0, 36.0), v(29.0, 36.0), v(25.0, 59.0), v(51.0, 25.0), v(34.0, 25.0)])
        }
        Icon::Down | Icon::Up | Icon::Left | Icon::Right => {
            // One chevron, turned.
            let q = p - v(32.0, 32.0);
            let q = match icon {
                Icon::Down => q,
                Icon::Up => v(q.x, -q.y),
                Icon::Left => v(q.y, -q.x),
                _ => v(q.y, q.x),
            };
            seg(v(q.x.abs(), q.y), v(18.0, -9.0), v(0.0, 9.0), 4.0)
        }
        Icon::Check => union(&[seg(p, v(12.0, 33.0), v(26.0, 47.0), 4.0), seg(p, v(26.0, 47.0), v(52.0, 18.0), 4.0)]),
        Icon::Unlinked => {
            // A bowl looking up to the right, its feed on an arm, a foot; and a bar across.
            let bowl = minus(circle(p, v(27.0, 31.0), 19.0), circle(p, v(39.0, 19.0), 20.5));
            let dish = union(&[
                bowl,
                seg(p, v(24.0, 34.0), v(41.0, 17.0), 1.8),
                circle(p, v(42.0, 16.0), 4.0),
                poly(p, &[v(20.0, 44.0), v(30.0, 47.0), v(36.0, 58.0), v(12.0, 58.0)]),
            ]);
            union(&[minus(dish, seg(p, v(8.0, 8.0), v(56.0, 56.0), 6.0)), seg(p, v(8.0, 8.0), v(56.0, 56.0), 3.2)])
        }
        Icon::Cross => union(&[seg(p, v(16.0, 16.0), v(48.0, 48.0), 4.0), seg(p, v(48.0, 16.0), v(16.0, 48.0), 4.0)]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each silhouette covers a fair part of its square (a shape that drew nothing, or filled
    /// the square, would be a broken distance function) and no two look alike.
    #[test]
    fn icons_are_drawn_and_distinct() {
        let masks: Vec<Vec<bool>> = ICONS
            .iter()
            .map(|&i| {
                (0..ICON * ICON)
                    .map(|n| Vec2::new((n % ICON) as f32 + 0.5, (n / ICON) as f32 + 0.5))
                    .map(|p| shape(i, p) < 0.0)
                    .collect()
            })
            .collect();
        for (i, m) in ICONS.iter().zip(&masks) {
            let cover = m.iter().filter(|&&b| b).count() as f32 / (ICON * ICON) as f32;
            assert!((0.05..0.6).contains(&cover), "{i:?} covers {cover:.2} of its square");
        }
        for a in 0..masks.len() {
            for b in a + 1..masks.len() {
                let differ = masks[a].iter().zip(&masks[b]).filter(|(x, y)| x != y).count();
                assert!(differ > 150, "{:?} and {:?} differ in only {differ} pixels", ICONS[a], ICONS[b]);
            }
        }
    }
}
