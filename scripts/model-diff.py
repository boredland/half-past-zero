#!/usr/bin/env python3
"""Compares the game's 3D models before and after a change, by picture.

It builds the client as it is here and as it was at a commit, has both draw every model of
crates/g2-client/src/sculpt.rs from the front, the back and both sides (studio.rs), and lists the
models that differ, the most changed first. Of those it makes pictures: before, after, the
differences marked, and the worst spots enlarged. Whether a change is good is for you to say.

  scripts/model-diff.py                         everything against the merge base with origin/main
  scripts/model-diff.py "EU Barracks" "GLA *"   only these
  scripts/model-diff.py --also far,snow         these versions as well: far, snow, built, doors, plans
  scripts/model-diff.py --check                 this build against itself: the pictures must be equal

Exit code: 0 nothing differs, 1 something does, 2 it could not be told.

The same model gives the same picture to the bit, whatever was drawn before it, so there is no
tolerance: one pixel off by one is a difference. (One exception is known: a pixel of the APA Airfield
going up, with --also built, can be off by one after a long run.) That holds for one graphics driver, and each has
its own store. The base's pictures are kept by commit in ~/.cache/half-past-zero/models, which can be
deleted at any time. Every client is started through scripts/igpu-only/run.sh.
"""
import argparse, fcntl, fnmatch, hashlib, json, os, re, shutil, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFont, ImageStat

ROOT = Path(__file__).resolve().parent.parent
STORE = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache") / "half-past-zero/models"
RUN = ROOT / "scripts/igpu-only/run.sh"
SIZE = (1440, 450)
# What the client is asked for to draw each version, and the version everybody compares.
LOOKS = {"near": [], "far": ["--far"], "snow": ["--snow"], "built": ["--built", "0.15,0.4,0.7,0.95"], "doors": ["--doors", "0.5,1"], "plans": ["--plans", "0.5,1"]}
# How many base commits keep their pictures.
KEPT = 5
# The machine is shared: cargo's jobs, and how many clients draw at once.
JOBS, CLIENTS = 5, 4
MARK = (255, 0, 200)


def say(text):
    print(text, file=sys.stderr, flush=True)


def fail(text):
    say(f"model-diff: {text}")
    sys.exit(2)


def git(*args, at=ROOT):
    done = subprocess.run(["git", *args], cwd=at, capture_output=True, text=True)
    if done.returncode:
        fail(f"git {' '.join(args)}: {done.stderr.strip()}")
    return done.stdout.strip()


def locked(folder):
    """Holds `folder` against other runs of this script until this one ends."""
    folder.mkdir(parents=True, exist_ok=True)
    lock = open(folder / "lock", "w")
    try:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        say(f"waiting for another model-diff to leave {folder}")
        fcntl.flock(lock, fcntl.LOCK_EX)
    return lock


def build(source, target):
    """The client of the checkout `source`."""
    say(f"building {source}")
    # As Cargo.toml has it, for a base from before it did, too.
    env = os.environ | {"CARGO_INCREMENTAL": "1", "CARGO_TARGET_DIR": str(target)}
    cargo = ["nice", "-n", "15", "cargo", "build", "--release", "-p", "g2-client", "-j", str(JOBS)]
    if subprocess.run(cargo, cwd=source, env=env, stdout=sys.stderr).returncode:
        fail(f"{source} does not build")
    return target / "release/g2-client"


