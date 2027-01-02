//! Destructible bridges, after Zero Hour's `BridgeBehavior` and `Bridge::updateDamageState`.
//!
//! A bridge is no entity: it is a deck of the map (`MapDef::bridges`) with hit points here. Any
//! player may order armed units to attack it (Zero Hour's force-attack; the AI never does): they
//! fire at the nearer of its two attack points (`BridgeDef::attack_points`). Every shell and
//! power that bursts within its blast radius of the bridge's centre hurts it too, as Zero Hour's
//! radius damage reaches the bridge's damage object there. At 0 hit points the deck falls: every
//! ground unit on it dies (the engine kills everything on the bridge layer, "regardless of
//! height they might fall"; who is under it comes to no harm) and the deck closes. A constructor at either end
//! repairs it at `REPAIR_PERCENT_PER_SECOND` of its hit points a second, one at a time
//! (`attemptHealingFromSoleBenefactor`); the deck stays closed while one works on it (the
//! scaffolding) and opens once nobody is repairing it and it has hit points again.
//!
//! A deck is a level of its own, as Zero Hour's `PathfindLayer` is: units get onto it and off it at its
//! ends, not through its railings, and pass under it where the ground lies deep enough below
//! (`nav::Cell`). Weapons reach from one level to the other, their range counted on the map as in Zero
//! Hour (`ATTACK_RANGE_IS_2D`) and the deck in nobody's way; blasts count the height as well (`World::lift`).
//!
//! State is hashed only once a bridge has been hurt, so matches where no bridge ever is (and
//! every map without bridges) hash as before.

use crate::entity::{Entity, EntityId, Order, PlayerId, Route};
use crate::fixed::{Fx, Vec2};
use crate::map::{BridgeDef, MapDef};
use crate::nav::{Cell, Grid, Side, Spot};
use crate::world::{Event, TICKS_PER_SECOND, World, footprint};

/// Zero Hour's dozers and workers: `RepairHealthPercentPerSecond = 2.0%`.
pub const REPAIR_PERCENT_PER_SECOND: i32 = 2;

/// A way leads under a deck that is at least this high, one of Zero Hour's cells (`LAYER_Z_CLOSE_ENOUGH_F`,
/// 10 of its units).
const HEADROOM: Fx = Fx::from_ratio(10, 6);
/// So long a unit waits at a bridge for a friend who doesn't drive aside. Ours: a few seconds.
const GIVES_UP: u32 = 4 * TICKS_PER_SECOND;
/// How high a deck lies above the ground at its ends (`BRIDGE_FLOAT_AMT`, a quarter of a unit).
const FLOAT: Fx = Fx::from_ratio(1, 24);
/// How much of its width either railing takes up: Zero Hour leaves out every cell that isn't all on it.
const RAIL: Fx = Fx::ONE;
/// So far in from its end a deck is at the height of the ground. Wide enough for cells that go up like
/// stairs beside a slanting bridge.
const END: Fx = Fx::from_ratio(3, 2);

/// A cell a deck covers, as it is while that stands.
#[derive(Clone, Copy, Debug)]
struct Laid {
    cell: u32,
    what: Cell,
    /// Without the bridge nobody gets there: water, a cliff, or no room under the deck, where its ruin lies.
    shut: bool,
}

/// One bridge's state, in `MapDef::bridges` order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bridge {
    pub hp: i32,
    /// Its full hit points; 0 for a bridge that can't be hurt.
    pub max: i32,
    /// The deck has fallen and isn't open again yet.
    pub down: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Bridges {
    pub(crate) state: Vec<Bridge>,
    /// Direct hits this tick, applied with the shells in `resolve_bridge_hits`. Empty between
    /// ticks.
    hits: Vec<(u16, i32, PlayerId)>,
    /// What lies where, for each.
    laid: Vec<Vec<Laid>>,
}

