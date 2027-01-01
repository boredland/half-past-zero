//! The network lobby behind the menu's NETWORK pages: the open games, hosting one, joining one
//! from the list or by its code, and the game options everyone agrees on before the match.
//!
//! Generals' LAN lobby (`LANAPI.cpp` in EA's GPL release) works the same way once players have
//! met: a host waits for players with its game options open, players change their own seat
//! and accept, and any change the host makes clears every accept. Here they meet in a room on
//! the multiplayer server (`wire.rs`), which also keeps the list of open games.
//!
//! Nothing blocks the frame: the list and the link are looked at once a frame.

use std::path::Path;
use std::time::Duration;

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::platform::time::Instant;
use bevy::prelude::*;
use g2_maps::random::Recipe;
use g2_sim::net::{Chair, Ground, MAX_PLAYERS, Message, PROTOCOL, Seat, build_id};
use g2_sim::{AiLevel, Faction, GeneralId, MapDef, MatchOptions, PlayerId, PlayerSetup, Replay};

use bevy::clipboard::{Clipboard, ClipboardRead};

use crate::menu::{Act, Quick, Screen, Ui};
use crate::net::{COOP_TEAM, Heard, Link, Online};
use crate::rejoin::Return;
use crate::sim::Sim;
use crate::sketch::{Maker, is_random, made};
use crate::wire::{self, Socket};

/// A text field of the lobby pages.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Entry {
    Name,
    Code,
    /// A random map's code, on the page one chooses a map on.
    Map,
}

/// The longest a random map's name can be, which may be pasted whole.
const MAP_LENGTH: usize = 40;

impl Entry {
    /// Whether `c` may be typed here.
    fn takes(self, c: char) -> bool {
        match self {
            Entry::Name => !c.is_control(),
            Entry::Code => c.is_ascii_alphanumeric(),
            Entry::Map => c.is_ascii_alphanumeric() || matches!(c, '-' | ':'),
        }
    }

    /// The longest the text may get.
    fn max(self) -> usize {
        match self {
            Entry::Name => NAME_LENGTH,
            Entry::Code => CODE_LENGTH,
            Entry::Map => MAP_LENGTH,
        }
    }
}

/// What the lobby pages edit: the fields, the picked game, the side this player plays, and
/// the game a host opens with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Form {
    pub name: String,
    pub code: String,
    /// The random map's code while it is typed.
    pub map_code: String,
    /// The next key replaces the text of the field typed in, as if it were selected.
    pub fresh: bool,
    pub typing: Option<Entry>,
    /// The game picked in the list, by its code.
    pub picked: Option<String>,
    /// What the player joins or hosts with.
    pub side: Pick,
    pub start: Option<u8>,
    pub colour: Option<u8>,
    /// What they host a game with.
    pub map: String,
    pub coop: bool,
    pub credits: i64,
    pub options: MatchOptions,
    /// The last thing that went wrong (a refused host, a lost link), shown until the next act.
    pub note: Option<String>,
    /// A match this browser was in when its page went away, and may come back to.
    pub kept: Option<crate::rejoin::Kept>,
}

impl Default for Form {
    fn default() -> Self {
        Form {
            name: default_name(),
            code: String::new(),
            map_code: String::new(),
            fresh: false,
            typing: None,
            picked: None,
            side: Pick::plain(Faction::Eu),
            start: None,
            colour: None,
            map: "Crater Ridge".into(),
            coop: false,
            credits: g2_sim::defs::START_CREDITS,
            options: MatchOptions::default(),
            note: None,
            kept: crate::rejoin::kept(),
        }
    }
}

impl Form {
    pub fn text(&self, e: Entry) -> &str {
        match e {
            Entry::Name => &self.name,
            Entry::Code => &self.code,
            Entry::Map => &self.map_code,
        }
    }

    fn text_mut(&mut self, e: Entry) -> &mut String {
        match e {
            Entry::Name => &mut self.name,
            Entry::Code => &mut self.code,
            Entry::Map => &mut self.map_code,
        }
    }

    /// Puts `typed` into a field, as far as the field takes it.
    pub fn enter(&mut self, e: Entry, typed: &str) {
        let taken = typed.trim().chars().filter(|&c| e.takes(c)).take(e.max());
        *self.text_mut(e) = if e == Entry::Code { taken.collect::<String>().to_uppercase() } else { taken.collect() };
    }

    fn name_or_default(&self) -> String {
        if self.name.trim().is_empty() { default_name() } else { self.name.clone() }
    }
}

/// Carries out the lobby pages' acts. `maps`: every map a game may be hosted on.
pub fn apply(world: &mut World, act: Act, maps: &[String]) {
    let mut ui = world.resource_mut::<Ui>();
    ui.lobby.note = None;
    if !matches!(act, Act::Type(_)) {
        ui.lobby.typing = None;
    }
    let form = ui.lobby.clone();
    if crate::platform::WEB && matches!(act, Act::HostGame | Act::JoinGame | Act::JoinByCode) {
        // Without storage they are asked again next time.
        let _ = crate::platform::write(Path::new(NAME_FILE), form.name_or_default().as_bytes());
    }
    let mut net = world.remove_resource::<Net>().unwrap_or_default();
    if let Net::Hosting(h) = &mut net {
        h.trouble = None;
    }
    let mut note = None;
    match act {
        Act::OpenLobby | Act::LeaveGame => {
            net = Net::Browsing(Discovery::new());
            let mut ui = world.resource_mut::<Ui>();
            if act == Act::OpenLobby {
                // The side the skirmish page last had, as the player left it.
                let own = ui.config.slots[0].clone();
                (ui.lobby.side, ui.lobby.start, ui.lobby.colour) = (own.side, None, own.colour);
                ui.lobby.picked = None;
            }
            ui.screen = Screen::Lobby;
        }
        Act::Rejoin => {
            if let Some(kept) = form.kept {
                net = Net::Returning(Box::new(Return::new(kept)));
                world.resource_mut::<Ui>().screen = Screen::Loading;
            }
        }
        Act::LeaveLobby => {
            net = Net::Idle;
            world.resource_mut::<Ui>().screen = Screen::Main;
        }
        // On a touch screen the browser asks, with its own keyboard.
        Act::Type(Some(e)) if world.get_resource::<crate::touch::Touch>().is_some_and(|t| t.active) => {
            let question = match e {
                Entry::Name => "Your name in the game:",
                Entry::Code => "The code of the game to join:",
                Entry::Map => "The code of the random map:",
            };
            if let Some(typed) = crate::platform::ask(question, form.text(e)) {
                world.resource_mut::<Ui>().lobby.enter(e, &typed);
                if e == Entry::Map {
                    world.resource_mut::<crate::menu::Pending>().0.push(Act::UseMapCode);
                }
            }
        }
        Act::Type(e) => world.resource_mut::<Ui>().lobby.typing = e,
        Act::PickGame(i) => {
            if let Net::Browsing(d) = &net {
                world.resource_mut::<Ui>().lobby.picked = d.games.get(i).map(|g| g.at.code.clone());
            }
        }
        Act::HostGame => {
            let seed = world.resource::<Ui>().config.seed;
            let offer = Offer {
                map: form.map.clone(),
                coop: form.coop,
                seed,
                own: form.side,
                credits: form.credits,
                options: form.options,
            };
            match Host::open(form.name_or_default(), offer) {
                Ok(mut h) => {
                    h.game.rows[0].colour = form.colour;
                    net = Net::Hosting(Box::new(h));
                    world.resource_mut::<Ui>().screen = Screen::NetGame;
                }
                Err(e) => note = Some(e),
            }
        }
        Act::JoinGame | Act::JoinByCode => {
            let code = match (&net, act) {
                (_, Act::JoinByCode) if form.code.chars().count() != CODE_LENGTH => {
                    Err(format!("a game's code has {CODE_LENGTH} letters and digits: the host's page shows it"))
                }
                (_, Act::JoinByCode) => Ok(form.code.to_uppercase()),
                (Net::Browsing(d), _) => match d.games.iter().find(|g| Some(&g.at.code) == form.picked.as_ref()) {
                    Some(g) if !g.compatible => Err("that game runs a different version".to_owned()),
                    Some(g) if !g.at.open() => Err("that game is full".to_owned()),
                    Some(g) => Ok(g.at.code.clone()),
                    None => Err("pick a game in the list first".to_owned()),
                },
                _ => Err("pick a game in the list first".to_owned()),
            };
            match code {
                Ok(code) => {
                    let mut guest = Guest::connect(&code, form.name_or_default(), form.side);
                    guest.seat.colour = form.colour;
                    net = Net::Joined(Box::new(guest));
                    world.resource_mut::<Ui>().screen = Screen::NetGame;
                }
                Err(e) => note = Some(e),
            }
        }
        Act::InviteFriend => {
            if let Net::Hosting(h) = &net
                && let Some(code) = &h.code
            {
                crate::platform::invite(code);
            }
        }
        Act::NetMode(_)
        | Act::NetCredits(_)
        | Act::NetOptions(_)
        | Act::NetDefaults
        | Act::NetQuick(_)
        | Act::NetPlace(..)
        | Act::NetColour(..)
        | Act::NetMap(_)
        | Act::NetRandom(_)
        | Act::NetSide(..)
        | Act::NetSeat(..)
        | Act::NetRowSide(..)
        | Act::NetTeam(..)
        | Act::NetAccept
        | Act::NetStart => {
            let done = match (&mut net, act) {
                (Net::Hosting(h), Act::NetMode(coop)) => h.set_mode(coop),
                (Net::Hosting(h), Act::NetCredits(credits)) => h.change(|g| g.credits = credits),
                (Net::Hosting(h), Act::NetOptions(options)) => h.change(|g| g.options = options),
                (Net::Hosting(h), Act::NetDefaults) => {
                    h.change(|g| (g.credits, g.options) = (g2_sim::defs::START_CREDITS, MatchOptions::default()))
                }
                (Net::Hosting(h), Act::NetQuick(quick)) => h.quick(quick),
                (Net::Hosting(h), Act::NetPlace(i, start)) => h.set_own(i, |p| p.start = start),
                (Net::Hosting(h), Act::NetColour(i, colour)) => h.set_own(i, |p| p.colour = colour),
                (Net::Hosting(h), Act::NetMap(i)) => match maps.get(i) {
                    Some(m) => h.set_map(m),
                    None => Ok(()),
                },
                (Net::Hosting(h), Act::NetRandom(recipe)) => h.set_random(recipe),
                (Net::Hosting(h), Act::NetSide(side)) => h.set_own(0, |p| p.side = side),
                (Net::Hosting(h), Act::NetRowSide(i, side)) => h.set_own(i, |p| p.side = side),
                (Net::Hosting(h), Act::NetSeat(i, fill)) => h.fill(i, fill),
                (Net::Hosting(h), Act::NetTeam(i, team)) => h.set_team(i, team),
                (Net::Hosting(h), Act::NetStart) => h.start(),
                (Net::Joined(g), Act::NetSide(side)) => {
                    g.pick(|seat| {
                        (seat.faction, seat.general, seat.random) = (side.faction, side.general, side.random)
                    });
                    Ok(())
                }
                (Net::Joined(g), Act::NetPlace(_, start)) => {
                    g.pick(|seat| seat.start = start);
                    Ok(())
                }
                (Net::Joined(g), Act::NetColour(_, colour)) => {
                    g.pick(|seat| seat.colour = colour);
                    Ok(())
                }
                (Net::Joined(g), Act::NetAccept) => {
                    g.toggle_ready();
                    Ok(())
                }
                _ => Ok(()),
            };
            let mut ui = world.resource_mut::<Ui>();
            if let Act::NetSide(side) = act {
                ui.lobby.side = side;
            }
            if let Net::Hosting(h) = &net {
                (ui.lobby.map, ui.lobby.coop) = (h.map_name(), h.game.coop);
                (ui.lobby.credits, ui.lobby.options) = (h.game.credits, h.game.options);
            }
            note = done.err();
        }
        _ => unreachable!("not a lobby act: {act:?}"),
    }
    world.resource_mut::<Ui>().lobby.note = note;
    world.insert_resource(net);
}

