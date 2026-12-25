// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reading and writing KOReader `.sdr/metadata.<ext>.lua` sidecar files safely, and converting
//! between their fields and the CrossPoint Sync / KOSync payloads.
//!
//! Both `koreink-reader` (`$XDG_DATA_HOME/koreink-reader/notes/<abs>.sdr/metadata.<ext>.lua`) and
//! KOReader (`<dir>/<stem>.sdr/metadata.<ext>.lua` beside the book) use this format.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use sha2::{Digest, Sha256};

use crate::client::{BookmarkItem, ClippingItem};
use crate::lua_table::{Key, ParseError, Table, Value, parse, write};

/// Path to the beside-book `.sdr` folder (`<parent>/<stem>.sdr`).
pub fn beside_book_dir(book: &Path) -> PathBuf {
    let stem = match (book.parent(), book.file_stem()) {
        (Some(dir), Some(stem)) => dir.join(stem),
        _ => book.to_owned(),
    };
    let mut name = stem.into_os_string();
    name.push(".sdr");
    PathBuf::from(name)
}

/// Sidecar file name: `metadata.<ext>.lua` (or `metadata._.lua` if the book has no extension).
pub fn metadata_file_name(book: &Path) -> String {
    let ext = book.extension().and_then(|e| e.to_str()).unwrap_or("_");
    // text-check: not for people (file name)
    format!("metadata.{ext}.lua")
}

/// Beside-book sidecar file path (used by KOReader).
pub fn beside_book_file(book: &Path) -> PathBuf {
    beside_book_dir(book).join(metadata_file_name(book))
}

/// `koreink-reader` notes sidecar file path, mirroring the book's absolute path under `root`.
pub fn reader_notes_file(book: &Path, root: &Path) -> PathBuf {
    let dir = beside_book_dir(book);
    let rel = dir.strip_prefix("/").unwrap_or(&dir);
    root.join(rel).join(metadata_file_name(book))
}

/// Error reading or writing a sidecar file.
#[derive(Debug)]
pub enum SidecarError {
    /// I/O error.
    Io(std::io::Error),
    /// Existing file is not safe/valid Lua data; it is left untouched.
    Unreadable(ParseError),
}

/// Load a sidecar file's root table and modification time (unix seconds).
pub fn load_table(path: &Path) -> Result<Option<(Table, i64)>, SidecarError> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(SidecarError::Io(e)),
    };
    let mtime = std::fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(0))
        .unwrap_or(0);
    match parse(&bytes).map_err(SidecarError::Unreadable)? {
        Value::Table(t) => Ok(Some((t, mtime))),
        _ => Ok(Some((Table::new(), mtime))),
    }
}

