//! Mouse and keyboard → sim commands.
//!
//! Left click/drag: select own units (click on a building selects it); a double click on an
//! own unit or building adds every one of its kind on screen (OpenRA's `SelectActorsOnScreen`).
//! A drag over units that fight leaves the others out, unless Ctrl is held.
//! Right click: context order (enemy → attack, supply pile → gather, own foundation →
//! construct, ground → move), on release, so a right-button drag that panned the camera
//! orders nothing. Ctrl + click on the ground attack-moves. With only own production buildings
//! selected, a click on the ground sets their rally point (OpenRA's `RallyPoint`). Under the
//! Classic control scheme (`settings.rs`, as OpenRA's) a left click orders the selected units
//! instead, unless it is on one of our own units or buildings, which it selects; a right click
//! deselects. Each order shows where it went (`feedback.rs`).
//! Building and training are by clicking the build grid, as in OpenRA: a constructor's cell
//! starts placing that building (left click places, Esc cancels; as in Zero Hour the press picks
//! the spot, a drag from there turns the building to face the cursor, and letting go orders it), a building's cell queues
//! that unit or research; Backspace cancels the selected building's last item. The number
//! keys are control groups, and Z / X select many at once (`select.rs`). Clicking the minimap
//! moves the camera there. A click on any HUD panel stays with the HUD: it never selects or
//! orders in the world.
//! Space pauses, +/- change speed (×1, ×2, ×4, ×8). F10 surrenders. Tab selects the next own
//! collector and centres the camera on it. F1-F9 arm the side's powers: the next left click
//! aims one (right click or Esc disarms). Esc is handled by `menu` alone, so it cancels a placement or an
//! armed power before it opens the pause menu.
//! H stops the selected units, J has them hold their position, and K has them guard what the
//! next left click picks: a spot, or one of our side's units or buildings. With Shift, or L held,
//! an order waits for those the units have already (`CommandKind::Queue`), and buildings are placed one
//! after another until it is let go. N selects the next idle constructor.
//! M (mute) is handled by `audio`, V (to the last alert) by `alerts`. The letters are the usual
//! keys; the player can change them (`keys.rs`).

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use g2_sim::{Class, CommandKind, DefId, EntityId};

use crate::camera::RtsCamera;
use crate::keys::{Action, Pressed};
use crate::sim::{Sim, to_sim};

#[derive(Resource, Default)]
pub struct Selection(pub Vec<EntityId>);

#[derive(Resource, Default)]
pub struct Placement(pub Option<DefId>);

/// How the building in hand is turned.
#[derive(Resource, Default)]
pub struct Turning {
    /// Which way it faces: 0 until the player turns it (`CommandKind::Build`).
    pub facing: g2_sim::Angle,
    /// Where the left button went down, in the window and on the ground: the building stays there
    /// until it comes up.
    pub pinned: Option<(Vec2, Vec3)>,
    /// The building that is turned, so the next one in hand starts out unturned.
    of: Option<DefId>,
}

impl Turning {
    /// Facing `facing`, in a frame rendered without anyone turning it.
    pub fn held(facing: g2_sim::Angle) -> Turning {
        Turning { facing, ..default() }
    }

    /// Has it face `to` as seen from `from`, on the ground.
    fn face(&mut self, from: Vec3, to: Vec3) {
        let way = to_sim(to) - to_sim(from);
        if way != g2_sim::Vec2::ZERO {
            // Straight down the map is a way to face, too, not "unturned".
            self.facing = g2_sim::Angle(way.bearing().0.max(1));
        }
    }

    /// An eighth of a turn on, counterclockwise as seen from above.
    pub fn step(&mut self) {
        self.facing = g2_sim::Angle(self.facing.0.wrapping_add(EIGHTH) / EIGHTH * EIGHTH);
    }
}

/// An eighth of a full turn.
const EIGHTH: u16 = 8_192;

/// A power is armed, by slot, or one of the selected units' aimed abilities (`ABILITY` plus its
/// slot): the next left click uses the power on the ground there, or the ability on the enemy
/// or the spot there.
#[derive(Resource, Default)]
pub struct PowerAim(pub Option<u8>);

/// `PowerAim` for the selection's aimed ability in slot `n`: `ABILITY + n`.
pub const ABILITY: u8 = 0xf0;

/// `PowerAim` while the selected units wait to be told what to guard.
pub const GUARD: u8 = ABILITY - 1;
/// The same, against aircraft alone.
pub const GUARD_AIR: u8 = ABILITY - 2;
/// `PowerAim` while the next left click is where the selected units fight their way to.
pub const ATTACK_MOVE: u8 = ABILITY - 3;

/// How an order is meant (`give_orders`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Way {
    /// What the thing under the cursor asks for.
    Plain,
    /// Fighting on the way; what is nobody's is fired at.
    AttackMove,
    /// Fire at it, whatever it is: an own one, an empty house, a bridge, the bare ground.
    Force,
}

/// The key that arms each power slot, in the order of the side's powers.
pub const POWER_KEYS: [KeyCode; 9] = [
    KeyCode::F1,
    KeyCode::F2,
    KeyCode::F3,
    KeyCode::F4,
    KeyCode::F5,
    KeyCode::F6,
    KeyCode::F7,
    KeyCode::F8,
    KeyCode::F9,
];

/// The left button's drag start, whether the right button went down over the world, and the
/// last left click (where and when), for telling a double click.
#[derive(Resource, Default)]
struct Drag {
    left: Option<Vec2>,
    right: bool,
    /// Buildings are being placed in a line (`queueing`): letting go of the key ends that.
    line: bool,
    last_click: Option<(Vec2, f64)>,
}

/// OpenRA's `MultiTapDetection` for the mouse: a second click within 250 ms and 4 pixels of
/// the first is a double click.
const DOUBLE_CLICK: (f64, f32) = (0.25, 4.0);

/// The same for two taps of a finger, slower and less exact.
const DOUBLE_TAP: (f64, f32) = (0.4, 24.0);

/// How far (in logical pixels) the cursor may move between press and release for a left
/// press to still be a click rather than a drag.
const CLICK_SLOP: f32 = 6.0;

/// The rubber band of a left drag over the world, as Generals draws it
/// (`W3DInGameUI::drawSelectionRegion`): an open rectangle 2 pixels wide in translucent green
/// (`0x9933FF33`), from the press to the cursor.
#[derive(Component)]
struct DragBox;

pub struct InputPlugin;

/// The gameplay input systems, as one unit for ordering against other plugins.
#[derive(SystemSet, Clone, PartialEq, Eq, Hash, Debug)]
pub struct InputSet;

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Selection>()
            .init_resource::<Placement>()
            .init_resource::<Turning>()
            .init_resource::<PowerAim>()
            .init_resource::<Drag>()
            .add_plugins((crate::select::SelectPlugin, crate::feedback::FeedbackPlugin))
            .add_systems(
                Update,
                (
                    prune_selection,
                    select_gunship,
                    keyboard,
                    cycle_collectors,
                    cycle_idle_constructors,
                    mouse,
                    draw_overlays,
                    drag_box,
                )
                    .chain()
                    .in_set(InputSet)
                    .run_if(crate::menu::playing),
            );
    }
}

/// The plugin's mouse and keys without its gizmos, which need a renderer, for tests.
#[cfg(test)]
pub(crate) fn without_overlays(app: &mut App) {
    app.init_resource::<Selection>()
        .init_resource::<Placement>()
        .init_resource::<Turning>()
        .init_resource::<PowerAim>()
        .init_resource::<Drag>()
        .init_resource::<crate::feedback::Marks>()
        .add_systems(Update, (prune_selection, keyboard, mouse).chain().in_set(InputSet));
}

/// Tab: select the next own collector (in entity order, wrapping) and centre the camera on it.
fn cycle_collectors(keys: Pressed, sim: Res<Sim>, mut sel: ResMut<Selection>, mut cam: Query<&mut RtsCamera>) {
    if !keys.just(Action::Collector) {
        return;
    }
    let world = &sim.world;
    let collectors: Vec<EntityId> = world
        .entities()
        .filter(|e| e.owner == Some(sim.local) && world.rules.def(e.def).collector().is_some())
        .map(|e| e.id)
        .collect();
    let Some(next) = next_after(&collectors, sel.0.first().copied()) else { return };
    sel.0 = vec![next];
    if let (Ok(mut cam), Some(e)) = (cam.single_mut(), world.entity(next)) {
        let at = sim.foot(e);
        let y = cam.pivot.y;
        cam.jump(at.with_y(y));
    }
}

/// N: select the next own constructor with nothing to do and centre the camera on it.
fn cycle_idle_constructors(keys: Pressed, sim: Res<Sim>, mut sel: ResMut<Selection>, mut cam: Query<&mut RtsCamera>) {
    if !keys.just(Action::Builder) {
        return;
    }
    let world = &sim.world;
    let idle: Vec<EntityId> = world
        .entities()
        .filter(|e| e.owner == Some(sim.local) && e.order == g2_sim::Order::Idle && e.steps.is_empty())
        .filter(|e| e.inside.is_none())
        .filter(|e| world.rules.def(e.def).is_constructor())
        .map(|e| e.id)
        .collect();
    let Some(next) = next_after(&idle, sel.0.first().copied()) else { return };
    sel.0 = vec![next];
    if let (Ok(mut cam), Some(e)) = (cam.single_mut(), world.entity(next)) {
        let at = sim.foot(e);
        let y = cam.pivot.y;
        cam.jump(at.with_y(y));
    }
}

/// The entry after `current` in `list`, wrapping; the first entry if `current` isn't in it.
fn next_after(list: &[EntityId], current: Option<EntityId>) -> Option<EntityId> {
    let i = current.and_then(|c| list.iter().position(|&x| x == c)).map_or(0, |i| (i + 1) % list.len());
    list.get(i).copied()
}

/// Cursor ray → rendered ground, or the deck of a bridge where it meets that first.
pub(crate) fn cursor_ground(sim: &Sim, window: &Window, cam: (&Camera, &GlobalTransform)) -> Option<Vec3> {
    ground_at(sim, window.cursor_position()?, cam)
}

/// The rendered ground at `point` of the window.
fn ground_at(sim: &Sim, point: Vec2, cam: (&Camera, &GlobalTransform)) -> Option<Vec3> {
    let ray = cam.0.viewport_to_world(cam.1, point).ok()?;
    ray_ground(sim, ray.origin, *ray.direction)
}

/// First crossing of a ray with the rendered ground (flat at Y = 0 on the built-in map):
/// marched in 2-unit steps, then refined by bisection. One that comes in below a bridge's deck from
/// the side goes on to the ground.
fn ray_ground(sim: &Sim, origin: Vec3, dir: Vec3) -> Option<Vec3> {
    let below = std::cell::Cell::new(false);
    let above = |t: f32| {
        let p = origin + dir * t;
        p.y - if below.get() { sim.floor_y(p.x, p.z) } else { sim.ground_y(p.x, p.z) }
    };
    let step = 2.0;
    let (mut lo, mut t) = (0.0, step);
    while t < 4000.0 {
        if above(t) <= 0.0 {
            for _ in 0..12 {
                let mid = (lo + t) / 2.0;
                if above(mid) > 0.0 { lo = mid } else { t = mid }
            }
            let p = origin + dir * t;
            if !below.get() && sim.deck_y(p.x, p.z).is_some_and(|d| p.y < d - crate::sim::DECK) {
                below.set(true);
                continue;
            }
            let y = if below.get() { sim.floor_y(p.x, p.z) } else { sim.ground_y(p.x, p.z) };
            return Some(Vec3::new(p.x, y, p.z));
        }
        below.set(below.get() && sim.deck_y((origin + dir * t).x, (origin + dir * t).z).is_some());
        lo = t;
        t += step;
    }
    None
}

/// Drops what is gone or sold from the selection; a Sell pressed once is forgotten with its building.
fn prune_selection(mut sim: ResMut<Sim>, mut sel: ResMut<Selection>, mut riders: Local<Vec<(EntityId, EntityId)>>) {
    follow_riders(&sim.world, &mut sel.0, &mut riders);
    // A gunship is let go of when it leaves.
    let ours = |e: &g2_sim::Entity| {
        let called = sim.world.rules.def(e.def).is_support_jet() && sim.world.aims(e).is_none();
        e.owner == Some(sim.local) && e.selling.is_none() && !called
    };
    sel.0.retain(|&id| sim.world.entity(id).is_some_and(ours));
    if sim.selling.is_some() && sim.selling != sel.0.first().copied() {
        sim.selling = None;
    }
    if sim.fakes.is_some() && sim.fakes != sel.0.first().copied() {
        sim.fakes = None;
    }
}

/// Whoever gets on a cycle is selected as the cycle from then on, and the other way round once he gets off:
/// `riders` has who sat on which of the selected ones.
fn follow_riders(world: &g2_sim::World, sel: &mut Vec<EntityId>, riders: &mut Vec<(EntityId, EntityId)>) {
    let on = |id: EntityId| world.entity(id).filter(|e| world.riding(e)).and_then(|e| e.inside);
    let off = |bike: EntityId| {
        let left = world.entity(bike).is_some_and(|b| b.owner.is_none() && world.ridden(b));
        riders.iter().find(|r| left && r.0 == bike).map(|r| r.1)
    };
    let follow = |&id: &EntityId| on(id).or(off(id)).unwrap_or(id);
    if sel.iter().any(|id| follow(id) != *id) {
        let mut now: Vec<EntityId> = Vec::new();
        for id in sel.iter().map(follow) {
            if !now.contains(&id) {
                now.push(id);
            }
        }
        *sel = now;
    }
    let ridden = |&id: &EntityId| world.entity(id).is_some_and(|b| world.ridden(b));
    *riders = sel.iter().filter(|id| ridden(id)).filter_map(|&id| Some((id, world.rider_of(id)?))).collect();
}

/// The first selected entity whose def is a constructor, if any.
pub fn selected_constructor(sim: &Sim, sel: &Selection) -> Option<EntityId> {
    sel.0.iter().copied().find(|&id| sim.world.entity(id).is_some_and(|e| sim.world.rules.def(e.def).is_constructor()))
}

fn selected_building(sim: &Sim, sel: &Selection) -> Option<EntityId> {
    match sel.0.as_slice() {
        [id] => sim.world.entity(*id).filter(|e| sim.world.rules.def(e.def).is_building()).map(|e| e.id),
        _ => None,
    }
}

