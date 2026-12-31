//! What things are for, in a sentence or two under their name in the tooltip. The texts are ours, by hand, in
//! `about.toml`, beside this file; figures stay with the lines `tooltip.rs` works out from the rules. They are
//! the client's alone, not the rules': whatever stands there is part of the online version check.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::OnceLock;

use g2_sim::defs::Power;
use g2_sim::{Def, Faction, Rules};
use toml::de::{DeTable, DeValue};

/// By side, kind and name.
type Texts = BTreeMap<(&'static str, &'static str, &'static str), &'static str>;

fn fixed(s: &Cow<'static, str>) -> &'static str {
    match s {
        Cow::Borrowed(s) => s,
        Cow::Owned(s) => Box::leak(s.clone().into_boxed_str()),
    }
}

fn texts() -> &'static Texts {
    static TEXTS: OnceLock<Texts> = OnceLock::new();
    TEXTS.get_or_init(|| {
        let file = DeTable::parse(include_str!("about.toml")).expect("about.toml is TOML").into_inner();
        let mut all = Texts::new();
        for (side, kinds) in &file {
            let DeValue::Table(kinds) = kinds.get_ref() else { panic!("about.toml: {} is no table", side.get_ref()) };
            for (kind, entries) in kinds {
                let DeValue::Table(entries) = entries.get_ref() else { panic!("about.toml: {}", kind.get_ref()) };
                for (name, text) in entries {
                    let DeValue::String(text) = text.get_ref() else { panic!("about.toml: {}", name.get_ref()) };
                    all.insert((fixed(side.get_ref()), fixed(kind.get_ref()), fixed(name.get_ref())), fixed(text));
                }
            }
        }
        all
    })
}

fn find(side: Option<Faction>, kind: &str, name: &str) -> Option<&'static str> {
    let side = match side? {
        Faction::Eu => "eu",
        Faction::Apa => "apa",
        Faction::Gla => "gla",
        Faction::Aoc => "aoc",
    };
    texts().get(&(side, kind, name)).copied()
}

/// What a unit or building is for. A general's own version is only another thing if it has another name.
pub fn made(def: &Def) -> Option<&'static str> {
    find(def.faction, "made", crate::dossier::short(def.name))
}

/// What the upgrade called `name` is for, at a building of `side`.
pub fn research(side: Option<Faction>, name: &str) -> Option<&'static str> {
    find(side, "research", name)
}

/// What the ability called `name` is for, in the hands of one of `side`.
pub fn ability(side: Option<Faction>, name: &str) -> Option<&'static str> {
    find(side, "abilities", name)
}

/// What a power is for: our text, or what the points sheet says of what brings it.
pub fn power(rules: &Rules, side: Faction, power: &Power) -> Option<&'static str> {
    let bought = || Some(rules.science(power.science?).text).filter(|t| !t.is_empty());
    find(Some(side), "powers", power.name).or_else(bought)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use g2_sim::DefId;
    use g2_sim::defs::{AbilityKind, GeneralId};

    use super::*;

    /// The sides whose every entry has a text. Add one here once its texts are written.
    const COMPLETE: [Faction; 1] = [Faction::Aoc];

    /// Everything a player of `side`, under any of its generals or none, can build, train, research or use: its
    /// kind, its name and its text.
    fn reachable(side: Faction) -> BTreeSet<(&'static str, &'static str, Option<&'static str>)> {
        let r = g2_rules::rules();
        let generals = (0..r.generals.len() as u16).map(GeneralId).filter(|&g| r.general(g).faction == side);
        let mut all = BTreeSet::new();
        for general in generals.map(Some).chain([None]) {
            let mut seen: BTreeSet<DefId> = BTreeSet::new();
            let mut open = vec![r.own(general, r.starting_constructor(side))];
            while let Some(id) = open.pop() {
                if !seen.insert(id) {
                    continue;
                }
                let d = r.def(id);
                all.insert(("made", crate::dossier::short(d.name), made(d)));
                for u in d.researches.iter().map(|&u| r.upgrade(u).name) {
                    all.insert(("research", u, research(d.faction, u)));
                }
                for a in d.abilities {
                    all.insert(("abilities", a.name, ability(d.faction, a.name)));
                    if let AbilityKind::Refit { into, .. } | AbilityKind::Drone { drone: into, .. } = a.kind {
                        open.push(r.own(general, into));
                    }
                }
                open.extend(r.offers_for(general, id));
                open.extend(d.comes_with.map(|c| r.own(general, c)));
            }
            for p in r.support_powers(side, general) {
                all.insert(("powers", p.name, find(Some(side), "powers", p.name)));
            }
        }
        all
    }

    /// All that a player of a finished side can reach says what it is for: whoever adds something writes its text.
    #[test]
    fn everything_in_reach_says_what_it_is_for() {
        for side in COMPLETE {
            let all = reachable(side);
            assert!(all.len() > 50, "{side:?}: {}", all.len());
            let bare: Vec<_> = all.iter().filter(|e| e.2.is_none()).map(|e| (e.0, e.1)).collect();
            assert!(bare.is_empty(), "no text in about.toml: {bare:?}");
        }
        // What the other sides still lack: `cargo test -p g2-client says_what_it_is_for -- --nocapture`.
        for side in Faction::ALL.into_iter().filter(|s| !COMPLETE.contains(s)) {
            for kind in ["made", "research", "abilities", "powers"] {
                let bare: Vec<_> =
                    reachable(side).iter().filter(|e| e.0 == kind && e.2.is_none()).map(|e| e.1).collect();
                println!("{side:?}, {kind}: {} without a text: {}", bare.len(), bare.join(", "));
            }
        }
    }

    /// Every text belongs to something in reach, so a renamed thing doesn't leave its text behind; it is short, ends
    /// as a sentence does and leaves the figures to the rules.
    #[test]
    fn every_text_is_used_and_short() {
        let used: BTreeSet<_> = Faction::ALL.iter().flat_map(|&s| reachable(s)).filter_map(|e| e.2).collect();
        for (&(side, kind, name), &text) in texts() {
            let who = format!("{side} {kind} {name}");
            assert!(used.contains(text), "{who}: nothing by that name");
            assert!(text.chars().count() <= 170, "{who}: {} letters", text.chars().count());
            assert!(text.ends_with(['.', '?', '!']), "{who}: no end");
            assert!(!text.contains(|c: char| c.is_ascii_digit()), "{who}: a figure");
        }
    }

    /// A general's own version has its own words if it has its own name, else those of the side's.
    #[test]
    fn a_version_of_the_same_name_has_the_same_text() {
        let r = g2_rules::rules();
        let about = |id| made(r.def(id)).unwrap();
        let own = |general: &str, def| r.own(r.find_general(general), def);
        use g2_rules::ids::{AOC_DOORSTOP, AOC_EAVESDROPPER};
        assert_ne!(own("Open Secret", AOC_DOORSTOP), AOC_DOORSTOP);
        assert_eq!(about(own("Open Secret", AOC_DOORSTOP)), about(AOC_DOORSTOP));
        assert_ne!(about(own("Open Secret", AOC_EAVESDROPPER)), about(AOC_EAVESDROPPER));
    }
}
