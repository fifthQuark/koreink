#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Run apps on a simulated panel: the compositor in a desktop window, showing how the panel
# would look (D40). For the test sheet alone, use scripts/sheet-sim.sh.
#   scripts/run-sim.sh mono16|cfa|palette6 [WxH] [-- command ...]
# Without a command, a terminal is started if one is found. While it runs, scripts/shot.sh and
# koreinkctl work from another terminal.
set -eu
panel=${1:?usage: scripts/run-sim.sh mono16|cfa|palette6 [WxH] [-- command ...]}
shift
size=702x936
case ${1:-} in [0-9]*x[0-9]*) size=$1; shift ;; esac
[ "${1:-}" != "--" ] || shift
root=$(cd "$(dirname "$0")/.." && pwd)
# The desktop needs no KMS backend, so no libseat or libudev headers. Without the other
# development files here (pixman, xkbcommon), build in the Debian container instead.
features="--package koreink --no-default-features --features nested"
if cargo build --quiet $features --manifest-path "$root/Cargo.toml" 2>/dev/null; then
    bin="$root/target/debug"
else
    "$root/scripts/ci.sh" debian cargo build --quiet $features
    bin="$root/target-debian/debug"
fi
if [ $# -eq 0 ]; then
    for t in foot ptyxis kgx gnome-terminal; do
        if command -v "$t" >/dev/null; then set -- "$t"; break; fi
    done
fi
# Apps that find a running copy of themselves on the desktop's session bus would open there.
if [ $# -gt 0 ] && command -v dbus-run-session >/dev/null; then set -- dbus-run-session "$@"; fi
export KOREINK_PANEL_DIR="$root/panels"
exec "$bin/koreink" --backend nested --simulate --panel "$panel" --size "$size" -- "$@"