/// Whether orders given now wait for those before them: Shift, a key of its own (Firefox opens its
/// own menu on Shift and a right click, and no page can stop it), or the touch tray's Queue.
fn queueing(keys: &Pressed, touch: Option<&crate::touch::Touch>) -> bool {
    keys.shift() || keys.held(Action::Queue) || touch.is_some_and(|t| t.queue)
}

/// `kind`, to be carried out after the orders its units have already, if it can wait.
fn in_line(kind: CommandKind, queue: bool) -> CommandKind {
    if queue && kind.queues() { CommandKind::Queue(Box::new(kind)) } else { kind }
}

/// The selected units that can guard: the armed ones, with `air` those who can against aircraft alone.
pub(crate) fn guards(sim: &Sim, sel: &[EntityId], air: bool) -> Vec<EntityId> {
    let rules = sim.world.rules;
    let can = |id: &EntityId| {
        let def = sim.world.entity(*id).map(|e| rules.def(e.def));
        def.is_some_and(|d| d.is_unit() && d.fights() && !d.is_support_jet() && (!air || d.guards_air))
    };
    sel.iter().copied().filter(can).collect()
}

pub(crate) fn keyboard(
    keys: Pressed,
    touch: Option<Res<crate::touch::Touch>>,
    typed: Option<Res<ButtonInput<bevy::input::keyboard::Key>>>,
    mut sim: ResMut<Sim>,
    sel: Res<Selection>,
    mut placing: ResMut<Placement>,
    mut aim: ResMut<PowerAim>,
) {
    // Online the clock is shared: pausing or speeding up one machine would only stall the
    // other, so these keys do nothing there. + and - are taken by the character typed too, so
    // they work on layouts where they aren't the US keys' places (German: + beside Enter).
    let local_clock = sim.online.is_none();
    let char =
        |c: &str| typed.as_ref().is_some_and(|t| t.just_pressed(bevy::input::keyboard::Key::Character(c.into())));
    if local_clock && keys.just(Action::Pause) {
        sim.speed = if sim.speed == 0 { 1 } else { 0 };
    }
    if local_clock && (keys.keys.any_just_pressed([KeyCode::Equal, KeyCode::NumpadAdd]) || char("+")) {
        sim.speed = (sim.speed * 2).clamp(1, 8);
    }
    if local_clock && (keys.keys.any_just_pressed([KeyCode::Minus, KeyCode::NumpadSubtract]) || char("-")) {
        sim.speed = (sim.speed / 2).max(1);
    }
    if keys.keys.just_pressed(KeyCode::F10) {
        sim.order(CommandKind::Surrender);
    }
    for (slot, key) in POWER_KEYS.into_iter().enumerate() {
        if keys.keys.just_pressed(key) && sim.can_aim(slot as u8) {
            aim.0 = Some(slot as u8);
            placing.0 = None;
        }
    }
    // B: generals' points.
    if keys.just(Action::Points) && !sim.world.rules.sciences.is_empty() {
        sim.points_open = !sim.points_open;
    }
    let rules = sim.world.rules;
    // T: deployable units in the selection set up, or pack up if every one is already set up.
    if keys.just(Action::Deploy) {
        let deployable: Vec<EntityId> = sel
            .0
            .iter()
            .copied()
            .filter(|&id| sim.world.entity(id).is_some_and(|e| rules.def(e.def).deploy.is_some()))
            .collect();
        if !deployable.is_empty() {
            let all_set_up = deployable
                .iter()
                .all(|&id| sim.world.entity(id).unwrap().deploy == g2_sim::entity::DeployState::Deployed);
            sim.order(CommandKind::Deploy { units: deployable, deployed: !all_set_up });
        }
    }
    // R, F, C, G: the selected units with that ability slot ready use it, at once if it needs no
    // aim, else it is armed and the next left click aims it.
    for (slot, key) in crate::keys::ABILITIES.into_iter().enumerate() {
        if keys.just(key) {
            use_ability(&mut sim, &sel.0, &mut placing, &mut aim, slot as u8);
        }
    }
    // H: the selected units stop what they are doing; J: they hold their position.
    let (stop, hold) = (keys.just(Action::Stop), keys.just(Action::Hold));
    if stop || hold {
        let is_unit = |&id: &EntityId| sim.world.entity(id).is_some_and(|e| rules.def(e.def).is_unit());
        let units: Vec<EntityId> = sel.0.iter().copied().filter(is_unit).collect();
        if !units.is_empty() {
            let kind = if stop { CommandKind::Stop { units } } else { CommandKind::Hold { units } };
            sim.order(in_line(kind, queueing(&keys, touch.as_deref())));
        }
    }
    // Y: the selected units form up, or fall out if they are a formation.
    if keys.just(Action::Formation) {
        let units = in_ranks(&sim, &sel.0);
        if units.len() > 1 || units.iter().any(|&u| sim.world.entity(u).is_some_and(|e| e.formation.is_some())) {
            sim.order(CommandKind::Formation { units });
        }
    }
    // K: the next left click picks what they guard, or with P guard against aircraft; O: where they
    // fight their way to.
    for (key, air, way) in
        [(Action::Guard, false, GUARD), (Action::GuardAir, true, GUARD_AIR), (Action::AttackMove, false, ATTACK_MOVE)]
    {
        if keys.just(key) && !guards(&sim, &sel.0, air).is_empty() {
            aim.0 = Some(way);
            placing.0 = None;
        }
    }
    // I: they get away from each other.
    if keys.just(Action::Scatter) {
        let units: Vec<EntityId> = sel.0.iter().copied().filter(|&id| sim.world.scatters(id)).collect();
        if !units.is_empty() {
            sim.order(CommandKind::Scatter { units });
        }
    }
    // U: everyone gets out of the selected buildings and vehicles that hold units.
    if keys.just(Action::Unload) {
        everyone_out(&mut sim, &sel);
    }
    if selected_constructor(&sim, &sel).is_none()
        && let Some(producer) = selected_building(&sim, &sel)
        && keys.just(Action::CancelLast)
    {
        sim.order(CommandKind::CancelTrain { producer });
    }
}

/// What an ability's key and its button do.
fn use_ability(sim: &mut Sim, sel: &[EntityId], placing: &mut Placement, aim: &mut PowerAim, slot: u8) {
    let (now, aimed) = ability_ready(sim, sel, slot);
    if !now.is_empty() {
        sim.order(g2_sim::ability::in_place(now, slot));
    }
    if aimed {
        aim.0 = Some(ABILITY + slot);
        placing.0 = None;
    }
}

/// The selected own units whose ability `slot` is ready and used where they stand, and whether
/// any has one ready there that must be aimed.
fn ability_ready(sim: &Sim, sel: &[EntityId], slot: u8) -> (Vec<EntityId>, bool) {
    use g2_sim::defs::AbilityAim;
    let world = &sim.world;
    let ready = sel.iter().filter_map(|&id| {
        let e = world.entity(id).filter(|e| e.owner == Some(sim.local))?;
        let a = world.ability(e, slot)?;
        (world.ability_wait(e, slot) == Some(0) && world.fit_for(e, a.kind)).then_some((id, a.kind.aim()))
    });
    let (mut now, mut aimed) = (Vec::new(), false);
    for (id, kind) in ready {
        match kind {
            AbilityAim::Here => now.push(id),
            AbilityAim::Do(..) | AbilityAim::At(_) | AbilityAim::Down => aimed = true,
        }
    }
    (now, aimed)
}

/// Those of `units` who can capture a building now, and in which slot they have it.
fn captors(sim: &Sim, units: &[EntityId]) -> Option<(u8, Vec<EntityId>)> {
    able(sim, units, g2_sim::defs::Act::Capture)
}

/// Those of `units` who can get into `vehicle` and bring it their rank, and in which slot they have that.
fn pilots(sim: &Sim, units: &[EntityId], vehicle: EntityId) -> Option<(u8, Vec<EntityId>)> {
    let act = g2_sim::defs::Act::Crew;
    able(sim, units, act).filter(|_| sim.world.would_do(act, sim.local, vehicle))
}

fn able(sim: &Sim, units: &[EntityId], act: g2_sim::defs::Act) -> Option<(u8, Vec<EntityId>)> {
    use g2_sim::defs::AbilityAim;
    let known = &sim.world.player(sim.local).upgrades;
    let does = |a: &g2_sim::defs::Ability| {
        matches!(a.kind.aim(), AbilityAim::Do(_, what) if what == act) && a.needs.is_none_or(|n| known.contains(&n))
    };
    (0..g2_sim::defs::MAX_ABILITIES as u8).find_map(|slot| {
        let can = |id: &EntityId| {
            let a = sim.world.entity(*id).and_then(|e| sim.world.rules.def(e.def).abilities.get(slot as usize));
            a.is_some_and(does) && ability_ready(sim, &[*id], slot).1
        };
        let who: Vec<EntityId> = units.iter().copied().filter(can).collect();
        (!who.is_empty()).then_some((slot, who))
    })
}

/// The command an armed ability (`ABILITY` + `slot`) gives for a left click at `here`: at the
/// spot, or at who stands there and it can be done to; `None` with nobody there.
fn aimed_ability(sim: &Sim, sel: &[EntityId], slot: u8, here: Spot) -> Option<CommandKind> {
    use g2_sim::command::Aim;
    use g2_sim::defs::AbilityAim;
    let world = &sim.world;
    let kinds = sel.iter().filter_map(|&id| world.ability(world.entity(id)?, slot));
    let aim = match kinds.map(|a| a.kind.aim()).find(|k| *k != AbilityAim::Here)? {
        AbilityAim::At(_) => Aim::Point(here.ground),
        AbilityAim::Down => pick(sim, here, |e| world.drops_into(e)).map_or(Aim::Point(here.ground), Aim::Unit),
        AbilityAim::Do(_, act) if act.any_side() => {
            Aim::Unit(pick(sim, here, |e| !sel.contains(&e.id) && act.takes(world.rules.def(e.def)))?)
        }
        AbilityAim::Do(_, g2_sim::defs::Act::Capture) => {
            Aim::Unit(pick(sim, here, |e| sim.theirs(e) || world.up_for_grabs(e.id))?)
        }
        _ => Aim::Unit(pick(sim, here, |e| sim.theirs(e))?),
    };
    Some(CommandKind::Ability { units: sel.to_vec(), slot, aim })
}

/// A click on the HUD: a build-grid cell builds, trains or researches its slot (a right click
/// cancels one of it instead), a speed button sets the game speed, a ready power's tile arms it
/// as its key does, the minimap moves the camera there (left click only). Returns whether the
/// HUD took the click. MENU is the menu's (`menu::interact`).
#[allow(clippy::too_many_arguments)]
fn hud_click(
    point: Vec2,
    right: bool,
    sim: &mut Sim,
    sel: &Selection,
    placing: &mut Placement,
    aim: &mut PowerAim,
    hud: &HudQueries,
    cam: &mut RtsCamera,
) -> bool {
    use crate::hud::HudButton;
    let inside = |node: &ComputedNode, tf: &bevy::ui::UiGlobalTransform, vis: &InheritedVisibility| {
        vis.get() && node.contains_point(*tf, point / node.inverse_scale_factor())
    };
    // The points sheet lies over everything else.
    let pressed: Vec<HudButton> =
        hud.hud_buttons.iter().filter(|(_, n, tf, v)| inside(n, tf, v)).map(|(b, ..)| *b).collect();
    if !right && let Some(HudButton::Learn(science)) = pressed.iter().find(|b| matches!(b, HudButton::Learn(_))) {
        sim.order(CommandKind::BuyScience { science: *science });
        return true;
    }
    if !right && pressed.contains(&HudButton::Points) {
        sim.points_open = !sim.points_open;
        return true;
    }
    if let Some(cell) = hud.buttons.iter().find(|(_, n, tf, v)| inside(n, tf, v)).map(|(b, ..)| b.0) {
        if right {
            cancel_slot(sim, sel, cell);
        } else {
            press_slot(sim, sel, placing, aim, cell);
        }
        return true;
    }
    if let Some(&b) = hud.hud_buttons.iter().find(|(_, n, tf, v)| inside(n, tf, v)).map(|(b, ..)| b) {
        match b {
            HudButton::Speed(s) if !right && sim.online.is_none() => sim.speed = s,
            HudButton::Power(slot) if !right && sim.can_aim(slot) => {
                aim.0 = Some(slot);
                placing.0 = None;
            }
            _ => {}
        }
        return true;
    }
    if right {
        return crate::hud::over_hud(&hud.panels, point);
    }
    if let Some(at) = on_minimap(point, sim, hud) {
        if let Some(at) = at {
            cam.jump(at);
        }
        return true;
    }
    crate::hud::over_hud(&hud.panels, point)
}

/// Where on the ground the minimap shows `point`: `None` beside the minimap, `Some(None)` on its frame.
fn on_minimap(point: Vec2, sim: &Sim, hud: &HudQueries) -> Option<Option<Vec3>> {
    let (n, tf, v, node) = hud.minimap.iter().next()?;
    let scaled = point / n.inverse_scale_factor();
    if !v.get() || !n.contains_point(*tf, scaled) {
        return None;
    }
    let local = n.normalize_point(*tf, scaled)?;
    // `local` runs -0.5..0.5 over the node; the map fills a `side` square from its corner.
    let size = n.size() * n.inverse_scale_factor();
    let side = crate::hud::minimap_side(n, node);
    let at = (local + 0.5) * size / side;
    let map = &sim.world.map;
    let (x, z) = (at.x * map.width.to_f32(), at.y * map.height.to_f32());
    Some((at.x <= 1.0 && at.y <= 1.0).then(|| Vec3::new(x, sim.ground_y(x, z), z)))
}

/// The selected units go to `to`, a spot picked on the minimap, or fight their way there. What stands
/// there doesn't matter: it is too small to aim at (src: Zero Hour's `LeftHUDInput`).
fn go_there(
    sim: &mut Sim,
    sel: &Selection,
    to: g2_sim::Vec2,
    fight: bool,
    queue: bool,
    marks: &mut crate::feedback::Marks,
) {
    let def = |id: &EntityId| sim.world.entity(*id).map(|e| sim.world.rules.def(e.def));
    let units = sel.0.iter().copied().filter(|id| def(id).is_some_and(|d| d.is_unit()));
    let (fighters, others): (Vec<_>, Vec<_>) = units.partition(|id| fight && def(id).is_some_and(|d| d.fights()));
    let fight = (!fighters.is_empty()).then_some(CommandKind::AttackMove { units: fighters, target: to });
    let go = (!others.is_empty()).then_some(CommandKind::Move { units: others, target: to });
    for kind in [fight, go].into_iter().flatten() {
        marks.order(&kind, to);
        sim.order(in_line(kind, queue));
    }
}

