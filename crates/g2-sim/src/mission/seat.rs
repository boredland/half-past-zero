//! What a computer in the player's seat does for the mission that no skirmish teaches it: it takes a
//! train, sweeps the road for a convoy and has the ships fire. The campaign is measured by it.

use super::*;
use crate::command::Aim;
use crate::defs::{AbilityKind, Act, DamageKind};

/// How many of its army come to a waiting train, or go ahead of a convoy, and how near they gather.
const MUSTER: usize = 40;
const NEARBY: Fx = Fx::from_int(45);
/// It takes to the road once it is this many.
const ENOUGH: usize = 24;
/// The squad on the road; no mission's tag.
const SWEEP: u8 = u8::MAX;
/// Its ships fire at what stands this near the road ahead, and not this near its own.
const AHEAD: Fx = Fx::from_int(60);
const CLEAR_OF: Fx = Fx::from_int(14);
/// How near an army comes to a building it can't hurt, and how far behind it whoever can keeps.
const CLOSE: Fx = Fx::from_int(22);
/// Where it stands instead, and how long all has to be quiet there before whoever lays charges goes in.
const STAND: Fx = Fx::from_int(36);
/// How far it goes at a time, unless it is more than `FEW`.
const BOUND: Fx = Fx::from_int(20);
const FEW: usize = 12;
const PUSH: u32 = 20 * crate::TICKS_PER_SECOND;
const PATIENCE: u32 = 10 * crate::TICKS_PER_SECOND;
/// How long the army stands guard over a base just begun, once the convoy is through.
const GUARD: u32 = 5 * 60 * crate::TICKS_PER_SECOND;

impl World {
    /// A computer in the player's seat gets its army onto a train that waits for it: it gathers
    /// the nearest `MUSTER` soldiers and vehicles there, fighting on the way, and the dearest go
    /// aboard while the others keep watch.
    pub(super) fn board(&mut self, run: &mut Run) {
        for (i, o) in run.def.objectives.iter().enumerate() {
            let Goal::Board { tag } = o.goal else { continue };
            let ramps: Vec<EntityId> = run.tags.iter().filter(|t| t.0 == tag).map(|t| t.1).collect();
            let Some(at) = ramps.first().and_then(|&r| self.entities.get(r)).map(|e| e.pos) else { continue };
            if run.objectives[i] != Status::Active {
                run.squads.retain(|s| s.tag != Some(tag));
                continue;
            }
            let mut army: Vec<(Fx, EntityId)> = (self.entities.iter())
                .filter(|e| e.owner == Some(PLAYER) && e.hp > 0 && e.inside.is_none())
                .filter(|e| self.rules.def(e.def).weapon().is_some() && self.admits(ramps[0], e.id))
                .map(|e| (e.pos.distance(at), e.id))
                .collect();
            army.sort();
            army.truncate(MUSTER);
            // The muster is a squad, so that the seat's AI leaves it alone.
            run.squads.retain(|s| s.tag != Some(tag));
            run.squads.push(Squad {
                tag: Some(tag),
                owner: PLAYER,
                script: Script::Route(&[]),
                units: army.iter().map(|a| a.1).collect(),
                leg: 0,
                since: self.tick,
            });
            let far = |a: &&(Fx, EntityId)| a.0 > NEARBY;
            let idle = |w: &World, u: EntityId| w.entities.get(u).unwrap().order == Order::Idle;
            let late: Vec<EntityId> = army.iter().filter(far).map(|a| a.1).filter(|&u| idle(self, u)).collect();
            if !late.is_empty() {
                self.attack_move(&late, at);
            }
            let mut here: Vec<EntityId> = army.iter().filter(|a| !far(a)).map(|a| a.1).collect();
            here.sort_by_key(|&u| std::cmp::Reverse(self.rules.def(self.entities.get(u).unwrap().def).cost.credits));
            for ramp in ramps {
                let bound = |e: &Entity| e.order == Order::Garrison { container: ramp };
                let coming = self.entities.iter().filter(|e| bound(e)).count() as u32;
                let room = self.garrison_room(PLAYER, ramp).unwrap_or(0).saturating_sub(coming);
                here.retain(|&u| !matches!(self.entities.get(u).unwrap().order, Order::Garrison { .. }));
                for u in here.drain(..here.len().min(room as usize)) {
                    self.entities.get_mut(u).unwrap().order = Order::Garrison { container: ramp };
                }
            }
        }
    }

