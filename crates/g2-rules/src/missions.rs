//! The campaigns: eight missions of a war seen from three sides, five of the AntiOrcCoalition and
//! Zero Hour's own.
//!
//! Positions are world units on each map. Wave sizes and timings are placeholders, tuned until
//! the `Normal` AI in the player's seat wins every mission on Easy and Normal
//! (`g2-maps/tests/campaign.rs`); the AntiOrcCoalition's last four also until the `Easy` AI can't rush them on
//! Normal. The difficulty scales them from `Difficulty`.
//!
//! A mission's place in the list is its id: new ones go at the end, whichever campaign they are of.

use g2_sim::TICKS_PER_SECOND as S;
use g2_sim::defs::Faction::{Aoc, Apa, Eu, Gla};
use g2_sim::map::AiLevel::{Easy, Normal};
use g2_sim::mission::{
    Action, Area, Campaign, Force, Goal, Mission, NOBODY, Objective, Script, Side, Trigger, What, When,
};

use crate::ids::*;
use zero_hour_china::*;
use zero_hour_usa::*;

mod zero_hour_china;
mod zero_hour_usa;

const fn f(owner: u8, def: g2_sim::DefId, x: i64, y: i64) -> Force {
    Force::new(owner, def, x, y)
}

const fn area(x: i64, y: i64, radius: i64) -> Area {
    Area { at: (x, y), radius }
}