/// Everyone gets out of the selected buildings and vehicles of ours that hold units.
fn everyone_out(sim: &mut Sim, sel: &Selection) {
    for &container in &sel.0 {
        let ours = sim.world.entity(container).is_some_and(|e| e.owner == Some(sim.local));
        if ours && !sim.world.occupants(container).is_empty() {
            sim.order(CommandKind::Evacuate { container });
        }
    }
}

/// What a build-grid slot does for the selection: a constructor's slot starts placing that
/// building, a building's trains that unit or researches that upgrade (nothing while it is
/// already researching it: the button only shows its progress), a foundation's cancels it.
/// Read from the same menu the grid shows.
fn press_slot(sim: &mut Sim, sel: &Selection, placing: &mut Placement, aim: &mut PowerAim, i: usize) {
    use crate::hud::Slot;
    let Some(&slot) = crate::hud::build_menu(sim, sel).get(i).and_then(Option::as_ref) else { return };
    // Its button says what is missing.
    if matches!(slot, Slot::Def(d) if crate::hud::locked(&sim.world, sim.local, d).is_some()) {
        return;
    }
    if slot == Slot::Unload {
        everyone_out(sim, sel);
        return;
    }
    if let (Slot::Out(man, _), Some(&container)) = (slot, sel.0.first()) {
        sim.order(CommandKind::LetOut { units: vec![man], container });
        return;
    }
    if let Slot::Ability(_, n) = slot {
        use_ability(sim, &sel.0, placing, aim, n);
        return;
    }
    if let Slot::Page(turned) = slot {
        sim.fakes = sel.0.first().copied().filter(|_| !turned);
        return;
    }
    if let (Slot::Out(man, _), Some(&container)) = (slot, sel.0.first()) {
        sim.order(CommandKind::LetOut { units: vec![man], container });
        return;
    }
    match (slot, selected_constructor(sim, sel), selected_building(sim, sel)) {
        (Slot::Def(def), Some(_), _) => placing.0 = Some(def),
        (Slot::Def(def), None, Some(producer)) => sim.order(CommandKind::Train { producer, def }),
        (Slot::Upgrade(upgrade), None, Some(producer))
            if !sim.world.entity(producer).is_some_and(|e| crate::hud::queued_here(e, upgrade)) =>
        {
            sim.order(CommandKind::Research { producer, upgrade })
        }
        (Slot::Cancel, _, Some(site)) => sim.order(CommandKind::CancelConstruction { site }),
        (Slot::Sell, _, Some(building)) if sim.selling == Some(building) => {
            sim.selling = None;
            sim.order(CommandKind::Sell { building });
        }
        (Slot::Sell, _, Some(building)) => sim.selling = Some(building),
        _ => {}
    }
}

/// A right click on a build-grid slot: the last queued item of its kind at the selected
/// building goes, for a full refund (Generals' and OpenRA's right-click cancel).
fn cancel_slot(sim: &mut Sim, sel: &Selection, i: usize) {
    let Some(item) = crate::hud::build_menu(sim, sel).get(i).copied().flatten().and_then(|s| s.product()) else {
        return;
    };
    let Some(producer) = selected_building(sim, sel) else { return };
    if sim.world.entity(producer).is_some_and(|e| e.queue.iter().any(|p| p.item == item)) {
        sim.order(CommandKind::CancelItem { producer, item });
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct HudQueries<'w, 's> {
    panels: crate::hud::Panels<'w, 's>,
    buttons: Query<
        'w,
        's,
        (
            &'static crate::hud::GridButton,
            &'static ComputedNode,
            &'static bevy::ui::UiGlobalTransform,
            &'static InheritedVisibility,
        ),
    >,
    minimap: Query<
        'w,
        's,
        (&'static ComputedNode, &'static bevy::ui::UiGlobalTransform, &'static InheritedVisibility, &'static Node),
        With<crate::hud::MinimapView>,
    >,
    hud_buttons: Query<
        'w,
        's,
        (
            &'static crate::hud::HudButton,
            &'static ComputedNode,
            &'static bevy::ui::UiGlobalTransform,
            &'static InheritedVisibility,
        ),
    >,
}

#[allow(clippy::too_many_arguments)]
fn mouse(
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Pressed,
    window: Query<&Window, With<PrimaryWindow>>,
    mut cam: Query<(&Camera, &GlobalTransform, &mut RtsCamera)>,
    mut sim: ResMut<Sim>,
    mut sel: ResMut<Selection>,
    (mut placing, mut turning): (ResMut<Placement>, ResMut<Turning>),
    mut aim: ResMut<PowerAim>,
    mut drag: ResMut<Drag>,
    hud: HudQueries,
    settings: Res<crate::settings::Settings>,
    pan: Res<crate::camera::PanDrag>,
    time: Res<Time>,
    mut marks: ResMut<crate::feedback::Marks>,
    mut touch: Option<ResMut<crate::touch::Touch>>,
) {
    let queue = queueing(&keys, touch.as_deref());
    if drag.line && (!queue || placing.0.is_none()) {
        (drag.line, placing.0) = (false, None);
    }
    if turning.of != placing.0 {
        *turning = Turning { of: placing.0, ..default() };
    }
    let (held, released) = (buttons.pressed(MouseButton::Left), buttons.just_released(MouseButton::Left));
    // Let go where nothing saw it, off the window's edge: it is back in hand.
    if turning.pinned.is_some() && !held && !released {
        turning.pinned = None;
    }
    let (Ok(window), Ok((camera, cam_tf, mut rts))) = (window.single(), cam.single_mut()) else { return };
    let Some(cursor) = window.cursor_position() else { return };
    // A press on the HUD is the HUD's: it never selects, orders or places in the world. A
    // drag that started in the world still ends normally over the HUD.
    let pressed = buttons.get_just_pressed().next().is_some();
    if pressed && crate::hud::over_hud(&hud.panels, cursor) {
        let left = buttons.just_pressed(MouseButton::Left);
        let right = !left && buttons.just_pressed(MouseButton::Right);
        // On the minimap the right button orders, the left one looks; what is armed is aimed there too.
        let spot = on_minimap(cursor, &sim, &hud).flatten().map(to_sim);
        match (aim.0, spot) {
            (Some(ATTACK_MOVE), Some(to)) if left => {
                go_there(&mut sim, &sel, to, true, queue, &mut marks);
                aim.0 = None;
            }
            (Some(slot), Some(at)) if left && slot < ATTACK_MOVE => {
                sim.order(CommandKind::Power { slot, at });
                aim.0 = None;
            }
            (Some(_), _) if right => aim.0 = None,
            (Some(_), _) => {}
            (None, Some(to)) if right && placing.0.is_none() && !sel.0.is_empty() => {
                go_there(&mut sim, &sel, to, false, queue, &mut marks);
            }
            _ if left || right => {
                hud_click(cursor, right, &mut sim, &sel, &mut placing, &mut aim, &hud, &mut rts);
            }
            _ => {}
        }
        return;
    }
    let cam = (camera, cam_tf);
    let Some(ground) = cursor_ground(&sim, window, cam) else { return };
    let here = to_sim(ground);
    let Ok(ray) = camera.viewport_to_world(cam_tf, cursor) else { return };
    let under = Spot { ground: here, y: ground.y, ray };
    // A right click is complete on release, unless the right button was dragging the camera.
    if buttons.just_pressed(MouseButton::Right) {
        drag.right = true;
    }
    let right_click = buttons.just_released(MouseButton::Right) && core::mem::take(&mut drag.right) && !pan.ended;
    // Fingers have one button: it orders as Classic's does.
    let touching = touch.as_ref().is_some_and(|t| t.active);
    let classic = touching || settings.scheme == crate::settings::Scheme::Classic;
    let way = if keys.keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]) {
        Way::Force
    } else if touch.as_ref().is_some_and(|t| t.attack) {
        Way::AttackMove
    } else {
        Way::Plain
    };

    if let Some(slot) = aim.0 {
        if buttons.just_pressed(MouseButton::Left) {
            if slot == ATTACK_MOVE {
                give_orders(&mut sim, &sel, under, Way::AttackMove, queue, &mut marks);
            } else if slot == GUARD || slot == GUARD_AIR {
                let units = guards(&sim, &sel.0, slot == GUARD_AIR);
                let ours =
                    |e: &g2_sim::Entity| e.owner.is_some_and(|o| o == sim.local || sim.world.allied(o, sim.local));
                let ward = pick(&sim, under, |e| ours(e) && !units.contains(&e.id));
                if !units.is_empty() {
                    let what = ward.map_or(g2_sim::command::Aim::Point(here), g2_sim::command::Aim::Unit);
                    let kind = match slot {
                        GUARD => CommandKind::Guard { units, what },
                        _ => CommandKind::GuardAir { units, what },
                    };
                    let kind = on_level(&sim, kind, under);
                    marks.order(&kind, here);
                    sim.order(in_line(kind, queue));
                }
            } else if slot >= ABILITY {
                if let Some(order) = aimed_ability(&sim, &sel.0, slot - ABILITY, under) {
                    sim.order(order);
                }
            } else {
                sim.order(CommandKind::Power { slot, at: here });
            }
            aim.0 = None;
        }
        if right_click {
            aim.0 = None;
        }
        return;
    }

    let me = sim.local;
    if let Some(def) = placing.0 {
        if buttons.just_pressed(MouseButton::Left) {
            turning.pinned = Some((cursor, ground));
        }
        if let Some((from, spot)) = turning.pinned {
            if from.distance(cursor) >= CLICK_SLOP {
                turning.face(spot, ground);
            }
        } else if let Some(to) = touch.as_ref().and_then(|t| t.toward).and_then(|p| ground_at(&sim, p, cam)) {
            turning.face(ground, to);
        }
        if released
            && let Some((_, spot)) = turning.pinned.take()
            && let Some(builder) = selected_constructor(&sim, &sel)
        {
            let pos = to_sim(spot);
            // A finger hides the spot it picks: one that can't be built on is tried again.
            let fits = sim.world.may_build(me, Some(builder), def, pos, turning.facing).is_ok();
            if touching && !fits {
                return;
            }
            sim.order(in_line(CommandKind::Build { builder, def, pos, facing: turning.facing }, queue));
            drag.line = queue;
            // One that can't stand there is refused, with the reason, and stays in hand.
            if !queue && fits {
                placing.0 = None;
            }
        }
        if right_click {
            placing.0 = None;
        }
        return;
    }

    if buttons.just_pressed(MouseButton::Left) {
        drag.left = window.cursor_position();
    }
    if buttons.just_released(MouseButton::Left)
        && let (Some(start), Some(end)) = (drag.left.take(), window.cursor_position())
    {
        let click = start.distance(end) < CLICK_SLOP;
        let now = time.elapsed_secs_f64();
        let apart = if touching { DOUBLE_TAP } else { DOUBLE_CLICK };
        let double = click && drag.last_click.is_some_and(|(at, t)| now - t < apart.0 && at.distance(end) < apart.1);
        drag.last_click = click.then_some((end, now));
        // Classic: a click that would order the selection orders it instead of selecting,
        // unless it is the second of a double click (OpenRA's `!multiClick`).
        let forced = way == Way::Force && !sel.0.is_empty();
        if classic && click && !double && (forced || overrides_selection(&sim, &sel, under)) {
            give_orders(&mut sim, &sel, under, way, queue, &mut marks);
            if let Some(t) = &mut touch {
                t.attack = false;
            }
            return;
        }
        // Support jets fly their pass on their own: they can't be selected, but for a gunship, which is aimed.
        let selectable = |e: &g2_sim::Entity| {
            let ours = e.owner == Some(me) && e.sent.is_none() && !e.bound && e.selling.is_none();
            ours && (!sim.world.rules.def(e.def).is_support_jet() || sim.world.aims(e).is_some())
        };
        // A double click on one of ours adds every one of its kind on screen (OpenRA's
        // `SelectActorsOnScreen` with its selection class).
        if double && let Some(def) = pick(&sim, under, selectable).and_then(|id| sim.world.entity(id)).map(|e| e.def) {
            for id in crate::select::on_screen(&sim, cam, |e| e.def == def) {
                if !sel.0.contains(&id) {
                    sel.0.push(id);
                }
            }
            return;
        }
        let additive = keys.shift();
        if !additive {
            sel.0.clear();
        }
        if click {
            if let Some(id) = pick(&sim, under, selectable) {
                sel.0.push(id);
            }
        } else {
            let (lo, hi) = (start.min(end), start.max(end));
            let mut boxed = Vec::new();
            for e in sim.world.entities().filter(|e| selectable(e) && sim.world.rules.def(e.def).is_unit()) {
                if let Ok(p) = cam.0.world_to_viewport(cam.1, crate::view::drawn_at(&sim, e))
                    && p.cmpge(lo).all()
                    && p.cmple(hi).all()
                {
                    boxed.push(e.id);
                }
            }
            let all = crate::select::Mods::of(&keys.keys).ctrl;
            for id in crate::select::fighters_first(&sim, boxed, all) {
                if !sel.0.contains(&id) {
                    sel.0.push(id);
                }
            }
        }
        sel.0.dedup();
        let first_unit = sel
            .0
            .iter()
            .copied()
            .find(|&id| sim.world.entity(id).is_some_and(|e| sim.world.rules.def(e.def).is_unit()));
        if let Some(unit) = first_unit {
            sim.bypass_change_detection().selected = Some(unit);
        }
    }

    if right_click {
        if classic {
            sel.0.clear();
        } else {
            give_orders(&mut sim, &sel, under, way, queue, &mut marks);
        }
    }
}

/// The selection's own finished buildings that train units: the ones a rally point applies to.
fn selected_producers(sim: &Sim, sel: &Selection) -> Vec<EntityId> {
    let rules = sim.world.rules;
    sel.0
        .iter()
        .copied()
        .filter(|&id| {
            sim.world
                .entity(id)
                .is_some_and(|e| e.owner == Some(sim.local) && e.is_complete() && !rules.def(e.def).produces.is_empty())
        })
        .collect()
}

/// Those of `ids` who can be in a formation: own units on the ground or on the water.
pub(crate) fn in_ranks(sim: &Sim, ids: &[EntityId]) -> Vec<EntityId> {
    let fits = |id: &EntityId| {
        sim.world.entity(*id).is_some_and(|e| {
            let d = sim.world.rules.def(e.def);
            e.owner == Some(sim.local) && d.is_unit() && !d.flies()
        })
    };
    ids.iter().copied().filter(fits).collect()
}

