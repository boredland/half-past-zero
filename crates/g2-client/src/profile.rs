//! The player's progress: the campaign's missions and the challenge's battles won, by difficulty.
//!
//! Saved as plain text at `$G2_PROFILE`, else `profile` in the game's data folder
//! (`g2_frostbite::import::data_dir`: `~/.local/share/generals2` on Linux), as up to three lines:
//! `missions <key>:<difficulty>,..` (a key alone, as older profiles saved it, is a win on
//! Normal), `challenge <general>><opponent>:<difficulty>,..` and `films <key>,..`. Other lines, such as the `general ..` ones of versions before 0.18, are ignored.

use std::path::PathBuf;

use bevy::prelude::*;
use g2_sim::defs::{GeneralId, Rules};

use crate::challenge::Battle;
use g2_sim::mission::{Campaign, Difficulty, MissionId};

#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    /// Missions won, by `Mission::key` and difficulty, in the order they were first won.
    pub missions: Vec<(String, Difficulty)>,
    /// Battles of the challenge won: who as, against whom, at what difficulty.
    pub battles: Vec<(GeneralId, GeneralId, Difficulty)>,
    /// Films seen (`film.rs`): each plays by itself once.
    pub films: Vec<String>,
    /// Where it is saved; `None` keeps it in memory only (tests).
    pub path: Option<PathBuf>,
}

impl Profile {
    /// The default save location.
    pub fn default_path() -> Option<PathBuf> {
        if let Some(p) = std::env::var_os("G2_PROFILE") {
            return Some(PathBuf::from(p));
        }
        Some(g2_frostbite::import::data_dir()?.join("profile"))
    }

    /// Reads the profile at `path`; a missing file is an empty profile. Lines that don't parse,
    /// or name a mission `rules` don't have, are dropped, so an old file never breaks the game.
    pub fn load(path: Option<PathBuf>, rules: &Rules) -> Profile {
        let text = path.as_ref().and_then(|p| crate::platform::read_to_string(p).ok()).unwrap_or_default();
        let mut p = Profile { missions: Vec::new(), battles: Vec::new(), films: Vec::new(), path };
        p.films.extend(
            text.lines().filter_map(|l| l.strip_prefix("films ")).flat_map(|l| l.split(',')).map(str::to_owned),
        );
        for e in text.lines().filter_map(|l| l.strip_prefix("missions ")).flat_map(|l| l.split(',')) {
            let (key, d) = match e.split_once(':') {
                Some((k, d)) => (k, Difficulty::from_name(d)),
                None => (e, Some(Difficulty::Normal)),
            };
            if let Some(d) = d.filter(|_| rules.find_mission(key).is_some()) {
                p.win(key, d);
            }
        }
        let named = |name: &str| rules.generals.iter().position(|g| g.name == name).map(|i| GeneralId(i as u16));
        for e in text.lines().filter_map(|l| l.strip_prefix("challenge ")).flat_map(|l| l.split(',')) {
            let Some(((me, foe), d)) = e.split_once(':').and_then(|(who, d)| Some((who.split_once('>')?, d))) else {
                continue;
            };
            if let (Some(me), Some(foe), Some(d)) = (named(me), named(foe), Difficulty::from_name(d))
                && !p.battles.contains(&(me, foe, d))
            {
                p.battles.push((me, foe, d));
            }
        }
        p
    }

    /// Writes the profile; errors are reported and ignored (progress is not worth a crash).
    pub fn save(&self) {
        let Some(path) = &self.path else { return };
        let entries: Vec<String> =
            self.missions.iter().map(|(k, d)| format!("{k}:{}", d.name().to_lowercase())).collect();
        let mut out = if entries.is_empty() { String::new() } else { format!("missions {}\n", entries.join(",")) };
        let name = |g: GeneralId| g2_rules::rules().general(g).name;
        let battles: Vec<String> = (self.battles.iter())
            .map(|&(me, foe, d)| format!("{}>{}:{}", name(me), name(foe), d.name().to_lowercase()))
            .collect();
        if !battles.is_empty() {
            out += &format!("challenge {}\n", battles.join(","));
        }
        if !self.films.is_empty() {
            out += &format!("films {}\n", self.films.join(","));
        }
        if let Err(e) = crate::platform::write(path, out.as_bytes()) {
            eprintln!("profile: can't save {}: {e}", path.display());
        }
    }

