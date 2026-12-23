// SPDX-License-Identifier: MIT OR Apache-2.0
//! Shared test helpers: the example profiles and the reference data.
#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use inkmap::Panel;

pub fn profile(name: &str) -> Panel {
    let path = format!("{}/../../panels/{name}.ini", env!("CARGO_MANIFEST_DIR"));
    Panel::parse(&std::fs::read_to_string(&path).unwrap()).unwrap()
}
pub fn mono16() -> Panel {
    profile("generic-mono16")
}
pub fn cfa() -> Panel {
    profile("example-cfa")
}
pub fn palette6() -> Panel {
    profile("example-palette6")
}

pub fn reference() -> serde_json::Value {
    let path = format!("{}/tests/data/reference.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

pub fn hex(h: &str) -> [u8; 3] {
    let v = u32::from_str_radix(h.trim_start_matches('#'), 16).unwrap();
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}
