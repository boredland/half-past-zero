# Zero Hour's gameplay, Generals 2's look

Half Past Zero plays by Zero Hour's rules (1.04) and is set in, named after and drawn as
Generals 2. **Status: all seven steps are written**: damage, economy, every unit and building of the
three sides, aircraft, generals' powers, AI and missions, and the nine generals. The rules after the 2013
alpha that the game had before are gone. What is ours instead of Zero Hour's is listed with each step.

Decided:

- Zero Hour's rules replace the old ones. Perks and the fourteen generals went; missions and AI were
  reworked for the new units.
- The sides stay EU, APA and GLA, playing as the USA, China and the GLA, with Generals 2's names.
- The three sides come first, complete. Zero Hour's nine other generals stand on top of them, under names of our own.

## Where the figures come from

`scripts/zh-figures.py` reads prices, hit points, ranges and the like from the original 1.04 files,
which the history of `vendor/superhackers/GeneralsGamePatch2` holds. **Those files are EA's**, usable
under EA's modding guidelines (`TERMS.md` there: non-commercial, revocable), not under the GPL. So
they are read, never copied: this repository gets our own tables with single figures and `src:`
comments, and no text, names of its assets, art or sound.

The look is this game's own: every unit and building has its own model. The browser's import of the
2013 alpha is gone; a native build can still read a decoded copy, to compare.

## What the rules need

In the order they were built.

1. **Damage and weapons (done).** Damage types against armour tables (percent per type) in place of four
   armour classes with a bonus; inner and outer blast radius; clips and reloads; gatling guns that spin up;
   minimum ranges;
   veterancy as Zero Hour's (health 120, 130, 150%, damage 110, 120, 130%, rate of fire 120, 140, 160%);
   shells that scatter, more so at infantry; the wait before a shot; shells and rockets that take their time
   to arrive and do their damage only then (bullets and beams hit at once), rockets gathering speed on the way;
   turrets, and the hulls of what has none, that turn at their own rates and must be on the target to fire; and blasts that hurt their own side,
   save those that Zero Hour lets off (`spares`).
2. **Economy and tech tree (done).** What a building or unit needs before it can be built; power as
   one grid a side: short of it, building and training slow to the share supplied (50 to 80%) and
   turrets stop, and with no plant at all, as the GLA all game, they go at half speed;
   supplies in 75-credit boxes, one collector at a dock at a time and no cap on them,
   driving a road of their own with a lane out and a lane back;
   a supply center brings its first collector; $10,000, a command center and one constructor to
   start; nine queue slots; Red Guards in pairs; income from drop zones and black markets; selling
   at 50%, paid once the building is down, six seconds later; factory doors that open before what is ready comes out.
   Heavy vehicles, bulldozers, helicopters and collectors take their time to speed up and to stop.
   Only the EU's (the USA's) buildings mend themselves, 0.3% a second.
   The drop zone's crates come by a plane that can be shot down, and the APA's plants overcharge: half as
   much power again, at a cost in hit points.
3. **The roster below**, with upgrades and unit abilities: hordes, capturing buildings, drones,
   transports, stealth and detection, salvage crates, GLA holes that rebuild a building, demo traps.
   Done so far: every ground unit and every building, each with a model of its own. With the
   vehicles came beams that stop a
   vehicle or a building without harming it, point defences that shoot missiles down, a second
   weapon, marked targets that draw faster fire, fields that heal or kill around a unit, craters
   that burn on, units that hide while they stand, carriers that come manned, and a wreck that
   keeps its riders.
   The EU APC washes toxins and fallout away, the troop carrier storms a target with its men, the EU
   Railgun Tank empties a garrisoned building, the bomb truck passes for an enemy's vehicle and carries
   better bombs, the artillery changes to a toxin warhead, the radar van scans a spot, and a battle, scout
   or Hellfire drone follows an EU vehicle.
   With the agents came what is done by hand (`Act`): capturing (by riflemen too, once researched),
   disabling, stealing money and vehicles, sabotage, charges, and vehicles left without a crew,
   which any infantry may take.
   The EU Commando has a knife, the trooper flash bangs that empty a building, the terrorist makes a
   bomb of an empty car, a saboteur sets a superweapon's timer back, and what is hacked grows with rank.
   An Angry Mob is ten people, each a unit of his own, who do what the one thing their player selects is told.
   With the buildings came garrisons that take one kind of unit and earn by it (the APA's network
   center), loudspeakers that mend and speed up fire, a tunnel with its own gun and crew, rocket
   defences, a bunker to build, demo traps that hide until an enemy is near, and a blast from a
   destroyed silo.
   EU rocket turrets call each other for help, a rocket site's men fall one by one and come back,
   A destroyed GLA building leaves a hole (500 hit points, 0.5% of them back a second). After 20 seconds a worker comes
   out of it, who takes no orders, and puts the building up again for nothing; killed, he is followed by another
   20 seconds later. A side with a hole left isn't beaten (`holes.rs`).
   An enemy ground vehicle killed by any man or vehicle of the GLA's, or by a rocket site, leaves a crate for about half a minute.
   Its Technical, Scorpion, Shrapnel Tank, Mobile Chemist, Gun Truck, Rocket Artillery and Battle Bus get a better gun or
   armour from it, twice; whoever else of the GLA's drives or walks into it, or has both, has a 25% chance of a rank, or gets $25 to 75 (`salvage.rs`).
   vehicles use the tunnels, the GLA's tech lab and the EU cannon turret take men who fire from them, the network center hacks
   satellites, and the EU tech lab has its three battle plans and, for one of them, a gun.
4. **Aircraft** that take off from an airfield, fly their load and return to rearm: done, six of
   them. A plane needs a stand on an airfield to be built, goes home when its load is spent, and
   is mended and rearmed there.
   Planes roll out one behind the other, take off along the runway, land on it and roll back in; on the
   ground they are targets like any vehicle. The Longbow has its rocket pods, and the APA Air Transport
   carries men and one of three add-ons (gatling gun, loudspeakers, bunker), and drops a bomb.
