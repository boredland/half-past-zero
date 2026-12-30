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

/// Where the lorries drive: off the quay, over the bridge and through the town to the food store.
const ROUND: &[(i64, i64)] =
    &[(89, 390), (87, 357), (122, 336), (188, 283), (223, 269), (273, 251), (338, 223), (356, 212)];
/// The ways the raiders take from their base down to the docks.
const MIDDLE: &[(i64, i64)] = &[(412, 132), (314, 119), (291, 161), (242, 183), (193, 213), (122, 336)];
const COAST: &[(i64, i64)] = &[(536, 271), (495, 300), (455, 307), (399, 275), (223, 269), (122, 336)];

/// What the original leaves the GLA there: no palace, market, launcher, hijackers, nor its worst lorries.
const SITE_BUILDS: &[g2_sim::DefId] = &[
    GLA_CC,
    GLA_STASH,
    GLA_BARRACKS,
    GLA_FACTORY,
    GLA_TUNNEL,
    GLA_ROCKET_SITE,
    GLA_DEMO_TRAP,
    GLA_WORKER,
    GLA_REBEL,
    GLA_RPG,
    GLA_TERRORIST,
    GLA_MOB,
    GLA_TECHNICAL,
    GLA_SCORPION,
    GLA_SHRAPNEL_TANK,
    GLA_ROCKET_BUGGY,
    GLA_GUN_TRUCK,
    GLA_CYCLE,
    GLA_RADAR_VAN,
    GLA_BATTLE_BUS,
    GLA_ARTILLERY,
];