    /// A computer in the player's seat that has no base yet goes as one army, and only when it is
    /// `ENOUGH`: to the area to clear, and then along the road the convoy will take. Its ships fire
    /// ahead of it.
    pub(super) fn sweep(&mut self, run: &mut Run) {
        run.squads.retain(|s| s.tag != Some(SWEEP) || !s.units.is_empty());
        let goal =
            run.def.objectives.iter().zip(&run.objectives).find(|(_, s)| **s == Status::Active).map(|o| o.0.goal);
        let based = self.entities.iter().any(|e| e.owner == Some(PLAYER) && self.rules.def(e.def).is_base());
        if let (false, Some(goal)) = (based, goal)
            && self.raid(run, goal)
        {
            return;
        }
        if based && (self.topple(run) || self.bar(run)) {
            return;
        }
        let road: Vec<(i64, i64)> = match goal {
            Some(Goal::Clear { area, .. }) if !based => vec![area.at],
            Some(Goal::Deliver { tag, .. }) if !based => {
                let spawned = run.def.triggers.iter().flat_map(|t| t.then).flat_map(|a| match a {
                    Action::Spawn { forces, .. } => *forces,
                    _ => &[],
                });
                let convoy = run.def.forces.iter().chain(spawned).find(|f| f.tag == Some(tag));
                // From its end: that is where the army stands.
                convoy.map_or(Vec::new(), |f| f.script.points().iter().rev().copied().collect())
            }
            _ => Vec::new(),
        };
        if road.is_empty() {
            run.squads.retain(|s| s.tag != Some(SWEEP));
            // With a base of its own its army first stands guard there and then goes its own ways;
            // the ships have what is nearest home.
            if let (true, Some(home)) = (based, self.start(PLAYER)) {
                let through = run.def.objectives.iter().zip(&run.done_at).any(|(o, at)| {
                    matches!(o.goal, Goal::Deliver { .. }) && at.is_some_and(|at| self.tick < at + GUARD)
                });
                if through {
                    let army = self.army();
                    let late: Vec<EntityId> = (army.iter().copied())
                        .filter(|&u| self.entities.get(u).unwrap().order == Order::Idle)
                        .filter(|&u| self.entities.get(u).unwrap().pos.distance(home) > NEARBY)
                        .collect();
                    if !late.is_empty() {
                        self.attack_move(&late, home);
                    }
                    let script = Script::Route(&[]);
                    run.squads.push(Squad { tag: Some(SWEEP), owner: PLAYER, script, units: army, leg: 0, since: 0 });
                }
                self.bombard(home, self.map.width + self.map.height);
            }
            return;
        }
        let mut army = self.army();
        army.truncate(MUSTER);
        let legs = road.len() as u16;
        let at = run.squads.iter().position(|s| s.tag == Some(SWEEP));
        let (mut leg, mut since) = at.map_or((0, self.tick), |k| (run.squads[k].leg.min(legs), run.squads[k].since));
        run.squads.retain(|s| s.tag != Some(SWEEP));
        let point = |leg: u16| {
            let p = road[(leg.max(1) - 1).min(legs - 1) as usize];
            Vec2::from_int(p.0, p.1)
        };
        if army.len() >= ENOUGH || (leg > 0 && !army.is_empty()) {
            let to = point(leg);
            let there = army.iter().filter(|&&u| self.entities.get(u).unwrap().pos.distance(to) <= NEARBY).count();
            let idle: Vec<EntityId> =
                army.iter().copied().filter(|&u| self.entities.get(u).unwrap().order == Order::Idle).collect();
            if leg == 0 || (leg < legs && there * 3 >= army.len() * 2) {
                (leg, since) = (leg + 1, self.tick);
                self.attack_move(&army, point(leg));
            } else {
                let late: Vec<EntityId> =
                    idle.into_iter().filter(|&u| self.entities.get(u).unwrap().pos.distance(to) > NEARBY).collect();
                if !late.is_empty() {
                    self.attack_move(&late, to);
                }
            }
        }
        run.squads.push(Squad { tag: Some(SWEEP), owner: PLAYER, script: Script::Route(&[]), units: army, leg, since });
        self.bombard(point(leg), AHEAD);
    }

