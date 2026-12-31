# Trial: a WebGPU build beside the WebGL 2 one

For ticket #97, 31 December 2026. Branch `boredland/webgpu-trial`, not meant to be merged.

## Answer

**No, not now.** The game builds and runs with WebGPU, but what it would bring is smaller than what it costs:

- **Shadows, the main reason for the ticket, don't need it.** One 4096 shadow map in today's WebGL 2 build is sharper than WebGPU's four cascades of 2048, for the same graphics memory.
- **Safari, so every iPhone and iPad, would most likely show a black picture.** That is Bevy 0.20's fault and reported to it; our game sends the same lines that Safari refuses. The fix is not in any release. I had no Safari to see it with.
- **No workaround could go.** About one visitor in five has no WebGPU, so the WebGL 2 build, its 16 textures and its patched `bevy_pbr` stay, and every change to a shader would need looking at twice.

Look again when Bevy ships the Safari fix (milestone 0.21), or when a feature is wanted that needs compute shaders.

## What was tried

| Step | Result |
|---|---|
| Builds with `webgpu` in place of `webgl2`, patched `bevy_pbr` included | Yes, with no change to a shader |
| Starts and plays | Yes, in Chromium; the console has only harmless messages about empty meshes |
| Which card | `scripts/igpu-only/run.sh` hides the MI50 from WebGPU too. Chromium offers the Radeon 890M whatever power preference is asked for, its own list has only that and its software renderer, and the only card its processes hold open is the 890M's. The script refuses every other adapter |

## Figures

Headless Chromium 159 on the Radeon 890M, 1920x1080, High quality, no vsync, release profile. Two series, each three alternating runs per column of 20 to 25 s. The scenes are the same tick of the same match in both builds: *battle* is six computer players on Defcon6 at 8:20 (257 units and buildings), *base* a quiet base on Crater Ridge at 5:00. The first series is from before #115, with much other work on the processor (load 37 to 108); the second has #115 and less of it (13 to 51). Neither has #127.

| Median frame, ms (lowest and highest run) | WebGL 2, 1 cascade | WebGPU, 1 cascade | WebGPU, 4 cascades |
|---|---|---|---|
| battle, first series | 77.8 (74.3 to 94.2) | 64.0 (55.9 to 71.4) | 89.2 (62.6 to 92.1) |
| battle, second | 42.3 (41.0 to 82.6) | 52.3 (42.2 to 70.0) | 43.9 (43.5 to 44.1) |
| base, first series | 33.7 (26.9 to 36.6) | 29.8 (25.1 to 31.5) | 30.7 (28.1 to 36.4) |
| base, second | 19.8 (19.3 to 22.3) | 14.6 (14.4 to 15.4) | 20.8 (16.5 to 40.7) |
| fastest 5%, second: battle / base | 32.0 / 12.5 | 26.3 / 7.6 | 19.8 / 6.2 |
| draw calls a frame: battle / base | 1933 / 530 | 1825 / 514 | 3304 / 1058 |
| base, Play to smooth frames: first / second | 20.6 / 13.4 s | 18.2 / 14.2 s | 18.4 / 18.7 s |

**What these settle and what not.**
- In a quiet base WebGPU with one cascade is quicker: by a quarter in the second series, where the runs don't overlap.
- **In the battle, where it matters, they settle nothing.** The two series contradict each other and single runs of the same build differ by a factor of two. `compare.sh` on an idle machine would tell.
- What four cascades cost isn't settled either; the draw calls rise by 80%.
- Loading: no clear difference.
- A frame took about as long as the main thread's work in it, so the processor was the limit here and the graphics chip was not. Nothing here says how the two compare on a machine with a weak graphics chip, such as a phone.

The answer doesn't hang on this: even a clear lead for WebGPU would leave Safari's problem and the WebGL 2 build in place.

**Bevy draws no fewer calls with WebGPU.** It reports that only part of its work on the graphics chip is available there, so the thousands of draw calls remain.