pub static MISSIONS: [Mission; 23] = [
    // 1. EU: a small GLA cell, an Easy opponent, help on the way.
    Mission {
        key: "first-light",
        campaign: Campaign::HalfPastZero,
        name: "First Light",
        map: "Crater Ridge",
        briefing: "Crater Ridge, 0600. A GLA cell has dug in on the far rim of the crater and is taxing \
                   every convoy that crosses it. Your forward command center came down on the near rim \
                   overnight with a dozer and a recon company. Get your supply line running, keep the \
                   command center standing, and burn out their headquarters. Brussels promises armour \
                   once you have shown you can hold the rim.",
        sides: &[
            Side { faction: Eu, credits: 10_000, ai: Some(Easy), general: None, builds: None },
            Side {
                faction: Gla,
                credits: 4_000,
                ai: Some(Easy),
                general: None,
                builds: Some(&[GLA_WORKER, GLA_STASH, GLA_BARRACKS, GLA_REBEL, GLA_RPG, GLA_ROCKET_SITE]),
            },
        ],
        forces: &[
            f(0, EU_CC, 80, 80).tagged(1),
            f(0, EU_DOZER, 80, 100),
            f(0, EU_RANGER, 112, 108).times(4),
            f(0, EU_AEGIS, 100, 124).times(2),
            f(1, GLA_CC, 320, 320).tagged(2),
            f(1, GLA_WORKER, 320, 298),
            f(1, GLA_BARRACKS, 300, 352),
            f(1, GLA_ROCKET_SITE, 292, 290),
            f(1, GLA_REBEL, 302, 302).times(6),
        ],
        objectives: &[
            Objective { text: "Destroy the GLA headquarters on the far rim.", goal: Goal::Destroy { tag: 2 } },
            Objective { text: "Keep your command center standing.", goal: Goal::Protect { tag: 1 } },
        ],
        triggers: &[
            Trigger {
                when: When::At(5 * S),
                then: &[Action::Say("Command center is down and secure. Get the harvesters running.")],
            },
            Trigger {
                when: When::At(90 * S),
                then: &[
                    Action::Say("Rabble on the crater floor, heading for your base!"),
                    Action::Spawn { forces: &[f(1, GLA_REBEL, 250, 250).times(6)], route: &[(100, 110)] },
                ],
            },
            Trigger {
                when: When::At(210 * S),
                then: &[
                    Action::Say("Two Aegis tanks have rolled in from the coast road. They are yours."),
                    Action::Spawn { forces: &[f(0, EU_AEGIS, 40, 120).times(2)], route: &[] },
                ],
            },
            Trigger {
                when: When::At(300 * S),
                then: &[
                    Action::Say("A supply drop has landed: 4,000 credits."),
                    Action::Credits { player: 0, amount: 4_000 },
                ],
            },
            Trigger {
                when: When::Destroyed(2),
                then: &[Action::Say("Their headquarters is burning. The rim is ours.")],
            },
        ],
    },
    // 2. APA: hold a road against four GLA waves, with a depot to protect.
    Mission {
        key: "dust-line",
        campaign: Campaign::HalfPastZero,
        name: "Dust Line",
        map: "zh:Tournament Desert",
        briefing: "The desert road is the only way APA supplies reach the coast, and the GLA means to cut \
                   it. Our depot in the south must not fall. Raiders will come down from the northern \
                   oasis in waves, each larger than the last. Hold for nine minutes, until the main \
                   column is through. Warlord tanks are on their way from the depot at Qaryat; they will \
                   reach you in five.",
        sides: &[
            Side { faction: Apa, credits: 10_000, ai: Some(Easy), general: None, builds: None },
            Side { faction: Gla, credits: 0, ai: Some(Easy), general: None, builds: None },
        ],
        forces: &[
            f(0, APA_CC, 168, 99),
            f(0, APA_CRANE, 168, 122),
            f(0, APA_SUPPLY, 212, 48).tagged(1),
            f(0, APA_POWER, 128, 72),
            f(0, APA_HARVESTER, 200, 70),
            f(0, APA_RED_GUARD, 168, 145).times(4),
            f(0, APA_GATLING, 140, 140).times(2),
        ],
        objectives: &[
            Objective { text: "Hold the road for nine minutes.", goal: Goal::Survive { ticks: 540 * S } },
            Objective { text: "The supply depot must not fall.", goal: Goal::Protect { tag: 1 } },
        ],
        triggers: &[
            Trigger {
                when: When::At(5 * S),
                then: &[Action::Say("Lookouts on the ridge. First raiders expected within two minutes.")],
            },
            Trigger {
                when: When::At(120 * S),
                then: &[
                    Action::Say("First wave: rabble and a technical, coming down the road."),
                    Action::Spawn {
                        forces: &[f(1, GLA_REBEL, 167, 385).times(8), f(1, GLA_TECHNICAL, 190, 385)],
                        route: &[(168, 130)],
                    },
                ],
            },
            Trigger {
                when: When::At(240 * S),
                then: &[
                    Action::Say("Second wave! RPG teams with them this time."),
                    Action::Spawn {
                        forces: &[
                            f(1, GLA_REBEL, 150, 385).times(8),
                            f(1, GLA_RPG, 185, 385).times(3),
                            f(1, GLA_TECHNICAL, 210, 370).times(2),
                        ],
                        route: &[(168, 130)],
                    },
                ],
            },
            Trigger {
                when: When::At(300 * S),
                then: &[
                    Action::Say("The Warlords from Qaryat have arrived."),
                    Action::Spawn { forces: &[f(0, APA_WARLORD, 106, 70).times(2)], route: &[] },
                ],
            },
            Trigger {
                when: When::At(390 * S),
                then: &[
                    Action::Say("Third wave: Scorpion tanks on the road!"),
                    Action::Spawn {
                        forces: &[f(1, GLA_SCORPION, 167, 385).times(3), f(1, GLA_RPG, 140, 375).times(3)],
                        route: &[(168, 130)],
                    },
                ],
            },
            Trigger {
                when: When::At(480 * S),
                then: &[
                    Action::Say("They are throwing everything at us. One minute to go!"),
                    Action::Spawn {
                        forces: &[
                            f(1, GLA_SCORPION, 167, 385).times(3),
                            f(1, GLA_REBEL, 140, 385).times(10),
                            f(1, GLA_TECHNICAL, 200, 370).times(3),
                        ],
                        route: &[(190, 60)],
                    },
                ],
            },
            Trigger { when: When::Done(0), then: &[Action::Say("The column is through. The road held.")] },
        ],
    },
    // 3. GLA: take the pass, then raze an EU firebase that plays from the start.
    Mission {
        key: "mountain-pass",
        campaign: Campaign::HalfPastZero,
        name: "Mountain Pass",
        map: "gen:Alpine Assault",
        briefing: "The EU has built a firebase above the old mining town, and its guns cover the only \
                   pass through the mountains. Our cell in the valley is small, but the people of the \
                   town remember who feeds them. Take the pass, where the miners have hidden weapons and \
                   money for us, then tear the firebase down to the last wall. Expect their patrols to \
                   come looking for you.",
        sides: &[
            Side { faction: Gla, credits: 8_000, ai: Some(Easy), general: None, builds: None },
            Side { faction: Eu, credits: 4_000, ai: Some(Easy), general: None, builds: None },
        ],
        forces: &[
            f(0, GLA_CC, 225, 122),
            f(0, GLA_WORKER, 205, 140).times(2),
            f(0, GLA_STASH, 250, 98),
            f(0, GLA_BARRACKS, 192, 104),
            f(0, GLA_REBEL, 225, 160).times(8),
            f(0, GLA_TECHNICAL, 250, 150).times(2),
            f(1, EU_CC, 200, 375).tagged(2),
            f(1, EU_DOZER, 200, 352),
            f(1, EU_SUPPLY, 165, 382),
            f(1, EU_POWER, 232, 392),
            f(1, EU_BARRACKS, 238, 362),
            f(1, EU_CANNON_TURRET, 205, 330),
            f(1, EU_RANGER, 202, 340).times(3),
        ],
        objectives: &[
            Objective {
                text: "Take the pass below the old mine.",
                goal: Goal::Reach { area: Area { at: (200, 230), radius: 30 }, tag: None },
            },
            Objective {
                text: "Destroy every building of the EU firebase.",
                goal: Goal::DestroyAll { owner: 1, what: What::Buildings },
            },
        ],
        triggers: &[
            Trigger {
                when: When::Done(0),
                then: &[
                    Action::Say("The miners kept their word: Scorpions, technicals and 4,000 credits at the pass."),
                    Action::Spawn {
                        forces: &[
                            f(0, GLA_SCORPION, 198, 227).times(3),
                            f(0, GLA_SCORPION, 220, 215).times(2),
                            f(0, GLA_TECHNICAL, 226, 223).times(2),
                        ],
                        route: &[],
                    },
                    Action::Credits { player: 0, amount: 4_000 },
                ],
            },
            Trigger {
                when: When::At(180 * S),
                then: &[
                    Action::Say("An EU patrol is coming down from the firebase."),
                    Action::Spawn {
                        forces: &[f(1, EU_RANGER, 199, 316).times(4), f(1, EU_AEGIS, 220, 318)],
                        route: &[(220, 150)],
                    },
                ],
            },
            Trigger {
                when: When::At(420 * S),
                then: &[
                    Action::Say("EU armour is moving on the valley!"),
                    Action::Spawn {
                        forces: &[f(1, EU_AEGIS, 200, 318).times(2), f(1, EU_ROCKETS, 180, 318).times(3)],
                        route: &[(220, 150)],
                    },
                ],
            },
            Trigger {
                when: When::Destroyed(2),
                then: &[Action::Say("Their command center is gone. Finish the rest.")],
            },
        ],
    },
    // 4. EU: an APA base that plays from the start, attack waves on top, and a command center to keep.
    Mission {
        key: "iron-dragon",
        campaign: Campaign::HalfPastZero,
        name: "Iron Dragon",
        map: "zh:Tournament Desert",
        briefing: "The APA has moved a full armoured brigade into the desert under the Iron Dragon banner, \
                   and the road the GLA could not cut is now theirs. We hold the northern oasis with a \
                   base that is ready to fight. Their brigade will not wait for us: expect assaults from \
                   the south every few minutes. Break them, then destroy their headquarters and every \
                   building around it. If our command center falls, the operation is over.",
        sides: &[
            Side { faction: Eu, credits: 10_000, ai: Some(Easy), general: None, builds: None },
            Side {
                faction: Apa,
                credits: 2_000,
                ai: Some(Easy),
                general: None,
                builds: Some(&[
                    APA_CRANE,
                    APA_SUPPLY,
                    APA_HARVESTER,
                    APA_POWER,
                    APA_BARRACKS,
                    APA_FACTORY,
                    APA_GATLING_TURRET,
                    APA_RED_GUARD,
                    APA_TANK_HUNTER,
                    APA_WARLORD,
                    APA_GATLING,
                    APA_DRAGON,
                ]),
            },
        ],
        forces: &[
            f(0, EU_CC, 167, 352).tagged(1),
            f(0, EU_DOZER, 167, 330).times(2),
            f(0, EU_SUPPLY, 125, 402),
            f(0, EU_POWER, 205, 385),
            f(0, EU_BARRACKS, 130, 345),
            f(0, EU_FACTORY, 205, 345),
            f(0, EU_POWER, 95, 372),
            f(0, EU_POWER, 235, 365),
            f(0, EU_CANNON_TURRET, 150, 318),
            f(0, EU_CANNON_TURRET, 190, 318),
            f(0, EU_CANNON_TURRET, 142, 369),
            f(0, EU_CANNON_TURRET, 183, 377),
            f(0, EU_AEGIS, 170, 306).times(4),
            f(0, EU_RANGER, 141, 305).times(4),
            f(0, EU_ROCKETS, 197, 310).times(2),
            f(0, EU_ROCKETS, 170, 296).times(2),
            f(1, APA_CC, 168, 99).tagged(2),
            f(1, APA_CRANE, 168, 122),
            f(1, APA_SUPPLY, 212, 48),
            f(1, APA_POWER, 128, 72),
            f(1, APA_BARRACKS, 125, 110),
            f(1, APA_FACTORY, 212, 100),
            f(1, APA_GATLING_TURRET, 150, 140),
            f(1, APA_GATLING_TURRET, 190, 140),
            f(1, APA_RED_GUARD, 150, 160).times(4),
            f(1, APA_TANK_HUNTER, 130, 150).times(2),
            f(1, APA_WARLORD, 190, 165).times(2),
            f(1, APA_GATLING, 215, 150).times(2),
        ],
        objectives: &[
            Objective { text: "Destroy the APA headquarters.", goal: Goal::Destroy { tag: 2 } },
            Objective {
                text: "Destroy every building of the APA base.",
                goal: Goal::DestroyAll { owner: 1, what: What::Buildings },
            },
            Objective { text: "Keep your command center standing.", goal: Goal::Protect { tag: 1 } },
        ],
        triggers: &[
            Trigger {
                when: When::At(150 * S),
                then: &[
                    Action::Say("APA infantry and tank hunters, coming up the road!"),
                    Action::Spawn {
                        forces: &[f(1, APA_RED_GUARD, 167, 200).times(4), f(1, APA_TANK_HUNTER, 190, 200).times(2)],
                        route: &[(167, 330)],
                    },
                ],
            },
            Trigger {
                when: When::At(270 * S),
                then: &[
                    Action::Say("Reinforcements from Brussels: four Aegis tanks and an APC."),
                    Action::Spawn { forces: &[f(0, EU_AEGIS, 250, 405).times(4), f(0, EU_APC, 230, 410)], route: &[] },
                ],
            },
            Trigger {
                when: When::At(330 * S),
                then: &[
                    Action::Say("Warlord tanks and Gatlings, heading for the oasis!"),
                    Action::Spawn {
                        forces: &[f(1, APA_WARLORD, 167, 200).times(2), f(1, APA_GATLING, 190, 200).times(2)],
                        route: &[(167, 330)],
                    },
                ],
            },
            Trigger {
                when: When::At(540 * S),
                then: &[
                    Action::Say("The Iron Dragon itself: their heaviest assault yet!"),
                    Action::Spawn {
                        forces: &[
                            f(1, APA_DRAGON, 167, 200).times(2),
                            f(1, APA_WARLORD, 190, 200).times(2),
                            f(1, APA_THUNDERFIST, 145, 200).times(3),
                        ],
                        route: &[(167, 330)],
                    },
                ],
            },
            Trigger {
                when: When::Destroyed(2),
                then: &[Action::Say("Their headquarters has fallen. Clear the base.")],
            },
        ],
    },
    // 5. APA: a GLA base that rebuilds from a short list, technicals patrolling the snowfield,
    //    rocket teams guarding the eastern pile, and raids while their headquarters stands.
    Mission {
        key: "frozen-watch",
        campaign: Campaign::HalfPastZero,
        name: "Frozen Watch",
        map: "gen:Winter Wolf",
        briefing: "The pass at Winter Wolf freezes shut in a month, and a GLA cell has dug in on its \
                   southern slope to tax the last trucks through. They are poor but stubborn: their \
                   barracks will rebuild whatever you knock down, and their technicals drive a loop \
                   across the snowfield looking for stragglers. Rocket teams sit on the supply pile \
                   to the east. Every few minutes they send raiders north. Take out the headquarters \
                   and the raids stop; burn every building and the pass is ours for the winter.",
        sides: &[
            Side { faction: Apa, credits: 10_000, ai: Some(Easy), general: None, builds: None },
            Side {
                faction: Gla,
                credits: 6_000,
                ai: Some(Easy),
                general: None,
                builds: Some(&[GLA_WORKER, GLA_STASH, GLA_BARRACKS, GLA_REBEL, GLA_RPG, GLA_ROCKET_SITE]),
            },
        ],
        forces: &[
            f(0, APA_CC, 60, 80),
            f(0, APA_CRANE, 60, 102),
            f(0, APA_SUPPLY, 91, 45),
            f(0, APA_HARVESTER, 96, 64),
            f(0, APA_POWER, 32, 100),
            f(0, APA_BARRACKS, 88, 100),
            f(0, APA_RED_GUARD, 100, 124).times(4),
            f(0, APA_WARLORD, 115, 82).times(2),
            f(0, APA_TANK_HUNTER, 70, 130).times(2),
            f(1, GLA_CC, 320, 300).tagged(2),
            f(1, GLA_WORKER, 300, 304),
            f(1, GLA_STASH, 272, 330),
            f(1, GLA_BARRACKS, 336, 265),
            f(1, GLA_ROCKET_SITE, 292, 272),
            f(1, GLA_ROCKET_SITE, 352, 300),
            f(1, GLA_ROCKET_SITE, 298, 324),
            f(1, GLA_REBEL, 298, 289).times(8),
            f(1, GLA_RPG, 340, 320).times(3),
            f(1, GLA_SCORPION, 310, 250).times(3).guard(area(310, 255, 30)),
            f(1, GLA_TECHNICAL, 250, 200).times(3).tagged(3).patrol(&[(250, 200), (150, 180), (200, 110), (265, 150)]),
            f(1, GLA_RPG, 220, 105).times(4).guard(area(225, 110, 25)),
        ],
        objectives: &[
            Objective { text: "Destroy the GLA headquarters.", goal: Goal::Destroy { tag: 2 } },
            Objective {
                text: "Destroy every building of the GLA cell.",
                goal: Goal::DestroyAll { owner: 1, what: What::Buildings },
            },
        ],
        triggers: &[
            Trigger {
                when: When::At(5 * S),
                then: &[Action::Say("Technicals are circling the snowfield. Rocket teams hold the east pile.")],
            },
            Trigger {
                when: When::Every { from: 120 * S, every: 90 * S, times: 6, while_alive: Some(2) },
                then: &[
                    Action::Say("Raiders coming up from the southern slope!"),
                    Action::Spawn {
                        forces: &[
                            f(1, GLA_REBEL, 330, 240).times(8),
                            f(1, GLA_RPG, 315, 235).times(2),
                            f(1, GLA_TECHNICAL, 345, 250).times(2),
                        ],
                        route: &[(250, 200), (150, 160), (80, 110)],
                    },
                ],
            },
            Trigger {
                when: When::Destroyed(3),
                then: &[Action::Say("Their patrol leader is down. The snowfield is quiet.")],
            },
            Trigger {
                when: When::Destroyed(2),
                then: &[Action::Say("Their headquarters is gone: no more raids. Clear the slope.")],
            },
        ],
    },
    // 6. EU: a GLA seat that stands idle, its patrol and its guards on the oil field, until the
    //    player comes close or time runs out; then it plays, and its waves take the long road.
    Mission {
        key: "ash-road",
        campaign: Campaign::HalfPastZero,
        name: "Ash Road",
        map: "zh:Leipzig Lowlands",
        briefing: "The lowlands east of the river are quiet, and quiet is what worries Brussels. A GLA \
                   warlord has a base in the north-east and has not moved in weeks; his technicals \
                   drive the same loop every morning and rocket teams squat on the oil wells in the \
                   middle of the plain. The moment we touch the wells, or within seven minutes \
                   whatever we do, he will wake up and come at us along the ash road. Set up your base \
                   in the south-west, keep the command center standing, and leave nothing of his.",
        sides: &[
            Side { faction: Eu, credits: 10_000, ai: Some(Easy), general: None, builds: None },
            Side {
                faction: Gla,
                credits: 3_000,
                ai: None,
                general: None,
                builds: Some(&[
                    GLA_WORKER,
                    GLA_STASH,
                    GLA_BARRACKS,
                    GLA_FACTORY,
                    GLA_REBEL,
                    GLA_RPG,
                    GLA_TECHNICAL,
                    GLA_SCORPION,
                    GLA_ROCKET_SITE,
                ]),
            },
        ],
        forces: &[
            f(0, EU_CC, 80, 340).tagged(1),
            f(0, EU_DOZER, 80, 315),
            f(0, EU_SUPPLY, 45, 385),
            f(0, EU_HARVESTER, 52, 362),
            f(0, EU_POWER, 110, 372),
            f(0, EU_BARRACKS, 116, 330),
            f(0, EU_CANNON_TURRET, 131, 308),
            f(0, EU_AEGIS, 110, 300).times(3),
            f(0, EU_RANGER, 135, 345).times(4),
            f(1, GLA_CC, 500, 80).tagged(2),
            f(1, GLA_WORKER, 480, 98),
            f(1, GLA_STASH, 535, 45),
            f(1, GLA_BARRACKS, 468, 58),
            f(1, GLA_FACTORY, 530, 112),
            f(1, GLA_ROCKET_SITE, 460, 112),
            f(1, GLA_ROCKET_SITE, 482, 132),
            f(1, GLA_ROCKET_SITE, 440, 80),
            f(1, GLA_REBEL, 472, 98).times(8),
            f(1, GLA_SCORPION, 430, 140).times(3).guard(area(440, 130, 30)),
            f(1, GLA_TECHNICAL, 300, 310).times(3).tagged(3).patrol(&[(300, 310), (440, 310), (440, 170), (340, 170)]),
            f(1, GLA_RPG, 292, 190).times(3).guard(area(292, 190, 25)),
        ],
        objectives: &[
            Objective {
                text: "Destroy every building of the GLA base.",
                goal: Goal::DestroyAll { owner: 1, what: What::Buildings },
            },
            Objective { text: "Keep your command center standing.", goal: Goal::Protect { tag: 1 } },
        ],
        triggers: &[
            Trigger {
                when: When::At(5 * S),
                then: &[Action::Say("All quiet in the north-east. Their technicals are on their morning loop.")],
            },
            Trigger {
                when: When::Entered { player: 0, area: area(290, 215, 40) },
                then: &[
                    Action::Say("We're at the wells, and the warlord has noticed. His base is stirring."),
                    Action::Wake { player: 1, level: Easy },
                ],
            },
            Trigger {
                when: When::At(420 * S),
                then: &[
                    Action::Say("Movement at the GLA base: they are coming."),
                    Action::Wake { player: 1, level: Easy },
                ],
            },
            Trigger {
                when: When::At(240 * S),
                then: &[
                    Action::Say("Two Aegis tanks and a howitzer have crossed the river. They are yours."),
                    Action::Spawn {
                        forces: &[f(0, EU_AEGIS, 40, 300).times(2), f(0, EU_HOWITZER, 30, 320)],
                        route: &[],
                    },
                ],
            },
            Trigger {
                when: When::Every { from: 240 * S, every: 120 * S, times: 6, while_alive: Some(2) },
                then: &[
                    Action::Say("A GLA column on the ash road!"),
                    Action::Spawn {
                        forces: &[
                            f(1, GLA_REBEL, 450, 140).times(5),
                            f(1, GLA_TECHNICAL, 470, 150),
                            f(1, GLA_SCORPION, 492, 143).times(2),
                        ],
                        route: &[(440, 200), (240, 310), (110, 305)],
                    },
                ],
            },
            Trigger {
                when: When::Destroyed(2),
                then: &[Action::Say("The warlord's headquarters is burning. Finish the base.")],
            },
        ],
    },
    // 7. GLA: raid an EU firebase whose patrols and guards are fed from a war factory; while
    //    it stands, a fresh patrol rolls out every few minutes.
    Mission {
        key: "burnt-orchards",
        campaign: Campaign::HalfPastZero,
        name: "Burnt Orchards",
        map: "gen:Scorched Earth",
        briefing: "The EU has turned the orchards east of the village into a firebase, and every \
                   morning a patrol rolls out of its war factory to remind the farmers who is in \
                   charge. Its tanks stand guard south of the factory. Our cell is small, but the \
                   village is with us and the burnt groves give cover. The war factory is the heart \
                   of it: while it stands, new patrols keep coming. Bring it down first, then tear \
                   down the rest so the orchards can grow back.",
        sides: &[
            Side { faction: Gla, credits: 8_000, ai: Some(Easy), general: None, builds: None },
            Side {
                faction: Eu,
                credits: 4_000,
                ai: Some(Easy),
                general: None,
                builds: Some(&[
                    EU_DOZER,
                    EU_SUPPLY,
                    EU_HARVESTER,
                    EU_POWER,
                    EU_BARRACKS,
                    EU_FACTORY,
                    EU_RANGER,
                    EU_ROCKETS,
                    EU_AEGIS,
                    EU_CANNON_TURRET,
                ]),
            },
        ],
        forces: &[
            f(0, GLA_CC, 50, 125),
            f(0, GLA_WORKER, 50, 152).times(2),
            f(0, GLA_STASH, 40, 65),
            f(0, GLA_BARRACKS, 79, 102),
            f(0, GLA_FACTORY, 85, 153),
            f(0, GLA_REBEL, 74, 129).times(8),
            f(0, GLA_TECHNICAL, 56, 178).times(4),
            f(0, GLA_RPG, 30, 100).times(2),
            f(1, EU_CC, 265, 150).tagged(2),
            f(1, EU_DOZER, 265, 175),
            f(1, EU_SUPPLY, 260, 72),
            f(1, EU_POWER, 292, 120),
            f(1, EU_BARRACKS, 242, 117),
            f(1, EU_FACTORY, 285, 192).tagged(3),
            f(1, EU_CANNON_TURRET, 220, 102),
            f(1, EU_CANNON_TURRET, 225, 200),
            f(1, EU_ROCKETS, 215, 132),
            f(1, EU_RANGER, 190, 60).times(4).tagged(4).patrol(&[(190, 60), (185, 190), (140, 250)]),
            f(1, EU_AEGIS, 250, 205).times(2).guard(area(250, 205, 30)),
        ],
        objectives: &[
            Objective { text: "Destroy the EU war factory.", goal: Goal::Destroy { tag: 3 } },
            Objective {
                text: "Destroy every building of the firebase.",
                goal: Goal::DestroyAll { owner: 1, what: What::Buildings },
            },
        ],
        triggers: &[
            Trigger {
                when: When::At(5 * S),
                then: &[Action::Say("An EU patrol is walking the groves. Their tanks sit south of the factory.")],
            },
            Trigger {
                when: When::Every { from: 180 * S, every: 150 * S, times: 5, while_alive: Some(3) },
                then: &[
                    Action::Say("A fresh EU patrol is rolling out of the war factory."),
                    Action::Spawn {
                        forces: &[f(1, EU_AEGIS, 290, 216), f(1, EU_RANGER, 270, 220).times(4)],
                        route: &[(200, 170), (90, 135)],
                    },
                ],
            },
            Trigger {
                when: When::At(300 * S),
                then: &[
                    Action::Say("The villagers have dug up a cache: 8,000 credits and four Scorpions."),
                    Action::Credits { player: 0, amount: 8_000 },
                    Action::Spawn { forces: &[f(0, GLA_SCORPION, 30, 230).times(4)], route: &[] },
                ],
            },
            Trigger {
                when: When::Done(0),
                then: &[Action::Say("The war factory is down: no more patrols. Burn the rest.")],
            },
        ],
    },
    // 8. EU: two enemies, an APA brigade that plays from the start and a GLA cell that joins,
    //    and raids, when the brigade's headquarters falls (or at seven minutes); a command
    //    center to keep.
    Mission {
        key: "cold-front",
        campaign: Campaign::HalfPastZero,
        name: "Cold Front",
        map: "gen:Tournament Tundra",
        briefing: "Two armies, one valley. The APA has a brigade camped in the south-east of the tundra \
                   and sends a column at us every few minutes; the GLA holds the north-east, its \
                   fighters guarding the frozen fields and its technicals on patrol, and so far it has \
                   kept out of the APA's way. That will not last: the day the APA falls, or the day \
                   the GLA tires of waiting, they will come for us too. Hold the north-west, keep the \
                   command center standing, and leave neither of them a building.",
        sides: &[
            Side { faction: Eu, credits: 29_000, ai: Some(Easy), general: None, builds: None },
            Side {
                faction: Apa,
                credits: 3_000,
                ai: Some(Easy),
                general: None,
                builds: Some(&[
                    APA_CRANE,
                    APA_SUPPLY,
                    APA_HARVESTER,
                    APA_POWER,
                    APA_BARRACKS,
                    APA_FACTORY,
                    APA_RED_GUARD,
                    APA_TANK_HUNTER,
                    APA_GATLING,
                    APA_GATLING_TURRET,
                ]),
            },
            Side {
                faction: Gla,
                credits: 3_000,
                ai: None,
                general: None,
                builds: Some(&[GLA_WORKER, GLA_STASH, GLA_BARRACKS, GLA_REBEL, GLA_RPG, GLA_ROCKET_SITE]),
            },
        ],
        forces: &[
            f(0, EU_CC, 70, 75).tagged(1),
            f(0, EU_DOZER, 70, 100),
            f(0, EU_SUPPLY, 115, 40),
            f(0, EU_HARVESTER, 120, 62).times(2),
            f(0, EU_POWER, 40, 100),
            f(0, EU_BARRACKS, 110, 122),
            f(0, EU_FACTORY, 39, 54),
            f(0, EU_POWER, 25, 122),
            f(0, EU_CANNON_TURRET, 77, 153),
            f(0, EU_CANNON_TURRET, 115, 88),
            f(0, EU_AEGIS, 96, 81).times(3),
            f(0, EU_RANGER, 135, 105).times(4),
            f(0, EU_ROCKETS, 70, 128).times(2),
            f(1, APA_CC, 345, 345).tagged(2),
            f(1, APA_CRANE, 330, 325),
            f(1, APA_SUPPLY, 300, 375),
            f(1, APA_POWER, 375, 375),
            f(1, APA_BARRACKS, 372, 318),
            f(1, APA_FACTORY, 292, 309),
            f(1, APA_GATLING_TURRET, 320, 300),
            f(1, APA_GATLING_TURRET, 285, 354),
            f(1, APA_RED_GUARD, 345, 300).times(4),
            f(1, APA_TANK_HUNTER, 360, 290).times(3),
            f(1, APA_GATLING, 302, 291).times(3).guard(area(302, 291, 30)),
            f(2, GLA_CC, 345, 75).tagged(3),
            f(2, GLA_WORKER, 345, 100),
            f(2, GLA_STASH, 372, 48),
            f(2, GLA_BARRACKS, 320, 45),
            f(2, GLA_ROCKET_SITE, 300, 80),
            f(2, GLA_REBEL, 300, 110).times(10).guard(area(300, 110, 30)),
            f(2, GLA_RPG, 320, 120).times(3).guard(area(300, 110, 30)),
            f(2, GLA_TECHNICAL, 250, 105).times(3).tagged(4).patrol(&[(250, 105), (250, 200), (320, 200)]),
        ],
        objectives: &[
            Objective {
                text: "Destroy every building of the APA brigade.",
                goal: Goal::DestroyAll { owner: 1, what: What::Buildings },
            },
            Objective {
                text: "Destroy every building of the GLA cell.",
                goal: Goal::DestroyAll { owner: 2, what: What::Buildings },
            },
            Objective { text: "Keep your command center standing.", goal: Goal::Protect { tag: 1 } },
        ],
        triggers: &[
            Trigger {
                when: When::At(5 * S),
                then: &[Action::Say("APA to the south-east, GLA to the north-east. The GLA is watching, for now.")],
            },
            Trigger {
                when: When::Every { from: 210 * S, every: 210 * S, times: 4, while_alive: Some(2) },
                then: &[
                    Action::Say("An APA column is crossing the tundra!"),
                    Action::Spawn {
                        forces: &[
                            f(1, APA_RED_GUARD, 300, 270).times(4),
                            f(1, APA_TANK_HUNTER, 280, 270).times(2),
                            f(1, APA_GATLING, 320, 275),
                        ],
                        route: &[(210, 310), (100, 150), (80, 110)],
                    },
                ],
            },
            Trigger {
                when: When::Destroyed(2),
                then: &[
                    Action::Say("The APA headquarters is down, and the GLA has decided we are next."),
                    Action::Wake { player: 2, level: Easy },
                ],
            },
            Trigger {
                when: When::At(420 * S),
                then: &[Action::Say("The GLA is on the move!"), Action::Wake { player: 2, level: Easy }],
            },
            Trigger {
                when: When::Every { from: 450 * S, every: 120 * S, times: 4, while_alive: Some(3) },
                then: &[
                    Action::Say("GLA raiders out of the north-east!"),
                    Action::Spawn {
                        forces: &[f(2, GLA_REBEL, 300, 140).times(6), f(2, GLA_TECHNICAL, 280, 140).times(2)],
                        route: &[(200, 110), (140, 95)],
                    },
                ],
            },
            Trigger {
                when: When::At(360 * S),
                then: &[
                    Action::Say("Brussels sends three Aegis tanks and an APC."),
                    Action::Spawn { forces: &[f(0, EU_AEGIS, 30, 175).times(3), f(0, EU_APC, 30, 195)], route: &[] },
                ],
            },
        ],
    },
    // 9. AOC: a flagship in its harbour, a landing on the far shore, and what the bathroom had to give.
    Mission {
        key: "bath-night",
        campaign: Campaign::AntiOrcCoalition,
        name: "Bath Night",
        map: "zh:Bombardment Beach",
        briefing: "The APA's flagship is moored in the bay: the pride of an invasion that was going to take \
                   three days. Nothing we own can match her guns, so nothing we own will try. The workshop \
                   has emptied every bathroom on the coast instead. Launch from the western beach, go in \
                   along the northern shore, and send the ducks at her side. Her depot stands by the \
                   water too, which was careless. And hurry: she has orders to sail, and when she does, our \
                   beach is in range.",
        sides: &[
            Side { faction: Aoc, credits: 12_000, ai: Some(Easy), general: None, builds: None },
            Side {
                faction: Apa,
                credits: 3_000,
                ai: Some(Easy),
                general: None,
                builds: Some(&[APA_RED_GUARD, APA_TANK_HUNTER]),
            },
        ],
        forces: &[
            f(0, AOC_CC, 128, 54).tagged(1),
            f(0, AOC_TRACTOR, 112, 88).times(2),
            f(0, AOC_POWER, 152, 56),
            f(0, AOC_POWER, 164, 62),
            f(0, AOC_POWER, 140, 110),
            f(0, AOC_POWER, 124, 110),
            f(0, AOC_POWER, 100, 60),
            f(0, AOC_SUPPLY, 90, 156),
            f(0, AOC_BARRACKS, 166, 82),
            f(0, AOC_FACTORY, 134, 160),
            f(0, AOC_PITCHFORK, 150, 100),
            f(0, AOC_RAMP, 84, 114),
            f(0, AOC_BATHTUB, 62, 60).times(2),
            f(0, AOC_DUCK, 62, 40).times(4),
            f(0, AOC_VOLUNTEER, 128, 125).times(6),
            f(0, AOC_CAN_OPENER, 154, 132).times(3),
            f(0, AOC_HAND_ME_DOWN, 120, 128).times(2),
            f(1, APA_FLAGSHIP, 266, 26).tagged(2).guard(area(266, 26, 12)),
            f(1, APA_SUPPLY, 312, 44).tagged(3),
            f(1, APA_CC, 384, 80),
            f(1, APA_POWER, 420, 60),
            f(1, APA_POWER, 420, 90),
            f(1, APA_POWER, 430, 116),
            f(1, APA_BARRACKS, 346, 112),
            f(1, APA_GATLING_TURRET, 306, 76),
            f(1, APA_GATLING_TURRET, 330, 130),
            f(1, APA_RED_GUARD, 330, 96).times(5),
            f(1, APA_TANK_HUNTER, 340, 78).times(2),
        ],
        objectives: &[
            Objective { text: "Sink the APA's flagship.", goal: Goal::Destroy { tag: 2 } },
            Objective { text: "Destroy the depot on the quay.", goal: Goal::Destroy { tag: 3 } },
            Objective { text: "Keep the Dugout standing.", goal: Goal::Protect { tag: 1 } },
        ],
        triggers: &[
            Trigger {
                when: When::At(5 * S),
                then: &[Action::Say("The tubs are in the water. Ducks go off at whatever you send them at, once.")],
            },
            Trigger {
                when: When::At(150 * S),
                then: &[
                    Action::Say("They have found the beach: infantry coming along the neck."),
                    Action::Spawn {
                        forces: &[f(1, APA_RED_GUARD, 330, 150).times(6), f(1, APA_TANK_HUNTER, 340, 160).times(2)],
                        route: &[(175, 114)],
                    },
                ],
            },
            Trigger {
                when: When::At(210 * S),
                then: &[
                    Action::Say("A school down the coast has sent its swimming class's ducks. And 3,000 credits."),
                    Action::Spawn { forces: &[f(0, AOC_DUCK, 40, 40).times(4)], route: &[] },
                    Action::Credits { player: 0, amount: 3_000 },
                ],
            },
            Trigger {
                when: When::Destroyed(3),
                then: &[Action::Say("The quay is on fire. Nobody there was smoking, they say.")],
            },
            Trigger {
                when: When::At(360 * S),
                then: &[
                    Action::Say("Tanks on the neck!"),
                    Action::Spawn {
                        forces: &[f(1, APA_WARLORD, 330, 150).times(2), f(1, APA_GATLING, 345, 160)],
                        route: &[(175, 114)],
                    },
                ],
            },
            Trigger {
                when: When::At(480 * S),
                then: &[
                    Action::Say("The flagship has cast off! She is coming round to shell the beach."),
                    Action::Order { tag: 2, script: Script::Patrol(&[(190, 14), (266, 26)]) },
                ],
            },
            Trigger {
                when: When::Destroyed(2),
                then: &[Action::Say("She is going down. Her captain reports a fire, then a storm, then nothing.")],
            },
        ],
    },
    // 10. AOC: a mail room to get into, and a whole base that then stands still for a minute.
    Mission {
        key: "youve-got-mail",
        campaign: Campaign::AntiOrcCoalition,
        name: "You've Got Mail",
        map: "gen:Desert Fury",
        briefing: "Abu Discount's cell has given up telephones: too easy to listen to. It ordered five \
                   thousand pagers from the lowest bidder instead, and the lowest bidder was us. The last \
                   parcel has to be delivered by hand. Get somebody into the mail room at the depot on \
                   the near side of his base; the Nosy Neighbour can walk in with the post. Then \
                   everything he owns starts beeping, and for one minute his guns, his tunnels and his \
                   workshops are off. Have your tanks at the gate before it rings.",
        sides: &[
            Side { faction: Aoc, credits: 12_000, ai: Some(Easy), general: None, builds: None },
            Side {
                faction: Gla,
                credits: 8_000,
                ai: Some(Normal),
                general: None,
                builds: Some(&[
                    GLA_WORKER,
                    GLA_STASH,
                    GLA_BARRACKS,
                    GLA_FACTORY,
                    GLA_REBEL,
                    GLA_RPG,
                    GLA_TECHNICAL,
                    GLA_SCORPION,
                    GLA_ROCKET_SITE,
                ]),
            },
        ],
        forces: &[
            f(0, AOC_CC, 74, 84).tagged(1),
            f(0, AOC_TRACTOR, 74, 108).times(2),
            f(0, AOC_POWER, 44, 72),
            f(0, AOC_POWER, 44, 86),
            f(0, AOC_POWER, 44, 100),
            f(0, AOC_POWER, 58, 118),
            f(0, AOC_POWER, 44, 114),
            f(0, AOC_SUPPLY, 68, 44),
            f(0, AOC_BARRACKS, 106, 72),
            f(0, AOC_FACTORY, 92, 128),
            f(0, AOC_PITCHFORK, 128, 100),
            f(0, AOC_NEIGHBOUR, 112, 102).times(2),
            f(0, AOC_VOLUNTEER, 118, 118).times(6),
            f(0, AOC_CAN_OPENER, 106, 112).times(3),
            f(0, AOC_HAND_ME_DOWN, 128, 136).times(4),
            f(1, GLA_STASH, 288, 292).tagged(2),
            f(1, GLA_CC, 338, 347).tagged(3),
            f(1, GLA_WORKER, 338, 322),
            f(1, GLA_STASH, 378, 362),
            f(1, GLA_BARRACKS, 372, 318),
            f(1, GLA_FACTORY, 326, 388),
            f(1, GLA_BLACK_MARKET, 385, 285),
            f(1, GLA_TUNNEL, 268, 304),
            f(1, GLA_TUNNEL, 302, 268),
            f(1, GLA_ROCKET_SITE, 284, 324),
            f(1, GLA_ROCKET_SITE, 324, 282),
            f(1, GLA_ROCKET_SITE, 345, 300),
            f(1, GLA_ROCKET_SITE, 312, 340),
            f(1, GLA_RPG, 312, 312).times(3).guard(area(312, 312, 40)),
            f(1, GLA_ROCKET_SITE, 262, 322),
            f(1, GLA_ROCKET_SITE, 280, 262),
            f(1, GLA_REBEL, 305, 318).times(6),
            f(1, GLA_REBEL, 276, 277).times(6).guard(area(276, 277, 30)),
            f(1, GLA_RPG, 255, 293).times(4).guard(area(255, 293, 30)),
            f(1, GLA_SCORPION, 330, 315).times(4).guard(area(330, 315, 40)),
            f(1, GLA_RPG, 318, 306).times(3),
            f(1, GLA_TECHNICAL, 230, 230).times(3).patrol(&[(230, 230), (300, 180), (230, 290)]),
        ],
        objectives: &[
            Objective {
                text: "Get somebody into the mail room at the depot.",
                goal: Goal::Reach { tag: None, area: area(288, 292, 26) },
            },
            Objective {
                text: "Destroy every building of Discount's base.",
                goal: Goal::DestroyAll { owner: 1, what: What::Buildings },
            },
            Objective { text: "Keep the Dugout standing.", goal: Goal::Protect { tag: 1 } },
        ],
        triggers: &[
            Trigger {
                when: When::At(5 * S),
                then: &[Action::Say("The parcel is ready. No return address, and somebody has drawn a heart on it.")],
            },
            Trigger {
                when: When::Every { from: 180 * S, every: 120 * S, times: 5, while_alive: Some(3) },
                then: &[
                    Action::Say("Discount's boys are coming to complain in person."),
                    Action::Spawn {
                        forces: &[f(1, GLA_REBEL, 246, 246).times(6), f(1, GLA_TECHNICAL, 256, 262).times(2)],
                        route: &[(180, 180), (118, 128)],
                    },
                ],
            },
            Trigger {
                when: When::Every { from: 480 * S, every: 150 * S, times: 8, while_alive: Some(3) },
                then: &[
                    Action::Say("Discount has bought tanks. Second-hand, one careful owner."),
                    Action::Spawn {
                        forces: &[f(1, GLA_SCORPION, 250, 250).times(3), f(1, GLA_RPG, 260, 262).times(3)],
                        route: &[(180, 180), (118, 128)],
                    },
                ],
            },
            Trigger {
                when: When::At(300 * S),
                then: &[
                    Action::Say("Three more Hand-Me-Downs have been handed down. And 3,000 credits in stamps."),
                    Action::Spawn { forces: &[f(0, AOC_HAND_ME_DOWN, 30, 145).times(3)], route: &[] },
                    Action::Credits { player: 0, amount: 3_000 },
                ],
            },
            Trigger {
                when: When::Done(0),
                then: &[
                    Action::Say("BEEP. BEEP. BEEP. Everything he has is off for one minute. Go, go, go!"),
                    Action::Stun { player: 1, ticks: 60 * S },
                ],
            },
            Trigger {
                when: When::After { done: 0, ticks: 60 * S },
                then: &[Action::Say(
                    "They have thrown the pagers down the well. They are using the walkie-talkies now.",
                )],
            },
            Trigger {
                when: When::After { done: 0, ticks: 150 * S },
                then: &[
                    Action::Say("We made the walkie-talkies as well. One more minute."),
                    Action::Stun { player: 1, ticks: 60 * S },
                ],
            },
            Trigger {
                when: When::Destroyed(3),
                then: &[Action::Say("His headquarters is gone. He has left us a bad review.")],
            },
        ],
    },
    // 11. AOC: bombers parked in rows far behind the lines, and vans nobody stops.
    Mission {
        key: "signed-for",
        campaign: Campaign::AntiOrcCoalition,
        name: "Signed For",
        map: "zh:Bitter Winter",
        briefing: "Marshal Shortly promised to win this war in three days. That was five years ago, and his \
                   bombers fly every night. By day they stand in the open on his airfield in the north, \
                   with old tyres on their wings, because he has read that tyres help. We have rented some \
                   vans. The drivers think they are moving garden sheds. The sheds are full of drones, and \
                   a Special Delivery passes for one of his own trucks until the roof comes off. Park \
                   close, open up, and leave him no bomber to fly.",
        sides: &[
            Side { faction: Aoc, credits: 12_000, ai: Some(Easy), general: None, builds: None },
            Side {
                faction: Apa,
                credits: 6_000,
                ai: Some(Easy),
                general: None,
                builds: Some(&[
                    APA_CRANE,
                    APA_SUPPLY,
                    APA_HARVESTER,
                    APA_POWER,
                    APA_BARRACKS,
                    APA_RED_GUARD,
                    APA_TANK_HUNTER,
                    APA_GATLING_TURRET,
                ]),
            },
        ],
        forces: &[
            f(0, AOC_CC, 86, 439).tagged(1),
            f(0, AOC_TRACTOR, 86, 415).times(2),
            f(0, AOC_POWER, 56, 416),
            f(0, AOC_POWER, 56, 430),
            f(0, AOC_POWER, 56, 444),
            f(0, AOC_POWER, 56, 458),
            f(0, AOC_POWER, 72, 470),
            f(0, AOC_SUPPLY, 40, 485),
            f(0, AOC_BARRACKS, 122, 448),
            f(0, AOC_FACTORY, 106, 396),
            f(0, AOC_TECH_LAB, 62, 388),
            f(0, AOC_PITCHFORK, 138, 412),
            f(0, AOC_DELIVERY, 130, 380).times(3),
            f(0, AOC_VOLUNTEER, 120, 370).times(6),
            f(0, AOC_CAN_OPENER, 106, 366).times(3),
            f(0, AOC_HAND_ME_DOWN, 146, 392).times(3),
            f(1, APA_CC, 314, 89).tagged(3),
            f(1, APA_CRANE, 314, 116),
            f(1, APA_SUPPLY, 374, 52),
            f(1, APA_POWER, 380, 88),
            f(1, APA_POWER, 380, 108),
            f(1, APA_BARRACKS, 282, 104),
            f(1, APA_FACTORY, 340, 172),
            f(1, APA_AIRFIELD, 266, 62),
            f(1, APA_PARKED_BOMBER, 300, 36).tagged(2),
            f(1, APA_PARKED_BOMBER, 324, 36).tagged(2),
            f(1, APA_PARKED_BOMBER, 348, 36).tagged(2),
            f(1, APA_PARKED_BOMBER, 352, 76).tagged(2),
            f(1, APA_PARKED_BOMBER, 352, 100).tagged(2),
            f(1, APA_PARKED_BOMBER, 352, 124).tagged(2),
            f(1, APA_GATLING_TURRET, 252, 112),
            f(1, APA_GATLING_TURRET, 290, 140),
            f(1, APA_GATLING_TURRET, 320, 148),
            f(1, APA_RED_GUARD, 300, 160).times(6),
            f(1, APA_TANK_HUNTER, 280, 128).times(3),
            f(1, APA_GATLING, 250, 180).times(2).patrol(&[(250, 180), (300, 200), (260, 240)]),
        ],
        objectives: &[
            Objective { text: "Destroy every bomber on the airfield.", goal: Goal::DestroyEach { tag: 2 } },
            Objective { text: "Keep the Dugout standing.", goal: Goal::Protect { tag: 1 } },
        ],
        triggers: &[
            Trigger {
                when: When::At(5 * S),
                then: &[Action::Say("Three vans on the road. Disguise them as his trucks, and mind the speed limit.")],
            },
            Trigger {
                when: When::Every { from: 200 * S, every: 170 * S, times: 8, while_alive: Some(3) },
                then: &[
                    Action::Say("The Marshal has sent a column. It will be over in three days, he says."),
                    Action::Spawn {
                        forces: &[
                            f(1, APA_RED_GUARD, 250, 270).times(5),
                            f(1, APA_TANK_HUNTER, 262, 262).times(2),
                            f(1, APA_WARLORD, 236, 262),
                        ],
                        route: &[(190, 350), (135, 395)],
                    },
                ],
            },
            Trigger {
                when: When::At(270 * S),
                then: &[
                    Action::Say("Two more vans have cleared customs. Nobody asked. Nobody ever does."),
                    Action::Spawn { forces: &[f(0, AOC_DELIVERY, 25, 400).times(2)], route: &[] },
                ],
            },
            Trigger {
                when: When::Entered { player: 0, area: area(320, 80, 90) },
                then: &[Action::Say("We are on his airfield. The guard has waved. Take the top off.")],
            },
            Trigger {
                when: When::Destroyed(3),
                then: &[Action::Say("There goes the Marshal's office. The tyres did not help there either.")],
            },
            Trigger {
                when: When::Done(0),
                then: &[Action::Say("Delivered, every one. He need not sign: we have it on film.")],
            },
        ],
    },
    // 12. AOC: a strait with a toll on it, and a convoy that comes whether it is clear or not.
    Mission {
        key: "strait-talk",
        campaign: Campaign::AntiOrcCoalition,
        name: "Strait Talk",
        map: "zh:Tournament Island",
        briefing: "A man with more medals than boats has declared the northern strait his own. The Toll \
                   Admiral closes it on Mondays, opens it on Tuesdays, and takes exact change only. Half \
                   the world is waiting for its petrol, so the convoy sails in eight minutes, and once it \
                   has started it will not stop. Five tankers go round the north of the islands, past his \
                   whole coast; three have to get through. Sink his toll boats first, and burn \
                   down his palace: he keeps the spare ones behind it. The bathtubs are at the pier.",
        sides: &[
            Side { faction: Aoc, credits: 14_000, ai: Some(Easy), general: None, builds: None },
            Side {
                faction: Gla,
                credits: 8_000,
                ai: Some(Normal),
                general: None,
                builds: Some(&[
                    GLA_WORKER,
                    GLA_STASH,
                    GLA_BARRACKS,
                    GLA_FACTORY,
                    GLA_REBEL,
                    GLA_RPG,
                    GLA_TECHNICAL,
                    GLA_SCORPION,
                    GLA_ROCKET_SITE,
                ]),
            },
        ],
        forces: &[
            f(0, AOC_CC, 160, 160).tagged(1),
            f(0, AOC_TRACTOR, 160, 184).times(2),
            f(0, AOC_POWER, 128, 146),
            f(0, AOC_POWER, 128, 160),
            f(0, AOC_POWER, 128, 174),
            f(0, AOC_POWER, 114, 146),
            f(0, AOC_POWER, 114, 160),
            f(0, AOC_SUPPLY, 196, 122),
            f(0, AOC_BARRACKS, 192, 172),
            f(0, AOC_FACTORY, 156, 206),
            f(0, AOC_RAMP, 187, 78),
            f(0, AOC_PITCHFORK, 226, 176),
            f(0, AOC_BATHTUB, 190, 52).times(3),
            f(0, AOC_DUCK, 160, 50).times(3),
            f(0, AOC_VOLUNTEER, 210, 190).times(6),
            f(0, AOC_CAN_OPENER, 214, 160).times(3),
            f(0, AOC_HAND_ME_DOWN, 196, 200).times(3),
            f(1, GLA_CC, 414, 166).tagged(3),
            f(1, GLA_WORKER, 414, 190),
            f(1, GLA_STASH, 376, 126),
            f(1, GLA_BARRACKS, 450, 140),
            f(1, GLA_FACTORY, 452, 186),
            f(1, GLA_TUNNEL, 326, 172),
            f(1, GLA_ROCKET_SITE, 400, 84),
            f(1, GLA_ROCKET_SITE, 446, 84),
            f(1, GLA_ROCKET_SITE, 345, 196),
            f(1, GLA_ROCKET_SITE, 500, 136),
            f(1, GLA_REBEL, 370, 170).times(6),
            f(1, GLA_RPG, 380, 190).times(3),
            f(1, GLA_TOLL_BOAT, 300, 50).tagged(2).patrol(&[(300, 50), (285, 110)]),
            f(1, GLA_TOLL_BOAT, 370, 40).tagged(2).patrol(&[(370, 40), (470, 40)]),
            f(1, GLA_TOLL_BOAT, 540, 60).tagged(2).patrol(&[(540, 60), (480, 35)]),
            f(1, GLA_TOLL_BOAT, 420, 25).tagged(2).patrol(&[(420, 25), (330, 25)]),
            f(1, GLA_TOLL_BOAT, 550, 180).tagged(2).patrol(&[(550, 180), (550, 90)]),
        ],
        objectives: &[
            Objective { text: "Sink every toll boat.", goal: Goal::DestroyEach { tag: 2 } },
            Objective {
                text: "Bring three tankers through the strait.",
                goal: Goal::Deliver { tag: 4, area: area(553, 262, 45), need: 3 },
            },
            Objective { text: "Keep the Dugout standing.", goal: Goal::Protect { tag: 1 } },
        ],
        triggers: &[
            Trigger {
                when: When::At(5 * S),
                then: &[Action::Say("Eight minutes until the convoy. The Admiral has asked us for four euros fifty.")],
            },
            Trigger {
                when: When::Every { from: 200 * S, every: 130 * S, times: 8, while_alive: Some(3) },
                then: &[
                    Action::Say("The Admiral's marines are coming over the bridge. The boats were full."),
                    Action::Spawn {
                        forces: &[
                            f(1, GLA_REBEL, 350, 150).times(6),
                            f(1, GLA_RPG, 340, 160).times(3),
                            f(1, GLA_SCORPION, 356, 168).times(2),
                        ],
                        route: &[(270, 184), (206, 186)],
                    },
                ],
            },
            Trigger {
                when: When::At(300 * S),
                then: &[
                    Action::Say("The hotel on the south beach has closed for the season. Two bathtubs, three ducks."),
                    Action::Spawn {
                        forces: &[f(0, AOC_BATHTUB, 100, 40).times(2), f(0, AOC_DUCK, 130, 40).times(3)],
                        route: &[],
                    },
                ],
            },
            Trigger { when: When::Done(0), then: &[Action::Say("That was his navy. He is down to his hat.")] },
            Trigger {
                when: When::At(480 * S),
                then: &[
                    Action::Say("The convoy has sailed! Five tankers, coming round the north. They will not stop."),
                    Action::Spawn {
                        forces: &[f(0, AOC_TANKER, 30, 250).times(5).tagged(4).convoy(&[
                            (32, 130),
                            (110, 32),
                            (270, 32),
                            (420, 30),
                            (552, 90),
                            (553, 262),
                        ])],
                        route: &[],
                    },
                ],
            },
            // The palace's own boats: whoever has taken it by then is spared them.
            Trigger {
                when: When::Every { from: 500 * S, every: 50 * S, times: 2, while_alive: Some(3) },
                then: &[
                    Action::Say("More toll boats, from the Admiral's private jetty! They are after the tankers."),
                    Action::Spawn {
                        forces: &[f(1, GLA_TOLL_BOAT, 550, 120).times(2)],
                        route: &[(500, 35), (420, 30), (552, 90), (553, 240)],
                    },
                ],
            },
            Trigger { when: When::Destroyed(3), then: &[Action::Say("His palace is down. It had a gift shop.")] },
            Trigger {
                when: When::Done(1),
                then: &[Action::Say("They are through! The petrol flows, and nobody has paid a cent.")],
            },
        ],
    },
    // 13. AOC: a gang that steals a town's food, the tunnels it hides in, and the way home for the bread.
    Mission {
        key: "aid-and-abet",
        campaign: Campaign::AntiOrcCoalition,
        name: "Aid and Abet",
        map: "zh:Cairo Commandos",
        briefing: "Flour, medicine and baby milk for a hungry town: we posted it, it arrived, and the town \
                   never saw a crumb. Abu Discount had it off the lorries at gunpoint. He sells it back to \
                   the people it was sent to at ten times the price, shoots at those who ask, and digs his \
                   tunnels under their bakery so that they get the blame. We are done being polite. Close \
                   every tunnel, burn down his market, load up what he stole, and drive it to the town in \
                   the north-west. At least three lorries, and no stopping for him.",
        sides: &[
            Side { faction: Aoc, credits: 12_000, ai: Some(Easy), general: None, builds: None },
            Side {
                faction: Gla,
                credits: 7_000,
                ai: Some(Easy),
                general: None,
                builds: Some(&[
                    GLA_WORKER,
                    GLA_STASH,
                    GLA_BARRACKS,
                    GLA_FACTORY,
                    GLA_REBEL,
                    GLA_RPG,
                    GLA_TECHNICAL,
                    GLA_SCORPION,
                    GLA_ROCKET_SITE,
                ]),
            },
        ],
        forces: &[
            f(0, AOC_CC, 81, 259).tagged(1),
            f(0, AOC_TRACTOR, 81, 284).times(2),
            f(0, AOC_POWER, 46, 236),
            f(0, AOC_POWER, 46, 250),
            f(0, AOC_POWER, 46, 264),
            f(0, AOC_POWER, 46, 278),
            f(0, AOC_POWER, 32, 250),
            f(0, AOC_POWER, 32, 264),
            f(0, AOC_POWER, 32, 236),
            f(0, AOC_SUPPLY, 48, 316),
            f(0, AOC_BARRACKS, 116, 236),
            f(0, AOC_FACTORY, 118, 292),
            f(0, AOC_PITCHFORK, 142, 262),
            f(0, AOC_BEEKEEPER, 130, 250),
            f(0, AOC_VOLUNTEER, 146, 240).times(6),
            f(0, AOC_CAN_OPENER, 136, 226).times(3),
            f(0, AOC_HAND_ME_DOWN, 150, 280).times(3),
            f(0, AOC_DOORSTOP, 126, 210),
            f(1, GLA_CC, 452, 89).tagged(4),
            f(1, GLA_WORKER, 452, 114),
            f(1, GLA_BLACK_MARKET, 404, 64).tagged(3),
            f(1, GLA_STASH, 414, 26),
            f(1, GLA_BARRACKS, 494, 72),
            f(1, GLA_FACTORY, 500, 120),
            f(1, GLA_TUNNEL, 300, 70).tagged(2),
            f(1, GLA_TUNNEL, 366, 104).tagged(2),
            f(1, GLA_TUNNEL, 436, 140).tagged(2),
            f(1, GLA_TUNNEL, 282, 300).tagged(2),
            f(1, GLA_ROCKET_SITE, 376, 46),
            f(1, GLA_ROCKET_SITE, 418, 110),
            f(1, GLA_ROCKET_SITE, 470, 136),
            f(1, GLA_ROCKET_SITE, 456, 150),
            f(1, GLA_ROCKET_SITE, 305, 298),
            f(1, GLA_REBEL, 300, 312).times(4).guard(area(300, 312, 30)),
            f(1, GLA_RPG, 428, 129).times(2).guard(area(428, 129, 25)),
            f(1, GLA_RPG, 398, 78).times(4).guard(area(398, 78, 25)),
            f(1, GLA_ROCKET_SITE, 380, 84),
            f(1, GLA_ROCKET_SITE, 318, 60),
            f(1, GLA_ROCKET_SITE, 318, 88),
            f(1, GLA_REBEL, 385, 65).times(6),
            f(1, GLA_REBEL, 300, 81).times(6).guard(area(300, 81, 30)),
            f(1, GLA_SCORPION, 395, 80).times(4).guard(area(395, 80, 35)),
            f(1, GLA_RPG, 396, 96).times(3),
            f(1, GLA_SCORPION, 340, 88).times(2).guard(area(340, 84, 30)),
            f(1, GLA_TECHNICAL, 270, 100).times(3).patrol(&[(270, 100), (200, 110), (230, 50)]),
        ],
        objectives: &[
            Objective { text: "Burn down Discount's black market.", goal: Goal::Destroy { tag: 3 } },
            Objective { text: "Close every tunnel.", goal: Goal::DestroyEach { tag: 2 } },
            Objective {
                text: "Bring three lorries of aid to the town.",
                goal: Goal::Deliver { tag: 5, area: area(96, 78, 30), need: 3 },
            },
            Objective { text: "Keep the Dugout standing.", goal: Goal::Protect { tag: 1 } },
        ],
        triggers: &[
            Trigger {
                when: When::At(5 * S),
                then: &[Action::Say("He is selling our flour over the radio. There is a jingle.")],
            },
            Trigger {
                when: When::Every { from: 170 * S, every: 130 * S, times: 6, while_alive: Some(4) },
                then: &[
                    Action::Say("Discount's thugs are out robbing again, and now it is our turn."),
                    Action::Spawn {
                        forces: &[
                            f(1, GLA_REBEL, 300, 124).times(6),
                            f(1, GLA_RPG, 300, 104).times(2),
                            f(1, GLA_TECHNICAL, 280, 104).times(2),
                        ],
                        route: &[(190, 182), (150, 236)],
                    },
                ],
            },
            Trigger {
                when: When::Every { from: 500 * S, every: 180 * S, times: 5, while_alive: Some(4) },
                then: &[
                    Action::Say("He has bought tanks with the baby milk money. He will regret the receipt."),
                    Action::Spawn {
                        forces: &[f(1, GLA_SCORPION, 290, 110).times(3), f(1, GLA_RPG, 300, 104).times(3)],
                        route: &[(190, 182), (150, 236)],
                    },
                ],
            },
            Trigger {
                when: When::At(300 * S),
                then: &[
                    Action::Say("The town has passed round a hat for us. We gave the money back and kept three tanks."),
                    Action::Spawn { forces: &[f(0, AOC_HAND_ME_DOWN, 100, 110).times(3)], route: &[] },
                ],
            },
            Trigger {
                when: When::Done(0),
                then: &[
                    Action::Say(
                        "The market is burning, and the aid is on the lorries. Eight of them, heading for the town!",
                    ),
                    Action::Spawn {
                        forces: &[f(0, AOC_AID_TRUCK, 363, 66).times(8).tagged(5).convoy(&[
                            (290, 94),
                            (200, 104),
                            (130, 104),
                            (96, 80),
                        ])],
                        route: &[],
                    },
                ],
            },
            Trigger {
                when: When::After { done: 0, ticks: 12 * S },
                then: &[
                    Action::Say("He wants our flour back! His boys are waiting on the road. Stay with the lorries!"),
                    Action::Spawn {
                        forces: &[
                            f(1, GLA_TECHNICAL, 200, 66).times(2),
                            f(1, GLA_REBEL, 215, 75).times(3),
                            f(1, GLA_RPG, 200, 75),
                        ],
                        route: &[(200, 104), (290, 94)],
                    },
                ],
            },
            Trigger {
                when: When::Done(1),
                then: &[Action::Say("That was his last tunnel. He is on the surface like everybody else.")],
            },
            Trigger {
                when: When::Destroyed(4),
                then: &[Action::Say("His villa is down. There are forty tons of shrimp in the cellar.")],
            },
            Trigger {
                when: When::Done(2),
                then: &[Action::Say("The bread is home. The baker is crying. So is the General. So is the goat.")],
            },
        ],
    },
    MIND_THE_GAP,
    MEALS_ON_WHEELS,
    SNOW_BUSINESS,
    OILS_WELL,
    FRESH_AIR,
    FINDERS_KEEPERS,
    NIGHT_SHIFT,
    BUST,
    LEAVING_WITHOUT_PAYING,
    HANDS_OFF,
];
