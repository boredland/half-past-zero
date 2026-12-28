//! The match setups the player left behind: the skirmish page's, the Onslaught page's and what they
//! last hosted online, there again the next time the game starts.
//!
//! Plain text at `$G2_SETUP`, else `setup` in the game's data folder, a line a setting:
//! `skirmish map zh:Tournament Desert`, `skirmish slot normal 2 - 5 gla Green Wind`. What doesn't
//! parse, or is of another version, is left at its default.

use std::path::PathBuf;

use bevy::prelude::*;
use g2_sim::{AiLevel, Faction, Fog, MatchOptions, Superweapons};

use crate::lobby::{Form, Pick};
use crate::menu::{CREDITS, MAX_PLAYERS, MAX_TEAMS, SEEDS, SkirmishConfig, Slot, Ui, faction_tag};

#[derive(Resource, Default)]
pub struct Memory {
    /// Where it is kept; `None` forgets with the game (tests, screenshots).
    path: Option<PathBuf>,
    /// What is there now.
    kept: String,
}

impl Memory {
    pub fn default_path() -> Option<PathBuf> {
        if let Some(p) = std::env::var_os("G2_SETUP") {
            return Some(PathBuf::from(p));
        }
        Some(g2_frostbite::import::data_dir()?.join("setup"))
    }

    pub fn at(path: Option<PathBuf>) -> Memory {
        let kept = path.as_ref().and_then(|p| crate::platform::read_to_string(p).ok()).unwrap_or_default();
        Memory { path, kept }
    }

    /// Puts the pages back as they were left.
    pub fn recall(&self, ui: &mut Ui) {
        if let Some(c) = skirmish(&self.kept, "skirmish") {
            ui.config = c;
        }
        ui.other = skirmish(&self.kept, "onslaught").filter(SkirmishConfig::onslaught);
        online(&self.kept, &mut ui.lobby);
    }

    /// Keeps the pages as they are, if anything changed.
    pub fn keep(&mut self, ui: &Ui) {
        let Some(path) = &self.path else { return };
        let mut now = String::new();
        for c in std::iter::once(&ui.config).chain(&ui.other) {
            let section = if c.onslaught() { "onslaught" } else { "skirmish" };
            now += &format!("{section} map {}\n{section} seed {}\n", c.map, c.seed);
            now += &terms(section, c.credits, &c.options);
            for s in &c.slots {
                now += &format!("{section} slot {}\n", slot_text(s));
            }
        }
        let l = &ui.lobby;
        now += &format!("online map {}\nonline together {}\n", l.map, on(l.coop));
        now += &terms("online", l.credits, &l.options);
        if now == self.kept {
            return;
        }
        if let Err(e) = crate::platform::write(path, now.as_bytes()) {
            eprintln!("setup: can't save {}: {e}", path.display());
        }
        self.kept = now;
    }
}

const LEVELS: [(&str, AiLevel); 4] =
    [("easy", AiLevel::Easy), ("normal", AiLevel::Normal), ("hard", AiLevel::Hard), ("onslaught", AiLevel::Onslaught)];
const WEAPONS: [(&str, Superweapons); 3] =
    [("any", Superweapons::Any), ("one", Superweapons::One), ("none", Superweapons::None)];
const FOGS: [(&str, Fog); 3] = [("on", Fog::On), ("explored", Fog::Explored), ("off", Fog::Off)];

fn named<T: Copy>(all: &[(&str, T)], name: &str) -> Option<T> {
    all.iter().find(|(n, _)| *n == name).map(|&(_, v)| v)
}

