// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Library tab (docs/19, `Library*.png`, `SeriesBooks.png`, `BookDetails.png`,
//! `AddToCollection.png`): every book, in five views (Title, Author, Series, Collections and
//! Opened), each in pages that fit the screen. A tap opens a book; pressing and holding one opens
//! its details, with its series, collections and status. Search covers title, author, series and
//! collection names. Details can be edited for one book, and several chosen books given a series,
//! an author, a collection or a status at once (`library/edit.rs`, docs/19, D133).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use koreink_library::{
    Book, Collection, Edits, Field, Group, Library, ReadingLog, Removed, Status, by_author,
    by_opened, by_series, by_title, now, removed_store,
};
use koreink_text::{Text, tr};

use crate::books::open_book;
use crate::library_prefs::{Only, Prefs, SORTS, Sort, present};
use crate::sources;
use crate::stats::{self, Period};
use crate::ui::{Choice, Footer, Ui};

mod edit;
use edit::{Draft, NameFor};

/// The five views.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// All books by title.
    Title,
    /// Authors, then their books.
    Author,
    /// Series, then their books.
    Series,
    /// The person's collections.
    Collections,
    /// Last opened first.
    Opened,
}

const VIEWS: [View; 5] = [
    View::Title,
    View::Author,
    View::Series,
    View::Collections,
    View::Opened,
];

/// A page below the views.
#[derive(Debug, Clone, PartialEq)]
enum Screen {
    /// One author's books; `None` is No author.
    Author { sort: Option<String>, page: u32 },
    /// One series; `None` is Not in a series.
    Series { name: Option<String>, page: u32 },
    /// One collection's books.
    Collection { id: i64, page: u32 },
    /// A book's details.
    Book { fp: String },
    /// The collections a book is in.
    BookCollections { fp: String },
    /// The status of one book or several chosen ones.
    Status { fps: Vec<String> },
    /// Readers that can open a book.
    OpenWith { fp: String },
    /// Making a collection, over the page below; the book, if any, goes into it.
    NewCollection { fps: Vec<String> },
    /// Search.
    Search { query: String, page: u32 },
    /// Sort and filter.
    Sort,
    /// One of Show only's choices.
    Only { what: Filter },
    /// A question before removing or deleting a book, over the page below.
    Ask { what: Ask, fp: String },
    /// Reading stats (docs/10), for a period, with the bar tapped last, if any.
    Stats { period: Period, bar: Option<usize> },
    /// Edit details of one book (`EditBook.png`).
    Edit { fp: String },
    /// The language of the book being edited, from a list.
    EditLanguage,
    /// A picture on the device for the cover of the book being edited.
    PickCover { page: u32 },
    /// Choosing books, to change several at once; with a series, to add them to it.
    Choose { page: u32, series: Option<String> },
    /// What to do with the chosen books.
    Chosen,
    /// Typing a series or an author for the chosen books, or a new name for a series.
    Name { what: NameFor },
    /// The collection to add the chosen books to.
    ChosenCollection,
}

/// The three Show only choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Filter {
    Status,
    Format,
    Language,
}

/// A question that needs a yes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ask {
    /// Remove the book from the device, kept for 30 days.
    Remove,
    /// Delete a removed book now.
    Delete,
}

/// What the tab shows, read from the library database.
#[derive(Debug, Clone, Default)]
struct Data {
    books: Vec<Book>,
    collections: Vec<Collection>,
    members: HashMap<String, Vec<i64>>,
    prefs: Prefs,
    removed: Vec<Removed>,
    /// Removed books whose KOReader notes are still beside where they were.
    removed_with_notes: Vec<String>,
    /// The reader is signed in to a sync server that can forget a book (CrossPoint Sync).
    sync_can_forget: bool,
    /// Reading stats for each period, in the order of `Period::ALL`.
    stats: Vec<stats::PeriodStats>,
    /// Seconds read on every device, by book (`ReadingLog::time_read`).
    time_read: HashMap<String, i64>,
    /// The books with edited details: the fields edited, and the book's own details.
    edited: HashMap<String, (std::collections::BTreeSet<Field>, Book)>,
}

impl Data {
    fn book(&self, fp: &str) -> Option<&Book> {
        self.books.iter().find(|b| b.fingerprint == fp).or_else(|| {
            self.removed
                .iter()
                .map(|r| &r.book)
                .find(|b| b.fingerprint == fp)
        })
    }

    /// The books that pass the filters.
    fn shown(&self) -> Vec<Book> {
        self.prefs.filter(self.books.clone())
    }
}

/// A change to the database, made on a worker thread.
#[derive(Debug, Clone)]
enum Change {
    Status(Vec<String>, Status),
    /// Put books in a collection.
    InCollectionMany(i64, Vec<String>),
    /// Keep edits for books, and the picture at the path as the cover of the first one.
    Edit(Vec<String>, Edits, Option<PathBuf>),
    /// Use the book's own details again, all of them.
    UseOwn(String),
    /// Rename a series for all its books.
    RenameSeries(String, String),
    InCollection(i64, String, bool),
    NewCollection(String, Vec<String>),
    Prefs(Prefs),
    Remove(String),
    BringBack(String),
    /// Delete a removed book now, and its KOReader notes and its place on the sync server when
    /// the person ticked those.
    Delete(String, bool, bool),
}

/// Sort key in the person's language.
fn key(s: &str) -> glib::CollationKey {
    glib::CollationKey::from(s)
}

fn status_name(text: &Text, s: Status) -> String {
    match s {
        Status::NotStarted => tr!(text, "shell-status-not-started"),
        Status::Reading => tr!(text, "shell-status-reading"),
        Status::Paused => tr!(text, "shell-status-paused"),
        Status::Finished => tr!(text, "shell-status-finished"),
        Status::DidNotFinish => tr!(text, "shell-status-did-not-finish"),
    }
}

const STATUSES: [Status; 5] = [
    Status::NotStarted,
    Status::Reading,
    Status::Paused,
    Status::Finished,
    Status::DidNotFinish,
];

/// A language as shown in Show only: its code, such as `en`, as the book gives it.
fn language_name(code: &str) -> String {
    code.to_owned()
}

/// A series number as people write it: 2, or 1.5.
fn number_text(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{n:.0}") // text-check: not for people (a number)
    } else {
        format!("{n}") // text-check: not for people (a number)
    }
}

/// The shown name of an author, from a book that has them, for their sort name.
fn author_name(books: &[Book], sort: &str) -> String {
    books
        .iter()
        .find_map(|b| {
            b.author_sort
                .iter()
                .position(|s| s == sort)
                .and_then(|i| b.authors.get(i))
        })
        .cloned()
        .unwrap_or_else(|| sort.to_owned())
}

/// Books whose title, author, series or collection names contain every word of `query`, any case.
fn search(data: &Data, query: &str) -> Vec<Book> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let names: HashMap<i64, &str> = data
        .collections
        .iter()
        .map(|c| (c.id, c.name.as_str()))
        .collect();
    let found = data
        .books
        .iter()
        .filter(|b| {
            let mut hay = format!("{} {}", b.title, b.authors.join(" ")); // text-check: not for people (search text)
            if let Some((s, _)) = &b.series {
                hay.push(' ');
                hay.push_str(s);
            }
            for c in data.members.get(&b.fingerprint).into_iter().flatten() {
                if let Some(n) = names.get(c) {
                    hay.push(' ');
                    hay.push_str(n);
                }
            }
            let hay = hay.to_lowercase();
            words.iter().all(|w| hay.contains(w.as_str()))
        })
        .cloned()
        .collect();
    by_title(found, key)
}

/// The Library tab.
pub struct LibraryTab {
    text: Rc<Text>,
    folders: RefCell<Vec<PathBuf>>,
    view: Cell<View>,
    page: Cell<u32>,
    stack: RefCell<Vec<Screen>>,
    data: RefCell<Option<Data>>,
    busy: Cell<bool>,
    again: Cell<bool>,
    typed: RefCell<String>,
    /// The book just removed, with its title, for the Undo line.
    note: RefCell<Option<(String, String)>>,
    /// A line shown once on the removed books page, such as a sync server that did not answer.
    said: RefCell<Option<String>>,
    /// Book lists as a list instead of covers, from Sort and filter.
    list: Cell<bool>,
    /// What is typed on the Edit details page, kept across redraws.
    draft: RefCell<Option<Draft>>,
    /// The books chosen to change at once.
    chosen: RefCell<Vec<String>>,
    redraw: RefCell<Option<Rc<dyn Fn()>>>,
    /// Where Back from the last page goes when it was opened from another tab, such as Reading
    /// stats from Books or Settings.
    return_to: RefCell<Option<Rc<dyn Fn()>>>,
}

impl std::fmt::Debug for LibraryTab {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LibraryTab")
            .field("view", &self.view)
            .field("stack", &self.stack)
            .finish_non_exhaustive()
    }
}

