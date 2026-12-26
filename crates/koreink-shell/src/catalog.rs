// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Catalog tab (docs/12, design `Catalog`, `CatalogSearch`): search every source, the sources
//! the person added, and pages below them to browse a source, see a book and download it into the
//! book folder. Version 1 has OPDS catalogs only (docs/20).
//!
//! The plugin draws nothing: it sends items, and these pages lay them out with the shell's own
//! components. Every page fits the screen; long lists turn pages with the footer.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gdk, gio, glib};
use koreink_plugin::protocol::{self, Content, ErrorKind, FieldKind, Item, ItemKind, SetupReply};
use koreink_text::{Text, tr};
use serde_json::{Map, Value};

use crate::sources::{self, CallError, Source};
use crate::ui::{Footer, Group, Ui};

/// What a page in the Catalog tab shows.
#[derive(Debug, Clone)]
enum Screen {
    /// The tab itself: search, sources, Add source.
    Sources { list: Option<Vec<Item>> },
    /// A folder of a source, or search results.
    Items {
        title: String,
        from: From,
        list: Vec<Item>,
        next: Option<String>,
        loaded: bool,
        page: u32,
    },
    /// One book.
    Book {
        item: Box<Item>,
        picture: Option<PathBuf>,
        picture_tried: bool,
        format: usize,
        saved: Option<PathBuf>,
    },
    /// Adding a catalog: the plugin's setup fields. With `item`, changing that one, from its
    /// action `label`.
    Add {
        fields: Option<Vec<protocol::Field>>,
        code: Option<(String, String)>,
        item: Option<(String, String)>,
    },
    /// A source's actions, at the bottom over the tab, after a press and hold (D80).
    Actions { item: Box<Item> },
    /// The question before an action marked `confirm`, such as removing a catalog.
    Confirm {
        item: Box<Item>,
        action: protocol::ItemAction,
    },
}

#[derive(Debug, Clone)]
enum From {
    Folder(String),
    Search(String),
}

/// The Catalog tab and the pages below it.
pub struct Catalog {
    source: Option<Source>,
    text: Rc<Text>,
    stack: RefCell<Vec<Screen>>,
    busy: Cell<bool>,
    note: RefCell<Option<String>>,
    redraw: RefCell<Option<Rc<dyn Fn()>>>,
    /// Values typed on the Add page, kept while it is drawn again.
    typed: RefCell<HashMap<String, Value>>,
    /// Changes each time another page is shown, so a late answer never lands on the wrong page.
    serial: Cell<u64>,
    /// A source was added from first start's own-server step (D86).
    added_in_setup: Cell<bool>,
    /// The Add form is shown inside first start.
    in_setup: Cell<bool>,
}

impl std::fmt::Debug for Catalog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Catalog")
            .field("depth", &self.stack.borrow().len())
            .finish()
    }
}

/// A short name for a book format, from its media type.
fn format_name(media_type: &str) -> &str {
    // text-check: not for people (format names, the same in every language)
    match media_type {
        "application/epub+zip" => "EPUB",
        "application/kepub+zip" => "KEPUB",
        "application/pdf" => "PDF",
        "application/x-fictionbook+xml"
        | "application/x-zip-compressed-fb2"
        | "application/fb2+zip" => "FB2",
        "application/x-mobipocket-ebook" => "MOBI",
        "application/vnd.amazon.ebook" | "application/x-mobi8-ebook" => "AZW3",
        "image/vnd.djvu" | "image/x-djvu" => "DjVu",
        "application/vnd.comicbook+zip" | "application/x-cbz" => "CBZ",
        "application/x-cbr" | "application/vnd.comicbook-rar" => "CBR",
        "application/rtf" => "RTF",
        "text/plain" => "TXT",
        other => other,
    }
}

impl Catalog {
    /// The tab for `source`, or a tab that says no catalogs can be used when there is none.
    pub fn new(source: Option<Source>, text: Rc<Text>) -> Rc<Catalog> {
        Rc::new(Catalog {
            source,
            text,
            stack: RefCell::new(vec![Screen::Sources { list: None }]),
            busy: Cell::new(false),
            note: RefCell::new(None),
            redraw: RefCell::new(None),
            typed: RefCell::new(HashMap::new()),
            serial: Cell::new(0),
            added_in_setup: Cell::new(false),
            in_setup: Cell::new(false),
        })
    }

    /// True when a source plugin is installed, so the tab is shown (docs/20: only what works).
    pub fn available(&self) -> bool {
        self.source.is_some()
    }

    /// True on a page below the tab, which shows a title row in place of the tabs.
    pub fn deep(&self) -> bool {
        self.stack.borrow().len() > 1
    }

