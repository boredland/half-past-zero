//! What the main menu doesn't wait for: the models that only a match shows, its music, the sounds that
//! stand in for recordings. A browser has one thread, so this is done there in steps of a few
//! milliseconds, some each frame, once the menu is whole. A match that starts sooner has what it needs of the
//! rest done at once, behind its loading page; what it can begin without (the recordings, the music) goes on
//! in steps while it is played. On a desktop the same, but for what has a thread of its own
//! (`platform::background`).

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
pub struct Chores {
    needed: VecDeque<Chore>,
    later: VecDeque<Chore>,
}

impl Chores {
    /// No match begins before `chore` is done.
    pub fn add(&mut self, chore: impl FnMut(&mut World) -> bool + Send + Sync + 'static) {
        self.needed.push_back(Box::new(chore));
    }

    /// Done after all of those, if need be while a match is played.
    pub fn add_later(&mut self, chore: impl FnMut(&mut World) -> bool + Send + Sync + 'static) {
        self.later.push_back(Box::new(chore));
    }

    /// The same, before whatever else can come later.
    pub fn add_next(&mut self, chore: impl FnMut(&mut World) -> bool + Send + Sync + 'static) {
        self.later.push_front(Box::new(chore));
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

/// How long the chores of a frame go on in a match, in milliseconds: as long as there is room for. It grows a
/// little with every frame that came in time and shrinks at once with one that didn't, which is rare then.
struct Room(f32);

impl Room {
    const LEAST: f32 = 1.0;
    const MOST: f32 = 4.0;
    /// A frame that took longer missed its turn on a display of 60 a second.
    const LATE: Duration = Duration::from_millis(20);

    fn after(&mut self, frame: Duration) -> Duration {
        self.0 = if frame > Self::LATE { self.0 * 0.7 } else { self.0 + 0.02 }.clamp(Self::LEAST, Self::MOST);
        Duration::from_secs_f32(self.0 / 1000.0)
    }
}

/// How long they go on in the menus, whatever that does to the frames: some thirty a second are left, enough for
/// pages to turn and a slow look at a base. Giving way to the frames there as in a match left a busy machine nearly
/// everything for the loading page, however long the player stayed.
const MENU: Duration = Duration::from_millis(20);

impl Default for Room {
    fn default() -> Room {
        Room(Room::LEAST)
    }
}

/// Whether the menu was seen whole. It goes together over the game's first frames, and until then the
/// page waits with its own (`web/index.html`).
#[derive(Resource)]
struct Whole {
    seen: u32,
    /// Who comes by an invitation may be in a match at once, and waits for everything with the page's bar.
    with_all: bool,
}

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
        .insert_resource(Whole { seen: 0, with_all: crate::platform::invited() })
        .add_systems(Update, get_on.after(crate::view::ViewSet))
        .add_systems(Last, look);
}

fn look(
    mut whole: ResMut<Whole>,
    chores: Res<Chores>,
    compiling: Res<crate::rehearse::Compiling>,
    mut frame: Local<u32>,
) {
    *frame = frame.saturating_add(1);
    // What is counted is the frame before.
    if *frame > 2 && whole.seen < SEEN {
        let all = chores.needed.is_empty() || !whole.with_all;
        whole.seen = if (compiling.none() && all) || *frame > AT_MOST { whole.seen + 1 } else { 0 };
        if whole.seen == SEEN {
            crate::platform::whole();
        }
    }
}

fn get_on(world: &mut World, mut played: Local<u32>, mut room: Local<Room>) {
    let rises = world.get_resource::<crate::curtain::Curtain>().is_some_and(|c| c.rises());
    let playing = playing(world.get_resource::<Ui>()) && !rises;
    *played = if playing { played.saturating_add(1) } else { 0 };
    let chores = world.resource::<Chores>();
    if chores.needed.is_empty() && chores.later.is_empty() {
        return;
    }
    // A match is set up: what it needs is done now. Those without a loading page (online, a saved
    // game) have their first frames for it. What turns up later must not hold the match up.
    let starts = playing && (*played <= 2 || world.get_resource::<Ui>().is_some_and(|u| u.screen == Screen::Starting));
    let whole = world.resource::<Whole>().seen == SEEN;
    if starts || (!whole && world.resource::<Whole>().with_all) {
        finish(world);
    } else if playing {
        let most = room.after(world.resource::<Time<Real>>().delta());
        work(world, most);
    } else if whole {
        work(world, MENU);
    }
}

/// Whether any are left that a match needs.
pub fn left(world: &World) -> bool {
    world.get_resource::<Chores>().is_some_and(|c| !c.needed.is_empty())
}

/// Does all of those.
pub fn finish(world: &mut World) {
    while left(world) {
        step(world);
    }
}

fn work(world: &mut World, most: Duration) {
    let since = Instant::now();
    while since.elapsed() < most && step(world) {}
}

/// Does a step of the first chore; false when there is none left.
pub fn step(world: &mut World) -> bool {
    let chores = &mut *world.resource_mut::<Chores>();
    let needed = !chores.needed.is_empty();
    let Some(mut chore) = chores.needed.pop_front().or_else(|| chores.later.pop_front()) else { return false };
    if !chore(world) {
        let chores = &mut *world.resource_mut::<Chores>();
        if needed { &mut chores.needed } else { &mut chores.later }.push_front(chore);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where a frame has room for three milliseconds, hardly one is late, and the chores still get on.
    #[test]
    fn chores_take_the_room_there_is() {
        let (mut room, mut late, mut done) = (Room::default(), 0, 0.0);
        let mut frame = Duration::from_millis(16);
        for _ in 0..600 {
            let most = room.after(frame).as_secs_f32() * 1000.0;
            frame = Duration::from_millis(if most > 3.0 { 33 } else { 16 });
            late += (most > 3.0) as u32;
            done += most;
        }
        assert!(late < 12, "{late} of 600 frames late");
        assert!(done > 600.0 * 2.2, "{done} ms done");
    }

    /// A match waits for what it needs and for nothing else.
    #[test]
    fn what_can_come_later_holds_no_match_up() {
        #[derive(Resource, Default)]
        struct Did(Vec<&'static str>);
        let mut world = World::new();
        world.init_resource::<Did>();
        let mut chores = Chores::default();
        let does = |what| {
            move |world: &mut World| {
                world.resource_mut::<Did>().0.push(what);
                true
            }
        };
        chores.add_later(does("music"));
        chores.add_next(does("shot"));
        chores.add(does("tank"));
        chores.add(does("house"));
        world.insert_resource(chores);
        finish(&mut world);
        assert!(!left(&world));
        assert_eq!(world.resource::<Did>().0, ["tank", "house"]);
        while step(&mut world) {}
        assert_eq!(world.resource::<Did>().0, ["tank", "house", "shot", "music"]);
    }

    /// Work that pauses is done in as many steps, and comes to the same when it is done at once.
    #[test]
    fn slow_work_stops_where_it_pauses() {
        let work = || async {
            pause().await;
            pause().await;
            7
        };
        let mut slowly: Slowly<i32> = Box::pin(work());
        assert_eq!([(); 3].map(|()| go_on(slowly.as_mut())), [None, None, Some(7)]);
        assert_eq!(now(work()), 7);
    }
}
