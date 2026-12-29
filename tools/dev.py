"""Local builds use the committed Store dependencies and the same Rust files.

The Store manifest inherits violet from the official Docker workspace. For
host tests we need it only on the device target. Keep test features, native
toolchain configuration and the generated workspace out of release inputs.
"""
import os
import subprocess
import sys
import tomllib

from prepare import BUILD, ROOT, SDK, prepare

LOCAL = BUILD / "development"


def write_once(path, data):
    if not path.exists() or path.read_bytes() != data:
        path.write_bytes(data)


def project():
    LOCAL.mkdir(parents=True, exist_ok=True)
    # Cargo walks upwards looking for a workspace for path dependencies.
    # Stop that search here, before the unbound Store manifest.
    write_once(BUILD / "Cargo.toml", f'[workspace]\nresolver = "2"\nmembers = ["{SDK.name}/apps/lib/violet"]\n'.encode())
    source = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    sdk = tomllib.loads(source)["dependencies"]["violet"]
    if sdk != {"workspace": True, "features": ["image-fonts"]}:
        raise ValueError("Check the local SDK declaration against the Store manifest")
    # Keep a single source of version requirements. Cargo rejects a changed
    # dependency graph because every command uses the official lock.
    source = "\n".join(line for line in source.splitlines() if not line.startswith("violet ="))
    source += f"""

[workspace]

[lib]
path = "../../src/lib.rs"

[[bin]]
name = "violetsky"
path = "../../src/main.rs"

[target.'cfg(all(target_os="linux",target_arch="aarch64"))'.dependencies]
violet = {{path = "../{SDK.name}/apps/lib/violet", default-features = false, features = ["image-fonts"]}}

[features]
offline-fixtures = []
emulator-tests = []

[profile.release]
panic = "abort"
opt-level = "s"
strip = true
lto = "thin"
codegen-units = 1

[profile.release.package.violet]
opt-level = 3

[profile.release.package.jpeg-decoder]
opt-level = 3

[profile.release.package.rust_h264]
opt-level = 3

[profile.release.package.symphonia-codec-aac]
opt-level = 3

[profile.test]
opt-level = 1
"""
    for folder, kind in (("examples", "example"), ("tests", "test")):
        for path in sorted((ROOT / folder).glob("*.rs")):
            source += f'\n[[{kind}]]\nname = "{path.stem}"\npath = "../../{folder}/{path.name}"\n'
    file = LOCAL / "Cargo.toml"
    write_once(file, source.encode("utf-8"))
    write_once(LOCAL / "Cargo.lock", (ROOT / "Cargo.lock").read_bytes())
    return file


def toolchain():
    env = os.environ.copy()
    if os.name == "nt":
        env["CC_aarch64_unknown_linux_musl"] = str(ROOT / "tools/cc.cmd")
        env["AR_aarch64_unknown_linux_musl"] = str(ROOT / "tools/ar.cmd")
    return env


if __name__ == "__main__":
    if len(sys.argv) < 2 or sys.argv[1] not in ("test", "run", "fmt", "clippy", "check", "fetch", "tree"):
        raise SystemExit("Use python tools/dev.py test, run, fmt, clippy, check, fetch or tree")
    prepare()
    cmd = ["cargo", sys.argv[1], "--manifest-path", str(project())]
    if sys.argv[1] != "fmt":
        cmd.append("--locked")
    sys.exit(subprocess.call([*cmd, *sys.argv[2:]], cwd=ROOT, env=toolchain()))
