// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Backup (docs/24, D110): what a backup of the person would hold, making one into a
//! folder they choose, bringing one back, and moving to another device. The work is in the
//! `koreink_backup` crate; this page shows it.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk4::gio;
use gtk4::prelude::*;
use koreink_backup::{
    Contents, MakeError, Options, Part, Places, Plan, Progress, ReadError, Restored, SignIn,
};
use koreink_text::{Text, tr};

use super::{PickFor, Screen, SettingsTab};
use crate::ui::{Group, Ui};

/// Where the Backup page stands.
#[derive(Debug, Clone, Default)]
pub(super) enum State {
    /// Showing what a backup would hold.
    #[default]
    Idle,
    /// Making a backup at this file.
    Making(PathBuf, Progress),
    /// Made: the file, and the sign-ins that stay behind.
    Made(PathBuf, Vec<SignIn>),
    /// Making stopped or failed.
    MakeFailed(MakeFailure),
    /// Reading and checking a backup that was chosen.
    Checking(PathBuf, Progress),
    /// Checked: what it holds.
    Ready(PathBuf, Box<Contents>),
    /// It cannot be brought back.
    Refused(PathBuf, Problem),
    /// Being brought back.
    Restoring(Progress),
    /// Brought back.
    Restored(Box<Restored>),
    /// Bringing back stopped; with the folder where replaced files are when some were already
    /// put in place.
    RestoreFailed(Problem, Option<PathBuf>),
}

/// Why making a backup did not finish, as the page says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum MakeFailure {
    NoRoom(u64, u64),
    Unwritable,
    Unreadable(String),
    Stopped,
}

/// Why a backup cannot be brought back, as the page says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Problem {
    Unreadable,
    NotABackup,
    Newer,
    Damaged,
    NoRoom(u64, u64),
    Unwritable,
    Stopped,
}

impl From<&ReadError> for Problem {
    fn from(e: &ReadError) -> Problem {
        match e {
            ReadError::Unreadable(_) => Problem::Unreadable,
            ReadError::NotABackup => Problem::NotABackup,
            ReadError::Newer => Problem::Newer,
            ReadError::Damaged => Problem::Damaged,
            ReadError::NoRoom { needed, free } => Problem::NoRoom(*needed, *free),
            ReadError::Unwritable(_) | ReadError::Partly(..) => Problem::Unwritable,
            ReadError::Stopped => Problem::Stopped,
        }
    }
}

/// The page's state, the plan of what a backup would hold, and the person's choice.
#[derive(Debug, Default)]
pub(super) struct Backup {
    pub(super) state: State,
    plan: Option<std::sync::Arc<Plan>>,
    looking: bool,
    without_books: bool,
}

impl SettingsTab {
    /// The value of the Backup row: when the last one was made.
    pub(super) fn backup_words(&self) -> String {
        let t = &self.text;
        crate::settings::path()
            .and_then(|p| crate::settings::backup_made(&p))
            .and_then(local_date)
            .map(|d| tr!(t, "shell-backup-last", date = d))
            .unwrap_or_else(|| tr!(t, "shell-backup-never"))
    }

    /// The page opens: look again at what a backup would hold, unless work is under way.
    pub(super) fn forget_backup_plan(&self) {
        let mut b = self.backup.borrow_mut();
        if matches!(
            b.state,
            State::Making(..) | State::Checking(..) | State::Restoring(_)
        ) {
            return;
        }
        b.plan = None;
        b.state = State::Idle;
    }

    fn look_at_backup(self: &Rc<Self>) {
        if self.backup.borrow().looking {
            return;
        }
        let Some(places) = Places::from_env() else {
            return;
        };
        self.backup.borrow_mut().looking = true;
        let me = Rc::clone(self);
        gtk4::glib::MainContext::default().spawn_local(async move {
            let plan = gio::spawn_blocking(move || koreink_backup::plan(&places))
                .await
                .ok();
            {
                let mut b = me.backup.borrow_mut();
                b.looking = false;
                b.plan = plan.map(std::sync::Arc::new);
            }
            if me.showing(Screen::Backup) {
                me.redraw();
            }
        });
    }

