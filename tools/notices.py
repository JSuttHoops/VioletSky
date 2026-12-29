"""Collect notices from the locked ARM64 dependencies and pinned SDK."""
import argparse
import json
from pathlib import Path
import subprocess
from dev import project
from prepare import ROOT, SDK, REF, sdk


def clean(text):
    return "\n".join(line.rstrip() for line in text.strip().splitlines())


def packages():
    return json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--offline", "--format-version", "1",
        "--manifest-path", project(), "--filter-platform", "aarch64-unknown-linux-musl",
    ]))["packages"]


def contents():
    sdk()
    entries = [
        "VioletSky third-party notices",
        "This software is based in part on the work of the Independent JPEG Group.",
        "The release includes the original Symphonia source packages in "
        "VioletSky-notices.zip under sources/. Their files remain under MPL-2.0.",
        f"VioletOS SDK and build helpers\nhttps://github.com/Immortal-Protocols/VioletOS/tree/{REF}",
        "Faceplate scroll.rs\nhttps://github.com/Immortal-Protocols/VioletOS/blob/"
        "99c37e251984cb8493636fa93b1cf7a61e081bf2/apps/lib/violet/src/faceplate/scroll.rs",
        clean((SDK / "LICENSE").read_text(encoding="utf-8")),
    ]
    for entry in sorted((ROOT / "licenses").glob("*.txt")):
        entries += [entry.stem, clean(entry.read_text(encoding="utf-8"))]
    fonts = SDK / "apps/lib/violet/fonts"
    for name in ["LICENSE", "faceplate/GeistMono-OFL.txt", "faceplate/Inter-OFL.txt",
                 "emoji/Mona-OFL.txt", "emoji/Noto-Emoji-OFL.txt", "emoji/Unicode-LICENSE.txt"]:
        entries += ["VioletOS fonts/" + name, clean((fonts / name).read_text(encoding="utf-8"))]

    for pkg in sorted(packages(), key=lambda p: (p["name"], p["version"])):
        name, version = pkg["name"], pkg["version"]
        if name in ("violetsky", "violet"):
            continue
        license_id = pkg["license"]
        folder = Path(pkg["manifest_path"]).parent
        if name in ("symphonia-core", "symphonia-codec-aac") and license_id == "MPL-2.0":
            selected = []  # The complete license appears once above.
        elif name == "ring":
            selected = ["LICENSE", "LICENSE-other-bits", "LICENSE-BoringSSL"]
        elif name == "unicode-ident":
            selected = ["LICENSE-MIT", "LICENSE-UNICODE"]
        elif name in ("chrono", "untrusted", "libm"):
            selected = ["LICENSE.txt"]
        elif "MIT" in license_id or name in ("jpeg-encoder", "dlmalloc"):
            options = ["LICENSE-MIT", "LICENSE-MIT.md", "LICENSE-MIT.txt",
                       "LICENSE", "LICENSE.md", "LICENSE.txt"]
            selected = [next(file for file in options if (folder / file).is_file())]
        elif license_id in ("Zlib", "Unicode-3.0", "BSD-3-Clause", "ISC", "CDLA-Permissive-2.0"):
            selected = ["LICENSE"]
        else:
            raise RuntimeError(f"Review {name} for {license_id}")
        entries += [f"{name} {version} · {license_id}\nhttps://crates.io/crates/{name}/{version}"]
        for file in selected:
            entries.append(clean((folder / file).read_text(encoding="utf-8")))
        if name == "jpeg-encoder":
            block = (folder / "src/fdct.rs").read_text(encoding="utf-8")
            header, marker, _ = block.partition(" * This file contains a slower")
            if not marker or "Independent JPEG Group" not in header:
                raise RuntimeError("Review the JPEG encoder attribution")
            entries.append(clean(header) + "\n */")
    return "\n\n".join(entries) + "\n"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    out = ROOT / "THIRD_PARTY.txt"
    result = contents()
    if parser.parse_args().check:
        if out.read_text(encoding="utf-8") != result:
            raise SystemExit("Run python tools/notices.py after reviewing dependency changes.")
    else:
        out.write_text(result, encoding="utf-8", newline="\n")
    print(f"{out.name} contains {len(result.splitlines())} lines.")