5. **Generals' points and powers (done).** Five ranks a match from kills (800, 1,500, 2,500 and 5,000
   points), one point each and three at the fifth. A point buys a science: a unit, training that
   makes a unit come out a veteran, a power or a better one, a bounty on kills. All of it is in
   `powers.toml`, with the three superweapons and their timers (orbital cannon 4:00, nuclear missile
   6:00, Scud storm 5:00), which only run while the side has power enough. Without it one that is ready
   doesn't fire, and the orbital cannon's beam fades, as Zero Hour's do. The same goes for one that is
   shut down, by whatever means; what it has yet to fire of a volley waits. The planes that bring a
   power's load come from the edge nearest their command center and can be shot down before they let go of it;
   the orbital cannon's beam takes a new aim while it burns. So does the EU's gunship, which needs it: only the
   computer's finds its own targets.
   Every superweapon has a timer of its own. Bombs grow with their upgrades and harm their own side too.
   The EU's satellites and the APA's network center see what Zero Hour's do, and workers clear mines.
   Ours: the EU's two satellites are abilities of its command center and tech lab, not powers, so that
   no general has more than nine powers (F1 to F9).
6. **AI, training, missions, menus and effects (done).** The AI (`g2-sim/src/ai.rs`, `ai/`) builds,
   expands, trains what works against its enemy, spends points, and uses powers, superweapons, planes and
   specialists. A training course and eighteen missions in three campaigns, which the Normal AI wins in the player's seat on
   Easy and Normal (`g2-maps/tests/campaign.rs`). The points sheet (B), powers with their timers, every side's
   superweapon counted down at the top, what a grayed button waits for, and the powers' effects.
7. **The nine other generals (done);** the AntiOrcCoalition's three are ours ([AOC.md](AOC.md)). `generals.toml` holds what each changes of their side; the
   Generals page works its text out from that. What is theirs alone has a model of its own.

   | Side | Ours | Zero Hour's | Own versions |
   |---|---|---|---|
   | EU | Zenith | Superweapon | Pulse Turret |
   | EU | Prism | Laser | Laser Tank, Laser Turret |
   | EU | Skyhammer | Air Force | Storm Fighter, Combat Harvester |
   | APA | Iron Tide | Tank | Colossus Tank |
   | APA | Ten Thousand | Infantry | Minigunner, Assault Carrier, Stronghold |
   | APA | Critical Mass | Nuke | Breeder Reactor, Fission Tank |
   | GLA | Green Wind | Toxin | Toxin Rebel, Toxin Tank |
   | GLA | Mirage | Stealth | Phantom |
   | GLA | Short Fuse | Demolition | Blast Trap |

   With them came units that draw power and hold their fire without it, units that are veterans from the
   factory, pulses that stop a vehicle, poison and fallout left on the ground by a shot, stealth and parting
   blasts that a player researches, and vehicles hacked from afar.
   Some upgrades make one general's bombs or traps better, the Pulse Turret's pulse has a width, and
   Mirage's vehicles take disguises.
   The **Challenge** (`g2-client/src/challenge.rs`) is a general of the player's choice against the eight
   others in turn, after Zero Hour's Generals' Challenge. Ladder, maps and words are ours; the opponent
   starts with $2,500 more on every rung.
8. **Orders (done).** Guard keeps units to a spot, or with a unit or building of their side: they fight
   who comes up to 40 beyond their reach of it, chase only so far, and go back. Hold position fires without a step.
   Orders given with Shift wait in line, up to 32 of them, for units and constructors alike, and the
   line shows on the ground. Every letter key can be changed. Distances, hold and the line are ours;
   guarding is after Zero Hour's.

