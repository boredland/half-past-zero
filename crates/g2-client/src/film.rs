//! The briefing films of the missions and the ending of the AntiOrcCoalition's campaign, made by
//! `scripts/make-films.py` from `films/films.toml`. The page plays them over the game
//! (`web/index.html`), and a key, a click or a tap skips the rest; what was asked for then goes on.
//! Without a page there are none.

use bevy::prelude::*;
use g2_sim::mission::Campaign;

use crate::menu::{Act, Pending};

/// What comes after the last mission of the AntiOrcCoalition's campaign is won.
pub const ENDING: &str = "ending";

/// Whether the mission `key` is briefed by a film.
pub fn briefs(key: &str) -> bool {
    matches!(
        key,
        "youve-got-mail"
            | "signed-for"
            | "strait-talk"
            | "aid-and-abet"
            | "mind-the-gap"
            | "meals-on-wheels"
            | "snow-business"
            | "oils-well"
            | "fresh-air"
            | "finders-keepers"
            | "night-shift"
            | "bust"
            | "leaving-without-paying"
            | "hands-off"
    )
}

/// Whether the AntiOrcCoalition's campaign ends with mission `key`, and its film follows.
pub fn ends(key: &str) -> bool {
    g2_rules::rules().campaign(Campaign::AntiOrcCoalition).next_back().is_some_and(|(_, m)| m.key == key)
}

/// A film is on, and what is to be done after it.
#[derive(Resource)]
pub struct Showing(Option<Act>);

pub struct FilmPlugin;

impl Plugin for FilmPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, over.run_if(resource_exists::<Showing>).before(crate::menu::MenuSet));
    }
}

/// Starts film `key`; `then` is done when it is over: at once, where nothing plays it.
pub fn show(world: &mut World, key: &str, then: Option<Act>) {
    if crate::platform::film(key) {
        world.insert_resource(Showing(then));
    } else {
        world.resource_mut::<Pending>().0.extend(then);
    }
}

fn over(mut commands: Commands, showing: Res<Showing>, mut pending: ResMut<Pending>) {
    if !crate::platform::filming() {
        pending.0.extend(showing.0);
        commands.remove_resource::<Showing>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every film named here lies in `film/` for the page, with its captions, and of a size the
    /// server takes: 25 MB.
    #[test]
    fn every_film_is_there() {
        let missions = g2_rules::rules().missions.iter().map(|m| m.key).filter(|k| briefs(k));
        let films: Vec<&str> = missions.chain([ENDING]).collect();
        assert_eq!(films.len(), 15);
        for key in films {
            let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("film");
            let film = std::fs::metadata(folder.join(format!("{key}.webm"))).expect("the film");
            assert!((200_000..25_000_000).contains(&film.len()), "{key}: {} bytes", film.len());
            let words = std::fs::read_to_string(folder.join(format!("{key}.vtt"))).expect("its captions");
            assert!(words.starts_with("WEBVTT"));
        }
    }
}
