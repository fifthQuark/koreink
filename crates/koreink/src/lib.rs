// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Kore Ink compositor (docs/01). Built on Smithay from milestone M2.
//!
//! `unsafe` is denied everywhere except the `sys` module, and every `unsafe` block there carries a
//! `// SAFETY:` comment (CLAUDE.md).
#![deny(unsafe_code)]
#![deny(clippy::indexing_slicing)]
#![deny(clippy::undocumented_unsafe_blocks)]

pub mod ipc;
pub mod policy;
pub mod sys;

/// The version shown by `--version`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
