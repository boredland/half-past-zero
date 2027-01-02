//! The build grid's tooltip: hovering a button shows what it makes in one of our panels above
//! the grid (both HUDs: the alpha's bottom bar has a tooltip proxy over its ability grid, but
//! its tooltip layouts draw abilities this game doesn't have). The name and, where we have written
//! it down (`about.rs`), what it is for; then from the rules its price and build time after the
//! player's modifiers, armour and hit points, the weapon and what it is strong or weak against,
//! what a building makes, researches and allows, power, and why the button would do nothing right
//! now. A power's tile and the selection's card say what theirs is for as well. A finger held on
//! any of them does what the cursor over it does (`touch.rs`).

use bevy::prelude::*;
use g2_sim::defs::HP_SCALE;
use g2_sim::{Armour, Class, DefId, PlayerId, Weapon, World};

use crate::hud::Slot;
use crate::input::Selection;
use crate::keys::Keys;
use crate::sim::Sim;
use crate::theme::{BAD, MUTED, TEXT};

/// Headless only (`--hover-slot N`): show the tooltip of grid button N as if hovered.
#[derive(Resource)]
pub struct HoverSlot(pub usize);

/// Headless only (`--hover-power N`): the same for the power in slot N.
#[derive(Resource)]
pub struct HoverPower(pub usize);

/// One line of a tooltip, by how it is drawn.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Line {
    Title(String),
    /// What it is for, in our own words.
    Purpose(&'static str),
    Info(String),
    /// Why the button would do nothing now.
    Warn(String),
}

#[derive(Component)]
struct Tip;

pub struct TooltipPlugin;

impl Plugin for TooltipPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, show.after(crate::menu::MenuSet));
    }
}

fn armour_name(a: Armour) -> &'static str {
    match a {
        Armour::Infantry => "infantry",
        Armour::Light => "light",
        Armour::Heavy => "heavy",
        Armour::Structure => "structures",
    }
}

fn seconds(ticks: u32) -> String {
    let tenths = (ticks * 10).div_ceil(g2_sim::TICKS_PER_SECOND);
    if tenths.is_multiple_of(10) { format!("{} s", tenths / 10) } else { format!("{}.{} s", tenths / 10, tenths % 10) }
}

/// Damage as the player is shown it: the rules count in hundredths.
fn shown(damage: i32) -> String {
    let tenths = damage / (HP_SCALE / 10);
    if tenths % 10 == 0 { format!("{}", tenths / 10) } else { format!("{}.{}", tenths / 10, tenths % 10) }
}

/// What a hit leaves on the ground: "fire, 20 a second for 2.5 s".
fn lies(c: g2_sim::defs::Residue) -> String {
    use g2_sim::defs::DamageKind;
    let what = match c.kind {
        DamageKind::Flame => "fire",
        DamageKind::Radiation => "radiation",
        _ => "poison",
    };
    let a_second = c.damage * g2_sim::TICKS_PER_SECOND as i32 / c.every as i32;
    format!("{what}, {} a second for {}", shown(a_second), seconds(c.ticks))
}

/// The same of ground that somebody has poisoned: how bad it is, not for how long.
fn lies_there(c: g2_sim::defs::Residue) -> String {
    format!("poisoned, {} a second,", shown(c.damage * g2_sim::TICKS_PER_SECOND as i32 / c.every as i32))
}

/// What a kind of damage is for, by Zero Hour's armour tables.
fn against(kind: g2_sim::defs::DamageKind) -> &'static str {
    use g2_sim::defs::DamageKind::*;
    match kind {
        SmallArms | Vulcan | Gatling => "Strong against infantry, weak against tanks",
        ArmourPiercing | InfantryMissile => "Strong against vehicles, weak against infantry",
        JetMissile | StealthJetMissile => "Strong against everything but jeeps",
        Explosion | Molotov => "Hurts everything alike",
        Bomb | ParticleBeam => "Hurts everything, buildings most",
        Mine => "Hurts everything but buildings",
        Flame => "Strong against infantry, weak against tanks and buildings",
        Poison => "Strong against infantry, harmless to buildings",
        Radiation => "Strong against infantry, harmless to buildings",
        Sniper | Laser | Melee | Microwave | Stun => "Hurts infantry only",
        Crush => "Crushes infantry",
        SubdualVehicle => "Stops vehicles, does no harm",
        SubdualBuilding => "Shuts buildings down, does no harm",
    }
}

/// "Weapon 40, range 35, every 1.5 s, ground only" and what its damage is for.
fn weapon_lines(label: &str, w: Weapon) -> Vec<Line> {
    // It harms nobody, it only points.
    if w.damage == 0 && w.mark.is_some() {
        let line = format!("Points out enemies at range {}: everyone fires faster at those", w.range.to_f32().round());
        return vec![Line::Info(line)];
    }
    let reach = match w.targets {
        g2_sim::defs::Targets::Ground => ", ground only",
        g2_sim::defs::Targets::Air => ", air only",
        g2_sim::defs::Targets::Both => ", ground and air",
    };
    let shell = if w.shell.is_some() { " shells" } else { "" };
    let gun = Line::Info(format!(
        "{label}{shell} {}, range {}, every {}{reach}",
        shown(w.damage),
        w.range.to_f32().round(),
        seconds(w.cooldown_ticks)
    ));
    let mut out = vec![gun, Line::Info(against(w.kind).to_owned())];
    if w.jolt > 0 {
        out.push(Line::Info(format!("Stops the vehicle it hits for {}", seconds(w.jolt))));
    }
    if let Some(d) = w.sends {
        let d = g2_rules::rules().def(d);
        let name = d.name.split_once(' ').map_or(d.name, |n| n.1);
        let many = w.clip.map_or(1, |c| c.shots);
        let count = if many > 1 { format!(", up to {many} at once") } else { String::new() };
        out.push(Line::Info(format!("Sends: {name}, {} hp, can be shot down{count}", d.hp / HP_SCALE)));
    }
    if w.rams {
        out.push(Line::Info("Runs into its target, and is gone".into()));
    }
    if w.mark.is_some() {
        out.push(Line::Info("Everyone fires faster at what it points out".into()));
    }
    if let Some(c) = w.residue {
        out.push(Line::Info(format!("Leaves {} on the ground", lies(c))));
    }
    if let Some(s) = w.storm {
        out.push(Line::Info(format!("{} hits close together start a firestorm", s.count)));
    }
    if w.empties > 0 {
        out.push(Line::Info(format!("Kills {} of those in a building with each shot", w.empties)));
    }
    out
}

