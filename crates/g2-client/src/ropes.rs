//! Men going down ropes from a hovering lifter (`g2_sim::ropes`), as it is seen: the rules have them
//! aboard until they are down, here they slide from the hull to the ground or the roof, two to a side.

use bevy::prelude::*;
use g2_sim::ropes::{RopeDrop, Roped};
use g2_sim::{Entity as Unit, World};

use crate::sim::{Sim, to_world};

/// How high above its flight the ropes hang from the lifter's hull.
const HULL: f32 = 6.0;
/// How high it hovers over the ground, over a roof, and at most.
const LIFT: f32 = 9.0;
const OVER_ROOF: f32 = 4.0;
pub const HIGHEST: f32 = 24.0;
/// How far to the side and along they hang.
const OFF: Vec2 = Vec2::new(1.9, 1.5);
/// A man's hands are this far above his feet.
const REACH: f32 = 1.6;

/// The drop `e` is on a rope of.
pub fn on<'a>(world: &'a World, e: &Unit) -> Option<(&'a RopeDrop, &'a Roped)> {
    e.inside?;
    world.rope_drops().iter().find_map(|d| d.men.iter().find(|m| m.man == e.id).map(|m| (d, m)))
}

/// How high above the ground the roof of `house` is.
fn roof(sim: &Sim, house: g2_sim::EntityId) -> Option<f32> {
    let h = sim.world.entity(house)?;
    Some(crate::view::overlay_anchor(sim, h).y - 1.0 - sim.to_world(h.pos).y)
}

/// How high a lifter flies that lets men down at `aim`: well above a tall house.
///
/// src: Zero Hour's `MinDropHeight`, at least so far above the building.
pub fn hover(sim: &Sim, aim: g2_sim::command::Aim) -> f32 {
    let house = match aim {
        g2_sim::command::Aim::Unit(h) => roof(sim, h),
        _ => None,
    };
    house.map_or(LIFT, |r| (r + OVER_ROOF).clamp(LIFT, HIGHEST))
}

/// The upper and lower end of rope `k` of `d`, whose lifter faces `yaw`.
fn ends(sim: &Sim, d: &RopeDrop, k: usize, yaw: f32) -> [Vec3; 2] {
    let side = |odd: bool| if odd { 1.0 } else { -1.0 };
    let off = Quat::from_rotation_y(yaw) * Vec3::new(OFF.x * side(k % 2 == 1), 0.0, OFF.y * side(k >= 2));
    let at = to_world(d.at) + off;
    let base = sim.to_world(d.at).y;
    let foot = d.into.and_then(|h| roof(sim, h)).map_or_else(|| sim.ground_y(at.x, at.z), |r| base + r);
    let aim = d.into.map_or(g2_sim::command::Aim::Here, g2_sim::command::Aim::Unit);
    let top = base + hover(sim, aim) + HULL;
    [at.with_y(top), at.with_y(foot.min(top - 1.0))]
}

/// Where man `m` of `d` is `alpha` of the way through this tick, and the way he faces.
pub fn slides(sim: &Sim, d: &RopeDrop, m: &Roped, alpha: f32, yaw: f32) -> (Vec3, f32) {
    let [top, foot] = ends(sim, d, m.rope as usize, yaw);
    let gone = (sim.world.tick().saturating_sub(m.from) as f32 + alpha) / (m.lands - m.from).max(1) as f32;
    let at = (top - Vec3::Y * REACH).lerp(foot, gone.clamp(0.0, 1.0));
    // To the rope's middle, his back to the open.
    (at, yaw + if m.rope % 2 == 1 { -1.0 } else { 1.0 } * std::f32::consts::FRAC_PI_2)
}

#[derive(Component)]
pub struct Line(g2_sim::EntityId, u8);

/// The ropes themselves, there while the lifter hovers.
pub fn sync(
    mut commands: Commands,
    sim: Res<Sim>,
    looks: Option<Res<crate::view::Assets3d>>,
    mut drawn: Query<(Entity, &Line, &mut Transform)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut hemp: Local<Option<Handle<StandardMaterial>>>,
) {
    let Some(looks) = looks else { return };
    let drops = sim.world.rope_drops();
    let lifter =
        |d: &RopeDrop| sim.world.entity(d.carrier).filter(|c| sim.sees(c) && c.pos.distance(d.at).to_f32() < 2.0);
    let place = |d: &RopeDrop, k: u8| {
        let yaw = crate::sim::facing(lifter(d)?);
        let [top, foot] = ends(&sim, d, k as usize, yaw);
        Some(Transform::from_translation((top + foot) / 2.0).with_scale(Vec3::new(0.09, top.y - foot.y, 0.09)))
    };
    let mut there = Vec::new();
    for (id, line, mut tf) in &mut drawn {
        match drops.iter().find(|d| d.carrier == line.0).and_then(|d| place(d, line.1)) {
            Some(to) => {
                *tf = to;
                there.push(line.0);
            }
            None => commands.entity(id).despawn(),
        }
    }
    for d in drops.iter().filter(|d| !there.contains(&d.carrier)) {
        for k in 0..g2_sim::ropes::ROPES as u8 {
            let Some(tf) = place(d, k) else { break };
            let hemp = hemp.get_or_insert_with(|| {
                materials.add(StandardMaterial {
                    base_color: Color::srgb(0.09, 0.08, 0.06),
                    perceptual_roughness: 0.95,
                    ..default()
                })
            });
            commands.spawn((
                crate::menu::MatchEntity,
                Line(d.carrier, k),
                Mesh3d(looks.cylinder.clone()),
                MeshMaterial3d(hemp.clone()),
                tf,
            ));
        }
    }
}
