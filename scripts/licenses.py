#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Turn `cargo about generate --format json` (on stdin) into the short file Licenses and credits
reads (docs/14): each license text once, and each crate with its version, license, website and
texts. Run by scripts/licenses.sh; the result is data/licenses/rust-crates.json."""
import json
import sys


def main():
    about = json.load(sys.stdin)
    texts = []
    crates = {}
    for lic in about["licenses"]:
        idx = len(texts)
        texts.append({"id": lic["id"], "name": lic["name"], "text": lic["text"].strip("\n")})
        for used in lic["used_by"]:
            c = used["crate"]
            key = (c["name"], c["version"])
            entry = crates.setdefault(key, {
                "name": c["name"],
                "version": c["version"],
                "license": c.get("license") or "",
                "site": c.get("repository") or c.get("homepage") or "",
                "about": (c.get("description") or "").strip(),
                "texts": [],
            })
            entry["texts"].append(idx)
    for c in about["crates"]:
        key = (c["package"]["name"], c["package"]["version"])
        if key not in crates:
            sys.exit(f"{key[0]} {key[1]} has no license text")
    out = {
        "note": "Made by scripts/licenses.sh from cargo about. Do not edit.",
        "texts": texts,
        "crates": sorted(crates.values(), key=lambda c: (c["name"].lower(), c["version"])),
    }
    json.dump(out, sys.stdout, ensure_ascii=False, indent=0)
    sys.stdout.write("\n")


main()