/// What a unit's abilities and parting blast do, a line each: "R: Capture, takes over a
/// building at range 1, takes 20 s, every 15 s".
pub fn ability_lines(def: &g2_sim::Def, keys: &Keys) -> Vec<String> {
    let mut out = Vec::new();
    for (a, key) in def.abilities.iter().zip(crate::keys::ABILITIES) {
        let key = keys.shown(key);
        let does = match a.kind {
            g2_sim::defs::AbilityKind::Switch if def.trip > g2_sim::Fx::ZERO => {
                "lets enemies pass until you set it off, and back".to_owned()
            }
            kind => ability_effect(kind),
        };
        let mut s = format!("{key}: {}, {does}", a.name);
        if a.cooldown_ticks > 0 {
            s += &format!(", every {}", seconds(a.cooldown_ticks));
        }
        if let Some((credits, _)) = a.bought {
            s += &format!(", bought for each at ${credits}");
        }
        out.push(s);
    }
    if let Some(b) = def.blast.filter(|b| b.damage > 0) {
        let mut s = format!("Blows up for {} within {} when destroyed", shown(b.damage), b.radius.to_f32().round());
        if def.blast_delay > 0 {
            s += &format!(", {} later", seconds(def.blast_delay));
        }
        if let Some(u) = def.blast_by {
            s += &format!(", once {} is researched", g2_rules::rules().upgrade(u).name);
        }
        if let Some(c) = b.cloud {
            // Some go quietly and only leak.
            s = if b.damage > 0 {
                format!("{s}, leaving {}", lies(c))
            } else {
                format!("Leaves {} when destroyed", lies(c))
            };
        }
        out.push(s);
    } else if let Some(c) = def.blast.and_then(|b| b.cloud) {
        out.push(format!("Leaves {} when destroyed", lies(c)));
    }
    if let Some((b, _)) = def.parting {
        let also =
            if out.iter().any(|s| s.contains("when destroyed")) { "However it ends, also" } else { "Destroyed," };
        let cloud = b.cloud.map(|c| format!("leaves {}", lies(c)));
        let harm = (b.damage > 0).then(|| format!("does {} within {}", shown(b.damage), b.radius.to_f32().round()));
        out.push(format!("{also} {}", harm.into_iter().chain(cloud).collect::<Vec<_>>().join(" and ")));
    }
    out
}

/// What an ability does, in a few words.
fn ability_effect(kind: g2_sim::defs::AbilityKind) -> String {
    use g2_sim::defs::AbilityKind;
    let r = |f: g2_sim::Fx| f.to_f32().round();
    match kind {
        AbilityKind::Detonate { .. } => "self-destruct".to_owned(),
        AbilityKind::Taint { weapon: w, stays, most } => {
            let c = w.residue.map_or(String::new(), lies_there);
            format!(
                "sprays the ground around until told otherwise, {} a second to all there; afterwards the ground stays {c} \
                 for {stays} times as long, {} at most",
                shown(w.damage * g2_sim::TICKS_PER_SECOND as i32 / w.cooldown_ticks.max(1) as i32),
                seconds(most)
            )
        }
        AbilityKind::Act { range, ticks, act } => {
            use g2_sim::defs::Act;
            let what = match act {
                Act::Capture => "takes over a building".to_owned(),
                Act::Disable { hold: true, .. } => "keeps a building shut down".to_owned(),
                Act::Disable { ticks, vehicle, .. } => {
                    format!("stops a {} for {}", if vehicle { "vehicle" } else { "building" }, seconds(ticks))
                }
                Act::Steal { credits } => format!("takes ${credits} from a supply center"),
                Act::Hijack => "takes a vehicle for good".to_owned(),
                Act::Unman => "kills a vehicle's crew".to_owned(),
                Act::Sabotage { ticks, network, credits } => format!(
                    "goes into a building: ${credits} from a supply center, factories and power stop for {}, a Network \
                     Center for {}, what a command center, a superweapon or an EU Tech Lab charges starts over",
                    seconds(ticks),
                    seconds(network)
                ),
                Act::Charge { fuse: Some(f), blast, .. } => {
                    format!("charge of {} on a {} fuse", shown(blast.damage), seconds(f))
                }
                Act::Charge { blast, .. } => format!("charge of {}, set off by hand", shown(blast.damage)),
                Act::Knife { .. } => "kills a soldier without a sound".to_owned(),
                Act::Disguise => return "looks like that vehicle to the enemy until it strikes".to_owned(),
                Act::Storm => "everyone gets out and attacks it, and back in when hurt or done".to_owned(),
                Act::Trap { blast } => format!(
                    "a trap of {} on a building, for the first enemy who goes in or takes it",
                    shown(blast.damage)
                ),
                Act::Bug { ticks } => {
                    format!("shows what the building sees for {}, unless a detector finds the bug", seconds(ticks))
                }
                Act::Tow => "brings home a vehicle whose crew is dead".to_owned(),
                Act::Lock { weapon, .. } => format!(
                    "{} every {} at a vehicle or aircraft, for as long as the laser is on it",
                    shown(weapon.damage),
                    seconds(weapon.cooldown_ticks)
                ),
                Act::Crew => "gets into a vehicle of yours, which gains as many ranks".to_owned(),
                Act::Rig { blast } => format!("turns an empty vehicle into a bomb of {}", shown(blast.damage)),
            };
            let takes = if ticks > 0 { format!(", takes {}", seconds(ticks)) } else { String::new() };
            format!("{what} at range {}{takes}", r(range))
        }
        AbilityKind::Earn { credits, every, .. } => {
            format!("${} every {} while it stays put, ${} once heroic", credits[0], seconds(every), credits[3])
        }
        AbilityKind::Switch => "switches over, and back".to_owned(),
        AbilityKind::Fit { what, ticks, .. } => {
            use g2_sim::defs::Fitting;
            let does = match what {
                Fitting::Rods { power } => format!("{power} more power for good"),
                Fitting::Netting => "hides it until it shoots or somebody comes close".to_owned(),
                Fitting::Mines { .. } => "a ring of mines around it, which grows back".to_owned(),
                Fitting::Bought => "takes it aboard, to use again and again".to_owned(),
            };
            format!("{does}, takes {}", seconds(ticks))
        }
        AbilityKind::Refit { into, ticks, .. } => {
            let d = g2_rules::rules().def(into);
            format!("becomes a {} in {}", d.name.split_once(' ').map_or(d.name, |n| n.1), seconds(ticks))
        }
        AbilityKind::Drone { drone, ticks, .. } => {
            let d = g2_rules::rules().def(drone);
            let does = match d.weapon() {
                Some(_) if d.mends > 0 => "shoots, and mends its vehicle",
                Some(_) => "fires missiles",
                None => "sees far and finds what hides",
            };
            format!("a drone that follows it: {does}; there in {}, one at a time", seconds(ticks))
        }
        AbilityKind::Scan { radius, ticks } => {
            format!("shows any spot on the map, {} around, for {}", r(radius), seconds(ticks))
        }
        AbilityKind::Spy { ticks } => format!("shows all that any enemy sees for {}", seconds(ticks)),
        AbilityKind::Clear { ticks, .. } => format!("digs up the mines around a spot, {} each", seconds(ticks)),
        AbilityKind::Wash { radius } => {
            format!("drives about within {} of a spot and washes poison and radiation away", r(radius))
        }
        AbilityKind::Plan(plan) => {
            use g2_sim::defs::{PLAN_DAMAGE, PLAN_RANGE, PLAN_TAKEN, Plan};
            match plan {
                Plan::Bombardment => {
                    format!("the army does {}% more damage, and the lab fires a gun", PLAN_DAMAGE - 100)
                }
                Plan::Hold => {
                    format!("the army takes {}% less damage, the lab twice as much to destroy", 100 - PLAN_TAKEN)
                }
                Plan::Search => format!("the army reaches and sees {}% further, the lab far", PLAN_RANGE - 100),
            }
        }
        AbilityKind::Salvo { range, count, blast, .. } => match count {
            1 => format!("a bomb of {} right below", shown(blast.damage)),
            n => format!("{n} rockets of {} around a spot within {}", shown(blast.damage), r(range)),
        },
        AbilityKind::Lay { count, blast, .. } => format!("{count} hidden mines of {} below", shown(blast.damage)),
        AbilityKind::Wall { weapon: w, .. } => {
            let burns = w.residue.map_or(String::new(), |c| format!(" and leaves {}", lies(c)));
            format!(
                "sweeps the ground before it with flames{burns}, which creeps outward; burns friend and foe, and goes on until told otherwise"
            )
        }
        AbilityKind::Drop => {
            "Recon Troopers aboard go down ropes, to the ground or onto a house, where each takes on two".to_owned()
        }
        AbilityKind::TouchOff => "sets off its charges".to_owned(),
    }
}

