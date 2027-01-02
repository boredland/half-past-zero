//! The Angry Mob (`Def::people`): a middle that nobody sees, hits or bumps into, and the people round it,
//! each a unit of their own. The middle is what its player selects and orders, and its hit points are theirs
//! together; they do what it is told, run after it where they stray, and others come for those who fall. With
//! the last of them it is gone.
//!
//! src: Zero Hour's `GLAInfantryAngryMobNexus`, `SpawnBehavior` and `MobMemberSlavedUpdate`.

use std::collections::BTreeMap;

use crate::entity::{Entity, EntityId, Order};
use crate::fixed::{Fx, Vec2};
use crate::nav::Spot;
use crate::world::{World, around};

/// How often one of them looks where the others are, in ticks (`m_framesToWait`).
const LOOKS: u32 = 16;
/// How near its own goal has to be to the mob's for it to go on there, in world units (five of Zero Hour's
/// path cells).
const SAME_WAY: Fx = Fx::from_int(12);
/// How far apart they stand.
const ROOM: Fx = Fx::from_int(2);

/// What is only so of a mob's middle and of its people. Part of the state hash.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Mob {
    /// Whose it is one of; the middle itself has none.
    pub of: Option<EntityId>,
    /// The middle's: when those who are missing come, and until when nobody else does.
    pub(crate) due: Vec<u32>,
    pub(crate) door: u32,
    /// How many have come so far, and how many there were a tick ago.
    pub(crate) called: u32,
    pub(crate) were: u32,
    /// What its people were last told.
    pub(crate) told: Option<Order>,
    /// One of its people's: how many looks in a row it has been far too far off.
    pub(crate) lost: u32,
}

/// `order` without whom it has come upon on the way.
fn meant(order: Order) -> Order {
    match order {
        Order::AttackMove { dest, under, pace, .. } => Order::AttackMove { dest, under, pace, engaged: None },
        Order::Hold { .. } => Order::Hold { engaged: None },
        Order::Guard { ward, at, under, within, air, .. } => {
            Order::Guard { ward, at, under, within, engaged: None, air }
        }
        o => o,
    }
}

/// Where `order` leads, if it is to a spot.
fn goal(order: Order) -> Option<Spot> {
    match order {
        Order::Move { target, under, .. } => Some(Spot { at: target, under }),
        Order::AttackMove { dest, under, .. } => Some(Spot { at: dest, under }),
        _ => None,
    }
}

impl World {
    /// The middle of the mob `e` is one of.
    pub fn mob_of(&self, e: &Entity) -> Option<EntityId> {
        e.mob.as_ref()?.of
    }

    /// The people of the mob `id`.
    pub fn people_of(&self, id: EntityId) -> impl Iterator<Item = &Entity> {
        self.entities.iter().filter(move |e| e.hp > 0 && self.mob_of(e) == Some(id))
    }

    /// The mob that goes with `id`, if that is the last one of it.
    pub(crate) fn last_of_mob(&self, id: EntityId) -> Option<EntityId> {
        let mob = self.mob_of(self.entities.get(id)?)?;
        self.people_of(mob).all(|e| e.id == id).then_some(mob)
    }

    /// How fast one of a mob goes, if `e` is one: it runs while it is behind, lets the others catch up when it
    /// is ahead, and changes its pace every now and then.
    pub(crate) fn mob_pace(&self, e: &Entity, own: Fx) -> Fx {
        let Some(mob) = self.mob_of(e).and_then(|m| self.entities.get(m)) else { return own };
        let Some(p) = self.rules.def(mob.def).people else { return own };
        let left = |e: &Entity| goal(e.order).map_or(Fx::ZERO, |to| to.at.distance(e.pos));
        if e.pos.distance(mob.pos) > p.strays {
            let ahead = mob.vel != Vec2::ZERO && left(mob) > left(e);
            return if ahead { p.slow } else { p.fast };
        }
        // Two seconds or so at each.
        let mood = e.id.index.wrapping_mul(0x9e37_79b1).wrapping_add((self.tick() / 59).wrapping_mul(0x85eb_ca77));
        [own, p.slow, p.fast][(mood >> 16) as usize % 3]
    }

    pub(crate) fn step_mobs(&mut self) {
        let mut mobs: BTreeMap<EntityId, Vec<EntityId>> = BTreeMap::new();
        let mut astray = Vec::new();
        for e in self.entities.iter().filter(|e| e.hp > 0) {
            if self.rules.def(e.def).people.is_some() {
                mobs.entry(e.id).or_default();
            } else if let Some(mob) = self.mob_of(e) {
                match self.entities.get(mob).filter(|m| m.hp > 0) {
                    Some(_) => mobs.entry(mob).or_default().push(e.id),
                    None => astray.push(e.id),
                }
            }
        }
        for id in astray {
            self.entities.get_mut(id).unwrap().hp = 0;
        }
        for (id, mut people) in mobs {
            self.call_people(id, &mut people);
            self.lead(id, &people);
            // All of them are as good as the best.
            let ranks = people.iter().chain([&id]).map(|&p| self.rank(self.entities.get(p).unwrap()));
            let best = ranks.max().unwrap_or(0);
            for &p in people.iter().chain([&id]) {
                if self.rank(self.entities.get(p).unwrap()) < best {
                    self.set_rank(p, best);
                }
            }
            let hp = people.iter().map(|&p| self.entities.get(p).unwrap().hp.max(0)).sum();
            self.entities.get_mut(id).unwrap().hp = hp;
        }
    }

