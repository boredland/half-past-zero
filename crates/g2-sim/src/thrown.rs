//! Shock waves that throw units: what stands in one flies off in an arc, tumbles, comes down and
//! bounces until it lies still.
//!
//! src: Zero Hour's `ShockWaveAmount`, `-Radius` and `-TaperOff`: `Object::attemptDamage` and
//! `PhysicsBehavior` (`applyShock`, `applyRandomRotation`, `update`, `handleBounce`,
//! `testStunnedUnitForDestruction`), with `Gravity = -64` and `GroundStiffness = 0.8`. What is
//! thrown from the ground never dies of how it lands: there `update` takes the stun off it in the
//! first frame. Only what a second wave catches in the air can.

use crate::defs::Shock;
use crate::entity::{DeployState, EntityId, Route};
use crate::fixed::{Angle, Fx, Vec2};
use crate::nav::Side;
use crate::rng::Pcg32;
use crate::world::World;

/// How much faster it falls each tick: 64 a second, each second.
const GRAVITY: Fx = Fx::from_ratio(64, 900 * 4);
/// Below this it drags on the ground (`isSignificantlyAboveTerrain`: nine ticks of gravity).
const SKIMS: Fx = Fx(GRAVITY.0 * 9);
/// What is left of its speed after a tick of that, and of its tumbling, in percent.
const DRAG: i64 = 85;
/// What is left of its tumbling after a bounce, in percent.
const DAMPED: i64 = 70;
/// The most it turns over in a tick either way, 0.05 of a radian (`DEFAULT_SHOCK_PITCH` and
/// `-ROLL`, times `PitchRollYawFactor`).
const TUMBLE: i32 = 522;

/// A unit in the air after a shock wave.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Thrown {
    /// How far it goes in a tick, and up or down.
    pub speed: Vec2,
    pub climb: Fx,
    pub height: Fx,
    /// How far it is turned over, nose up or down and to the side, and how much further it
    /// turns each tick.
    pub tilt: [Angle; 2],
    pub spin: [i32; 2],
    /// Another wave caught it in the air.
    pub dazed: bool,
}

impl Thrown {
    fn upside_down(&self) -> bool {
        let [nose, side] = self.tilt.map(|a| Angle(0).off(a).abs() > 16_384);
        nose != side
    }

    /// A tick of its flight; `true` once it lies still.
    fn step(&mut self) -> Landing {
        if self.height <= SKIMS {
            self.dazed = false;
            self.spin = self.spin.map(|s| (s as i64 * DRAG / 100) as i32);
        }
        let was = self.height;
        self.climb -= GRAVITY;
        self.height += self.climb;
        for (t, s) in self.tilt.iter_mut().zip(self.spin) {
            *t = t.plus(Angle(s as i16 as u16));
        }
        let mut landing = Landing::Flies;
        if self.height <= Fx::ZERO {
            let fell = Fx::ZERO - self.climb;
            landing = if was <= Fx::ZERO {
                Landing::Lies
            } else if self.dazed && self.upside_down() {
                Landing::Dies
            } else {
                Landing::Bounces
            };
            // What it would have gone into the ground comes off its fall before it bounces.
            self.climb = (self.climb - self.height).min(Fx::ZERO) + fell * Fx::from_ratio(4, 5);
            self.height = Fx::ZERO;
            self.tilt = [Angle(0); 2];
            self.spin = self.spin.map(|s| (s as i64 * DAMPED / 100) as i32);
            if self.climb <= GRAVITY && landing == Landing::Bounces {
                landing = Landing::Lies;
            }
        }
        landing
    }