    /// While somebody must be kept in (`Goal::Stop`) the whole army goes for whoever of them is nearest
    /// a way out. `false` if nobody is to be stopped, or nobody is there.
    fn bar(&mut self, run: &mut Run) -> bool {
        run.squads.retain(|s| s.tag != Some(SWEEP));
        let goals = run.def.objectives.iter().zip(&run.objectives).filter(|g| *g.1 == Status::Active);
        let found = goals.map(|g| g.0.goal).find_map(|g| match g {
            Goal::Stop { owner, exits, .. } => Some((owner, exits)),
            _ => None,
        });
        let Some((owner, exits)) = found else { return false };
        let far = |p: Vec2| exits.iter().map(|x| x.centre().distance(p)).min().unwrap_or(Fx::ZERO);
        let first = self.units_of(owner).filter(|e| self.sees(PLAYER, e)).min_by_key(|e| (far(e.pos), e.id));
        let Some((at, way)) =
            first.and_then(|e| Some((e.pos, exits.iter().min_by_key(|x| x.centre().distance(e.pos))?.centre())))
        else {
            return false;
        };
        let units = self.army();
        // Ahead of him, not behind.
        let gap = way - at;
        let to = at + gap.scale((NEARBY / gap.length().max(NEARBY)).min(Fx::ONE));
        if self.tick.is_multiple_of(PATIENCE / 2) {
            let free = |u: &EntityId| {
                matches!(
                    self.entities.get(*u).unwrap().order,
                    Order::Idle | Order::Move { .. } | Order::AttackMove { engaged: None, .. }
                )
            };
            let free: Vec<EntityId> = units.iter().copied().filter(free).collect();
            if !free.is_empty() {
                self.attack_move(&free, to);
            }
        }
        let script = Script::Route(&[]);
        run.squads.push(Squad { tag: Some(SWEEP), owner: PLAYER, script, units, leg: 0, since: self.tick });
        true
    }

    /// While the town makes up its mind (`Goal::Opinion`) the army goes for its statues, the nearest
    /// home first. `false` once there is nothing of the kind.
    fn topple(&mut self, run: &mut Run) -> bool {
        let goals = run.def.objectives.iter().zip(&run.objectives).filter(|g| *g.1 == Status::Active);
        let goal = goals
            .map(|g| g.0.goal)
            .find_map(|g| if let Goal::Opinion { statues, .. } = g { Some(statues) } else { None });
        let (Some(tag), Some(home)) = (goal, self.start(PLAYER)) else { return false };
        let left = run.tags.iter().filter(|t| t.0 == tag && self.kept(run, tag, t.1));
        let left = left.filter_map(|t| self.entities.get(t.1)).map(|e| (e.pos.distance(home), e.id, e.pos));
        let Some((_, statue, at)) = left.min_by_key(|l| (l.0, l.1)) else { return false };
        let mut army = self.army();
        army.truncate(MUSTER);
        let under_way = run.squads.iter().any(|s| s.tag == Some(SWEEP) && s.leg > 0) && !army.is_empty();
        run.squads.retain(|s| s.tag != Some(SWEEP));
        // It can't wait for long: the town won't.
        let go = (under_way || self.tick >= GUARD) && army.len() >= FEW || army.len() >= ENOUGH;
        if go {
            let idle: Vec<EntityId> =
                army.iter().copied().filter(|&u| self.entities.get(u).unwrap().order == Order::Idle).collect();
            let (there, late): (Vec<_>, Vec<_>) =
                idle.into_iter().partition(|&u| self.entities.get(u).unwrap().pos.distance(at) <= NEARBY);
            if !late.is_empty() {
                self.attack_move(&late, at);
            }
            for u in there {
                self.entities.get_mut(u).unwrap().order = Order::Attack { target: statue };
            }
        }
        let (script, leg) = (Script::Route(&[]), u16::from(go));
        run.squads.push(Squad { tag: Some(SWEEP), owner: PLAYER, script, units: army, leg, since: self.tick });
        true
    }

