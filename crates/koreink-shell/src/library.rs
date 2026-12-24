// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Library tab (docs/19, `Library*.png`, `SeriesBooks.png`, `BookDetails.png`,
//! `AddToCollection.png`): every book, in five views (Title, Author, Series, Collections and
//! Opened), each in pages that fit the screen. A tap opens a book; pressing and holding one opens
//! its details, with its series, collections and status. Search covers title, author, series and
//! collection names. Sort and filter, removing books and editing details come later.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use koreink_library::{
    Book, Collection, Group, Library, Status, by_author, by_opened, by_series, by_title,
};
use koreink_text::{Text, tr};

use crate::books::open_book;
use crate::sources;
use crate::ui::{Choice, Footer, Ui};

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
    /// A book's status.
    Status { fp: String },
    /// Readers that can open a book.
    OpenWith { fp: String },
    /// Making a collection, over the page below; the book, if any, goes into it.
    NewCollection { fp: Option<String> },
    /// Search.
    Search { query: String, page: u32 },
}

/// What the tab shows, read from the library database.
#[derive(Debug, Clone, Default)]
struct Data {
    books: Vec<Book>,
    collections: Vec<Collection>,
    members: HashMap<String, Vec<i64>>,
}

impl Data {
    fn book(&self, fp: &str) -> Option<&Book> {
        self.books.iter().find(|b| b.fingerprint == fp)
    }
}

/// A change to the database, made on a worker thread.
#[derive(Debug, Clone)]
enum Change {
    Status(String, Status),
    InCollection(i64, String, bool),
    NewCollection(String, Option<String>),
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
    folders: Vec<PathBuf>,
    view: Cell<View>,
    page: Cell<u32>,
    stack: RefCell<Vec<Screen>>,
    data: RefCell<Option<Data>>,
    busy: Cell<bool>,
    again: Cell<bool>,
    typed: RefCell<String>,
    redraw: RefCell<Option<Rc<dyn Fn()>>>,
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
    Ok(Data {
        books: lib.all().map_err(|e| e.to_string())?,
        collections: lib.collections().map_err(|e| e.to_string())?,
        members: lib.memberships().map_err(|e| e.to_string())?,
    })
}

fn apply(change: Change) -> Result<(), String> {
    let mut lib = Library::open_default().map_err(|e| e.to_string())?;
    match change {
        Change::Status(fp, s) => lib.set_status(&fp, s),
        Change::InCollection(id, fp, on) => lib.set_in_collection(id, &fp, on),
        Change::NewCollection(name, fp) => match lib.new_collection(&name) {
            Ok(Some(id)) => match fp {
                Some(fp) => lib.set_in_collection(id, &fp, true),
                None => Ok(()),
            },
            Ok(None) => Ok(()),
            Err(e) => Err(e),
        },
    }
    .map_err(|e| e.to_string())
}