    /// Those who are due join the mob `id` and its `people`: the first at once, then one after the other.
    fn call_people(&mut self, id: EntityId, people: &mut Vec<EntityId>) {
        let tick = self.tick();
        let e = self.entities.get_mut(id).unwrap();
        let (here, pos, hull, owner) = (e.place(), e.pos, e.hull, e.owner);
        let p = self.rules.def(e.def).people.unwrap();
        let mut m = e.mob.take().unwrap_or_default();
        if m.called == 0 && m.due.is_empty() {
            m.due = vec![tick; p.count as usize];
        }
        for _ in people.len() as u32..m.were {
            m.due.push(tick + p.back);
        }
        while let Some(k) = m.due.iter().position(|&t| t <= tick)
            && let Some(owner) = owner
            && (m.called < p.first || m.door <= tick)
        {
            m.due.remove(k);
            // Later ones come up beside whoever is nearest the middle.
            let near = |a: &&EntityId| (self.entities.get(**a).unwrap().pos.distance(pos), **a);
            let host = people.iter().filter(|_| m.called >= p.first).min_by_key(near).copied();
            let by = host.map_or(here, |h| self.entities.get(h).unwrap().place());
            let at = self.near_by(by, around(people.len() as u32, ROOM));
            let at = self.nav.free_beside(at.at, at);
            let kind = p.kinds[m.called as usize % p.kinds.len()];
            let one = self.spawn_owned(kind, owner, at.at);
            let e = self.entities.get_mut(one).unwrap();
            e.mob = Some(Box::new(Mob { of: Some(id), ..Mob::default() }));
            (e.hull, e.under) = (hull, at.under);
            people.push(one);
            m.called += 1;
            if m.called >= p.first {
                m.door = tick + p.every;
            }
        }
        m.were = people.len() as u32;
        self.entities.get_mut(id).unwrap().mob = Some(m);
    }

    /// The place `by` this far from `to`, on the same level as that.
    fn near_by(&self, to: Spot, by: Vec2) -> Spot {
        let (at, side) = (self.map.clamp(to.at + by), self.nav.side(to));
        let there = self.nav.level(at, side);
        if self.nav.side(there).meets(side) { there } else { self.nav.free_beside(at, to) }
    }

    /// Whether `a` and `b` are near enough for one of a mob to be going the same way.
    fn same_way(&self, a: Spot, b: Spot) -> bool {
        a.at.distance(b.at) <= SAME_WAY && self.nav.side(a).meets(self.nav.side(b))
    }

    /// Has the `people` of the mob `id` do what it is told, and keeps them together.
    fn lead(&mut self, id: EntityId, people: &[EntityId]) {
        let tick = self.tick();
        let mob = self.entities.get(id).unwrap();
        let (here, pos, moves, foe) = (mob.place(), mob.pos, mob.vel != Vec2::ZERO, mob.order.target());
        let p = self.rules.def(mob.def).people.unwrap();
        let (order, told) = (meant(mob.order), mob.mob.as_ref().and_then(|m| m.told));
        // Having got there they go on to their own places; told to stop, they do.
        let there = told.and_then(goal).is_some_and(|to| self.same_way(to, here));
        let fresh = told != Some(order) && !(order == Order::Idle && there);
        self.entities.get_mut(id).unwrap().mob.as_mut().unwrap().told = Some(order);
        for (k, &one) in people.iter().enumerate() {
            let place = around(k as u32, ROOM);
            let on = |at: Vec2, under: bool| self.near_by(Spot { at, under }, place);
            let walk = |to: Spot| {
                let to = self.near_by(to, place);
                Order::Move { target: to.at, under: to.under, pace: p.fast }
            };
            let own = match order {
                Order::Move { target, under, .. } => walk(Spot { at: target, under }),
                Order::AttackMove { dest, under, .. } => {
                    let to = on(dest, under);
                    Order::AttackMove { dest: to.at, under: to.under, pace: p.fast, engaged: None }
                }
                Order::Attack { .. } | Order::Hold { .. } | Order::Guard { .. } | Order::AttackBridge { .. } => order,
                _ => Order::Idle,
            };
            let e = self.entities.get(one).unwrap();
            let mut new = fresh.then_some(own);
            let mut lost = e.mob.as_ref().map_or(0, |m| m.lost);
            if (tick + one.index).is_multiple_of(LOOKS) {
                let off = e.pos.distance(pos);
                if off > p.strays {
                    let far = off > p.strays * Fx::from_int(3);
                    lost += far as u32;
                    // Where the mob is going, so that they meet again there, or to where it stands.
                    let to = goal(order).filter(|_| moves && lost * 3 <= p.gives_up).unwrap_or(here);
                    if goal(e.order).is_none_or(|g| !self.same_way(g, to)) || e.order.target().is_some() {
                        new = Some(walk(to));
                    }
                } else {
                    lost = 0;
                    let free = e.vel == Vec2::ZERO && e.order.target().is_none();
                    if free && let Some(target) = foe {
                        new = Some(Order::Attack { target });
                    } else if free && e.order == Order::Idle && !matches!(order, Order::Move { .. } | Order::Idle) {
                        new = Some(own);
                    } else if free
                        && e.order == Order::Idle
                        && !moves
                        && !self.nav.side(e.place()).meets(self.nav.side(here))
                    {
                        // Right above or below the others.
                        new = Some(walk(here));
                    }
                }
            }
            let gone = lost > p.gives_up;
            let e = self.entities.get_mut(one).unwrap();
            e.mob.as_mut().unwrap().lost = lost;
            if gone {
                e.hp = 0;
            } else if let Some(new) = new {
                (e.order, e.route) = (new, Default::default());
                e.steps.clear();
            }
        }
    }
}