    /// Without a base but with somebody to keep alive who lays charges: the others go ahead to the
    /// nearest building on the list, and once nobody there shoots back, the charge goes under it.
    /// At the last they lead the way to the place to reach. `false` if this isn't such a mission.
    fn raid(&mut self, run: &mut Run, goal: Goal) -> bool {
        let charges = |e: &Entity| {
            (self.rules.def(e.def).abilities.iter())
                .position(|a| matches!(a.kind, AbilityKind::Act { act: Act::Charge { .. }, .. }))
        };
        let kept = run.def.objectives.iter().filter_map(|o| match o.goal {
            Goal::Protect { tag } => run.tagged(tag),
            _ => None,
        });
        let found = kept.filter_map(|id| self.entities.get(id)).find_map(|e| Some((e.id, charges(e)? as u8)));
        let Some((sapper, slot)) = found else { return false };
        let mut army = self.army();
        // Nor who has no gun yet.
        let gun = |u: EntityId| self.rules.def(self.entities.get(u).unwrap().def).armed_by;
        army.retain(|&u| u != sapper && gun(u).is_none_or(|g| self.player(PLAYER).upgrades.contains(&g)));
        let me = self.entities.get(sapper).unwrap();
        let (mine, busy) = (me.pos, !matches!(me.order, Order::Idle | Order::Move { .. } | Order::AttackMove { .. }));
        // The nearest building of those left, or the place itself.
        let (target, to) = match goal {
            Goal::Destroy { tag } | Goal::DestroyEach { tag } => {
                let left = run.tags.iter().filter(|t| t.0 == tag && self.kept(run, tag, t.1));
                let left: Vec<&Entity> = left.filter_map(|t| self.entities.get(t.1)).collect();
                let nearest = left.iter().min_by_key(|e| (e.pos.distance(mine), e.id));
                // One that shoots goes before what stands beside it.
                let gun = nearest.and_then(|n| {
                    let guns = left.iter().filter(|e| self.rules.def(e.def).weapon().is_some());
                    guns.filter(|e| e.pos.distance(n.pos) <= STAND).min_by_key(|e| (e.pos.distance(mine), e.id))
                });
                match gun.or(nearest) {
                    Some(e) => (Some(e.id), e.pos),
                    None => return false,
                }
            }
            Goal::Reach { area, .. } => (None, area.centre()),
            _ => return false,
        };
        let quiet = run.squads.iter().find(|s| s.tag == Some(SWEEP)).map_or(self.tick, |s| s.since);
        run.squads.retain(|s| s.tag != Some(SWEEP));
        let near = |w: &World, u: EntityId, r: Fx| w.entities.get(u).unwrap().pos.distance(to) <= r;
        // By short bounds, each once all are there and nobody stands in sight: they fire better than
        // they take it. Up to where their guns reach the place, no nearer.
        let threat = |w: &World, p: Vec2, r: Fx| {
            w.entities.iter().any(|e| {
                let hostile = e.owner.is_some_and(|o| !w.allied(PLAYER, o)) && e.hp > 0 && Some(e.id) != target;
                hostile && w.rules.def(e.def).weapon().is_some() && e.pos.distance(p) <= r && w.sees(PLAYER, e)
            })
        };
        // All by the sapper's own way: the army ahead on it, the sapper behind. By each one's own, or as the
        // crow flies, they part where a cliff lies between.
        let def = self.rules.def(self.entities.get(sapper).unwrap().def);
        let way = self.grid_of(def).0.find(mine, to, |c| c.distance(to) <= CLOSE).unwrap_or_default();
        let along = |r: Fx| way.iter().copied().find(|p| p.distance(mine) >= r).or(way.last().copied());
        let (ahead, next) = (
            along(STAND).unwrap_or(to),
            along(BOUND).filter(|p| target.is_none() || p.distance(to) >= STAND).unwrap_or(mine),
        );
        let idle = army.iter().all(|&u| self.entities.get(u).unwrap().order == Order::Idle);
        // But not for ever: somebody may be stuck, or be watched by who can't be reached.
        let push = self.tick.is_multiple_of(PUSH);
        // Who is still to come by parachute is waited for.
        let more = run.def.triggers.iter().zip(&run.fired).any(|(t, &n)| match t.when {
            When::Between { done, until, times, .. } => {
                run.objectives[done as usize] == Status::Done
                    && run.objectives[until as usize] == Status::Active
                    && u32::from(n) < u32::from(times)
                    && t.then.iter().any(
                        |a| matches!(a, Action::Spawn { forces, .. } if forces.iter().any(|f| f.owner == PLAYER.0)),
                    )
            }
            _ => false,
        });
        let wait = more && army.len() < ENOUGH;
        if !army.is_empty() && !wait && (idle || push) && (push || !threat(self, ahead, NEARBY) || army.len() > FEW) {
            self.attack_move(&army, ahead);
        }
        // Soldiers and vehicles from further off: they come when they see somebody.
        let danger = wait
            || threat(self, to, NEARBY)
            || self.entities.iter().any(|e| {
                let d = self.rules.def(e.def);
                let hostile = e.owner.is_some_and(|o| !self.allied(PLAYER, o)) && e.hp > 0 && d.is_unit();
                hostile && d.weapon().is_some() && e.pos.distance(to) <= NEARBY + BOUND && self.sees(PLAYER, e)
            });
        let there = army.iter().filter(|&&u| near(self, u, STAND)).count();
        let since = if danger || there * 2 < army.len() { self.tick } else { quiet };
        if !busy {
            if self.tick >= since + PATIENCE {
                match target {
                    Some(t) => {
                        // Whoever can hurt a building goes for one that shoots; the charge is for the rest.
                        let shoots = self.rules.def(self.entities.get(t).unwrap().def).weapon().is_some();
                        let hurts = |u: &EntityId| {
                            let w = self.weapon_of(self.entities.get(*u).unwrap());
                            w.is_some_and(|w| w.kind != DamageKind::Sniper)
                        };
                        let gunners: Vec<EntityId> = army.iter().copied().filter(|u| shoots && hurts(u)).collect();
                        for &u in &gunners {
                            self.entities.get_mut(u).unwrap().order = Order::Attack { target: t };
                        }
                        if gunners.is_empty() && self.order_ability(PLAYER, &[sapper], slot, Aim::Unit(t)).is_err() {
                            self.drive_on(&[sapper], to);
                        }
                    }
                    None => self.drive_on(&[sapper], to),
                }
            } else if !wait
                && !threat(self, ahead, STAND)
                && army.iter().filter(|&&u| self.entities.get(u).unwrap().pos.distance(ahead) <= STAND).count() * 2
                    >= army.len()
                && next.distance(mine) > Fx::from_int(6)
            {
                self.drive_on(&[sapper], next);
            }
        }
        army.push(sapper);
        let script = Script::Route(&[]);
        run.squads.push(Squad { tag: Some(SWEEP), owner: PLAYER, script, units: army, leg: 0, since });
        true
    }

