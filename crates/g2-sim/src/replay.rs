//! Replay = match setup + every applied command + periodic state hashes.
//! Binary, little-endian, versioned. The map is stored by name and resolved by the caller:
//! "Crater Ridge" is built in; `<gen|zh>:<name>` is imported from the original game's map.

use crate::command::{Aim, Command, CommandKind};
use crate::defs::{DefId, Faction, ScienceId, UpgradeId};
use crate::entity::{EntityId, PlayerId, Product};
use crate::fixed::{Angle, Fx, Vec2};
use crate::map::{AiLevel, Fog, MatchOptions, PlayerSetup, SPEEDS, Superweapons};

const MAGIC: &[u8; 4] = b"G2RP";
/// Only this version decodes: a replay plays by the rules it was recorded with, and those of
/// the versions before 23 are gone.
pub const VERSION: u16 = 30;
/// Encodes "no general" .
const NO_GENERAL: u16 = u16::MAX;
/// Encodes "no mission" .
const NO_MISSION: u16 = u16::MAX;
/// Encodes a start or a colour nobody picked.
const NOTHING: u8 = u8::MAX;
/// The tag of `CommandKind::Queue`, whose command follows it.
const QUEUED: u8 = 28;
/// That of `CommandKind::Under`, likewise.
const UNDER: u8 = 39;
/// Hash checkpoint spacing in ticks.
pub const HASH_INTERVAL: u32 = 30;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replay {
    pub map: String,
    /// `MapDef::fingerprint` at recording time.
    pub map_fingerprint: u64,
    pub seed: u64,
    pub players: Vec<PlayerSetup>,
    pub options: MatchOptions,
    pub length_ticks: u32,
    pub commands: Vec<Command>,
    /// `(tick, hash)` taken before stepping `tick`, every `HASH_INTERVAL` ticks.
    pub hashes: Vec<(u32, u64)>,
    /// The mission played (`World::with_mission`) and its difficulty; `None` for a skirmish.
    pub mission: Option<(crate::mission::MissionId, crate::mission::Difficulty)>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum DecodeError {
    BadMagic,
    UnsupportedVersion(u16),
    Truncated,
    BadTag(u8),
    BadUtf8,
}

impl Replay {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer(Vec::new());
        w.0.extend_from_slice(MAGIC);
        w.u16(VERSION);
        w.bytes(self.map.as_bytes());
        w.u64(self.map_fingerprint);
        w.u64(self.seed);
        w.u32(self.players.len() as u32);
        for p in &self.players {
            w.u8(p.faction as u8);
            w.i64(p.starting_credits);
            w.u8(p.ai.map_or(0, |l| match l {
                AiLevel::Easy => 1,
                AiLevel::Normal => 2,
                AiLevel::Onslaught => 3,
                AiLevel::Hard => 4,
            }));
            w.u16(p.general.map_or(NO_GENERAL, |g| g.0));
            w.u8(p.team);
            w.u8(p.start.unwrap_or(NOTHING));
            w.u8(p.colour.unwrap_or(NOTHING));
        }
        w.u8(self.options.outages as u8);
        w.u8(self.options.superweapons as u8);
        w.u8(self.options.fog as u8);
        w.u8(self.options.speed);
        w.u16(self.mission.map_or(NO_MISSION, |(m, _)| m.0));
        if let Some((_, d)) = self.mission {
            w.u8(d as u8);
        }
        w.u32(self.length_ticks);
        w.u32(self.commands.len() as u32);
        for c in &self.commands {
            w.u32(c.tick);
            w.u8(c.player.0);
            w.command(&c.kind);
        }
        w.u32(self.hashes.len() as u32);
        for &(t, h) in &self.hashes {
            w.u32(t);
            w.u64(h);
        }
        w.0
    }

    pub fn decode(bytes: &[u8]) -> Result<Replay, DecodeError> {
        let mut r = Reader { b: bytes, at: 0 };
        if r.take(4)? != MAGIC {
            return Err(DecodeError::BadMagic);
        }
        let version = r.u16()?;
        if version != VERSION {
            return Err(DecodeError::UnsupportedVersion(version));
        }
        let map = String::from_utf8(r.bytes()?.to_vec()).map_err(|_| DecodeError::BadUtf8)?;
        let map_fingerprint = r.u64()?;
        let seed = r.u64()?;
        let mut players = Vec::new();
        for _ in 0..r.u32()? {
            let faction = r.faction()?;
            let starting_credits = r.i64()?;
            let ai = match r.u8()? {
                0 => None,
                1 => Some(AiLevel::Easy),
                2 => Some(AiLevel::Normal),
                3 => Some(AiLevel::Onslaught),
                4 => Some(AiLevel::Hard),
                t => return Err(DecodeError::BadTag(t)),
            };
            let general = Some(r.u16()?).filter(|&g| g != NO_GENERAL).map(crate::defs::GeneralId);
            let team = r.u8()?;
            let mut picked = || Ok(Some(r.u8()?).filter(|&v| v != NOTHING));
            let (start, colour) = (picked()?, picked()?);
            players.push(PlayerSetup { faction, starting_credits, ai, general, team, start, colour });
        }
        let outages = r.u8()? != 0;
        let tag = r.u8()?;
        let superweapons = *Superweapons::ALL.get(tag as usize).ok_or(DecodeError::BadTag(tag))?;
        let tag = r.u8()?;
        let fog = *Fog::ALL.get(tag as usize).ok_or(DecodeError::BadTag(tag))?;
        let speed = r.u8()?;
        if !SPEEDS.contains(&speed) {
            return Err(DecodeError::BadTag(speed));
        }
        let options = MatchOptions { outages, superweapons, fog, speed };
        let mission = match r.u16()? {
            NO_MISSION => None,
            id => {
                let d = r.u8()?;
                let d = *crate::mission::Difficulty::ALL.get(d as usize).ok_or(DecodeError::BadTag(d))?;
                Some((crate::mission::MissionId(id), d))
            }
        };
        let length_ticks = r.u32()?;
        let mut commands = Vec::new();
        for _ in 0..r.u32()? {
            let tick = r.u32()?;
            let player = PlayerId(r.u8()?);
            commands.push(Command { tick, player, kind: r.command()? });
        }
        let mut hashes = Vec::new();
        for _ in 0..r.u32()? {
            hashes.push((r.u32()?, r.u64()?));
        }
        if r.at != bytes.len() {
            return Err(DecodeError::Truncated);
        }
        Ok(Replay { map, map_fingerprint, seed, players, options, length_ticks, commands, hashes, mission })
    }
}