/// What `def`'s deck does with the cells it covers.
fn lay(map: &MapDef, def: &BridgeDef) -> Vec<Laid> {
    let (w, h) = Grid::dims(map.width, map.height);
    let (d, len) = (def.b - def.a, (def.b - def.a).length().max(Fx::ONE));
    let centre = |c: u32| Grid::centre((c as usize % w) as i32, (c as usize / w) as i32);
    let end = |c: u32| {
        let off = centre(c) - def.a;
        let along = (off.x * d.x + off.y * d.y) / len;
        along < END || along > len - END
    };
    // Nobody gets from the deck's end straight under it.
    let by_end = |c: u32| {
        let (x, y) = ((c as usize % w) as i32, (c as usize / w) as i32);
        (-1..=1).any(|dy| {
            (-1..=1).any(|dx| {
                let (x, y) = (x + dx, y + dy);
                let on = x >= 0 && y >= 0 && x < w as i32 && y < h as i32;
                let c = (y * w as i32 + x) as u32;
                on && def.cells.binary_search(&c).is_ok() && end(c)
            })
        })
    };
    def.cells
        .iter()
        .map(|&cell| {
            let at = centre(cell);
            let off = at - def.a;
            let across = (off.x * d.y - off.y * d.x).abs() / len;
            let low = def.deck(map, at) - map.heights.ground(at) < HEADROOM;
            let gap = def.gap.binary_search(&cell).is_ok();
            let (what, shut) = match () {
                () if across > def.width / Fx::from_int(2) - RAIL => {
                    if gap || low {
                        (Cell::Rail, true)
                    } else {
                        (Cell::Ground, false)
                    }
                }
                () if end(cell) => (Cell::End, gap),
                () if gap || low || by_end(cell) => (Cell::Deck, true),
                () => (Cell::Over, false),
            };
            Laid { cell, what, shut }
        })
        .collect()
}

impl BridgeDef {
    /// How high its deck is over `p`: straight from the ground at one end to that at the other.
    fn deck(&self, map: &MapDef, p: Vec2) -> Fx {
        let (d, off) = (self.b - self.a, p - self.a);
        let len = d.length().max(Fx::ONE);
        let part = ((off.x * d.x + off.y * d.y) / len / len).max(Fx::ZERO).min(Fx::ONE);
        let (from, to) = (map.heights.ground(self.a), map.heights.ground(self.b));
        from + (to - from) * part + FLOAT
    }
}

impl Bridges {
    pub fn new(map: &MapDef) -> Bridges {
        let state = map
            .bridges
            .iter()
            .map(|d| {
                let max = d.hp.unwrap_or(0).saturating_mul(crate::defs::HP_SCALE);
                Bridge { hp: max, max, down: false }
            })
            .collect();
        Bridges { state, hits: Vec::new(), laid: map.bridges.iter().map(|def| lay(map, def)).collect() }
    }

    fn terrain<'a>(&self, map: &'a MapDef) -> (std::borrow::Cow<'a, [bool]>, Vec<Cell>) {
        if map.bridges.is_empty() {
            return (std::borrow::Cow::Borrowed(&map.terrain), Vec::new());
        }
        let (w, h) = Grid::dims(map.width, map.height);
        let (mut shut, mut cells) = (map.terrain.clone(), vec![Cell::Ground; w * h]);
        shut.resize(w * h, false);
        for l in self.laid.iter().flatten() {
            shut[l.cell as usize] |= l.shut;
        }
        for (b, laid) in self.state.iter().zip(&self.laid) {
            for l in laid.iter().filter(|l| !b.down && l.what != Cell::Ground) {
                (shut[l.cell as usize], cells[l.cell as usize]) = (l.what == Cell::Rail, l.what);
            }
        }
        (std::borrow::Cow::Owned(shut), cells)
    }

    /// Whether anything has happened to a bridge yet; until then nothing is hashed.
    fn touched(&self) -> bool {
        self.state.iter().any(|b| b.hp != b.max || b.down)
    }

    pub(crate) fn hash_into(&self, mut put: impl FnMut(u64)) {
        if !self.touched() {
            return;
        }
        put(0x6272_6964_6765);
        for b in &self.state {
            put(((b.hp as u32 as u64) << 1) | b.down as u64);
        }
    }
}

