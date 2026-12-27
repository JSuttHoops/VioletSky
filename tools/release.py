"""Build a Store bundle with verified account migration and source materials."""

import argparse
import hashlib
import io
import json
import os
import struct
import subprocess
import sys
import tempfile
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

import build
import media
from prepare import BUILD, ROOT, SDK, prepare

DEST = BUILD / "store"
BUNDLE = "violetsky-aarch64.vbdl"
ENTRY = "bin/violetsky"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def pack(program):
    """Ship just the native program, with the manifest in the bundle header."""
    build.check_variant(program, "release")
    envelope = build.manifest()
    binary = program[:-len(envelope)]
    manifest = envelope[:-6].decode("ascii")
    sys.path.insert(0, str(SDK / "tools"))
    import vbundle
    with tempfile.TemporaryDirectory(dir=BUILD) as tmp:
        exe = Path(tmp) / ENTRY
        exe.parent.mkdir()
        exe.write_bytes(binary)
        data = bytearray(vbundle.pack_bundle(Path(tmp), ENTRY, manifest, chunked=True))

    # Windows has no POSIX executable bit. Normalize the only index record
    # before hashing the bundle. The SDK chunk table covers the payload.
    magic, version, flags, count, index = struct.unpack_from("<8s4I", data)
    if (magic, version, flags, count) != (vbundle.MAGIC, 1, vbundle.HDR_CHUNKED, 1):
        raise ValueError("Unexpected SDK bundle format")
    length, _, _, start, size = struct.unpack_from("<HHIII", data, index)
    if data[index + 16:index + 16 + length] != ENTRY.encode() or data[start:start + size] != binary:
        raise ValueError("Unexpected entry point")
    struct.pack_into("<HI", data, index + 2, vbundle.FLAG_EXEC, 0o100755)
    return bytes(data)


def notices():
    """Only explicitly listed files enter the archive. Never include build logs."""
    files = ["LICENSE", "THIRD_PARTY.txt", "licenses/FFmpeg-LGPL-2.1.txt",
             "docs/video.md", "tools/media.py", "tools/media.sh", "tools/packets.h"]
    buffer = io.BytesIO()
    with ZipFile(buffer, "w") as archive:
        for name in files:
            info = ZipInfo(name)
            info.external_attr = 0o100644 << 16
            content = (ROOT / name).read_text(encoding="utf-8").encode()
            archive.writestr(info, content, compress_type=ZIP_DEFLATED)
    return buffer.getvalue()


def materials(program):
    source = (BUILD / "media/ffmpeg.tar.xz").read_bytes()
    if digest(source) != media.FILES["ffmpeg.tar.xz"][1]:
        raise ValueError("The official release must include the pinned FFmpeg sources")
    bundle = pack(program)
    policy = {
        "schema": 1,
        "package": "violetsky",
        "update_policy": "credential-migration",
        "artifact_sha256": digest(bundle),
        "credential_slots": ["account"],
    }
    assets = {
        BUNDLE: bundle,
        "violet-install.json": (json.dumps(policy, indent=2) + "\n").encode(),
        "VioletSky-notices.zip": notices(),
        "ffmpeg-8.1.4.tar.xz": source,
    }
    assets["SHA256SUMS"] = "".join(
        f"{digest(data)}  {name}\n" for name, data in sorted(assets.items())
    ).encode("ascii")
    return assets


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Compare existing files without writing")
    args = parser.parse_args()
    if os.getenv("VIOLETSKY_FFMPEG_SOURCE"):
        raise SystemExit("Unset VIOLETSKY_FFMPEG_SOURCE before making a Store release.")
    prepare()
    subprocess.run([sys.executable, ROOT / "tools/notices.py", "--check"], check=True)
    exe = BUILD / "release" / build.STORE_ASSET if args.check else build.build()
    assets = materials(exe.read_bytes())
    if not args.check:
        DEST.mkdir(exist_ok=True)
        for name, data in assets.items():
            (DEST / name).write_bytes(data)
    if {p.name for p in DEST.iterdir()} != set(assets):
        raise SystemExit("Unexpected contents of build/store. Review the directory before publishing.")
    for name, content in assets.items():
        path = DEST / name
        if path.is_symlink() or path.read_bytes() != content:
            raise SystemExit(f"Unexpected release asset: {name}")
        print(f"{name}  {len(content):,} bytes  {digest(content)}")