impl Replay {
    /// Whether this replay can be simulated on `map` with `rules`: the map is the one it was
    /// recorded on and has enough player starts, and every general exists and belongs to its
    /// player's faction. Replay files are untrusted
    /// input; call this before `verify_replay` or `World::new`, which assume a valid setup.
    pub fn check(&self, map: &crate::map::MapDef, rules: &crate::defs::Rules) -> Result<(), String> {
        if self.map_fingerprint != map.fingerprint() {
            return Err(format!(
                "map {:?} changed since this replay was recorded (fingerprint {:016x}, now {:016x})",
                self.map,
                self.map_fingerprint,
                map.fingerprint()
            ));
        }
        let mut homes = Vec::new();
        if let Some((id, _)) = self.mission {
            let m = rules.missions.get(id.0 as usize).ok_or_else(|| format!("unknown mission id {}", id.0))?;
            if !m.seats(&self.players) {
                return Err(format!("the players don't seat mission {:?}", m.name));
            }
            homes = m.homes();
        }
        // The onslaught has no base, so it needs no start of its own (`World::start`).
        for (i, p) in self.players.iter().enumerate() {
            let Some(start) = p.start else { continue };
            if start as usize >= map.spawns.len() {
                return Err(format!("player {i} has start {start}: map {:?} has {}", self.map, map.spawns.len()));
            }
            if self.players[..i].iter().any(|q| q.start == p.start) {
                return Err(format!("player {i} has start {start}, which is another player's"));
            }
        }
        let starts = crate::map::starts(&self.players, map.spawns.len());
        // A mission's side starts at what the mission places for it (`World::begin`).
        let homeless = (self.players.iter().zip(starts).enumerate()).position(|(i, (p, s))| {
            s.is_none() && p.ai != Some(AiLevel::Onslaught) && homes.get(i).copied().flatten().is_none()
        });
        if let Some(i) = homeless {
            return Err(format!("player {i} has no start: map {:?} has {}", self.map, map.spawns.len()));
        }
        for (i, p) in self.players.iter().enumerate() {
            let Some(g) = p.general else { continue };
            let general =
                rules.generals.get(g.0 as usize).ok_or_else(|| format!("player {i}: unknown general id {}", g.0))?;
            if general.faction != p.faction {
                return Err(format!("player {i}: general {} does not belong to {:?}", general.name, p.faction));
            }
        }
        Ok(())
    }
}

