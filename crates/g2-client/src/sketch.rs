//! Random maps for the menus and for games online, and their pictures. Such a map has to be made before anyone can see it, which takes
//! up to a second or more, so that is done behind the page: on a thread of its own, or in a browser an
//! attempt a frame, once the page that says so is on the screen.

use std::sync::{Arc, Mutex, PoisonError, mpsc};

use bevy::prelude::*;
use g2_maps::MapFile;
use g2_maps::random::{Made, Making, PREFIX, Recipe};

use crate::lobby::Net;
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

/// The maps made last, newest last: what the menu shows needn't be made again when the match starts, when
/// it is saved and loaded, or for the next one on it.
static MADE: Mutex<Vec<(String, Arc<MapFile>)>> = Mutex::new(Vec::new());
const KEPT: usize = 3;

/// The map of this name if it was made lately.
pub fn made(name: &str) -> Option<Arc<MapFile>> {
    let made = MADE.lock().unwrap_or_else(PoisonError::into_inner);
    made.iter().find(|(n, _)| n == name).map(|(_, file)| file.clone())
}

fn keep(name: &str, file: MapFile) -> Arc<MapFile> {
    let mut made = MADE.lock().unwrap_or_else(PoisonError::into_inner);
    made.retain(|(n, _)| n != name);
    if made.len() == KEPT {
        made.remove(0);
    }
    let file = Arc::new(file);
    made.push((name.to_owned(), file.clone()));
    file
}

/// As if the page had just been opened.
#[cfg(test)]
pub fn forget() {
    MADE.lock().unwrap_or_else(PoisonError::into_inner).clear();
}

/// The random map `name`, made here and now if it has to be.
pub fn file(name: &str) -> Result<Arc<MapFile>, String> {
    made(name).map_or_else(|| Ok(keep(name, Recipe::named(name)?.make()?.into_file())), Ok)
}

/// How many frames the page shows that a map is being made before a browser stops to make it.
const SHOWN: u32 = 3;

enum Job {
    /// Made on a thread.
    Away(Mutex<mpsc::Receiver<Result<MapFile, String>>>),
    /// Made here, in steps, after this many frames more.
    Here(u32, Box<Making>),
}

/// Makes one random map at a time without holding up the page: whoever asks for new ones faster than they
/// are made gets the last.
#[derive(Default)]
pub struct Maker {
    /// The one being made; not the wanted one while an older one still has to end.
    job: Option<(String, Job)>,
    failed: Option<(String, String)>,
}

impl Maker {
    /// The map `wanted`, or why there is none, once that is known. To be asked every frame.
    pub fn poll(&mut self, wanted: &str) -> Option<Result<Arc<MapFile>, String>> {
        if let Some(file) = made(wanted) {
            return Some(Ok(file));
        }
        if let Some((_, why)) = self.failed.as_ref().filter(|(name, _)| name == wanted) {
            return Some(Err(why.clone()));
        }
        // In a browser an older one is given up between two steps; a thread can't be stopped.
        if self.job.as_ref().is_some_and(|(name, job)| name != wanted && matches!(job, Job::Here(..))) {
            self.job = None;
        }
        if self.job.is_none() {
            match begin(wanted) {
                Ok(job) => self.job = Some((wanted.to_owned(), job)),
                Err(why) => {
                    self.failed = Some((wanted.to_owned(), why.clone()));
                    return Some(Err(why));
                }
            }
        }
        let (_, job) = self.job.as_mut()?;
        let done = match job {
            Job::Away(rx) => match rx.get_mut().unwrap_or_else(PoisonError::into_inner).try_recv() {
                Ok(done) => done,
                Err(mpsc::TryRecvError::Empty) => return None,
                Err(mpsc::TryRecvError::Disconnected) => Err("This map can't be made.".to_owned()),
            },
            Job::Here(0, making) => making.step()?.map(Made::into_file),
            Job::Here(frames, _) => {
                *frames -= 1;
                return None;
            }
        };
        let (name, _) = self.job.take()?;
        let done = done.map(|file| keep(&name, file));
        if let Err(why) = &done {
            self.failed = Some((name.clone(), why.clone()));
        }
        (name == wanted).then_some(done)
    }
}

fn begin(name: &str) -> Result<Job, String> {
    let recipe = Recipe::named(name)?;
    if crate::platform::WEB {
        return Ok(Job::Here(SHOWN, Box::new(Making::new(recipe))));
    }
    let (tx, rx) = mpsc::channel();
    crate::platform::background(move || {
        let _ = tx.send(recipe.make().map(Made::into_file));
    });
    Ok(Job::Away(Mutex::new(rx)))
}

/// The random map the setup page or the game lobby shows, as far as it is made.
#[derive(Resource, Default)]
pub struct Sketches {
    /// Made before the next frame (headless pictures, tests).
    blocking: bool,
    wanted: Option<String>,
    maker: Maker,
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

/// Has the picture of the map the page shows made if it is a random one.
pub fn draw(mut ui: ResMut<Ui>, mut all: ResMut<Sketches>, net: Res<Net>, images: Option<ResMut<Assets<Image>>>) {
    let Some(wanted) = shown_map(&ui, &net).filter(|m| is_random(m)) else { return };
    let all = &mut *all;
    if all.wanted.as_ref() != Some(&wanted) {
        (all.wanted, all.done, all.failed) = (Some(wanted.clone()), None, None);
    }
    if all.done.is_some() || all.failed.is_some() {
        return;
    }
    // A game online makes its own map (`lobby.rs`); one the host only looks at is made here.
    let theirs = ui.screen == Screen::NetGame && net.offered_map().as_ref() == Some(&wanted);
    let done = match made(&wanted) {
        Some(file) => Some(Ok(file)),
        None if theirs => net.map_trouble().map(Err),
        None if all.blocking => Some(file(&wanted)),
        None => all.maker.poll(&wanted),
    };
    match done {
        None => return,
        Some(Ok(file)) => {
            let Sketch { image, starts } = Sketch::of(&file);
            all.done = Some((images.map(|mut i| i.add(image)).unwrap_or_default(), starts));
        }
        Some(Err(why)) => all.failed = Some(why),
    }
    ui.set_changed();
}

/// The map whose picture the page shows, if it lets one choose or see a map to play on.
pub fn shown_map(ui: &Ui, net: &Net) -> Option<String> {
    match ui.screen {
        Screen::Setup => Some(ui.config.map.clone()),
        Screen::NetGame => ui.map_draft.clone().or_else(|| net.offered_map()),
        _ => None,
    }
}

/// A random map for who wants a new one: not one with the same scene as `now`, or it looks as if nothing
/// had happened. Its seed is short enough to read out to somebody.
pub fn new_map(now: Option<Recipe>) -> Recipe {
    let mut dice = crate::lots::dice();
    loop {
        let recipe = Recipe::new(u64::from(dice.below(99_999)) + 1);
        if now.is_none_or(|b| b.scene() != recipe.scene()) {
            return recipe;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_map_is_another_one() {
        let mut map = None;
        for _ in 0..50 {
            let next = new_map(map);
            assert!((1..=99_999).contains(&next.seed));
            assert!(map.map(Recipe::scene) != Some(next.scene()), "{map:?}");
            map = Some(next);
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
