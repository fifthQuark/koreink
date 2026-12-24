// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Books tab, the home page (docs/10, docs/19, `HomeCurrentBook.png`): the book being read,
//! wide with its cover and Continue, then Recent, four covers. Books come from the book folder,
//! read into the library database on a worker thread; the folder is watched, without polling.
//! Tapping a book opens it in the default reader and notes when it was opened.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use gtk4::gio;
use gtk4::prelude::*;
use koreink_library::{Book, Library, now};
use koreink_text::{Text, tr};

use crate::sources;
use crate::ui::Ui;

/// How many books Recent shows.
pub const RECENT: usize = 4;

/// What the page shows, read from the library.
#[derive(Debug, Clone, Default)]
struct Shelf {
    current: Option<Book>,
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
    monitors: RefCell<Vec<gio::FileMonitor>>,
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
        .recent(RECENT, skip.as_deref())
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
    let started = match app {
        Some(app) => app.launch(&[file], None::<&gio::AppLaunchContext>),
        None => gio::AppInfo::launch_default_for_uri(&file.uri(), None::<&gio::AppLaunchContext>),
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
            monitors: RefCell::new(Vec::new()),
        });
        books.watch();
        books
    }

    /// Show the Library row, which runs `go` (docs/19: Library is its own tab).
    pub fn set_library(&self, go: Rc<dyn Fn()>) {
        self.to_library.replace(Some(go));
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
        let book = book.clone();
        b.connect_clicked(move |_| me.open(&book));
        b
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

        // Recent first, so the current book can take the height that is left.
        let mut lower: Vec<gtk4::Widget> = Vec::new();
        if !shelf.recent.is_empty() {
            // On a new device nothing has been opened yet: the newest books are shown instead.
            let opened = shelf.recent.iter().any(|b| b.opened.is_some());
            let heading = ui.heading(&if opened {
                tr!(t, "shell-books-recent")
            } else {
                tr!(t, "shell-books-newest")
            });
            heading.set_accessible_role(gtk4::AccessibleRole::Heading);
            lower.push(heading.upcast());
            let columns = i32::try_from(RECENT).unwrap_or(4);
            let cell = ((width - (columns - 1) * gap * 2) / columns).max(1);
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 2);
            row.set_homogeneous(true);
            for book in &shelf.recent {
                let c = self.cover(ui, book, true, cell);
                c.set_valign(gtk4::Align::Start);
                row.append(&c);
            }
            lower.push(row.upcast());
        }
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
            panel.append(&row);
            let spacer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            spacer.set_vexpand(true);
            lower.push(spacer.upcast());
            lower.push(panel.upcast());
        }
        let tabs_h = tabs.measure(gtk4::Orientation::Vertical, width).1;
        let lower_h: i32 = lower
            .iter()
            .map(|w| w.measure(gtk4::Orientation::Vertical, width).1 + gap * 2)
            .sum();

        if let Some(book) = &shelf.current {
            let room = height - tabs_h - lower_h - gap * 4;
            let cover_w = (width * 42 / 100).min(room * 3 / 4).max(gap * 4);
            let top = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 3);
            // The spacer inside must not make the row take the page's spare height.
            top.set_vexpand(false);
            let cover = self.cover(ui, book, false, cover_w);
            cover.set_valign(gtk4::Align::Start);
            top.append(&cover);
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
            top.append(&side);
            page.append(&top);
        }
        for w in lower {
            page.append(&w);
        }
        page
    }
}
