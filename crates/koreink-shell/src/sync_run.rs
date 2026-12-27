// SPDX-License-Identifier: MIT OR Apache-2.0
//! Running sync (docs/04, "Sync"): one pass at a time, off the main thread, started from
//! Settings > Accounts, from Sync in quick settings, by itself every so often while the device
//! is awake, and before the device sleeps. Each pass syncs every book through `koreink-sync`;
//! the account and its two settings, how often and before sleep, are in `reader-sync.conf`,
//! which Kore Ink Reader reads too.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk4::{gio, glib};
use koreink_library::{Library, ReadingLog};
use koreink_sync::{Account, SyncError, SyncOptions, SyncReport, sync_all};

/// The soonest the timer looks again, so a pass that failed is not tried again at once.
const SOONEST: Duration = Duration::from_secs(60);

/// How a pass ended.
#[derive(Debug, Clone)]
pub enum Outcome {
    /// Synced; what changed.
    Done(SyncReport),
    /// Did not sync, and why.
    Failed(SyncError),
}

/// Runs sync passes, one at a time.
pub struct Syncer {
    running: Cell<bool>,
    /// Called when the pass now running ends, such as sleep waiting for it.
    after: RefCell<Vec<Box<dyn FnOnce()>>>,
    /// Called when a pass starts or ends, to show it.
    watchers: RefCell<Vec<Rc<dyn Fn()>>>,
    last: RefCell<Option<Outcome>>,
    /// The timer for the next pass by itself, which wakes the shell only then (docs/08).
    timer: RefCell<Option<glib::SourceId>>,
    /// The device is awake: passes by itself run only then.
    awake: RefCell<Option<Rc<dyn Fn() -> bool>>>,
}

impl std::fmt::Debug for Syncer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Syncer") // text-check: not for people (debug output)
            .field("running", &self.running.get())
            .finish_non_exhaustive()
    }
}

thread_local! {
    static SYNCER: Rc<Syncer> = Rc::new(Syncer {
        running: Cell::new(false),
        after: RefCell::new(Vec::new()),
        watchers: RefCell::new(Vec::new()),
        last: RefCell::new(None),
        timer: RefCell::new(None),
        awake: RefCell::new(None),
    });
}

/// The shell's one syncer.
pub fn syncer() -> Rc<Syncer> {
    SYNCER.with(Rc::clone)
}

impl Syncer {
    /// A pass is running.
    pub fn running(&self) -> bool {
        self.running.get()
    }

    /// How the last pass ended, if one ran since the shell started.
    pub fn last(&self) -> Option<Outcome> {
        self.last.borrow().clone()
    }

    /// Call `f` when a pass starts or ends.
    pub fn watch(&self, f: Rc<dyn Fn()>) {
        self.watchers.borrow_mut().push(f);
    }

    fn tell(&self) {
        let watchers: Vec<_> = self.watchers.borrow().clone();
        for w in watchers {
            w();
        }
    }

    /// Sync now, if an account is signed in and sync is on. `then` is called when the pass
    /// ends, or at once when there is nothing to do; a pass already running is joined, not
    /// started again. Returns whether a pass runs.
    pub fn run(self: &Rc<Self>, then: Option<Box<dyn FnOnce()>>) -> bool {
        if let Some(f) = then {
            if self.running.get() {
                self.after.borrow_mut().push(f);
                return true;
            }
            if !Account::load().active() {
                f();
                return false;
            }
            self.after.borrow_mut().push(f);
        }
        if self.running.get() {
            return true;
        }
        let account = Account::load();
        if !account.active() {
            return false;
        }
        self.running.set(true);
        self.tell();
        // The book on screen: what was read so far goes in this pass (D91).
        crate::reading::cut();
        let offset = local_utc_offset_minutes();
        let journal = crate::sleep::journal_request();
        let me = Rc::clone(self);
        glib::MainContext::default().spawn_local(async move {
            let mut acct = account;
            let result = gio::spawn_blocking(move || {
                let mut lib =
                    Library::open_default().map_err(|e| SyncError::Local(e.to_string()))?;
                let mut log = ReadingLog::open_default().ok();
                let opts = SyncOptions {
                    utc_offset_minutes: offset,
                    notes_root: None,
                    state_file: None,
                    sleep_journal: journal,
                };
                let report = sync_all(&mut acct, &mut lib, log.as_mut(), &opts)?;
                // Keep what changed in the file since the pass started (Settings, the reader),
                // with this pass's time.
                let mut fresh = Account::load();
                fresh.last_sync = acct.last_sync;
                fresh.extended = acct.extended;
                let _ = fresh.save();
                Ok::<SyncReport, SyncError>(report)
            })
            .await
            .unwrap_or(Err(SyncError::Offline));
            *me.last.borrow_mut() = Some(match result {
                Ok(r) => Outcome::Done(r),
                Err(e) => Outcome::Failed(e),
            });
            me.running.set(false);
            me.schedule();
            let after: Vec<_> = me.after.borrow_mut().drain(..).collect();
            for f in after {
                f();
            }
            me.tell();
        });
        true
    }

    /// Sync by itself every so often, as Settings > Accounts says, while `awake` is true.
    pub fn start_timer(self: &Rc<Self>, awake: Rc<dyn Fn() -> bool>) {
        *self.awake.borrow_mut() = Some(awake);
        self.schedule();
    }

    /// Set the timer for the next pass by itself, after the settings change, a pass ends or
    /// the device wakes (the timer does not count time asleep).
    pub fn schedule(self: &Rc<Self>) {
        if let Some(id) = self.timer.borrow_mut().take() {
            id.remove();
        }
        if self.awake.borrow().is_none() {
            return;
        }
        let a = Account::load();
        if !a.active() || a.every == 0 {
            return;
        }
        let since = a.last_sync.map_or(i64::MAX, |t| now().saturating_sub(t));
        let wait = (i64::from(a.every) * 60).saturating_sub(since).max(0);
        let wait = Duration::from_secs(u64::try_from(wait).unwrap_or(0)).max(SOONEST);
        let me = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(wait, move || {
            let Some(me) = me.upgrade() else { return };
            me.timer.borrow_mut().take();
            let awake = me.awake.borrow().clone().is_some_and(|f| f());
            if awake && !me.running.get() && Account::load().due(now()) && me.run(None) {
                return;
            }
            me.schedule();
        });
        *self.timer.borrow_mut() = Some(id);
    }
}

/// Seconds since 1970.
fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// The local time's distance from UTC, in minutes.
pub fn local_utc_offset_minutes() -> i32 {
    glib::DateTime::now_local()
        .ok()
        .and_then(|d| i32::try_from(d.utc_offset().0 / 60_000_000).ok())
        .unwrap_or(0)
}
