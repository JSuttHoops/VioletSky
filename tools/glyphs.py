"""Repack the Basic Multilingual Plane as independently compressed 256-glyph pages."""
from hashlib import sha256
from pathlib import Path
import gzip
import sys
import zlib
import struct

# https://unifoundry.com/pub/unifont/unifont-17.0.03/font-builds/unifont-17.0.03.hex.gz
expected = "a331625847ecbb88e1d0e54dcb4871f53ff85c1046b6706b758f3bf6cc4ac7cf"
src = Path(sys.argv[1]).read_bytes()
if sha256(src).hexdigest() != expected:
    raise ValueError("Use the original GNU Unifont 17.0.03 HEX download.")
pages = [bytearray(33 * 256) for _ in range(256)]
for line in gzip.decompress(src).decode("ascii").splitlines():
    code, raw = line.split(":")
    value = bytes.fromhex(raw)
    high, low = divmod(int(code, 16), 256)
    page, offset = pages[high], low * 33
    assert len(value) in (16, 32)
    page[offset] = len(value) // 2
    page[offset + 1:offset + 1 + len(value)] = value

result = bytearray(257 * 4)
for i, data in enumerate(pages):
    struct.pack_into("<I", result, i * 4, len(result))
    result.extend(zlib.compress(data, 9))
struct.pack_into("<I", result, 256 * 4, len(result))
dest = Path(__file__).resolve().parents[1] / "src" / "assets" / "bmp.ufz"
dest.parent.mkdir(exist_ok=True)
dest.write_bytes(result)
print(len(result), "bytes")
