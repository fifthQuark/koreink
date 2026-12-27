// SPDX-License-Identifier: MIT OR Apache-2.0
//! KOSync and CrossPoint Sync (`/api/v1`) REST client.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::account::{Account, device_name};
use crate::http::{SyncError, get_bytes, request, request_url};

/// Batch limits mandated by the CrossPoint Sync API.
pub const MAX_PROGRESS_BATCH: usize = 20;
pub const MAX_BOOKMARK_BATCH: usize = 50;
pub const MAX_CLIPPING_BATCH: usize = 50;
pub const MAX_STATS_BATCH: usize = 20;
pub const MAX_SESSION_BATCH: usize = 20;

/// Reading progress returned by `GET /syncs/progress/{doc}` or `/api/v1/progress`.
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteProgress {
    /// Book document ID (KOReader 32-hex partial MD5).
    pub document: String,
    /// XPointer string.
    pub progress: String,
    /// Completion fraction in `0.0..=1.0`.
    pub percentage: f64,
    /// Name of the device that saved this progress.
    pub device: String,
    /// ID of the device that saved this progress.
    pub device_id: String,
    /// Unix timestamp (seconds) when this progress was saved.
    pub timestamp: i64,
    /// Canonical document ID aliases (from `/api/v1/progress/changes`).
    pub aliases: Vec<String>,
    /// The book's status on CrossPoint Sync (`reading`, `paused`, `finished`, `dnf`), if given.
    pub status: Option<String>,
    /// When that status was set by hand on some device, unix seconds; `None` when the server
    /// worked it out from the place.
    pub status_at: Option<i64>,
    /// `auto` when the server paused the book by itself after days without reading.
    pub pause_reason: Option<String>,
}

/// Optional book metadata sent alongside progress to CrossPoint Sync.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BookMetadata {
    /// File name (e.g. `Harbor.epub`).
    pub filename: Option<String>,
    /// Book title.
    pub title: Option<String>,
    /// Authors string.
    pub authors: Option<String>,
    /// BCP 47 language tag.
    pub language: Option<String>,
}

/// Progress upload payload.
#[derive(Debug, Clone, PartialEq)]
pub struct ProgressPush {
    /// Book document ID (32-hex partial MD5).
    pub document: String,
    /// XPointer string.
    pub progress: String,
    /// Fraction in `0.0..=1.0`.
    pub percentage: f64,
    /// Device name.
    pub device: String,
    /// Device ID.
    pub device_id: String,
    /// Optional metadata (sent only to extended servers).
    pub metadata: Option<BookMetadata>,
}

/// Incremental change feed page from `GET /api/v1/progress/changes`.
#[derive(Debug, Clone, PartialEq)]
pub struct ProgressChanges {
    /// Cursor to pass as `since` on the next request.
    pub cursor: i64,
    /// True when more pages follow.
    pub more: bool,
    /// Changed documents.
    pub changes: Vec<RemoteProgress>,
}

/// Bookmark item in `/api/v1/bookmarks/{document}`.
#[derive(Debug, Clone, PartialEq)]
pub struct BookmarkItem {
    /// Deterministic ID: first 16 lowercase hex chars of SHA-256(xpath).
    pub id: String,
    /// XPointer (empty when `deleted`).
    pub xpath: String,
    /// Percentage in `0.0..=1.0`.
    pub percentage: f64,
    /// Short summary or chapter text.
    pub summary: String,
    /// Optional label.
    pub name: Option<String>,
    /// Optional layout hints.
    pub si: Option<u32>,
    /// Optional page count hint.
    pub pc: Option<u32>,
    /// Optional page-in-chapter hint.
    pub pp: Option<u32>,
    /// True for a tombstone.
    pub deleted: bool,
    /// Server-side update timestamp (unix seconds).
    pub updated_at: i64,
}

/// A page returned by `GET /api/v1/bookmarks/{document}`.
#[derive(Debug, Clone, PartialEq)]
pub struct BookmarkPage {
    /// Cursor for the next `since`.
    pub until: i64,
    /// True if more pages follow.
    pub more: bool,
    /// Returned items (including tombstones).
    pub items: Vec<BookmarkItem>,
}

/// Highlight/clipping item in `/api/v1/clippings/{document}`.
#[derive(Debug, Clone, PartialEq)]
pub struct ClippingItem {
    /// Deterministic ID: first 16 lowercase hex chars of SHA-256(created_at_decimal + text).
    pub id: String,
    /// Spine index hint.
    pub spine: u32,
    /// Start page hint.
    pub start_page: u32,
    /// End page hint.
    pub end_page: u32,
    /// Total pages hint.
    pub pages: u32,
    /// Start word hint.
    pub start_word: u32,
    /// End word hint.
    pub end_word: u32,
    /// Total words hint.
    pub words: u32,
    /// Optional paragraph index.
    pub para: Option<u32>,
    /// Chapter name (≤ 64 chars).
    pub chapter: String,
    /// Highlighted quote text (≤ 4096 UTF-8 bytes).
    pub text: String,
    /// Optional user note (≤ 4096 UTF-8 bytes).
    pub note: Option<String>,
    /// Optional color name (KOReader color name).
    pub color: Option<String>,
    /// Optional display order from the source reader.
    pub source_order: Option<u32>,
    /// Creation timestamp (unix seconds).
    pub created_at: i64,
    /// True for a tombstone.
    pub deleted: bool,
    /// Server-side update timestamp (unix seconds).
    pub updated_at: i64,
}