    /// A computer in the player's seat sends somebody who can to each building a mission wants taken,
    /// as soon as nobody it knows of guards the place.
    pub(super) fn seize(&mut self, run: &Run) {
        if !self.tick.is_multiple_of(PATIENCE) {
            return;
        }
        for o in run.def.objectives {
            let Goal::Take { tag } = o.goal else { continue };
            for &(_, id) in run.tags.iter().filter(|t| t.0 == tag) {
                let Some(e) = self.entities.get(id).filter(|e| e.owner.is_none()) else { continue };
                let (at, aim) = (e.pos, Aim::Unit(id));
                let guarded = self.entities.iter().any(|e| {
                    let hostile = e.owner.is_some_and(|o| !self.allied(PLAYER, o)) && e.hp > 0;
                    let armed = self.rules.def(e.def).weapon().is_some();
                    hostile && armed && e.pos.distance(at) <= STAND && self.sees(PLAYER, e)
                });
                let bound = |e: &Entity| matches!(e.order, Order::Cast { aim: a, .. } if a == aim);
                if guarded || self.entities.iter().any(|e| e.owner == Some(PLAYER) && bound(e)) {
                    continue;
                }
                let known = &self.player(PLAYER).upgrades;
                let able = |e: &Entity| {
                    let takes = |a: &crate::defs::Ability| matches!(a.kind, AbilityKind::Act { act: Act::Capture, .. });
                    let all = self.rules.def(e.def).abilities;
                    all.iter().position(|a| takes(a) && a.needs.is_none_or(|g| known.contains(&g)))
                };
                let best = (self.entities.iter())
                    .filter(|e| e.owner == Some(PLAYER) && e.hp > 0 && e.inside.is_none())
                    .filter(|e| !matches!(e.order, Order::Cast { .. }))
                    .filter_map(|e| Some((e.pos.distance(at), e.id, able(e)?)))
                    .min();
                if let Some((_, unit, slot)) = best {
                    let _ = self.order_ability(PLAYER, &[unit], slot as u8, aim);
                }
            }
        }
    }

