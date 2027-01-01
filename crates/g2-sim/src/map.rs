use crate::defs::{Faction, Tech};
use crate::fixed::{Angle, Fx, Vec2};

#[derive(Clone, Debug)]
pub struct MapDef {
    pub name: String,
    /// World size: `0..width` × `0..height`.
    pub width: Fx,
    pub height: Fx,
    pub spawns: Vec<Vec2>,
    pub supply_piles: Vec<(Vec2, i64)>,
    /// Oil derricks and the like: nobody's until somebody captures them.
    pub tech: Vec<TechSite>,
    /// Cells ground units can't enter (cliffs, water), laid out like `nav::Grid`. Empty means
    /// open ground everywhere.
    pub terrain: Vec<bool>,
    /// Those of them that are bare cliff, same layout: some climb them (`crate::climb`). Empty means none. None lies under
    /// a deck.
    pub cliffs: Vec<bool>,
    /// Cells under water, same layout: what boats go by (`crate::sea`), under bridges too. Empty
    /// means a dry map.
    pub water: Vec<bool>,
    /// Cells on a bridge deck, same layout: walkable, but nothing may be built there, or a
    /// building could close the only crossing. Empty means no bridges.
    pub decks: Vec<bool>,
    /// Neutral buildings infantry can garrison.
    pub civilians: Vec<House>,
    /// The bridges whose decks `decks` marks, in map order (`World::bridges` follows it).
    pub bridges: Vec<BridgeDef>,
    /// Ground heights (`crate::sight`); empty on flat maps.
    pub heights: Heights,
    /// The trains that run on it.
    pub trains: Vec<crate::train::TrainDef>,
    /// The ways its author laid to each start, which the computer's armies come by (`ai::squads`).
    pub ways: Vec<Way>,
    /// The outline of the ground between the bases, which the computer's armies meet on, if its author drew one
    /// (`MapDef::contested`).
    pub zone: Vec<Vec2>,
}

/// A building of a map's own that whoever captures it has the use of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TechSite {
    pub kind: Tech,
    pub at: Vec2,
    pub facing: Angle,
}

/// One of the ways to a start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Way {
    /// Which start it leads to (`MapDef::spawns`).
    pub to: u8,
    pub side: Side,
    /// From far off to the start.
    pub points: Vec<Vec2>,
}

/// Which of the ways to a start: up the middle, round the side, in from behind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side {
    Center,
    Flank,
    Back,
}

/// A building of a map's own that infantry can garrison.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct House {
    pub at: Vec2,
    /// The circle inside its walls, by which it is told what it is (`Rules::civilian_for`).
    pub radius: Fx,
    /// Half the width and half the length of its walls, and the way its length runs.
    pub body: [Fx; 2],
    pub facing: Angle,
}

impl House {
    /// How far it reaches from its middle at most: its corners.
    pub fn reach(&self) -> Fx {
        Vec2::new(self.body[0], self.body[1]).length().max(self.radius)
    }

    /// How far `p` is from its walls, nothing inside them.
    pub fn distance(&self, p: Vec2) -> Fx {
        let (d, ahead) = (p - self.at, self.facing.ahead());
        let along = (d.x * ahead.x + d.y * ahead.y).abs() - self.body[1];
        let across = (d.x * ahead.y - d.y * ahead.x).abs() - self.body[0];
        Vec2::new(along.max(Fx::ZERO), across.max(Fx::ZERO)).length()
    }
}

/// Ground height samples on a square grid with `step` world units between samples, sample
/// `(0, 0)` at the map's origin, `w` across and `h` down, row-major. Heights are in world
/// units. Empty means flat ground.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Heights {
    pub step: Fx,
    pub w: u32,
    pub h: u32,
    pub z: Vec<Fx>,
}

/// One bridge: its deck runs straight from `a` to `b` and is `width` wide.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BridgeDef {
    pub a: Vec2,
    pub b: Vec2,
    pub width: Fx,
    /// Hit points; `None` for a bridge the map makes indestructible.
    pub hp: Option<i32>,
    /// Nav cells (`nav::Grid` layout) on this deck, where ground units die when it falls.
    pub cells: Vec<u32>,
    /// The subset of `cells` that is water or cliff below the deck: closed while it is down.
    pub gap: Vec<u32>,
}

impl BridgeDef {
    /// The two points weapons aim at, as Zero Hour's `getBridgeAttackPoints`: each end moved
    /// half the deck's width in along it.
    pub fn attack_points(&self) -> [Vec2; 2] {
        let d = self.b - self.a;
        let len = d.length();
        if len <= self.width {
            let mid = self.a + d.scale(Fx::from_ratio(1, 2));
            return [mid, mid];
        }
        let step = d.scale(self.width / Fx::from_int(2) / len);
        [self.a + step, self.b - step]
    }

    /// Distance from `p` to the line between the attack points.
    pub fn distance(&self, p: Vec2) -> Fx {
        p.distance(self.nearest(p))
    }

