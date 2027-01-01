//! Zero Hour's missions for China, the APA here, rebuilt on their own maps like those for the EU
//! (`zero_hour_usa.rs`): who stands where, what sets off what and how often is read off the maps;
//! every word and everybody in them is ours.

use super::*;

/// The first enemy seat holds the town and never builds; the other has the base.
const TOWN: u8 = 1;
const SITE: u8 = 2;

/// The three ways from the GLA's base to the old one in the south-west: through the town, by the
/// fields in the east, and along the west side past the walled village.
const THROUGH_TOWN: &[(i64, i64)] =
    &[(192, 207), (199, 237), (187, 360), (170, 385), (207, 424), (206, 498), (178, 572), (111, 571), (65, 608)];
const BY_THE_FIELDS: &[(i64, i64)] = &[
    (301, 186),
    (286, 221),
    (299, 296),
    (298, 378),
    (382, 409),
    (378, 525),
    (374, 580),
    (273, 607),
    (153, 567),
    (99, 625),
];
const WEST_ROAD: &[(i64, i64)] =
    &[(198, 209), (197, 265), (128, 295), (77, 351), (59, 404), (60, 492), (77, 570), (74, 612)];

/// The rounds the base's guards make.
const WEST_ROUND: &[(i64, i64)] = &[(188, 186), (147, 185), (126, 154), (172, 113), (208, 125), (200, 173)];
const EAST_ROUND: &[(i64, i64)] = &[(264, 167), (241, 126), (268, 99), (332, 125), (362, 180), (286, 170)];
const WEST_FENCE: &[(i64, i64)] = &[(171, 196), (214, 196), (214, 200), (170, 200)];
const EAST_FENCE: &[(i64, i64)] = &[(291, 179), (291, 185), (310, 185), (310, 179)];

/// The EU's old base near Stuttgart, with the GLA in it: a base to build, a mined town to cross.
/// Left out: that one starts with more money on Easy and less on Hard, that Hard has more traps and
/// rocket sites, the riflemen in three of the town's houses, who stand before them, and what the
/// original takes off the build lists and the powers.
pub(super) const FINDERS_KEEPERS: Mission = Mission {
    key: "finders-keepers",
    campaign: Campaign::ZeroHour(Apa),
    name: "Finders Keepers",
    map: "zh:MD_CHI01",
    briefing: "The Germans have sent us a fax: the EU's base near Stuttgart is empty. By the time it came out of \
               the machine, Abu Discount had moved in and found the key to the EU's big cannon in Hamburg. \
               Without it he can't fire, so take the base before he leaves with it. Your command center is in \
               the south-west. Build up there first: he will come for you through the town, across the fields \
               and down the west road. Bombs are buried under the streets, and only a listening post can see \
               them; two are on their way. Riflemen can take over the oil wells, the refinery and the three \
               buildings the EU left behind the railway. Then clear the base in the north.",
    sides: &[
        Side { faction: Apa, credits: 18_000, ai: Some(Easy), general: None, builds: None },
        Side { faction: Gla, credits: 0, ai: None, general: None, builds: None },
        Side { faction: Gla, credits: 10_000, ai: None, general: None, builds: None },
    ],
    forces: &[
        f(0, APA_CC, 90, 646),
        f(0, APA_CRANE, 109, 639),
        f(0, APA_CRANE, 73, 624),
        f(0, APA_DRAGON, 107, 606),
        f(0, APA_DRAGON, 111, 610),
        f(0, APA_GATLING, 92, 609),
        f(0, APA_GATLING, 97, 609),
        f(0, APA_HEAVY_TANK, 86, 621),
        f(0, APA_THUNDERFIST, 110, 626),
        f(0, APA_THUNDERFIST, 101, 625),
        // What the EU left: behind the railway, and in the base itself.
        f(NOBODY, EU_POWER, 231, 665),
        f(NOBODY, EU_FACTORY, 251, 657),
        f(NOBODY, EU_BARRACKS, 283, 634),
        f(NOBODY, EU_POWER, 85, 190),
        f(NOBODY, EU_POWER, 176, 121),
        f(NOBODY, EU_POWER, 284, 103),
        f(NOBODY, EU_FACTORY, 235, 159),
        // Four whose crews were shot out of them, by the eastern oil well.
        f(NOBODY, GLA_GUN_TRUCK, 416, 519),
        f(NOBODY, GLA_GUN_TRUCK, 417, 523),
        f(NOBODY, GLA_SCORPION, 419, 526),
        f(NOBODY, GLA_SCORPION, 420, 530),
        // Who has made themselves at home in the town.
        f(TOWN, GLA_SCORPION, 257, 426).guard(area(257, 426, 20)),
        f(TOWN, GLA_SCORPION, 248, 434).guard(area(248, 434, 20)),
        f(TOWN, GLA_GUN_TRUCK, 227, 382).guard(area(227, 382, 20)),
        f(TOWN, GLA_GUN_TRUCK, 180, 416).guard(area(180, 416, 20)),
        f(TOWN, GLA_SHRAPNEL_TANK, 188, 488).guard(area(188, 488, 20)),
        f(TOWN, GLA_SHRAPNEL_TANK, 335, 337).guard(area(335, 337, 20)),
        f(TOWN, GLA_SHRAPNEL_TANK, 348, 352).guard(area(348, 352, 25)),
        f(TOWN, GLA_TECHNICAL, 426, 487).guard(area(426, 487, 20)),
        f(TOWN, GLA_TECHNICAL, 420, 441).guard(area(420, 441, 20)),
        f(TOWN, GLA_TECHNICAL, 416, 473).guard(area(426, 487, 20)),
        f(TOWN, GLA_RPG, 152, 463).times(4).guard(area(152, 463, 15)),
        f(TOWN, GLA_RPG, 230, 424).times(4).guard(area(230, 424, 15)),
        f(TOWN, GLA_RPG, 319, 356).times(4).guard(area(319, 356, 15)),
        // Those by the railway, next to what the EU left.
        f(TOWN, GLA_SCORPION, 203, 650).guard(area(203, 650, 20)),
        f(TOWN, GLA_SCORPION, 207, 634).guard(area(207, 634, 20)),
        f(TOWN, GLA_GUN_TRUCK, 277, 660).guard(area(277, 660, 20)),
        // Bombs under the roads, by the bridges and in the town.
        f(TOWN, GLA_DEMO_TRAP, 179, 276),
        f(TOWN, GLA_DEMO_TRAP, 195, 272),
        f(TOWN, GLA_DEMO_TRAP, 190, 255),
        f(TOWN, GLA_DEMO_TRAP, 207, 249),
        f(TOWN, GLA_DEMO_TRAP, 293, 241),
        f(TOWN, GLA_DEMO_TRAP, 286, 267),
        f(TOWN, GLA_DEMO_TRAP, 301, 273),
        f(TOWN, GLA_DEMO_TRAP, 290, 287),
        f(TOWN, GLA_DEMO_TRAP, 307, 338),
        f(TOWN, GLA_DEMO_TRAP, 314, 354),
        f(TOWN, GLA_DEMO_TRAP, 327, 371),
        f(TOWN, GLA_DEMO_TRAP, 150, 458),
        f(TOWN, GLA_DEMO_TRAP, 166, 476),
        f(TOWN, GLA_DEMO_TRAP, 206, 428),
        f(TOWN, GLA_DEMO_TRAP, 205, 465),
        f(TOWN, GLA_DEMO_TRAP, 205, 494),
        f(TOWN, GLA_DEMO_TRAP, 249, 455),
        f(TOWN, GLA_DEMO_TRAP, 347, 411),
        // The base.
        f(SITE, GLA_CC, 261, 129),
        f(SITE, GLA_FACTORY, 305, 104).tagged(2),
        f(SITE, GLA_FACTORY, 184, 140).tagged(1),
        f(SITE, GLA_STASH, 133, 137),
        f(SITE, GLA_BARRACKS, 158, 170).tagged(3),
        f(SITE, GLA_BARRACKS, 310, 152).tagged(4),
        f(SITE, GLA_TECH_LAB, 359, 143),
        f(SITE, GLA_ROCKET_SITE, 322, 168),
        f(SITE, GLA_ROCKET_SITE, 181, 173),
        f(SITE, GLA_WORKER, 140, 150).times(2),
        f(SITE, GLA_SHRAPNEL_TANK, 295, 136).guard(area(295, 136, 18)),
        f(SITE, GLA_SHRAPNEL_TANK, 269, 110).guard(area(269, 110, 18)),
        f(SITE, GLA_SHRAPNEL_TANK, 190, 123).guard(area(190, 123, 18)),
        f(SITE, GLA_SHRAPNEL_TANK, 120, 124).guard(area(120, 124, 18)),
        f(SITE, GLA_GUN_TRUCK, 254, 168).guard(area(254, 168, 18)),
        f(SITE, GLA_GUN_TRUCK, 289, 136).times(2).guard(area(289, 136, 18)),
        f(SITE, GLA_GUN_TRUCK, 226, 132).guard(area(226, 132, 18)),
        f(SITE, GLA_GUN_TRUCK, 169, 182).guard(area(169, 182, 18)),
        f(SITE, GLA_GUN_TRUCK, 90, 179).guard(area(90, 179, 18)),
        f(SITE, GLA_SCORPION, 132, 164).times(2).patrol(WEST_ROUND),
        f(SITE, GLA_SCORPION, 272, 156).times(2).patrol(EAST_ROUND),
        f(SITE, GLA_RPG, 180, 198).times(3).patrol(WEST_FENCE),
        f(SITE, GLA_RPG, 300, 182).times(3).patrol(EAST_FENCE),
    ],
    objectives: &[Objective {
        text: "Destroy every building of the GLA's base in the north.",
        goal: Goal::DestroyAll { owner: SITE, what: What::Buildings },
    }],
    triggers: &[
        Trigger {
            when: When::At(5 * S),
            then: &[Action::Say(
                "He's still trying on coats in the canteen. You have a few minutes, Commander. Build.",
            )],
        },
        Trigger {
            when: When::At(34 * S),
            then: &[
                Action::Say("Two listening posts, for you. They see what is buried, so send one of them in front."),
                Action::Spawn { forces: &[f(0, APA_LISTENING_POST, 70, 683).times(2)], route: &[] },
            ],
        },
        Trigger {
            when: When::Entered { player: 0, area: area(190, 535, 25) },
            then: &[Action::Say("That well is still pumping. A rifleman can take it over, and then it pays us.")],
        },
        Trigger {
            when: When::Entered { player: 0, area: area(410, 500, 35) },
            then: &[Action::Say(
                "The refinery makes every vehicle cheaper. And those four by the fence have no driver.",
            )],
        },
        Trigger {
            when: When::Entered { player: 0, area: area(205, 455, 45) },
            then: &[Action::Say("They are in front of the houses with rockets. Let the dragon tanks go first.")],
        },
        Trigger {
            when: When::Entered { player: 0, area: area(240, 190, 60) },
            then: &[Action::Say("That is their fence. The key is somewhere behind it.")],
        },
        // What the base sends out: from the third minute, more from the twelfth, in earnest from the
        // twentieth.
        Trigger {
            when: When::At(180 * S),
            then: &[
                Action::Say("They have noticed you. Two tanks, coming through the town."),
                Action::Spawn { forces: &[f(SITE, GLA_SCORPION, 200, 185).times(2)], route: THROUGH_TOWN },
            ],
        },
        Trigger {
            when: When::Every { from: 240 * S, every: 360 * S, times: 12, while_alive: Some(2) },
            then: &[Action::Spawn { forces: &[f(SITE, GLA_GUN_TRUCK, 282, 150).times(2)], route: BY_THE_FIELDS }],
        },
        Trigger {
            when: When::Every { from: 300 * S, every: 360 * S, times: 12, while_alive: Some(3) },
            then: &[Action::Spawn {
                forces: &[f(SITE, GLA_RPG, 200, 180).times(4), f(SITE, GLA_REBEL, 205, 185).times(3)],
                route: WEST_ROAD,
            }],
        },
        Trigger {
            when: When::Every { from: 360 * S, every: 360 * S, times: 12, while_alive: Some(1) },
            then: &[Action::Spawn {
                forces: &[f(SITE, GLA_ROCKET_BUGGY, 200, 185), f(SITE, GLA_SCORPION, 204, 188).times(2)],
                route: WEST_ROAD,
            }],
        },
        Trigger {
            when: When::Every { from: 420 * S, every: 360 * S, times: 12, while_alive: Some(4) },
            then: &[Action::Spawn {
                forces: &[f(SITE, GLA_RPG, 300, 168).times(2), f(SITE, GLA_REBEL, 296, 166).times(3)],
                route: BY_THE_FIELDS,
            }],
        },
        Trigger {
            when: When::Every { from: 720 * S, every: 240 * S, times: 12, while_alive: Some(1) },
            then: &[Action::Spawn { forces: &[f(SITE, GLA_TECHNICAL, 200, 185).times(4)], route: THROUGH_TOWN }],
        },
        Trigger {
            when: When::Every { from: 840 * S, every: 240 * S, times: 12, while_alive: Some(1) },
            then: &[Action::Spawn { forces: &[f(SITE, GLA_SCORPION, 200, 185).times(3)], route: WEST_ROAD }],
        },
        Trigger {
            when: When::At(1_200 * S),
            then: &[
                Action::Say("He's throwing everything at you now. I think he's packing."),
                Action::Wake { player: SITE, level: Easy },
            ],
        },
        Trigger {
            when: When::Every { from: 1_200 * S, every: 240 * S, times: 10, while_alive: Some(2) },
            then: &[Action::Spawn {
                forces: &[f(SITE, GLA_SCORPION, 282, 150).times(4), f(SITE, GLA_GUN_TRUCK, 286, 154).times(2)],
                route: BY_THE_FIELDS,
            }],
        },
        Trigger {
            when: When::Every { from: 1_320 * S, every: 240 * S, times: 10, while_alive: Some(1) },
            then: &[Action::Spawn {
                forces: &[f(SITE, GLA_SCORPION, 200, 185).times(2), f(SITE, GLA_GUN_TRUCK, 204, 188).times(2)],
                route: THROUGH_TOWN,
            }],
        },
        Trigger {
            when: When::Done(0),
            then: &[Action::Say(
                "The base is ours. He isn't in it, and neither is the key. The Director is writing a fax.",
            )],
        },
    ],
};

