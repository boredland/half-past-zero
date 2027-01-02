//! How a superweapon gets ready: doors that open and a missile that comes up before it may be
//! fired, rockets that leave one by one, a cannon that unfolds and packs up again. All of it follows
//! from when the building is ready (`Entity::launch_at`) and from what it has sent on its way.

use g2_sim::{Entity, World};

const TICKS: f32 = g2_sim::TICKS_PER_SECOND as f32;

/// When a superweapon moves, in seconds.
#[derive(Clone, Copy)]
struct Timing {
    /// It begins to open so long before it is ready, and is open so long after that.
    lead: f32,
    opens: f32,
    /// After its last shot it stays as it is for so long, and closes for so long.
    stays: f32,
    closes: f32,
    /// Its rockets stand in the open: what comes up, once it has closed, are the next ones.
    bare: bool,
}

/// src: Zero Hour's `MissileLauncherBuildingUpdate` of the nuclear missile (`DoorOpenTime`,
/// `DoorWaitOpenTime`, `DoorCloseTime`), `ParticleUplinkCannonUpdate` (`RaiseAntennaTime`, and
/// `ReadyDelayTime` after it) and the `ClipReloadTime` of `ScudStormWeapon`, "give it time to sink into
/// the ground". How long the new Scuds take to come up is ours.
fn timing(name: &str) -> Option<Timing> {
    Some(match name {
        "APA Nuclear Silo" => Timing { lead: 8.0, opens: 8.0, stays: 2.0, closes: 8.0, bare: false },
        "EU Orbital Cannon" => Timing { lead: 6.667, opens: 4.667, stays: 0.0, closes: 4.667, bare: false },
        "GLA Scud Storm" => Timing { lead: 0.0, opens: 4.0, stays: 10.0, closes: 0.0, bare: true },
        _ => return None,
    })
}

/// A superweapon's last use: the ticks its first and its last shot leave or left on, and how many.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Salvo {
    first: u32,
    last: u32,
    n: u8,
}

impl Salvo {
    /// What `e` is sending or has in the air; `was` is what was known of it, as what has come down is
    /// gone from the match.
    pub fn of(world: &World, e: &Entity, was: Option<Salvo>) -> Option<Salvo> {
        let beam = world.beams().iter().find(|b| b.site == e.id);
        if let Some(b) = beam {
            return Some(Salvo { first: b.from, last: b.until, n: 1 });
        }
        let lifts = world.blasts().iter().filter(|b| Some(b.owner) == e.owner).filter_map(|b| b.launch);
        let now = lifts.filter(|l| l.from == e.pos).fold(None, |s: Option<Salvo>, l| {
            let s = s.unwrap_or(Salvo { first: l.tick, last: l.tick, n: 0 });
            Some(Salvo { first: s.first.min(l.tick), last: s.last.max(l.tick), n: s.n + 1 })
        });
        match (was, now) {
            (Some(was), Some(now)) if was.last == now.last => Some(was),
            (was, now) => now.or(was),
        }
    }

    /// How many of its shots have left by tick `now`.
    fn left(&self, now: f32) -> u8 {
        let gap = (self.last - self.first) as f32 / self.n.saturating_sub(1).max(1) as f32;
        (0..self.n).filter(|&k| self.first as f32 + k as f32 * gap <= now).count() as u8
    }
}

/// How a superweapon stands.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Stance {
    /// How far open it is, or its rockets are up, 0 to 1.
    pub open: f32,
    /// How many of its rockets have left their places.
    pub left: u8,
}

/// How `e` stands at tick `now`, a fraction of one included; nothing for what is no superweapon that
/// moves.
pub fn stance(world: &World, e: &Entity, salvo: Option<Salvo>, now: f32) -> Option<Stance> {
    let t = timing(world.rules.def(world.rules.kind(e.def)).name)?;
    let open = match e.launch_at {
        _ if t.bare => 1.0,
        Some(ready) => ((now - ready as f32) / TICKS + t.lead) / t.opens,
        None => 0.0,
    };
    let open = open.clamp(0.0, 1.0);
    // Before its first shot leaves, and after, until the last trace of its use is gone.
    let Some(s) = salvo.filter(|s| now < s.last as f32 + (t.stays + t.closes + t.opens) * TICKS) else {
        return Some(Stance { open, left: 0 });
    };
    let since = (now - s.last as f32) / TICKS - t.stays;
    Some(match t.bare {
        true if since > 0.0 => Stance { open: (since / t.opens).min(1.0), left: 0 },
        true => Stance { open: 1.0, left: s.left(now) },
        false if since < t.closes => Stance { open: open.max(1.0 - (since / t.closes).max(0.0)), left: s.left(now) },
        false => Stance { open, left: 0 },
    })
}

/// Whether `e` is open for all to see and about to be fired: steam comes out of it.
pub fn steams(world: &World, e: &Entity) -> bool {
    world.rules.def(world.rules.kind(e.def)).name == "APA Nuclear Silo" && up(world, e)
}

