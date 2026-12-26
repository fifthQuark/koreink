// SPDX-License-Identifier: MIT OR Apache-2.0
//! Color mapping for e-ink panels (docs/02). Pure functions, no `unsafe`, no file I/O.
//!
//! An sRGB frame goes through linear light and OKLab, is scaled into the panel's black-to-paper
//! range, fitted into the panel's colors at constant hue, and dithered by panel position to the
//! panel's real levels or inks. Everything before the dither depends only on the input color, so it
//! is computed once per profile into a [`Lut`].
#![forbid(unsafe_code)]

pub mod color;
pub mod fit;
pub mod lut;
pub mod profile;
pub mod simulate;

pub use fit::{ColorMode, Tone};
pub use lut::{Frame, FrameError, FrameMut, Lut, Quality, Rect, expand, map};
pub use profile::{Clean, Kind, Panel, ProfileError, ProfileErrorKind, Refresh};
pub use simulate::simulate;
