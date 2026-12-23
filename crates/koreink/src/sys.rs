// SPDX-License-Identifier: MIT OR Apache-2.0
//! The only module where `unsafe` is allowed: buffer mapping and passing file descriptors.
//! Every `unsafe` block needs a `// SAFETY:` comment. Nothing here yet.
#![allow(unsafe_code)]
