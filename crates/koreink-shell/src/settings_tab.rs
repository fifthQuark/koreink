// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Settings tab (docs/10 "Home: Settings tab", docs/20 "Settings in version 1", `Settings.png`,
//! `DefaultReader.png`). One list, two levels deep at most; each row shows its current value. A
//! row is shown only when what it sets works on this device (docs/20): rows for front light,
//! warmth, screen modes, sleep screen, fonts, size of everything, page turn buttons, Wi-Fi,
//! keyboard, sleep and battery, and dictionaries come with their pages.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk4::gio;
use gtk4::prelude::*;
use koreink_text::{Text, tr};

use crate::sources;
use crate::ui::{Choice, Footer, Group, Ui};

/// Book formats with a reader each (docs/07, "What the user sees").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// EPUB.
    Epub,
    /// PDF.
    Pdf,
    /// Comic book archives.
    Comics,
    /// FB2, MOBI, DjVu and others.
    Other,
}

impl Format {
    const ALL: [Format; 4] = [Format::Epub, Format::Pdf, Format::Comics, Format::Other];

    /// The content types of the format; the first is the one asked about.
    fn types(self) -> &'static [&'static str] {
        match self {
            Format::Epub => &["application/epub+zip"],
            Format::Pdf => &["application/pdf"],
            Format::Comics => &["application/vnd.comicbook+zip", "application/x-cbz"],
            Format::Other => &[
                "application/x-fictionbook+xml",
                "application/x-mobipocket-ebook",
                "image/vnd.djvu",
            ],
        }
    }

    fn name(self, t: &Text) -> String {
        match self {
            Format::Epub => tr!(t, "shell-settings-format-epub"),
            Format::Pdf => tr!(t, "shell-settings-format-pdf"),
            Format::Comics => tr!(t, "shell-settings-format-comics"),
            Format::Other => tr!(t, "shell-settings-format-other"),
        }
    }

    /// Apps that open any of the format's types, each once, in a steady order.
    fn readers(self) -> Vec<gio::AppInfo> {
        let mut out: Vec<gio::AppInfo> = Vec::new();
        for ty in self.types() {
            for app in gio::AppInfo::all_for_type(ty) {
                if !out.iter().any(|a| a.id() == app.id()) {
                    out.push(app);
                }
            }
        }
        out
    }

    /// The app that opens the format now.
    fn default_reader(self) -> Option<gio::AppInfo> {
        self.types()
            .iter()
            .find_map(|ty| gio::AppInfo::default_for_type(ty, false))
    }

    /// Make `app` open the format, for every type of it the app can open. Saved in
    /// `~/.config/mimeapps.list`, so other apps follow it too (docs/07).
    fn set_reader(self, app: &gio::AppInfo) -> Result<(), String> {
        let can: Vec<String> = app
            .supported_types()
            .iter()
            .map(|s| s.to_string())
            .collect();
        let mut done = false;
        for ty in self.types() {
            if can.iter().any(|c| c == ty) || !done {
                app.set_as_default_for_type(ty).map_err(|e| e.to_string())?;
                done = true;
            }
        }
        Ok(())
    }
}

/// A page under the list.
#[derive(Debug, Clone, PartialEq)]
enum Screen {
    /// Default reader, one format at a time.
    Reader(Format),
    /// The book folders.
    Folders,
    /// Choosing a folder to add, showing `dir`, or the places to start from when `None`.
    Pick { dir: Option<PathBuf>, page: u32 },
    /// The interface language.
    Language,
    /// Storage and time.
    Storage,
    /// About.
    About,
}

/// A language offered on the Language page: its tag and its name in itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Language {
    /// BCP 47 tag, such as `ja`.
    pub tag: String,
    /// Its own name, such as 日本語.
    pub name: String,
}

/// How the Dark mode row reads and sets dark mode.
type DarkSwitch = (Rc<dyn Fn() -> bool>, Rc<dyn Fn(bool)>);

