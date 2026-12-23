#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Write the trial's sample documents: sample.txt and a three-page sample.pdf, into DIR.

    scripts/vm/sample.py DIR
"""
import os
import sys

LINES = [f"Line {n}: the quick brown fox jumps over the lazy dog." for n in range(1, 41)]


def pdf(pages):
    objs = [b"<< /Type /Catalog /Pages 2 0 R >>", None,
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"]
    kids = []
    for i, text in enumerate(pages):
        body = "BT /F1 18 Tf 72 720 Td 24 TL " + " ".join(
            f"({t}) '" for t in text) + " ET"
        objs.append(f"<< /Length {len(body)} >>\nstream\n{body}\nendstream".encode())
        content = len(objs)
        objs.append(f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] "
                    f"/Resources << /Font << /F1 3 0 R >> >> /Contents {content} 0 R >>".encode())
        kids.append(f"{len(objs)} 0 R")
    objs[1] = f"<< /Type /Pages /Kids [{' '.join(kids)}] /Count {len(kids)} >>".encode()
    data = b"%PDF-1.4\n"
    offsets = []
    for n, o in enumerate(objs, 1):
        offsets.append(len(data))
        data += f"{n} 0 obj\n".encode() + o + b"\nendobj\n"
    xref = len(data)
    data += f"xref\n0 {len(objs) + 1}\n0000000000 65535 f \n".encode()
    data += b"".join(f"{o:010d} 00000 n \n".encode() for o in offsets)
    data += f"trailer\n<< /Size {len(objs) + 1} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n".encode()
    return data


def main():
    out = sys.argv[1]
    with open(os.path.join(out, "sample.txt"), "w") as f:
        f.write("\n".join(LINES * 3) + "\n")
    pages = [[f"Page {p}"] + LINES[:24] for p in (1, 2, 3)]
    with open(os.path.join(out, "sample.pdf"), "wb") as f:
        f.write(pdf(pages))


if __name__ == "__main__":
    main()
