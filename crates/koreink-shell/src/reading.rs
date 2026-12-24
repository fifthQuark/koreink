// SPDX-License-Identifier: MIT OR Apache-2.0
//! Recording reading times from the first book opened (docs/10, Reading stats; docs/20, "Leave
//! room for"). The shell knows which book it opened in which reader, and readers may say which
//! book they show with `koreinkctl reading`; the compositor says which window is in front and
//! when the person has been away for 5 minutes. Time counts only while a book's reader is in
//! front and the person is there. Sittings go to `reading.db` on a worker thread.

use std::cell::RefCell;
use std::collections::HashMap;

use gtk4::gio;
use gtk4::prelude::*;
use koreink_library::{Library, ReadingLog, Sitting, Status, Timer, now};

use crate::launch;

#[derive(Debug, Default)]
struct Tracker {
    /// The book each reader shows, by the reader's app id.
    books: HashMap<String, String>,
    timer: Timer,
    focused: Option<String>,
    idle: bool,
}

thread_local! {
    static TRACKER: RefCell<Tracker> = RefCell::new(Tracker::default());
}

fn save(sitting: Sitting) {
    gio::spawn_blocking(move || {
        if let Ok(mut log) = ReadingLog::open_default() {
            let _ = log.sitting(&sitting.book, sitting.start, sitting.seconds);
        }
    });
}

/// Keep a change of a book's status, for Reading stats' Finished count.
pub fn status_changed(fingerprint: String, status: Status) {
    gio::spawn_blocking(move || {
        if let Ok(mut log) = ReadingLog::open_default() {
            let _ = log.status(&fingerprint, status, now());
        }
    });
}

impl Tracker {
    /// Time the book now on screen, if any; returns the sitting that ended.
    fn update(&mut self, idle_started: bool, at: i64) -> Option<Sitting> {
        let book = if self.idle {
            None
        } else {
            self.focused
                .as_ref()
                .and_then(|a| self.books.get(a))
                .cloned()
        };
        self.timer.set(book.as_deref(), at, idle_started)
    }

    fn state(&mut self, focused: Option<&str>, idle: bool, at: i64) -> Option<Sitting> {
        let started = idle && !self.idle;
        self.focused = focused.map(str::to_owned);
        self.idle = idle;
        self.update(started, at)
    }

    fn shows(&mut self, app: String, fingerprint: String, at: i64) -> Option<Sitting> {
        self.books.insert(app, fingerprint);
        self.update(false, at)
    }
}

/// The compositor's state: the app in front and whether the person is away.
pub fn state(focused: Option<&str>, idle: bool) {
    if let Some(s) = TRACKER.with_borrow_mut(|t| t.state(focused, idle, now())) {
        save(s);
    }
}

fn shows(app: String, fingerprint: String) {
    if let Some(s) = TRACKER.with_borrow_mut(|t| t.shows(app, fingerprint, now())) {
        save(s);
    }
}

/// The shell opened `fingerprint` with `app`, or with the default app for `content_type`.
pub fn opened(fingerprint: &str, app: Option<&gio::AppInfo>, content_type: &str) {
    let app = app
        .cloned()
        .or_else(|| gio::AppInfo::default_for_type(content_type, false));
    let Some(id) = app
        .and_then(|a| a.id())
        .map(|id| launch::app_id(&id).to_owned())
    else {
        return;
    };
    shows(id, fingerprint.to_owned());
}

/// A reader in front, `app`, said it shows the book at `path`.
pub fn reported(path: String, app: Option<String>) {
    let Some(app) = app else { return };
    gtk4::glib::spawn_future_local(async move {
        let found = gio::spawn_blocking(move || {
            let lib = Library::open_default().ok()?;
            lib.book_at(std::path::Path::new(&path)).ok().flatten()
        })
        .await
        .ok()
        .flatten();
        if let Some(book) = found {
            shows(app, book.fingerprint);
        }
    });
}

/// The shell is stopping: end the sitting now. Written on this thread, as the program ends.
pub fn stop() {
    let ended = TRACKER.with_borrow_mut(|t| t.timer.set(None, now(), false));
    if let Some(s) = ended
        && let Ok(mut log) = ReadingLog::open_default()
    {
        let _ = log.sitting(&s.book, s.start, s.seconds);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_only_the_reader_in_front_while_someone_is_there() {
        let mut t = Tracker::default();
        assert_eq!(t.state(Some("org.koreink.Reader"), false, 0), None);
        // The shell opens a book in that reader: timing starts.
        assert_eq!(t.shows("org.koreink.Reader".into(), "fp".into(), 10), None);
        // Home comes to the front: the sitting ends.
        let s = t.state(Some("org.koreink.Shell"), false, 70);
        assert_eq!(
            s,
            Some(Sitting {
                book: "fp".into(),
                start: 10,
                seconds: 60
            })
        );
        // Back to the reader, then away: only 2 of the 5 quiet minutes count.
        t.state(Some("org.koreink.Reader"), false, 100);
        let s = t.state(Some("org.koreink.Reader"), true, 100 + 60 + 300);
        assert_eq!(
            s,
            Some(Sitting {
                book: "fp".into(),
                start: 100,
                seconds: 60 + 120
            })
        );
        // Back from idle: timing starts again.
        assert_eq!(t.state(Some("org.koreink.Reader"), false, 1000), None);
        assert_eq!(t.timer.book(), Some("fp"));
        // An app with no book is never timed.
        assert_eq!(
            t.state(Some("other"), false, 1010),
            Some(Sitting {
                book: "fp".into(),
                start: 1000,
                seconds: 10
            })
        );
        assert_eq!(t.timer.book(), None);
    }
}