9. **Tanks against infantry (done).** What Zero Hour's engine does for a tank and ours didn't:
   vehicles run over soldiers, all but the heroes (the Sentry Drone and the Combat Cycle don't), and the APA
   Heavy Tank over heroes and any vehicle but another of its kind as well (`CrusherLevel` over `CrushableLevel`); turrets fire while they drive; ranges count from edge to edge.
   A person's units fire only at what is in their reach, leave buildings that can't fight alone until told, and
   go together after an enemy who hits one of them from near by (`avenge.rs`).
   The EU Commando, the GLA Saboteur and the Combat Cycle get over cliffs.
   Units drive round parked vehicles and never shove them; where there is no way round, idle friends drive aside.
   The computer
   drives its tanks at people. Hordes: five of the APA's soldiers within 30, or five Warlords within 75, fire
   half as fast again, a quarter more with Nationalism and another with Ten Thousand's Fanaticism.
   The upgrades that better figures: Composite Armour, Drone Armour, Laser Missiles, Nationalism, Chain Guns,
   Uranium Shells, Aircraft Armour, AP Bullets, AP Rockets.
10. **The other upgrades (done).** For the EU: Advanced Training, Chemical Suits, Supply Lines, the Fox's TOW
   missile, Countermeasures, Bunker Busters, and Control Rods for each power plant. For the APA: Nuclear Tanks
   (and Isotope Stability for Critical Mass), Neutron Shells, Subliminal Messaging, mines around any building,
   Neutron Mines, and the Heavy Tank's gatling gun, loudspeakers or bunker, one of the three; Iron Tide's
   Colossus has its tower already and takes the gun beside it, Ten Thousand's Strongholds come with
   mines. For the GLA: the Scorpion's rocket, Toxin Shells, Arm the Mob, Camouflage, Fortified Structures,
   Junk Repair, Buggy Ammo, Worker Shoes, the Rebels' Booby Trap, and netting for a tunnel or rocket site.
   Mirage's buildings each have a net of their own, a Worker's fakes can be made real one by one, and the Air
   Transport's bomb is bought for each of them, as there. `g2-rules/tests/upgrades.rs` checks what each of them does.
   Left out on purpose: China's radar upgrade, since the minimap is always on here, for every side.

## Oil derricks

They stand where a map's author put them (nearly every skirmish map has some, Death Valley 16), nobody's at first. Whoever
can capture buildings captures them too: by the ability's button or with a right click on one. The first to do so gets
$1000, and it pays its holder $200 every 12 s from then on, $20 more with Supply Lines; the 12 s start over when it changes
hands. It has 2000 hit points, can't be sold, doesn't keep its holder in the match and is nobody's again once they
are out of it. The computer goes for those no nearer to another start than to its own, except on Easy: it researches
the capturing once it has two factories and trains a rifleman for it if it has none; its
derricks pay the same share as its collectors (below). `g2-rules/tests/derricks.rs` checks this.

## The maps' other buildings to capture

They are captured, held and lost as derricks are, and the computer goes for them by the same rule. What one does ends as it is
destroyed or changes hands. `g2-rules/tests/tech_buildings.rs` checks this.

| Building | Hit points | What it does for its holder |
|---|---|---|
| Oil Refinery | 2000 | Vehicles and aircraft cost 10% less. A second one takes off no more. What a building sells for and a bounty go by the full price |
| Hospital | 2000 | All their infantry gets back 2 hit points a second, wherever it is. Two give 4 |
| Repair Bay | 1000 | The same for all their vehicles on the ground. Units drive over it |
| Artillery Platform | 2000 | Shells enemies up to 350 away, from 50 on: 100 damage within 10 of where it lands, up to 15 off, every 7 s. It leaves buildings that can't fight alone unless it is told to. It sees 360 far |
| Reinforcement Pad | 1000 | Every two minutes after its capture a plane comes over the nearest edge of the map and drops a vehicle by parachute. Units drive over it |
| Rocket Silo | 2000 | Of missions alone (`BioRocketPad`): nobody's until somebody captures it, and then nothing but not launched. No unit fires at it by itself |

The pad brings the EU an Aegis Tank, the APA a Warlord Tank and the GLA a Scorpion Tank, of the general's own kind if they
have one. Zenith gets a Howitzer, Skyhammer a Fox, Ten Thousand a Troop Carrier with its men, Green Wind a Mobile Chemist,
Mirage a Gun Truck and Short Fuse two Combat Cycles. Ours: the AntiOrcCoalition gets a Hand-Me-Down and Hive Mind a
Doorstop, and a parachute takes 4 s to the ground.

## Balance

Every price and figure of a unit is Zero Hour's. Some of our own even out the computer's games: in a skirmish the
computer's GLA is paid 65% of what its Workers bring on Normal, and on Hard 60% of that and of the money Hard is given
(`income` in `opponent.toml`); its AntiOrcCoalition is paid 80% of both on Hard, and on Normal
keeps up to eight units beside its teams, picked against what the enemy has (`extra`): Zero Hour's computer has none, but
no script for this side either. A person's side is paid in full, and so
is the computer's with only its own kind against it.
Each side against each other from both starts of the 33 two-player maps (66 matches a pairing and level, at most 30
minutes, January 2027; won-lost, the rest undecided; a share may be off by 9 points):

| | APA-EU | APA-GLA | EU-GLA | GLA's share |
|---|---|---|---|---|
| Hard | 26-26 | 10-36 | 30-31 | 63% |
| Normal | 17-25 | 12-21 | 35-11 | 41% |

| | AOC-EU | AOC-APA | AOC-GLA |
|---|---|---|---|
| Hard | 10-48 | 14-40 | 54-12 |
| Normal | 14-38 | 18-32 | 30-18 |

Over its three pairings the EU wins 61% on Hard and 70% on Normal, the APA 50 and 49%, the GLA 46 and 39%, the
AntiOrcCoalition 44 and 41%. Before what is called in flew and lasted as in Zero Hour, and base defences gained by upgrades
and the Gatling Turret spun up, the EU won 49 and 60%, the APA 51 and 46, the GLA 47 and 45 and the AntiOrcCoalition 52 and 46%. Paid 55% on Hard, the GLA won 38% there (17-36, 38-25 and 56-9), and paid 65% it won 55%.
Before the maps' other buildings could be captured, and paid 55%, it won 41% on Hard and 49% on Normal. Without its extra units the AntiOrcCoalition won 31% on Normal (6-53, 31-26 and 13-32). The computer holds one derrick on average, whichever side it plays. While it could only
send men to derricks in sight, the EU held twice as many as the others and won 74% on Normal. Before there were oil derricks the GLA's share was 67% (Hard) and 72% (Normal), and the AntiOrcCoalition won 60%
on Hard. The rest of this section was measured without them.

With all its money the GLA won 96% on Hard (123 of 128) and 94% on Normal (109 of 116), and still lost most to the
AntiOrcCoalition on Hard (23-42), which gained most from the cut: with all its own money it won 84% of its matches there
(46-12, 41-18 and 66-0), after it 60%. The original's GLA has 86% on Normal (below) and 87%
on Hard. What follows was measured before the cut.

Earlier tables were made with Zero Hour's economy, its scripts for Normal and Hard, the GLA's holes and salvage, its poison and fire, buildings that block shots, houses that can be shot down, fog that takes its time, units that each go at their own pace, collectors that keep near home, columns that draw up round their target, bulldozers that find work of their own, building sites on level ground and supplies that are loaded box by box (December 2026). Over its three pairings, the
AntiOrcCoalition included, the APA wins 39% (Hard) and 34% (Normal), the EU 25 and 30%, the GLA 77 and 94%, the AntiOrcCoalition
55 and 40%. While collectors took their whole load at the end it was 41, 23, 77 and 54% on Hard and 32, 29, 96 and 41% on Normal. While they built on any slope it was 34, 25, 77 and 59% on Hard and 36, 24, 96 and 41% on Normal. While idle bulldozers waited for an order it was 36, 17, 79 and 63% on Hard and 35, 23, 95 and 44% on Normal. While columns queued behind their first it was 30, 28, 77 and 61% on Hard and 39, 20, 97 and 41% on Normal. While every group kept to its slowest's pace it was 38, 25, 77 and 57% on Hard and 40, 21, 95 and 41% on Normal. Before buildings blocked shots it was 44, 29, 75 and 48% on Hard and 41, 26, 94 and 35% on Normal. Before poison and fire it was 29, 32, 80 and 58% on Hard and 28, 30, 95 and 44% on Normal: the APA,
whose shells and missiles burn, gained most. Before holes and salvage it was 36, 34, 63 and 66% on Hard and 29, 32, 89 and 48% on Normal: a GLA
building has to be destroyed twice, and whoever loses tanks to the GLA arms it. With an army that weighed its chances, before the scripts, it was 36, 33, 83 and 44% on Hard and 28,
38, 78 and 54% on Normal. The money Hard is given evens the sides out, as the GLA gets less of it; Normal has none.
Before Zero Hour's economy the four stood at 40, 55, 52 and 52% (Hard), 32, 52, 66 and 47% (Normal). The collectors'
trips did that: a Worker's always took what it does in Zero Hour, while a Harvester's or a truck's was much too short.
A match lasts under 15 minutes, half of the time.
Hard now beats Normal in 30 of 32 matches where it was 19, and Normal beats Easy in 31 of 32.

The original's own computer players on Normal (it calls them Medium) are lopsided as well, though less than ours. From both
starts of its 23 two-player maps, with $10,000 and at most an hour (46 matches a pairing, December 2026):

| | GLA-USA | GLA-China | USA-China |
|---|---|---|---|
| The original, Normal | 37-6, 86% | 38-6, 86% | 20-24, 45% |

So most of the GLA's lead on Normal is Zero Hour's; that ours loses hardly a match is not. A share may be off by about 11 points
(USA-China 15) either way, and ten of our 33 maps aren't among these. Half of its decided matches took over 20 minutes, ours take under 15. By 5:00
the GLA had earned $11,700 to $12,800 there, the USA $10,800 to $11,400 and China $11,400. Only Normal was measured, without generals.
The matches ran without a picture, in a private build of the community's source of the original with a printout added; the one
match also played in the installed game had the same winner and nearly the same score.

The APA used to win 18% (Hard) and 10% (Normal) against the GLA, whose Gun Trucks mowed down the soldiers its
barracks went on training. The trucks are as they were, 10 damage a shot; the AI learnt (below). Staged,
$11,200 of Warlords beat as much of Gun Trucks with two thirds of them left, Red Guards don't scratch them.
One sum of money alone can be off by 10 points either way.

The AntiOrcCoalition's three pairings are in [AOC.md](AOC.md), section 8.

Before turrets had to turn, shells to fly and hulls to keep apart, the EU won 67% (Hard) and 51% (Normal) against
the GLA, and the APA 56 and 58%.

A GLA Worker's time at a dock had to be ours from the start (it walks into Zero Hour's); 1.3 s to
load and 0.5 s to unload, after the walk up to the pile, make its income fit. Timed in the original since, one Worker and six come within
6% of ours (`docs/COMPARISON.md`, "Income is probably too fast").