    /// Back to the tab itself, as Home does when it is shown again.
    pub fn go_home(&self) {
        self.serial.set(self.serial.get() + 1);
        self.stack.borrow_mut().truncate(1);
        self.note.replace(None);
    }

    fn redraw(&self) {
        let r = self.redraw.borrow().clone();
        if let Some(r) = r {
            r();
        }
    }

    /// First start's own-server step: the Add source form, inside first start (D86). Once the
    /// server is added it says so instead.
    pub fn setup_add(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, redraw: Rc<dyn Fn()>) {
        self.redraw.replace(Some(redraw));
        self.in_setup.set(true);
        if self.added_in_setup.get() {
            page.append(&ui.paragraph(&tr!(self.text, "shell-setup-own-added")));
            return;
        }
        if !matches!(
            self.stack.borrow().last(),
            Some(Screen::Add { item: None, .. })
        ) {
            let mut st = self.stack.borrow_mut();
            st.truncate(1);
            st.push(Screen::Add {
                fields: None,
                code: None,
                item: None,
            });
        }
        self.load();
        let top = self.stack.borrow().last().cloned();
        if let Some(Screen::Add { fields, code, .. }) = top {
            self.add_page(ui, page, fields.as_deref(), code.as_ref(), None);
        }
    }

    /// True once a source was added in first start's own-server step.
    pub fn added_in_setup(&self) -> bool {
        self.added_in_setup.get()
    }

    /// First start is over: the Catalog tab starts from its list of sources.
    pub fn setup_over(&self) {
        if self.in_setup.replace(false) {
            self.typed.borrow_mut().clear();
            let mut st = self.stack.borrow_mut();
            st.truncate(1);
            st[0] = Screen::Sources { list: None };
        }
    }

    /// Open the Add source page, as after first start with My own server turned on.
    pub fn open_add(self: &Rc<Self>) {
        self.stack.borrow_mut().truncate(1);
        self.push(Screen::Add {
            fields: None,
            code: None,
            item: None,
        });
    }

    /// Add the catalog at `url` without asking anything, as the free books chosen at first
    /// start. A failure shows on the tab, as for Add source.
    /// Add free catalogs chosen during setup, one after another, by address and name. They are
    /// saved without being read first, so they are added even when the network is not up yet
    /// during setup (the owner, 2026-12-25); one that is there already is left as it is.
    pub fn add_sources(self: &Rc<Self>, list: &[(&str, &str)]) {
        let mut rest: Vec<(String, String)> = list
            .iter()
            .map(|(u, t)| ((*u).to_owned(), (*t).to_owned()))
            .collect();
        rest.reverse();
        self.add_next(rest);
    }

    fn add_next(self: &Rc<Self>, mut rest: Vec<(String, String)>) {
        let Some((url, title)) = rest.pop() else {
            return;
        };
        let mut answers = Map::new();
        answers.insert("url".to_owned(), Value::String(url)); // text-check: not for people (a field id)
        answers.insert("title".to_owned(), Value::String(title)); // text-check: not for people (a field id)
        answers.insert("check".to_owned(), Value::Bool(false)); // text-check: not for people (a field id)
        let Some(source) = self.source.clone() else {
            return;
        };
        let me = Rc::clone(self);
        // Not tied to the page shown: the person may move on while these are added.
        glib::spawn_future_local(async move {
            let _ = source.call(protocol::setup(Some(&answers))).await;
            if rest.is_empty() {
                // The sources list is read again when next shown.
                if let Some(Screen::Sources { list }) = me.stack.borrow_mut().first_mut() {
                    *list = None;
                }
                me.redraw();
            }
            me.add_next(rest);
        });
    }

    fn push(&self, s: Screen) {
        self.serial.set(self.serial.get() + 1);
        self.note.replace(None);
        self.stack.borrow_mut().push(s);
        self.redraw();
    }

    fn back(&self) {
        self.serial.set(self.serial.get() + 1);
        self.note.replace(None);
        {
            let mut st = self.stack.borrow_mut();
            if st.len() > 1
                && let Some(Screen::Add { .. }) = st.pop()
            {
                // Typed answers, passwords among them, are not kept after leaving the page.
                self.typed.borrow_mut().clear();
            }
        }
        self.redraw();
    }

    fn fail(&self, e: CallError) {
        let message = match e {
            CallError::Plugin(p) => p.message,
            CallError::Stopped => tr!(self.text, "shell-catalog-stopped"),
        };
        self.note.replace(Some(message));
    }

    /// Run `request` on the source, then `done` with the answer, on the main loop.
    fn ask(
        self: &Rc<Self>,
        request: Value,
        done: impl FnOnce(&Rc<Catalog>, Result<Value, CallError>) + 'static,
    ) {
        let Some(source) = self.source.clone() else {
            return;
        };
        self.busy.set(true);
        let me = Rc::clone(self);
        let serial = self.serial.get();
        glib::spawn_future_local(async move {
            let r = source.call(request).await;
            me.busy.set(false);
            // The person may have left the page meanwhile; the answer is then not for it.
            if me.serial.get() == serial {
                done(&me, r);
            }
            me.redraw();
        });
    }

