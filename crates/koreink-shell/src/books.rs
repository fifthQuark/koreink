// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Books tab, the home page (docs/10 "Home pages", docs/19). Settings > Home Page chooses
//! between two built-in pages and turns their sections on or off and orders them:
//!
//! - **Book list** (the default, `Main.png`): Continue Reading, the last opened book, wide; then
//!   Recent Books, a grid of covers in pages, with Search.
//! - **Current book** (`HomeCurrentBook.png`): the book being read, large, with Continue; then
//!   Recent, four covers; then a row to the Library.
//!
//! Books come from the book folders, read into the library database on a worker thread; the
//! folders are watched, without polling. Tapping a book opens it in the default reader and notes
//! when it was opened; pressing and holding one opens its details in the Library.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use gtk4::gio;
use gtk4::prelude::*;
use koreink_library::{Book, Library, now};
use koreink_text::{Text, tr};

use crate::sources;
use crate::ui::{Footer, Ui};

/// How many books Recent shows on the Current book page, and the columns of Book list's grid.
pub const RECENT: usize = 4;

/// The most books Recent Books lists on the Book list page, over its pages.
const LISTED: usize = 240;

/// The two built-in home pages (docs/10 "Home pages").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HomePage {
    /// Continue Reading, wide, then Recent Books in pages. The default.
    #[default]
    BookList,
    /// The book being read, large, then four recent books and the Library.
    CurrentBook,
}

impl HomePage {
    /// Both, in the order Settings shows them.
    pub const ALL: [HomePage; 2] = [HomePage::BookList, HomePage::CurrentBook];

    /// How it is saved.
    fn key(self) -> &'static str {
        match self {
            HomePage::BookList => "book-list", // text-check: not for people
            HomePage::CurrentBook => "current-book", // text-check: not for people
        }
    }
}

/// A section of the home page, which Settings turns on or off and orders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    /// The last opened book.
    Continue,
    /// Books opened lately.
    Recent,
}

impl Section {
    /// Every section, in the standard order.
    pub const ALL: [Section; 2] = [Section::Continue, Section::Recent];

    /// How it is saved.
    fn key(self) -> &'static str {
        match self {
            Section::Continue => "continue-reading", // text-check: not for people
            Section::Recent => "recent-books",       // text-check: not for people
        }
    }
}

/// What Settings > Home Page chose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeChoice {
    /// The page.
    pub page: HomePage,
    /// Each section in its order, and whether it is shown.
    pub sections: Vec<(Section, bool)>,
}

impl Default for HomeChoice {
    fn default() -> HomeChoice {
        HomeChoice {
            page: HomePage::BookList,
            sections: Section::ALL.iter().map(|s| (*s, true)).collect(),
        }
    }
}

