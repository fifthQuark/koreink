// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reading times (docs/10, Reading stats): `~/.local/share/koreink/reading.db`, one row per
//! sitting (book, start, seconds) and one per status change (book, status, time). Recorded from
//! the first day, though the stats page comes in version 2 (docs/20). Sittings go to the person's
//! own sync server when Settings > Accounts syncs reading stats, and the time their other devices
//! read each book comes back into `synced` (`koreink-sync`, D91).

use std::path::Path;

use rusqlite::{Connection, params};

use crate::db::{LibraryError, Status, data_dir};

/// Sittings shorter than this are not kept.
pub const SHORTEST: i64 = 5;

/// The reading log.
#[derive(Debug)]
pub struct ReadingLog {
    db: Connection,
}

/// One sitting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sitting {
    /// The book's fingerprint.
    pub book: String,
    /// When it started, in seconds since 1970.
    pub start: i64,
    /// How long, in seconds.
    pub seconds: i64,
}

impl ReadingLog {
    /// Open, or make, the log at `path`.
    pub fn open(path: &Path) -> Result<ReadingLog, LibraryError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let db = Connection::open(path)?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        db.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS sittings (
                 book TEXT NOT NULL,
                 start INTEGER NOT NULL,
                 seconds INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS sittings_start ON sittings (start);
             CREATE TABLE IF NOT EXISTS statuses (
                 book TEXT NOT NULL,
                 status TEXT NOT NULL,
                 time INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS synced (
                 book TEXT PRIMARY KEY,
                 seconds INTEGER NOT NULL,
                 sessions INTEGER NOT NULL,
                 own INTEGER NOT NULL,
                 at INTEGER NOT NULL
             );
             PRAGMA user_version = 2;",
        )?;
        Ok(ReadingLog { db })
    }

    /// `~/.local/share/koreink/reading.db`.
    pub fn open_default() -> Result<ReadingLog, LibraryError> {
        ReadingLog::open(&data_dir().join("reading.db"))
    }

    /// Keep a sitting. Ones shorter than [`SHORTEST`] seconds are left out.
    pub fn sitting(&mut self, book: &str, start: i64, seconds: i64) -> Result<(), LibraryError> {
        if seconds >= SHORTEST {
            self.db.execute(
                "INSERT INTO sittings (book, start, seconds) VALUES (?1, ?2, ?3)",
                params![book, start, seconds],
            )?;
        }
        Ok(())
    }

    /// Keep a change of a book's status.
    pub fn status(&mut self, book: &str, status: Status, time: i64) -> Result<(), LibraryError> {
        self.db.execute(
            "INSERT INTO statuses (book, status, time) VALUES (?1, ?2, ?3)",
            params![book, status.key(), time],
        )?;
        Ok(())
    }