    /// Marks film `key` as seen and keeps that; whether it wasn't before.
    pub fn see(&mut self, key: &str) -> bool {
        let new = !self.films.iter().any(|f| f == key);
        if new {
            self.films.push(key.to_owned());
            self.save();
        }
        new
    }

    /// Whether the mission with `key` has been won, at any difficulty.
    pub fn won(&self, key: &str) -> bool {
        self.missions.iter().any(|(k, _)| k == key)
    }

    /// Whether the mission with `key` has been won at `d`.
    pub fn won_at(&self, key: &str, d: Difficulty) -> bool {
        self.missions.iter().any(|(k, w)| k == key && *w == d)
    }

    /// Records a win of the mission with `key` at `d`; winning it again there changes nothing.
    pub fn win(&mut self, key: &str, d: Difficulty) {
        if !self.won_at(key, d) {
            self.missions.push((key.to_owned(), d));
        }
    }

    /// The difficulties `b` has been won at, whatever its own.
    pub fn beaten(&self, rules: &Rules, b: Battle) -> Vec<Difficulty> {
        let foe = b.opponent(rules);
        Difficulty::ALL.into_iter().filter(|&d| self.battles.contains(&(b.me, foe, d))).collect()
    }

    /// Records a win of battle `b`; whether it is the first at its difficulty.
    pub fn beat(&mut self, rules: &Rules, b: Battle) -> bool {
        let win = (b.me, b.opponent(rules), b.difficulty);
        let new = !self.battles.contains(&win);
        if new {
            self.battles.push(win);
        }
        new
    }

    /// The ladder is climbed rung by rung: the first, and each after one won at any difficulty.
    pub fn open(&self, rules: &Rules, b: Battle) -> bool {
        b.rung == 0 || !self.beaten(rules, Battle { rung: b.rung - 1, ..b }).is_empty()
    }

    /// The missions of a campaign are played in order: its first, and each one after a mission won
    /// (at any difficulty).
    pub fn unlocked(&self, rules: &Rules, i: usize) -> bool {
        let Some(this) = rules.missions.get(i) else { return false };
        let before = rules.missions[..i].iter().rev().find(|m| m.campaign == this.campaign);
        before.is_none_or(|m| self.won(m.key))
    }

    /// Campaign `c`, or once all of it is won the first that isn't, if there is one.
    pub fn unfinished(&self, rules: &Rules, c: Campaign) -> Campaign {
        let left = |&c: &Campaign| rules.campaign(c).any(|(_, m)| !self.won(m.key));
        if left(&c) { c } else { rules.campaigns().into_iter().find(left).unwrap_or(c) }
    }