impl Grid {
    /// The ground of `map` with its bridges and `obstacles` on it.
    pub fn of_map(map: &MapDef, obstacles: &[crate::nav::Obstacle]) -> Grid {
        let (terrain, bridges) = Bridges::new(map).terrain(map);
        Grid::with_bridges(map.width, map.height, obstacles, &terrain, bridges)
    }
}

impl World {
    /// Deals `damage` to bridge `i` as if `by` had fired at it this tick, outside any command:
    /// for rendering tools and tests that need a fallen deck without staging a fight. A match
    /// that uses it no longer replays from its commands alone.
    pub fn damage_bridge(&mut self, i: u16, damage: i32, by: PlayerId) {
        self.bridges.hits.push((i, damage, by));
        self.resolve_bridge_hits();
    }

    /// Bridge `i`'s state.
    pub fn bridge(&self, i: u16) -> Option<&Bridge> {
        self.bridges.state.get(i as usize)
    }

    /// The bridge whose deck covers `p`, if any.
    pub fn bridge_at(&self, p: Vec2) -> Option<u16> {
        let (w, _) = Grid::dims(self.map.width, self.map.height);
        let cell = |v: Fx| (v.floor_int().max(0) / crate::nav::CELL) as u32;
        let i = cell(p.y) * w as u32 + cell(p.x);
        self.map.bridges.iter().position(|b| b.cells.binary_search(&i).is_ok()).map(|k| k as u16)
    }

    /// The bridge whose deck one at `p` can stand on, if any: of two that cross the first that stands.
    fn deck_at(&self, p: Vec2) -> Option<u16> {
        let first = self.bridge_at(p)?;
        if !self.bridges.state[first as usize].down {
            return Some(first);
        }
        let (w, _) = Grid::dims(self.map.width, self.map.height);
        let (x, y) = self.nav.cell(p);
        let cell = y as u32 * w as u32 + x as u32;
        let holds = |k: usize| !self.bridges.state[k].down && self.map.bridges[k].cells.binary_search(&cell).is_ok();
        (0..self.map.bridges.len()).find(|&k| holds(k)).map(|k| k as u16)
    }

    /// The map's impassable cells as they are now, and what the others have to do with the bridges that
    /// stand.
    pub(crate) fn nav_terrain(&self) -> (std::borrow::Cow<'_, [bool]>, Vec<Cell>) {
        self.bridges.terrain(&self.map)
    }

    /// Which level `e` is on. A boat is never on a deck.
    pub(crate) fn side(&self, e: &Entity) -> Side {
        let d = self.rules.def(e.def);
        if self.nav.bridged() && !d.floats && !d.flies() { self.nav.side(e.place()) } else { Side::Ground }
    }

    /// The bridge `e` is on the deck of, if any.
    pub fn bridge_of(&self, e: &Entity) -> Option<u16> {
        (self.side(e) != Side::Ground).then(|| self.deck_at(e.pos)).flatten()
    }

    /// How high above the ground somebody at `p` is for being on a deck.
    pub(crate) fn lift(&self, p: Spot) -> Fx {
        if !self.nav.bridged() || self.nav.side(p) != Side::Deck {
            return Fx::ZERO;
        }
        let Some(def) = self.deck_at(p.at).map(|k| &self.map.bridges[k as usize]) else { return Fx::ZERO };
        (def.deck(&self.map, p.at) - self.ground.ground(p.at)).max(Fx::ZERO)
    }

    /// Whether `e` stands on the ground or floats, whatever deck may be above it: for whoever draws it.
    pub fn beneath(&self, e: &Entity) -> bool {
        !self.rules.def(e.def).flies() && self.side(e) == Side::Ground
    }