/// What one of the map's own buildings does for whoever holds it.
pub fn tech_effect(def: &g2_sim::Def) -> Option<String> {
    use g2_sim::defs::{BuildingRole, HP_SCALE, Tech};
    let Some(BuildingRole::Tech(kind)) = def.role() else { return None };
    let every = seconds(def.pays_every().unwrap_or(0));
    Some(match kind {
        Tech::Derrick => format!("pays ${} every {every}", def.income?.0),
        Tech::Refinery => format!("vehicles and aircraft cost {}% less", def.saves),
        Tech::Hospital => format!("heals all infantry, {} a second", def.tends[0] / HP_SCALE),
        Tech::RepairBay => format!("mends all vehicles, {} a second", def.tends[1] / HP_SCALE),
        Tech::Artillery => "shells who comes near".into(),
        Tech::Pad => format!("a vehicle by plane every {every}"),
        Tech::Silo => "a rocket nobody should launch".into(),
    })
}

/// What a building of `player` makes, researches and is needed for, a line each.
fn leads_to(world: &World, player: PlayerId, building: DefId) -> Vec<String> {
    let rules = world.rules;
    let short = |d: DefId| crate::dossier::short(rules.def(d).name);
    let p = world.player(player);
    let builds = world.offers_of(player, rules.own(p.general, rules.starting_constructor(p.faction)));
    let trains = builds.iter().flat_map(|&b| world.offers_of(player, b));
    let needy = |d: &DefId| rules.def(*d).needs.iter().any(|group| rules.names(group, building));
    let mut allows: Vec<&str> = builds.iter().copied().chain(trains).filter(needy).map(short).collect();
    let mut seen = Vec::new();
    allows.retain(|n| !seen.contains(n) && (seen.push(*n), true).1);
    let makes: Vec<&str> = world.offers_of(player, building).into_iter().map(short).collect();
    let researches: Vec<&str> = rules.def(building).researches.iter().map(|&u| rules.upgrade(u).name).collect();
    let all = [("Makes", makes), ("Researches", researches), ("Allows", allows)];
    all.iter().filter(|l| !l.1.is_empty()).map(|(what, names)| format!("{what}: {}", names.join(", "))).collect()
}

/// Whether `def` is hidden by nature, and until when.
fn hiding(def: &g2_sim::Def) -> Option<String> {
    let strikes = def.weapon().is_some_and(|w| w.damage > 0) && !def.quiet;
    let after = match def.hides_after {
        0 => " again at once".to_owned(),
        t => format!(" again after {}", seconds(t)),
    };
    def.stealth.then(|| match (strikes, def.still) {
        (true, true) => format!("Hidden while it stands still, until it fires;{after}"),
        (true, false) => format!("Hidden until it fires;{after}"),
        (false, true) => format!("Hidden while it stands still;{after}"),
        (false, false) => "Hidden from the enemy".to_owned(),
    })
}

/// What `def` leaves off while its owner is short of power, if it needs any.
fn without_power(def: &g2_sim::Def) -> Option<&'static str> {
    use g2_sim::defs::BuildingRole;
    let finds = def.detection > g2_sim::Fx::ZERO;
    (def.needs_power || def.drain > 0).then_some(match def.role() {
        Some(BuildingRole::Superweapon) => "neither charges nor fires",
        _ if def.weapon().is_some() && finds && def.needs_power => "holds its fire and finds nobody",
        _ if def.weapon().is_some() => "holds its fire",
        _ if finds => "finds nobody",
        _ => "does nothing",
    })
}

/// The tooltip of the power in `slot` of the local player's.
fn power_lines(sim: &Sim, slot: usize) -> Vec<Line> {
    let rules = sim.world.rules;
    let Some(power) = sim.powers().get(slot).copied().flatten() else { return Vec::new() };
    let mut out = vec![Line::Title(power.name.to_owned())];
    out.extend(crate::about::power(rules, sim.world.player(sim.local).faction, &power).map(Line::Purpose));
    let again = crate::hud::clock(power.cooldown_ticks);
    out.push(Line::Info(match power.requires {
        Some(d) => {
            format!("Called from the {}, ready {again} after each use", crate::dossier::short(rules.def(d).name))
        }
        None => format!("Ready {again} after each use"),
    }));
    // Of several one at work is enough.
    let world = &sim.world;
    let sites: Vec<_> = world.launchers(sim.local, slot as u8).iter().filter_map(|l| world.entity(l.0)).collect();
    if !sites.is_empty() && !sites.iter().any(|e| e.works(world.rules)) {
        let why = if sites.iter().any(|e| e.stunned()) { "Shut down for now" } else { "Short of power" };
        out.push(Line::Warn(format!("{why}: neither charges nor fires")));
    }
    out
}

/// What the selection's card says when pointed at: what the selected thing is for, if we have a word for it, and
/// what it does on command, or why it does nothing. A Tractor has more to build and do than the tray has cells.
fn card_lines(sim: &Sim, sel: &Selection, keys: &Keys) -> Vec<Line> {
    let Some(e) = sel.0.first().filter(|_| sel.0.len() == 1).and_then(|&id| sim.world.entity(id)) else {
        return Vec::new();
    };
    let def = sim.world.rules.def(e.def);
    let Some(purpose) = crate::about::made(def) else { return Vec::new() };
    let mut out = vec![Line::Title(def.name.to_owned()), Line::Purpose(purpose)];
    if e.owner == Some(sim.local) {
        out.extend(ability_lines(def, keys).into_iter().map(Line::Info));
        if let Some(stops) = without_power(def).filter(|_| e.is_complete() && !e.powered) {
            out.push(Line::Warn(format!("Short of power: {stops}")));
        }
    }
    out
}