/// A page returned by `GET /api/v1/clippings/{document}`.
#[derive(Debug, Clone, PartialEq)]
pub struct ClippingPage {
    /// True when the server uses cursor-based v2 sync.
    pub v2: bool,
    /// Next cursor (v2) or `until` timestamp (v1).
    pub cursor: i64,
    /// True if more pages follow.
    pub more: bool,
    /// Returned items (including tombstones).
    pub items: Vec<ClippingItem>,
}

/// One measured reading session uploaded to `PUT /api/v1/stats/sessions`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionUpload {
    /// Stable ID (1..=64 ASCII alphanumeric, `_`, or `-`).
    pub session_id: String,
    /// 32-hex partial MD5 book ID.
    pub document: String,
    /// Start time (unix UTC seconds).
    pub started_at: i64,
    /// End time (unix UTC seconds).
    pub ended_at: i64,
    /// Active reading seconds (must be `>= 10` and `<= ended_at - started_at`).
    pub seconds: i64,
    /// Local timezone UTC offset in minutes at capture.
    pub utc_offset_minutes: i32,
}

/// Acknowledgment from `PUT /api/v1/stats/sessions`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SessionAck {
    /// Session IDs the server acknowledged (stored, duplicate, or permanently refused).
    pub accepted_session_ids: Vec<String>,
}

/// A book's reading time on every device, from `GET /api/v1/stats/books/{document}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BookTime {
    /// Seconds read, all devices together (`combined.seconds`).
    pub seconds: i64,
    /// Sittings, all devices together (`combined.sessions`).
    pub sessions: i64,
    /// When it was started on any device, unix seconds (`combined.start_date`).
    pub started: Option<i64>,
    /// When it was finished, unix seconds (`combined.finished_date`).
    pub finished: Option<i64>,
}

/// One sitting in the account's reading history, from any device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryLine {
    /// The book's 32-hex fingerprint.
    pub document: String,
    /// When it started, unix seconds.
    pub start: i64,
    /// How long, in seconds.
    pub seconds: i64,
}

/// The account's reading totals on every device, from `GET /api/v1/stats/overview`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Totals {
    /// Seconds read in all.
    pub seconds: i64,
    /// Seconds read today.
    pub today_seconds: i64,
    /// Seconds read this week, from Monday.
    pub week_seconds: i64,
    /// Days with any reading.
    pub reading_days: i64,
    /// Days in a row up to today.
    pub current_streak: i64,
    /// The most days in a row.
    pub longest_streak: i64,
    /// Books finished in all.
    pub books_finished: i64,
    /// Books finished this year.
    pub finished_this_year: i64,
}

/// Client bound to an [`Account`].
#[derive(Debug, Clone)]
pub struct Client {
    server: String,
    user: String,
    key: String,
    extended: bool,
}

impl Client {
    /// Build a client from an account.
    pub fn new(account: &Account) -> Client {
        Client {
            server: account.server.trim_end_matches('/').to_owned(),
            user: account.user.clone(),
            key: account.key.clone(),
            extended: account.extended,
        }
    }

    fn call(
        &self,
        method: &str,
        path: &str,
        body: Option<&str>,
    ) -> Result<(u32, String), SyncError> {
        request(&self.server, &self.user, &self.key, method, path, body)
    }

    /// `GET /users/auth`: verify username and MD5 key.
    pub fn check_auth(&self) -> Result<(), SyncError> {
        let (code, _) = self.call("GET", "/users/auth", None)?;
        match code {
            200 => Ok(()),
            401 | 403 => Err(SyncError::Unauthorized),
            c => Err(SyncError::Server(c)),
        }
    }

    /// `POST /users/create`: register a new account using the MD5 key as password.
    pub fn create_account(&self) -> Result<(), SyncError> {
        let body = json!({ "username": self.user, "password": self.key });
        let (code, _) = request(
            &self.server,
            "",
            "",
            "POST",
            "/users/create",
            Some(&body.to_string()),
        )?;
        match code {
            200 | 201 => Ok(()),
            402 | 409 => Err(SyncError::Taken),
            403 => Err(SyncError::Forbidden),
            401 => Err(SyncError::Unauthorized),
            c => Err(SyncError::Server(c)),
        }
    }

    /// Probe whether the server implements CrossPoint Sync's `/api/v1` surface.
    pub fn speaks_extended(&self) -> bool {
        matches!(
            self.call("GET", "/api/v1/progress?limit=1", None),
            Ok((200, _))
        )
    }

    /// `GET /syncs/progress/{document}`: newest progress across all devices.
    pub fn pull_progress(&self, document: &str) -> Result<Option<RemoteProgress>, SyncError> {
        // text-check: not for people (URL path)
        let (code, body) = self.call("GET", &format!("/syncs/progress/{document}"), None)?;
        match code {
            200 => {
                let v: Value =
                    serde_json::from_str(&body).map_err(|_| SyncError::InvalidResponse)?;
                Ok(parse_progress(&v, Some(document)))
            }
            401 | 403 => Err(SyncError::Unauthorized),
            404 => Ok(None),
            c => Err(SyncError::Server(c)),
        }
    }