    fn drag(&mut self) {
        if self.height <= SKIMS {
            self.speed = self.speed.scale(Fx::from_ratio(DRAG, 100));
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Landing {
    Flies,
    Bounces,
    Lies,
    Dies,
}

impl World {
    /// `shock` from `at` catches `id`: away from there, and up just as hard. What flies, floats or
    /// stands for good isn't thrown.
    pub(crate) fn throw(&mut self, id: EntityId, at: Vec2, shock: Shock) {
        let tick = self.tick;
        let Some(e) = self.entities.get_mut(id) else { return };
        let d = self.rules.def(e.def);
        if !d.is_unit() || d.flies() || d.floats || d.mass <= 0 {
            return;
        }
        let way = e.pos - at;
        let far = way.length();
        let share = (far / shock.radius).min(Fx::ONE) * (Fx::ONE - Fx::from_ratio(shock.edge as i64, 100));
        let speed = shock.force * (Fx::ONE - share) / Fx::from_int(d.mass);
        let t = e.thrown.get_or_insert_default();
        t.dazed = true;
        t.climb += speed;
        if far > Fx::ZERO {
            t.speed = t.speed + way.scale(speed / far);
        }
        // Drawn as a stray shot is (`World::stray`).
        let mut rng = Pcg32::new((tick as u64) << 32 | id.index as u64, 0x7468_726f ^ id.generation as u64);
        for s in &mut t.spin {
            *s += rng.below(2 * TUMBLE as u32 + 1) as i32 - TUMBLE;
        }
    }

    /// A tick of `id`'s flight, if it is in one: until it lies still it does nothing else.
    pub(crate) fn tumble(&mut self, id: EntityId) -> bool {
        let Some(e) = self.entities.get_mut(id) else { return false };
        let Some(mut t) = e.thrown.filter(|_| e.inside.is_none()) else {
            e.thrown = None;
            return false;
        };
        let landing = t.step();
        // Over the railing of a bridge it falls to the ground, and from below it doesn't come up onto one.
        let (here, to) = (e.place(), self.map.clamp(e.pos + t.speed));
        let (on, high) = (self.nav.onward(here, to), self.depth(self.entities.get(id).unwrap()));
        let fell = high > Fx::ZERO && self.nav.side(on) == Side::Ground;
        let landing = if fell {
            t.height += high;
            Landing::Flies
        } else {
            landing
        };
        let e = self.entities.get_mut(id).unwrap();
        (e.pos, e.under) = (on.at, on.under);
        t.drag();
        e.cooldown = e.cooldown.saturating_sub(1);
        e.busy_until = 0;
        e.vel = Vec2::ZERO;
        e.route = Route::default();
        e.thrown = (landing != Landing::Lies).then_some(t);
        if let DeployState::Deploying(_) | DeployState::Packing(_) = e.deploy {
            e.deploy = DeployState::Packed;
        }
        let at = e.pos;
        let drowned = t.dazed && landing != Landing::Flies && self.sheer(at);
        if landing == Landing::Dies || drowned {
            self.entities.get_mut(id).unwrap().hp = 0;
        } else if landing == Landing::Lies {
            let free = self.nav.free_beside(at, on);
            let e = self.entities.get_mut(id).unwrap();
            (e.pos, e.under) = (free.at, free.under);
        }
        true
    }

    /// Whether `at` is a cliff or under water.
    fn sheer(&self, at: Vec2) -> bool {
        let (x, y) = self.nav.cell(at);
        let cell = (y * self.nav.w + x) as usize;
        let on = |cells: &[bool]| cells.get(cell).copied().unwrap_or(false);
        on(&self.map.terrain) && !on(&self.map.decks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Up at 1 a tick, 4 of the original's, and as fast to the side: 2 v / g is 112 ticks.
    #[test]
    fn a_throw_is_an_arc_and_then_bounces() {
        let mut t = Thrown { speed: Vec2::new(Fx::ONE, Fx::ZERO), climb: Fx::ONE, ..Thrown::default() };
        let (mut first, mut all, mut far, mut top) = (None, 0, Fx::ZERO, Fx::ZERO);
        loop {
            all += 1;
            let l = t.step();
            (far, top) = (far + t.speed.x, top.max(t.height));
            t.drag();
            if l != Landing::Flies {
                first.get_or_insert((all, far));
            }
            if l == Landing::Lies {
                break;
            }
            assert!(all < 1_000, "it never lies still");
        }
        let (ticks, off) = first.unwrap();
        assert!((110..=113).contains(&ticks), "{ticks}");
        assert!((off - Fx::from_int(ticks as i64)).abs() < Fx::ONE, "{off:?}");
        assert!((top - Fx::from_ratio(55, 2)).abs() < Fx::ONE, "{top:?}");
        assert!(all > ticks && far > off, "it bounces on");
    }

    #[test]
    fn a_push_weaker_than_its_weight_moves_nothing() {
        let mut t = Thrown { climb: GRAVITY / Fx::from_int(2), ..Thrown::default() };
        assert_eq!(t.step(), Landing::Lies);
    }
}