The generals, Hard against each side without one, from both starts of eight maps (64 matches each,
won-lost, the rest undecided; a share may be off by 12 points either way):

| Zenith | Prism | Skyhammer | Iron Tide | Ten Thousand | Critical Mass | Green Wind | Mirage | Short Fuse |
|---|---|---|---|---|---|---|---|---|
| 30-26 | 12-44 | 31-32 | 25-34 | 35-21 | 24-36 | 56-5 | 55-5 | 31-25 |

Their prices are Zero Hour's as well, and since December 2026 so are the teams they send and when. Mirage was the weakest
while the AI made up its own army (11-26); with the original's teams it is among the strongest, as is Green Wind.
Prism stays the weakest. The AntiOrcCoalition's: Hive Mind 22-33, Long Shot 30-25, Open Secret 34-22
(Hive Mind has other waves since: `docs/AOC.md`, 4.1).
`g2-tools generals` measures it again (`--general NAME` for one).

In a skirmish the AI plays by the original's scripts (`opponent.toml`, `ai/squads.rs`):
- Normal and Hard train teams of fixed make-up in waves, each team for a task: to attack, to go after collectors, or to
  guard. A team leaves at the wave's signal, three minutes in at first, on Hard some at once. It goes by the middle, the
  flank or the back as the map's author drew it, then for what the original's lists of priorities name first (guns and
  tanks before other buildings, a supply center last), seen or not, until it is dead. Neither level weighs its chances
  or retreats. A team is trained again once the last of it is dead; one that guards stays at home (but see `sallies`), its planes and
  its carrier as well.
- Teams answer what the enemy does (`[[answers]]`): some are trained once so many of its tanks, soldiers or lighter
  vehicles are in the base, others once it has many soldiers, tanks, aircraft or guns, and those go along with the
  next that attacks.
- Its points go by one of two lists its side or general has (`[[sciences]]`), drawn when the match starts. Hard keeps
  the powers that strike the enemy for the second a wave leaves and uses all that are ready at once; the others use each
  as it is ready.
- A squad sent for the power or the supplies (`prey`) goes past the guns to those first. A Helix that attacks drops its
  napalm bomb on what it is after.
- A vehicle without a crew near its army gets one: a soldier or two of its simplest kind are trained for it and get in.
- Half of its Overlords get a Gatling gun once the enemy has 25 soldiers or 5 aircraft, half a speaker tower once it has 15
  tanks, until it has fewer than 10, 4 and 8. Its Helixes get what their squad is to have (`fitted`).
- As the EU its hurt soldiers walk to a barracks within 75 and heal there.
- On Hard Burton, Black Lotus, Jarmen Kell and the Saboteur come as teams of one. They do nothing on the way and do what they
  are for at the enemy's base. A Rebel sent alone has a worker follow who builds a tunnel between the bases (`zone`,
  the map's own "CombatZone") and one at the enemy's, and demo traps in between (`builds`).
- Hackers: two on Easy and four on Normal once the Internet Center stands, twelve on Hard once the Propaganda Center
  does. The computer is given $750 for each, but not as the Tank or the Nuke General, as in the original.
- Every level is given money at the start (`[start]`), and Normal and Hard research what the original's lists say, when
  they say it (`[[upgrades]]`). The Strategy Center holds the line, the reactors get their rods at once, and drones go
  with the team that answers the enemy. Mines and netting are Hard's, the heroes' teams too: Normal trains none.
- Comanches and the two sides' anti-aircraft vehicles that guard on Hard go out between the bases for good once the enemy has
  artillery there (`sallies`).