    /// `PUT /syncs/progress`: upload progress for one book (with optional metadata on extended servers).
    pub fn push_progress(&self, item: &ProgressPush) -> Result<i64, SyncError> {
        let body = progress_push_json(item, self.extended);
        let (code, resp) = self.call("PUT", "/syncs/progress", Some(&body.to_string()))?;
        match code {
            200..=202 => Ok(serde_json::from_str::<Value>(&resp)
                .ok()
                .and_then(|v| v.get("timestamp").and_then(Value::as_i64))
                .unwrap_or(0)),
            401 | 403 => Err(SyncError::Unauthorized),
            c => Err(SyncError::Server(c)),
        }
    }

    /// `PUT /api/v1/progress/batch`: upload up to 20 books at once; falls back to per-book PUT on 404.
    pub fn push_progress_batch(
        &self,
        items: &[ProgressPush],
    ) -> Result<Vec<(String, i64)>, SyncError> {
        let mut out = Vec::with_capacity(items.len());
        for chunk in items.chunks(MAX_PROGRESS_BATCH) {
            if chunk.is_empty() {
                continue;
            }
            if !self.extended {
                for item in chunk {
                    let ts = self.push_progress(item)?;
                    out.push((item.document.clone(), ts));
                }
                continue;
            }
            let payload = json!({
                "items": chunk.iter().map(|i| progress_push_json(i, true)).collect::<Vec<_>>()
            });
            let (code, resp) =
                self.call("PUT", "/api/v1/progress/batch", Some(&payload.to_string()))?;
            match code {
                200..=202 => {
                    let v: Value =
                        serde_json::from_str(&resp).map_err(|_| SyncError::InvalidResponse)?;
                    if let Some(arr) = v.get("items").and_then(Value::as_array) {
                        for entry in arr {
                            if let (Some(doc), Some(ts)) = (
                                entry.get("document").and_then(Value::as_str),
                                entry.get("timestamp").and_then(Value::as_i64),
                            ) {
                                out.push((doc.to_owned(), ts));
                            }
                        }
                    }
                }
                404 | 405 => {
                    for item in chunk {
                        let ts = self.push_progress(item)?;
                        out.push((item.document.clone(), ts));
                    }
                }
                401 => return Err(SyncError::Unauthorized),
                c => return Err(SyncError::Server(c)),
            }
        }
        Ok(out)
    }

