// SPDX-License-Identifier: MIT OR Apache-2.0
//! Kore Ink's library: the books in the book folders, their details, status and when they were
//! last opened (docs/10, docs/19). Used by the shell's Books and Library tabs.

#![forbid(unsafe_code)]

mod db;
pub mod details;
pub mod edits;
pub mod fingerprint;
pub mod md5;
pub mod reading;
pub mod views;
mod xml;
mod zip;

pub use db::{
    Book, Collection, KEEP_REMOVED, Library, LibraryError, Removed, Scan, Status, data_dir,
    default_sort, now, removed_store,
};
pub use details::Details;
pub use edits::{EditError, Edits, Field, field_text, suggest};
pub use fingerprint::fingerprint;
pub use reading::{ReadingLog, Sitting, Summary, SyncedTime, Timer};
pub use views::{Group, by_author, by_opened, by_series, by_title, title_key};
