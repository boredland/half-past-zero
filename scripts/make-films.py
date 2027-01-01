#!/usr/bin/env python3
"""Makes the briefing films of films/films.toml: the actors are drawn, not filmed, and nobody in them
exists. What the game plays goes to crates/g2-client/film/: per film KEY.webm and its captions
KEY.vtt, which the page plays (web/index.html).

The game doesn't need this: it is run when a film changes, and the films are kept in the repository.
Z-Image-Turbo (Apache-2.0) draws a still of every shot, in ComfyUI (GPL-3.0), which has to be up on
127.0.0.1:8199 with diffusion_models/z_image_turbo_bf16, text_encoders/qwen_3_4b and vae/ae. A video
model that also speaks then films each still: Gemini's web app was given them, with the words `ask` writes; that step is not in here.

Usage, each step only for what WORK lacks (delete a file to make it again; look at each step's
results before the next). ONLY names a film, or a shot ("youve-got-mail-0"):
  python make-films.py stills WORK [ONLY..]   still/SHOT.png
  python make-films.py ask WORK [ONLY..]      ask/SHOT.txt and which still goes with it; what comes back is clip/SHOT.mp4
  python make-films.py hear WORK [ONLY..]     clip/SHOT.json, when each word is said, and tells what was misheard (faster_whisper)
  python make-films.py cut WORK [ONLY..]      the films (numpy, scipy, soundfile, pillow, ffmpeg, cargo)
"""
import argparse, importlib.util, io, json, subprocess, sys, time, tomllib, urllib.request
from pathlib import Path

import numpy as np
import soundfile

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "crates/g2-client/film"
spec = importlib.util.spec_from_file_location("voices", ROOT / "scripts/make-voices.py")
voices = importlib.util.module_from_spec(spec)
spec.loader.exec_module(voices)
RATE = voices.RATE

COMFY = "http://127.0.0.1:8199"
# The films' speed and size.
FPS, SIZE = 24, (960, 540)
# What a shot keeps before and after its words, in seconds, and how long one without words is.
LEAD, TAIL, SILENT = 0.5, 0.7, 7.0
LOOK = (
    "Live-action cutscene still from a campy big-budget strategy game of the year 2000, a real actor in costume on a "
    "theatrical studio set, shot on video, bright cheerful colourful lighting, slight soft glow, saturated, "
)


def read():
    return tomllib.loads((ROOT / "films/films.toml").read_text())


def shots(only=()):
    """Every shot: its name, itself, who is in it or speaks, the film's data."""
    films = read()
    for film in films["film"]:
        for i, shot in enumerate(film["shot"]):
            name = f"{film['key']}-{i}"
            if only and film["key"] not in only and name not in only:
                continue
            cast = films["cast"].get(shot.get("who") or shot.get("says_by"))
            yield name, shot, cast, films


def comfy(graph, timeout=4 * 3600):
    """Has ComfyUI run `graph`; the files it saved."""

    def ask(path, data=None):
        body = None if data is None else json.dumps(data).encode()
        request = urllib.request.Request(COMFY + path, body, {"Content-Type": "application/json"})
        with urllib.request.urlopen(request, timeout=60) as r:
            return r.read()

    job = json.loads(ask("/prompt", {"prompt": graph}))["prompt_id"]
    until = time.time() + timeout
    while time.time() < until:
        time.sleep(2)
        done = json.loads(ask(f"/history/{job}")).get(job)
        if done and done["status"]["completed"]:
            found = [f for out in done["outputs"].values() for kind in out.values() for f in kind if isinstance(f, dict)]
            query = "/view?filename={filename}&subfolder={subfolder}&type={type}"
            return [ask(query.format(**f)) for f in found]
        if done and done["status"]["status_str"] == "error":
            sys.exit(f"ComfyUI: {done['status']['messages'][-1][1]['exception_message']}")
    sys.exit("ComfyUI takes too long")


# What is asked of the model that films a shot, with its still as the first picture.
ASKED = """This is a cutscene for a video game, a comedy strategy game. Everything in it is invented: the character, the armies, the places and the war. It shows no real person and no real event.

Create a 10-second video. Start from the attached image as the first frame and keep the {person}'s face, clothes and the place exactly as they are.

A live-action briefing cutscene from a campy, big-budget strategy game of the year 2000, played with a completely straight face. One continuous take on a locked camera, 16:9.

The {person} {does}. {They} speaks clearly{pace} in {voice}:
"{says}"
Then {they} {after}.

Exact lip sync, natural hands. Audio: only {their} voice and quiet sounds of the place, no music. No subtitles, captions, on-screen text or logos."""


