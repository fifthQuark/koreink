// SPDX-License-Identifier: MIT OR Apache-2.0
//! CrossPoint Sync and KOReader Sync support for Kore Ink.
//!
//! Shares `~/.config/koreink/reader-sync.conf` with `koreink-reader` and syncs reading places,
//! bookmarks, highlights/notes, and reading stats bidirectionally using KOReader's `.sdr`
//! sidecar folders (both `koreink-reader`'s notes directory and beside-book `.sdr` folders).
#![forbid(unsafe_code)]

pub mod account;
pub mod client;
pub mod engine;
mod http;
pub mod lua_table;
pub mod sdr;
pub mod state;

pub use account::{
    Account, CROSSPOINT_SERVER, KOREADER_SERVER, ServerKind, config_path, device_name,
    normalize_server, reader_notes_root, state_path, valid_user,
};
pub use client::{
    BookMetadata, BookmarkItem, BookmarkPage, Client, ClippingItem, ClippingPage, ProgressChanges,
    ProgressPush, RemoteProgress, SessionAck, SessionUpload,
};
pub use engine::{SyncOptions, SyncReport, sync_all};
pub use http::SyncError;