/// The Settings tab.
pub struct SettingsTab {
    text: Rc<Text>,
    stack: RefCell<Vec<Screen>>,
    redraw: RefCell<Option<Rc<dyn Fn()>>>,
    /// Dark mode now, and how to change it; set by the shell.
    dark: RefCell<Option<DarkSwitch>>,
    /// Called after the book folders change.
    folders_changed: RefCell<Option<Rc<dyn Fn()>>>,
    /// A line shown once, such as why a change was not saved.
    note: RefCell<Option<String>>,
    /// Asked once, when a page first needs it.
    languages: RefCell<Option<Vec<Language>>>,
    busy: Cell<bool>,
}

impl std::fmt::Debug for SettingsTab {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SettingsTab") // text-check: not for people (debug output)
            .field("stack", &self.stack.borrow())
            .finish_non_exhaustive()
    }
}

impl SettingsTab {
    /// The tab.
    pub fn new(text: Rc<Text>) -> Rc<SettingsTab> {
        Rc::new(SettingsTab {
            text,
            stack: RefCell::new(Vec::new()),
            redraw: RefCell::new(None),
            dark: RefCell::new(None),
            folders_changed: RefCell::new(None),
            note: RefCell::new(None),
            languages: RefCell::new(None),
            busy: Cell::new(false),
        })
    }

    /// The Dark mode row reads `now` and calls `set`.
    pub fn set_dark(&self, now: Rc<dyn Fn() -> bool>, set: Rc<dyn Fn(bool)>) {
        self.dark.replace(Some((now, set)));
    }

    /// `f` runs after the book folders change.
    pub fn on_folders_changed(&self, f: Rc<dyn Fn()>) {
        self.folders_changed.replace(Some(f));
    }

    /// True when a page under the list is shown.
    pub fn deep(&self) -> bool {
        !self.stack.borrow().is_empty()
    }

    /// Back to the list.
    pub fn go_home(&self) {
        self.stack.borrow_mut().clear();
        self.note.replace(None);
    }

    fn redraw(&self) {
        let r = self.redraw.borrow().clone();
        if let Some(r) = r {
            r();
        }
    }

    fn open(self: &Rc<Self>, s: Screen) {
        self.note.replace(None);
        self.stack.borrow_mut().push(s);
        self.redraw();
    }

    fn back(self: &Rc<Self>) {
        self.note.replace(None);
        self.stack.borrow_mut().pop();
        self.redraw();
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

    fn opens(self: &Rc<Self>, b: &gtk4::Button, s: Screen) {
        let me = Rc::clone(self);
        b.connect_clicked(move |_| me.open(s.clone()));
    }

    /// The tab's page, under the Home tabs.
    pub fn body(
        self: &Rc<Self>,
        ui: &Ui,
        tabs: gtk4::Box,
        width: i32,
        height: i32,
        redraw: Rc<dyn Fn()>,
    ) -> gtk4::Widget {
        self.redraw.replace(Some(redraw));
        let page = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 * 2);
        page.add_css_class("ki-page");
        page.set_vexpand(true);
        let top = self.stack.borrow().last().cloned();
        match top {
            None => {
                page.append(&tabs);
                self.list(ui, &page);
            }
            Some(Screen::Reader(f)) => self.reader_page(ui, &page, f),
            Some(Screen::Folders) => self.folders_page(ui, &page),
            Some(Screen::Pick { dir, page: n }) => {
                self.pick_page(ui, &page, dir.as_deref(), n, width, height);
            }
            Some(Screen::Language) => self.language_page(ui, &page),
            Some(Screen::Storage) => self.storage_page(ui, &page),
            Some(Screen::About) => self.about_page(ui, &page),
        }
        if let Some(n) = self.note.borrow().as_ref() {
            page.append(&ui.paragraph(n));
        }
        page.upcast()
    }

