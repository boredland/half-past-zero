---
name: model-diff
description: Compares this game's 3D models before and after a change by picture and lists which ones differ, with before/after pictures. Use after every change to crates/g2-client/src/sculpt*, surface.rs or models.rs, before committing, and whenever before/after pictures of a model are wanted. Not for smoke, fire and other moving effects.
---

# What a change did to the models

The models share much of their code (`yard.rs`, `kit.rs`, `outfits.rs`, `surface.rs`), so a change
for one can spoil another. Run this instead of writing a script of your own:

```sh
scripts/model-diff.py                          # all models against the merge base with origin/main
scripts/model-diff.py --base HEAD "EU Barracks" "GLA Technical*"   # these, against the last commit
scripts/model-diff.py --also far,snow,built,doors   # also from far off, in winter, going up, open
```

It builds this checkout, uncommitted changes included, and starts the client through
`scripts/igpu-only/run.sh` itself. The first run on a machine also builds the base from nothing (a quarter
of an hour, 3 GB), so run that in the background. Later ones wait one to three minutes for cargo; drawing
all models takes some 15 seconds.

Bake the shade first if you moved anything (`G2_BAKE=1 cargo test --release -p g2-client shade`): until then
a model whose number of vertices stayed the same is drawn with the shade of its old shape.

## Reading it

```
 pixels  mean  most  model
   5120  23.1   201  EU Barracks
picture: .../report/overview.png
picture: .../report/EU Barracks.png
1 of 244 models differ
```

- `pixels`: how many differ, of the 648,000 in a model's picture; `mean` and `most`: by how much, of
  255. The most changed come first. There is no noise: every model listed did change.
  (One exception: `APA Airfield (built)` with a single pixel off by 1.)
- **First read the list**: is there a model on it you didn't mean to change? Then look at
  `overview.png` (all that changed, small, the differences in pink) and at single pictures only
  where you need them. Each has before, after, the differences, and the three worst spots enlarged.
- Pictures are made of the four most changed, or of all you name; `--pictures N` says otherwise.
- `other size` means the model outgrew its frame or shrank in it: the camera moved, the figures say
  nothing, compare the two by eye.
- Exit code 0: nothing differs; 1: something does; 2: it failed. It never says whether a change is good.

## Good to know

- Not seen: undersides, what is inside, a soldier's or collector's load, poses in motion, and smoke,
  fire and other effects (`fx.rs`). For those take a clip with `--frames` (README.md).
- To look at a model by itself: `g2-client --screenshot sheet.png --models "EU Barracks" --sides`,
  through `run.sh`. Build it with `CARGO_INCREMENTAL=1` as this tool does, or cargo starts over
  whenever you change between the two.
- `--check` compares the build with itself; do that if a result looks impossible.
- The base's pictures are kept by commit in `~/.cache/half-past-zero/models`. Never commit pictures.