/// The four bases round the power station, in the corners of the valley.
const NORTH_WEST: u8 = 1;
const NORTH_EAST: u8 = 2;
const SOUTH_WEST: u8 = 3;
const SOUTH_EAST: u8 = 4;
/// Their ways to the reactor.
const FROM_NW: &[(i64, i64)] = &[(240, 300), (322, 312)];
const FROM_NE: &[(i64, i64)] = &[(350, 240), (350, 292)];
const FROM_SW: &[(i64, i64)] = &[(277, 405), (322, 330)];
const FROM_SE: &[(i64, i64)] = &[(400, 360), (352, 350)];

/// A power station in the middle of a valley with a base of the GLA in every corner: hold it without
/// a builder until the relief comes, then clear the valley.
/// Left out: the base one loses in the opening film, that the GLA takes the buildings where it can
/// (here it shoots at them), our people in the three listening posts, which are the GLA's here, and
/// what the original takes off the build lists.
pub(super) const NIGHT_SHIFT: Mission = Mission {
    key: "night-shift",
    campaign: Campaign::ZeroHour(Apa),
    name: "Night Shift",
    map: "zh:MD_CHI02",
    briefing: "Abu Discount got away from Stuttgart with the key to the cannon. Now he needs electricity for it. \
               The cannon used to run on this nuclear power station, until Germany shut it down, and he \
               means to switch it on again. The reactor and the two bunkers with its fuel must stay in one \
               piece. We have a barracks, a few guns and nobody who can build, so make soldiers and \
               man the bunkers: he is coming from all four corners of the valley. After ten minutes the relief \
               flies in with a crane and tanks. Then drive him out. He has three listening posts at the edge \
               of the valley. Take one, and Captain Rui knows where to drop her bombs.",
    sides: &[
        Side { faction: Apa, credits: 12_000, ai: Some(Easy), general: None, builds: None },
        Side { faction: Gla, credits: 30_000, ai: None, general: None, builds: None },
        Side { faction: Gla, credits: 30_000, ai: None, general: None, builds: None },
        Side { faction: Gla, credits: 30_000, ai: None, general: None, builds: None },
        Side { faction: Gla, credits: 30_000, ai: None, general: None, builds: None },
    ],
    forces: &[
        // What he is after.
        f(0, APA_POWER, 335, 306).tagged(1),
        f(0, APA_BUNKER, 348, 338).tagged(2),
        f(0, APA_BUNKER, 368, 318).tagged(3),
        f(0, APA_BARRACKS, 302, 293),
        f(0, APA_SUPPLY, 298, 329),
        f(0, APA_HARVESTER, 306, 344),
        f(0, APA_POWER, 325, 273),
        f(0, APA_POWER, 319, 287),
        f(0, APA_BUNKER, 336, 261),
        f(0, APA_BUNKER, 336, 364),
        f(0, APA_BUNKER, 292, 313),
        f(0, APA_GATLING_TURRET, 311, 267),
        f(0, APA_GATLING_TURRET, 372, 348),
        f(0, APA_GATLING_TURRET, 372, 292),
        f(0, APA_GATLING_TURRET, 294, 350),
        f(0, APA_RED_GUARD, 349, 311).times(4),
        f(0, APA_TANK_HUNTER, 349, 320).times(6),
        f(0, APA_DRAGON, 349, 359),
        f(0, APA_DRAGON, 303, 312),
        f(0, APA_DRAGON, 305, 275),
        f(0, APA_GATLING, 318, 328),
        f(0, APA_GATLING, 375, 335),
        f(0, APA_GATLING, 356, 308),
        f(0, APA_SUNSTORM, 316, 303),
        f(0, APA_SUNSTORM, 362, 333),
        f(0, APA_TROOP_CARRIER, 309, 278),
        // The guards on the two hills.
        f(0, APA_RED_GUARD, 318, 230).times(4),
        f(0, APA_TANK_HUNTER, 320, 240).times(2),
        f(0, APA_SUNSTORM, 318, 236),
        f(0, APA_RED_GUARD, 277, 385).times(4),
        f(0, APA_TANK_HUNTER, 283, 383).times(2),
        f(0, APA_SUNSTORM, 277, 389),
        // The base in the north-west.
        f(NORTH_WEST, GLA_CC, 58, 85),
        f(NORTH_WEST, GLA_STASH, 21, 71),
        f(NORTH_WEST, GLA_BARRACKS, 83, 50),
        f(NORTH_WEST, GLA_FACTORY, 44, 114).tagged(11),
        f(NORTH_WEST, GLA_TUNNEL, 83, 108),
        f(NORTH_WEST, GLA_TUNNEL, 146, 57),
        f(NORTH_WEST, GLA_ROCKET_SITE, 148, 92),
        f(NORTH_WEST, GLA_TECHNICAL, 104, 127).times(2).guard(area(104, 127, 25)),
        f(NORTH_WEST, GLA_SCORPION, 71, 152).times(3).guard(area(71, 152, 25)),
        f(NORTH_WEST, GLA_RPG, 68, 62).times(3).guard(area(70, 60, 20)),
        // In the north-east.
        f(NORTH_EAST, GLA_CC, 524, 22),
        f(NORTH_EAST, GLA_STASH, 522, 93),
        f(NORTH_EAST, GLA_BARRACKS, 487, 23),
        f(NORTH_EAST, GLA_FACTORY, 535, 58).tagged(12),
        f(NORTH_EAST, GLA_TUNNEL, 500, 57),
        f(NORTH_EAST, GLA_TUNNEL, 453, 43),
        f(NORTH_EAST, GLA_ROCKET_SITE, 477, 110),
        f(NORTH_EAST, GLA_REBEL, 482, 75).times(3).guard(area(482, 75, 25)),
        f(NORTH_EAST, GLA_RPG, 490, 80).times(3).guard(area(490, 80, 25)),
        f(NORTH_EAST, GLA_GUN_TRUCK, 505, 78).times(2).guard(area(505, 78, 25)),
        // In the south-west.
        f(SOUTH_WEST, GLA_CC, 160, 508),
        f(SOUTH_WEST, GLA_STASH, 181, 533),
        f(SOUTH_WEST, GLA_BARRACKS, 146, 458),
        f(SOUTH_WEST, GLA_FACTORY, 124, 482).tagged(13),
        f(SOUTH_WEST, GLA_TUNNEL, 168, 478),
        f(SOUTH_WEST, GLA_TUNNEL, 233, 461),
        f(SOUTH_WEST, GLA_ROCKET_SITE, 203, 465),
        f(SOUTH_WEST, GLA_TECHNICAL, 189, 485).times(2).guard(area(189, 485, 25)),
        f(SOUTH_WEST, GLA_SCORPION, 195, 499).times(2).guard(area(195, 500, 25)),
        f(SOUTH_WEST, GLA_RPG, 180, 500).times(3).guard(area(180, 500, 20)),
        // In the south-east.
        f(SOUTH_EAST, GLA_CC, 527, 499),
        f(SOUTH_EAST, GLA_STASH, 572, 544),
        f(SOUTH_EAST, GLA_BARRACKS, 491, 488),
        f(SOUTH_EAST, GLA_FACTORY, 540, 537).tagged(14),
        f(SOUTH_EAST, GLA_TUNNEL, 506, 524),
        f(SOUTH_EAST, GLA_TUNNEL, 485, 403),
        f(SOUTH_EAST, GLA_ROCKET_SITE, 463, 437),
        f(SOUTH_EAST, GLA_ROCKET_SITE, 460, 483),
        f(SOUTH_EAST, GLA_SHRAPNEL_TANK, 505, 544).guard(area(505, 544, 25)),
        f(SOUTH_EAST, GLA_SCORPION, 498, 505).times(2).guard(area(500, 505, 25)),
        f(SOUTH_EAST, GLA_RPG, 510, 480).times(3).guard(area(510, 480, 20)),
        // His listening posts.
        f(NORTH_WEST, GLA_TECHNICAL, 30, 296).times(2).guard(area(30, 300, 20)),
        f(NORTH_WEST, GLA_REBEL, 24, 304).times(5).guard(area(24, 304, 20)),
        f(NORTH_WEST, GLA_RADAR_VAN, 18, 302),
        f(SOUTH_EAST, GLA_MOBILE_CHEMIST, 562, 368).guard(area(564, 372, 20)),
        f(SOUTH_EAST, GLA_GUN_TRUCK, 556, 376).guard(area(564, 372, 20)),
        f(SOUTH_EAST, GLA_CYCLE, 560, 384).times(3).guard(area(564, 372, 20)),
        f(SOUTH_EAST, GLA_RADAR_VAN, 568, 380),
        f(SOUTH_WEST, GLA_MOBILE_CHEMIST, 50, 550).guard(area(55, 545, 20)),
        f(SOUTH_WEST, GLA_GUN_TRUCK, 56, 556).guard(area(55, 545, 20)),
        f(SOUTH_WEST, GLA_RADAR_VAN, 62, 545),
        // Bombs under the roads.
        f(NORTH_WEST, GLA_DEMO_TRAP, 201, 120),
        f(NORTH_WEST, GLA_DEMO_TRAP, 194, 162),
        f(NORTH_WEST, GLA_DEMO_TRAP, 108, 277),
        f(NORTH_WEST, GLA_DEMO_TRAP, 115, 308),
        f(SOUTH_WEST, GLA_DEMO_TRAP, 209, 439),
        f(SOUTH_WEST, GLA_DEMO_TRAP, 227, 453),
        f(SOUTH_WEST, GLA_DEMO_TRAP, 275, 481),
        f(SOUTH_WEST, GLA_DEMO_TRAP, 262, 552),
        f(SOUTH_WEST, GLA_DEMO_TRAP, 298, 570),
        f(SOUTH_EAST, GLA_DEMO_TRAP, 416, 491),
        f(SOUTH_EAST, GLA_DEMO_TRAP, 448, 540),
    ],
    objectives: &[
        Objective {
            text: "Hold the power station for ten minutes, until the relief lands.",
            goal: Goal::Survive { ticks: 600 * S },
        },
        Objective { text: "The reactor must not be destroyed.", goal: Goal::Protect { tag: 1 } },
        Objective { text: "Nor the bunker south of it.", goal: Goal::Protect { tag: 2 } },
        Objective { text: "Nor the one to the east.", goal: Goal::Protect { tag: 3 } },
        Objective {
            text: "Destroy the base in the north-west.",
            goal: Goal::DestroyAll { owner: NORTH_WEST, what: What::Buildings },
        },
        Objective {
            text: "Destroy the base in the north-east.",
            goal: Goal::DestroyAll { owner: NORTH_EAST, what: What::Buildings },
        },
        Objective {
            text: "Destroy the base in the south-west.",
            goal: Goal::DestroyAll { owner: SOUTH_WEST, what: What::Buildings },
        },
        Objective {
            text: "Destroy the base in the south-east.",
            goal: Goal::DestroyAll { owner: SOUTH_EAST, what: What::Buildings },
        },
    ],
    triggers: &[
        Trigger {
            when: When::At(4 * S),
            then: &[Action::Say(
                "He wants that reactor running, Commander. Train soldiers, and put them in the bunkers.",
            )],
        },
        // The first four minutes: a few at a time, from every corner.
        Trigger {
            when: When::At(50 * S),
            then: &[
                Action::Say(
                    "Here they come, from the north-west. That was quick, he must have had the engine running.",
                ),
                Action::Spawn {
                    forces: &[
                        f(NORTH_WEST, GLA_REBEL, 190, 290).times(2),
                        f(NORTH_WEST, GLA_TERRORIST, 194, 294).times(2),
                    ],
                    route: FROM_NW,
                },
            ],
        },
        Trigger {
            when: When::At(90 * S),
            then: &[Action::Spawn { forces: &[f(SOUTH_WEST, GLA_REBEL, 240, 440).times(5)], route: FROM_SW }],
        },
        Trigger {
            when: When::At(135 * S),
            then: &[Action::Spawn {
                forces: &[f(NORTH_EAST, GLA_SCORPION, 430, 130).times(2), f(NORTH_EAST, GLA_RPG, 436, 134).times(2)],
                route: FROM_NE,
            }],
        },
        Trigger {
            when: When::At(180 * S),
            then: &[
                Action::Say(
                    "There are three of his listening posts at the edge of the valley. Take one, and I know where to drop.",
                ),
                Action::Spawn {
                    forces: &[
                        f(SOUTH_EAST, GLA_TECHNICAL, 464, 410).times(2),
                        f(SOUTH_EAST, GLA_RPG, 464, 414).times(3),
                        f(SOUTH_EAST, GLA_TERRORIST, 468, 410).times(2),
                    ],
                    route: FROM_SE,
                },
            ],
        },
        // Then tanks.
        Trigger {
            when: When::At(240 * S),
            then: &[Action::Spawn {
                forces: &[f(NORTH_WEST, GLA_SCORPION, 190, 290).times(3), f(NORTH_WEST, GLA_SHRAPNEL_TANK, 196, 296)],
                route: FROM_NW,
            }],
        },
        Trigger {
            when: When::At(285 * S),
            then: &[Action::Spawn {
                forces: &[
                    f(SOUTH_WEST, GLA_TECHNICAL, 240, 440).times(2),
                    f(SOUTH_WEST, GLA_REBEL, 246, 444).times(4),
                    f(SOUTH_WEST, GLA_TERRORIST, 234, 444).times(3),
                ],
                route: FROM_SW,
            }],
        },
        Trigger {
            when: When::At(300 * S),
            then: &[Action::Say("Five minutes left. The relief is in the air, and the coffee is cold.")],
        },
        Trigger {
            when: When::At(335 * S),
            then: &[Action::Spawn { forces: &[f(NORTH_EAST, GLA_CYCLE, 430, 130).times(6)], route: FROM_NE }],
        },
        Trigger {
            when: When::At(375 * S),
            then: &[Action::Spawn {
                forces: &[
                    f(SOUTH_EAST, GLA_MOBILE_CHEMIST, 464, 410),
                    f(SOUTH_EAST, GLA_TECHNICAL, 464, 414),
                    f(SOUTH_EAST, GLA_REBEL, 468, 410).times(4),
                ],
                route: FROM_SE,
            }],
        },
        // And in the last minutes everything that drives.
        Trigger {
            when: When::At(430 * S),
            then: &[
                Action::Say("He is losing patience. Both hills, hold on."),
                Action::Spawn {
                    forces: &[
                        f(NORTH_WEST, GLA_SCORPION, 190, 290).times(4),
                        f(NORTH_WEST, GLA_SHRAPNEL_TANK, 196, 296).times(2),
                    ],
                    route: FROM_NW,
                },
            ],
        },
        Trigger {
            when: When::At(475 * S),
            then: &[Action::Spawn {
                forces: &[
                    f(NORTH_EAST, GLA_MOBILE_CHEMIST, 430, 130).times(2),
                    f(NORTH_EAST, GLA_TECHNICAL, 436, 134),
                    f(NORTH_EAST, GLA_GUN_TRUCK, 440, 130),
                ],
                route: FROM_NE,
            }],
        },
        Trigger {
            when: When::At(520 * S),
            then: &[Action::Spawn {
                forces: &[
                    f(SOUTH_WEST, GLA_TECHNICAL, 240, 440).times(3),
                    f(SOUTH_WEST, GLA_GUN_TRUCK, 244, 445).times(2),
                ],
                route: FROM_SW,
            }],
        },
        Trigger {
            when: When::At(560 * S),
            then: &[Action::Spawn {
                forces: &[f(SOUTH_EAST, GLA_RPG, 464, 413).times(5), f(SOUTH_EAST, GLA_REBEL, 466, 414).times(5)],
                route: FROM_SE,
            }],
        },
        Trigger {
            when: When::At(455 * S),
            then: &[Action::Spawn {
                forces: &[f(SOUTH_WEST, GLA_SCORPION, 240, 440).times(3), f(SOUTH_WEST, GLA_SHRAPNEL_TANK, 246, 444)],
                route: FROM_SW,
            }],
        },
        Trigger {
            when: When::At(500 * S),
            then: &[
                Action::Say("Two lorries full of explosives from the north-west. Shoot them before they park."),
                Action::Spawn { forces: &[f(NORTH_WEST, GLA_BOMB_TRUCK, 190, 290).times(2)], route: FROM_NW },
            ],
        },
        Trigger {
            when: When::At(545 * S),
            then: &[Action::Spawn {
                forces: &[
                    f(NORTH_EAST, GLA_SCORPION, 430, 130).times(4),
                    f(NORTH_EAST, GLA_SHRAPNEL_TANK, 440, 134).times(2),
                ],
                route: FROM_NE,
            }],
        },
        // From here on each of them builds and attacks for itself, one after the other.
        Trigger { when: When::At(840 * S), then: &[Action::Wake { player: SOUTH_WEST, level: Normal }] },
        Trigger { when: When::At(960 * S), then: &[Action::Wake { player: NORTH_WEST, level: Normal }] },
        Trigger { when: When::At(1_140 * S), then: &[Action::Wake { player: NORTH_EAST, level: Normal }] },
        Trigger { when: When::At(1_380 * S), then: &[Action::Wake { player: SOUTH_EAST, level: Normal }] },
        Trigger {
            when: When::Done(0),
            then: &[
                Action::Say(
                    "The relief has landed: four tanks, a crane, and somebody brought breakfast. Now it's our turn.",
                ),
                Action::Spawn {
                    forces: &[
                        f(0, APA_CRANE, 333, 400).times(2),
                        f(0, APA_WARLORD, 322, 408).times(4),
                        f(0, APA_TANK_HUNTER, 333, 414).times(5),
                        f(0, APA_GATLING, 344, 408).times(2),
                        f(0, APA_DRAGON, 352, 404),
                        f(0, APA_TRANSPORT, 333, 424).times(3),
                    ],
                    route: &[],
                },
            ],
        },
        // Whoever takes a listening post tells the bombers where the nearest base is.
        Trigger {
            when: When::Held(area(13, 306, 8)),
            then: &[
                Action::Say(
                    "I can hear every word he says. The north-west is getting a visit, keep your people out of there.",
                ),
                Action::Strike { power: "Carpet Bombing", at: (62, 88) },
            ],
        },
        Trigger {
            when: When::Held(area(574, 378, 8)),
            then: &[
                Action::Say("That's their radio. Bombs away on the south-east."),
                Action::Strike { power: "Carpet Bombing", at: (530, 505) },
            ],
        },
        Trigger {
            when: When::Held(area(69, 542, 8)),
            then: &[
                Action::Say("Got them. The south-west, and mind your ears."),
                Action::Strike { power: "Carpet Bombing", at: (160, 500) },
            ],
        },
        // He doesn't give up so soon: what each base still sends, as long as it has a factory.
        Trigger {
            when: When::Every { from: 750 * S, every: 300 * S, times: 8, while_alive: Some(13) },
            then: &[Action::Spawn {
                forces: &[
                    f(SOUTH_WEST, GLA_SCORPION, 240, 440).times(3),
                    f(SOUTH_WEST, GLA_TECHNICAL, 244, 445).times(2),
                ],
                route: FROM_SW,
            }],
        },
        Trigger {
            when: When::Every { from: 840 * S, every: 300 * S, times: 8, while_alive: Some(11) },
            then: &[Action::Spawn {
                forces: &[f(NORTH_WEST, GLA_SCORPION, 190, 290).times(4), f(NORTH_WEST, GLA_ROCKET_BUGGY, 196, 296)],
                route: FROM_NW,
            }],
        },
        Trigger {
            when: When::Every { from: 930 * S, every: 300 * S, times: 8, while_alive: Some(12) },
            then: &[Action::Spawn {
                forces: &[f(NORTH_EAST, GLA_CYCLE, 430, 130).times(4), f(NORTH_EAST, GLA_GUN_TRUCK, 438, 134).times(2)],
                route: FROM_NE,
            }],
        },
        Trigger {
            when: When::Every { from: 1_020 * S, every: 300 * S, times: 8, while_alive: Some(14) },
            then: &[Action::Spawn {
                forces: &[
                    f(SOUTH_EAST, GLA_SHRAPNEL_TANK, 464, 410).times(2),
                    f(SOUTH_EAST, GLA_SCORPION, 466, 414).times(3),
                ],
                route: FROM_SE,
            }],
        },
    ],
};

