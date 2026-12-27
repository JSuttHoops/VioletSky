"""Capture the README on disposable 720 × 1600 VioletOS profiles.

No connection to a running vdev session. Only the public take reads Bluesky.
Review the resulting frames under build/walkthrough before rendering.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import threading
import time

from playback import APP, ROOT, STORE_ASSET, check_store, guest_session, until
from emulator_keyboard import KEYS

OUT = ROOT / "build" / "walkthrough"
DEMO = "https://bsky.app/profile/bsky.app/post/3n4dlnvtgi22g"


def open_app(link, flavor):
    elf = (ROOT / "build" / flavor / STORE_ASSET).read_bytes()
    check_store(elf)
    if (b"sky.example" in elf) != (flavor == "fixtures"):
        raise ValueError("Wrong transport. Check the build before recording.")
    if link.install(APP, "VioletSky", elf)["bytes"] != len(elf):
        raise OSError("Incomplete install")
    link.command(5, APP)
    until(lambda: link.command(2).get("fg") == APP, "App did not start")
    until(lambda: link.guest.frame()[1].getpixel((171, 1242)) == (180, 153, 255),
          "Expected the empty sign-in form")


def steps(link, *actions):
    for action in actions:
        if isinstance(action, (int, float)):
            time.sleep(action)
            continue
        status = link.command(2)
        if status.get("fg") != APP or status.get("covers"):
            raise RuntimeError("VioletSky lost focus")
        if action == ":return":
            link.command(4, a=0x100 | KEYS["Return"], b=2)
        elif isinstance(action, str):
            link.type_text(action)
        else:
            link.gesture(*action)


def record(link, name, *actions):
    directory = OUT / name
    directory.mkdir(parents=True, exist_ok=True)
    done = threading.Event()
    started = time.monotonic()

    def capture():
        samples = []
        last = None
        while not done.is_set():
            t = time.monotonic()
            seq, frame = link.guest.frame()
            if seq != last:
                path = directory / f"{len(samples):04}.png"
                frame.save(path, compress_level=1)
                samples.append([round(t - started, 3), path.name])
                last = seq
            done.wait(max(0, t + 1 / 15 - time.monotonic()))
        return samples

    with ThreadPoolExecutor(max_workers=1) as pool:
        frames = pool.submit(capture)
        try:
            steps(link, *actions)
        finally:
            done.set()
        samples = frames.result()
    duration = round(time.monotonic() - started, 3)
    if len(samples) < 2 or link.command(2).get("fg") != APP:
        raise RuntimeError(f"Invalid take for {name}")
    (directory / "frames.json").write_text(json.dumps(dict(
        duration=duration, frames=samples)), encoding="utf-8")
    print(name, len(samples), "frames in", duration, "seconds", flush=True)


def welcome():
    with guest_session() as link:
        open_app(link, "release")
        steps(link, .6)
        record(link, "welcome", 1.2, (610, 973), 1.4, (611, 973), .7,
               (353, 1370), 2.1, (647, 573), .85)


def example():
    with guest_session() as link:
        open_app(link, "fixtures")
        # No recordings until after the fictional account has opened.
        steps(link, (235, 750), .85, "sky.example", .32, (240, 510), .55,
              "fixture", .42, (318, 891), 3.1, (50, 120), .85, (189, 1355), 1.)
        record(link, "settings", .95, (360, 544), 1.4, (598, 544), 1.32,
               (126, 544), 1., (628, 1355), 1., (628, 1355), .85)
        steps(link, (54, 122), 1., (150, 497), .9)
        typing = [step for char in "What a view!" for step in (char, .114)]
        record(link, "reply", .62, *typing, 1., (630, 1078), 1.5)


def public():
    with guest_session() as link:
        open_app(link, "preview")
        steps(link, (336, 1525), 1.5)
        if link.command(2).get("covers"):
            link.gesture(360, 1360)
        steps(link, 4.2, (255, 127), 1., DEMO, .45, ":return")
        # Start after the progress bar moves. Network startup time varies.
        until(lambda: link.guest.frame()[1].getpixel((108, 1428)) == (206, 187, 255),
              "The pinned public post did not start inline", 55)
        record(link, "video", 4.1, (377, 1052), 1.35, (639, 710), 1.4,
               (360, 1453), 2.3, (61, 126), 2.1)
        steps(link, (63, 239), 2.)
        until(lambda: link.guest.frame()[1].getpixel((109, 348))[2] > 220,
              "Public profile picture did not load", 35)
        steps(link, 1.)
        link.guest.frame()[1].save(OUT / "profile.png")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("take", choices=["welcome", "example", "public"])
    args = cli.parse_args()
    {"welcome": welcome, "example": example, "public": public}[args.take]()
