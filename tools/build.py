"""Build an installable ARM64 VioletSky executable with a VioletOS manifest."""
import hashlib
import os
import struct
import subprocess
import sys
from pathlib import Path

from prepare import BUILD, ROOT, SDK, prepare
from dev import project, toolchain

TARGET = "aarch64-unknown-linux-musl"
STORE_ASSET = "violetsky-aarch64.elf"
STORE_LIMIT = 8 << 20


def manifest():
    lines = (ROOT / "manifest.txt").read_text(encoding="ascii").splitlines()
    entries = [s.strip() for s in lines if s.strip() and not s.startswith("#")]
    if len(entries) != 3 or entries[0] != "caps: net camera audio-out" or entries[2] != "serve: apps":
        raise SystemExit("Review VioletSky's capabilities before changing the manifest.")
    reason = entries[1].removeprefix("why: ")
    if reason == entries[1] or not 1 <= len(reason) <= 96 or not reason.isprintable():
        raise SystemExit("Invalid permission explanation.")
    text = ("\n".join(entries) + "\n").encode("ascii")
    return text + struct.pack("<H", len(text)) + b"VMF1"


def check_store(program):
    """Check the exact bytes GitHub will serve, including the permission trailer."""
    if not 64 <= len(program) <= STORE_LIMIT:
        raise ValueError("Violet Store accepts standalone apps up to 8 MiB")
    if program[:6] != b"\x7fELF\x02\x01" or program[16:20] != struct.pack("<HH", 3, 183):
        raise ValueError("Expected an AArch64 little-endian position-independent ELF")
    if not program.endswith(manifest()):
        raise ValueError("Missing or unexpected VMF1 permissions")
    for original, _ in source_paths():
        for value in {str(original), original.as_posix()}:
            if len(value) > 3 and value.encode("utf-8") in program:
                raise ValueError("Public executable contains a local build path")


def check_variant(program, flavor):
    """Keep real network, public preview and fake account transports distinct."""
    check_store(program)
    # A sample handle can also appear in the in-app theme preview. Match
    # the offline identity document and mock server together instead.
    actual = (b"at://sky.example" in program,
              b"https://test.us-west.host.bsky.network" in program,
              b"Test public feeds" in program)
    expected = {"fixtures": (True, True, False), "release": (False, False, False),
                "preview": (False, False, True)}
    if actual != expected[flavor]:
        raise ValueError(f"Expected the {flavor} build. Check the transport before installing.")


def source_paths():
    home = Path.home()
    return [
        (home, "builder"),
        (Path(os.environ.get("CARGO_HOME", home / ".cargo")).resolve(), "cargo"),
        (ROOT, "violetsky"),
    ]


def build(preview=False, fixtures=False):
    if fixtures:
        import clip
        clip.generate()
    features = "offline-fixtures" if fixtures else "emulator-tests" if preview else ""
    sys.path.insert(0, str(SDK / "tools"))
    import elf_check

    crt = Path(subprocess.check_output(
        ["rustc", "--print", "target-libdir", "--target", TARGET], text=True
    ).strip()) / "self-contained"
    if not (crt / "rcrt1.o").exists():
        raise SystemExit(f"Install the Rust standard library with rustup target add {TARGET}")
    seal = BUILD / "relro.o"
    subprocess.run([
        "rustc", "--edition=2021", "--crate-type=lib", "--emit=obj", "-Copt-level=2",
        "-Cpanic=abort", "-Crelocation-model=pic", "-Ccodegen-units=1", "--target", TARGET,
        SDK / "tools/relro_seal.rs", "-o", seal,
    ], check=True)
    # Follow the VioletOS static PIE startup order and seal RELRO after relocation.
    link = [
        "-pie", "--no-dynamic-linker", "-static", "-z", "text", "-z", "relro",
        crt / "rcrt1.o", crt / "crti.o", crt / "crtbeginS.o", f"-L{crt}",
        seal, crt / "crtendS.o", crt / "crtn.o",
    ]
    target = BUILD / "target"
    env = dict(toolchain(), CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER="rust-lld")
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(
        f"--remap-path-prefix={src}={dst}" for src, dst in source_paths()
    )
    subprocess.run([
        "cargo", "rustc", "--manifest-path", project(), "--locked", "--release", "--target", TARGET, "--target-dir", target,
        "--bin", "violetsky", *(["--features", features] if features else []),
        "--", "-Ctarget-cpu=cortex-a53",
        "-Crelocation-model=pic", "-Clink-self-contained=no",
        *(f"-Clink-arg={s}" for s in link),
    ], cwd=ROOT, check=True, env=env)
    elf = (target / TARGET / "release/violetsky").read_bytes()
    if not elf_check.inspect(elf, "aarch64"):
        raise SystemExit("Expected an ARM64 ELF.")
    elf_check.check({"violetsky": elf}, arch="aarch64")
    program = elf + manifest()
    flavor = "fixtures" if fixtures else "preview" if preview else "release"
    check_variant(program, flavor)
    output = BUILD / flavor / STORE_ASSET
    output.parent.mkdir(parents=True, exist_ok=True)
    temp = output.with_suffix(".tmp")
    temp.write_bytes(program)
    temp.replace(output)
    print(f"{output} ({len(program):,} bytes)")
    print(f"SHA-256 {hashlib.sha256(program).hexdigest()}")
    return output


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--fixtures", action="store_true", help="Use only offline fictional accounts")
    group.add_argument("--preview", action="store_true", help="Include a signed-out public feed for emulator testing")
    args = parser.parse_args()
    prepare()
    build(args.preview, args.fixtures)
