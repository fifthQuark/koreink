// SPDX-License-Identifier: MIT OR Apache-2.0
//! Bidirectional sync engine bridging Kore Ink's library, `koreink-reader` notes folders,
//! KOReader beside-book `.sdr` folders, and any KOSync / CrossPoint Sync server.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use koreink_library::{Library, ReadingLog, Status};

use crate::account::{Account, device_name, reader_notes_root, state_path};
use crate::client::{
    BookMetadata, BookmarkItem, Client, ClippingItem, ProgressPush, RemoteProgress, SessionUpload,
    make_progress_push,
};
use crate::counters::{global_counters, local_date};
use crate::http::SyncError;
use crate::lua_table::Table;
use crate::sdr::{
    self, beside_book_file, load_table, merge_annotations, now_unix, read_annotations,
    read_progress, reader_notes_file, save_table, write_annotations, write_progress,
};
use crate::state::SyncState;

/// Options controlling one sync pass.
#[derive(Debug, Clone, Default)]
pub struct SyncOptions {
    /// Local timezone UTC offset in minutes (e.g. `+120` for UTC+2).
    pub utc_offset_minutes: i32,
    /// Optional override for `koreink-reader`'s notes root (primarily for tests).
    pub notes_root: Option<PathBuf>,
    /// Optional override for `sync-state.json` (primarily for tests).
    pub state_file: Option<PathBuf>,
    /// Fetch the server's reading-journal picture for the sleep screen, this size, into this
    /// file (Settings > Sleep, D91).
    pub sleep_journal: Option<SleepJournal>,
}

/// What the sleep screen's reading journal needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SleepJournal {
    /// Screen width in pixels.
    pub width: u32,
    /// Screen height in pixels.
    pub height: u32,
    /// The device's time zone, such as `Asia/Jerusalem`.
    pub timezone: String,
    /// Where to keep the picture.
    pub path: PathBuf,
}

/// How often the account's history and totals are fetched again.
const HISTORY_EVERY: i64 = 6 * 60 * 60;

/// Summary of what a sync pass did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncReport {
    /// Number of library books examined.
    pub books_checked: usize,
    /// Number of books whose reading place was pulled from the server into `.sdr`.
    pub progress_pulled: usize,
    /// Number of books whose reading place was pushed to the server.
    pub progress_pushed: usize,
    /// Number of bookmarks pulled (added, updated, or deleted).
    pub bookmarks_pulled: usize,
    /// Number of bookmarks pushed (upserted or tombstoned).
    pub bookmarks_pushed: usize,
    /// Number of highlights/clippings pulled (added, updated, or deleted).
    pub clippings_pulled: usize,
    /// Number of highlights/clippings pushed (upserted or tombstoned).
    pub clippings_pushed: usize,
    /// Number of reading sessions uploaded.
    pub sessions_pushed: usize,
    /// Number of books whose time on every device came back changed.
    pub times_pulled: usize,
    /// Number of book statuses taken from the server.
    pub statuses_pulled: usize,
    /// Number of book statuses sent to the server.
    pub statuses_pushed: usize,
    /// Number of covers the server found for books with none.
    pub covers_pulled: usize,
    /// Number of books skipped because an existing `.sdr` could not be safely parsed.
    pub skipped_books: usize,
}

impl SyncReport {
    /// Total number of items changed in either direction.
    pub fn total_changes(&self) -> usize {
        self.progress_pulled
            + self.progress_pushed
            + self.bookmarks_pulled
            + self.bookmarks_pushed
            + self.clippings_pulled
            + self.clippings_pushed
            + self.sessions_pushed
            + self.times_pulled
            + self.statuses_pulled
            + self.statuses_pushed
            + self.covers_pulled
    }
}

