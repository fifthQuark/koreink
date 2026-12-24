#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Make crates/koreink-shell/data/freedict.toml, the dictionary download list (D73).

Reads FreeDict's database (https://freedict.org/freedict-database.json) and, for each
dictionary with a StarDict release, the licence in the TEI header of its source file in
https://github.com/freedict/fd-dictionaries. A dictionary whose licence cannot be read is
left out. Usage: scripts/freedict-list.py [database.json] > crates/koreink-shell/data/freedict.toml
"""

import html
import json
import re
import sys
import urllib.error
import urllib.request

DB = "https://freedict.org/freedict-database.json"
TEI = "https://raw.githubusercontent.com/freedict/fd-dictionaries/master/{0}/{0}.tei"
# Only files served from FreeDict's own download site are listed.
URL = re.compile(r"^https://download\.freedict\.org/dictionaries/[a-z-]+/[0-9a-z.]+/freedict-[a-z-]+-[0-9a-z.]+\.stardict\.tar\.xz$")


def fetch(url, limit=None):
    req = urllib.request.Request(url, headers={"User-Agent": "koreink-freedict-list"})
    if limit:
        req.add_header("Range", f"bytes=0-{limit}")
    with urllib.request.urlopen(req, timeout=60) as r:
        return r.read()


def licence(name):
    """The SPDX expression for the licence in the dictionary's TEI header, or None."""
    try:
        tei = fetch(TEI.format(name), 80000).decode("utf-8", "replace")
    except urllib.error.HTTPError:
        return None
    m = re.search(r"<availability.*?</availability>", tei, re.S)
    if not m:
        return None
    a = m.group(0)
    text = html.unescape(re.sub(r"\s+", " ", re.sub(r"<[^>]+>", " ", a))).lower()
    found = []
    # Each licence named in the header, with its version and whether later versions apply.
    for part in re.split(r"(?=gnu general public|gnu free documentation|creative commons|by-sa)", text + " " + " ".join(re.findall(r'target="([^"]+)"', a)).lower()):
        later = "later" in part[:200]
        if part.startswith("gnu general public"):
            v = re.search(r"(?:version|ver\.?)\s*([23])", part[:120])
            if v:
                found.append(f"GPL-{v.group(1)}.0-{'or-later' if later else 'only'}")
        elif part.startswith("gnu free documentation"):
            v = re.search(r"(?:version|ver\.?)\s*(1\.[123])", part[:120])
            if v:
                found.append(f"GFDL-{v.group(1)}-{'or-later' if later else 'only'}")
        elif part.startswith(("creative commons", "by-sa")) and "by-sa" in part[:120] and "3.0" in part[:120]:
            found.append("CC-BY-SA-3.0")
    # The links, where the text names no version.
    for t in re.findall(r'target="([^"]+)"', a):
        if "gpl-2.0" in t and not any(f.startswith("GPL") for f in found):
            found.append("GPL-2.0-or-later" if "later" in text else "GPL-2.0-only")
        if "gpl-3.0" in t and not any(f.startswith("GPL") for f in found):
            found.append("GPL-3.0-or-later" if "later" in text else "GPL-3.0-only")
        if "fdl-1.1" in t and not any(f.startswith("GFDL") for f in found):
            found.append("GFDL-1.1-or-later" if "later" in text else "GFDL-1.1-only")
        if "by-sa/3.0" in t and "CC-BY-SA-3.0" not in found:
            found.append("CC-BY-SA-3.0")
    found = list(dict.fromkeys(found))
    return " AND ".join(found) if found else None


def main():
    db = json.load(open(sys.argv[1])) if len(sys.argv) > 1 else json.loads(fetch(DB))
    out = ["# SPDX-License-Identifier: MIT OR Apache-2.0", "# The dictionaries Kore Ink offers to download (D73). Made by scripts/freedict-list.py;",
           "# do not edit by hand. Each licence was read in the dictionary's TEI header.", ""]
    left_out = []
    for d in sorted((d for d in db if "name" in d), key=lambda d: d["name"]):
        name = d["name"]
        rel = [r for r in d.get("releases", []) if r.get("platform") == "stardict"]
        if not rel or not re.fullmatch(r"[a-z]{3}-[a-z]{3}", name):
            continue
        r = rel[-1]
        if not URL.match(r["URL"]) or not re.fullmatch(r"[0-9a-f]{128}", r["checksum"]):
            left_out.append((name, "unexpected download"))
            continue
        lic = licence(name)
        if not lic:
            left_out.append((name, "licence not found"))
            continue
        src, dst = name.split("-")
        out += [
            "[[dictionary]]",
            f'name = "{name}"',
            f'from = "{src}"',
            f'to = "{dst}"',
            f'version = "{r["version"]}"',
            f'words = {int(d.get("headwords", "0") or 0)}',
            f'size = {int(r["size"])}',
            f'url = "{r["URL"]}"',
            f'sha512 = "{r["checksum"]}"',
            f'licence = "{lic}"',
            "",
        ]
    for name, why in left_out:
        print(f"left out {name}: {why}", file=sys.stderr)
    sys.stdout.write("\n".join(out))


if __name__ == "__main__":
    main()
