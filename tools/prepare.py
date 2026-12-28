"""Prepare VioletSky's pinned VioletOS SDK without changing a source checkout."""
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BUILD = ROOT / "build"
SDK = BUILD / "sdk"
REF = "99c37e251984cb8493636fa93b1cf7a61e081bf2"
SOURCE = "https://github.com/Immortal-Protocols/VioletOS.git"
FILES = ["apps/lib/violet", "targets/moto-g-pure/credential.rs", "LICENSE"]
TOOLS = ["tools/relro_seal.rs", "tools/elf_check.py", "tools/vbundle.py",
         "apps/open/ladybird/src/ffshim.c"]


def git(repo, *args):
    subprocess.run(["git", "-C", repo, *args], check=True)


def sdk():
    stamp = SDK / ".revision"
    if SDK.exists() and (not stamp.is_file() or stamp.read_text().strip() != REF):
        raise SystemExit("Move the generated build/sdk directory aside and run tools/prepare.py again.")
    if all((SDK / item).exists() for item in FILES + TOOLS):
        return
    if SDK.exists() and not all((SDK / item).exists() for item in FILES):
        raise SystemExit("The SDK is incomplete. Move build/sdk aside and run again.")
    wanted = TOOLS if SDK.exists() else FILES + TOOLS
    with tempfile.TemporaryDirectory(dir=BUILD) as tmp:
        stage = Path(tmp)
        source = os.environ.get("VIOLETOS_SRC")
        if not source:
            # Request just the SDK, build helpers and their containing trees.
            # Batch the required blobs explicitly. Some Windows Git versions
            # do not lazy-fetch missing files during a path-limited checkout.
            source = stage / "repo"
            source.mkdir()
            git(source, "init", "-q")
            git(source, "remote", "add", "origin", SOURCE)
            git(source, "fetch", "--filter=blob:none", "--no-tags", "--depth=1", "origin", REF)
            blobs = subprocess.check_output([
                "git", "-C", source, "ls-tree", "-r", "--format=%(objectname)",
                REF, "--", *wanted,
            ])
            subprocess.run([
                "git", "-C", source, "fetch", "--no-tags", "--no-write-fetch-head",
                "--stdin", "origin",
            ], input=blobs, check=True)
        archive = stage / "sdk.tar"
        git(source, "archive", "--format=tar", "-o", archive, REF, "--", *wanted)
        with tarfile.open(archive) as files:
            files.extractall(stage / "sdk", filter="data")
        if SDK.exists():
            for item in TOOLS:
                (SDK / item).parent.mkdir(exist_ok=True, parents=True)
                (stage / "sdk" / item).replace(SDK / item)
        else:
            # Git archives preserve commit times. A pre-existing Cargo target
            # could otherwise reuse an older SDK built after this commit date.
            (stage / "sdk/apps/lib/violet/src/lib.rs").touch()
            (stage / "sdk/.revision").write_text(REF)
            (stage / "sdk").rename(SDK)


def prepare():
    BUILD.mkdir(exist_ok=True)
    sdk()
    if not os.environ.get("VIOLETSKY_ZIG") and os.name == "nt" and not (BUILD / "toolchain/ziglang/zig.exe").is_file():
        subprocess.run(
            [sys.executable, "-m", "pip", "install", "--target",
             BUILD / "toolchain", "ziglang==0.14.1"],
            check=True,
        )
    print(f"VioletOS SDK {REF[:12]} ready")


if __name__ == "__main__":
    prepare()