    /// The mission to play next in campaign `c`: its first not yet won, or its first once all are.
    pub fn next(&self, rules: &Rules, c: Campaign) -> MissionId {
        let left = rules.campaign(c).find(|(_, m)| !self.won(m.key));
        left.or_else(|| rules.campaign(c).next()).map_or(MissionId(0), |(id, _)| id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> &'static Rules {
        g2_rules::rules()
    }

    /// Battles won are saved and read back beside the missions, and open the next of that
    /// general's ladder alone.
    #[test]
    fn battles_won_round_trip_and_open_the_next() {
        let dir = std::env::temp_dir().join(format!("g2-profile-battles-{}", std::process::id()));
        let path = dir.join("profile");
        let mut p = Profile { path: Some(path.clone()), ..Default::default() };
        let b = |me, rung| Battle { me: GeneralId(me), rung, difficulty: Difficulty::Easy };
        assert!(p.open(rules(), b(2, 0)) && !p.open(rules(), b(2, 1)));
        assert!(p.beat(rules(), b(2, 0)) && !p.beat(rules(), b(2, 0)));
        assert!(p.open(rules(), b(2, 1)) && !p.open(rules(), b(2, 2)) && !p.open(rules(), b(3, 1)));
        assert_eq!(p.beaten(rules(), b(2, 0)), [Difficulty::Easy]);
        p.win(rules().missions[0].key, Difficulty::Normal);
        p.save();
        assert_eq!(Profile::load(Some(path.clone()), rules()), p);
        std::fs::write(&path, "challenge Nobody>Zenith:easy,Zenith:hard,Prism>Zenith:brutal\n").unwrap();
        assert!(Profile::load(Some(path), rules()).battles.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Every campaign opens and goes on by itself, wherever its missions stand in the list.
    #[test]
    fn each_campaign_is_played_in_its_own_order() {
        use g2_sim::Faction::Eu;
        use g2_sim::mission::Mission;
        let (ours, zero) = (Campaign::HalfPastZero, Campaign::ZeroHour(Eu));
        let mission = |key, campaign| Mission {
            key,
            campaign,
            name: "",
            map: "",
            briefing: "",
            sides: &[],
            forces: &[],
            objectives: &[],
            triggers: &[],
        };
        let missions = vec![mission("a", ours), mission("x", zero), mission("b", ours), mission("y", zero)];
        let r = Rules { missions: Vec::leak(missions), ..*rules() };
        let mut p = Profile::default();
        let open = |p: &Profile| [0, 1, 2, 3, 4].map(|i| p.unlocked(&r, i));
        assert_eq!(r.campaigns(), [ours, zero]);
        assert_eq!(open(&p), [true, true, false, false, false]);
        assert_eq!((p.next(&r, ours), p.next(&r, zero)), (MissionId(0), MissionId(1)));
        p.win("x", Difficulty::Easy);
        assert_eq!(open(&p), [true, true, false, true, false]);
        assert_eq!((p.next(&r, ours), p.next(&r, zero)), (MissionId(0), MissionId(3)));
        p.win("y", Difficulty::Easy);
        assert_eq!(p.next(&r, zero), MissionId(1), "all won: from the start again");
        assert_eq!((p.unfinished(&r, zero), p.unfinished(&r, ours)), (ours, ours), "on to what is left");
        p.win("a", Difficulty::Easy);
        p.win("b", Difficulty::Easy);
        assert_eq!((p.unfinished(&r, zero), p.unfinished(&r, ours)), (zero, ours), "nothing is left");
    }

    /// The war of three sides, the AntiOrcCoalition and Zero Hour's two: each open from the start, and
    /// the ending follows the AntiOrcCoalition's last.
    #[test]
    fn the_campaigns_are_four() {
        use g2_sim::Faction::{Aoc, Apa, Eu};
        let (r, p) = (rules(), Profile::default());
        let all = [Campaign::HalfPastZero, Campaign::AntiOrcCoalition, Campaign::ZeroHour(Eu), Campaign::ZeroHour(Apa)];
        assert_eq!(r.campaigns(), all);
        assert_eq!(all.map(|c| r.campaign(c).count()), [8, 5, 5, 5]);
        let firsts = ["first-light", "bath-night", "mind-the-gap", "finders-keepers"];
        assert_eq!(all.map(|c| r.mission(p.next(r, c)).key), firsts);
        assert!(all.iter().all(|&c| p.unlocked(r, p.next(r, c).0 as usize)));
        assert!(r.campaign(Campaign::AntiOrcCoalition).all(|(_, m)| m.sides[0].faction == Aoc));
        assert!(crate::film::ends("aid-and-abet") && !crate::film::ends("cold-front"));
    }

    /// Missions won are saved by key and difficulty and read back; a key alone (an older
    /// profile) is a win on Normal; unknown keys and difficulties are dropped; each mission
    /// opens once the one before it is won, at any difficulty.
    #[test]
    fn missions_won_round_trip_and_unlock_in_order() {
        let dir = std::env::temp_dir().join(format!("g2-profile-missions-{}", std::process::id()));
        let path = dir.join("profile");
        let keys: Vec<&str> = rules().missions.iter().map(|m| m.key).collect();
        let mut p = Profile { path: Some(path.clone()), ..Default::default() };
        assert!(p.unlocked(rules(), 0) && !p.unlocked(rules(), 1));
        p.win(keys[0], Difficulty::Hard);
        p.win(keys[0], Difficulty::Hard);
        p.win(keys[0], Difficulty::Easy);
        assert_eq!(p.missions, [(keys[0].to_owned(), Difficulty::Hard), (keys[0].to_owned(), Difficulty::Easy)]);
        assert!(p.won_at(keys[0], Difficulty::Hard) && !p.won_at(keys[0], Difficulty::Normal));
        assert!(p.unlocked(rules(), 1) && !p.unlocked(rules(), 2));
        p.save();
        assert_eq!(Profile::load(Some(path.clone()), rules()), p);
        std::fs::write(
            &path,
            format!(
                "general Nobody xp 5 rank 2 bought 1 slotted 1\nmissions nowhere,{},{}:brutal,{}:hard\n",
                keys[1], keys[2], keys[3]
            ),
        )
        .unwrap();
        let q = Profile::load(Some(path), rules()).missions;
        assert_eq!(q, [(keys[1].to_owned(), Difficulty::Normal), (keys[3].to_owned(), Difficulty::Hard)]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
