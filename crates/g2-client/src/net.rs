//! Online matches: a link carrying `g2_sim::net::Message`s through a room on the multiplayer
//! server (`wire.rs`), and this client's side of the lockstep. The host picks the match and plays
//! player 0; up to seven more play against or beside them and the computer, or all together
//! against the Onslaught's waves. Computer players run in everyone's sim. The lobby (`lobby.rs`)
//! sets the match up.
//!
//! Everything happens on the frame loop, so nothing here waits. Each side sends a `Ping` a
//! second, which the others' frame loops answer: the round trips it times set the delay orders
//! run after (`Online::wish`), and in the lobby a player silent for `DEAD_AFTER` (a crash, a phone
//! out of reach) is gone.
//!
//! In a match a broken connection is no end: the server keeps the seat for `SEAT_HELD`, this side
//! connects again by itself (`Link`), and the games settle what was lost (`g2_sim::net`). A player
//! whose page went away comes back through `rejoin.rs`. The others' games wait, as for any orders
//! that are late, and say why. Whoever leaves is out, and the others play on.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::Duration;

use bevy::platform::time::Instant;
use g2_sim::net::{
    DELAY_TURNS, Lockstep, MAX_DELAY_TURNS, MAX_PLAYERS, Message, NetError, PROTOCOL, TURN_TICKS, Word, build_id,
};
use g2_sim::{CommandKind, Faction, MatchSetup, PlayerId, PlayerSetup, Replay, World};

use crate::wire::{ECHOES, Event, Socket};

/// How long the HUD tells that someone left.
const NEWS_SHOWN: Duration = Duration::from_secs(8);
/// Fixed steps without everyone's orders before the HUD says so: half a second.
const WAIT_SHOWN: u32 = 15;
/// How often each side pings.
const PING_EVERY: Duration = Duration::from_secs(1);
/// A peer with nothing heard for this long is gone. Their page says it is there every five
/// seconds even while its game draws nothing, but a phone setting up the battlefield may be
/// busy for a good while.
pub const DEAD_AFTER: Duration = Duration::from_secs(30);
/// How long an empty seat in a match is kept, as `HOLD_MS` in `server/protocol.js`.
pub const SEAT_HELD: Duration = Duration::from_secs(5 * 60);
/// The server answers a page every five seconds: with two answers missing, the connection is
/// broken, whatever the browser believes (a phone that changed networks).
const DEAF_AFTER: Duration = Duration::from_secs(12);
/// The longest pause between two attempts to connect again.
const RETRY_MOST: Duration = Duration::from_secs(5);
/// The most one look at the link counts towards that: a machine that was itself busy or asleep
/// finds its messages only after this frame, and they must not come too late.
const LOOK: Duration = Duration::from_secs(1);
/// The round trips the delay is chosen from: the slowest of these, so one quick ping after a
/// slow spell doesn't lower it.
const RTT_WINDOW: Duration = Duration::from_secs(10);

/// The time everything about links goes by. A test may run it by hand (`tests::CLOCK`).
pub(crate) fn now() -> Instant {
    #[cfg(test)]
    if let Some(at) = tests::CLOCK.get() {
        return at;
    }
    Instant::now()
}

/// What came over a link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heard {
    /// The host's room is open under this code.
    Code(String),
    /// In the lobby: someone took that seat; to a guest, the host's.
    Peer(u8),
    /// In the lobby: someone is gone from that seat, and why.
    Gone(u8, String),
    Message(u8, Message),
    /// The match began: seats are players, and `Word`s follow.
    Start,
    /// In a match: this side's connection broke; the link is connecting again.
    Lost,
    /// In a match: what the others' machines say, and whether they can be reached.
    Word(Word),
}

/// A connection being brought back.
struct Off {
    since: Instant,
    tries: u32,
    /// When to try next; `None` while an attempt runs.
    retry: Option<Instant>,
}

pub struct Link {
    pub(crate) socket: Socket,
    /// Who can be reached, and for how long each hasn't been heard, as far as looks at the link can
    /// tell.
    here: BTreeMap<u8, Duration>,
    /// What a `Ping`'s stamp counts from: microseconds since this.
    started: Instant,
    pinged: Option<Instant>,
    looked: Instant,
    /// Round trips timed, newest last, as long as `RTT_WINDOW` keeps them.
    rtts: VecDeque<(Instant, Duration)>,
    pub(crate) dead_after: Duration,
    /// How long the server hasn't been heard, counted alike.
    deaf: Duration,
    /// What this player comes back to their seat by, once the match began.
    pub(crate) seat: Option<String>,
    /// The match has begun: a broken connection is brought back.
    in_match: bool,
    off: Option<Off>,
}

impl Link {
    pub fn new(socket: Socket) -> Link {
        let now = now();
        Link {
            socket,
            here: BTreeMap::new(),
            started: now,
            pinged: None,
            looked: now,
            rtts: VecDeque::new(),
            dead_after: DEAD_AFTER,
            deaf: Duration::ZERO,
            seat: None,
            in_match: false,
            off: None,
        }
    }

    /// Back to a seat of a running match.
    pub fn to_seat(seat: String) -> Link {
        let mut l = Link::new(Socket::rejoin(&seat));
        l.seat = Some(seat);
        l.in_match = true;
        l
    }

    /// The connection is broken: tries again at once, then ever more slowly.
    fn lose(&mut self) -> Result<Option<Heard>, String> {
        let now = now();
        self.here.clear();
        self.socket = Socket::closed();
        let first = self.off.is_none();
        let off = self.off.get_or_insert(Off { since: now, tries: 0, retry: None });
        if now - off.since > SEAT_HELD {
            return Err("the connection to the server was lost".into());
        }
        let pause = Duration::from_millis(250 << off.tries.min(5)).min(RETRY_MOST);
        (off.tries, off.retry) = (off.tries + 1, Some(now + pause));
        Ok(first.then_some(Heard::Lost))
    }

    /// Whether this side's own connection is broken right now.
    pub fn is_off(&self) -> bool {
        self.off.is_some()
    }

    /// A link to nobody, to leave behind where one is taken.
    pub fn closed() -> Link {
        Link::new(Socket::closed())
    }

    /// `to`: the seats it is for, a bit each.
    pub fn send(&self, to: u8, m: &Message) {
        self.socket.bytes(to, &m.encode());
    }

    pub fn send_to(&self, seat: u8, m: &Message) {
        self.send(1 << seat, m);
    }

    /// Tells the server something about the game: the lines at the top of `server/protocol.js`.
    pub fn tell(&self, line: &str) {
        self.socket.text(line);
    }