/// Polls the lobby once a frame: new games, the other players' seats, the match starting (it
/// replaces the world, as the skirmish page's START does) or the session ending.
pub fn poll(world: &mut World) {
    let Some(mut net) = world.get_resource_mut::<Net>() else { return };
    match net.poll() {
        Polled::Quiet => {}
        Polled::Changed => world.resource_mut::<Ui>().set_changed(),
        Polled::Started(sim) => {
            world.insert_resource(Net::Idle);
            world.resource_mut::<Ui>().lobby.kept = None;
            crate::menu::enter(world, *sim, |_| {});
        }
        // Back to the game list, saying why, as Generals' lobby does when a host leaves.
        Polled::Failed(why) => {
            let returning = matches!(*net, Net::Returning(_));
            world.insert_resource(Net::Browsing(Discovery::new()));
            let mut ui = world.resource_mut::<Ui>();
            if returning {
                crate::rejoin::forget();
                ui.lobby.kept = None;
            }
            (ui.map_select, ui.map_draft) = (None, None);
            ui.lobby.note = Some(why);
            ui.screen = Screen::Lobby;
        }
    }
}

/// Whoever opened the page by a hosted game's link (`?join=CODE`) goes straight to that game, once
/// the page's first frames are over: they can take a browser most of a minute, and the host would
/// give up on somebody who joined and then wasn't heard (`DEAD_AFTER`).
pub fn follow_invitation(mut frames: Local<u32>, mut ui: ResMut<Ui>, mut pending: ResMut<crate::menu::Pending>) {
    *frames = frames.saturating_add(1);
    if *frames != 10 {
        return;
    }
    if let Some(code) = crate::platform::invitation() {
        ui.lobby.enter(Entry::Code, &code);
        pending.0.extend([Act::OpenLobby, Act::JoinByCode]);
    }
}

/// Typing into the lobby field being edited: characters it takes, Backspace, Ctrl+V, and Enter or Esc
/// to finish (a click elsewhere finishes too, in `apply`). A map's code is used then, except after Esc.
pub fn type_text(
    mut keys: MessageReader<KeyboardInput>,
    held: Option<Res<ButtonInput<KeyCode>>>,
    mut ui: ResMut<Ui>,
    mut pending: ResMut<crate::menu::Pending>,
    mut clipboard: Option<ResMut<Clipboard>>,
    mut pasting: Local<Option<ClipboardRead>>,
) {
    let Some(entry) = ui.lobby.typing else {
        keys.clear();
        *pasting = None;
        return;
    };
    // A browser hands it over later.
    if let Some(pasted) = pasting.as_mut().and_then(ClipboardRead::poll_result) {
        *pasting = None;
        match pasted {
            Ok(text) => {
                ui.lobby.enter(entry, &text);
                ui.lobby.fresh = false;
            }
            Err(_) if entry == Entry::Map => {
                ui.map_note = Some(Err("The clipboard can't be read here. Type the code instead.".to_owned()));
            }
            Err(_) => {}
        }
    }
    // With AltGr, which Windows reports as Ctrl and Alt, one types characters.
    let command = held.is_some_and(|k| {
        k.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::SuperLeft, KeyCode::SuperRight])
            && !k.pressed(KeyCode::AltRight)
    });
    for k in keys.read().filter(|k| k.state == ButtonState::Pressed) {
        if command {
            if k.key_code == KeyCode::KeyV {
                *pasting = clipboard.as_mut().map(|c| c.fetch_text());
            }
            continue;
        }
        if matches!(k.logical_key, Key::Backspace | Key::Character(_)) && std::mem::take(&mut ui.lobby.fresh) {
            ui.lobby.text_mut(entry).clear();
        }
        if k.logical_key == Key::Enter && entry == Entry::Map {
            pending.0.push(Act::UseMapCode);
            continue;
        }
        let text = ui.lobby.text_mut(entry);
        match &k.logical_key {
            Key::Backspace => {
                text.pop();
            }
            Key::Enter | Key::Escape => ui.lobby.typing = None,
            Key::Character(s) => {
                for c in s.chars().filter(|&c| entry.takes(c)) {
                    if text.chars().count() < entry.max() {
                        text.push(c);
                    }
                }
            }
            Key::Space if entry == Entry::Name && text.chars().count() < entry.max() => text.push(' '),
            _ => {}
        }
    }
}

/// One seat of the game options as drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub kind: Kind,
    pub side: Pick,
    pub team: u8,
    pub start: Option<u8>,
    pub colour: Option<u8>,
    /// The local player's own seat, whose side they can change.
    pub own: bool,
}

/// Who a `Row` is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Free for someone to join.
    Open,
    Computer(AiLevel),
    /// The Onslaught's, playing together.
    Waves,
    /// The host's seat counts as ready, as in Generals.
    Player {
        name: String,
        ready: bool,
    },
}

/// The game as the game options page shows it.
pub struct View {
    pub map: String,
    pub coop: bool,
    pub credits: i64,
    pub options: MatchOptions,
    /// A row a seat, the waves last.
    pub rows: Vec<Row>,
    /// This machine hosts it.
    pub host: bool,
    /// The host may add another seat.
    pub more: bool,
    /// The local player said they are ready, or the match is on its way.
    pub ready: bool,
    /// The random map is still being made on this machine.
    pub making: bool,
    /// What keeps the match from starting for now, and whether waiting doesn't help.
    pub hold: Option<(String, bool)>,
}

impl Net {
    /// The map of the game hosted or joined, once known.
    pub fn offered_map(&self) -> Option<String> {
        match self {
            Net::Hosting(h) => Some(h.map_name()),
            Net::Joined(g) => g.offered.as_ref().map(|o| o.setup.map.clone()),
            _ => None,
        }
    }

    /// Why this machine has no such map, if it can't make it.
    pub fn map_trouble(&self) -> Option<String> {
        match self {
            Net::Joined(g) => g.trouble.clone(),
            _ => None,
        }
    }

    /// The game as it stands, `None` until a joiner has heard from the host.
    pub fn game(&self) -> Option<View> {
        let (setup, chairs, random, you) = match self {
            Net::Hosting(h) => (h.setup(), h.chairs(), h.random(), 0),
            Net::Joined(g) => {
                let o = g.offered.as_ref()?;
                (o.setup.clone(), o.chairs.clone(), o.random, o.you as usize)
            }
            _ => return None,
        };
        let row = |(i, (p, chair)): (usize, (&PlayerSetup, Chair))| Row {
            kind: match (chair, p.ai) {
                (Chair::Taken { name, ready }, _) => Kind::Player { name, ready },
                (_, Some(AiLevel::Onslaught)) => Kind::Waves,
                (_, Some(level)) => Kind::Computer(level),
                (_, None) => Kind::Open,
            },
            side: Pick { faction: p.faction, general: p.general, random: random & (1 << i) != 0 },
            team: p.team,
            start: p.start,
            colour: p.colour,
            own: i == you,
        };
        let mut rows: Vec<Row> = setup.players.iter().zip(chairs).enumerate().map(row).collect();
        // A joiner's own pick shows before the host has answered.
        if let Net::Joined(g) = self
            && let Some(own) = rows.get_mut(you)
        {
            own.side = Pick::of(&g.seat);
        }
        Some(View {
            credits: setup.players[0].starting_credits,
            options: setup.options,
            map: self.offered_map().unwrap_or_default(),
            coop: rows.last().is_some_and(|r| r.kind == Kind::Waves),
            rows,
            host: matches!(self, Net::Hosting(_)),
            more: matches!(self, Net::Hosting(h) if h.game.rows.len() < h.most()),
            ready: match self {
                Net::Hosting(h) => h.starting.is_some(),
                Net::Joined(g) => g.ready(),
                _ => false,
            },
            making: match self {
                Net::Hosting(h) => h.wanted.is_some(),
                Net::Joined(g) => g.making(),
                _ => false,
            },
            hold: match self {
                Net::Hosting(h) => h.trouble.clone().map(|why| (why, true)).or_else(|| h.hold()),
                Net::Joined(g) => g.hold().map(|why| (why, true)),
                _ => None,
            },
        })
    }

