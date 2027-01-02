# Our game beside the original

Notes from playing the same skirmish in both on 26 December 2026: Zero Hour 1.04 and Half Past Zero,
Alpine Assault, USA (EU) against an Easy China (APA), $10,000. It records what is
worse, why, and where; what has been fixed since is marked.

How to read it: **seen** was observed on screen, **measured** comes from a bench or a clock, **read**
comes from code or data. The original ran the 1.04 data on TheSuperHackers' build of EA's engine, so
small behaviours may differ from the retail program. It was one match on one map, played to about
10:40 in the original and 5:40 in ours. Screenshots of the original are EA's and stay out of the
repository.

## In short

1. **The map is the worst gap.** A green alpine valley with asphalt and a railway is drawn as a
   brown desert with dirt tracks. The causes are few and known (section 4).
2. **The figures are not the problem.** Cost, build time, hit points, speed and the main weapon
   match 1.04 for nearly the whole roster. What differs is the **power rule in the
   opening** and probably **income**; sight did, and has been put right.
   The rules behind the figures differ more (section 7).
3. **Our models are richer close up than they look in play.** At the default zoom they read as pale
   boxes. The original gets more from outline, contrast, smoke and mess.

## 1. Models, buildings, animations

### Buildings

| | Original (seen) | Ours (seen) |
|---|---|---|
| Outline | Distinct shapes: lattice mast with a big dish, arched hangar, tall chimneys, pylons | Mostly bevelled boxes with flat roofs; Command Center, Barracks and Supply Center look related |
| Ground plate | Cracked, stained concrete with irregular edges and wire fence | Clean, regular slab with a hard edge, lifted off the ground like a tile |
| Surface | Dents, panel lines, ladders, vents, dirt, all in strong contrast | Even grey; the wear exists but vanishes at the default zoom |
| Side colour | Bright stripes along roof edges, chimneys and flags | Teal areas on roofs, which look like fittings rather than a side's colour |
| Life | Dark smoke from War Factory and power plant, large waving flag, big turning dish | Thin pale steam (it exists, but is hard to see), small flag, small dish |
| Supply source | Large fenced yard of containers and crates with corner lamps | A small heap, for a dock and a small pile alike |

### Units

- **Tanks**: the original's have track skirts, hatches, stowage, a clear barrel and green bands. Ours
  are light grey on light sand and hard to tell apart at the default zoom.
- **Collector**: the Chinook is large, swings a net of crates below it, and speeds up, brakes and
  hovers. Ours is a small four-rotor lifter. Its load is not visibly picked up or set down, and it
  starts and stops at once.