impl LibraryTab {
    /// The tab, for the book folder.
    pub fn new(text: Rc<Text>) -> Rc<LibraryTab> {
        Rc::new(LibraryTab {
            text,
            folders: sources::book_folder().into_iter().collect(),
            view: Cell::new(View::Title),
            page: Cell::new(1),
            stack: RefCell::new(Vec::new()),
            data: RefCell::new(None),
            busy: Cell::new(false),
            again: Cell::new(false),
            typed: RefCell::new(String::new()),
            redraw: RefCell::new(None),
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
    }

    fn redraw(&self) {
        let r = self.redraw.borrow().clone();
        if let Some(r) = r {
            r();
        }
    }

    /// Read the library again, then redraw.
    pub fn refresh(self: &Rc<Self>) {
        if self.busy.replace(true) {
            self.again.set(true);
            return;
        }
        let folders = self.folders.clone();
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
                eprintln!(
                    "{}",
                    tr!(me.text, "shell-library-cannot-change", reason = reason)
                );
            }
            me.refresh();
        });
    }

    fn push(self: &Rc<Self>, s: Screen) {
        if self.stack.borrow().last() != Some(&s) {
            self.stack.borrow_mut().push(s);
        }
        self.redraw();
    }

    fn back(self: &Rc<Self>) {
        let left = self.stack.borrow_mut().pop();
        if matches!(left, Some(Screen::NewCollection { .. })) {
            self.typed.borrow_mut().clear();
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

    fn book_grid(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        books: &[Book],
        width: i32,
        height: i32,
        n: u32,
    ) {
        let (columns, cell) = ui.grid_cell(width);
        let probe = ui.book_cover(None, "M", "", true, cell);
        let tile_h = probe.measure(gtk4::Orientation::Vertical, cell).1.max(1);
        let per_row = usize::try_from(columns).unwrap_or(1);
        let (shown, footer) = self.paged(
            ui,
            page,
            books,
            per_row,
            tile_h,
            ui.tokens.gap as i32 * 2,
            width,
            height,
            n,
        );
        let tiles: Vec<gtk4::Widget> = shown
            .iter()
            .map(|b| self.cover(ui, b, cell).upcast())
            .collect();
        let grid = ui.grid(tiles, width);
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
        row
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
        let top = self.stack.borrow().last().cloned();
        match top {
            None => {
                page.append(&tabs);
                page.append(&self.views_row(ui));
                self.view_page(ui, &page, &data, width, height);
            }
            Some(Screen::NewCollection { fp }) => {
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
                overlay.add_overlay(&self.new_collection(ui, fp));
                return overlay.upcast();
            }
            Some(s) => self.screen_page(ui, &page, &data, s, width, height),
        }
        page.upcast()
    }

    fn view_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, data: &Data, width: i32, height: i32) {
        let t = &self.text;
        let n = self.page.get();
        match self.view.get() {
            View::Title => {
                page.append(
                    &self.header(ui, &tr!(t, "shell-library-books", count = data.books.len())),
                );
                let books = by_title(data.books.clone(), key);
                self.book_grid(ui, page, &books, width, height, n);
            }
            View::Opened => {
                page.append(&self.header(ui, &tr!(t, "shell-library-last-opened")));
                let books = by_opened(data.books.clone());
                self.book_grid(ui, page, &books, width, height, n);
            }
            View::Author => {
                let groups = by_author(data.books.clone(), key);
                let named = groups.iter().filter(|g| g.name.is_some()).count();
                page.append(&self.header(ui, &tr!(t, "shell-library-authors", count = named)));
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
                let groups = by_series(data.books.clone(), key);
                let named = groups.iter().filter(|g| g.name.is_some()).count();
                page.append(&self.header(ui, &tr!(t, "shell-library-series-count", count = named)));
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
                let add = self.new_collection_button(ui, None);
                self.row_list(ui, page, rows, Some(add.upcast_ref()), width, height, n);
            }
        }
    }

    fn new_collection_button(self: &Rc<Self>, ui: &Ui, fp: Option<String>) -> gtk4::Button {
        let add = ui.action("plus", &tr!(self.text, "shell-library-new-collection"));
        add.set_css_classes(&["ki-button"]);
        let me = Rc::clone(self);
        add.connect_clicked(move |_| me.push(Screen::NewCollection { fp: fp.clone() }));
        add
    }

    fn new_collection(self: &Rc<Self>, ui: &Ui, fp: Option<String>) -> gtk4::Box {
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
            me.change(Change::NewCollection(name, fp.clone()));
            me.back();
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
                let books = by_author(data.books.clone(), key)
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
                let books = by_title(books, key);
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
                let note = ui.paragraph(&tr!(t, "shell-library-series-note"));
                self.row_list(ui, page, rows, Some(note.upcast_ref()), width, height, n);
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
                page.append(&self.new_collection_button(ui, Some(fp)));
                page.append(&ui.paragraph(&tr!(t, "shell-library-collections-note")));
            }
            Screen::Status { fp } => {
                page.append(&self.title_row(ui, &tr!(t, "shell-library-row-status")));
                let Some(book) = data.book(&fp) else { return };
                let options: Vec<Choice> = STATUSES
                    .iter()
                    .map(|s| Choice {
                        name: status_name(t, *s),
                        note: String::new(),
                    })
                    .collect();
                let selected = STATUSES.iter().position(|s| *s == book.status).unwrap_or(0);
                let body = ui.choice_page(None, &options, selected, &[]);
                // Each option sets the status and goes back, applied at once (Choice template).
                if let Some(panel) = body.first_child() {
                    let mut child = panel.first_child();
                    let mut i = 0;
                    while let Some(w) = child {
                        if let Ok(b) = w.clone().downcast::<gtk4::CheckButton>() {
                            let me = Rc::clone(self);
                            let (fp, status) = (fp.clone(), STATUSES[i.min(STATUSES.len() - 1)]);
                            b.connect_toggled(move |b| {
                                if b.is_active() {
                                    me.change(Change::Status(fp.clone(), status));
                                    me.back();
                                }
                            });
                        }
                        i += 1;
                        child = w.next_sibling();
                    }
                }
                page.append(&body);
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
            Screen::NewCollection { .. } => {}
        }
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

        let mut rows: Vec<gtk4::Widget> = Vec::new();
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
        row.connect_clicked(move |_| me.push(Screen::Status { fp: fp.clone() }));
        rows.push(row.upcast());
        let body = ui.detail(
            &pic,
            &book.title,
            &facts,
            &[read, other],
            crate::ui::Group {
                heading: None,
                rows,
            },
            None,
        );
        page.append(&body);
    }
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
