"""Install the exact release VBDL over Preview on a disposable disk, then reboot."""

from contextlib import suppress
import hashlib
import json

from playback import APP, ROOT, guest_profile, until
from record import steps
from release import BUNDLE, DEST
from vdev.transport import RING


def install(link):
    program = (DEST / BUNDLE).read_bytes()
    policy = json.loads((DEST / "violet-install.json").read_bytes())
    sha = hashlib.sha256(program).digest()
    if policy != {"schema": 1, "package": APP, "update_policy": "credential-migration",
                  "artifact_sha256": sha.hex(), "credential_slots": ["account"]}:
        raise ValueError("Bad release manifest")
    # VSHM INSTALL_BEGIN with neither RAW_ELF nor REPLACE. The guest verifies
    # the entire upload against the digest passed to INSTALL_COMMIT.
    link.command(9, APP + "\0VioletSky", a=len(program))
    try:
        for pos in range(0, len(program), RING):
            block = program[pos:pos + RING]
            link.command(10, a=pos, b=len(block), bulk=block, timeout=90)
        receipt = link.command(11, sha, a=len(program), timeout=120)
    except Exception:
        with suppress(Exception):
            link.command(12, APP, timeout=5)
        raise
    if not (receipt.get("persisted") and receipt.get("name") == APP
            and receipt.get("bytes") == len(program)):
        raise RuntimeError("The guest did not persist the bundle")
    print(f"Installed {len(program):,} bytes with SHA-256 {sha.hex()}", flush=True)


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


if __name__ == "__main__":
    with guest_profile() as boot:
        with boot() as link:
            install(link)
            check(link)
        with boot() as link:
            check(link)
    print("Bundle survived a cold boot without reinstalling")