    fn list(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        let mut groups = Vec::new();

        // Home and reading.
        let mut rows: Vec<gtk4::Widget> = Vec::new();
        if Format::ALL.iter().any(|f| !f.readers().is_empty()) {
            let now = Format::Epub
                .default_reader()
                .or_else(|| Format::ALL.iter().find_map(|f| f.default_reader()))
                .map(|a| a.display_name().to_string())
                .unwrap_or_default();
            let first = Format::ALL
                .into_iter()
                .find(|f| !f.readers().is_empty())
                .unwrap_or(Format::Epub);
            let b = ui.row(&tr!(t, "shell-settings-default-reader"), &now, true);
            self.opens(&b, Screen::Reader(first));
            rows.push(b.upcast());
        }
        let folders = sources::book_folders().len();
        let b = ui.row(
            &tr!(t, "shell-settings-book-folders"),
            &tr!(t, "shell-settings-folders-count", count = folders),
            true,
        );
        self.opens(&b, Screen::Folders);
        rows.push(b.upcast());
        groups.push(Group {
            heading: Some(tr!(t, "shell-settings-home-reading")),
            rows,
        });

        // Screen.
        if let Some((now, set)) = self.dark.borrow().clone() {
            let row = ui.switch_row(&tr!(t, "shell-settings-dark"), now());
            if let Some(sw) = row.last_child().and_downcast::<gtk4::ToggleButton>() {
                sw.connect_toggled(move |b| set(b.is_active()));
            }
            groups.push(Group {
                heading: Some(tr!(t, "shell-settings-screen")),
                rows: vec![row.upcast()],
            });
        }

        // This device.
        let mut rows: Vec<gtk4::Widget> = Vec::new();
        let langs = self.languages();
        if langs.len() > 1 {
            let now = langs
                .iter()
                .find(|l| {
                    l.tag == self.text.language().language.as_str()
                        || l.tag == self.text.language().to_string()
                })
                .map(|l| l.name.clone())
                .unwrap_or_default();
            let b = ui.row(&tr!(t, "shell-settings-language"), &now, true);
            self.opens(&b, Screen::Language);
            rows.push(b.upcast());
        }
        let free = home_space()
            .map(|(free, _)| size_words(t, free))
            .unwrap_or_default();
        let b = ui.row(&tr!(t, "shell-settings-storage"), &free, true);
        self.opens(&b, Screen::Storage);
        rows.push(b.upcast());
        let b = ui.row(
            &tr!(t, "shell-settings-about"),
            &tr!(
                t,
                "shell-settings-version",
                version = env!("CARGO_PKG_VERSION")
            ),
            true,
        );
        self.opens(&b, Screen::About);
        rows.push(b.upcast());
        groups.push(Group {
            heading: Some(tr!(t, "shell-settings-device")),
            rows,
        });
        page.append(&ui.list(groups));
    }

    // ----- Default reader -----

