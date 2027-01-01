//! Pictures of random maps for the menus. Such a map has to be made before anyone can see it, which takes
//! up to a second or more, so that is done behind the page: on a thread of its own, or in a browser an
//! attempt a frame, once the page that says so is on the screen.

use std::sync::{Mutex, mpsc};

use bevy::prelude::*;
use g2_maps::MapFile;
use g2_maps::random::{Making, PREFIX, Recipe};

use crate::menu::{Screen, Ui};

/// Whether `map` is the name of a random map, of this version or another.
pub fn is_random(map: &str) -> bool {
    map.starts_with(PREFIX)
}

/// A random map's picture and where its starts are on it, both sides 1 long.
pub struct Sketch {
    pub image: Image,
    pub starts: Vec<Vec2>,
}

impl Sketch {
    fn of(file: &MapFile) -> Sketch {
        let image = crate::front::miniature(file);
        let starts = file.made.as_deref().map(crate::front::starts_of).unwrap_or_default();
        Sketch { image, starts }
    }
}

type Done = Result<Sketch, String>;

/// How many frames the page shows that a map is being made before a browser stops to make it.
const SHOWN: u32 = 3;

enum Job {
    /// Made on a thread.
    Away(Mutex<mpsc::Receiver<Done>>),
    /// Made here, in steps, after this many frames more.
    Here(u32, Box<Making>),
}

/// The random map the setup page shows, as far as it is made.
#[derive(Resource, Default)]
pub struct Sketches {
    /// Made before the next frame (headless pictures, tests).
    blocking: bool,
    wanted: Option<String>,
    /// The one being made; not the wanted one while an older one still has to end.
    job: Option<(String, Job)>,
    done: Option<(Handle<Image>, Vec<Vec2>)>,
    failed: Option<String>,
}

impl Sketches {
    pub fn new(blocking: bool) -> Self {
        Self { blocking, ..default() }
    }

    /// The picture of `map` with its starts, once it is made.
    pub fn of(&self, map: &str) -> Option<&(Handle<Image>, Vec<Vec2>)> {
        self.done.as_ref().filter(|_| self.wanted.as_deref() == Some(map))
    }

    /// Why `map` can't be shown.
    pub fn trouble(&self, map: &str) -> Option<&str> {
        self.failed.as_deref().filter(|_| self.wanted.as_deref() == Some(map))
    }
}

fn begin(name: &str, blocking: bool) -> Result<Job, String> {
    let recipe = Recipe::named(name)?;
    if crate::platform::WEB {
        return Ok(Job::Here(SHOWN, Box::new(Making::new(recipe))));
    }
    let (tx, rx) = mpsc::channel();
    let make = move || {
        let _ = tx.send(recipe.make().map(|made| Sketch::of(&made.into_file())));
    };
    if blocking {
        make();
    } else {
        crate::platform::background(make);
    }
    Ok(Job::Away(Mutex::new(rx)))
}

/// Has the picture of the setup page's map made if it is a random one. One at a time: whoever asks for
/// new ones faster than they are made gets the last.
pub fn draw(mut ui: ResMut<Ui>, mut all: ResMut<Sketches>, images: Option<ResMut<Assets<Image>>>) {
    if ui.screen != Screen::Setup || !is_random(&ui.config.map) {
        return;
    }
    let all = &mut *all;
    if all.wanted.as_ref() != Some(&ui.config.map) {
        (all.wanted, all.done, all.failed) = (Some(ui.config.map.clone()), None, None);
    }
    let Some(wanted) = all.wanted.clone().filter(|_| all.done.is_none() && all.failed.is_none()) else { return };
    // In a browser an older one is given up between two steps; a thread can't be stopped.
    if all.job.as_ref().is_some_and(|(name, job)| *name != wanted && matches!(job, Job::Here(..))) {
        all.job = None;
    }
    if all.job.is_none() {
        match begin(&wanted, all.blocking) {
            Ok(job) => all.job = Some((wanted.clone(), job)),
            Err(why) => {
                all.failed = Some(why);
                ui.set_changed();
                return;
            }
        }
    }
    let Some((name, job)) = &mut all.job else { return };
    let done = match job {
        Job::Away(rx) => match rx.get_mut().unwrap().try_recv() {
            Ok(done) => Some(done),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err("This map can't be made.".to_owned())),
        },
        Job::Here(0, making) => making.step().map(|made| made.map(|made| Sketch::of(&made.into_file()))),
        Job::Here(frames, _) => {
            *frames -= 1;
            None
        }
    };
    let Some(done) = done else { return };
    let current = *name == wanted;
    all.job = None;
    if !current {
        return;
    }
    match done {
        Ok(Sketch { image, starts }) => {
            all.done = Some((images.map(|mut i| i.add(image)).unwrap_or_default(), starts));
        }
        Err(why) => all.failed = Some(why),
    }
    ui.set_changed();
}

