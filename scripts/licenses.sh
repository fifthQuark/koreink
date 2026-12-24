#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Write data/licenses/rust-crates.json, the Rust crates' licenses for Licenses and credits
# (docs/14). Needs cargo-about. Run after changing dependencies; a test fails until it is run.
set -eu
cd "$(dirname "$0")/.."
cargo about generate --format json --workspace | python3 -I scripts/licenses.py > data/licenses/rust-crates.json.new
mv data/licenses/rust-crates.json.new data/licenses/rust-crates.json
