//! Zero Hour's five missions for the USA, the EU here, rebuilt on their own maps. Who stands where,
//! what sets off what and how often is read off those maps (`vendor/ea/CnC_Modding_Support`, with
//! EA's leave for mods); every word is ours, and so are the people: the general the original hunts
//! is our Dr. Halitosis.

use super::*;

/// The first seat's enemies in town, and the garrison of the launch site, which waits for its cue.
const TOWN: u8 = 1;
const SITE: u8 = 2;

/// Where the raiders come over the hill above the depot.
const HILL: &[(i64, i64)] = &[(79, 123), (122, 122), (159, 122), (168, 146), (165, 170)];

/// A town and its railway depot, a train to load there, and a launch site only the train gets into.
/// Left out: the snipers in the two towers on the far bank, the cars its bombers drive (they come on
/// foot) and what the original takes off the build lists.
pub(super) const MIND_THE_GAP: Mission = Mission {
    key: "mind-the-gap",
    campaign: Campaign::ZeroHour(Eu),
    name: "Mind the Gap",
    map: "zh:MD_USA01",
    briefing: "The GLA has moved into an old cosmodrome in the steppe and pointed its rockets at Europe. The \
               warheads are the work of one Dr. Halitosis, and whatever is in them, people have stopped \
               breathing in. Cliffs all round, one way in: the railway. The next rocket goes in by goods \
               train, and so do we. Take the depot in the town to the north-west, load sixteen of your best \
               into the two wagons, and wreck the place from the inside. There are tanks without a crew in \
               the sheds on the way: any soldier can drive one.",
    sides: &[
        Side { faction: Eu, credits: 10_000, ai: Some(Easy), general: None, builds: None },
        Side { faction: Gla, credits: 0, ai: None, general: None, builds: None },
        Side { faction: Gla, credits: 0, ai: Some(Easy), general: None, builds: None },
    ],
    forces: &[
        f(0, EU_CC, 355, 438),
        f(0, EU_BARRACKS, 372, 464),
        f(0, EU_POWER, 360, 479),
        f(0, EU_POWER, 366, 492),
        f(0, EU_FACTORY, 384, 413),
        f(0, EU_DROP_ZONE, 380, 498),
        f(0, EU_ROCKETS, 343, 415).times(2),
        f(0, EU_ROCKETS, 353, 419).times(2),
        f(0, EU_RANGER, 339, 419).times(3),
        f(0, EU_RANGER, 349, 415).times(3),
        f(0, EU_AEGIS, 366, 395).times(2),
        f(0, EU_LASER, 354, 403).times(2),
        f(0, EU_FOX, 338, 408),
        f(0, EU_FOX, 330, 416),
        f(0, EU_SENTRY, 330, 401),
        f(0, EU_SENTRY, 351, 389),
        f(0, EU_SENTRY, 344, 400),
        // Left standing where their crews fell.
        f(NOBODY, APA_WARLORD, 320, 245),
        f(NOBODY, APA_WARLORD, 378, 251),
        f(NOBODY, APA_WARLORD, 355, 228),
        f(NOBODY, APA_DRAGON, 340, 215),
        f(NOBODY, APA_HEAVY_TANK, 346, 238),
        // The road to the town.
        f(TOWN, GLA_CYCLE, 293, 306).times(4).along(&[(318, 347), (323, 362), (338, 392)]),
        f(TOWN, GLA_ROCKET_SITE, 282, 272),
        f(TOWN, GLA_ROCKET_SITE, 244, 267),
        f(TOWN, GLA_ROCKET_SITE, 230, 194),
        f(TOWN, GLA_RPG, 317, 332).guard(area(317, 332, 20)),
        f(TOWN, GLA_REBEL, 207, 203).times(3).guard(area(207, 203, 25)),
        f(TOWN, GLA_REBEL, 206, 224).times(3).guard(area(206, 224, 25)),
        f(TOWN, GLA_RPG, 200, 230).guard(area(206, 224, 25)),
        // The depot.
        f(TOWN, GLA_TECH_LAB, 144, 199).tagged(1),
        f(TOWN, GLA_BLACK_MARKET, 155, 165),
        f(TOWN, GLA_TUNNEL, 182, 188),
        f(TOWN, GLA_GUN_TRUCK, 151, 216).guard(area(151, 212, 25)),
        f(TOWN, GLA_TECHNICAL, 161, 184).times(2).guard(area(161, 184, 30)),
        f(TOWN, GLA_SCORPION, 110, 203).tagged(2).guard(area(110, 203, 25)),
        f(TOWN, GLA_SCORPION, 98, 196).tagged(2).guard(area(110, 203, 25)),
        f(TOWN, GLA_REBEL, 154, 184).times(3).guard(area(154, 186, 25)),
        f(TOWN, GLA_RPG, 160, 191).guard(area(154, 186, 25)),
        f(TOWN, GLA_ROCKET_BUGGY, 78, 91).times(2).tagged(3).guard(area(78, 91, 15)),
        // The launch site.
        f(SITE, GLA_CC, 140, 394),
        f(SITE, GLA_BARRACKS, 82, 376),
        f(SITE, GLA_ROCKET_SITE, 58, 384),
        f(SITE, GLA_ROCKET_SITE, 86, 354),
        f(SITE, GLA_ROCKET_SITE, 148, 366),
        f(SITE, GLA_ROCKET_SITE, 176, 395),
        f(SITE, GLA_TUNNEL, 167, 413),
        f(SITE, GLA_TUNNEL, 73, 394),
        f(SITE, GLA_TECHNICAL, 130, 414).times(2).guard(area(130, 414, 30)),
        f(SITE, GLA_TECHNICAL, 62, 365).times(2).guard(area(62, 365, 30)),
        f(SITE, GLA_TECHNICAL, 174, 433).times(2).guard(area(170, 422, 30)),
        f(SITE, GLA_TECHNICAL, 88, 436).times(3).guard(area(95, 440, 30)),
        f(SITE, GLA_GUN_TRUCK, 100, 450).times(2).guard(area(95, 440, 30)),
        f(SITE, GLA_SCORPION, 104, 436).times(4).guard(area(95, 440, 35)),
        f(SITE, GLA_REBEL, 112, 354).times(4).guard(area(112, 354, 25)),
        f(SITE, GLA_RPG, 132, 358).times(2).guard(area(134, 360, 25)),
        f(SITE, GLA_REBEL, 95, 425).times(5).guard(area(95, 425, 30)),
    ],
    objectives: &[
        Objective { text: "Clear the railway depot.", goal: Goal::Clear { owner: TOWN, area: area(130, 185, 58) } },
        Objective { text: "Fill both wagons.", goal: Goal::Board { tag: 9 } },
        Objective {
            text: "Destroy every building at the launch site.",
            goal: Goal::DestroyAll { owner: SITE, what: What::Buildings },
        },
    ],
    triggers: &[
        Trigger {
            when: When::At(5 * S),
            then: &[Action::Say("The depot is up north. Follow the road, and the smell.")],
        },
        Trigger {
            when: When::Entered { player: 0, area: area(340, 240, 45) },
            then: &[Action::Say("Five tanks, no owner, keys in. Put a soldier in each before it rains.")],
        },
        Trigger {
            when: When::Entered { player: 0, area: area(210, 215, 35) },
            then: &[
                Action::Say("Those two are running at us. They have not brought a leaflet."),
                Action::Spawn {
                    forces: &[f(TOWN, GLA_TERRORIST, 190, 244), f(TOWN, GLA_TERRORIST, 225, 206)],
                    route: &[(210, 215)],
                },
            ],
        },
        // Whoever reaches the depot wakes its reserves, and gets some of their own.
        Trigger {
            when: When::Entered { player: 0, area: area(150, 190, 45) },
            then: &[
                Action::Say("Paratroops over the depot. One of them has landed on the timetable."),
                Action::Order { tag: 2, script: Script::Route(&[(154, 186)]) },
                Action::Order { tag: 3, script: Script::Route(HILL) },
                Action::Spawn {
                    forces: &[f(0, EU_RANGER, 184, 220).times(4), f(0, EU_ROCKETS, 178, 225).times(5)],
                    route: &[],
                },
            ],
        },
        Trigger {
            when: When::Done(0),
            then: &[
                Action::Say("The depot is ours. The 9:15 to the launch site is on its way in."),
                Action::Train { train: 0, station: 1 },
            ],
        },
        Trigger {
            when: When::Stopped { train: 0, station: 1 },
            then: &[
                Action::Say("Two wagons, eight places each, men or tanks. It leaves when it is full."),
                Action::Ramps { train: 0, cars: &[2, 4], def: EU_WAGON, tag: 9 },
            ],
        },
        // As often as in the original: every twenty seconds until the train is off.
        Trigger {
            when: When::Between { done: 0, until: 1, every: 20 * S, times: 60 },
            then: &[Action::Spawn { forces: &[f(TOWN, GLA_TECHNICAL, 78, 91).times(2)], route: HILL }],
        },
        Trigger {
            when: When::Done(1),
            then: &[
                Action::Say("All aboard. Mind the gap, and nobody sneeze in the tunnel."),
                Action::Train { train: 0, station: 2 },
            ],
        },
        Trigger {
            when: When::Stopped { train: 0, station: 2 },
            then: &[
                Action::Say("This is where we get off. Somebody hold the radio mast in the middle and call the jets."),
                Action::Unload { train: 0, cars: &[2, 4], tag: 9 },
            ],
        },
        Trigger {
            when: When::Held(area(110, 387, 8)),
            then: &[
                Action::Say("The jets can hear us. Heads down, all four rocket sites are getting a visit."),
                Action::Strike { power: "Missile Strike", at: (58, 384) },
                Action::Strike { power: "Missile Strike", at: (86, 354) },
                Action::Strike { power: "Missile Strike", at: (148, 366) },
                Action::Strike { power: "Missile Strike", at: (176, 395) },
            ],
        },
        Trigger {
            when: When::Between { done: 1, until: 2, every: 75 * S, times: 20 },
            then: &[
                Action::Say("Five more by parachute. The train was full."),
                Action::Spawn { forces: &[f(0, EU_RANGER, 98, 330).times(5)], route: &[] },
            ],
        },
        Trigger {
            when: When::Done(2),
            then: &[Action::Say("Launch cancelled. The doctor got out by the back door, but he left his notes.")],
        },
    ],
};