    /// The page's system lines: who came and went, while hosting; the connection, joining.
    pub fn log(&self) -> Vec<String> {
        match self {
            Net::Hosting(h) => h.log.clone(),
            Net::Joined(g) => match &g.offered {
                None => vec![format!("Joining game {}...", g.code)],
                Some(o) => vec![format!("Joined {}'s game.", o.host())],
            },
            _ => Vec::new(),
        }
    }
}

/// Generals' `g_lanPlayerNameLength`: 12 characters.
pub const NAME_LENGTH: usize = 12;
/// As `CODE_LENGTH` in `server/protocol.js`.
pub const CODE_LENGTH: usize = 5;
/// A lobby asks for the open games this often.
const ASK_EVERY: Duration = Duration::from_secs(4);

/// Why someone is gone who left by themselves (`Heard::Gone`).
pub const LEFT: &str = "left";

/// This build as the server lists it: only games of the same build can be joined.
fn build() -> String {
    format!("{:x}-{PROTOCOL}", build_id(g2_rules::rules()))
}

/// Where a browser keeps the player's name between visits.
const NAME_FILE: &str = "name";

/// The player name to start with: the one typed before in this browser; else the account's, as Generals takes the login name.
pub fn default_name() -> String {
    if let Ok(name) = crate::platform::read_to_string(Path::new(NAME_FILE))
        && crate::platform::WEB
    {
        return name.chars().take(NAME_LENGTH).collect();
    }
    let name = std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_else(|_| "Player".into());
    name.chars().take(NAME_LENGTH).collect()
}

/// What the lobby is doing: nothing (another page), looking for games, hosting one, or seated
/// in someone else's.
#[derive(Resource, Default)]
pub enum Net {
    #[default]
    Idle,
    Browsing(Discovery),
    Hosting(Box<Host>),
    Joined(Box<Guest>),
    /// On the way back into a match.
    Returning(Box<Return>),
}

/// What a poll brought: nothing to redraw, a change to show, the match starting, or the
/// session ended with a reason.
pub enum Polled {
    Quiet,
    Changed,
    Started(Box<Sim>),
    Failed(String),
}

impl Net {
    pub fn poll(&mut self) -> Polled {
        match self {
            Net::Idle => Polled::Quiet,
            Net::Browsing(d) => {
                if d.poll() {
                    Polled::Changed
                } else {
                    Polled::Quiet
                }
            }
            Net::Hosting(h) => h.poll(),
            Net::Joined(g) => g.poll(),
            Net::Returning(r) => r.poll(),
        }
    }
}

/// An open game in the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub at: wire::Listed,
    /// Same protocol and build as this one, and on a map this one can make: only these can be joined.
    pub compatible: bool,
}

/// The lobby page's game list: asks the server every `ASK_EVERY`.
pub struct Discovery {
    server: wire::Games,
    asked: Option<Instant>,
    /// The server has answered at least once.
    pub answered: bool,
    /// Why the last question got no answer.
    pub trouble: Option<String>,
    pub games: Vec<Found>,
}

impl Discovery {
    pub fn new() -> Discovery {
        Discovery { server: wire::Games, asked: None, answered: false, trouble: None, games: Vec::new() }
    }

    /// Asks again when due and takes in the answer; whether there is something new to show.
    pub fn poll(&mut self) -> bool {
        let now = Instant::now();
        if self.asked.is_none_or(|t| now - t >= ASK_EVERY) {
            self.asked = Some(now);
            self.server.ask();
        }
        let Some(answer) = self.server.poll() else { return false };
        let before = (self.answered, self.trouble.clone(), self.games.clone());
        self.answered = true;
        match answer {
            Ok(list) => {
                let own = build();
                self.trouble = None;
                let known = |map: &str| !is_random(map) || Recipe::named(map).is_ok();
                let found = |at: wire::Listed| Found { compatible: at.build == own && known(&at.map), at };
                self.games = list.into_iter().map(found).collect();
            }
            // The games known stay on the page.
            Err(e) => self.trouble = Some(e),
        }
        before != (self.answered, self.trouble.clone(), self.games.clone())
    }
}

/// The side picked for a seat: a faction and, optionally, one of its generals, as Zero Hour's
/// faction list holds each general; or a random one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pick {
    pub faction: Faction,
    pub general: Option<GeneralId>,
    /// Drawn when the match starts (`lots.rs`), whatever the two above say.
    pub random: bool,
}

impl Pick {
    pub fn plain(faction: Faction) -> Pick {
        Pick { faction, general: None, random: false }
    }

    pub fn random() -> Pick {
        Pick { random: true, ..Pick::plain(Faction::Eu) }
    }

    fn of(seat: &Seat) -> Pick {
        Pick { faction: seat.faction, general: seat.general, random: seat.random }
    }
}

/// What a host opens a game with; every start of the map is a seat then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub map: String,
    pub coop: bool,
    pub seed: u64,
    pub own: Pick,
    pub credits: i64,
    pub options: MatchOptions,
}

/// What the host may do with a seat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    Open,
    Computer(AiLevel),
    /// No seat: it goes.
    Closed,
}

/// The game as its host set it up: the host's own row first.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Game {
    map: String,
    coop: bool,
    credits: i64,
    options: MatchOptions,
    rows: Vec<Place>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Place {
    who: Who,
    side: Pick,
    /// As in `PlayerSetup`; playing together everyone is on `COOP_TEAM` instead.
    team: u8,
    start: Option<u8>,
    colour: Option<u8>,
}