    /// Sittings that started from `since` on, oldest first.
    pub fn sittings(&self, since: i64) -> Result<Vec<Sitting>, LibraryError> {
        let mut st = self.db.prepare(
            "SELECT book, start, seconds FROM sittings WHERE start >= ?1 ORDER BY start",
        )?;
        let rows = st.query_map([since], |r| {
            Ok(Sitting {
                book: r.get(0)?,
                start: r.get(1)?,
                seconds: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Keep what the sync server says of a book's time on every device. It never changes the
    /// sittings, which are this device's own and are what it sends (CrossPoint Sync's rule: a
    /// device never adds the server's totals to its own).
    pub fn set_synced(&self, book: &str, seconds: i64, sessions: i64) -> Result<(), LibraryError> {
        let own = self.total(book)?;
        self.db.execute(
            "INSERT INTO synced (book, seconds, sessions, own, at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (book) DO UPDATE SET seconds = ?2, sessions = ?3, own = ?4, at = ?5",
            params![book, seconds.max(0), sessions.max(0), own, crate::now()],
        )?;
        Ok(())
    }

    /// What the sync server last said of a book's time on every device, if it said anything.
    pub fn synced(&self, book: &str) -> Result<Option<SyncedTime>, LibraryError> {
        let mut st = self
            .db
            .prepare("SELECT seconds, sessions, own, at FROM synced WHERE book = ?1")?;
        let mut rows = st.query([book])?;
        Ok(match rows.next()? {
            Some(r) => Some(SyncedTime {
                seconds: r.get(0)?,
                sessions: r.get(1)?,
                own: r.get(2)?,
                at: r.get(3)?,
            }),
            None => None,
        })
    }

    /// Seconds read on every device, for a book: what the sync server last said, with what this
    /// device has read since, or this device's own time when that is more or the server said
    /// nothing.
    pub fn time_read(&self, book: &str) -> Result<i64, LibraryError> {
        let own = self.total(book)?;
        Ok(match self.synced(book)? {
            Some(s) => own.max(s.seconds + (own - s.own).max(0)),
            None => own,
        })
    }

    /// Seconds read in all on this device, for a book.
    pub fn total(&self, book: &str) -> Result<i64, LibraryError> {
        Ok(self.db.query_row(
            "SELECT coalesce(sum(seconds), 0) FROM sittings WHERE book = ?1",
            [book],
            |r| r.get(0),
        )?)
    }
}

/// A book's reading time on every device, as the sync server last said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncedTime {
    /// Seconds read on every device, this one included.
    pub seconds: i64,
    /// Sittings on every device.
    pub sessions: i64,
    /// Seconds this device had kept for the book when the server said so.
    pub own: i64,
    /// When the server said so, in seconds since 1970.
    pub at: i64,
}

/// Times a sitting while its reader is on screen, the device is awake and the person is there
/// (docs/10). Pure: the shell feeds it what happens and keeps what it gives back.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Timer {
    open: Option<(String, i64)>,
}

/// After the person goes idle, only this much of the quiet time counts (docs/10: the first 2 of
/// the 5 minutes).
pub const IDLE_COUNTS: i64 = 2 * 60;
/// How long without input makes the compositor say idle.
pub const IDLE_AFTER: i64 = 5 * 60;

impl Timer {
    /// The book on screen now, or `None` when no book is on screen or the person is away, at
    /// `now`. Returns the sitting that ended, if one did. `idle_started` says the change is the
    /// compositor going idle, so the last quiet minutes beyond [`IDLE_COUNTS`] are taken off.
    pub fn set(&mut self, book: Option<&str>, now: i64, idle_started: bool) -> Option<Sitting> {
        if self.open.as_ref().map(|(b, _)| b.as_str()) == book {
            return None;
        }
        let ended = self.open.take().map(|(b, start)| {
            let end = if idle_started {
                now - (IDLE_AFTER - IDLE_COUNTS)
            } else {
                now
            };
            Sitting {
                book: b,
                start,
                seconds: (end - start).max(0),
            }
        });
        self.open = book.map(|b| (b.to_owned(), now));
        ended
    }

    /// The book being timed, if any.
    pub fn book(&self) -> Option<&str> {
        self.open.as_ref().map(|(b, _)| b.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_counts_on_screen_time() {
        let mut t = Timer::default();
        assert_eq!(t.set(Some("a"), 100, false), None);
        assert_eq!(
            t.set(Some("a"), 150, false),
            None,
            "the same book keeps going"
        );
        // Another app in front.
        assert_eq!(
            t.set(None, 400, false),
            Some(Sitting {
                book: "a".into(),
                start: 100,
                seconds: 300
            })
        );
        assert_eq!(t.book(), None);
        // Back, then away for 5 minutes: only the first 2 of them count.
        t.set(Some("a"), 1000, false);
        assert_eq!(
            t.set(None, 1000 + 600 + IDLE_AFTER, true),
            Some(Sitting {
                book: "a".into(),
                start: 1000,
                seconds: 600 + IDLE_COUNTS
            })
        );
        // A different book straight away.
        t.set(Some("a"), 5000, false);
        assert_eq!(
            t.set(Some("b"), 5060, false),
            Some(Sitting {
                book: "a".into(),
                start: 5000,
                seconds: 60
            })
        );
        assert_eq!(t.book(), Some("b"));
    }

    #[test]
    fn log_keeps_sittings_and_statuses() -> Result<(), LibraryError> {
        let dir = std::env::temp_dir().join(format!("koreink-reading-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut log = ReadingLog::open(&dir.join("reading.db"))?;
        log.sitting("a", 100, 300)?;
        log.sitting("a", 1000, 2)?;
        log.sitting("b", 2000, 60)?;
        log.status("a", Status::Finished, 3000)?;
        assert_eq!(log.total("a")?, 300);
        // Nothing from the server yet: only this device's time.
        assert_eq!(log.time_read("a")?, 300);
        // The server says 1000 seconds on every device, this one's 300 among them.
        log.set_synced("a", 1000, 4)?;
        assert_eq!(log.time_read("a")?, 1000);
        assert_eq!(
            log.total("a")?,
            300,
            "the server's time never joins this device's own"
        );
        // Reading on here afterwards adds to it.
        log.sitting("a", 4000, 60)?;
        assert_eq!(log.time_read("a")?, 1060);
        // A server that knows less than this device does never takes time away.
        log.set_synced("b", 10, 1)?;
        assert_eq!(log.time_read("b")?, 60);
        assert_eq!(
            log.sittings(500)?,
            vec![
                Sitting {
                    book: "b".into(),
                    start: 2000,
                    seconds: 60
                },
                Sitting {
                    book: "a".into(),
                    start: 4000,
                    seconds: 60
                }
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