    /// How far `e` is below the deck of a bridge above it, 0 without one: for whoever draws it.
    pub fn depth(&self, e: &Entity) -> Fx {
        let on_foot = !self.rules.def(e.def).floats && self.nav.bridged() && self.beneath(e);
        let deck = on_foot.then(|| self.deck_at(e.pos)).flatten().map(|k| &self.map.bridges[k as usize]);
        deck.map_or(Fx::ZERO, |b| (b.deck(&self.map, e.pos) - self.ground.ground(e.pos)).max(Fx::ZERO))
    }

    /// `p` as a place to go to: one on a bridge's railing is beside it on the deck.
    pub(crate) fn onto(&self, p: Spot) -> Spot {
        if p.under || !self.nav.bridged() || self.nav.side(p) != Side::Ground || self.deck_at(p.at).is_none() {
            return p;
        }
        self.nav.on_deck(p.at).unwrap_or(p)
    }

    /// How far `e` is from `p`, the height of a deck counted.
    pub(crate) fn off(&self, e: &Entity, p: Spot) -> Fx {
        let flat = e.pos.distance(p.at);
        if !self.nav.bridged() {
            return flat;
        }
        let lift = if self.rules.def(e.def).floats { Fx::ZERO } else { self.lift(e.place()) };
        let up = lift - self.lift(p);
        if up == Fx::ZERO { flat } else { Vec2::new(flat, up).length() }
    }

    /// Ground unit `id` moves to `to`, a step away. With a railing in between it goes along that, as far as it
    /// gets on either axis.
    pub(crate) fn shift(&mut self, id: EntityId, to: Vec2) {
        let e = self.entities.get_mut(id).unwrap();
        if !self.nav.bridged() || self.rules.def(e.def).floats || self.rules.def(e.def).flies() {
            e.pos = to;
            return;
        }
        let (here, step) = (e.place(), to - e.pos);
        let mut ways = [to, Vec2::new(to.x, here.at.y), Vec2::new(here.at.x, to.y)];
        if step.y.abs() > step.x.abs() {
            ways.swap(1, 2);
        }
        let free = ways.into_iter().find(|&p| !self.nav.railed(here, p));
        if let Some(to) = free {
            let on = self.nav.onward(here, to);
            let e = self.entities.get_mut(id).unwrap();
            (e.pos, e.under) = (on.at, on.under);
        }
    }

    /// Whether one of the two is on a bridge and the other beside or under it, so `id` doesn't go looking for `e`:
    /// the way to it leads round by an end and away from it first, and on that way it would be out of sight
    /// again. Ours.
    pub(crate) fn parted(&self, id: EntityId, e: &Entity) -> bool {
        let me = self.entities.get(id).unwrap();
        let walks = |e: &Entity| {
            let d = self.rules.def(e.def);
            !d.flies() && !d.floats
        };
        if !self.nav.bridged() || !walks(me) || !walks(e) {
            return false;
        }
        let (mine, theirs) = (self.nav.side(me.place()), self.nav.side(e.place()));
        // Close to an end the way round is short.
        let above = if mine == Side::Deck { me } else { e };
        let by_end = || {
            let def = self.deck_at(above.pos).map(|k| &self.map.bridges[k as usize]);
            def.is_some_and(|b| b.a.distance(above.pos).min(b.b.distance(above.pos)) <= b.width)
        };
        !mine.meets(theirs) && !by_end()
    }

