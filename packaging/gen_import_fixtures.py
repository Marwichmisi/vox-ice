#!/usr/bin/env python3
"""Generate independent import fixtures for vox-formats tests.

Written directly from the REA layout notes (docs/reverse/07-rea-formats.md),
NOT by capturing our Rust writers' output: QB/XRAW/SLAB/OBJ/PNG bytes are
constructed here from the documented layouts so the Rust parsers are tested
against an independent encoder. Regenerate with:

    python3 packaging/gen_import_fixtures.py

Outputs (committed): testdata/fixture_cube.qb, fixture_volume.xraw,
fixture_model.slab, fixture_cube.obj, fixture_sprite.png
"""
import struct
import zlib
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "testdata"


def write_qb(path: Path) -> None:
    # Header 24B: version 1.1.0.0, colorFormat=0 (RGBA), reserved=1,
    # compression=0 (none), reserved=0, numModels=1.
    header = struct.pack("<4BIIII", 1, 1, 0, 0, 0, 1, 0, 0) + struct.pack("<I", 1)
    assert len(header) == 24
    name = b"fix"
    size = struct.pack("<III", 3, 2, 2)
    pos = struct.pack("<iii", 0, 0, 0)
    # Words x-fastest: lin = x + SX*(y + SY*z). File (0,0,0)=red,
    # (2,1,1)=blue (RGBA bytes in LE word order R,G,B,A).
    words = [0] * (3 * 2 * 2)
    def idx(x, y, z):
        return x + 3 * (y + 2 * z)
    words[idx(0, 0, 0)] = struct.unpack("<I", bytes([255, 0, 0, 255]))[0]
    words[idx(2, 1, 1)] = struct.unpack("<I", bytes([0, 0, 255, 255]))[0]
    body = b"".join(struct.pack("<I", w) for w in words)
    path.write_bytes(header + bytes([len(name)]) + name + size + pos + body)


def write_xraw(path: Path) -> None:
    sx, sy, sz = 3, 2, 2
    voxels = bytearray(sx * sy * sz)
    voxels[0 + sx * (0 + sy * 0)] = 7
    voxels[2 + sx * (1 + sy * 1)] = 9
    palette = bytearray(256 * 4)
    def set_pal(i, rgba):
        palette[i * 4: i * 4 + 4] = bytes(rgba)
    set_pal(7, (10, 20, 30, 255))
    set_pal(9, (200, 210, 220, 255))
    header = b"XRAW" + bytes([0, 4, 8, 8]) + struct.pack("<IIII", sx, sy, sz, 256)
    path.write_bytes(header + bytes(voxels) + bytes(palette))


def write_slab(path: Path) -> None:
    d0, d1, d2 = 3, 2, 2
    data = bytearray([0xFF] * (d0 * d1 * d2))
    def fidx(a, b, c):  # d0 outer, d2 fastest
        return (a * d1 + b) * d2 + c
    # Internal (0,1,0)=5 -> file d1=D1-1-1=0, d2=D2-1-0=1, value 5-1=4.
    data[fidx(0, 0, 1)] = 4
    # Internal (2,0,1)=9 -> file d1=1, d2=0, value 8.
    data[fidx(2, 1, 0)] = 8
    palette = bytearray(768)  # 256 RGB entries, 6 bits per channel
    def set_pal(entry, rgb6):
        palette[entry * 3: entry * 3 + 3] = bytes(rgb6)
    set_pal(4, (63, 0, 0))    # internal 5 -> (252,0,0) via <<2 (clamped)
    set_pal(8, (0, 32, 16))   # internal 9 -> (0,128,64)
    header = struct.pack("<iii", d0, d1, d2)
    path.write_bytes(header + bytes(data) + bytes(palette))


def write_obj(path: Path) -> None:
    # Unit cube, single UV at u=7/256 (palette index 7 after voxelize),
    # faces split as v/vt/vn triples like the reference exporter.
    verts = [(0,0,0),(1,0,0),(1,1,0),(0,1,0),(0,0,1),(1,0,1),(1,1,1),(0,1,1)]
    faces = [(1,2,3,4),(5,8,7,6),(1,5,6,2),(2,6,7,3),(3,7,8,4),(4,8,5,1)]
    lines = [f"v {x} {y} {z}" for x, y, z in verts]
    lines.append(f"vt {7/256:.6f} 0.500000")
    lines.append("vn 0 0 1")
    tok = lambda v: f"{v}/1/1"
    lines += ["f " + " ".join(tok(v) for v in f) for f in faces]
    path.write_text("\n".join(lines) + "\n")


def png_chunk(tag: bytes, data: bytes) -> bytes:
    return (struct.pack(">I", len(data)) + tag + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF))


def write_png(path: Path) -> None:
    # 2x2 RGBA: top row red/green, bottom row blue/transparent.
    rows = [
        bytes([255, 0, 0, 255, 0, 255, 0, 255]),
        bytes([0, 0, 255, 255, 0, 0, 0, 0]),
    ]
    raw = b"".join(b"\x00" + r for r in rows)
    ihdr = struct.pack(">IIBBBBB", 2, 2, 8, 6, 0, 0, 0)
    png = (b"\x89PNG\r\n\x1a\n" + png_chunk(b"IHDR", ihdr)
           + png_chunk(b"IDAT", zlib.compress(raw)) + png_chunk(b"IEND", b""))
    path.write_bytes(png)


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    write_qb(OUT / "fixture_cube.qb")
    write_xraw(OUT / "fixture_volume.xraw")
    write_slab(OUT / "fixture_model.slab")
    write_obj(OUT / "fixture_cube.obj")
    write_png(OUT / "fixture_sprite.png")
    print("wrote fixtures to", OUT)


if __name__ == "__main__":
    main()