    /// The next thing that arrived, if any; an error once the link itself is over. Pings are
    /// answered and pongs timed here, on the frame loop, so a round trip includes the frames
    /// each side takes to look at a message, as every `Turn` does.
    pub fn poll(&mut self) -> Result<Option<Heard>, String> {
        let now = now();
        let look = (now - self.looked).min(LOOK);
        (self.deaf, self.looked) = (self.deaf + look, now);
        self.here.values_mut().for_each(|silent| *silent += look);
        if let (Some(off), Some(seat)) = (&mut self.off, &self.seat)
            && off.retry.is_some_and(|at| now >= at)
        {
            off.retry = None;
            (self.socket, self.deaf) = (Socket::rejoin(seat), Duration::ZERO);
        }
        if !self.here.is_empty() && self.pinged.is_none_or(|p| now - p >= PING_EVERY) {
            self.pinged = Some(now);
            let all = self.here.keys().fold(0, |to, seat| to | 1 << seat);
            self.send(all, &Message::Ping { stamp: (now - self.started).as_micros() as u64 });
        }
        while let Some(event) = self.socket.poll() {
            self.deaf = Duration::ZERO;
            if let Event::Alive(seat) | Event::Bytes(seat, _) = &event
                && let Some(silent) = self.here.get_mut(seat)
            {
                *silent = Duration::ZERO;
            }
            let word = |w| Ok(Some(Heard::Word(w)));
            match event {
                Event::Here | Event::Alive(_) => {}
                Event::Seat(seat) => self.seat = Some(seat),
                Event::Code(c) => return Ok(Some(Heard::Code(c))),
                Event::Peer(seat) => {
                    self.here.insert(seat, Duration::ZERO);
                    return Ok(Some(Heard::Peer(seat)));
                }
                Event::Gone(seat) => {
                    if self.here.remove(&seat).is_some() {
                        return Ok(Some(Heard::Gone(seat, crate::lobby::LEFT.into())));
                    }
                }
                // Who is there is the others of the match now, as `Online` knows them.
                Event::Start => {
                    self.in_match = true;
                    self.here.clear();
                    return Ok(Some(Heard::Start));
                }
                Event::Away(p) => {
                    (self.off, _) = (None, self.here.remove(&p));
                    return word(Word::Away(PlayerId(p)));
                }
                Event::Back(p, n) => {
                    self.off = None;
                    self.here.insert(p, Duration::ZERO);
                    self.rtts.clear();
                    return word(Word::Back(PlayerId(p), n));
                }
                Event::Left(p) => {
                    (self.off, _) = (None, self.here.remove(&p));
                    return word(Word::Left(PlayerId(p)));
                }
                Event::Lost if self.in_match && self.seat.is_some() => {
                    if let Some(news) = self.lose()? {
                        return Ok(Some(news));
                    }
                }
                Event::Lost => {
                    self.here.clear();
                    return Err("the connection to the server was lost".into());
                }
                Event::Closed(why) => {
                    self.here.clear();
                    return Err(why);
                }
                Event::Bytes(from, b) => match Message::decode(&b) {
                    Ok(Message::Ping { stamp }) => self.send_to(from, &Message::Pong { stamp }),
                    Ok(Message::Pong { stamp }) => {
                        // A stamp from the future is no stamp of ours.
                        let sent = Duration::from_micros(stamp).min(now - self.started);
                        self.rtts.push_back((now, now - self.started - sent));
                        while self.rtts.front().is_some_and(|&(at, _)| now - at > RTT_WINDOW) {
                            self.rtts.pop_front();
                        }
                    }
                    Ok(m) if self.in_match => return word(Word::Message(PlayerId(from), m)),
                    Ok(m) => return Ok(Some(Heard::Message(from, m))),
                    Err(e) if self.in_match => return Err(format!("bad message from another player: {e:?}")),
                    Err(_) => {
                        let why = "sent something this game can't read; most likely it has another version";
                        return Ok(Some(self.gone(from, why.into())));
                    }
                },
            }
        }
        let waiting = self.off.as_ref().is_some_and(|o| o.retry.is_some());
        if ECHOES && self.in_match && self.seat.is_some() && !waiting && self.deaf > DEAF_AFTER {
            return self.lose();
        }
        // In a match the server says when a player is given up on.
        let dead = self.here.iter().find(|(_, silent)| !self.in_match && **silent > self.dead_after);
        if let Some((&seat, silent)) = dead {
            let seconds = silent.as_secs();
            return Ok(Some(self.gone(seat, format!("hasn't been heard for {seconds} seconds"))));
        }
        Ok(None)
    }

    fn gone(&mut self, seat: u8, why: String) -> Heard {
        self.here.remove(&seat);
        Heard::Gone(seat, why)
    }

    /// The others of a match that just began.
    fn meet(&mut self, others: impl Iterator<Item = PlayerId>) {
        self.here = others.map(|p| (p.0, Duration::ZERO)).collect();
    }

    /// The slowest round trip of the last `RTT_WINDOW`, once one has been timed.
    pub fn rtt(&self) -> Option<Duration> {
        self.rtts.iter().map(|&(_, d)| d).max()
    }
}

pub fn accept(link: &Link) {
    link.send_to(0, &Message::Join { protocol: PROTOCOL, build: build_id(g2_rules::rules()) });
}

/// The team all players share in co-op; the waves play alone (team 0).
pub const COOP_TEAM: u8 = 1;

/// The waves' faction in co-op: the first, in `Faction::ALL` order, that no defender plays, so
/// the waves look like none of them, if there is one.
pub fn wave_faction(defenders: impl IntoIterator<Item = Faction>) -> Faction {
    let taken: BTreeSet<Faction> = defenders.into_iter().collect();
    Faction::ALL.into_iter().find(|f| !taken.contains(f)).unwrap_or(Faction::Gla)
}

/// Co-op's last player: the Onslaught AI of `faction`, as a skirmish's Onslaught seat plays (no
/// general), on no team. Where the map has no start left for it, its waves come from
/// `World::onslaught_origin`; they split between the bases.
pub fn waves(faction: Faction) -> PlayerSetup {
    let level = g2_sim::AiLevel::Onslaught;
    PlayerSetup {
        faction,
        starting_credits: g2_sim::defs::START_CREDITS,
        ai: Some(level),
        general: None,
        team: 0,
        start: None,
        colour: None,
    }
}

/// The original map files or the built-in map by name, as a match on it needs: the sim's map
/// and the parsed source for drawing (`None` for the built-in map).
pub fn resolve_map(name: &str) -> Result<(g2_sim::MapDef, Option<g2_maps::MapFile>), String> {
    let source = if crate::sketch::is_random(name) {
        // Most often the one the menu has just made.
        Some((*crate::sketch::file(name)?).clone())
    } else if name.contains(':') {
        Some(g2_maps::load_file_named(&g2_maps::vendored_root(), name)?)
    } else {
        None
    };
    let map = match &source {
        Some(file) => file.to_map_def(name),
        None => g2_maps::resolve(name)?,
    };
    Ok((map, source))
}

/// Whether `setup` is a match to play online: the host as its first player and at least one
/// more human, not everyone on one team. Missions are played alone.
pub fn check_shape(setup: &Replay) -> Result<(), String> {
    let p = &setup.players;
    let humans = p.iter().filter(|p| p.ai.is_none()).count();
    if setup.mission.is_some() {
        Err("the host offered a mission, and missions are played alone".into())
    } else if humans < 2 || p.len() > MAX_PLAYERS || p[0].ai.is_some() {
        Err("the host offered a match without two players".into())
    } else if p[0].team != 0 && p.iter().all(|q| q.team == p[0].team) {
        Err("Everyone is on one team: there is no one to fight.".into())
    } else {
        Ok(())
    }
}

/// The match `setup` offers, played as `me`: on a map this build has, unchanged, with generals
/// this build knows, of a shape to play online.
pub fn match_sim(setup: &Replay, me: PlayerId) -> Result<crate::sim::Sim, String> {
    let (map, source) = resolve_map(&setup.map)?;
    setup.check(&map, g2_rules::rules())?;
    check_shape(setup)?;
    let (seed, players) = (setup.seed, setup.players.clone());
    let mut sim =
        crate::sim::Sim::start(g2_sim::MatchSetup { map, seed, players, options: setup.options }, source, None);
    sim.local = me;
    Ok(sim)
}

/// How long a turn lasts in this match, against which round trips are measured.
fn turn_time(setup: &MatchSetup) -> Duration {
    crate::sim::tick_time(setup.options.speed) * TURN_TICKS
}
/// Added to half the round trip when choosing a delay. A round trip as timed already holds the
/// frame each side takes to look at a message and the jitter of the last ten seconds; this is
/// one more fixed step (a thirtieth of a second).
const MARGIN: Duration = Duration::from_millis(33);
/// First steps looked back over for stalls: two seconds.
const STALL_WINDOW: usize = 60;
/// Stalls in that window that ask for another turn of delay. A line that loses a packet now and
/// then shows it here long before a ping happens to be the one that is late.
const STALLS_TOO_MANY: usize = 3;
/// A wait longer than this no longer tells of the line: someone's game stood still (it was
/// loading, say), and no delay cures that.
const STANDSTILL: Duration = Duration::from_millis(350);
/// How long a delay raised for stalls is asked for after the last raise.
const STALL_HOLD: Duration = Duration::from_secs(20);
/// The most turns stalls may add to what the round trip asks for: stalls from a slow machine
/// rather than a slow link aren't cured by any delay.
const STALL_EXTRA: u32 = 2;

