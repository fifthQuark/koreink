#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Everything CI checks inside one distribution, in order. POSIX sh (docs/09).
set -eu
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo xtask check