/// The tooltip of build-grid `slot` for the local player and the selection.
pub fn lines(sim: &Sim, sel: &Selection, slot: Slot, keys: &Keys) -> Vec<Line> {
    let world = &sim.world;
    let rules = world.rules;
    let me = sim.local;
    let mut out = vec![Line::Title(slot.name(rules).to_owned())];
    let focus = sel.0.first().and_then(|&id| world.entity(id));
    // An upgrade is explained as its building's side has it: it may be a captured one.
    let side = focus.map_or(Some(world.player(me).faction), |e| rules.def(e.def).faction);
    let purpose = match slot {
        Slot::Def(d) => crate::about::made(rules.def(d)),
        Slot::Upgrade(u) => crate::about::research(side, rules.upgrade(u).name),
        Slot::Ability(d, _) => crate::about::ability(rules.def(d).faction, slot.name(rules)),
        Slot::Unload | Slot::Out(..) | Slot::Cancel | Slot::Sell | Slot::Page(_) => None,
    };
    out.extend(purpose.map(Line::Purpose));
    let (cost, ticks) = match slot {
        Slot::Def(d) => (world.price(me, d), world.build_ticks_of(d)),
        Slot::Upgrade(u) => (rules.upgrade(u).cost.credits, rules.upgrade(u).research_ticks.max(1)),
        Slot::Ability(d, n) => {
            let a = focus.and_then(|e| world.ability(e, n)).unwrap_or(rules.def(d).abilities[n as usize]);
            if a.kind.price() > 0 {
                out.push(Line::Info(format!("${}", crate::hud::thousands(a.kind.price()))));
            }
            let mut s = ability_effect(a.kind);
            s.get_mut(..1).into_iter().for_each(str::make_ascii_uppercase);
            if a.cooldown_ticks > 0 {
                s += &format!(", every {}", seconds(a.cooldown_ticks));
            }
            out.push(Line::Info(s));
            out.push(Line::Info(format!("Key {}", keys.shown(crate::keys::ABILITIES[n as usize]))));
            if let Some(u) = a.needs.filter(|u| !world.player(me).upgrades.contains(u)) {
                out.push(Line::Warn(format!("Needs {} researched", rules.upgrade(u).name)));
            }
            return out;
        }
        Slot::Page(turned) => {
            out.push(Line::Purpose(if turned {
                "Back to what you really build."
            } else {
                "Cheap copies that fool the enemy, and blow up when they are destroyed."
            }));
            return out;
        }
        Slot::Unload => {
            out.push(Line::Info("Everyone inside gets out".into()));
            out.push(Line::Info(format!("Key {}", keys.shown(crate::keys::Action::Unload))));
            return out;
        }
        Slot::Out(..) => {
            let all = keys.shown(crate::keys::Action::Unload);
            out.push(Line::Info(format!("Gets out, and nobody else; {all} has everyone get out")));
            return out;
        }
        Slot::Cancel => {
            if focus.is_some_and(|e| e.hole.is_some()) {
                out.push(Line::Info("Takes the building down; the hole stays, and it all begins again".into()));
                return out;
            }
            let back = crate::hud::refund(sim, sel).unwrap_or(0);
            out.push(Line::Info(format!("Removes the foundation and pays back ${back}")));
            return out;
        }
        Slot::Sell => {
            let back = crate::hud::refund(sim, sel).unwrap_or(0);
            out.push(Line::Info(format!("Pays back ${back} once it is down in six seconds")));
            out.push(Line::Info("Whatever it is making is refunded in full".into()));
            out.push(Line::Warn("Click twice to sell".into()));
            return out;
        }
    };
    out.push(Line::Info(format!("${}  ·  {}", crate::hud::thousands(cost), seconds(ticks))));
    match slot {
        Slot::Def(d) => {
            // One that somebody rides is his from the first.
            let d = rules.manned(world.player(me).general, d);
            let def = rules.def(d);
            let armour = match def.armour {
                Armour::Structure => "Structure".to_owned(),
                a => format!("{}{} armour", armour_name(a)[..1].to_uppercase(), &armour_name(a)[1..]),
            };
            // The def's hit points plus the health upgrades the player already has,
            // as a fresh one would get (`World::max_hp_of`).
            let extra: i32 = world
                .effects(me, d)
                .map(|x| match x {
                    g2_sim::defs::Effect::Health { add } => add,
                    _ => 0,
                })
                .sum();
            out.push(Line::Info(format!("{armour}, {} hp", (def.hp + extra) / HP_SCALE)));
            if let Some(p) = def.people {
                out.push(Line::Info(format!("{} people, who can be hit one by one", p.count)));
                let mut kinds = p.kinds.to_vec();
                kinds.sort_unstable();
                kinds.dedup();
                for w in kinds.into_iter().filter_map(|d| rules.def(d).weapon()) {
                    out.extend(weapon_lines("Some", w));
                }
            } else if let Some(w) = def.weapon() {
                out.extend(weapon_lines(if def.is_building() { "Turret" } else { "Weapon" }, w));
            }
            if let Some(w) = def.second {
                out.extend(weapon_lines("Also", w));
            }
            for w in def.guns.into_iter().flatten() {
                out.extend(weapon_lines("On top", w));
            }
            if let Some(dep) = def.deploy {
                out.extend(weapon_lines("Deployed", dep.weapon));
            }
            if def.is_building() {
                out.extend(leads_to(world, me, d).into_iter().map(Line::Info));
            }
            out.extend(hiding(def).map(Line::Info));
            out.extend(def.climbs.map(|_| Line::Info("Gets over cliffs".into())));
            if def.detection > g2_sim::Fx::ZERO {
                out.push(Line::Info(format!("Finds hidden enemies within {}", def.detection.to_f32().round())));
            }
            if !def.riders.is_empty() {
                let who = def
                    .riders
                    .iter()
                    .filter(|r| world.player(me).general.is_none_or(|g| !rules.general(g).without.contains(&r.0)));
                let own = |r: &(g2_sim::DefId, _)| {
                    crate::dossier::short(rules.def(rules.own(world.player(me).general, r.0)).name)
                };
                out.push(Line::Info(format!(
                    "Fights as whoever rides it: {}",
                    who.map(own).collect::<Vec<_>>().join(", ")
                )));
            } else if let Some(g) = def.garrison {
                let who = if g.only.is_empty() {
                    if g.vehicles > 0 { "soldiers or vehicles".to_owned() } else { "soldiers".to_owned() }
                } else {
                    g.only.iter().map(|&d| crate::dossier::short(rules.def(d).name)).collect::<Vec<_>>().join(", ")
                };
                let fires = if g.fires { ", who fire from inside" } else { "" };
                out.push(Line::Info(format!("Room for {}: {who}{fires}", g.capacity)));
            }
            if let Some((credits, every)) = def.income {
                out.push(Line::Info(format!("Pays ${credits} every {}", seconds(every))));
            }
            out.extend(ability_lines(def, keys).into_iter().map(Line::Info));
            if def.floats {
                out.push(Line::Info("Keeps to the water".into()));
            }
            if def.shore {
                out.push(Line::Info("Stands by the water, and only there".into()));
            }
            if def.linked {
                let does = if def.flies() { "hangs still" } else { "sends nothing" };
                out.push(Line::Info(format!("Needs the Skylink: {does} during an outage")));
            }
            if let Some(u) = def.stealth_by {
                out.push(Line::Info(format!("Hidden once {} is researched", rules.upgrade(u).name)));
            }
            if let Some(h) = def.horde {
                let who = if h.same { "of them" } else { "such soldiers" };
                out.push(Line::Info(format!("{} {who} together fire {}% faster", h.count, h.rate - 100)));
            }
            // A boat meets nobody on foot.
            let crusher = if def.floats { 0 } else { def.crusher };
            if crusher > 2 {
                out.push(Line::Info("Runs over soldiers and vehicles".into()));
            } else if crusher > 0 {
                out.push(Line::Info("Runs over soldiers".into()));
            }
            if def.rebuilt.is_some() {
                out.push(Line::Info("Goes up again for nothing until its hole is destroyed too".into()));
            }
            if let Some(g) = def.salvage.first() {
                let gets = if g.resists.is_some() { "thicker plates" } else { "a better gun" };
                out.push(Line::Info(format!("Gets {gets} out of a salvage crate, up to {} times", def.salvage.len())));
            }
            if def.veteran {
                out.push(Line::Info("Starts as a veteran".into()));
            }
            if def.drain > 0 {
                out.push(Line::Info(format!("Uses {} power, holds its fire without", def.drain)));
            }
            if let Some(c) = def.collector() {
                out.push(Line::Info(format!("Carries ${} a load", c.capacity)));
            }
            if let Class::Building { power, .. } = def.class
                && world.player(me).faction.uses_power()
            {
                match power {
                    p if p > 0 => out.push(Line::Info(format!("Supplies {p} power"))),
                    p if p < 0 => {
                        let stops = without_power(def).map_or(String::new(), |s| format!(", {s} without"));
                        out.push(Line::Info(format!("Uses {} power{stops}", -p)));
                    }
                    _ => {}
                }
            }
        }
        Slot::Upgrade(u) => {
            let mut what = crate::dossier::improves(rules, world.player(me).faction, world.player(me).general, u);
            what[..1].make_ascii_uppercase();
            out.push(Line::Info(what));
        }
        // Answered above, before the price line.
        Slot::Ability(..) | Slot::Unload | Slot::Out(..) | Slot::Cancel | Slot::Sell | Slot::Page(_) => {}
    }
    if let Slot::Def(d) = slot
        && let Some((_, why)) = crate::hud::locked(world, me, d)
    {
        out.push(Line::Warn(why));
    }
    // An upgrade being researched here is paid for already.
    let paid = matches!(slot, Slot::Upgrade(u) if focus.is_some_and(|e| crate::hud::queued_here(e, u)));
    if !paid && world.player(me).credits < cost {
        out.push(Line::Warn(format!("Not enough money: ${} short", cost - world.player(me).credits)));
    }
    let builds = focus.is_some_and(|e| rules.def(e.def).is_constructor());
    if !builds && focus.is_some_and(|e| e.queue.len() >= g2_sim::defs::QUEUE) {
        out.push(Line::Warn(format!("Queue full ({} items)", g2_sim::defs::QUEUE)));
    }
    if !builds
        && let Some(item) = slot.product()
        && focus.is_some_and(|e| e.queue.iter().any(|p| p.item == item))
    {
        out.push(Line::Info("Right-click: cancel one, full refund".into()));
    }
    if !builds && focus.is_some_and(|e| !e.powered) && world.player(me).faction.uses_power() {
        out.push(Line::Warn(match world.build_speed(me) {
            100 => "Unpowered".into(),
            speed => format!("Short of power: works at {speed}%"),
        }));
    }
    out
}