fn read_data(folders: &[PathBuf]) -> Result<Data, String> {
    let mut lib = Library::open_default().map_err(|e| e.to_string())?;
    lib.scan(folders).map_err(|e| e.to_string())?;
    // Books removed more than 30 days ago are deleted now (docs/19).
    lib.expire_removed(now()).map_err(|e| e.to_string())?;
    let books = lib.all().map_err(|e| e.to_string())?;
    let removed = lib.removed().map_err(|e| e.to_string())?;
    // Reading times: a log that cannot be read leaves the stats empty, not the library.
    let (stats, time_read) = match ReadingLog::open_default() {
        Ok(log) => {
            let time_read = books
                .iter()
                .chain(removed.iter().map(|r| &r.book))
                .filter_map(|b| {
                    log.time_read(&b.fingerprint)
                        .ok()
                        .map(|s| (b.fingerprint.clone(), s))
                })
                .collect();
            (stats::read(&log), time_read)
        }
        Err(_) => (Vec::new(), HashMap::new()),
    };
    let mut edited = HashMap::new();
    for (fp, fields) in lib.all_edited().map_err(|e| e.to_string())? {
        if let Some(own) = lib.original(&fp).map_err(|e| e.to_string())? {
            edited.insert(fp, (fields, own));
        }
    }
    Ok(Data {
        books,
        edited,
        collections: lib.collections().map_err(|e| e.to_string())?,
        members: lib.memberships().map_err(|e| e.to_string())?,
        prefs: Prefs::load(&lib),
        removed_with_notes: lib
            .removed()
            .map_err(|e| e.to_string())?
            .iter()
            .filter(|r| matches!(lib.removed_notes(&r.book.fingerprint), Ok(Some(_))))
            .map(|r| r.book.fingerprint.clone())
            .collect(),
        removed,
        sync_can_forget: sync_can_forget(),
        stats,
        time_read,
    })
}

/// What `apply` says when the sync server did not forget the book, so the page can say so.
const SYNC_NOT_FORGOTTEN: &str = "sync"; // text-check: not for people (a marker)

/// True when the reader is signed in to a sync server that can forget a book: its account file
/// (`~/.config/koreink/reader-sync.conf`) has a key and `extended = true`.
fn sync_can_forget() -> bool {
    let Some(p) =
        crate::settings::path().and_then(|p| p.parent().map(|d| d.join("reader-sync.conf")))
    else {
        return false;
    };
    let Ok(text) = std::fs::read_to_string(p) else {
        return false;
    };
    let value = |key: &str| {
        text.lines()
            .filter_map(|l| l.split_once('='))
            .find(|(k, _)| k.trim() == key)
            .map(|(_, v)| v.trim().to_owned())
            .unwrap_or_default()
    };
    !value("key").is_empty() && value("extended") == "true"
}

fn apply(change: Change) -> Result<(), String> {
    let mut lib = Library::open_default().map_err(|e| e.to_string())?;
    match change {
        Change::Status(fps, s) => {
            let mut log = koreink_library::ReadingLog::open_default().ok();
            fps.iter().try_for_each(|fp| {
                lib.set_status(fp, s).map(|()| {
                    if let Some(log) = log.as_mut() {
                        let _ = log.status(fp, s, now());
                    }
                })
            })
        }
        Change::InCollectionMany(id, fps) => fps
            .iter()
            .try_for_each(|fp| lib.set_in_collection(id, fp, true)),
        Change::Edit(fps, edits, cover) => {
            match lib.edit(&fps, &edits) {
                Ok(Err(e)) => return Err(edit::reason(&e).to_owned()),
                Err(e) => return Err(e.to_string()),
                Ok(Ok(())) => {}
            }
            match (cover, fps.first()) {
                (Some(pic), Some(fp)) => {
                    let bytes = std::fs::read(&pic).map_err(|e| e.to_string())?;
                    match lib.set_cover(fp, &bytes) {
                        Ok(Err(e)) => return Err(edit::reason(&e).to_owned()),
                        Ok(Ok(())) => Ok(()),
                        Err(e) => Err(e),
                    }
                }
                _ => Ok(()),
            }
        }
        Change::UseOwn(fp) => lib.use_own(&fp, None),
        Change::RenameSeries(from, to) => match lib.rename_series(&from, &to) {
            Ok(Err(e)) => return Err(edit::reason(&e).to_owned()),
            Ok(Ok(_)) => Ok(()),
            Err(e) => Err(e),
        },
        Change::InCollection(id, fp, on) => lib.set_in_collection(id, &fp, on),
        Change::NewCollection(name, fps) => match lib.new_collection(&name) {
            Ok(Some(id)) => fps
                .iter()
                .try_for_each(|fp| lib.set_in_collection(id, fp, true)),
            Ok(None) => Ok(()),
            Err(e) => Err(e),
        },
        Change::Prefs(p) => p.save(&mut lib),
        Change::Remove(fp) => lib.remove(&fp, &removed_store()),
        Change::BringBack(fp) => lib.bring_back(&fp).map(|_| ()),
        Change::Delete(fp, notes, sync) => {
            if sync && let Ok(Some(file)) = lib.removed_file(&fp) {
                // The reader keeps the sync account and knows the book's name there (docs/07).
                // Asked before the file goes, since the name comes from the file.
                let ok = std::process::Command::new("koreink-reader") // text-check: not for people (a program)
                    .arg("--forget-from-sync")
                    .arg(&file)
                    .status()
                    .is_ok_and(|s| s.success());
                if !ok {
                    return Err(SYNC_NOT_FORGOTTEN.to_owned());
                }
            }
            lib.delete_removed(&fp, notes)
        }
    }
    .map_err(|e| e.to_string())
}

impl LibraryTab {
    /// The tab, for the book folder.
    pub fn new(text: Rc<Text>) -> Rc<LibraryTab> {
        Rc::new(LibraryTab {
            text,
            folders: RefCell::new(sources::book_folders()),
            view: Cell::new(View::Title),
            page: Cell::new(1),
            stack: RefCell::new(Vec::new()),
            data: RefCell::new(None),
            busy: Cell::new(false),
            again: Cell::new(false),
            typed: RefCell::new(String::new()),
            note: RefCell::new(None),
            said: RefCell::new(None),
            list: Cell::new(false),
            draft: RefCell::new(None),
            chosen: RefCell::new(Vec::new()),
            redraw: RefCell::new(None),
            return_to: RefCell::new(None),
        })
    }

    /// True when a page below the views is shown.
    pub fn deep(&self) -> bool {
        !self.stack.borrow().is_empty()
    }

    /// Back to the views, at the first page.
    pub fn go_home(&self) {
        self.stack.borrow_mut().clear();
        self.page.set(1);
        self.return_to.replace(None);
    }

    /// Reading stats, from the Books tab or Settings; Back from it runs `back_to`.
    pub fn open_stats(self: &Rc<Self>, back_to: Rc<dyn Fn()>) {
        self.go_home();
        self.return_to.replace(Some(back_to));
        self.push(Screen::Stats {
            period: Period::Week,
            bar: None,
        });
        // The times change while reading, so they are read again each time the page opens.
        self.refresh();
        // With reading stats synced, the other devices' time comes down now, and the page shows
        // it once the pass ends (the owner: "Reading stats dont sync both ways from crosspoint").
        let a = koreink_sync::Account::load();
        if a.active() && a.sync_stats {
            let me = Rc::downgrade(self);
            crate::sync_run::syncer().run(Some(Box::new(move || {
                if let Some(me) = me.upgrade()
                    && matches!(me.stack.borrow().last(), Some(Screen::Stats { .. }))
                {
                    me.refresh();
                }
            })));
        }
    }

    /// Show `s` in place of the page on top, such as another period of Reading stats.
    fn replace_top(self: &Rc<Self>, s: Screen) {
        if let Some(top) = self.stack.borrow_mut().last_mut() {
            *top = s;
        }
        self.redraw();
    }

    /// Search over every book, from the Books tab.
    pub fn open_search(self: &Rc<Self>) {
        self.go_home();
        self.push(Screen::Search {
            query: String::new(),
            page: 1,
        });
    }

    /// The details of the book with fingerprint `fp`, from the Books tab.
    pub fn open_details(self: &Rc<Self>, fp: String) {
        self.go_home();
        self.push(Screen::Book { fp });
    }

    fn redraw(&self) {
        let r = self.redraw.borrow().clone();
        if let Some(r) = r {
            r();
        }
    }

    /// Use the book folders as set in Settings now.
    pub fn folders_changed(self: &Rc<Self>) {
        *self.folders.borrow_mut() = sources::book_folders();
        self.refresh();
    }

    /// Read the library again, then redraw.
    pub fn refresh(self: &Rc<Self>) {
        if self.busy.replace(true) {
            self.again.set(true);
            return;
        }
        let folders = self.folders.borrow().clone();
        let me = Rc::clone(self);
        glib::spawn_future_local(async move {
            match gio::spawn_blocking(move || read_data(&folders)).await {
                Ok(Ok(d)) => {
                    me.data.replace(Some(d));
                }
                Ok(Err(reason)) => eprintln!(
                    "{}",
                    tr!(me.text, "shell-books-cannot-read", reason = reason)
                ),
                Err(_) => {}
            }
            me.busy.set(false);
            if me.again.replace(false) {
                me.refresh();
            }
            me.redraw();
        });
    }