    fn top_mut<R>(&self, f: impl FnOnce(&mut Screen) -> R) -> Option<R> {
        self.stack.borrow_mut().last_mut().map(f)
    }

    /// Start loading what the page shown needs, if it is missing.
    fn load(self: &Rc<Self>) {
        if self.busy.get() || self.note.borrow().is_some() {
            return;
        }
        let top = self.stack.borrow().last().cloned();
        match top {
            Some(Screen::Sources { list: None }) => {
                self.ask(protocol::list(None, None), |me, r| match r {
                    Ok(v) => {
                        let items = protocol::page(&v).items;
                        me.top_mut(|s| {
                            if let Screen::Sources { list } = s {
                                *list = Some(items);
                            }
                        });
                    }
                    Err(e) => me.fail(e),
                });
            }
            Some(Screen::Items {
                from,
                loaded: false,
                ..
            }) => {
                let request = match &from {
                    From::Folder(id) => protocol::list(Some(id), None),
                    From::Search(q) => protocol::search(q, None),
                };
                self.ask(request, |me, r| match r {
                    Ok(v) => {
                        let p = protocol::page(&v);
                        me.top_mut(|s| {
                            if let Screen::Items {
                                list,
                                next,
                                loaded,
                                title,
                                from,
                                ..
                            } = s
                            {
                                *list = p
                                    .items
                                    .into_iter()
                                    .filter(|i| {
                                        i.kind == ItemKind::Folder || i.kind == ItemKind::Book
                                    })
                                    .collect();
                                *next = p.next;
                                *loaded = true;
                                if let (From::Folder(_), Some(t)) = (from, p.title) {
                                    *title = t;
                                }
                            }
                        });
                    }
                    Err(e) => me.fail(e),
                });
            }
            Some(Screen::Book {
                item,
                picture_tried: false,
                ..
            }) => {
                let Some(dir) = self
                    .source
                    .as_ref()
                    .map(|s| s.download_dir().display().to_string())
                else {
                    return;
                };
                self.top_mut(|s| {
                    if let Screen::Book { picture_tried, .. } = s {
                        *picture_tried = true;
                    }
                });
                let folder = PathBuf::from(&dir);
                self.ask(protocol::cover(&item.id, &dir), move |me, r| {
                    let file = r
                        .ok()
                        .and_then(|v| protocol::cover_reply(&v))
                        .map(|f| folder.join(f));
                    me.top_mut(|s| {
                        if let Screen::Book { picture, .. } = s {
                            *picture = file;
                        }
                    });
                });
            }
            Some(Screen::Add {
                fields: None,
                code: None,
                item,
            }) => {
                let item = item.map(|(id, _)| id);
                self.ask(
                    protocol::setup_for(item.as_deref(), None),
                    |me, r| match r {
                        Ok(v) => me.setup_answer(&v),
                        Err(e) => me.fail(e),
                    },
                );
            }
            _ => {}
        }
    }

    fn setup_answer(&self, v: &Value) {
        match protocol::setup_reply(v) {
            SetupReply::Fields(f) => {
                self.top_mut(|s| {
                    if let Screen::Add { fields, .. } = s {
                        *fields = Some(f);
                    }
                });
            }
            SetupReply::Code { code, url } => {
                self.top_mut(|s| {
                    if let Screen::Add { code: c, .. } = s {
                        *c = Some((code, url));
                    }
                });
            }
            SetupReply::Done => {
                if self.in_setup.get() {
                    self.added_in_setup.set(true);
                }
                self.typed.borrow_mut().clear();
                let mut st = self.stack.borrow_mut();
                st.truncate(1);
                st[0] = Screen::Sources { list: None };
            }
        }
    }