/// Run a full bidirectional sync against the configured account.
///
/// Updates `account.last_sync` (and `account.extended` if newly detected) when successful.
pub fn sync_all(
    account: &mut Account,
    library: &mut Library,
    mut reading_log: Option<&mut ReadingLog>,
    options: &SyncOptions,
) -> Result<SyncReport, SyncError> {
    if !account.signed_in() {
        return Err(SyncError::Unauthorized);
    }
    let client = Client::new(account);
    client.check_auth()?;
    let extended = client.speaks_extended();
    account.extended = extended;
    let client = Client::new(account);

    let notes_root = options.notes_root.clone().or_else(reader_notes_root);
    let state_file = options.state_file.clone().or_else(state_path);
    let mut state = state_file
        .as_deref()
        .map(SyncState::load)
        .unwrap_or_default();

    let books = library.all().map_err(|e| SyncError::Local(e.to_string()))?;
    let mut report = SyncReport {
        books_checked: books.len(),
        ..SyncReport::default()
    };

    // 1. Pre-fetch remote progress map on extended servers for speed.
    let mut remote_map: BTreeMap<String, RemoteProgress> = BTreeMap::new();
    let mut have_full_remote_map = false;
    if extended {
        if state.progress_cursor == 0 {
            if let Ok(list) = client.list_progress() {
                for p in list {
                    insert_remote_aliases(&mut remote_map, p);
                }
                have_full_remote_map = true;
            }
            if let Ok(Some(ch)) = client.pull_progress_changes(0, &account.device_id) {
                state.progress_cursor = ch.cursor;
            }
        } else {
            let mut since = state.progress_cursor;
            let mut ok = true;
            for _ in 0..50 {
                match client.pull_progress_changes(since, &account.device_id) {
                    Ok(Some(ch)) => {
                        for p in ch.changes {
                            insert_remote_aliases(&mut remote_map, p);
                        }
                        since = ch.cursor;
                        if !ch.more {
                            break;
                        }
                    }
                    Ok(None) => {
                        ok = false;
                        break;
                    }
                    Err(e) => return Err(e),
                }
            }
            if ok {
                state.progress_cursor = since;
            }
        }
    }

    let mut pending_pushes: Vec<ProgressPush> = Vec::new();
    let mut push_local_mtimes: BTreeMap<String, i64> = BTreeMap::new();

    // 2. Sync each book bidirectionally (progress + bookmarks + clippings).
    for book in &books {
        let doc = book.fingerprint.clone();
        if doc.is_empty() {
            continue;
        }
        let beside_path = beside_book_file(&book.path);
        let reader_path = notes_root
            .as_deref()
            .map(|r| reader_notes_file(&book.path, r));

        let beside_loaded = match load_table(&beside_path) {
            Ok(v) => v,
            Err(_) => {
                report.skipped_books += 1;
                continue;
            }
        };
        let reader_loaded = match &reader_path {
            Some(p) => match load_table(p) {
                Ok(v) => v,
                Err(_) => {
                    report.skipped_books += 1;
                    continue;
                }
            },
            None => None,
        };

        let mut merged_table = pick_base_table(&beside_loaded, &reader_loaded);
        let mut dirty = false;
        let local_mtime = max_mtime(&beside_loaded, &reader_loaded);

        // Merge annotations across both sidecars when both exist.
        if let (Some((bt, _)), Some((rt, _))) = (&beside_loaded, &reader_loaded) {
            let mut combined = read_annotations(&merged_table);
            let mut changed = merge_annotations(
                &mut combined,
                &read_annotations(bt),
                options.utc_offset_minutes,
            );
            changed |= merge_annotations(
                &mut combined,
                &read_annotations(rt),
                options.utc_offset_minutes,
            );
            if changed {
                write_annotations(&mut merged_table, &combined);
                dirty = true;
            }
        }

        let bstate = state.books.entry(doc.clone()).or_default();

        // Pick newest local progress across both sidecars.
        let local_prog = newest_local_progress(&beside_loaded, &reader_loaded);
        let remote_prog = if let Some(p) = remote_map.get(&doc) {
            Some(p.clone())
        } else if extended && have_full_remote_map {
            None
        } else {
            client.pull_progress(&doc)?
        };

        match (local_prog, remote_prog) {
            (Some(local), Some(remote)) => {
                if local.xpointer == remote.progress {
                    bstate.last_pushed_progress = Some(local.xpointer);
                    bstate.last_local_mtime = local_mtime;
                    bstate.last_remote_ts = remote.timestamp;
                } else if remote.device_id != account.device_id
                    && (remote.timestamp > local.mtime
                        || (remote.timestamp > bstate.last_remote_ts
                            && local.mtime <= bstate.last_local_mtime))
                {
                    write_progress(&mut merged_table, &remote.progress, remote.percentage, &doc);
                    bstate.last_pushed_progress = Some(remote.progress);
                    bstate.last_remote_ts = remote.timestamp;
                    dirty = true;
                    report.progress_pulled += 1;
                } else if local.mtime > remote.timestamp
                    || bstate.last_pushed_progress.as_deref() != Some(local.xpointer.as_str())
                {
                    pending_pushes.push(make_progress_push(
                        account,
                        doc.clone(),
                        local.xpointer.clone(),
                        local.percentage,
                        book_metadata(book),
                    ));
                    push_local_mtimes.insert(doc.clone(), local.mtime);
                }
            }
            (None, Some(remote)) => {
                write_progress(&mut merged_table, &remote.progress, remote.percentage, &doc);
                bstate.last_pushed_progress = Some(remote.progress);
                bstate.last_remote_ts = remote.timestamp;
                dirty = true;
                report.progress_pulled += 1;
            }
            (Some(local), None) => {
                pending_pushes.push(make_progress_push(
                    account,
                    doc.clone(),
                    local.xpointer.clone(),
                    local.percentage,
                    book_metadata(book),
                ));
                push_local_mtimes.insert(doc.clone(), local.mtime);
            }
            (None, None) => {}
        }

        // 3. Bookmarks & highlights/clippings sync (extended servers only).
        if extended && account.sync_highlights {
            let doc_pages = merged_table.number("doc_pages").and_then(|n| {
                if n > 0.0 {
                    Some(n.round() as u32)
                } else {
                    None
                }
            });
            let mut annotations = read_annotations(&merged_table);
            let mut ann_changed = false;

            // Pull remote bookmarks.
            let mut deleted_bm_remotely = BTreeSet::new();
            let mut bm_since = bstate.bookmarks_until;
            for _ in 0..20 {
                let page = client.pull_bookmarks(&doc, bm_since)?;
                for bm in &page.items {
                    if bm.deleted {
                        deleted_bm_remotely.insert(bm.id.clone());
                        bstate.known_bookmarks.remove(&bm.id);
                    } else {
                        bstate.known_bookmarks.insert(bm.id.clone());
                    }
                    if sdr::apply_remote_bookmark(&mut annotations, bm, options.utc_offset_minutes)
                    {
                        ann_changed = true;
                        report.bookmarks_pulled += 1;
                    }
                }
                bm_since = page.until;
                if !page.more {
                    break;
                }
            }
            bstate.bookmarks_until = bm_since;

            // Build local bookmarks upload (new items + tombstones for local deletions).
            let mut local_bm_ids = BTreeSet::new();
            let mut bm_uploads: Vec<BookmarkItem> = Vec::new();
            for entry in &annotations {
                if let Some(bm) = sdr::annotation_to_bookmark(entry, doc_pages) {
                    local_bm_ids.insert(bm.id.clone());
                    if !bstate.known_bookmarks.contains(&bm.id) {
                        bm_uploads.push(bm);
                    }
                }
            }
            for old_id in &bstate.known_bookmarks {
                if !local_bm_ids.contains(old_id) && !deleted_bm_remotely.contains(old_id) {
                    bm_uploads.push(BookmarkItem {
                        id: old_id.clone(),
                        xpath: String::new(),
                        percentage: 0.0,
                        summary: String::new(),
                        name: None,
                        si: None,
                        pc: None,
                        pp: None,
                        deleted: true,
                        updated_at: 0,
                    });
                }
            }
            if !bm_uploads.is_empty() {
                let until = client.push_bookmarks(&doc, &bm_uploads)?;
                if until > 0 {
                    bstate.bookmarks_until = bstate.bookmarks_until.max(until);
                }
                report.bookmarks_pushed += bm_uploads.len();
            }
            bstate.known_bookmarks = local_bm_ids;

            // Pull remote clippings.
            let mut deleted_cl_remotely = BTreeSet::new();
            let mut cl_cursor = bstate.clippings_cursor;
            for _ in 0..20 {
                let page = client.pull_clippings(&doc, cl_cursor)?;
                for cl in &page.items {
                    if cl.deleted {
                        deleted_cl_remotely.insert(cl.id.clone());
                        bstate.known_clippings.remove(&cl.id);
                    } else {
                        bstate.known_clippings.insert(cl.id.clone());
                    }
                    if sdr::apply_remote_clipping(&mut annotations, cl, options.utc_offset_minutes)
                    {
                        ann_changed = true;
                        report.clippings_pulled += 1;
                    }
                }
                cl_cursor = page.cursor;
                if !page.more {
                    break;
                }
            }
            bstate.clippings_cursor = cl_cursor;

            // Build local clippings upload (new items + tombstones for local deletions).
            let mut local_cl_ids = BTreeSet::new();
            let mut cl_uploads: Vec<ClippingItem> = Vec::new();
            for (idx, entry) in annotations.iter().enumerate() {
                if let Some(cl) = sdr::annotation_to_clipping(
                    entry,
                    idx as u32,
                    doc_pages,
                    options.utc_offset_minutes,
                ) {
                    local_cl_ids.insert(cl.id.clone());
                    if !bstate.known_clippings.contains(&cl.id) {
                        cl_uploads.push(cl);
                    }
                }
            }
            for old_id in &bstate.known_clippings {
                if !local_cl_ids.contains(old_id) && !deleted_cl_remotely.contains(old_id) {
                    cl_uploads.push(ClippingItem {
                        id: old_id.clone(),
                        spine: 0,
                        start_page: 0,
                        end_page: 0,
                        pages: 0,
                        start_word: 0,
                        end_word: 0,
                        words: 0,
                        para: None,
                        chapter: String::new(),
                        text: String::new(),
                        note: None,
                        color: None,
                        source_order: None,
                        created_at: 0,
                        deleted: true,
                        updated_at: 0,
                    });
                }
            }
            if !cl_uploads.is_empty() {
                let _ = client.push_clippings(&doc, &cl_uploads)?;
                report.clippings_pushed += cl_uploads.len();
            }
            bstate.known_clippings = local_cl_ids;

            if ann_changed {
                write_annotations(&mut merged_table, &annotations);
                dirty = true;
            }
        }

        // Write updated sidecar(s) safely only when something changed.
        if dirty {
            let mut written_mtime = local_mtime;
            if let Some(rp) = &reader_path
                && save_table(rp, &merged_table).is_ok()
            {
                written_mtime = written_mtime.max(now_unix());
            }
            if (account.share_sdr || beside_loaded.is_some())
                && is_parent_writable(&beside_path)
                && save_table(&beside_path, &merged_table).is_ok()
            {
                written_mtime = written_mtime.max(now_unix());
            }
            bstate.last_local_mtime = written_mtime;
        }
    }

    // 4. Push queued reading progress updates in batches.
    if !pending_pushes.is_empty() {
        let acked = client.push_progress_batch(&pending_pushes)?;
        let ack_map: BTreeMap<String, i64> = acked.into_iter().collect();
        for item in &pending_pushes {
            let ts = ack_map
                .get(&item.document)
                .copied()
                .unwrap_or_else(now_unix);
            let bstate = state.books.entry(item.document.clone()).or_default();
            bstate.last_pushed_progress = Some(item.progress.clone());
            bstate.last_remote_ts = ts;
            if let Some(m) = push_local_mtimes.get(&item.document) {
                bstate.last_local_mtime = *m;
            }
            report.progress_pushed += 1;
        }
    }

    let mut sent_time: BTreeSet<String> = BTreeSet::new();
    // Another device sent reading time since the last pass.
    let mut others_read = false;
    // 5. Upload measured reading sessions (extended servers only; never merge remote into local).
    if extended
        && account.sync_stats
        && let Some(log) = reading_log.as_deref()
        && let Ok(sittings) = log.sittings(0)
    {
        let mut uploads: Vec<SessionUpload> = Vec::new();
        for s in sittings {
            // CrossPoint Sync requires >= 10 active seconds and a 32-hex document ID.
            if s.seconds < 10
                || s.book.len() != 32
                || !s.book.bytes().all(|b| b.is_ascii_hexdigit())
            {
                continue;
            }
            // text-check: not for people (session identifier)
            let id = format!("ki-{}-{}-{}", &s.book[..8], s.start, s.seconds);
            if id.len() > 64 || state.synced_sessions.contains(&id) {
                continue;
            }
            uploads.push(SessionUpload {
                session_id: id,
                document: s.book.to_ascii_lowercase(),
                started_at: s.start,
                ended_at: s.start.saturating_add(s.seconds),
                seconds: s.seconds,
                utc_offset_minutes: options.utc_offset_minutes,
            });
        }
        if !uploads.is_empty() {
            let ack = client.push_sessions(&account.device_id, now_unix(), &uploads)?;
            report.sessions_pushed = ack.accepted_session_ids.len();
            for id in ack.accepted_session_ids {
                if let Some(u) = uploads.iter().find(|u| u.session_id == id) {
                    sent_time.insert(u.document.clone());
                }
                state.synced_sessions.insert(id);
            }
        }
    }

    // 5b. This device's own counters as one snapshot (`PUT /api/v1/stats/counters/global`), so the
    // server's summary has its reading days and streak; sent again when they change (D91).
    if extended
        && account.sync_stats
        && let Some(log) = reading_log.as_deref()
        && let Ok(sittings) = log.sittings(0)
        && !sittings.is_empty()
        && let Ok(counter_id) = log.counter_id()
    {
        let done = log.finished_books().unwrap_or(0);
        let c = global_counters(&sittings, options.utc_offset_minutes, now_unix(), done);
        // text-check: not for people (change key)
        let key = format!(
            "{counter_id}:{}:{}:{}:{}",
            c.sessions, c.seconds, c.completed, c.anchor_day
        );
        if state.global_sent != key
            && client.push_global(&account.device_id, &device_name(), &counter_id, &c)?
        {
            state.global_sent = key;
        }
    }

    // 6. Bring back each book's time on every device (extended servers only, D91). It is kept
    // apart from this device's own sittings, which alone are ever sent.
    if extended
        && account.sync_stats
        && let Some(log) = reading_log.as_deref()
    {
        let mine: BTreeSet<String> = books
            .iter()
            .map(|b| b.fingerprint.to_ascii_lowercase())
            .collect();
        // Books whose place moved since the last pass (another device read them), books this
        // pass sent time for, and books another device sent stats for.
        let mut want: BTreeSet<String> = sent_time.clone();
        for doc in remote_map.keys() {
            let doc = doc.to_ascii_lowercase();
            if mine.contains(&doc) && (!have_full_remote_map || !state.times_fetched.contains(&doc))
            {
                want.insert(doc);
            }
        }
        let mut until = None;
        match client.stats_books_since(state.stats_until) {
            Ok(Some((docs, u))) => {
                // Time another device sent, for any book: its sittings come down below in this
                // pass, not hours later (the owner: "Reading stats dont sync both ways").
                others_read |= docs
                    .iter()
                    .any(|d| !sent_time.iter().any(|s| s.eq_ignore_ascii_case(d)));
                want.extend(docs.into_iter().filter(|d| mine.contains(d)));
                until = Some(u);
            }
            Ok(None) | Err(SyncError::Server(_) | SyncError::InvalidResponse) => {}
            Err(e) => return Err(e),
        }
        for doc in want {
            let before = log.synced(&doc).ok().flatten().map(|t| t.seconds);
            match client.pull_book_time(&doc) {
                Ok(Some(t)) => {
                    if log
                        .set_synced(&doc, t.seconds, t.sessions, t.started, t.finished)
                        .is_ok()
                    {
                        state.times_fetched.insert(doc);
                        if before != Some(t.seconds) {
                            report.times_pulled += 1;
                        }
                    }
                }
                // No such route: an older server, nothing more to ask.
                Ok(None) => break,
                // One book the server could not answer for waits for the next pass.
                Err(SyncError::Server(_) | SyncError::InvalidResponse) => {}
                Err(e) => return Err(e),
            }
        }
        if let Some(u) = until {
            state.stats_until = u;
        }
    }

    // 7. Book status and start and finish dates (extended servers only, D91). A status set by
    // hand on another device, newer than this device's last change, comes here; one set here
    // goes there. A status the server only worked out from the place, or a pause it made by
    // itself, is left alone: Kore Ink never guesses a status (docs/10).
    if extended && let Some(log) = reading_log.as_deref_mut() {
        let statuses: BTreeMap<String, RemoteProgress> = if have_full_remote_map {
            remote_map.clone()
        } else {
            let mut m = BTreeMap::new();
            for p in client.list_progress()? {
                insert_remote_aliases(&mut m, p);
            }
            m
        };
        for book in &books {
            let doc = book.fingerprint.to_ascii_lowercase();
            let local = log.last_status(&book.fingerprint).ok().flatten();
            let synced = state.status_synced.get(&doc).copied().unwrap_or(0);
            let remote = statuses.get(&doc).and_then(|r| {
                let at = r.status_at?;
                let st = status_from_remote(r.status.as_deref()?)?;
                (r.pause_reason.as_deref() != Some("auto")).then_some((st, at))
            });
            if let Some((st, at)) = remote
                && at > synced
                && local.as_ref().is_none_or(|(_, t)| at > *t)
            {
                if book.status != st {
                    library
                        .set_status(&book.fingerprint, st)
                        .map_err(|e| SyncError::Local(e.to_string()))?;
                    let _ = log.status(&book.fingerprint, st, at);
                    report.statuses_pulled += 1;
                }
                state.status_synced.insert(doc, at);
                continue;
            }
            let Some((key, at)) = local else { continue };
            if at <= synced {
                continue;
            }
            let st = Status::from_key(&key);
            if client.push_status(&doc, status_to_remote(st))? {
                report.statuses_pushed += 1;
                sent_time.insert(doc.clone());
                let date = |t: i64| local_date(t, options.utc_offset_minutes);
                let start = log
                    .status_times(&book.fingerprint, Status::Reading.key())
                    .ok()
                    .flatten()
                    .map(|(first, _)| date(first));
                let finish = (st == Status::Finished)
                    .then(|| log.status_times(&book.fingerprint, Status::Finished.key()))
                    .and_then(Result::ok)
                    .flatten()
                    .map(|(_, last)| date(last));
                client.push_dates(&doc, start.as_deref(), finish.as_deref())?;
            }
            state.status_synced.insert(doc, at);
        }
    }

    // 7b. A book the server knows only from time or a status sent from here, and never from a
    // place, gets its title, authors and file, so the server's pages can name it (D91).
    if extended {
        let details: Vec<(String, BookMetadata, u64)> = books
            .iter()
            .filter_map(|b| {
                let doc = b.fingerprint.to_ascii_lowercase();
                if !sent_time.contains(&doc) || state.details_sent.contains(&doc) {
                    return None;
                }
                Some((doc, book_metadata(b)?, b.size))
            })
            .collect();
        if !details.is_empty() && client.push_details(&details)? {
            for (doc, _, _) in details {
                state.details_sent.insert(doc);
            }
        }
    }

    // 8. Covers for books with none, as the server found them (extended servers only, D91).
    // Each book is asked once; the server already looked the book up by its title and author.
    if extended {
        for book in &books {
            let doc = book.fingerprint.to_ascii_lowercase();
            if book.cover.is_some()
                || state.covers_asked.contains(&doc)
                || !remote_map.contains_key(&doc) && !state.times_fetched.contains(&doc)
            {
                continue;
            }
            match client.cover(&doc) {
                Ok(Some(bytes)) => {
                    if library
                        .set_found_cover(&book.fingerprint, &bytes)
                        .unwrap_or(false)
                    {
                        report.covers_pulled += 1;
                    }
                }
                Ok(None) | Err(SyncError::Server(_) | SyncError::InvalidResponse) => {}
                // Another site's picture that could not be reached waits for the next pass.
                Err(SyncError::Offline | SyncError::Certificate | SyncError::BadAddress) => {
                    continue;
                }
                Err(e) => return Err(e),
            }
            state.covers_asked.insert(doc);
        }
    }

    // 9. The account's reading history and totals from every device, and the sleep screen's
    // reading journal (extended servers with reading stats on, D91). Kept for Reading stats,
    // apart from this device's own sittings.
    if extended && account.sync_stats {
        let tz = -options.utc_offset_minutes;
        if let Some(log) = reading_log
            && (others_read || now_unix() - state.history_at >= HISTORY_EVERY)
        {
            if let Some(lines) = client.history(tz)? {
                let lines: Vec<koreink_library::Sitting> = lines
                    .into_iter()
                    .map(|l| koreink_library::Sitting {
                        book: l.document,
                        start: l.start,
                        seconds: l.seconds,
                    })
                    .collect();
                log.set_history(&lines)
                    .map_err(|e| SyncError::Local(e.to_string()))?;
            }
            if let Some(t) = client.totals(tz)? {
                log.set_totals(&[
                    ("seconds", t.seconds),
                    ("today_seconds", t.today_seconds),
                    ("week_seconds", t.week_seconds),
                    ("reading_days", t.reading_days),
                    ("current_streak", t.current_streak),
                    ("longest_streak", t.longest_streak),
                    ("books_finished", t.books_finished),
                    ("finished_this_year", t.finished_this_year),
                ])
                .map_err(|e| SyncError::Local(e.to_string()))?;
            }
            state.history_at = now_unix();
        }
        if let Some(j) = &options.sleep_journal
            && let Some(png) = client.sleep_journal(j.width, j.height, &j.timezone)?
        {
            if let Some(dir) = j.path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let tmp = j.path.with_extension("png.new");
            if std::fs::write(&tmp, png).is_ok() {
                let _ = std::fs::rename(&tmp, &j.path);
            }
        }
    }

    account.last_sync = Some(now_unix());
    if let Some(sf) = &state_file {
        let _ = state.save(sf);
    }
    Ok(report)
}