class Client:
    """One build of the client, and the folder its pictures are kept in."""

    def __init__(self, program, shots, software):
        self.program, self.shots, self.software = program, shots, software

    def run(self, *args):
        call = ["nice", "-n", "15", str(RUN)]
        if self.software:
            # The shield stays on where there is a card to be shielded from.
            call = call if list(Path("/dev/dri").glob("renderD*")) else []
            icd = sorted(Path("/usr/share/vulkan/icd.d").glob("lvp_icd*.json"))
            if not icd:
                fail("there is no software renderer (lavapipe) installed")
            call += ["env", f"VK_DRIVER_FILES={icd[0]}", "WGPU_BACKEND=vulkan"]
        done = subprocess.run([*call, str(self.program), *args], capture_output=True, text=True)
        if done.returncode:
            fail(f"{self.program} {' '.join(args)[:200]}\n{done.stdout[-1500:]}\n{done.stderr[-3000:]}")
        return done.stdout.splitlines()

    def names(self, look):
        return self.run("--screenshot", "-", "--models", "list", *LOOKS[look])

    def shoot(self, look, names, to):
        """Draws `names` into the folder `to`: the card's name, and how each was framed."""
        out = self.run(
            "--screenshot", f"{to}/{{}}.png", "--models", ",".join(names), "--sides", "--size", "%dx%d" % SIZE, *LOOKS[look]
        )
        card = next(l.removeprefix("drawn by ") for l in out if l.startswith("drawn by "))
        framed = dict(re.fullmatch(r"saved .*/(.+)\.png framed (.+)", l).groups() for l in out if l.startswith("saved "))
        return card, framed

    def fill(self, look, wanted):
        """Draws what the store lacks of `wanted`; every picture there with its framing."""
        folder = self.shots / look
        index = folder / "framed.json"
        framed = json.loads(index.read_text()) if index.exists() else {}
        lacking = [n for n in wanted if n not in framed]
        if lacking:
            say(f"drawing {len(lacking)} models, {look}")
            folder.mkdir(parents=True, exist_ok=True)
            # Apart until they are whole.
            with tempfile.TemporaryDirectory(dir=folder) as new:
                hands = min(CLIENTS, len(lacking))
                with ThreadPoolExecutor(hands) as pool:
                    for _, more in pool.map(lambda k: self.shoot(look, lacking[k::hands], new), range(hands)):
                        framed |= more
                for shot in Path(new).glob("*.png"):
                    shot.replace(folder / shot.name)
            index.write_text(json.dumps(framed))
        return framed

    def shot(self, look, name):
        return self.shots / look / f"{name}.png"


def of_base(commit, card, looks, software):
    """The client of `commit`, built only if one of the `looks` was never drawn: it draws all models."""
    shots = STORE / "base" / card / commit
    done = shots / "whole.json"
    whole = json.loads(done.read_text()) if done.exists() else {}
    client = Client(STORE / "build/target/release/g2-client", shots, software)
    if lacking := [k for k in looks if k not in whole]:
        source, target, stamp = STORE / "build/source", STORE / "build/target", STORE / "build/commit"
        if not stamp.exists() or stamp.read_text() != commit:
            stamp.unlink(missing_ok=True)
            source.mkdir(parents=True, exist_ok=True)
            if not (source / ".git").exists():
                git("init", "-q", at=source)
            here = git("rev-parse", "--path-format=absolute", "--git-common-dir")
            git("fetch", "-q", "--depth", "1", f"file://{here}", commit, at=source)
            git("checkout", "-q", "--force", "--detach", commit, at=source)
            if "--sides" not in (source / "crates/g2-client/src/main.rs").read_text():
                fail(f"{commit[:10]} is older than this tool: its client can't draw the pictures")
            build(source, target)
            stamp.write_text(commit)
        for look in lacking:
            names = client.names(look)
            client.fill(look, names)
            whole[look] = names
            done.write_text(json.dumps(whole))
    os.utime(shots)
    old = sorted(shots.parent.iterdir(), key=lambda p: p.stat().st_mtime, reverse=True)[KEPT:]
    for shots in old:
        shutil.rmtree(shots)
    return client, whole


def of_here(card, program, software):
    """The client of this checkout. Only its latest build's pictures are kept."""
    with open(program, "rb") as f:
        build = hashlib.file_digest(f, "sha256").hexdigest()[:16]
    folder = store_here()
    shots = folder / "shots" / card / build
    if not shots.exists():
        shutil.rmtree(folder / "shots", ignore_errors=True)
    return Client(program, shots, software)


def store_here():
    return STORE / "here" / f"{ROOT.name}-{hashlib.sha256(str(ROOT).encode()).hexdigest()[:8]}"


def strongest(diff):
    """The most any of the three colours is off, pixel by pixel."""
    r, g, b = diff.split()
    return ImageChops.lighter(ImageChops.lighter(r, g), b)


def opened(path):
    return Image.open(path).convert("RGB")


def differ(before, after):
    """How many pixels differ, by how much on average and at most, of 255; none if none does."""
    if before.read_bytes() == after.read_bytes():
        return None
    off = strongest(ImageChops.difference(opened(before), opened(after)))
    count = sum(off.histogram()[1:])
    return (count, ImageStat.Stat(off).sum[0] / count, off.getextrema()[1]) if count else None