    /// The point of the line between the attack points that is nearest `p`.
    pub fn nearest(&self, p: Vec2) -> Vec2 {
        let [s, e] = self.attack_points();
        let d = e - s;
        let len_sq = d.length_sq();
        if len_sq == Fx::ZERO {
            return s;
        }
        let t = ((p.x - s.x) * d.x + (p.y - s.y) * d.y) / len_sq;
        let t = t.max(Fx::ZERO).min(Fx::ONE);
        s + d.scale(t)
    }
}

impl MapDef {
    /// Where there is money to be had: its supply piles, then its derricks.
    pub fn resources(&self) -> impl Iterator<Item = Vec2> + '_ {
        self.supply_piles.iter().map(|p| p.0).chain(self.derricks())
    }

    pub fn derricks(&self) -> impl Iterator<Item = Vec2> + '_ {
        self.tech.iter().filter(|t| t.kind == Tech::Derrick).map(|t| t.at)
    }

    pub fn contains(&self, p: Vec2) -> bool {
        p.x >= Fx::ZERO && p.y >= Fx::ZERO && p.x <= self.width && p.y <= self.height
    }

    pub fn clamp(&self, p: Vec2) -> Vec2 {
        Vec2::new(p.x.max(Fx::ZERO).min(self.width), p.y.max(Fx::ZERO).min(self.height))
    }

    /// Whether `p` lies on the ground between the bases: inside `zone`, or, on a map without one, no nearer to any
    /// start than a third of the way from that to the next.
    pub fn contested(&self, p: Vec2) -> bool {
        if self.zone.len() >= 3 {
            let mut inside = false;
            let mut a = self.zone[self.zone.len() - 1];
            for &b in &self.zone {
                if (a.y > p.y) != (b.y > p.y) {
                    // Which side of the edge it is on, without dividing.
                    let side = (b.x - a.x) * (p.y - a.y) - (p.x - a.x) * (b.y - a.y);
                    inside ^= (side > Fx::ZERO) == (b.y > a.y);
                }
                a = b;
            }
            return inside;
        }
        self.spawns.iter().all(|&s| {
            let next = self.spawns.iter().filter(|&&o| o != s).map(|o| o.distance(s)).min();
            next.is_some_and(|next| p.distance(s) * Fx::from_int(3) >= next)
        })
    }

    /// Whether ground units can stand at `p`: inside the map and not on impassable terrain.
    pub fn walkable(&self, p: Vec2) -> bool {
        if !self.contains(p) {
            return false;
        }
        if self.terrain.is_empty() {
            return true;
        }
        let (w, h) = crate::nav::Grid::dims(self.width, self.height);
        let cell = |v: Fx, n: usize| (v.floor_int().max(0) / crate::nav::CELL).min(n as i64 - 1) as usize;
        !self.terrain[cell(p.y, h) * w + cell(p.x, w)]
    }

    /// Whether `p` lies under water that is on the map (`MapDef::water`).
    pub fn wet(&self, p: Vec2) -> bool {
        let (w, h) = crate::nav::Grid::dims(self.width, self.height);
        let cell = |v: Fx, n: usize| (v.floor_int().max(0) / crate::nav::CELL).min(n as i64 - 1) as usize;
        self.contains(p) && self.water.get(cell(p.y, h) * w + cell(p.x, w)) == Some(&true)
    }

    /// Whether any cell where buildings may not stand (impassable terrain, bridge decks) has its
    /// centre within `r` of `c`.
    pub fn terrain_within(&self, c: Vec2, r: Fx) -> bool {
        self.no_ground(c, [r; 2], |p| p.distance(c) < r)
    }

    /// The same for the box of `half` its width and length about `c` that faces `facing`.
    pub fn terrain_in_box(&self, c: Vec2, half: [Fx; 2], facing: crate::fixed::Angle) -> bool {
        let back = crate::fixed::Angle(0).minus(facing);
        self.no_ground(c, crate::nav::span(half, facing), |p| {
            let off = (p - c).turned(back);
            off.x.abs() < half[0] && off.y.abs() < half[1]
        })
    }

    /// Whether a cell nothing can stand on has its middle `under` what reaches `reach` from `c`.
    fn no_ground(&self, c: Vec2, reach: [Fx; 2], under: impl Fn(Vec2) -> bool) -> bool {
        if self.terrain.is_empty() && self.decks.is_empty() {
            return false;
        }
        let (w, h) = crate::nav::Grid::dims(self.width, self.height);
        let cell = |v: Fx, n: usize| (v.floor_int().max(0) / crate::nav::CELL).min(n as i64 - 1) as i32;
        let (x0, x1) = (cell(c.x - reach[0], w), cell(c.x + reach[0], w));
        let (y0, y1) = (cell(c.y - reach[1], h), cell(c.y + reach[1], h));
        let no_build = |i: usize| self.terrain.get(i) == Some(&true) || self.decks.get(i) == Some(&true);
        (y0..=y1)
            .any(|y| (x0..=x1).any(|x| no_build(y as usize * w + x as usize) && under(crate::nav::Grid::centre(x, y))))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerSetup {
    pub faction: Faction,
    pub starting_credits: i64,
    /// Played by the built-in AI at this level; `None` for a human.
    pub ai: Option<AiLevel>,
    /// The chosen general of `faction`, or `None` to play the plain faction.
    pub general: Option<crate::defs::GeneralId>,
    /// The player's side: players with the same non-zero team are allies (they never shoot or
    /// splash each other, share their vision and win together); 0, the default, plays alone,
    /// as Generals' LAN lobby's "-" team.
    pub team: u8,
    /// Which of the map's starts is theirs (`MapDef::spawns`); without one, the first nobody else
    /// has, in the players' order.
    pub start: Option<u8>,
    /// The colour they are drawn in, by its number among the client's; without one, their side's
    /// own if it is free. Nothing here depends on it.
    pub colour: Option<u8>,
}

/// How strong the built-in AI plays. In a skirmish each plays as Zero Hour's scripts for that level do
/// (`opponent.toml`). `Easy` keeps a few small teams and sends them out at fixed times. `Normal` and
/// `Hard` attack in waves of squads, each with its own task and way to go, never weigh their chances
/// and never retreat (`ai::squads`); `Hard` starts sooner and is given money. All of them guard their
/// base and their constructors. `Onslaught` runs no economy: its waves appear on a schedule
/// (`crate::onslaught`) and attack.
///
/// A mission has difficulties of its own. There `Easy` sends whoever is idle, five at a time, and `Normal`
/// plays as `Hard`, which gathers one army and judges the battle (strength seen, threats at home, its own
/// fights) before it attacks, and retreats from losing ones.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub enum AiLevel {
    #[default]
    Easy,
    Normal,
    Hard,
    Onslaught,
}