/// What the cursor, or a finger held there, points at.
#[derive(Clone, Copy, PartialEq)]
enum At {
    Slot(usize),
    Power(u8),
    Card,
}

/// Where the tooltip goes, by what it belongs to and the HUD panel that is in: never over that panel, its
/// edge in line with the button's, kept on the screen. `k` is its own scale, a little smaller on a phone.
fn place(at: At, button: Rect, panel: Rect, screen: Vec2, scale: crate::hud::HudScale) -> (Node, f32) {
    const GAP: f32 = 6.0;
    const EDGE: f32 = 4.0;
    let k = scale.over() * if scale.compact { 0.86 } else { 1.0 };
    // A phone has room beside its tray, but little up and down: as wide as it goes, short of the minimap unless
    // that leaves too little.
    let beside = scale.compact && !matches!(at, At::Power(_));
    let (free, minimap) = (panel.min.x - GAP - EDGE, 132.0 * scale.k);
    let wide = if beside { (500.0 * k).min((free - minimap).max(free.min(360.0 * k))) } else { 360.0 * k };
    // Beside a panel, and over it.
    let (left_of, over) = (screen.x - panel.min.x + GAP, px(screen.y - panel.min.y + GAP));
    let mut node = match at {
        // A phone's build tray leaves no room above it, but beside it, under the buttons at the top.
        At::Slot(_) | At::Card if scale.compact => crate::hud::abs(auto(), px(left_of), px(scale.under_bar()), auto()),
        At::Slot(n) if n < crate::hud::GRID_CELLS => {
            crate::hud::abs(auto(), px((screen.x - button.max.x).max(EDGE)), auto(), over)
        }
        // The powers stand over the card's right end.
        At::Slot(_) | At::Card => crate::hud::abs(auto(), px(left_of), auto(), over),
        At::Power(_) if scale.compact => {
            crate::hud::abs(px(button.min.x.min(screen.x - wide - EDGE)), auto(), auto(), over)
        }
        At::Power(_) => crate::hud::abs(auto(), px(left_of), auto(), px((screen.y - button.max.y).max(EDGE))),
    };
    // One width, or a line that wraps is not counted into the height.
    node.width = px(wide);
    node.flex_direction = FlexDirection::Column;
    node.row_gap = px(2.0 * k);
    (node, k)
}

/// `lines` without the last of the figures, if a phone hasn't the height for them all: the name, what it is for
/// and what is missing always stay. `node` and `k` as `place` gives them. Reckoned by letters, with some to spare.
fn within(mut lines: Vec<Line>, node: &Node, k: f32, screen: Vec2) -> Vec<Line> {
    let (Val::Px(top), Val::Px(wide)) = (node.top, node.width) else { return lines };
    let room = screen.y - top - 24.0 * k - 4.0;
    let height = |l: &Line| {
        let (s, size) = match l {
            Line::Title(s) => (s.as_str(), 18.0),
            Line::Purpose(s) => (*s, 14.0),
            Line::Info(s) | Line::Warn(s) => (s.as_str(), 14.0),
        };
        // Half a word a row is lost where it wraps.
        let a_row = (wide - 26.0 * k) / (0.48 * size * k) - 3.0;
        (s.chars().count() as f32 / a_row).ceil() * (1.2 * size * k).ceil() + 2.0 * k
    };
    while lines.iter().map(height).sum::<f32>() > room
        && let Some(last) = lines.iter().rposition(|l| matches!(l, Line::Info(_)))
    {
        lines.remove(last);
    }
    lines
}