/// A gunship just called in is selected, as in Zero Hour: every order is its aim from then on.
fn select_gunship(sim: Res<Sim>, mut sel: ResMut<Selection>, mut known: Local<Option<EntityId>>) {
    let mine = |e: &&g2_sim::Entity| e.owner == Some(sim.local) && sim.world.aims(e).is_some();
    let now = sim.world.entities().filter(mine).map(|e| e.id).last();
    if now != *known {
        *known = now;
        if let Some(id) = now.filter(|_| sim.playback.is_none()) {
            sel.0 = vec![id];
        }
    }
}

/// The selected units' context order at `here`: attack an enemy, gather from a pile, help
/// build our foundation, capture a derrick nobody holds, get into a vehicle without a crew or a building
/// with room, else move.
/// Constructors repair a damaged bridge. With `Way::Force` they fire at what is there, be it ours or the
/// ground (Zero Hour's force-attack). Selected production buildings set their rally point at a click on
/// open ground, as OpenRA's rally targets terrain only. With `queue` the units do it after what
/// they are doing. Each order leaves its mark (`feedback`).
fn give_orders(
    sim: &mut Sim,
    sel: &Selection,
    at: impl Into<Spot>,
    way: Way,
    queue: bool,
    marks: &mut crate::feedback::Marks,
) {
    let attack_move = way != Way::Plain;
    let at = at.into();
    let here = at.ground;
    let me = sim.local;
    // A gunship is aimed wherever the click falls, as in Zero Hour.
    let ships: Vec<u8> = sel.0.iter().filter_map(|&id| sim.world.aims(sim.world.entity(id)?)).collect();
    for slot in ships {
        let on = pick(sim, at, |e| e.owner.is_some_and(|o| o != me) && !sim.world.aloft(e));
        let to = on.and_then(|t| sim.world.entity(t)).map_or(here, |t| t.pos);
        let kind = CommandKind::Power { slot, at: to };
        marks.order(&kind, to);
        sim.order(kind);
    }
    let units: Vec<EntityId> = sel
        .0
        .iter()
        .copied()
        .filter(|&id| {
            sim.world.entity(id).is_some_and(|e| {
                let d = sim.world.rules.def(e.def);
                d.is_unit() && !d.is_support_jet()
            })
        })
        .collect();
    let rules = sim.world.rules;
    // An enemy under the cursor wins over our own entities or a pile it stands next to.
    let enemy = pick(sim, at, |e| sim.theirs(e));
    let force = way == Way::Force;
    let target = enemy.or_else(|| pick(sim, at, |e| !sim.theirs(e) && !(force && sel.0.contains(&e.id))));
    if target.is_none() {
        for producer in selected_producers(sim, sel) {
            let kind = CommandKind::SetRally { producer, at: here };
            marks.order(&kind, here);
            sim.order(kind);
        }
    }
    // Turrets and bunkers fire at an enemy in their reach, and with Ctrl at what is nobody's.
    let unclaimed =
        |t: &EntityId| attack_move && sim.world.entity(*t).is_some_and(|t| sim.world.looks_unclaimed(me, t));
    if let Some(t) = enemy.or(target.filter(unclaimed)) {
        let guns: Vec<_> =
            sel.0.iter().copied().filter(|&id| !units.contains(&id) && sim.world.takes_on(id, t)).collect();
        if !guns.is_empty() {
            let kind = CommandKind::Attack { units: guns, target: t };
            marks.order(&kind, here);
            sim.order(kind);
        }
    }
    if units.is_empty() {
        return;
    }
    let deck = sim.world.bridge_at(here).filter(|_| !at.below(sim));
    let armed = |id: &EntityId| sim.world.entity(*id).is_some_and(|e| rules.def(e.def).fights());
    let armed_at = |id: &EntityId, t: EntityId| armed(id) || sim.world.takes_on(*id, t);
    let kinds = match target.and_then(|t| sim.world.entity(t)) {
        // Armed units attack; the rest of a mixed selection walks to the spot instead of
        // having the whole order rejected.
        Some(t) if sim.theirs(t) => {
            let (fighters, others): (Vec<_>, Vec<_>) = units.into_iter().partition(|u| armed_at(u, t.id));
            [
                (!fighters.is_empty()).then_some(CommandKind::Attack { units: fighters, target: t.id }),
                (!others.is_empty()).then_some(CommandKind::Move { units: others, target: here }),
            ]
        }
        Some(t) if force && t.owner.is_some() => {
            let units: Vec<_> = units.into_iter().filter(|&u| sim.world.takes_on(u, t.id)).collect();
            [(!units.is_empty()).then_some(CommandKind::ForceAttack { units, target: t.id }), None]
        }
        Some(t) if matches!(rules.def(t.def).class, Class::SupplyPile) && !force => {
            [Some(CommandKind::Gather { units, pile: t.id }), None]
        }
        Some(t) if t.owner == Some(me) && t.construction.is_some() && t.hole.is_none() => {
            [Some(CommandKind::Construct { units, site: t.id }), None]
        }
        // A pilot takes the wheel; the rest move there.
        Some(t) if !attack_move && let Some((slot, who)) = pilots(sim, &units, t.id) => {
            let others: Vec<_> = units.into_iter().filter(|u| !who.contains(u)).collect();
            [
                Some(CommandKind::Ability { units: who, slot, aim: g2_sim::command::Aim::Unit(t.id) }),
                (!others.is_empty()).then_some(CommandKind::Move { units: others, target: here }),
            ]
        }
        // Constructors mend a damaged building of our side's, damaged units have themselves mended
        // at one for their sort; the rest move there.
        Some(t) if units.iter().any(|&u| sim.world.repairs_at(u, t.id)) => {
            let (hands, others): (Vec<_>, Vec<_>) = units.into_iter().partition(|&u| sim.world.repairs_at(u, t.id));
            [
                Some(CommandKind::Repair { units: hands, target: t.id }),
                (!others.is_empty()).then_some(CommandKind::Move { units: others, target: here }),
            ]
        }
        // Who can capture a derrick nobody holds does, if it is in sight; the rest move there.
        Some(t)
            if !attack_move
                && sim.world.up_for_grabs(t.id)
                && sim.world.sees(me, t)
                && let Some((slot, who)) = captors(sim, &units) =>
        {
            let others: Vec<_> = units.into_iter().filter(|u| !who.contains(u)).collect();
            [
                Some(CommandKind::Ability { units: who, slot, aim: g2_sim::command::Aim::Unit(t.id) }),
                (!others.is_empty()).then_some(CommandKind::Move { units: others, target: here }),
            ]
        }
        Some(t) if attack_move && sim.world.looks_unclaimed(me, t) => {
            let (fighters, others): (Vec<_>, Vec<_>) = units.into_iter().partition(|u| sim.world.takes_on(*u, t.id));
            [
                (!fighters.is_empty()).then_some(CommandKind::Attack { units: fighters, target: t.id }),
                (!others.is_empty()).then_some(CommandKind::Move { units: others, target: here }),
            ]
        }
        // A vehicle without a crew is the first soldier's who gets in, whether or not it carries anyone.
        Some(t) if sim.world.crewless(t.id) => {
            let drives = |&u: &EntityId| {
                sim.world.admits(t.id, u) && sim.world.entity(u).is_some_and(|e| rules.def(e.def).can_garrison())
            };
            let (drivers, others): (Vec<_>, Vec<_>) = units.into_iter().partition(drives);
            [
                (!drivers.is_empty()).then_some(CommandKind::Garrison { units: drivers, container: t.id }),
                (!others.is_empty()).then_some(CommandKind::Move { units: others, target: here }),
            ]
        }
        // Infantry get into a building or vehicle with room for them; the rest move there.
        Some(t) if sim.world.garrison_room(me, t.id).is_some_and(|room| room > 0) => {
            let (infantry, others): (Vec<_>, Vec<_>) = units.into_iter().partition(|&id| sim.world.admits(t.id, id));
            [
                (!infantry.is_empty()).then_some(CommandKind::Garrison { units: infantry, container: t.id }),
                (!others.is_empty()).then_some(CommandKind::Move { units: others, target: here }),
            ]
        }
        None if let Some(bridge) = deck.filter(|_| attack_move) => {
            let (fighters, others): (Vec<_>, Vec<_>) = units.into_iter().partition(armed);
            [
                (!fighters.is_empty()).then_some(CommandKind::AttackBridge { units: fighters, bridge }),
                (!others.is_empty()).then_some(CommandKind::Move { units: others, target: here }),
            ]
        }
        None if let Some(bridge) = deck.filter(|&b| {
            sim.world.bridge(b).is_some_and(|b| b.hp < b.max)
                && units.iter().any(|&u| sim.world.entity(u).is_some_and(|e| rules.def(e.def).is_constructor()))
        }) =>
        {
            let (builders, others): (Vec<_>, Vec<_>) = units
                .into_iter()
                .partition(|&u| sim.world.entity(u).is_some_and(|e| rules.def(e.def).is_constructor()));
            [
                Some(CommandKind::RepairBridge { units: builders, bridge }),
                (!others.is_empty()).then_some(CommandKind::Move { units: others, target: here }),
            ]
        }
        // Whoever can't stays where they are.
        _ if force => {
            let units: Vec<_> = units.into_iter().filter(|&u| sim.world.shells_ground(u)).collect();
            [(!units.is_empty()).then_some(CommandKind::AttackGround { units, at: here }), None]
        }
        _ if attack_move => {
            let (fighters, others): (Vec<_>, Vec<_>) = units.into_iter().partition(armed);
            [
                (!fighters.is_empty()).then_some(CommandKind::AttackMove { units: fighters, target: here }),
                (!others.is_empty()).then_some(CommandKind::Move { units: others, target: here }),
            ]
        }
        _ => [Some(CommandKind::Move { units, target: here }), None],
    };
    for kind in kinds.into_iter().flatten() {
        let kind = on_level(sim, kind, at);
        marks.order(&kind, here);
        sim.order(in_line(kind, queue));
    }
}

/// Classic's left click orders rather than selects (OpenRA's `InputOverridesSelection`): with
/// units selected, anywhere but on one of our side's entities, or on our own foundation or a
/// building the selection repairs (at) or its infantry has room in, which the order uses; with production
/// buildings selected, on open ground, where it sets their rally point; with turrets or bunkers, on an enemy in
/// their reach.
fn overrides_selection(sim: &Sim, sel: &Selection, at: impl Into<Spot>) -> bool {
    let here = at.into();
    let me = sim.local;
    let rules = sim.world.rules;
    let has_units = sel.0.iter().any(|&id| sim.world.entity(id).is_some_and(|e| rules.def(e.def).is_unit()));
    if !has_units {
        let enemy = pick(sim, here, |e| sim.theirs(e));
        let fires = enemy.is_some_and(|t| sel.0.iter().any(|&id| sim.world.takes_on(id, t)));
        return fires || !selected_producers(sim, sel).is_empty() && pick(sim, here, |_| true).is_none();
    }
    let ours = |e: &g2_sim::Entity| e.owner.is_some_and(|o| sim.world.allied(me, o));
    let Some(own) = pick(sim, here, ours).and_then(|id| sim.world.entity(id)) else {
        return true;
    };
    let infantry = sel.0.iter().any(|&id| sim.world.admits(own.id, id));
    let mends = sel.0.iter().any(|&id| sim.world.repairs_at(id, own.id));
    own.owner == Some(me) && own.construction.is_some() && own.hole.is_none()
        || pilots(sim, &sel.0, own.id).is_some()
        || mends
        || (infantry && sim.world.garrison_room(me, own.id).is_some_and(|room| room > 0))
}

/// What the cursor points at: the ground there, and the line of sight to it, which meets what flies first.
#[derive(Clone, Copy)]
struct Spot {
    ground: g2_sim::Vec2,
    /// How high that is: on a bridge's deck or under it.
    y: f32,
    ray: Ray3d,
}

impl Spot {
    /// Whether it lies under the deck of a bridge.
    fn below(&self, sim: &Sim) -> bool {
        let at = crate::sim::to_world(self.ground);
        sim.deck_y(at.x, at.z).is_some_and(|d| self.y < d - crate::sim::DECK)
    }
}

/// `kind`, which goes to `at`, to the ground under a bridge if that is where it is.
fn on_level(sim: &Sim, kind: CommandKind, at: Spot) -> CommandKind {
    if kind.goes() && at.below(sim) { CommandKind::Under(Box::new(kind)) } else { kind }
}

/// A spot on the ground or on a bridge, looked at from straight above.
impl From<g2_sim::Vec2> for Spot {
    fn from(ground: g2_sim::Vec2) -> Spot {
        Spot { ground, y: f32::MAX, ray: Ray3d::new(crate::sim::to_world(ground).with_y(1_000.0), Dir3::NEG_Y) }
    }
}

/// Topmost shown entity under the cursor: whoever flies there, as it is drawn, up in the air; else the one whose
/// footprint contains the spot on the ground. Of several the smallest, so a unit standing next to a building
/// is still clickable. Enemies hidden by the fog can't be picked, nor those in disguise, which a click would
/// give away.
///
/// One of a mob stands for all of it where they are the local player's: they go where it is sent.
fn pick(sim: &Sim, at: Spot, filter: impl Fn(&g2_sim::Entity) -> bool) -> Option<EntityId> {
    let def = |e: &g2_sim::Entity| sim.world.rules.def(e.def);
    let (spot, below) = (crate::sim::to_world(at.ground), at.below(sim));
    let on_deck = !below && sim.deck_y(spot.x, spot.z).is_some();
    // Who is on a bridge isn't at the spot below it beside them, nor the other way round.
    let level = |e: &g2_sim::Entity| {
        let foot = sim.foot(e);
        let deck = sim.deck_y(foot.x, foot.z).is_some_and(|d| foot.y > d - crate::sim::DECK);
        deck == on_deck || at.y == f32::MAX || (foot.y - at.y).abs() < 2.0 * crate::sim::DECK
    };
    sim.world
        .entities()
        .filter(|e| sim.shows(e) && !sim.fooled_by(e) && e.inside.is_none() && filter(e))
        .filter(|e| {
            let near = def(e).radius.to_f32() + 1.0;
            if def(e).flies() {
                let to = crate::view::drawn_at(sim, e) - at.ray.origin;
                let along = to.dot(*at.ray.direction);
                return along > 0.0 && (to - *at.ray.direction * along).length() <= near;
            }
            let off = crate::sim::to_world(at.ground) - crate::sim::to_world(e.pos);
            level(e) && off.length() <= near || crate::view::house(sim, e).is_some_and(|h| h.covers(off, 0.5))
        })
        .min_by_key(|e| (!def(e).flies(), def(e).radius))
        .map(|e| sim.world.mob_of(e).filter(|_| e.owner == Some(sim.local)).unwrap_or(e.id))
}

