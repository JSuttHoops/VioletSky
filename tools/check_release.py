"""Test the exact Docker program in Preview on a disposable, unsigned-in disk."""
import argparse
import json
import time

from playback import APP, ROOT, guest_profile, until
from record import steps
from release import DEST, ELF, MANIFEST, check_input, git, policy
import bundle


def install(link, raw):
    program = (DEST / ELF).read_bytes()
    check_input(program, (DEST / MANIFEST).read_bytes(), git("rev-parse", "HEAD").decode().strip())
    if raw:
        receipt = link.install(APP, "VioletSky", program)
        if receipt.get("name") != APP or receipt.get("bytes") != len(program):
            raise ValueError("Bad ELF install receipt")
        print("Docker ELF persisted:", receipt.get("persisted"), flush=True)
        return receipt.get("persisted")
    data = (DEST / bundle.BUNDLE).read_bytes()
    if bundle.recover(data) != program:
        raise ValueError("The bundle differs from the reviewed ELF")
    if json.loads((DEST / "violet-install.json").read_bytes()) != policy(data):
        raise ValueError("Bad release install policy")
    bundle.install(link, data)
    return True


def check(link):
    link.command(5, APP)
    until(lambda: link.command(2).get("fg") == APP, "App did not start")
    for step in json.loads((ROOT / "test.json").read_bytes()):
        key, args = next(iter(step.items()))
        if key == "pixel":
            x, y, expected = args
            rgb = tuple(bytes.fromhex(expected[1:]))
            until(lambda: link.guest.frame()[1].getpixel((x, y)) == rgb,
                  f"Sign-in control at {x}, {y} did not appear", 30)
        elif key == "tap":
            steps(link, tuple(args))
        else:
            raise ValueError(key)
    print("Sign-in, DM switch, keyboard and account options passed", flush=True)


def permission(link):
    # Other ways to sign in -> Phone browser. Stop at the trusted OS sheet.
    # No user credentials, network approval or account interaction.
    time.sleep(.55)
    steps(link, (340, 1366), .9, (333, 981))
    until(lambda: link.command(2).get("covers"), "Missing system prompt")
    until(lambda: any("policy: violetsky (" in line and "may not use net (asking)" in line
                      for line in link.guest.guest_log().splitlines()), "Wrong permission prompt")
    print("VioletOS requested Internet permission before browser sign-in", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--raw-elf", action="store_true", help="Also usable on older Preview with raw ELF support")
    args = parser.parse_args()
    with guest_profile() as boot:
        with boot() as link:
            persisted = install(link, args.raw_elf)
            check(link)
        if persisted:
            with boot() as link:
                check(link)
                print("Cold boot passed without reinstalling", flush=True)
                permission(link)
        else:
            print("Raw ELF only ran from RAM. Run again without --raw-elf to verify permissions and reboot.")