/// This client's side of a network match.
pub struct Online {
    pub(crate) link: Link,
    lockstep: Lockstep,
    /// The players' names, a player of the match each; empty for the computer's.
    names: Vec<String>,
    /// Why the match can't go on, once it can't.
    failed: Option<String>,
    /// Fixed steps in a row spent waiting for the others.
    stalls: u32,
    /// Whether each of the last `STALL_WINDOW` first steps waited.
    recent: VecDeque<bool>,
    /// The delay asked for after stalls, and when.
    raised: Option<(Instant, u32)>,
    /// Whose connection is broken, and since when.
    away: BTreeMap<PlayerId, Instant>,
    /// Who lost the match, got it again and is playing through it.
    returning: BTreeSet<PlayerId>,
    /// Who left last, and when.
    news: Option<(Instant, String)>,
    /// When this seat was last noted down for coming back to (`rejoin::keep`).
    kept: Option<Instant>,
    /// The server knows that this player lost and only watches.
    beaten: bool,
    /// The match is this player's to leave: dropping it says so to the others. Not while it is
    /// only being brought back.
    pub(crate) playing: bool,
    /// Off in tests that measure the fixed delay the protocol had before.
    pub(crate) adaptive: bool,
}

impl Online {
    /// The match of `players` that just began, played as `me`.
    pub fn new(mut link: Link, me: PlayerId, players: &[PlayerSetup], names: Vec<String>) -> Online {
        let humans = players.iter().enumerate().filter(|(_, p)| p.ai.is_none()).map(|(i, _)| PlayerId(i as u8));
        let lockstep = Lockstep::new(me, humans.filter(|&p| p != me));
        link.meet(lockstep.others());
        let mut online = Online::restored(link, lockstep, names);
        online.playing = true;
        online
    }

    /// A match that was lost here and is being brought back (`rejoin.rs`).
    pub(crate) fn restored(link: Link, lockstep: Lockstep, names: Vec<String>) -> Online {
        Online {
            link,
            lockstep,
            names,
            away: BTreeMap::new(),
            returning: BTreeSet::new(),
            news: None,
            kept: None,
            beaten: false,
            playing: false,
            failed: None,
            stalls: 0,
            recent: VecDeque::with_capacity(STALL_WINDOW),
            raised: None,
            adaptive: true,
        }
    }

    pub fn order(&mut self, kind: CommandKind) {
        self.lockstep.order(kind);
    }

    #[cfg(test)]
    pub(crate) fn names(&self) -> &[String] {
        &self.names
    }

    fn name(&self, p: PlayerId) -> String {
        match self.names.get(p.0 as usize) {
            Some(n) if !n.is_empty() => n.clone(),
            _ => format!("Player {}", p.0 + 1),
        }
    }

    /// Whether `world` may step now; exchanges turns with the others. `first`: the first step of
    /// this frame. Later ones go ahead only to catch up with others who are ahead.
    pub fn ready(&mut self, world: &mut World, setup: &MatchSetup, first: bool) -> bool {
        if self.failed.is_some() {
            return false;
        }
        match self.exchange(world, setup, first) {
            Ok(go) => {
                if first {
                    if go && crate::sim::tick_time(setup.options.speed) * self.stalls > STANDSTILL {
                        self.recent.clear();
                    }
                    self.stalls = if go { 0 } else { self.stalls + 1 };
                    if self.recent.len() == STALL_WINDOW {
                        self.recent.pop_front();
                    }
                    self.recent.push_back(!go);
                }
                go
            }
            Err(e) => {
                self.failed = Some(e);
                false
            }
        }
    }

    /// Keeps up the link while the match itself stands still: it is over here, but another player
    /// may have lost their connection just before its end.
    pub fn serve(&mut self, world: &mut World, setup: &MatchSetup) {
        if self.failed.is_none() {
            self.failed = self.pump(world, setup).err();
        }
    }

    /// Plays a match being brought back up to tick `until`, or as far as it goes, for `slice` at
    /// most, against the `hashes` another game took; `step` takes the steps. Whether it is there, and may
    /// go on.
    pub(crate) fn catch_up(
        &mut self,
        world: &mut World,
        setup: &MatchSetup,
        until: u32,
        hashes: &[(u32, u64)],
        slice: Duration,
        step: &mut dyn FnMut(&mut World),
    ) -> Result<bool, String> {
        let started = now();
        // The others play on meanwhile, as far as they can without us.
        self.pump(world, setup)?;
        while world.tick() < until && self.lockstep.before_step(world).map_err(describe)? {
            if started.elapsed() > slice {
                return Ok(false);
            }
            step(world);
            if crate::saves::strayed(world, hashes) {
                return Err("the match plays differently here: it can't go on".into());
            }
        }
        self.playing = true;
        Ok(true)
    }

    /// Takes in what the link brings, and sends what is to be said to it.
    fn pump(&mut self, world: &mut World, setup: &MatchSetup) -> Result<(), String> {
        if self.playing && !self.beaten && world.player(self.lockstep.me()).defeated {
            // The others needn't wait for a page that closes now, and it has no way back.
            self.beaten = true;
            self.link.tell("beaten");
            crate::rejoin::forget();
        }
        if self.playing && !self.beaten && self.kept.is_none_or(|t| t.elapsed() > crate::rejoin::KEEP_EVERY) {
            self.kept = Some(now());
            if world.winner().is_some() {
                crate::rejoin::forget();
            } else if let Some(seat) = &self.link.seat {
                crate::rejoin::keep(seat, self.lockstep.me(), &self.names);
            }
        }
        while let Some(heard) = self.link.poll()? {
            match heard {
                Heard::Word(word) => self.hear(world, setup, word)?,
                Heard::Lost => {
                    self.lockstep.cut_off();
                    self.away.clear();
                }
                // Of the lobby: long settled.
                _ => {}
            }
            self.say();
        }
        Ok(())
    }

    pub(crate) fn hear(&mut self, world: &mut World, setup: &MatchSetup, word: Word) -> Result<(), String> {
        match &word {
            Word::Away(p) => {
                self.away.entry(*p).or_insert_with(now);
                self.returning.remove(p);
            }
            Word::Back(p, _) => {
                self.away.remove(p);
                // The stalls of the break say nothing about the link as it is now.
                self.recent.clear();
            }
            Word::Left(p) => {
                if self.lockstep.others().any(|q| q == *p) {
                    self.news = Some((now(), format!("{} left the match", self.name(*p))));
                }
                self.away.remove(p);
                self.returning.remove(p);
            }
            Word::Message(p, Message::Lost { .. }) => {
                self.returning.insert(*p);
            }
            Word::Message(p, Message::Turn(_)) => {
                self.returning.remove(p);
            }
            Word::Message(..) => {}
        }
        self.lockstep.hear(world, setup, word).map_err(|e| self.describe(e))
    }

    fn say(&mut self) {
        for (to, m) in self.lockstep.take_out() {
            self.link.send(to.0, &m);
        }
    }

    fn describe(&self, e: NetError) -> String {
        match e {
            NetError::Desync { player, tick, .. } => {
                let (name, at) = (self.name(player), crate::hud::clock(tick));
                format!("Out of sync with {name} at {at}: the match can't go on")
            }
            e => describe(e),
        }
    }

    fn exchange(&mut self, world: &mut World, setup: &MatchSetup, first: bool) -> Result<bool, String> {
        self.pump(world, setup)?;
        if !first && !self.lockstep.behind(world) {
            return Ok(false);
        }
        if first && self.adaptive {
            let turn = world.tick() / TURN_TICKS;
            let wish = self.wish(self.lockstep.delay_at(turn), turn_time(setup));
            self.lockstep.set_wish(wish);
        }
        let go = self.lockstep.before_step(world);
        self.say();
        go.map_err(|e| self.describe(e))
    }

    /// The delay this side asks for: enough turns for a turn to cross half the slowest recent
    /// round trip, and a turn more (up to `STALL_EXTRA`) for a while after frequent stalls,
    /// which jitter causes without the round trip showing it.
    fn wish(&mut self, current: u32, turn: Duration) -> u32 {
        let from_rtt = self.link.rtt().map_or(DELAY_TURNS, |rtt| {
            let need = rtt / 2 + MARGIN;
            need.as_micros().div_ceil(turn.as_micros()) as u32
        });
        let now = now();
        if current < from_rtt {
            // They end by themselves once the delay asked for is agreed.
            self.recent.clear();
        }
        // How long a wait is shows once it is over.
        let stalled = self.stalls == 0 && self.recent.iter().filter(|&&s| s).count() >= STALLS_TOO_MANY;
        if stalled && self.raised.is_none_or(|(at, _)| now - at > STALL_WINDOW as u32 * turn / TURN_TICKS) {
            self.raised = Some((now, current + 1));
            self.recent.clear();
        }
        let raised = self.raised.filter(|&(at, _)| now - at < STALL_HOLD).map_or(0, |(_, d)| d);
        from_rtt.max(raised.min(from_rtt + STALL_EXTRA)).clamp(DELAY_TURNS, MAX_DELAY_TURNS)
    }