/// The ways into Coburg and to the camp in the south-west of it: round the east and along the south
/// road, straight through the middle, and down the west side.
const ROUND_THE_EAST: &[(i64, i64)] = &[
    (468, 265),
    (472, 310),
    (460, 358),
    (482, 406),
    (476, 467),
    (432, 496),
    (380, 492),
    (273, 483),
    (224, 483),
    (120, 445),
];
const THROUGH_COBURG: &[(i64, i64)] =
    &[(184, 165), (242, 238), (226, 314), (181, 358), (142, 376), (120, 439), (85, 462)];
const DOWN_THE_WEST: &[(i64, i64)] = &[(184, 165), (129, 221), (122, 280), (99, 376), (102, 406), (85, 455)];

/// What his tanks drive round in the town.
const PARK_ROUND: &[(i64, i64)] = &[(344, 328), (342, 362), (337, 345), (392, 389), (398, 330), (409, 345)];
const MARKET_ROUND: &[(i64, i64)] = &[(285, 441), (270, 421), (289, 387), (329, 388), (342, 417), (318, 437)];
const OLD_TOWN_ROUND: &[(i64, i64)] = &[(252, 317), (219, 298), (210, 262), (249, 223), (251, 262), (288, 282)];
const EAST_END_ROUND: &[(i64, i64)] =
    &[(458, 230), (491, 241), (491, 290), (465, 341), (439, 336), (443, 295), (435, 266)];

