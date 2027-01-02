//! Canonical state hash. Two worlds with equal hashes at a tick are treated as identical; any
//! field that influences future ticks must be fed in here, in a fixed order.

use crate::entity::{GatherPhase, Order};
use crate::world::{ShellSource, World};

struct Fnv(u64);

impl Fnv {
    fn u64(&mut self, v: u64) {
        for b in v.to_le_bytes() {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    fn i64(&mut self, v: i64) {
        self.u64(v as u64);
    }
}

impl crate::map::MapDef {
    /// Fingerprint of everything the sim reads from a map. Replays store it, so a changed map
    /// file (a submodule bump, an importer change) is reported as such, not as a divergence.
    pub fn fingerprint(&self) -> u64 {
        let mut h = Fnv(0xcbf2_9ce4_8422_2325);
        h.i64(self.width.0);
        h.i64(self.height.0);
        for list in [
            &self.spawns.iter().map(|&p| (p, 0)).collect::<Vec<_>>(),
            &self.supply_piles,
            &self.tech.iter().map(|t| (t.at, (t.kind as i64) << 32 | t.facing.0 as i64)).collect(),
        ] {
            h.u64(list.len() as u64);
            for &(p, amount) in list {
                h.i64(p.x.0);
                h.i64(p.y.0);
                h.i64(amount);
            }
        }
        // Hashed only when present, so open-ground maps (Crater Ridge) keep their fingerprint.
        for cells in [&self.terrain, &self.decks] {
            if cells.iter().any(|&b| b) {
                h.u64(cells.len() as u64);
                for (i, _) in cells.iter().enumerate().filter(|&(_, &b)| b) {
                    h.u64(i as u64);
                }
            }
        }
        // Hashed only when present, so maps without them keep their fingerprint.
        if !self.civilians.is_empty() {
            h.u64(self.civilians.len() as u64);
            for c in &self.civilians {
                for v in [c.at.x.0, c.at.y.0, c.radius.0, c.body[0].0, c.body[1].0, c.facing.0 as i64] {
                    h.i64(v);
                }
            }
        }
        // Hashed only when present, so flat maps (Crater Ridge) keep their fingerprint.
        if !self.heights.z.is_empty() {
            h.i64(self.heights.step.0);
            h.u64(((self.heights.w as u64) << 32) | self.heights.h as u64);
            for z in &self.heights.z {
                h.i64(z.0);
            }
        }
        // Hashed only when present, so maps without bridges keep their fingerprint.
        for b in &self.bridges {
            for v in [b.a.x.0, b.a.y.0, b.b.x.0, b.b.y.0, b.width.0, b.hp.map_or(-1, i64::from)] {
                h.i64(v);
            }
        }
        // Hashed only when present, so maps without trains keep their fingerprint.
        for t in &self.trains {
            for p in &t.line {
                for v in [p.at.x.0, p.at.y.0, p.along.0, p.under as i64] {
                    h.i64(v);
                }
            }
            t.cars.iter().for_each(|c| h.i64(c.0));
            // Only on a line that ends, so the others keep theirs.
            t.stations.iter().filter(|_| t.open).for_each(|s| h.i64(s.0));
        }
        // Hashed only when present, so maps without ways keep their fingerprint.
        for w in &self.ways {
            h.u64((w.to as u64) << 32 | w.side as u64);
            for p in &w.points {
                h.i64(p.x.0);
                h.i64(p.y.0);
            }
        }
        h.0
    }
}

impl World {
    pub fn state_hash(&self) -> u64 {
        let mut h = Fnv(0xcbf2_9ce4_8422_2325);
        h.u64(self.tick as u64);
        let (s, inc) = self.rng.raw_state();
        h.u64(s);
        h.u64(inc);
        // None on a map without a railway, so matches there hash as before.
        for t in &self.trains {
            h.i64(t.along.0);
            h.i64(t.speed.0);
            if let Some(stop) = t.stop {
                h.i64(stop.0);
            }
        }
        for p in &self.players {
            h.u64(p.faction as u64);
            h.i64(p.credits);
            h.i64(p.power_supply as i64);
            h.i64(p.power_drain as i64);
            h.u64(p.defeated as u64);
            // Only when set, so hashes of matches without generals (the golden replay) are
            // unchanged.
            if let Some(g) = p.general {
                h.u64(0x6e6e_0000 | g.0 as u64);
            }
            // Every filled power slot, tagged with its index.
            for (slot, t) in p.power_ready.iter().enumerate() {
                if let Some(t) = t {
                    h.u64(0x7077_0000_0000 | (slot as u64) << 32 | *t as u64);
                }
            }
            // Only once something is researched, so matches without upgrades hash as before.
            for u in &p.upgrades {
                h.u64(0x7570_0000 | u.0 as u64);
            }
            // Only once set, so matches without stealth hash as before.
            if p.hit_by_stealth {
                h.u64(0x6873_7468);
            }
            // Only on a team, so matches without teams (every replay before v13) hash as before.
            if p.team != 0 {
                h.u64(0x7465_616d_0000 | p.team as u64);
            }
            // Only under rules with ranks in a match, so others hash as before.
            if p.skill != 0 || p.points != 0 {
                h.u64(0x736b_0000_0000_0000 | (p.points as u64) << 32 | p.skill as u64);
            }
            if p.forgiving {
                h.u64(0x666f_7267);
            }
            if p.spy_until != 0 {
                h.u64(0x7370_7900_0000_0000 | p.spy_until as u64);
            }
            for s in &p.sciences {
                h.u64(0x7363_0000 | s.0 as u64);
            }
        }
        h.u64(self.superweapons as u64);
        // Only with someone in the match who feels it.
        if let Some(o) = self.outage {
            h.u64(0x6c69_6e6b);
            h.u64((o.from as u64) << 32 | o.until as u64);
        }
        for v in &self.visions {
            v.hash_into(|x| h.u64(x));
        }
        for ai in self.ai.iter().flatten() {
            ai.hash_into(|x| h.u64(x));
        }
        h.u64(self.entities.slot_count() as u64);
        for e in self.entities.iter() {
            h.u64(e.id.index as u64);
            h.u64(e.id.generation as u64);
            h.u64(e.def.0 as u64);
            h.u64(e.owner.map_or(u64::MAX, |o| o.0 as u64));
            h.i64(e.pos.x.0);
            h.i64(e.pos.y.0);
            h.i64(e.hp as i64);
            hash_order(&mut h, e.order);
            // Only with orders waiting, so matches without them hash as before.
            for &o in &e.steps {
                h.u64(0x7374_6570);
                hash_order(&mut h, o);
            }
            h.i64(e.cargo);
            h.u64(e.construction.map_or(u64::MAX, u64::from));
            if let Some(t) = e.selling {
                h.u64(0x7365_6c6c);
                h.u64(t as u64);
            }
            if let Some(o) = e.hole {
                h.u64(0x686f_6c65_0000 | (o.bare as u64) << 8 | o.worker.is_some() as u64);
                h.i64(o.hp as i64);
                h.u64(o.until as u64);
                h.u64(o.worker.map_or(u64::MAX, |w| ((w.index as u64) << 32) | w.generation as u64));
            }
            if e.gear != 0 {
                h.u64(0x0067_6561_7200 | e.gear as u64);
            }
            if e.bound {
                h.u64(0x0062_6f75_6e64);
            }
            if let Some(s) = e.sick {
                h.u64(0x7369_636b_0000_0000 | s.damage as u64);
                h.u64(((s.next as u64) << 32) | s.until as u64);
                id(&mut h, s.by);
                h.u64(s.owner.0 as u64);
            }
            if let Some(f) = e.fire {
                h.u64(0x6669_7265_0000_0000 | f.taken as u64);
                h.u64(((f.last as u64) << 32) | f.since.unwrap_or(u32::MAX) as u64);
                id(&mut h, f.by);
                h.u64(f.owner.0 as u64);
            }
            if let Some(t) = e.door {
                h.u64(0x646f_6f72);
                h.u64(t as u64);
            }
            if e.pace.0 != crate::fixed::Fx::ZERO {
                h.i64(e.pace.0.0);
                h.u64(e.pace.1 as u64);
            }
            if let Some((of, place)) = e.formation {
                h.u64(0x666f_726d << 32 | of as u64);
                h.i64(place.x.0);
                h.i64(place.y.0);
            }
            h.u64(e.queue.len() as u64);
            for q in &e.queue {
                match q.item {
                    crate::entity::Product::Unit(d) => h.u64(d.0 as u64),
                    crate::entity::Product::Upgrade(u) => h.u64(0x7570_0000 | u.0 as u64),
                }
                h.u64(q.progress as u64);
            }
            h.i64(e.resource);
            h.u64(e.home.map_or(u64::MAX, |w| ((w.index as u64) << 32) | w.generation as u64));
            h.u64(e.powered as u64);
            h.u64(e.income_ticks as u64);
            h.u64(e.cooldown as u64);
            h.u64(e.experience as u64);
            // Only part way through a clip, so matches without clips hash as before.
            if e.clip_spent != 0 {
                h.u64(0x636c_6970_0000_0000 | e.clip_spent as u64);
            }
            // Only once a gun that spins up has fired, so matches without one hash as before.
            if e.streak != 0 {
                h.u64(0x7370_696e_0000_0000 | e.streak as u64);
                h.u64(e.streak_until as u64);
            }
            if e.massed {
                h.u64(0x686f_7264_6500_0000);
            }
            // Only once a stealth unit has fired, so matches without stealth hash as before.
            if let Some(t) = e.revealed_until {
                h.u64(0x7276_0000_0000 | t as u64);
            }
            if e.scrambled {
                h.u64(0x7363_7261);
            }
            // Only once an ability has been used, so matches without one hash as before; the
            // first slot's as it was before units had more.
            for (slot, &at) in e.ability_at.iter().enumerate().filter(|&(_, &at)| at != 0) {
                h.u64(0x6162_0000_0000 | (slot as u64) << 40 | at as u64);
            }
            // Only while a shock wave has it in the air.
            if let Some(t) = e.thrown {
                for v in [t.speed.x.0, t.speed.y.0, t.climb.0, t.height.0, t.spin[0] as i64, t.spin[1] as i64] {
                    h.i64(v);
                }
                h.u64(0x7468_0000_0000 | (t.dazed as u64) << 32 | (t.tilt[0].0 as u64) << 16 | t.tilt[1].0 as u64);
            }
            // Only while a status is on it, so matches without them hash as before.
            for s in &e.statuses {
                h.u64(0x7374_0000_0000_0000 | (s.kind as u64) << 40 | s.until as u64);
                h.i64(s.percent as i64);
            }
            // Only once touched by interference or a point defence.
            if e.subdued != 0 {
                h.u64(0x7375_6264_0000_0000 | e.subdued as u64);
            }
            if e.busy_until != 0 {
                h.u64(0x6275_7379_0000_0000 | e.busy_until as u64);
            }
            if e.packing != 0 {
                h.u64(0x7061_636b_0000_0000 | e.packing as u64);
            }
            if e.second_at != 0 {
                h.u64(0x7365_636f_0000_0000 | e.second_at as u64);
            }
            // Only for planes, so matches without them hash as before.
            if let Some(f) = e.flight {
                use crate::entity::FlightPhase as Phase;
                let (phase, at) = match f.phase {
                    Phase::Parked { loaded } => (0, loaded),
                    Phase::Leaving { at } => (1, at),
                    Phase::Aloft { idle } => (2, idle),
                    Phase::Landing => (3, 0),
                    Phase::Taxi { leg } => (4, leg as u32),
                };
                h.u64(0x666c_0000_0000_0000 | (f.stand as u64) << 40 | (phase as u64) << 32 | at as u64);
                h.u64(f.field.map_or(u64::MAX, |w| ((w.index as u64) << 32) | w.generation as u64));
            }
            if let Some((target, at)) = e.aim {
                h.u64(0x6169_6d00_0000_0000 | at as u64);
                id(&mut h, target);
            }
            // Only once it has turned.
            if (e.hull.0, e.turret.0, e.laid) != (0, 0, 0) {
                h.u64(0x7475_0000_0000_0000 | (e.hull.0 as u64) << 16 | e.turret.0 as u64);
                h.u64(e.laid as u64);
            }
            if let Some(t) = e.flares {
                h.u64(0x666c_6172_0000_0000 | t as u64);
            }
            if let Some(t) = e.laying {
                h.u64(0x6c61_7969);
                id(&mut h, t);
            }
            // Only what is so, so matches without any of it hash as before.
            for (tag, what) in [
                (1, e.switched.then_some(1)),
                (2, e.disguise.map(|d| d.0 as u64)),
                (3, e.fitting.map(|f| (f.0.0 as u64) << 32 | f.1 as u64)),
                (4, e.rigged.map(|b| (b.damage as u64) << 32 ^ b.radius.0 as u64)),
                (5, e.carrier.map(|c| (c.index as u64) << 32 | c.generation as u64)),
                (6, (e.crew_lost != 0).then_some((e.crew_lost as u64) << 32 | e.crew_back as u64)),
                (7, e.plan.map(|p| (p.0 as u64) << 32 | p.1 as u64)),
                (8, e.launch_at.map(u64::from)),
                (9, e.fitted.then_some(1)),
                (10, (e.gun_at != 0).then_some(e.gun_at as u64)),
                (18, e.soaking.map(|s| (s.0 as u64) << 32 | (s.1 as u64) << 16 ^ s.2 as u64)),
                (11, e.trap.map(|t| (t.0.0 as u64) << 32 | t.1.damage as u64)),
                (12, e.leaves.map(|c| (c.index as u64) << 32 | c.generation as u64)),
                (13, (e.exit_at != 0).then_some(e.exit_at as u64)),
                (14, (e.refill_at != 0).then_some(e.refill_at as u64)),
                (15, e.forced.map(|c| (c.index as u64) << 32 | c.generation as u64)),
                (16, e.thief.map(|d| d.0 as u64)),
                (17, e.under.then_some(1)),
            ] {
                if let Some(what) = what {
                    h.u64(0x6f75_7400 | tag);
                    h.u64(what);
                }
            }
            if let Some(m) = &e.mob {
                h.u64(0x6d6f_6200_0000_0000 | (m.called as u64) << 16 ^ m.were as u64);
                h.u64((m.door as u64) << 32 | m.lost as u64);
                m.of.into_iter().for_each(|of| id(&mut h, of));
                m.due.iter().for_each(|&t| h.u64(t as u64));
            }
            if let Some(s) = &e.sent {
                h.u64(0x7365_6e74_0000 | (s.wired as u64) << 32 | s.def.0 as u64);
                h.i64(s.weapon.damage as i64);
            }
            if e.guard_at != 0 {
                h.u64(0x6775_6172_0000_0000 | e.guard_at as u64);
            }
            // Only for units inside something, so matches without garrisons hash as before.
            if let Some(c) = e.inside {
                h.u64(0x6761_7272);
                id(&mut h, c);
            }
            // Only once a rally point is set, so matches without one hash as before.
            if let Some(r) = e.rally {
                h.u64(0x7261_6c6c);
                h.i64(r.x.0);
                h.i64(r.y.0);
            }
            h.u64(e.last_hit.map_or(u64::MAX, u64::from));
            h.u64(e.idle as u64);
            h.u64(match e.deploy {
                crate::entity::DeployState::Packed => 0,
                crate::entity::DeployState::Deploying(t) => 1 << 32 | t as u64,
                crate::entity::DeployState::Deployed => 2 << 32,
                crate::entity::DeployState::Packing(t) => 3 << 32 | t as u64,
            });
            h.i64(e.stuck.0.x.0);
            h.i64(e.stuck.0.y.0);
            h.u64(e.stuck.1 as u64);
            h.u64(e.hindered as u64);
            if let Some((t, at, tick)) = e.spot {
                h.u64(t.index as u64);
                h.i64(at.at.x.0);
                h.i64(at.at.y.0);
                h.u64(tick as u64 | below(at.under));
            }
            let r = &e.route;
            h.u64(r.key);
            h.u64(r.round);
            match r.target {
                Some(t) => {
                    h.i64(t.at.x.0);
                    h.i64(t.at.y.0);
                }
                None => h.u64(u64::MAX),
            }
            h.u64(r.partial as u64 | below(r.target.is_some_and(|t| t.under)));
            h.u64(r.waypoints.len() as u64);
            for p in &r.waypoints {
                h.i64(p.at.x.0);
                h.i64(p.at.y.0);
                if p.under {
                    h.u64(0x756e_6465_7200);
                }
            }
            // Only while the unit walked last tick: steering reads it next tick.
            if e.vel != crate::fixed::Vec2::ZERO {
                h.u64(0x7665_6c00);
                h.i64(e.vel.x.0);
                h.i64(e.vel.y.0);
            }
        }
        h.u64(self.shells.len() as u64);
        for s in &self.shells {
            id(&mut h, s.shooter);
            h.u64(s.owner.0 as u64);
            h.i64(s.from.x.0);
            h.i64(s.from.y.0);
            h.i64(s.at.x.0);
            h.i64(s.at.y.0);
            h.u64(s.fired as u64);
            h.u64(s.lands as u64);
            h.i64(s.damage as i64);
            h.i64(s.radius.0);
            h.u64((s.spares as u64) << 32 | s.kind as u64 | below(s.under));
            if let Some(o) = s.outer {
                h.i64(o.damage as i64);
                h.i64(o.radius.0 << o.fades as u32);
            }
            if s.neutron != crate::fixed::Fx::ZERO {
                h.i64(s.neutron.0);
            }
            if let Some(k) = s.shock {
                h.i64(k.force.0);
            }
            if let Some(r) = s.residue {
                h.i64(r.radius.0);
                h.u64((r.damage as u64) << 32 | r.ticks as u64);
            }
        }
        // Only while one is in the air, so matches without them hash as before.
        for b in &self.bolts {
            id(&mut h, b.shooter);
            h.u64(0x626f_6c74 | (b.owner.0 as u64) << 32);
            h.u64(b.def.0 as u64);
            match b.target {
                Some(t) => id(&mut h, t),
                None => h.u64(u64::MAX),
            }
            h.i64(b.at.x.0);
            h.i64(b.at.y.0);
            h.u64((b.fired as u64) << 32 | b.lands as u64);
            h.i64(b.weapon.damage as i64 | below(b.under) as i64);
            if b.lured {
                h.u64(0x6c75_7265);
            }
            if let Some(w) = b.weapon.wave {
                h.i64(w.damage as i64);
            }
        }
        h.u64(self.formations as u64);
        self.hash_ropes(|v| h.u64(v));
        // Only once there are clouds, so matches without them hash as before.
        for c in &self.clouds {
            h.u64(0x636c_6f75 | (c.owner.0 as u64) << 32 | below(c.under));
            h.i64(c.at.x.0);
            h.i64(c.at.y.0);
            h.i64(c.radius.0);
            h.i64(c.damage as i64);
            h.u64(((c.from as u64) << 32) | c.until as u64);
            h.u64(c.kind as u64 | (c.every as u64) << 8 | (c.swells as u64) << 32);
            if c.drift != crate::fixed::Vec2::ZERO {
                h.i64(c.drift.x.0);
                h.i64(c.drift.y.0);
            }
        }
        // Only once shells have fallen that make a storm together.
        for e in &self.embers {
            h.u64(0x656d_6272_0000_0000 | e.tick as u64);
            h.i64(e.at.x.0);
            h.i64(e.at.y.0);
            h.i64(e.storm.cloud.damage as i64);
            h.u64(((e.storm.count as u64) << 32) | e.storm.ticks as u64);
        }
        // Only while an area power is on its way, so matches without them hash as before.
        for f in &self.fields {
            let d = f.field;
            h.u64(0x6669_656c_0000 | (f.owner.0 as u64) << 8 | f.slot as u64);
            h.i64(f.at.x.0);
            h.i64(f.at.y.0);
            h.u64(f.lands as u64);
            h.i64(d.radius.0);
            h.u64(((d.delay_ticks as u64) << 32) | d.ticks as u64);
            h.i64(d.hp as i64);
            h.u64(((d.emp as u64) << 1) | d.vehicles as u64);
            for (kind, percent) in
                d.allies.iter().chain(&d.enemies).map(|s| s.map_or((u64::MAX, 0), |(k, p)| (k as u64, p)))
            {
                h.u64(kind);
                h.i64(percent as i64);
            }
        }
        // Only while a blast is on its way, so matches without them hash as before.
        for b in &self.blasts {
            id(&mut h, b.shooter);
            let source = match b.source {
                ShellSource::Blast { def } => def.0 as u64,
                ShellSource::Power { slot, .. } => 1 << 32 | slot as u64,
                ShellSource::Gun { def, .. } => 2 << 32 | def.0 as u64,
            };
            h.u64(0x626c_0000 | (b.owner.0 as u64) << 16 | source);
            h.i64(b.at.x.0);
            h.i64(b.at.y.0);
            h.u64(b.lands as u64);
            let x = b.blast;
            h.i64(x.damage as i64);
            h.i64(x.radius.0);
            h.u64((x.spares as u64) << 32 | (x.kind as u64) << 8 | below(b.under));
            if let Some(c) = x.cloud {
                h.i64(c.radius.0);
                h.i64(c.damage as i64);
                h.u64((c.ticks as u64) << 32 | (c.every as u64) << 8 | c.kind as u64);
                h.u64((c.delay as u64) << 32 | c.swells as u64);
            }
            if let Some(o) = x.outer {
                h.i64(o.damage as i64);
                h.i64(o.radius.0 << o.fades as u32);
            }
            if let Some(k) = x.shock {
                h.i64(k.force.0);
            }
            if let Some(on) = b.on {
                id(&mut h, on);
            }
            // Only what a building may hold back, so matches without a Scud Storm hash as before.
            if let Some((l, site)) = b.launch.and_then(|l| Some((l, l.site?))) {
                h.u64(0x6c69_6674_0000_0000 | l.tick as u64);
                id(&mut h, site);
            }
        }
        // Only while a mine lies, so matches without them hash as before.
        for m in &self.mines {
            let source = match m.source {
                ShellSource::Power { slot, .. } => slot as u64,
                ShellSource::Blast { def } | ShellSource::Gun { def, .. } => 1 << 48 | (def.0 as u64) << 32,
            };
            h.u64(0x6d69_6e65_0000 | (m.owner.0 as u64) << 8 | source);
            h.i64(m.at.x.0);
            h.i64(m.at.y.0);
            h.i64(m.radius.0);
            h.i64(m.blast.damage as i64);
            h.i64(m.blast.radius.0);
        }
        for f in &self.minefields {
            h.u64(0x6669_656c_6400 | f.owner.0 as u64);
            id(&mut h, f.home);
            h.i64(f.at.x.0);
            h.i64(f.at.y.0);
            h.u64((f.left as u64) << 32 | f.hit as u64);
            for &(who, at) in &f.steps {
                id(&mut h, who);
                h.i64(at.x.0);
                h.i64(at.y.0);
            }
        }
        for c in &self.crates {
            h.u64(0x6372_6174 << 32 | below(c.under) >> 9 | c.until as u64);
            h.i64(c.at.x.0);
            h.i64(c.at.y.0);
            h.u64(c.by.map_or(u64::MAX, |b| ((b.index as u64) << 32) | b.generation as u64));
        }
        // Only while something is looked at from above.
        let looks = self.looks.iter().map(|p| (0x6c6f_6f6b_0000, p));
        for (tag, p) in self.pings.iter().map(|p| (0x7069_6e67_0000, p)).chain(looks) {
            h.u64(tag | p.owner.0 as u64);
            h.i64(p.at.x.0);
            h.i64(p.at.y.0);
            h.i64(p.radius.0);
            h.u64(p.until as u64);
        }
        // Only while there is a bug, or a volley has more to send.
        for b in &self.bugs {
            h.u64(0x6275_6700 | b.owner.0 as u64);
            id(&mut h, b.on);
            h.u64(b.until as u64);
        }
        for l in &self.launches {
            h.u64(0x766f_6c6c_0000 | (l.owner.0 as u64) << 32 | l.def.0 as u64);
            h.u64(l.at_tick as u64);
            h.u64(l.site.map_or(0, |s| 1 + s.index as u64));
            h.u64(l.homes.is_some() as u64);
            for v in [l.from.x.0, l.from.y.0, l.to.x.0, l.to.y.0, l.blast.damage as i64] {
                h.i64(v);
            }
        }
        // Only while something comes down, so matches without such powers hash as before.
        for d in &self.drops {
            h.u64(0x6472_6f70_0000 | (d.owner.0 as u64) << 8 | d.slot as u64);
            h.i64(d.at.x.0);
            h.i64(d.at.y.0);
            h.u64(d.lands as u64);
            if d.rank > 0 {
                h.u64(0x7261_6e6b_0000 | d.rank as u64);
            }
            h.u64(match d.cargo {
                crate::defs::Cargo::Unit(def) => def.0 as u64,
                crate::defs::Cargo::Supplies(credits) => 2 << 32 | credits as u64,
                crate::defs::Cargo::Mines { count, .. } => 1 << 32 | count as u64,
                crate::defs::Cargo::Bomb(_) | crate::defs::Cargo::Field(_) => 2 << 32,
            });
        }
        for b in &self.beams {
            h.u64(0x6265_616d_0000 | (b.owner.0 as u64) << 8 | b.slot as u64);
            id(&mut h, b.site);
            for p in [b.at, b.along, b.foot, b.sent.unwrap_or(b.foot)] {
                h.i64(p.x.0);
                h.i64(p.y.0);
            }
            h.u64(((b.from as u64) << 32) | b.until as u64);
            h.u64((b.sent_at as u64) << 2 | (b.fast as u64) << 1 | b.sent.is_some() as u64);
        }
        // Only once a bridge has been hurt, so matches without that hash as before.
        self.bridges.hash_into(|x| h.u64(x));
        // Only once there is any, so matches on flat maps hash as before.
        if self.levelled != 0 {
            h.u64(0x6c65_7665_6c00);
            h.u64(self.levelled);
        }
        // Only in a mission, so other matches hash as before. What was said is output only.
        if let Some(m) = &self.mission {
            h.u64(0x6d69_7373_0000 | m.id.0 as u64);
            for s in &m.objectives {
                h.u64(*s as u64);
            }
            for &f in &m.fired {
                h.u64(f as u64);
            }
            for &(tag, e) in &m.tags {
                h.u64(tag as u64);
                id(&mut h, e);
            }
            h.u64(m.result.map_or(2, u64::from));
            // Only when set, so missions on Normal without scripts hash as before.
            if m.difficulty != crate::mission::Difficulty::Normal {
                h.u64(0x6469_6600 | m.difficulty as u64);
            }
            for s in &m.squads {
                h.u64(0x7371_0000 | (s.owner.0 as u64) << 8 | s.tag.map_or(0xff, u64::from));
                hash_script(&mut h, s.script);
                h.u64(((s.leg as u64) << 32) | s.since as u64);
                for &u in &s.units {
                    id(&mut h, u);
                }
            }
        }
        h.0
    }
}

fn id(h: &mut Fnv, e: crate::entity::EntityId) {
    h.u64(((e.index as u64) << 32) | e.generation as u64);
}

fn hash_script(h: &mut Fnv, s: crate::mission::Script) {
    use crate::mission::Script;
    match s {
        Script::Hold => h.u64(0),
        Script::Patrol(p) | Script::Route(p) | Script::Convoy(p) => {
            h.u64(match s {
                Script::Patrol(_) => 1,
                Script::Route(_) => 2,
                _ => 4,
            });
            for &(x, y) in p {
                h.i64(x);
                h.i64(y);
            }
        }
        Script::Guard(a) => {
            h.u64(3);
            h.i64(a.at.0);
            h.i64(a.at.1);
            h.i64(a.radius);
        }
    }
}

/// Marks what goes on under a bridge, and leaves all else as it was before there was any of that.
fn below(under: bool) -> u64 {
    (under as u64) << 40
}

fn hash_order(h: &mut Fnv, o: Order) {
    match o {
        Order::Idle => h.u64(0),
        Order::Move { target, under, pace } => {
            h.u64(1 | below(under));
            h.i64(target.x.0);
            h.i64(target.y.0);
            h.i64(pace.0);
        }
        Order::Gather { pile, phase } => {
            h.u64(2);
            id(h, pile);
            match phase {
                GatherPhase::ToPile => h.u64(0),
                GatherPhase::Loading { ticks_left } => {
                    h.u64(1);
                    h.u64(ticks_left as u64);
                }
                GatherPhase::ToDepot { depot } => {
                    h.u64(2);
                    id(h, depot);
                }
                GatherPhase::Unloading { depot, ticks_left } => {
                    h.u64(3);
                    id(h, depot);
                    h.u64(ticks_left as u64);
                }
                GatherPhase::Waiting => h.u64(4),
            }
        }
        Order::Construct { site } => {
            h.u64(3);
            id(h, site);
        }
        Order::Attack { target } => {
            h.u64(4);
            id(h, target);
        }
        Order::AttackMove { dest, under, pace, engaged } => {
            h.u64(5 | below(under));
            h.i64(dest.x.0);
            h.i64(dest.y.0);
            h.i64(pace.0);
            h.u64(engaged.map_or(u64::MAX, |e| ((e.index as u64) << 32) | e.generation as u64));
        }
        Order::Garrison { container } => {
            h.u64(6);
            id(h, container);
        }
        Order::Escort { leader } => {
            h.u64(14);
            id(h, leader);
        }
        Order::Strike { target, at, by } => {
            h.u64(17);
            h.u64(target.map_or(u64::MAX, |e| ((e.index as u64) << 32) | e.generation as u64));
            h.i64(at.x.0);
            h.i64(at.y.0);
            id(h, by);
        }
        Order::Repair { target } => {
            h.u64(10);
            id(h, target);
        }
        Order::Cast { slot, aim } => {
            h.u64(9);
            h.u64(slot as u64);
            match aim {
                crate::command::Aim::Here => h.u64(0),
                crate::command::Aim::Unit(t) => {
                    h.u64(2);
                    id(h, t);
                }
                crate::command::Aim::Point(p) => {
                    h.u64(1);
                    h.i64(p.x.0);
                    h.i64(p.y.0);
                }
            }
        }
        Order::Sortie { aim, exit, slot, dropped, next } => {
            h.u64(7);
            h.i64(aim.x.0);
            h.i64(aim.y.0);
            h.i64(exit.x.0);
            h.i64(exit.y.0);
            h.u64(((slot as u64) << 32) | dropped as u64);
            h.u64(next as u64);
        }
        Order::Orbit { at, aim, slot, until, prey, spot, steady } => {
            h.u64(11);
            for p in [at, aim, spot] {
                h.i64(p.x.0);
                h.i64(p.y.0);
            }
            h.u64(((slot as u64) << 32) | until as u64);
            h.u64(prey.map_or(u64::MAX, |t| ((t.index as u64) << 32) | t.generation as u64));
            h.u64(steady as u64);
        }
        Order::AttackBridge { bridge } => h.u64(0x6162_0000 | bridge as u64),
        Order::RepairBridge { bridge } => h.u64(0x7262_0000 | bridge as u64),
        Order::Hold { engaged } => {
            h.u64(15);
            h.u64(engaged.map_or(u64::MAX, |e| ((e.index as u64) << 32) | e.generation as u64));
        }
        Order::AttackGround { at, under } => {
            h.u64(0x6174_6772 | below(under));
            h.i64(at.x.0);
            h.i64(at.y.0);
        }
        Order::Guard { ward, at, under, within, engaged, air } => {
            h.u64(if air { 0x1_0010 } else { 16 } | below(under));
            for e in [ward, engaged] {
                h.u64(e.map_or(u64::MAX, |e| ((e.index as u64) << 32) | e.generation as u64));
            }
            h.i64(at.x.0);
            h.i64(at.y.0);
            h.i64(within.0);
        }
        Order::Avenge { post, under, target } => {
            h.u64(17 | below(under));
            h.u64(target.map_or(u64::MAX, |e| ((e.index as u64) << 32) | e.generation as u64));
            h.i64(post.x.0);
            h.i64(post.y.0);
        }
    }
}