/// Whether the missile of `e`, if it is a silo, stands up in its shaft.
pub fn up(world: &World, e: &Entity) -> bool {
    stance(world, e, Salvo::of(world, e, None), world.tick() as f32).is_some_and(|s| s.open > 0.6 && s.left == 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use g2_sim::{CommandKind, EntityId, PlayerId};

    /// A finished superweapon called `name` with the power it takes, a tick before it is ready.
    fn armed(name: &str, faction: g2_sim::Faction, plant: &str) -> (World, EntityId, u8) {
        let forces = [
            format!("0:{name}@100,100"),
            format!("0:{plant}@150,100"),
            format!("0:{plant}@150,140"),
            "1:GLA Command Center@340,340".into(),
        ];
        let forces = forces.iter().take(if plant.is_empty() { 1 } else { 3 }).chain(&forces[3..]);
        let forces = forces.map(|s| crate::scene::force(s).unwrap()).collect();
        let world = crate::scene::set("Crater Ridge", [faction, g2_sim::Faction::Gla], 1, forces).unwrap().world;
        let e = world.entities().find(|e| world.rules.def(e.def).name == name).unwrap();
        let (id, kind) = (e.id, world.rules.kind(e.def));
        let slot = world.powers_of(PlayerId(0)).iter().position(|p| p.is_some_and(|p| p.requires == Some(kind)));
        (world, id, slot.unwrap() as u8)
    }

    /// How it stands after each tick until `ticks` after it fired, which it does `wait` ticks after it
    /// was ready; and the tick it fired on.
    fn watch(world: &mut World, id: EntityId, slot: u8, wait: u32, ticks: u32) -> (Vec<Stance>, usize) {
        let (mut all, mut salvo, mut fired) = (Vec::new(), None, None);
        loop {
            let e = world.entity(id).unwrap();
            salvo = Salvo::of(world, e, salvo);
            all.push(stance(world, e, salvo, world.tick() as f32).unwrap());
            if fired.is_none() && e.launch_at.is_some_and(|t| world.tick() == t + wait) {
                world.submit(PlayerId(0), CommandKind::Power { slot, at: g2_sim::Vec2::from_int(300, 300) });
                fired = Some(world.tick());
            }
            if fired.is_some_and(|f| world.tick() == f + ticks) {
                return (all, fired.unwrap() as usize);
            }
            world.step();
        }
    }

    #[test]
    fn a_silo_opens_before_it_is_ready_and_shuts_once_it_has_fired() {
        let (mut w, id, slot) = armed("APA Nuclear Silo", g2_sim::Faction::Apa, "APA Power Plant");
        let (all, fired) = watch(&mut w, id, slot, 30, 600);
        let ready = fired - 30;
        assert_eq!(all[ready - 241].open, 0.0, "shut until eight seconds before");
        assert!((all[ready - 120].open - 0.5).abs() < 0.02, "{:?}", all[ready - 120]);
        assert_eq!(all[fired], Stance { open: 1.0, left: 0 });
        // It leaves three seconds after the word, and the doors shut behind it.
        assert_eq!((all[fired + 80], all[fired + 95]), (Stance { open: 1.0, left: 0 }, Stance { open: 1.0, left: 1 }));
        assert!((all[fired + 90 + 60 + 120].open - 0.5).abs() < 0.03, "{:?}", all[fired + 270]);
        assert_eq!(all[fired + 420].open, 0.0);
    }

    #[test]
    fn a_cannon_unfolds_and_packs_up() {
        let (mut w, id, slot) = armed("EU Orbital Cannon", g2_sim::Faction::Eu, "EU Power Plant");
        let (all, fired) = watch(&mut w, id, slot, 100, 600);
        let ready = fired - 100;
        assert_eq!(all[ready - 201].open, 0.0);
        assert_eq!(all[ready - 59].open, 1.0, "open two seconds before");
        let beam = 75 + 300;
        assert!((fired..fired + beam).all(|t| all[t].open == 1.0), "open as long as it fires");
        assert_eq!(all[fired + beam + 145].open, 0.0);
    }

    #[test]
    fn scuds_leave_one_by_one_and_new_ones_come_up() {
        let (mut w, id, slot) = armed("GLA Scud Storm", g2_sim::Faction::Gla, "");
        let (all, fired) = watch(&mut w, id, slot, 10, 900);
        assert!(all[..fired].iter().all(|s| *s == Stance { open: 1.0, left: 0 }), "they stand there all the time");
        let left: Vec<u8> = (0..9).map(|k| all[fired + 92 + k * 15].left).collect();
        assert_eq!(left, [1, 2, 3, 4, 5, 6, 7, 8, 9]);
        let last = fired + 90 + 8 * 15;
        assert_eq!(all[last + 290].left, 9, "the rack stays empty for ten seconds");
        assert!((all[last + 300 + 60].open - 0.5).abs() < 0.03, "{:?}", all[last + 360]);
        assert_eq!(all[last + 450], Stance { open: 1.0, left: 0 });
    }
}