- **Bulldozer**: the original's puffs exhaust while it works; no exhaust was seen on ours.
- **Soldiers die by what killed them** (read, `SlowDeathBehavior` and the weapons' `DeathType`): shot, thrown by
  a blast, burning, poisoned, run over. **Done** (`death.rs`).
- **Soldiers show what they work at** (read, their `UNPACKING`, `RAISING_FLAG`, `FIRING_A`, `FIRING_B` and
  `ACTIVELY_CONSTRUCTING`): a flag over what they take, a computer to hack with, charge, knife, flash bang, petrol
  bomb, the worker's shovel. **Done** (`work.rs`); putting things away again isn't shown, as our rules give it no time.
- **Soldiers stand and walk** (read, `IdleAnimation`, `REALLYDAMAGED`, `SPECIAL_CHEERING`): knees bend, now and then
  one looks round, at his gun, or rests on his heels; at 35 % of his hit points he is bent and limps; the winners cheer
  for three seconds. **Done** (`stance.rs`).
- **Standing about**: the original's soldiers and tanks end up at different angles. Ours came out of
  the factory into a tidy row, all facing the same way.
- **Construction**: ours is not worse. The slab, frame, scaffolding and walls closing in are more
  detailed than the original's.

### Not judged

Infantry animation close up, most of the APA and all of the GLA roster, aircraft, damaged building
states side by side, and superweapons.

## 2. Balance

**Read, all 88 units and buildings:** cost, build time, hit points, speed, and the main weapon's damage,
range and rate of fire are equal, apart from these. The first four look like different ways of
writing the same thing and need a check, not a fix:

- EU Assault APC: 20 damage at 300, against 200 at 200 (the original's first entry is its target designator)
- Howitzer and Rocket Artillery: the wait between shots is written as a cooldown, in the original as a reload
- Terrorist, Bomb Truck: our own blast figures instead of the original's "kill itself" weapon
- Angry Mob: one body with 500 hit points, against a nexus with separate people. **Fixed**, they are ten people now
- **EU Spy Drone: 200 hit points against 100.** It is the Spy Drone of the power that has 200 and sees 250; for a while
  ours had another drone's 100 and 500. **Fixed**

### Sight was wrong for most units

**Fixed:** every unit and building has 1.04's figure, counted from its middle, and a building site shows only the ground
it stands on. What follows is how it was.

We worked sight out from weapon range (range + 60) or used one value for whatever has no weapon (100 for units, 120
for buildings). The original gives each its own
`ShroudClearingRange`. Some of the units that had a `sight` of their own had the wrong figure: the
original's `VisionRange`, which is how far a unit looks for targets. In the original's distance units, without our
added unit radius:

| Sees too little | Ours | 1.04 | | Sees too much | Ours | 1.04 |
|---|---|---|---|---|---|---|
| APA Air Transport | 175 | 600 | | EU Howitzer | 410 | 200 |
| EU Longbow | 260 | 600 | | GLA Rocket Site | 600 | 400 |
| EU Commando | 185 | 500 | | GLA Rocket Artillery | 410 | 300 |
| EU Harvester | 300 | 600 | | APA Bunker | 300 | 200 |
| EU Tech Lab | 120 | 400 | | APA Fighter | 380 | 300 |
| EU Scout Drone | 250 | 500 | | APA Thunderfist, GLA Rocket Buggy, EU Assault APC | 360 | 300 |
| EU Recon Trooper | 160 | 400 | | APA Sunstorm | 410 | 350 |
| APA Crane and Harvester | 100 | 300 | | APA Heavy Tank | 235 | 200 |
| Command centers | 120 | 300 | | | | |
| Rocket infantry, all sides | 235 | 400 | | | | |
| Most tanks and light vehicles | 210 | 300 | | | | |
| Ordinary buildings | 120 | 200 | | | | |

Nearly everything saw too little; artillery saw too far and found its own targets, where in the original
it needs a spotter. (An earlier version of this table reckoned our own figures at the wrong scale.)

### Income is probably too fast

- **Measured, ours:** one collector brings $600 about every 14 s.
- **Measured, original:** $1,800 in 42 s with two Chinooks, so about 28 s a trip each.
- The load is the same (8 boxes, 9.6 s to load, 2.9 s to unload). The rest of the original's trip goes on
  speeding up, braking, lining up and hovering, which ours skips.
- **Not a clean comparison:** the original's Supply Center stood roughly twice as far from the yard.
- **Since then** ours speeds up, brakes and lines up as well (section 7, step 4): 24 s a trip at 300 from the
  dock and 28 s at 600 for the EU's Harvester.
- **The GLA's Workers, measured (December 2026)** on Alpine Assault with the Supply Stash right beside the pile, about 150
  from middle to middle (reckoned from a screenshot, so give or take 15): one brings $75 every 7.6 s in the original, 8.0 s in ours; six bring $2,740
  a minute in the original, $2,810 in ours. Six wait for one another in both, about 10 s a trip. So the GLA's income is Zero Hour's.

### The computer opponent

- **Measured, ours:** against a player who does nothing, Easy China first does damage at 6:47 and has won
  by 7:44. Seeds 1, 7 and 11 gave the same match to the second, so the seed changes nothing here.
- **Since Easy plays by the original's teams** (section 7, step 2): the first hit comes between 7:20 and 7:29
  on that map (8:25 to 8:29 for Prism and Critical Mass, whose signal comes every 240 s), from 3 to 10 units.
  A player who has built nothing still loses the lone Command Center to them, between 8:16 and 11:09.
- **Seen, original:** Easy China first hit the base at about 8:55, did little and had not followed up by
  10:40. It had lost troops to two of my attacks, so this too is only a hint that ours is harsher.

## 3. Timings

| | Original | Ours | Verdict |
|---|---|---|---|
| Power plant, first building | about 21 s | about 11 s | **Ours twice as fast**; half speed without power since step 4 |
| Bulldozer before any power | slower than its nominal 5 s | 5 s | **Ours faster**; 10 s since step 4 |
| GLA Worker, nominally 3 s | 6 s each, five in a row | 3 s | **Ours twice as fast**; 6 s since step 4 |
| Supply Center | about 16 s | 10-12 s | Ours faster; not explained, perhaps the bulldozer's drive or power |
| War Factory | 15 s | 15 s | Equal |
| Crusader / Aegis | 10 s, then 3.25 s for the door (read) | 10 s | Ours faster; with the door since step 4 |
| First three tanks out | about 3:20 | about 2:48 | Ours earlier, though I did not play both the same way |
| Tanks killing Red Guards | about 40 s a squad | 35-51 s (bench: 3 Aegis v 4) | Equal |
| Three tanks killing a Barracks | about 21 s | 11 s (bench, already in range) | Unclear; the figures match, so the original's may include driving up |
| Aegis against Warlord, alone | not measured | 13 s, the Aegis wins | - |

**Why the opening differs (read).** With no power plant and nothing drawing power, the original counts
the supply ratio as 0, not 1 (`Energy::getEnergySupplyRatio`), and builds at its slowest, half speed. Ours said
"supply covers demand" and built at full speed. The GLA has no exception in the code or the data, and the Workers
timed above confirm it: it builds and trains at half speed all game. Ours does the same since step 4.

## 4. Map textures and artifacts

**Since fixed** (for all official maps): ground colours by terrain type, asphalt and the other road types at
their real widths, the railway, frosted grass and fallen leaves, the scorch blotches, rock with cracks and
ledges on cliffs, a texture for each kind of ground, town and freight yard buildings by what each is on the
map, at its size and turned as it stands there, under snow on winter maps, the train on curved track, the roads with round corners, trees of the original's sizes, the map's own land outside it, a soft edge of sight, black
unexplored ground, and snow on the players' buildings in winter. The table below is what was seen before. Still open: large rock formations.

All on Alpine Assault. Places are given on our map view, with the EU base at the top.

| Where | Original | Ours | Cause (read) |
|---|---|---|---|
| Everywhere | Dark green grass with visible blades | Yellow-brown sand | `terrain.rs` `color`: "grass" is mixed from ochre and dirt, measured on the 2013 alpha's savanna. Every imported map gets that palette, whatever its climate |
| Roads through the town and past both bases | Grey asphalt with a centre line and kerbs | Broad sandy tracks | All road types are drawn as one dirt road (`Layout::from_sim`). This map has 58 pieces of asphalt, 166 of dirt, 12 of gravel, 9 of pavement |
| Railway round the hills and through the middle | Rails, sleepers, level crossings, tunnels, a train | **More dirt road** | A bug: `TrainTrack` (147 pieces) matches the word "track" in the same list. It is also why the map looks crossed by far too many roads |
| Tree-covered hills left and right | Grass with thin, patchy frost | Smooth pure white blobs with soft edges | `GrassLargeType1Snow` contains "snow", so it becomes full snow (`Ground::of`) |
| Cliffs, all hillsides and the ramps | Purple-grey rock with cracks and strata | Smooth dark brown dunes; shaded parts go black | One flat rock colour per vertex, with no rock texture and no cliff mapping |
| Under the autumn trees | Red-brown fallen leaves | The same sand | The "Leaves" grass types are not told apart |
| Ground close up | A texture with its own character for each type | One repeating speckle on all ground; blurred colour steps | Colours sit on a 3-unit grid, one detail texture serves everything, and the original's blend layers are not read |
| Freight yard in the middle | Red loading crane, containers, huts, walls, paved yard | Scattered shanties and a few houses | Buildings a squad can enter become one of our three house types; crane, train and tunnels have no model |
| Town | German town houses, pubs, a school, a petrol station | Tin shanties, as in a desert village | As above: the house type ignores the map's setting |
| Trees | Large, bright yellow and orange, seen from afar | About half as tall beside the buildings, dark red, easily lost | Own size and colours in `terrain/plants.rs` |
| All over open ground | Clean, apart from battle damage | Black blotches like old craters, and wrecks | Our own scorch marks and litter, made for the savanna and laid on every map |
| Outside the map | Never seen | A wide empty brown skirt with a straight cut edge and a ring of boulders | The 120-unit apron and ridge |
| Edge of sight | Soft; unexplored ground is black | Steps and straight edges; unexplored ground still shows faintly | Fog drawn on a 3-unit sheet at 88 % darkness |
| Screen corners | Evenly lit | Darkened a lot, so units near the edge are hard to see | The deliberate "spotlight" look in `docs/STYLE.md` |

Some of this was chosen: `docs/STYLE.md` asks for warm savanna and dark corners after the 2013
footage. That suits desert maps. The fault is that it is laid over alpine, winter and city maps too.

## 5. Other differences noticed

- **Building in the unknown:** ours lets you place a building on ground you have not explored, and the
  red outline gives away what is hidden there. The original refuses. **Fixed.**
- **New building sites** gave sight at once in ours. **Fixed.**
- **Minimap:** the original takes orders on it; ours only moves the camera. That is deliberate (`input.rs`).
- **Range in the tooltip:** the Aegis tank says 38 where the figure is 150, so a player cannot compare
  it with anything.
- **Better in ours:** tooltips, game speed and pause, collector count, `+600` over the Supply Center,
  and a wider screen.

## 6. Suggested order

For the maps everything is done but the large rock formations. For the rules see the end of section 7. For the look:
contrast and side colour at the default zoom, darker chimney smoke, a proper supply yard, and a visible load under
the collector.

## 7. The rules, read against the original's source

Read on 26 December 2026 in `vendor/superhackers/GeneralsGameCode`, which says where its fixes depart from
retail, with the 1.04 data. `vendor/ports/GeneralsX` is the same code made to run on Linux and macOS and adds
nothing to the rules. We read how a rule works and write our own; no code is copied. Everything here is **read**
on both sides unless it says otherwise; what has been changed since is marked. Distances are the original's.

### Missing

| What | Original | Ours |
|---|---|---|
| GLA holes | A destroyed GLA building leaves a hole of 500 hit points; after 20 s a free worker rebuilds it | **Done** (`holes.rs`) |
| Salvage | A vehicle killed by a GLA salvager leaves a crate: up to two better weapons or armour, else a 25% chance of a rank, else $25-75 | **Done** (`salvage.rs`) |
| Retaliation | Hit within 200, a human player's idle units within 120 strike back and return | **Done**, with the option to turn it off |
| Poison | Goes on for 3 s after each touch, the same damage every 0.1 s, on infantry; healing stops it | **Done** (`fire.rs`) |
| Fire | The Inferno Cannon's shells leave burning ground, three close together a firestorm; what is flamed burns on | **Done**, for the APA's Fighters too, and the Dragon Tank's wall of fire: 120° of flames that creep outward for four seconds. The original's computer player never lays one (its script asks for it, its tanks lack the module), nor does ours |
| Garrison | +33% range, +25% damage | **Done.** Houses, bunkers, the EU Cannon Turret (four men), the GLA's Tech Lab and the Air Transport; vehicles give nothing there either |
| EU Harvester | Carries eight, drops men by rope | **Done** (`ropes.rs`): eight places, three for a vehicle, and its Recon Troopers come down on four ropes, to the ground or into a held house, where each takes on two. It hovers to take people in and doesn't land; stop it first, as it won't wait for them while it collects |
| EU Fox | Five men ride in it and fire out; they die with it | **Done** (`garrison` in `units.toml`) |
| Skyhammer's two Harvesters | A plain one for $950, and one for $1,200 with more armour, once there is a War Factory, whose eight passengers fire out | **Done** (`eu_combat_harvester`) |
| Men ride to the attack | The USA's and the Superweapon General's computer loads its men before each attack on a base, and lets them out of what is nearly destroyed | **Done** (`loads` in `opponent.toml`), Normal and Hard |
| EU Battle Drone | Comes down to its vehicle, welds at once below 60% and up to the full while that neither fights nor drives | **Done** (`World::welds`), and the drones fly at Zero Hour's 40 and 60 |
| EU Cannon Turret | Lobs its shells, slower the nearer the target (75 to 300 a second); they follow it, as a tank's do | **Done** (`near` in `speed`) |
| Skyhammer's carpet bombing | Costs a point, from the first rank on | **Done** |
| Skyhammer's planes | His Raptor finds who hides within 200; his Comanche takes 100% where the side's takes 120 or 130 | **Done** |
| Pilots | Out of a destroyed Humvee, tank, plane or helicopter of some rank comes its pilot, who gives the rank to another vehicle; the computer's looks for one within 300 | **Done** (`pilot` in `units.toml`, `crate::bail`), for the EU as for the USA |
| Hijacker | Rides along in what he took if its crew can get out, and is there again when it is destroyed; both get the higher of their two ranks; no vehicle is hijacked twice or with passengers in it (`HijackerUpdate`, `ConvertToHijackedVehicleCrateCollide`) | **Done** (`Entity::thief`, `crate::bail`). Left out: the vehicle sees as far as he does |
| Who lives in a building | 2 to 10 Rangers run out of the USA's buildings as they are destroyed | **Done** (`survivors` in `buildings.toml`) |
| EU Rocket Trooper | Guided missiles: within 200 of a vehicle or aircraft and after a second's aim, 40 twice a second until it is destroyed or 250 away; the computer's use them | **Done** (`lock` in `abilities.toml`) |
| EU Sentry Drone | Sets up for a second before it fires, packs up for one before it drives, and gains no rank | **Done** (`deploy`) |
| EU Heavy Assault Laser | While no missile comes its point laser burns soldiers within 65, 100 a second | **Done** (`burns` in `guard`) |
| EU Commando's charges | 8 remote and 10 timed at most, one of them on a target, whichever kind; he walks 100 away from each | **Done** (`most`, `flees`) |
| EU APC | Can be sent to clean an area, 300 around a spot | **Done** (`wash`) |
| EU Sniper | Hidden while still, even shooting; detects at 200 | **Done** |

### The GLA's own

Read on 31 December 2026 against the 1.04 data and EA's released source of Zero Hour.

| What | Original | Ours |
|---|---|---|
| Demo Trap | Goes off near an enemy or only on command, as its owner switches it; beeps for a second before the blast, however it ends | **Done** (`blast_delay`, "Only on Command"), with a light that blinks for that second |
| Stinger Site | 20 a missile on the ground, 30 at aircraft; AP Rockets improve only the first | **Done** (`air_damage`, `ground`) |
| Sneak Attack | The ground hurts as the tunnel comes up: 10 within 35 at once, 50 within 50 after 1 s and again after 2.5 s. The tunnel leaves no hole | **Done** (`quakes`) |
| Saboteur | Command center, superweapon and Strategy Center: what they charge starts over. Internet Center: off for 15 s, its hackers too. Factories 30 s, power for all plants 30 s, $1000 from a supply center. Nothing else can be entered; the drop zone's module is commented out | **Done** (`Def::sabotaged`), the AntiOrcCoalition's buildings by what they do |
| Scud Storm destroyed | Leaves a medium pool of toxin: 2 each half second within 80, 30 s | **Done** |
| Hidden men in a house | One with only Jarmen Kell, a Hijacker or a Pathfinder in it stays nobody's to look at, even as they fire, until a detector finds them | **Done** (`furtive`). Who suspects it can have it fired at, and the computer doesn't know either |
| Technical | Carries five soldiers, who don't fire out of it and lose 10% with it | **Done** |
| Bomb Truck | High explosive and bio bomb can both be bought; a button sets it off. The bio bomb leaves 2 each half second within 80 for 30 s, 2.5 with Anthrax Beta. The Toxin General's starts plain and buys it | **Done**; ours was 15 within 140 for 45 s |
| Toxin Tractor | Sprays a spot for as long as it is told to, 2 each fifth of a second within 75, and the ground stays poisoned ten times as long, 180 s at most. Destroyed it leaves a small pool; at the top rank it has the improved toxin | **Done** (`taint`, `masters`) |
| Battle Bus | Its first end throws it into the air and costs those inside half their health; the wreck goes a second after the last has left | **Done** (`wreck_harm`, `crumbles`) |
| Terrorist | Goes off by himself, or when blown up, burnt, lasered or run over; shot or poisoned he just dies | **Done** (`disarmed`) |
| Booby trap, capturing | 7.5 s between two traps; a building taken teaches a Rebel 12, a Ranger 15, a Red Guard 4, Black Lotus 20 | **Done** |
| Car bombs | Only out of civilian cars, which stand about on the maps | Out of any vehicle without a crew: our maps have no cars yet, and by the original's rule nobody could ever make one |
| AP Rockets | Better the Scorpion's rocket too, which its arms dealer sells | **Done** (`missiles`) |
| Anthrax Beta | Also makes the poison of tank shells worse: 2.5 within 7.5 in place of 2 within 12 | **Done** (`narrow`) |
| Toxin General | Has Toxin Shells and Anthrax Beta from the start; the Scorpion's rocket is bought. Bus $1100; no booby traps, no netting. His Terrorist leaves poison and does 200 within 10 more, whatever he dies of. Anthrax Gamma: 40 a missile of the Stinger Site on the ground and 50 in the air | **Done** (`starts_with`, `parting`) |
| Stealth General | A net for every building, $500 and 5 s each; the Hijacker is hidden on the move; no booby traps | **Done** (`netting`). The data also hide Workers for 20 s as they leave the stash, but those have nothing that could hide them: in the original it does nothing |
| Demolition General | Booby traps from the start, no Anthrax Beta, the Scud Launcher explosive only, the truck high explosive only. Jarmen Kell lays timed charges (10) and remote ones (8), one to a thing | **Done** (`may_charge`), the same for the EU's Commando |
| Suicide bombs | On command 500 within 18 and 300 within 50, for who is merely shot 50 within 60. Workers, tunnel and Battle Bus too; the Stinger Site 1,400 on command and 500 destroyed, the Combat Cycle and Scud Launcher 500 destroyed. Command center, palace, black market and cycle have the button, but no weapon to it, so that it does nothing | **Done**; there is no button where it would do nothing. The bus becomes its wreck first, which can go off in turn |
| Combat Cycle | It is what its rider makes it. A Rebel comes with it, with Short Fuse a Terrorist, and a Worker, RPG Trooper, Agent, Terrorist, Hijacker or Saboteur can take the place. Each brings his weapon, his rank and what hides him; the Terrorist's is slower and a bomb (700 within 20, 100 within 50). Left alone it falls over within 1.5 s. Shoot the rider and it does so too, or is wrecked if it was moving | **Done** (`riders`, `g2-sim/src/riders.rs`), leaning into its turns, its rider thrown off when it is destroyed |
| Angry Mob | Nobody sees or hits the mob itself, only its ten people of 50 hit points: five at once, then one every 5 s, and another 30 s after each loss as long as one lives. They have pistols, stones (40) and petrol bombs (40 within 11); the upgrade gives all but the last a rifle (20, range 120). They run at 32 to catch up beyond 40, and who stays lost is gone. One kill, for the whole | **Done** (`people`, `g2-sim/src/mob.rs`) |
| Fake buildings | Command center, barracks, supply stash, arms dealer and black market at a quarter of the price, with a quarter of the hit points (barracks, stash and market an eighth), soon built. Nobody but the owner and his allies can tell, by a mark on the ground. They go off when destroyed, sabotaged or told to: 200 within 50 and 50 within 200, for everybody. The other three quarters make one real. They open nothing and make nothing, but count as buildings their owner lives by | **Done** (`role = "fake"`), on a second page of the Worker's menu. The computer never builds them, as there, and takes a person's for real |

### Different, and it shows

| What | Original | Ours |
|---|---|---|
| Idle and attack-moving units | A human's take only targets already in range and don't follow; the computer's look further | **Done.** The computer's still look 60 beyond their range |
| Ordinary buildings | A human's units leave them alone unless told | **Done**, and turrets, bunkers and the men in a vehicle can be told; only the Rocket Site takes them by itself. A guard spares nothing |
| Artillery | Never fires on its own when idle | **Done**, with the Shadow Tank, the Combat Cycle and planes in the air |
| Hidden units | Rebel, Commando, Agent and Sentry Drone hold their fire while hidden | **Done** |
| Cliffs | Burton, the Saboteur and the Combat Cycle cross them, by hand at 20 and slower where it is steep, on wheels at 120 | **Done** (`climb.rs`) |
| Buildings in the line of fire | Block direct shots, whosever they are and however low | **Done** (`sight.rs`), for base defences and those inside something too. Shells, planes and what is fired at them go over; a target right behind a wall can still be hit. Who is blocked drives to the nearest spot with a clear view |
| Fog | Closes 5 s after the last look | **Done** |
| A column that attacks | Each unit goes to the nearest spot in range where no other stands or is going to | **Done** (`World::fan_out`). Before, they drove straight at the target and queued behind the first to fire: of 12 tanks in a file 7 fired before a command center fell, now 11 do |
| The minimap | Needs a radar: the Command Center's upgrade for China, a van for the GLA | **Different on purpose:** always on, for every side |
| Base defences and research | Gattling Cannons fire at twice their rate from the second shot, three times from the sixth, and Chain Guns, AP Rockets and Toxin Shells are for turrets too | **Done.** Before, a building's gun neither spun up nor got anything from research |
| China's reactors and silos | Blow up and leave radiation, 15 every 0.75 s for 30 s within 50; the Nuke Cannon leaks a little | **Done** |
| The Helix's Gattling Cannon | A gun of its own beside the one in the nose, which finds what hides within 200 | **Done.** Before, it took the other's place and found nobody |
| The ECM tank's beam | Reaches nothing in the air | **Done.** Before, it could be told to fire at aircraft, to no effect, and brought down the AOC's drones; those it still throws off course within 150, as it does missiles |
| Black Napalm | A MIG gets another missile: 75 explosion, half as hot a fire again, its rack full in 2 s; the Helix's bomb burns half as hot again. The Nuke General's get nothing | **Done** |
| Who comes by parachute, from nowhere or inside a new carrier | Is trained like whoever comes from the factory, so the generals' veterans are veterans | **Done.** Before, recruits |
| The Infantry General | The Helix takes eight, no vehicles, and only the bunker (500, 20 s); carrier and outpost heal 2% and 1% a second, twice that with Subliminal Messaging, and quicken fire by a quarter; half the health of who is inside is lost with them; three Tank Hunters in the outpost; the Internet Center pays every 1.6 s; Black Lotus is quicker, disables from 300 for 20 s and steals 1500; the third drop brings 15 | **Done** |
| The generals' ECM tanks | Look for vehicles to stop by themselves, unlike China's own | **Done** |
| The Nuke General's MIG | With Tactical Nukes, from the silo, a small nuke: 150 within 50, 50 within 60, radiation for 30 s, the rack full in 2 s | **Done**, but for the shock wave. Before, half as much damage again, from the airfield |
| TNT | A Tank Hunter sticks a charge to a vehicle or building that goes off after 10 s, 500 within 10 and 150 within 50, one's own too, and runs 100 away; the next after 7.5 s | **Done** |
| A Hacker who leaves | Packs up first, 2.6 to 7.7 s, if at work on the internet in the open | **Done.** Breaking off any other hack is as quick there as here |
| The EMP bomb | Takes no sides | **Done** |
| What a Hacker can shut down | What can be captured: no turrets, bunkers, Speaker Towers, Internet Centers | **Done** |
| The Helix's bomb | Bought for each, 800 and 20 s | **Done.** Before, researched once for all for 1500 |
| Chain Guns | At China's War Factory | **Done.** Before, at the tech lab |
| Badly damaged units (below 35%) | Slower: riflemen 20 to 10, Humvee 60 to 30, Crusader 30 to 25; most of China's tanks aren't | **Done.** A formation goes at the pace of its members when whole; who is damaged falls behind |
| Starting and stopping | Overlord, bulldozers, Nuke Cannon, helicopters take their time, and tracks turn before they drive | **Done**, but for the Overlord's quicker start with nuclear tanks |
| Groups | Each at its own pace, unless in formation | **Done**, with the formation (Y; the original's Ctrl+F), which keeps its shape on an attack-move too. The computer's teams keep together on their way to the enemy and hunt each at its own pace, as the original's scripts have them do |
| Who is inside when it dies | Nothing for houses, bunker and palace, 10% for four carriers, 50% for the Internet Center, death in the rest | **Done** |
| Emptying a garrison | A flash bang kills up to ten, flame and toxin shots two each; bunkers are proof; below 35% a house throws its men out | **Done** |
| Veterans | From elite on 10 hit points a second, after 5 s of peace | **Done** |
| Empty houses | Can be shot down: what goes off beside one hurts it, and Ctrl has it fired at. Nine in ten have 2000 hit points | **Done**, with 2000 for all (500 to 1500 before), and vehicles without a crew likewise. Whoever fires at a held house stops once it is left. Nobody aims at an empty one unasked |

### Shared rules

Read again in January 2027, each against the 1.04 data.

| What | Original | Ours |
|---|---|---|
| Selling a supply building or a tunnel | For a figure of its own (`RefundValue`): 400, 450, 650 and 100 | **Done.** The AntiOrcCoalition's sells at China's share |
| What can't be captured | Tunnels, the Palace, the Internet Center, base defences | **Done.** A Supply Drop Zone can be |
| Who mends whom | A war factory any ground vehicle of its side's, an airfield any helicopter, a barracks any soldier of its player's | **Done** (`World::mends_at`). Where a helicopter has no airfield, and for boats, which 1.04 doesn't have, it is still where they are made |
| A friend's carriers | One may get in while nobody he can see is inside; buildings and tunnels are shut to friends | **Done** |
| Getting out | One after another from vehicles and the Internet Center, 0.1 to 0.5 s apart; all at once from houses, bunkers and tunnels | **Done.** Who is driven out or killed with it still leaves at once |
| Hiding again | After 0 to 2.5 s by unit, counted from stopping too; some show while they are hit, some do all but shoot unseen | **Done** (`hides_after`, `sly`, `shows_hit`) |
| Superweapons | Everybody sees them once they stand | **Done** |
| Magazines | The Rocket Buggy's and the Comanche's rockets fill up again after a pause in the firing | **Done** |
| Speaker on an Emperor, an Overlord or a Helix | Mends and spurs its carrier too | **Done**; a Troop Crawler's leaves it out, as the original's |
| Force fire | Ctrl and a click: at a spot on the ground, at one's own or a friend's | **Done** (Ctrl + right click; attack-move is O now). Buildings can't, as yet |
| Planes on guard | Circle over the post, land to load and come back; the Raptor and the MiG can be told to take aircraft alone | **Done** (K, P) |
| Letting one man out | A button with each one's picture | **Done** |
| Scatter | X: everybody runs four of their own radii away from the middle | **Done** (I; X is taken). Not for planes |
| The radar | A right click sends the selection there, attack-move works there and powers can be aimed there | **Done** |
| Force move | Alt, but left out of the retail key map | Not built: nobody has it in 1.04 |

### What is seen of units and buildings

| What | Original | Ours |
|---|---|---|
| Tracks or wheels | As the model has them: tracks leave their marks, a wheeled vehicle is thrown up as it dies | **Done.** Ours went by speed and weapon, so six lorries left tank tracks and one drone on tracks none. Springs and the sound of the engine follow the model too |
| Vehicles on slopes | Tip with the ground, on their springs; light ones bounce | **Done.** All stood level before. Zero Hour's spring figures |
| Steering | Front wheels turn with it, the bike leans | **Done**, with each vehicle's own lock |
| Tyre tracks, exhaust | Two lines behind wheels; smoke from bulldozers, bikes and the Helix | **Done** |
| The Scud's missile | Gone from its rail until it has loaded anew | **Done** |
| Helicopters in flight | Nose down with speed, banking with a slide; the Helix sways | **Done**, with Zero Hour's springs: 9 degrees for the Longbow, 23 for the EU Harvester |
| Jets in flight | Nose along climb and descent, trails off the wingtips, flame at take-off | **Done** |
| Aircraft shot down | A helicopter comes down in a ring, turning ever faster, loses its blades and trails soot; a jet rolls and blows up twice | **Done** |
| A man on a parachute | A soldier hanging in the straps | **Done**; two cylinders before |
| A building hurt | Smokes below 70 %, burns below 35 %, from up to 14 spots, bursting as it crosses each line; broken walls | **Done** but for the broken walls: the same lines and as many spots, on the roofs |
| Superweapons | The silo's doors open 8 s before it is ready, steam comes out, and shut behind the missile; the particle cannon unfolds and packs up; nine Scuds leave one by one and new ones come up | **Done** (`arms.rs`) at Zero Hour's times; how long new Scuds take to come up is ours, 4 s |
| What is bought | The TOW on the Humvee, the Sentry's gun, pods on the Comanche, bombs on the Helix, the Scorpion's rocket, another rack on the Rocket Buggy; control rods, more dishes on the Internet Center, fortified and camouflaged houses | **Done** (`worn.rs`, `sculpt/extras.rs`). Composite armour, chain guns and the like show nothing in the original either |
| Power plants past their limit | Sparks from control rods and overcharged reactors | **Done** |
| The technical | Three different chassis; its gun looks around while it has nothing to do | **Done**, the Sentry's head as well. Salvage shows on all three |
| The Battle Drone | Comes down to the vehicle it repairs and welds | **Done** |
| A vehicle hurt | A small blast and smoke below 35 % | **Done** but for the battered models |
| Life in a base | The GLA's houses smoke, a fire burns at the barracks, coloured smoke marks the drop zone | **Done** |
| A factory at work | Its machines move while it builds, a supply center's while it is unloaded | **Done** for the cranes: they stand still otherwise |
| Trees | Fall over before vehicles, bounce and sink; bushes bend aside | **Done** for what the player sees happen |
| A wheeled vehicle blown up | Its wheels fly off one by one, and the bike's rider | **Done** for the front wheels |

### Economy

| What | Original | Ours |
|---|---|---|
| A collector's trip, 300 and 600 to the dock | Chinook 24 and 28 s, truck 21 and 36, worker 20 and 44 (modelled from the locomotors, within 2 s; fits the 28 s measured); worker right beside the pile 7.6 (measured) | **Done:** 24 and 28, 21 and 36, 20 and 45, worker beside the pile 8.0 (measured in the sim). Before: 15.6, 14.1 and 20.5 at 300 |
| How many a dock serves | One while it loads; the maps have 575 docks and not one of the yards that keep others waiting until it has left | **Done** |
| Loading | A box of 75 at a time, 1.2 s each for the Chinook and 1 s for the truck, and as long again before it leaves. It leaves at once with the last box of a small pile, and keeps what it has when called away | **Done:** the time was right before, but the whole load came at its end. Every pile is left at once with its last box |
| Factory doors | Open before the unit is there, and the next one waits: 3.25 s, China 4, GLA 2 | **Done**, and seen: roller doors, folding and sinking hangar doors, sliding leaves; one a plane's stand. The AOC's drone field has none. Units come out of the front, however the building is turned. Vehicles are drawn driving out through the doors (`leave.rs`); in the rules they stand in front of the building from the first, where the original has them drive out |
| A building site | Starts at one hit point and gains as it is built | **Done.** Nor does anybody learn from knocking one down |
| Building without a power plant | Half speed, the GLA all game (measured) | **Done** |
| Short of power | What Zero Hour marks `POWERED` stops: Patriots and Gattling Cannons neither fire nor find who hides, Speaker Towers help nobody, superweapons neither charge nor fire and the particle beam fades within two seconds. All else works on, and everything still sees | **Done** (`needs_power`), the Eavesdropper too. The Gattling Cannon finds who hides within 200, ours as well |
| Shock waves | Some explosions throw the units near them through the air: the bombs of two generals' Auroras, the Demolition General's trap, bunker busters, the largest powers. They fly off at the wave's force over their mass, tumble, and bounce; the drowned and the overturned die only if a second wave catches them in the air | **Done** (`thrown.rs`) for the bombs of Zenith and Skyhammer, the Blast Trap and Bunker Busters. Ours hold their fire meanwhile, and parked planes stay where they are |
| Selling | About 6 s, the money at the end | **Done:** it can be shot down meanwhile, and then pays nothing |
| Idle bulldozers | Repair what is damaged within 150 (the computer's 300) after 5 s, or clear mines there | **Done**, the GLA's workers too. Told to hold their position they stay |
| Shut down | Microwave, interference, pulse bomb, hacker, saboteur, leaflets, a change of battle plan, a crew that is gone: the engine skips every update of what is disabled, unless it is only being carried (`GameLogic::update`, `getDisabledTypesToProcess`). So units and buildings find nobody who hides (`StealthDetectorUpdate`), though they still see, superweapons neither charge nor fire (`SpecialPowerModule`), the particle beam fades and a Scud Storm's next rockets wait, as the building fires them itself. A nuclear missile that is off is off | **Done**, one rule for all (`Entity::works`). There a disabled command center can't call its powers either; ours only stops charging them |
| Collectors in each other's way | Aircraft never collide. On the ground one that is blocked for a second no longer minds those that don't go its way, and as a last resort nobody at all for 2 s (`AIUpdateInterface::blockedBy`, `processCollision`) | **Done** (`lanes.rs`): those that fly turn aside where they can, else pass over; on the ground a second, then 2 s through. Before, those of different roads could wedge each other for good |
| Collectors whose yard is empty | Look within 700 (the computer's 1400) of where they stand, a person's only at docks already seen, then wait by a supply center and look again. One they are sent to may lie anywhere | **Done**, with a notice when a dock runs dry. A collector whose supply center is gone waits with its load for the next |
| Placing a building | Only in sight, on ground that varies by 10 at most, 30 from the map's edge, where the bulldozer can get to, clear of enemies and of who can't step aside. The computer needn't see the spot or get there, and takes a slope where nothing near is level | **Done** (`World::may_build`), with the reason when refused. An enemy one doesn't see doesn't count, where 1.04 gives it away |
| Ground under a building | Levelled as the work begins to its mean height, or that in its middle if it is lower, and a cell further round; only ever lowered, and it stays level. What may be built beside it and lines of fire go by the new ground. What the map starts with levels nothing | **Done** (`World::level_ground`), but for the original's steps of 0.625 in height. The picture (`terrain/land.rs`) also fills the low side and levels the ground under what the map starts with, and shows an enemy's only once the building has been seen |
| Superweapons | As many as one pays for, each with a timer of its own, unless "Limit Superweapons" is ticked when the match is set up: then one a player, a hole of the Scud Storm's included | **Done**, for skirmishes and network games, off at first as there; "None" on the same list is ours. The computer keeps to it |
| What a strike shows | Who uses a power that strikes sees 250 around the point for 30 s, for the nuclear missile, the Scud Storm and carpet bombs 40 s, from the moment of the order. The particle cannon's beam clears 50 around itself on its way as well | **Done** (`reveals` in `powers.toml`), the AntiOrcCoalition's strikes too. Drops, ambushes, repairs and hacks show nothing, as there |
| Called planes | Come over the edge nearest the building that calls them, straight at the spot, and let go well before it: A-10 missiles from about 450, 380 and 320 away, a carpet from 280, a fuel air bomb from 70, the heavy one from 210. What a plane still carries when it is shot down is lost, what it let go of is not. The heavy fuel air bomb and the air general's carpet come by B-3, at 200 instead of 125. The A-10 also fires its gun on the way in | **Done** (`powers.rs`, `release` in `powers.toml`; `tests/called_planes.rs` measures it against defences). Ours let go only over the spot before. Plane and bomb fall apart in height only in the picture; ranges are flat in both |
| Gunship | 40 % armour against guns and rockets; comes from the far corner; its gatling gun fires every frame. A person aims it: it is selected as it comes, and only takes targets within 25 of its aim. Without one it goes on firing at the spot, strafes to a new aim by 20 a frame, and the howitzer follows after 0.4 s. The computer's also looks through the whole circle of 200 | **Done**. It is selected at the call, each order is its aim, and both circles lie on the ground for its player (`target.rs`) |
| Countermeasures | Also for what is called in. A missile is lured away as it is fired, 30 % of them, for 5 s from the first one (7 s for the big planes), then not again until the plane has landed; the Comanche makes more after a second. The B-3 lures 50 %, the air general's only 30 | **Done** (`lasts`, `again`), 50 % for every heavy bomber |
| Particle beam | Ten seconds and two more in which it fades, as wide as it gets only after the first two. It hurts what has its middle within reach, planes too, and what it leaves burns on for four seconds. Sent on twice within half a second it goes twice as fast | **Done** |
| Who notices a plane | A unit by itself only within 2.2 times what it watches (`VisionRange`), the computer's twice that, so a Quad or a Gattling Tank opens up at 330 or 300, not at the 350 its gun reaches. Turrets at their full range. The Gattling Cannon spins up like the tank | **Done** |
| What makes a turret better | Chain Guns give the Gattling Cannon 25 % more damage, AP Rockets the Stinger Site against the ground only, the toxin general's upgrade both | **Done**. All of it stood in our figures, and the spin-up with it, but a building's gun never looked at them |
| Aiming a power | A target on the ground under the pointer, as large as the power reaches, throbbing once a second, in the colour of the power | **Done** (`target.rs`, `circle` in `powers.toml`) at the original's sizes: red for harm, green for help, white for looking and guarding, gray where it can't be used. The orbital cannon also shows the way it will burn, which is ours |
| Supply Drop Zone | Selected, it counts down to the next drop | **Done**, with a bar over one's own as well |

### The computer opponent

The original's is a set of scripts, which we read from the game's own file.

| What | Original | Ours |
|---|---|---|
| Easy's attacks | A signal at about 7:00 and then every 210 s, with small teams of fixed make-up | **Done**, the same in a skirmish. Missions keep the old waves |
| Hard's money | Given $10,000 at about 0:40 and 3:10, $15,000 at 6:30, $20,000 at 12:20 (the GLA less at first), more for its laboratories, superweapon and new supply centers | **Done**, the same in a skirmish |
| Normal and Hard | Attack from about 3:00 every 90 s, or as soon as a first team stands; never weigh the odds | **Done:** teams of the original's make-up, five waves on Hard and four on Normal, at its times. Missions keep the old army |
| Artillery that sets up | Nuke Cannons go to the front with the fourth and fifth wave's teams ("China H 4TH Wave Artillery F" and its like) | **Done:** the APA's Sunstorms leave with their squads. They were trained for them and then stood at home, where they also kept their squads from being made again |
| Orders of a team | What it can't go without first (`AIPlayer::buildSpecificAITeam`) | **Done**, over all squads that are being trained. A Battle Bus used to come after every tank the others would have liked, and its eight men waited for good |
| China's Hackers | One at a time, before every other team (priority 1000, the waves' 100 to 140): two on Easy and four on Normal as soon as it has an Internet Center, twelve on Hard from its Propaganda Center on; on the last two not while its base is attacked. $750 for each, but not for the Tank and the Nuke General ("China N Hackers", "China Build Condition - Hackers N", "China Behavior - Hacker Enter IC" and their like) | **Done** (`[hackers]` in `opponent.toml`). Before, only with $2,000 to spare and sent at enemy buildings first, so that in a poor match the center stood empty. Hard's teams also say `teamVeterancy` 3; the engine reads that (Team.cpp:760) and never uses it, so they start without a rank here too |
| Money at the start | On every level: the USA $2,200, China $1,600, the GLA $200 ("USA Give AI money to cover bug" and its like) | **Done** (`[start]` in `opponent.toml`), the AOC as the GLA |
| What it researches | By a list for each side and general, each with its own condition and $0 to $5,000 in hand: the TOW from two Humvees on, Supply Lines with the Strategy Center, Chain Guns from eight Gatling Tanks or two turrets on, Nuclear Tanks, Uranium Shells and some more only on Hard ("USA Upgrade to TOW", "China Upgrade Nuke Tanks", "USA CT - Air Upgrades" and their like) | **Done** (`[[upgrades]]`). Before, whatever bettered enough of its units, with $2,000 to spare beside the price: late or never, and Normal had what is Hard's. The original tries once, and is done with it if it can't pay; ours waits |
| The Strategy Center's plan | Always Hold the Line ("USA Use Battle Plans") | **Done**; it was Bombardment |
| Control rods | As soon as the first reactor stands ("USA Upgrade Power Plant - N") | **Done**; they came only once power was short |
| A building it has lost | Another after 30 s (`RebuildDelayTimeSeconds`) | **Done**; it began at once |
| Drones | On the vehicles of the team that answers the enemy: Battle Drones for 25 soldiers, Hellfire Drones for 15 tanks, scouts against what hides ("USA CT - Infantry Build BDrones" and its like) | **Done.** Every vehicle had one, with $2,000 to spare |
| Mines and camouflage netting | Hard's only: mines with a Propaganda Center and more than $10,000, neutron mines with a silo and $15,000, netting with $5,000, the Stealth General's with $3,000 ("China Mines", "China Mines EMP", "GLA Camonetting Upgrade") | **Done** |
| Black Lotus, Saboteur | Only in Hard's fourth and fifth wave | **Done.** Normal trained a Lotus after the other, nearly four a match, and lost them |
| Where China's reactors stand | 127 or more from the other buildings but Speaker Towers (`SkirmishBuildList` in AIData.ini), so that one going up takes nothing along | **Done** for the APA's power plants and silo, as far as there is room |
| Ways in | Middle, flank and back, by team | **Done**, along the paths the maps' authors drew (all 85 of the original's skirmish maps have them) |
| Harassing | Hard sends teams after supply trucks | **Done** |
| Sight | Sees everything | **Done** for teams on the attack. Whether a place is safe for a supply center or another building outside the base it tells unseen as well; powers still go only where it has been |
| Powers on Easy | Superweapons only | **Done** |
| Easy's handicap | None in a skirmish; 80% rate of fire and 150% health for the player only in the campaign | **Done**, removed |

It explains what was measured before step 2: our Easy ended an idle player in one push, theirs probes.

### Suggested order

Each step is its own change, with the AI surveys run again after it.

1. **Done. Plain figures and flags:** sight from 1.04, the Spy Drone's hit points, artillery and hidden units that hold their fire, damaged
   speeds, the garrison bonus, veterans' healing, sites that start weak.
2. **Done. Easy:** small attacks at the original's times, no generals' powers, no handicap, and its buildings by the
   original's clock: a turret at 3:20, technology at 13:20, a superweapon at an hour. Its teams are in `opponent.toml`.
   Two differences are left: ours replaces each loss at once where the original waits until the whole team is dead,
   and ours has to find the enemy first.
3. **Done. How units behave:** a person's units take only targets in range and in view, leave plain buildings alone
   until told, and strike back together (`avenge.rs`). The computer's are as they were, but for one thing: turrets and
   houses with riflemen in them now count as much to them as units do.
4. **Done. Economy:** acceleration (`pace.rs`), the collector's whole trip, doors, selling (`sale.rs`), and half speed
   without power, timed in the original first. Collectors whose dock is empty, idle bulldozers and where a
   building may be placed came later. The GLA's computer won four games in five after
   it, as only the other sides' trips were too short ("Balance" in [ZERO_HOUR.md](ZERO_HOUR.md)).
5. **Done. The GLA:** holes (`holes.rs`) and salvage (`salvage.rs`), each step of gear with its own look, and the Battle
   Bus's own armour, which was a plain truck's. The GLA's computer wins more by it, 80% on Hard where it was 63
   ("Balance" in [ZERO_HOUR.md](ZERO_HOUR.md)).
6. **Done. Garrisons, poison and fire** (`fire.rs`): poison that works on in soldiers, burning ground, firestorms,
   vehicles and buildings that catch fire, houses that are emptied or give way, and who gets out of a wreck. Whoever
   poison or fire kills later counts for the one who did it, as TheSuperHackers have mended it; in 1.04 for nobody.
   Buildings block shots since (`sight.rs`), the EU Harvester carries men (`ropes.rs`), a house whose last man was
   killed in it is anybody's again, and empty ones can be shot down.
7. **Done. Normal and Hard:** money, waves and ways in (`ai/squads.rs`, `opponent.toml`), and buildings by the original's
   clock, with its teams that answer an alarm or what the enemy has much of (`[[answers]]`).
   **Since January 2027** its points go by the original's two lists for each side and general, Hard's strikes fall as a
   wave leaves, Overlords and Helixes are fitted out against what the enemy has, squads go for power or supplies first
   where the original's do, empty vehicles get a crew and the EU's hurt go to the barracks. Its Hackers only
   bring in money; they no longer walk off to switch buildings off, which no script of the original has them do.
   Hackers, teams of one specialist, tunnels and demo traps out in the field, and guards that go out to artillery
   came with that.