    /// Whether friends `a` and `b`, who stand at `on` and `by`, go right through each other on a bridge or just
    /// before one, as there is no room to go round: two that meet there once one of them has got nowhere for a
    /// second, soldiers at once; and who has got nowhere for `GIVES_UP` through one that stands or wants to go
    /// the same way.
    ///
    /// src: Zero Hour's `AIUpdateInterface::blockedBy` and `setCanPathThroughUnits`, which do so everywhere.
    pub(crate) fn passes(&self, a: EntityId, on: Side, b: EntityId, by: Side) -> bool {
        let deck = on != Side::Ground || by != Side::Ground;
        if !deck && !self.nav.bridged() {
            return false;
        }
        let (a, b) = (self.entities.get(a).unwrap(), self.entities.get(b).unwrap());
        let (goes, comes) = (a.vel != Vec2::ZERO, b.vel != Vec2::ZERO);
        if !(goes || comes) || !a.owner.zip(b.owner).is_some_and(|(a, b)| self.allied(a, b)) {
            return false;
        }
        let (da, db) = (self.rules.def(a.def), self.rules.def(b.def));
        let along = a.vel.x * b.vel.x + a.vel.y * b.vel.y > Fx::ZERO;
        let meet = goes && comes && !along;
        // Once well into each other they go on.
        let long = footprint(da)[1] + footprint(db)[1];
        let into = !along && a.pos.distance(b.pos) + Fx::from_ratio(3, 2) < long;
        let wait = if meet { TICKS_PER_SECOND } else { GIVES_UP };
        let go_on = into || self.stuck_for(a).max(self.stuck_for(b)) > wait;
        let before = || self.map.bridges.iter().any(|d| d.distance(a.pos) < d.width);
        deck && meet && da.body.is_none() && db.body.is_none() || go_on && (deck || before())
    }

    /// A bridge has fallen or is up again, and the grid is new: who stood on the ground where it is, is
    /// under it now.
    pub(crate) fn duck(&mut self, before: &Grid) {
        let under: Vec<(EntityId, bool)> = (self.entities.iter())
            .filter(|e| self.rules.def(e.def).is_unit() && !self.rules.def(e.def).flies())
            .map(|e| (e.id, self.nav.level(e.pos, before.side(e.place())).under))
            .collect();
        for (id, under) in under {
            self.entities.get_mut(id).unwrap().under = under;
        }
    }

    /// Folded into the nav grid's key, so units replan when a deck falls or opens again.
    pub(crate) fn bridges_key(&self) -> u64 {
        self.bridges.state.iter().enumerate().filter(|(_, b)| b.down).fold(0, |h, (i, _)| h ^ (0x9e37_79b9 << (i % 32)))
    }

    /// Whether `player` may order an attack on bridge `i`: it stands and can be hurt.
    pub(crate) fn bridge_attackable(&self, i: u16) -> bool {
        self.bridge(i).is_some_and(|b| b.max > 0 && !b.down)
    }

    /// Whether bridge `i` has lost hit points, so a constructor has work there.
    pub(crate) fn bridge_repairable(&self, i: u16) -> bool {
        self.bridge(i).is_some_and(|b| b.hp < b.max)
    }