    fn reader_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, format: Format) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-settings-default-reader")));
        let shown: Vec<Format> = Format::ALL
            .into_iter()
            .filter(|f| !f.readers().is_empty())
            .collect();
        let names: Vec<String> = shown.iter().map(|f| f.name(t)).collect();
        let at = shown.iter().position(|f| *f == format).unwrap_or(0);
        let seg = ui.segments(&names, at);
        let mut child = seg.first_child();
        for f in &shown {
            let Some(c) = child else { break };
            child = c.next_sibling();
            if let Ok(b) = c.downcast::<gtk4::Button>() {
                let me = Rc::clone(self);
                let f = *f;
                b.connect_clicked(move |_| {
                    if let Some(top) = me.stack.borrow_mut().last_mut() {
                        *top = Screen::Reader(f);
                    }
                    me.redraw();
                });
            }
        }
        if shown.len() > 1 {
            page.append(&seg);
        }
        let readers = format.readers();
        let now = format.default_reader();
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        let mut first: Option<gtk4::CheckButton> = None;
        for app in readers {
            let chosen = now.as_ref().is_some_and(|n| n.id() == app.id());
            let note = app.description().map(|d| d.to_string()).unwrap_or_default();
            let b = ui.choice(
                &Choice {
                    name: app.display_name().to_string(),
                    note,
                },
                chosen,
                first.as_ref(),
            );
            b.add_css_class("ki-row");
            first.get_or_insert_with(|| b.clone());
            let me = Rc::clone(self);
            b.connect_toggled(move |b| {
                if !b.is_active() || chosen {
                    return;
                }
                if let Err(e) = format.set_reader(&app) {
                    me.note
                        .replace(Some(tr!(me.text, "shell-not-saved", reason = e)));
                }
                me.redraw();
            });
            panel.append(&b);
        }
        page.append(&panel);
    }

    // ----- Book folders -----

    fn folders_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-settings-book-folders")));
        let main = sources::book_folder();
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        for f in sources::book_folders() {
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
            row.add_css_class("ki-row");
            let words = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            words.set_valign(gtk4::Align::Center);
            words.set_hexpand(true);
            let name = ui.text_label(&shown_path(&f));
            name.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
            words.append(&name);
            if Some(&f) == main.as_ref() {
                let n = ui.text_label(&tr!(t, "shell-settings-folder-main"));
                n.add_css_class("ki-note");
                words.append(&n);
            } else if !f.is_dir() {
                let n = ui.text_label(&tr!(t, "shell-settings-folder-missing"));
                n.add_css_class("ki-note");
                words.append(&n);
            }
            row.append(&words);
            if Some(&f) != main.as_ref() {
                let remove = ui.button(&tr!(t, "shell-settings-folder-remove"), false);
                ui.named(
                    &remove,
                    &tr!(
                        t,
                        "shell-settings-folder-remove-named",
                        folder = shown_path(&f)
                    ),
                );
                remove.set_valign(gtk4::Align::Center);
                let me = Rc::clone(self);
                remove.connect_clicked(move |_| me.change_folders(|all| all.retain(|x| *x != f)));
                row.append(&remove);
            }
            panel.append(&row);
        }
        page.append(&panel);
        let add = ui.button(&tr!(t, "shell-settings-folder-add"), false);
        self.opens(&add, Screen::Pick { dir: None, page: 1 });
        page.append(&add);
        page.append(&ui.paragraph(&tr!(t, "shell-settings-folders-note")));
    }

    fn change_folders(self: &Rc<Self>, f: impl FnOnce(&mut Vec<PathBuf>)) {
        let Some(path) = crate::settings::path() else {
            return;
        };
        let mut added = crate::settings::book_folders(&path);
        f(&mut added);
        let main = sources::book_folder();
        added.retain(|p| Some(p) != main.as_ref());
        added.dedup();
        match crate::settings::save_book_folders(&path, &added) {
            Ok(()) => {
                let changed = self.folders_changed.borrow().clone();
                if let Some(c) = changed {
                    c();
                }
            }
            Err(e) => {
                self.note.replace(Some(tr!(
                    self.text,
                    "shell-not-saved",
                    reason = e.to_string()
                )));
            }
        }
        self.redraw();
    }

    fn pick_page(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        dir: Option<&Path>,
        n: u32,
        width: i32,
        height: i32,
    ) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-settings-folder-add")));
        let (places, here): (Vec<(String, PathBuf)>, Option<PathBuf>) = match dir {
            None => (start_places(t), None),
            Some(d) => (
                subfolders(d)
                    .into_iter()
                    .map(|p| (file_name(&p), p))
                    .collect(),
                Some(d.to_path_buf()),
            ),
        };
        if let Some(h) = &here {
            let line = ui.text_label(&shown_path(h));
            line.set_ellipsize(gtk4::pango::EllipsizeMode::Start);
            page.append(&line);
            let main = sources::book_folders();
            let use_it = ui.button(&tr!(t, "shell-settings-folder-use"), true);
            if main.contains(h) {
                use_it.set_sensitive(false);
            }
            let me = Rc::clone(self);
            let chosen = h.clone();
            use_it.connect_clicked(move |_| {
                let chosen = chosen.clone();
                me.stack
                    .borrow_mut()
                    .retain(|s| !matches!(s, Screen::Pick { .. }));
                me.change_folders(move |all| all.push(chosen));
            });
            page.append(&use_it);
        }
        let row_h = ui
            .row("M", "", true)
            .measure(gtk4::Orientation::Vertical, width)
            .1;
        let used = page.measure(gtk4::Orientation::Vertical, width).1;
        let footer_h = ui
            .footer(Footer { page: 1, pages: 2 })
            .measure(gtk4::Orientation::Vertical, width)
            .1;
        let room = height - used - footer_h - ui.tokens.gap as i32 * 6;
        let per = usize::try_from(room / row_h.max(1)).unwrap_or(1).max(1);
        let pages = u32::try_from(places.len().div_ceil(per).max(1)).unwrap_or(1);
        let n = n.clamp(1, pages);
        let first = usize::try_from(n - 1).unwrap_or(0) * per;
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_valign(gtk4::Align::Start);
        for (name, p) in places.into_iter().skip(first).take(per) {
            let b = ui.row(&name, "", true);
            self.opens(
                &b,
                Screen::Pick {
                    dir: Some(p),
                    page: 1,
                },
            );
            panel.append(&b);
        }
        if panel.first_child().is_none() {
            page.append(&ui.paragraph(&tr!(t, "shell-settings-folder-none-inside")));
        } else {
            panel.set_vexpand(true);
            page.append(&panel);
        }
        if pages > 1 {
            let (footer, prev, next) = ui.footer_parts(Footer { page: n, pages });
            for (button, to) in [
                (prev, n.saturating_sub(1).max(1)),
                (next, (n + 1).min(pages)),
            ] {
                let me = Rc::clone(self);
                button.connect_clicked(move |_| {
                    if let Some(Screen::Pick { page, .. }) = me.stack.borrow_mut().last_mut() {
                        *page = to;
                    }
                    me.redraw();
                });
            }
            page.append(&footer);
        }
    }

    // ----- Language -----

    fn languages(&self) -> Vec<Language> {
        if self.languages.borrow().is_none() {
            let found = offered_languages(&koreink_text::locale_dirs());
            self.languages.replace(Some(found));
        }
        self.languages.borrow().clone().unwrap_or_default()
    }

    fn language_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-settings-language")));
        let now = self.text.language().to_string();
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        let mut first: Option<gtk4::CheckButton> = None;
        for l in self.languages() {
            let chosen = l.tag == now || l.tag == self.text.language().language.as_str();
            let b = ui.choice(
                &Choice {
                    name: l.name.clone(),
                    note: String::new(),
                },
                chosen,
                first.as_ref(),
            );
            b.add_css_class("ki-row");
            first.get_or_insert_with(|| b.clone());
            let me = Rc::clone(self);
            b.connect_toggled(move |b| {
                if !b.is_active() || chosen || me.busy.replace(true) {
                    return;
                }
                let Some(path) = crate::settings::path() else {
                    return;
                };
                match crate::settings::save_language(&path, Some(&l.tag)) {
                    // The shell starts again in the new language: one redraw (docs/15).
                    Ok(()) => {
                        let e = crate::shell::start_again();
                        me.busy.set(false);
                        me.note.replace(Some(tr!(
                            me.text,
                            "shell-not-saved",
                            reason = e.to_string()
                        )));
                        me.redraw();
                    }
                    Err(e) => {
                        me.busy.set(false);
                        me.note.replace(Some(tr!(
                            me.text,
                            "shell-not-saved",
                            reason = e.to_string()
                        )));
                        me.redraw();
                    }
                }
            });
            panel.append(&b);
        }
        page.append(&panel);
        page.append(&ui.paragraph(&tr!(t, "shell-settings-language-note")));
    }

    // ----- Storage and time -----

    fn storage_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-settings-storage")));
        let mut space: Vec<gtk4::Widget> = Vec::new();
        if let Some((free, size)) = home_space() {
            space.push(
                ui.row(&tr!(t, "shell-settings-free"), &size_words(t, free), false)
                    .upcast(),
            );
            space.push(
                ui.row(&tr!(t, "shell-settings-size"), &size_words(t, size), false)
                    .upcast(),
            );
        }
        let mut time: Vec<gtk4::Widget> = Vec::new();
        if let Ok(now) = gtk4::glib::DateTime::now_local() {
            let when = now
                .format("%x %X")
                .map(|s| s.to_string())
                .unwrap_or_default();
            time.push(
                ui.row(&tr!(t, "shell-settings-time"), &when, false)
                    .upcast(),
            );
            let zone = now.timezone().identifier().to_string();
            time.push(
                ui.row(&tr!(t, "shell-settings-zone"), &zone, false)
                    .upcast(),
            );
        }
        for r in space.iter().chain(&time) {
            // Facts, not buttons.
            r.set_can_target(false);
        }
        let mut groups = Vec::new();
        if !space.is_empty() {
            groups.push(Group {
                heading: Some(tr!(t, "shell-settings-storage-heading")),
                rows: space,
            });
        }
        groups.push(Group {
            heading: Some(tr!(t, "shell-settings-time-heading")),
            rows: time,
        });
        page.append(&ui.list(groups));
        page.append(&ui.paragraph(&tr!(t, "shell-settings-time-note")));
    }

    // ----- About -----

    fn about_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-settings-about")));
        let rows: Vec<gtk4::Widget> = vec![
            ui.row(
                &tr!(t, "shell-settings-about-name"),
                &tr!(
                    t,
                    "shell-settings-version",
                    version = env!("CARGO_PKG_VERSION")
                ),
                false,
            )
            .upcast(),
        ];
        for r in &rows {
            r.set_can_target(false);
        }
        page.append(&ui.list(vec![Group {
            heading: None,
            rows,
        }]));
        page.append(&ui.paragraph(&tr!(t, "shell-settings-about-note")));
    }
}