/// Kore Ink's status for CrossPoint Sync's word, which has no Not started.
fn status_from_remote(s: &str) -> Option<Status> {
    match s {
        "reading" => Some(Status::Reading),
        "paused" => Some(Status::Paused),
        "finished" => Some(Status::Finished),
        "dnf" => Some(Status::DidNotFinish),
        _ => None,
    }
}

/// CrossPoint Sync's word for a status; Not started hands the status back to the server.
fn status_to_remote(s: Status) -> Option<&'static str> {
    match s {
        Status::NotStarted => None,
        Status::Reading => Some("reading"),
        Status::Paused => Some("paused"),
        Status::Finished => Some("finished"),
        Status::DidNotFinish => Some("dnf"),
    }
}

fn insert_remote_aliases(map: &mut BTreeMap<String, RemoteProgress>, p: RemoteProgress) {
    for alias in &p.aliases {
        map.insert(alias.clone(), p.clone());
    }
    map.insert(p.document.clone(), p);
}

fn pick_base_table(beside: &Option<(Table, i64)>, reader: &Option<(Table, i64)>) -> Table {
    match (beside, reader) {
        (Some((bt, bm)), Some((rt, rm))) => {
            if bm >= rm {
                bt.clone()
            } else {
                rt.clone()
            }
        }
        (Some((bt, _)), None) => bt.clone(),
        (None, Some((rt, _))) => rt.clone(),
        (None, None) => Table::new(),
    }
}