    /// The player's soldiers and vehicles that fight and move, but no aircraft with a runway.
    fn army(&self) -> Vec<EntityId> {
        (self.entities.iter())
            .filter(|e| e.owner == Some(PLAYER) && e.hp > 0 && e.inside.is_none())
            .filter(|e| {
                let d = self.rules.def(e.def);
                d.is_unit() && d.weapon().is_some() && d.jet.is_none() && d.speed() > Fx::ZERO
            })
            .map(|e| e.id)
            .collect()
    }

    /// Every ship of the player's that can fires at the enemy's building it knows of nearest `to`,
    /// no farther than `reach` from it.
    fn bombard(&mut self, to: Vec2, reach: Fx) {
        let guns: Vec<(EntityId, u8)> = (self.entities.iter())
            .filter(|e| e.owner == Some(PLAYER) && e.hp > 0)
            .filter_map(|e| {
                let d = self.rules.def(e.def);
                let slot = d.abilities.iter().position(|a| matches!(a.kind, AbilityKind::Salvo { .. }))?;
                (d.floats && d.speed() == Fx::ZERO).then_some((e.id, slot as u8))
            })
            .collect();
        for (ship, slot) in guns {
            let clear = |p: Vec2| {
                !self.entities.iter().any(|e| e.owner == Some(PLAYER) && e.hp > 0 && e.pos.distance(p) <= CLEAR_OF)
            };
            let known = self.vision(PLAYER).memory.iter().map(|(id, s)| (s.pos.distance(to), *id, s.pos));
            let Some((_, _, at)) = known.filter(|k| k.0 <= reach && clear(k.2)).min_by_key(|k| (k.0, k.1)) else {
                return;
            };
            let _ = self.order_ability(PLAYER, &[ship], slot, Aim::Point(at));
        }
    }
}