/// Little-endian writer shared by replays and the lockstep wire format (`net`).
pub(crate) struct Writer(pub(crate) Vec<u8>);

impl Writer {
    pub(crate) fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    pub(crate) fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub(crate) fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub(crate) fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn i64(&mut self, v: i64) {
        self.u64(v as u64);
    }
    pub(crate) fn bytes(&mut self, b: &[u8]) {
        self.u32(b.len() as u32);
        self.0.extend_from_slice(b);
    }
    fn id(&mut self, id: EntityId) {
        self.u32(id.index);
        self.u32(id.generation);
    }
    fn ids(&mut self, ids: &[EntityId]) {
        self.u32(ids.len() as u32);
        for &i in ids {
            self.id(i);
        }
    }
    fn pos(&mut self, p: Vec2) {
        self.i64(p.x.0);
        self.i64(p.y.0);
    }
    fn aim(&mut self, aim: &Aim) {
        match aim {
            Aim::Here => self.u8(0),
            Aim::Unit(t) => {
                self.u8(2);
                self.id(*t);
            }
            Aim::Point(p) => {
                self.u8(1);
                self.pos(*p);
            }
        }
    }
    pub(crate) fn command(&mut self, k: &CommandKind) {
        match k {
            CommandKind::Move { units, target } => {
                self.u8(0);
                self.ids(units);
                self.pos(*target);
            }
            CommandKind::Gather { units, pile } => {
                self.u8(1);
                self.ids(units);
                self.id(*pile);
            }
            CommandKind::Build { builder, def, pos, facing } => {
                self.u8(2);
                self.id(*builder);
                self.u16(def.0);
                self.pos(*pos);
                self.u16(facing.0);
            }
            CommandKind::Construct { units, site } => {
                self.u8(3);
                self.ids(units);
                self.id(*site);
            }
            CommandKind::Train { producer, def } => {
                self.u8(4);
                self.id(*producer);
                self.u16(def.0);
            }
            CommandKind::CancelTrain { producer } => {
                self.u8(5);
                self.id(*producer);
            }
            CommandKind::Stop { units } => {
                self.u8(6);
                self.ids(units);
            }
            CommandKind::Surrender => self.u8(7),
            CommandKind::Attack { units, target } => {
                self.u8(8);
                self.ids(units);
                self.id(*target);
            }
            CommandKind::AttackMove { units, target } => {
                self.u8(9);
                self.ids(units);
                self.pos(*target);
            }
            CommandKind::Deploy { units, deployed } => {
                self.u8(10);
                self.ids(units);
                self.u8(*deployed as u8);
            }
            CommandKind::Power { slot, at } => {
                self.u8(15);
                self.u8(*slot);
                self.pos(*at);
            }
            CommandKind::Research { producer, upgrade } => {
                self.u8(12);
                self.id(*producer);
                self.u16(upgrade.0);
            }
            CommandKind::Garrison { units, container } => {
                self.u8(13);
                self.ids(units);
                self.id(*container);
            }
            CommandKind::Evacuate { container } => {
                self.u8(14);
                self.id(*container);
            }
            CommandKind::SetRally { producer, at } => {
                self.u8(18);
                self.id(*producer);
                self.pos(*at);
            }
            CommandKind::Ability { units, slot, aim } => {
                self.u8(22);
                self.ids(units);
                self.u8(*slot);
                self.aim(aim);
            }
            CommandKind::AttackBridge { units, bridge } => {
                self.u8(20);
                self.ids(units);
                self.u16(*bridge);
            }
            CommandKind::RepairBridge { units, bridge } => {
                self.u8(21);
                self.ids(units);
                self.u16(*bridge);
            }
            CommandKind::CancelItem { producer, item } => {
                self.u8(23);
                self.id(*producer);
                match item {
                    Product::Unit(d) => {
                        self.u8(0);
                        self.u16(d.0);
                    }
                    Product::Upgrade(u) => {
                        self.u8(1);
                        self.u16(u.0);
                    }
                }
            }
            CommandKind::CancelConstruction { site } => {
                self.u8(24);
                self.id(*site);
            }
            CommandKind::Sell { building } => {
                self.u8(25);
                self.id(*building);
            }
            CommandKind::Repair { units, target } => {
                self.u8(26);
                self.ids(units);
                self.id(*target);
            }
            CommandKind::BuyScience { science } => {
                self.u8(27);
                self.u16(science.0);
            }
            CommandKind::Queue(k) => {
                self.u8(QUEUED);
                self.command(k);
            }
            CommandKind::Under(k) => {
                self.u8(UNDER);
                self.command(k);
            }
            CommandKind::Hold { units } => {
                self.u8(29);
                self.ids(units);
            }
            CommandKind::Guard { units, what } => {
                self.u8(30);
                self.ids(units);
                self.aim(what);
            }
            CommandKind::March { units, target, fights } => {
                self.u8(31);
                self.ids(units);
                self.pos(*target);
                self.u8(*fights as u8);
            }
            CommandKind::Formation { units } => {
                self.u8(32);
                self.ids(units);
            }
            CommandKind::LetOut { units, container } => {
                self.u8(34);
                self.ids(units);
                self.id(*container);
            }
            CommandKind::AttackGround { units, at } => {
                self.u8(35);
                self.ids(units);
                self.pos(*at);
            }
            CommandKind::ForceAttack { units, target } => {
                self.u8(36);
                self.ids(units);
                self.id(*target);
            }
            CommandKind::Scatter { units } => {
                self.u8(37);
                self.ids(units);
            }
            CommandKind::GuardAir { units, what } => {
                self.u8(38);
                self.ids(units);
                self.aim(what);
            }
            CommandKind::Retaliate { on } => {
                self.u8(33);
                self.u8(*on as u8);
            }
        }
    }
}