/// What comes round the east: near the crossing his tanks come over.
const CROSSING: (i64, i64) = (464, 217);

/// Zero Hour's Coburg: a town full of hidden rocket sites, six statues, and an opinion of us that
/// falls by itself until they are gone. Left out: a rocket site right before our camp, that the
/// sixth statue counts as well, that Normal has no explosives under the streets and the other money
/// of Easy and Hard, his riflemen in the houses, who stand before them, and his cannon shelling
/// whatever house we hold.
pub(super) const BUST: Mission = Mission {
    key: "bust",
    campaign: Campaign::ZeroHour(Apa),
    name: "Bust",
    map: "zh:MD_CHI03",
    briefing: "The reactor stays off, so Abu Discount wants generators, and those cost money. He gets it from \
               Coburg. He has told the town that he already has the cannon and will fire it at anybody who \
               doesn't pay. They believe him, they have put up five statues of him, and by fax they have asked us to leave. \
               Their opinion of us falls by the minute, and if it gets to zero we have to go. Every statue you \
               pull down shows them that he can't do a thing about it. A Feed Tower helps too, once. Watch the \
               squares: his rocket sites there are under nets, and only a listening post can see them. With \
               the last one gone, take his base north of the river. He keeps a sixth statue there, for himself.",
    sides: &[
        Side { faction: Apa, credits: 15_000, ai: Some(Easy), general: None, builds: None },
        Side { faction: Gla, credits: 0, ai: None, general: None, builds: None },
        Side { faction: Gla, credits: 8_000, ai: None, general: None, builds: None },
    ],
    forces: &[
        f(0, APA_CC, 51, 476),
        f(0, APA_CRANE, 69, 490),
        f(0, APA_CRANE, 69, 498),
        f(0, APA_WARLORD, 81, 428).times(5),
        f(0, APA_GATLING, 92, 443).times(3),
        f(0, APA_LISTENING_POST, 85, 458),
        f(0, APA_LISTENING_POST, 85, 468),
        f(0, APA_SABOTEUR, 62, 499).times(3),
        // Abu Discount, five times.
        f(TOWN, GLA_STATUE, 167, 351).tagged(1),
        f(TOWN, GLA_STATUE, 298, 427).tagged(1),
        f(TOWN, GLA_STATUE, 392, 370).tagged(1),
        f(TOWN, GLA_STATUE, 466, 304).tagged(1),
        f(TOWN, GLA_STATUE, 294, 304).tagged(1),
        // Rocket sites under nets.
        f(TOWN, GLA_ROCKET_SITE, 189, 369),
        f(TOWN, GLA_ROCKET_SITE, 135, 357),
        f(TOWN, GLA_ROCKET_SITE, 253, 432),
        f(TOWN, GLA_ROCKET_SITE, 299, 392),
        f(TOWN, GLA_ROCKET_SITE, 297, 343),
        f(TOWN, GLA_ROCKET_SITE, 364, 363),
        f(TOWN, GLA_ROCKET_SITE, 325, 292),
        f(TOWN, GLA_ROCKET_SITE, 286, 271),
        f(TOWN, GLA_ROCKET_SITE, 398, 343),
        f(TOWN, GLA_ROCKET_SITE, 433, 290),
        f(TOWN, GLA_ROCKET_SITE, 469, 326),
        f(TOWN, GLA_ROCKET_SITE, 495, 275),
        // Tunnels at the edges of it.
        f(TOWN, GLA_TUNNEL, 93, 181),
        f(TOWN, GLA_TUNNEL, 99, 323),
        f(TOWN, GLA_TUNNEL, 486, 418),
        // Who drives round in it.
        f(TOWN, GLA_SCORPION, 365, 390).patrol(PARK_ROUND),
        f(TOWN, GLA_CYCLE, 371, 396).times(2).patrol(PARK_ROUND),
        f(TOWN, GLA_SCORPION, 307, 440).times(3).patrol(MARKET_ROUND),
        f(TOWN, GLA_ARTILLERY, 318, 437),
        f(TOWN, GLA_SCORPION, 249, 316).patrol(OLD_TOWN_ROUND),
        f(TOWN, GLA_GUN_TRUCK, 256, 322).patrol(OLD_TOWN_ROUND),
        f(TOWN, GLA_MOBILE_CHEMIST, 259, 221).times(2).guard(area(259, 221, 25)),
        f(TOWN, GLA_ARTILLERY, 488, 302),
        f(TOWN, GLA_ARTILLERY, 360, 221),
        f(TOWN, GLA_SCORPION, 477, 232).times(2).patrol(EAST_END_ROUND),
        f(TOWN, GLA_REBEL, 262, 421).times(3).guard(area(262, 421, 20)),
        f(TOWN, GLA_REBEL, 286, 410).times(4).guard(area(286, 410, 20)),
        f(TOWN, GLA_REBEL, 255, 374).times(3).guard(area(255, 374, 20)),
        f(TOWN, GLA_REBEL, 169, 307).times(3).guard(area(169, 307, 20)),
        f(TOWN, GLA_REBEL, 286, 245).times(3).guard(area(286, 245, 20)),
        f(TOWN, GLA_REBEL, 314, 381).times(3).guard(area(314, 381, 20)),
        f(TOWN, GLA_REBEL, 426, 363).times(3).guard(area(426, 363, 20)),
        f(TOWN, GLA_REBEL, 489, 456).times(3).guard(area(489, 456, 20)),
        f(TOWN, GLA_DEMO_TRAP, 112, 463),
        f(TOWN, GLA_DEMO_TRAP, 199, 470),
        // The base north of the river: barracks in the west, the rest in the east.
        f(SITE, GLA_CC, 462, 43),
        f(SITE, GLA_STASH, 398, 43),
        f(SITE, GLA_TECH_LAB, 434, 45),
        f(SITE, GLA_BLACK_MARKET, 504, 46),
        f(SITE, GLA_FACTORY, 416, 63).tagged(2),
        f(SITE, GLA_FACTORY, 381, 64),
        f(SITE, GLA_FACTORY, 143, 39).tagged(3),
        f(SITE, GLA_FACTORY, 498, 132).tagged(4),
        f(SITE, GLA_BARRACKS, 191, 63),
        f(SITE, GLA_BARRACKS, 122, 50),
        f(SITE, GLA_TUNNEL, 415, 42),
        f(SITE, GLA_STATUE, 304, 50),
        f(SITE, GLA_ROCKET_SITE, 381, 108),
        f(SITE, GLA_ROCKET_SITE, 408, 88),
        f(SITE, GLA_ROCKET_SITE, 470, 84),
        f(SITE, GLA_ROCKET_SITE, 478, 62),
        f(SITE, GLA_ROCKET_SITE, 438, 132),
        f(SITE, GLA_ROCKET_SITE, 476, 128),
        f(SITE, GLA_ROCKET_SITE, 195, 95),
        f(SITE, GLA_ROCKET_SITE, 238, 94),
        f(SITE, GLA_ROCKET_SITE, 141, 73),
        f(SITE, GLA_ROCKET_SITE, 157, 99),
        f(SITE, GLA_WORKER, 456, 121).times(3),
        f(SITE, GLA_SCORPION, 318, 98).times(3).guard(area(318, 98, 30)),
        f(SITE, GLA_MOBILE_CHEMIST, 330, 100).times(2).guard(area(318, 98, 30)),
        f(SITE, GLA_SCORPION, 308, 86).times(2).guard(area(308, 86, 30)),
        f(SITE, GLA_SHRAPNEL_TANK, 300, 90).guard(area(308, 86, 30)),
        f(SITE, GLA_TECHNICAL, 312, 76).times(3).guard(area(308, 86, 30)),
        f(SITE, GLA_RPG, 276, 73).times(2).guard(area(285, 76, 25)),
        f(SITE, GLA_RPG, 332, 84).times(2).guard(area(331, 84, 25)),
        f(SITE, GLA_REBEL, 294, 82).times(4).guard(area(294, 82, 25)),
        f(SITE, GLA_RPG, 433, 62).times(2).guard(area(430, 59, 25)),
        f(SITE, GLA_GUN_TRUCK, 449, 90).times(2).guard(area(450, 90, 30)),
    ],
    objectives: &[
        Objective {
            text: "Pull down the five statues of Abu Discount in the town.",
            goal: Goal::DestroyEach { tag: 1 },
        },
        Objective {
            text: "Until then Coburg's opinion of us must not fall to zero.",
            goal: Goal::Opinion { statues: 1, tower: APA_TOWER },
        },
        Objective {
            text: "Destroy his base north of the river.",
            goal: Goal::DestroyAll { owner: SITE, what: What::Buildings },
        },
    ],
    triggers: &[
        Trigger {
            when: When::At(0),
            then: &[
                Action::Upgrade { player: TOWN, name: "Camouflage Netting" },
                Action::Upgrade { player: SITE, name: "Camouflage Netting" },
            ],
        },
        Trigger {
            when: When::At(4 * S),
            then: &[Action::Say(
                "The first statue is in the square east of you. Send a listening post along, his rocket sites are under nets.",
            )],
        },
        Trigger {
            when: When::Fallen { tag: 1, n: 1 },
            then: &[Action::Say("One down. People are filming it, and nobody has been shelled. That helps.")],
        },
        Trigger {
            when: When::Disliked(25),
            then: &[Action::Say(
                "Another fax from Coburg, and it's not a nice one. Pull down a statue, or put up a Feed Tower.",
            )],
        },
        Trigger {
            when: When::Disliked(10),
            then: &[Action::Say("They're about to throw us out. We need a statue on the ground, and now.")],
        },
        // The more of it we have, the more he sends round the town.
        Trigger {
            when: When::Fallen { tag: 1, n: 2 },
            then: &[
                Action::Say("He has noticed. Four of his trucks are coming round the east side."),
                Action::Spawn {
                    forces: &[f(SITE, GLA_TECHNICAL, CROSSING.0, CROSSING.1).times(4)],
                    route: ROUND_THE_EAST,
                },
            ],
        },
        Trigger {
            when: When::Fallen { tag: 1, n: 3 },
            then: &[
                Action::Say("Two left. In the town hall they've started to take his picture down."),
                Action::Spawn {
                    forces: &[
                        f(SITE, GLA_GUN_TRUCK, CROSSING.0, CROSSING.1).times(2),
                        f(SITE, GLA_SCORPION, 470, 225).times(2),
                        f(SITE, GLA_ARTILLERY, 458, 210),
                    ],
                    route: ROUND_THE_EAST,
                },
                Action::Spawn {
                    forces: &[f(SITE, GLA_MOBILE_CHEMIST, 424, 221)],
                    route: &[(371, 397), (306, 418), (218, 414), (162, 377)],
                },
            ],
        },
        Trigger {
            when: When::Fallen { tag: 1, n: 4 },
            then: &[
                Action::Say("Coburg has stopped paying him. They've sent some of it to you instead."),
                Action::Credits { player: 0, amount: 5_000 },
                Action::Spawn { forces: &[f(SITE, GLA_CYCLE, CROSSING.0, CROSSING.1).times(7)], route: ROUND_THE_EAST },
                Action::Spawn {
                    forces: &[f(SITE, GLA_SCORPION, 210, 100).times(4), f(SITE, GLA_GUN_TRUCK, 200, 110).times(2)],
                    route: THROUGH_COBURG,
                },
            ],
        },
        Trigger {
            when: When::Done(0),
            then: &[
                Action::Say(
                    "That was the last of him in Coburg. They'd like us to stay after all. Now his base, all of it.",
                ),
                Action::Spawn {
                    forces: &[
                        f(SITE, GLA_SCORPION, CROSSING.0, CROSSING.1).times(4),
                        f(SITE, GLA_CYCLE, 470, 225).times(4),
                        f(SITE, GLA_GUN_TRUCK, 458, 210).times(2),
                    ],
                    route: ROUND_THE_EAST,
                },
            ],
        },
        // Riflemen out of nowhere, behind the camp.
        Trigger {
            when: When::At(270 * S),
            then: &[
                Action::Say("Riflemen in the wood behind your camp. They must have been there all night."),
                Action::Spawn { forces: &[f(SITE, GLA_REBEL, 147, 510).times(8)], route: &[(90, 490)] },
            ],
        },
        Trigger {
            when: When::At(1_500 * S),
            then: &[Action::Spawn { forces: &[f(SITE, GLA_REBEL, 38, 436).times(12)], route: &[(60, 460)] }],
        },
        // His buggy, which shoots and is gone.
        Trigger {
            when: When::Every { from: 300 * S, every: 240 * S, times: 10, while_alive: Some(4) },
            then: &[Action::Spawn {
                forces: &[f(SITE, GLA_ROCKET_BUGGY, CROSSING.0, CROSSING.1)],
                route: ROUND_THE_EAST,
            }],
        },
        // A truck full of people from the western half.
        Trigger {
            when: When::Every { from: 840 * S, every: 150 * S, times: 10, while_alive: Some(3) },
            then: &[Action::Spawn {
                forces: &[
                    f(SITE, GLA_TECHNICAL, 196, 185),
                    f(SITE, GLA_TERRORIST, 200, 180).times(2),
                    f(SITE, GLA_REBEL, 192, 180).times(3),
                ],
                route: DOWN_THE_WEST,
            }],
        },
        Trigger {
            when: When::Every { from: 960 * S, every: 300 * S, times: 8, while_alive: Some(2) },
            then: &[Action::Spawn {
                forces: &[f(SITE, GLA_SCORPION, 210, 100).times(3), f(SITE, GLA_SHRAPNEL_TANK, 200, 110)],
                route: THROUGH_COBURG,
            }],
        },
        Trigger { when: When::After { done: 0, ticks: 240 * S }, then: &[Action::Wake { player: SITE, level: Easy }] },
    ],
};