/// The languages to offer: those with a message file at least 90% done (docs/15), each named in
/// itself by its `shell-language-name` message. English is always offered.
pub fn offered_languages(dirs: &[PathBuf]) -> Vec<Language> {
    let ids = |text: &str| -> Vec<String> {
        text.lines()
            .filter(|l| !l.starts_with(['#', ' ', '\t']) && l.contains(" ="))
            .filter_map(|l| l.split(" =").next())
            .map(|id| id.trim().to_owned())
            .collect()
    };
    // Each language names itself, from its own message file.
    let name_of = |tag: &str| -> Option<String> {
        let lang = koreink_text::parse_posix_locale(tag)?;
        let own = Text::new(&[lang], dirs);
        Some(tr!(own, "shell-language-name").replace(['\u{2068}', '\u{2069}'], ""))
    };
    let english = dirs
        .iter()
        .find_map(|d| std::fs::read_to_string(d.join("en").join("koreink.ftl")).ok())
        .unwrap_or_default();
    let all = ids(&english);
    let mut out = vec![Language {
        tag: "en".to_owned(),
        name: tr!(Text::english(), "shell-language-name"),
    }];
    for d in dirs {
        let Ok(entries) = std::fs::read_dir(d) else {
            continue;
        };
        let mut tags: Vec<String> = entries
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| {
                n != "en"
                    && !n.is_empty()
                    && n.len() < 36
                    && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            })
            .collect();
        tags.sort();
        for tag in tags {
            if out.iter().any(|l| l.tag == tag) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(d.join(&tag).join("koreink.ftl")) else {
                continue;
            };
            let have = ids(&text);
            let done = all.iter().filter(|id| have.contains(id)).count();
            if all.is_empty()
                || done * 10 < all.len() * 9
                || !have.iter().any(|id| id == "shell-language-name")
            {
                continue;
            }
            if let Some(name) = name_of(&tag) {
                out.push(Language { tag, name });
            }
        }
    }
    out
}