impl AiLevel {
    /// The levels that play a skirmish; `Onslaught` is its own mode.
    pub const ALL: [AiLevel; 3] = [AiLevel::Easy, AiLevel::Normal, AiLevel::Hard];

    pub fn name(self) -> &'static str {
        match self {
            AiLevel::Easy => "Easy",
            AiLevel::Normal => "Normal",
            AiLevel::Hard => "Hard",
            AiLevel::Onslaught => "Onslaught",
        }
    }

    /// The tick in a skirmish before which nothing attacks and no support power is used; the base is
    /// defended all the same.
    pub fn first_attack(self) -> u32 {
        let second = crate::world::TICKS_PER_SECOND;
        match self {
            AiLevel::Easy => 420 * second,
            AiLevel::Normal => 140 * second,
            AiLevel::Hard | AiLevel::Onslaught => 0,
        }
    }

    /// Whether it is one of those that play the whole game (`Normal`, `Hard`).
    pub fn judges(self) -> bool {
        matches!(self, AiLevel::Normal | AiLevel::Hard)
    }
}

#[derive(Clone, Debug)]
pub struct MatchSetup {
    pub map: MapDef,
    pub seed: u64,
    pub players: Vec<PlayerSetup>,
    pub options: MatchOptions,
}

impl MatchSetup {
    /// The start each player has, as an index into the map's; `None` where they are used up, which
    /// only the onslaught can do without.
    pub fn starts(&self) -> Vec<Option<usize>> {
        starts(&self.players, self.map.spawns.len())
    }
}

/// `MatchSetup::starts` on a map with `n`.
pub(crate) fn starts(players: &[PlayerSetup], n: usize) -> Vec<Option<usize>> {
    let picked: Vec<usize> = players.iter().filter_map(|p| p.start).map(usize::from).collect();
    let mut free = (0..n).filter(|i| !picked.contains(i));
    players.iter().map(|p| p.start.map(usize::from).or_else(|| free.next())).collect()
}

/// What the players agree on before a match, besides the map and who plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchOptions {
    /// Whether the satellite link goes now and then (`crate::link`), which only the
    /// AntiOrcCoalition feels; without one of them in the match it makes no difference.
    pub outages: bool,
    pub superweapons: Superweapons,
    pub fog: Fog,
    /// How fast time passes, in percent, one of `SPEEDS`. The driver's to keep to: a tick is a tick here.
    pub speed: u8,
}

impl Default for MatchOptions {
    fn default() -> Self {
        MatchOptions { outages: true, superweapons: Superweapons::Any, fog: Fog::On, speed: 100 }
    }
}

/// The speeds a match may run at, in percent.
pub const SPEEDS: [u8; 6] = [50, 75, 100, 125, 150, 200];

/// How many superweapons a player may have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Superweapons {
    Any,
    /// One at a time, whatever kind (Zero Hour's "Limit Superweapons").
    One,
    None,
}

impl Superweapons {
    pub const ALL: [Superweapons; 3] = [Superweapons::Any, Superweapons::One, Superweapons::None];
}

/// What the fog of war hides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fog {
    /// The map until somebody was there, and the enemy wherever nobody looks.
    On,
    /// Only the enemy: everyone knows the map from the start.
    Explored,
    /// Nothing, for the people who watch or play. Units still see no further than they do.
    Off,
}

impl Fog {
    pub const ALL: [Fog; 3] = [Fog::On, Fog::Explored, Fog::Off];
}