    fn backup_options(&self) -> Options {
        Options {
            books: !self.backup.borrow().without_books,
        }
    }

    /// Redraw while work goes on, at most every 2 seconds (docs/08), only while it changes.
    fn watch_backup(self: &Rc<Self>, progress: Progress) {
        let me = Rc::clone(self);
        let mut shown = 0u8;
        gtk4::glib::timeout_add_seconds_local(2, move || {
            let busy = matches!(
                me.backup.borrow().state,
                State::Making(..) | State::Checking(..) | State::Restoring(_)
            );
            if !busy {
                return gtk4::glib::ControlFlow::Break;
            }
            let now = progress.percent();
            if now != shown && me.showing(Screen::Backup) {
                shown = now;
                me.redraw();
            }
            gtk4::glib::ControlFlow::Continue
        });
    }

    /// A folder was chosen for a new backup: make it there.
    pub(super) fn backup_folder_chosen(self: &Rc<Self>, dir: PathBuf) {
        self.stack
            .borrow_mut()
            .retain(|s| !matches!(s, Screen::Pick { .. }));
        let (Some(places), Some(plan)) = (Places::from_env(), self.backup.borrow().plan.clone())
        else {
            self.redraw();
            return;
        };
        let person = my_name();
        let date = local_date(koreink_backup::now()).unwrap_or_default();
        let to = koreink_backup::file_name(&dir, &format!("{person} {date}")); // text-check: not for people (a file name)
        let progress = Progress::default();
        let options = self.backup_options();
        self.backup.borrow_mut().state = State::Making(to.clone(), progress.clone());
        self.tell_updating(true);
        self.redraw();
        self.watch_backup(progress.clone());
        let me = Rc::clone(self);
        gtk4::glib::MainContext::default().spawn_local(async move {
            let file = to.clone();
            let p = progress.clone();
            let got = gio::spawn_blocking(move || {
                koreink_backup::make(&plan, &options, &places, &person, &file, &p)
                    .map(|()| plan.sign_in_again.clone())
            })
            .await
            .unwrap_or(Err(MakeError::Stopped));
            me.tell_updating(false);
            me.backup.borrow_mut().state = match got {
                Ok(sign_in) => {
                    if let Some(p) = crate::settings::path() {
                        let _ = crate::settings::save_backup_made(&p, koreink_backup::now());
                    }
                    State::Made(to, sign_in)
                }
                Err(e) => State::MakeFailed(match e {
                    MakeError::NoRoom { needed, free } => MakeFailure::NoRoom(needed, free),
                    MakeError::Unwritable(_) => MakeFailure::Unwritable,
                    MakeError::Unreadable(p) => MakeFailure::Unreadable(super::shown_path(&p)),
                    MakeError::Stopped => MakeFailure::Stopped,
                }),
            };
            me.redraw();
        });
    }

    /// A backup file was chosen: back to the page, and check it.
    pub(super) fn backup_file_chosen(self: &Rc<Self>, file: PathBuf) {
        self.stack
            .borrow_mut()
            .retain(|s| !matches!(s, Screen::Pick { .. }));
        let Some(places) = Places::from_env() else {
            return;
        };
        let progress = Progress::default();
        self.backup.borrow_mut().state = State::Checking(file.clone(), progress.clone());
        self.tell_updating(true);
        self.redraw();
        self.watch_backup(progress.clone());
        let me = Rc::clone(self);
        gtk4::glib::MainContext::default().spawn_local(async move {
            let f = file.clone();
            let got = gio::spawn_blocking(move || {
                koreink_backup::check(&f, &places, &progress).map_err(|e| Problem::from(&e))
            })
            .await
            .unwrap_or(Err(Problem::Unreadable));
            me.tell_updating(false);
            let still = matches!(&me.backup.borrow().state, State::Checking(p, _) if *p == file);
            if still {
                me.backup.borrow_mut().state = match got {
                    Ok(c) => State::Ready(file, Box::new(c)),
                    Err(p) => State::Refused(file, p),
                };
                me.redraw();
            }
        });
    }

