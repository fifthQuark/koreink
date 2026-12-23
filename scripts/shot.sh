#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Save the mapped values (what the driver receives) for the light test sheet.
# Milestone M1 version (D40). M2 replaces this with `koreinkctl shot`.
#   scripts/shot.sh out.png [mono16|cfa|palette6]
set -eu
target=${1:?usage: scripts/shot.sh out.png [panel]}
panel=${2:-mono16}
root=$(cd "$(dirname "$0")/.." && pwd)
out="$root/target/sim"
mkdir -p "$out"
[ -f "$out/sheet-light.png" ] || python3 "$root/scripts/test-sheet.py" "$out" >/dev/null
cargo build --quiet --release --package inkmap --features cli --manifest-path "$root/Cargo.toml"
"$root/target/release/inkmap-cli" "$out/sheet-light.png" "$target" --panel "$panel"