fn max_mtime(beside: &Option<(Table, i64)>, reader: &Option<(Table, i64)>) -> i64 {
    let bm = beside.as_ref().map(|(_, m)| *m).unwrap_or(0);
    let rm = reader.as_ref().map(|(_, m)| *m).unwrap_or(0);
    bm.max(rm)
}

fn newest_local_progress(
    beside: &Option<(Table, i64)>,
    reader: &Option<(Table, i64)>,
) -> Option<sdr::LocalProgress> {
    let bp = beside.as_ref().and_then(|(t, m)| read_progress(t, *m));
    let rp = reader.as_ref().and_then(|(t, m)| read_progress(t, *m));
    match (bp, rp) {
        (Some(b), Some(r)) => Some(if b.mtime >= r.mtime { b } else { r }),
        (Some(b), None) => Some(b),
        (None, Some(r)) => Some(r),
        (None, None) => None,
    }
}

fn book_metadata(book: &koreink_library::Book) -> Option<BookMetadata> {
    let filename = book
        .path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned());
    let title = (!book.title.trim().is_empty()).then(|| book.title.clone());
    let authors = (!book.authors.is_empty()).then(|| book.authors.join(", "));
    let language = book.language.clone().filter(|s| !s.trim().is_empty());
    Some(BookMetadata {
        filename,
        title,
        authors,
        language,
    })
}