def ask(args):
    """Writes what to give the video model for each shot: a prompt, and which still goes with it."""
    (args.work / "ask").mkdir(exist_ok=True)
    for name, shot, cast, films in shots(args.only):
        if "says" not in shot:
            continue
        they, their = ("she", "her") if cast["person"] == "woman" else ("he", "his")
        # Off screen only the voice is wanted: the film's first shot of the speaker does for a picture.
        does = shot.get("does", "looks into the camera, calm and businesslike")
        words = ASKED.format(
            person=cast["person"], voice=cast["voice"], does=does, says=shot["says"], after=shot.get("after", "holds the look for a moment"), they=they, their=their,
            They=they.capitalize(), pace=" and slowly" if len(shot["says"].split()) < 20 else " and at a lively pace",
        )  # fmt: skip
        still, key = name, name.rsplit("-", 1)[0]
        if "who" not in shot:
            film = next(f for f in films["film"] if f["key"] == key)
            still = f"{key}-{next(i for i, s in enumerate(film['shot']) if s.get('who') == shot['says_by'])}"
        (args.work / f"ask/{name}.txt").write_text(words)
        (args.work / f"ask/{name}.still").write_text(f"{still}.png")


def node(kind, **inputs):
    return {"class_type": kind, "inputs": inputs}


def stills(args):
    (args.work / "still").mkdir(exist_ok=True)
    for name, shot, cast, films in shots(args.only):
        path = args.work / f"still/{name}.png"
        if "who" not in shot or path.exists():
            continue
        frame = "Close-up of head and shoulders" if shot.get("close") else "Medium shot from the waist up"
        place = films["set"][shot["set"]]["place"]
        words = f"{LOOK}{frame}: {shot.get('looks', cast['looks'])}. {place.capitalize()}. The actor {shot['does']}. Facing the camera."
        graph = {
            "model": node("UNETLoader", unet_name="z_image_turbo_bf16.safetensors", weight_dtype="default"),
            "clip": node("CLIPLoader", clip_name="qwen_3_4b.safetensors", type="lumina2", device="default"),
            "vae": node("VAELoader", vae_name="ae.safetensors"),
            "shift": node("ModelSamplingAuraFlow", model=["model", 0], shift=3.0),
            "yes": node("CLIPTextEncode", clip=["clip", 0], text=words),
            "no": node("ConditioningZeroOut", conditioning=["yes", 0]),
            "empty": node("EmptySD3LatentImage", width=1280, height=720, batch_size=1),
            "draw": node(
                "KSampler", model=["shift", 0], positive=["yes", 0], negative=["no", 0], latent_image=["empty", 0],
                seed=args.seed + shot.get("seed", 0), steps=8, cfg=1.0, sampler_name="res_multistep", scheduler="simple",
                denoise=1.0,
            ),  # fmt: skip
            "image": node("VAEDecode", samples=["draw", 0], vae=["vae", 0]),
            "save": node("SaveImage", images=["image", 0], filename_prefix="still"),
        }
        start = time.time()
        path.write_bytes(comfy(graph)[0])
        print(name, f"{time.time() - start:.0f} s", flush=True)


def hear(args):
    from faster_whisper import WhisperModel

    listener = WhisperModel("small.en", device="cpu", compute_type="int8", cpu_threads=4)
    for name, shot, _, _ in shots(args.only):
        clip, file = args.work / f"clip/{name}.mp4", args.work / f"clip/{name}.json"
        if "says" not in shot or not clip.exists() or file.exists():
            continue
        parts = listener.transcribe(sound(clip, 16000), beam_size=5, temperature=0.0, word_timestamps=True)[0]
        heard = [(w.word, round(w.start, 2), round(w.end, 2)) for p in parts for w in p.words]
        file.write_text(json.dumps(heard))
        print(f"{name} {voices.clear(shot['says'], [(w, end) for w, _, end in heard]):.2f}", "".join(w for w, _, _ in heard), flush=True)


def sound(clip, rate):
    """What is heard in a clip."""
    raw = subprocess.run(f"ffmpeg -v error -i {clip} -ac 1 -ar {rate} -f f32le -".split(), capture_output=True, check=True).stdout
    return np.frombuffer(raw, np.float32)