pub(crate) struct Reader<'a> {
    pub(crate) b: &'a [u8],
    pub(crate) at: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], DecodeError> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.b.len()).ok_or(DecodeError::Truncated)?;
        let s = &self.b[self.at..end];
        self.at = end;
        Ok(s)
    }
    pub(crate) fn u8(&mut self) -> Result<u8, DecodeError> {
        Ok(self.take(1)?[0])
    }
    pub(crate) fn u16(&mut self) -> Result<u16, DecodeError> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    pub(crate) fn u32(&mut self) -> Result<u32, DecodeError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub(crate) fn u64(&mut self) -> Result<u64, DecodeError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn i64(&mut self) -> Result<i64, DecodeError> {
        Ok(self.u64()? as i64)
    }
    pub(crate) fn bytes(&mut self) -> Result<&[u8], DecodeError> {
        let n = self.u32()? as usize;
        self.take(n)
    }
    pub(crate) fn text(&mut self) -> Result<String, DecodeError> {
        String::from_utf8(self.bytes()?.to_vec()).map_err(|_| DecodeError::BadUtf8)
    }
    pub(crate) fn faction(&mut self) -> Result<Faction, DecodeError> {
        match self.u8()? {
            0 => Ok(Faction::Eu),
            1 => Ok(Faction::Apa),
            2 => Ok(Faction::Gla),
            3 => Ok(Faction::Aoc),
            t => Err(DecodeError::BadTag(t)),
        }
    }
    fn id(&mut self) -> Result<EntityId, DecodeError> {
        Ok(EntityId { index: self.u32()?, generation: self.u32()? })
    }
    fn ids(&mut self) -> Result<Vec<EntityId>, DecodeError> {
        let n = self.u32()? as usize;
        // Bound the allocation by what the input can actually hold (8 bytes per id).
        if n > (self.b.len() - self.at) / 8 {
            return Err(DecodeError::Truncated);
        }
        (0..n).map(|_| self.id()).collect()
    }
    fn pos(&mut self) -> Result<Vec2, DecodeError> {
        Ok(Vec2::new(Fx(self.i64()?), Fx(self.i64()?)))
    }
    fn aim(&mut self) -> Result<Aim, DecodeError> {
        Ok(match self.u8()? {
            0 => Aim::Here,
            1 => Aim::Point(self.pos()?),
            2 => Aim::Unit(self.id()?),
            t => return Err(DecodeError::BadTag(t)),
        })
    }
    pub(crate) fn command(&mut self) -> Result<CommandKind, DecodeError> {
        Ok(match self.u8()? {
            0 => CommandKind::Move { units: self.ids()?, target: self.pos()? },
            1 => CommandKind::Gather { units: self.ids()?, pile: self.id()? },
            2 => CommandKind::Build {
                builder: self.id()?,
                def: DefId(self.u16()?),
                pos: self.pos()?,
                facing: Angle(self.u16()?),
            },
            3 => CommandKind::Construct { units: self.ids()?, site: self.id()? },
            4 => CommandKind::Train { producer: self.id()?, def: DefId(self.u16()?) },
            5 => CommandKind::CancelTrain { producer: self.id()? },
            6 => CommandKind::Stop { units: self.ids()? },
            7 => CommandKind::Surrender,
            8 => CommandKind::Attack { units: self.ids()?, target: self.id()? },
            9 => CommandKind::AttackMove { units: self.ids()?, target: self.pos()? },
            10 => CommandKind::Deploy { units: self.ids()?, deployed: self.u8()? != 0 },
            12 => CommandKind::Research { producer: self.id()?, upgrade: crate::defs::UpgradeId(self.u16()?) },
            13 => CommandKind::Garrison { units: self.ids()?, container: self.id()? },
            14 => CommandKind::Evacuate { container: self.id()? },
            15 => CommandKind::Power { slot: self.u8()?, at: self.pos()? },
            18 => CommandKind::SetRally { producer: self.id()?, at: self.pos()? },
            20 => CommandKind::AttackBridge { units: self.ids()?, bridge: self.u16()? },
            21 => CommandKind::RepairBridge { units: self.ids()?, bridge: self.u16()? },
            22 => {
                let units = self.ids()?;
                let slot = self.u8()?;
                CommandKind::Ability { units, slot, aim: self.aim()? }
            }
            23 => {
                let producer = self.id()?;
                let item = match self.u8()? {
                    0 => Product::Unit(DefId(self.u16()?)),
                    1 => Product::Upgrade(UpgradeId(self.u16()?)),
                    t => return Err(DecodeError::BadTag(t)),
                };
                CommandKind::CancelItem { producer, item }
            }
            24 => CommandKind::CancelConstruction { site: self.id()? },
            25 => CommandKind::Sell { building: self.id()? },
            26 => CommandKind::Repair { units: self.ids()?, target: self.id()? },
            27 => CommandKind::BuyScience { science: ScienceId(self.u16()?) },
            // Never one in another: input from elsewhere can't have it nest without end.
            QUEUED if self.b.get(self.at) == Some(&QUEUED) => return Err(DecodeError::BadTag(QUEUED)),
            QUEUED => CommandKind::Queue(Box::new(self.command()?)),
            UNDER if matches!(self.b.get(self.at), Some(&(QUEUED | UNDER))) => return Err(DecodeError::BadTag(UNDER)),
            UNDER => CommandKind::Under(Box::new(self.command()?)),
            29 => CommandKind::Hold { units: self.ids()? },
            30 => CommandKind::Guard { units: self.ids()?, what: self.aim()? },
            31 => CommandKind::March { units: self.ids()?, target: self.pos()?, fights: self.u8()? != 0 },
            32 => CommandKind::Formation { units: self.ids()? },
            33 => CommandKind::Retaliate { on: self.u8()? != 0 },
            34 => CommandKind::LetOut { units: self.ids()?, container: self.id()? },
            35 => CommandKind::AttackGround { units: self.ids()?, at: self.pos()? },
            36 => CommandKind::ForceAttack { units: self.ids()?, target: self.id()? },
            37 => CommandKind::Scatter { units: self.ids()? },
            38 => CommandKind::GuardAir { units: self.ids()?, what: self.aim()? },
            t => return Err(DecodeError::BadTag(t)),
        })
    }
}