    fn change(self: &Rc<Self>, change: Change) {
        let me = Rc::clone(self);
        glib::spawn_future_local(async move {
            if let Ok(Err(reason)) = gio::spawn_blocking(move || apply(change)).await {
                if reason == SYNC_NOT_FORGOTTEN {
                    me.said
                        .replace(Some(tr!(me.text, "shell-library-sync-failed")));
                } else {
                    eprintln!(
                        "{}",
                        tr!(me.text, "shell-library-cannot-change", reason = reason)
                    );
                }
            }
            me.refresh();
        });
    }

    fn push(self: &Rc<Self>, s: Screen) {
        self.note.replace(None);
        if self.stack.borrow().last() != Some(&s) {
            self.stack.borrow_mut().push(s);
        }
        self.redraw();
    }

    fn back(self: &Rc<Self>) {
        self.note.replace(None);
        let left = self.stack.borrow_mut().pop();
        match left {
            Some(Screen::NewCollection { .. } | Screen::Name { .. }) => {
                self.typed.borrow_mut().clear();
            }
            Some(Screen::Edit { .. }) => {
                self.draft.replace(None);
            }
            Some(Screen::Choose { .. }) => {
                self.chosen.borrow_mut().clear();
            }
            _ => {}
        }
        if self.stack.borrow().is_empty() {
            let to = self.return_to.borrow_mut().take();
            if let Some(to) = to {
                to();
                return;
            }
        }
        self.redraw();
    }

    fn set_page(self: &Rc<Self>, page: u32) {
        let mut stack = self.stack.borrow_mut();
        match stack.last_mut() {
            Some(
                Screen::Author { page: p, .. }
                | Screen::Series { page: p, .. }
                | Screen::Collection { page: p, .. }
                | Screen::Search { page: p, .. },
            ) => *p = page,
            _ => self.page.set(page),
        }
        drop(stack);
        self.redraw();
    }

    fn open(self: &Rc<Self>, book: &Book, app: Option<&gio::AppInfo>) {
        let me = Rc::clone(self);
        open_book(&self.text, book, app, move || me.refresh());
    }

    /// A cover in a grid: tap opens the book, press and hold opens its details.
    fn cover(self: &Rc<Self>, ui: &Ui, book: &Book, width: i32) -> gtk4::Button {
        let author = book.authors.join(", ");
        let c = ui.book_cover(book.cover.as_deref(), &book.title, &author, true, width);
        c.set_valign(gtk4::Align::Start);
        let me = Rc::clone(self);
        let b = book.clone();
        c.connect_clicked(move |_| me.open(&b, None));
        let me = Rc::clone(self);
        let fp = book.fingerprint.clone();
        let name = tr!(
            self.text,
            "shell-book-by",
            title = book.title.as_str(),
            author = author.as_str()
        );
        ui.on_hold(
            &c,
            &name,
            Rc::new(move || me.push(Screen::Book { fp: fp.clone() })),
        );
        c
    }

    fn title_row(self: &Rc<Self>, ui: &Ui, title: &str) -> gtk4::Box {
        let row = ui.title_row(title);
        if let Some(back) = row.first_child()
            && let Ok(b) = back.downcast::<gtk4::Button>()
        {
            let me = Rc::clone(self);
            b.connect_clicked(move |_| me.back());
        }
        row
    }