impl Place {
    fn new(who: Who, side: Pick) -> Place {
        Place { who, side, team: 0, start: None, colour: None }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Who {
    Host,
    Open,
    Computer(AiLevel),
    /// The player in that seat of the room. `name` is empty until they said who they are.
    Guest {
        seat: u8,
        name: String,
        ready: Option<u32>,
        /// Of the map offered now, if it is a random one.
        ground: Ground,
    },
}

impl Who {
    fn guest(seat: u8) -> Who {
        Who::Guest { seat, name: String::new(), ready: None, ground: Ground::Pending }
    }
}

impl Game {
    fn add(&mut self, who: Who) {
        let side = Pick::plain(Faction::ALL[self.rows.len() % Faction::ALL.len()]);
        self.rows.push(Place::new(who, side));
    }

    /// Makes the rows fit `most` seats where there were `before`: with every seat in use new ones
    /// are open, and what is too much goes, free seats first and never a player.
    fn fit(&mut self, before: usize, most: usize) -> Result<(), String> {
        if self.rows.len() == before {
            for _ in self.rows.len()..most {
                self.add(Who::Open);
            }
        }
        while self.rows.len() > most {
            let last = |f: fn(&Who) -> bool| self.rows.iter().rposition(|p| f(&p.who));
            let spare = last(|w| *w == Who::Open).or_else(|| last(|w| matches!(w, Who::Computer(_))));
            let Some(spare) = spare else { return Err(format!("There are only {most} seats that way")) };
            self.rows.remove(spare);
        }
        Ok(())
    }

    fn guests(&self) -> impl Iterator<Item = (&str, Ground)> {
        self.rows.iter().filter_map(|p| match &p.who {
            Who::Guest { name, ground, .. } => Some((called(name), *ground)),
            _ => None,
        })
    }

    fn computers(&self) -> usize {
        self.rows.iter().filter(|p| matches!(p.who, Who::Computer(_))).count()
    }

    fn guest(&mut self, seat: u8) -> Option<&mut Place> {
        self.rows.iter_mut().find(|p| matches!(p.who, Who::Guest { seat: s, .. } if s == seat))
    }
}

/// A match on its way: what every guest was sent, and who has it ready.
struct Starting {
    sim: Box<Sim>,
    names: Vec<String>,
    /// The guests' seats, and the players they become.
    seats: Vec<(u8, PlayerId)>,
    joined: Vec<u8>,
    /// Everyone has it: the server was told, and its word starts it.
    told: bool,
}

/// A hosted game.
pub struct Host {
    link: Link,
    /// What others join by, once the server has given one.
    pub code: Option<String>,
    pub name: String,
    game: Game,
    seed: u64,
    map: MapDef,
    /// A random map the host picked, offered to the others once it is made here. Until then the game
    /// stays on the map before.
    wanted: Option<Recipe>,
    maker: Maker,
    /// What went wrong without anybody having pressed anything just now.
    trouble: Option<String>,
    /// Bumped on every change the host makes to the game.
    revision: u32,
    /// The one that brought the map.
    mapped: u32,
    starting: Option<Starting>,
    /// System lines for the page, newest last, as Generals' chat window shows who came and went.
    pub log: Vec<String>,
}

/// The seats a map gives: one a start, and one of the match's players for the waves.
fn seats_of(map: &MapDef, coop: bool) -> usize {
    map.spawns.len().min(MAX_PLAYERS - usize::from(coop))
}

impl Host {
    /// Opens a room for the game; its code comes with a later `poll`.
    pub fn open(name: String, offer: Offer) -> Result<Host, String> {
        let Offer { map: on, coop, credits, options, .. } = offer;
        // A random map that isn't made yet follows.
        let random = is_random(&on).then(|| Recipe::named(&on)).transpose()?;
        let wanted = random.filter(|_| made(&on).is_none());
        let on = if wanted.is_some() { "Crater Ridge".to_owned() } else { on };
        let (map, _) = crate::net::resolve_map(&on)?;
        let mut game = Game { map: on, coop, credits, options, rows: Vec::new() };
        game.rows.push(Place::new(Who::Host, offer.own));
        game.fit(1, seats_of(&map, coop))?;
        // The first free seat as the first faction the host doesn't play.
        if let Some(second) = game.rows.get_mut(1) {
            second.side = Pick::plain(crate::net::wave_faction([offer.own.faction]));
        }
        Ok(Host {
            link: Link::new(Socket::host()),
            code: None,
            name,
            game,
            seed: offer.seed,
            map,
            wanted,
            maker: Maker::default(),
            trouble: None,
            revision: 0,
            mapped: 0,
            starting: None,
            log: Vec::new(),
        })
    }

    /// The most seats this game can have.
    fn most(&self) -> usize {
        seats_of(&self.map, self.game.coop)
    }

    /// Shows everyone the game as it is now: the list, and who is in it.
    fn refresh(&mut self) {
        // Whoever had prepared a match drops it with the new offer.
        self.starting = None;
        let g = &self.game;
        if self.code.is_some() {
            let total = g.rows.iter().filter(|p| !matches!(p.who, Who::Computer(_))).count();
            let (name, map, waves) = (&self.name, &g.map, g.coop as u8);
            self.link.tell(&format!("game\t{name}\t{map}\t{waves}\t{total}\t{}", build()));
        }
        let (setup, chairs, random) = (self.setup(), self.chairs(), self.random());
        for (i, p) in g.rows.iter().enumerate() {
            if let Who::Guest { seat, .. } = p.who {
                let m = Message::Lobby {
                    protocol: PROTOCOL,
                    build: build_id(g2_rules::rules()),
                    setup: setup.clone(),
                    chairs: chairs.clone(),
                    random,
                    you: i as u8,
                    revision: self.revision,
                };
                self.link.send_to(seat, &m);
            }
        }
    }

    /// The map as the host picked it, made or not.
    fn map_name(&self) -> String {
        self.wanted.map_or_else(|| self.game.map.clone(), Recipe::name)
    }

    /// Puts the game on a random map, once that is made (`poll`). Whoever presses for new ones faster
    /// than they are made has the others see the last.
    fn set_random(&mut self, recipe: Recipe) -> Result<(), String> {
        if self.starting.is_some() {
            return Ok(());
        }
        let (people, seats) = (1 + self.game.guests().count(), recipe.starts());
        if people > seats {
            return Err(format!("A random map is for {seats} players, and {people} are here. Close a seat first."));
        }
        self.wanted = Some(recipe).filter(|r| r.name() != self.game.map);
        Ok(())
    }

    /// What keeps a match on a random map from starting, and whether waiting doesn't help: everyone has
    /// to have made the same one.
    fn hold(&self) -> Option<(String, bool)> {
        if self.wanted.is_some() {
            return Some(("The map is still being made.".to_owned(), false));
        }
        if !is_random(&self.game.map) {
            return None;
        }
        let own = Ground::Made(self.map.fingerprint());
        let bad = self.game.guests().find(|&(_, g)| g != own && g != Ground::Pending);
        let (name, ground) = bad.or_else(|| self.game.guests().find(|&(_, g)| g != own))?;
        Some(match ground {
            Ground::Pending => (format!("Waiting for {name} to make the map."), false),
            Ground::Made(_) => {
                (format!("{name}'s game made another map from this code than yours. Choose another map."), true)
            }
            Ground::Impossible => (
                format!("{name}'s game can't make this map: its map generator is another version. Choose another map."),
                true,
            ),
        })
    }

    /// Changes the game: nobody's ready holds any longer, and they see the new offer.
    fn change(&mut self, change: impl FnOnce(&mut Game)) -> Result<(), String> {
        let mut next = self.game.clone();
        change(&mut next);
        if next == self.game || self.starting.is_some() {
            return Ok(());
        }
        let moved = next.map != self.game.map;
        if moved {
            let (map, _) = crate::net::resolve_map(&next.map)?;
            if map.spawns.len() < 2 {
                return Err(format!("{} has {} starts", next.map, map.spawns.len()));
            }
            let free = |g: &Game| g.rows.iter().any(|p| p.who == Who::Open);
            let had_free = free(&next);
            next.fit(self.most(), seats_of(&map, next.coop))?;
            // On so few seats someone must still be able to join.
            if had_free
                && !free(&next)
                && next.guests().next().is_none()
                && let Some(p) = next.rows.iter_mut().rfind(|p| matches!(p.who, Who::Computer(_)))
            {
                p.who = Who::Open;
            }
            match self.game.computers() - next.computers() {
                0 => {}
                gone => self.log.push(format!(
                    "{} has {} seats: {gone} computer player{} had to go.",
                    crate::menu::map_title(&next.map),
                    next.rows.len(),
                    if gone == 1 { "" } else { "s" }
                )),
            }
            for p in &mut next.rows {
                // They were places on the other map.
                p.start = None;
                if let Who::Guest { ground, .. } = &mut p.who {
                    *ground = Ground::Pending;
                }
            }
            (self.map, self.wanted) = (map, None);
        } else {
            next.fit(self.most(), seats_of(&self.map, next.coop))?;
        }
        crate::lots::untangle(next.rows.iter_mut().map(|p| &mut p.start), self.map.spawns.len());
        crate::lots::untangle(next.rows.iter_mut().map(|p| &mut p.colour), crate::models::TEAM_PALETTE.len());
        for p in &self.game.rows {
            if let Who::Guest { seat, name, .. } = &p.who
                && next.guest(*seat).is_none()
            {
                self.link.tell(&format!("kick\t{seat}"));
                self.log.push(format!("You closed {}'s seat.", called(name)));
            }
        }
        self.game = next;
        self.revision += 1;
        if moved {
            self.mapped = self.revision;
        }
        self.refresh();
        Ok(())
    }

    fn set_mode(&mut self, coop: bool) -> Result<(), String> {
        self.change(|g| g.coop = coop)
    }

    fn set_map(&mut self, map: &str) -> Result<(), String> {
        if map == self.game.map {
            self.wanted = None;
        }
        self.change(|g| g.map = map.to_owned())
    }

    /// Side, start or colour of the host's own seat or a computer's; the others pick their own.
    fn set_own(&mut self, i: usize, set: impl FnOnce(&mut Place)) -> Result<(), String> {
        self.change(|g| {
            if let Some(p) = g.rows.get_mut(i).filter(|p| matches!(p.who, Who::Host | Who::Computer(_))) {
                set(p);
            }
        })
    }

    /// Seats or teams for everyone at once.
    fn quick(&mut self, quick: Quick) -> Result<(), String> {
        let mut dice = crate::lots::dice();
        self.change(|g| match quick {
            Quick::Add(level) => {
                for p in g.rows.iter_mut().filter(|p| p.who == Who::Open) {
                    p.who = Who::Computer(level.unwrap_or_else(|| crate::menu::any_level(&mut dice)));
                    p.side = Pick::random();
                }
            }
            Quick::Clear => {
                for p in g.rows.iter_mut().filter(|p| matches!(p.who, Who::Computer(_))) {
                    (p.who, p.start, p.colour) = (Who::Open, None, None);
                }
            }
            Quick::Teams(plan) => {
                let there: Vec<usize> = (0..g.rows.len()).filter(|&i| g.rows[i].who != Who::Open).collect();
                for (nth, &i) in there.iter().enumerate() {
                    let computer = matches!(g.rows[i].who, Who::Computer(_));
                    g.rows[i].team = plan.team(nth, there.len(), computer);
                }
            }
        })
    }

    fn set_team(&mut self, i: usize, team: u8) -> Result<(), String> {
        self.change(|g| {
            if let Some(p) = g.rows.get_mut(i) {
                p.team = team.min(crate::menu::MAX_TEAMS);
            }
        })
    }

    /// Does something with a seat but the host's own; past the last one it is a new one. Whoever
    /// sat there has to go.
    pub(crate) fn fill(&mut self, i: usize, fill: Fill) -> Result<(), String> {
        let more = self.game.rows.len() < self.most();
        self.change(|g| {
            let who = match fill {
                Fill::Open => Who::Open,
                Fill::Computer(level) => Who::Computer(level),
                Fill::Closed if i > 0 && i < g.rows.len() => {
                    g.rows.remove(i);
                    return;
                }
                Fill::Closed => return,
            };
            match g.rows.get_mut(i) {
                Some(p) if i > 0 => p.who = who,
                None if more => g.add(who),
                _ => {}
            }
        })
    }

    /// Who sits where, as `setup` has the players.
    fn chairs(&self) -> Vec<Chair> {
        let chair = |p: &Place| match &p.who {
            Who::Host => Chair::Taken { name: self.name.clone(), ready: true },
            Who::Open => Chair::Open,
            Who::Computer(_) => Chair::Ai,
            Who::Guest { name, ready, .. } => {
                let name = if name.is_empty() { "Joining…".to_owned() } else { name.clone() };
                Chair::Taken { name, ready: *ready == Some(self.revision) }
            }
        };
        self.game.rows.iter().map(chair).chain(self.game.coop.then_some(Chair::Ai)).collect()
    }

    /// The players of `setup` whose side is still to be drawn, a bit each.
    fn random(&self) -> u8 {
        let rows = self.game.rows.iter().enumerate();
        rows.filter(|(_, p)| p.side.random && p.who != Who::Open).fold(0, |all, (i, _)| all | 1 << i)
    }

    /// The match as offered: a player a seat, free ones too, and playing together the waves; a
    /// replay with no commands, as `Lobby` carries it.
    fn setup(&self) -> Replay {
        self.setup_of(|_| true)
    }

    fn setup_of(&self, seated: impl Fn(&Who) -> bool) -> Replay {
        let g = &self.game;
        let player = |p: &Place| {
            let ai = if let Who::Computer(level) = p.who { Some(level) } else { None };
            PlayerSetup {
                faction: p.side.faction,
                starting_credits: g.credits,
                ai,
                general: p.side.general,
                team: if g.coop { COOP_TEAM } else { p.team },
                start: p.start,
                colour: p.colour,
            }
        };
        let mut players: Vec<PlayerSetup> = g.rows.iter().filter(|p| seated(&p.who)).map(player).collect();
        if g.coop {
            let there = g.rows.iter().filter(|p| p.who != Who::Open).map(|p| p.side.faction);
            players.push(crate::net::waves(crate::net::wave_faction(there)));
        }
        Replay {
            map: g.map.clone(),
            map_fingerprint: self.map.fingerprint(),
            seed: self.seed,
            players,
            length_ticks: 0,
            commands: Vec::new(),
            hashes: Vec::new(),
            mission: None,
            options: g.options,
        }
    }

    /// Starts the match, once everyone there is ready: they get `Hello`, and when all their
    /// `Join`s arrived the server's `start` begins it everywhere (`poll`). Free seats stay empty.
    pub fn start(&mut self) -> Result<(), String> {
        if self.starting.is_some() {
            return Ok(());
        }
        let (mut names, mut seats, mut waiting) = (Vec::new(), Vec::new(), Vec::new());
        for p in self.game.rows.iter().filter(|p| p.who != Who::Open) {
            names.push(match &p.who {
                Who::Host => self.name.clone(),
                Who::Guest { seat, name, ready, .. } => {
                    seats.push((*seat, PlayerId(names.len() as u8)));
                    if *ready != Some(self.revision) {
                        waiting.push(called(name));
                    }
                    name.clone()
                }
                _ => String::new(),
            });
        }
        if seats.is_empty() {
            return Err("Nobody has joined yet.".into());
        }
        if let Some((why, _)) = self.hold() {
            return Err(why);
        }
        if !waiting.is_empty() {
            let are = if waiting.len() == 1 { "isn't" } else { "aren't" };
            return Err(format!("{} {are} ready yet.", waiting.join(", ")));
        }
        let mut setup = self.setup_of(|who| *who != Who::Open);
        let there = self.game.rows.iter().filter(|p| p.who != Who::Open);
        let random: Vec<bool> = there.map(|p| p.side.random).collect();
        let mut dice = crate::lots::dice();
        let (people, waves) = setup.players.split_at_mut(random.len());
        crate::lots::draw_sides(people, &random, &mut dice);
        for w in waves {
            w.faction = crate::net::wave_faction(people.iter().map(|p| p.faction));
        }
        crate::lots::draw_starts(&mut setup.players, &self.map, &mut dice);
        names.resize(setup.players.len(), String::new());
        let sim = Box::new(crate::net::match_sim(&setup, PlayerId(0))?);
        for &(seat, you) in &seats {
            let build = build_id(g2_rules::rules());
            self.link.send_to(seat, &Message::Hello { protocol: PROTOCOL, build, setup: setup.clone(), you });
        }
        self.starting = Some(Starting { sim, names, seats, joined: Vec::new(), told: false });
        Ok(())
    }

    fn poll(&mut self) -> Polled {
        let mut changed = false;
        loop {
            match self.link.poll() {
                Ok(None) => break,
                Err(e) => return Polled::Failed(e),
                Ok(Some(Heard::Start)) => {
                    // Only this host's own word has the server say so.
                    let Some(Starting { mut sim, names, .. }) = self.starting.take() else {
                        return Polled::Failed("the match began too early".into());
                    };
                    // The room goes with the match; this one, never opened, is dropped.
                    let link = std::mem::replace(&mut self.link, Link::closed());
                    sim.online = Some(Online::new(link, PlayerId(0), &sim.setup.players, names));
                    return Polled::Started(sim);
                }
                // From here on the server says who is in the match, and `Start` comes first.
                Ok(Some(_)) if self.starting.as_ref().is_some_and(|s| s.told) => {}
                Ok(Some(Heard::Code(code))) => {
                    self.code = Some(code);
                    self.refresh();
                }
                Ok(Some(Heard::Peer(seat))) => match self.game.rows.iter_mut().find(|p| p.who == Who::Open) {
                    Some(p) => {
                        p.who = Who::guest(seat);
                        self.refresh();
                    }
                    // The last free seat was closed while they were on their way.
                    None => self.link.tell(&format!("kick\t{seat}")),
                },
                Ok(Some(Heard::Gone(seat, why))) => self.lose(seat, &why),
                Ok(Some(Heard::Message(from, m))) => self.hear(from, m),
                Ok(Some(Heard::Lost | Heard::Word(_))) => {}
            }
            changed = true;
        }
        if let Some(name) = self.wanted.map(Recipe::name)
            && let Some(done) = self.maker.poll(&name)
        {
            self.trouble = done.and_then(|_| self.set_map(&name)).err();
            // Made or not, there is nothing more to wait for.
            (self.wanted, changed) = (None, true);
        }
        if changed { Polled::Changed } else { Polled::Quiet }
    }

    fn hear(&mut self, from: u8, m: Message) {
        if self.game.guest(from).is_none() {
            return;
        }
        match m {
            Message::Seat(s) => {
                let name: String = s.name.chars().filter(|c| !c.is_control()).take(NAME_LENGTH).collect();
                let name = self.unlike_others(from, name);
                // Whoever was first keeps a start or a colour two want.
                let others = |f: fn(&Place) -> Option<u8>, v: &u8| {
                    let of = |p: &Place| !matches!(p.who, Who::Guest { seat, .. } if seat == from);
                    self.game.rows.iter().filter(|p| of(p)).all(|p| f(p) != Some(*v))
                };
                let start = s.start.filter(|v| (*v as usize) < self.map.spawns.len() && others(|p| p.start, v));
                let colours = crate::models::TEAM_PALETTE.len();
                let colour = s.colour.filter(|v| (*v as usize) < colours && others(|p| p.colour, v));
                let place = self.game.guest(from).expect("just there");
                let before = place.clone();
                (place.side, place.start, place.colour) = (Pick::of(&s), start, colour);
                // What they made for the map before says nothing about this one.
                let ground = if s.seen >= self.mapped { s.ground } else { Ground::Pending };
                place.who = Who::Guest { seat: from, name: name.clone(), ready: s.ready, ground };
                if let Err(e) = self.setup().check(&self.map, g2_rules::rules()) {
                    // A seat this build can't play (a mod's general): the old one stays.
                    self.log.push(format!("{} picked a seat this game can't use: {e}", called(&name)));
                    *self.game.guest(from).expect("just there") = before;
                } else if matches!(&before.who, Who::Guest { name: old, .. } if *old != name) {
                    self.log.push(format!("{} joined.", called(&name)));
                }
                self.refresh();
            }
            Message::Join { protocol, build } => {
                if protocol != PROTOCOL || build != build_id(g2_rules::rules()) {
                    return self.lose(from, "runs a different game version");
                }
                // One for a start called off since is of no use.
                let Some(s) = &mut self.starting else { return };
                if !s.joined.contains(&from) {
                    s.joined.push(from);
                }
                if s.seats.iter().all(|(seat, _)| s.joined.contains(seat)) {
                    let players: String = s.seats.iter().map(|(seat, p)| format!(",{seat}:{}", p.0)).collect();
                    self.link.tell(&format!("started\t0:0{players}"));
                    s.told = true;
                }
            }
            _ => self.lose(from, "sent something no lobby knows"),
        }
    }

    /// Everyone who never typed a name has the same: from the second on they get a number.
    fn unlike_others(&self, seat: u8, name: String) -> String {
        let taken = |n: &str| {
            let of = |p: &Place| matches!(&p.who, Who::Guest { seat: s, name, .. } if *s != seat && name == n);
            self.name == n || self.game.rows.iter().any(of)
        };
        let numbered = |k: usize| match k {
            1 => name.clone(),
            _ => format!("{} {k}", name.chars().take(NAME_LENGTH - 2).collect::<String>()),
        };
        (1..=MAX_PLAYERS).map(numbered).find(|n| !taken(n)).unwrap_or(name.clone())
    }

    /// Someone is gone, or has to go; their seat is free again.
    fn lose(&mut self, seat: u8, why: &str) {
        let Some(place) = self.game.guest(seat) else { return };
        let Who::Guest { name, .. } = std::mem::replace(&mut place.who, Who::Open) else { return };
        (place.start, place.colour) = (None, None);
        // Someone else may have the seat already when they left by themselves.
        if why != LEFT {
            self.link.tell(&format!("kick\t{seat}"));
        }
        self.log.push(format!("{} {why}.", called(&name)));
        self.refresh();
    }
}

fn called(name: &str) -> &str {
    if name.is_empty() { "Someone" } else { name }
}

/// The offer as a joiner last received it.
#[derive(Clone, Debug)]
pub struct Offered {
    setup: Replay,
    chairs: Vec<Chair>,
    random: u8,
    you: u8,
    revision: u32,
}

impl Offered {
    fn host(&self) -> &str {
        match self.chairs.first() {
            Some(Chair::Taken { name, .. }) => name,
            _ => "the host",
        }
    }

    /// Whether it can be shown: a chair a player, and only generals there are.
    fn sound(&self) -> bool {
        let players = &self.setup.players;
        let known = |p: &PlayerSetup| {
            p.general.is_none_or(|g| {
                g2_rules::rules().generals.get(g.0 as usize).is_some_and(|general| general.faction == p.faction)
            })
        };
        !players.is_empty()
            && players.len() == self.chairs.len()
            && players.len() <= MAX_PLAYERS
            && matches!(self.chairs.get(self.you as usize), Some(Chair::Taken { .. }))
            && players.iter().all(known)
    }

    /// The names of those who play when the match starts, free seats left out.
    fn names(&self, players: usize) -> Vec<String> {
        let name = |c: &Chair| match c {
            Chair::Open => None,
            Chair::Ai => Some(String::new()),
            Chair::Taken { name, .. } => Some(name.clone()),
        };
        let mut names: Vec<String> = self.chairs.iter().filter_map(name).collect();
        names.resize(players, String::new());
        names
    }
}

/// Seated in someone else's game.
pub struct Guest {
    pub code: String,
    link: Link,
    offered: Option<Offered>,
    seat: Seat,
    /// The match the host is about to start, until the server says it began.
    prepared: Option<Box<Sim>>,
    maker: Maker,
    /// Why the map offered can't be made here.
    trouble: Option<String>,
}

impl Guest {
    /// Joins the game with `code`; what comes of it comes with later polls.
    pub fn connect(code: &str, name: String, pick: Pick) -> Guest {
        let Pick { faction, general, random } = pick;
        let seat = Seat {
            name,
            faction,
            general,
            random,
            start: None,
            colour: None,
            ready: None,
            seen: 0,
            ground: Ground::Pending,
        };
        let link = Link::new(Socket::join(code));
        let (offered, prepared, maker, trouble) = (None, None, Maker::default(), None);
        Guest { code: code.to_owned(), link, offered, seat, prepared, maker, trouble }
    }

    /// The random map offered, if it is one.
    fn random(&self) -> Option<&Replay> {
        self.offered.as_ref().map(|o| &o.setup).filter(|s| is_random(&s.map))
    }

    /// The random map offered is still being made here.
    fn making(&self) -> bool {
        self.random().is_some() && self.seat.ground == Ground::Pending
    }

    /// Why this machine can't play on the map offered.
    fn hold(&self) -> Option<String> {
        let setup = self.random()?;
        let host = self.offered.as_ref().map_or("the host", Offered::host);
        match self.seat.ground {
            Ground::Impossible => {
                let why = self.trouble.as_deref().unwrap_or("This map can't be made here.");
                Some(format!("{why} {host} has to choose another map."))
            }
            Ground::Made(print) if print != setup.map_fingerprint => Some(format!(
                "Your game made another map from this code than {host}'s. {host} has to choose another map."
            )),
            _ => None,
        }
    }

    /// Whether the offer as it stands is accepted.
    pub fn ready(&self) -> bool {
        self.offered.as_ref().is_some_and(|o| self.seat.ready == Some(o.revision))
    }

    /// Accepts the offer as it stands, or takes the accept back.
    pub fn toggle_ready(&mut self) {
        if self.making() || self.hold().is_some() {
            return;
        }
        self.seat.ready = match (&self.offered, self.ready()) {
            (Some(o), false) => Some(o.revision),
            _ => None,
        };
        self.send_seat();
    }

    /// Something else for the own seat: the accept goes with it, as in Generals.
    fn pick(&mut self, change: impl FnOnce(&mut Seat)) {
        change(&mut self.seat);
        self.seat.ready = None;
        self.send_seat();
    }

    fn send_seat(&self) {
        self.link.send_to(0, &Message::Seat(self.seat.clone()));
    }

    fn poll(&mut self) -> Polled {
        let mut changed = false;
        let other_version = || Polled::Failed("the host runs a different game version".into());
        loop {
            match self.link.poll() {
                Ok(None) => break,
                Err(e) => return Polled::Failed(e),
                Ok(Some(Heard::Peer(_))) => self.send_seat(),
                Ok(Some(Heard::Gone(_, why))) => return Polled::Failed(format!("the host {why}")),
                Ok(Some(Heard::Start)) => {
                    let link = std::mem::replace(&mut self.link, Link::closed());
                    let Some(mut sim) = self.prepared.take() else {
                        link.tell("leave");
                        return Polled::Failed("the match began without you".into());
                    };
                    let players = &sim.setup.players;
                    let names = self.offered.as_ref().map_or_else(Vec::new, |o| o.names(players.len()));
                    sim.online = Some(Online::new(link, sim.local, players, names));
                    return Polled::Started(sim);
                }
                Ok(Some(Heard::Message(
                    _,
                    Message::Lobby { protocol, build, setup, mut chairs, random, you, revision },
                ))) => {
                    if protocol != PROTOCOL || build != build_id(g2_rules::rules()) {
                        return other_version();
                    }
                    for c in &mut chairs {
                        if let Chair::Taken { name, .. } = c {
                            *name = name.chars().filter(|c| !c.is_control()).take(NAME_LENGTH).collect();
                        }
                    }
                    let offered = Offered { setup, chairs, random, you, revision };
                    if !offered.sound() {
                        return Polled::Failed("the host offered a game this one can't show".into());
                    }
                    if offered.revision != self.seat.seen || self.offered.is_none() {
                        (self.seat.seen, self.seat.ground, self.trouble) = (offered.revision, Ground::Pending, None);
                    }
                    (self.offered, self.prepared, changed) = (Some(offered), None, true);
                }
                Ok(Some(Heard::Message(_, Message::Hello { protocol, build, setup, you }))) => {
                    if protocol != PROTOCOL || build != build_id(g2_rules::rules()) {
                        return other_version();
                    }
                    match crate::net::match_sim(&setup, you) {
                        Ok(sim) => self.prepared = Some(Box::new(sim)),
                        // Closing the link tells the host this machine can't play it.
                        Err(e) => return Polled::Failed(e),
                    }
                    crate::net::accept(&self.link);
                }
                Ok(Some(Heard::Message(_, m))) => {
                    return Polled::Failed(format!("the host sent {m:?} in the lobby"));
                }
                Ok(Some(Heard::Code(_) | Heard::Lost | Heard::Word(_))) => {}
            }
        }
        if let Some(map) = self.random().filter(|_| self.making()).map(|s| s.map.clone())
            && let Some(done) = self.maker.poll(&map)
        {
            self.seat.ground = match done {
                Ok(file) => Ground::Made(file.to_map_def(&map).fingerprint()),
                Err(why) => {
                    self.trouble = Some(why);
                    Ground::Impossible
                }
            };
            self.send_seat();
            changed = true;
        }
        if changed { Polled::Changed } else { Polled::Quiet }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use g2_sim::{Fog, Superweapons};

    impl Host {
        /// The guests by name, and whether they are ready.
        pub(crate) fn guests(&self) -> Vec<(String, bool)> {
            let guest = |p: &'_ Place| match &p.who {
                Who::Guest { name, ready, .. } if !name.is_empty() => {
                    Some((name.clone(), *ready == Some(self.revision)))
                }
                _ => None,
            };
            self.game.rows.iter().filter_map(guest).collect()
        }

        fn all_ready(&self) -> bool {
            let guests = self.guests();
            !guests.is_empty() && guests.iter().all(|g| g.1)
        }
    }

    /// A map with eight starts, among those there are here.
    pub(crate) fn wide_map() -> String {
        let maps = g2_maps::skirmish_maps(&g2_maps::vendored_root());
        maps.iter().find(|m| m.starts == 8).expect("a map for eight").name.clone()
    }

    fn host(map: &str, coop: bool) -> Host {
        let own = Pick::plain(Faction::Eu);
        let offer = Offer { map: map.into(), coop, seed: 4, own, credits: 10_000, options: MatchOptions::default() };
        let mut host = Host::open("Hoster".into(), offer).unwrap();
        host.poll();
        host
    }

    fn join(host: &Host, name: &str) -> Guest {
        Guest::connect(host.code.as_ref().unwrap(), name.into(), Pick::plain(Faction::Apa))
    }

    /// How long something may take on a busy machine: starting a match alone is seconds of work there.
    const PATIENCE: Duration = Duration::from_secs(60);

    /// Polls everyone until `done` holds, as menus would frame by frame.
    fn until(host: &mut Host, guests: &mut [&mut Guest], what: &str, done: impl Fn(&Host, &[&mut Guest]) -> bool) {
        let started = Instant::now();
        while !done(host, guests) {
            assert!(started.elapsed() < PATIENCE, "never {what}");
            for p in std::iter::once(host.poll()).chain(guests.iter_mut().map(|g| g.poll())) {
                match p {
                    Polled::Quiet | Polled::Changed => {}
                    Polled::Started(_) => panic!("started while waiting for {what}"),
                    Polled::Failed(e) => panic!("while waiting for {what}: {e}"),
                }
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn seated(h: &Host, guests: &[&mut Guest]) -> bool {
        h.guests().len() == guests.len() && guests.iter().all(|g| g.offered.is_some())
    }

    /// Everyone's match, once all have it.
    fn all_start(host: &mut Host, guests: &mut [&mut Guest]) -> Vec<Sim> {
        let mut sims: Vec<Option<Box<Sim>>> = (0..=guests.len()).map(|_| None).collect();
        let started = Instant::now();
        while sims.iter().any(Option::is_none) {
            assert!(started.elapsed() < PATIENCE, "never started");
            for (i, p) in std::iter::once(host.poll()).chain(guests.iter_mut().map(|g| g.poll())).enumerate() {
                match p {
                    Polled::Started(sim) => sims[i] = Some(sim),
                    Polled::Failed(e) => panic!("{i}: {e}"),
                    _ => {}
                }
            }
        }
        sims.into_iter().map(|s| *s.unwrap()).collect()
    }

    fn failed(g: &mut Guest) -> String {
        let started = Instant::now();
        loop {
            if let Polled::Failed(why) = g.poll() {
                return why;
            }
            assert!(started.elapsed() < Duration::from_secs(5), "not refused");
        }
    }

    fn roll(host: &mut Host, seed: u64) -> String {
        host.set_random(Recipe::new(seed)).unwrap();
        Recipe::new(seed).name()
    }

    /// Polls until every guest has made the map the host has, and says so; then all get ready.
    fn same_map(host: &mut Host, guests: &mut [&mut Guest], map: &str) {
        until(host, guests, "the same map", |h, g| {
            let theirs = |g: &&mut Guest| g.offered.as_ref().is_some_and(|o| o.setup.map == map);
            h.game.map == map && h.hold().is_none() && seated(h, g) && g.iter().all(theirs)
        });
        guests.iter_mut().for_each(|g| g.toggle_ready());
        until(host, guests, "ready", |h, _| h.all_ready());
    }

    /// A host who rolls faster than maps are made has the guest see the last one. Each makes it from its
    /// name alone; the match waits for both and is the same.
    #[test]
    fn a_rolled_map_is_played_by_both() {
        let mut host = host("Crater Ridge", false);
        let mut guest = join(&host, "Ada");
        until(&mut host, &mut [&mut guest], "seated", seated);
        guest.toggle_ready();
        until(&mut host, &mut [&mut guest], "ready", |h, _| h.all_ready());
        let map = (101..=110).map(|seed| roll(&mut host, seed)).last().unwrap();
        assert_eq!((host.map_name(), host.game.map.as_str()), (map.clone(), "Crater Ridge"));
        assert!(host.start().is_err_and(|e| e.contains("still being made")), "on the map before");
        same_map(&mut host, &mut [&mut guest], &map);
        assert_eq!(guest.offered.as_ref().unwrap().setup.map, map);
        // One who comes later, with the map long there.
        drop(guest);
        until(&mut host, &mut [], "left", |h, _| h.guests().is_empty());
        let mut guest = join(&host, "Bo");
        same_map(&mut host, &mut [&mut guest], &map);
        host.start().unwrap();
        let sims = all_start(&mut host, &mut [&mut guest]);
        assert!(sims.iter().all(|s| s.setup.map.name == map && s.source.is_some()));
        assert_eq!(sims[0].setup.map.fingerprint(), sims[1].setup.map.fingerprint());
        assert_eq!(sims[0].world.state_hash(), sims[1].world.state_hash());
    }

    /// With three there the host is told why there is no random map, and everyone stays. Computers go, with
    /// a word, and while nobody has come a seat stays free.
    #[test]
    fn a_random_map_throws_nobody_out() {
        let wide = wide_map();
        let mut h = host(&wide, false);
        let (mut a, mut b) = (join(&h, "Ada"), join(&h, "Bo"));
        until(&mut h, &mut [&mut a, &mut b], "seated", seated);
        let why = h.set_random(Recipe::new(7)).unwrap_err();
        assert_eq!(why, "A random map is for 2 players, and 3 are here. Close a seat first.");
        assert_eq!((h.map_name(), h.guests().len()), (wide.clone(), 2));
        // Someone who comes while it is made doesn't lose their seat either.
        drop(b);
        until(&mut h, &mut [&mut a], "one gone", |h, _| h.guests().len() == 1);
        h.set_random(Recipe::new(901)).unwrap();
        h.game.rows.iter_mut().find(|p| p.who == Who::Open).unwrap().who = Who::guest(7);
        until(&mut h, &mut [&mut a], "told", |h, _| h.trouble.is_some());
        assert_eq!((h.map_name(), h.game.guests().count()), (wide.clone(), 2));

        let mut h = host(&wide, false);
        for seat in 1..4 {
            h.fill(seat, Fill::Computer(AiLevel::Easy)).unwrap();
        }
        let map = roll(&mut h, 7);
        until(&mut h, &mut [], "made", |h, _| h.game.map == map);
        assert_eq!(h.game.rows.iter().map(|p| p.who.clone()).collect::<Vec<_>>(), [Who::Host, Who::Open]);
        assert!(h.log.last().unwrap().ends_with("has 2 seats: 3 computer players had to go."), "{:?}", h.log);
    }

    /// Two machines that make different maps of one code, or of which one can't make it at all, don't start;
    /// the host hears whose it is, the guest why, and both stay.
    #[test]
    fn maps_that_differ_stop_the_start() {
        let mut host = host("Crater Ridge", false);
        let mut guest = join(&host, "Ada");
        let map = roll(&mut host, 7);
        same_map(&mut host, &mut [&mut guest], &map);

        host.map.width += g2_sim::Fx::from_int(1);
        host.refresh();
        until(&mut host, &mut [&mut guest], "offered", |_, g| g[0].hold().is_some());
        assert!(guest.hold().unwrap().starts_with("Your game made another map from this code than Hoster's."));
        let why = host.start().unwrap_err();
        assert!(why.starts_with("Ada's game made another map from this code than yours."), "{why}");
        host.map.width -= g2_sim::Fx::from_int(1);

        // As a host with the next version of the generator offers it, then one who sends nonsense.
        for (name, says) in [
            ("random:3:7:400:2", "This game has version 2"),
            ("random:2:99999999999999999999999:400:2", "no number"),
            ("random:", "expected"),
            ("random:2:07:400:2", "oddly written"),
            ("random:2:7:400:8", "2 players"),
        ] {
            (host.game.map, host.revision, host.mapped) = (name.to_owned(), host.revision + 1, host.revision + 1);
            host.game.rows[1].who = Who::guest(1);
            host.refresh();
            until(&mut host, &mut [&mut guest], "refused", |h, _| {
                h.game.guests().all(|(_, g)| g == Ground::Impossible)
            });
            let why = guest.hold().unwrap();
            assert!(why.contains(says) && why.ends_with("Hoster has to choose another map."), "{why}");
            guest.toggle_ready();
            assert!(!guest.ready());
            assert!(host.start().unwrap_err().starts_with("Ada's game can't make this map"));
        }
        let map = roll(&mut host, 8);
        same_map(&mut host, &mut [&mut guest], &map);
    }

    /// A page from before random maps went online and one of today tell each other so, as the host's offer
    /// still reads the same.
    #[test]
    fn the_offer_still_begins_with_the_version() {
        let host = host("Crater Ridge", false);
        let m = Message::Lobby {
            protocol: PROTOCOL,
            build: 1,
            setup: host.setup(),
            chairs: host.chairs(),
            random: 0,
            you: 1,
            revision: 0,
        };
        let bytes = m.encode();
        assert_eq!((bytes[0], &bytes[1..3]), (3, &PROTOCOL.to_le_bytes()[..]));
        let mut old = bytes.clone();
        old[1..3].copy_from_slice(&14u16.to_le_bytes());
        assert!(matches!(Message::decode(&old), Ok(Message::Lobby { protocol: 14, .. })));
    }

    /// Two together against the Onslaught on a random map.
    pub(crate) fn two_together() -> Vec<Sim> {
        let mut host = host("Crater Ridge", true);
        let map = roll(&mut host, 7);
        let mut guest = join(&host, "Ada");
        same_map(&mut host, &mut [&mut guest], &map);
        host.start().unwrap();
        all_start(&mut host, &mut [&mut guest])
    }

    /// The list shows a hosted game with its map and mode, and how many are there of how many;
    /// it goes when the host does.
    #[test]
    fn a_lobby_finds_a_hosted_game() {
        let host = host("Crater Ridge", true);
        let code = host.code.clone().expect("a code");
        let mut d = Discovery::new();
        let mut look = || {
            d.poll();
            d.games.iter().find(|g| g.at.code == code).cloned()
        };
        let g = look().expect("listed");
        assert_eq!(
            (g.at.name.as_str(), g.at.map.as_str(), g.at.waves, g.at.taken, g.at.total, g.compatible),
            ("Hoster", "Crater Ridge", true, 1, 2, true)
        );
        let guest = join(&host, "Joiner");
        assert!(!look().expect("still listed").at.open(), "its seat is taken");
        drop(guest);
        assert!(look().expect("still listed").at.open(), "and free again");
        drop(host);
        assert_eq!(look(), None);
    }

    /// Codes no game has, and games with every seat taken, end the attempt with a reason; a
    /// joiner who leaves frees the seat for the next, and a host who leaves ends the joiner's.
    #[test]
    fn seats_are_refused_freed_and_closed() {
        let mut host = host("Crater Ridge", false);
        assert_eq!(failed(&mut Guest::connect("NONE1", "Lost".into(), Pick::plain(Faction::Eu))), "no such game");
        let mut first = join(&host, "First");
        until(&mut host, &mut [&mut first], "seated", seated);
        assert_eq!(failed(&mut join(&host, "Late")), "that game is full");
        drop(first);
        host.poll();
        assert!(host.guests().is_empty());
        let mut second = join(&host, "Second");
        until(&mut host, &mut [&mut second], "seated", seated);
        assert_eq!(host.guests(), [("Second".into(), false)]);
        drop(host);
        assert_eq!(failed(&mut second), "the host left");
    }

    /// The host's change clears the joiner's accept; the joiner's pick reaches the host's
    /// match; only an accepted game starts, and then both sides hold the same co-op match.
    #[test]
    fn accepting_and_starting_a_coop_game() {
        let mut host = host("Crater Ridge", false);
        let mut guest = join(&host, "Joiner");
        until(&mut host, &mut [&mut guest], "seated", seated);
        assert_eq!(host.setup().players[1].faction, Faction::Apa);
        assert_eq!(host.start(), Err("Joiner isn't ready yet.".into()));
        guest.toggle_ready();
        until(&mut host, &mut [&mut guest], "accepted", |h, _| h.all_ready());
        let options = MatchOptions { outages: false, superweapons: Superweapons::One, fog: Fog::Off, speed: 150 };
        host.change(|g| (g.coop, g.options, g.credits) = (true, options, 20_000)).unwrap();
        until(&mut host, &mut [&mut guest], "the new offer", |_, g| g[0].offered.as_ref().unwrap().revision == 1);
        assert!(!host.all_ready() && !guest.ready(), "the change cleared the accept");
        guest.toggle_ready();
        until(&mut host, &mut [&mut guest], "accepted again", |h, _| h.all_ready());
        host.start().unwrap();
        let sims = all_start(&mut host, &mut [&mut guest]);
        let [a, b] = sims.as_slice() else { unreachable!() };
        assert_eq!(a.setup.players, b.setup.players);
        assert_eq!((a.setup.options, b.setup.options), (options, options), "as the host set it");
        assert!(!a.fog && !b.fog);
        assert_eq!(b.world.player(PlayerId(1)).credits, 20_000);
        assert_eq!(a.setup.players.len(), 3);
        assert_eq!((a.local, b.local), (PlayerId(0), PlayerId(1)));
        assert!(a.world.allied(PlayerId(0), PlayerId(1)) && !a.world.allied(PlayerId(0), PlayerId(2)));
        assert_eq!(a.world.state_hash(), b.world.state_hash());
    }

    /// Three people and a computer in teams, with a seat closed, one never taken and one player
    /// sent away: everyone plays the player their row was, and all hold the same match.
    #[test]
    fn more_than_two_start_a_match_in_teams() {
        let mut host = host(&wide_map(), false);
        assert_eq!(host.game.rows.len(), 8, "a seat a start");
        host.fill(1, Fill::Computer(AiLevel::Hard)).unwrap();
        host.fill(7, Fill::Closed).unwrap();
        let [mut a, mut b, mut c] = ["Ada", "Bo", "Cy"].map(|n| join(&host, n));
        until(&mut host, &mut [&mut a, &mut b, &mut c], "seated", seated);
        assert_eq!(host.guests().iter().map(|g| g.0.clone()).collect::<Vec<_>>(), ["Ada", "Bo", "Cy"]);
        // Ada is row 2, Bo 3, Cy 4.
        host.fill(2, Fill::Open).unwrap();
        assert_eq!(failed(&mut a), "the host closed your seat");
        until(&mut host, &mut [&mut b, &mut c], "seated", seated);
        for (i, team) in [(0, 1), (1, 1), (3, 2), (4, 2)] {
            host.set_team(i, team).unwrap();
        }
        host.set_own(1, |p| p.side = Pick::plain(Faction::Gla)).unwrap();
        host.set_own(3, |p| p.side = Pick::plain(Faction::Gla)).unwrap();
        let last = host.revision;
        until(&mut host, &mut [&mut b, &mut c], "the offer", |_, g| {
            g.iter().all(|g| g.offered.as_ref().unwrap().revision == last)
        });
        b.toggle_ready();
        until(&mut host, &mut [&mut b, &mut c], "one ready", |h, _| h.guests()[0].1);
        assert_eq!(host.start(), Err("Cy isn't ready yet.".into()));
        c.toggle_ready();
        until(&mut host, &mut [&mut b, &mut c], "ready", |h, _| h.all_ready());
        host.start().unwrap();
        let sims = all_start(&mut host, &mut [&mut b, &mut c]);
        assert_eq!(sims.iter().map(|s| s.local.0).collect::<Vec<_>>(), [0, 2, 3]);
        for s in &sims {
            let players: Vec<_> = s.setup.players.iter().map(|p| (p.faction, p.ai, p.team)).collect();
            assert_eq!(
                players,
                [
                    (Faction::Eu, None, 1),
                    (Faction::Gla, Some(AiLevel::Hard), 1),
                    (Faction::Apa, None, 2),
                    (Faction::Apa, None, 2)
                ]
            );
            assert_eq!(s.world.state_hash(), sims[0].world.state_hash());
        }
    }

    /// A guest gets the start and the colour nobody else has, and a random side only when the match
    /// starts; everyone then has the same.
    #[test]
    fn picks_and_random_sides_reach_everyone() {
        let mut host = host(&wide_map(), false);
        let (mut a, mut b) = (join(&host, "Ada"), join(&host, "Bo"));
        until(&mut host, &mut [&mut a, &mut b], "seated", seated);
        host.set_own(0, |p| (p.start, p.colour) = (Some(5), Some(7))).unwrap();
        a.pick(|s| (s.start, s.colour, s.random) = (Some(2), Some(7), true));
        until(&mut host, &mut [&mut a, &mut b], "picked", |h, _| h.game.rows[1].start == Some(2));
        assert_eq!(host.game.rows[1].colour, None, "the host has it");
        b.pick(|s| (s.start, s.colour) = (Some(2), Some(4)));
        until(&mut host, &mut [&mut a, &mut b], "picked", |h, _| h.game.rows[2].colour == Some(4));
        assert_eq!(host.game.rows[2].start, None, "Ada has it");
        assert_eq!(host.random(), 0b10);
        host.quick(Quick::Add(None)).unwrap();
        assert!(host.game.rows[3..].iter().all(|p| matches!(p.who, Who::Computer(_)) && p.side.random));
        host.quick(Quick::Clear).unwrap();
        let last = host.revision;
        until(&mut host, &mut [&mut a, &mut b], "the offer", |_, g| {
            g.iter().all(|g| g.offered.as_ref().is_some_and(|o| o.revision == last && o.random == 0b10))
        });
        a.toggle_ready();
        b.toggle_ready();
        until(&mut host, &mut [&mut a, &mut b], "ready", |h, _| h.all_ready());
        host.start().unwrap();
        let sims = all_start(&mut host, &mut [&mut a, &mut b]);
        let players = &sims[0].setup.players;
        assert_eq!((players[0].start, players[1].start), (Some(5), Some(2)));
        assert!(players[2].start.is_some(), "drawn");
        assert_eq!((players[0].colour, players[2].colour), (Some(7), Some(4)));
        for s in &sims {
            assert_eq!(&s.setup.players, players);
            assert_eq!(s.world.state_hash(), sims[0].world.state_hash());
        }
    }

    /// A match of three people, each alone, straight from the lobby.
    pub(crate) fn three() -> Vec<Sim> {
        let mut host = host(&wide_map(), false);
        let (mut a, mut b) = (join(&host, "Ada"), join(&host, "Bo"));
        until(&mut host, &mut [&mut a, &mut b], "seated", seated);
        a.toggle_ready();
        b.toggle_ready();
        until(&mut host, &mut [&mut a, &mut b], "ready", |h, _| h.all_ready());
        host.start().unwrap();
        all_start(&mut host, &mut [&mut a, &mut b])
    }

    /// People of the same name are told apart by a number, which stays theirs.
    #[test]
    fn names_are_told_apart() {
        let mut host = host(&wide_map(), false);
        let [mut a, mut b, mut c] = ["Hoster", "Hoster", "Bo"].map(|n| join(&host, n));
        until(&mut host, &mut [&mut a, &mut b, &mut c], "seated", seated);
        a.toggle_ready();
        until(&mut host, &mut [&mut a, &mut b, &mut c], "ready", |h, _| h.guests()[0].1);
        let names: Vec<_> = host.guests().into_iter().map(|g| g.0).collect();
        assert_eq!(names, ["Hoster 2", "Hoster 3", "Bo"]);
        assert_eq!(host.log, ["Hoster 2 joined.", "Hoster 3 joined.", "Bo joined."]);
    }

    /// Someone who goes while the match is being prepared calls it off: the others are back in
    /// the lobby, and can start without them.
    #[test]
    fn leaving_while_it_starts_calls_it_off() {
        let mut host = host(&wide_map(), false);
        let (mut a, mut b) = (join(&host, "Ada"), join(&host, "Bo"));
        until(&mut host, &mut [&mut a, &mut b], "seated", seated);
        a.toggle_ready();
        b.toggle_ready();
        until(&mut host, &mut [&mut a, &mut b], "ready", |h, _| h.all_ready());
        host.start().unwrap();
        until(&mut host, &mut [&mut a], "prepared", |_, g| g[0].prepared.is_some());
        drop(b);
        until(&mut host, &mut [&mut a], "called off", |h, g| h.starting.is_none() && g[0].prepared.is_none());
        assert_eq!(host.log.last().unwrap(), "Bo left.");
        assert_eq!(host.guests(), [("Ada".into(), true)], "nothing the host changed");
        host.start().unwrap();
        assert_eq!(all_start(&mut host, &mut [&mut a])[1].setup.players.len(), 2);
    }

    /// Seats follow the map and the mode: every start is one, less one of eight for the waves,
    /// and no player loses theirs to a smaller map.
    #[test]
    fn seats_follow_the_map() {
        let wide = wide_map();
        let mut host = host("Crater Ridge", false);
        assert_eq!(host.game.rows.len(), 2);
        host.set_map(&wide).unwrap();
        assert_eq!(host.game.rows.len(), 8);
        host.set_mode(true).unwrap();
        assert_eq!((host.game.rows.len(), host.setup().players.len()), (7, 8));
        host.fill(1, Fill::Computer(AiLevel::Easy)).unwrap();
        let (mut a, mut b) = (join(&host, "Ada"), join(&host, "Bo"));
        until(&mut host, &mut [&mut a, &mut b], "seated", seated);
        assert!(host.set_map("Crater Ridge").is_err(), "three people don't fit");
        assert_eq!(host.game.map, wide);
        drop(b);
        until(&mut host, &mut [&mut a], "gone", seated);
        host.set_map("Crater Ridge").unwrap();
        assert_eq!(host.guests(), [("Ada".into(), false)]);
        assert_eq!(host.game.rows.len(), 2, "the computer went first");
    }
}