- A building is wanted from its time in the scripts on, once there was the money to spare the scripts ask for.
- Hard is given money: $10,000 at 0:40 (the GLA and two of the EU's generals 5,000) and at 3:10, 15,000 at 6:30, 20,000 at 12:20,
  and some towards its laboratories. Both get about 4,000 for each new supply center.
- An enemy with a technology building, and again one with a superweapon, brings the later waves on sooner.
- No supply center is begun with an enemy within 75 of it, seen or not (the original's 300), but for one that builds,
  gathers or hides. Ours: other buildings outside the base keep to that as well, those inside it go up whatever is near.
- As the APA, Hard builds a bunker after its first Gatling gun, a second at 3:10 and two more at 6:30 if it has $6,000
  to spare, and keeps five Tank Hunters in each. As the EU it builds two Cannon Turrets at 6:30, on the same terms, and
  keeps three men with rockets and a rifleman in each. Normal builds one Cannon Turret at 1:30 and leaves it empty. In
  204 matches (Hard) this changed no side's share of the wins by more than three points (EU 27% with it, 29% without;
  APA 28 and 27%); 28 were undecided after half an hour instead of 17.
- Easy has a few units of fixed kinds, sent out at 7:00 and every three and a half minutes, no generals' powers, no
  second supply center. Two of them can hold each other off for most of an hour.

A mission has its own forces. There Easy sends waves of five, and Normal and Hard gather one army until it has the
edge, as the missions were measured with that. Hard builds and fills two bunkers or two Cannon
Turrets there once its army is big enough to spare the men: manned from the first minute they cost it a mission.

What is ours:
- The computer's GLA, and on Hard its AntiOrcCoalition, is paid only part of its money (`income`, above).
- A new supply center goes where three collectors can be on their way at once.
  Nothing else is built beside a pile that has no center yet.
- Without a supply center or the money for one, it sells what it can do without to build another. The original sells all it
  has and attacks.
- It looks for the enemy at the starts first, not at every supply pile round its own base.
- A longer reach counts for more when it picks units, by its square, but only that of the gun it would use on
  each enemy: a Gatling Tank's gun against aircraft used to make it the answer to everything on the ground.
- It remembers for some minutes what the enemy had in the field, and arms against that.
- A unit worth less than half of the best it could make waits until the next two of those are paid for:
  the barracks no longer spends the war factory's money.
- It puts control rods in when short of power, mines and netting when rich, and fits Heavy Tanks with guns
  and loudspeakers in turn. It lays no booby traps, fills no Heavy Tank's bunker and fires no neutron shells.
- Once it can pay for a few fighters, a side whose buildings can have nets (Mirage) saves for those before
  anything else it trains, the dearest building first.
- Once somebody unseen has shot at it, it makes two of those who find what hides (Sentry Drone, Listening Post,
  Radar Van) and sends them along with whoever is furthest out. That shows up the GLA's Rebels as well, which
  helps the EU against it most. Easy does neither.
- One armed flying transport is enough; the EU and the APA used to sink their money into them.
- It keeps as many collectors for a supply center as Zero Hour's does: three, the GLA six.
- It gives the word to whoever doesn't fire unasked and has an enemy in reach. Until it did, its Sunstorm never
  fired, and the APA won 5 of 64 against the GLA.
  It leaves with its squad as anybody else does, as Zero Hour's Nuke Cannons do with their teams.

Measure it again after any change to a figure or to the AI; `G2_RULES_DIR` tries figures without
building (docs/RULES.md):
`EVERY=2 cargo test --release -p g2-maps --test ai_balance balance -- --ignored --nocapture`.
`PAIR=Apa-Gla` plays one pairing only, `EXTRA=450` with that much more money to start with.
These are the AI's games. People may play the sides differently, which is what the preview is for.

## What is called in, over defences

A group worth $4,300 (a GLA Barracks, four Dragon Tanks, four Rebels) with turrets round it at 140, from eight sides and with two
seeds each: `cargo test --release -p g2-rules --test called_planes -- --ignored --nocapture` prints all of it (January 2027).
"Before" is when planes let go only over the spot; 1.04's column is calculated from its figures and its engine's rules,
without what the plane does to the turrets. That is why it has planes shot down that in ours bombed the turret first: the
carpet over Rocket Sites, the computer's gunship over Rocket Turrets.

Over no turret or a single one nothing was ever shot down, before or now. In 1.04 a single Gatling Turret gets a lone jet from
one side in four. Whatever was called let go of its whole load every time, in all three. "By hand" a person gives the gunship its next target every half second.

| Called | Over three of | Shot down: before, now, 1.04 | Seconds in the air: before, now, 1.04 | Destroyed: before, now |
|---|---|---|---|---|
| Missile Strike 1 | EU Rocket Turret | 100, 100, 100 % | 12.4, 11.2, 10.8 | 21, 21 % |
| Missile Strike 1, flares | EU Rocket Turret | 100, 0, 19 % | 12.4, 17.5, 16.8 | 21, 21 % |
| Missile Strike 1 | APA Gatling Turret | 0, 100, 100 % | 18.9, 8.5, 7.9 | 21, 21 % |
| Missile Strike 1, flares | APA Gatling Turret | 0, 100, 100 % | 18.9, 9.9, 9.3 | 21, 21 % |
| Missile Strike 1 | GLA Rocket Site | 100, 100, 100 % | 12.5, 9.1, 8.8 | 21, 21 % |
| Missile Strike 1, flares | GLA Rocket Site | 100, 100, 100 % | 12.5, 11.6, 11.6 | 21, 21 % |
| Missile Strike 3 | EU Rocket Turret | 0, 0, 33 % | 18.7, 17.5, 15.4 | 79, 72 % |
| Missile Strike 3, flares | EU Rocket Turret | 0, 0, 4 % | 18.7, 17.5, 17.5 | 79, 72 % |
| Missile Strike 3 | APA Gatling Turret | 0, 33, 100 % | 18.7, 15.6, 10.8 | 79, 72 % |
| Missile Strike 3, flares | APA Gatling Turret | 0, 0, 0 % | 18.7, 17.5, 17.7 | 79, 72 % |
| Missile Strike 3 | GLA Rocket Site | 0, 0, 33 % | 18.7, 17.5, 14.8 | 79, 72 % |
| Missile Strike 3, flares | GLA Rocket Site | 0, 0, 33 % | 18.7, 17.5, 15.8 | 79, 72 % |
| Fuel Air Bomb | EU Rocket Turret | 0, 0, 0 % | 18.1, 18.0, 20.3 | 100, 100 % |
| Fuel Air Bomb, flares | EU Rocket Turret | 0, 0, 0 % | 18.1, 16.9, 16.8 | 100, 100 % |
| Fuel Air Bomb | APA Gatling Turret | 0, 100, 100 % | 18.1, 9.7, 9.1 | 100, 100 % |
| Fuel Air Bomb, flares | APA Gatling Turret | 0, 100, 100 % | 18.1, 12.1, 11.3 | 100, 100 % |
| Fuel Air Bomb | GLA Rocket Site | 0, 100, 100 % | 18.1, 12.4, 12.3 | 100, 100 % |
| Fuel Air Bomb, flares | GLA Rocket Site | 0, 0, 0 % | 18.1, 18.9, 18.9 | 100, 100 % |
| Heavy Fuel Air Bomb | EU Rocket Turret | 0, 0, 0 % | 18.1, 10.5, 10.5 | 100, 100 % |
| Heavy Fuel Air Bomb, flares | EU Rocket Turret | 0, 0, 0 % | 18.1, 10.5, 10.5 | 100, 100 % |
| Heavy Fuel Air Bomb | APA Gatling Turret | 0, 0, 100 % | 18.1, 10.6, 7.3 | 100, 100 % |
| Heavy Fuel Air Bomb, flares | APA Gatling Turret | 0, 0, 0 % | 18.1, 10.5, 10.8 | 100, 100 % |
| Heavy Fuel Air Bomb | GLA Rocket Site | 0, 0, 0 % | 18.1, 10.5, 10.8 | 100, 100 % |
| Heavy Fuel Air Bomb, flares | GLA Rocket Site | 0, 0, 0 % | 18.1, 10.5, 10.5 | 100, 100 % |
| Gunship, left alone | EU Rocket Turret | 100, 100, 100 % | 8.7, 16.8, 16.2 | 35, 12 % |
| Gunship, left alone, flares | EU Rocket Turret | 100, 88, 97 % | 8.7, 19.4, 19.1 | 35, 12 % |
| Gunship, left alone | APA Gatling Turret | 100, 100, 100 % | 12.0, 9.9, 9.5 | 100, 12 % |
| Gunship, left alone, flares | APA Gatling Turret | 100, 100, 100 % | 12.0, 12.1, 11.7 | 100, 12 % |
| Gunship, left alone | GLA Rocket Site | 100, 100, 100 % | 9.2, 13.4, 13.3 | 49, 12 % |
| Gunship, left alone, flares | GLA Rocket Site | 100, 100, 100 % | 9.2, 15.9, 15.7 | 49, 12 % |
| Gunship, by hand | EU Rocket Turret | 100, 100, 100 % | 8.7, 16.8, 16.2 | 49, 100 % |
| Gunship, by hand, flares | EU Rocket Turret | 100, 88, 97 % | 8.7, 19.4, 19.1 | 55, 100 % |
| Gunship, by hand | APA Gatling Turret | 100, 100, 100 % | 12.0, 9.9, 9.5 | 100, 71 % |
| Gunship, by hand, flares | APA Gatling Turret | 100, 100, 100 % | 12.0, 12.1, 11.7 | 100, 93 % |
| Gunship, by hand | GLA Rocket Site | 100, 100, 100 % | 9.3, 13.8, 13.3 | 58, 96 % |
| Gunship, by hand, flares | GLA Rocket Site | 100, 100, 100 % | 9.2, 17.0, 15.7 | 60, 100 % |
| Gunship, computer's | EU Rocket Turret | 100, 0, 100 % | 8.7, 23.5, 16.2 | 35, 100 % |
| Gunship, computer's | APA Gatling Turret | 100, 100, 100 % | 12.0, 9.9, 9.5 | 100, 90 % |
| Gunship, computer's | GLA Rocket Site | 100, 100, 100 % | 9.2, 13.8, 13.3 | 49, 100 % |
| APA Carpet Bombing | EU Rocket Turret | 0, 0, 0 % | 18.1, 18.0, 20.3 | 100, 100 % |
| APA Carpet Bombing | APA Gatling Turret | 0, 100, 100 % | 18.1, 9.8, 9.1 | 100, 100 % |
| APA Carpet Bombing | GLA Rocket Site | 0, 0, 100 % | 18.1, 21.7, 12.3 | 100, 100 % |
| Toxin Bomb | EU Rocket Turret | 0, 0, 0 % | 18.1, 18.0, 20.3 | 88, 88 % |
| Toxin Bomb | APA Gatling Turret | 0, 100, 100 % | 18.1, 9.7, 9.1 | 88, 88 % |
| Toxin Bomb | GLA Rocket Site | 0, 100, 100 % | 18.1, 12.4, 12.3 | 88, 88 % |

- A called plane that has dropped its load may be lost as easily as in Zero Hour; it costs nothing.
- Of three jets Zero Hour's turrets get one more: they stay with a target until it is gone, ours take the nearest at every shot.
- A gunship left alone fires at the one spot for all its fifteen seconds. That is Zero Hour's: aim it.
- The orbital cannon destroys 56% of that group left alone and 74% steered, where it was 94 and 83%. Zero Hour's beam only hurts
  whose middle it covers, and takes two of its twelve seconds to swell and two to fade.

## Roster

Costs in credits, times in seconds, distances in Zero Hour's units; a weapon is damage, type, range and
delay between shots. Written by `scripts/zh-figures.py roster`. "-" has no fitting model in the alpha.
The first weapon is the one a unit starts with; upgrades and secondary weapons aren't listed.

### EU (USA): units

| Ours | Zero Hour's | Cost | Time | Hit points | First weapon | Needs | Alpha model |
|---|---|---|---|---|---|---|---|
| EU Bulldozer | Dozer | 1000 | 5 | 250 |  |  | eu_constructionunit |
| EU Harvester | Chinook | 1200 | 10 | 300 |  | EU Supply Center | eu_harvester |
| EU Combat Harvester (Skyhammer's) | AirF Chinook | 1200 | 25 | 350 |  | EU Supply Center, EU War Factory | eu_harvester |
| EU Recon Trooper | Ranger | 225 | 5 | 180 | 5 small arms at 100, 100 ms, 3 then 700 ms | EU Barracks | eu_riflesoldier |
| EU Rocket Trooper | MissileDefender | 300 | 5 | 100 | 40 infantry missile at 175, 1000 ms | EU Barracks | eu_rocketsoldier |
| EU Sniper | Pathfinder | 600 | 10 | 120 | 100 sniper at 300, 2000 ms | EU Barracks, a general's point | eu_elitesnipersoldier |
| EU Commando | ColonelBurton | 1500 | 20 | 200 | 40 small arms at 125, 100 ms, 3 then 500 ms | EU Barracks, EU Tech Lab | eu_commando |
| EU Pilot | InfantryPilot | 0 | 0 | 100 |  | a vehicle or plane with a rank, destroyed | - |
| EU Fox LRV | Humvee | 700 | 10 | 240 | 10 comanche vulcan at 150, 200 ms | EU War Factory | eu_lightreconvehicle |
| EU APC | Medic | 600 | 10 | 240 | 100 hazard cleanup at 100, 40 ms, 30 then 40 ms | EU War Factory | eu_apc |
| EU Aegis Tank | Crusader | 900 | 10 | 480 | 60 armor piercing at 150, 2000 ms | EU War Factory | eu_mediumcannontank |
| EU Heavy Assault Laser | Paladin | 1100 | 12 | 500 | 60 armor piercing at 150, 2000 ms | EU War Factory, a general's point | eu_heavylasertank |
| EU Assault APC | Avenger | 2000 | 10 | 300 | 200 status at 200, 200 ms | EU War Factory | eu_apcassault |
| EU Railgun Tank | Microwave | 800 | 10 | 480 | 50 subdual building at 200, 100 ms | EU War Factory, EU Tech Lab | eu_heavyrailguntank |
| EU Howitzer | Tomahawk | 1200 | 20 | 180 | 150 explosion at 350, 1 ms, 1 then 7000 ms | EU War Factory, EU Tech Lab | eu_mediumrocketvehicle |
| EU Sentry Drone | SentryDrone | 800 | 10 | 300 |  | EU War Factory | - |
| EU Spy Drone | SpyDrone | 0 | 0 | 200 |  |  | eu_spydrone |
| EU Longbow | Comanche | 1500 | 20 | 220 | 6 comanche vulcan at 200, 100 ms | EU Airfield | eu_lightrockethelo |
| EU Fighter | Raptor | 1400 | 20 | 160 | 100 jet missiles at 320, 150 ms, 4 then 8000 ms | EU Airfield | - |
| EU Stealth Helicopter | StealthFighter | 1600 | 25 | 120 | 100 stealthjet missiles at 220, 200 ms, 2 then 8000 ms | EU Airfield, a general's point | eu_lightstealthhelo |
| EU Bomber | Aurora | 2500 | 30 | 80 | 400 aurora bomb at 300, - ms, 1 then 5000 ms | EU Airfield, EU Tech Lab | eu_airbomber |

### EU (USA): buildings

| Ours | Zero Hour's | Cost | Time | Hit points | Power | First weapon | Needs | Alpha model |
|---|---|---|---|---|---|---|---|---|
| EU Command Center | CommandCenter | 2000 | 45 | 5000 | 0 |  |  | es_commandcenter |
| EU Power Plant | PowerPlant | 800 | 10 | 800 | 5 |  |  | es_powerplant |
| EU Supply Center | SupplyCenter | 2000 | 10 | 2000 | -1 |  | EU Power Plant | es_supplycenter |
| EU Barracks | Barracks | 600 | 10 | 1000 | 0 |  |  | es_barracks |
| EU War Factory | WarFactory | 2000 | 15 | 2000 | -1 |  | EU Supply Center | es_warfactory |
| EU Airfield | Airfield | 1000 | 30 | 1500 | -1 |  | EU Supply Center | es_airfield |
| EU Tech Lab | StrategyCenter | 2500 | 60 | 1500 | -2 | 200 explosion at 400, 7000 ms | EU War Factory or EU Airfield | es_techstructurea |
| EU Supply Drop Zone | SupplyDropZone | 2500 | 45 | 1000 | -4 |  | EU Tech Lab | es_techstructureb |
| EU Rocket Turret | PatriotBattery | 1000 | 25 | 1000 | -3 | 30 explosion at 225, 250 ms, 4 then 2000 ms | EU Power Plant | es_basedefenserocket |
| EU Cannon Turret | FireBase | 1000 | 25 | 1000 | 0 | 75 explosion at 275, 2000 ms | EU Power Plant | es_basedefensecannon |
| EU Orbital Cannon | ParticleCannonUplink | 5000 | 60 | 4000 | -10 |  | EU Tech Lab | es_orbitalcannon |

### APA (China): units

| Ours | Zero Hour's | Cost | Time | Hit points | First weapon | Needs | Alpha model |
|---|---|---|---|---|---|---|---|
| APA Crane | Dozer | 1000 | 5 | 250 |  |  | au_constructionunit |
| APA Harvester | SupplyTruck | 600 | 10 | 300 |  | APA Supply Center | au_harvester |
| APA Red Guard | Redguard | 300 | 10 | 120 | 15 small arms at 100, 1000 ms | APA Barracks | au_riflesoldier |
| APA Tank Hunter | TankHunter | 300 | 5 | 100 | 40 infantry missile at 175, 1000 ms | APA Barracks | au_rocketsoldier |
| APA Saboteur | Hacker | 625 | 20 | 100 |  | APA Barracks, APA Tech Lab | au_saboteur |
| APA Commando | BlackLotus | 1500 | 20 | 200 |  | APA Barracks, APA Tech Lab | au_commando |
| APA Warlord Tank | BattleMaster | 800 | 10 | 400 | 60 armor piercing at 150, 2000 ms | APA War Factory | au_mediumcannontank |
| APA Heavy Tank | Overlord | 2000 | 20 | 1100 | 80 armor piercing at 175, 300 ms, 2 then 2000 ms | APA War Factory, APA Tech Lab | au_heavycannontank |
| APA Gatling Tank | Gattling | 800 | 10 | 300 | 15 gattling at 150, 400 ms | APA War Factory | au_mediumguntank |
| APA Dragon Tank | Dragon | 800 | 10 | 280 | 10 flame at 75, 40 ms, 30 then 40 ms; its wall of fire 10 flame at 25, 40 ms, each leaving 4 within 10 every 0.25 s for 4 s | APA War Factory | au_mediumflametank |
| APA Shadow Tank | ECM | 800 | 10 | 300 | 24 subdual vehicle at 200, 100 ms | APA War Factory, APA Tech Lab | au_mediumstealthtank |
| APA Troop Carrier | TroopCrawler | 1400 | 15 | 240 | 1e-05 deploy at 175, 1000 ms | APA War Factory | au_lightreconvehicle |
| APA Listening Post | ListeningOutpost | 800 | 15 | 240 | 0.1 small arms at 90, 1000 ms | APA War Factory | - |
| APA Thunderfist | InfernoCannon | 900 | 15 | 120 | 30 explosion at 300, 4000 ms | APA War Factory, APA Tech Lab | au_heavycannonartillery |
| APA Sunstorm | NukeLauncher | 1600 | 20 | 240 | 400 explosion at 350, 10000 ms | APA War Factory, APA Tech Lab, a general's point | au_heavynukeartillery |
| APA Fighter | MIG | 1200 | 10 | 160 | 75 jet missiles at 320, 300 ms, 2 then 8000 ms | APA Airfield | au_airfighter |
| APA Air Transport | Helix | 1500 | 20 | 300 | 6 comanche vulcan at 115, 100 ms | APA Airfield | au_airtransport |

### APA (China): buildings

| Ours | Zero Hour's | Cost | Time | Hit points | Power | First weapon | Needs | Alpha model |
|---|---|---|---|---|---|---|---|---|
| APA Command Center | CommandCenter | 2000 | 45 | 5000 | 0 |  |  | as_commandcenter |
| APA Power Plant | PowerPlant | 1000 | 10 | 1500 | 10 |  |  | as_powerplant |
| APA Supply Center | SupplyCenter | 1500 | 10 | 2000 | -1 |  | APA Power Plant | as_supplycenter |
| APA Barracks | Barracks | 500 | 10 | 1000 | 0 |  |  | as_barracks |
| APA War Factory | WarFactory | 2000 | 15 | 2000 | -1 |  | APA Supply Center | as_warfactory |
| APA Airfield | Airfield | 1000 | 30 | 1500 | -1 |  | APA Supply Center | as_airfield |
| APA Tech Lab | PropagandaCenter | 2000 | 45 | 1000 | -2 |  | APA War Factory | as_techstructurea |
| APA Feed Tower | SpeakerTower | 500 | 10 | 300 | -1 |  | APA Tech Lab | as_propagandatower |
| APA Network Center | InternetCenter | 2500 | 30 | 2500 | 0 |  | APA War Factory | as_warfactoryadvanced |
| APA Bunker | Bunker | 400 | 5 | 1000 | 0 |  | APA Barracks | as_bunker |
| APA Gatling Turret | GattlingCannon | 1200 | 25 | 1000 | -3 | 10 gattling at 225, 250 ms | APA Power Plant | as_basedefensegun |
| APA Nuclear Silo | NuclearMissileLauncher | 5000 | 60 | 4000 | -10 |  | APA Tech Lab | as_nuclearsilo |

### GLA: units

| Ours | Zero Hour's | Cost | Time | Hit points | First weapon | Needs | Alpha model |
|---|---|---|---|---|---|---|---|
| GLA Worker | Worker | 200 | 3 | 100 |  |  | gu_constructionunit |
| GLA Rebel | Rebel | 150 | 5 | 120 | 5 small arms at 100, 100 ms, 3 then 700 ms | GLA Barracks | gu_rebelsoldier |
| GLA RPG Trooper | TunnelDefender | 300 | 5 | 100 | 40 infantry missile at 175, 1000 ms |  | gu_rocketsoldier |
| GLA Terrorist | Terrorist | 200 | 5 | 120 | 999999 explosion at 1, 0 ms, 1 then 0 ms | GLA Barracks | gu_terrorsoldier |
| GLA Angry Mob | AngryMob | 800 | 15 | 99999 | 0.001 unresistable at 90, 99999 ms | GLA Barracks, GLA Tech Lab | gu_angrymob |
| GLA Hijacker | Hijacker | 400 | 10 | 100 |  | GLA Barracks, GLA Tech Lab, a general's point | - |
| GLA Saboteur | Saboteur | 800 | 15 | 120 |  | GLA War Factory | - |
| GLA Agent | JarmenKell | 1500 | 20 | 200 | 180 sniper at 225, 1000 ms | GLA Barracks, GLA Tech Lab | gu_commando |
| GLA Technical | Technical | 500 | 5 | 180 | 10 gattling at 150, 200 ms | GLA War Factory | gu_lightreconvehicle |
| GLA Scorpion Tank | Scorpion | 600 | 7 | 370 | 20 armor piercing at 150, 1000 ms | GLA War Factory | gu_mediumcannontank |
| GLA Shrapnel Tank | Marauder | 800 | 10 | 500 | 60 armor piercing at 170, 2000 ms | GLA War Factory, a general's point | gu_heavyshrapneltank |
| GLA Gun Truck | QuadCannon | 700 | 6 | 300 | 10 small arms at 150, 100 ms | GLA War Factory | gu_mediumcannontruck |
| GLA Rocket Buggy | RocketBuggy | 900 | 10 | 120 | 20 explosion at 300, 200 ms, 6 then 6000 ms | GLA War Factory, GLA Tech Lab | gu_lightrocketvehicle |
| GLA Mobile Chemist | ToxinTruck | 600 | 5 | 240 | 10 poison at 100, 40 ms, 30 then 40 ms | GLA War Factory | gu_lightchemicalvehicle |
| GLA Radar Van | RadarVan | 500 | 10 | 200 |  | GLA War Factory | gu_lightcastervehicle |
| GLA Combat Cycle | CombatBike | 500 | 4 | 100 | 8 small arms at 150, 100 ms, 6 then 700 ms (a Rebel's; each rider's own) | GLA War Factory | - |
| GLA Battle Bus | BattleBus | 1000 | 15 | 400 |  | GLA War Factory, GLA Tech Lab | gu_battlebus |
| GLA Bomb Truck | BombTruck | 1200 | 15 | 220 | 999999 explosion at 1, 0 ms, 1 then 0 ms | GLA War Factory, GLA Tech Lab | gu_lightbombvehicle |
| GLA Rocket Artillery | ScudLauncher | 1200 | 15 | 180 | 300 explosion at 350, 1 ms, 1 then 10000 ms | GLA War Factory, GLA Tech Lab, a general's point | gu_heavyrocketartillery |

### GLA: buildings

| Ours | Zero Hour's | Cost | Time | Hit points | Power | First weapon | Needs | Alpha model |
|---|---|---|---|---|---|---|---|---|
| GLA Command Center | CommandCenter | 2000 | 45 | 5000 | 0 |  |  | gs_commandcenter |
| GLA Supply Stash | SupplyStash | 1500 | 10 | 2000 | 0 |  |  | gs_supplycenter |
| GLA Barracks | Barracks | 500 | 10 | 1000 | 0 |  |  | gs_barracks |
| GLA War Factory | ArmsDealer | 2500 | 15 | 2000 | 0 |  | GLA Supply Stash | gs_warfactory |
| GLA Tunnel Network | TunnelNetwork | 800 | 15 | 1000 | 0 | 15 small arms at 175, 250 ms | GLA Barracks | gs_tunnelnetwork |
| GLA Rocket Site | StingerSite | 900 | 15 | 1000 | 0 |  | GLA Barracks | gs_basedefenserocket |
| GLA Demo Trap | DemoTrap | 400 | 5 | 100 | 0 | -  at -, - ms | GLA War Factory | - |
| GLA Tech Lab | Palace | 2500 | 45 | 3000 | 0 |  | GLA War Factory | gs_techstructurea |
| GLA Black Market | BlackMarket | 2500 | 30 | 1000 | 0 |  | GLA Tech Lab | gs_techstructureb |
| GLA Scud Storm | ScudStorm | 5000 | 60 | 4000 | 0 | 0 explosion at 999999, Min:100 ms, 9 then 10000 ms | GLA Tech Lab | gs_scudstorm |