    /// Unit `id` (owned by `owner`, at `pos`, with `weapon`) works on its order to attack
    /// bridge `i`: closes to its weapon's range of the nearer attack point and fires. Returns the
    /// new position and order (idle once the bridge is down).
    pub(crate) fn attack_bridge_step(
        &mut self,
        id: EntityId,
        i: u16,
        weapon: Option<crate::defs::Weapon>,
        speed: Fx,
    ) -> (Vec2, Order) {
        let e = self.entities.get(id).unwrap();
        let (pos, owner, ready) = (e.pos, e.owner.unwrap(), e.cooldown == 0);
        let order = Order::AttackBridge { bridge: i };
        let (Some(w), Some(def)) = (weapon.filter(|w| w.targets.hits(false)), self.map.bridges.get(i as usize)) else {
            return (pos, Order::Idle);
        };
        if !self.bridge_attackable(i) {
            return (pos, Order::Idle);
        }
        if self.rules.def(self.entities.get(id).unwrap().def).floats {
            return self.sail_at_bridge(id, i, w, speed);
        }
        let [p, q] = def.attack_points();
        let aim = if p.distance(pos) <= q.distance(pos) { p } else { q };
        let gap = aim.distance(pos);
        if gap > w.range {
            let (p, _) = self.approach(id, aim, w.range - Fx::ONE, speed);
            return (p, order);
        }
        self.entities.get_mut(id).unwrap().route = Route::default();
        let laid = self.lay(id, aim) || self.face(id, aim);
        if !ready || !laid || gap < w.min_range {
            return (pos, order);
        }
        let tick = self.tick;
        let e = self.entities.get_mut(id).unwrap();
        e.cooldown = e.shot(w, tick);
        self.reveal(id);
        let damage = w.damage.max(1);
        match w.shell {
            None => {
                self.bridges.hits.push((i, damage, owner));
                self.events.push(Event::BridgeHit { bridge: i, from: pos, at: aim, damage, by: owner });
            }
            Some(s) => {
                // The shell bursts on the attack point like any other, hurting enemies there;
                // `land_bridge_shells` gives the bridge its share.
                let lands = tick + w.shell_ticks(s, gap);
                let source =
                    crate::world::ShellSource::Gun { def: self.entities.get(id).unwrap().def, deployed: false };
                self.shells.push(crate::world::ShellInFlight {
                    shooter: id,
                    owner,
                    from: pos,
                    at: aim,
                    fired: tick,
                    lands,
                    damage: w.damage,
                    radius: s.radius,
                    kind: w.kind,
                    outer: w.outer,
                    spares: w.spares,
                    shock: w.shock,
                    residue: s.residue,
                    neutron: w.neutron,
                    under: false,
                    storm: w.storm,
                    empties: w.empties,
                    missile: w.is_missile(),
                    source,
                });
                self.events.push(Event::Fired { shooter: id, from: pos, at: aim, lands, source });
            }
        }
        (pos, order)
    }

    /// `attack_bridge_step` for a boat, which comes at the deck from below: at the nearest of its line.
    fn sail_at_bridge(&mut self, id: EntityId, i: u16, w: crate::defs::Weapon, speed: Fx) -> (Vec2, Order) {
        let e = self.entities.get(id).unwrap();
        let (pos, owner, ready) = (e.pos, e.owner.unwrap(), e.cooldown == 0);
        let (order, def) = (Order::AttackBridge { bridge: i }, &self.map.bridges[i as usize]);
        let aim = def.nearest(pos);
        // Under it is near enough for anything.
        let reach = w.range + def.width / Fx::from_int(2);
        if aim.distance(pos) > reach {
            return (self.approach(id, aim, reach - Fx::ONE, speed).0, order);
        }
        self.entities.get_mut(id).unwrap().route = Route::default();
        let laid = self.lay(id, aim) || self.face(id, aim) || w.suicidal;
        if !ready || !laid {
            return (pos, order);
        }
        let tick = self.tick;
        let e = self.entities.get_mut(id).unwrap();
        e.cooldown = e.shot(w, tick);
        if w.suicidal {
            e.hp = 0;
            self.stats[owner.0 as usize].units_lost += 1;
        }
        self.hit_bridge(i, w.damage.max(1), owner, pos, aim);
        (pos, order)
    }

    /// `owner` does bridge `i` this much harm at `at`, from `from`.
    pub(crate) fn hit_bridge(&mut self, i: u16, damage: i32, owner: PlayerId, from: Vec2, at: Vec2) {
        self.bridges.hits.push((i, damage, owner));
        self.events.push(Event::BridgeHit { bridge: i, from, at, damage, by: owner });
    }

    /// Shells landing this tick (before `land_shells` takes them) hurt every standing bridge
    /// whose centre is within their blast, where Zero Hour keeps the bridge's damage object, and
    /// the bridge whose attack point they were aimed at.
    pub(crate) fn land_bridge_shells(&mut self) {
        if self.map.bridges.is_empty() {
            return;
        }
        let tick = self.tick;
        for s in self.shells.iter().filter(|s| s.lands <= tick) {
            for (k, def) in self.map.bridges.iter().enumerate() {
                let centre = def.a + (def.b - def.a).scale(Fx::from_ratio(1, 2));
                if centre.distance(s.at) <= s.radius || def.attack_points().contains(&s.at) {
                    let damage = s.damage.max(1);
                    self.bridges.hits.push((k as u16, damage, s.owner));
                }
            }
        }
    }

