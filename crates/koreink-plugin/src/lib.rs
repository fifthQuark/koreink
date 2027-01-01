// SPDX-License-Identifier: MIT OR Apache-2.0
//! Plugin protocol 1 (docs/13): the manifest, the messages both ways, and running a plugin.
//! Used by the shell, which hosts sources, and by the built-in reader, which hosts the `reader`
//! ability.
#![forbid(unsafe_code)]

pub mod install;
pub mod manifest;
pub mod protocol;
pub mod runner;
mod unzip;
