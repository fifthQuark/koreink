// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Kore Ink compositor (docs/01), built on Smithay.
//!
//! `unsafe` is denied everywhere except the `sys` module, and every `unsafe` block there carries a
//! `// SAFETY:` comment (CLAUDE.md).
#![deny(unsafe_code)]
#![deny(clippy::indexing_slicing)]
#![deny(clippy::undocumented_unsafe_blocks)]

pub mod app_window;
pub mod buttons;
pub mod control;
pub mod draw;
pub mod gesture;
pub mod gpu;
pub mod input;
pub mod ipc;
pub mod keep;
#[cfg(feature = "kms")]
pub mod kms;
pub mod lock;
pub mod mouse;
#[cfg(feature = "nested")]
pub mod nested;
pub mod pen;
pub mod pen_out;
pub mod policy;
pub mod present;
pub mod refresh;
pub mod rotation;
pub mod run;
pub mod screen;
pub mod shot;
pub mod size;
pub mod state;
pub mod sys;
pub mod tables;
pub mod typing;

/// The version shown by `--version`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