    /// `GET /api/v1/progress`: list all synced documents on an extended server.
    pub fn list_progress(&self) -> Result<Vec<RemoteProgress>, SyncError> {
        let mut all = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..50 {
            let path = match &cursor {
                // text-check: not for people (URL query)
                Some(c) => format!("/api/v1/progress?limit=200&cursor={}", percent_encode(c)),
                None => "/api/v1/progress?limit=200".to_owned(),
            };
            let (code, body) = self.call("GET", &path, None)?;
            match code {
                200 => {
                    let v: Value =
                        serde_json::from_str(&body).map_err(|_| SyncError::InvalidResponse)?;
                    if let Some(items) = v.get("items").and_then(Value::as_array) {
                        for item in items {
                            if let Some(p) = parse_progress(item, None) {
                                all.push(p);
                            }
                        }
                    }
                    cursor = v
                        .get("next")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned);
                    if cursor.is_none() {
                        break;
                    }
                }
                401 | 403 => return Err(SyncError::Unauthorized),
                404 => return Ok(Vec::new()),
                c => return Err(SyncError::Server(c)),
            }
        }
        Ok(all)
    }

    /// `GET /api/v1/progress/changes`: incremental change feed. Returns `Ok(None)` if route is absent.
    pub fn pull_progress_changes(
        &self,
        since: i64,
        device_id: &str,
    ) -> Result<Option<ProgressChanges>, SyncError> {
        // text-check: not for people (URL query)
        let path = format!(
            "/api/v1/progress/changes?since={since}&limit=50&device={}",
            percent_encode(device_id)
        );
        let (code, body) = self.call("GET", &path, None)?;
        match code {
            200 => {
                let v: Value =
                    serde_json::from_str(&body).map_err(|_| SyncError::InvalidResponse)?;
                let cursor = v.get("cursor").and_then(Value::as_i64).unwrap_or(since);
                let more = v.get("more").and_then(Value::as_bool).unwrap_or(false);
                let changes = v
                    .get("changes")
                    .and_then(Value::as_array)
                    .map(|arr| arr.iter().filter_map(|i| parse_progress(i, None)).collect())
                    .unwrap_or_default();
                Ok(Some(ProgressChanges {
                    cursor,
                    more,
                    changes,
                }))
            }
            404 | 405 => Ok(None),
            401 | 403 => Err(SyncError::Unauthorized),
            c => Err(SyncError::Server(c)),
        }
    }

    /// `GET /api/v1/bookmarks/{document}?since=&limit=100`.
    pub fn pull_bookmarks(&self, document: &str, since: i64) -> Result<BookmarkPage, SyncError> {
        // text-check: not for people (URL query)
        let path = format!("/api/v1/bookmarks/{document}?since={since}&limit=100");
        let (code, body) = self.call("GET", &path, None)?;
        match code {
            200 => {
                let v: Value =
                    serde_json::from_str(&body).map_err(|_| SyncError::InvalidResponse)?;
                let until = v.get("until").and_then(Value::as_i64).unwrap_or(since);
                let more = v.get("more").and_then(Value::as_bool).unwrap_or(false);
                let items = v
                    .get("items")
                    .and_then(Value::as_array)
                    .map(|arr| arr.iter().filter_map(parse_bookmark).collect())
                    .unwrap_or_default();
                Ok(BookmarkPage { until, more, items })
            }
            404 => Ok(BookmarkPage {
                until: since,
                more: false,
                items: Vec::new(),
            }),
            401 | 403 => Err(SyncError::Unauthorized),
            c => Err(SyncError::Server(c)),
        }
    }

    /// `PUT /api/v1/bookmarks/{document}` in batches of up to 50 items.
    pub fn push_bookmarks(&self, document: &str, items: &[BookmarkItem]) -> Result<i64, SyncError> {
        let mut until = 0i64;
        // text-check: not for people (URL path)
        let path = format!("/api/v1/bookmarks/{document}");
        for chunk in items.chunks(MAX_BOOKMARK_BATCH) {
            let payload = json!({
                "items": chunk.iter().map(bookmark_json).collect::<Vec<_>>()
            });
            let (code, body) = self.call("PUT", &path, Some(&payload.to_string()))?;
            match code {
                200..=202 => {
                    if let Ok(v) = serde_json::from_str::<Value>(&body)
                        && let Some(u) = v.get("until").and_then(Value::as_i64)
                    {
                        until = until.max(u);
                    }
                }
                401 | 403 => return Err(SyncError::Unauthorized),
                c => return Err(SyncError::Server(c)),
            }
        }
        Ok(until)
    }

    /// `GET /api/v1/clippings/{document}` using v2 cursor (falling back to v1 `since` if absent).
    pub fn pull_clippings(&self, document: &str, cursor: i64) -> Result<ClippingPage, SyncError> {
        // text-check: not for people (URL query)
        let path = format!("/api/v1/clippings/{document}?cursor={cursor}&limit=50");
        let (code, body) = self.call("GET", &path, None)?;
        match code {
            200 => {
                let v: Value =
                    serde_json::from_str(&body).map_err(|_| SyncError::InvalidResponse)?;
                let v2 = v.get("sync_version").and_then(Value::as_u64) == Some(2);
                let next_cursor = if v2 {
                    v.get("cursor").and_then(Value::as_i64).unwrap_or(cursor)
                } else {
                    v.get("until").and_then(Value::as_i64).unwrap_or(cursor)
                };
                let more = v.get("more").and_then(Value::as_bool).unwrap_or(false);
                let items = v
                    .get("items")
                    .and_then(Value::as_array)
                    .map(|arr| arr.iter().filter_map(parse_clipping).collect())
                    .unwrap_or_default();
                Ok(ClippingPage {
                    v2,
                    cursor: next_cursor,
                    more,
                    items,
                })
            }
            404 => Ok(ClippingPage {
                v2: false,
                cursor,
                more: false,
                items: Vec::new(),
            }),
            401 | 403 => Err(SyncError::Unauthorized),
            c => Err(SyncError::Server(c)),
        }
    }

    /// `PUT /api/v1/clippings/{document}` in batches of up to 50 items.
    pub fn push_clippings(&self, document: &str, items: &[ClippingItem]) -> Result<i64, SyncError> {
        let mut until = 0i64;
        // text-check: not for people (URL path)
        let path = format!("/api/v1/clippings/{document}");
        for chunk in items.chunks(MAX_CLIPPING_BATCH) {
            let payload = json!({
                "items": chunk.iter().map(clipping_json).collect::<Vec<_>>()
            });
            let (code, body) = self.call("PUT", &path, Some(&payload.to_string()))?;
            match code {
                200..=202 => {
                    if let Ok(v) = serde_json::from_str::<Value>(&body)
                        && let Some(u) = v.get("until").and_then(Value::as_i64)
                    {
                        until = until.max(u);
                    }
                }
                401 | 403 => return Err(SyncError::Unauthorized),
                c => return Err(SyncError::Server(c)),
            }
        }
        Ok(until)
    }

    /// `PUT /api/v1/stats/sessions` in batches of up to 20 items.
    pub fn push_sessions(
        &self,
        device_id: &str,
        device_time: i64,
        items: &[SessionUpload],
    ) -> Result<SessionAck, SyncError> {
        let mut ack = SessionAck::default();
        for chunk in items.chunks(MAX_SESSION_BATCH) {
            let payload = json!({
                "device_id": device_id,
                "device_time": device_time,
                "items": chunk.iter().map(|s| json!({
                    "session_id": s.session_id,
                    "document": s.document,
                    "started_at": s.started_at,
                    "ended_at": s.ended_at,
                    "seconds": s.seconds,
                    "utc_offset_minutes": s.utc_offset_minutes,
                })).collect::<Vec<_>>(),
            });
            let (code, body) =
                self.call("PUT", "/api/v1/stats/sessions", Some(&payload.to_string()))?;
            match code {
                200..=202 => {
                    if let Ok(v) = serde_json::from_str::<Value>(&body)
                        && let Some(ids) = v.get("accepted_session_ids").and_then(Value::as_array)
                    {
                        for id in ids {
                            if let Some(s) = id.as_str() {
                                ack.accepted_session_ids.push(s.to_owned());
                            }
                        }
                    }
                }
                404 | 405 => return Ok(ack),
                401 => return Err(SyncError::Unauthorized),
                c => return Err(SyncError::Server(c)),
            }
        }
        Ok(ack)
    }

    /// `GET /api/v1/stats/books/{document}`: the book's reading time on every device, which the
    /// server works out from each device's counters and measured sessions. `Ok(None)` when the
    /// server has no such route (KOReader Sync, older CrossPoint Sync).
    pub fn pull_book_time(&self, document: &str) -> Result<Option<BookTime>, SyncError> {
        if document.len() != 32 || !document.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Ok(None);
        }
        // text-check: not for people (URL path)
        let (code, body) = self.call("GET", &format!("/api/v1/stats/books/{document}"), None)?;
        match code {
            200 => {
                let v: Value =
                    serde_json::from_str(&body).map_err(|_| SyncError::InvalidResponse)?;
                let c = v.get("combined").ok_or(SyncError::InvalidResponse)?;
                let n = |k: &str| c.get(k).and_then(Value::as_f64).unwrap_or(0.0).max(0.0) as i64;
                let date = |k: &str| c.get(k).and_then(Value::as_i64).filter(|d| *d > 0);
                Ok(Some(BookTime {
                    seconds: n("seconds"),
                    sessions: n("sessions"),
                    started: date("start_date"),
                    finished: date("finished_date"),
                }))
            }
            404 | 405 => Ok(None),
            401 => Err(SyncError::Unauthorized),
            c => Err(SyncError::Server(c)),
        }
    }

    /// `GET /api/v1/stats/books?since=`: the books whose stats any device uploaded from `since`
    /// on, and the `until` to pass next time. `Ok(None)` when the server has no such route.
    pub fn stats_books_since(
        &self,
        since: i64,
    ) -> Result<Option<(BTreeSet<String>, i64)>, SyncError> {
        let mut books = BTreeSet::new();
        let mut until = since;
        let mut cursor: Option<String> = None;
        for _ in 0..50 {
            let path = match &cursor {
                // text-check: not for people (URL query)
                Some(c) => format!(
                    "/api/v1/stats/books?since={since}&limit=200&cursor={}",
                    percent_encode(c)
                ),
                // text-check: not for people (URL query)
                None => format!("/api/v1/stats/books?since={since}&limit=200"),
            };
            let (code, body) = self.call("GET", &path, None)?;
            match code {
                200 => {
                    let v: Value =
                        serde_json::from_str(&body).map_err(|_| SyncError::InvalidResponse)?;
                    if cursor.is_none() {
                        until = v.get("until").and_then(Value::as_i64).unwrap_or(since);
                    }
                    for item in v
                        .get("items")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                    {
                        if let Some(d) = item.get("document").and_then(Value::as_str) {
                            books.insert(d.to_ascii_lowercase());
                        }
                    }
                    cursor = v
                        .get("next")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned);
                    if cursor.is_none() {
                        break;
                    }
                }
                404 | 405 => return Ok(None),
                401 => return Err(SyncError::Unauthorized),
                c => return Err(SyncError::Server(c)),
            }
        }
        Ok(Some((books, until)))
    }

    /// `PUT /api/v1/stats/counters/global`: this device's own counters, under `counter_id`.
    /// `Ok(true)` only when the server says it knows counter IDs (`counter_ids: 1`): the old
    /// route without them is never used, as CrossPoint Sync asks.
    pub fn push_global(
        &self,
        device_id: &str,
        device: &str,
        counter_id: &str,
        c: &crate::counters::GlobalCounters,
    ) -> Result<bool, SyncError> {
        let daily: Vec<Value> = c
            .daily
            .iter()
            .map(|(date, s)| json!({ "date": date, "seconds": s, "counter_id": counter_id }))
            .collect();
        let body = json!({
            "device_id": device_id,
            "device": truncate_bytes(device, 128),
            "counter_id": counter_id,
            "v": 5,
            "sessions": c.sessions,
            "seconds": c.seconds,
            "pages": 0,
            "completed": c.completed,
            "tod": c.tod,
            "dow": c.dow,
            "anchor_day": c.anchor_day,
            "history_b64": crate::counters::base64(&c.history),
            "streak": c.streak,
            "daily": daily,
        })
        .to_string();
        let (code, answer) = self.call("PUT", "/api/v1/stats/counters/global", Some(&body))?;
        match code {
            200 | 201 => Ok(serde_json::from_str::<Value>(&answer)
                .ok()
                .and_then(|v| v.get("counter_ids").and_then(Value::as_i64))
                == Some(1)),
            403..=405 => Ok(false),
            401 => Err(SyncError::Unauthorized),
            c => Err(SyncError::Server(c)),
        }
    }

    /// `PUT /api/v1/documents`: a book's title, authors, language and file, for books the
    /// server knows only from time or a status sent without a place, in batches of 50.
    /// `Ok(false)` when the server has no such route.
    pub fn push_details(&self, items: &[(String, BookMetadata, u64)]) -> Result<bool, SyncError> {
        for chunk in items.chunks(50) {
            let list: Vec<Value> = chunk
                .iter()
                .map(|(doc, meta, size)| {
                    let mut m = metadata_json(meta);
                    m.insert("document".into(), json!(doc));
                    if *size > 0 {
                        m.insert("filesize".into(), json!(size));
                    }
                    Value::Object(m)
                })
                .collect();
            let body = json!({ "items": list }).to_string();
            if !self.put_ok("/api/v1/documents", &body)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// `PUT /api/v1/documents/{document}/status`: a status set on this device (`None` hands it
    /// back to the server, which works it out from the place). `Ok(false)` when the server has no
    /// such route.
    pub fn push_status(&self, document: &str, status: Option<&str>) -> Result<bool, SyncError> {
        let body = json!({ "status": status }).to_string();
        // text-check: not for people (URL path)
        let path = format!("/api/v1/documents/{document}/status");
        self.put_ok(&path, &body)
    }

    /// `PUT /api/v1/documents/{document}/dates`: start and finish dates as `YYYY-MM-DD`, each
    /// left alone on the server when `None`.
    pub fn push_dates(
        &self,
        document: &str,
        start: Option<&str>,
        finish: Option<&str>,
    ) -> Result<bool, SyncError> {
        let mut o = serde_json::Map::new();
        if let Some(d) = start {
            o.insert("start_date".into(), json!(d));
        }
        if let Some(d) = finish {
            o.insert("finished_date".into(), json!(d));
        }
        if o.is_empty() {
            return Ok(true);
        }
        // text-check: not for people (URL path)
        let path = format!("/api/v1/documents/{document}/dates");
        self.put_ok(&path, &Value::Object(o).to_string())
    }

    fn put_ok(&self, path: &str, body: &str) -> Result<bool, SyncError> {
        let (code, _) = self.call("PUT", path, Some(body))?;
        match code {
            200..=204 => Ok(true),
            // Not this server's: an older one, or a date it refuses (start after finish).
            400 | 404 | 405 | 422 => Ok(false),
            401 => Err(SyncError::Unauthorized),
            c => Err(SyncError::Server(c)),
        }
    }

    /// The cover the server found for a book, as picture bytes, or `None` when it has none.
    /// `GET /api/v1/documents/{document}/cover`, then the picture itself, fetched without the
    /// account's headers when it is on another site.
    pub fn cover(&self, document: &str) -> Result<Option<Vec<u8>>, SyncError> {
        let path = format!("/api/v1/documents/{document}/cover"); // text-check: not for people
        let (code, body) = self.call("GET", &path, None)?;
        let url = match code {
            200 => serde_json::from_str::<Value>(&body)
                .ok()
                .and_then(|v| v.get("url").and_then(Value::as_str).map(str::to_owned)),
            401 => return Err(SyncError::Unauthorized),
            _ => None,
        };
        let Some(url) = url.filter(|u| !u.is_empty()) else {
            return Ok(None);
        };
        // A cover from the person's own library is a path on this server.
        let full = if url.starts_with('/') {
            format!("{}{url}", self.server)
        } else {
            url
        };
        let (code, bytes) = get_bytes(&full)?;
        Ok((code == 200 && !bytes.is_empty()).then_some(bytes))
    }

    /// `GET /api/v1/stats/sessions/export?tz=`: the account's reading history, one JSON line a
    /// sitting (`doc`, `start`, `secs`), every device's. `Ok(None)` on servers without it.
    pub fn history(&self, tz_minutes: i32) -> Result<Option<Vec<HistoryLine>>, SyncError> {
        // text-check: not for people (URL query)
        let path = format!("/api/v1/stats/sessions/export?tz={tz_minutes}");
        let (code, body) = self.call("GET", &path, None)?;
        match code {
            200 => Ok(Some(
                body.lines()
                    .filter_map(|l| serde_json::from_str::<Value>(l).ok())
                    .filter_map(|v| {
                        Some(HistoryLine {
                            document: v.get("doc")?.as_str()?.to_ascii_lowercase(),
                            start: v.get("start")?.as_i64()?,
                            seconds: v.get("secs")?.as_i64()?,
                        })
                    })
                    .collect(),
            )),
            404 | 405 => Ok(None),
            401 => Err(SyncError::Unauthorized),
            c => Err(SyncError::Server(c)),
        }
    }

    /// `GET /api/v1/stats/overview?tz=&week_start=1`: the account's totals on every device.
    pub fn totals(&self, tz_minutes: i32) -> Result<Option<Totals>, SyncError> {
        // text-check: not for people (URL query)
        let path = format!("/api/v1/stats/overview?tz={tz_minutes}&week_start=1");
        let (code, body) = self.call("GET", &path, None)?;
        match code {
            200 => {
                let v: Value =
                    serde_json::from_str(&body).map_err(|_| SyncError::InvalidResponse)?;
                let n = |k: &str| v.get(k).and_then(Value::as_i64).unwrap_or(0).max(0);
                Ok(Some(Totals {
                    seconds: n("seconds"),
                    today_seconds: n("today_seconds"),
                    week_seconds: n("week_seconds"),
                    reading_days: n("reading_days"),
                    current_streak: n("current_streak"),
                    longest_streak: n("longest_streak"),
                    books_finished: n("books_finished"),
                    finished_this_year: n("finished_this_year"),
                }))
            }
            404 | 405 => Ok(None),
            401 => Err(SyncError::Unauthorized),
            c => Err(SyncError::Server(c)),
        }
    }

    /// `GET /api/v1/stats/sleep-image?mode=overlay`: the server's reading-journal bookplate, a
    /// PNG with a clear background, `width` by `height`, for the sleep picture. `Ok(None)` on
    /// servers without it.
    pub fn sleep_journal(
        &self,
        width: u32,
        height: u32,
        timezone: &str,
    ) -> Result<Option<Vec<u8>>, SyncError> {
        let tz = percent_encode(timezone);
        let path = format!(
            // text-check: not for people (URL query)
            "/api/v1/stats/sleep-image?mode=overlay&placement=top&width={}&height={}&timezone={tz}",
            width.clamp(240, 1600),
            height.clamp(240, 1600)
        );
        let (code, bytes) = request_url(
            &format!("{}{path}", self.server),
            &self.user,
            &self.key,
            "GET",
            None,
        )?;
        match code {
            // A PNG starts with these eight bytes.
            200 if bytes.starts_with(b"\x89PNG\r\n\x1a\n") => Ok(Some(bytes)),
            200 | 400 | 404 | 405 => Ok(None),
            401 => Err(SyncError::Unauthorized),
            c => Err(SyncError::Server(c)),
        }
    }

    /// `DELETE /api/v1/progress/{document}`: forget a book on CrossPoint Sync.
    pub fn forget_document(&self, document: &str) -> Result<(), SyncError> {
        // text-check: not for people (URL path)
        let (code, _) = self.call("DELETE", &format!("/api/v1/progress/{document}"), None)?;
        match code {
            200..=204 | 404 => Ok(()),
            401 | 403 => Err(SyncError::Unauthorized),
            c => Err(SyncError::Server(c)),
        }
    }
}

/// Build a `ProgressPush` using this device's name and ID.
pub fn make_progress_push(
    account: &Account,
    document: String,
    progress: String,
    percentage: f64,
    metadata: Option<BookMetadata>,
) -> ProgressPush {
    ProgressPush {
        document,
        progress,
        percentage: (percentage.clamp(0.0, 1.0) * 10_000.0).round() / 10_000.0,
        device: device_name(),
        device_id: account.device_id.clone(),
        metadata,
    }
}

fn progress_push_json(item: &ProgressPush, include_metadata: bool) -> Value {
    let mut obj = json!({
        "document": item.document,
        "progress": item.progress,
        "percentage": (item.percentage.clamp(0.0, 1.0) * 10_000.0).round() / 10_000.0,
        "device": item.device,
        "device_id": item.device_id,
    });
    if include_metadata
        && let Some(meta) = &item.metadata
        && let Some(map) = obj.as_object_mut()
    {
        let m = metadata_json(meta);
        if !m.is_empty() {
            map.insert("metadata".into(), Value::Object(m));
        }
    }
    obj
}

fn metadata_json(meta: &BookMetadata) -> serde_json::Map<String, Value> {
    let mut m = serde_json::Map::new();
    if let Some(f) = &meta.filename {
        m.insert("filename".into(), json!(truncate_bytes(f, 512)));
    }
    if let Some(t) = &meta.title {
        m.insert("title".into(), json!(truncate_bytes(t, 512)));
    }
    if let Some(a) = &meta.authors {
        m.insert("authors".into(), json!(truncate_bytes(a, 512)));
    }
    if let Some(l) = &meta.language {
        m.insert("language".into(), json!(truncate_bytes(l, 64)));
    }
    m
}

fn parse_progress(v: &Value, fallback_doc: Option<&str>) -> Option<RemoteProgress> {
    let document = v
        .get("document")
        .and_then(Value::as_str)
        .or(fallback_doc)?
        .to_owned();
    let progress = v.get("progress").and_then(Value::as_str)?.to_owned();
    if progress.is_empty() {
        return None;
    }
    let percentage = v
        .get("percentage")
        .and_then(|p| {
            p.as_f64()
                .or_else(|| p.as_str().and_then(|s| s.parse().ok()))
        })?
        .clamp(0.0, 1.0);
    let aliases = v
        .get("aliases")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    Some(RemoteProgress {
        document,
        progress,
        percentage,
        device: v
            .get("device")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        device_id: v
            .get("device_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        timestamp: v.get("timestamp").and_then(Value::as_i64).unwrap_or(0),
        aliases,
        status: v.get("status").and_then(Value::as_str).map(str::to_owned),
        status_at: v.get("status_at").and_then(Value::as_i64),
        pause_reason: v
            .get("pause_reason")
            .and_then(Value::as_str)
            .map(str::to_owned),
    })
}

fn parse_bookmark(v: &Value) -> Option<BookmarkItem> {
    let id = v.get("id").and_then(Value::as_str)?.to_owned();
    let deleted = v.get("deleted").and_then(Value::as_i64).unwrap_or(0) != 0;
    Some(BookmarkItem {
        id,
        xpath: v
            .get("xpath")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        percentage: v
            .get("percentage")
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
            .clamp(0.0, 1.0),
        summary: v
            .get("summary")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        name: v
            .get("name")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        si: v
            .get("si")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok()),
        pc: v
            .get("pc")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok()),
        pp: v
            .get("pp")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok()),
        deleted,
        updated_at: v.get("updated_at").and_then(Value::as_i64).unwrap_or(0),
    })
}

