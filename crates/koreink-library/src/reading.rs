// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reading times (docs/10, Reading stats): `~/.local/share/koreink/reading.db`, one row per
//! sitting (book, start, seconds) and one per status change (book, status, time). Recorded from
//! the first day, though the stats page comes in version 2 (docs/20). Sittings go to the person's
//! own sync server when Settings > Accounts syncs reading stats, and the time their other devices
//! read each book comes back into `synced` (`koreink-sync`, D91).

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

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
                 at INTEGER NOT NULL,
                 started INTEGER,
                 finished INTEGER
             );
             CREATE TABLE IF NOT EXISTS history (
                 book TEXT NOT NULL,
                 start INTEGER NOT NULL,
                 seconds INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS meta (
                 key TEXT PRIMARY KEY,
                 value TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS totals (
                 key TEXT PRIMARY KEY,
                 value INTEGER NOT NULL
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
    pub fn set_synced(
        &self,
        book: &str,
        seconds: i64,
        sessions: i64,
        started: Option<i64>,
        finished: Option<i64>,
    ) -> Result<(), LibraryError> {
        let own = self.total(book)?;
        let date = |d: Option<i64>| d.filter(|d| *d > 0);
        self.db.execute(
            "INSERT INTO synced (book, seconds, sessions, own, at, started, finished)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (book) DO UPDATE SET seconds = ?2, sessions = ?3, own = ?4, at = ?5,
                 started = ?6, finished = ?7",
            params![
                book,
                seconds.max(0),
                sessions.max(0),
                own,
                crate::now(),
                date(started),
                date(finished)
            ],
        )?;
        Ok(())
    }

    /// Keep the account's reading history from every device, as the sync server gives it, in
    /// place of the last one. Lines that are this device's own sittings are left out, so they
    /// are never counted twice. It never changes the sittings.
    pub fn set_history(&mut self, lines: &[Sitting]) -> Result<(), LibraryError> {
        let tx = self.db.transaction()?;
        tx.execute("DELETE FROM history", [])?;
        {
            let mut own = tx.prepare(
                "SELECT 1 FROM sittings WHERE book = ?1 AND start = ?2 AND seconds = ?3 LIMIT 1",
            )?;
            let mut add =
                tx.prepare("INSERT INTO history (book, start, seconds) VALUES (?1, ?2, ?3)")?;
            for l in lines {
                if l.seconds > 0 && !own.exists(params![l.book, l.start, l.seconds])? {
                    add.execute(params![l.book, l.start, l.seconds])?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// The other devices' sittings from the account's history, from `since` on, oldest first.
    pub fn history(&self, since: i64) -> Result<Vec<Sitting>, LibraryError> {
        let mut st = self
            .db
            .prepare("SELECT book, start, seconds FROM history WHERE start >= ?1 ORDER BY start")?;
        let rows = st.query_map([since], |r| {
            Ok(Sitting {
                book: r.get(0)?,
                start: r.get(1)?,
                seconds: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Keep the account's totals on every device (time read, days in a row and so on, by name),
    /// in place of the last ones.
    pub fn set_totals(&mut self, totals: &[(&str, i64)]) -> Result<(), LibraryError> {
        let tx = self.db.transaction()?;
        tx.execute("DELETE FROM totals", [])?;
        for (k, v) in totals {
            tx.execute(
                "INSERT INTO totals (key, value) VALUES (?1, ?2)",
                params![k, v],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The name of this log's counters on a sync server: 32 hex digits, made once with the log,
    /// so a new log (one deleted and begun again) is never mistaken for the old one.
    pub fn counter_id(&self) -> Result<String, LibraryError> {
        let have: Option<String> = self
            .db
            .query_row("SELECT value FROM meta WHERE key = 'counter_id'", [], |r| {
                r.get(0)
            })
            .optional()?;
        if let Some(id) = have.filter(|v| v.len() == 32) {
            return Ok(id);
        }
        let seed = format!(
            "{:?} {} {:?}",
            std::time::SystemTime::now(),
            std::process::id(),
            self.db.path()
        );
        let id = crate::md5::hex(seed.as_bytes());
        self.db.execute(
            "INSERT OR REPLACE INTO meta (key, value) VALUES ('counter_id', ?1)",
            [&id],
        )?;
        Ok(id)
    }

    /// How many books this device has marked Finished.
    pub fn finished_books(&self) -> Result<i64, LibraryError> {
        Ok(self.db.query_row(
            "SELECT count(DISTINCT book) FROM statuses WHERE status = 'finished'",
            [],
            |r| r.get(0),
        )?)
    }

    /// One of the account's totals, by name, if the server gave it.
    pub fn account_total(&self, key: &str) -> Result<Option<i64>, LibraryError> {
        let mut st = self.db.prepare("SELECT value FROM totals WHERE key = ?1")?;
        let mut rows = st.query([key])?;
        Ok(match rows.next()? {
            Some(r) => Some(r.get(0)?),
            None => None,
        })
    }

    /// The last status change kept for a book: its stored key and when.
    pub fn last_status(&self, book: &str) -> Result<Option<(String, i64)>, LibraryError> {
        let mut st = self.db.prepare(
            "SELECT status, time FROM statuses WHERE book = ?1 ORDER BY time DESC, rowid DESC LIMIT 1",
        )?;
        let mut rows = st.query([book])?;
        Ok(match rows.next()? {
            Some(r) => Some((r.get(0)?, r.get(1)?)),
            None => None,
        })
    }

    /// When a book first got the status stored as `key`, and when it last did.
    pub fn status_times(&self, book: &str, key: &str) -> Result<Option<(i64, i64)>, LibraryError> {
        Ok(self.db.query_row(
            "SELECT min(time), max(time) FROM statuses WHERE book = ?1 AND status = ?2",
            [book, key],
            |r| Ok(r.get::<_, Option<i64>>(0)?.zip(r.get::<_, Option<i64>>(1)?)),
        )?)
    }

    /// What the sync server last said of a book's time on every device, if it said anything.
    pub fn synced(&self, book: &str) -> Result<Option<SyncedTime>, LibraryError> {
        let mut st = self.db.prepare(
            "SELECT seconds, sessions, own, at, started, finished FROM synced WHERE book = ?1",
        )?;
        let mut rows = st.query([book])?;
        Ok(match rows.next()? {
            Some(r) => Some(SyncedTime {
                seconds: r.get(0)?,
                sessions: r.get(1)?,
                own: r.get(2)?,
                at: r.get(3)?,
                started: r.get(4)?,
                finished: r.get(5)?,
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

    /// Reading stats for a stretch of time (docs/10, Reading stats): seconds read in each of
    /// `bars` (start and end, in seconds since 1970, end left out), whether each of `days` had a
    /// minute of reading, the books read most, and how many books were marked Finished. This
    /// device's sittings count together with the other devices' from the account's history
    /// (D91), which never holds this device's own. A sitting across a boundary counts on each
    /// side for its part.
    pub fn summary(
        &self,
        bars: &[(i64, i64)],
        days: &[(i64, i64)],
    ) -> Result<Summary, LibraryError> {
        let from = bars.iter().chain(days).map(|s| s.0).min().unwrap_or(0);
        let to = bars.iter().chain(days).map(|s| s.1).max().unwrap_or(0);
        let mut st = self.db.prepare(
            "SELECT book, start, seconds FROM sittings WHERE start < ?2 AND start + seconds > ?1
             UNION ALL
             SELECT book, start, seconds FROM history WHERE start < ?2 AND start + seconds > ?1",
        )?;
        let rows = st.query_map([from, to], |r| {
            Ok(Sitting {
                book: r.get(0)?,
                start: r.get(1)?,
                seconds: r.get(2)?,
            })
        })?;
        let mut out = Summary {
            bars: vec![0; bars.len()],
            days: days.len(),
            ..Summary::default()
        };
        let mut day_seconds = vec![0; days.len()];
        let mut books: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
        for s in rows {
            let s = s?;
            let span = (s.start, s.start + s.seconds.max(0));
            let mut in_bars = 0;
            for (bar, b) in out.bars.iter_mut().zip(bars) {
                let o = overlap(span, *b);
                *bar += o;
                in_bars += o;
            }
            for (day, d) in day_seconds.iter_mut().zip(days) {
                *day += overlap(span, *d);
            }
            if in_bars > 0 {
                *books.entry(s.book).or_default() += in_bars;
            }
        }
        out.seconds = out.bars.iter().sum();
        out.days_read = day_seconds.iter().filter(|s| **s >= 60).count();
        let mut books: Vec<(String, i64)> = books.into_iter().collect();
        books.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        out.books = books;
        let (bar_from, bar_to) = (
            bars.iter().map(|s| s.0).min().unwrap_or(0),
            bars.iter().map(|s| s.1).max().unwrap_or(0),
        );
        out.finished = self.db.query_row(
            "SELECT count(DISTINCT book) FROM statuses
             WHERE status = 'finished' AND time >= ?1 AND time < ?2",
            [bar_from, bar_to],
            |r| r.get(0),
        )?;
        Ok(out)
    }
}

/// Seconds that `a` and `b` share, each a start and an end left out.
fn overlap(a: (i64, i64), b: (i64, i64)) -> i64 {
    (a.1.min(b.1) - a.0.max(b.0)).max(0)
}

/// Reading in a stretch of time, from [`ReadingLog::summary`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    /// Seconds read in each bar.
    pub bars: Vec<i64>,
    /// Seconds read in all the bars together.
    pub seconds: i64,
    /// Books marked Finished in that time.
    pub finished: i64,
    /// Days with at least a minute of reading.
    pub days_read: usize,
    /// Days asked about.
    pub days: usize,
    /// Each book read in that time, with its seconds, most first.
    pub books: Vec<(String, i64)>,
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
    /// When the book was started on any device, as the server says, in seconds since 1970.
    pub started: Option<i64>,
    /// When it was finished on any device, as the server says.
    pub finished: Option<i64>,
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
        log.set_synced("a", 1000, 4, Some(100), None)?;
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
        log.set_synced("b", 10, 1, None, Some(0))?;
        assert_eq!(log.time_read("b")?, 60);
        assert_eq!(log.synced("a")?.and_then(|s| s.started), Some(100));
        assert_eq!(log.synced("b")?.and_then(|s| s.finished), None);
        // The account's history leaves out this device's own sittings.
        log.set_history(&[
            Sitting {
                book: "a".into(),
                start: 100,
                seconds: 300,
            },
            Sitting {
                book: "a".into(),
                start: 7000,
                seconds: 90,
            },
        ])?;
        assert_eq!(log.history(0)?.len(), 1);
        assert_eq!(log.history(0)?[0].start, 7000);
        log.set_totals(&[("seconds", 5000), ("current_streak", 3)])?;
        let id = log.counter_id()?;
        assert_eq!(id.len(), 32);
        assert_eq!(log.counter_id()?, id, "made once");
        assert_eq!(log.finished_books()?, 1);
        assert_eq!(log.account_total("current_streak")?, Some(3));
        assert_eq!(log.account_total("nothing")?, None);
        assert_eq!(log.last_status("a")?, Some(("finished".to_owned(), 3000)));
        assert_eq!(log.status_times("a", "finished")?, Some((3000, 3000)));
        assert_eq!(log.status_times("a", "reading")?, None);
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

    #[test]
    fn summary_splits_sittings_over_bars_and_days() -> Result<(), LibraryError> {
        let dir = std::env::temp_dir().join(format!("koreink-summary-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut log = ReadingLog::open(&dir.join("reading.db"))?;
        const DAY: i64 = 86_400;
        // Day 0: 30 minutes of "a". Across midnight into day 1: 20 minutes of "b", 10 each side.
        log.sitting("a", 1000, 1800)?;
        log.sitting("b", DAY - 600, 1200)?;
        // Day 2: 30 seconds only, which is not a day read. Before the stretch: left out.
        log.sitting("a", 2 * DAY + 100, 30)?;
        log.sitting("c", -5000, 600)?;
        // Another device read "c" on day 1, from the account's history.
        log.set_history(&[Sitting {
            book: "c".into(),
            start: DAY + 5000,
            seconds: 3600,
        }])?;
        log.status("a", Status::Finished, 500)?;
        log.status("a", Status::Finished, 2000)?;
        log.status("b", Status::Reading, 2000)?;
        log.status("c", Status::Finished, -100)?;
        let days: Vec<(i64, i64)> = (0..3).map(|d| (d * DAY, (d + 1) * DAY)).collect();
        let s = log.summary(&days, &days)?;
        assert_eq!(s.bars, vec![1800 + 600, 600 + 3600, 30]);
        assert_eq!(s.seconds, 1800 + 1200 + 3600 + 30);
        assert_eq!(s.days_read, 2);
        assert_eq!(s.days, 3);
        assert_eq!(s.finished, 1, "a, twice, counts once; c was before");
        assert_eq!(
            s.books,
            vec![
                ("c".to_owned(), 3600),
                ("a".to_owned(), 1830),
                ("b".to_owned(), 1200)
            ]
        );
        // One bar over the same three days gives the same total.
        let one = log.summary(&[(0, 3 * DAY)], &days)?;
        assert_eq!(one.bars, vec![s.seconds]);
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
