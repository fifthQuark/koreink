#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Show how the test sheet looks on a panel: mono16, cfa or palette6.
# Milestone M1 version: maps and simulates the sheet with inkmap-cli (D40). M2 replaces this with
# the compositor, nested or headless.
#   scripts/run-sim.sh mono16|cfa|palette6 [extra inkmap-cli options]
set -eu
panel=${1:?usage: scripts/run-sim.sh mono16|cfa|palette6 [options]}
shift
root=$(cd "$(dirname "$0")/.." && pwd)
out="$root/target/sim"
mkdir -p "$out"
[ -f "$out/sheet-light.png" ] || python3 "$root/scripts/test-sheet.py" "$out" >/dev/null
cargo build --quiet --release --package inkmap --features cli --manifest-path "$root/Cargo.toml"
for look in light dark; do
    "$root/target/release/inkmap-cli" "$out/sheet-$look.png" "$out/$panel-$look.png" --panel "$panel" --simulate "$@"
    echo "$out/$panel-$look.png"
done
# Dither dots look wrong when a viewer shrinks the image; also write reading-distance previews.
python3 "$root/scripts/view.py" "$out/$panel-light.png" "$out/$panel-dark.png" 2>/dev/null ||
    echo "scripts/view.py needs Pillow and numpy; skipped the -view.png previews" >&2
