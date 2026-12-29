"""Capture the README on disposable 720 × 1600 VioletOS profiles.

No connection to a running vdev session. Only the public and feed takes read Bluesky.
Review the resulting frames under build/walkthrough before rendering.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
from io import BytesIO
import json
import threading
import time

from build import STORE_ASSET, check_variant
from playback import APP, ROOT, guest_profile, guest_session, until
from emulator_keyboard import KEYS

OUT = ROOT / "build" / "walkthrough"
DEMO = "https://bsky.app/profile/bsky.app/post/3n4dlnvtgi22g"
LANDSCAPES = "https://bsky.app/profile/bluesky.photography/feed/landscapes"


def open_app(link, flavor):
    elf = (ROOT / "build" / flavor / STORE_ASSET).read_bytes()
    check_variant(elf, flavor)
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
        if callable(action):
            action(link)
        elif action == ":return":
            link.command(4, a=0x100 | KEYS["Return"], b=2)
        elif isinstance(action, str):
            link.type_text(action)
        else:
            link.gesture(*action)


def record(link, name, *actions, fps=15):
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
                # A slow filesystem can stall the next frame for an entire swipe.
                data = BytesIO()
                frame.save(data, format="PNG", compress_level=1)
                samples.append((round(t - started, 3), data.getvalue()))
                last = seq
            done.wait(max(0, t + 1 / fps - time.monotonic()))
        return samples

    with ThreadPoolExecutor(max_workers=1) as pool:
        frames = pool.submit(capture)
        try:
            steps(link, *actions)
        finally:
            done.set()
        samples = frames.result()
    duration = round(time.monotonic() - started, 3)
    status = link.command(2)
    if len(samples) < 2 or status.get("fg") != APP or status.get("covers"):
        raise RuntimeError(f"Invalid take for {name}")
    files = []
    for index, (t, png) in enumerate(samples):
        path = directory / f"{index:04}.png"
        path.write_bytes(png)
        files.append((t, path.name))
    (directory / "frames.json").write_text(json.dumps(dict(
        duration=duration, frames=files)), encoding="utf-8")
    print(name, len(samples), "frames in", duration, "seconds", flush=True)


def welcome():
    with guest_session() as link:
        open_app(link, "release")
        steps(link, .6)
        record(link, "welcome", 1.2, (610, 973), 1.4, (611, 973), .7,
               (353, 1370), 2.1, (647, 573), .85)


def open_settings(link):
    open_app(link, "fixtures")
    # No recordings until after the fictional account has opened.
    steps(link, (235, 750), .85, "sky.example", .32, (240, 510), .55,
          "fixture", .42, (318, 891))
    visit_settings(link, (180, 153, 255), (44, 46, 58), 90)


def visit_settings(link, accent, line, tab):
    # The fixture feed can still be initializing the codecs on a slow host.
    # Wait for the actual navigation controls instead of tapping a stale page.
    def at(x, y):
        return link.guest.frame()[1].getpixel((x, y))

    until(lambda: at(103, 1444) == line, "Missing navigation bar")
    steps(link, 1.1, (50, 120))
    until(lambda: at(244, 510) == line, "Missing account drawer")
    steps(link, .62, (189, 1355))
    until(lambda: at(tab, 586) == accent, "Appearance tab not visible")
    steps(link, .66)


def app_api(link, words):
    # vdev's general command parser expects JSON. This Preview command
    # returns plain UTF-8 text even for a successful result.
    try:
        reply = link.command(19, "app-api " + words)
    except json.JSONDecodeError as response:
        return response.doc.strip()
    raise ValueError(f"Unexpected Preview reply: {reply!r}")


def send_theme(link, theme, expected):
    discovery = app_api(link, "discover").split()
    if len(discovery) != 4 or discovery[0] != "ok" or discovery[2:] != [APP, "theme.import"]:
        raise AssertionError(f"Unexpected endpoint: {discovery}")
    payload = json.dumps(theme, separators=(",", ":"), ensure_ascii=False).encode()
    if len(payload) > 208:
        raise ValueError("Preview messages must fit the development command ring")
    ack = app_api(link, f"call {int(discovery[1])} theme.import {payload.hex()}")
    if not ack.startswith("ok "):
        raise AssertionError(ack)
    request_id = int(ack.split()[1])
    for _ in range(80):
        reply = app_api(link, f"result {request_id}")
        if reply != "pending":
            if not reply.startswith("ok "):
                raise AssertionError(reply)
            result = json.loads(bytes.fromhex(reply.split()[1]))
            if result != {"status": expected}:
                raise AssertionError(result)
            print("theme.import", expected, flush=True)
            return
        time.sleep(.08)
    raise TimeoutError("No response to the theme import")


def check_file(link, number, name):
    raw = link.command(14, f"violetsky.local-{number}.theme", a=0, b=1025)
    value = json.loads(raw)
    if value["name"] != name or len(raw) > 1024:
        raise AssertionError("Saved theme differs from preview")
    print("Read back", name, len(raw), "bytes", flush=True)
    return value


def verify_saved_theme(link, legacy):
    # Edit the transferred file, make a separate copy and delete only the copy.
    steps(link, (640, 819), .92, (568, 690), .72, "6B358F", .5,
          (340, 789), .67, (480, 1471), 1.2)
    edited = json.loads(link.command(14, "violetsky.sorbet.theme", b=1025))
    if edited["accent"] != "#6B358F":
        raise AssertionError("Hex edit did not persist")
    steps(link, (638, 819), .77, (130, 1470), .73, "Aurora", .4,
          (362, 788), .59, (360, 1470), 1.3)
    copied = check_file(link, 2 if legacy else 3, "Aurora")
    if copied != dict(edited, name="Aurora"):
        raise AssertionError("Copy did not preserve all six colors")
    steps(link, (637, 819), .84, (654, 123), .73, (214, 1386), 1.4)
    if link.guest.frame()[1].getpixel((12, 375)) != (17, 18, 24):
        raise AssertionError("Deleting the selected copy should return to Dim")
    print("Edit, copy and confirmed deletion passed", flush=True)

    # Exercise the manual JSON fallback, then verify the library and the
    # selected colors after an actual QEMU restart without reinstalling.
    raw = json.loads((ROOT / "themes/twilight.theme").read_bytes())
    steps(link, (530, 576), .82, (145, 1042), .7,
          json.dumps(raw, separators=(",", ":")), 1., (335, 729), .99,
          (355, 1471), 1.7)
    if check_file(link, 2 if legacy else 3, "Twilight") != raw:
        raise AssertionError("Theme JSON did not round-trip")
    link.command(6)
    until(lambda: link.command(2).get("fg") == "home", "Could not leave the app")
    time.sleep(1.5)


def themes(legacy=False):
    with guest_profile() as boot:
        with boot() as link:
            take_themes(link, legacy)
        with boot() as link:
            link.command(5, APP)
            until(lambda: link.command(2).get("fg") == APP, "Reopen after reboot")
            try:
                visit_settings(link, (189, 166, 255), (54, 52, 72), 630)
                steps(link, (630, 544), 1.4)
            except Exception:
                link.guest.frame()[1].save(OUT / "checks/reboot.png")
                raise
            frame = link.guest.frame()[1]
            if frame.getpixel((12, 375)) != (20, 19, 41):
                frame.save(OUT / "checks/reboot.png")
                raise AssertionError("Saved theme failed to survive a full reboot")
            check_file(link, 1, "Sunset")
            check_file(link, 2 if legacy else 3, "Twilight")
            steps(link, (320, 819), .7)
            if link.guest.frame()[1].getpixel((12, 375)) != (255, 249, 243):
                raise AssertionError("Reboot failed to restore the library")
            print("Reboot restored the account, active palette and theme library", flush=True)


def take_themes(link, legacy):
    (OUT / "checks").mkdir(parents=True, exist_ok=True)
    try:
        open_settings(link)
        typing = [step for char in "Sunset" for step in (char, .12)]
        record(link, "checks/legacy" if legacy else "themes", .95, (630, 544), 1.14,
               (205, 582), .94, (224, 570), .76,
               *typing, .46, (342, 789), .74,
               (485, 958, 87, 958, 1150), .4, (301, 1084, 365, 1084, 520),
               .54, (411, 445), .77, (155, 1332), .87, (350, 1471), 2.65)
        sunset = check_file(link, 1, "Sunset")
        if sunset["accent"] == "#B499FF" or sunset["like"] != "#FFA187":
            raise AssertionError("The sliders or role swatches did not update")
        if not legacy:
            steps(link, 1.5)
            tide = json.loads((ROOT / "themes/tidepool.theme").read_bytes())
            send_theme(link, dict(tide, text=tide["surface"]), "low_contrast")
            send_theme(link, dict(tide, invalid=True), "invalid_theme")
            send_theme(link, dict(tide, name=""), "invalid_name")
            record(link, "theme-import", .66, (536, 585), 2.05,
                   lambda dev: send_theme(dev, tide, "preview"), 1.1,
                   lambda dev: send_theme(dev, tide, "busy"), 1.,
                   (350, 1471), 3.9, (351, 819), 1.3, (351, 976), 1.4,
                   (54, 119), 1.5)
            if check_file(link, 2, "Tidepool") != tide:
                raise AssertionError("App API import changed colors")
            if app_api(link, "discover").startswith("ok "):
                raise AssertionError("The app is still advertising outside Custom")
            steps(link, (630, 544), 1.1)
        data = (ROOT / "themes/sorbet.theme").read_bytes()
        path = "violetsky.sorbet.theme"
        link.command(13, path, b=len(data), bulk=data)
        link.command(13, path, a=len(data))
        steps(link, (655, 120), 1.3, (321, 819), 1.)
        frame = link.guest.frame()[1]
        if frame.getpixel((12, 375)) != (255, 249, 243):
            raise AssertionError("Imported file did not apply")
        print("File import and selection passed", flush=True)
        verify_saved_theme(link, legacy)
    except Exception:
        link.guest.frame()[1].save(OUT / ("checks/old.png" if legacy else "checks/failure.png"))
        raise


def example():
    with guest_session() as link:
        open_settings(link)
        record(link, "settings", .95, (270, 544), 1.4, (450, 544), 1.32,
               (90, 544), 1., (628, 1355), 1., (628, 1355), .85)
        steps(link, (54, 122), 1., (150, 497), .9)
        typing = [step for char in "What a view!" for step in (char, .114)]
        record(link, "reply", .62, *typing, 1., (630, 1078), 1.5)


def open_public(link, url):
    open_app(link, "preview")
    steps(link, .6, (336, 1525), 1.5)
    if link.command(2).get("covers"):
        # Network prompt on a fresh disposable guest. v21 centers the dialog.
        frame = link.guest.frame()[1]
        if frame.getpixel((396, 918)) == (209, 176, 254):
            link.gesture(508, 964)
        else:
            link.gesture(360, 1360)
    until(lambda: link.guest.frame()[1].getpixel((103, 1444)) == (44, 46, 58),
          "Public preview did not reach Search", 40)
    steps(link, .8, (255, 127), 1., url, .45, ":return")


def feed():
    with guest_session() as link:
        open_public(link, LANDSCAPES)
        # Visit the next two posts once so photos have time to load on slow networks.
        down = (382, 1194, 372, 598, 870)
        more = (375, 1210, 357, 568, 880)
        back = (370, 301, 378, 1362, 432)
        steps(link, 8., down, 4., more, 5., back, 3.)
        record(link, "feed", 1.2, down, 1.7, more, 1.9, back, 2.4, fps=24)


def public():
    with guest_session() as link:
        open_public(link, DEMO)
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
    cli.add_argument("take", choices=["welcome", "example", "themes", "legacy", "public", "feed"])
    args = cli.parse_args()
    {"welcome": welcome, "example": example, "public": public, "feed": feed,
     "themes": themes, "legacy": lambda: themes(legacy=True)}[args.take]()
