"""Package one ELF and its VMF1 permissions as a native VioletOS bundle."""
from contextlib import suppress
import hashlib
from pathlib import Path
import struct
import sys
import tempfile

import build
from prepare import BUILD, SDK

BUNDLE = "violetsky-aarch64.vbdl"
ENTRY = "bin/violetsky"
sys.path.insert(0, str(SDK / "tools"))


def recover(data):
    """Read the actual bundle index, verify every chunk and recover the Store ELF."""
    import vbundle
    (magic, version, flags, count, index, index_len, mf, mf_len, entry, entry_len, size,
     table, table_len, shift, reserved) = struct.unpack_from("<8s14I", data)
    if (magic, version, flags, count, size, shift, reserved) != (
            vbundle.MAGIC, 1, vbundle.HDR_CHUNKED, 1, len(data), vbundle.CHUNK_SHIFT, 0):
        raise ValueError("Invalid bundle header")
    if data[entry:entry + entry_len] != ENTRY.encode() or table != index + index_len:
        raise ValueError("Invalid bundle entry or index")
    length, flags, mode, start, size = struct.unpack_from("<HHIII", data, index)
    if (data[index + 16:index + 16 + length] != ENTRY.encode()
            or flags != vbundle.FLAG_EXEC or mode != 0o100755
            or start != vbundle.align(table + table_len, vbundle.CHUNK)
            or vbundle.align(start + size, vbundle.CHUNK) != len(data)
            or table_len != 32 * ((len(data) - start) // vbundle.CHUNK)):
        raise ValueError("Invalid executable record")
    for k, at in enumerate(range(start, len(data), vbundle.CHUNK)):
        chunk = data[at:at + vbundle.CHUNK]
        if hashlib.sha256(chunk).digest() != data[table + 32*k:table + 32*(k+1)]:
            raise ValueError("Invalid bundle chunk")
    program = data[start:start + size] + data[mf:mf + mf_len] + struct.pack("<H", mf_len) + b"VMF1"
    build.check_store(program)
    return program


def pack(program, flavor="release"):
    import vbundle
    build.check_variant(program, flavor)
    envelope = build.manifest()
    with tempfile.TemporaryDirectory(dir=BUILD) as tmp:
        exe = Path(tmp) / ENTRY
        exe.parent.mkdir()
        exe.write_bytes(program[:-len(envelope)])
        data = bytearray(vbundle.pack_bundle(Path(tmp), ENTRY, envelope[:-6].decode("ascii"), chunked=True))
    # Windows has no POSIX executable bit. Normalize the sole index record.
    index, = struct.unpack_from("<I", data, 20)
    struct.pack_into("<HI", data, index + 2, vbundle.FLAG_EXEC, 0o100755)
    data = bytes(data)
    if recover(data) != program:
        raise ValueError("Packaging changed the executable or permissions")
    return data


def install(link, data):
    """Use the verified bundle upload path in a fresh Preview profile."""
    from vdev.transport import RING
    recover(data)
    sha = hashlib.sha256(data).digest()
    link.command(9, "violetsky\0VioletSky", a=len(data))
    try:
        for pos in range(0, len(data), RING):
            block = data[pos:pos + RING]
            link.command(10, a=pos, b=len(block), bulk=block, timeout=90)
        receipt = link.command(11, sha, a=len(data), timeout=120)
    except Exception:
        with suppress(Exception):
            link.command(12, "violetsky", timeout=5)
        raise
    if not (receipt.get("persisted") and receipt.get("name") == "violetsky"
            and receipt.get("bytes") == len(data)):
        raise RuntimeError("Preview did not persist the bundle")
    print(f"Installed {len(data):,} bytes with SHA-256 {sha.hex()}", flush=True)
