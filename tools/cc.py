#!/usr/bin/env python3
"""Normalize only the explicit cc-rs triple. Cargo also uses it in output paths."""

import os
import subprocess
import sys
from pathlib import Path

zig = os.environ.get("VIOLETSKY_ZIG", Path(__file__).resolve().parents[1] / "build/toolchain/ziglang/zig.exe")
args = [arg for arg in sys.argv[1:] if arg != "--target=aarch64-unknown-linux-musl"]
sys.exit(subprocess.call([zig, "cc", "-target", "aarch64-linux-musl", *args]))