/// Atomically save a sidecar table: write `.tmp`, fsync, copy existing file to `.old`, rename.
pub fn save_table(path: &Path, table: &Table) -> Result<(), SidecarError> {
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(SidecarError::Io)?;
    let mut tmp_name = path.as_os_str().to_owned();
    tmp_name.push(".tmp");
    let tmp = PathBuf::from(tmp_name);
    {
        let mut f = std::fs::File::create(&tmp).map_err(SidecarError::Io)?;
        let bytes = write(&path.to_string_lossy(), &Value::Table(table.clone()));
        f.write_all(&bytes).map_err(SidecarError::Io)?;
        f.sync_all().map_err(SidecarError::Io)?;
    }
    if path.exists() {
        let mut old_name = path.as_os_str().to_owned();
        old_name.push(".old");
        let _ = std::fs::copy(path, PathBuf::from(old_name));
    }
    std::fs::rename(&tmp, path).map_err(SidecarError::Io)?;
    if let Ok(d) = std::fs::File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

/// Deterministic bookmark ID per CrossPoint Sync spec: first 16 lowercase hex chars of SHA-256(xpath).
pub fn bookmark_id(xpath: &str) -> String {
    sha256_16(xpath.as_bytes())
}

/// Deterministic clipping ID per CrossPoint Sync spec:
/// first 16 lowercase hex chars of SHA-256(created_at_decimal + text).
pub fn clipping_id(created_at: i64, text: &str) -> String {
    // text-check: not for people (hash input)
    let mut input = format!("{created_at}");
    input.push_str(text);
    sha256_16(input.as_bytes())
}

fn sha256_16(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut out = String::with_capacity(16);
    for b in digest.iter().take(8) {
        // text-check: not for people (hex digest)
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// Local reading progress extracted from a sidecar table.
#[derive(Debug, Clone, PartialEq)]
pub struct LocalProgress {
    /// `last_xpointer`.
    pub xpointer: String,
    /// `percent_finished` in `0.0..=1.0`.
    pub percentage: f64,
    /// Modification time of the sidecar file (unix seconds).
    pub mtime: i64,
}

/// Extract reading progress from a sidecar table.
pub fn read_progress(table: &Table, mtime: i64) -> Option<LocalProgress> {
    let xpointer = table.text("last_xpointer")?.trim().to_owned();
    if xpointer.is_empty() {
        return None;
    }
    let percentage = table
        .number("percent_finished")
        .unwrap_or(0.0)
        .clamp(0.0, 1.0);
    Some(LocalProgress {
        xpointer,
        percentage,
        mtime,
    })
}

/// Write remote progress back into a sidecar table without touching unrelated fields.
pub fn write_progress(table: &mut Table, xpointer: &str, percentage: f64, doc_md5: &str) {
    table.set_field("last_xpointer", Value::text(xpointer));
    table.set_field(
        "percent_finished",
        Value::Number(percentage.clamp(0.0, 1.0)),
    );
    if table.text("partial_md5_checksum").is_none() && !doc_md5.is_empty() {
        table.set_field("partial_md5_checksum", Value::text(doc_md5));
    }
}

/// Read the `annotations` array as cloned tables.
pub fn read_annotations(table: &Table) -> Vec<Table> {
    table
        .table("annotations")
        .map(|a| {
            a.array()
                .into_iter()
                .filter_map(|v| match v {
                    Value::Table(t) => Some(t.clone()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Write `annotations` back and mark `annotations_externally_modified = true` for KOReader.
pub fn write_annotations(table: &mut Table, entries: &[Table]) {
    let mut list = Table::new();
    for (i, e) in entries.iter().enumerate() {
        list.set(Key::Number((i + 1) as f64), Value::Table(e.clone()));
    }
    table.set_field("annotations", Value::Table(list));
    table.set_field("annotations_externally_modified", Value::Bool(true));
}

/// True when an annotation table represents a bookmark (no `drawer` field).
pub fn is_bookmark(entry: &Table) -> bool {
    entry.text("drawer").is_none()
}

/// Compute the CrossPoint Sync bookmark ID for an annotation entry, if it is a bookmark.
pub fn entry_bookmark_id(entry: &Table) -> Option<String> {
    if !is_bookmark(entry) {
        return None;
    }
    let xpath = entry.text("page")?;
    if xpath.is_empty() {
        return None;
    }
    Some(bookmark_id(xpath))
}

/// Compute the CrossPoint Sync clipping ID for an annotation entry, if it is a highlight.
pub fn entry_clipping_id(entry: &Table, utc_offset_minutes: i32) -> Option<String> {
    if is_bookmark(entry) {
        return None;
    }
    if let Some(id) = entry.text("crosspoint_id").filter(|s| s.len() == 16) {
        return Some(id.to_owned());
    }
    let text = entry.text("text")?;
    if text.is_empty() {
        return None;
    }
    let created = entry_created_at(entry, utc_offset_minutes);
    Some(clipping_id(created, text))
}

/// Derive a clipping's Unix timestamp from `crosspoint_created_at` or `datetime`.
pub fn entry_created_at(entry: &Table, utc_offset_minutes: i32) -> i64 {
    if let Some(n) = entry.number("crosspoint_created_at")
        && n.is_finite()
        && n > 0.0
    {
        #[expect(clippy::cast_possible_truncation, reason = "unix timestamp fits i64")]
        return n as i64;
    }
    entry
        .text("datetime")
        .and_then(|s| parse_koreader_datetime(s, utc_offset_minutes))
        .unwrap_or(0)
}

/// Convert a local bookmark annotation to a [`BookmarkItem`].
pub fn annotation_to_bookmark(entry: &Table, doc_pages: Option<u32>) -> Option<BookmarkItem> {
    let xpath = entry.text("page")?;
    if xpath.is_empty() {
        return None;
    }
    let pageno = entry.number("pageno").and_then(|n| {
        if n >= 0.0 {
            Some(n.round() as u32)
        } else {
            None
        }
    });
    let pct = match (pageno, doc_pages) {
        (Some(p), Some(total)) if total > 0 => (f64::from(p) / f64::from(total)).clamp(0.0, 1.0),
        _ => 0.0,
    };
    let summary = entry
        .text("note")
        .or_else(|| entry.text("chapter"))
        .unwrap_or("")
        .to_owned();
    let name = entry
        .text("note")
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    Some(BookmarkItem {
        id: bookmark_id(xpath),
        xpath: xpath.to_owned(),
        percentage: pct,
        summary,
        name,
        si: None,
        pc: doc_pages,
        pp: pageno,
        deleted: false,
        updated_at: 0,
    })
}

/// Convert a local highlight annotation to a [`ClippingItem`].
pub fn annotation_to_clipping(
    entry: &Table,
    source_order: u32,
    doc_pages: Option<u32>,
    utc_offset_minutes: i32,
) -> Option<ClippingItem> {
    if is_bookmark(entry) {
        return None;
    }
    let text = entry.text("text")?.to_owned();
    if text.is_empty() {
        return None;
    }
    let created_at = entry_created_at(entry, utc_offset_minutes);
    let id = entry
        .text("crosspoint_id")
        .filter(|s| s.len() == 16)
        .map(str::to_owned)
        .unwrap_or_else(|| clipping_id(created_at, &text));
    let pageno = entry
        .number("pageno")
        .and_then(|n| {
            if n >= 0.0 {
                Some(n.round() as u32)
            } else {
                None
            }
        })
        .unwrap_or(0);
    Some(ClippingItem {
        id,
        spine: entry
            .number("crosspoint_spine")
            .and_then(|n| {
                if n >= 0.0 {
                    Some(n.round() as u32)
                } else {
                    None
                }
            })
            .unwrap_or(0),
        start_page: pageno,
        end_page: pageno,
        pages: doc_pages.unwrap_or(0),
        start_word: 0,
        end_word: 0,
        words: 0,
        para: None,
        chapter: entry.text("chapter").unwrap_or("").to_owned(),
        text,
        note: entry
            .text("note")
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        color: entry
            .text("color")
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        source_order: Some(source_order),
        created_at,
        deleted: false,
        updated_at: 0,
    })
}

/// Merge a remote bookmark into `entries`. Returns `true` if `entries` changed.
pub fn apply_remote_bookmark(
    entries: &mut Vec<Table>,
    bm: &BookmarkItem,
    utc_offset_minutes: i32,
) -> bool {
    if bm.deleted {
        let before = entries.len();
        entries.retain(|e| entry_bookmark_id(e).as_deref() != Some(bm.id.as_str()));
        return entries.len() != before;
    }
    if bm.xpath.is_empty() {
        return false;
    }
    if let Some(existing) = entries
        .iter_mut()
        .find(|e| entry_bookmark_id(e).as_deref() == Some(bm.id.as_str()))
    {
        let mut changed = false;
        if let Some(name) = &bm.name
            && existing.text("note") != Some(name.as_str())
        {
            existing.set_field("note", Value::text(name));
            changed = true;
        }
        return changed;
    }
    let mut t = Table::new();
    let chapter = if !bm.summary.is_empty() {
        bm.summary.as_str()
    } else {
        ""
    };
    t.set_field("chapter", Value::text(chapter));
    let ts = if bm.updated_at > 0 {
        bm.updated_at
    } else {
        now_unix()
    };
    t.set_field(
        "datetime",
        Value::text(&format_koreader_datetime(ts, utc_offset_minutes)),
    );
    if let Some(name) = &bm.name {
        t.set_field("note", Value::text(name));
    }
    t.set_field("page", Value::text(&bm.xpath));
    if let Some(pp) = bm.pp {
        t.set_field("pageno", Value::Number(f64::from(pp)));
    }
    entries.push(t);
    true
}

/// Merge a remote clipping into `entries`. Returns `true` if `entries` changed.
pub fn apply_remote_clipping(
    entries: &mut Vec<Table>,
    cl: &ClippingItem,
    utc_offset_minutes: i32,
) -> bool {
    if cl.deleted {
        let before = entries.len();
        entries.retain(|e| {
            entry_clipping_id(e, utc_offset_minutes).as_deref() != Some(cl.id.as_str())
        });
        return entries.len() != before;
    }
    if cl.text.is_empty() {
        return false;
    }
    if let Some(existing) = entries.iter_mut().find(|e| {
        !is_bookmark(e)
            && (entry_clipping_id(e, utc_offset_minutes).as_deref() == Some(cl.id.as_str())
                || e.text("text") == Some(cl.text.as_str()))
    }) {
        let mut changed = false;
        if existing.text("crosspoint_id") != Some(cl.id.as_str()) {
            existing.set_field("crosspoint_id", Value::text(&cl.id));
            changed = true;
        }
        if let Some(note) = &cl.note
            && existing.text("note") != Some(note.as_str())
        {
            existing.set_field("note", Value::text(note));
            changed = true;
        }
        if let Some(color) = &cl.color
            && existing.text("color") != Some(color.as_str())
        {
            existing.set_field("color", Value::text(color));
            changed = true;
        }
        if !cl.chapter.is_empty() && existing.text("chapter").unwrap_or("").is_empty() {
            existing.set_field("chapter", Value::text(&cl.chapter));
            changed = true;
        }
        return changed;
    }
    let mut t = Table::new();
    t.set_field("chapter", Value::text(&cl.chapter));
    t.set_field(
        "color",
        Value::text(cl.color.as_deref().unwrap_or("yellow")),
    );
    t.set_field("crosspoint_id", Value::text(&cl.id));
    if cl.created_at > 0 {
        t.set_field("crosspoint_created_at", Value::Number(cl.created_at as f64));
    }
    if cl.spine > 0 {
        t.set_field("crosspoint_spine", Value::Number(f64::from(cl.spine)));
    }
    let ts = if cl.created_at > 0 {
        cl.created_at
    } else if cl.updated_at > 0 {
        cl.updated_at
    } else {
        now_unix()
    };
    t.set_field(
        "datetime",
        Value::text(&format_koreader_datetime(ts, utc_offset_minutes)),
    );
    t.set_field("drawer", Value::text("lighten"));
    if let Some(note) = &cl.note {
        t.set_field("note", Value::text(note));
    }
    if cl.start_page > 0 {
        t.set_field("pageno", Value::Number(f64::from(cl.start_page)));
    }
    t.set_field("text", Value::text(&cl.text));
    entries.push(t);
    true
}

/// Merge annotations from two sidecar files (e.g. `koreink-reader/notes` and beside-book `.sdr`).
/// Returns `true` if `dst` gained or updated any entry.
pub fn merge_annotations(dst: &mut Vec<Table>, src: &[Table], utc_offset_minutes: i32) -> bool {
    let mut changed = false;
    for s in src {
        if is_bookmark(s) {
            let Some(id) = entry_bookmark_id(s) else {
                continue;
            };
            if let Some(existing) = dst
                .iter_mut()
                .find(|e| entry_bookmark_id(e).as_deref() == Some(id.as_str()))
            {
                if annotation_updated(s) > annotation_updated(existing) {
                    *existing = s.clone();
                    changed = true;
                }
            } else {
                dst.push(s.clone());
                changed = true;
            }
        } else {
            let id = entry_clipping_id(s, utc_offset_minutes);
            let txt = s.text("text");
            if let Some(existing) = dst.iter_mut().find(|e| {
                !is_bookmark(e)
                    && ((id.is_some() && entry_clipping_id(e, utc_offset_minutes) == id)
                        || (txt.is_some() && e.text("text") == txt))
            }) {
                if annotation_updated(s) > annotation_updated(existing) {
                    *existing = s.clone();
                    changed = true;
                }
            } else {
                dst.push(s.clone());
                changed = true;
            }
        }
    }
    changed
}

fn annotation_updated(entry: &Table) -> &str {
    entry
        .text("datetime_updated")
        .or_else(|| entry.text("datetime"))
        .unwrap_or("")
}

/// Parse KOReader's `"YYYY-MM-DD HH:MM:SS"` local timestamp into unix UTC seconds.
pub fn parse_koreader_datetime(s: &str, utc_offset_minutes: i32) -> Option<i64> {
    let (date, time) = s.trim().split_once(' ')?;
    let mut d = date.split('-');
    let y: i64 = d.next()?.parse().ok()?;
    let m: u32 = d.next()?.parse().ok()?;
    let day: u32 = d.next()?.parse().ok()?;
    let mut t = time.split(':');
    let hh: i64 = t.next()?.parse().ok()?;
    let mm: i64 = t.next()?.parse().ok()?;
    let ss: i64 = t.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&day) || hh > 23 || mm > 59 || ss > 60 {
        return None;
    }
    let days = days_from_civil(y, m, day);
    let local_secs = days * 86_400 + hh * 3_600 + mm * 60 + ss;
    Some(local_secs - i64::from(utc_offset_minutes) * 60)
}

/// Format unix UTC seconds as KOReader's `"YYYY-MM-DD HH:MM:SS"` local timestamp.
pub fn format_koreader_datetime(unix_secs: i64, utc_offset_minutes: i32) -> String {
    let local = unix_secs + i64::from(utc_offset_minutes) * 60;
    let days = local.div_euclid(86_400);
    let sod = local.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    let hh = sod / 3_600;
    let mm = (sod % 3_600) / 60;
    let ss = sod % 60;
    // text-check: not for people (ISO timestamp format)
    format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02}")
}

/// Current unix UTC seconds.
pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(0))
        .unwrap_or(0)
}

/// Howard Hinnant's civil-to-days-since-1970-01-01 algorithm.
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(m);
    let d = i64::from(d);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Howard Hinnant's days-since-1970-01-01-to-civil algorithm.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let y = y + i64::from(m <= 2);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "valid month/day"
    )]
    (y, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn sidecar_paths_match_koreader_and_koreink_reader() {
        let book = Path::new("/home/alice/Books/Dune.epub");
        assert_eq!(
            beside_book_file(book),
            Path::new("/home/alice/Books/Dune.sdr/metadata.epub.lua")
        );
        assert_eq!(
            reader_notes_file(
                book,
                Path::new("/home/alice/.local/share/koreink-reader/notes")
            ),
            Path::new(
                "/home/alice/.local/share/koreink-reader/notes/home/alice/Books/Dune.sdr/metadata.epub.lua"
            )
        );
    }

    #[test]
    fn datetime_round_trip() {
        let ts = parse_koreader_datetime("2026-12-25 17:30:45", 120).unwrap();
        assert_eq!(format_koreader_datetime(ts, 120), "2026-12-25 17:30:45");
        assert_eq!(format_koreader_datetime(ts, 0), "2026-12-25 15:30:45");
    }

    #[test]
    fn ids_match_crosspoint_spec() {
        let bm = bookmark_id("/body/DocFragment[3]/body/p[12]/text().0");
        assert_eq!(bm.len(), 16);
        assert!(bm.chars().all(|c| c.is_ascii_hexdigit()));
        let cl = clipping_id(1_752_300_000, "So we beat on");
        assert_eq!(cl.len(), 16);
        assert_ne!(bm, cl);
    }

    #[test]
    fn merge_and_tombstones_preserve_unknown_fields() {
        let mut table = Table::new();
        table.set_field("koreader_pref", Value::text("keep"));
        let mut entries = Vec::new();
        let bm = BookmarkItem {
            id: bookmark_id("/a"),
            xpath: "/a".into(),
            percentage: 0.2,
            summary: "Ch 1".into(),
            name: Some("Start".into()),
            si: None,
            pc: None,
            pp: Some(4),
            deleted: false,
            updated_at: 1_752_340_000,
        };
        assert!(apply_remote_bookmark(&mut entries, &bm, 0));
        assert_eq!(entries.len(), 1);
        let del = BookmarkItem {
            deleted: true,
            ..bm
        };
        assert!(apply_remote_bookmark(&mut entries, &del, 0));
        assert!(entries.is_empty());

        write_annotations(&mut table, &entries);
        assert_eq!(table.text("koreader_pref"), Some("keep"));
        assert_eq!(
            table.bool_val("annotations_externally_modified"),
            Some(true)
        );
    }
}