/// Where to start choosing a folder: the home folder, and memory cards that are in.
fn start_places(t: &Text) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    if let Some(h) = std::env::var_os("HOME").map(PathBuf::from) {
        out.push((tr!(t, "shell-settings-folder-home"), h));
    }
    for root in ["/media", "/run/media", "/mnt"] {
        for p in subfolders(Path::new(root)) {
            // /run/media/<user>/<card>
            if root == "/run/media" {
                out.extend(subfolders(&p).into_iter().map(|c| (file_name(&c), c)));
            } else {
                out.push((file_name(&p), p));
            }
        }
    }
    out
}

/// Folders inside `dir`, hidden ones left out, sorted by name.
fn subfolders(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    out.sort_by_key(|p| gtk4::glib::CollationKey::from(file_name(p).as_str()));
    out
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.to_string_lossy().into_owned())
}

/// A folder as people read it: `~/Books` for one in the home folder.
fn shown_path(p: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from)
        && let Ok(rest) = p.strip_prefix(&home)
    {
        if rest.as_os_str().is_empty() {
            return "~".to_owned(); // text-check: not for people (a path)
        }
        return format!("~/{}", rest.to_string_lossy()); // text-check: not for people (a path)
    }
    p.to_string_lossy().into_owned()
}

/// Free and whole space where the home folder is, in bytes.
fn home_space() -> Option<(u64, u64)> {
    let home = std::env::var_os("HOME")?;
    let info = gio::File::for_path(home)
        .query_filesystem_info("filesystem::free,filesystem::size", gio::Cancellable::NONE)
        .ok()?;
    Some((
        info.attribute_uint64("filesystem::free"),
        info.attribute_uint64("filesystem::size"),
    ))
}

