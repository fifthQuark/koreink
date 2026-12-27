// SPDX-License-Identifier: MIT OR Apache-2.0
//! Persisted sync cursors and tombstone tracking at `$XDG_DATA_HOME/koreink/sync-state.json`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{Value, json};

/// Sync state across runs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SyncState {
    /// Cursor from `GET /api/v1/progress/changes`.
    pub progress_cursor: i64,
    /// Per-book sync state keyed by 32-hex KOReader partial MD5.
    pub books: BTreeMap<String, BookState>,
    /// Session IDs already acknowledged by `PUT /api/v1/stats/sessions`.
    pub synced_sessions: BTreeSet<String>,
    /// `until` from `GET /api/v1/stats/books`: other devices' stats uploaded since then are new.
    pub stats_until: i64,
    /// Books whose time on every device has been fetched at least once.
    pub times_fetched: BTreeSet<String>,
    /// For each book, the time of the last status change sent or taken from the server.
    pub status_synced: BTreeMap<String, i64>,
    /// Books whose missing cover was already asked of the server.
    pub covers_asked: BTreeSet<String>,
    /// When the account's history and totals were last fetched.
    pub history_at: i64,
    /// Books whose title and authors were sent with `PUT /api/v1/documents`.
    pub details_sent: BTreeSet<String>,
    /// What the last global counters sent were, to send them again only when they change.
    pub global_sent: String,
}

/// Per-book cursor and local-snapshot tracking.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BookState {
    /// Last xpointer pushed from this device.
    pub last_pushed_progress: Option<String>,
    /// File mtime of the newest local `.sdr` when progress was last synced.
    pub last_local_mtime: i64,
    /// Timestamp of the last synced remote progress row.
    pub last_remote_ts: i64,
    /// Cursor (`until`) for `/api/v1/bookmarks/{document}`.
    pub bookmarks_until: i64,
    /// Cursor for `/api/v1/clippings/{document}`.
    pub clippings_cursor: i64,
    /// Active bookmark IDs known after the last sync (used to emit tombstones on delete).
    pub known_bookmarks: BTreeSet<String>,
    /// Active clipping IDs known after the last sync (used to emit tombstones on delete).
    pub known_clippings: BTreeSet<String>,
}

impl SyncState {
    /// Load state from `path`, returning defaults when missing or invalid.
    pub fn load(path: &Path) -> SyncState {
        let Ok(text) = std::fs::read_to_string(path) else {
            return SyncState::default();
        };
        let Ok(v) = serde_json::from_str::<Value>(&text) else {
            return SyncState::default();
        };
        let progress_cursor = v
            .get("progress_cursor")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let mut books = BTreeMap::new();
        if let Some(map) = v.get("books").and_then(Value::as_object) {
            for (doc, b) in map {
                books.insert(
                    doc.clone(),
                    BookState {
                        last_pushed_progress: b
                            .get("last_pushed_progress")
                            .and_then(Value::as_str)
                            .map(str::to_owned),
                        last_local_mtime: b
                            .get("last_local_mtime")
                            .and_then(Value::as_i64)
                            .unwrap_or(0),
                        last_remote_ts: b
                            .get("last_remote_ts")
                            .and_then(Value::as_i64)
                            .unwrap_or(0),
                        bookmarks_until: b
                            .get("bookmarks_until")
                            .and_then(Value::as_i64)
                            .unwrap_or(0),
                        clippings_cursor: b
                            .get("clippings_cursor")
                            .and_then(Value::as_i64)
                            .unwrap_or(0),
                        known_bookmarks: string_set(b.get("known_bookmarks")),
                        known_clippings: string_set(b.get("known_clippings")),
                    },
                );
            }
        }
        let synced_sessions = string_set(v.get("synced_sessions"));
        SyncState {
            progress_cursor,
            books,
            synced_sessions,
            stats_until: v.get("stats_until").and_then(Value::as_i64).unwrap_or(0),
            times_fetched: string_set(v.get("times_fetched")),
            status_synced: v
                .get("status_synced")
                .and_then(Value::as_object)
                .map(|m| {
                    m.iter()
                        .filter_map(|(k, t)| Some((k.clone(), t.as_i64()?)))
                        .collect()
                })
                .unwrap_or_default(),
            covers_asked: string_set(v.get("covers_asked")),
            history_at: v.get("history_at").and_then(Value::as_i64).unwrap_or(0),
            details_sent: string_set(v.get("details_sent")),
            global_sent: v
                .get("global_sent")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
        }
    }

    /// Save state atomically to `path`.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut books_obj = serde_json::Map::new();
        for (doc, b) in &self.books {
            books_obj.insert(
                doc.clone(),
                json!({
                    "last_pushed_progress": b.last_pushed_progress,
                    "last_local_mtime": b.last_local_mtime,
                    "last_remote_ts": b.last_remote_ts,
                    "bookmarks_until": b.bookmarks_until,
                    "clippings_cursor": b.clippings_cursor,
                    "known_bookmarks": b.known_bookmarks.iter().collect::<Vec<_>>(),
                    "known_clippings": b.known_clippings.iter().collect::<Vec<_>>(),
                }),
            );
        }
        let payload = json!({
            "progress_cursor": self.progress_cursor,
            "books": books_obj,
            "synced_sessions": self.synced_sessions.iter().collect::<Vec<_>>(),
            "stats_until": self.stats_until,
            "times_fetched": self.times_fetched.iter().collect::<Vec<_>>(),
            "status_synced": self.status_synced,
            "covers_asked": self.covers_asked.iter().collect::<Vec<_>>(),
            "history_at": self.history_at,
            "details_sent": self.details_sent.iter().collect::<Vec<_>>(),
            "global_sent": self.global_sent,
        });
        let tmp = path.with_extension("json.new");
        std::fs::write(&tmp, payload.to_string())?;
        std::fs::rename(tmp, path)
    }
}

fn string_set(val: Option<&Value>) -> BTreeSet<String> {
    val.and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}