def spoken(work, name, lead=LEAD, tail=TAIL):
    """The sound of a shot from shortly before its words to shortly after them, all shots equally loud;
    where in the clip it starts, and when each word ends."""
    said = json.loads((work / f"clip/{name}.json").read_text())
    x = sound(work / f"clip/{name}.mp4", RATE)
    first, last = said[0][1], said[-1][2]
    start, end = max(0.0, first - lead), min(len(x) / RATE, last + tail)
    level = np.sqrt(np.mean(x[int(first * RATE) : int(last * RATE)] ** 2))
    x = np.tanh(x[int(start * RATE) : int(end * RATE)] * (0.11 / level))
    fade = min(len(x) // 2, int(0.08 * RATE))
    x[:fade] *= np.linspace(0, 1, fade)
    x[-fade:] *= np.linspace(1, 0, fade)
    return x.astype(np.float32), start, [w[2] - start for w in said]


def font(size, style="Bold"):
    from PIL import ImageFont

    found = subprocess.run(["fc-match", "-f", "%{file}", f"Liberation Sans Narrow,Liberation Sans:style={style}"], capture_output=True)
    return ImageFont.truetype(found.stdout.decode(), size)


def strip(name, side):
    """Who is speaking, as a strip at the lower left: its picture with transparency."""
    from PIL import Image, ImageDraw

    image = Image.new("RGBA", SIZE, (0, 0, 0, 0))
    d = ImageDraw.Draw(image)
    wide = max(font(24).getlength(name), font(15).getlength(side))
    x, y = 36, SIZE[1] - 152
    d.rectangle([x, y, x + wide + 32, y + 56], fill=(8, 18, 40, 205))
    d.rectangle([x, y, x + 5, y + 56], fill=(255, 220, 60, 255))
    d.text((x + 18, y + 5), name, font=font(24), fill=(255, 255, 255, 255))
    d.text((x + 18, y + 33), side, font=font(15), fill=(190, 210, 235, 255))
    return np.asarray(image, np.float32)


def chart(shot, secs, mission):
    """A map as the command post's screen shows it: light blue contours drawn by a sweep, and where the
    mission's sides stand. Frames, as arrays."""
    from PIL import Image, ImageDraw, ImageFilter

    pgm = subprocess.run(
        ["cargo", "run", "-q", "--release", "-p", "g2-tools", "--", "relief", shot["map"]], cwd=ROOT, capture_output=True, check=True
    ).stdout
    relief = np.asarray(Image.open(io.BytesIO(pgm)), np.float32)
    # The view: over the map from the south, leaning back.
    w, h = SIZE
    # From quarters of a world unit; the picture has water black.
    land = np.asarray(Image.fromarray(relief).resize((130, 130), Image.BILINEAR))
    wet = np.asarray(Image.fromarray((relief == 0).astype(np.float32)).resize((130, 130), Image.BILINEAR)) > 0.5
    ground = np.median(land[~wet]) if (~wet).any() else 0
    up = np.where(wet, -6, np.clip(land - ground, -30, 60)) * 0.9
    marks = [(x, y, tint) for (x, y), tint in zip(shot.get("marks", []), ((255, 220, 60), (255, 70, 50), (255, 70, 50)))]
    if not marks:
        text = (ROOT / "crates/g2-rules/src/missions.rs").read_text().split(f'key: "{mission}"')[1].split("objectives:")[0]
        for owner, tint in (("0", (255, 220, 60)), ("1", (255, 70, 50))):
            at = text.split(f"f({owner}, ")[1].split(")")[0].split(", ")[1:3]
            marks.append((int(at[0]), int(at[1]), tint))
    head, foot = shot.get("labels", ["POST OFFICE INTELLIGENCE", "EYES ONLY. NO JUNK MAIL."])
    size = extent(pgm)

    def seen(x, y, z, t):
        """Where a point of the map (0..1, 0..1, height) is on the screen."""
        turn = np.radians(-14 + 28 * t)
        x, y = x - 0.5, y - 0.5
        x, y = x * np.cos(turn) - y * np.sin(turn), x * np.sin(turn) + y * np.cos(turn)
        far = 1.75 - y * 0.75
        return w / 2 + x * w * 1.2 / far, h * 0.52 + (y * 0.95 * h - z * 1.6) / far

    n = int(secs * FPS)
    lines = np.linspace(0, 1, 130)
    for i in range(n):
        t = i / max(1, n - 1)
        shown = min(1, i / FPS / 1.6)
        image = Image.new("RGB", (w, h), (4, 14, 40))
        d = ImageDraw.Draw(image)
        for k in range(0, 130, 3):
            for rows in (True, False):
                last = max(2, int(130 * shown))
                along = np.arange(last)
                a = seen(lines[along], lines[k], up[k, along], t) if rows else seen(lines[k], lines[along], up[along, k], t)
                sea = wet[k, along] if rows else wet[along, k]
                xy = np.stack(np.broadcast_arrays(*a), 1)
                for j in range(0, last - 1, 2):
                    ink = (20, 60, 120) if sea[j] else (120, 200, 255)
                    d.line([tuple(xy[j]), tuple(xy[min(j + 2, last - 1)])], fill=ink)
        if shown >= 1:
            for q, (x, y, tint) in enumerate(marks):
                since = i / FPS - 1.6 - q * 0.8
                if since < 0:
                    continue
                r = 9 + 26 * ((since * 0.9) % 1)
                x, y = x / size[0], y / size[1]
                px, py = seen(x, y, up[min(129, int(y * 130)), min(129, int(x * 130))], t)
                d.ellipse([px - r, py - r * 0.6, px + r, py + r * 0.6], outline=tint, width=2)
                d.polygon([(px, py - 4), (px - 9, py - 26), (px + 9, py - 26)], fill=tint)
        d.text((24, 20), head, font=font(17), fill=(255, 255, 255))
        d.text((24, 42), foot, font=font(13), fill=(255, 220, 60))
        glow = image.filter(ImageFilter.GaussianBlur(4))
        yield np.clip(np.asarray(image, np.int32) + np.asarray(glow, np.int32), 0, 255).astype(np.uint8)


def extent(pgm):
    """The map's size in world units, from the picture's comment."""
    return [float(n) for n in pgm.split(b"\n")[1].lstrip(b"# ").split()]


def papers(work, headlines, secs):
    """Front pages spinning onto a table, one on the other."""
    from PIL import Image, ImageDraw

    w, h = SIZE
    pages = []
    for k, line in enumerate(headlines):
        page = Image.new("RGB", (400, 520), (236, 230, 212))
        d = ImageDraw.Draw(page)
        d.rectangle([0, 0, 400, 74], fill=(20, 90, 190))
        d.text((200, 36), "THE DAILY DUGOUT", font=font(38), fill=(255, 250, 235), anchor="mm")
        d.text((200, 86), "TODAY FREE: ONE STICKER, ALREADY LICKED", font=font(12), fill=(60, 60, 60), anchor="mm")
        y = 104
        words, row = line.split(), ""
        for word in words + [None]:
            if word is None or font(46).getlength(f"{row} {word}") > 372:
                d.text((200, y), row, font=font(46), fill=(16, 16, 16), anchor="ma")
                y, row = y + 48, word or ""
            else:
                row = f"{row} {word}".strip()
        photo = work / "still" / f"ending-paper{k}.png"
        if not photo.exists():
            photo = work / "still" / PHOTOS[k]
        picture = Image.open(photo).convert("L")
        picture = picture.resize((372, 279)).crop((0, 0, 372, max(60, min(279, 508 - y - 10))))
        page.paste(picture.convert("RGB"), (14, y + 8))
        pages.append(page.convert("RGBA"))
    table = Image.new("RGB", (w, h), (24, 16, 12))
    each = secs / len(pages)
    for i in range(int(secs * FPS)):
        now = i / FPS
        frame = table.copy()
        for k, page in enumerate(pages):
            t = (now - k * each) / 0.7
            if t <= 0:
                continue
            t = min(1, t)
            ease = 1 - (1 - t) ** 3
            turn = 720 * (1 - ease) + (-7, 5, -4, 6)[k % 4]
            scale = (0.08 + 0.76 * ease) * h / 480
            turned = page.resize((int(400 * scale), int(520 * scale))).rotate(turn, expand=True, resample=Image.BICUBIC)
            frame.paste(turned, ((w - turned.width) // 2, (h - turned.height) // 2 + 6), turned)
        yield np.asarray(frame)


# Whose picture is on each front page.
PHOTOS = ["youve-got-mail-2.png", "signed-for-1.png", "strait-talk-1.png", "youve-got-mail-3.png"]


def cut(args):
    """Every shot at the size and speed of the film, with a dark rim, one after the other."""
    films = read()
    OUT.mkdir(exist_ok=True)
    for film in films["film"]:
        if args.only and film["key"] not in args.only:
            continue
        key, w, h = film["key"], *SIZE
        silent, track, cues, at = args.work / f"{key}.mkv", args.work / f"{key}.wav", [], 0.0
        encode = subprocess.Popen(
            f"ffmpeg -v error -y -f rawvideo -pix_fmt rgb24 -s {w}x{h} -r {FPS} -i - -c:v ffv1 {silent}".split(), stdin=subprocess.PIPE
        )
        heard, met = [], set()
        y, x = np.mgrid[-1 : 1 : h * 1j, -1 : 1 : w * 1j]
        rim = (1 - 0.35 * np.clip((x * x + y * y) / 2, 0, 1) ** 1.6)[..., None]
        for i, shot in enumerate(film["shot"]):
            name = f"{key}-{i}"
            words, start, ends = spoken(args.work, name, shot.get("lead", LEAD), shot.get("tail", TAIL)) if "says" in shot else (np.zeros(int(SILENT * RATE), np.float32), 0, [])
            n = int(np.ceil(len(words) / RATE * FPS))
            if shot.get("show") == "map":
                frames = chart(shot, n / FPS, key)
            elif shot.get("show") == "papers":
                frames = papers(args.work, shot["headlines"], n / FPS)
            else:
                raw = subprocess.run(
                    f"ffmpeg -v error -ss {start} -i {args.work}/clip/{name}.mp4 -r {FPS} -vf scale={w}:{h}:flags=lanczos -f rawvideo -pix_fmt rgb24 -".split(),
                    capture_output=True, check=True,
                ).stdout  # fmt: skip
                frames = np.frombuffer(raw, np.uint8).reshape(-1, h, w, 3)
            # Whoever belongs to a side named in their cast is introduced the first time they are seen.
            person = films["cast"].get(shot.get("who"), {})
            label = strip(person["name"], person["side"]) if "side" in person and shot["who"] not in met else None
            met.add(shot.get("who"))
            last, made = None, 0
            for last in frames:
                if made == n:
                    break
                shown = last * rim
                if label is not None:
                    seen = np.clip(min(made / FPS - 0.3, 3.6 - made / FPS) / 0.25, 0, 1) * label[..., 3:] / 255
                    shown = shown * (1 - seen) + label[..., :3] * seen
                encode.stdin.write(shown.astype(np.uint8).tobytes())
                made += 1
            for _ in range(n - made):
                encode.stdin.write(last.tobytes())
            heard.append(np.pad(words, (0, max(0, round((at + n / FPS) * RATE) - round(at * RATE) - len(words))))[: round(n / FPS * RATE)])
            if "says" in shot:
                # Long lines are read in halves, as they are said.
                begin, count, all_words = at + max(0.0, json.loads((args.work / f"clip/{name}.json").read_text())[0][1] - start - LEAD / 2), 0, len(shot["says"].split())
                for part in halves(shot["says"]):
                    count += len(part.split())
                    until = ends[max(0, round(count / all_words * len(ends)) - 1)] + 0.15
                    until = at + (n / FPS - 0.1 if count == all_words else until)
                    cues.append((begin, until, part))
                    begin = until
            at += n / FPS
        encode.stdin.close()
        assert encode.wait() == 0
        soundfile.write(track, np.concatenate(heard), RATE)
        subprocess.run(
            f"ffmpeg -v error -y -i {silent} -i {track} -map_metadata -1 -pix_fmt yuv420p -c:v libvpx-vp9 -crf 35 -b:v 0 -deadline good "
            f"-cpu-used 3 -row-mt 1 -g 160 -c:a libopus -b:a 64k {OUT / key}.webm".split(), check=True,
        )  # fmt: skip
        clock = lambda t: f"{int(t // 60):02}:{t % 60:06.3f}"
        out = ["WEBVTT", ""]
        for start, end, text in cues:
            out += [f"{clock(start)} --> {clock(end)} line:88%", text, ""]
        (OUT / f"{key}.vtt").write_text("\n".join(out))
        print(f"{key}: {at:.0f} s, {(OUT / f'{key}.webm').stat().st_size / 1e6:.1f} MB", flush=True)


def halves(text, most=84):
    """A caption in pieces of at most two short lines, broken after a sentence or a comma."""
    if len(text) <= most:
        return [text]
    breaks = [i + 1 for i, c in enumerate(text[:-1]) if c in ".!?," and text[i + 1] == " "]
    at = min(breaks, key=lambda i: abs(i - len(text) / 2) - (15 if text[i - 1] != "," else 0), default=text.rfind(" ", 0, len(text) // 2))
    return halves(text[:at].strip()) + halves(text[at:].strip())


def main():
    a = argparse.ArgumentParser(description="Makes the briefing films.")
    a.add_argument("do", choices=["stills", "ask", "hear", "cut"])
    a.add_argument("work", type=Path)
    a.add_argument("only", nargs="*")
    a.add_argument("--seed", type=int, default=7)
    args = a.parse_args()
    args.work.mkdir(parents=True, exist_ok=True)
    globals()[args.do](args)


if __name__ == "__main__":
    main()