fn bookmark_json(b: &BookmarkItem) -> Value {
    if b.deleted {
        return json!({ "id": b.id, "deleted": 1 });
    }
    let mut obj = json!({
        "id": b.id,
        "xpath": b.xpath,
        "percentage": b.percentage.clamp(0.0, 1.0),
        "summary": truncate_bytes(&b.summary, 256),
    });
    if let Some(map) = obj.as_object_mut() {
        if let Some(n) = &b.name {
            map.insert("name".into(), json!(truncate_bytes(n, 128)));
        }
        if let Some(si) = b.si {
            map.insert("si".into(), json!(si));
        }
        if let Some(pc) = b.pc {
            map.insert("pc".into(), json!(pc));
        }
        if let Some(pp) = b.pp {
            map.insert("pp".into(), json!(pp));
        }
    }
    obj
}

fn parse_clipping(v: &Value) -> Option<ClippingItem> {
    let id = v.get("id").and_then(Value::as_str)?.to_owned();
    let deleted = v.get("deleted").and_then(Value::as_i64).unwrap_or(0) != 0;
    let u = |k: &str| {
        v.get(k)
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(0)
    };
    Some(ClippingItem {
        id,
        spine: u("spine"),
        start_page: u("start_page"),
        end_page: u("end_page"),
        pages: u("pages"),
        start_word: u("start_word"),
        end_word: u("end_word"),
        words: u("words"),
        para: v
            .get("para")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok()),
        chapter: v
            .get("chapter")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        text: v
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        note: v
            .get("note")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        color: v
            .get("color")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        source_order: v
            .get("source_order")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok()),
        created_at: v.get("created_at").and_then(Value::as_i64).unwrap_or(0),
        deleted,
        updated_at: v.get("updated_at").and_then(Value::as_i64).unwrap_or(0),
    })
}