/// Where an order takes its unit, and what kind of mark that is; `None` for one that has no place
/// or whose target is gone or out of sight.
fn goal(sim: &Sim, order: g2_sim::Order) -> Option<(Vec3, crate::feedback::Kind)> {
    use crate::feedback::Kind;
    use g2_sim::Order;
    let of = |id: EntityId| sim.world.entity(id).filter(|e| sim.shows(e)).map(|e| sim.foot(e));
    let spot = |at, under| sim.spot(at, under);
    let bridge = |b: u16| {
        sim.world.map.bridges.get(b as usize).map(|b| {
            let half = |x: g2_sim::Fx, y| (x + y) / g2_sim::Fx::from_int(2);
            sim.to_world(g2_sim::Vec2::new(half(b.a.x, b.b.x), half(b.a.y, b.b.y)))
        })
    };
    Some(match order {
        Order::Move { target, under, .. } => (spot(target, under), Kind::Move),
        Order::AttackMove { dest, under, .. } => (spot(dest, under), Kind::AttackMove),
        Order::Attack { target } => (of(target)?, Kind::Attack),
        Order::AttackBridge { bridge: b } => (bridge(b)?, Kind::Attack),
        Order::AttackGround { at, under } => (spot(at, under), Kind::Attack),
        Order::Guard { ward, at, under, .. } => (ward.map_or(Some(spot(at, under)), of)?, Kind::Guard),
        Order::Gather { pile, .. } => (of(pile)?, Kind::Use),
        Order::Construct { site } => (of(site)?, Kind::Use),
        Order::Garrison { container } => (of(container)?, Kind::Use),
        Order::Repair { target } => (of(target)?, Kind::Use),
        Order::RepairBridge { bridge: b } => (bridge(b)?, Kind::Use),
        _ => return None,
    })
}

fn draw_overlays(mut gizmos: Gizmos, sim: Res<Sim>, sel: Res<Selection>) {
    let flat = |p: Vec3| Isometry3d::new(p + Vec3::Y * 0.4, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2));
    for &id in &sel.0 {
        let Some(e) = sim.world.entity(id) else { continue };
        let def = sim.world.rules.def(e.def);
        let at = crate::view::drawn_at(&sim, e);
        let ring = crate::view::house(&sim, e).map_or(def.radius.to_f32(), |h| h.half().max_element());
        let green = Color::srgb(0.3, 1.0, 0.4);
        if def.people.is_some() {
            for one in sim.world.people_of(id) {
                gizmos.circle(
                    flat(crate::view::drawn_at(&sim, one)),
                    sim.world.rules.def(one.def).radius.to_f32(),
                    green,
                );
            }
        } else {
            gizmos.circle(flat(at), ring + 1.0, green);
        }
        // What is still in line for it: a line through each place, in its order's colour.
        if e.owner == Some(sim.local) && (!e.steps.is_empty() || matches!(e.order, g2_sim::Order::Guard { .. })) {
            let mut from = at + Vec3::Y * 0.5;
            for &step in std::iter::once(&e.order).chain(&e.steps) {
                let Some((at, kind)) = goal(&sim, step) else { continue };
                let (to, c) = (at + Vec3::Y * 0.5, crate::feedback::color(kind));
                gizmos.line(from, to, c.with_alpha(0.5));
                gizmos.circle(flat(at), 0.8, c);
                from = to;
            }
        }
        // A selected building's rally point: a line out to a flag on a pole, as OpenRA's
        // `RallyPointIndicator` draws its path and flag, in the rally mark's colour.
        if let Some(rally) = e.rally.filter(|_| e.owner == Some(sim.local)) {
            let c = crate::feedback::color(crate::feedback::Kind::Rally);
            let (from, to) = (sim.to_world(e.pos) + Vec3::Y * 0.5, sim.to_world(rally) + Vec3::Y * 0.5);
            gizmos.line(from, to, c.with_alpha(0.6));
            let top = to + Vec3::Y * 6.0;
            gizmos.line(to, top, c);
            gizmos.linestrip([top, top + Vec3::new(2.5, -1.0, 0.0), top + Vec3::new(0.0, -2.0, 0.0)], c);
            gizmos.circle(flat(sim.to_world(rally)), 1.5, c);
        }
    }
}

