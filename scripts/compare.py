#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Put screenshots beside the matching design pictures (docs/design/README.md: "take a screenshot at
600 x 800 and compare the two side by side").

    scripts/compare.py SHOT.png DESIGN-NAME OUT.png [--dark]

DESIGN-NAME is a file name in docs/design/light (or dark), such as Settings. The design picture is
1200 x 1600 and is halved to match.
"""
import os
import struct
import sys
import zlib


def read_png(path):
    data = open(path, "rb").read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise SystemExit(f"{path}: not a PNG")
    i, idat, w, palette = 8, b"", 0, b""
    while i < len(data):
        n, kind = struct.unpack(">I4s", data[i:i + 8])
        body = data[i + 8:i + 8 + n]
        i += 12 + n
        if kind == b"IHDR":
            w, h, depth, ctype = struct.unpack(">IIBB", body[:10])
            if depth != 8 or ctype not in (2, 3, 6):
                raise SystemExit(f"{path}: only 8-bit RGB, RGBA or palette")
            bpp = {2: 3, 3: 1, 6: 4}[ctype]
        elif kind == b"PLTE":
            palette = body
        elif kind == b"IDAT":
            idat += body
    raw = zlib.decompress(idat)
    stride = w * bpp
    rows, prev, o = [], bytearray(stride), 0
    for _ in range(h):
        f = raw[o]
        line = bytearray(raw[o + 1:o + 1 + stride])
        o += 1 + stride
        for x in range(stride):
            a = line[x - bpp] if x >= bpp else 0
            b = prev[x]
            c = prev[x - bpp] if x >= bpp else 0
            if f == 1:
                line[x] = (line[x] + a) & 255
            elif f == 2:
                line[x] = (line[x] + b) & 255
            elif f == 3:
                line[x] = (line[x] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        rows.append(bytes(line))
        prev = line
    # To RGB rows.
    if bpp == 4:
        rows = [b"".join(r[k:k + 3] for k in range(0, len(r), 4)) for r in rows]
    elif bpp == 1:
        rows = [b"".join(palette[v * 3:v * 3 + 3] for v in r) for r in rows]
    return w, h, rows


def half(w, h, rows):
    out = []
    for y in range(0, h - 1, 2):
        a, b = rows[y], rows[y + 1]
        line = bytearray()
        for x in range(0, w - 1, 2):
            for ch in range(3):
                k = x * 3 + ch
                line.append((a[k] + a[k + 3] + b[k] + b[k + 3] + 2) // 4)
        out.append(bytes(line))
    return w // 2, h // 2, out


def write_png(path, w, rows):
    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))
    raw = b"".join(b"\0" + r for r in rows)
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, len(rows), 8, 2, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(raw, 6)) + chunk(b"IEND", b"")
    open(path, "wb").write(png)


def main():
    if len(sys.argv) < 4:
        raise SystemExit(__doc__)
    shot, name, out = sys.argv[1:4]
    mode = "dark" if "--dark" in sys.argv[4:] else "light"
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    sw, sh, srows = read_png(shot)
    dw, dh, drows = half(*read_png(os.path.join(root, "docs/design", mode, name + ".png")))
    gap = 16
    h = max(sh, dh)
    white = b"\xff" * 3
    rows = []
    for y in range(h):
        s = srows[y] if y < sh else white * sw
        d = drows[y] if y < dh else white * dw
        rows.append(s + white * gap + d)
    write_png(out, sw + gap + dw, rows)


if __name__ == "__main__":
    main()
