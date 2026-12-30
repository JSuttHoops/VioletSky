"""Package the upstream Docker output. Never compile or change the release ELF."""
import argparse
import hashlib
import io
import json
from pathlib import Path
import subprocess
import tomllib
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

import build
import bundle
import notices
from prepare import BUILD, ROOT, sdk

VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
TAG = f"v{VERSION}"
DEST = BUILD / f"store-{VERSION}"
ELF = "violetsky-violet-aarch64.elf"
MANIFEST = "violet-build.json"
ARCHIVE = f"VioletSky-{TAG}-source.zip"
BUILDER = "70738046ad6feb49e8803a479f868b34eef60c17954f51fe60401683be8ddd6c"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def git(*args):
    return subprocess.check_output(["git", "-C", ROOT, "-c", "core.autocrlf=false", *args])


def check_input(program, manifest, commit):
    build.check_variant(program, "release")
    if json.loads(manifest) != {
        "artifact": ELF, "builder_sha256": BUILDER, "platform": "linux/arm64",
        "schema": 1, "sha256": digest(program), "source_commit": commit,
        "target": build.TARGET,
    }:
        raise ValueError("Wrong source commit, builder, program or target")


def policy(data):
    return {
        "schema": 1,
        "package": "violetsky",
        "update_policy": "credential-migration",
        "artifact_sha256": digest(data),
        "credential_slots": ["account"],
    }


def notice_archive(commit):
    """Include unmodified MPL source packages with checksums from Cargo.lock."""
    files = {name: git("show", f"{commit}:{name}") for name in (
        "LICENSE", "THIRD_PARTY.txt", "licenses/MPL-2.0.txt", "docs/video.md"
    )}
    locked = tomllib.loads(git("show", f"{commit}:Cargo.lock").decode())["package"]
    crates = {(p["name"], p["version"]): p["checksum"] for p in locked if "checksum" in p}
    for pkg in notices.packages():
        if pkg["license"] != "MPL-2.0":
            continue
        key = pkg["name"], pkg["version"]
        registry = Path(pkg["manifest_path"]).parents[1]
        filename = "-".join(key) + ".crate"
        content = (registry.parents[1] / "cache" / registry.name / filename).read_bytes()
        if digest(content) != crates[key]:
            raise ValueError(f"Cargo.lock checksum mismatch for {filename}")
        files["sources/" + filename] = content
    buffer = io.BytesIO()
    with ZipFile(buffer, "w") as archive:
        for name, data in sorted(files.items()):
            info = ZipInfo(name)
            info.create_system = 3
            info.external_attr = 0o100644 << 16
            archive.writestr(info, data, compress_type=ZIP_DEFLATED)
    return buffer.getvalue()


def materials(candidate):
    if git("status", "--porcelain"):
        raise ValueError("Use a clean checkout of the commit built by the Store")
    commit = git("rev-parse", "HEAD").decode().strip()
    program = (candidate / ELF).read_bytes()
    manifest = (candidate / MANIFEST).read_bytes()
    check_input(program, manifest, commit)
    data = bundle.pack(program)
    archive = git("archive", "--format=zip", f"--prefix=VioletSky-{VERSION}/", commit)
    if len(archive) > 32 << 20:
        raise ValueError("Source archive exceeds the upstream verification limit")
    with ZipFile(io.BytesIO(archive)) as z:
        if z.comment != commit.encode() or z.testzip() is not None:
            raise ValueError("Invalid Git source archive")
    assets = {
        ELF: program,
        MANIFEST: manifest,
        bundle.BUNDLE: data,
        ARCHIVE: archive,
        "violet-install.json": (json.dumps(policy(data), indent=2) + "\n").encode(),
        "VioletSky-notices.zip": notice_archive(commit),
    }
    assets["SHA256SUMS"] = "".join(
        f"{digest(content)}  {name}\n" for name, content in sorted(assets.items())
    ).encode("ascii")
    return assets


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--input", type=Path, required=True, help="Unpacked violet-store-build directory")
    parser.add_argument("--check", action="store_true", help="Compare existing files without writing")
    args = parser.parse_args()
    sdk()
    if notices.contents() != (ROOT / "THIRD_PARTY.txt").read_text(encoding="utf-8"):
        raise SystemExit("Review the results of python tools/notices.py before publishing.")
    assets = materials(args.input)
    if not args.check:
        DEST.mkdir(exist_ok=True)
        for name, content in assets.items():
            path = DEST / name
            if path.is_symlink() or path.exists() and path.read_bytes() != content:
                raise SystemExit(f"Move aside the old {name} before packaging another candidate.")
        for name, content in assets.items():
            (DEST / name).write_bytes(content)
    if {p.name for p in DEST.iterdir()} != set(assets):
        raise SystemExit(f"Unexpected contents of {DEST.name}. Review before publishing.")
    for name, content in assets.items():
        path = DEST / name
        if path.is_symlink() or path.read_bytes() != content:
            raise SystemExit(f"Unexpected release asset: {name}")
        print(f"{name}  {len(content):,} bytes  {digest(content)}")


if __name__ == "__main__":
    main()
