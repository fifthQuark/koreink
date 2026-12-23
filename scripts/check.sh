#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Everything CI checks inside one distribution, in order. POSIX sh (docs/09).
set -eu
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo xtask check
# No Kore Ink binary links a systemd library directly (docs/09, D42). What libinput or libseat
# link in turn is the distribution's choice.
cargo build --workspace --bins --locked --quiet
dir=${CARGO_TARGET_DIR:-target}/debug
bad=0
for f in "$dir"/*; do
    [ -f "$f" ] && [ -x "$f" ] || continue
    if readelf -d "$f" 2>/dev/null | grep 'NEEDED' | grep -q 'libsystemd'; then
        echo "$f links libsystemd directly" >&2 # text-check: not for people
        bad=1
    fi
done
[ "$bad" = 0 ]
# Every control on every sample page has a name for people (docs/10).
scripts/check-labels.sh "$dir"
