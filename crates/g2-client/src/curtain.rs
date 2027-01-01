//! The loading page between Start and the match. Setting up a battlefield keeps the main thread
//! busy for seconds, so the page is shown first, the match is made behind it, and its clock waits
//! until it runs smoothly. The game can't draw while it is busy, but a browser can: there the web
//! page puts its own loading page on top (`web/index.html`), whose bar keeps moving. Meanwhile what
//! the match may draw later is drawn once (`rehearse.rs`).

use std::time::Duration;

use bevy::prelude::*;

use crate::menu::{Act, Screen, Ui};
use crate::rehearse::Rehearsal;
use crate::sim::Sim;

/// The page is on the screen, and its bar moving, once it was up this long and for this many
/// frames.
const SHOWN: (u32, Duration) = (4, Duration::from_millis(150));
/// The match runs smoothly after this many frames in a row that took no longer than this.
const SMOOTH: (u32, Duration) = (3, Duration::from_millis(100));
/// A machine too slow for that starts after this many.
const PATIENCE: u32 = 20;

/// Has matches start behind the loading page; without it (tests, headless pictures) they start at
/// once.
#[derive(Resource, Default)]
pub struct Curtain(Option<Stage>);

impl Curtain {
    /// Whether the page is only coming up, and the match it is for isn't there yet.
    pub fn rises(&self) -> bool {
        matches!(self.0, Some(Stage::Raised { .. }))
    }
}

#[derive(Clone, Copy)]
enum Stage {
    /// `act` starts the match once the page is seen; refused, the menu is back at `from`.
    Raised { act: Act, from: Screen, frames: u32, since: Duration },
    /// A match may follow on `act` that has no loading page of its own (online, a saved game, a replay).
    /// What the `chores` have left is done behind this one, so that it doesn't hold that match up.
    Clearing { act: Act, frames: u32, since: Duration },
    /// The match is there, its first frames being drawn, and after the rehearsal these are counted.
    Settling { frames: u32, smooth: u32 },
}

/// Puts `act` behind the loading page if it starts a match; false if it is to be done now.
pub fn raise(world: &mut World, act: Act) -> bool {
    let up = match world.get_resource::<Curtain>() {
        None => return false,
        Some(c) => c.0.is_some(),
    };
    // Whatever else was pressed in the same frame is late.
    if up {
        return true;
    }
    let since = world.resource::<Time<Real>>().elapsed();
    if matches!(act, Act::NetAccept | Act::NetStart | Act::Rejoin | Act::OpenPicked) && crate::chores::left(world) {
        crate::platform::curtain("One moment");
        world.resource_mut::<Curtain>().0 = Some(Stage::Clearing { act, frames: 0, since });
        return true;
    }
    if !matches!(act, Act::Start | Act::StartMission | Act::StartBattle | Act::StartTraining) {
        return false;
    }
    let mut ui = world.resource_mut::<Ui>();
    let from = std::mem::replace(&mut ui.screen, Screen::Starting);
    ui.starting = crate::menu::starting_title(&ui, act);
    crate::platform::curtain(&ui.starting);
    world.resource_mut::<Curtain>().0 = Some(Stage::Raised { act, from, frames: 0, since });
    true
}

/// Starts the match once the page is seen, and shows it once it runs smoothly.
pub fn run(world: &mut World) {
    let Some(stage) = world.get_resource::<Curtain>().and_then(|c| c.0) else { return };
    let time = world.resource::<Time<Real>>();
    let (now, frame) = (time.elapsed(), time.delta());
    let next = match stage {
        Stage::Raised { act, from, frames, since } => {
            if frames < SHOWN.0 || now - since < SHOWN.1 {
                Some(Stage::Raised { act, from, frames: frames + 1, since })
            } else {
                crate::menu::start(world, act);
                let started = world.resource::<Ui>().screen == Screen::Match;
                world.resource_mut::<Ui>().screen = if started { Screen::Starting } else { from };
                if started {
                    world.resource_mut::<Sim>().speed = 0;
                }
                started.then_some(Stage::Settling { frames: 0, smooth: 0 })
            }
        }
        Stage::Clearing { act, frames, since } => {
            if frames < SHOWN.0 || now - since < SHOWN.1 {
                Some(Stage::Clearing { act, frames: frames + 1, since })
            } else {
                crate::chores::finish(world);
                crate::menu::start(world, act);
                None
            }
        }
        Stage::Settling { .. } if world.get_resource::<Rehearsal>().is_some_and(Rehearsal::runs) => {
            Some(Stage::Settling { frames: 0, smooth: 0 })
        }
        Stage::Settling { frames, smooth } => {
            let smooth = if frame <= SMOOTH.1 { smooth + 1 } else { 0 };
            if smooth < SMOOTH.0 && frames < PATIENCE {
                Some(Stage::Settling { frames: frames + 1, smooth })
            } else {
                world.resource_mut::<Ui>().screen = Screen::Match;
                world.resource_mut::<Sim>().speed = 1;
                None
            }
        }
    };
    if next.is_none() {
        crate::platform::curtain("");
    }
    world.resource_mut::<Curtain>().0 = next;
}

/// The part of the loading page's bar that runs along it.
#[derive(Component)]
pub struct Runner;

/// How much of the bar the runner covers, in percent, and how long it takes along it.
pub const RUNNER: f32 = 30.0;
const RUN_SECS: f32 = 1.3;

pub fn sweep(time: Res<Time<Real>>, mut runners: Query<&mut Node, With<Runner>>) {
    let along = time.elapsed_secs() / RUN_SECS % 1.0;
    for mut node in &mut runners {
        node.left = percent(along * (100.0 + RUNNER) - RUNNER);
    }
}