/// The tooltip itself.
fn tip(commands: &mut Commands, node: Node, k: f32, lines: &[Line]) {
    commands.spawn((crate::menu::MatchEntity, crate::hud::panel_node(node, k), GlobalZIndex(20), Tip)).with_children(
        |p| {
            for line in lines {
                let (s, size, color) = match line {
                    Line::Title(s) => (s.as_str(), 18.0, TEXT),
                    Line::Purpose(s) => (*s, 14.0, TEXT),
                    Line::Info(s) => (s.as_str(), 14.0, MUTED),
                    Line::Warn(s) => (s.as_str(), 14.0, BAD),
                };
                p.spawn(crate::hud::text(s, size * k, color));
            }
        },
    );
}

/// What can be pointed at.
#[derive(bevy::ecs::system::SystemParam)]
struct Pointed<'w, 's> {
    window: Query<'w, 's, &'static Window, With<bevy::window::PrimaryWindow>>,
    headless: Option<Res<'w, crate::hud::HeadlessScreen>>,
    touch: Option<Res<'w, crate::touch::Touch>>,
    slot: Option<Res<'w, HoverSlot>>,
    power: Option<Res<'w, HoverPower>>,
    #[allow(clippy::type_complexity)]
    nodes: Query<
        'w,
        's,
        (
            Option<&'static crate::hud::GridButton>,
            Option<&'static crate::hud::PowerTile>,
            &'static ComputedNode,
            &'static bevy::ui::UiGlobalTransform,
            &'static InheritedVisibility,
        ),
        Or<(With<crate::hud::GridButton>, With<crate::hud::PowerTile>, With<crate::hud::SelectionCard>)>,
    >,
}

/// A node's box in logical pixels.
fn area(n: &ComputedNode, tf: &bevy::ui::UiGlobalTransform) -> Rect {
    let s = n.inverse_scale_factor();
    Rect::from_center_size(tf.translation * s, n.size() * s)
}

impl Pointed<'_, '_> {
    fn screen(&self) -> Option<Vec2> {
        self.window.single().ok().map(Window::size).or_else(|| self.headless.as_ref().map(|h| h.0))
    }

    /// What is pointed at, and its box.
    fn at(&self) -> Option<(At, Rect)> {
        let finger = self.touch.as_ref().and_then(|t| t.reads);
        let cursor = finger.or_else(|| self.window.single().ok().and_then(Window::cursor_position));
        self.nodes.iter().filter(|n| n.4.get()).find_map(|(cell, tile, n, tf, _)| {
            let at = match (cell, tile) {
                (Some(b), _) => At::Slot(b.0),
                (_, Some(p)) => At::Power(p.0),
                _ => At::Card,
            };
            let on = match (&self.slot, &self.power) {
                (Some(f), _) => at == At::Slot(f.0),
                (_, Some(f)) => at == At::Power(f.0 as u8),
                _ => cursor.is_some_and(|c| n.contains_point(*tf, c / n.inverse_scale_factor())),
            };
            on.then(|| (at, area(n, tf)))
        })
    }
}