    /// What the HUD should say about the link, if anything.
    pub fn status(&self, world: &World) -> Option<String> {
        if let Some(e) = &self.failed {
            return Some(e.clone());
        }
        if self.link.is_off() {
            return Some("Connection lost. Reconnecting…".into());
        }
        // Whoever is out of reach the longest is given up on first.
        if let Some((&p, since)) = self.away.iter().min_by_key(|(_, since)| **since) {
            let left = SEAT_HELD.saturating_sub(since.elapsed()).as_secs() as u32;
            let left = crate::hud::clock(left * g2_sim::TICKS_PER_SECOND);
            return Some(format!("{} lost the connection. Their seat is kept for {left}", self.name(p)));
        }
        if self.stalls > WAIT_SHOWN && world.winner().is_none() {
            return Some(match self.lockstep.waits_for(world).first() {
                Some(p) if self.returning.contains(p) => format!("{} is back and catching up", self.name(*p)),
                Some(p) => format!("Waiting for {}", self.name(*p)),
                None => "Waiting for the others".into(),
            });
        }
        self.news.as_ref().filter(|(at, _)| at.elapsed() < NEWS_SHOWN).map(|(_, news)| news.clone())
    }
}

impl Drop for Online {
    /// Leaving a match is for good. A page that is closed says nothing, and may come back.
    fn drop(&mut self) {
        if self.playing && !crate::platform::going() {
            self.link.tell("leave");
            crate::rejoin::forget();
        }
    }
}

