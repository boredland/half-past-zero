# Half Past Zero

An open-source real-time strategy game for the browser, on a new engine written in Rust. It plays by the rules of *Generals: Zero Hour* in the setting of the cancelled *Generals 2* ([docs/ZERO_HOUR.md](docs/ZERO_HOUR.md)). The name is what became of the hour: it ran late. Not affiliated with or endorsed by EA. All trademarks are the property of their respective owners.

**Play it in your browser:** <https://half-past-zero.boredland.workers.dev/play/> · **Website:** <https://half-past-zero.boredland.workers.dev/>

The engine needs no game files. EA's GPL release of *Generals/Zero Hour* in `vendor/` is reference for the engine: no code from it is ported or copied into `crates/`. The one runtime use of `vendor/` is map data: the original Generals and Zero Hour **maps** can be played, read at runtime from EA's GPL map sources (`vendor/ea/CnC_Modding_Support`, a git submodule) and never copied into this repository. All art is original and procedural: meshes built from primitives, generated terrain and textures, our own HUD design. The archived 2013 footage sets the target mood (warm hard light, steep camera, savanna ground); `docs/STYLE.md` describes it as requirements, not as elements to copy.

## Status

Playable now: a training match, skirmish for up to eight sides against three AI levels, Onslaught's
waves, three campaigns with eighteen missions, and up to eight people online. The rules are Zero Hour's
(1.04), with the figures of our own that [docs/ZERO_HOUR.md](docs/ZERO_HOUR.md) lists; the same page says
what does another job than in Zero Hour, unit by unit.

**The game**

- **Economy and tech tree**: supply piles and docks emptied by collectors, oil derricks that pay whoever captures them, refineries, hospitals, repair bays, artillery platforms and reinforcement pads to capture as well, a power grid a side,
  buildings that need others first, and late income from drop zones, hacked networks and black markets.
- **Four sides**. Three have every unit and building of their Zero Hour counterpart: the EU (after the USA),
  the APA (after China) and the GLA. The fourth is ours: the **AntiOrcCoalition** ([docs/AOC.md](docs/AOC.md)),
  who fight with cheap drones, spies and pink cruise missiles, all of which can be shot down, jammed or cut off when
  their satellite link goes, and who alone put to sea, in bathtubs. Infantry, vehicles, agents, planes that live on an airfield,
  turrets, garrisons and tunnels, stealth and detectors, demo traps, three superweapons.
- **Twelve generals**, three a side: a player picks a whole side or one of them. Each has their own
  versions of some units, buildings, powers and research, pays more or less for others, and does without a
  few. The Generals page in the main menu lists what each does otherwise.

  | EU | APA | GLA | AOC |
  |---|---|---|---|
  | **Zenith**: superweapons | **Iron Tide**: tanks | **Green Wind**: toxins | **Hive Mind**: drones |
  | **Prism**: lasers | **Ten Thousand**: infantry | **Mirage**: stealth | **Long Shot**: deep strikes |
  | **Skyhammer**: air power | **Critical Mass**: nuclear | **Short Fuse**: demolition | **Open Secret**: spies |

- **Damage** by type against armour tables, inner and outer blasts, magazines and reloads, guns that spin
  up, minimum ranges, and veterans with more health, damage and rate of fire.
- **Generals' points and powers**: kills raise a player's rank within a match, a rank brings points, and
  points buy units, training, airstrikes, drops, artillery and the like.