fn clipping_json(c: &ClippingItem) -> Value {
    if c.deleted {
        return json!({ "id": c.id, "deleted": 1 });
    }
    let mut obj = json!({
        "id": c.id,
        "spine": c.spine,
        "start_page": c.start_page,
        "end_page": c.end_page,
        "pages": c.pages,
        "start_word": c.start_word,
        "end_word": c.end_word,
        "words": c.words,
        "chapter": truncate_chars(&c.chapter, 64),
        "text": truncate_bytes(&c.text, 4096),
        "created_at": c.created_at,
    });
    if let Some(map) = obj.as_object_mut() {
        if let Some(p) = c.para {
            map.insert("para".into(), json!(p));
        }
        if let Some(n) = &c.note {
            map.insert("note".into(), json!(truncate_bytes(n, 4096)));
        }
        if let Some(col) = &c.color {
            map.insert("color".into(), json!(col));
        }
        if let Some(ord) = c.source_order {
            map.insert("source_order".into(), json!(ord));
        }
    }
    obj
}

fn truncate_bytes(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn truncate_chars(s: &str, max: usize) -> &str {
    match s.char_indices().nth(max) {
        Some((idx, _)) => &s[..idx],
        None => s,
    }
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            // text-check: not for people (URL encoding)
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn parses_progress_bookmarks_and_clippings() {
        let p = parse_progress(
            &json!({
                "document": "abc",
                "progress": "/body/DocFragment[2]/body/p[1]/text().0",
                "percentage": 0.42,
                "device": "boox",
                "device_id": "d1",
                "timestamp": 100
            }),
            None,
        )
        .unwrap();
        assert_eq!(p.percentage, 0.42);
        assert_eq!(p.device, "boox");
        assert!(parse_progress(&json!({}), Some("abc")).is_none());

        let bm = parse_bookmark(&json!({
            "id": "0123456789abcdef",
            "xpath": "/a",
            "percentage": 0.3,
            "summary": "Hello",
            "name": "",
            "deleted": 0,
            "updated_at": 50
        }))
        .unwrap();
        assert_eq!(bm.name, None);
        assert!(!bm.deleted);

        let cl = parse_clipping(&json!({
            "id": "fedcba9876543210",
            "spine": 2,
            "chapter": "Ch 2",
            "text": "quote",
            "note": "thought",
            "color": "yellow",
            "created_at": 1700000000,
            "deleted": 0,
            "updated_at": 1700000001
        }))
        .unwrap();
        assert_eq!(cl.text, "quote");
        assert_eq!(cl.note.as_deref(), Some("thought"));
    }

    #[test]
    fn truncates_on_utf8_boundaries() {
        let s = "שלום עולם";
        let t = truncate_bytes(s, 5);
        assert!(std::str::from_utf8(t.as_bytes()).is_ok());
        assert!(t.len() <= 5);
    }
}
