#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Save what a running Kore Ink shows, as a PNG (D40). Started from scripts/run-sim.sh, or any
# compositor reachable through KOREINK_SOCKET or XDG_RUNTIME_DIR.
#   scripts/shot.sh out.png [--source|--simulated]
# Default: the mapped values the driver receives. --source is the frame before mapping,
# --simulated how the panel should look.
set -eu
target=${1:?usage: scripts/shot.sh out.png [--source|--simulated]}
shift
root=$(cd "$(dirname "$0")/.." && pwd)
features="--package koreink --no-default-features --bin koreinkctl"
if cargo build --quiet $features --manifest-path "$root/Cargo.toml" 2>/dev/null; then
    bin="$root/target/debug"
else
    "$root/scripts/ci.sh" debian cargo build --quiet $features
    bin="$root/target-debian/debug"
fi
case $target in /*) ;; *) target="$PWD/$target" ;; esac
exec "$bin/koreinkctl" shot "$target" "$@"