/// The saved order, such as `recent-books,continue-reading`: known sections in that order, each
/// once, then any left out in the standard order.
fn order_from(text: &str) -> Vec<Section> {
    let mut out: Vec<Section> = Vec::new();
    for word in text.split(',') {
        if let Some(s) = Section::ALL.iter().find(|s| s.key() == word.trim())
            && !out.contains(s)
        {
            out.push(*s);
        }
    }
    for s in Section::ALL {
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

/// The settings keys: the page, the order, and one switch for each section.
const PAGE_KEY: &str = "home_page"; // text-check: not for people
const ORDER_KEY: &str = "home_sections"; // text-check: not for people

fn shown_key(s: Section) -> String {
    format!("home_{}", s.key().replace('-', "_")) // text-check: not for people
}

/// Read Settings > Home Page. Anything missing or unknown keeps the default.
pub fn home_choice() -> HomeChoice {
    let Some(path) = crate::settings::path() else {
        return HomeChoice::default();
    };
    let page = crate::settings::text_value(&path, PAGE_KEY)
        .and_then(|k| HomePage::ALL.into_iter().find(|p| p.key() == k))
        .unwrap_or_default();
    let order = order_from(&crate::settings::text_value(&path, ORDER_KEY).unwrap_or_default());
    let sections = order
        .into_iter()
        .map(|s| (s, crate::settings::flag_or(&path, &shown_key(s), true)))
        .collect();
    HomeChoice { page, sections }
}

/// Save the home page.
pub fn save_home_page(page: HomePage) -> bool {
    crate::settings::path()
        .is_some_and(|p| crate::settings::save_text_value(&p, PAGE_KEY, page.key()).is_ok())
}

/// Save whether `section` is shown.
pub fn save_shown(section: Section, on: bool) -> bool {
    crate::settings::path()
        .is_some_and(|p| crate::settings::save_flag(&p, &shown_key(section), on).is_ok())
}

/// Save the order of the sections.
pub fn save_order(order: &[Section]) -> bool {
    let words: Vec<&str> = order.iter().map(|s| s.key()).collect();
    crate::settings::path()
        .is_some_and(|p| crate::settings::save_text_value(&p, ORDER_KEY, &words.join(",")).is_ok())
}

/// What runs for one book, given its fingerprint.
type OnBook = Rc<dyn Fn(String)>;

/// What the page shows, read from the library.
#[derive(Debug, Clone, Default)]
struct Shelf {
    current: Option<Book>,
    /// Opened books, most recent first, then the newest never opened, leaving out `current`.
    recent: Vec<Book>,
    count: u64,
}

/// The Books tab.
pub struct Books {
    text: Rc<Text>,
    folders: RefCell<Vec<PathBuf>>,
    shelf: RefCell<Option<Shelf>>,
    busy: Cell<bool>,
    again: Cell<bool>,
    redraw: RefCell<Option<Rc<dyn Fn()>>>,
    to_library: RefCell<Option<Rc<dyn Fn()>>>,
    to_search: RefCell<Option<Rc<dyn Fn()>>>,
    to_stats: RefCell<Option<Rc<dyn Fn()>>>,
    to_details: RefCell<Option<OnBook>>,
    monitors: RefCell<Vec<gio::FileMonitor>>,
    /// The page of Recent Books shown, from 1.
    page: Cell<u32>,
}

impl std::fmt::Debug for Books {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Books")
            .field("folders", &self.folders)
            .field("busy", &self.busy)
            .finish_non_exhaustive()
    }
}

fn read_shelf(folders: &[PathBuf]) -> Result<Shelf, String> {
    let mut lib = Library::open_default().map_err(|e| e.to_string())?;
    lib.scan(folders).map_err(|e| e.to_string())?;
    let current = lib.current().map_err(|e| e.to_string())?;
    let skip = current.as_ref().map(|b| b.fingerprint.clone());
    let recent = lib
        .recent(LISTED, skip.as_deref())
        .map_err(|e| e.to_string())?;
    let count = lib.count().map_err(|e| e.to_string())?;
    Ok(Shelf {
        current,
        recent,
        count,
    })
}

fn author_line(book: &Book) -> String {
    book.authors.join(", ")
}

/// Open `book` with `app`, or the default reader, and note when it was opened. `then` runs once
/// that is saved. Nothing is noted when the book could not be opened.
pub fn open_book(
    text: &Rc<Text>,
    book: &Book,
    app: Option<&gio::AppInfo>,
    then: impl FnOnce() + 'static,
) {
    let file = gio::File::for_path(&book.path);
    // In Reading mode the compositor starts the built-in reader itself, locked, so it is shown
    // while every other app stays hidden (docs/18).
    let started = if crate::people::locked() {
        crate::people::open_locked(&book.path)
    } else {
        match app {
            Some(app) => crate::launch::launch(app, &[file]),
            None => {
                gio::AppInfo::launch_default_for_uri(&file.uri(), None::<&gio::AppLaunchContext>)
            }
        }
    };
    if let Err(e) = started {
        eprintln!(
            "{}",
            tr!(
                text,
                "shell-books-cannot-open",
                title = book.title.as_str(),
                reason = e.to_string()
            )
        );
        return;
    }
    let (kind, _) = gio::content_type_guess(Some(&book.path), None);
    crate::reading::opened(&book.fingerprint, app, &kind);
    let fp = book.fingerprint.clone();
    gtk4::glib::spawn_future_local(async move {
        let changed = gio::spawn_blocking(move || {
            Library::open_default()
                .and_then(|mut l| l.opened(&fp, now()))
                .ok()
                .flatten()
                .map(|s| (fp, s))
        })
        .await
        .ok()
        .flatten();
        if let Some((fp, status)) = changed {
            crate::reading::status_changed(fp, status);
        }
        then();
    });
}

impl Books {
    /// The tab, for the book folder.
    pub fn new(text: Rc<Text>) -> Rc<Books> {
        let books = Rc::new(Books {
            text,
            folders: RefCell::new(sources::book_folders()),
            shelf: RefCell::new(None),
            busy: Cell::new(false),
            again: Cell::new(false),
            redraw: RefCell::new(None),
            to_library: RefCell::new(None),
            to_search: RefCell::new(None),
            to_stats: RefCell::new(None),
            to_details: RefCell::new(None),
            monitors: RefCell::new(Vec::new()),
            page: Cell::new(1),
        });
        books.watch();
        books
    }

    /// Show the Library row, which runs `go` (docs/19: Library is its own tab).
    pub fn set_library(&self, go: Rc<dyn Fn()>) {
        self.to_library.replace(Some(go));
    }

    /// Search, which runs `go`: the Library's search, over every book.
    pub fn set_search(&self, go: Rc<dyn Fn()>) {
        self.to_search.replace(Some(go));
    }

    /// The chart button beside Search, which runs `go`: Reading stats (docs/10).
    pub fn set_stats(&self, go: Rc<dyn Fn()>) {
        self.to_stats.replace(Some(go));
    }

    /// Press and hold on a book runs `go` with its fingerprint: its details in the Library.
    pub fn set_details(&self, go: OnBook) {
        self.to_details.replace(Some(go));
    }

    /// Back to the first page of Recent Books.
    pub fn go_home(&self) {
        self.page.set(1);
    }

    /// Use the book folders as set in Settings now.
    pub fn folders_changed(self: &Rc<Self>) {
        *self.folders.borrow_mut() = sources::book_folders();
        self.watch();
        self.refresh();
    }

    /// Watch the book folders, so a new book shows up after one redraw.
    fn watch(self: &Rc<Self>) {
        self.monitors.borrow_mut().clear();
        let main = sources::book_folder();
        for folder in self.folders.borrow().iter() {
            // Only the main folder is made when missing; an added one may be a card not put in.
            if Some(folder) == main.as_ref() {
                let _ = std::fs::create_dir_all(folder);
            }
            let Ok(m) = gio::File::for_path(folder)
                .monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
            else {
                continue;
            };
            let weak = Rc::downgrade(self);
            m.connect_changed(move |_, _, _, event| {
                if matches!(
                    event,
                    gio::FileMonitorEvent::ChangesDoneHint
                        | gio::FileMonitorEvent::Deleted
                        | gio::FileMonitorEvent::MovedIn
                        | gio::FileMonitorEvent::MovedOut
                        | gio::FileMonitorEvent::Renamed
                ) && let Some(books) = weak.upgrade()
                {
                    books.refresh();
                }
            });
            self.monitors.borrow_mut().push(m);
        }
    }

    /// Read the book folders again, then redraw.
    pub fn refresh(self: &Rc<Self>) {
        if self.busy.replace(true) {
            self.again.set(true);
            return;
        }
        let folders = self.folders.borrow().clone();
        let me = Rc::clone(self);
        gtk4::glib::spawn_future_local(async move {
            let got = gio::spawn_blocking(move || read_shelf(&folders)).await;
            match got {
                Ok(Ok(shelf)) => {
                    me.shelf.replace(Some(shelf));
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
            let redraw = me.redraw.borrow().clone();
            if let Some(r) = redraw {
                r();
            }
        });
    }

    /// Open `book` in the default reader, and note that it was opened.
    fn open(self: &Rc<Self>, book: &Book) {
        let me = Rc::clone(self);
        open_book(&self.text, book, None, move || me.refresh());
    }

    fn cover(self: &Rc<Self>, ui: &Ui, book: &Book, caption: bool, width: i32) -> gtk4::Button {
        let b = ui.book_cover(
            book.cover.as_deref(),
            &book.title,
            &author_line(book),
            caption,
            width,
        );
        let me = Rc::clone(self);
        let opened = book.clone();
        b.connect_clicked(move |_| me.open(&opened));
        self.hold_for_details(ui, &b, book);
        b
    }

    /// Press and hold on `widget` opens the book's details (docs/10).
    fn hold_for_details(&self, ui: &Ui, widget: &gtk4::Button, book: &Book) {
        let to = self.to_details.borrow().clone();
        if let Some(go) = to {
            let fp = book.fingerprint.clone();
            let name = if book.authors.is_empty() {
                book.title.clone()
            } else {
                tr!(
                    self.text,
                    "shell-book-by",
                    title = book.title.as_str(),
                    author = author_line(book)
                )
            };
            ui.on_hold(widget, &name, Rc::new(move || go(fp.clone())));
        }
    }

    fn redraw(&self) {
        let r = self.redraw.borrow().clone();
        if let Some(r) = r {
            r();
        }
    }

    /// The Current book page (`HomeCurrentBook.png`): the book being read, large, with
    /// Continue; Recent, four covers; and the Library row at the foot. The sections follow
    /// Settings > Home Page.
    #[expect(
        clippy::too_many_arguments,
        reason = "one page, laid out from its parts"
    )]
    fn current_book_page(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        tabs: &gtk4::Box,
        shelf: &Shelf,
        choice: &HomeChoice,
        width: i32,
        height: i32,
    ) {
        let t = &self.text;
        let gap = ui.tokens.gap as i32;
        let shown = |s: Section| choice.sections.iter().any(|(x, on)| *x == s && *on);
        // Recent first, so the current book can take the height that is left.
        let mut recent: Vec<gtk4::Widget> = Vec::new();
        if shown(Section::Recent) && !shelf.recent.is_empty() {
            // On a new device nothing has been opened yet: the newest books are shown instead.
            let opened = shelf.recent.iter().any(|b| b.opened.is_some());
            let heading = ui.heading(&if opened {
                tr!(t, "shell-books-recent")
            } else {
                tr!(t, "shell-books-newest")
            });
            heading.set_accessible_role(gtk4::AccessibleRole::Heading);
            recent.push(heading.upcast());
            let columns = i32::try_from(RECENT).unwrap_or(4);
            let cell = ((width - (columns - 1) * gap * 2) / columns).max(1);
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 2);
            row.set_homogeneous(true);
            for book in shelf.recent.iter().take(RECENT) {
                let c = self.cover(ui, book, true, cell);
                c.set_valign(gtk4::Align::Start);
                row.append(&c);
            }
            recent.push(row.upcast());
        }
        let mut foot: Vec<gtk4::Widget> = Vec::new();
        let to_library = self.to_library.borrow().clone();
        if let Some(go) = to_library {
            let row = ui.row(
                &tr!(t, "shell-tab-library"),
                &tr!(t, "shell-books-library", count = shelf.count),
                true,
            );
            row.connect_clicked(move |_| go());
            let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            panel.add_css_class("ki-group");
            panel.set_overflow(gtk4::Overflow::Hidden);
            panel.append(&row);
            let spacer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            spacer.set_vexpand(true);
            foot.push(spacer.upcast());
            foot.push(panel.upcast());
        }
        let tabs_h = tabs.measure(gtk4::Orientation::Vertical, width).1;
        let lower_h: i32 = recent
            .iter()
            .chain(foot.iter())
            .map(|w| w.measure(gtk4::Orientation::Vertical, width).1 + gap * 2)
            .sum();

        let mut top: Option<gtk4::Box> = None;
        if let Some(book) = shelf.current.as_ref().filter(|_| shown(Section::Continue)) {
            let room = height - tabs_h - lower_h - gap * 4;
            let cover_w = (width * 42 / 100).min(room * 3 / 4).max(gap * 4);
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 3);
            // The spacer inside must not make the row take the page's spare height.
            row.set_vexpand(false);
            let cover = self.cover(ui, book, false, cover_w);
            cover.set_valign(gtk4::Align::Start);
            row.append(&cover);
            let side = gtk4::Box::new(gtk4::Orientation::Vertical, gap);
            side.set_hexpand(true);
            // A fixed width, so the wrapped title is measured at the width it gets, and the
            // side is never taller than the cover.
            side.set_size_request((width - cover_w - gap * 3).max(1), -1);
            let title = gtk4::Label::new(Some(&book.title));
            title.add_css_class("ki-big-title");
            title.set_xalign(0.0);
            title.set_wrap(true);
            title.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
            title.set_lines(4);
            title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            title.set_accessible_role(gtk4::AccessibleRole::Heading);
            side.append(&title);
            let author = author_line(book);
            if !author.is_empty() {
                let a = ui.paragraph(&author);
                a.set_lines(2);
                a.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                side.append(&a);
            }
            let spacer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            spacer.set_vexpand(true);
            side.append(&spacer);
            let go = ui.button(&tr!(t, "shell-books-continue"), true);
            ui.named(
                &go,
                &tr!(t, "shell-books-continue-book", title = book.title.as_str()),
            );
            let me = Rc::clone(self);
            let b = book.clone();
            go.connect_clicked(move |_| me.open(&b));
            side.append(&go);
            row.append(&side);
            top = Some(row);
        }
        for (section, on) in &choice.sections {
            match (section, on) {
                (Section::Continue, true) => {
                    if let Some(row) = top.take() {
                        page.append(&row);
                    }
                }
                (Section::Recent, true) => {
                    for w in recent.drain(..) {
                        page.append(&w);
                    }
                }
                _ => {}
            }
        }
        for w in foot {
            page.append(&w);
        }
    }

    /// The Book list page (`Main.png`): Continue Reading, the last opened book, wide; then
    /// Recent Books with Search, a grid of covers in pages. The sections follow Settings > Home
    /// Page.
    #[expect(
        clippy::too_many_arguments,
        reason = "one page, laid out from its parts"
    )]
    fn book_list_page(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        _tabs: &gtk4::Box,
        shelf: &Shelf,
        choice: &HomeChoice,
        width: i32,
        height: i32,
    ) {
        let gap = ui.tokens.gap as i32;
        let shown = |s: Section| choice.sections.iter().any(|(x, on)| *x == s && *on);
        let card = shelf
            .current
            .as_ref()
            .filter(|_| shown(Section::Continue))
            .map(|b| self.continue_card(ui, b, width));
        let mut grid: Vec<gtk4::Widget> = Vec::new();
        let mut footer: Option<gtk4::CenterBox> = None;
        if shown(Section::Recent) && !shelf.recent.is_empty() {
            let title = self.recent_title(ui, shelf);
            // How many rows of covers fit under everything else.
            let columns = i32::try_from(RECENT).unwrap_or(4);
            let spacing = gap * 2;
            let mut cell = ((width - (columns - 1) * spacing) / columns).max(1);
            // Sizes as the stylesheet draws them, measured before the page is shown.
            let tall = |w: &gtk4::Widget, across: i32| {
                crate::settings_tab::natural(w, gtk4::Orientation::Vertical, across)
            };
            let first_book = shelf.recent.first();
            let item_h = |cell: i32| {
                first_book.map_or(cell * 4 / 3, |b| {
                    tall(self.cover(ui, b, true, cell).upcast_ref(), cell)
                })
            };
            let footer_h = tall(ui.footer(Footer { page: 1, pages: 2 }).upcast_ref(), width);
            // Rows of covers sit closer than the page's parts, as in the design.
            let row_gap = gap;
            // The page as it stands holds the tabs and its own padding; then Continue Reading and
            // this section's title, each after the page's gap, and the gaps around the space
            // above the footer.
            let used = tall(page.upcast_ref(), width)
                + spacing
                + tall(title.upcast_ref(), width)
                + card
                    .as_ref()
                    .map_or(0, |c| tall(c.upcast_ref(), width) + spacing);
            let room = height - used - footer_h - spacing * 2;
            let mut rows = ((room + row_gap) / (item_h(cell) + row_gap)).max(1);
            // Where one row of full-width covers is all that fits, two rows of covers a little
            // smaller show more, as in the design.
            if rows < 2 {
                let caption_h = item_h(cell) - cell * 4 / 3;
                let mut smaller = ((room - row_gap) / 2 - caption_h) * 3 / 4;
                while smaller >= cell * 3 / 5 && 2 * item_h(smaller) + row_gap > room {
                    smaller -= gap;
                }
                if smaller >= cell * 3 / 5 {
                    cell = smaller;
                    rows = 2;
                }
            }
            let per_page = usize::try_from(rows * columns).unwrap_or(RECENT).max(1);
            let pages = u32::try_from(shelf.recent.len().div_ceil(per_page).max(1)).unwrap_or(1);
            let n = self.page.get().clamp(1, pages);
            self.page.set(n);
            let first = usize::try_from(n - 1).unwrap_or(0) * per_page;
            let body = gtk4::Grid::new();
            body.set_row_spacing(u32::try_from(row_gap).unwrap_or(0));
            body.set_column_spacing(u32::try_from(spacing).unwrap_or(0));
            body.set_column_homogeneous(true);
            let shown: Vec<&Book> = shelf.recent.iter().skip(first).take(per_page).collect();
            for (i, book) in shown.iter().enumerate() {
                let c = self.cover(ui, book, true, cell);
                c.set_valign(gtk4::Align::Start);
                c.set_halign(gtk4::Align::Center);
                let i = i32::try_from(i).unwrap_or(0);
                body.attach(&c, i % columns, i / columns, 1, 1);
            }
            // A short row starts at the reading side, left or right as the language reads,
            // instead of the few covers spreading out to the middle (D87).
            for i in i32::try_from(shown.len()).unwrap_or(i32::MAX)..columns {
                let empty = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
                empty.set_size_request(cell, -1);
                body.attach(&empty, i, 0, 1, 1);
            }
            let section = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            section.append(&title);
            section.append(&body);
            grid.push(section.upcast());
            if pages > 1 {
                let (f, prev, next) = ui.footer_parts(Footer { page: n, pages });
                for (button, to) in [
                    (prev, n.saturating_sub(1).max(1)),
                    (next, (n + 1).min(pages)),
                ] {
                    let me = Rc::clone(self);
                    button.connect_clicked(move |_| {
                        me.page.set(to);
                        me.redraw();
                    });
                }
                footer = Some(f);
            }
        }
        let mut card = card;
        for (section, on) in &choice.sections {
            match (section, on) {
                (Section::Continue, true) => {
                    if let Some(c) = card.take() {
                        page.append(&c);
                    }
                }
                (Section::Recent, true) => {
                    for w in grid.drain(..) {
                        page.append(&w);
                    }
                }
                _ => {}
            }
        }
        if let Some(f) = footer {
            let spacer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            spacer.set_vexpand(true);
            page.append(&spacer);
            page.append(&f);
        }
    }

    /// Continue Reading: the last opened book as one wide row, its cover at the start, the words
    /// Continue Reading, its title and author, and an arrow. One tap opens it.
    fn continue_card(self: &Rc<Self>, ui: &Ui, book: &Book, width: i32) -> gtk4::Button {
        let t = &self.text;
        let gap = ui.tokens.gap as i32;
        let b = gtk4::Button::new();
        b.add_css_class("ki-continue");
        b.set_overflow(gtk4::Overflow::Hidden);
        let inner = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 3);
        let words = gtk4::Box::new(gtk4::Orientation::Vertical, gap / 2);
        words.set_hexpand(true);
        words.set_valign(gtk4::Align::Center);
        words.set_margin_top(gap * 2);
        words.set_margin_bottom(gap * 2);
        let small = ui.text_label(&tr!(t, "shell-books-continue-reading"));
        small.set_xalign(0.0);
        words.append(&small);
        let title = gtk4::Label::new(Some(&book.title));
        title.add_css_class("ki-big-title");
        title.set_xalign(0.0);
        title.set_wrap(true);
        title.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        title.set_lines(2);
        title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        words.append(&title);
        let author = author_line(book);
        if !author.is_empty() {
            let a = ui.text_label(&author);
            a.set_xalign(0.0);
            words.append(&a);
        }
        // The cover is as tall as the words beside it, so the row stays low and two rows of
        // covers fit under it.
        let words_h = words.measure(gtk4::Orientation::Vertical, width * 3 / 4).1;
        let cover_w = (words_h * 3 / 4).clamp(gap * 4, width / 4);
        let cover = ui.cover(book.cover.as_deref(), cover_w);
        cover.set_valign(gtk4::Align::Center);
        // Space between the cover and the card's edge, as on the other sides (D87).
        cover.set_margin_start(gap * 2);
        cover.set_margin_top(gap * 2);
        cover.set_margin_bottom(gap * 2);
        inner.append(&cover);
        inner.append(&words);
        let arrow = ui.icon("caret-right", 5.0);
        arrow.set_valign(gtk4::Align::Center);
        arrow.set_margin_end(gap * 2);
        inner.append(&arrow);
        b.set_child(Some(&inner));
        ui.named(
            &b,
            &tr!(t, "shell-books-continue-book", title = book.title.as_str()),
        );
        let me = Rc::clone(self);
        let opened = book.clone();
        b.connect_clicked(move |_| me.open(&opened));
        self.hold_for_details(ui, &b, book);
        b
    }

    /// The title row of Recent Books: its heading, then Search and Reading stats.
    fn recent_title(self: &Rc<Self>, ui: &Ui, shelf: &Shelf) -> gtk4::Box {
        let t = &self.text;
        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
        // On a new device nothing has been opened yet: the newest books are shown instead.
        let opened = shelf.recent.iter().any(|b| b.opened.is_some());
        let heading = ui.heading(&if opened {
            tr!(t, "shell-books-recent-books")
        } else {
            tr!(t, "shell-books-newest")
        });
        heading.set_hexpand(true);
        heading.set_xalign(0.0);
        row.append(&heading);
        let to_search = self.to_search.borrow().clone();
        if let Some(go) = to_search {
            let search = ui.action("magnifying-glass", &tr!(t, "shell-library-search"));
            search.connect_clicked(move |_| go());
            row.append(&search);
        }
        let to_stats = self.to_stats.borrow().clone();
        if let Some(go) = to_stats {
            let stats = ui.action("chart-bar", &tr!(t, "shell-stats-title"));
            // The design shows the icon alone; its name stays for screen readers and the check.
            stats.set_child(Some(&ui.icon("chart-bar", crate::ui::ICON_MM)));
            stats.set_tooltip_text(Some(&tr!(t, "shell-stats-title")));
            stats.connect_clicked(move |_| go());
            row.append(&stats);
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
    ) -> gtk4::Box {
        self.redraw.replace(Some(redraw));
        let gap = ui.tokens.gap as i32;
        let page = gtk4::Box::new(gtk4::Orientation::Vertical, gap * 2);
        page.add_css_class("ki-page");
        page.set_vexpand(true);
        page.append(&tabs);
        let shelf = self.shelf.borrow().clone();
        let Some(shelf) = shelf else {
            // The first read is quick; nothing is drawn meanwhile, so nothing flashes.
            if !self.busy.get() {
                self.refresh();
            }
            return page;
        };
        let t = &self.text;
        if shelf.count == 0 {
            page.append(&ui.paragraph(&tr!(t, "shell-books-empty")));
            return page;
        }
        let choice = home_choice();
        match choice.page {
            HomePage::CurrentBook => {
                self.current_book_page(ui, &page, &tabs, &shelf, &choice, width, height)
            }
            HomePage::BookList => {
                self.book_list_page(ui, &page, &tabs, &shelf, &choice, width, height)
            }
        }
        page
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_saved_order_keeps_known_sections_once() {
        assert_eq!(order_from(""), Section::ALL.to_vec());
        assert_eq!(
            order_from("recent-books, continue-reading"),
            [Section::Recent, Section::Continue]
        );
        // Unknown words and repeats are passed over; a missing section goes at the end.
        assert_eq!(
            order_from("feeds,recent-books,recent-books"),
            [Section::Recent, Section::Continue]
        );
    }
}