pub(crate) fn describe(e: NetError) -> String {
    match e {
        NetError::Version => "The match is played with another version of the game: there is no way back".into(),
        NetError::Nobody => "The match is lost: everyone's page was closed".into(),
        NetError::Desync { tick, .. } => {
            format!("Out of sync at {}: the match can't go on", crate::hud::clock(tick))
        }
        NetError::Protocol(s) => format!("Network error: {s}"),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::sim::Sim;
    use crate::wire::Line;
    use g2_sim::net::START_DELAY_TURNS;
    use g2_sim::{Faction, PlayerSetup};

    thread_local! {
        /// This thread's `now`, where a test runs it by hand.
        pub(crate) static CLOCK: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
    }

    /// Host and joiner linked through a room, both past the greeting: the host's link first.
    /// The room delays every message by `one_way` and up to `jitter` more.
    fn linked(one_way: Duration, jitter: Duration) -> [Link; 2] {
        let mut host = Link::new(Socket::host());
        let Ok(Some(Heard::Code(code))) = host.poll() else { panic!("no code") };
        Socket::slow(&code, one_way, jitter);
        let mut joiner = Link::new(Socket::join(&code));
        for l in [&mut host, &mut joiner] {
            let started = Instant::now();
            while !matches!(l.poll(), Ok(Some(Heard::Peer(_)))) {
                assert!(started.elapsed() < Duration::from_secs(10), "nobody came");
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        [host, joiner]
    }

    /// Has the match begin.
    fn begun(mut links: [Link; 2]) -> [Link; 2] {
        links[0].tell("started\t0:0,1:1");
        for l in &mut links {
            let started = Instant::now();
            while l.poll() != Ok(Some(Heard::Start)) {
                assert!(started.elapsed() < Duration::from_secs(10), "never began");
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        links
    }

    fn online(link: Link, sim: &Sim, me: u8) -> Online {
        Online::new(link, PlayerId(me), &sim.setup.players, vec!["Ada".into(), "Bo".into()])
    }

    /// `sim`, played by its host, and the same match as the joiner has it from the setup alone.
    pub(crate) fn pair(mut host: Sim, one_way: Duration, jitter: Duration) -> [Sim; 2] {
        let mut joiner = match_sim(&host.world.replay(&host.setup), PlayerId(1)).expect("a match two can play");
        let [a, b] = begun(linked(one_way, jitter));
        host.online = Some(online(a, &host, 0));
        joiner.online = Some(online(b, &joiner, 1));
        [host, joiner]
    }

    /// Host and joiner through a room, each with its own `Sim`, the joiner set up
    /// from the host's `Hello`: both players' orders run on both machines, which end in the
    /// same state.
    #[test]
    fn host_and_joiner_play_the_same_match_through_a_room() {
        let players: Vec<PlayerSetup> = [Faction::Apa, Faction::Eu]
            .map(|faction| PlayerSetup {
                faction,
                starting_credits: 5_000,
                ai: None,
                general: None,
                team: 0,
                start: None,
                colour: None,
            })
            .to_vec();
        let host_sim = Sim::new(g2_rules::crater_ridge(), None, 5, players);
        let mut sims = pair(host_sim, Duration::ZERO, Duration::ZERO);

        let first_unit = |s: &Sim| {
            s.world.entities().find(|e| e.owner == Some(s.local) && s.world.rules.def(e.def).is_unit()).unwrap().id
        };
        let target = g2_sim::Vec2::from_int(150, 150);
        let started = Instant::now();
        while sims.iter().any(|s| s.world.tick() < 600) {
            assert!(
                started.elapsed() < Duration::from_secs(30),
                "stuck at ticks {} / {}",
                sims[0].world.tick(),
                sims[1].world.tick()
            );
            for s in &mut sims {
                if s.world.tick() == 60 && s.online.as_ref().unwrap().lockstep.me() == s.local {
                    let u = first_unit(s);
                    s.order(CommandKind::Move { units: vec![u], target });
                }
                if s.world.tick() < 600 && s.may_step(true) {
                    s.world.step();
                }
                assert_eq!(s.online.as_ref().unwrap().failed, None);
            }
        }
        assert_eq!(sims[0].world.state_hash(), sims[1].world.state_hash());
        let log = sims[0].world.replay(&sims[0].setup).commands;
        assert_eq!(log, sims[1].world.replay(&sims[1].setup).commands);
        assert!(log.iter().any(|c| c.player == PlayerId(0)) && log.iter().any(|c| c.player == PlayerId(1)));
    }

    /// Co-op Onslaught through a room, to the end: host and joiner on one team, the
    /// waves a third, AI player that runs in both sims. Each side only sends a dozer out, so the
    /// waves overrun both bases: the match ends with the same winner on both machines on the
    /// same tick, and both agree on every hash check and on the final state.
    #[test]
    fn coop_onslaught_runs_to_the_end_in_sync_through_a_room() {
        let mut players: Vec<PlayerSetup> = [Faction::Eu, Faction::Gla]
            .map(|faction| PlayerSetup {
                faction,
                starting_credits: 5_000,
                ai: None,
                general: None,
                team: COOP_TEAM,
                start: None,
                colour: None,
            })
            .to_vec();
        players.push(waves(wave_faction([Faction::Eu, Faction::Gla])));
        let host_sim = Sim::new(g2_rules::crater_ridge(), None, 7, players);
        let mut sims = pair(host_sim, Duration::ZERO, Duration::ZERO);
        let end = g2_sim::onslaught::wave_tick(g2_sim::onslaught::WAVES) + 30 * 300;
        let started = Instant::now();
        let over = |s: &Sim| s.world.winner().is_some() || s.world.tick() >= end;
        while !sims.iter().all(over) {
            assert!(
                started.elapsed() < Duration::from_secs(240),
                "stuck at ticks {} / {}",
                sims[0].world.tick(),
                sims[1].world.tick()
            );
            for s in &mut sims {
                // A scout each, so both players' orders go over the wire.
                if s.world.tick() == 90 {
                    let me = s.local;
                    let rules = s.world.rules;
                    let dozer = s
                        .world
                        .entities()
                        .find(|e| e.owner == Some(me) && rules.def(e.def).is_constructor())
                        .unwrap()
                        .id;
                    s.order(CommandKind::Move { units: vec![dozer], target: g2_sim::Vec2::from_int(200, 200) });
                }
                // Several steps per poll: the match runs ten minutes of game time.
                for first in [true, false, false, false] {
                    if over(s) || !s.may_step(first) {
                        break;
                    }
                    s.world.step();
                }
                assert_eq!(s.online.as_ref().unwrap().failed, None);
            }
        }
        let [a, b] = &sims;
        assert_eq!(a.world.tick(), b.world.tick(), "the match ended on the same tick on both");
        assert_eq!(a.world.state_hash(), b.world.state_hash());
        assert_eq!(a.world.winner(), Some(PlayerId(2)), "two idle defenders are overrun");
        assert!(a.world.player(PlayerId(0)).defeated && a.world.player(PlayerId(1)).defeated);
        let log = a.world.replay(&a.setup).commands;
        assert_eq!(log, b.world.replay(&b.setup).commands);
        assert!(log.iter().any(|c| c.player == PlayerId(0)) && log.iter().any(|c| c.player == PlayerId(1)));
        let replay = a.world.replay(&a.setup);
        assert_eq!(
            g2_sim::verify_replay(&replay, g2_rules::crater_ridge(), g2_rules::rules()),
            Ok(a.world.state_hash())
        );
    }

    /// The same over the client's real schedule (`SimPlugin`'s fixed update), for 10 seconds of
    /// game time at 30 ticks a second: both apps keep pace, neither stalls for long, and they
    /// agree on every hash check (a desync would stop them with a message).
    #[test]
    fn two_client_apps_keep_pace_through_a_room() {
        use bevy::prelude::*;
        use bevy::time::TimeUpdateStrategy;
        let players: Vec<PlayerSetup> = [Faction::Gla, Faction::Apa]
            .map(|faction| PlayerSetup {
                faction,
                starting_credits: 5_000,
                ai: None,
                general: None,
                team: 0,
                start: None,
                colour: None,
            })
            .to_vec();
        let host_sim = Sim::new(g2_rules::crater_ridge(), None, 2, players.clone());
        let [host_sim, joiner] = pair(host_sim, Duration::ZERO, Duration::ZERO);
        let app = |sim: Sim| {
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)))
                .insert_resource(sim)
                .add_plugins(crate::sim::SimPlugin);
            app
        };
        let mut apps = [app(host_sim), app(joiner)];
        // 16 ms frames, both apps in turn.
        for frame in 0..625 {
            for (i, a) in apps.iter_mut().enumerate() {
                if frame == 100 {
                    let mut sim = a.world_mut().resource_mut::<Sim>();
                    let me = sim.local;
                    let u = sim.world.entities().find(|e| e.owner == Some(me) && sim.world.rules.def(e.def).is_unit());
                    let u = u.unwrap().id;
                    sim.order(CommandKind::Move {
                        units: vec![u],
                        target: g2_sim::Vec2::from_int(100 + 20 * i as i64, 100),
                    });
                }
                a.update();
            }
        }
        let ticks: Vec<u32> = apps.iter().map(|a| a.world().resource::<Sim>().world.tick()).collect();
        for a in &apps {
            assert_eq!(a.world().resource::<Sim>().online.as_ref().unwrap().failed, None);
        }
        // 10 s of frames: about 300 ticks each, within a turn or two of each other.
        assert!(ticks.iter().all(|&t| (280..=301).contains(&t)), "ticks {ticks:?}");
        assert!(ticks[0].abs_diff(ticks[1]) <= 2 * g2_sim::net::TURN_TICKS, "ticks {ticks:?}");
        let log = |a: &App| {
            let s = a.world().resource::<Sim>();
            s.world.replay(&s.setup).commands
        };
        let (l0, l1) = (log(&apps[0]), log(&apps[1]));
        let n = ticks[0].min(ticks[1]);
        let upto = |l: &[g2_sim::Command]| l.iter().filter(|c| c.tick < n).cloned().collect::<Vec<_>>();
        assert_eq!(upto(&l0), upto(&l1));
        assert_eq!(upto(&l0).iter().map(|c| c.player.0).collect::<Vec<_>>(), vec![0, 1]);
    }

    /// Quitting an online match through the menu saves each side's replay, whether both quit
    /// on the same frame or the joiner a second after the host; both replays verify, and they
    /// agree on every command up to the shorter one's end, with orders from both players in it.
    #[test]
    fn quitting_an_online_match_saves_replays_that_agree() {
        for stagger in [0, 60] {
            quit_online_match(stagger);
        }
    }

    fn quit_online_match(stagger: usize) {
        use crate::menu::{Act, MenuPlugin, Pending, Ui};
        use bevy::prelude::*;
        use bevy::time::TimeUpdateStrategy;
        let players: Vec<PlayerSetup> = [Faction::Eu, Faction::Gla]
            .map(|faction| PlayerSetup {
                faction,
                starting_credits: 5_000,
                ai: None,
                general: None,
                team: 0,
                start: None,
                colour: None,
            })
            .to_vec();
        let host_sim = Sim::new(g2_rules::crater_ridge(), None, 3, players);
        let [host_sim, joiner] = pair(host_sim, Duration::ZERO, Duration::ZERO);
        let dir = std::env::temp_dir().join(format!("g2-quit-{}-{stagger}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let paths = [dir.join("host.g2rp"), dir.join("join.g2rp")];
        let app = |sim: Sim, path: &std::path::Path| {
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)))
                .insert_resource(sim)
                .insert_resource(Ui { screen: crate::menu::Screen::Match, ..default() })
                .init_resource::<crate::input::Selection>()
                .init_resource::<crate::input::Placement>()
                .init_resource::<crate::input::PowerAim>()
                .init_resource::<crate::sim::Previous>()
                .init_resource::<crate::sim::Hits>()
                .init_resource::<crate::sim::Deliveries>()
                .init_resource::<crate::view::Mirror>()
                .init_resource::<ButtonInput<MouseButton>>()
                .init_resource::<ButtonInput<KeyCode>>()
                .init_resource::<crate::settings::Settings>()
                .add_plugins((crate::sim::SimPlugin, MenuPlugin { blocking: true }))
                .insert_resource(crate::sim::RecordTo(path.to_string_lossy().into_owned()))
                .add_systems(Last, crate::sim::save_replay_on_exit);
            app
        };
        let mut apps = [app(host_sim, &paths[0]), app(joiner, &paths[1])];
        let mut quit = [None, None];
        for frame in 0..500 {
            for (i, a) in apps.iter_mut().enumerate() {
                if quit[i].is_some() {
                    continue;
                }
                if frame == 60 {
                    let mut sim = a.world_mut().resource_mut::<Sim>();
                    let me = sim.local;
                    let u = sim.world.entities().find(|e| e.owner == Some(me) && sim.world.rules.def(e.def).is_unit());
                    let u = u.unwrap().id;
                    sim.order(CommandKind::Move {
                        units: vec![u],
                        target: g2_sim::Vec2::from_int(150, 150 + 10 * i as i64),
                    });
                }
                if frame == 400 + stagger * i {
                    let mut pending = a.world_mut().resource_mut::<Pending>();
                    pending.0.push(Act::QuitToMenu);
                    pending.0.push(Act::QuitGame);
                }
                a.update();
                if let Some(exit) = a.should_exit() {
                    quit[i] = Some(exit);
                }
            }
        }
        assert!(quit.iter().all(Option::is_some), "stagger {stagger}: both apps quit: {quit:?}");
        let replays: Vec<g2_sim::Replay> =
            paths.iter().map(|p| g2_sim::Replay::decode(&std::fs::read(p).expect("replay saved")).unwrap()).collect();
        for r in &replays {
            assert!(g2_sim::verify_replay(r, g2_rules::crater_ridge(), g2_rules::rules()).is_ok(), "stagger {stagger}");
        }
        let n = replays[0].length_ticks.min(replays[1].length_ticks);
        // The host quits after 400 frames of 16 ms: about 190 ticks of play.
        assert!(n > 150, "stagger {stagger}: the match ran {n} ticks");
        let upto = |r: &g2_sim::Replay| r.commands.iter().filter(|c| c.tick < n).cloned().collect::<Vec<_>>();
        assert_eq!(upto(&replays[0]), upto(&replays[1]), "stagger {stagger}");
        let players: std::collections::BTreeSet<u8> = upto(&replays[0]).iter().map(|c| c.player.0).collect();
        assert_eq!(players.into_iter().collect::<Vec<_>>(), vec![0, 1], "stagger {stagger}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A match against one other player, linked to `link`.
    fn against(link: Link) -> Sim {
        let players = Sim::players([Faction::Eu, Faction::Gla], false).map(|p| PlayerSetup { ai: None, ..p });
        let mut sim = Sim::new(g2_rules::crater_ridge(), None, 1, players);
        sim.online = Some(online(link, &sim, 0));
        sim
    }

    /// When the only other player leaves, the match is won; it says who left.
    #[test]
    fn the_last_one_left_wins() {
        let [near, far] = begun(linked(Duration::ZERO, Duration::ZERO));
        let mut sim = against(near);
        far.tell("leave");
        let started = Instant::now();
        while sim.world.winner().is_none() {
            assert!(started.elapsed() < Duration::from_secs(5), "never won");
            if sim.may_step(true) {
                sim.world.step();
            }
        }
        assert_eq!(sim.world.winner(), Some(PlayerId(0)));
        assert_eq!(sim.online.as_ref().unwrap().status(&sim.world).as_deref(), Some("Bo left the match"));
    }

    /// In the lobby a player nothing comes from, though still connected (their machine frozen, or
    /// its network gone without a word), is gone once `dead_after` passes.
    #[test]
    fn a_silent_player_leaves_the_lobby() {
        // The other one connected and never looks at its link again.
        let [mut near, _silent] = linked(Duration::ZERO, Duration::ZERO);
        near.dead_after = Duration::from_millis(700);
        let started = Instant::now();
        let gone = loop {
            assert!(started.elapsed() < Duration::from_secs(5), "never noticed");
            if let Some(heard) = near.poll().unwrap() {
                break heard;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(started.elapsed() >= Duration::from_millis(600));
        assert!(matches!(&gone, Heard::Gone(1, why) if why.starts_with("hasn't been heard")), "{gone:?}");
    }

    /// A live peer keeps the link alive by its pings alone, however long neither side has
    /// anything else to say, and the pings time the round trip. Pongs are answered on each
    /// side's poll (here every 10 ms), so a pong held back until the next ping would time at
    /// least `PING_EVERY`; a shared CI runner oversleeping its polls times far less (162 ms on
    /// macOS), so the bound is the ping interval, not a loopback figure.
    #[test]
    fn pings_keep_a_quiet_link_alive_and_time_it() {
        let [mut near, mut far] = linked(Duration::ZERO, Duration::ZERO);
        near.dead_after = Duration::from_millis(1200);
        for _ in 0..250 {
            assert_eq!(near.poll(), Ok(None));
            assert_eq!(far.poll(), Ok(None));
            std::thread::sleep(Duration::from_millis(10));
        }
        let rtt = near.rtt().expect("a round trip timed");
        assert!(rtt < PING_EVERY, "{rtt:?} in one process");
    }

    /// What a match over a long link came to: the first steps that had to wait, of all
    /// taken after the first `settle` seconds, and the delay changes each side agreed.
    struct Played {
        stalled: f64,
        schedules: [Vec<(u32, u32)>; 2],
        delays: Vec<u32>,
    }

    /// Two machines over a room of `rtt` with `jitter` each way, each on its own
    /// thread and clock at 30 fixed steps a second as `SimPlugin` steps them (a second step
    /// only to catch up), for `secs` seconds of wall time, each moving a unit now and then.
    /// Then the one behind catches up to the other, and both must hold the same state.
    fn play_over(rtt: Duration, jitter: Duration, adaptive: bool, secs: u32, settle: u32) -> Played {
        let players: Vec<PlayerSetup> = [Faction::Apa, Faction::Gla]
            .map(|faction| PlayerSetup {
                faction,
                starting_credits: 5_000,
                ai: None,
                general: None,
                team: 0,
                start: None,
                colour: None,
            })
            .to_vec();
        let host_sim = Sim::new(g2_rules::crater_ridge(), None, 11, players);
        let [host_sim, joiner] = pair(host_sim, rtt / 2, jitter);
        let frame = Duration::from_secs(1) / g2_sim::TICKS_PER_SECOND;
        let run = move |mut sim: Sim, phase: Duration| {
            sim.online.as_mut().unwrap().adaptive = adaptive;
            std::thread::sleep(phase);
            let start = Instant::now();
            let (mut waits, mut steps) = (0u32, 0u32);
            let mut delays = Vec::new();
            for n in 0..secs * g2_sim::TICKS_PER_SECOND {
                std::thread::sleep((start + frame * n).saturating_duration_since(Instant::now()));
                if sim.world.tick() % 150 == 60 + 30 * sim.local.0 as u32 {
                    let me = sim.local;
                    let u = sim.world.entities().find(|e| e.owner == Some(me) && sim.world.rules.def(e.def).is_unit());
                    let target = g2_sim::Vec2::from_int(100 + (n % 7) as i64 * 10, 120);
                    sim.order(CommandKind::Move { units: vec![u.unwrap().id], target });
                }
                for first in [true, false] {
                    let go = sim.may_step(first);
                    if first && n >= settle * g2_sim::TICKS_PER_SECOND {
                        steps += 1;
                        waits += !go as u32;
                    }
                    if !go {
                        break;
                    }
                    sim.world.step();
                }
                let online = sim.online.as_ref().unwrap();
                assert_eq!(online.failed, None, "{rtt:?}");
                delays.push(online.lockstep.delay_at(sim.world.tick() / TURN_TICKS));
            }
            (sim, waits, steps, delays)
        };
        let a = std::thread::spawn(move || run(host_sim, Duration::ZERO));
        let b = std::thread::spawn(move || run(joiner, Duration::from_millis(13)));
        let ((mut a, wa, sa, delays), (mut b, wb, sb, _)) = (a.join().unwrap(), b.join().unwrap());
        // The one behind has every turn it needs from the one ahead, or will once the room
        // delivers them.
        let started = Instant::now();
        while a.world.tick() != b.world.tick() {
            assert!(started.elapsed() < Duration::from_secs(10), "ticks {} / {}", a.world.tick(), b.world.tick());
            let behind = if a.world.tick() < b.world.tick() { &mut a } else { &mut b };
            if behind.may_step(true) {
                behind.world.step();
            } else {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        assert_eq!(a.world.state_hash(), b.world.state_hash(), "{rtt:?}: the same state on both");
        let (la, lb) = (a.world.replay(&a.setup).commands, b.world.replay(&b.setup).commands);
        assert_eq!(la, lb, "{rtt:?}");
        assert!(la.iter().any(|c| c.player == PlayerId(0)) && la.iter().any(|c| c.player == PlayerId(1)));
        let schedule = |s: &Sim| s.online.as_ref().unwrap().lockstep.schedule().to_vec();
        Played { stalled: (wa + wb) as f64 / (sa + sb) as f64, schedules: [schedule(&a), schedule(&b)], delays }
    }

    /// Over a 150 ms and a 300 ms round trip with jitter, through a room that delays messages, two machines stay in step with the delay adapting (the same state at the end,
    /// every hash check passed, every delay change on the same turn on both), and stall no more
    /// than with the delay a match starts with. A turn waits for half the round trip,
    /// not all of it, so the fixed delay held up to about 400 ms; at 600 ms it stalls often and
    /// the adapted one hardly at all.
    #[test]
    fn a_long_link_stays_in_step_and_the_delay_adapts() {
        let cases = [(150, 30), (300, 60), (600, 60)];
        let runs: Vec<_> = cases
            .iter()
            .flat_map(|&(rtt, jitter)| [false, true].map(move |adaptive| (rtt, jitter, adaptive)))
            .map(|(rtt, jitter, adaptive)| {
                let (rtt, jitter) = (Duration::from_millis(rtt), Duration::from_millis(jitter));
                std::thread::spawn(move || play_over(rtt, jitter, adaptive, 14, 4))
            })
            .collect();
        let played: Vec<Played> = runs.into_iter().map(|r| r.join().unwrap()).collect();
        for (k, &(rtt, jitter)) in cases.iter().enumerate() {
            let (fixed, adapted) = (&played[2 * k], &played[2 * k + 1]);
            let [sa, sb] = &adapted.schedules;
            let common = sa.len().min(sb.len());
            assert_eq!(sa[..common], sb[..common], "{rtt} ms: delay changes on the same turns");
            assert_eq!(fixed.schedules[0], vec![(0, START_DELAY_TURNS)], "not adaptive: no change");
            let settled = adapted.delays.last().copied().unwrap();
            println!(
                "{rtt} ms round trip, jitter up to {jitter} ms each way: stalled {:.1}% of steps at 3 turns, \
                 {:.1}% adapting (delay settled at {settled} turns; changes {sa:?})",
                100.0 * fixed.stalled,
                100.0 * adapted.stalled,
            );
            assert!(adapted.stalled < 0.05, "{rtt} ms: stalled {:.3} adapting", adapted.stalled);
            assert!(adapted.stalled <= fixed.stalled, "{rtt} ms");
            assert!(settled <= MAX_DELAY_TURNS);
        }
        assert!(played[4].stalled > 0.2, "600 ms with the fixed delay stalls often: {:.3}", played[4].stalled);
    }

    /// A match over lines of each player's own, on a clock run by hand, so that what it comes to
    /// doesn't hang on how busy this machine is.
    #[derive(Clone)]
    struct Trial {
        /// Game speed in percent.
        speed: u8,
        lines: Vec<Line>,
        /// How long it is played, and how much of that at the start isn't counted, in seconds.
        secs: f64,
        settle: f64,
        seed: u64,
        /// How long the machines take for a frame, in milliseconds, a little uneven and now and then
        /// a good deal longer: a step runs with the frame after it is due. 0: right when it is due.
        frame: f64,
    }

    /// What it came to for a player.
    struct Seat {
        /// From the click until the order runs in the player's own game, in milliseconds.
        lags: Vec<f64>,
        /// The share of steps that had to wait, and the longest wait in milliseconds.
        waited: f64,
        longest: f64,
        /// The same share of the first five seconds.
        early: f64,
        /// The delay in force, in ticks: the average over the steps.
        delay: f64,
        /// Messages sent in an hour like this.
        sent: f64,
    }

    impl Trial {
        fn play(&self) -> Vec<Seat> {
            let n = self.lines.len();
            let epoch = Instant::now();
            let clock = |s: f64| CLOCK.set(Some(epoch + Duration::from_secs_f64(s)));
            clock(0.0);
            // Everyone meets in the lobby, where the round trips are timed for two seconds.
            let mut links = vec![Link::new(Socket::host())];
            links[0].socket.line(self.lines[0]);
            let Ok(Some(Heard::Code(code))) = ({
                clock(5.0);
                links[0].poll()
            }) else {
                panic!("no code")
            };
            for &line in &self.lines[1..] {
                let link = Link::new(Socket::join(&code));
                link.socket.line(line);
                links.push(link);
            }
            for k in 0..100 {
                clock(5.0 + 0.033 * k as f64);
                links.iter_mut().for_each(|l| while !matches!(l.poll(), Ok(None)) {});
            }
            let seats: Vec<String> = (0..n).map(|i| format!("{i}:{i}")).collect();
            links[0].tell(&format!("started\t{}", seats.join(",")));
            // Each begins when it hears so.
            let mut starts = vec![None; n];
            for ms in 0..3_000 {
                let at = 8.5 + ms as f64 / 1e3;
                clock(at);
                for (l, start) in links.iter_mut().zip(&mut starts).filter(|(_, s)| s.is_none()) {
                    *start = matches!(l.poll(), Ok(Some(Heard::Start))).then_some(at);
                }
            }
            let mut map = g2_rules::crater_ridge();
            let (a, b) = (map.spawns[0], map.spawns[1]);
            let third = |k: i64| g2_sim::Fx::from_int(k) / g2_sim::Fx::from_int(3);
            for k in 1..4 {
                map.spawns.push(g2_sim::Vec2::new(a.x + (b.x - a.x) * third(k), a.y));
                map.spawns.push(g2_sim::Vec2::new(b.x + (a.x - b.x) * third(k), b.y));
            }
            map.spawns.truncate(n.max(2));
            let players: Vec<PlayerSetup> = (0..n)
                .map(|i| PlayerSetup {
                    faction: Faction::ALL[i % 3],
                    starting_credits: 5_000,
                    ai: None,
                    general: None,
                    team: 0,
                    start: Some(i as u8),
                    colour: None,
                })
                .collect();
            let options = g2_sim::MatchOptions { speed: self.speed, ..Default::default() };
            let setup = g2_sim::MatchSetup { map, seed: self.seed, players, options };
            let mut sims: Vec<Sim> = links
                .into_iter()
                .enumerate()
                .map(|(i, link)| {
                    let mut sim = Sim::start(setup.clone(), None, None);
                    sim.local = PlayerId(i as u8);
                    sim.online = Some(Online::new(link, sim.local, &setup.players, vec![]));
                    sim
                })
                .collect();

            let tick = crate::sim::tick_time(self.speed).as_secs_f64();
            let begin: Vec<f64> = starts.iter().map(|s| s.expect("began")).collect();
            let mut rng = 0x9e37_79b9_7f4a_7c15 ^ self.seed;
            let mut roll = || {
                for shift in [13i32, -7, 17] {
                    rng ^= if shift > 0 { rng << shift } else { rng >> -shift };
                }
                (rng >> 20) as f64 / (1u64 << 44) as f64
            };
            #[derive(Default, Clone)]
            struct Log {
                steps: u32,
                /// When the next step runs.
                at: f64,
                next_click: f64,
                /// When each order was given, and each tick stepped.
                given: Vec<f64>,
                ran: Vec<f64>,
                /// Whether each step waited.
                waits: Vec<bool>,
                delay: Vec<u32>,
                sent: u32,
            }
            let mut logs: Vec<Log> = begin.iter().map(|&at| Log { at, ..Log::default() }).collect();
            // The steps of all, in the order of time.
            loop {
                let i = (0..n).min_by(|&a, &b| logs[a].at.total_cmp(&logs[b].at)).unwrap();
                let (sim, log) = (&mut sims[i], &mut logs[i]);
                let (now, played) = (log.at, log.steps as f64 * tick);
                if played >= self.secs {
                    break;
                }
                if log.next_click <= now {
                    if log.next_click > 0.0 {
                        let me = sim.local;
                        let unit = sim
                            .world
                            .entities()
                            .find(|e| e.owner == Some(me) && sim.world.rules.def(e.def).is_unit())
                            .map(|e| (e.id, e.pos));
                        let (unit, from) = unit.expect("a unit");
                        let target = from + g2_sim::Vec2::from_int((log.given.len() % 3) as i64 - 1, 0);
                        sim.order(CommandKind::Move { units: vec![unit], target });
                        log.given.push(log.next_click);
                    }
                    log.next_click = now + tick * (0.001 + 20.0 * roll());
                }
                clock(now);
                for first in [true, false] {
                    let go = sim.may_step(first);
                    if first {
                        log.waits.push(!go);
                    }
                    if !go {
                        break;
                    }
                    log.ran.push(now);
                    sim.world.step();
                }
                let online = sim.online.as_ref().unwrap();
                assert_eq!(online.failed, None);
                log.delay.push(online.lockstep.delay_at(sim.world.tick() / TURN_TICKS) * TURN_TICKS);
                log.steps += 1;
                let due = begin[i] + log.steps as f64 * tick;
                if self.frame == 0.0 {
                    log.at = due;
                }
                while log.at < due {
                    let hitch = if roll() < 0.005 { 100.0 * roll() } else { 0.0 };
                    log.at += (self.frame * (0.9 + 0.2 * roll()) + hitch) / 1e3;
                }
                if played < self.settle {
                    log.sent = online.link.socket.sent();
                }
            }
            // The same match for all, as far as all have it.
            let same = sims.iter().map(|s| s.world.tick()).min().unwrap();
            let record = |s: &Sim| {
                let mut r = s.world.replay(&s.setup);
                r.commands.retain(|c| c.tick < same);
                r.hashes.retain(|h| h.0 < same);
                (r.commands, r.hashes)
            };
            let first = record(&sims[0]);
            assert!(sims.iter().all(|s| record(s) == first), "the same orders and hashes everywhere");
            let seen = |(sim, log): (&Sim, &Log)| {
                let orders = sim.world.replay(&sim.setup).commands;
                let ticks = orders.iter().filter(|c| c.player == sim.local).map(|c| c.tick as usize);
                let lags = log
                    .given
                    .iter()
                    .zip(ticks)
                    .filter(|&(&given, t)| given >= begin[sim.local.0 as usize] + self.settle && t < log.ran.len());
                let lags = lags.map(|(given, t)| (log.ran[t] - given) * 1e3).collect();
                let settled = (self.settle / tick) as usize;
                let share = |w: &[bool]| w.iter().filter(|&&w| w).count() as f64 / w.len() as f64;
                let longest = log.waits[settled..].split(|w| !w).map(<[bool]>::len).max().unwrap();
                let delay = &log.delay[settled..];
                let sent = sim.online.as_ref().unwrap().link.socket.sent() - log.sent;
                Seat {
                    lags,
                    waited: share(&log.waits[settled..]),
                    longest: longest as f64 * tick * 1e3,
                    early: share(&log.waits[..(5.0 / tick) as usize]),
                    delay: delay.iter().sum::<u32>() as f64 / delay.len() as f64,
                    sent: sent as f64 / (self.secs - self.settle) * 3600.0,
                }
            };
            let seats = sims.iter().zip(&logs).map(seen).collect();
            drop(sims);
            CLOCK.set(None);
            seats
        }
    }

    /// A line half of whose round trip is `rtt` milliseconds, as two players with the same
    /// line are as far apart, with `jitter` on each way of a message.
    fn line(rtt: f64, jitter: f64) -> Line {
        let ms = |ms: f64| Duration::from_secs_f64(ms / 1e3);
        Line { takes: ms(rtt / 4.0), jitter: ms(jitter / 2.0), hangs: (0, Duration::ZERO) }
    }

    fn mean(v: impl IntoIterator<Item = f64>) -> f64 {
        let (n, sum) = v.into_iter().fold((0.0, 0.0), |(n, sum), v| (n + 1.0, sum + v));
        sum / n
    }

    /// Plays all `trials`, a few at a time.
    fn play_all(trials: &[Trial]) -> Vec<Vec<Seat>> {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let done = std::sync::Mutex::new(BTreeMap::new());
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(t) = trials.get(i) else { break };
                        let seats = t.play();
                        done.lock().unwrap().insert(i, seats);
                    }
                });
            }
        });
        done.into_inner().unwrap().into_values().collect()
    }

    /// On ordinary lines an order runs a sixth of a second after the click, and nobody waits; nor
    /// does anyone among eight whose lines differ, or with one far slower than the rest, at the
    /// slowest speed and the fastest. The delay is what the slowest pair needs.
    #[test]
    fn orders_run_soon_and_nobody_waits_for_a_slow_line() {
        let uneven = || [20.0, 40.0, 60.0, 80.0, 120.0, 180.0, 250.0, 400.0].map(|r| line(r, 25.0)).to_vec();
        let one_slow = || [&[line(50.0, 25.0); 7][..], &[line(600.0, 60.0)]].concat();
        let cases = [
            (100, vec![line(10.0, 25.0); 2], 175.0),
            (100, vec![line(75.0, 25.0); 2], 175.0),
            (100, vec![line(300.0, 25.0); 2], 350.0),
            (100, vec![line(600.0, 25.0); 2], 480.0),
            (50, uneven(), 350.0),
            (100, uneven(), 350.0),
            (200, uneven(), 290.0),
            (100, one_slow(), 350.0),
        ];
        let trials = cases.clone().map(|(speed, lines, _)| Trial {
            speed,
            lines,
            secs: 45.0,
            settle: 10.0,
            seed: 4,
            frame: 0.0,
        });
        for ((speed, lines, most), seats) in cases.iter().zip(play_all(&trials)) {
            let lag = mean(seats.iter().flat_map(|s| s.lags.iter().copied()));
            let what = format!("{} players at {speed} %: {lag:.0} ms", lines.len());
            assert!(lag < *most, "{what}, not {most}");
            assert!(seats.iter().all(|s| s.waited == 0.0), "{what}, and someone waited");
        }
    }

    /// Prints what the delay comes to, from the click to the order: by round trip and game speed,
    /// then over uneven and bad lines.
    #[test]
    #[ignore = "a table to look at"]
    fn table_of_delays() {
        let print = |what: &str, runs: &[&Vec<Seat>]| {
            let seats = || runs.iter().copied().flatten();
            let mut lags: Vec<f64> = seats().flat_map(|s| s.lags.iter().copied()).collect();
            lags.sort_by(f64::total_cmp);
            println!(
                "ROW {what} click {:.0} p95 {:.0} delay_ticks {:.2} waited {:.2}% longest {:.0} early {:.1}% sent {:.0}",
                mean(lags.iter().copied()),
                lags[lags.len() * 95 / 100],
                mean(seats().map(|s| s.delay)),
                100.0 * mean(seats().map(|s| s.waited)),
                seats().map(|s| s.longest).fold(0.0, f64::max),
                100.0 * mean(seats().map(|s| s.early)),
                mean(seats().map(|s| s.sent)),
            );
        };
        let mut names = Vec::new();
        let mut trials = Vec::new();
        let mut add = |what: String, speed: u8, lines: Vec<Line>, secs: f64, frame: f64| {
            // What hangs hangs by chance: more of those.
            for seed in 1..=if frame > 0.0 || lines.iter().any(|l| l.hangs.0 > 0) { 10 } else { 3 } {
                names.push(what.clone());
                trials.push(Trial { speed, lines: lines.clone(), secs, settle: 15.0, seed, frame });
            }
        };
        for speed in g2_sim::map::SPEEDS {
            for rtt in [10, 50, 75, 115, 150, 185, 205, 250, 300, 350, 400, 450, 500, 550, 600] {
                add(format!("speed {speed} rtt {rtt}"), speed, vec![line(rtt as f64, 25.0); 2], 75.0, 0.0);
            }
        }
        let hang = |rtt: f64, jitter: f64, one_in: u64, ms: u64| Line {
            hangs: (one_in, Duration::from_millis(ms)),
            ..line(rtt, jitter)
        };
        for speed in [50, 100, 200] {
            let mut row = |what: &str, lines: Vec<Line>| add(format!("speed {speed} {what}"), speed, lines, 135.0, 0.0);
            let near = line(50.0, 25.0);
            row("8 near", vec![near; 8]);
            row("8 at 300", vec![line(300.0, 25.0); 8]);
            let uneven = [20.0, 40.0, 60.0, 80.0, 120.0, 180.0, 250.0, 400.0].map(|r| line(r, 25.0));
            row("8 uneven", uneven.to_vec());
            let mut one_slow = vec![near; 8];
            one_slow[5] = line(600.0, 60.0);
            row("8 one at 600", one_slow);
            row("2 rough 50", vec![hang(50.0, 25.0, 100, 150); 2]);
            row("2 rough 115", vec![hang(115.0, 40.0, 100, 200); 2]);
            row("2 rough 300", vec![hang(300.0, 60.0, 100, 300); 2]);
            row("8 rough 50", vec![hang(50.0, 25.0, 100, 150); 8]);
            let mut one_bad = vec![near; 8];
            one_bad[3] = hang(115.0, 40.0, 30, 300);
            row("8 one bad", one_bad);
        }
        for (speed, frame) in [(100, 1000.0 / 60.0), (100, 1000.0 / 30.0), (200, 1000.0 / 60.0)] {
            for rtt in [10, 50, 115, 185, 250, 400] {
                let what = format!("speed {speed} frames of {frame:.0} ms, {rtt}");
                add(what, speed, vec![line(rtt as f64, 5.0); 2], 75.0, frame);
            }
        }
        let played = play_all(&trials);
        let rows: Vec<(String, Vec<Seat>)> = names.into_iter().zip(played).collect();
        for row in rows.chunk_by(|a, b| a.0 == b.0) {
            print(&row[0].0, &row.iter().map(|r| &r.1).collect::<Vec<_>>());
        }
    }
}