    /// Applies this tick's hits on bridges. A bridge brought to 0 falls: every ground unit on its
    /// deck dies and that closes (through `nav_terrain`, next `refresh_nav`).
    pub(crate) fn resolve_bridge_hits(&mut self) {
        for (i, damage, by) in core::mem::take(&mut self.bridges.hits) {
            let Some(b) = self.bridges.state.get_mut(i as usize) else { continue };
            if b.max == 0 || b.down {
                continue;
            }
            b.hp = (b.hp - damage).max(0);
            if b.hp > 0 {
                continue;
            }
            let def = &self.map.bridges[i as usize];
            let (a, d) = (def.a, def.b - def.a);
            let len_sq = d.length_sq();
            let doomed: Vec<EntityId> = self
                .entities
                .iter()
                .filter(|e| {
                    let ed = self.rules.def(e.def);
                    ed.is_unit() && e.about() && e.hp > 0 && self.bridge_of(e) == Some(i) && {
                        let t = (e.pos - a).x * d.x + (e.pos - a).y * d.y;
                        t >= Fx::ZERO && t <= len_sq
                    }
                })
                .map(|e| e.id)
                .collect();
            self.bridges.state[i as usize].down = true;
            for u in doomed {
                // One of a mob is no loss until the last of them falls: that is the whole.
                let (mob, e) = (self.last_of_mob(u), self.entities.get(u).unwrap());
                let counts = e.mob.is_none() || mob.is_some();
                let owner = e.owner.filter(|_| counts);
                for dead in mob.into_iter().chain([u]) {
                    self.entities.get_mut(dead).unwrap().hp = 0;
                }
                if let Some(o) = owner {
                    self.stats[o.0 as usize].units_lost += 1;
                }
            }
            let centre = a + d.scale(Fx::from_ratio(1, 2));
            self.events.push(Event::BridgeDown { bridge: i, at: centre, by });
        }
    }

    /// Constructor `id` works on its order to repair bridge `i`: walks to the nearer end and,
    /// there, `update_bridge_repairs` heals the bridge. Idle once the bridge is whole.
    pub(crate) fn repair_bridge_step(&mut self, id: EntityId, i: u16, speed: Fx) -> (Vec2, Order) {
        let pos = self.entities.get(id).unwrap().pos;
        let Some(def) = self.map.bridges.get(i as usize) else { return (pos, Order::Idle) };
        if !self.bridge_repairable(i) {
            return (pos, Order::Idle);
        }
        let end = if def.a.distance(pos) <= def.b.distance(pos) { def.a } else { def.b };
        let reach = def.width / Fx::from_int(2);
        let (p, _) = self.approach(id, end, reach, speed);
        (p, Order::RepairBridge { bridge: i })
    }

    /// The first constructor (in entity order) at an end of each damaged bridge heals it, once a
    /// second; a fallen deck opens again when it has hit points and nobody is repairing it.
    pub(crate) fn update_bridge_repairs(&mut self) {
        for k in 0..self.bridges.state.len() {
            let def = &self.map.bridges[k];
            let reach = def.width / Fx::from_int(2) + Fx::from_int(2);
            let working = self.entities.iter().any(|e| {
                e.order == (Order::RepairBridge { bridge: k as u16 })
                    && (e.pos.distance(def.a) <= reach || e.pos.distance(def.b) <= reach)
            });
            let b = &mut self.bridges.state[k];
            if working && self.tick.is_multiple_of(TICKS_PER_SECOND) && b.hp < b.max {
                b.hp = (b.hp + (b.max * REPAIR_PERCENT_PER_SECOND / 100).max(1)).min(b.max);
            }
            if b.down && !working && b.hp > 0 {
                b.down = false;
                self.events.push(Event::BridgeUp { bridge: k as u16 });
            }
        }
    }
}