    fn bring_back(self: &Rc<Self>, file: PathBuf) {
        let Some(places) = Places::from_env() else {
            return;
        };
        let progress = Progress::default();
        self.backup.borrow_mut().state = State::Restoring(progress.clone());
        self.tell_updating(true);
        self.redraw();
        self.watch_backup(progress.clone());
        let me = Rc::clone(self);
        gtk4::glib::MainContext::default().spawn_local(async move {
            let got =
                gio::spawn_blocking(move || koreink_backup::restore(&file, &places, &progress))
                    .await
                    .unwrap_or(Err(ReadError::Stopped));
            me.tell_updating(false);
            me.backup.borrow_mut().state = match got {
                Ok(r) => State::Restored(Box::new(r)),
                Err(ReadError::Partly(kept, _)) => {
                    State::RestoreFailed(Problem::Unwritable, Some(kept))
                }
                Err(e) => State::RestoreFailed(Problem::from(&e), None),
            };
            me.redraw();
        });
    }

    fn pick_for(self: &Rc<Self>, purpose: PickFor) {
        self.open(Screen::Pick {
            dir: None,
            page: 1,
            purpose,
        });
    }

    pub(super) fn backup_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, height: i32) {
        let t = &self.text;
        let title = self.title_row(ui, &tr!(t, "shell-backup-title"));
        let state = self.backup.borrow().state.clone();
        if matches!(state, State::Restoring(_)) {
            // Nothing leaves this page while files are put in place.
            if let Some(back) = title.first_child() {
                back.set_sensitive(false);
            }
        }
        page.append(&title);
        match state {
            State::Idle => self.backup_idle(ui, page, height),
            State::Making(to, progress) => {
                page.append(&self.backup_file_line(ui, &to));
                page.append(&ui.progress(&tr!(
                    t,
                    "shell-backup-making",
                    percent = u32::from(progress.percent())
                )));
                let stop = ui.button(&tr!(t, "shell-backup-stop"), false);
                stop.connect_clicked(move |_| progress.stop());
                page.append(&stop);
            }
            State::Made(file, sign_in) => {
                page.append(&self.para(
                    ui,
                    &tr!(
                        t,
                        "shell-backup-made",
                        file = super::file_name(&file),
                        folder = file.parent().map(super::shown_path).unwrap_or_default()
                    ),
                ));
                self.sign_in_part(ui, page, &sign_in, tr!(t, "shell-backup-sign-in-later"));
                page.append(&self.para(ui, &tr!(t, "shell-backup-keep-safe")));
                page.append(&self.backup_done_button(ui));
            }
            State::MakeFailed(f) => {
                let words = match f {
                    MakeFailure::NoRoom(needed, free) => tr!(
                        t,
                        "shell-backup-no-room",
                        needed = size_words(t, needed),
                        free = size_words(t, free)
                    ),
                    MakeFailure::Unwritable => tr!(t, "shell-backup-unwritable"),
                    MakeFailure::Unreadable(p) => tr!(t, "shell-backup-unreadable", file = p),
                    MakeFailure::Stopped => tr!(t, "shell-backup-stopped"),
                };
                page.append(&self.para(ui, &words));
                page.append(&self.backup_done_button(ui));
            }
            State::Checking(file, progress) => {
                page.append(&self.backup_file_line(ui, &file));
                page.append(&ui.progress(&tr!(
                    t,
                    "shell-backup-checking",
                    percent = u32::from(progress.percent())
                )));
                let stop = ui.button(&tr!(t, "shell-backup-stop"), false);
                let me = Rc::clone(self);
                stop.connect_clicked(move |_| {
                    progress.stop();
                    me.backup.borrow_mut().state = State::Idle;
                    me.redraw();
                });
                page.append(&stop);
            }
            State::Ready(file, contents) => self.backup_ready(ui, page, &file, &contents),
            State::Refused(file, problem) => {
                page.append(&self.backup_file_line(ui, &file));
                page.append(&self.para(ui, &problem_words(t, &problem)));
                page.append(&self.para(ui, &tr!(t, "shell-backup-nothing-changed")));
                let other = ui.button(&tr!(t, "shell-backup-choose-other"), true);
                let me = Rc::clone(self);
                other.connect_clicked(move |_| me.pick_for(PickFor::Backup));
                page.append(&other);
            }
            State::Restoring(progress) => {
                page.append(&ui.progress(&tr!(
                    t,
                    "shell-backup-restoring",
                    percent = u32::from(progress.percent())
                )));
            }
            State::Restored(r) => {
                let (books, _) = r.sizes.of(Part::Books);
                page.append(&self.para(
                    ui,
                    &tr!(
                        t,
                        "shell-backup-restored",
                        person = r.manifest.person.clone(),
                        books = books
                    ),
                ));
                if r.kept.is_some() {
                    page.append(&self.para(ui, &tr!(t, "shell-backup-kept-aside")));
                }
                self.sign_in_part(
                    ui,
                    page,
                    &r.sign_in_again,
                    tr!(t, "shell-backup-sign-in-now"),
                );
                page.append(&self.para(ui, &tr!(t, "shell-backup-start-again-words")));
                let again = ui.button(&tr!(t, "shell-update-start-again"), true);
                let me = Rc::clone(self);
                again.connect_clicked(move |_| {
                    let e = crate::shell::start_again();
                    me.note.replace(Some(tr!(
                        me.text,
                        "shell-not-saved",
                        reason = e.to_string()
                    )));
                    me.redraw();
                });
                page.append(&again);
            }
            State::RestoreFailed(problem, kept) => {
                page.append(&self.para(ui, &problem_words(t, &problem)));
                let after = if kept.is_some() {
                    tr!(t, "shell-backup-partly")
                } else {
                    tr!(t, "shell-backup-nothing-changed")
                };
                page.append(&self.para(ui, &after));
                page.append(&self.backup_done_button(ui));
            }
        }
    }

    /// What a backup would hold, the choice of book files, what is left out, the two buttons
    /// and moving to another device.
    fn backup_idle(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, height: i32) {
        let t = &self.text;
        let plan = self.backup.borrow().plan.clone();
        let Some(plan) = plan else {
            self.look_at_backup();
            page.append(&self.para(ui, &tr!(t, "shell-backup-words")));
            page.append(&ui.progress(&tr!(t, "shell-backup-looking")));
            return;
        };
        let options = self.backup_options();
        let mut parts: Vec<gtk4::Widget> = Vec::new();
        parts.push(self.para(ui, &tr!(t, "shell-backup-words")).upcast());
        let make = ui.button(&tr!(t, "shell-backup-make"), true);
        let me = Rc::clone(self);
        make.connect_clicked(move |_| me.pick_for(PickFor::BackupFolder));
        parts.push(make.upcast());
        let restore = ui.button(&tr!(t, "shell-backup-bring-back"), false);
        let me = Rc::clone(self);
        restore.connect_clicked(move |_| me.pick_for(PickFor::Backup));
        parts.push(restore.upcast());
        let mut rows: Vec<gtk4::Widget> = Vec::new();
        for p in Part::ALL {
            let (files, bytes) = plan.sizes.of(p);
            if files == 0 || (p == Part::Books && !options.books) {
                continue;
            }
            let value = tr!(
                t,
                "shell-backup-part-size",
                files = files,
                size = size_words(t, bytes)
            );
            rows.push(ui.row(&part_name(t, p), &value, false).upcast());
        }
        let switch = ui.switch_row(&tr!(t, "shell-backup-include-books"), options.books);
        if let Some(b) = switch
            .last_child()
            .and_then(|w| w.downcast::<gtk4::ToggleButton>().ok())
        {
            let me = Rc::clone(self);
            b.connect_toggled(move |b| {
                me.backup.borrow_mut().without_books = !b.is_active();
                me.redraw();
            });
        }
        rows.push(switch.upcast());
        rows.push(
            ui.row(
                &tr!(t, "shell-backup-size"),
                &size_words(t, plan.bytes(&options)),
                false,
            )
            .upcast(),
        );
        parts.push(
            ui.list(vec![Group {
                heading: Some(tr!(t, "shell-backup-holds")),
                rows,
            }])
            .upcast(),
        );
        parts.push(
            ui.heading(&tr!(t, "shell-backup-left-out-heading"))
                .upcast(),
        );
        parts.push(self.para(ui, &tr!(t, "shell-backup-left-out")).upcast());
        if !plan.folders_left_out.is_empty() {
            let folders: Vec<String> = plan
                .folders_left_out
                .iter()
                .map(|f| super::shown_path(f))
                .collect();
            parts.push(
                self.para(
                    ui,
                    &tr!(
                        t,
                        "shell-backup-folders-left-out",
                        folders = folders.join(", ")
                    ),
                )
                .upcast(),
            );
        }
        parts.push(ui.heading(&tr!(t, "shell-backup-moving-heading")).upcast());
        parts.push(self.para(ui, &tr!(t, "shell-backup-moving")).upcast());
        let me = Rc::clone(self);
        let go: Rc<dyn Fn(u32)> = Rc::new(move |n| {
            me.sub_page.set(n);
            me.redraw();
        });
        self.paged(ui, page, parts, height, &self.sub_page, go);
    }

    fn backup_ready(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, file: &Path, c: &Contents) {
        let t = &self.text;
        page.append(&self.backup_file_line(ui, file));
        page.append(&self.para(ui, &whose_words(t, &c.manifest)));
        let mut rows: Vec<gtk4::Widget> = Vec::new();
        for p in Part::ALL {
            let (files, bytes) = c.sizes.of(p);
            if files == 0 {
                continue;
            }
            let value = tr!(
                t,
                "shell-backup-part-size",
                files = files,
                size = size_words(t, bytes)
            );
            rows.push(ui.row(&part_name(t, p), &value, false).upcast());
        }
        if c.books_here > 0 {
            rows.push(
                ui.row(
                    &tr!(t, "shell-backup-books-here"),
                    &c.books_here.to_string(),
                    false,
                )
                .upcast(),
            );
        }
        rows.push(
            ui.row(
                &tr!(t, "shell-backup-needs"),
                &size_words(t, c.needs),
                false,
            )
            .upcast(),
        );
        page.append(&ui.list(vec![Group {
            heading: None,
            rows,
        }]));
        if !c.manifest.books {
            page.append(&self.para(ui, &tr!(t, "shell-backup-no-book-files")));
        }
        page.append(&self.para(ui, &tr!(t, "shell-backup-what-happens")));
        let go = ui.button(&tr!(t, "shell-backup-bring-back-now"), true);
        let me = Rc::clone(self);
        let f = file.to_path_buf();
        go.connect_clicked(move |_| me.bring_back(f.clone()));
        page.append(&go);
        let other = ui.button(&tr!(t, "shell-backup-choose-other"), false);
        let me = Rc::clone(self);
        other.connect_clicked(move |_| me.pick_for(PickFor::Backup));
        page.append(&other);
    }

    /// The sign-ins to give again, as a list under `heading`.
    fn sign_in_part(&self, ui: &Ui, page: &gtk4::Box, list: &[SignIn], heading: String) {
        if list.is_empty() {
            return;
        }
        let t = &self.text;
        let rows = list
            .iter()
            .map(|s| {
                let (name, what) = match s {
                    SignIn::Catalog(n) => (n.clone(), tr!(t, "shell-backup-sign-in-catalog")),
                    SignIn::Sync(server) => (server.clone(), tr!(t, "shell-backup-sign-in-sync")),
                    SignIn::Plugin(id) => (
                        crate::sources::find(id)
                            .map_or_else(|| id.clone(), |(m, _)| self.plugin_name(&m)),
                        tr!(t, "shell-backup-sign-in-plugin"),
                    ),
                };
                ui.row(&name, &what, false).upcast()
            })
            .collect();
        page.append(&ui.list(vec![Group {
            heading: Some(heading),
            rows,
        }]));
    }

    fn backup_done_button(self: &Rc<Self>, ui: &Ui) -> gtk4::Button {
        let b = ui.button(&tr!(self.text, "shell-backup-done"), false);
        let me = Rc::clone(self);
        b.connect_clicked(move |_| {
            me.forget_backup_plan();
            me.redraw();
        });
        b
    }

    fn backup_file_line(&self, ui: &Ui, p: &Path) -> gtk4::Label {
        let line = ui.text_label(&super::shown_path(p));
        line.set_ellipsize(gtk4::pango::EllipsizeMode::Start);
        line
    }
}

