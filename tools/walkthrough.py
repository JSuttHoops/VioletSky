"""Frame the approved VioletOS recordings. See CONTRIBUTING.md."""
import argparse
import json
from pathlib import Path
import re
import shutil
import subprocess

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "build" / "walkthrough"
MEDIA = ROOT / "docs" / "media"
HANDSET = (ROOT / "tools" / "handset.html").as_uri()


def butterfly():
    # Keep the dotted outline in sync with Ui::wings.
    source = (ROOT / "src/ui/login.rs").read_text(encoding="utf-8")
    rows = re.findall(r'"([123 ]{9})"', source.split("let unit", 1)[0])
    if len(rows) != 14:
        raise ValueError("Check the butterfly in ui/login.rs")
    dots = ['<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 180 180">',
            '<linearGradient id="violet" x2="0" y2="1">',
            '<stop stop-color="#baa3ff"/><stop offset="1" stop-color="#8461ed"/>',
            '</linearGradient><g fill="url(#violet)"><g id="wing">']
    radii = {"1": 2.3, "2": 3.7, "3": 4.5}
    for j, row in enumerate(rows):
        for i, size in enumerate(row):
            if size in radii:
                dots.append(f'<circle cx="{4+10*i}" cy="{26+10*j}" r="{radii[size]}"/>')
    dots.append('</g><use href="#wing" transform="translate(180 0) scale(-1 1)"/></g></svg>')
    (MEDIA / "violetsky.svg").write_text("\n".join(dots) + "\n", encoding="utf-8")


def display(page, paths, target):
    page.evaluate("frames => display(frames)", [path.as_uri() for path in paths])
    return page.screenshot(path=target, omit_background=True)


def store_preview():
    # The Store supplies the bezel. Use the empty sign-in screen, never a live account.
    source = SOURCE / "welcome" / "0000.png"
    subprocess.run([
        "ffmpeg", "-v", "error", "-y", "-i", str(source),
        "-vf", "scale=360:800:flags=lanczos", "-frames:v", "1", "-pix_fmt", "rgb24",
        "-update", "1", str(ROOT / "phone.png"),
    ], check=True)


def export(page, name, poster_time):
    folder = SOURCE / name
    obj = json.loads((folder / "frames.json").read_text())
    frames = obj["frames"]
    poster = min(range(len(frames)), key=lambda i: abs(frames[i][0] - poster_time))
    rendered = folder / "render"
    rendered.mkdir(exist_ok=True)
    manifest = ["ffconcat version 1.0"]
    for idx, (t, file) in enumerate(frames):
        dest = rendered / f"{idx:04}.png"
        data = display(page, [folder / file], dest)
        if idx == poster:
            (MEDIA / f"{name}.png").write_bytes(data)
        end = frames[idx+1][0] if idx+1 < len(frames) else obj["duration"]
        duration = max(.04, end - t)
        manifest.extend([f"file {dest.name}", f"duration {duration:.3f}"])
    (rendered / "frames.txt").write_text("\n".join(manifest) + "\n", encoding="ascii")
    # Every swipe changes most of the photograph. Encode the feed at README width.
    scale = "scale=328:696:flags=lanczos," if name == "feed" else ""
    bayer = 5 if name == "feed" else 4
    # Keep the measured presentation times, including pauses and static views.
    subprocess.run([
        "ffmpeg", "-v", "error", "-y", "-f", "concat", "-i", "frames.txt",
        "-filter_complex", f"[0:v]{scale}split[a][b];[a]palettegen=stats_mode=full[p];"
        f"[b][p]paletteuse=dither=bayer:bayer_scale={bayer}:diff_mode=rectangle",
        "-fps_mode", "vfr", "-loop", "0", "-final_delay", str(round(100 * duration)),
        str(MEDIA / f"{name}.gif"),
    ], check=True, cwd=rendered)
    optimizer = shutil.which("gifsicle")
    if optimizer:
        output = MEDIA / f"{name}.gif"
        optimized = rendered / "optimized.gif"
        options = ["--lossy=35"] if name == "feed" else []
        subprocess.run([optimizer, "-O3", *options, "-o", optimized, output], check=True)
        if optimized.stat().st_size < output.stat().st_size:
            optimized.replace(output)
    print(name, len(frames), "frames", flush=True)
    return folder / frames[poster][1]


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--channel", default="msedge")
    cli.add_argument("--video-at", type=float, default=.2, help="Time in the clip for the poster")
    cli.add_argument("--only", nargs="+", choices=["welcome", "feed", "reply", "settings", "video",
                                                  "themes", "theme-import", "store"],
                     help="Rebuild specific recordings without changing the header or logo")
    args = cli.parse_args()
    MEDIA.mkdir(parents=True, exist_ok=True)
    if not args.only or "store" in args.only:
        store_preview()
        if args.only == ["store"]:
            return
    if not args.only:
        butterfly()
    with sync_playwright() as pl:
        browser = pl.chromium.launch(channel=args.channel, headless=True)
        page = browser.new_page(viewport={"width": 392, "height": 832})
        page.goto(HANDSET)
        posters = {name: export(page, name, t) for name, t in [
            ("welcome", .5), ("feed", .5), ("reply", 2.8), ("settings", .5), ("video", args.video_at),
            ("themes", 8.9), ("theme-import", 8.1)
        ] if not args.only or name in args.only}
        if not args.only:
            page.set_viewport_size({"width": 1500, "height": 1040})
            display(page, [SOURCE / "profile.png", posters["welcome"], posters["video"]],
                    MEDIA / "violetsky.png")
        browser.close()


if __name__ == "__main__":
    main()