def marked(after, off):
    """`after` in dim grey, the pixels that are `off` in colour, the more the brighter."""
    dim = after.convert("L").point(lambda v: 40 + v // 2).convert("RGB")
    return Image.composite(Image.new("RGB", after.size, MARK), dim, off.point(lambda v: min(255, 110 + v * 3) if v else 0))


def extent(*shots):
    """The box round the models and their shadows: what isn't the colour of the bare ground."""
    boxes = []
    for shot in shots:
        ground = Image.new("RGB", shot.size, shot.getpixel((2, shot.height - 3)))
        boxes.append(strongest(ImageChops.difference(shot, ground)).point(lambda v: 255 if v > 45 else 0).getbbox())
    boxes = [b for b in boxes if b] or [(0, 0, *SIZE)]
    x0, y0 = (max(0, min(b[k] for b in boxes) - 12) for k in (0, 1))
    x1, y1 = (min(SIZE[k - 2], max(b[k] for b in boxes) + 12) for k in (2, 3))
    return x0, y0, x1, y1


def spots(off, size, most):
    """The middles of the places that differ most, none within another's `size`."""
    cell = 10
    wide, high = (v // cell for v in size)
    # Added up by cells, then by windows of them.
    cells = off.convert("F").resize((off.width // cell, off.height // cell), Image.BOX)
    sums = cells.load()
    left = {(x, y): sums[x, y] for x in range(cells.width) for y in range(cells.height) if sums[x, y] > 0}
    found = []
    while left and len(found) < most:
        near = lambda x, y: [(i, k) for i in range(x - wide // 2, x + wide // 2 + 1) for k in range(y - high // 2, y + high // 2 + 1) if (i, k) in left]
        inside = near(*max(left, key=lambda at: sum(left[c] for c in near(*at))))
        weight = sum(left[c] for c in inside)
        x, y = (sum(left[c] * (c[k] + 0.5) for c in inside) / weight for k in (0, 1))
        found.append((int(x * cell), int(y * cell)))
        left = {c: v for c, v in left.items() if abs(c[0] + 0.5 - x) >= wide or abs(c[1] + 0.5 - y) >= high}
    return found


def write(draw, at, text, size=15):
    draw.text(at, text, fill=(255, 255, 255), font=ImageFont.load_default(size), stroke_width=2, stroke_fill=(0, 0, 0))


def picture(title, before, after, path):
    """Before, after and the differences under each other, and the worst spots enlarged in pairs."""
    before, after = opened(before), opened(after)
    off = strongest(ImageChops.difference(before, after))
    box = extent(before, after)
    small, times, gap = (60, 45), 4, 8
    big = (small[0] * times, small[1] * times)
    # Room for three pairs, however narrow the models.
    width = max(box[2] - box[0], 6 * big[0])
    row = box[3] - box[1]
    out = Image.new("RGB", (width, 26 + 3 * (row + gap) + big[1]), (16, 16, 16))
    draw = ImageDraw.Draw(out)
    write(draw, (6, 4), title)
    places = spots(off, small, 3)
    for k, (label, shot) in enumerate([("before", before), ("after", after), ("what differs", marked(after, off))]):
        y = 26 + k * (row + gap)
        out.paste(shot.crop(box), (0, y))
        write(draw, (6, y + 4), label)
    for k, (x, y) in enumerate(places):
        x0 = min(max(x - small[0] // 2, 0), SIZE[0] - small[0])
        y0 = min(max(y - small[1] // 2, 0), SIZE[1] - small[1])
        left, top = x0 - box[0], y0 - box[1] + 26 + 2 * (row + gap)
        draw.rectangle((left, top, left + small[0], top + small[1]), outline=(255, 255, 255))
        write(draw, (left + 3, top + 1), str(k + 1), 13)
        for side, shot in enumerate([before, after]):
            spot = shot.crop((x0, y0, x0 + small[0], y0 + small[1])).resize(big, Image.LANCZOS)
            at = ((2 * k + side) * big[0] + 2 * side, 26 + 3 * (row + gap))
            out.paste(spot.crop((0, 0, big[0] - 6, big[1])), at)
            write(draw, (at[0] + 6, at[1] + 4), f"{k + 1} {('before', 'after')[side]}")
    out.save(path)


def overview(rows, path):
    """The differences on many models, small, three beside each other."""
    tile = (SIZE[0] // 3, SIZE[1] // 3)
    out = Image.new("RGB", (SIZE[0], (len(rows) + 2) // 3 * tile[1]), (16, 16, 16))
    for k, (title, before, after) in enumerate(rows):
        before, after = opened(before), opened(after)
        at = (k % 3 * tile[0], k // 3 * tile[1])
        shown = marked(after, strongest(ImageChops.difference(before, after))).crop(extent(before, after))
        shown.thumbnail((tile[0] - 6, tile[1] - 24), Image.LANCZOS)
        out.paste(shown, (at[0], at[1] + 22))
        write(ImageDraw.Draw(out), (at[0] + 6, at[1] + 4), title, 13)
    out.save(path)


def main():
    ask = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ask.add_argument("models", nargs="*", help="only these; * stands for anything")
    ask.add_argument("--base", metavar="COMMIT", help="compare with this commit instead of the merge base with origin/main")
    ask.add_argument("--also", default="", metavar="LOOKS", help="far, snow, built (stages of construction), doors (open), plans (of a lab)")
    ask.add_argument("--pictures", type=int, metavar="N", help="of how many models to make a picture (4, or all that are named)")
    ask.add_argument("--out", type=Path, help="where the pictures go")
    ask.add_argument("--software", action="store_true", help="draw on the CPU")
    ask.add_argument("--check", action="store_true", help="draw this build twice, in two orders, and compare that")
    args = ask.parse_args()
    also = [k.strip() for k in args.also.split(",") if k.strip()]
    if wrong := [k for k in also if k not in LOOKS]:
        ask.error(f"--also knows far, snow, built, doors and plans, not {', '.join(wrong)}")
    looks = list(dict.fromkeys(["near", *also]))

    commit = None if args.check else git("rev-parse", "--verify", f"{args.base or git('merge-base', 'HEAD', 'origin/main')}^{{commit}}")
    # The locks last as long as these names do.
    lock_here = locked(store_here())
    (store_here() / "checkout").write_text(str(ROOT))
    for of in STORE.glob("here/*/checkout"):
        if not Path(of.read_text()).exists():
            shutil.rmtree(of.parent)
    program = build(ROOT, Path(os.environ.get("CARGO_TARGET_DIR") or ROOT / "target").resolve())
    # One model first: which card and driver draw here says whose pictures these can stand beside.
    probe = Client(program, None, args.software)
    names = {look: probe.names(look) for look in looks}
    with tempfile.TemporaryDirectory() as one:
        card, _ = probe.shoot("near", names["near"][:1], one)
    slug = re.sub(r"[^A-Za-z0-9.]+", "-", card).strip("-")
    here = of_here(slug, program, args.software)
    if args.check:
        again = tempfile.TemporaryDirectory(dir=store_here())
        base, whole = Client(program, Path(again.name), args.software), {k: v[::-1] for k, v in names.items()}
        against = "itself, drawn in another order"
    else:
        lock_base = locked(STORE / "build")
        base, whole = of_base(commit, slug, looks, args.software)
        against = f"{commit[:10]}{'' if args.base else ', the merge base with origin/main'}"

    asked = lambda name: not args.models or any(fnmatch.fnmatchcase(name.lower(), m.lower()) for m in args.models)
    for m in args.models:
        if not any(fnmatch.fnmatchcase(n.lower(), m.lower()) for k in looks for n in [*names[k], *whole[k]]):
            fail(f"there is no model {m!r}")
    rows, notes, compared = [], [], 0
    for look in looks:
        now, then = ([n for n in some if asked(n)] for some in (names[look], whole[look]))
        framed, was = here.fill(look, now), base.fill(look, then)
        label = "" if look == "near" else f" ({look})"
        notes += [f"new: {n}{label}" for n in now if n not in then] + [f"gone: {n}{label}" for n in then if n not in now]
        both = [n for n in now if n in then]
        compared += len(both)
        with ThreadPoolExecutor(6) as pool:
            for name, found in zip(both, pool.map(lambda n: differ(base.shot(look, n), here.shot(look, n)), both)):
                if found:
                    rows.append((*found, name + label, base.shot(look, name), here.shot(look, name), framed[name] != was[name]))
    rows.sort(key=lambda r: r[0] * r[1], reverse=True)

    print(f"against {against}, on {card}")
    if rows:
        print(" pixels  mean  most  model")
    for count, mean, most, title, _, _, reframed in rows:
        print(f"{count:7} {mean:5.1f} {most:5}  {title}{'  [other size: the camera moved, so all of it differs]' if reframed else ''}")
    for note in notes:
        print(note)

    out = args.out or store_here() / "report"
    if not args.out:
        shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True, exist_ok=True)
    made = []
    limit = args.pictures if args.pictures is not None else len(rows) if args.models else 4
    if len(rows) > 1 and limit:
        made.append(out / "overview.png")
        overview([r[3:6] for r in rows[:30]], made[0])
    for count, mean, most, title, before, after, _ in rows[:limit]:
        made.append(out / f"{title}.png")
        picture(f"{title}: {count} pixels differ, by {mean:.1f} of 255 on average, {most} at most", before, after, made[-1])
    for path in made:
        print(f"picture: {path}")
    print(f"{len(rows)} of {compared} models differ" + (f", {len(notes)} new or gone" if notes else ""))
    return 1 if rows or notes else 0


if __name__ == "__main__":
    sys.exit(main())