    /// The page: the tab with `tabs` on top, or a page below it with a title row.
    pub fn body(
        self: &Rc<Self>,
        ui: &Ui,
        tabs: gtk4::Box,
        width: i32,
        height: i32,
        redraw: Rc<dyn Fn()>,
    ) -> gtk4::Box {
        self.redraw.replace(Some(redraw));
        self.load();
        let gap = ui.tokens.gap as i32;
        let page = gtk4::Box::new(gtk4::Orientation::Vertical, gap * 2);
        page.add_css_class("ki-page");
        page.set_vexpand(true);
        let top = self.stack.borrow().last().cloned();
        let Some(top) = top else { return page };
        // The title row of a page below the tab, with Back.
        let title = |t: &str| {
            let row = ui.title_row(t);
            if let Some(back) = row.first_child() {
                let me = Rc::clone(self);
                if let Ok(b) = back.downcast::<gtk4::Button>() {
                    b.connect_clicked(move |_| me.back());
                }
            }
            row
        };
        match &top {
            Screen::Sources { list } => {
                page.append(&tabs);
                self.sources_page(ui, &page, list.as_deref());
            }
            Screen::Items {
                title: t,
                list,
                next,
                loaded,
                page: n,
                ..
            } => {
                page.append(&title(t));
                let row_h = self.row_height(ui, width);
                self.items_page(ui, &page, list, next.as_deref(), *loaded, *n, height, row_h);
            }
            Screen::Book {
                item,
                picture,
                format,
                saved,
                ..
            } => {
                page.append(&title(&item.title));
                self.book_page(
                    ui,
                    &page,
                    item,
                    picture.as_ref(),
                    *format,
                    saved.as_ref(),
                    width,
                );
            }
            Screen::Add { fields, code, item } => {
                let heading = match item {
                    Some((_, label)) => label.clone(),
                    None => tr!(self.text, "shell-catalog-add-title"),
                };
                page.append(&title(&heading));
                let item = item.as_ref().map(|(id, _)| id.as_str());
                self.add_page(ui, &page, fields.as_deref(), code.as_ref(), item);
            }
            Screen::Actions { item } => {
                return self.over_sources(ui, tabs, self.actions_sheet(ui, item));
            }
            Screen::Confirm { item, action } => {
                return self.over_sources(ui, tabs, self.confirm(ui, item, action));
            }
        }
        page
    }

