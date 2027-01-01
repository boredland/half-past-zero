//! Those that get over cliffs (`Def::climbs`): the EU's Commando and the GLA's Saboteur by hand, and the Combat
//! Cycle at full speed.
//!
//! After Zero Hour, where they have a second locomotor for `CLIFF`. They find their way by a grid of their own, in
//! which bare cliff is open (`MapDef::cliffs`), and may stop on it. Up or down one is a way like any other, however
//! long it takes; along one is dear (`Pathfinder::examineNeighboringCells`).

use crate::defs::Def;
use crate::entity::Entity;
use crate::fixed::{Fx, Vec2};
use crate::nav::{CELL, Grid, Rock};
use crate::world::World;

impl World {
    /// The climbers' grid, if somebody climbs and there is something to climb.
    pub(crate) fn slopes(&self, statics: &[crate::nav::Obstacle]) -> Option<Grid> {
        let cliffs = &self.map.cliffs;
        if !cliffs.contains(&true) || !self.rules.defs.iter().any(|d| d.climbs.is_some()) {
            return None;
        }
        let closed: Vec<bool> = self.nav_terrain().iter().zip(cliffs).map(|(&t, &c)| t && !c).collect();
        let w = Grid::dims(self.map.width, self.map.height).0;
        let height = |i| self.map.heights.between(Grid::centre((i % w) as i32, (i / w) as i32));
        let rock = Rock { cliff: cliffs.clone(), z: (0..cliffs.len()).map(height).collect() };
        Some(Grid::new(self.map.width, self.map.height, statics, &closed).with_rock(rock))
    }

    /// How fast `e`, which goes `speed` on level ground, gets on where it is, on its way to `to`.
    /// src: `Locomotor::moveTowardsPositionClimb`: divided by four times the slope where that is over 1:1.
    pub(crate) fn climbing(&self, e: &Entity, d: &Def, to: Vec2, speed: Fx) -> Fx {
        let Some(c) = d.climbs.filter(|_| self.on_cliff(e.pos)) else { return speed };
        let speed = speed.min(c.speed[self.battered(e) as usize]);
        let ahead = Fx::from_ratio(1, 4);
        let next = e.pos.step_toward(to, ahead);
        if !c.by_hand || next == e.pos {
            return speed;
        }
        let rise = self.map.heights.between(next) - self.map.heights.between(e.pos);
        let slope = rise.abs() / ahead;
        if slope > Fx::ONE { speed / (slope * Fx::from_int(4)) } else { speed }
    }

    /// Whether `p` is on bare cliff.
    pub fn on_cliff(&self, p: Vec2) -> bool {
        if self.map.cliffs.is_empty() {
            return false;
        }
        let (w, h) = Grid::dims(self.map.width, self.map.height);
        let cell = |v: Fx, n: usize| (v.floor_int().max(0) / CELL).min(n as i64 - 1) as usize;
        self.map.cliffs[cell(p.y, h) * w + cell(p.x, w)]
    }
}