/// Backup files inside `dir`, sorted by name.
pub(super) fn backup_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| koreink_backup::looks_like_backup(&e.file_name().to_string_lossy()))
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    out.sort_by_key(|p| gtk4::glib::CollationKey::from(super::file_name(p).as_str()));
    out
}

fn part_name(t: &Text, p: Part) -> String {
    match p {
        Part::Books => tr!(t, "shell-backup-part-books"),
        Part::Notes => tr!(t, "shell-backup-part-notes"),
        Part::Library => tr!(t, "shell-backup-part-library"),
        Part::Settings => tr!(t, "shell-backup-part-settings"),
        Part::Sources => tr!(t, "shell-backup-part-sources"),
        Part::Dictionaries => tr!(t, "shell-backup-part-dictionaries"),
    }
}

fn problem_words(t: &Text, p: &Problem) -> String {
    match p {
        Problem::Unreadable => tr!(t, "shell-backup-cannot-read"),
        Problem::NotABackup => tr!(t, "shell-backup-not-a-backup"),
        Problem::Newer => tr!(t, "shell-backup-newer"),
        Problem::Damaged => tr!(t, "shell-backup-damaged"),
        Problem::NoRoom(needed, free) => tr!(
            t,
            "shell-backup-no-room",
            needed = size_words(t, *needed),
            free = size_words(t, *free)
        ),
        Problem::Unwritable => tr!(t, "shell-backup-cannot-write"),
        Problem::Stopped => tr!(t, "shell-backup-stopped"),
    }
}