    /// `message` at the bottom over the tab's list of sources, which stays seen but takes no
    /// touches.
    fn over_sources(self: &Rc<Self>, ui: &Ui, tabs: gtk4::Box, message: gtk4::Box) -> gtk4::Box {
        let below = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 * 2);
        below.add_css_class("ki-page");
        below.set_vexpand(true);
        below.append(&tabs);
        let list = match self.stack.borrow().first() {
            Some(Screen::Sources { list }) => list.clone(),
            _ => None,
        };
        // Drawn as the tab is, with nothing waiting.
        let note = self.note.replace(None);
        self.sources_page(ui, &below, list.as_deref());
        self.note.replace(note);
        below.set_can_target(false);
        let overlay = gtk4::Overlay::new();
        overlay.set_child(Some(&below));
        message.set_valign(gtk4::Align::End);
        overlay.add_overlay(&message);
        overlay.set_vexpand(true);
        let outer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        outer.set_vexpand(true);
        outer.append(&overlay);
        outer
    }

    /// A source's actions, as rows in a sheet with a close button.
    fn actions_sheet(self: &Rc<Self>, ui: &Ui, item: &Item) -> gtk4::Box {
        let gap = ui.tokens.gap as i32;
        let sheet = gtk4::Box::new(gtk4::Orientation::Vertical, gap * 2);
        sheet.add_css_class("ki-bottom-sheet");
        let top = gtk4::Box::new(gtk4::Orientation::Horizontal, gap);
        let h = ui.heading(&item.title);
        h.add_css_class("ki-message-title");
        h.set_accessible_role(gtk4::AccessibleRole::Heading);
        h.set_hexpand(true);
        h.set_xalign(0.0);
        top.append(&h);
        let close = ui.icon_button("x", &tr!(self.text, "shell-library-cancel"));
        close.set_css_classes(&["ki-action"]);
        let me = Rc::clone(self);
        close.connect_clicked(move |_| me.back());
        top.append(&close);
        sheet.append(&top);
        let rows: Vec<gtk4::Widget> = item
            .actions
            .iter()
            .map(|a| {
                let r = ui.row(&a.label, "", !a.confirm);
                let me = Rc::clone(self);
                let (item, action) = (item.clone(), a.clone());
                r.connect_clicked(move |_| me.choose(&item, &action));
                r.upcast()
            })
            .collect();
        sheet.append(&ui.list(vec![Group {
            heading: None,
            rows,
        }]));
        let outer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        outer.set_vexpand(true);
        outer.append(&sheet);
        outer
    }

    /// An action chosen: setup opens the page that changes the item, `confirm` asks first, and
    /// anything else runs.
    fn choose(self: &Rc<Self>, item: &Item, action: &protocol::ItemAction) {
        self.stack.borrow_mut().pop();
        if action.setup {
            self.push(Screen::Add {
                fields: None,
                code: None,
                item: Some((item.id.clone(), action.label.clone())),
            });
        } else if action.confirm {
            self.push(Screen::Confirm {
                item: Box::new(item.clone()),
                action: action.clone(),
            });
        } else {
            self.run(item, action);
        }
    }

    /// The question before an action marked `confirm`.
    fn confirm(self: &Rc<Self>, ui: &Ui, item: &Item, action: &protocol::ItemAction) -> gtk4::Box {
        let t = &self.text;
        let cancel = ui.button(&tr!(t, "shell-library-cancel"), false);
        let me = Rc::clone(self);
        cancel.connect_clicked(move |_| me.back());
        let go = ui.button(&action.label, true);
        let me = Rc::clone(self);
        let (it, a) = (item.clone(), action.clone());
        go.connect_clicked(move |_| {
            me.stack.borrow_mut().pop();
            me.run(&it, &a);
        });
        let m = ui.message(
            &tr!(
                t,
                "shell-catalog-confirm-title",
                action = action.label.as_str()
            ),
            &tr!(t, "shell-catalog-confirm-words", name = item.title.as_str()),
            None,
            Some(&cancel),
            &go,
        );
        m.add_css_class("ki-page");
        m
    }

    /// Run `action` on `item`, then show the sources again, as they are now.
    fn run(self: &Rc<Self>, item: &Item, action: &protocol::ItemAction) {
        self.ask(protocol::action(&action.id, &item.id), |me, r| {
            match r {
                Ok(v) => {
                    if let Some(m) = protocol::action_reply(&v).message {
                        me.note.replace(Some(m));
                    }
                }
                Err(e) => me.fail(e),
            }
            let mut st = me.stack.borrow_mut();
            st.truncate(1);
            st[0] = Screen::Sources { list: None };
        });
        self.redraw();
    }

    /// Height of one list row, measured in the theme's font.
    fn row_height(&self, ui: &Ui, width: i32) -> i32 {
        let probe = ui.row("M", "M", true);
        probe.measure(gtk4::Orientation::Vertical, width).1.max(1)
    }

    fn note_or_wait(&self, ui: &Ui, page: &gtk4::Box) -> bool {
        if let Some(n) = self.note.borrow().as_ref() {
            let p = ui.paragraph(n);
            p.add_css_class("ki-note");
            page.append(&p);
            return true;
        }
        if self.busy.get() {
            page.append(&ui.progress(&tr!(self.text, "shell-catalog-wait")));
            return true;
        }
        false
    }

    fn sources_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, list: Option<&[Item]>) {
        let t = &self.text;
        // Search every source.
        let search = ui.field();
        search.set_placeholder_text(Some(&tr!(t, "shell-catalog-search")));
        search.set_primary_icon_name(Some("magnifying-glass-symbolic"));
        ui.named(&search, &tr!(t, "shell-catalog-search"));
        {
            let me = Rc::clone(self);
            search.connect_activate(move |e| {
                let q = e.text().trim().to_owned();
                if !q.is_empty() {
                    me.push(Screen::Items {
                        title: q.clone(),
                        from: From::Search(q),
                        list: Vec::new(),
                        next: None,
                        loaded: false,
                        page: 1,
                    });
                }
            });
        }
        page.append(&search);

        let head = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
        let h = ui.heading(&tr!(t, "shell-catalog-sources"));
        h.set_hexpand(true);
        head.append(&h);
        let add = ui.button(&tr!(t, "shell-catalog-add-source"), false);
        {
            let me = Rc::clone(self);
            add.connect_clicked(move |_| {
                me.push(Screen::Add {
                    fields: None,
                    code: None,
                    item: None,
                })
            });
        }
        head.append(&add);
        page.append(&head);

        if self.note_or_wait(ui, page) {
            if self.note.borrow().is_some() {
                // A failed list can be tried again.
                let again = ui.button(&tr!(t, "shell-catalog-again"), false);
                let me = Rc::clone(self);
                again.connect_clicked(move |_| {
                    me.note.replace(None);
                    me.redraw();
                });
                page.append(&again);
            }
            return;
        }
        let Some(list) = list else { return };
        if list.is_empty() {
            page.append(&ui.paragraph(&tr!(t, "shell-catalog-none")));
            return;
        }
        let rows: Vec<gtk4::Widget> = list
            .iter()
            .map(|item| {
                let r = ui.row(&item.title, &tr!(t, "shell-catalog-kind-opds"), true);
                // Press and hold shows what can be done with the source, such as editing it.
                if !item.actions.is_empty() {
                    let me = Rc::clone(self);
                    let it = item.clone();
                    ui.on_hold(
                        &r,
                        &item.title,
                        Rc::new(move || {
                            me.push(Screen::Actions {
                                item: Box::new(it.clone()),
                            });
                        }),
                    );
                }
                let me = Rc::clone(self);
                let item = item.clone();
                r.connect_clicked(move |_| {
                    me.push(Screen::Items {
                        title: item.title.clone(),
                        from: From::Folder(item.id.clone()),
                        list: Vec::new(),
                        next: None,
                        loaded: false,
                        page: 1,
                    });
                });
                r.upcast()
            })
            .collect();
        let can_change = list.iter().any(|i| !i.actions.is_empty());
        page.append(&ui.list(vec![Group {
            heading: None,
            rows,
        }]));
        // How to edit or remove a source, which a press and hold does (D86).
        if can_change {
            let hint = ui.paragraph(&tr!(t, "shell-catalog-hold-hint"));
            hint.add_css_class("ki-note");
            page.append(&hint);
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one page, laid out from its parts"
    )]
    fn items_page(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        list: &[Item],
        next: Option<&str>,
        loaded: bool,
        n: u32,
        height: i32,
        row_h: i32,
    ) {
        let t = &self.text;
        if !loaded || (self.busy.get() && list.is_empty()) {
            self.note_or_wait(ui, page);
            return;
        }
        if list.is_empty() {
            let words = match self.stack.borrow().last() {
                Some(Screen::Items {
                    from: From::Search(q),
                    ..
                }) => tr!(t, "shell-catalog-not-found", query = q.as_str()),
                _ => tr!(t, "shell-catalog-empty"),
            };
            page.append(&ui.paragraph(&words));
            self.note_or_wait(ui, page);
            return;
        }
        // Rows that fit between the title row, the footer, the gaps and the panel's border.
        let title_h = row_h;
        let footer_h = ui
            .footer(Footer { page: 1, pages: 2 })
            .measure(gtk4::Orientation::Vertical, 300)
            .1;
        let room =
            height - title_h - footer_h - 6 * ui.tokens.gap as i32 - 2 * ui.tokens.border as i32;
        let per_page = usize::try_from((room / row_h).max(1)).unwrap_or(1);
        let local_pages = u32::try_from(list.len().div_ceil(per_page))
            .unwrap_or(1)
            .max(1);
        let pages = local_pages + u32::from(next.is_some());
        let n = n.clamp(1, pages);
        let first = usize::try_from(n - 1).unwrap_or(0) * per_page;
        let rows: Vec<gtk4::Widget> = list
            .iter()
            .skip(first)
            .take(per_page)
            .map(|item| {
                let r = match item.kind {
                    ItemKind::Folder => ui.row(&item.title, "", true),
                    _ => ui.row(&item.title, item.author.as_deref().unwrap_or(""), true),
                };
                let me = Rc::clone(self);
                let item = item.clone();
                r.connect_clicked(move |_| {
                    if item.kind == ItemKind::Folder {
                        me.push(Screen::Items {
                            title: item.title.clone(),
                            from: From::Folder(item.id.clone()),
                            list: Vec::new(),
                            next: None,
                            loaded: false,
                            page: 1,
                        });
                    } else {
                        me.push(Screen::Book {
                            item: Box::new(item.clone()),
                            picture: None,
                            picture_tried: false,
                            format: 0,
                            saved: None,
                        });
                    }
                });
                r.upcast()
            })
            .collect();
        let body = ui.list(vec![Group {
            heading: None,
            rows,
        }]);
        body.set_vexpand(true);
        page.append(&body);
        self.note_or_wait(ui, page);
        if pages > 1 {
            let (footer, prev, nextb) = ui.footer_parts(Footer { page: n, pages });
            {
                let me = Rc::clone(self);
                prev.connect_clicked(move |_| me.turn(-1, None));
            }
            {
                let me = Rc::clone(self);
                let wanted_more = n >= local_pages;
                let token = next.map(str::to_owned);
                nextb.connect_clicked(move |_| {
                    me.turn(1, if wanted_more { token.clone() } else { None })
                });
            }
            page.append(&footer);
        }
    }

    /// Turn a list page; at the end of what is loaded, fetch the plugin's next page first.
    fn turn(self: &Rc<Self>, step: i32, fetch: Option<String>) {
        if self.busy.get() {
            return;
        }
        let Some(token) = fetch else {
            self.top_mut(|s| {
                if let Screen::Items { page, .. } = s {
                    *page = u32::try_from(i64::from(*page) + i64::from(step))
                        .unwrap_or(1)
                        .max(1);
                }
            });
            self.redraw();
            return;
        };
        let from = match self.stack.borrow().last() {
            Some(Screen::Items { from, .. }) => from.clone(),
            _ => return,
        };
        let request = match &from {
            From::Folder(id) => protocol::list(Some(id), Some(&token)),
            From::Search(q) => protocol::search(q, Some(&token)),
        };
        self.ask(request, |me, r| match r {
            Ok(v) => {
                let p = protocol::page(&v);
                me.top_mut(|s| {
                    if let Screen::Items {
                        list, next, page, ..
                    } = s
                    {
                        list.extend(
                            p.items
                                .into_iter()
                                .filter(|i| i.kind == ItemKind::Folder || i.kind == ItemKind::Book),
                        );
                        *next = p.next;
                        *page += 1;
                    }
                });
            }
            Err(e) => me.fail(e),
        });
        self.redraw();
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one page, laid out from its parts"
    )]
    fn book_page(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        item: &Item,
        picture: Option<&PathBuf>,
        format: usize,
        saved: Option<&PathBuf>,
        width: i32,
    ) {
        let t = &self.text;
        let pic_w = ui.px(40.0).min(width / 2);
        let pic: gtk4::Widget = match picture.and_then(|p| gdk::Texture::from_filename(p).ok()) {
            Some(tex) => {
                let p = gtk4::Picture::for_paintable(&tex);
                p.set_size_request(pic_w, pic_w * 4 / 3);
                p.set_content_fit(gtk4::ContentFit::Contain);
                p.set_valign(gtk4::Align::Start);
                ui.decorative(&p);
                p.upcast()
            }
            None => {
                let c = ui.cover_tile(
                    &item.title,
                    item.author.as_deref().unwrap_or(""),
                    false,
                    pic_w,
                );
                c.set_can_target(false);
                c.set_valign(gtk4::Align::Start);
                c.upcast()
            }
        };
        let mut facts = Vec::new();
        if let Some(a) = &item.author {
            facts.push(a.clone());
        }
        if let Some((s, i)) = &item.series {
            facts.push(match i {
                Some(i) => tr!(t, "shell-catalog-series", series = s.as_str(), number = *i),
                None => s.clone(),
            });
        }
        if let Some(size) = item.size {
            let mb = (size as f64 / 1_000_000.0 * 10.0).round() / 10.0;
            facts.push(tr!(t, "shell-catalog-size", megabytes = mb.max(0.1)));
        }
        let mut actions = Vec::new();
        match saved {
            Some(path) => {
                facts.push(tr!(t, "shell-catalog-saved"));
                let open = ui.button(&tr!(t, "shell-catalog-open"), true);
                let file = gio::File::for_path(path);
                open.connect_clicked(move |_| {
                    let _ = gio::AppInfo::launch_default_for_uri(
                        &file.uri(),
                        None::<&gio::AppLaunchContext>,
                    );
                });
                actions.push(open);
            }
            None => {
                let get = ui.button(&tr!(t, "shell-catalog-download"), true);
                get.set_sensitive(!self.busy.get());
                let me = Rc::clone(self);
                let id = item.id.clone();
                let wanted = item.formats.get(format).cloned();
                get.connect_clicked(move |_| me.download(&id, wanted.clone()));
                actions.push(get);
            }
        }
        let mut rows: Vec<gtk4::Widget> = Vec::new();
        if let Some(s) = &item.summary {
            let p = ui.paragraph(s);
            p.set_lines(6);
            p.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            rows.push(p.upcast());
        }
        let body = ui.detail(
            &pic,
            &item.title,
            &facts,
            &actions,
            Group {
                heading: None,
                rows,
            },
            None,
        );
        // Several formats: the person chooses; EPUB first, then PDF (docs/12).
        if item.formats.len() > 1 && saved.is_none() {
            let names: Vec<String> = item
                .formats
                .iter()
                .map(|f| format_name(f).to_owned())
                .collect();
            let seg = ui.segments(&names, format.min(names.len() - 1));
            let mut i = 0;
            let mut child = seg.first_child();
            while let Some(c) = child {
                let next = c.next_sibling();
                if let Ok(b) = c.downcast::<gtk4::Button>() {
                    let me = Rc::clone(self);
                    let index = i;
                    b.connect_clicked(move |_| {
                        me.top_mut(|s| {
                            if let Screen::Book { format, .. } = s {
                                *format = index;
                            }
                        });
                        me.redraw();
                    });
                }
                i += 1;
                child = next;
            }
            let label = ui.heading(&tr!(t, "shell-catalog-format"));
            body.append(&label);
            body.append(&seg);
        }
        page.append(&body);
        self.note_or_wait(ui, page);
    }

    fn download(self: &Rc<Self>, id: &str, format: Option<String>) {
        let Some(source) = self.source.as_ref() else {
            return;
        };
        let dir = source.download_dir().to_path_buf();
        let request = protocol::content(id, &dir.display().to_string(), format.as_deref());
        self.note.replace(None);
        self.ask(request, move |me, r| {
            let v = match r {
                Ok(v) => v,
                Err(e) => return me.fail(e),
            };
            let (file, media_type) = match protocol::content_reply(&v) {
                Some(Content::File {
                    file, media_type, ..
                }) => (file, media_type),
                _ => {
                    me.note.replace(Some(tr!(me.text, "shell-catalog-stopped")));
                    return;
                }
            };
            // The shell checks the type and size, and chooses the name (docs/12).
            if !media_type.as_deref().is_some_and(sources::is_book) {
                let _ = std::fs::remove_file(dir.join(&file));
                me.note
                    .replace(Some(tr!(me.text, "shell-catalog-not-book")));
                return;
            }
            let Some(folder) = sources::book_folder() else {
                return;
            };
            match sources::take_into(&dir.join(&file), &folder, &file) {
                Ok(path) => {
                    me.top_mut(|s| {
                        if let Screen::Book { saved, .. } = s {
                            *saved = Some(path);
                        }
                    });
                }
                Err(e) => {
                    me.note.replace(Some(tr!(
                        me.text,
                        "shell-catalog-cannot-save",
                        reason = e.to_string()
                    )));
                }
            }
        });
        self.redraw();
    }

    fn add_page(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        fields: Option<&[protocol::Field]>,
        code: Option<&(String, String)>,
        item: Option<&str>,
    ) {
        let t = &self.text;
        if self.source.as_ref().is_some_and(Source::unfenced) {
            let w = ui.paragraph(&tr!(t, "shell-catalog-unfenced"));
            w.add_css_class("ki-note");
            page.append(&w);
        }
        if let Some((c, url)) = code {
            page.append(&ui.paragraph(&tr!(
                t,
                "shell-catalog-code",
                url = url.as_str(),
                code = c.as_str()
            )));
            return;
        }
        let Some(fields) = fields else {
            self.note_or_wait(ui, page);
            return;
        };
        let form = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 * 2);
        type Getter = Box<dyn Fn() -> Option<Value>>;
        let mut getters: Vec<(String, Getter)> = Vec::new();
        for f in fields {
            let start = self
                .typed
                .borrow()
                .get(&f.id)
                .cloned()
                .or_else(|| f.value.clone());
            match &f.kind {
                FieldKind::Switch => {
                    let row = ui.switch_row(
                        &f.label,
                        start.as_ref().and_then(Value::as_bool).unwrap_or(false),
                    );
                    let sw = row
                        .last_child()
                        .and_then(|c| c.downcast::<gtk4::ToggleButton>().ok());
                    form.append(&row);
                    if let Some(sw) = sw {
                        getters.push((
                            f.id.clone(),
                            Box::new(move || Some(Value::Bool(sw.is_active()))),
                        ));
                    }
                }
                kind => {
                    let col = ui.text_field(&f.label, "");
                    let entry = col
                        .last_child()
                        .and_then(|c| c.downcast::<gtk4::Entry>().ok());
                    if let Some(e) = &entry {
                        if *kind == FieldKind::Password {
                            ui.password(e);
                        } else if f.id == "url" {
                            e.set_input_purpose(gtk4::InputPurpose::Url);
                        }
                        if let Some(Value::String(s)) = &start {
                            e.set_text(s);
                        }
                    }
                    form.append(&col);
                    if let Some(e) = entry {
                        let number = *kind == FieldKind::Number;
                        getters.push((
                            f.id.clone(),
                            Box::new(move || {
                                let s = e.text().to_string();
                                if number {
                                    s.trim().parse::<i64>().ok().map(Value::from)
                                } else {
                                    Some(Value::String(s))
                                }
                            }),
                        ));
                    }
                }
            }
        }
        page.append(&form);
        self.note_or_wait(ui, page);
        let add = ui.button(
            &if item.is_some() {
                tr!(t, "shell-catalog-save")
            } else {
                tr!(t, "shell-catalog-add")
            },
            true,
        );
        let item = item.map(str::to_owned);
        add.set_sensitive(!self.busy.get());
        let me = Rc::clone(self);
        add.connect_clicked(move |_| {
            let mut answers = Map::new();
            for (id, get) in &getters {
                if let Some(v) = get() {
                    answers.insert(id.clone(), v);
                }
            }
            // Kept so the page shows them again; passwords too, only in memory.
            *me.typed.borrow_mut() = answers
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            me.note.replace(None);
            me.ask(
                protocol::setup_for(item.as_deref(), Some(&answers)),
                |me, r| match r {
                    Ok(v) => me.setup_answer(&v),
                    Err(CallError::Plugin(e)) if e.kind == ErrorKind::SignIn => {
                        me.fail(CallError::Plugin(e))
                    }
                    Err(e) => me.fail(e),
                },
            );
            me.redraw();
        });
        // At the bottom of Catalog's page; in first start, right under the form, above Next.
        if !self.in_setup.get() {
            let spacer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            spacer.set_vexpand(true);
            page.append(&spacer);
        }
        page.append(&add);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_names() {
        assert_eq!(format_name("application/epub+zip"), "EPUB");
        assert_eq!(format_name("application/x-cbz"), "CBZ");
        assert_eq!(format_name("application/x-new"), "application/x-new");
    }
}