/// Shows `DragBox` over a left drag that has gone past `CLICK_SLOP`, and hides it otherwise
/// (the HUD's own presses never start one: `mouse` returns before recording them). It hides by
/// `Display`: its `Visibility` is `menu::hide_hud`'s, as for every top-level match node.
fn drag_box(
    mut commands: Commands,
    drag: Res<Drag>,
    buttons: Res<ButtonInput<MouseButton>>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut boxes: Query<&mut Node, With<DragBox>>,
) {
    let Ok(mut node) = boxes.single_mut() else {
        commands.spawn((
            crate::menu::MatchEntity,
            DragBox,
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                border: UiRect::all(px(2)),
                ..default()
            },
            BorderColor::all(Color::srgba_u8(0x33, 0xff, 0x33, 0x99)),
        ));
        return;
    };
    let cursor = window.single().ok().and_then(Window::cursor_position);
    let band = drag
        .left
        .zip(cursor)
        .filter(|(start, end)| buttons.pressed(MouseButton::Left) && start.distance(*end) >= CLICK_SLOP);
    let Some((start, end)) = band else {
        if node.display != Display::None {
            node.display = Display::None;
        }
        return;
    };
    let (lo, hi) = (start.min(end), start.max(end));
    node.display = Display::Flex;
    node.left = px(lo.x);
    node.top = px(lo.y);
    node.width = px(hi.x - lo.x);
    node.height = px(hi.y - lo.y);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_cycles_in_order_and_wraps() {
        let ids: Vec<EntityId> = (0..3).map(|i| EntityId { index: i, generation: 0 }).collect();
        assert_eq!(next_after(&ids, None), Some(ids[0]), "nothing selected: first");
        assert_eq!(next_after(&ids, Some(ids[0])), Some(ids[1]));
        assert_eq!(next_after(&ids, Some(ids[2])), Some(ids[0]), "wraps");
        let gone = EntityId { index: 9, generation: 0 };
        assert_eq!(next_after(&ids, Some(gone)), Some(ids[0]), "selection isn't a collector: first");
        assert_eq!(next_after(&[], Some(ids[0])), None);
    }

    /// Who gets on a cycle is selected as it, and is himself again once he gets off.
    #[test]
    fn the_selection_follows_a_rider() {
        use g2_sim::mission::{Campaign, Difficulty, Force, Goal, Mission, MissionId, Objective, Side};
        use g2_sim::{Faction, PlayerId, Rules, World};
        let (rules, me) = (g2_rules::rules(), PlayerId(0));
        let id = |n: &str| rules.find(n).unwrap();
        let forces = [
            Force::new(0, id("GLA Command Center"), 60, 60),
            Force::new(1, id("EU Command Center"), 340, 340),
            Force::new(0, id("GLA Combat Cycle"), 200, 200),
            Force::new(0, id("GLA Agent"), 206, 200),
        ];
        let side = |faction| Side { faction, credits: 0, ai: None, general: None, builds: None };
        let mission = Mission {
            campaign: Campaign::HalfPastZero,
            key: "test",
            name: "Test",
            map: "Crater Ridge",
            briefing: "",
            sides: Box::leak(Box::new([side(Faction::Gla), side(Faction::Eu)])),
            forces: Box::leak(Box::new(forces)),
            objectives: Box::leak(Box::new([Objective { text: "", goal: Goal::Survive { ticks: 1_000_000 } }])),
            triggers: &[],
        };
        let rules: &'static Rules = Box::leak(Box::new(Rules { missions: Box::leak(Box::new([mission])), ..*rules }));
        let setup = rules.missions[0].setup(g2_rules::crater_ridge(), 1, None);
        let mut world = World::with_mission(&setup, rules, MissionId(0), Difficulty::Normal);
        world.step();
        let bike = world.entities().find(|e| world.ridden(e)).unwrap().id;
        let agent = world.entities().find(|e| e.def == id("GLA Agent")).unwrap().id;
        let (mut sel, mut riders) = (vec![bike, agent], Vec::new());
        follow_riders(&world, &mut sel, &mut riders);
        assert_eq!(sel, [bike, agent]);
        world.submit(me, CommandKind::Garrison { units: vec![agent], container: bike });
        let mut go = |w: &mut g2_sim::World, sel: &mut Vec<EntityId>, until: &[EntityId]| {
            for _ in 0..300 {
                w.step();
                follow_riders(w, sel, &mut riders);
                if sel == until {
                    return;
                }
            }
            panic!("{sel:?}, not {until:?}");
        };
        go(&mut world, &mut sel, &[bike]);
        world.submit(me, CommandKind::Evacuate { container: bike });
        go(&mut world, &mut sel, &[agent]);
    }

    /// A camera ray aimed at a point lands on that point, on the high and low ground of an
    /// imported map, not on the Y = 0 plane below or above it.
    #[test]
    fn cursor_ray_lands_on_imported_terrain() {
        let name = "zh:Defcon6";
        let file = g2_maps::load_file_named(&g2_maps::vendored_root(), name).unwrap();
        let map = file.to_map_def(name);
        let sim = Sim::new(map, Some(file), 1, Sim::players([g2_sim::Faction::Eu, g2_sim::Faction::Gla], true));
        let (w, h) = (sim.world.map.width.to_f32(), sim.world.map.height.to_f32());
        let mut relief = (f32::MAX, f32::MIN);
        for j in 1..20 {
            for i in 1..20 {
                let (x, z) = (w * i as f32 / 20.0, h * j as f32 / 20.0);
                let target = Vec3::new(x, sim.ground_y(x, z), z);
                relief = (relief.0.min(target.y), relief.1.max(target.y));
                // From where the in-game camera would sit: up and back along +Z, looking down.
                let origin = target + Vec3::new(0.0, 90.0, 55.0);
                let hit = ray_ground(&sim, origin, (target - origin).normalize()).unwrap();
                assert!(hit.distance(target) < 0.5, "aimed at {target}, hit {hit}");
            }
        }
        assert!(relief.1 - relief.0 > 10.0, "Defcon6 should have relief, got {relief:?}");
    }

    /// On the map of "Meals on Wheels" a click on a bridge's deck means the deck, and one that passes below it
    /// from the side the ground there.
    #[test]
    fn a_click_tells_a_deck_from_the_ground_under_it() {
        let name = "zh:MD_USA02";
        let file = g2_maps::load_file_named(&g2_maps::vendored_root(), name).unwrap();
        let mut map = file.to_map_def(name);
        // A mission's map has no starts for two.
        map.spawns = vec![g2_sim::Vec2::from_int(20, 20), g2_sim::Vec2::from_int(60, 20)];
        let mut tried = 0;
        for b in map.bridges.clone() {
            let half = b.width.to_f32() / 2.0;
            let (from, to) = (crate::sim::to_world(b.a), crate::sim::to_world(b.b));
            let (mid, along) = ((from + to) / 2.0, (to - from).normalize());
            let side = Vec3::new(along.z, 0.0, -along.x);
            let players = Sim::players([g2_sim::Faction::Eu, g2_sim::Faction::Gla], false);
            let sim = Sim::new(map.clone(), Some(file.clone()), 1, players);
            let low = mid + side * (half - 1.5);
            let (deck, ground) = (sim.deck_y(low.x, low.z).unwrap(), sim.floor_y(low.x, low.z));
            let wet = sim.water_y(low.x, low.z).is_some();
            if deck - ground < 3.0 || wet {
                continue;
            }
            tried += 1;
            for (at, y, under) in [(mid, deck, false), (low, ground, true)] {
                let target = at.with_y(y);
                let from = target + side * 55.0 + Vec3::Y * 50.0;
                let ray = Ray3d::new(from, Dir3::new(target - from).unwrap());
                let hit = ray_ground(&sim, ray.origin, *ray.direction).unwrap();
                assert!(hit.distance(target) < 1.0, "aimed at {target}, hit {hit}");
                let spot = Spot { ground: to_sim(hit), y: hit.y, ray };
                assert_eq!(spot.below(&sim), under);
                let kind = on_level(&sim, CommandKind::Move { units: Vec::new(), target: spot.ground }, spot);
                assert_eq!(matches!(kind, CommandKind::Under(_)), under);
            }
        }
        assert!(tried > 0, "no bridge with a way under it");
    }

    /// An F key arms its power only once it is ready, and only for a player who has it: the EU's
    /// Spy Drone, first of its powers, comes with its general's point.
    #[test]
    fn power_keys_arm_only_ready_powers() {
        use bevy::ecs::system::RunSystemOnce;
        let armed = |bought: bool, after: u32| {
            let players = Sim::players([g2_sim::Faction::Eu, g2_sim::Faction::Gla], false);
            let mut sim = Sim::new(g2_rules::crater_ridge(), None, 1, players);
            let rules = sim.world.rules;
            if bought {
                let k = rules.sciences.iter().position(|s| s.name == "Spy Drone").unwrap();
                sim.world.submit(sim.local, CommandKind::BuyScience { science: g2_sim::defs::ScienceId(k as u16) });
            }
            for _ in 0..after {
                sim.world.step();
            }
            assert_eq!(rules.support_powers(g2_sim::Faction::Eu, None)[0].name, "Spy Drone");
            let mut world = World::new();
            let mut keys = ButtonInput::<KeyCode>::default();
            keys.press(KeyCode::F1);
            world.insert_resource(keys);
            world.insert_resource(sim);
            world.init_resource::<Selection>();
            world.init_resource::<Placement>();
            world.init_resource::<Turning>();
            world.init_resource::<PowerAim>();
            world.run_system_once(keyboard).unwrap();
            world.resource::<PowerAim>().0
        };
        let drone = g2_rules::rules().support_powers(g2_sim::Faction::Eu, None)[0].first_ticks;
        assert_eq!(armed(true, drone + 30), Some(0), "ready");
        assert_eq!(armed(true, drone.saturating_sub(30).max(1)), None, "still charging");
        assert_eq!(armed(false, drone + 30), None, "not bought");
    }

    /// A click on the HUD is the HUD's: on a build-grid button a left click trains that slot's
    /// unit and a right click cancels one of it queued (none queued: nothing), on a speed
    /// button it sets the game speed, on bare panel art it issues nothing, on the minimap it
    /// moves the camera there, and the same click off the HUD reaches the world (a click on
    /// open ground drops the selection). The nodes are laid out at scale 2 (sizes and centres
    /// in physical pixels), the cursor in logical pixels, as on a HiDPI window.
    #[test]
    fn hud_clicks_never_reach_the_world() {
        use bevy::ecs::system::RunSystemOnce;
        use bevy::ui::UiGlobalTransform;
        let click_with = |at: Vec2, button: MouseButton, queued: bool| -> (u32, usize, Vec3, usize, u32) {
            let mut sim = Sim::new(
                g2_rules::crater_ridge(),
                None,
                1,
                Sim::players([g2_sim::Faction::Eu, g2_sim::Faction::Gla], false),
            );
            let rules = sim.world.rules;
            let factory = sim
                .world
                .entities()
                .find(|e| e.owner == Some(sim.local) && !rules.def(e.def).produces.is_empty() && e.is_complete())
                .map(|e| e.id)
                .expect("a finished producer at the start");
            let pivot = sim.to_world(sim.world.entity(factory).unwrap().pos);
            sim.world.step();
            let first = crate::hud::build_menu(&sim, &Selection(vec![factory]))[0].expect("a first cell");
            if queued {
                let crate::hud::Slot::Def(def) = first else { panic!("a unit first: {first:?}") };
                sim.world.submit(sim.local, CommandKind::Train { producer: factory, def });
                for _ in 0..=g2_sim::world::INPUT_DELAY {
                    sim.world.step();
                }
                assert_eq!(sim.world.entity(factory).unwrap().queue.len(), 1, "one queued");
            }
            let mut world = World::new();
            let mut window = Window::default();
            window.resolution.set(1280.0, 720.0);
            window.set_cursor_position(Some(at));
            world.spawn((window, PrimaryWindow));
            let cam = RtsCamera::new(pivot, crate::camera::DEFAULT_DISTANCE);
            let mut camera = Camera::default();
            camera.computed.target_info =
                Some(bevy::camera::RenderTargetInfo { physical_size: UVec2::new(1280, 720), scale_factor: 1.0 });
            let mut projection = PerspectiveProjection::default();
            bevy::camera::CameraProjection::update(&mut projection, 1280.0, 720.0);
            camera.computed.clip_from_view = bevy::camera::CameraProjection::get_clip_from_view(&projection);
            world.spawn((camera, GlobalTransform::from(cam.transform()), cam));
            // At scale 2, in logical pixels: a panel 0..400 x 500..720 holding a grid button at
            // 10..60 x 510..560, an x4 speed button at 85..115 x 520..550 and a 200 x 200
            // minimap at 180..380 x 510..710.
            let node = |size: Vec2, centre: Vec2| {
                (
                    ComputedNode { size: size * 2.0, inverse_scale_factor: 0.5, ..ComputedNode::DEFAULT },
                    UiGlobalTransform::from_translation(centre * 2.0),
                    InheritedVisibility::VISIBLE,
                )
            };
            world.spawn((crate::hud::HudPanel, node(Vec2::new(400.0, 220.0), Vec2::new(200.0, 610.0))));
            world.spawn((crate::hud::GridButton(0), node(Vec2::new(50.0, 50.0), Vec2::new(35.0, 535.0))));
            world.spawn((crate::hud::HudButton::Speed(4), node(Vec2::new(30.0, 30.0), Vec2::new(100.0, 535.0))));
            world.spawn((
                crate::hud::MinimapView,
                Node { width: px(200), height: px(200), ..default() },
                node(Vec2::new(200.0, 200.0), Vec2::new(280.0, 610.0)),
            ));
            let mut buttons = ButtonInput::<MouseButton>::default();
            buttons.press(button);
            world.insert_resource(buttons);
            world.init_resource::<ButtonInput<KeyCode>>();
            world.insert_resource(sim);
            world.insert_resource(Selection(vec![factory]));
            world.init_resource::<Placement>();
            world.init_resource::<Turning>();
            world.init_resource::<PowerAim>();
            world.init_resource::<Drag>();
            world.init_resource::<crate::settings::Settings>();
            world.init_resource::<crate::camera::PanDrag>();
            world.init_resource::<Time>();
            world.init_resource::<crate::feedback::Marks>();
            world.run_system_once(mouse).unwrap();
            // A world click completes on release: release on the same spot.
            world.resource_mut::<ButtonInput<MouseButton>>().clear();
            world.resource_mut::<ButtonInput<MouseButton>>().release(button);
            world.run_system_once(mouse).unwrap();
            let pivot = world.query::<&RtsCamera>().single(&world).unwrap().pivot;
            let (orders, selected) = (world.resource::<Sim>().unheard_orders, world.resource::<Selection>().0.len());
            // What the orders did once they are due: the factory's queue.
            let mut sim = world.remove_resource::<Sim>().unwrap();
            for _ in 0..=g2_sim::world::INPUT_DELAY {
                sim.world.step();
            }
            (orders, selected, pivot, sim.world.entity(factory).unwrap().queue.len(), sim.speed)
        };
        let click = |at: Vec2| {
            let (orders, selected, pivot, ..) = click_with(at, MouseButton::Left, false);
            (orders, selected, pivot)
        };
        let (orders, selected, home) = click(Vec2::new(35.0, 535.0));
        assert_eq!((orders, selected), (1, 1), "grid button: one Train order, selection kept");
        let (orders, selected, _, queue, _) = click_with(Vec2::new(35.0, 535.0), MouseButton::Right, true);
        assert_eq!((orders, selected), (1, 1), "right click on a queued slot: one order, selection kept");
        assert_eq!(queue, 0, "and it cancels the one queued");
        let (orders, ..) = click_with(Vec2::new(35.0, 535.0), MouseButton::Right, false);
        assert_eq!(orders, 0, "right click with none queued: nothing");
        let (orders, selected, _, _, speed) = click_with(Vec2::new(100.0, 535.0), MouseButton::Left, false);
        assert_eq!((orders, selected, speed), (0, 1, 4), "speed button: x4, no order, selection kept");
        let (orders, selected, pivot) = click(Vec2::new(130.0, 650.0));
        assert_eq!((orders, selected), (0, 1), "bare panel: no order, selection kept");
        assert_eq!(pivot, home, "bare panel: camera stays");
        // The minimap's centre is the map's centre.
        let (orders, selected, pivot) = click(Vec2::new(280.0, 610.0));
        assert_eq!((orders, selected), (0, 1), "minimap: no order, selection kept");
        let map = g2_rules::crater_ridge();
        let centre = Vec2::new(map.width.to_f32(), map.height.to_f32()) / 2.0;
        assert!(
            Vec2::new(pivot.x, pivot.z).distance(centre) < 1.0,
            "minimap centre moves the camera to {centre}, got {pivot}"
        );
        assert_eq!(click(Vec2::new(640.0, 200.0)).1, 0, "open ground: the world takes the click");
    }

    /// `mouse` through a real camera and window over the local base, in an app so time runs.
    struct Clicks {
        app: App,
    }

    impl Clicks {
        fn new(sim: Sim, sel: Vec<EntityId>, at: Vec3) -> Clicks {
            use bevy::time::TimeUpdateStrategy;
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(16)))
                .init_resource::<ButtonInput<MouseButton>>()
                .init_resource::<ButtonInput<KeyCode>>()
                .insert_resource(sim)
                .insert_resource(Selection(sel))
                .init_resource::<Placement>()
                .init_resource::<Turning>()
                .init_resource::<PowerAim>()
                .init_resource::<Drag>()
                .init_resource::<crate::settings::Settings>()
                .init_resource::<crate::camera::PanDrag>()
                .init_resource::<crate::feedback::Marks>()
                .add_systems(Update, (mouse, drag_box).chain());
            let mut window = Window::default();
            window.resolution.set(1280.0, 720.0);
            app.world_mut().spawn((window, PrimaryWindow));
            crate::select::tests::spawn_camera(app.world_mut(), at);
            app.update();
            Clicks { app }
        }

        /// The screen point of world `p`.
        fn screen(&mut self, p: Vec3) -> Vec2 {
            let w = self.app.world_mut();
            let (c, tf) = w.query::<(&Camera, &GlobalTransform)>().single(w).unwrap();
            c.world_to_viewport(tf, p).unwrap()
        }

        /// A press and a release of `button` at `at`, a frame each.
        fn click(&mut self, button: MouseButton, at: Vec2) {
            let w = self.app.world_mut();
            w.query::<&mut Window>().single_mut(w).unwrap().set_cursor_position(Some(at));
            for press in [true, false] {
                let mut b = self.app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
                b.clear();
                if press {
                    b.press(button)
                } else {
                    b.release(button)
                }
                self.app.update();
            }
        }
    }

    /// A right click on open ground with only a factory selected sets its rally point there,
    /// with a teal mark; a right click on a unit of ours does not.
    #[test]
    fn right_click_on_the_ground_sets_the_rally_point() {
        let (mut sim, squads) = crate::select::tests::sim_with_units();
        let barracks = sim.world.entities().find(|e| e.def == g2_rules::ids::GLA_BARRACKS).unwrap().id;
        // Out of the way, so open ground in front of the barracks is clear.
        let away = sim.world.entity(barracks).unwrap().pos + g2_sim::Vec2::from_int(0, 60);
        sim.world.submit(sim.local, CommandKind::Move { units: squads.clone(), target: away });
        for _ in 0..30 * 15 {
            sim.world.step();
        }
        let b = sim.to_world(sim.world.entity(barracks).unwrap().pos);
        let unit_at = sim.to_world(sim.world.entity(squads[0]).unwrap().pos);
        let mut c = Clicks::new(sim, vec![barracks], b);
        let on_unit = c.screen(unit_at);
        c.click(MouseButton::Right, on_unit);
        assert_eq!(c.app.world().resource::<Sim>().unheard_orders, 0, "a click on a unit sets no rally");
        let ground = c.screen(b + Vec3::new(-25.0, 0.0, 0.0));
        c.click(MouseButton::Right, ground);
        let sim = &mut c.app.world_mut().resource_mut::<Sim>();
        assert_eq!(sim.unheard_orders, 1);
        for _ in 0..=g2_sim::world::INPUT_DELAY {
            sim.world.step();
        }
        let rally = sim.world.entity(barracks).unwrap().rally.expect("rally set");
        assert!((rally.x.to_f32() - (b.x - 25.0)).abs() < 1.5 && (rally.y.to_f32() - b.z).abs() < 1.5, "{rally:?}");
        let marks = &c.app.world().resource::<crate::feedback::Marks>().0;
        assert!(marks.iter().any(|m| m.kind == crate::feedback::Kind::Rally), "{marks:?}");
    }

    /// Where the gunship `id` is aimed.
    fn aim(sim: &Sim, id: EntityId) -> g2_sim::Vec2 {
        match sim.world.entity(id).map(|e| e.order) {
            Some(g2_sim::Order::Orbit { aim, .. }) => aim,
            other => panic!("no gunship: {other:?}"),
        }
    }

    /// A gunship is selected as soon as it is called, and every right click is its new aim, one after the other, within
    /// what an order takes anyway. Let go of, a click on it takes it up again; once it leaves it is nobody's to order.
    #[test]
    fn a_gunship_is_aimed_by_right_clicks() {
        let (sim, ship, spot) = crate::select::tests::sim_with_gunship();
        let dozer = sim.world.entities().find(|e| e.def == g2_rules::ids::EU_DOZER).unwrap().id;
        let middle = sim.to_world(spot);
        let mut c = Clicks::new(sim, vec![dozer], middle);
        c.app.add_systems(Update, (prune_selection, select_gunship).chain().before(mouse));
        c.app.update();
        let selected = |c: &Clicks| c.app.world().resource::<Selection>().0.clone();
        assert_eq!(selected(&c), [ship]);
        for (k, (x, z)) in [(30.0, 0.0), (-20.0, 20.0), (0.0, -25.0)].into_iter().enumerate() {
            let to = middle + Vec3::new(x, 0.0, z);
            let to = to.with_y(c.app.world().resource::<Sim>().ground_y(to.x, to.z));
            let at = c.screen(to);
            c.click(MouseButton::Right, at);
            let mut sim = c.app.world_mut().resource_mut::<Sim>();
            assert_eq!(sim.unheard_orders, k as u32 + 1, "its aim and nothing else");
            (0..=g2_sim::world::INPUT_DELAY).for_each(|_| sim.world.step());
            let now = sim.to_world(aim(&sim, ship));
            assert!(now.distance(to) < 1.0, "{now} for {to}");
        }
        assert_eq!(selected(&c), [ship], "it stays selected");
        // Open ground lets go of it.
        let beside = c.screen(middle + Vec3::new(-35.0, 0.0, 30.0));
        c.click(MouseButton::Left, beside);
        assert!(selected(&c).is_empty());
        while c
            .app
            .world()
            .resource::<Sim>()
            .world
            .outside(c.app.world().resource::<Sim>().world.entity(ship).unwrap())
            .is_some()
        {
            c.app.world_mut().resource_mut::<Sim>().world.step();
        }
        let mut sim = c.app.world_mut().resource_mut::<Sim>();
        (0..20 * g2_sim::TICKS_PER_SECOND / 2).for_each(|_| sim.world.step());
        let over = {
            let e = sim.world.entity(ship).expect("over the field");
            crate::view::drawn_at(&sim, e)
        };
        let at = c.screen(over);
        c.click(MouseButton::Left, at);
        assert_eq!(selected(&c), [ship], "taken up again");
        let mut sim = c.app.world_mut().resource_mut::<Sim>();
        while sim.world.entity(ship).is_some_and(|e| sim.world.aims(e).is_some()) {
            sim.world.step();
        }
        c.app.update();
        assert!(selected(&c).is_empty(), "it leaves");
    }

    /// In the middle of a glide a click hits what is on screen then, not what will be.
    #[test]
    fn a_click_during_a_glide_hits_what_is_shown() {
        let (sim, squads) = crate::select::tests::sim_with_units();
        let one = sim.to_world(sim.world.entity(squads[0]).unwrap().pos);
        let spot = one + Vec3::new(20.0, 0.0, 10.0);
        let spot = spot.with_y(sim.ground_y(spot.x, spot.z));
        let mut c = Clicks::new(sim, vec![squads[0]], one + Vec3::new(60.0, 0.0, 0.0));
        c.app.add_plugins((bevy::transform::TransformPlugin, crate::camera::CameraPlugin));
        c.app.init_resource::<bevy::input::mouse::AccumulatedMouseScroll>();
        c.app.world_mut().resource_mut::<crate::settings::Settings>().scheme = crate::settings::Scheme::Modern;
        let middle = Vec2::new(640.0, 360.0);
        let cursor = |c: &mut Clicks, at| {
            let w = c.app.world_mut();
            w.query::<&mut Window>().single_mut(w).unwrap().set_cursor_position(Some(at));
        };
        cursor(&mut c, middle);
        c.app.update();
        let w = c.app.world_mut();
        w.query::<&mut RtsCamera>().single_mut(w).unwrap().jump(one);
        (0..4).for_each(|_| c.app.update());
        c.app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Right);
        c.app.update();
        // An order is given as the button comes up, at the spot the last frame showed there.
        let gap = c.screen(one).distance(middle);
        assert!(gap > 40.0 && gap < 500.0, "in mid-glide: {gap} pixels to go");
        let at = c.screen(spot);
        cursor(&mut c, at);
        let mut b = c.app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        b.clear();
        b.release(MouseButton::Right);
        c.app.update();
        let marks = &c.app.world().resource::<crate::feedback::Marks>().0;
        assert_eq!(marks.len(), 1, "{marks:?}");
        let off = Vec2::new(marks[0].at.x.to_f32(), marks[0].at.y.to_f32()).distance(spot.xz());
        assert!(off < 1.0, "sent {off} from the spot under the cursor");
    }

    /// With Shift held, orders wait in line: right clicks, a hold, and a guard; the guard's click
    /// on one of ours sends the armed ones along with it.
    #[test]
    fn shift_puts_orders_in_line() {
        use g2_sim::Order;
        let (sim, squads) = crate::select::tests::sim_with_units();
        let one = squads[0];
        let at = sim.to_world(sim.world.entity(one).unwrap().pos);
        let ward = sim.world.entity(squads[1]).unwrap().pos;
        let mut c = Clicks::new(sim, vec![one], at);
        c.app.add_systems(Update, keyboard.before(mouse));
        let step = |c: &mut Clicks| {
            let mut sim = c.app.world_mut().resource_mut::<Sim>();
            (0..=g2_sim::world::INPUT_DELAY).for_each(|_| sim.world.step());
            sim.world.entity(one).unwrap().clone()
        };
        let key = |c: &mut Clicks, code| {
            c.app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(code);
            c.app.update();
            let mut k = c.app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            k.release(code);
            k.clear();
        };
        let (a, b) = (c.screen(at + Vec3::new(30.0, 0.0, 30.0)), c.screen(at + Vec3::new(-30.0, 0.0, 30.0)));
        c.click(MouseButton::Right, a);
        c.app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::ShiftLeft);
        c.click(MouseButton::Right, b);
        key(&mut c, KeyCode::KeyJ);
        let e = step(&mut c);
        assert!(matches!(e.order, Order::Move { .. }), "{:?}", e.order);
        assert!(matches!(e.steps[..], [Order::Move { .. }, Order::Hold { .. }]), "{:?}", e.steps);
        // In place of the hold, which would never end.
        key(&mut c, KeyCode::KeyK);
        assert_eq!(c.app.world().resource::<PowerAim>().0, Some(GUARD));
        let on = {
            let sim = c.app.world().resource::<Sim>();
            sim.to_world(ward)
        };
        let on = c.screen(on);
        c.click(MouseButton::Left, on);
        let e = step(&mut c);
        assert!(matches!(e.steps[..], [Order::Move { .. }, Order::Guard { ward: Some(_), .. }]), "{:?}", e.steps);
        // Without Shift the line is dropped.
        c.app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::ShiftLeft);
        key(&mut c, KeyCode::KeyJ);
        let e = step(&mut c);
        assert!(matches!(e.order, Order::Hold { .. }) && e.steps.is_empty(), "{:?} {:?}", e.order, e.steps);
    }

    /// Placing with Shift keeps the building in hand until Shift is let go, and the builder does
    /// them all.
    #[test]
    fn shift_places_a_line_of_buildings() {
        let players = Sim::players([g2_sim::Faction::Eu, g2_sim::Faction::Gla], false);
        let sim = Sim::new(g2_rules::crater_ridge(), None, 1, players);
        let me = sim.local;
        let dozer = sim.world.entities().find(|e| e.owner == Some(me) && e.def == g2_rules::ids::EU_DOZER).unwrap();
        let (dozer, at) = (dozer.id, sim.to_world(dozer.pos));
        let plant = g2_rules::ids::EU_POWER;
        let mut spots: Vec<Vec3> = Vec::new();
        for (x, z) in (-5..=5).flat_map(|x| (-3..=3).map(move |z| (x as f32 * 12.0, z as f32 * 12.0))) {
            let p = at + Vec3::new(x, 0.0, z);
            let apart = spots.iter().all(|s| s.distance(p) > 34.0);
            if apart && sim.world.check_placement(plant, to_sim(p), g2_sim::Angle(0)).is_ok() {
                spots.push(p);
            }
        }
        assert!(spots.len() >= 2, "{spots:?}");
        let mut c = Clicks::new(sim, vec![dozer], at);
        c.app.world_mut().resource_mut::<Placement>().0 = Some(plant);
        c.app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::ShiftLeft);
        for &p in &spots[..2] {
            let p = c.screen(p);
            c.click(MouseButton::Left, p);
            assert_eq!(c.app.world().resource::<Placement>().0, Some(plant), "still in hand");
        }
        c.app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::ShiftLeft);
        c.app.update();
        assert_eq!(c.app.world().resource::<Placement>().0, None, "Shift let go");
        let mut sim = c.app.world_mut().resource_mut::<Sim>();
        (0..=g2_sim::world::INPUT_DELAY).for_each(|_| sim.world.step());
        let e = sim.world.entity(dozer).unwrap();
        assert!(matches!(e.order, g2_sim::Order::Construct { .. }), "{:?}", e.order);
        assert!(matches!(e.steps[..], [g2_sim::Order::Construct { .. }]), "{:?}", e.steps);
    }

    /// As in Zero Hour: the press picks the spot, a drag from there turns the building to the
    /// cursor, and letting go orders it. The next one in hand starts out unturned.
    #[test]
    fn dragging_turns_the_building_in_hand() {
        let players = Sim::players([g2_sim::Faction::Eu, g2_sim::Faction::Gla], false);
        let sim = Sim::new(g2_rules::crater_ridge(), None, 1, players);
        let me = sim.local;
        let dozer = sim.world.entities().find(|e| e.owner == Some(me) && e.def == g2_rules::ids::EU_DOZER).unwrap();
        let (dozer, at) = (dozer.id, sim.to_world(dozer.pos));
        let plant = g2_rules::ids::EU_POWER;
        let spot = (-5..=5)
            .flat_map(|x| (-2..=2).map(move |z| at + Vec3::new(x as f32 * 6.0, 0.0, z as f32 * 6.0)))
            .find(|&p| sim.world.check_placement(plant, to_sim(p), g2_sim::Angle(0)).is_ok())
            .unwrap();
        let mut c = Clicks::new(sim, vec![dozer], at);
        c.app.world_mut().resource_mut::<Placement>().0 = Some(plant);
        let mut to = |p: Vec3, step: fn(&mut ButtonInput<MouseButton>)| {
            let on = c.screen(p);
            let w = c.app.world_mut();
            w.query::<&mut Window>().single_mut(w).unwrap().set_cursor_position(Some(on));
            let mut b = w.resource_mut::<ButtonInput<MouseButton>>();
            b.clear();
            step(&mut b);
            c.app.update();
            let w = c.app.world();
            (w.resource::<Sim>().unheard_orders, w.resource::<Turning>().facing)
        };
        assert_eq!(to(spot, |b| b.press(MouseButton::Left)), (0, g2_sim::Angle(0)), "nothing is ordered yet");
        let (orders, facing) = to(spot + Vec3::X * 12.0, |_| {});
        assert!(orders == 0 && facing.off(g2_sim::Angle::degrees(90)).abs() < 300, "{facing:?}");
        assert_eq!(to(spot + Vec3::X * 12.0, |b| b.release(MouseButton::Left)).0, 1);
        assert_eq!(to(spot, |_| {}).1, g2_sim::Angle(0), "put away");
        let mut sim = c.app.world_mut().resource_mut::<Sim>();
        (0..=g2_sim::world::INPUT_DELAY).for_each(|_| sim.world.step());
        let site = sim.world.entities().find(|e| e.def == plant).expect("a foundation");
        assert!(sim.to_world(site.pos).distance(spot) < 1.5, "where the button went down");
        assert_eq!(site.hull, facing);
    }

    /// The context order on a building the enemy has damaged sends the selected constructor to
    /// repair it, and under Classic it wins over selecting it. An
    /// undamaged one is only walked to.
    #[test]
    fn a_right_click_on_a_damaged_building_repairs_it() {
        let mut players = Sim::players([g2_sim::Faction::Eu, g2_sim::Faction::Gla], false);
        players[1].ai = Some(g2_sim::AiLevel::Hard);
        let mut sim = Sim::new(g2_rules::crater_ridge(), None, 1, players);
        let me = sim.local;
        let ours = |sim: &Sim, def| sim.world.entities().find(|e| e.owner == Some(me) && e.def == def).map(|e| e.id);
        let dozer = ours(&sim, g2_rules::ids::EU_DOZER).unwrap();
        let sel = Selection(vec![dozer]);
        let mut marks = crate::feedback::Marks::default();
        let cc = ours(&sim, g2_rules::ids::EU_CC).unwrap();
        let spot = sim.world.entity(cc).unwrap().pos;
        assert!(!overrides_selection(&sim, &sel, spot), "whole: a Classic click selects it");
        give_orders(&mut sim, &sel, spot, Way::Plain, false, &mut marks);
        let hurt = loop {
            sim.world.step();
            assert!(sim.world.tick() < 30 * 60 * 15 && sim.world.winner().is_none(), "the enemy never came");
            let hit = |e: &&g2_sim::Entity| sim.world.repairs_at(dozer, e.id);
            if let Some(e) = sim.world.entities().find(hit) {
                break e.id;
            }
        };
        let at = sim.world.entity(hurt).unwrap().pos;
        assert!(overrides_selection(&sim, &sel, at), "damaged: a Classic click repairs it");
        give_orders(&mut sim, &sel, at, Way::Plain, false, &mut marks);
        for _ in 0..=g2_sim::world::INPUT_DELAY {
            sim.world.step();
        }
        assert_eq!(sim.world.entity(dozer).unwrap().order, g2_sim::Order::Repair { target: hurt });
        assert!(marks.0.iter().any(|m| m.target == Some(hurt)), "{:?}", marks.0);
    }

    /// Ctrl at an empty house has soldiers fire at it (Zero Hour's force-attack); without it they get in.
    #[test]
    fn ctrl_fires_at_an_empty_house() {
        let mut map = g2_rules::crater_ridge();
        let r = g2_sim::Fx::from_int(3);
        let at = |s: &g2_sim::Vec2| {
            let side = if s.y.to_f32() > 100.0 { -45 } else { 45 };
            *s + g2_sim::Vec2::from_int(0, side)
        };
        let house = |at| g2_sim::map::House { at, radius: r, body: [r, r], facing: g2_sim::Angle(0) };
        map.civilians = map.spawns.iter().map(|s| house(at(s))).collect();
        let (mut sim, squads) = crate::select::tests::sim_with_units_on(map);
        let mut marks = crate::feedback::Marks::default();
        let sel = Selection(squads.clone());
        let near = sim.world.entity(squads[0]).unwrap().pos;
        let houses = sim.world.entities().filter(|e| e.def == g2_rules::ids::TOWN_HOUSE);
        let (house, spot) = houses.map(|e| (e.id, e.pos)).min_by_key(|h| h.1.distance(near)).unwrap();
        for (ctrl, want) in
            [(true, g2_sim::Order::Attack { target: house }), (false, g2_sim::Order::Garrison { container: house })]
        {
            give_orders(&mut sim, &sel, spot, if ctrl { Way::Force } else { Way::Plain }, false, &mut marks);
            (0..=g2_sim::world::INPUT_DELAY).for_each(|_| sim.world.step());
            assert!(squads.iter().all(|&s| sim.world.entity(s).unwrap().order == want), "{want:?}");
        }
        // Once they are in, the house's grid has a button that lets them out again.
        let held = Selection(vec![house]);
        let button =
            |sim: &Sim| crate::hud::build_menu(sim, &held).iter().position(|s| *s == Some(crate::hud::Slot::Unload));
        assert_eq!(button(&sim), None, "nobody is in yet");
        while sim.world.occupants(house).len() < squads.len() {
            assert!(sim.world.tick() < 120 * g2_sim::TICKS_PER_SECOND);
            sim.world.step();
        }
        // And one for each man, which lets out only him.
        let man = squads[0];
        let his = crate::hud::build_menu(&sim, &held)
            .iter()
            .position(|s| matches!(s, Some(crate::hud::Slot::Out(id, _)) if *id == man));
        press_slot(&mut sim, &held, &mut default(), &mut default(), his.expect("a button of his own"));
        (0..=g2_sim::world::INPUT_DELAY).for_each(|_| sim.world.step());
        assert_eq!(sim.world.occupants(house), squads[1..]);
        let n = button(&sim).expect("a way out");
        press_slot(&mut sim, &held, &mut default(), &mut default(), n);
        (0..=g2_sim::world::INPUT_DELAY).for_each(|_| sim.world.step());
        assert!(sim.world.occupants(house).is_empty() && button(&sim).is_none());
    }

    /// A right click on a tank without a crew sends soldiers to get in, and it is the player's with the first
    /// of them; who else came along stays a soldier. A tank among them only drives there.
    #[test]
    fn a_click_claims_a_tank_without_a_crew() {
        use g2_rules::ids::*;
        use g2_sim::mission::{Force, NOBODY};
        let mut sim = staged(vec![
            Force::new(0, EU_BARRACKS, 60, 300),
            Force::new(0, EU_RANGER, 60, 210).times(2),
            Force::new(0, EU_AEGIS, 80, 210),
            Force::new(NOBODY, APA_WARLORD, 60, 180),
        ]);
        let all = |sim: &Sim, def| sim.world.entities().filter(|e| e.def == def).map(|e| e.id).collect::<Vec<_>>();
        let (men, aegis, tank) = (all(&sim, EU_RANGER), all(&sim, EU_AEGIS)[0], all(&sim, APA_WARLORD)[0]);
        assert!(men.len() == 2 && sim.world.crewless(tank));
        let at = sim.world.entity(tank).unwrap().pos;
        let sel = Selection([&men[..], &[aegis]].concat());
        give_orders(&mut sim, &sel, at, Way::Plain, false, &mut default());
        (0..=g2_sim::world::INPUT_DELAY).for_each(|_| sim.world.step());
        let order = |id| sim.world.entity(id).unwrap().order;
        assert!(men.iter().all(|&m| order(m) == g2_sim::Order::Garrison { container: tank }));
        assert!(matches!(order(aegis), g2_sim::Order::Move { .. }), "{:?}", order(aegis));
        (0..20 * g2_sim::TICKS_PER_SECOND).for_each(|_| sim.world.step());
        assert_eq!(sim.world.entity(tank).unwrap().owner, Some(sim.local));
        assert_eq!(all(&sim, EU_RANGER).len(), 1, "one of them drives it");
    }

    /// A right click on a derrick nobody holds has whoever can capture it do so, and is a walk there
    /// before they know how.
    #[test]
    fn a_click_captures_a_derrick() {
        use g2_rules::ids::*;
        use g2_sim::mission::Force;
        let mut sim = staged(vec![Force::new(0, EU_BARRACKS, 60, 300), Force::new(0, EU_RANGER, 60, 210)]);
        let of = |sim: &Sim, def| sim.world.entities().find(|e| e.def == def).unwrap().id;
        let (man, barracks) = (of(&sim, EU_RANGER), of(&sim, EU_BARRACKS));
        let near = |e: &&g2_sim::Entity| e.def == DERRICK && e.pos == g2_sim::Vec2::from_int(60, 150);
        let (derrick, at) = sim.world.entities().find(near).map(|e| (e.id, e.pos)).unwrap();
        let click = |sim: &mut Sim| {
            give_orders(sim, &Selection(vec![man]), at, Way::Plain, false, &mut default());
            (0..=g2_sim::world::INPUT_DELAY).for_each(|_| sim.world.step());
            sim.world.entity(man).unwrap().order
        };
        let before = click(&mut sim);
        assert!(matches!(before, g2_sim::Order::Move { .. }), "{before:?}");
        let upgrade = sim.world.rules.def(EU_RANGER).abilities[0].needs.unwrap();
        sim.order(CommandKind::Research { producer: barracks, upgrade });
        (0..70 * g2_sim::TICKS_PER_SECOND).for_each(|_| sim.world.step());
        // From afar it is out of sight, and the click a walk there.
        sim.order(CommandKind::Move { units: vec![man], target: g2_sim::Vec2::from_int(60, 290) });
        (0..30 * g2_sim::TICKS_PER_SECOND).for_each(|_| sim.world.step());
        assert!(!sim.world.sees(sim.local, sim.world.entity(derrick).unwrap()));
        assert!(matches!(click(&mut sim), g2_sim::Order::Move { .. }));
        while !sim.world.sees(sim.local, sim.world.entity(derrick).unwrap()) {
            assert!(sim.world.tick() < 200 * g2_sim::TICKS_PER_SECOND);
            sim.world.step();
        }
        let aim = g2_sim::command::Aim::Unit(derrick);
        assert_eq!(click(&mut sim), g2_sim::Order::Cast { slot: 0, aim });
        (0..70 * g2_sim::TICKS_PER_SECOND).for_each(|_| sim.world.step());
        assert_eq!(sim.world.entity(derrick).unwrap().owner, Some(sim.local));
    }

    /// Two helicopters of ours over open ground and something that shoots at aircraft, and an enemy helicopter.
    fn helicopters() -> (Sim, Vec<EntityId>, EntityId) {
        use g2_sim::mission::Force;
        let find = |name| g2_rules::rules().find(name).unwrap();
        let longbow = find("EU Longbow");
        let sim = staged(vec![
            Force::new(0, longbow, 200, 200),
            Force::new(0, longbow, 214, 200),
            Force::new(1, longbow, 200, 216),
            Force::new(0, find("EU Assault APC"), 170, 230),
        ]);
        let of = |mine| {
            let all = sim.world.entities().filter(|e| e.def == longbow);
            all.filter(|e| (e.owner == Some(sim.local)) == mine).map(|e| e.id).collect::<Vec<_>>()
        };
        let (ours, theirs) = (of(true), of(false)[0]);
        (sim, ours, theirs)
    }

    /// `forces` on Crater Ridge, the EU's on both sides, with a command center each in the corners.
    fn staged(forces: Vec<g2_sim::mission::Force>) -> Sim {
        use g2_rules::ids::EU_CC as CC;
        use g2_sim::mission::{Difficulty, Force, Goal, Mission, MissionId, Objective, Side};
        let base = g2_rules::rules();
        let side = |faction| Side { faction, credits: 2_000, ai: None, general: None, builds: None };
        let mission = Mission {
            campaign: g2_sim::mission::Campaign::HalfPastZero,
            key: "test",
            name: "Test",
            map: "Crater Ridge",
            briefing: "",
            sides: Box::leak(Box::new([side(g2_sim::Faction::Eu), side(g2_sim::Faction::Eu)])),
            forces: Vec::leak([vec![Force::new(0, CC, 30, 370), Force::new(1, CC, 370, 30)], forces].concat()),
            objectives: Box::leak(Box::new([Objective { text: "", goal: Goal::Survive { ticks: 100_000 } }])),
            triggers: &[],
        };
        let rules: &'static g2_sim::Rules =
            Box::leak(Box::new(g2_sim::Rules { missions: Box::leak(Box::new([mission])), ..*base }));
        let setup = rules.missions[0].setup(g2_rules::crater_ridge(), 1, None);
        let mut sim = Sim::new(setup.map.clone(), None, 1, setup.players.clone());
        sim.world = g2_sim::World::with_mission(&setup, rules, MissionId(0), Difficulty::Normal);
        sim
    }

    /// An aircraft is clicked where it is seen, up in the air: the ground below it is only ground.
    #[test]
    fn aircraft_are_clicked_and_boxed_where_they_fly() {
        let (sim, ours, _) = helicopters();
        let at = |id| crate::view::drawn_at(&sim, sim.world.entity(id).unwrap());
        let seen = at(ours[0]);
        let below = sim.to_world(sim.world.entity(ours[0]).unwrap().pos);
        assert!(seen.y > below.y + 10.0, "it flies");
        let mut c = Clicks::new(sim, Vec::new(), below);
        let chosen = |c: &Clicks| c.app.world().resource::<Selection>().0.clone();
        let (body, shadow) = (c.screen(seen), c.screen(below));
        c.click(MouseButton::Left, body);
        assert_eq!(chosen(&c), vec![ours[0]]);
        for _ in 0..40 {
            c.app.update();
        }
        c.click(MouseButton::Left, shadow);
        assert_eq!(chosen(&c), vec![], "the ground below it");
        // A box round the one in the air, clear of its spot on the ground.
        let mut drag = |from: Vec2, to: Vec2| {
            for (at, press) in [(from, true), (to, false)] {
                let w = c.app.world_mut();
                w.query::<&mut Window>().single_mut(w).unwrap().set_cursor_position(Some(at));
                let mut b = w.resource_mut::<ButtonInput<MouseButton>>();
                b.clear();
                if press {
                    b.press(MouseButton::Left)
                } else {
                    b.release(MouseButton::Left)
                }
                c.app.update();
            }
            chosen(&c)
        };
        let r = Vec2::splat(16.0);
        assert_eq!(drag(body - r, body + r), vec![ours[0]]);
        assert_eq!(drag(shadow - r, shadow + r), vec![], "a box on the ground below");
    }

    /// An order on an enemy aircraft goes by where it is seen too; a click on the ground below it moves there.
    #[test]
    fn an_order_meets_an_aircraft_in_the_air() {
        for on_it in [true, false] {
            let (mut sim, _, enemy) = helicopters();
            let flak = sim.world.rules.find("EU Assault APC").unwrap();
            let flak = sim.world.entities().find(|e| e.def == flak).unwrap().id;
            let e = sim.world.entity(enemy).unwrap();
            let (at, ground) = (crate::view::drawn_at(&sim, e), sim.to_world(e.pos));
            // Slanting down, as the camera looks.
            let ray = |to: Vec3| {
                let from = to + Vec3::new(0.0, 60.0, 60.0);
                Ray3d::new(from, Dir3::new(to - from).unwrap())
            };
            let spot = if on_it {
                let past = at - Vec3::new(0.0, 1.0, 1.0) * (at.y - ground.y);
                Spot { ground: to_sim(past), y: past.y, ray: ray(at) }
            } else {
                Spot { ground: to_sim(ground), y: ground.y, ray: ray(ground) }
            };
            give_orders(&mut sim, &Selection(vec![flak]), spot, Way::Plain, false, &mut default());
            (0..=g2_sim::world::INPUT_DELAY).for_each(|_| sim.world.step());
            let order = sim.world.entity(flak).unwrap().order;
            assert_eq!(order == g2_sim::Order::Attack { target: enemy }, on_it, "{order:?}");
        }
    }

    /// A double click on one squad selects every squad of ours on screen, not the worker; two
    /// clicks slower than OpenRA's 250 ms select just the one.
    #[test]
    fn a_double_click_selects_the_kind_on_screen() {
        let (sim, squads) = crate::select::tests::sim_with_units();
        let first = sim.to_world(sim.world.entity(squads[0]).unwrap().pos);
        let mut c = Clicks::new(sim, Vec::new(), first);
        let at = c.screen(first);
        c.click(MouseButton::Left, at);
        assert_eq!(c.app.world().resource::<Selection>().0, vec![squads[0]], "one click: one squad");
        c.click(MouseButton::Left, at);
        assert_eq!(c.app.world().resource::<Selection>().0, squads, "double click: every squad on screen");
        for _ in 0..20 {
            c.app.update();
        }
        c.click(MouseButton::Left, at);
        assert_eq!(c.app.world().resource::<Selection>().0, vec![squads[0]], "a later click selects one again");
    }

    /// A left drag over the world draws Generals' green band from the press to the cursor once
    /// it is past a click's slop, and the release selects what it covers and takes the band away.
    #[test]
    fn a_left_drag_draws_the_band_until_released() {
        let (sim, squads) = crate::select::tests::sim_with_units();
        let first = sim.to_world(sim.world.entity(squads[0]).unwrap().pos);
        let mut c = Clicks::new(sim, Vec::new(), first);
        let at = c.screen(first);
        let band = |c: &mut Clicks| {
            let w = c.app.world_mut();
            let node = w.query_filtered::<&Node, With<DragBox>>().single(w).unwrap();
            (node.display != Display::None).then_some((node.left, node.top, node.width, node.height))
        };
        let (start, end) = (at - Vec2::splat(40.0), at + Vec2::splat(40.0));
        let frame = |c: &mut Clicks, cursor: Vec2, press: Option<bool>| {
            let w = c.app.world_mut();
            w.query::<&mut Window>().single_mut(w).unwrap().set_cursor_position(Some(cursor));
            let mut b = c.app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            b.clear();
            match press {
                Some(true) => b.press(MouseButton::Left),
                Some(false) => b.release(MouseButton::Left),
                None => {}
            }
            c.app.update();
        };
        frame(&mut c, start, Some(true));
        assert_eq!(band(&mut c), None, "a press alone is still a click");
        frame(&mut c, start + Vec2::splat(3.0), None);
        assert_eq!(band(&mut c), None, "within the click's slop: no band");
        frame(&mut c, end, None);
        assert_eq!(band(&mut c), Some((px(start.x), px(start.y), px(80.0), px(80.0))), "from the press to the cursor");
        frame(&mut c, end, Some(false));
        assert_eq!(band(&mut c), None, "released: gone");
        assert!(c.app.world().resource::<Selection>().0.contains(&squads[0]), "and it selected what it covered");
    }

    /// A box over a worker and squads takes the squads alone; with Ctrl the worker too; and over
    /// a worker alone, the worker.
    #[test]
    fn a_box_takes_those_that_fight_first() {
        let (sim, squads) = crate::select::tests::sim_with_units();
        let me = sim.local;
        let mine = sim.world.entities().filter(|e| e.owner == Some(me) && sim.world.rules.def(e.def).is_unit());
        let units: Vec<(EntityId, Vec3)> = mine.map(|e| (e.id, sim.to_world(e.pos))).collect();
        let all: Vec<EntityId> = units.iter().map(|u| u.0).collect();
        assert!(all.len() > squads.len(), "a worker among them");
        let mut c = Clicks::new(sim, Vec::new(), units[0].1);
        let drag = |c: &mut Clicks, over: &[Vec3], ctrl: bool| {
            let at: Vec<Vec2> = over.iter().map(|&p| c.screen(p)).collect();
            let lo = at.iter().copied().reduce(Vec2::min).unwrap() - Vec2::splat(6.0);
            let hi = at.iter().copied().reduce(Vec2::max).unwrap() + Vec2::splat(6.0);
            let w = c.app.world_mut();
            let mut k = w.resource_mut::<ButtonInput<KeyCode>>();
            k.release_all();
            if ctrl {
                k.press(if cfg!(target_os = "macos") { KeyCode::SuperLeft } else { KeyCode::ControlLeft });
            }
            for (press, at) in [(true, lo), (false, hi)] {
                let w = c.app.world_mut();
                w.query::<&mut Window>().single_mut(w).unwrap().set_cursor_position(Some(at));
                let mut b = w.resource_mut::<ButtonInput<MouseButton>>();
                b.clear();
                if press {
                    b.press(MouseButton::Left)
                } else {
                    b.release(MouseButton::Left)
                }
                c.app.update();
            }
            c.app.world().resource::<Selection>().0.clone()
        };
        let everywhere: Vec<Vec3> = units.iter().map(|u| u.1).collect();
        assert_eq!(drag(&mut c, &everywhere, false), squads);
        assert_eq!(drag(&mut c, &everywhere, true), all);
        let worker = units.iter().find(|u| !squads.contains(&u.0)).unwrap();
        assert_eq!(drag(&mut c, &[worker.1], false), [worker.0]);
    }
}