- **Match setup**, alone and online: side (a random one too), colour, start on the map and team for every seat; starting money,
  fog of war (full, with the map known, or off), superweapons (any number, one each, none) and game speed from half to double.
  One button fills the free seats with random AIs, a list makes the teams, and you can let an AI play for you and watch. The last
  setup is there again next time (`$G2_SETUP`, else `setup` in the game's data folder).
- **Fog of war**: each player sees what their units see, and for five seconds what they saw last, and remembers the buildings they saw. The AI too, but its attack teams know where to find the enemy, like the original's.
- **Behind buildings**: what a building hides of a unit you can see shows through it in its side's colour.
- **AI** in three levels. Easy sends a few small teams. Normal and Hard attack in Zero Hour's waves, with teams that
  answer what the enemy builds; they expand, spend their points and use their general's units, powers and
  superweapons, and Hard is given extra money.
- **Training** walks through a first match step by step. Each **campaign** opens a mission with each one
  won; the Normal AI wins every one of them on Easy and Normal in a test. The **Challenge** is one
  general against the eleven others in turn. **Onslaught** is ten waves
  against one base, alone or side by side with a friend.
- **Saves and replays**: a save is the match so far as a replay; loading re-simulates it. The last 30
  matches are kept to watch at up to ×8. Matches save themselves too.
- **Up to eight online**: host a game and send the link, or join one from the list. The host opens a seat
  for a person, gives it to the computer or closes it, and sets the teams; or everyone plays together
  against the waves. A lost connection comes back by itself; after a closed page the main menu offers
  the way back into the match for five minutes, and the others wait. When someone leaves, the rest
  play on.
- **Maps**: 85 of the original Generals and Zero Hour maps can host a match, with their relief, painted
  ground, water, civilian buildings to garrison, and bridges to cross, pass under,
  blow up and rebuild.

**Under it**

- **Deterministic simulation** (`crates/g2-sim`): 30 ticks a second, 48.16 fixed point, its own random
  numbers, a hash of the whole state every tick. A recorded match in the test suite catches any change
  of behaviour nobody meant.
- **Rules as data** (`crates/g2-rules/data`, [docs/RULES.md](docs/RULES.md)): every figure in TOML files
  that can be changed without building.
- **Network** (`crates/g2-sim/src/net.rs`, `server/`): both machines run the same match and exchange only
  orders, fifteen turns a second whose delay follows the link; they compare hashes every second. A Cloudflare Worker
  passes the messages on, a Durable Object a game. Nothing is authenticated: whoever has a game's code can take
  its free seat. In a running match a seat is its player's, by a random token, and kept for five minutes; the
  other player's game sends whoever comes back the turns they missed, or the whole match to play through.
- **Look** (`crates/g2-client`, [docs/STYLE.md](docs/STYLE.md)): Bevy 0.20 on WebGL 2. Every model is
  sculpted by code (`sculpt/`), every texture made at startup or in the build, the interface our own.
  Every building of the four sides and every house of a map falls apart in its own pieces.
  Effects are cut from public-domain recordings (`sound/`).
  The music follows the fighting; units and each side's announcer speak lines of our own (`voice/`, text-to-speech).
  In a browser the original soundtrack plays from a YouTube playlist, in a small player over the game that folds to a bar with play and next, each side with its own pieces (but the AntiOrcCoalition, which has our own music); our own music plays until it is there, when it fails and once that player is closed.
- **Map reader** (`crates/g2-maps`): all 174 official `.map` files parse in a test.
- **Random maps** (`g2_maps::random`), first on the skirmish page's map list: a savanna map for two made from its seed,
  with cliffs, ramps, supplies, buildings to capture, villages, roads and ways for the computer's armies. Each has one
  of twelve scenes (a river with a bridge, a lake, coasts, a crater, a small town, an airstrip...) in one of five colourings.
  One half is the other turned round, to the last bit, and a seed gives the same map natively and in WebAssembly.
  The map code under the preview (`2-48213`: the generator's version, then the seed) can be copied and typed in, so two
  people can talk about the same map; on the command line it is `--map random:2:48213:400:2`. A changed generator gets a new
  version, and codes, saves and replays of the old one are then refused with a message. Online only the name is sent: each
  player's game makes the map, and the host's starts the match only once all have the same fingerprint.

Not yet: recorded music and voices (what is there is synthesized).

![An EU base at 6 minutes](site/img/look-procedural.png)

![EU against APA on Winding River: a bomber over the war factory](site/img/battle.png)

![AntiOrcCoalition against GLA in the village of Alpine Assault](site/img/battle-aoc.png)

*In-game frames, rendered headless with `--screenshot` on a software renderer: an EU base and two battles between
Hard AIs on original maps, read from EA's map sources.*

**Rendering without a window.** `--screenshot FILE` renders one frame and checks that every entity of the
match has its one model where it stands:

```
g2-client --screenshot shot.png --ticks 5400 --view base   # base|map|selected|at:X,Z; --reveal, --no-hud, --camera closest
g2-client --screenshot shot.png --select "EU War Factory"  # select the first entity of that kind
g2-client --screenshot shot.png --quality low              # high|medium|low, as in the options
g2-client --screenshot shot.png --models "APA Colossus Tank,GLA Phantom"  # a sheet of models; --sides: from all four sides
g2-client --frames 900 --screenshot "clip/{}.png"          # a clip, one tick a frame, the camera drifting after the fighting
g2-client --screenshot shot.png --ticks 400 --stand "0:EU Tech Lab@90,90" --stand "1:GLA Technical@160,90" \
  --order "0:EU Tech Lab:Bombardment"                      # a scene of one's own: what stands where (PLAYER:NAME@X,Z) and
                                                           # who uses which ability when (TICK:NAME[#N]:ABILITY, or Sell)
VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json WGPU_BACKEND=vulkan g2-client --screenshot shot.png   # on the CPU
```

The discrete GPU of the build host hangs whatever opens it: every GPU command there goes through
`scripts/igpu-only/run.sh`, which leaves only the integrated one to be found.

**What a change did to the models.** `scripts/model-diff.py` (Python with Pillow) renders all models before and
after a change, lists those that differ and makes before/after pictures of them. It wraps `run.sh` itself; `--software` draws on
the CPU, `--help` tells the rest. It keeps the base commit's checkout, build and pictures in `~/.cache/half-past-zero/models`,
which can be deleted at any time.

**Flicker in the browser.** `scripts/flicker.mjs` plays a saved match in a browser build with the page's clock held, moves the
camera by less than a pixel a frame and counts the pixels that jump and jump back. Two builds see the same frames. Its head says how.

## Layout

```
crates/g2-sim      deterministic simulation (no deps): fixed point, RNG, entities, economy, AI, replays, lockstep
crates/g2-rules    the rules as data files (data/*.toml, docs/RULES.md) and their loader, the campaign, the built-in map; economy + determinism tests
crates/g2-client   Bevy 0.20 app: look (camera/light/grade), terrain, models, view, input, HUD, headless screenshot
crates/g2-maps     reader for Generals / Zero Hour .map files: chunks, heights, textures, objects, water
crates/g2-frostbite reader for the 2013 alpha's Frostbite data (your own copy): containers, ebx, sound, video, textures, meshes, the importer
crates/g2-tools    CLI: verify / record / bench / summary / maps / alpha
web/               the page the game runs in; site/ the website around it
server/            the multiplayer server: a Cloudflare Worker with Durable Objects (server/moved: the old address's redirect)
scripts/model-diff.py compares the models before and after a change by picture
scripts/igpu-only/ LD_PRELOAD shim + wrapper that restricts Vulkan to the integrated GPU on the build host
archive/           research material, local-only and untracked (fetch scripts in scripts/)
patches/           changes to upstream code, and the patched bevy_pbr the game is built with (patches/README.md)
vendor/            upstream source as git submodules (reference only), see vendor/README.md
docs/STYLE.md      visual target: mood and readability requirements, models, interface
docs/ZERO_HOUR.md  Zero Hour's gameplay: decisions, sources, what is done and left out, balance, the roster
docs/RULES.md      the rules files: format, fields, units, modding
```

## Build and run

Rust 1.99+.

```
cargo test --workspace                               # unit, economy, determinism, golden replay
cargo run -p g2-client --release                     # main menu: Training, Missions, Skirmish, Onslaught, Online, Load game, Replays, Generals, Options...
cargo run -p g2-client --release -- --general "Iron Tide" --enemy-general Mirage   # any match flag skips the menu
cargo run -p g2-client --release -- --mission 2      # a mission of the campaigns (1-18 or its key, e.g. dust-line; --difficulty easy|normal|hard); --spectate lets the Normal AI play it
cargo run -p g2-client --release -- --faction gla --enemy apa --seed 4
cargo run -p g2-client --release -- --spectate       # AI vs AI
cargo run -p g2-client --release -- --spectate --reveal   # AI vs AI without fog
cargo run -p g2-tools --release -- maps             # list the original maps that can host a skirmish
cargo run -p g2-client --release -- --map "zh:Tournament Desert" --faction apa
cargo run -p g2-client --release -- --map "gen:Tournament Tundra" --teams 1122   # a 2v2: a team digit (0-4) per player
cargo run -p g2-client --release -- --record my.g2rp # then: cargo run -p g2-tools --release -- verify my.g2rp
cargo run -p g2-client --release -- --screenshot shot.png --ticks 1800   # on this host, wrap with scripts/igpu-only/run.sh
cargo run -p g2-tools --release -- bench
cargo run -p g2-tools --release -- record match.g2rp --factions apa,gla --ticks 18000 --map "gen:Alpine Assault"
cargo run -p g2-tools --release -- verify match.g2rp
cargo run -p g2-tools --release -- survey normal easy --map "Crater Ridge"   # AI levels against each other
cargo run -p g2-tools --release -- seats --map random:2:7:400:2 --map random:2:8:400:2 --log seats.log   # the same side on both seats: which wins? (seeds hardly matter, maps do)
cargo run -p g2-tools --release -- figures "Crater Ridge" random:2:7:400:2   # distances, supplies, open ground of maps, side by side
cargo run -p g2-client --release -- --map random:2:7:400:2   # play on a random map
cargo run -p g2-tools --release -- generals          # every general against a whole side, Hard against Hard (--map NAME)
cargo run -p g2-tools --release -- alpha ~/Generals2F2P import   # optional: decode a copy of the 2013 alpha for the native build, to compare looks
```

### Modding the rules

Units, buildings, weapons, armour, abilities, upgrades, generals, sciences and powers are TOML files in `crates/g2-rules/data/` (`docs/RULES.md` describes every field). They are built into the binary; to change them, copy the ones to edit into a folder and point `G2_RULES_DIR` at it:

```
mkdir mymod && cp crates/g2-rules/data/units.toml mymod/   # then edit mymod/units.toml
G2_RULES_DIR=$PWD/mymod cargo run -p g2-client --release
```

A bad file stops the game at startup with its file, line and field (`mymod/units.toml:107: eu_recon.hp: expected a whole number`). Network play compares a hash of the rules (the build id), so a modded game refuses to play one with other rules. The hash covers every file.

### The browser game

The game is played in a browser with WebGL 2, on a desktop or a phone: <https://half-past-zero.boredland.workers.dev/play/>. It downloads
about 11 MB, and each map as it is picked. Saves, replays, settings and the profile stay in the
browser's storage; autosaves come every 30 seconds, since a phone may drop the page. It draws soft patches
under buildings and units in place of the native build's ambient occlusion, and online matches need the server below.

**HUD size.** The HUD follows the screen: its scale comes from the window's height, and below 500
pixels (a phone on its side) it switches to a compact layout with bigger touch targets: a small
minimap, the build grid only while something that builds is selected, no portrait. Interface size in the
options makes it smaller or larger. The menus widen the same way. Fingers: see Touch.

**Picture quality.** Automatic, the default, draws everything as long as that runs smoothly. When a match
stays under 45 frames a second for four seconds it steps down, from High to Medium to Low, and tries the
next level up after half a minute of smooth play, then ever more seldom. The next visit starts at the level
it settled on (a line `settled` in the settings file, apart from the player's choice); if that isn't smooth,
it compares it with High once. A display slower than that, a hidden tab, the loading page and the menus
don't count, and when no level is quicker than High (something else holds the game up) it goes back there.
High, Medium and Low in the options hold one level. `?density=1` at the end of the address still draws fewer
pixels, the HUD's included, at every level.

**Shaders.** A browser compiles a shader when something is first drawn with it and holds the game up
meanwhile. So all that a match may draw later is drawn once, too small to be seen, behind the loading page
(`rehearse.rs`), which takes a second or more longer for it.

`scripts/build-web.sh` builds the website and the game into `dist/web`. It needs
`rustup target add wasm32-unknown-unknown`, the `wasm-bindgen` CLI in the version it names, and
`wasm-opt` (binaryen) for the small download. The optimised build takes a long time;
`G2_WEB_PROFILE=release` makes a quicker, larger one. Then, with Node.js:

```sh
npm install
npm run dev      # the site, the game and the multiplayer server on this machine
npm test         # the server's tests and the sound import's
npm run deploy   # to your Cloudflare account (cloudflare.config.ts), with the cf CLI
```

`cf` asks for a login the first time; `CLOUDFLARE_ACCOUNT_ID` picks the account if you have several.
The Worker, both Durable Object classes and the files go up together. Nothing deploys by itself: CI
only checks.

### The native client

There are no native packages. `cargo run -p g2-client` still builds one on Linux, as the development
tool it always was: the tests, the headless `--screenshot` renders and quick matches from the command
line use it. It has no multiplayer server to talk to. Bevy is built with an explicit **X11-only**
feature list (see the root `Cargo.toml`), because the build host lacks Wayland development headers;
add `"wayland"` on a host that has them. It keeps the profile, saves, replays and an imported alpha in
`~/.local/share/generals2`; `G2_PROFILE`, `G2_SAVES` (saves and replays), `G2_ALPHA_CACHE` and
`G2_MAPS_DIR` override them.

## Controls

| Input | Action |
|---|---|
| Left click / drag | Select own units (click selects buildings too); Shift adds. A drag shows the area as a green band, as Generals draws it, and takes only the units that fight, and transports, if there are any in it (OpenRA's selection priorities); with Ctrl (Meta on macOS) held it takes builders, collectors and other unarmed units too. Double click: add every own unit or building of that kind on screen |
| Right click | Enemy → attack (unarmed units in the selection walk there; turrets and bunkers fire if it is in their reach, and the men in a vehicle fire along); supply pile → gather; an oil derrick, a hospital or the like → capture it (infantry that has learnt how); own foundation → help build; a damaged building of your side → repair (constructors); a war factory (any damaged ground vehicle), barracks (infantry) or airfield (helicopters) → get mended there, at a friend's war factory and airfield too; a friend's empty vehicle → get in; ground → move, and with your production buildings selected, sets their rally point. Given on release: a right-button drag that panned the camera orders nothing |
| O, then left click | Attack-move: armed units fight what comes into their reach on the way, but leave buildings that can't fight alone; those are attacked on an order. Right click / Esc disarms |
| Ctrl + right click | Fire there, whoever is in it: at the spot until told otherwise, or at whatever is under the pointer, one's own and friends' too, an empty house, a vehicle without a crew, a bridge. Soldiers and vehicles; buildings fire at what they are told to, not at the ground |
| Right click on the minimap | The selection goes there; after O a left click there has it fight its way. An armed power takes a left click there too |
| Shift, or L held, + an order | The units do it after the orders they have already (up to 32 in line); without Shift an order replaces them all. Works for moves, attacks, fire at a spot, attack-moves, gathering, building, repairs, getting in, holding and guarding. A selected unit's line shows on the ground. L is there for Firefox, which opens its own menu on Shift and a right click |
| Click the build grid | Constructor selected: choose a building, left click places: press on the spot, drag to turn the building toward the cursor, as in Zero Hour, and let go (a turned building's units come out of its front, where the arrow points; with Shift held one after another, and the constructor builds them in that order), Esc / right click cancels. Building selected: queue production; right click a cell cancels one of that item (the last queued, full refund), Backspace the last item queued. A cell fills along its bottom edge as its item trains or researches; an upgrade being researched keeps its cell (paid for, so it stays lit) until it is done. A foundation selected: its Cancel cell removes it and pays its price back in full, as Zero Hour's (it is replay command v20's `CancelConstruction`, the right-click cancel its `CancelItem`). A building's last cell is Sell: click it, then click again on "Sure?". Hover for the tooltip, which says what the thing is for (`about.toml`, so far for the AntiOrcCoalition), its figures and when a right click cancels; a power's tile and the selection's card have one too. On a touch screen it stays up while a finger is held there |
| `1`–`0` | Select control group (OpenRA's defaults throughout); twice within 250 ms also centres the camera on it |
| Ctrl + `1`–`0` | Make the selection that control group (Meta on macOS) |
| Shift + `1`–`0` / Ctrl + Shift + `1`–`0` | Add the group to the selection / add the selection to the group |
| Alt + `1`–`0` | Centre the camera on the group |
| Z / X | Select every own unit that fights, and transports, on screen (again: on the map; with Ctrl the unarmed ones too) / add every unit of the selected kinds on screen (again: on the map). OpenRA's Q and W, which rotate and pan here |
| V | Centre the camera on the latest under-attack alert (OpenRA's Space, which pauses here) |
| WASD / arrows / screen edge | Pan (the edge only with Screen Edge Panning on); Q/E rotate |
| Middle drag (Classic scheme: right drag) | Pan, by the chosen Pan Behaviour (Alternate Mouse Panning swaps the button) |
| Mouse wheel | Zoom toward the cursor (with the Zoom Modifier held, if one is set) |
| `]` / `[` / `.` | Zoom in / zoom out / toggle between the default and the closest view |
| Space | Pause; `+`/`-` change speed (×1–×8; also by the character typed, so `+` works on keyboards where it isn't beside Backspace). The buttons top left do the same: the first opens the in-game menu (as Esc), then pause, ×1, ×2, ×4 and ×8, the running speed lit. Not in a network match: the clock is shared, and only the menu button shows |
| Tab | Select the next own collector and centre the camera on it |
| N | Select the next idle constructor and centre the camera on it |
| H | Stop: the selected units drop their orders |
| J | Hold position: the selected units stand and fire at whatever is in reach, but never go after it. Planes just stop |
| K | Guard: the next left click picks a spot, or one of your side's units or buildings to stay with. The armed units there drive off enemies that come near, chase them only so far, and go back. Planes circle over it, and come back to it after they loaded at home |
| P | Guard against aircraft alone, for the fighters: whoever is on the ground below they leave be |
| I | Scatter: the selected units run apart, each away from the middle of them all |
| Y | Formation: from now on the selected units keep their places when they are sent somewhere together, and the slowest one's pace; without one everybody goes at their own. Again, and they fall out. Not for aircraft |
| T | Deploy what is selected and can be (a Battle Bus turns into its bunker), or pack it up |
| R / F / C / G / , | The selected units' first to fifth ability, also cells of the build grid, or, where that is full, buttons in the selection's card. One used in place goes now; one aimed at something is armed and the next left click aims it, right click / Esc disarms |
| U | Everyone out of the selected buildings and vehicles. One man alone: the cell with his picture in the building's or vehicle's own grid |
| B | Open the sheet your general's points are spent on |
| F1-F9 | Arm a power, in the order of the tiles up the right edge, once a point has bought it and it is charged; left click aims it, right click / Esc disarms. A superweapon is one of them once it stands. While an orbital beam or a gunship is at work, its key gives it a new aim |
| F10 | Surrender |
| M | Mute / unmute sound (not while typing in a text field) |
| Esc | Pause menu (save, options, surrender, quit to menu, resume); in the main menu, Esc goes back |
| Online page | Click a text field (player name, code) to type in it (a phone asks in a dialog); while typing, keys go to the field alone (M doesn't mute); Enter, Esc or a click elsewhere ends typing. Click a game in the list, then Join game; or Host game, or join by code |

**Your own keys**: Options, then Keys (or Change the keys on the Controls page) lists the 33 actions that have a letter or
another free key; click one and press its new key. Two actions never share a key: taking another's key hands that one the
old key. Number keys, F1 to F10, the arrows, `+`/`-`, Esc, Enter and the modifiers stay as they are. The table above
gives the usual ones, by their place on a US keyboard (`crates/g2-client/src/keys.rs`).

The main menu and the pause menu open **Options**, OpenRA's camera and input settings on one page (`crates/g2-client/src/settings.rs`). A click on a setting opens its list of values (a slider's as 1 of 7 to 7 of 7); the one picked applies at once; Save keeps them (`$G2_SETTINGS`, else `settings` in the game's data folder; plain text), the way back leaves them as they were, Reset all resets them. Every field in the menus (skirmish seats, colours, sides, starts, teams, cash, fog, superweapons, speed, seed; the campaign's difficulty; the network side and mode) opens its list the same way; a click elsewhere or Esc closes it. Headless screenshots ignore the saved file and use the defaults, or `--camera close|medium|far` (or `closest`, Close zoomed in as far as the wheel goes).

| Setting | Values (default first), as OpenRA's |
|---|---|
| Battlefield Camera | Close, Medium, Far. The default view: Close is the game's own framing (a command center about a fifth of the screen wide), Medium shows 1.4 and Far 2 times as much, from the midpoints of OpenRA's Close/Medium/Far window heights (480-600, 600-900, 900-1300). The wheel zooms in to half the default view and out to four times the Close one, whatever the setting. Haze and the sun's shadow range stretch with the view |
| Control Scheme | Modern (left click selects, right click orders, middle button pans), Classic (left click orders the selection unless it is on one of your own units or buildings, which it selects; right click deselects; right button pans). OpenRA's third, Other RTS, differs from Modern only in confirming order modes picked from buttons, which this game doesn't have |
| Pan Behaviour | Joystick (the view runs toward the cursor, faster the further it is dragged), Standard (the battlefield follows the cursor), Inverted, Disabled. A drag shorter than 8 pixels is a click |
| Alternate Mouse Panning | Off, On: pan with the other button (middle under Classic, right under Modern) |
| Screen Edge Panning | On, Off. Starts within 6% of the window's shorter side (32 to 80 pixels) from the edge and gets faster toward it; over the HUD, or while drawing a selection box, only the outermost 8 pixels pan |
| Lock Mouse to Window | Off, On (confines the cursor; macOS can't, and leaves it free) |
| Pan Speed | 4 of 7 (OpenRA's 30 on its 10-50 slider): keys, the screen edge and Joystick drags |
| Zoom Speed | 3 of 7 (OpenRA's 0.04 on its 0.01-0.4 exponential slider): the zoom per wheel notch, compounded so in and out cancel |
| Zoom Modifier | None, Alt, Ctrl, Meta, Shift: a key to hold for the wheel to zoom |
| Fullscreen | Off, On (borderless) |
| Glide when Zooming and Jumping | On, Off (as OpenRA: in one step). A zoom takes about 0.1 s and a jump of up to one and a half screens' widths about 0.2 s; further ones cut. With a touchpad or on a touch screen they take half as long. Panning, dragging and pinching are always direct |
| Idle Units Strike Back Together | On, Off: whether your idle units go after who fires at a friend beside them (`avenge.rs`) |
| Sound Volume / Music Volume | 100% / 60%, down to off |

### Touch

Tap to select, and with units selected to order them; a double tap selects every one of the kind on
screen. Drag to look around, pinch to zoom, hold still and then drag to draw a selection box. Tap the
build grid, then drag the building into place and let go; while one finger holds it, a second finger
beside it shows which way it is to face, and TURN turns it an eighth. Holding a grid cell cancels one. Buttons on
the right stand in for the keys: ARMY (every unit that fights, and transports), BUILDER, and whatever the selection
can do, such as ATTACK (then tap: attack-move), GUARD (then tap a spot or a unit), GUARD AIR, SCATTER, HOLD, STOP, DEPLOY and
DESELECT. While QUEUE is lit, orders wait for the ones before them.

## Determinism rules for `g2-sim`

Every change to the simulation must keep replays bit-exact:

- No `f32`/`f64` in state or logic; use `Fx`. `Fx::to_f32` exists only for rendering.
- No `HashMap`/`HashSet` iteration, system time, threads or IO.
- Iterate entities in index order. Every new state field goes into `World::state_hash`.
- Intentional behaviour changes regenerate the golden replay: `G2_BLESS=1 cargo test -p g2-rules --test determinism golden`.

## Inspiration

[Strong Hold](https://yannickaaron.github.io/Strong-Hold/), a native Rust engine for *Stronghold Crusader*. We took the following ideas from it:

- A simulation crate with no dependencies, kept apart from the app.
- Checking every tick against recordings.
- Fast-forward.
- Bringing the engine, not the game.

The difference: Strong Hold reimplements an existing game and checks it against the original binary. Generals 2 never shipped, so we check against our own recorded replays.

## Legal

The effects in `crates/g2-client/sound/effects.pack` are cut from recordings released under [CC0](https://creativecommons.org/publicdomain/zero/1.0/) on archive.org: the film sound effects of the USC Cinema and Sunset Editorial collections (*Red Library*, *Gold Tape* and *SSE Library*) and Still North Media's [firearm sound library](https://archive.org/details/the-free-firearm-sound-effects-library-by-still-north-media). `crates/g2-client/sound/sounds.toml` names each one; the recordings themselves aren't in this repository.

The voices in `crates/g2-client/voice/lines.pack` were spoken by two open text-to-speech models, [VoxCPM2](https://huggingface.co/openbmb/VoxCPM2) (Apache-2.0) and [Chatterbox](https://huggingface.co/ResembleAI/chatterbox) (MIT, which marks its speech inaudibly as generated); the words are ours. Every voice was made up by VoxCPM2 from a description in words; none is a real person's (`crates/g2-client/voice/refs/` has a clip of each). The models aren't in this repository. The briefing films in `crates/g2-client/film/` are generated as well: [Z-Image-Turbo](https://huggingface.co/Tongyi-MAI/Z-Image-Turbo) (Apache-2.0) drew the actors, and Google's Gemini made them move and speak (`scripts/make-films.py`, `films/films.toml`). Everybody in them is made up; the page says so while they play. None of EA's sounds are in this repository or on the server; the original soundtrack plays from YouTube, in YouTube's own player.

`vendor/` contains GPL-3.0 code; the EA release carries GPL §7 additional terms (no trademark use, no claims of EA affiliation, modifications must be marked). No code from it is in `crates/`; `crates/g2-maps` is our own reader written from the file format. Imported map data is read from `vendor/ea/CnC_Modding_Support` (or `$G2_MAPS_DIR`, for a binary run outside this tree) at runtime and never copied into the repository. Everything under `archive/` (videos, Wayback captures, wiki text, press pages, concept art, and their manifests) is third-party material kept local-only: it is gitignored, has never been in this repository's history, and is never redistributed. Our own notes on that material stay outside the repository too.

`crates/g2-frostbite` reads the data of the 2013 closed alpha from a copy the player has. It contains no EA data, and nor do the repository's code or the deployed game. The website's and this page's pictures show the game's own art. The browser game has no way to import the alpha; it is a development aid. `g2-tools alpha DIR import` decodes an install into a cache on the player's machine, and the native build reads that cache when it exists; `g2-tools alpha DIR dump SUBSTRING` prints the fields of the ebx assets whose names contain SUBSTRING, to read gameplay numbers off (only short figures go into the code, as `src:` comments; never commit its output). The cache is EA's content: keep it on your machine and never put it in this repository or anything built from it. The audio decoders (EA-XAS, EA-XA v2) are ports of vgmstream's (ISC licence; the notice is in `crates/g2-frostbite/src/audio.rs`). The rest of the reader is our own, written from the alpha's bytes; these format references were consulted, not ported: frankelstner's BF3 dumper notes and mitsuhiko's frostbite2-stuff (containers), NicknineTheEagle's Frostbite-Scripts (ebx, texture format codes) and marv7000's IceBloc (mesh field names; GPL-2.0, no code taken). The reader's unit tests use synthetic data; the checks against a real install run only when `G2_ALPHA_DIR` (and, for the client's mapping, `G2_ALPHA_CACHE`) is set.