/// The roads the six convoys take, each from where it comes in to where it must not get out.
const FIRST: &[(i64, i64)] =
    &[(38, 571), (61, 551), (84, 513), (119, 455), (217, 368), (309, 299), (328, 261), (356, 199)];
const FIRST_TANKS: &[(i64, i64)] = &[
    (37, 568),
    (60, 548),
    (82, 511),
    (116, 453),
    (184, 395),
    (235, 357),
    (275, 331),
    (312, 302),
    (342, 238),
    (362, 197),
];
const SECOND: &[(i64, i64)] = &[
    (245, 825),
    (255, 812),
    (270, 769),
    (282, 724),
    (266, 659),
    (304, 615),
    (374, 546),
    (404, 506),
    (450, 443),
    (479, 402),
    (596, 257),
];
const SECOND_LORRIES: &[(i64, i64)] = &[
    (241, 824),
    (253, 810),
    (267, 770),
    (277, 723),
    (274, 652),
    (306, 610),
    (350, 563),
    (408, 496),
    (455, 430),
    (488, 383),
    (524, 340),
    (567, 285),
];
const THIRD: &[(i64, i64)] = &[
    (23, 780),
    (56, 758),
    (113, 682),
    (147, 695),
    (202, 686),
    (250, 674),
    (289, 632),
    (377, 635),
    (449, 682),
    (496, 658),
    (544, 628),
];
const FOURTH: &[(i64, i64)] =
    &[(452, 818), (446, 751), (393, 696), (400, 640), (396, 540), (432, 473), (462, 436), (499, 384), (571, 298)];
const FIFTH: &[(i64, i64)] = &[
    (56, 758),
    (116, 683),
    (148, 697),
    (189, 691),
    (253, 675),
    (316, 605),
    (358, 559),
    (394, 518),
    (440, 458),
    (481, 404),
    (559, 303),
    (603, 247),
];
const SIXTH_WEST: &[(i64, i64)] = &[
    (19, 651),
    (50, 659),
    (100, 664),
    (141, 633),
    (147, 600),
    (146, 555),
    (142, 466),
    (147, 428),
    (190, 392),
    (274, 326),
    (314, 295),
    (326, 267),
    (347, 223),
];
const SIXTH_SOUTH: &[(i64, i64)] = &[
    (246, 826),
    (259, 810),
    (280, 747),
    (264, 679),
    (277, 639),
    (351, 563),
    (351, 503),
    (373, 450),
    (367, 389),
    (337, 340),
    (334, 287),
    (366, 190),
];

/// The ways out: two roads in the north, one in the east.
const WAYS_OUT: &[Area] = &[area(352, 211, 36), area(566, 300, 36), area(556, 385, 36), area(560, 620, 38)];

const fn c(def: g2_sim::DefId, x: i64, y: i64, count: u8, road: &'static [(i64, i64)]) -> Force {
    Force::new(TOWN, def, x, y).times(count).convoy(road)
}

