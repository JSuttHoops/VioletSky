"""Install the exact ELF, including serve: apps, in the local vdev emulator."""
from pathlib import Path
import argparse
import base64
import json
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT.parent.parent))
from vdev.rpc import request
from vdev.checks import wait_for, run_app
from build import STORE_ASSET, check_variant

NAME = "violetsky"


def install(path):
    program = path.read_bytes()
    check_variant(program, path.parent.name)
    receipt = request("install", name=NAME, title="VioletSky",
                      data=base64.b64encode(program).decode())
    if receipt.get("name") != NAME or receipt.get("bytes") != len(program):
        raise RuntimeError("The installation receipt did not match the build.")
    print(json.dumps(receipt))
    if receipt.get("persisted") is False:
        print("VioletOS loaded this install into memory only. Check guest storage "
              "before relying on saved settings or using a live account.", file=sys.stderr)
    run_app(NAME)


def focused():
    if request("status")["guest"].get("fg") != NAME:
        raise RuntimeError("VioletSky lost focus. No further input sent.")


def checks():
    """Use a clean test profile. Never capture or type on another app."""
    import io
    from PIL import Image
    for step in json.loads((ROOT / "test.json").read_text(encoding="utf-8")):
        action, args = next(iter(step.items()))
        focused()
        if action == "pixel":
            x, y, color = args
            expect = bytes.fromhex(color.lstrip("#"))

            def matches():
                focused()
                data = base64.b64decode(request("screenshot")["data"])
                return bytes(Image.open(io.BytesIO(data)).convert("RGB").getpixel((x, y))) == expect

            wait_for(f"pixel {args}", matches, timeout=24)
        elif action == "tap":
            request("tap", x=args[0], y=args[1])
        elif action == "swipe":
            request("swipe", x=args[0], y=args[1], x2=args[2], y2=args[3], ms=args[4])
        elif action == "delay":
            time.sleep(args / 1000)
        else:
            raise ValueError(action)
        print(f"Passed {action}")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--test", action="store_true")
    cli.add_argument("--checks-only", action="store_true")
    group = cli.add_mutually_exclusive_group()
    group.add_argument("--fixtures", action="store_true", help="Use only offline fictional accounts")
    group.add_argument("--preview", action="store_true", help="Use a test-only build")
    args = cli.parse_args()
    if not args.checks_only:
        name = "fixtures" if args.fixtures else "preview" if args.preview else "release"
        install(ROOT / "build" / name / STORE_ASSET)
    if args.test or args.checks_only:
        checks()