/// A random map for who wants a new one: not one with the same scene as `now`, or it looks as if nothing
/// had happened. Its seed is short enough to read out to somebody.
pub fn new_map(now: &str) -> Recipe {
    let before = Recipe::named(now).ok();
    let mut dice = crate::lots::dice();
    loop {
        let recipe = Recipe::new(u64::from(dice.below(99_999)) + 1);
        if before.is_none_or(|b| b.scene() != recipe.scene()) {
            return recipe;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_map_is_another_one() {
        let mut map = "Crater Ridge".to_owned();
        for _ in 0..50 {
            let next = new_map(&map);
            assert!((1..=99_999).contains(&next.seed));
            assert!(Recipe::named(&map).ok().map(Recipe::scene) != Some(next.scene()), "{map}");
            map = next.name();
        }
    }

    /// The picture shows what the map is known by: its water, its roads, the bridge over the river, the
    /// supplies and the starts.
    #[test]
    fn the_picture_shows_the_map() {
        let file = Recipe::new(7).make().unwrap().into_file();
        let def = file.made.as_deref().unwrap();
        let picture = crate::front::miniature(&file);
        let n = picture.texture_descriptor.size.width;
        let data = picture.data.as_ref().unwrap();
        let at = |p: g2_sim::Vec2| {
            let along = |v: g2_sim::Fx, all: g2_sim::Fx| (v.to_f32() / all.to_f32() * n as f32) as usize;
            let i = (along(p.y, def.height) * n as usize + along(p.x, def.width)) * 4;
            [data[i], data[i + 1], data[i + 2]]
        };
        let blue = |c: [u8; 3]| c[2] > c[0] + 20;
        let middle = |b: &g2_sim::map::BridgeDef| {
            g2_sim::Vec2::new((b.a.x + b.b.x) / g2_sim::Fx::from_int(2), (b.a.y + b.b.y) / g2_sim::Fx::from_int(2))
        };
        assert!(def.wet(middle(&def.bridges[0])) && !blue(at(middle(&def.bridges[0]))), "the bridge is over the water");
        let (w, _) = g2_sim::nav::Grid::dims(def.width, def.height);
        let cell = |i: usize| {
            let along = |k: usize| g2_sim::Fx::from_int(k as i64 * g2_sim::nav::CELL + 1);
            g2_sim::Vec2::new(along(i % w), along(i / w))
        };
        let wet: Vec<_> = (0..def.water.len()).filter(|&i| def.water[i] && !def.decks[i]).map(cell).collect();
        let seen = wet.iter().filter(|&&p| blue(at(p))).count();
        assert!(seen * 10 > wet.len() * 8, "{seen} of {} spots of water are blue", wet.len());
        for &(p, _) in &def.supply_piles {
            assert_eq!(at(p), crate::front::SUPPLIES, "supplies at {p:?}");
        }
        assert_eq!(Sketch::of(&file).starts.len(), 2);
    }
}