/// Zero Hour's Halberstadt: a base in the west, and six convoys that want past it. Left out: his scud
/// storms far off, which shell the town, the refinery that closes the east road when it blows up, and
/// the other money of Easy and Hard. In the original any lorry will do; here one in each convoy has the
/// generator.
pub(super) const LEAVING_WITHOUT_PAYING: Mission = Mission {
    key: "leaving-without-paying",
    campaign: Campaign::ZeroHour(Apa),
    name: "Leaving Without Paying",
    map: "zh:MD_CHI04",
    briefing: "Abu Discount bought the generators before we got to his money. They are on lorries now, in six \
               convoys, and they pass Halberstadt on the way to Hamburg. One generator is enough for the \
               cannon, so none of them may get through. They come in from the south and the west and leave \
               by two roads in the north and one in the east. Your base lies in the west, on the first \
               road. Captain Rui hears the radios of five convoys and marks every vehicle for you. The sixth has \
               switched them off. Many of the lorries carry explosives, so shoot them from afar. In the town \
               and on the hills there are gun platforms that riflemen can take over.",
    sides: &[
        Side { faction: Apa, credits: 18_000, ai: Some(Easy), general: None, builds: None },
        Side { faction: Gla, credits: 0, ai: None, general: None, builds: None },
    ],
    forces: &[
        f(0, APA_CC, 68, 287),
        f(0, APA_AIRFIELD, 93, 312),
        f(0, APA_BARRACKS, 68, 330),
        f(0, APA_SUPPLY, 45, 355),
        f(0, APA_POWER, 52, 318),
        f(0, APA_POWER, 39, 310),
        f(0, APA_CRANE, 88, 283),
        f(0, APA_CRANE, 85, 273),
        f(0, APA_HARVESTER, 52, 372),
        f(0, APA_WARLORD, 120, 336).times(2),
        f(0, APA_GATLING, 103, 348).times(4),
        f(0, APA_HEAVY_TANK, 88, 339).times(2),
        f(0, APA_TRANSPORT, 118, 325).times(3),
        f(0, APA_SUNSTORM, 87, 356).times(3),
        f(0, APA_TROOP_CARRIER, 61, 346).times(2),
        f(0, APA_RED_GUARD, 75, 346).times(6),
    ],
    objectives: &[Objective {
        text: "Stop all six convoys. Not one vehicle may get out in the north or the east.",
        goal: Goal::Stop { owner: TOWN, exits: WAYS_OUT, after: 1_560 * S, radios: 1_330 * S },
    }],
    triggers: &[
        Trigger {
            when: When::At(0),
            then: &[
                Action::Upgrade { player: 0, name: "Capture Building" },
                Action::Upgrade { player: 0, name: "Neutron Shells" },
            ],
        },
        Trigger {
            when: When::At(10 * S),
            then: &[Action::Say(
                "All six of them have to come past us or round us. Put guns on the roads, and keep a few tanks that can move.",
            )],
        },
        Trigger {
            when: When::At(90 * S),
            then: &[Action::Say(
                "First convoy, from the south-west. It goes right past your base and out in the north.",
            )],
        },
        Trigger {
            when: When::At(110 * S),
            then: &[Action::Spawn {
                forces: &[c(GLA_BOMB_TRUCK, 10, 606, 2, FIRST), c(GLA_SCORPION, 18, 606, 3, FIRST)],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(125 * S),
            then: &[Action::Spawn {
                forces: &[c(GLA_BOMB_TRUCK, 10, 606, 2, FIRST), c(GLA_ARTILLERY, 18, 606, 1, FIRST)],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(130 * S),
            then: &[Action::Spawn { forces: &[c(GLA_SCORPION, 10, 606, 3, FIRST_TANKS)], route: &[] }],
        },
        Trigger {
            when: When::At(145 * S),
            then: &[Action::Spawn {
                forces: &[c(GLA_ARTILLERY, 10, 606, 2, FIRST), c(GLA_SCORPION, 18, 606, 2, FIRST)],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(165 * S),
            then: &[Action::Spawn {
                forces: &[c(GLA_GENERATOR, 10, 606, 1, FIRST), c(GLA_BOMB_TRUCK, 18, 606, 3, FIRST)],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(190 * S),
            then: &[Action::Spawn { forces: &[c(GLA_GUN_TRUCK, 10, 606, 4, FIRST_TANKS)], route: &[] }],
        },
        Trigger {
            when: When::At(215 * S),
            then: &[Action::Spawn {
                forces: &[c(GLA_TECHNICAL, 10, 606, 2, FIRST), c(GLA_ARTILLERY, 18, 606, 2, FIRST)],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(240 * S),
            then: &[Action::Spawn { forces: &[c(GLA_SHRAPNEL_TANK, 10, 606, 3, FIRST_TANKS)], route: &[] }],
        },
        Trigger {
            when: When::At(265 * S),
            then: &[Action::Spawn {
                forces: &[c(GLA_SCORPION, 10, 606, 2, FIRST), c(GLA_ARTILLERY, 18, 606, 2, FIRST)],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(290 * S),
            then: &[Action::Spawn { forces: &[c(GLA_BOMB_TRUCK, 10, 606, 4, FIRST)], route: &[] }],
        },
        Trigger {
            when: When::At(320 * S),
            then: &[Action::Spawn { forces: &[c(GLA_SCORPION, 10, 606, 4, FIRST_TANKS)], route: &[] }],
        },
        Trigger {
            when: When::At(410 * S),
            then: &[Action::Say("Second convoy, from the south, through the town and out in the north-east.")],
        },
        Trigger {
            when: When::At(430 * S),
            then: &[Action::Spawn {
                forces: &[
                    c(GLA_BOMB_TRUCK, 228, 824, 2, SECOND),
                    c(GLA_ARTILLERY, 236, 824, 2, SECOND),
                    c(GLA_SCORPION, 228, 824, 1, SECOND),
                ],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(455 * S),
            then: &[Action::Spawn { forces: &[c(GLA_BATTLE_BUS, 228, 824, 1, SECOND)], route: &[] }],
        },
        Trigger {
            when: When::At(480 * S),
            then: &[Action::Spawn {
                forces: &[
                    c(GLA_ARTILLERY, 228, 824, 2, SECOND),
                    c(GLA_GUN_TRUCK, 236, 824, 2, SECOND),
                    c(GLA_MOBILE_CHEMIST, 228, 824, 2, SECOND),
                ],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(505 * S),
            then: &[Action::Spawn {
                forces: &[
                    c(GLA_GENERATOR, 228, 824, 1, SECOND_LORRIES),
                    c(GLA_BOMB_TRUCK, 236, 824, 4, SECOND_LORRIES),
                ],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(530 * S),
            then: &[Action::Spawn { forces: &[c(GLA_TERRORIST, 228, 824, 3, SECOND_LORRIES)], route: &[] }],
        },
        Trigger {
            when: When::At(590 * S),
            then: &[Action::Say("Third one, from the far west. This one wants to go out in the east.")],
        },
        Trigger {
            when: When::At(610 * S),
            then: &[Action::Spawn { forces: &[c(GLA_GUN_TRUCK, 12, 786, 4, THIRD)], route: &[] }],
        },
        Trigger {
            when: When::At(650 * S),
            then: &[Action::Spawn { forces: &[c(GLA_SHRAPNEL_TANK, 12, 786, 2, THIRD)], route: &[] }],
        },
        Trigger {
            when: When::At(680 * S),
            then: &[Action::Spawn {
                forces: &[
                    c(GLA_GENERATOR, 12, 786, 1, THIRD),
                    c(GLA_ARTILLERY, 20, 786, 2, THIRD),
                    c(GLA_MOBILE_CHEMIST, 12, 786, 2, THIRD),
                ],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(710 * S),
            then: &[Action::Spawn { forces: &[c(GLA_GUN_TRUCK, 12, 786, 4, THIRD)], route: &[] }],
        },
        Trigger {
            when: When::At(740 * S),
            then: &[Action::Spawn {
                forces: &[c(GLA_TERRORIST, 12, 786, 2, THIRD), c(GLA_SCORPION, 20, 786, 3, THIRD)],
                route: &[],
            }],
        },
        Trigger { when: When::At(880 * S), then: &[Action::Say("Fourth convoy, from the south again. North-east.")] },
        Trigger {
            when: When::At(900 * S),
            then: &[Action::Spawn {
                forces: &[c(GLA_ARTILLERY, 450, 824, 3, FOURTH), c(GLA_GUN_TRUCK, 458, 824, 1, FOURTH)],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(930 * S),
            then: &[Action::Spawn {
                forces: &[c(GLA_MOBILE_CHEMIST, 450, 824, 2, FOURTH), c(GLA_GUN_TRUCK, 458, 824, 2, FOURTH)],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(960 * S),
            then: &[Action::Spawn { forces: &[c(GLA_GUN_TRUCK, 450, 824, 3, FOURTH)], route: &[] }],
        },
        Trigger {
            when: When::At(990 * S),
            then: &[Action::Spawn {
                forces: &[
                    c(GLA_GENERATOR, 450, 824, 1, FOURTH),
                    c(GLA_BOMB_TRUCK, 458, 824, 3, FOURTH),
                    c(GLA_ARTILLERY, 450, 824, 1, FOURTH),
                    c(GLA_GUN_TRUCK, 458, 824, 2, FOURTH),
                ],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(1025 * S),
            then: &[Action::Spawn {
                forces: &[c(GLA_BOMB_TRUCK, 450, 824, 1, FOURTH), c(GLA_CYCLE, 458, 824, 4, FOURTH)],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(1100 * S),
            then: &[Action::Say("Fifth, and it's the longest. They go through the town.")],
        },
        Trigger {
            when: When::At(1120 * S),
            then: &[Action::Spawn { forces: &[c(GLA_GUN_TRUCK, 12, 786, 3, FIFTH)], route: &[] }],
        },
        Trigger {
            when: When::At(1150 * S),
            then: &[Action::Spawn {
                forces: &[c(GLA_SHRAPNEL_TANK, 12, 786, 2, FIFTH), c(GLA_ARTILLERY, 20, 786, 1, FIFTH)],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(1185 * S),
            then: &[Action::Spawn {
                forces: &[
                    c(GLA_GENERATOR, 12, 786, 1, FIFTH),
                    c(GLA_BOMB_TRUCK, 20, 786, 3, FIFTH),
                    c(GLA_ARTILLERY, 12, 786, 1, FIFTH),
                    c(GLA_GUN_TRUCK, 20, 786, 3, FIFTH),
                ],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(1215 * S),
            then: &[Action::Spawn {
                forces: &[c(GLA_GUN_TRUCK, 12, 786, 5, FIFTH), c(GLA_CYCLE, 20, 786, 3, FIFTH)],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(1250 * S),
            then: &[Action::Spawn {
                forces: &[
                    c(GLA_BOMB_TRUCK, 12, 786, 2, FIFTH),
                    c(GLA_TERRORIST, 20, 786, 4, FIFTH),
                    c(GLA_RPG, 12, 786, 3, FIFTH),
                    c(GLA_SCORPION, 20, 786, 2, FIFTH),
                    c(GLA_GUN_TRUCK, 12, 786, 4, FIFTH),
                    c(GLA_ARTILLERY, 20, 786, 2, FIFTH),
                ],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(1330 * S),
            then: &[Action::Say(
                "The sixth has switched its radios off. From now on I can't tell you where they are. Watch every road.",
            )],
        },
        Trigger {
            when: When::At(1400 * S),
            then: &[Action::Say(
                "I have lorries on the south road and on the west road. One of them has a generator, and I can't tell you which.",
            )],
        },
        Trigger {
            when: When::At(1420 * S),
            then: &[Action::Spawn {
                forces: &[
                    c(GLA_GUN_TRUCK, 10, 606, 2, SIXTH_WEST),
                    c(GLA_SCORPION, 18, 606, 3, SIXTH_WEST),
                    c(GLA_MOBILE_CHEMIST, 10, 606, 2, SIXTH_WEST),
                ],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(1420 * S),
            then: &[Action::Spawn {
                forces: &[c(GLA_BOMB_TRUCK, 228, 824, 3, SIXTH_SOUTH), c(GLA_ROCKET_BUGGY, 236, 824, 2, SIXTH_SOUTH)],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(1450 * S),
            then: &[Action::Spawn {
                forces: &[
                    c(GLA_BOMB_TRUCK, 10, 606, 2, SIXTH_WEST),
                    c(GLA_SHRAPNEL_TANK, 18, 606, 4, SIXTH_WEST),
                    c(GLA_GUN_TRUCK, 10, 606, 2, SIXTH_WEST),
                ],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(1450 * S),
            then: &[Action::Spawn { forces: &[c(GLA_SCORPION, 228, 824, 3, SIXTH_SOUTH)], route: &[] }],
        },
        Trigger {
            when: When::At(1480 * S),
            then: &[Action::Spawn { forces: &[c(GLA_GUN_TRUCK, 10, 606, 4, SIXTH_WEST)], route: &[] }],
        },
        Trigger {
            when: When::At(1480 * S),
            then: &[Action::Spawn {
                forces: &[
                    c(GLA_MOBILE_CHEMIST, 228, 824, 2, SIXTH_SOUTH),
                    c(GLA_GUN_TRUCK, 236, 824, 2, SIXTH_SOUTH),
                    c(GLA_ARTILLERY, 228, 824, 2, SIXTH_SOUTH),
                ],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(1510 * S),
            then: &[Action::Spawn {
                forces: &[c(GLA_GENERATOR, 10, 606, 1, SIXTH_WEST), c(GLA_BOMB_TRUCK, 18, 606, 4, SIXTH_WEST)],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(1510 * S),
            then: &[Action::Spawn {
                forces: &[
                    c(GLA_BOMB_TRUCK, 228, 824, 2, SIXTH_SOUTH),
                    c(GLA_SCORPION, 236, 824, 2, SIXTH_SOUTH),
                    c(GLA_GUN_TRUCK, 228, 824, 2, SIXTH_SOUTH),
                ],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(1545 * S),
            then: &[Action::Spawn {
                forces: &[
                    c(GLA_BOMB_TRUCK, 10, 606, 2, SIXTH_WEST),
                    c(GLA_SCORPION, 18, 606, 2, SIXTH_WEST),
                    c(GLA_GUN_TRUCK, 10, 606, 3, SIXTH_WEST),
                    c(GLA_SHRAPNEL_TANK, 18, 606, 4, SIXTH_WEST),
                ],
                route: &[],
            }],
        },
        Trigger {
            when: When::At(1545 * S),
            then: &[Action::Spawn {
                forces: &[c(GLA_ROCKET_BUGGY, 228, 824, 2, SIXTH_SOUTH), c(GLA_BATTLE_BUS, 236, 824, 2, SIXTH_SOUTH)],
                route: &[],
            }],
        },
    ],
};

/// The EU, which keeps what it has and sends somebody now and then, and Abu Discount, who builds.
const EU: u8 = 1;
const SHOP: u8 = 2;

/// The ways from the EU's base to ours: over the bridge in the middle, and round by the south of it.
const OVER_THE_BRIDGE: &[(i64, i64)] = &[(221, 191), (277, 201), (309, 190), (376, 187), (427, 188), (509, 174)];
const ROUND_BY_THE_SOUTH: &[(i64, i64)] = &[
    (221, 191),
    (243, 260),
    (299, 320),
    (353, 331),
    (400, 368),
    (450, 405),
    (497, 411),
    (582, 375),
    (589, 317),
    (599, 272),
    (553, 216),
];

/// Zero Hour's Hamburg: the cannon in the north-west, Abu Discount in the south-west, and our base
/// across the river in the east. There the GLA already has the EU's base and the cannon never
/// fires; here the EU still has both, the cannon is on, and it stops when enough of the power
/// stations are gone. Left out: the prisoners in the EU's base, the empty base in the south-east
/// with nothing in it but traps, the other money and the extras of Easy, and the EU's bombs from the air.
pub(super) const HANDS_OFF: Mission = Mission {
    key: "hands-off",
    campaign: Campaign::ZeroHour(Apa),
    name: "Hands Off",
    map: "zh:MD_CHI05",
    briefing: "No generator got through, but the EU has saved Abu Discount the trouble: it has switched the cannon \
               on itself, to keep everybody away from it. Now it has power, and he still has the key. We have asked \
               the EU by fax to switch it off again, and by fax it has said no. So the cannon has to go. It \
               stands in the north-west and fires at whatever comes near. Destroy the power stations \
               around it, and the cannon stops, and so do the rocket turrets. Then destroy the cannon, and \
               then his base in the south-west. His snipers shoot the drivers of our vehicles. Keep riflemen \
               with your tanks, so that somebody can take over. The EU has lost a good many tanks that way, \
               and they are still standing about.",
    sides: &[
        Side { faction: Apa, credits: 15_000, ai: Some(Easy), general: None, builds: None },
        Side { faction: Eu, credits: 0, ai: None, general: None, builds: None },
        Side { faction: Gla, credits: 8_000, ai: None, general: None, builds: None },
    ],
    forces: &[
        f(0, APA_CC, 563, 146),
        f(0, APA_SUPPLY, 561, 86),
        f(0, APA_FACTORY, 590, 162),
        f(0, APA_BARRACKS, 534, 161),
        f(0, APA_POWER, 619, 134),
        f(0, APA_POWER, 600, 139),
        f(0, APA_CRANE, 579, 134),
        f(0, APA_CRANE, 543, 149),
        f(0, APA_CRANE, 569, 124),
        f(0, APA_WARLORD, 556, 175),
        f(0, APA_WARLORD, 567, 175),
        f(0, APA_LISTENING_POST, 565, 192),
        f(0, APA_LISTENING_POST, 557, 192),
        f(0, APA_SUNSTORM, 583, 193),
        f(0, APA_SUNSTORM, 537, 193),
        f(0, APA_TRANSPORT, 594, 122),
        f(0, APA_TRANSPORT, 548, 68),
        f(0, APA_TRANSPORT, 610, 151),
        f(0, APA_TRANSPORT, 600, 183),
        f(0, APA_RED_GUARD, 548, 168).times(3),
        f(0, APA_TANK_HUNTER, 555, 168).times(2),
        f(0, APA_RED_GUARD, 587, 130).times(2),
        f(0, APA_TANK_HUNTER, 584, 134).times(3),
        // The EU's base in the north-west, and its cannon.
        f(EU, EU_ORBITAL_CANNON, 76, 82).tagged(1),
        f(EU, EU_CC, 53, 213),
        f(EU, EU_TECH_LAB, 172, 41),
        f(EU, EU_SUPPLY, 100, 229),
        f(EU, EU_DROP_ZONE, 115, 244),
        f(EU, EU_FACTORY, 80, 186),
        f(EU, EU_FACTORY, 100, 166).tagged(2),
        f(EU, EU_FACTORY, 123, 150),
        f(EU, EU_BARRACKS, 56, 164),
        f(EU, EU_BARRACKS, 74, 148).tagged(3),
        f(EU, EU_BARRACKS, 92, 132),
        f(EU, EU_AIRFIELD, 113, 100).tagged(4),
        f(EU, EU_AIRFIELD, 145, 68),
        f(EU, EU_AIRFIELD, 189, 80),
        // What the cannon runs on.
        f(EU, EU_POWER, 87, 113),
        f(EU, EU_POWER, 43, 131),
        f(EU, EU_POWER, 52, 121),
        f(EU, EU_POWER, 43, 150),
        f(EU, EU_POWER, 53, 141),
        f(EU, EU_POWER, 62, 131),
        f(EU, EU_POWER, 71, 121),
        f(EU, EU_POWER, 75, 108),
        f(EU, EU_POWER, 65, 99),
        f(EU, EU_POWER, 117, 55),
        f(EU, EU_POWER, 126, 45),
        f(EU, EU_POWER, 136, 36),
        f(EU, EU_POWER, 129, 125),
        f(EU, EU_POWER, 139, 113),
        f(EU, EU_POWER, 150, 102),
        f(EU, EU_POWER, 160, 93),
        f(EU, EU_POWER, 170, 102),
        f(EU, EU_POWER, 189, 51),
        f(EU, EU_POWER, 139, 134),
        f(EU, EU_POWER, 148, 144),
        f(EU, EU_ROCKET_TURRET, 151, 178),
        f(EU, EU_ROCKET_TURRET, 149, 122),
        f(EU, EU_ROCKET_TURRET, 174, 58),
        f(EU, EU_ROCKET_TURRET, 51, 186),
        f(EU, EU_ROCKET_TURRET, 84, 221),
        f(EU, EU_ROCKET_TURRET, 109, 127),
        f(EU, EU_ROCKET_TURRET, 143, 159),
        f(EU, EU_ROCKET_TURRET, 59, 79),
        f(EU, EU_ROCKET_TURRET, 72, 65),
        f(EU, EU_ROCKET_TURRET, 93, 82),
        f(EU, EU_ROCKET_TURRET, 81, 98),
        f(EU, EU_ROCKET_TURRET, 155, 33),
        f(EU, EU_RANGER, 182, 130).times(4).guard(area(182, 130, 25)),
        f(EU, EU_ROCKETS, 182, 134).times(4).guard(area(182, 134, 25)),
        f(EU, EU_RANGER, 203, 52).times(4).guard(area(201, 56, 25)),
        f(EU, EU_ROCKETS, 206, 54).times(4).guard(area(202, 59, 25)),
        f(EU, EU_RANGER, 163, 200).times(4).guard(area(163, 200, 25)),
        f(EU, EU_ROCKETS, 163, 204).times(4).guard(area(163, 204, 25)),
        f(EU, EU_RANGER, 102, 274).times(4).guard(area(102, 274, 25)),
        f(EU, EU_AEGIS, 106, 268).times(2).guard(area(106, 268, 25)),
        f(EU, EU_ROCKETS, 170, 127).times(3).guard(area(170, 127, 25)),
        f(EU, EU_FOX, 166, 133).times(2).guard(area(166, 133, 25)),
        f(EU, EU_AEGIS, 28, 166).times(3).guard(area(28, 166, 25)),
        f(EU, EU_HOWITZER, 54, 94),
        f(EU, EU_HOWITZER, 89, 65),
        f(EU, EU_HOWITZER, 118, 131),
        f(EU, EU_HOWITZER, 201, 54),
        f(EU, EU_HOWITZER, 161, 132),
        f(EU, EU_HOWITZER, 155, 255),
        // Abu Discount's, in the south-west.
        f(SHOP, GLA_CC, 146, 547),
        f(SHOP, GLA_TECH_LAB, 106, 546),
        f(SHOP, GLA_STASH, 193, 566),
        f(SHOP, GLA_BLACK_MARKET, 125, 596),
        f(SHOP, GLA_BLACK_MARKET, 158, 597),
        f(SHOP, GLA_BLACK_MARKET, 201, 596),
        f(SHOP, GLA_BLACK_MARKET, 215, 561),
        f(SHOP, GLA_BARRACKS, 180, 537),
        f(SHOP, GLA_BARRACKS, 228, 494),
        f(SHOP, GLA_BARRACKS, 156, 459),
        f(SHOP, GLA_FACTORY, 187, 491),
        f(SHOP, GLA_FACTORY, 221, 529),
        f(SHOP, GLA_FACTORY, 105, 482),
        f(SHOP, GLA_TUNNEL, 477, 547),
        f(SHOP, GLA_TUNNEL, 345, 585),
        f(SHOP, GLA_TUNNEL, 214, 430),
        f(SHOP, GLA_TUNNEL, 64, 408),
        f(SHOP, GLA_ROCKET_SITE, 331, 594),
        f(SHOP, GLA_ROCKET_SITE, 333, 569),
        f(SHOP, GLA_ROCKET_SITE, 310, 585),
        f(SHOP, GLA_ROCKET_SITE, 277, 468),
        f(SHOP, GLA_ROCKET_SITE, 260, 503),
        f(SHOP, GLA_ROCKET_SITE, 189, 519),
        f(SHOP, GLA_ROCKET_SITE, 169, 554),
        f(SHOP, GLA_ROCKET_SITE, 124, 558),
        f(SHOP, GLA_ROCKET_SITE, 84, 542),
        f(SHOP, GLA_ROCKET_SITE, 176, 461),
        f(SHOP, GLA_ROCKET_SITE, 221, 470),
        f(SHOP, GLA_ROCKET_SITE, 239, 440),
        f(SHOP, GLA_ROCKET_SITE, 203, 408),
        f(SHOP, GLA_ROCKET_SITE, 151, 422),
        f(SHOP, GLA_ROCKET_SITE, 125, 474),
        f(SHOP, GLA_ROCKET_SITE, 79, 484),
        f(SHOP, GLA_ROCKET_SITE, 59, 487),
        f(SHOP, GLA_ROCKET_SITE, 94, 412),
        f(SHOP, GLA_ROCKET_SITE, 48, 393),
        f(SHOP, GLA_DEMO_TRAP, 301, 591),
        f(SHOP, GLA_DEMO_TRAP, 434, 564),
        f(SHOP, GLA_DEMO_TRAP, 337, 585),
        f(SHOP, GLA_DEMO_TRAP, 163, 545),
        f(SHOP, GLA_DEMO_TRAP, 69, 566),
        f(SHOP, GLA_DEMO_TRAP, 130, 587),
        f(SHOP, GLA_DEMO_TRAP, 161, 585),
        f(SHOP, GLA_DEMO_TRAP, 179, 593),
        f(SHOP, GLA_DEMO_TRAP, 215, 581),
        f(SHOP, GLA_DEMO_TRAP, 210, 545),
        f(SHOP, GLA_DEMO_TRAP, 233, 511),
        f(SHOP, GLA_DEMO_TRAP, 245, 483),
        f(SHOP, GLA_DEMO_TRAP, 223, 423),
        f(SHOP, GLA_DEMO_TRAP, 190, 431),
        f(SHOP, GLA_DEMO_TRAP, 144, 455),
        f(SHOP, GLA_DEMO_TRAP, 123, 488),
        f(SHOP, GLA_DEMO_TRAP, 120, 548),
        f(SHOP, GLA_DEMO_TRAP, 70, 539),
        f(SHOP, GLA_DEMO_TRAP, 86, 495),
        f(SHOP, GLA_DEMO_TRAP, 67, 479),
        f(SHOP, GLA_DEMO_TRAP, 61, 449),
        f(SHOP, GLA_DEMO_TRAP, 68, 416),
        f(SHOP, GLA_DEMO_TRAP, 72, 392),
        f(SHOP, GLA_WORKER, 165, 567).times(4),
        f(SHOP, GLA_ARTILLERY, 82, 578),
        f(SHOP, GLA_ARTILLERY, 162, 576),
        f(SHOP, GLA_ARTILLERY, 74, 435),
        f(SHOP, GLA_ARTILLERY, 190, 461),
        f(SHOP, GLA_ARTILLERY, 208, 464),
        f(SHOP, GLA_REBEL, 100, 424).times(3).guard(area(100, 423, 25)),
        f(SHOP, GLA_RPG, 104, 426).times(3).guard(area(104, 426, 25)),
        f(SHOP, GLA_SHRAPNEL_TANK, 96, 427).times(3).guard(area(96, 426, 25)),
        f(SHOP, GLA_REBEL, 190, 421).times(3).guard(area(190, 421, 25)),
        f(SHOP, GLA_RPG, 193, 420).times(3).guard(area(194, 418, 25)),
        f(SHOP, GLA_SCORPION, 191, 424).times(3).guard(area(186, 424, 25)),
        f(SHOP, GLA_ROCKET_BUGGY, 182, 418).times(3).guard(area(182, 418, 25)),
        f(SHOP, GLA_TERRORIST, 191, 425).times(3).guard(area(190, 426, 25)),
        f(SHOP, GLA_REBEL, 286, 529).times(3).guard(area(286, 529, 25)),
        f(SHOP, GLA_RPG, 290, 532).times(3).guard(area(290, 532, 25)),
        f(SHOP, GLA_RADAR_VAN, 282, 532),
        f(SHOP, GLA_TERRORIST, 286, 536).times(5).guard(area(286, 536, 25)),
        f(SHOP, GLA_GUN_TRUCK, 51, 430).times(3).guard(area(51, 430, 25)),
        f(SHOP, GLA_SHRAPNEL_TANK, 55, 434).times(3).guard(area(55, 434, 25)),
        // His sniper, who waits by the lorries and tanks he has emptied already.
        f(SHOP, GLA_AGENT, 508, 573).guard(area(508, 573, 30)),
        // Their vehicles, without a driver: for whoever gets in first.
        f(NOBODY, EU_ASSAULT_APC, 382, 366),
        f(NOBODY, EU_ASSAULT_APC, 434, 133),
        f(NOBODY, EU_ASSAULT_APC, 428, 135),
        f(NOBODY, EU_ASSAULT_APC, 509, 462),
        f(NOBODY, EU_ASSAULT_APC, 485, 477),
        f(NOBODY, EU_AEGIS, 359, 356),
        f(NOBODY, EU_AEGIS, 369, 366),
        f(NOBODY, EU_AEGIS, 493, 487),
        f(NOBODY, EU_AEGIS, 511, 480),
        f(NOBODY, EU_RAILGUN, 580, 328),
        f(NOBODY, EU_RAILGUN, 371, 359),
        f(NOBODY, EU_RAILGUN, 349, 357),
        f(NOBODY, EU_RAILGUN, 437, 125),
        f(NOBODY, EU_RAILGUN, 418, 136),
        f(NOBODY, EU_RAILGUN, 503, 491),
        f(NOBODY, EU_RAILGUN, 496, 464),
        f(NOBODY, EU_LASER, 576, 339),
        f(NOBODY, EU_LASER, 580, 348),
        f(NOBODY, EU_LASER, 577, 362),
        f(NOBODY, EU_LASER, 358, 365),
        f(NOBODY, EU_LASER, 341, 347),
        f(NOBODY, EU_LASER, 515, 466),
        f(NOBODY, EU_LASER, 488, 494),
        f(NOBODY, EU_LASER, 498, 476),
        f(NOBODY, EU_FOX, 566, 270),
        f(NOBODY, EU_FOX, 578, 311),
        f(NOBODY, EU_FOX, 477, 534),
        f(NOBODY, EU_FOX, 487, 528),
        f(NOBODY, EU_FOX, 485, 519),
        f(NOBODY, EU_HOWITZER, 574, 292),
        f(NOBODY, EU_HOWITZER, 215, 249),
        f(NOBODY, EU_HOWITZER, 211, 239),
        f(NOBODY, EU_HOWITZER, 210, 232),
        f(NOBODY, EU_HOWITZER, 462, 528),
        f(NOBODY, EU_HOWITZER, 460, 517),
        f(NOBODY, EU_HOWITZER, 471, 511),
    ],
    objectives: &[
        Objective { text: "Destroy the EU's power plants until the cannon stops.", goal: Goal::Outage { owner: EU } },
        Objective { text: "Destroy the cannon.", goal: Goal::Destroy { tag: 1 } },
        Objective {
            text: "Destroy Abu Discount's base.",
            goal: Goal::DestroyAll { owner: SHOP, what: What::Buildings },
        },
    ],
    triggers: &[
        Trigger { when: When::At(0), then: &[Action::Upgrade { player: 0, name: "Capture Building" }] },
        Trigger {
            when: When::At(5 * S),
            then: &[Action::Say(
                "The cannon reaches about as far as the bridge in the middle. Build up first, and then go round it or go fast.",
            )],
        },
        Trigger {
            when: When::At(60 * S),
            then: &[Action::Say(
                "South of you there are EU tanks with nobody in them. Send riflemen, and they're yours.",
            )],
        },
        Trigger {
            when: When::Every { from: 5 * S, every: 5 * S, times: 2_000, while_alive: Some(1) },
            then: &[Action::Fire { player: EU, area: area(110, 130, 250) }],
        },
        Trigger {
            when: When::Done(0),
            then: &[Action::Say(
                "The lights are out in the whole base, and the cannon has stopped. Now bring it down.",
            )],
        },
        Trigger {
            when: When::Done(1),
            then: &[Action::Say("The cannon is scrap, and so is his key. That leaves the man himself.")],
        },
        Trigger {
            when: When::Every { from: 300 * S, every: 300 * S, times: 10, while_alive: Some(2) },
            then: &[Action::Spawn {
                forces: &[
                    f(EU, EU_AEGIS, 200, 176).times(2),
                    f(EU, EU_FOX, 206, 184).times(2),
                    f(EU, EU_RAILGUN, 206, 170),
                ],
                route: OVER_THE_BRIDGE,
            }],
        },
        Trigger {
            when: When::Every { from: 480 * S, every: 300 * S, times: 10, while_alive: Some(2) },
            then: &[Action::Spawn {
                forces: &[
                    f(EU, EU_LASER, 200, 176).times(2),
                    f(EU, EU_ASSAULT_APC, 206, 184),
                    f(EU, EU_HOWITZER, 206, 170),
                ],
                route: ROUND_BY_THE_SOUTH,
            }],
        },
        Trigger {
            when: When::Every { from: 420 * S, every: 240 * S, times: 10, while_alive: Some(3) },
            then: &[Action::Spawn {
                forces: &[f(EU, EU_ROCKETS, 200, 176).times(3), f(EU, EU_RANGER, 206, 184).times(2)],
                route: OVER_THE_BRIDGE,
            }],
        },
        Trigger {
            when: When::Every { from: 600 * S, every: 300 * S, times: 10, while_alive: Some(4) },
            then: &[Action::Spawn { forces: &[f(EU, EU_LONGBOW, 200, 176).times(2)], route: OVER_THE_BRIDGE }],
        },
        Trigger { when: When::At(300 * S), then: &[Action::Wake { player: SHOP, level: Normal }] },
    ],
};
