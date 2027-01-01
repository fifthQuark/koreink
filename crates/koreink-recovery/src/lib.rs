// SPDX-License-Identifier: MIT OR Apache-2.0
//! Recovery for Kore Ink (`docs/23`, D132): recovery codes for a forgotten password, and
//! resetting the device. Going back to the last working version keeps its state with the update
//! helper, in `koreink_update::kept`.
//!
//! This is the part that can be tested without root: every function takes the folder or the
//! [`reset::Target`] it works in. The root helper, `koreink-recovery`, is in `main.rs`.

#![forbid(unsafe_code)]

pub mod code;
pub mod reset;

/// The root helper, started through polkit's `pkexec`, or at each start of the device.
pub const HELPER: &str = "/usr/libexec/koreink/koreink-recovery"; // text-check: not for people (a path)