    /// Pages of `items` under what `page` already holds, each item `item_h` tall with `gap`
    /// between, in `height`. Returns the items of page `n` and the footer, when there is more than
    /// one page.
    #[expect(
        clippy::too_many_arguments,
        reason = "one page, laid out from its parts"
    )]
    fn paged<'a, T>(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        items: &'a [T],
        per_row: usize,
        item_h: i32,
        spacing: i32,
        width: i32,
        height: i32,
        n: u32,
    ) -> (&'a [T], Option<gtk4::CenterBox>) {
        let gap = ui.tokens.gap as i32 * 2;
        let used = page.measure(gtk4::Orientation::Vertical, width).1;
        let footer_h = ui
            .footer(Footer { page: 1, pages: 2 })
            .measure(gtk4::Orientation::Vertical, width)
            .1;
        let room = height - used - footer_h - gap * 2;
        let rows =
            usize::try_from(((room + spacing) / (item_h + spacing).max(1)).max(1)).unwrap_or(1);
        let per_page = (rows * per_row.max(1)).max(1);
        let pages = u32::try_from(items.len().div_ceil(per_page).max(1)).unwrap_or(1);
        let n = n.clamp(1, pages);
        let first = usize::try_from(n - 1).unwrap_or(0) * per_page;
        let shown = &items[first.min(items.len())..(first + per_page).min(items.len())];
        if pages < 2 {
            return (shown, None);
        }
        let (footer, prev, next) = ui.footer_parts(Footer { page: n, pages });
        for (button, to) in [
            (prev, n.saturating_sub(1).max(1)),
            (next, (n + 1).min(pages)),
        ] {
            let me = Rc::clone(self);
            button.connect_clicked(move |_| me.set_page(to));
        }
        (shown, Some(footer))
    }

    /// A book as a list row: small cover, title, author. Tap opens it, press and hold opens its
    /// details.
    fn book_row(self: &Rc<Self>, ui: &Ui, book: &Book) -> gtk4::Button {
        let author = book.authors.join(", ");
        let pic = ui.cover_stack(&[book.cover.as_deref()], self.thumb(ui));
        let row = ui.group_row(None, &pic, &book.title, &author, "");
        let me = Rc::clone(self);
        let b = book.clone();
        row.connect_clicked(move |_| me.open(&b, None));
        let me = Rc::clone(self);
        let fp = book.fingerprint.clone();
        let name = if author.is_empty() {
            book.title.clone()
        } else {
            format!("{}, {author}", book.title)
        }; // text-check: not for people (joins shown texts)
        ui.on_hold(
            &row,
            &name,
            Rc::new(move || me.push(Screen::Book { fp: fp.clone() })),
        );
        row
    }

    fn book_grid(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        books: &[Book],
        width: i32,
        height: i32,
        n: u32,
    ) {
        if self.list.get() {
            let rows: Vec<gtk4::Button> = books.iter().map(|b| self.book_row(ui, b)).collect();
            let row_h = rows
                .first()
                .map_or(1, |r| r.measure(gtk4::Orientation::Vertical, width).1)
                .max(1);
            let (shown, footer) = self.paged(
                ui,
                page,
                &rows,
                1,
                row_h,
                0,
                width,
                height - 2 * ui.tokens.border as i32,
                n,
            );
            let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            panel.add_css_class("ki-group");
            panel.set_overflow(gtk4::Overflow::Hidden);
            panel.set_valign(gtk4::Align::Start);
            for r in shown {
                panel.append(r);
            }
            if !shown.is_empty() {
                page.append(&panel);
            }
            let spacer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            spacer.set_vexpand(true);
            page.append(&spacer);
            if let Some(f) = footer {
                page.append(&f);
            }
            return;
        }
        // Covers at the size chosen in Settings > Library Covers.
        let cover = ui.px(crate::fonts::CoverSize::load_saved().mm());
        let (columns, cell) = ui.grid_cell_with(width, cover);
        let probe = ui.book_cover(None, "M", "", true, cell);
        let tile_h = probe.measure(gtk4::Orientation::Vertical, cell).1.max(1);
        let per_row = usize::try_from(columns).unwrap_or(1);
        let (shown, footer) = self.paged(
            ui,
            page,
            books,
            per_row,
            tile_h,
            ui.tokens.gap as i32,
            width,
            height,
            n,
        );
        let tiles: Vec<gtk4::Widget> = shown
            .iter()
            .map(|b| self.cover(ui, b, cell).upcast())
            .collect();
        let grid = ui.grid_with(tiles, width, cover);
        // Rows closer together than on Home, so one more fits (D86); the title under each
        // cover already keeps them apart.
        grid.set_row_spacing(ui.tokens.gap);
        grid.set_vexpand(true);
        page.append(&grid);
        if let Some(f) = footer {
            page.append(&f);
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one page, laid out from its parts"
    )]
    fn row_list(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        rows: Vec<(gtk4::Button, Screen)>,
        after: Option<&gtk4::Widget>,
        width: i32,
        height: i32,
        n: u32,
    ) {
        // Rows sit in one panel with no space between them; the first row stands for all.
        let row_h = rows
            .first()
            .map_or(1, |(r, _)| r.measure(gtk4::Orientation::Vertical, width).1)
            .max(1);
        let after_h = after.map_or(0, |a| {
            a.measure(gtk4::Orientation::Vertical, width).1 + ui.tokens.gap as i32 * 2
        });
        let (shown, footer) = self.paged(
            ui,
            page,
            &rows,
            1,
            row_h,
            0,
            width,
            height - after_h - 2 * ui.tokens.border as i32,
            n,
        );
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        panel.set_valign(gtk4::Align::Start);
        for (row, to) in shown {
            let me = Rc::clone(self);
            let to = to.clone();
            row.connect_clicked(move |_| me.push(to.clone()));
            panel.append(row);
        }
        if !shown.is_empty() {
            page.append(&panel);
        }
        if let Some(a) = after {
            page.append(a);
        }
        let spacer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        spacer.set_vexpand(true);
        page.append(&spacer);
        if let Some(f) = footer {
            page.append(&f);
        }
    }

    fn thumb(&self, ui: &Ui) -> i32 {
        ui.px(9.0)
    }

    fn group_stack(&self, ui: &Ui, books: &[Book]) -> gtk4::Widget {
        let pics: Vec<Option<&std::path::Path>> =
            books.iter().take(2).map(|b| b.cover.as_deref()).collect();
        ui.cover_stack(&pics, self.thumb(ui))
    }

    /// The header row of a view: a count, then Search.
    fn header(self: &Rc<Self>, ui: &Ui, heading: &str) -> gtk4::Box {
        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
        let h = ui.heading(heading);
        h.add_css_class("ki-big-title");
        h.set_hexpand(true);
        h.set_accessible_role(gtk4::AccessibleRole::Heading);
        row.append(&h);
        let search = ui.action("magnifying-glass", &tr!(self.text, "shell-library-search"));
        let me = Rc::clone(self);
        search.connect_clicked(move |_| {
            let q = String::new();
            me.push(Screen::Search { query: q, page: 1 });
        });
        row.append(&search);
        let sort = ui.action(
            "sort-descending",
            &tr!(self.text, "shell-library-sort-filter"),
        );
        let me = Rc::clone(self);
        sort.connect_clicked(move |_| me.push(Screen::Sort));
        row.append(&sort);
        // Choosing books to change at once; Reading mode changes no details (docs/19).
        if !crate::people::locked() {
            let choose = ui.action("check-circle", &tr!(self.text, "shell-library-choose"));
            let me = Rc::clone(self);
            choose.connect_clicked(move |_| {
                me.chosen.borrow_mut().clear();
                me.push(Screen::Choose {
                    page: 1,
                    series: None,
                });
            });
            row.append(&choose);
        }
        row
    }

    /// Under the header: the Undo line after a removal, and what is shown while filtering.
    fn under_header(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, data: &Data) {
        let t = &self.text;
        let note = self.note.borrow().clone();
        if let Some((fp, title)) = note {
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
            let l = ui.paragraph(&tr!(
                t,
                "shell-library-removed-note",
                title = title.as_str()
            ));
            l.set_hexpand(true);
            row.append(&l);
            let undo = ui.button(&tr!(t, "shell-library-undo"), false);
            let me = Rc::clone(self);
            undo.connect_clicked(move |_| {
                me.note.replace(None);
                me.change(Change::BringBack(fp.clone()));
            });
            row.append(&undo);
            page.append(&row);
        }
        let p = &data.prefs;
        if p.filtering() {
            let mut what = Vec::new();
            match p.status {
                Some(Only::Status(s)) => what.push(status_name(t, s)),
                Some(Only::Removed) => what.push(tr!(t, "shell-library-removed")),
                None => {}
            }
            if let Some(f) = &p.format {
                what.push(f.to_uppercase());
            }
            if let Some(l) = &p.language {
                what.push(language_name(l));
            }
            page.append(&ui.paragraph(&tr!(t, "shell-library-showing", what = what.join(", "))));
        }
    }

    fn views_row(self: &Rc<Self>, ui: &Ui) -> gtk4::Box {
        let t = &self.text;
        let names: Vec<String> = VIEWS
            .iter()
            .map(|v| match v {
                View::Title => tr!(t, "shell-library-view-title"),
                View::Author => tr!(t, "shell-library-view-author"),
                View::Series => tr!(t, "shell-library-view-series"),
                View::Collections => tr!(t, "shell-library-view-collections"),
                View::Opened => tr!(t, "shell-library-view-opened"),
            })
            .collect();
        let selected = VIEWS
            .iter()
            .position(|v| *v == self.view.get())
            .unwrap_or(0);
        let row = ui.segments(&names, selected);
        // Each view takes the width its name needs, so long names are not cut short.
        row.set_homogeneous(false);
        let mut child = row.first_child();
        let mut i = 0;
        while let Some(w) = child {
            if let Ok(b) = w.clone().downcast::<gtk4::Button>() {
                b.set_hexpand(true);
                let me = Rc::clone(self);
                let view = VIEWS[i.min(VIEWS.len() - 1)];
                b.connect_clicked(move |_| {
                    if me.view.replace(view) != view {
                        me.note.replace(None);
                        me.page.set(1);
                        me.redraw();
                    }
                });
            }
            i += 1;
            child = w.next_sibling();
        }
        row
    }

    /// The page under `tabs`, `width` by `height` pixels.
    pub fn body(
        self: &Rc<Self>,
        ui: &Ui,
        tabs: gtk4::Box,
        width: i32,
        height: i32,
        redraw: Rc<dyn Fn()>,
    ) -> gtk4::Widget {
        self.redraw.replace(Some(redraw));
        let data = self.data.borrow().clone();
        let page = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 * 2);
        page.add_css_class("ki-page");
        page.set_vexpand(true);
        let Some(data) = data else {
            page.append(&tabs);
            if !self.busy.get() {
                self.refresh();
            }
            return page.upcast();
        };
        self.list.set(data.prefs.list);
        let top = self.stack.borrow().last().cloned();
        match top {
            None => {
                page.append(&tabs);
                page.append(&self.views_row(ui));
                self.view_page(ui, &page, &data, width, height);
            }
            Some(Screen::NewCollection { .. } | Screen::Ask { .. } | Screen::Status { .. }) => {
                // The message sits over the page below it.
                let below = {
                    let mut stack = self.stack.borrow_mut();
                    let s = stack.pop();
                    drop(stack);
                    let again = self
                        .redraw
                        .borrow()
                        .clone()
                        .unwrap_or_else(|| Rc::new(|| {}));
                    let below = self.body(ui, tabs, width, height, again);
                    if let Some(s) = s {
                        self.stack.borrow_mut().push(s);
                    }
                    below
                };
                below.set_can_target(false);
                let overlay = gtk4::Overlay::new();
                overlay.set_child(Some(&below));
                let message = match top {
                    Some(Screen::NewCollection { fps }) => self.new_collection(ui, fps),
                    Some(Screen::Ask { what, fp }) => self.ask(ui, &data, what, &fp),
                    Some(Screen::Status { fps }) => self.status_sheet(ui, &data, &fps),
                    _ => gtk4::Box::new(gtk4::Orientation::Vertical, 0),
                };
                overlay.add_overlay(&message);
                return overlay.upcast();
            }
            Some(s) => self.screen_page(ui, &page, &data, s, width, height),
        }
        page.upcast()
    }

    fn view_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, data: &Data, width: i32, height: i32) {
        let t = &self.text;
        let n = self.page.get();
        if data.prefs.status == Some(Only::Removed) {
            page.append(&self.header(ui, &tr!(t, "shell-library-removed")));
            self.under_header(ui, page, data);
            if !data.removed.is_empty() {
                page.append(&ui.paragraph(&tr!(
                    t,
                    "shell-library-removed-count",
                    count = data.removed.len()
                )));
            }
            self.removed_list(ui, page, data, width, height, n);
            return;
        }
        let shown = data.shown();
        match self.view.get() {
            View::Title => {
                page.append(&self.header(ui, &tr!(t, "shell-library-books", count = shown.len())));
                self.under_header(ui, page, data);
                let books = data.prefs.sort(shown, key);
                self.book_grid(ui, page, &books, width, height, n);
            }
            View::Opened => {
                page.append(&self.header(ui, &tr!(t, "shell-library-last-opened")));
                self.under_header(ui, page, data);
                let books = by_opened(shown);
                self.book_grid(ui, page, &books, width, height, n);
            }
            View::Author => {
                let groups = by_author(shown, key);
                let named = groups.iter().filter(|g| g.name.is_some()).count();
                page.append(&self.header(ui, &tr!(t, "shell-library-authors", count = named)));
                self.under_header(ui, page, data);
                let rows = groups
                    .iter()
                    .map(|g| {
                        let name = g
                            .name
                            .clone()
                            .unwrap_or_else(|| tr!(t, "shell-library-no-author"));
                        let line = tr!(t, "shell-library-books", count = g.books.len());
                        let row =
                            ui.group_row(None, &self.group_stack(ui, &g.books), &name, &line, "");
                        (
                            row,
                            Screen::Author {
                                sort: g.name.clone(),
                                page: 1,
                            },
                        )
                    })
                    .collect();
                self.row_list(ui, page, rows, None, width, height, n);
            }
            View::Series => {
                let groups = by_series(shown, key);
                let named = groups.iter().filter(|g| g.name.is_some()).count();
                page.append(&self.header(ui, &tr!(t, "shell-library-series-count", count = named)));
                self.under_header(ui, page, data);
                let rows = groups
                    .iter()
                    .map(|g| {
                        let (name, line, value) = match &g.name {
                            Some(n) => (
                                n.clone(),
                                g.by.clone().unwrap_or_default(),
                                tr!(
                                    t,
                                    "shell-library-read-of",
                                    read = g.read(),
                                    count = g.books.len()
                                ),
                            ),
                            None => (
                                tr!(t, "shell-library-no-series"),
                                String::new(),
                                tr!(t, "shell-library-books", count = g.books.len()),
                            ),
                        };
                        let row = ui.group_row(
                            None,
                            &self.group_stack(ui, &g.books),
                            &name,
                            &line,
                            &value,
                        );
                        (
                            row,
                            Screen::Series {
                                name: g.name.clone(),
                                page: 1,
                            },
                        )
                    })
                    .collect();
                self.row_list(ui, page, rows, None, width, height, n);
            }
            View::Collections => {
                page.append(&self.header(
                    ui,
                    &tr!(
                        t,
                        "shell-library-collections-count",
                        count = data.collections.len()
                    ),
                ));
                self.under_header(ui, page, data);
                let rows = data
                    .collections
                    .iter()
                    .map(|c| {
                        let books: Vec<Book> = data
                            .books
                            .iter()
                            .filter(|b| {
                                data.members
                                    .get(&b.fingerprint)
                                    .is_some_and(|m| m.contains(&c.id))
                            })
                            .cloned()
                            .collect();
                        let line = tr!(t, "shell-library-books", count = c.count);
                        let row =
                            ui.group_row(None, &self.group_stack(ui, &books), &c.name, &line, "");
                        (row, Screen::Collection { id: c.id, page: 1 })
                    })
                    .collect();
                let add = self.new_collection_button(ui, Vec::new());
                self.row_list(ui, page, rows, Some(add.upcast_ref()), width, height, n);
            }
        }
    }

    fn new_collection_button(self: &Rc<Self>, ui: &Ui, fps: Vec<String>) -> gtk4::Button {
        let add = ui.action("plus", &tr!(self.text, "shell-library-new-collection"));
        add.set_css_classes(&["ki-button"]);
        let me = Rc::clone(self);
        add.connect_clicked(move |_| me.push(Screen::NewCollection { fps: fps.clone() }));
        add
    }

    fn new_collection(self: &Rc<Self>, ui: &Ui, fps: Vec<String>) -> gtk4::Box {
        let t = &self.text;
        let field = ui.text_field(
            &tr!(t, "shell-library-collection-name"),
            &tr!(t, "shell-library-collection-hint"),
        );
        let entry = field
            .last_child()
            .and_then(|w| w.downcast::<gtk4::Entry>().ok());
        let cancel = ui.button(&tr!(t, "shell-library-cancel"), false);
        let create = ui.button(&tr!(t, "shell-library-create"), true);
        let me = Rc::clone(self);
        cancel.connect_clicked(move |_| me.back());
        if let Some(e) = &entry {
            e.set_text(&self.typed.borrow());
            let me = Rc::clone(self);
            e.connect_changed(move |e| {
                me.typed.replace(e.text().to_string());
            });
            let c = create.clone();
            e.connect_activate(move |_| c.emit_clicked());
        }
        let me = Rc::clone(self);
        create.connect_clicked(move |_| {
            let name = me.typed.borrow().trim().to_owned();
            if name.is_empty() {
                return;
            }
            let many = fps.len() > 1;
            me.change(Change::NewCollection(name, fps.clone()));
            me.back();
            // Several chosen books are done with once they are in it.
            if many {
                me.done_choosing();
            }
        });
        let m = ui.message(
            &tr!(t, "shell-library-new-collection"),
            &tr!(t, "shell-library-new-collection-words"),
            Some(&field),
            Some(&cancel),
            &create,
        );
        m.add_css_class("ki-page");
        m.set_valign(gtk4::Align::End);
        m.set_vexpand(true);
        if let Some(e) = entry {
            glib::idle_add_local_once(move || {
                e.grab_focus();
            });
        }
        m
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one match over the pages below the views"
    )]
    fn screen_page(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        data: &Data,
        s: Screen,
        width: i32,
        height: i32,
    ) {
        let t = &self.text;
        match s {
            Screen::Author { sort, page: n } => {
                let title = match &sort {
                    Some(sort) => author_name(&data.books, sort),
                    None => tr!(t, "shell-library-no-author"),
                };
                page.append(&self.title_row(ui, &title));
                let books = by_author(data.shown(), key)
                    .into_iter()
                    .find(|g| g.name == sort)
                    .map(|g| g.books)
                    .unwrap_or_default();
                self.book_grid(ui, page, &books, width, height, n);
            }
            Screen::Collection { id, page: n } => {
                let name = data
                    .collections
                    .iter()
                    .find(|c| c.id == id)
                    .map(|c| c.name.clone())
                    .unwrap_or_default();
                page.append(&self.title_row(ui, &name));
                let books: Vec<Book> = data
                    .books
                    .iter()
                    .filter(|b| {
                        data.members
                            .get(&b.fingerprint)
                            .is_some_and(|m| m.contains(&id))
                    })
                    .cloned()
                    .collect();
                let books = data.prefs.sort(data.prefs.filter(books), key);
                page.append(&ui.paragraph(&tr!(t, "shell-library-books", count = books.len())));
                self.book_grid(ui, page, &books, width, height, n);
            }
            Screen::Series {
                name: None,
                page: n,
            } => {
                page.append(&self.title_row(ui, &tr!(t, "shell-library-no-series")));
                let books = by_series(data.books.clone(), key)
                    .into_iter()
                    .find(|g| g.name.is_none())
                    .map(|g| g.books)
                    .unwrap_or_default();
                self.book_grid(ui, page, &books, width, height, n);
            }
            Screen::Series {
                name: Some(name),
                page: n,
            } => {
                page.append(&self.title_row(ui, &name));
                let group: Option<Group> = by_series(data.books.clone(), key)
                    .into_iter()
                    .find(|g| g.name.as_deref() == Some(name.as_str()));
                let Some(group) = group else { return };
                let about = match &group.by {
                    Some(by) => tr!(
                        t,
                        "shell-library-series-about-by",
                        author = by.as_str(),
                        count = group.books.len(),
                        read = group.read()
                    ),
                    None => tr!(
                        t,
                        "shell-library-series-about",
                        count = group.books.len(),
                        read = group.read()
                    ),
                };
                page.append(&ui.paragraph(&about));
                let rows = group
                    .books
                    .iter()
                    .map(|b| {
                        let number = b.series.as_ref().and_then(|s| s.1).map(number_text);
                        let pic = ui.cover_stack(&[b.cover.as_deref()], self.thumb(ui));
                        let row = ui.group_row(
                            Some(number.as_deref().unwrap_or("")),
                            &pic,
                            &b.title,
                            &status_name(t, b.status),
                            "",
                        );
                        (
                            row,
                            Screen::Book {
                                fp: b.fingerprint.clone(),
                            },
                        )
                    })
                    .collect();
                let after = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 * 2);
                after.append(&ui.paragraph(&tr!(t, "shell-library-series-note")));
                // Grouping books with wrong details (docs/19); not in Reading mode.
                if !crate::people::locked() {
                    after.append(&self.series_buttons(ui, &name));
                }
                self.row_list(ui, page, rows, Some(after.upcast_ref()), width, height, n);
            }
            Screen::Search { query, page: n } => {
                page.append(&self.title_row(ui, &tr!(t, "shell-library-search")));
                let field = ui.text_field(&tr!(t, "shell-library-search-field"), "");
                if let Some(first) = field.first_child() {
                    first.set_visible(false);
                }
                if let Some(e) = field
                    .last_child()
                    .and_then(|w| w.downcast::<gtk4::Entry>().ok())
                {
                    e.set_text(&query);
                    let me = Rc::clone(self);
                    e.connect_activate(move |e| {
                        let q = e.text().to_string();
                        if let Some(Screen::Search { query, page }) =
                            me.stack.borrow_mut().last_mut()
                        {
                            *query = q;
                            *page = 1;
                        }
                        me.redraw();
                    });
                    if query.is_empty() {
                        glib::idle_add_local_once(move || {
                            e.grab_focus();
                        });
                    }
                }
                page.append(&field);
                if query.trim().is_empty() {
                    return;
                }
                let found = search(data, &query);
                if found.is_empty() {
                    page.append(&ui.paragraph(&tr!(t, "shell-library-search-none")));
                    return;
                }
                page.append(&ui.paragraph(&tr!(t, "shell-library-books", count = found.len())));
                self.book_grid(ui, page, &found, width, height, n);
            }
            Screen::Stats { period, bar } => {
                page.append(&self.title_row(ui, &tr!(t, "shell-stats-title")));
                self.stats_page(ui, page, data, period, bar, width, height);
            }
            Screen::Book { fp } => {
                let Some(book) = data.book(&fp).cloned() else {
                    self.stack.borrow_mut().pop();
                    page.append(&self.title_row(ui, &tr!(t, "shell-library-book-details")));
                    return;
                };
                page.append(&self.title_row(ui, &tr!(t, "shell-library-book-details")));
                self.details(ui, page, data, &book, width);
            }
            Screen::BookCollections { fp } => {
                page.append(&self.title_row(ui, &tr!(t, "shell-library-row-collections")));
                let Some(book) = data.book(&fp) else { return };
                page.append(&ui.paragraph(&tr!(
                    t,
                    "shell-library-in-collections",
                    title = book.title.as_str()
                )));
                let inside = data.members.get(&fp).cloned().unwrap_or_default();
                if data.collections.is_empty() {
                    page.append(&ui.paragraph(&tr!(t, "shell-library-no-collections")));
                } else {
                    let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
                    panel.add_css_class("ki-group");
                    panel.set_overflow(gtk4::Overflow::Hidden);
                    for c in &data.collections {
                        let on = inside.contains(&c.id);
                        let row = ui.check_row(
                            &c.name,
                            &tr!(t, "shell-library-books", count = c.count),
                            on,
                        );
                        let me = Rc::clone(self);
                        let (id, fp) = (c.id, fp.clone());
                        row.connect_clicked(move |_| {
                            me.change(Change::InCollection(id, fp.clone(), !on))
                        });
                        panel.append(&row);
                    }
                    page.append(&panel);
                }
                page.append(&self.new_collection_button(ui, vec![fp]));
                page.append(&ui.paragraph(&tr!(t, "shell-library-collections-note")));
            }
            Screen::OpenWith { fp } => {
                page.append(&self.title_row(ui, &tr!(t, "shell-library-readers")));
                let Some(book) = data.book(&fp).cloned() else {
                    return;
                };
                let (kind, _) = gio::content_type_guess(Some(&book.path), None);
                let apps: Vec<gio::AppInfo> = gio::AppInfo::all_for_type(&kind)
                    .into_iter()
                    .filter(|a| a.should_show())
                    .collect();
                if apps.is_empty() {
                    page.append(&ui.paragraph(&tr!(t, "shell-library-no-readers")));
                    return;
                }
                let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
                panel.add_css_class("ki-group");
                panel.set_overflow(gtk4::Overflow::Hidden);
                for app in apps {
                    let row = ui.row(&app.display_name(), "", false);
                    let me = Rc::clone(self);
                    let b = book.clone();
                    row.connect_clicked(move |_| {
                        me.open(&b, Some(&app));
                        me.back();
                    });
                    panel.append(&row);
                }
                page.append(&panel);
            }
            Screen::NewCollection { .. } | Screen::Ask { .. } | Screen::Status { .. } => {}
            Screen::Sort => {
                page.append(&self.title_row(ui, &tr!(t, "shell-library-sort-filter")));
                // Closer together than other pages, so the whole of it fits (`LibrarySort.png`).
                let inner = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 / 2);
                self.sort_page(ui, &inner, data);
                page.append(&inner);
            }
            Screen::Only { what } => self.only_page(ui, page, data, what),
            Screen::Edit { fp } => self.edit_page(ui, page, data, &fp, width),
            Screen::EditLanguage => self.language_page(ui, page, data),
            Screen::PickCover { page: n } => self.cover_page(ui, page, data, width, height, n),
            Screen::Choose { page: n, series } => {
                self.choose_page(ui, page, data, series, width, height, n);
            }
            Screen::Chosen => self.chosen_page(ui, page, data),
            Screen::Name { what } => self.name_page(ui, page, data, &what),
            Screen::ChosenCollection => self.chosen_collection_page(ui, page, data),
        }
    }

    /// Reading stats for `period` (`Stats.png`): a tap on a period shows it, on a bar shows its
    /// time, on a book opens its details.
    #[expect(
        clippy::too_many_arguments,
        reason = "one page, laid out from its parts"
    )]
    fn stats_page(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        data: &Data,
        period: Period,
        bar: Option<usize>,
        width: i32,
        height: i32,
    ) {
        let shown = data.stats.get(period.index()).cloned().unwrap_or_default();
        // The books read most that are on the device or removed from it; time read on other
        // devices for books that were never here still counts in the numbers and the chart.
        let found: Vec<(Book, i64)> = shown
            .summary
            .books
            .iter()
            .filter_map(|(fp, s)| data.book(fp).map(|b| (b.clone(), *s)))
            .collect();
        let lines: Vec<stats::BookLine> = found
            .iter()
            .map(|(b, s)| stats::BookLine {
                title: b.title.clone(),
                author: b.authors.join(", "),
                cover: b.cover.clone(),
                seconds: *s,
                finished: b.status == Status::Finished,
            })
            .collect();
        let fps: Vec<String> = found.iter().map(|(b, _)| b.fingerprint.clone()).collect();
        let (me1, me2, me3) = (Rc::clone(self), Rc::clone(self), Rc::clone(self));
        stats::page(
            ui,
            &self.text,
            page,
            period,
            &shown,
            bar,
            &lines,
            width,
            height,
            stats::Actions {
                period: Box::new(move |p| {
                    me1.replace_top(Screen::Stats {
                        period: p,
                        bar: None,
                    })
                }),
                bar: Box::new(move |i| {
                    me2.replace_top(Screen::Stats {
                        period,
                        bar: Some(i),
                    })
                }),
                book: Box::new(move |i| {
                    if let Some(fp) = fps.get(i) {
                        me3.push(Screen::Book { fp: fp.clone() });
                    }
                }),
            },
        );
    }

    /// A book's status, as a panel rising over its details (`BookStatus.png`). A tap sets it.
    fn status_sheet(self: &Rc<Self>, ui: &Ui, data: &Data, fps: &[String]) -> gtk4::Box {
        let t = &self.text;
        // Several books show no status as chosen, unless they all have the same one.
        let statuses: Vec<Status> = fps
            .iter()
            .filter_map(|fp| data.book(fp).map(|b| b.status))
            .collect();
        let current = statuses
            .first()
            .copied()
            .filter(|s| statuses.iter().all(|x| x == s));
        let sheet = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 * 2);
        sheet.add_css_class("ki-bottom-sheet");
        let top = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
        let h = ui.heading(&tr!(t, "shell-library-row-status"));
        h.add_css_class("ki-message-title");
        h.set_accessible_role(gtk4::AccessibleRole::Heading);
        h.set_hexpand(true);
        top.append(&h);
        let close = ui.icon_button("x", &tr!(t, "shell-library-cancel"));
        close.set_css_classes(&["ki-action"]);
        let me = Rc::clone(self);
        close.connect_clicked(move |_| me.back());
        top.append(&close);
        sheet.append(&top);
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        for (s, icon) in STATUSES.iter().zip([
            "book",
            "book-open",
            "pause-circle",
            "check-circle",
            "x-circle",
        ]) {
            let b = gtk4::Button::new();
            b.add_css_class("ki-row");
            if current == Some(*s) {
                b.add_css_class("filled");
            }
            b.update_state(&[gtk4::accessible::State::Selected(Some(current == Some(*s)))]);
            let inner = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
            inner.append(&ui.icon(icon, 5.0));
            let l = ui.text_label(&status_name(t, *s));
            l.set_hexpand(true);
            inner.append(&l);
            b.set_child(Some(&inner));
            ui.named(&b, &status_name(t, *s));
            let me = Rc::clone(self);
            let (fps, status) = (fps.to_vec(), *s);
            b.connect_clicked(move |_| {
                me.change(Change::Status(fps.clone(), status));
                me.back();
                // The chosen books are done with once their status is set.
                if fps.len() > 1 {
                    me.done_choosing();
                }
            });
            panel.append(&b);
        }
        sheet.append(&panel);
        let outer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        outer.set_valign(gtk4::Align::End);
        outer.set_vexpand(true);
        outer.append(&sheet);
        outer
    }

    /// The question before removing or deleting a book, at the bottom over the page below.
    fn ask(self: &Rc<Self>, ui: &Ui, data: &Data, what: Ask, fp: &str) -> gtk4::Box {
        let t = &self.text;
        let title = data.book(fp).map(|b| b.title.clone()).unwrap_or_default();
        let (heading, words, yes) = match what {
            Ask::Remove => (
                tr!(t, "shell-library-remove-title", title = title.as_str()),
                tr!(t, "shell-library-remove-words"),
                tr!(t, "shell-library-remove-button"),
            ),
            Ask::Delete => (
                tr!(t, "shell-library-delete-title", title = title.as_str()),
                tr!(t, "shell-library-delete-words"),
                tr!(t, "shell-library-delete-button"),
            ),
        };
        // KOReader's notes are deleted only on a tick here, never by default (the owner,
        // 2026-12-24).
        let notes = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        let tick =
            (what == Ask::Delete && data.removed_with_notes.iter().any(|f| f == fp)).then(|| {
                let b = ui.check_row(&tr!(t, "shell-library-delete-notes"), "", false);
                notes.add_css_class("ki-group");
                notes.set_overflow(gtk4::Overflow::Hidden);
                notes.append(&b);
                b
            });
        // The same for CrossPoint Sync, which can forget a book on every device (D70).
        let sync_tick = (what == Ask::Delete && data.sync_can_forget).then(|| {
            let b = ui.check_row(&tr!(t, "shell-library-delete-sync"), "", false);
            notes.add_css_class("ki-group");
            notes.set_overflow(gtk4::Overflow::Hidden);
            notes.append(&b);
            b
        });
        let cancel = ui.button(&tr!(t, "shell-library-cancel"), false);
        let go = ui.button(&yes, true);
        let me = Rc::clone(self);
        cancel.connect_clicked(move |_| me.back());
        let me = Rc::clone(self);
        let fp = fp.to_owned();
        go.connect_clicked(move |_| {
            match what {
                Ask::Remove => {
                    // Back past the question and the book's details, to where the book was found.
                    {
                        let mut stack = me.stack.borrow_mut();
                        stack.pop();
                        if matches!(stack.last(), Some(Screen::Book { .. })) {
                            stack.pop();
                        }
                    }
                    me.change(Change::Remove(fp.clone()));
                    me.note.replace(Some((fp.clone(), title.clone())));
                }
                Ask::Delete => {
                    me.stack.borrow_mut().pop();
                    let with_notes = tick.as_ref().is_some_and(gtk4::ToggleButton::is_active);
                    let from_sync = sync_tick
                        .as_ref()
                        .is_some_and(gtk4::ToggleButton::is_active);
                    me.change(Change::Delete(fp.clone(), with_notes, from_sync));
                }
            }
            me.redraw();
        });
        let field = notes.first_child().is_some().then_some(&notes);
        let m = ui.message(&heading, &words, field, Some(&cancel), &go);
        m.add_css_class("ki-page");
        m.set_valign(gtk4::Align::End);
        m.set_vexpand(true);
        m
    }

    /// Books removed in the last 30 days, each with Bring back and Delete now (docs/19).
    fn removed_list(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        data: &Data,
        width: i32,
        height: i32,
        n: u32,
    ) {
        let t = &self.text;
        // Wrapping words are given the page's width: measured narrower, they ask for so much
        // height that the rows below are squeezed and cut off.
        let para = |text: &str| {
            let l = ui.paragraph(text);
            l.set_size_request(width.max(1), -1);
            l
        };
        if let Some(s) = self.said.borrow_mut().take() {
            page.append(&para(&s));
        }
        if data.removed.is_empty() {
            page.append(&para(&tr!(t, "shell-library-none-removed")));
            return;
        }
        let gap = ui.tokens.gap as i32;
        let rows: Vec<gtk4::Box> = data
            .removed
            .iter()
            .map(|r| {
                let row = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 2);
                row.add_css_class("ki-row");
                let pic = ui.cover_stack(&[r.book.cover.as_deref()], self.thumb(ui));
                pic.set_margin_top(gap);
                pic.set_margin_bottom(gap);
                row.append(&pic);
                let words = gtk4::Box::new(gtk4::Orientation::Vertical, gap / 2);
                words.set_hexpand(true);
                words.set_valign(gtk4::Align::Center);
                // The same room above and below as the cover has, so the title and the buttons
                // keep clear of the row's lines.
                words.set_margin_top(gap);
                words.set_margin_bottom(gap);
                let title = ui.heading(&r.book.title);
                words.append(&title);
                if let Ok(d) = glib::DateTime::from_unix_local(r.when)
                    && let Ok(date) = d.format("%-d %B %Y")
                {
                    words.append(&ui.text_label(&tr!(
                        t,
                        "shell-library-removed-on",
                        date = date.as_str()
                    )));
                }
                let buttons = gtk4::Box::new(gtk4::Orientation::Horizontal, gap);
                let back = ui.button(&tr!(t, "shell-library-bring-back"), false);
                let me = Rc::clone(self);
                let fp = r.book.fingerprint.clone();
                back.connect_clicked(move |_| me.change(Change::BringBack(fp.clone())));
                buttons.append(&back);
                let delete = ui.button(&tr!(t, "shell-library-delete-now"), false);
                let me = Rc::clone(self);
                let fp = r.book.fingerprint.clone();
                delete.connect_clicked(move |_| {
                    me.push(Screen::Ask {
                        what: Ask::Delete,
                        fp: fp.clone(),
                    })
                });
                buttons.append(&delete);
                words.append(&buttons);
                row.append(&words);
                row
            })
            .collect();
        let row_h = rows
            .first()
            .map_or(1, |r| r.measure(gtk4::Orientation::Vertical, width).1)
            .max(1);
        let (shown, footer) = self.paged(
            ui,
            page,
            &rows,
            1,
            row_h,
            0,
            width,
            height - 2 * ui.tokens.border as i32,
            n,
        );
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        panel.set_valign(gtk4::Align::Start);
        for r in shown {
            panel.append(r);
        }
        page.append(&panel);
        let spacer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        spacer.set_vexpand(true);
        page.append(&spacer);
        if let Some(f) = footer {
            page.append(&f);
        }
    }

    /// Change the kept Sort and filter, then read the library again.
    fn set_prefs(self: &Rc<Self>, data: &Data, change: impl FnOnce(&mut Prefs)) {
        let mut p = data.prefs.clone();
        change(&mut p);
        if let Some(d) = self.data.borrow_mut().as_mut() {
            d.prefs = p.clone();
        }
        self.page.set(1);
        self.change(Change::Prefs(p));
    }

    /// Sort and filter (`LibrarySort.png`).
    fn sort_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, data: &Data) {
        let t = &self.text;
        let p = &data.prefs;
        let heading = ui.heading(&tr!(t, "shell-library-sort-by"));
        heading.set_accessible_role(gtk4::AccessibleRole::Heading);
        page.append(&heading);
        let options: Vec<Choice> = SORTS
            .iter()
            .map(|s| match s {
                Sort::Title => Choice {
                    name: tr!(t, "shell-library-sort-title"),
                    note: String::new(),
                },
                Sort::Author => Choice {
                    name: tr!(t, "shell-library-sort-author"),
                    note: tr!(t, "shell-library-sort-author-note"),
                },
                Sort::Series => Choice {
                    name: tr!(t, "shell-library-sort-series"),
                    note: tr!(t, "shell-library-sort-series-note"),
                },
                Sort::Opened => Choice {
                    name: tr!(t, "shell-library-sort-opened"),
                    note: String::new(),
                },
                Sort::Added => Choice {
                    name: tr!(t, "shell-library-sort-added"),
                    note: String::new(),
                },
                Sort::Year => Choice {
                    name: tr!(t, "shell-library-sort-year"),
                    note: String::new(),
                },
            })
            .collect();
        let selected = SORTS.iter().position(|s| *s == p.sort).unwrap_or(0);
        let choices = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        choices.add_css_class("ki-group");
        choices.set_overflow(gtk4::Overflow::Hidden);
        choices.add_css_class("ki-compact");
        let mut first: Option<gtk4::CheckButton> = None;
        for (i, o) in options.iter().enumerate() {
            let b = ui.choice_beside(o, i == selected, first.as_ref());
            b.add_css_class("ki-row");
            first.get_or_insert_with(|| b.clone());
            let me = Rc::clone(self);
            let d = data.clone();
            let sort = SORTS[i.min(SORTS.len() - 1)];
            b.connect_toggled(move |b| {
                if b.is_active() && d.prefs.sort != sort {
                    me.set_prefs(&d, |p| p.sort = sort);
                }
            });
            choices.append(&b);
        }
        page.append(&choices);

        let (fwd, rev) = if p.sort.by_time() {
            (
                tr!(t, "shell-library-newest-first"),
                tr!(t, "shell-library-oldest-first"),
            )
        } else {
            (
                tr!(t, "shell-library-a-to-z"),
                tr!(t, "shell-library-z-to-a"),
            )
        };
        let order = self.two_way(
            ui,
            data,
            &tr!(t, "shell-library-order"),
            [fwd, rev],
            p.reversed,
            |p, v| {
                p.reversed = v;
            },
        );
        let look = self.two_way(
            ui,
            data,
            &tr!(t, "shell-library-look"),
            [tr!(t, "shell-library-covers"), tr!(t, "shell-library-list")],
            p.list,
            |p, v| p.list = v,
        );
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        panel.add_css_class("ki-compact");
        panel.append(&order);
        panel.append(&look);
        page.append(&panel);

        let heading = ui.heading(&tr!(t, "shell-library-show-only"));
        heading.set_accessible_role(gtk4::AccessibleRole::Heading);
        page.append(&heading);
        let all = tr!(t, "shell-library-all");
        let status = match p.status {
            None => all.clone(),
            Some(Only::Status(s)) => status_name(t, s),
            Some(Only::Removed) => tr!(t, "shell-library-removed"),
        };
        let format = p
            .format
            .as_ref()
            .map_or_else(|| all.clone(), |f| f.to_uppercase());
        let language = p
            .language
            .as_ref()
            .map_or_else(|| all.clone(), |l| language_name(l));
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        panel.add_css_class("ki-compact");
        for (name, value, what) in [
            (
                tr!(t, "shell-library-filter-status"),
                status,
                Filter::Status,
            ),
            (
                tr!(t, "shell-library-filter-format"),
                format,
                Filter::Format,
            ),
            (
                tr!(t, "shell-library-filter-language"),
                language,
                Filter::Language,
            ),
        ] {
            let row = ui.row(&name, &value, true);
            let me = Rc::clone(self);
            row.connect_clicked(move |_| me.push(Screen::Only { what }));
            panel.append(&row);
        }
        page.append(&panel);
    }

    /// A row with a name and two segments, such as Order: A to Z, Z to A.
    fn two_way(
        self: &Rc<Self>,
        ui: &Ui,
        data: &Data,
        name: &str,
        choices: [String; 2],
        second: bool,
        set: fn(&mut Prefs, bool),
    ) -> gtk4::Box {
        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
        row.add_css_class("ki-row");
        // Half for the name and half for the choices, so the choices of every row line up.
        row.set_homogeneous(true);
        let l = ui.text_label(name);
        l.set_hexpand(true);
        row.append(&l);
        let seg = ui.segments(&choices, usize::from(second));
        seg.set_hexpand(true);
        let mut child = seg.first_child();
        let mut i = 0;
        while let Some(w) = child {
            if let Ok(b) = w.clone().downcast::<gtk4::Button>() {
                let me = Rc::clone(self);
                let d = data.clone();
                let value = i == 1;
                b.connect_clicked(move |_| {
                    if value != second {
                        me.set_prefs(&d, |p| set(p, value));
                    }
                });
            }
            i += 1;
            child = w.next_sibling();
        }
        row.append(&seg);
        row
    }

    /// One of Show only's choices: All, then each status, format or language.
    fn only_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, data: &Data, what: Filter) {
        let t = &self.text;
        let all = tr!(t, "shell-library-all");
        let (formats, languages) = present(&data.books);
        let (title, names, selected): (String, Vec<String>, usize) = match what {
            Filter::Status => {
                let mut names = vec![all];
                names.extend(STATUSES.iter().map(|s| status_name(t, *s)));
                names.push(tr!(t, "shell-library-removed"));
                let selected = match data.prefs.status {
                    None => 0,
                    Some(Only::Status(s)) => 1 + STATUSES.iter().position(|x| *x == s).unwrap_or(0),
                    Some(Only::Removed) => STATUSES.len() + 1,
                };
                (tr!(t, "shell-library-filter-status"), names, selected)
            }
            Filter::Format => {
                let mut names = vec![all];
                names.extend(formats.iter().map(|f| f.to_uppercase()));
                let selected = data
                    .prefs
                    .format
                    .as_ref()
                    .and_then(|f| formats.iter().position(|x| x == f))
                    .map_or(0, |i| i + 1);
                (tr!(t, "shell-library-filter-format"), names, selected)
            }
            Filter::Language => {
                let mut names = vec![all];
                names.extend(languages.iter().map(|l| language_name(l)));
                let selected = data
                    .prefs
                    .language
                    .as_ref()
                    .and_then(|l| languages.iter().position(|x| x == l))
                    .map_or(0, |i| i + 1);
                (tr!(t, "shell-library-filter-language"), names, selected)
            }
        };
        page.append(&self.title_row(ui, &title));
        let options: Vec<Choice> = names
            .into_iter()
            .map(|name| Choice {
                name,
                note: String::new(),
            })
            .collect();
        let body = ui.choice_page(None, &options, selected, &[]);
        for (i, b) in check_buttons(&body).into_iter().enumerate() {
            let me = Rc::clone(self);
            let d = data.clone();
            let (formats, languages) = (formats.clone(), languages.clone());
            b.connect_toggled(move |b| {
                if !b.is_active() {
                    return;
                }
                me.set_prefs(&d, |p| match what {
                    Filter::Status => {
                        p.status = match i {
                            0 => None,
                            i if i <= STATUSES.len() => Some(Only::Status(STATUSES[i - 1])),
                            _ => Some(Only::Removed),
                        }
                    }
                    Filter::Format => {
                        p.format = i.checked_sub(1).and_then(|i| formats.get(i).cloned())
                    }
                    Filter::Language => {
                        p.language = i.checked_sub(1).and_then(|i| languages.get(i).cloned())
                    }
                });
                me.back();
            });
        }
        page.append(&body);
    }

    fn details(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, data: &Data, book: &Book, width: i32) {
        let t = &self.text;
        let pic_w = width * 36 / 100;
        let author = book.authors.join(", ");
        let pic = ui.book_cover(book.cover.as_deref(), &book.title, &author, false, pic_w);
        pic.set_can_target(false);
        pic.set_valign(gtk4::Align::Start);
        let mut facts = Vec::new();
        if !author.is_empty() {
            facts.push(author.clone());
        }
        #[expect(clippy::cast_precision_loss, reason = "a size shown to one decimal")]
        let mb = (book.size as f64 / 1_000_000.0 * 10.0).round() / 10.0;
        facts.push(tr!(
            t,
            "shell-library-format-size",
            format = book.format.to_uppercase(),
            megabytes = mb.max(0.1)
        ));
        if let Ok(d) = glib::DateTime::from_unix_local(book.added)
            && let Ok(date) = d.format("%-d %B %Y")
        {
            facts.push(tr!(t, "shell-library-added", date = date.as_str()));
        }
        let read = ui.button(&tr!(t, "shell-library-read"), true);
        let me = Rc::clone(self);
        let b = book.clone();
        read.connect_clicked(move |_| me.open(&b, None));
        let other = ui.button(&tr!(t, "shell-library-open-with"), false);
        let me = Rc::clone(self);
        let fp = book.fingerprint.clone();
        other.connect_clicked(move |_| me.push(Screen::OpenWith { fp: fp.clone() }));
        // Reading mode always uses the built-in reader, and never removes a book (docs/18).
        other.set_visible(!crate::people::locked());

        let mut rows: Vec<gtk4::Widget> = Vec::new();
        // Time read on every device; a book not read for a minute yet has no row (docs/20:
        // nothing half-working is shown).
        let time_read = data.time_read.get(&book.fingerprint).copied().unwrap_or(0);
        if time_read >= 60 {
            let row = ui.row(
                &tr!(t, "shell-library-row-time-read"),
                &stats::duration(t, time_read),
                false,
            );
            row.set_can_target(false);
            row.set_focusable(false);
            rows.push(row.upcast());
        }
        if let Some((series, number)) = &book.series {
            let value = match number {
                Some(n) => tr!(
                    t,
                    "shell-library-series-book",
                    series = series.as_str(),
                    number = number_text(*n)
                ),
                None => series.clone(),
            };
            let row = ui.row(&tr!(t, "shell-library-row-series"), &value, true);
            let me = Rc::clone(self);
            let name = series.clone();
            row.connect_clicked(move |_| {
                me.push(Screen::Series {
                    name: Some(name.clone()),
                    page: 1,
                })
            });
            rows.push(row.upcast());
        }
        let names: Vec<String> = data
            .members
            .get(&book.fingerprint)
            .into_iter()
            .flatten()
            .filter_map(|id| {
                data.collections
                    .iter()
                    .find(|c| c.id == *id)
                    .map(|c| c.name.clone())
            })
            .collect();
        let value = if names.is_empty() {
            tr!(t, "shell-library-in-none")
        } else {
            names.join(", ")
        };
        let row = ui.row(&tr!(t, "shell-library-row-collections"), &value, true);
        let me = Rc::clone(self);
        let fp = book.fingerprint.clone();
        row.connect_clicked(move |_| me.push(Screen::BookCollections { fp: fp.clone() }));
        rows.push(row.upcast());
        let row = ui.row(
            &tr!(t, "shell-library-row-status"),
            &status_name(t, book.status),
            true,
        );
        let me = Rc::clone(self);
        let fp = book.fingerprint.clone();
        row.connect_clicked(move |_| {
            me.push(Screen::Status {
                fps: vec![fp.clone()],
            })
        });
        rows.push(row.upcast());
        // Send to a paired phone or computer that is in reach (docs/22); not in Reading mode.
        if !crate::people::locked() {
            for d in crate::connect::get()
                .map(|c| c.reachable())
                .unwrap_or_default()
            {
                let row = ui.row(
                    &tr!(
                        t,
                        "shell-library-send-to",
                        name = crate::connect::quoted(t, &d.name)
                    ),
                    "",
                    false,
                );
                let path = book.path.clone();
                let text = Rc::clone(&self.text);
                let title = book.title.clone();
                row.connect_clicked(move |_| {
                    if let Some(c) = crate::connect::get() {
                        c.send_file(&d.id, &path);
                    }
                    let to = crate::connect::quoted(&text, &d.name);
                    crate::notify::own(
                        &tr!(
                            text,
                            "shell-library-sending",
                            title = crate::connect::isolated(&title),
                            name = to
                        ),
                        "",
                    );
                });
                rows.push(row.upcast());
            }
        }
        // Edit details (`BookDetails.png`); Reading mode changes no details (docs/19).
        if !crate::people::locked() {
            let row = ui.row(&tr!(t, "shell-library-edit-details"), "", true);
            let me = Rc::clone(self);
            let fp = book.fingerprint.clone();
            row.connect_clicked(move |_| me.push(Screen::Edit { fp: fp.clone() }));
            rows.push(row.upcast());
        }
        // A book on the device can be removed; a removed one is brought back from its list.
        let removable = (data.books.iter().any(|b| b.fingerprint == book.fingerprint)
            && !crate::people::locked())
        .then(|| {
            let b = ui.button(&tr!(t, "shell-library-remove"), false);
            let me = Rc::clone(self);
            let fp = book.fingerprint.clone();
            b.connect_clicked(move |_| {
                me.push(Screen::Ask {
                    what: Ask::Remove,
                    fp: fp.clone(),
                })
            });
            b
        });
        let body = ui.detail(
            &pic,
            &book.title,
            &facts,
            &[read, other],
            crate::ui::Group {
                heading: None,
                rows,
            },
            removable.as_ref(),
        );
        page.append(&body);
    }
}

/// The option buttons of a Choice page, in order.
fn check_buttons(choice_page: &gtk4::Box) -> Vec<gtk4::CheckButton> {
    let mut out = Vec::new();
    let Some(panel) = choice_page.first_child() else {
        return out;
    };
    let mut child = panel.first_child();
    while let Some(w) = child {
        if let Ok(b) = w.clone().downcast::<gtk4::CheckButton>() {
            out.push(b);
        }
        child = w.next_sibling();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_as_people_write_them() {
        assert_eq!(number_text(2.0), "2");
        assert_eq!(number_text(1.5), "1.5");
    }
}