/// The person's name as the Users page shows it.
fn my_name() -> String {
    let me = crate::people::me();
    crate::people::people()
        .into_iter()
        .find(|p| p.user == me)
        .map_or(me, |p| p.name)
}

/// A day as `2026-12-31`, in local time: sorts well and reads the same in every language.
fn local_date(secs: i64) -> Option<String> {
    let d = gtk4::glib::DateTime::from_unix_local(secs).ok()?;
    // text-check: not for people (date format pattern)
    d.format("%Y-%m-%d").ok().map(|s| s.to_string())
}

/// Backups on memory cards and USB drives, and in the home folder: in each place's top folder
/// and the folders just inside it. Newest first, at most 50. For first start, which has no
/// picker (docs/24).
pub(crate) fn found_backups() -> Vec<PathBuf> {
    let mut places: Vec<PathBuf> = std::env::var_os("HOME")
        .map(PathBuf::from)
        .into_iter()
        .collect();
    for root in ["/media", "/mnt"] {
        places.extend(subfolders(Path::new(root)));
    }
    for user in subfolders(Path::new("/run/media")) {
        places.extend(subfolders(&user));
    }
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for place in places {
        for dir in std::iter::once(place.clone()).chain(subfolders(&place)) {
            for f in backup_files(&dir) {
                let when = std::fs::metadata(&f)
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::UNIX_EPOCH);
                if !found.iter().any(|(_, p)| *p == f) {
                    found.push((when, f));
                }
            }
        }
    }
    found.sort_by_key(|(when, _)| std::cmp::Reverse(*when));
    found.into_iter().take(50).map(|(_, p)| p).collect()
}

fn subfolders(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect()
        })
        .unwrap_or_default()
}

/// Words for why a backup cannot be brought back, for first start too.
pub(crate) fn read_error_words(t: &Text, e: &ReadError) -> String {
    problem_words(t, &Problem::from(e))
}

/// "Erez's backup, made 2026-12-31."
pub(crate) fn whose_words(t: &Text, m: &koreink_backup::Manifest) -> String {
    tr!(
        t,
        "shell-backup-whose",
        person = m.person.clone(),
        date = local_date(m.made).unwrap_or_default()
    )
}

/// A size as the Settings pages say it, with anything under 1 MB shown as 1 MB, as on the
/// Dictionaries page.
fn size_words(t: &Text, bytes: u64) -> String {
    super::size_words(t, if bytes > 0 { bytes.max(1_000_000) } else { 0 })
}