/// "21 GB" or "800 MB".
fn size_words(t: &Text, bytes: u64) -> String {
    const GB: u64 = 1_000_000_000;
    const MB: u64 = 1_000_000;
    if bytes >= 10 * GB {
        tr!(t, "shell-settings-gb", size = bytes / GB)
    } else if bytes >= GB {
        // One decimal for small sizes: "2.5 GB".
        tr!(
            t,
            "shell-settings-gb-tenths",
            whole = bytes / GB,
            tenths = (bytes % GB) / (GB / 10)
        )
    } else {
        tr!(t, "shell-settings-mb", size = bytes / MB)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn languages_at_least_90_percent_done_named_in_themselves() {
        let d = std::env::temp_dir().join(format!("koreink-langs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for (tag, text) in [
            (
                "en",
                "shell-language-name = English\na = A\nb = B\nc = C\nd = D\ne = E\nf = F\ng = G\nh = H\ni = I\n",
            ),
            (
                "ja",
                "shell-language-name = 日本語\na = A\nb = B\nc = C\nd = D\ne = E\nf = F\ng = G\nh = H\ni = I\n",
            ),
            ("he", "shell-language-name = עברית\na = A\n"),
            ("bad tag", "shell-language-name = X\n"),
        ] {
            std::fs::create_dir_all(d.join(tag)).unwrap();
            std::fs::write(d.join(tag).join("koreink.ftl"), text).unwrap();
        }
        let got = offered_languages(std::slice::from_ref(&d));
        assert_eq!(
            got,
            vec![
                Language {
                    tag: "en".into(),
                    name: "English".into()
                },
                Language {
                    tag: "ja".into(),
                    name: "日本語".into()
                },
            ]
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn paths_and_sizes_as_people_read_them() {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        assert_eq!(shown_path(&home.join("Books")), "~/Books");
        assert_eq!(shown_path(Path::new("/media/card")), "/media/card");
        let t = Text::english();
        let plain = |s: String| s.replace(['\u{2068}', '\u{2069}'], "");
        assert_eq!(plain(size_words(&t, 21_400_000_000)), "21 GB");
        assert_eq!(plain(size_words(&t, 2_500_000_000)), "2.5 GB");
        assert_eq!(plain(size_words(&t, 800_000_000)), "800 MB");
    }
}