**First use of effects** (shaders compiled in the match, the driver's cache off):

| Longest frame as the first explosion comes | WebGL 2 | WebGPU |
|---|---|---|
| before #115, three runs each | 861, 592, 568 ms | 178, 203, 170 ms |
| with #115, started from the menu as a player does, one match each | nothing compiled in the match | nothing compiled in the match |
| with #115, the loading page | 3.5 s | 3.0 s |

The last two rows are from one match each at 8x speed until the base fell, with the driver's cache on. When a script starts the match without the menu, the WebGL 2 build still compiled two programs late (up to 0.7 s) although #115 is in it; I didn't find out why, and no player starts that way.

**Download**, packed, as deployed (the `web` profile with `wasm-opt`): **15.3 MB with WebGPU, 16.1 MB with WebGL 2**, 5% less. The limit of 25 MB for a file is far off. The quick `release` profile's WebGL 2 file is now just over it, which matters only for test builds.

**Shadows.** Looked at in the same paused scene (a power station being built, with its crane):
- WebGL 2 today, one map of 2048: soft edges, thin things such as the crane's lattice, railings and small tanks lose their shadow.
- WebGPU, one cascade: the same.
- WebGPU, four cascades of 2048: the lattice and small shadows are there.
- **WebGL 2, one map of 4096: sharper than the four cascades.** In the battle it cost nothing that could be measured: 46.8 ms a frame against 46.8 ms (three runs each: 44.7 to 58.7 against 44.4 to 57.5, load 16 to 44).

**Contact shadows (ambient occlusion).** Bevy says it isn't supported on WebGPU. It ran without an error on this card, but changed the picture by about 0.1 of 255 levels, so nothing to be seen. I didn't look into why.

## For players

Who has it, as of now:

| | WebGPU | Source |
|---|---|---|
| Chrome, Edge | Windows, macOS, ChromeOS since 113; Android 12 and later since 121 for ARM and Qualcomm chips, not yet for Samsung's Xclipse; Linux only with newer Intel, and Nvidia on Wayland | gpuweb |
| Safari | since 26 on iOS, iPadOS and macOS 26 | gpuweb |
| Firefox | Windows since 141, Macs with Apple chips since 145; not Linux, not Android | gpuweb |
| Share of users | 86.7% in full, 3.3% in part; WebGL 2 97.3% | caniuse, data of 17 December 2026 |
| Share of visits with a working adapter | 80%: Android 76%, iOS 90%, Windows 85%, macOS 91%, Linux 15%; WebGL 2 98% | web3dsurvey |

Sources, read on 31 December 2026: [gpuweb's implementation status](https://github.com/gpuweb/gpuweb/wiki/Implementation-Status), [caniuse](https://caniuse.com/webgpu), [web3dsurvey](https://web3dsurvey.com/webgpu) (gives no date or number of visits; its figures moved by a point or two between two readings).

**Safari is the blocker.** Bevy's shaders since 0.20 give textures a name with `let`, which WGSL doesn't allow; Chrome lets it pass, Safari refuses, and the picture stays black ([bevy#26378](https://github.com/bevyengine/bevy/issues/26378), open). 17 of the 79 shaders our game sends have such lines, from three files of `bevy_pbr`. The fix ([bevy#26780](https://github.com/bevyengine/bevy/pull/26780), 145 lines added) is open and planned for 0.21. We could carry it in our patched copy. I had no Safari and no phone to test with.

**How the page would choose.** `web/index.html` asks for an adapter *and* a device before it downloads anything, and takes the WebGL 2 file if either fails, if the adapter is a software one, or if the last start with WebGPU didn't reach the menu (a note in the page's storage). `?gpu=webgl2` would force it. A canvas can't change from one to the other, so a failure after the start means reloading the page.

**If the adapter is there but fails** (tried by breaking it on purpose):
- No device: the game panics, and the page says "The game crashed. Reload the page; Load game has the last autosave.", which loads the same build again. The page must ask for the device itself first.
- The device is lost in a match: the picture freezes and the page says nothing. With WebGL 2 there is a message (`webglcontextlost`). The game would have to tell the page.

**Build and deploy.** Two files of 15 to 16 MB in one deploy; the 25 MB limit is for each file, so it holds. A player still downloads one. The second build adds about as long as the first (11 and 20 minutes here with 8 jobs, on a busy machine), and CI would need a second clippy run for the browser. The page's download bar needs the size of the file it chose.

## Does it make #115 unnecessary?

No. Alone, WebGPU cuts the freeze to about a third but keeps it, and visitors without WebGPU need the rehearsal in any case. With #115 neither build compiles anything in the match.

## `platform::WEB` and `wasm32` in the client

**Mean "WebGL 2"**, three places, and a fourth that looks like it:
- `cascades`: one cascade against four. Now `platform::WEBGL` on this branch.
- `SHADOWS`: how far shadows reach, 220 against 300, because of the one cascade. Now `platform::WEBGL`.
- `camera_bundle` and `contact.rs` (#127): no ambient occlusion but patches of shadow in its place. The reason given is that WebGL lacks compute shaders; WebGPU has them, yet the occlusion shows nothing there, so both builds need the patches.
- `SHADOW_MAP`: 2048 against 4096. Neither: a choice for weak devices, not a limit of WebGL 2.

**Mean "browser"**, all the rest: files, storage, time and threads (`platform.rs`, `saves.rs`, `rejoin.rs`), network (`wire.rs`, `lobby.rs`), sound (`audio.rs`, `audio/engines.rs`), films, Quit and menus (`menu.rs`, `menu/pages.rs`), the import of the 2013 alpha (`alpha.rs`), model sheets and command line (`main.rs`, `view.rs`, `sculpt.rs`, `thumbs.rs`), and those in `g2-maps` and `g2-frostbite`.

**Limits of WebGL 2 without such a mark**: grain packed four to a texture because of the 16 textures (`terrain/grain.rs`), the mesh bind groups (`patches/`), and arrays of textures left out of headless pictures so that they match the browser's (`look.rs`, `offscreen`; still true with WebGPU).

## Instead: better shadows on WebGL 2

**First, one constant.** `SHADOW_MAP` at 4096 in the browser. Memory goes from 16 to 64 MB, the same as four cascades of 2048. The picture quality levels already make the map smaller for weak devices. An afternoon, and somebody has to look at it on a phone: a weak graphics chip may feel it where this machine, held up by its processor, doesn't.

**Then, if that isn't enough: several cascades in one texture**, as PlayCanvas does. In our patched `bevy_pbr`:
- `light.rs`: allow more than one cascade on WebGL 2; one texture in place of layers; the cascades share one attachment (the first use clears it, the rest draw into it, as Bevy's attachment already does); a viewport for each. About 60 lines.
- `shadows.wesl`, `shadow_sampling.wesl`: move the lookup into the cascade's quarter and keep its blur from reaching the next one. About 40 lines.
- One to two days with the tests on phones. Old Adreno chips crash with larger light tables in WebGL (a note in `light.rs`), so that needs a real phone.

The gain is small once the map is 4096, and it costs what cascades cost everywhere: everything that throws a shadow is drawn again for each. With four, the battle's draw calls went from 1825 to 3304. Two would do, but not with today's split: the first cascade ends at 60, and at the default view the camera stands 105 away, so it covers next to nothing until the player zooms in. That goes for the desktop build too.

## Doing it again

`scripts/webgpu-trial/`: `compare.sh` (frame times), `first-use.sh` (shader compiling), `shadow-map.sh` (2048 against 4096), `bench.mjs` (one run). How to build both is at the top of `compare.sh`. The branch lets the page's address set up a match (`crates/g2-client/src/trial.rs`).
