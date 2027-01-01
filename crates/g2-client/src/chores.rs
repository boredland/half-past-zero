//! What the main menu doesn't wait for: the models that only a match shows, its music, the sounds that
//! stand in for recordings. A browser has one thread, so this is done there in steps of a few
//! milliseconds, some each frame, once the menu is whole; a match that starts sooner has the rest done at
//! once, behind its loading page, so that none of it is left for the match itself. On a desktop the same,
//! but for what has a thread of its own (`platform::background`).

use std::collections::VecDeque;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use bevy::platform::time::Instant;
use bevy::prelude::*;

use crate::menu::{Screen, Ui};

/// A chore does a little each time it is called, and says whether it is done.
type Chore = Box<dyn FnMut(&mut World) -> bool + Send + Sync>;

#[derive(Resource, Default)]
pub struct Chores(VecDeque<Chore>);

impl Chores {
    pub fn add(&mut self, chore: impl FnMut(&mut World) -> bool + Send + Sync + 'static) {
        self.0.push_back(Box::new(chore));
    }
}

/// Work that is done in steps: an `async` function that ends one wherever it calls `pause`.
pub type Slowly<T> = Pin<Box<dyn Future<Output = T> + Send + Sync>>;

/// Ends a step.
pub async fn pause() {
    let mut paused = false;
    std::future::poll_fn(|_| if std::mem::replace(&mut paused, true) { Poll::Ready(()) } else { Poll::Pending }).await;
}

/// Does a step of `work`, and returns what came of it once that was the last.
pub fn go_on<T>(work: Pin<&mut (impl Future<Output = T> + ?Sized)>) -> Option<T> {
    match work.poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(made) => Some(made),
        Poll::Pending => None,
    }
}

/// Does all of `work` at once.
pub fn now<T>(work: impl Future<Output = T>) -> T {
    let mut work = std::pin::pin!(work);
    loop {
        if let Some(made) = go_on(work.as_mut()) {
            return made;
        }
    }
}

/// The chores of a frame go on until this long after it began, which leaves the rest of a sixtieth of a
/// second to draw it; and where the frame is full already, for a little while all the same.
const UNTIL: Duration = Duration::from_millis(9);
const AT_LEAST: Duration = Duration::from_millis(3);

/// Whether the menu was seen whole. It goes together over the game's first frames, and until then the
/// page waits with its own (`web/index.html`).
#[derive(Resource, Default)]
struct Whole(u32);

/// A frame that left nothing to compile was drawn with everything, and so was the one after it. In the
/// very first the cameras rest (`rehearse.rs`).
const SEEN: u32 = 2;

/// Frames after which the page gives way in any case.
const AT_MOST: u32 = 60;

/// Whether a match is on the screen or being set up, which has to have everything.
pub fn playing(ui: Option<&Ui>) -> bool {
    ui.is_none_or(|u| matches!(u.screen, Screen::Match | Screen::Starting))
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Chores>()
        .init_resource::<Whole>()
        .add_systems(Update, get_on.after(crate::view::ViewSet))
        .add_systems(Last, look);
}

fn look(mut whole: ResMut<Whole>, compiling: Res<crate::rehearse::Compiling>, mut frame: Local<u32>) {
    *frame = frame.saturating_add(1);
    // What is counted is the frame before.
    if *frame > 2 && whole.0 < SEEN {
        whole.0 = if compiling.none() || *frame > AT_MOST { whole.0 + 1 } else { 0 };
        if whole.0 == SEEN {
            crate::platform::whole();
        }
    }
}

fn get_on(world: &mut World, mut played: Local<u32>) {
    let rises = world.get_resource::<crate::curtain::Curtain>().is_some_and(|c| c.rises());
    let playing = playing(world.get_resource::<Ui>()) && !rises;
    *played = if playing { played.saturating_add(1) } else { 0 };
    if world.resource::<Chores>().0.is_empty() {
        return;
    }
    // A match is set up: all that is left is done now. Those without a loading page (online, a saved
    // game) have their first frames for it. What turns up later must not hold the match up.
    let starts = playing && (*played <= 2 || world.get_resource::<Ui>().is_some_and(|u| u.screen == Screen::Starting));
    if starts {
        work(world, Duration::MAX);
    } else if playing || world.resource::<Whole>().0 == SEEN {
        let spent = world.resource::<Time<Real>>().last_update().map_or(UNTIL, |began| began.elapsed());
        work(world, UNTIL.saturating_sub(spent).max(AT_LEAST));
    }
}

fn work(world: &mut World, most: Duration) {
    let since = Instant::now();
    while since.elapsed() < most && step(world) {}
}

/// Does a step of the first chore; false when there is none left.
pub fn step(world: &mut World) -> bool {
    let Some(mut chore) = world.resource_mut::<Chores>().0.pop_front() else { return false };
    if !chore(world) {
        world.resource_mut::<Chores>().0.push_front(chore);
    }
    true
}