fn name_of<T: Copy + PartialEq>(all: &[(&'static str, T)], v: T) -> &'static str {
    all.iter().find(|&&(_, w)| w == v).map_or("", |(n, _)| n)
}

fn on(b: bool) -> &'static str {
    if b { "on" } else { "off" }
}

fn terms(section: &str, credits: i64, o: &MatchOptions) -> String {
    format!(
        "{section} credits {credits}\n{section} superweapons {}\n{section} fog {}\n{section} speed {}\n{section} outages {}\n",
        name_of(&WEAPONS, o.superweapons),
        name_of(&FOGS, o.fog),
        o.speed,
        on(o.outages),
    )
}

/// Takes `value` over if it is one of `terms`'.
fn take_terms(key: &str, value: &str, credits: &mut i64, o: &mut MatchOptions) {
    match key {
        "credits" => *credits = value.parse().ok().filter(|c| CREDITS.contains(c)).unwrap_or(*credits),
        "superweapons" => o.superweapons = named(&WEAPONS, value).unwrap_or(o.superweapons),
        "fog" => o.fog = named(&FOGS, value).unwrap_or(o.fog),
        "speed" => o.speed = value.parse().ok().filter(|s| g2_sim::map::SPEEDS.contains(s)).unwrap_or(o.speed),
        "outages" => o.outages = value != "off",
        _ => {}
    }
}

/// `<you or the level> <team> <start> <colour> <side>`, the general's name last.
fn slot_text(s: &Slot) -> String {
    let who = s.ai.map_or("you", |l| name_of(&LEVELS, l));
    let pick = |v: Option<u8>| v.map_or("-".to_owned(), |v| v.to_string());
    let side = match s.side {
        Pick { random: true, .. } => "random".to_owned(),
        Pick { faction, general, .. } => {
            let general = general.map_or(String::new(), |g| format!(" {}", g2_rules::rules().general(g).name));
            faction_tag(faction).to_lowercase() + &general
        }
    };
    format!("{who} {} {} {} {side}", s.team, pick(s.start), pick(s.colour))
}

fn slot(text: &str) -> Option<Slot> {
    let mut words = text.splitn(5, ' ');
    let ai = match words.next()? {
        "you" => None,
        level => Some(named(&LEVELS, level)?),
    };
    let team = words.next()?.parse().ok().filter(|t| *t <= MAX_TEAMS)?;
    let (start, colour) = (words.next()?.parse().ok(), words.next()?.parse().ok());
    let side = words.next()?;
    let (faction, general) = side.split_once(' ').map_or((side, None), |(f, g)| (f, Some(g)));
    let side = match faction {
        "random" => Pick::random(),
        tag => {
            let faction = Faction::ALL.into_iter().find(|&f| faction_tag(f).to_lowercase() == tag)?;
            let rules = g2_rules::rules();
            let general = general.and_then(|g| rules.find_general(g)).filter(|&g| rules.general(g).faction == faction);
            Pick { general, ..Pick::plain(faction) }
        }
    };
    Some(Slot { side, ai, team, start, colour })
}

fn lines<'a>(text: &'a str, section: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
    text.lines().filter_map(move |l| l.strip_prefix(section)?.strip_prefix(' ')?.split_once(' '))
}

fn skirmish(text: &str, section: &str) -> Option<SkirmishConfig> {
    let mut c = SkirmishConfig::default();
    let mut slots = Vec::new();
    for (key, value) in lines(text, section) {
        match key {
            "map" => c.map = value.to_owned(),
            "seed" => c.seed = value.parse().ok().filter(|s| (1..=SEEDS).contains(s)).unwrap_or(c.seed),
            "slot" => slots.push(slot(value)?),
            _ => take_terms(key, value, &mut c.credits, &mut c.options),
        }
    }
    let own = slots.first()?.ai != Some(AiLevel::Onslaught);
    let sound = own && (2..=MAX_PLAYERS).contains(&slots.len()) && slots[1..].iter().all(|s| s.ai.is_some());
    crate::lots::untangle(slots.iter_mut().map(|s| &mut s.start), MAX_PLAYERS);
    crate::lots::untangle(slots.iter_mut().map(|s| &mut s.colour), crate::models::TEAM_PALETTE.len());
    c.slots = slots;
    sound.then_some(c)
}

fn online(text: &str, form: &mut Form) {
    for (key, value) in lines(text, "online") {
        match key {
            "map" => form.map = value.to_owned(),
            "together" => form.coop = value == "on",
            _ => take_terms(key, value, &mut form.credits, &mut form.options),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything on the pages comes back as it was, and a file that makes no sense changes nothing.
    #[test]
    fn a_setup_comes_back_as_it_was_left() {
        let path = std::env::temp_dir().join(format!("g2-setup-{}", std::process::id())).join("setup");
        let general = g2_sim::GeneralId(4);
        let faction = g2_rules::rules().general(general).faction;
        let mut ui = Ui::default();
        ui.config.map = "zh:Tournament Desert".into();
        ui.config.credits = 20_000;
        ui.config.options =
            MatchOptions { outages: false, superweapons: Superweapons::None, fog: Fog::Explored, speed: 150 };
        ui.config.seed = 7;
        ui.config.slots[0] = Slot { start: Some(1), colour: Some(6), ..Slot::new(Pick::random(), None) };
        ui.config.slots[1] =
            Slot { team: 3, ..Slot::new(Pick { general: Some(general), ..Pick::plain(faction) }, Some(AiLevel::Hard)) };
        let mut waves = SkirmishConfig::default();
        waves.slots[1].ai = Some(AiLevel::Onslaught);
        ui.other = Some(waves);
        (ui.lobby.map, ui.lobby.coop, ui.lobby.credits) = ("gen:Alpine Assault".into(), true, 5_000);
        ui.lobby.options.speed = 200;
        Memory::at(Some(path.clone())).keep(&ui);

        let mut back = Ui::default();
        Memory::at(Some(path.clone())).recall(&mut back);
        assert_eq!((&back.config, &back.other), (&ui.config, &ui.other));
        let of = |l: &Form| (l.map.clone(), l.coop, l.credits, l.options);
        assert_eq!(of(&back.lobby), of(&ui.lobby));

        let bad = "skirmish slot you 0 - - eu\nskirmish credits lots\nskirmish slot wizard 0 - - eu\nonline speed 7\n";
        std::fs::write(&path, bad).unwrap();
        let mut back = Ui::default();
        Memory::at(Some(path)).recall(&mut back);
        assert_eq!((back.config, back.lobby.options.speed), (SkirmishConfig::default(), 100));
    }
}