/// A harbour to hold with whoever comes ashore, five battleships off the coast, ten lorries to see
/// through a mined town, and only then a bulldozer and a base of one's own.
/// Left out: the aircraft carrier, the hovercraft the lorries come on, and what the original takes off
/// the player's own build lists.
pub(super) const MEALS_ON_WHEELS: Mission = Mission {
    key: "meals-on-wheels",
    campaign: Campaign::ZeroHour(Eu),
    name: "Meals on Wheels",
    map: "zh:MD_USA02",
    briefing: "A hungry port town, ten lorries of food, and the GLA between the two. There is no base yet: you \
               hold the docks with what comes ashore while the kettle boils. What you do have is five \
               battleships in the bay. Pick one, pick a spot anywhere on the map, and it will be hit within \
               25 seconds of the last. Clear the food store in the middle of town, see at least five of the \
               lorries there, and the bulldozer may land. Then put their base out of business. Let the \
               drones go first: the streets are full of bombs.",
    sides: &[
        Side { faction: Eu, credits: 10_000, ai: Some(Easy), general: None, builds: None },
        Side { faction: Gla, credits: 0, ai: None, general: None, builds: None },
        Side { faction: Gla, credits: 5_000, ai: None, general: None, builds: Some(SITE_BUILDS) },
    ],
    forces: &[
        f(0, EU_COMMANDO, 111, 362),
        f(0, EU_RANGER, 114, 361).times(4),
        f(0, EU_SENTRY, 118, 370),
        f(0, EU_SENTRY, 113, 370),
        f(0, EU_SENTRY, 109, 370),
        f(0, EU_SENTRY, 104, 369),
        f(0, EU_SENTRY, 115, 366),
        f(0, EU_SENTRY, 111, 366),
        f(0, EU_SENTRY, 107, 366),
        f(0, EU_BATTLESHIP, 138, 536),
        f(0, EU_BATTLESHIP, 240, 551),
        f(0, EU_BATTLESHIP, 295, 528),
        f(0, EU_BATTLESHIP, 465, 520),
        f(0, EU_BATTLESHIP, 516, 437),
        // Who has the food store.
        f(TOWN, GLA_REBEL, 346, 230).times(6).guard(area(350, 226, 20)),
        f(TOWN, GLA_TECHNICAL, 352, 230).times(3).guard(area(350, 226, 20)),
        f(TOWN, GLA_SHRAPNEL_TANK, 342, 216).guard(area(350, 226, 20)),
        // The bunkers' crews along the roads.
        f(TOWN, GLA_REBEL, 110, 221).times(2).guard(area(110, 221, 12)),
        f(TOWN, GLA_RPG, 108, 224).guard(area(110, 221, 12)),
        f(TOWN, GLA_REBEL, 222, 328).times(2).guard(area(222, 328, 12)),
        f(TOWN, GLA_RPG, 220, 331).guard(area(222, 328, 12)),
        f(TOWN, GLA_REBEL, 172, 258).times(2).guard(area(172, 258, 12)),
        f(TOWN, GLA_RPG, 170, 261).guard(area(172, 258, 12)),
        f(TOWN, GLA_REBEL, 40, 244).times(2).guard(area(40, 244, 12)),
        f(TOWN, GLA_RPG, 38, 247).guard(area(40, 244, 12)),
        f(TOWN, GLA_REBEL, 164, 230).times(2).guard(area(164, 230, 12)),
        f(TOWN, GLA_RPG, 162, 233).guard(area(164, 230, 12)),
        f(TOWN, GLA_REBEL, 299, 151).times(2).guard(area(298, 151, 12)),
        f(TOWN, GLA_RPG, 296, 154).guard(area(298, 151, 12)),
        f(TOWN, GLA_REBEL, 438, 268).times(2).guard(area(438, 268, 12)),
        f(TOWN, GLA_RPG, 436, 271).guard(area(438, 268, 12)),
        f(TOWN, GLA_REBEL, 276, 62).times(2).guard(area(277, 62, 12)),
        f(TOWN, GLA_RPG, 275, 65).guard(area(277, 62, 12)),
        f(TOWN, GLA_REBEL, 177, 105).times(2).guard(area(177, 105, 12)),
        f(TOWN, GLA_RPG, 175, 108).guard(area(177, 105, 12)),
        f(TOWN, GLA_REBEL, 118, 81).times(2).guard(area(118, 81, 12)),
        f(TOWN, GLA_RPG, 116, 84).guard(area(118, 81, 12)),
        f(TOWN, GLA_REBEL, 50, 119).times(2).guard(area(50, 118, 12)),
        f(TOWN, GLA_RPG, 48, 120).guard(area(50, 118, 12)),
        // Launchers and tunnels.
        f(TOWN, GLA_ROCKET_SITE, 277, 42),
        f(SITE, GLA_ROCKET_SITE, 444, 34),
        f(SITE, GLA_ROCKET_SITE, 457, 114),
        f(TOWN, GLA_ROCKET_SITE, 305, 138),
        f(TOWN, GLA_ROCKET_SITE, 280, 164),
        f(TOWN, GLA_ROCKET_SITE, 430, 239),
        f(TOWN, GLA_ROCKET_SITE, 534, 294),
        f(TOWN, GLA_ROCKET_SITE, 479, 306),
        f(TOWN, GLA_ROCKET_SITE, 444, 288),
        f(TOWN, GLA_ROCKET_SITE, 283, 106),
        f(SITE, GLA_ROCKET_SITE, 503, 124),
        f(SITE, GLA_ROCKET_SITE, 513, 182),
        f(TOWN, GLA_ROCKET_SITE, 470, 229),
        f(TOWN, GLA_ROCKET_SITE, 412, 65),
        f(SITE, GLA_TUNNEL, 460, 54),
        f(TOWN, GLA_TUNNEL, 485, 261),
        f(TOWN, GLA_TUNNEL, 396, 33),
        f(TOWN, GLA_TUNNEL, 57, 180),
        f(SITE, GLA_TUNNEL, 536, 50),
        f(SITE, GLA_TUNNEL, 500, 58),
        f(SITE, GLA_TUNNEL, 446, 125),
        f(TOWN, GLA_TUNNEL, 93, 174),
        f(TOWN, GLA_TUNNEL, 536, 219),
        f(SITE, GLA_TUNNEL, 451, 152),
        f(TOWN, GLA_TUNNEL, 388, 86),
        f(TOWN, GLA_TUNNEL, 285, 125),
        // Bombs under the roads.
        f(TOWN, GLA_DEMO_TRAP, 143, 191),
        f(TOWN, GLA_DEMO_TRAP, 167, 223),
        f(TOWN, GLA_DEMO_TRAP, 461, 175),
        f(TOWN, GLA_DEMO_TRAP, 489, 207),
        f(TOWN, GLA_DEMO_TRAP, 481, 151),
        f(TOWN, GLA_DEMO_TRAP, 505, 161),
        f(TOWN, GLA_DEMO_TRAP, 415, 153),
        f(TOWN, GLA_DEMO_TRAP, 321, 195),
        f(TOWN, GLA_DEMO_TRAP, 276, 153),
        f(TOWN, GLA_DEMO_TRAP, 261, 137),
        f(TOWN, GLA_DEMO_TRAP, 377, 164),
        f(TOWN, GLA_DEMO_TRAP, 396, 158),
        f(TOWN, GLA_DEMO_TRAP, 402, 116),
        f(TOWN, GLA_DEMO_TRAP, 413, 244),
        f(TOWN, GLA_DEMO_TRAP, 507, 244),
        f(TOWN, GLA_DEMO_TRAP, 423, 272),
        f(TOWN, GLA_DEMO_TRAP, 422, 263),
        f(TOWN, GLA_DEMO_TRAP, 236, 168),
        f(TOWN, GLA_DEMO_TRAP, 159, 209),
        f(TOWN, GLA_DEMO_TRAP, 151, 199),
        f(TOWN, GLA_DEMO_TRAP, 276, 53),
        f(TOWN, GLA_DEMO_TRAP, 244, 153),
        f(TOWN, GLA_DEMO_TRAP, 330, 99),
        f(TOWN, GLA_DEMO_TRAP, 235, 120),
        f(TOWN, GLA_DEMO_TRAP, 311, 350),
        f(TOWN, GLA_DEMO_TRAP, 349, 339),
        f(TOWN, GLA_DEMO_TRAP, 76, 256),
        // The base above the town, and its training camp to the north-west.
        f(SITE, GLA_CC, 557, 97),
        f(SITE, GLA_TECH_LAB, 433, 70),
        f(SITE, GLA_STASH, 523, 106),
        f(SITE, GLA_FACTORY, 490, 83).tagged(6),
        f(SITE, GLA_FACTORY, 561, 183),
        f(SITE, GLA_BARRACKS, 549, 127),
        f(SITE, GLA_BLACK_MARKET, 445, 52),
        f(SITE, GLA_BARRACKS, 71, 71).tagged(7),
        f(SITE, GLA_WORKER, 531, 96).times(2),
    ],
    objectives: &[
        Objective {
            text: "Clear the food store in town.",
            goal: Goal::Clear { owner: TOWN, area: area(350, 226, 26) },
        },
        Objective {
            text: "See at least five lorries to the food store.",
            goal: Goal::Deliver { tag: 4, area: area(356, 212, 16), need: 5 },
        },
        Objective {
            text: "Destroy every building of the GLA's base.",
            goal: Goal::DestroyAll { owner: SITE, what: What::Buildings },
        },
    ],
    triggers: &[
        Trigger { when: When::At(1), then: &[Action::Upgrade { player: 0, name: "Capture Building" }] },
        Trigger {
            when: When::At(3 * S),
            then: &[
                Action::Say("The docks are ours. Now keep them. The fleet is listening: pick a ship, pick a spot."),
                Action::Spawn {
                    forces: &[
                        f(0, EU_RANGER, 100, 356).times(4),
                        f(0, EU_ROCKETS, 104, 352).times(2),
                        f(0, EU_SNIPER, 108, 352).times(2),
                    ],
                    route: &[],
                },
            ],
        },
        Trigger {
            when: When::At(35 * S),
            then: &[
                Action::Say("Sixteen more by helicopter. They would like it known they did not get lunch."),
                Action::Spawn {
                    forces: &[f(0, EU_RANGER, 99, 364).times(8), f(0, EU_RANGER, 122, 365).times(8)],
                    route: &[],
                },
            ],
        },
        Trigger {
            when: When::At(133 * S),
            then: &[Action::Spawn {
                forces: &[f(0, EU_RANGER, 100, 356).times(5), f(0, EU_ROCKETS, 104, 352).times(3)],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(200 * S),
            then: &[
                Action::Say("Wheels at last: four cars and an ambulance's worth of plasters."),
                Action::Spawn {
                    forces: &[
                        f(0, EU_RANGER, 100, 356).times(4),
                        f(0, EU_ROCKETS, 104, 352).times(3),
                        f(0, EU_SNIPER, 108, 352),
                        f(0, EU_FOX, 97, 368).times(3),
                    ],
                    route: &[],
                },
            ],
        },
        Trigger {
            when: When::At(267 * S),
            then: &[Action::Spawn {
                forces: &[
                    f(0, EU_RANGER, 100, 356).times(3),
                    f(0, EU_ROCKETS, 104, 352).times(3),
                    f(0, EU_SNIPER, 108, 352).times(2),
                ],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(333 * S),
            then: &[
                Action::Say("Six new drones and two helicopters. The drones smell bombs; the helicopters just smell."),
                Action::Spawn {
                    forces: &[f(0, EU_SENTRY, 99, 363).times(6), f(0, EU_LONGBOW, 112, 352).times(2)],
                    route: &[],
                },
            ],
        },
        // Their motorcycles, and then what the base sends, by the clock.
        Trigger {
            when: When::At(100 * S),
            then: &[Action::Spawn { forces: &[f(SITE, GLA_CYCLE, 465, 37).times(3)], route: MIDDLE }],
        },
        Trigger {
            when: When::At(167 * S),
            then: &[Action::Spawn { forces: &[f(SITE, GLA_CYCLE, 427, 28).times(3)], route: MIDDLE }],
        },
        Trigger {
            when: When::At(233 * S),
            then: &[Action::Spawn { forces: &[f(SITE, GLA_CYCLE, 518, 49).times(3)], route: COAST }],
        },
        Trigger {
            when: When::Every { from: 67 * S, every: 240 * S, times: 12, while_alive: Some(6) },
            then: &[Action::Spawn { forces: &[f(SITE, GLA_TECHNICAL, 480, 101).times(2)], route: MIDDLE }],
        },
        Trigger {
            when: When::Every { from: 133 * S, every: 240 * S, times: 12, while_alive: Some(6) },
            then: &[Action::Spawn { forces: &[f(SITE, GLA_SCORPION, 480, 101).times(2)], route: MIDDLE }],
        },
        Trigger {
            when: When::Every { from: 200 * S, every: 240 * S, times: 12, while_alive: Some(6) },
            then: &[Action::Spawn { forces: &[f(SITE, GLA_ROCKET_BUGGY, 479, 100).times(2)], route: COAST }],
        },
        Trigger {
            when: When::Every { from: 267 * S, every: 240 * S, times: 12, while_alive: Some(7) },
            then: &[Action::Spawn {
                forces: &[f(SITE, GLA_REBEL, 69, 89).times(5)],
                route: &[(51, 157), (56, 197), (94, 233), (122, 336)],
            }],
        },
        Trigger {
            when: When::Done(0),
            then: &[Action::Say(
                "The food store is clear. Ten lorries set off in three minutes: sweep the road from the docks to the town.",
            )],
        },
        Trigger {
            when: When::After { done: 0, ticks: 180 * S },
            then: &[
                Action::Say("The lorries are rolling, and they do not stop for red lights."),
                Action::Spawn { forces: &[f(0, EU_AID_LORRY, 100, 400).times(10).tagged(4).convoy(ROUND)], route: &[] },
            ],
        },
        Trigger {
            when: When::Done(1),
            then: &[
                Action::Say("Lunch is served. The bulldozers have landed at the docks: build something, General."),
                Action::Spawn {
                    forces: &[f(0, EU_DOZER, 112, 362).times(2), f(0, EU_LONGBOW, 112, 352).times(2)],
                    route: &[],
                },
            ],
        },
        Trigger { when: When::After { done: 1, ticks: 300 * S }, then: &[Action::Wake { player: SITE, level: Easy }] },
        Trigger {
            when: When::Between { done: 1, until: 2, every: 240 * S, times: 4 },
            then: &[
                Action::Say("Another bulldozer has landed. Please look after this one."),
                Action::Spawn { forces: &[f(0, EU_DOZER, 112, 362)], route: &[] },
            ],
        },
        Trigger {
            when: When::Done(2),
            then: &[Action::Say(
                "Their base is closed. In the safe: a map, a laboratory, and a reminder to buy mints.",
            )],
        },
    ],
};

/// Their patrols, as in the original.
const FOREST_WEST: &[(i64, i64)] = &[(208, 626), (238, 613), (239, 596), (251, 626)];
const WIDE: &[(i64, i64)] = &[(311, 506), (292, 495), (267, 428), (254, 472)];
const FIRST_CAMP: &[(i64, i64)] = &[(203, 544), (234, 536), (245, 506), (247, 472)];
const SECOND_CAMP: &[(i64, i64)] = &[(307, 496), (265, 455), (253, 405)];
const HEIGHTS: &[(i64, i64)] = &[(278, 254), (251, 234), (237, 245), (235, 275)];
const TO_THE_CAMPS: &[(i64, i64)] = &[(361, 411), (318, 461), (265, 455), (222, 500)];

/// One commando, five snipers and three drones in the snow; two camps full of prisoners who fight
/// for whoever opens the gate; and a mountain with a laboratory under it.
/// Left out: the other side of the river, where the original's Chinese agent fights a battle nobody
/// can help her with (she reports here all the same), the bridge to it, and the soldiers in the
/// village's houses, who stand before them.
pub(super) const SNOW_BUSINESS: Mission = Mission {
    key: "snow-business",
    campaign: Campaign::ZeroHour(Eu),
    name: "Snow Business",
    map: "zh:MD_USA03",
    briefing: "The notes from the safe lead to a mountain, and under the mountain Dr. Halitosis has his \
               laboratory. No army gets up there unseen, so you get one commando, five snipers and three \
               drones. There are friends on the way: the GLA keeps our missing men in two camps by the \
               river, and their tanks with them. Break both open. Then take the commando up to the ledge \
               above the laboratory, with all the explosives they can carry. An agent of the APA is coming \
               up the other bank for the doctor's files. She says it is a race. The commando must live.",
    sides: &[
        Side { faction: Eu, credits: 0, ai: Some(Easy), general: None, builds: None },
        Side { faction: Gla, credits: 0, ai: None, general: None, builds: None },
    ],
    forces: &[
        f(0, EU_COMMANDO, 325, 638).tagged(1),
        f(0, EU_SNIPER, 330, 630).times(5),
        f(0, EU_SENTRY, 339, 631),
        f(0, EU_SENTRY, 306, 632),
        f(0, EU_SENTRY, 320, 643),
        // The forest and the bridge.
        f(1, GLA_REBEL, 217, 603).times(2).guard(area(214, 604, 15)),
        f(1, GLA_RPG, 214, 599).guard(area(214, 604, 15)),
        f(1, GLA_REBEL, 290, 578).times(2).guard(area(290, 575, 15)),
        f(1, GLA_RPG, 288, 574).guard(area(290, 575, 15)),
        f(1, GLA_SCORPION, 237, 619).patrol(FOREST_WEST),
        // The first camp.
        f(1, GLA_TUNNEL, 189, 480).tagged(2),
        f(1, GLA_BARRACKS, 195, 417).tagged(2),
        f(1, GLA_ROCKET_SITE, 197, 396).tagged(2),
        f(1, GLA_REBEL, 200, 463).times(3).guard(area(200, 460, 15)),
        f(1, GLA_RPG, 195, 447).times(2).guard(area(195, 447, 15)),
        f(1, GLA_REBEL, 216, 504).times(3).guard(area(216, 500, 20)),
        f(1, GLA_RPG, 228, 479).times(3).guard(area(225, 482, 20)),
        f(1, GLA_REBEL, 203, 544).times(2).patrol(FIRST_CAMP),
        f(1, GLA_TERRORIST, 203, 440).guard(area(200, 440, 15)),
        // The second.
        f(1, GLA_TUNNEL, 267, 360).tagged(3),
        f(1, GLA_FACTORY, 253, 347).tagged(3),
        f(1, GLA_ROCKET_SITE, 266, 303).tagged(3),
        f(1, GLA_REBEL, 258, 326).times(4).guard(area(250, 332, 18)),
        f(1, GLA_RPG, 246, 330).times(2).guard(area(250, 332, 18)),
        f(1, GLA_REBEL, 229, 353).times(4).guard(area(230, 350, 18)),
        f(1, GLA_RPG, 232, 342).times(2).guard(area(230, 350, 18)),
        f(1, GLA_TECHNICAL, 266, 380).guard(area(268, 380, 18)),
        f(1, GLA_RPG, 289, 362).times(2).guard(area(285, 365, 18)),
        f(1, GLA_SCORPION, 307, 496).patrol(SECOND_CAMP),
        f(1, GLA_TECHNICAL, 300, 490).patrol(SECOND_CAMP),
        f(1, GLA_ROCKET_BUGGY, 278, 254).patrol(HEIGHTS),
        f(1, GLA_CYCLE, 270, 250).times(2).patrol(HEIGHTS),
        // The village.
        f(1, GLA_REBEL, 342, 557).times(2).guard(area(342, 557, 15)),
        f(1, GLA_RPG, 338, 555).times(2).guard(area(342, 557, 15)),
        f(1, GLA_REBEL, 345, 512).times(2).guard(area(345, 512, 15)),
        f(1, GLA_RPG, 349, 495).times(2).guard(area(349, 495, 15)),
        f(1, GLA_REBEL, 376, 524).times(2).guard(area(376, 524, 15)),
        f(1, GLA_RPG, 408, 490).times(2).guard(area(408, 490, 15)),
        // Their base, with no more to spend than its derricks bring.
        f(1, GLA_CC, 401, 267),
        f(1, GLA_FACTORY, 363, 277).tagged(4),
        f(1, GLA_BARRACKS, 352, 298).tagged(5),
        f(1, GLA_STASH, 407, 312),
        f(1, GLA_ROCKET_SITE, 383, 307),
        f(1, GLA_TUNNEL, 333, 382),
        f(1, GLA_TUNNEL, 376, 366),
        f(1, GLA_REBEL, 384, 282).times(4).guard(area(384, 285, 25)),
        f(1, GLA_RPG, 341, 390).times(2).guard(area(341, 390, 15)),
        f(1, GLA_REBEL, 337, 392).times(2).guard(area(341, 390, 15)),
        // What stands before the mountain.
        f(1, GLA_ROCKET_SITE, 240, 220),
        f(1, GLA_TUNNEL, 261, 206),
        f(1, GLA_ROCKET_SITE, 288, 187),
        f(1, GLA_TUNNEL, 320, 162),
        f(1, GLA_ROCKET_SITE, 356, 109),
        f(1, GLA_TUNNEL, 387, 100),
        f(1, GLA_TUNNEL, 286, 264),
        f(1, GLA_TUNNEL, 335, 241),
        f(1, GLA_REBEL, 287, 247).times(2).guard(area(290, 240, 20)),
        f(1, GLA_RPG, 296, 221).times(2).guard(area(296, 225, 20)),
        f(1, GLA_SCORPION, 280, 215).times(2).guard(area(280, 215, 20)),
    ],
    objectives: &[
        Objective { text: "Break open the first camp.", goal: Goal::DestroyEach { tag: 2 } },
        Objective { text: "Break open the second camp.", goal: Goal::DestroyEach { tag: 3 } },
        Objective {
            text: "Take the commando to the laboratory.",
            goal: Goal::Reach { area: area(290, 180, 14), tag: Some(1) },
        },
        Objective { text: "The commando must live.", goal: Goal::Protect { tag: 1 } },
    ],
    triggers: &[
        // The drones come with their guns, the riflemen with their flash bangs.
        Trigger {
            when: When::At(1),
            then: &[
                Action::Upgrade { player: 0, name: "Sentry Drone Gun" },
                Action::Upgrade { player: 0, name: "Flash Bangs" },
            ],
        },
        Trigger {
            when: When::At(5 * S),
            then: &[Action::Say(
                "It is minus twelve, and one of the snipers has brought shorts. The first camp is up the river.",
            )],
        },
        // The original has these ten ready too, but never sends them.
        Trigger {
            when: When::At(20 * S),
            then: &[
                Action::Say("Ten more by parachute. Eleven, if you count the one in the tree."),
                Action::Spawn {
                    forces: &[f(0, EU_RANGER, 316, 622).times(5), f(0, EU_ROCKETS, 306, 622).times(5)],
                    route: &[],
                },
            ],
        },
        Trigger {
            when: When::At(45 * S),
            then: &[
                Action::Say(
                    "Agent Peony here, on the other bank. I shall be at the laboratory first. Do bring a scarf.",
                ),
                Action::Spawn { forces: &[f(1, GLA_CYCLE, 319, 509).times(4).patrol(WIDE)], route: &[] },
            ],
        },
        Trigger {
            when: When::Done(0),
            then: &[
                Action::Say(
                    "Twelve of ours, thin and very cross. They would like their rifles, and a word with the cook.",
                ),
                Action::Spawn {
                    forces: &[
                        f(0, EU_SNIPER, 205, 458),
                        f(0, EU_ROCKETS, 199, 445).times(5),
                        f(0, EU_RANGER, 195, 454).times(6),
                    ],
                    route: &[],
                },
            ],
        },
        Trigger {
            when: When::Between { done: 0, until: 1, every: 100 * S, times: 8 },
            then: &[
                Action::Say("Eight more by parachute, at the first camp. They have been told about the tree."),
                Action::Spawn {
                    forces: &[f(0, EU_RANGER, 230, 500).times(5), f(0, EU_ROCKETS, 236, 508).times(3)],
                    route: &[],
                },
            ],
        },
        // Two of theirs hid in the school.
        Trigger {
            when: When::Entered { player: 0, area: area(400, 465, 14) },
            then: &[
                Action::Say("Five more, in the school. They were kept in after lessons."),
                Action::Spawn {
                    forces: &[
                        f(0, EU_RANGER, 398, 468).times(2),
                        f(0, EU_SNIPER, 397, 462),
                        f(0, EU_ROCKETS, 396, 468).times(2),
                    ],
                    route: &[],
                },
            ],
        },
        Trigger {
            when: When::Done(1),
            then: &[
                Action::Say("Six men, four tanks and two of those that cook people. Nobody touch the front of them."),
                Action::Spawn {
                    forces: &[
                        f(0, EU_RANGER, 244, 327).times(6),
                        f(0, EU_RAILGUN, 233, 330).times(2),
                        f(0, EU_LASER, 225, 322).times(4),
                        f(0, EU_FOX, 240, 336),
                    ],
                    route: &[],
                },
            ],
        },
        Trigger {
            when: When::Entered { player: 0, area: area(300, 250, 50) },
            then: &[Action::Say(
                "Peony again. I am in, I am copying, and the doctor has four thousand files about cheese.",
            )],
        },
        // What the base sends down to the camps.
        Trigger {
            when: When::Every { from: 480 * S, every: 300 * S, times: 10, while_alive: Some(5) },
            then: &[Action::Spawn {
                forces: &[f(1, GLA_REBEL, 394, 344).times(4), f(1, GLA_RPG, 390, 340).times(2)],
                route: TO_THE_CAMPS,
            }],
        },
        Trigger {
            when: When::Every { from: 630 * S, every: 300 * S, times: 10, while_alive: Some(4) },
            then: &[Action::Spawn {
                forces: &[f(1, GLA_SCORPION, 394, 344), f(1, GLA_CYCLE, 390, 338).times(2)],
                route: TO_THE_CAMPS,
            }],
        },
        Trigger {
            when: When::Done(2),
            then: &[Action::Say(
                "Charges set, files copied. Three, two, one. That was not the mountain. That was the cheese.",
            )],
        },
    ],
};

/// The ways to the airstrip: by the bridge in the middle, the one in the south, and the oil fields in
/// the west; and out of the town, by the bridge in the north.
const CENTRE: &[(i64, i64)] = &[(30, 155), (186, 385), (268, 496), (300, 480)];
const SOUTH: &[(i64, i64)] = &[(30, 155), (238, 492), (261, 523), (300, 480)];
const FIELDS: &[(i64, i64)] = &[(48, 287), (151, 275), (186, 385), (268, 496), (300, 480)];
const FROM_TOWN: &[(i64, i64)] = &[(314, 221), (300, 480)];

/// An airstrip, twenty-two oil wells and a radio station that talks people into driving bombs.
/// Left out: the other two of the marksmen who come back when the first is shot, the traps beside the
/// runway, the rebels who appear out of nowhere in one's base, the three towers full of riflemen (they
/// stand before them) and what the original takes off the build lists.
pub(super) const OILS_WELL: Mission = Mission {
    key: "oils-well",
    campaign: Campaign::ZeroHour(Eu),
    name: "All's Well That Oils Well",
    map: "zh:MD_USA04",
    briefing: "The mountain is gone, and the doctor went out by the back door with his recipe book. What he \
               has left is money, and it comes out of the ground: the oil fields along this river pay for \
               every rocket the GLA buys. We have taken an airstrip on the east bank. Build a base there, \
               and send riflemen to the wells, for every one of them pays whoever has it. The radio \
               station in the town plays requests all day, and what it requests is lorries full of \
               explosives at our gate: switch it off, and they stop. Then close the base in the \
               north-west. Three of our own people went missing between here and there.",
    sides: &[
        Side { faction: Eu, credits: 10_000, ai: Some(Easy), general: None, builds: None },
        Side { faction: Gla, credits: 0, ai: None, general: None, builds: None },
        Side { faction: Gla, credits: 10_000, ai: None, general: None, builds: None },
    ],
    forces: &[
        f(0, EU_DOZER, 296, 483),
        f(0, EU_DOZER, 292, 475),
        f(0, EU_FOX, 341, 448),
        f(0, EU_FOX, 340, 456),
        f(0, EU_FOX, 341, 464),
        f(0, EU_FOX, 347, 448),
        f(0, EU_FOX, 348, 456),
        f(0, EU_FOX, 350, 463),
        f(0, EU_LASER, 314, 460),
        f(0, EU_ASSAULT_APC, 322, 463),
        f(0, EU_AEGIS, 318, 472),
        // The station and who stands about in the town.
        f(TOWN, GLA_BLACK_MARKET, 279, 101).tagged(1),
        f(TOWN, GLA_REBEL, 291, 130).times(4).guard(area(292, 124, 18)),
        f(TOWN, GLA_RPG, 285, 130).times(4).guard(area(292, 124, 18)),
        f(TOWN, GLA_REBEL, 235, 128).times(3).guard(area(235, 128, 15)),
        f(TOWN, GLA_RPG, 236, 130).times(3).guard(area(235, 128, 15)),
        f(TOWN, GLA_REBEL, 371, 160).times(3).guard(area(371, 160, 15)),
        f(TOWN, GLA_RPG, 368, 163).times(3).guard(area(371, 160, 15)),
        f(TOWN, GLA_REBEL, 314, 221).times(3).guard(area(314, 221, 15)),
        f(TOWN, GLA_RPG, 311, 224).times(2).guard(area(314, 221, 15)),
        // The tents by the oil, and the best shot of the GLA in one of them.
        f(TOWN, GLA_AGENT, 107, 353).guard(area(107, 353, 15)),
        f(TOWN, GLA_REBEL, 164, 375).guard(area(155, 369, 18)),
        f(TOWN, GLA_RPG, 156, 362).times(4).guard(area(155, 369, 18)),
        f(TOWN, GLA_REBEL, 67, 385).times(2).guard(area(68, 384, 18)),
        f(TOWN, GLA_RPG, 68, 377).times(4).guard(area(68, 384, 18)),
        // The base.
        f(SITE, GLA_CC, 45, 49),
        f(SITE, GLA_FACTORY, 84, 97).tagged(2),
        f(SITE, GLA_FACTORY, 36, 78),
        f(SITE, GLA_FACTORY, 73, 65),
        f(SITE, GLA_BARRACKS, 126, 89).tagged(3),
        f(SITE, GLA_BARRACKS, 136, 56),
        f(SITE, GLA_TECH_LAB, 51, 99),
        f(SITE, GLA_SCUD, 153, 81),
        f(SITE, GLA_STASH, 105, 72),
        f(SITE, GLA_ROCKET_SITE, 31, 144),
        f(SITE, GLA_ROCKET_SITE, 181, 88),
        f(SITE, GLA_ROCKET_SITE, 148, 109),
        f(SITE, GLA_ROCKET_SITE, 120, 123),
        f(SITE, GLA_ROCKET_SITE, 76, 128),
        f(SITE, GLA_ROCKET_SITE, 188, 53),
        f(SITE, GLA_TUNNEL, 96, 118),
        f(SITE, GLA_TUNNEL, 67, 89),
        f(SITE, GLA_TUNNEL, 175, 72),
        f(SITE, GLA_WORKER, 105, 85).times(2),
        f(SITE, GLA_SHRAPNEL_TANK, 101, 134).times(3).guard(area(108, 128, 18)),
        f(SITE, GLA_GUN_TRUCK, 77, 142).guard(area(81, 138, 18)),
        f(SITE, GLA_GUN_TRUCK, 61, 79).guard(area(74, 84, 18)),
        f(SITE, GLA_ARTILLERY, 22, 92).guard(area(22, 92, 15)),
        f(SITE, GLA_ARTILLERY, 180, 41).guard(area(181, 43, 15)),
        f(SITE, GLA_ARTILLERY, 134, 107).guard(area(135, 107, 15)),
        f(SITE, GLA_RADAR_VAN, 65, 49),
        f(SITE, GLA_RADAR_VAN, 99, 59),
        f(SITE, GLA_MOBILE_CHEMIST, 19, 81).guard(area(21, 79, 15)),
        // Those by the tunnel.
        f(SITE, GLA_SHRAPNEL_TANK, 162, 56).times(3).guard(area(167, 68, 18)),
        f(SITE, GLA_GUN_TRUCK, 161, 58).times(3).guard(area(167, 68, 18)),
        f(SITE, GLA_ARTILLERY, 166, 63).guard(area(167, 68, 18)),
        // Bombs under the roads.
        f(TOWN, GLA_DEMO_TRAP, 211, 151),
        f(TOWN, GLA_DEMO_TRAP, 203, 91),
        f(TOWN, GLA_DEMO_TRAP, 61, 317),
        f(TOWN, GLA_DEMO_TRAP, 73, 371),
        f(TOWN, GLA_DEMO_TRAP, 273, 265),
        f(TOWN, GLA_DEMO_TRAP, 247, 294),
        f(TOWN, GLA_DEMO_TRAP, 225, 318),
        f(TOWN, GLA_DEMO_TRAP, 147, 288),
        f(TOWN, GLA_DEMO_TRAP, 88, 259),
        f(TOWN, GLA_DEMO_TRAP, 200, 350),
        f(TOWN, GLA_DEMO_TRAP, 41, 448),
        f(TOWN, GLA_DEMO_TRAP, 97, 447),
        f(TOWN, GLA_DEMO_TRAP, 282, 525),
        f(TOWN, GLA_DEMO_TRAP, 175, 260),
        f(TOWN, GLA_DEMO_TRAP, 190, 239),
        f(TOWN, GLA_DEMO_TRAP, 213, 234),
        f(TOWN, GLA_DEMO_TRAP, 206, 129),
        f(TOWN, GLA_DEMO_TRAP, 103, 171),
        f(TOWN, GLA_DEMO_TRAP, 192, 69),
        f(TOWN, GLA_DEMO_TRAP, 130, 484),
        f(TOWN, GLA_DEMO_TRAP, 175, 486),
        f(TOWN, GLA_DEMO_TRAP, 171, 504),
        f(TOWN, GLA_DEMO_TRAP, 154, 440),
        f(TOWN, GLA_DEMO_TRAP, 52, 347),
        f(TOWN, GLA_DEMO_TRAP, 254, 522),
        f(TOWN, GLA_DEMO_TRAP, 253, 479),
        f(TOWN, GLA_DEMO_TRAP, 36, 180),
        f(TOWN, GLA_DEMO_TRAP, 55, 209),
        f(TOWN, GLA_DEMO_TRAP, 53, 217),
        f(TOWN, GLA_DEMO_TRAP, 43, 213),
        f(TOWN, GLA_DEMO_TRAP, 27, 218),
        f(TOWN, GLA_DEMO_TRAP, 34, 218),
        f(TOWN, GLA_DEMO_TRAP, 50, 202),
        f(TOWN, GLA_DEMO_TRAP, 34, 207),
        f(TOWN, GLA_DEMO_TRAP, 26, 204),
        f(TOWN, GLA_DEMO_TRAP, 48, 179),
        f(TOWN, GLA_DEMO_TRAP, 47, 188),
        f(TOWN, GLA_DEMO_TRAP, 40, 196),
        f(TOWN, GLA_DEMO_TRAP, 32, 192),
        f(TOWN, GLA_DEMO_TRAP, 27, 178),
        f(TOWN, GLA_DEMO_TRAP, 46, 163),
        f(TOWN, GLA_DEMO_TRAP, 41, 173),
        f(TOWN, GLA_DEMO_TRAP, 21, 167),
        f(TOWN, GLA_DEMO_TRAP, 30, 164),
        f(TOWN, GLA_DEMO_TRAP, 36, 156),
        f(TOWN, GLA_DEMO_TRAP, 23, 151),
    ],
    objectives: &[
        Objective { text: "Switch off the radio station in the town.", goal: Goal::Destroy { tag: 1 } },
        Objective {
            text: "Destroy every building of the GLA's base.",
            goal: Goal::DestroyAll { owner: SITE, what: What::Buildings },
        },
    ],
    triggers: &[
        Trigger {
            when: When::At(4 * S),
            then: &[Action::Say(
                "The airstrip is ours. Duty-free is not. Bulldozers first, then send riflemen to the wells.",
            )],
        },
        Trigger {
            when: When::At(35 * S),
            then: &[
                Action::Say("One commando and five snipers, by helicopter. They have packed for the beach."),
                Action::Spawn {
                    forces: &[f(0, EU_COMMANDO, 281, 511), f(0, EU_SNIPER, 272, 500).times(5)],
                    route: &[],
                },
            ],
        },
        // What the transport planes bring, one after the other.
        Trigger {
            when: When::Every { from: 330 * S, every: 2_250 * S, times: 2, while_alive: None },
            then: &[
                Action::Say("A transport plane is down: two bulldozers, two tanks, and the wrong luggage."),
                Action::Spawn {
                    forces: &[
                        f(0, EU_DOZER, 322, 540).times(2),
                        f(0, EU_ROCKETS, 316, 530).times(3),
                        f(0, EU_RANGER, 326, 530).times(3),
                        f(0, EU_AEGIS, 322, 520).times(2),
                    ],
                    route: &[],
                },
            ],
        },
        Trigger {
            when: When::Every { from: 780 * S, every: 2_250 * S, times: 2, while_alive: None },
            then: &[
                Action::Say("Three snipers, six others, three heavy tanks. The plane would like a rest."),
                Action::Spawn {
                    forces: &[
                        f(0, EU_SNIPER, 322, 541).times(3),
                        f(0, EU_ROCKETS, 316, 530).times(3),
                        f(0, EU_RANGER, 326, 530).times(3),
                        f(0, EU_LASER, 322, 520).times(3),
                    ],
                    route: &[],
                },
            ],
        },
        Trigger {
            when: When::Every { from: 1_230 * S, every: 2_250 * S, times: 2, while_alive: None },
            then: &[
                Action::Say("A howitzer has landed, with a tank to carry its handbag."),
                Action::Spawn {
                    forces: &[
                        f(0, EU_HOWITZER, 322, 540),
                        f(0, EU_ROCKETS, 316, 530).times(3),
                        f(0, EU_RANGER, 326, 530).times(3),
                        f(0, EU_AEGIS, 322, 520),
                    ],
                    route: &[],
                },
            ],
        },
        Trigger {
            when: When::Every { from: 1_680 * S, every: 2_250 * S, times: 2, while_alive: None },
            then: &[
                Action::Say("Two howitzers, and one of those that cook people. Lunch is not included."),
                Action::Spawn {
                    forces: &[
                        f(0, EU_HOWITZER, 322, 540).times(2),
                        f(0, EU_ROCKETS, 316, 530).times(3),
                        f(0, EU_RANGER, 326, 530).times(3),
                        f(0, EU_RAILGUN, 322, 520),
                    ],
                    route: &[],
                },
            ],
        },
        // Our three missing people, each in a house of a village.
        Trigger {
            when: When::Entered { player: 0, area: area(43, 544, 25) },
            then: &[
                Action::Say("Number one! I have been hiding in a cupboard for six weeks. It is a very nice cupboard."),
                Action::Spawn { forces: &[f(0, EU_SNIPER, 43, 544)], route: &[] },
            ],
        },
        Trigger {
            when: When::Entered { player: 0, area: area(170, 144, 25) },
            then: &[
                Action::Say("Number two! They made me a taxi driver. I have four stars, and I want them on my file."),
                Action::Spawn { forces: &[f(0, EU_SNIPER, 170, 144)], route: &[] },
            ],
        },
        Trigger {
            when: When::Entered { player: 0, area: area(348, 190, 25) },
            then: &[
                Action::Say("Number three! I married into the family here. Quick, before they serve coffee again."),
                Action::Spawn { forces: &[f(0, EU_SNIPER, 348, 190)], route: &[] },
            ],
        },
        // The radio's listeners, more of them as the day goes on, for as long as it plays.
        Trigger {
            when: When::Every { from: 240 * S, every: 120 * S, times: 40, while_alive: Some(1) },
            then: &[Action::Spawn { forces: &[f(TOWN, GLA_TERRORIST, 300, 150).times(2)], route: FROM_TOWN }],
        },
        Trigger {
            when: When::Every { from: 420 * S, every: 240 * S, times: 20, while_alive: Some(1) },
            then: &[
                Action::Say("On the radio: a song for the driver of a big lorry, who is on his way to us."),
                Action::Spawn { forces: &[f(TOWN, GLA_BOMB_TRUCK, 300, 150)], route: FROM_TOWN },
            ],
        },
        // What the base sends out: first to the wells, then in earnest.
        Trigger {
            when: When::Every { from: 90 * S, every: 240 * S, times: 20, while_alive: Some(3) },
            then: &[Action::Spawn {
                forces: &[f(SITE, GLA_REBEL, 131, 103).times(2), f(SITE, GLA_RPG, 141, 98)],
                route: FIELDS,
            }],
        },
        Trigger {
            when: When::Every { from: 300 * S, every: 720 * S, times: 8, while_alive: Some(2) },
            then: &[Action::Spawn { forces: &[f(SITE, GLA_TECHNICAL, 90, 135).times(3)], route: CENTRE }],
        },
        Trigger {
            when: When::Every { from: 480 * S, every: 720 * S, times: 8, while_alive: Some(2) },
            then: &[Action::Spawn {
                forces: &[
                    f(SITE, GLA_TECHNICAL, 90, 135),
                    f(SITE, GLA_MOBILE_CHEMIST, 86, 138),
                    f(SITE, GLA_GUN_TRUCK, 94, 138),
                ],
                route: FIELDS,
            }],
        },
        Trigger {
            when: When::Every { from: 660 * S, every: 720 * S, times: 8, while_alive: Some(2) },
            then: &[Action::Spawn { forces: &[f(SITE, GLA_SCORPION, 90, 135).times(3)], route: SOUTH }],
        },
        Trigger {
            when: When::Every { from: 840 * S, every: 720 * S, times: 8, while_alive: Some(2) },
            then: &[Action::Spawn {
                forces: &[f(SITE, GLA_SHRAPNEL_TANK, 90, 135).times(2), f(SITE, GLA_CYCLE, 86, 140).times(3)],
                route: CENTRE,
            }],
        },
        Trigger { when: When::At(1_200 * S), then: &[Action::Wake { player: SITE, level: Easy }] },
        Trigger {
            when: When::Done(0),
            then: &[Action::Say(
                "Silence on all channels. A lorry has stopped halfway and is asking for directions home.",
            )],
        },
        Trigger {
            when: When::Done(1),
            then: &[Action::Say("The taps are closed. The doctor's bank has written to him. It is not a nice letter.")],
        },
    ],
};

/// The ways out of the city: straight down through the middle, by the west, by the east, and round
/// the south.
const MAIN_STREET: &[(i64, i64)] = &[(350, 559), (303, 602), (366, 669), (407, 709), (400, 745)];
const WEST_SIDE: &[(i64, i64)] = &[(242, 455), (311, 520), (237, 590), (293, 687), (400, 745)];
const EAST_SIDE: &[(i64, i64)] = &[(442, 523), (503, 523), (520, 615), (500, 698), (400, 745)];
const RING_ROAD: &[(i64, i64)] = &[(179, 468), (129, 574), (106, 656), (182, 739), (400, 745)];
/// His guards' rounds.
const ROUND_WEST: &[(i64, i64)] = &[(155, 521), (137, 512), (129, 476), (147, 458)];
const ROUND_NORTH: &[(i64, i64)] = &[(186, 348), (166, 310), (187, 302), (214, 304)];
const ROUND_SILOS: &[(i64, i64)] = &[(221, 350), (255, 330), (290, 306), (331, 335)];

/// A city, a deadline, four rockets to take and not to touch; and a village of the GLA that has had
/// enough of its doctor.
/// Left out: that one gets more money on Easy and less on Hard, the powers that come with the village
/// (one has those of what it can build), the soldiers in the city's houses, who stand before them, and
/// what Hard alone sees: rebels out of nowhere and a bomb of poison.
pub(super) const FRESH_AIR: Mission = Mission {
    key: "fresh-air",
    campaign: Campaign::ZeroHour(Eu),
    name: "A Breath of Fresh Air",
    map: "zh:MD_USA05",
    briefing: "Dr. Halitosis has run out of money, mountains and mouthwash. He is in the middle of a city \
               with everything he has left and four rockets full of his breath, and in thirty minutes he \
               lets it out. Do not shoot at the rockets: they are thin, and we are downwind. Every silo has \
               to be taken by somebody who goes in through the door, so your riflemen must have learnt how \
               to capture buildings. Land in the south, build quickly, and break through on two sides: two \
               silos are in the north, two in the north-east. To the east of you is a village of the GLA's \
               own people. They live next door to him. Do call on them.",
    sides: &[
        Side { faction: Eu, credits: 18_000, ai: Some(Easy), general: None, builds: None },
        Side { faction: Gla, credits: 0, ai: None, general: None, builds: None },
        Side { faction: Gla, credits: 10_000, ai: None, general: None, builds: None },
    ],
    forces: &[
        f(0, EU_CC, 408, 762),
        f(0, EU_DOZER, 375, 783),
        f(0, EU_DOZER, 390, 785),
        f(0, EU_FOX, 374, 775),
        f(0, EU_FOX, 383, 771),
        f(0, EU_FOX, 392, 779),
        // The four rockets.
        f(NOBODY, ROCKET_SILO, 531, 270).tagged(1),
        f(NOBODY, ROCKET_SILO, 547, 280).tagged(1),
        f(NOBODY, ROCKET_SILO, 313, 304).tagged(1),
        f(NOBODY, ROCKET_SILO, 336, 325).tagged(1),
        // The village next door.
        f(NOBODY, GLA_CC, 570, 712).tagged(2),
        f(NOBODY, GLA_FACTORY, 573, 764).tagged(2),
        f(NOBODY, GLA_FACTORY, 519, 709).tagged(2),
        f(NOBODY, GLA_BARRACKS, 546, 736).tagged(2),
        f(NOBODY, GLA_ROCKET_SITE, 606, 683).tagged(2),
        f(NOBODY, GLA_ROCKET_SITE, 523, 673).tagged(2),
        f(NOBODY, GLA_ROCKET_SITE, 543, 684).tagged(2),
        f(NOBODY, GLA_ROCKET_SITE, 598, 740).tagged(2),
        f(NOBODY, GLA_TUNNEL, 529, 752).tagged(2),
        f(NOBODY, GLA_TUNNEL, 585, 684).tagged(2),
        f(NOBODY, GLA_SCORPION, 537, 713).times(3).tagged(2),
        f(NOBODY, GLA_GUN_TRUCK, 560, 744).times(2).tagged(2),
        f(NOBODY, GLA_TECHNICAL, 551, 752).times(3).tagged(2),
        // The doctor's base in the west.
        f(SITE, GLA_CC, 229, 374),
        f(SITE, GLA_STASH, 240, 333),
        f(SITE, GLA_BARRACKS, 164, 460).tagged(3),
        f(SITE, GLA_FACTORY, 166, 348).tagged(4),
        f(SITE, GLA_FACTORY, 145, 476),
        f(SITE, GLA_FACTORY, 296, 324),
        f(SITE, GLA_BLACK_MARKET, 127, 352),
        f(SITE, GLA_TECH_LAB, 206, 403),
        f(SITE, GLA_TECH_LAB, 299, 359),
        f(SITE, GLA_SCUD, 186, 381),
        f(SITE, GLA_STASH, 111, 336),
        f(SITE, GLA_ROCKET_SITE, 158, 506),
        f(SITE, GLA_ROCKET_SITE, 210, 456),
        f(SITE, GLA_TUNNEL, 232, 434),
        f(SITE, GLA_TUNNEL, 197, 355),
        f(SITE, GLA_TUNNEL, 268, 339),
        f(SITE, GLA_TUNNEL, 142, 505),
        f(SITE, GLA_TUNNEL, 148, 410),
        f(SITE, GLA_TUNNEL, 197, 468),
        f(SITE, GLA_TUNNEL, 100, 356),
        f(SITE, GLA_WORKER, 225, 350).times(2),
        f(SITE, GLA_SCORPION, 173, 446).guard(area(173, 446, 18)),
        f(SITE, GLA_SCORPION, 202, 423).guard(area(202, 423, 18)),
        f(SITE, GLA_SCORPION, 184, 294).guard(area(184, 294, 18)),
        f(SITE, GLA_SCORPION, 134, 365).guard(area(134, 364, 18)),
        f(SITE, GLA_SCORPION, 280, 341).times(2).guard(area(279, 336, 18)),
        f(SITE, GLA_GUN_TRUCK, 281, 341).times(3).guard(area(284, 342, 18)),
        f(SITE, GLA_GUN_TRUCK, 88, 359).guard(area(90, 360, 18)),
        f(SITE, GLA_GUN_TRUCK, 208, 371).guard(area(208, 371, 18)),
        f(SITE, GLA_RPG, 157, 521).times(3).patrol(ROUND_WEST),
        f(SITE, GLA_RPG, 184, 347).times(3).patrol(ROUND_NORTH),
        f(SITE, GLA_RPG, 220, 350).times(3).patrol(ROUND_SILOS),
        // Around the silos.
        f(SITE, GLA_REBEL, 350, 336).times(3).guard(area(350, 336, 18)),
        f(SITE, GLA_REBEL, 297, 296).times(3).guard(area(305, 296, 18)),
        f(SITE, GLA_SCORPION, 323, 340).guard(area(323, 340, 18)),
        f(SITE, GLA_GUN_TRUCK, 332, 311).guard(area(332, 313, 18)),
        f(SITE, GLA_REBEL, 528, 306).times(3).guard(area(528, 306, 18)),
        f(SITE, GLA_REBEL, 529, 283).times(3).guard(area(542, 269, 18)),
        f(SITE, GLA_GUN_TRUCK, 533, 284).guard(area(536, 280, 18)),
        // The city between.
        f(TOWN, GLA_BARRACKS, 339, 499).tagged(5),
        f(TOWN, GLA_FACTORY, 368, 459).tagged(6),
        f(TOWN, GLA_TECH_LAB, 502, 373),
        f(TOWN, GLA_BLACK_MARKET, 593, 358),
        f(TOWN, GLA_STASH, 578, 323),
        f(TOWN, GLA_ROCKET_SITE, 457, 408),
        f(TOWN, GLA_ROCKET_SITE, 475, 422),
        f(TOWN, GLA_ROCKET_SITE, 517, 410),
        f(TOWN, GLA_ROCKET_SITE, 565, 385),
        f(TOWN, GLA_ROCKET_SITE, 343, 522),
        f(TOWN, GLA_ROCKET_SITE, 316, 494),
        f(TOWN, GLA_ROCKET_SITE, 414, 474),
        f(TOWN, GLA_TUNNEL, 375, 561),
        f(TOWN, GLA_TUNNEL, 237, 636),
        f(TOWN, GLA_TUNNEL, 252, 510),
        f(TOWN, GLA_TUNNEL, 611, 334),
        f(TOWN, GLA_SCORPION, 369, 573).times(2).guard(area(370, 568, 18)),
        f(TOWN, GLA_GUN_TRUCK, 382, 570).times(2).guard(area(370, 568, 18)),
        f(TOWN, GLA_REBEL, 324, 577).times(2).guard(area(324, 577, 18)),
        f(TOWN, GLA_RPG, 320, 580).times(2).guard(area(324, 577, 18)),
        f(TOWN, GLA_REBEL, 442, 523).times(2).guard(area(442, 523, 18)),
        f(TOWN, GLA_RPG, 446, 520).times(2).guard(area(442, 523, 18)),
        f(TOWN, GLA_REBEL, 503, 515).times(2).guard(area(503, 515, 18)),
        f(TOWN, GLA_RPG, 507, 512).times(2).guard(area(503, 515, 18)),
        // Bombs under the roads.
        f(TOWN, GLA_DEMO_TRAP, 327, 495),
        f(TOWN, GLA_DEMO_TRAP, 504, 420),
        f(TOWN, GLA_DEMO_TRAP, 343, 511),
        f(TOWN, GLA_DEMO_TRAP, 351, 503),
        f(TOWN, GLA_DEMO_TRAP, 573, 356),
        f(TOWN, GLA_DEMO_TRAP, 580, 376),
        f(TOWN, GLA_DEMO_TRAP, 558, 341),
        f(TOWN, GLA_DEMO_TRAP, 335, 487),
        f(TOWN, GLA_DEMO_TRAP, 479, 361),
        f(TOWN, GLA_DEMO_TRAP, 516, 372),
        f(TOWN, GLA_DEMO_TRAP, 540, 356),
        f(TOWN, GLA_DEMO_TRAP, 555, 303),
        f(TOWN, GLA_DEMO_TRAP, 512, 320),
        f(TOWN, GLA_DEMO_TRAP, 489, 422),
        f(TOWN, GLA_DEMO_TRAP, 565, 374),
    ],
    objectives: &[
        Objective { text: "Take all four rocket silos.", goal: Goal::Take { tag: 1 } },
        Objective { text: "Be done before he launches.", goal: Goal::Before { ticks: 1_800 * S } },
    ],
    triggers: &[
        Trigger {
            when: When::At(4 * S),
            then: &[Action::Say(
                "Thirty minutes, four rockets, no shooting at them. Teach your riflemen to capture buildings.",
            )],
        },
        Trigger {
            when: When::At(75 * S),
            then: &[Action::Say(
                "Hello? We are the GLA village to your east. We live next door to him. Please come over. Bring peppermint.",
            )],
        },
        Trigger {
            when: When::Entered { player: 0, area: area(546, 720, 45) },
            then: &[
                Action::Say("The village is with you, General: the tanks, the workshop, and a window that opens."),
                Action::Join { tag: 2, player: 0 },
            ],
        },
        // What comes out of the city, down one street after the other.
        Trigger {
            when: When::Every { from: 180 * S, every: 480 * S, times: 5, while_alive: Some(5) },
            then: &[Action::Spawn {
                forces: &[f(TOWN, GLA_REBEL, 353, 486).times(3), f(TOWN, GLA_RPG, 349, 480).times(2)],
                route: MAIN_STREET,
            }],
        },
        Trigger {
            when: When::Every { from: 260 * S, every: 480 * S, times: 5, while_alive: Some(3) },
            then: &[Action::Spawn { forces: &[f(SITE, GLA_RPG, 198, 425).times(4)], route: EAST_SIDE }],
        },
        Trigger {
            when: When::Every { from: 340 * S, every: 480 * S, times: 5, while_alive: Some(4) },
            then: &[Action::Spawn {
                forces: &[
                    f(SITE, GLA_SCORPION, 157, 370).times(2),
                    f(SITE, GLA_MOBILE_CHEMIST, 165, 387),
                    f(SITE, GLA_CYCLE, 159, 382).times(2),
                ],
                route: EAST_SIDE,
            }],
        },
        Trigger {
            when: When::Every { from: 420 * S, every: 480 * S, times: 5, while_alive: Some(4) },
            then: &[Action::Spawn {
                forces: &[f(SITE, GLA_GUN_TRUCK, 158, 371).times(2), f(SITE, GLA_CYCLE, 159, 382).times(4)],
                route: MAIN_STREET,
            }],
        },
        Trigger {
            when: When::Every { from: 500 * S, every: 480 * S, times: 5, while_alive: Some(6) },
            then: &[Action::Spawn {
                forces: &[f(TOWN, GLA_REBEL, 353, 486).times(3), f(TOWN, GLA_MOBILE_CHEMIST, 353, 478).times(2)],
                route: WEST_SIDE,
            }],
        },
        Trigger {
            when: When::Every { from: 580 * S, every: 480 * S, times: 5, while_alive: Some(4) },
            then: &[Action::Spawn {
                forces: &[f(SITE, GLA_MOBILE_CHEMIST, 159, 371).times(2), f(SITE, GLA_SCORPION, 164, 386)],
                route: RING_ROAD,
            }],
        },
        // And from the middle of it on, what fires from afar.
        Trigger {
            when: When::Every { from: 960 * S, every: 300 * S, times: 5, while_alive: Some(4) },
            then: &[Action::Spawn {
                forces: &[f(SITE, GLA_ARTILLERY, 158, 371).times(2), f(SITE, GLA_SCORPION, 159, 395).times(2)],
                route: EAST_SIDE,
            }],
        },
        Trigger { when: When::At(720 * S), then: &[Action::Wake { player: SITE, level: Easy }] },
        Trigger { when: When::At(900 * S), then: &[Action::Say("Fifteen minutes left. He has started to gargle.")] },
        Trigger {
            when: When::At(1_200 * S),
            then: &[Action::Say("Ten minutes left. The birds have stopped singing. They have left.")],
        },
        Trigger {
            when: When::At(1_500 * S),
            then: &[Action::Say("Five minutes left. He is unscrewing the cap. It is still attached.")],
        },
        Trigger {
            when: When::At(1_740 * S),
            then: &[Action::Say("One minute left. Breathe in now, General, while you can.")],
        },
        Trigger {
            when: When::Done(0),
            then: &[Action::Say(
                "All four are ours. The doctor came out with his hands up. Nobody would stand next to him.",
            )],
        },
    ],
};