/// Rebuilds the tooltip every frame, for the button, power or card under the cursor.
#[allow(clippy::too_many_arguments)]
fn show(
    mut commands: Commands,
    sim: Res<Sim>,
    sel: Option<Res<Selection>>,
    pointed: Pointed,
    ui: Option<Res<crate::menu::Ui>>,
    panels: crate::hud::Panels,
    old: Query<Entity, With<Tip>>,
    scale: Option<Res<crate::hud::HudScale>>,
    settings: Res<crate::settings::Settings>,
) {
    for e in &old {
        commands.entity(e).despawn();
    }
    let Some(sel) = sel else { return };
    if ui.is_some_and(|u| u.paused || u.screen != crate::menu::Screen::Match) {
        return;
    }
    let (Some(screen), Some((at, button))) = (pointed.screen(), pointed.at()) else { return };
    let lines = match at {
        At::Slot(n) => match crate::hud::build_menu(&sim, &sel).get(n) {
            Some(&Some(slot)) => lines(&sim, &sel, slot, &settings.keys),
            _ => return,
        },
        At::Power(n) => power_lines(&sim, n as usize),
        At::Card => card_lines(&sim, &sel, &settings.keys),
    };
    if lines.is_empty() {
        return;
    }
    // The HUD panel under the button's top edge (our tray's, or the alpha bar's art around its grid).
    let probe = Vec2::new(button.center().x, button.min.y + 1.0);
    let panel = panels
        .iter()
        .filter(|(n, t, v)| v.get() && n.contains_point(**t, probe / n.inverse_scale_factor()))
        .map(|(n, t, _)| area(n, t))
        .fold(button, |all, p| all.union(p));
    let (node, k) = place(at, button, panel, screen, scale.map_or_else(Default::default, |s| *s));
    let lines = within(lines, &node, k, screen);
    tip(&mut commands, node, k, &lines);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The APA war factory's Warlord: name, price and time, armour, gun and what it is for, and
    /// what keeps the button from working.
    #[test]
    fn warlord_tooltip_states_its_card() {
        use g2_rules::ids::*;
        let mut players = Sim::players([g2_sim::Faction::Apa, g2_sim::Faction::Eu], false);
        players[0].starting_credits = 500;
        let sim = Sim::new(g2_rules::crater_ridge(), None, 1, players);
        let cc = sim.world.entities().find(|e| e.owner == Some(sim.local)).unwrap().id;
        let text: Vec<Line> = lines(&sim, &Selection(vec![cc]), Slot::Def(APA_WARLORD), &Keys::default());
        let want = [
            Line::Title("APA Warlord Tank".into()),
            Line::Purpose(crate::about::made(g2_rules::rules().def(APA_WARLORD)).unwrap()),
            Line::Info("$800  ·  10 s".into()),
            Line::Info("Heavy armour, 400 hp".into()),
            Line::Info("Weapon 60, range 38, every 2 s, ground only".into()),
            Line::Info("Strong against vehicles, weak against infantry".into()),
            Line::Info(
                "Blows up for 25 within 6 when destroyed, once Nuclear Tanks is researched, leaving radiation, 6.5 a \
                 second for 2.5 s"
                    .into(),
            ),
            Line::Info("5 of them together fire 50% faster".into()),
            Line::Info("Runs over soldiers".into()),
            Line::Warn("Not enough money: $300 short".into()),
        ];
        assert_eq!(text, want);
    }

    /// What stops without power says so on its button, and on the card while there is too little.
    #[test]
    fn a_tooltip_says_what_stops_without_power() {
        use g2_rules::ids::*;
        use g2_sim::Faction;
        let says = |side, def, name: &str, words: &str| {
            let sim = Sim::new(g2_rules::crater_ridge(), None, 1, Sim::players([side, Faction::Gla], false));
            let cc = sim.world.entities().find(|e| e.owner == Some(sim.local)).unwrap().id;
            let text = lines(&sim, &Selection(vec![cc]), Slot::Def(def), &Keys::default());
            assert!(text.contains(&Line::Info(words.into())), "{name}: {text:?}");
        };
        says(Faction::Aoc, AOC_EAVESDROPPER, "ear", "Uses 1 power, finds nobody without");
        says(Faction::Eu, EU_ROCKET_TURRET, "turret", "Uses 3 power, holds its fire and finds nobody without");
        says(Faction::Apa, APA_GATLING_TURRET, "gatling", "Uses 3 power, holds its fire and finds nobody without");
        says(Faction::Apa, APA_SILO, "silo", "Uses 10 power, neither charges nor fires without");
        says(Faction::Aoc, AOC_POND, "pond", "Uses 10 power, neither charges nor fires without");
        says(Faction::Eu, EU_SUPPLY, "supply", "Uses 1 power");
    }

    /// Damage as the cards state it (the rules count in hundredths), and what a building or unit
    /// still waits for.
    #[test]
    fn a_tooltip_says_what_is_missing() {
        let r = g2_rules::rules();
        let players = Sim::players([g2_sim::Faction::Eu, g2_sim::Faction::Apa], false);
        let setup = g2_sim::MatchSetup {
            map: g2_rules::crater_ridge(),
            seed: 1,
            players: players.to_vec(),
            options: Default::default(),
        };
        let w = g2_sim::World::new(&setup, r);
        let me = g2_sim::PlayerId(0);
        let missing = |name: &str| crate::hud::locked(&w, me, r.find(name).unwrap()).map(|l| l.1);
        assert_eq!(missing("EU Power Plant"), None);
        assert_eq!(missing("EU Supply Center").unwrap(), "Needs a Power Plant first");
        assert_eq!(missing("EU Tech Lab").unwrap(), "Needs a War Factory or an Airfield first");
        assert_eq!(missing("EU Heavy Assault Laser").unwrap(), "Takes a general's point: Heavy Assault Laser (B)");
        let tank = r.def(r.find("EU Aegis Tank").unwrap());
        let Line::Info(gun) = &weapon_lines("Weapon", tank.weapon().unwrap())[0] else { panic!() };
        assert!(gun.starts_with("Weapon 60, range 38"), "{gun}");
    }

    /// A general's own power plant opens what needs a power plant, once it is finished.
    #[test]
    fn a_generals_own_building_unlocks_what_needs_it() {
        use g2_rules::ids::{EU_CC, EU_DOZER, EU_POWER, EU_SUPPLY};
        let r = g2_rules::rules();
        let mut players = Sim::players([g2_sim::Faction::Eu, g2_sim::Faction::Apa], false);
        let general = r.find_general("Prism");
        players[0].general = general;
        let mut sim = Sim::new(g2_rules::crater_ridge(), None, 1, players);
        let me = sim.local;
        let plant = r.own(general, EU_POWER);
        assert_ne!(plant, EU_POWER, "the general has their own");
        let find = |sim: &Sim, kind| {
            sim.world.entities().find(|e| e.owner == Some(me) && r.kind(e.def) == kind).map(|e| (e.id, e.pos)).unwrap()
        };
        let ((builder, _), (_, cc)) = (find(&sim, EU_DOZER), find(&sim, EU_CC));
        let facing = g2_sim::Angle(0);
        let pos = (-6..=6)
            .flat_map(|x| (-6..=6).map(move |y| cc + g2_sim::Vec2::from_int(x * 10, y * 10)))
            .find(|&at| sim.world.may_build(me, Some(builder), plant, at, facing).is_ok())
            .expect("room for a plant");
        let supply = r.own(general, EU_SUPPLY);
        let locked = |sim: &Sim| crate::hud::locked(&sim.world, me, supply).is_some();
        sim.order(g2_sim::CommandKind::Build { builder, def: plant, pos, facing });
        let done = |sim: &Sim| sim.world.entities().any(|e| e.def == plant && e.is_complete());
        for _ in 0..120 * g2_sim::TICKS_PER_SECOND {
            assert_eq!(locked(&sim), !sim.world.has_needs(me, supply), "the button says what the match does");
            if done(&sim) {
                break;
            }
            sim.world.step();
        }
        assert!(done(&sim), "the plant was never finished");
        assert!(!locked(&sim));
    }

    /// A match's HUD laid out for real on a screen, by `bevy_ui`, for a player of `side` without money and with
    /// their constructor selected, whose build tray is the fullest there is.
    fn on_screen(screen: UVec2, side: g2_sim::Faction, general: Option<g2_sim::defs::GeneralId>) -> App {
        on_map(screen, side, general, g2_rules::crater_ridge())
    }

    /// `on_screen`, on `map`.
    pub(crate) fn on_map(
        screen: UVec2,
        side: g2_sim::Faction,
        general: Option<g2_sim::defs::GeneralId>,
        map: g2_sim::map::MapDef,
    ) -> App {
        let mut players = Sim::players([side, g2_sim::Faction::Eu], false);
        (players[0].general, players[0].starting_credits) = (general, 0);
        let sim = Sim::new(map, None, 1, players);
        let builder =
            sim.world.entities().find(|e| e.owner == Some(sim.local) && sim.world.rules.def(e.def).is_constructor());
        let sel = Selection(vec![builder.unwrap().id]);
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            WindowPlugin {
                primary_window: Some(Window { resolution: (screen.x, screen.y).into(), ..default() }),
                exit_condition: bevy::window::ExitCondition::DontExit,
                close_when_requested: false,
                ..default()
            },
            ImagePlugin::default(),
            bevy::camera::CameraPlugin,
            bevy::text::TextPlugin,
            bevy::ui::UiPlugin,
        ))
        .add_plugins((
            bevy::input::InputPlugin,
            bevy::input_focus::InputFocusPlugin,
            bevy::a11y::AccessibilityPlugin,
            bevy::mesh::MeshPlugin,
            bevy::image::TextureAtlasPlugin,
        ))
        .insert_resource(sim)
        .insert_resource(sel)
        .init_resource::<crate::input::Placement>()
        .init_resource::<crate::sim::Deliveries>()
        .init_resource::<crate::settings::Settings>()
        .add_systems(PreStartup, crate::theme::load_fonts)
        .add_plugins(crate::hud::HudPlugin);
        let viewport = bevy::camera::Viewport { physical_size: screen, ..default() };
        app.world_mut().spawn((Camera2d, Camera { viewport: Some(viewport), ..default() }));
        (0..4).for_each(|_| app.update());
        app
    }

    /// The boxes of all that is there of `C`, on the screen.
    fn boxes<C: Component>(app: &mut App) -> Vec<Rect> {
        let w = app.world_mut();
        let mut q = w.query_filtered::<(&ComputedNode, &bevy::ui::UiGlobalTransform, &InheritedVisibility), With<C>>();
        q.iter(w).filter(|n| n.2.get()).map(|(n, tf, _)| area(n, tf)).collect()
    }

    /// Everything any side can build, train, research or do has a tooltip that fits the screen, from a phone
    /// to a desktop, and leaves the tray it belongs to free: even with every line at once that says why not.
    #[test]
    fn every_tooltip_fits_every_screen() {
        use g2_sim::defs::{GeneralId, UpgradeId};
        let r = g2_rules::rules();
        for (w, h) in [(1280, 720), (1920, 1080), (1024, 768), (932, 430), (844, 390), (667, 375), (568, 320)] {
            for side in g2_sim::Faction::ALL {
                let theirs = (0..r.generals.len() as u16).map(GeneralId).find(|&g| r.general(g).faction == side);
                let mut app = on_screen(UVec2::new(w, h), side, theirs);
                let (scale, screen) = (*app.world().resource::<crate::hud::HudScale>(), Vec2::new(w as f32, h as f32));
                let cells = boxes::<crate::hud::GridButton>(&mut app);
                let button = cells[0];
                let panels = boxes::<crate::hud::HudPanel>(&mut app);
                let panel = *panels.iter().find(|p| p.contains(button.center())).expect("the tray is in a panel");
                let defs = (0..r.defs.len() as u16).map(DefId).filter(|&d| r.def(d).faction == Some(side));
                let made = defs.filter(|&d| r.def(d).cost.credits > 0);
                let can = |d: DefId| (0..r.def(d).abilities.len() as u8).map(move |n| Slot::Ability(d, n));
                let mut slots: Vec<Slot> = made.flat_map(|d| [Slot::Def(d)].into_iter().chain(can(d))).collect();
                slots.extend((0..r.upgrades.len() as u16).map(|u| Slot::Upgrade(UpgradeId(u))));
                let sim = app.world().resource::<Sim>();
                let (keys, sel) = (Keys::default(), Selection(app.world().resource::<Selection>().0.clone()));
                let all: Vec<Vec<Line>> = slots
                    .iter()
                    .map(|&slot| {
                        let mut all = lines(sim, &sel, slot, &keys);
                        all.extend(
                            ["Queue full (9 items)", "Short of power: works at 50%"].map(|s| Line::Warn(s.into())),
                        );
                        all
                    })
                    .collect();
                let (node, k) = place(At::Slot(0), button, panel, screen, scale);
                let mut commands = app.world_mut().commands();
                for (l, slot) in all.iter().zip(&slots) {
                    let shown = within(l.clone(), &node, k, screen);
                    // Ours fit a usual phone whole, and everybody's anything larger.
                    let ours = side == g2_sim::Faction::Aoc && w >= 844;
                    let name = slot.name(r);
                    assert!(shown.len() == l.len() || !(ours || h > 500), "{w}x{h}: {name} is cut short");
                    tip(&mut commands, node.clone(), k, &shown);
                }
                app.world_mut().flush();
                (0..2).for_each(|_| app.update());
                let tips = boxes::<Tip>(&mut app);
                assert_eq!(tips.len(), slots.len());
                let tallest = (0..tips.len()).max_by(|&a, &b| tips[a].height().total_cmp(&tips[b].height())).unwrap();
                println!("{w}x{h} {side:?}: {} at {:?}", slots[tallest].name(r), tips[tallest]);
                for (t, slot) in tips.iter().zip(&slots) {
                    let name = slot.name(r);
                    let fits = t.min.x >= 0.0 && t.min.y >= 0.0 && t.max.x <= screen.x && t.max.y <= screen.y;
                    assert!(fits, "{w}x{h}: {name}: {t:?}");
                    assert!(t.intersect(panel).is_empty(), "{w}x{h}: {name} lies over the tray");
                    assert!(t.height() > 30.0, "{w}x{h}: {name} has no height");
                }
            }
        }
    }

    /// Pointing at a cell, at a power and at the selection's card brings up what each is for, clear of the
    /// panel it is in; a finger held there does as well.
    #[test]
    fn whatever_is_pointed_at_says_what_it_is_for() {
        for screen in [UVec2::new(1280, 720), UVec2::new(844, 390)] {
            let mut app = on_screen(screen, g2_sim::Faction::Aoc, None);
            app.init_resource::<crate::touch::Touch>().add_plugins(TooltipPlugin);
            let w = app.world_mut();
            let mut cells = w.query::<(&crate::hud::GridButton, &ComputedNode, &bevy::ui::UiGlobalTransform)>();
            let cell = cells.iter(w).find(|c| c.0.0 == 0).map(|(_, n, tf)| area(n, tf)).unwrap();
            let power = boxes::<crate::hud::PowerTile>(&mut app)[0];
            let card = boxes::<crate::hud::SelectionCard>(&mut app)[0];
            for (spot, want) in
                [(cell, "Makes the power"), (power, "Your superweapon"), (card, "Puts up all your buildings")]
            {
                app.world_mut().resource_mut::<crate::touch::Touch>().reads = Some(spot.center());
                (0..2).for_each(|_| app.update());
                let tips = boxes::<Tip>(&mut app);
                assert_eq!(tips.len(), 1, "{screen}: {want}");
                let clear = |p: &&Rect| p.contains(spot.center()) && !p.intersect(tips[0]).is_empty();
                assert_eq!(boxes::<crate::hud::HudPanel>(&mut app).iter().find(clear), None, "{screen}: {want}");
                let w = app.world_mut();
                let told = w.query::<&Text>().iter(w).any(|t| t.0.starts_with(want));
                assert!(told, "{screen}: {want}");
            }
            app.world_mut().resource_mut::<crate::touch::Touch>().reads = None;
            app.update();
            assert!(boxes::<Tip>(&mut app).is_empty(), "gone with the finger");
        }
    }

    /// What the rules say by themselves: what a building leads to, as the player's general has it, and who only
    /// points.
    #[test]
    fn a_tooltip_says_what_a_building_leads_to() {
        use g2_rules::ids::*;
        let r = g2_rules::rules();
        let told = |general: Option<&str>, d| {
            let mut players = Sim::players([g2_sim::Faction::Aoc, g2_sim::Faction::Eu], false);
            players[0].general = general.and_then(|g| r.find_general(g));
            let sim = Sim::new(g2_rules::crater_ridge(), None, 1, players);
            let own = r.own(sim.world.player(sim.local).general, d);
            lines(&sim, &Selection(Vec::new()), Slot::Def(own), &Keys::default())
        };
        let info = |s: &str| Line::Info(s.into());
        let shed = told(None, AOC_TECH_LAB);
        assert!(matches!(shed[1], Line::Purpose(_)), "right under the name: {shed:?}");
        let allows = "Allows: Crowdfunder, Flamingo Pond, Beekeeper, Special Delivery, Budget Cruise, Loaner";
        assert!(shed.contains(&info(allows)), "{shed:?}");
        assert!(
            told(Some("Hive Mind"), AOC_FACTORY)
                .contains(&info("Makes: Doorstop, Dry-Dock Torpedo, Special Delivery, Budget Cruise"))
        );
        let spy = told(None, AOC_NEIGHBOUR);
        assert!(spy.contains(&info("Points out enemies at range 50: everyone fires faster at those")), "{spy:?}");
        let hides = info("Hidden while it stands still, until it fires; again after 2 s");
        let doorstop = told(Some("Open Secret"), AOC_DOORSTOP);
        assert!(doorstop.contains(&hides), "{doorstop:?}");
    }
}
