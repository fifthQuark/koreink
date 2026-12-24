// SPDX-License-Identifier: MIT OR Apache-2.0
//! OPDS catalogs as a Kore Ink plugin (docs/12, M9 in docs/05): OPDS 1.2 and 2.0, search, sign-in
//! with HTTP Basic, covers and book files, spoken over plugin protocol 1 (docs/13).
#![forbid(unsafe_code)]

pub mod feed;
pub mod http;
pub mod plugin;
pub mod store;
pub mod url;
pub mod xml;