fn is_parent_writable(sidecar_file: &Path) -> bool {
    let Some(sdr_dir) = sidecar_file.parent() else {
        return false;
    };
    if sdr_dir.exists() {
        return std::fs::metadata(sdr_dir)
            .map(|m| !m.permissions().readonly())
            .unwrap_or(false);
    }
    let Some(book_dir) = sdr_dir.parent() else {
        return false;
    };
    book_dir.is_dir()
        && std::fs::metadata(book_dir)
            .map(|m| !m.permissions().readonly())
            .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::field_reassign_with_default)]
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    struct RecordedRequest {
        method: String,
        path: String,
        body: String,
    }

    fn spawn_mock_server(
        doc_id: String,
        remote_progress: serde_json::Value,
    ) -> (String, Arc<Mutex<Vec<RecordedRequest>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let recorded = Arc::new(Mutex::new(Vec::new()));
        let rec = Arc::clone(&recorded);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut req_line = String::new();
                if reader.read_line(&mut req_line).unwrap_or(0) == 0 {
                    continue;
                }
                let mut parts = req_line.split_whitespace();
                let method = parts.next().unwrap_or("").to_owned();
                let path = parts.next().unwrap_or("").to_owned();
                let mut content_len = 0usize;
                loop {
                    let mut h = String::new();
                    if reader.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
                        break;
                    }
                    if let Some((k, v)) = h.split_once(':')
                        && k.trim().eq_ignore_ascii_case("content-length")
                    {
                        content_len = v.trim().parse().unwrap_or(0);
                    }
                }
                let mut body_bytes = vec![0u8; content_len];
                if content_len > 0 {
                    let _ = reader.read_exact(&mut body_bytes);
                }
                let body = String::from_utf8_lossy(&body_bytes).into_owned();
                rec.lock().unwrap().push(RecordedRequest {
                    method: method.clone(),
                    path: path.clone(),
                    body: body.clone(),
                });

                let (status, resp) = match (method.as_str(), path.as_str()) {
                    ("GET", "/users/auth") => ("200 OK", r#"{"authorized":"OK"}"#.to_owned()),
                    ("GET", p) if p.starts_with("/api/v1/progress?") => (
                        "200 OK",
                        serde_json::json!({ "items": [remote_progress], "next": null }).to_string(),
                    ),
                    ("GET", p) if p.starts_with("/api/v1/progress/changes") => (
                        "200 OK",
                        r#"{"cursor":7,"more":false,"changes":[]}"#.to_owned(),
                    ),
                    ("PUT", "/api/v1/progress/batch") => {
                        let v: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
                        let items: Vec<serde_json::Value> = v["items"]
                            .as_array()
                            .cloned()
                            .unwrap_or_default()
                            .into_iter()
                            .map(|i| {
                                serde_json::json!({
                                    "document": i["document"],
                                    "timestamp": 1_800_000_010
                                })
                            })
                            .collect();
                        (
                            "200 OK",
                            serde_json::json!({ "accepted": items.len(), "items": items })
                                .to_string(),
                        )
                    }
                    ("GET", p) if p.starts_with(&format!("/api/v1/bookmarks/{doc_id}")) => (
                        "200 OK",
                        serde_json::json!({
                            "document": doc_id,
                            "until": 200,
                            "more": false,
                            "items": [{
                                "id": sdr::bookmark_id("/body/DocFragment[1]/body/p[2]/text().0"),
                                "xpath": "/body/DocFragment[1]/body/p[2]/text().0",
                                "percentage": 0.15,
                                "summary": "Opening",
                                "name": "Great start",
                                "pp": 3,
                                "deleted": 0,
                                "updated_at": 190
                            }]
                        })
                        .to_string(),
                    ),
                    ("PUT", p) if p == format!("/api/v1/bookmarks/{doc_id}") => {
                        ("200 OK", r#"{"until":201,"accepted":1}"#.to_owned())
                    }
                    ("GET", p) if p.starts_with(&format!("/api/v1/clippings/{doc_id}")) => (
                        "200 OK",
                        serde_json::json!({
                            "sync_version": 2,
                            "cursor": 5,
                            "more": false,
                            "items": [{
                                "id": "0011223344556677",
                                "spine": 1,
                                "start_page": 5,
                                "end_page": 5,
                                "pages": 100,
                                "start_word": 0,
                                "end_word": 4,
                                "words": 10,
                                "chapter": "Chapter 1",
                                "text": "Remote highlight quote",
                                "note": "Keep this",
                                "color": "blue",
                                "created_at": 1_750_000_000,
                                "deleted": 0,
                                "updated_at": 1_750_000_005
                            }]
                        })
                        .to_string(),
                    ),
                    ("PUT", p) if p == format!("/api/v1/clippings/{doc_id}") => {
                        ("200 OK", r#"{"until":202,"accepted":1}"#.to_owned())
                    }
                    ("GET", p) if p.starts_with("/api/v1/stats/books?") => (
                        "200 OK",
                        serde_json::json!({
                            "items": [{ "device_id": "other-device", "document": doc_id }],
                            "next": null,
                            "until": 1_800_000_030
                        })
                        .to_string(),
                    ),
                    ("GET", p) if p == format!("/api/v1/stats/books/{doc_id}") => (
                        "200 OK",
                        serde_json::json!({
                            "document": doc_id,
                            "combined": { "seconds": 3720, "sessions": 5, "daily": [] },
                            "devices": []
                        })
                        .to_string(),
                    ),
                    ("PUT", "/api/v1/stats/counters/global") => (
                        "200 OK",
                        r#"{"until":1800000025,"accepted_daily":1,"counter_ids":1}"#.to_owned(),
                    ),
                    ("PUT", "/api/v1/stats/sessions") => {
                        let v: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
                        let ids: Vec<String> = v["items"]
                            .as_array()
                            .cloned()
                            .unwrap_or_default()
                            .into_iter()
                            .filter_map(|i| i["session_id"].as_str().map(str::to_owned))
                            .collect();
                        (
                            "200 OK",
                            serde_json::json!({
                                "until": 1_800_000_020,
                                "accepted_session_ids": ids,
                                "refused": []
                            })
                            .to_string(),
                        )
                    }
                    _ => ("200 OK", "{}".to_owned()),
                };
                let mut s = stream;
                let _ = write!(
                    s,
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp}",
                    resp.len()
                );
            }
        });
        (format!("http://127.0.0.1:{port}"), recorded)
    }

    #[test]
    fn sync_all_round_trips_progress_annotations_and_sessions() {
        let root = std::env::temp_dir().join(format!("koreink-sync-e2e-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let books_dir = root.join("books");
        let notes_dir = root.join("notes");
        std::fs::create_dir_all(&books_dir).unwrap();
        let book_path = books_dir.join("Harbor.epub");
        std::fs::write(&book_path, b"dummy epub content for fingerprint").unwrap();
        let doc_id = koreink_library::fingerprint(&book_path).unwrap();

        // Seed beside-book .sdr with an unknown KOReader setting and a local highlight.
        let beside = beside_book_file(&book_path);
        let mut seed = Table::new();
        seed.set_field("koreader_keep", crate::lua_table::Value::text("yes"));
        let mut local_hl = Table::new();
        local_hl.set_field("chapter", crate::lua_table::Value::text("Ch 1"));
        local_hl.set_field("color", crate::lua_table::Value::text("yellow"));
        local_hl.set_field(
            "datetime",
            crate::lua_table::Value::text("2026-12-20 12:00:00"),
        );
        local_hl.set_field("drawer", crate::lua_table::Value::text("lighten"));
        local_hl.set_field("text", crate::lua_table::Value::text("Local quote"));
        write_annotations(&mut seed, &[local_hl]);
        save_table(&beside, &seed).unwrap();

        let mut lib = Library::open(&root.join("library.db"), &root.join("covers")).unwrap();
        lib.scan(std::slice::from_ref(&books_dir)).unwrap();
        let mut log = ReadingLog::open(&root.join("reading.db")).unwrap();
        log.sitting(&doc_id, 1_750_000_000, 120).unwrap();
        log.status(&doc_id, Status::Reading, 1_749_990_000).unwrap();
        log.status(&doc_id, Status::Finished, 1_750_100_000)
            .unwrap();

        let (server, recorded) = spawn_mock_server(
            doc_id.clone(),
            serde_json::json!({
                "document": doc_id,
                "progress": "/body/DocFragment[4]/body/p[1]/text().12",
                "percentage": 0.44,
                "device": "CrossPoint",
                "device_id": "other-device",
                "timestamp": 1_800_000_000
            }),
        );
        let mut acct = Account::default();
        acct.server = server;
        acct.user = "alice".into();
        acct.key = Account::key_for("secret");
        acct.device_id = "koreink-test".into();
        acct.on = true;
        acct.extended = false;
        acct.sync_highlights = true;
        acct.sync_stats = true;
        acct.share_sdr = true;
        let opts = SyncOptions {
            utc_offset_minutes: 0,
            notes_root: Some(notes_dir.clone()),
            state_file: Some(root.join("sync-state.json")),
            sleep_journal: None,
        };
        let report = sync_all(&mut acct, &mut lib, Some(&mut log), &opts).unwrap();
        assert!(acct.extended);
        assert!(acct.last_sync.is_some());
        assert_eq!(report.books_checked, 1);
        assert_eq!(report.progress_pulled, 1);
        assert_eq!(report.bookmarks_pulled, 1);
        assert_eq!(report.clippings_pulled, 1);
        assert_eq!(report.clippings_pushed, 1);
        assert_eq!(report.sessions_pushed, 1);
        // The book's time on every device came back, kept apart from this device's own.
        assert_eq!(report.times_pulled, 1);
        assert_eq!(log.time_read(&doc_id).unwrap(), 3720);
        assert_eq!(log.total(&doc_id).unwrap(), 120);
        let st = SyncState::load(&root.join("sync-state.json"));
        assert_eq!(st.stats_until, 1_800_000_030);
        assert!(st.times_fetched.contains(&doc_id));

        // Both beside-book .sdr and koreink-reader notes .sdr were updated, preserving unknown key!
        for path in [beside.clone(), reader_notes_file(&book_path, &notes_dir)] {
            let (table, _) = load_table(&path).unwrap().unwrap();
            assert_eq!(table.text("koreader_keep"), Some("yes"));
            assert_eq!(
                table.text("last_xpointer"),
                Some("/body/DocFragment[4]/body/p[1]/text().12")
            );
            assert_eq!(table.number("percent_finished"), Some(0.44));
            assert_eq!(
                table.bool_val("annotations_externally_modified"),
                Some(true)
            );
            let anns = read_annotations(&table);
            assert_eq!(anns.len(), 3);
        }
        assert!(beside.with_extension("lua.old").exists());

        // Check that server received our local clipping and reading session.
        let reqs = recorded.lock().unwrap();
        assert!(reqs.iter().any(|r| r.method == "PUT"
            && r.path == format!("/api/v1/clippings/{doc_id}")
            && r.body.contains("Local quote")));
        assert!(
            reqs.iter()
                .any(|r| r.method == "PUT" && r.path == "/api/v1/stats/sessions")
        );
        assert!(
            reqs.iter()
                .any(|r| r.method == "GET" && r.path == format!("/api/v1/stats/books/{doc_id}"))
        );
        // This device's own counters went up, with its reading days for the streak.
        assert!(reqs.iter().any(|r| r.method == "PUT"
            && r.path == "/api/v1/stats/counters/global"
            && r.body.contains("history_b64")
            && r.body.contains("\"seconds\":120")));
        assert!(
            !SyncState::load(&root.join("sync-state.json"))
                .global_sent
                .is_empty()
        );
        // The server can name the book it got time and a status for.
        assert!(reqs.iter().any(|r| r.method == "PUT"
            && r.path == "/api/v1/documents"
            && r.body.contains(&doc_id)
            && r.body.contains("Harbor.epub")));
        // The status set here went up, with its start and finish dates.
        assert_eq!(report.statuses_pushed, 1);
        assert!(reqs.iter().any(|r| r.method == "PUT"
            && r.path == format!("/api/v1/documents/{doc_id}/status")
            && r.body.contains("finished")));
        assert!(reqs.iter().any(|r| r.method == "PUT"
            && r.path == format!("/api/v1/documents/{doc_id}/dates")
            && r.body.contains("2025-06-15")
            && r.body.contains("2025-06-16")));
        let exports = |reqs: &[RecordedRequest]| {
            reqs.iter()
                .filter(|r| r.path.starts_with("/api/v1/stats/sessions/export"))
                .count()
        };
        assert_eq!(exports(&reqs), 1, "the account's history came down");
        drop(reqs);

        // Another device sent time again: the next pass brings its sittings down at once, not
        // six hours later.
        sync_all(&mut acct, &mut lib, Some(&mut log), &opts).unwrap();
        assert_eq!(exports(&recorded.lock().unwrap()), 2);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn statuses_map_both_ways() {
        for st in [
            Status::Reading,
            Status::Paused,
            Status::Finished,
            Status::DidNotFinish,
        ] {
            assert_eq!(status_from_remote(status_to_remote(st).unwrap()), Some(st));
        }
        assert_eq!(status_to_remote(Status::NotStarted), None);
        assert_eq!(status_from_remote("unknown"), None);
    }

    #[test]
    fn hostile_lua_sidecar_is_skipped_and_left_untouched() {
        let root =
            std::env::temp_dir().join(format!("koreink-sync-hostile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let books_dir = root.join("books");
        std::fs::create_dir_all(&books_dir).unwrap();
        let book_path = books_dir.join("Bad.epub");
        std::fs::write(&book_path, b"bad book").unwrap();
        let doc_id = koreink_library::fingerprint(&book_path).unwrap();

        let beside = beside_book_file(&book_path);
        std::fs::create_dir_all(beside.parent().unwrap()).unwrap();
        let hostile = "return os.execute('echo pwned')";
        std::fs::write(&beside, hostile).unwrap();

        let mut lib = Library::open(&root.join("library.db"), &root.join("covers")).unwrap();
        lib.scan(std::slice::from_ref(&books_dir)).unwrap();
        let (server, _) = spawn_mock_server(doc_id, serde_json::json!({}));
        let mut acct = Account::default();
        acct.server = server;
        acct.user = "alice".into();
        acct.key = Account::key_for("secret");
        acct.device_id = "koreink-test".into();
        acct.on = true;
        let opts = SyncOptions {
            utc_offset_minutes: 0,
            notes_root: Some(root.join("notes")),
            state_file: Some(root.join("sync-state.json")),
            sleep_journal: None,
        };
        let report = sync_all(&mut acct, &mut lib, None, &opts).unwrap();
        assert_eq!(report.skipped_books, 1);
        assert_eq!(std::fs::read_to_string(&beside).unwrap(), hostile);
        let _ = std::fs::remove_dir_all(&root);
    }
}
