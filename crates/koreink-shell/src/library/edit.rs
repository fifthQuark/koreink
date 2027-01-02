// SPDX-License-Identifier: MIT OR Apache-2.0
//! Editing book details and changing several books at once (docs/19, `EditBook.png`, D133).
//!
//! - **Edit details**, from a book's details: cover, title, author, sort author as, series, book
//!   number, language and year. "Only on this device": the book file is never changed, and the
//!   book's own details are kept, so Use the book's own brings them back, for one field (the line
//!   under it) or all.
//! - **Choose books**, from the Library's title row: tick books, then Set series, Set author, Add
//!   to collection, Change status, or Edit details when one is chosen. A series page has Add books
//!   and Rename series. Names already on the device are offered while typing, so one series does
//!   not become two by a spelling mistake.
//!
//! None of this is shown in Reading mode.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk4::glib;
use gtk4::prelude::*;
use koreink_library::{Book, EditError, Edits, Field, by_title, field_text, suggest};
use koreink_text::tr;

use super::{Change, Data, LibraryTab, Screen, key};
use crate::ui::{Choice, Ui};

/// How many names are offered under a field while typing.
const SUGGESTIONS: usize = 4;

/// What the Name page sets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum NameFor {
    /// The series of the chosen books.
    Series,
    /// The author of the chosen books.
    Author,
    /// A new name for this series, for all its books.
    RenameSeries(String),
}

/// What is typed on the Edit details page, kept while the page is redrawn.
#[derive(Debug, Clone, Default)]
pub(super) struct Draft {
    fp: String,
    /// What each field shows now.
    values: HashMap<Field, String>,
    /// What each field showed when the page opened.
    first: HashMap<Field, String>,
    /// A picture chosen for the cover, kept when saved.
    cover: Option<PathBuf>,
    /// Why the last Save kept nothing.
    error: Option<EditError>,
}

/// The message id saying why an edit was not kept, for the log.
pub(super) fn reason(e: &EditError) -> &'static str {
    match e {
        EditError::NoTitle => "shell-edit-no-title",
        EditError::NotANumber => "shell-edit-not-a-number",
        EditError::NotAYear => "shell-edit-not-a-year",
        EditError::NotALanguage => "shell-edit-not-a-language",
        EditError::NotAPicture => "shell-edit-not-a-picture",
    } // text-check: not for people (message ids)
}

/// Why an edit was not kept, for people.
fn why(text: &koreink_text::Text, e: &EditError) -> String {
    match e {
        EditError::NoTitle => tr!(text, "shell-edit-no-title"),
        EditError::NotANumber => tr!(text, "shell-edit-not-a-number"),
        EditError::NotAYear => tr!(text, "shell-edit-not-a-year"),
        EditError::NotALanguage => tr!(text, "shell-edit-not-a-language"),
        EditError::NotAPicture => tr!(text, "shell-edit-not-a-picture"),
    }
}

/// Authors as a field shows them: "Ines Calloway, Adela Marlowe".
fn authors_shown(lines: &str) -> String {
    lines.lines().collect::<Vec<_>>().join(", ")
}

/// How authors sort, as a field shows them: "Calloway, Ines; Marlowe, Adela".
fn sort_shown(lines: &str) -> String {
    lines.lines().collect::<Vec<_>>().join("; ")
}

/// A field's text as the page shows it.
fn shown(book: &Book, field: Field) -> String {
    let v = field_text(book, field);
    match field {
        Field::Authors => authors_shown(&v),
        Field::AuthorSort => sort_shown(&v),
        _ => v,
    }
}

/// The text typed into a field, as an edit keeps it: authors one to a line.
fn kept(field: Field, typed: &str) -> String {
    match field {
        Field::Authors => typed
            .split(',')
            .map(str::trim)
            .collect::<Vec<_>>()
            .join("\n"),
        Field::AuthorSort => typed
            .split(';')
            .map(str::trim)
            .collect::<Vec<_>>()
            .join("\n"),
        _ => typed.to_owned(),
    }
}

/// Pictures in `dir` that can be a cover: PNG, JPEG, GIF and WebP, by name.
fn pictures_in(dir: &Path) -> Vec<PathBuf> {
    const KINDS: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"]; // text-check: not for people (file types)
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && !p
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with('.'))
                && p.extension().is_some_and(|e| {
                    KINDS.contains(&e.to_string_lossy().to_ascii_lowercase().as_str())
                })
        })
        .collect();
    out.sort_by_key(|p| key(&file_label(p)));
    out
}

/// A picture's name without its extension, as people call it.
fn file_label(p: &Path) -> String {
    p.file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

impl LibraryTab {
    /// The field `field` of the Edit details page: its name, the box to type in, and, when it
    /// differs from the book's own, a line that brings the book's own back.
    fn edit_field(
        self: &Rc<Self>,
        ui: &Ui,
        field: Field,
        name: &str,
        own: &str,
        number: bool,
    ) -> gtk4::Box {
        let t = &self.text;
        let col = ui.text_field(name, "");
        let value = self
            .draft
            .borrow()
            .as_ref()
            .and_then(|d| d.values.get(&field).cloned())
            .unwrap_or_default();
        // A line that brings back the book's own value, shown while the field differs from it.
        let text = if own.is_empty() {
            tr!(t, "shell-edit-own-none")
        } else {
            tr!(t, "shell-edit-own-value", value = own)
        };
        let back = ui.button(&text, false);
        back.set_css_classes(&["ki-action"]);
        back.set_halign(gtk4::Align::Start);
        if let Some(l) = back.child().and_downcast::<gtk4::Label>() {
            l.add_css_class("ki-note");
            l.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        }
        back.set_visible(value.trim() != own);
        let entry = col.last_child().and_downcast::<gtk4::Entry>();
        if let Some(e) = &entry {
            e.set_text(&value);
            if number {
                e.set_input_purpose(gtk4::InputPurpose::Number);
            }
            let me = Rc::clone(self);
            let b = back.clone();
            let own = own.to_owned();
            e.connect_changed(move |e| {
                let text = e.text().to_string();
                b.set_visible(text.trim() != own);
                if let Some(d) = me.draft.borrow_mut().as_mut() {
                    d.values.insert(field, text);
                }
            });
        }
        let own = own.to_owned();
        back.connect_clicked(move |_| {
            // Setting the text also keeps it in the draft and hides the line.
            if let Some(e) = &entry {
                e.set_text(&own);
            }
        });
        col.append(&back);
        col
    }

    /// Edit details (`EditBook.png`).
    pub(super) fn edit_page(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        data: &Data,
        fp: &str,
        width: i32,
    ) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-library-edit-details")));
        let Some(book) = data.book(fp).cloned() else {
            return;
        };
        let own = data
            .edited
            .get(fp)
            .map_or_else(|| book.clone(), |(_, own)| own.clone());
        let fresh = self.draft.borrow().as_ref().is_none_or(|d| d.fp != fp);
        if fresh {
            let values: HashMap<Field, String> =
                Field::ALL.iter().map(|f| (*f, shown(&book, *f))).collect();
            self.draft.replace(Some(Draft {
                fp: fp.to_owned(),
                first: values.clone(),
                values,
                cover: None,
                error: None,
            }));
        }
        let draft = self.draft.borrow().clone().unwrap_or_default();
        let gap = ui.tokens.gap as i32;
        let narrow = width / 5;

        // Cover and the first three fields, side by side.
        let top = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 2);
        let left = gtk4::Box::new(gtk4::Orientation::Vertical, gap);
        let cover = draft.cover.clone().or_else(|| book.cover.clone());
        let pic = ui.cover(cover.as_deref(), narrow);
        ui.decorative(&pic);
        left.append(&pic);
        let choose = ui.button(&tr!(t, "shell-edit-cover"), false);
        let me = Rc::clone(self);
        choose.connect_clicked(move |_| me.push(Screen::PickCover { page: 1 }));
        left.append(&choose);
        left.set_size_request(narrow, -1);
        top.append(&left);
        let right = gtk4::Box::new(gtk4::Orientation::Vertical, gap);
        right.set_hexpand(true);
        for (field, name) in [
            (Field::Title, tr!(t, "shell-edit-field-title")),
            (Field::Authors, tr!(t, "shell-edit-field-author")),
            (Field::AuthorSort, tr!(t, "shell-edit-field-sort")),
        ] {
            right.append(&self.edit_field(ui, field, &name, &shown(&own, field), false));
        }
        top.append(&right);
        page.append(&top);

        // Series and its number, then language and year.
        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 2);
        let series = self.edit_field(
            ui,
            Field::Series,
            &tr!(t, "shell-edit-field-series"),
            &shown(&own, Field::Series),
            false,
        );
        series.set_hexpand(true);
        row.append(&series);
        let number = self.edit_field(
            ui,
            Field::Number,
            &tr!(t, "shell-edit-field-number"),
            &shown(&own, Field::Number),
            true,
        );
        number.set_size_request(narrow, -1);
        row.append(&number);
        page.append(&row);

        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 2);
        let lang_col = gtk4::Box::new(gtk4::Orientation::Vertical, gap / 2);
        lang_col.set_hexpand(true);
        let lang_name = tr!(t, "shell-edit-field-language");
        lang_col.append(&ui.text_label(&lang_name));
        let code = draft
            .values
            .get(&Field::Language)
            .cloned()
            .unwrap_or_default();
        let lang = gtk4::Button::new();
        lang.add_css_class("ki-field");
        let l = ui.text_label(&self.language_label(&code));
        l.set_xalign(0.0);
        lang.set_child(Some(&l));
        ui.named(&lang, &lang_name);
        lang.update_property(&[gtk4::accessible::Property::Description(
            &self.language_label(&code),
        )]);
        let me = Rc::clone(self);
        lang.connect_clicked(move |_| me.push(Screen::EditLanguage));
        lang_col.append(&lang);
        let own_lang = shown(&own, Field::Language);
        if code != own_lang {
            let text = if own_lang.is_empty() {
                tr!(t, "shell-edit-own-none")
            } else {
                tr!(
                    t,
                    "shell-edit-own-value",
                    value = self.language_label(&own_lang)
                )
            };
            let back = ui.button(&text, false);
            back.set_css_classes(&["ki-action"]);
            back.set_halign(gtk4::Align::Start);
            let me = Rc::clone(self);
            back.connect_clicked(move |_| {
                if let Some(d) = me.draft.borrow_mut().as_mut() {
                    d.values.insert(Field::Language, own_lang.clone());
                }
                me.redraw();
            });
            lang_col.append(&back);
        }
        row.append(&lang_col);
        let year = self.edit_field(
            ui,
            Field::Year,
            &tr!(t, "shell-edit-field-year"),
            &shown(&own, Field::Year),
            true,
        );
        year.set_size_request(narrow, -1);
        row.append(&year);
        page.append(&row);

        // "Only on this device" (docs/19), always.
        let note = gtk4::Box::new(gtk4::Orientation::Horizontal, gap);
        note.add_css_class("ki-group");
        note.set_overflow(gtk4::Overflow::Hidden);
        // text-check: not for people (markup around two messages)
        let words = ui.paragraph(&format!(
            "<b>{}</b> {}",
            glib::markup_escape_text(&tr!(t, "shell-edit-only-here")),
            glib::markup_escape_text(&tr!(t, "shell-edit-only-here-words"))
        ));
        words.set_use_markup(true);
        words.set_margin_top(gap);
        words.set_margin_bottom(gap);
        words.set_margin_start(gap);
        words.set_margin_end(gap);
        note.append(&words);
        page.append(&note);
        if let Some(e) = &draft.error {
            let why = ui.paragraph(&why(t, e));
            why.set_accessible_role(gtk4::AccessibleRole::Alert);
            page.append(&why);
        }
        let spacer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        spacer.set_vexpand(true);
        page.append(&spacer);

        let buttons = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 2);
        buttons.set_homogeneous(true);
        let use_own = ui.button(&tr!(t, "shell-edit-use-own"), false);
        let me = Rc::clone(self);
        let f = fp.to_owned();
        use_own.connect_clicked(move |_| {
            me.change(Change::UseOwn(f.clone()));
            me.back();
        });
        buttons.append(&use_own);
        let save = ui.button(&tr!(t, "shell-edit-save"), true);
        let me = Rc::clone(self);
        let f = fp.to_owned();
        save.connect_clicked(move |_| me.save_edit(&f));
        buttons.append(&save);
        page.append(&buttons);
    }

    /// Keep what the Edit details page shows, or say why it cannot be kept.
    fn save_edit(self: &Rc<Self>, fp: &str) {
        let Some(draft) = self.draft.borrow().clone() else {
            return;
        };
        let value = |f: Field| draft.values.get(&f).cloned().unwrap_or_default();
        let first = |f: Field| draft.first.get(&f).cloned().unwrap_or_default();
        let mut edits = Edits::new();
        for f in [
            Field::Title,
            Field::Authors,
            Field::Series,
            Field::Number,
            Field::Language,
            Field::Year,
        ] {
            edits.set(f, &kept(f, &value(f)));
        }
        // New authors with the old sort sort the usual way; anything else keeps what is shown.
        let new_authors = value(Field::Authors).trim() != first(Field::Authors).trim();
        let same_sort = value(Field::AuthorSort).trim() == first(Field::AuthorSort).trim();
        if !(new_authors && same_sort) {
            edits.set(
                Field::AuthorSort,
                &kept(Field::AuthorSort, &value(Field::AuthorSort)),
            );
        }
        if let Err(e) = edits.check() {
            if let Some(d) = self.draft.borrow_mut().as_mut() {
                d.error = Some(e);
            }
            self.redraw();
            return;
        }
        self.change(Change::Edit(vec![fp.to_owned()], edits, draft.cover));
        self.back();
    }

    /// A language as the Edit details page names it: in itself when Kore Ink has it, else its
    /// code, or No language.
    fn language_label(&self, code: &str) -> String {
        if code.is_empty() {
            return tr!(self.text, "shell-edit-no-language");
        }
        crate::settings_tab::offered_languages(&koreink_text::locale_dirs())
            .into_iter()
            .find(|l| l.tag == code)
            .map_or_else(|| code.to_owned(), |l| l.name)
    }

    /// The language of the book being edited, from a list: No language, the languages Kore Ink
    /// has, and those of books on the device.
    pub(super) fn language_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, data: &Data) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-edit-field-language")));
        let mut codes: Vec<String> = vec![String::new()];
        codes.extend(
            crate::settings_tab::offered_languages(&koreink_text::locale_dirs())
                .into_iter()
                .map(|l| l.tag),
        );
        let (_, found) = crate::library_prefs::present(&data.books);
        for c in found {
            if !codes.contains(&c) {
                codes.push(c);
            }
        }
        let current = self
            .draft
            .borrow()
            .as_ref()
            .and_then(|d| d.values.get(&Field::Language).cloned())
            .unwrap_or_default();
        if !codes.contains(&current) {
            codes.push(current.clone());
        }
        let selected = codes.iter().position(|c| *c == current).unwrap_or(0);
        let options: Vec<Choice> = codes
            .iter()
            .map(|c| Choice {
                name: self.language_label(c),
                note: String::new(),
            })
            .collect();
        let body = ui.choice_page(None, &options, selected, &[]);
        for (i, b) in super::check_buttons(&body).into_iter().enumerate() {
            let me = Rc::clone(self);
            let code = codes.get(i).cloned().unwrap_or_default();
            b.connect_toggled(move |b| {
                if !b.is_active() {
                    return;
                }
                if let Some(d) = me.draft.borrow_mut().as_mut() {
                    d.values.insert(Field::Language, code.clone());
                }
                me.back();
            });
        }
        page.append(&body);
    }

    /// The folders a cover picture can come from: Pictures, then the book folders.
    fn picture_folders(&self) -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if let Some(p) = glib::user_special_dir(glib::UserDirectory::Pictures) {
            dirs.push(p);
        }
        dirs.push(glib::home_dir().join("Pictures")); // text-check: not for people (folder name)
        dirs.extend(self.folders.borrow().iter().cloned());
        let mut out: Vec<PathBuf> = Vec::new();
        for d in dirs {
            if !out.contains(&d) {
                out.push(d);
            }
        }
        out
    }

    /// Choose a picture on the device for the cover (`PickPicture.png`), or the book's own.
    pub(super) fn cover_page(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        data: &Data,
        width: i32,
        height: i32,
        n: u32,
    ) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-edit-cover-title")));
        let draft = self.draft.borrow().clone().unwrap_or_default();
        let own = data
            .edited
            .get(&draft.fp)
            .map(|(_, own)| own.clone())
            .or_else(|| data.book(&draft.fp).cloned());
        let pictures: Vec<PathBuf> = self
            .picture_folders()
            .iter()
            .flat_map(|d| pictures_in(d))
            .collect();
        if pictures.is_empty() && own.as_ref().is_none_or(|b| b.cover.is_none()) {
            page.append(&ui.paragraph(&tr!(t, "shell-edit-cover-none")));
            return;
        }
        // The book's own cover first, then the pictures.
        let mut items: Vec<(Option<PathBuf>, String)> = Vec::new();
        if let Some(c) = own.and_then(|b| b.cover) {
            items.push((Some(c), tr!(t, "shell-edit-cover-own")));
        }
        items.extend(pictures.into_iter().map(|p| {
            let name = file_label(&p);
            (Some(p), name)
        }));
        let cover = ui.px(crate::fonts::CoverSize::load_saved().mm());
        let (columns, cell) = ui.grid_cell_with(width, cover);
        let probe = self.picture_tile(ui, None, "M", false, cell);
        let tile_h = probe.measure(gtk4::Orientation::Vertical, cell).1.max(1);
        let (shown, footer) = self.paged(
            ui,
            page,
            &items,
            usize::try_from(columns).unwrap_or(1),
            tile_h,
            ui.tokens.gap as i32,
            width,
            height,
            n,
        );
        let tiles: Vec<gtk4::Widget> = shown
            .iter()
            .enumerate()
            .map(|(i, (p, name))| {
                let own_one = n == 1 && i == 0 && name == &tr!(t, "shell-edit-cover-own");
                let chosen = match &draft.cover {
                    Some(c) => p.as_ref() == Some(c),
                    None => own_one,
                };
                let b = self.picture_tile(ui, p.as_deref(), name, chosen, cell);
                let me = Rc::clone(self);
                let p = if own_one { None } else { p.clone() };
                b.connect_clicked(move |_| {
                    if let Some(d) = me.draft.borrow_mut().as_mut() {
                        d.cover = p.clone();
                        d.error = None;
                    }
                    me.back();
                });
                b.upcast()
            })
            .collect();
        let grid = ui.grid_with(tiles, width, cover);
        grid.set_row_spacing(ui.tokens.gap);
        grid.set_vexpand(true);
        page.append(&grid);
        if let Some(f) = footer {
            page.append(&f);
        }
    }

    /// A picture to choose, with its name under it; the chosen one says so in words too.
    fn picture_tile(
        &self,
        ui: &Ui,
        picture: Option<&Path>,
        name: &str,
        chosen: bool,
        width: i32,
    ) -> gtk4::Button {
        let b = gtk4::Button::new();
        b.add_css_class("ki-app");
        b.add_css_class("ki-cover");
        let col = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 / 2);
        let pic = ui.cover(picture, width);
        ui.decorative(&pic);
        col.append(&pic);
        let shown = if chosen {
            tr!(self.text, "shell-edit-cover-chosen", name = name)
        } else {
            name.to_owned()
        };
        let l = ui.text_label(&shown);
        l.set_xalign(0.0);
        l.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        if chosen {
            l.add_css_class("ki-heading");
        }
        col.append(&l);
        b.set_child(Some(&col));
        ui.named(&b, &shown);
        b.set_valign(gtk4::Align::Start);
        b
    }

    /// Choose books, by title, ticking each; then what to do with them, or, for a series, Add.
    #[expect(
        clippy::too_many_arguments,
        reason = "one page, laid out from its parts"
    )]
    pub(super) fn choose_page(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        data: &Data,
        series: Option<String>,
        width: i32,
        height: i32,
        n: u32,
    ) {
        let t = &self.text;
        let title = match &series {
            Some(s) => tr!(t, "shell-choose-add-to-series", series = s.as_str()),
            None => tr!(t, "shell-choose-title"),
        };
        page.append(&self.title_row(ui, &title));
        let chosen = self.chosen.borrow().clone();
        let count = ui.paragraph(&tr!(t, "shell-choose-count", count = chosen.len()));
        page.append(&count);
        let books: Vec<Book> = by_title(data.shown(), key)
            .into_iter()
            .filter(|b| {
                series
                    .as_ref()
                    .is_none_or(|s| b.series.as_ref().map(|x| &x.0) != Some(s))
            })
            .collect();
        let next = match &series {
            Some(_) => ui.button(&tr!(t, "shell-choose-add"), true),
            None => ui.button(&tr!(t, "shell-choose-next"), true),
        };
        next.set_sensitive(!chosen.is_empty());
        let me = Rc::clone(self);
        let s = series.clone();
        next.connect_clicked(move |_| {
            let fps = me.chosen.borrow().clone();
            if fps.is_empty() {
                return;
            }
            match &s {
                Some(name) => {
                    let mut e = Edits::new();
                    e.set(Field::Series, name);
                    me.change(Change::Edit(fps, e, None));
                    me.back();
                }
                None => me.push(Screen::Chosen),
            }
        });
        let rows: Vec<gtk4::ToggleButton> = books
            .iter()
            .map(|b| {
                let on = chosen.contains(&b.fingerprint);
                let row = ui.check_row(&b.title, &b.authors.join(", "), on);
                let me = Rc::clone(self);
                let fp = b.fingerprint.clone();
                row.connect_clicked(move |_| {
                    {
                        let mut c = me.chosen.borrow_mut();
                        if let Some(i) = c.iter().position(|x| *x == fp) {
                            c.remove(i);
                        } else {
                            c.push(fp.clone());
                        }
                    }
                    me.redraw();
                });
                row
            })
            .collect();
        let row_h = rows
            .first()
            .map_or(1, |r| r.measure(gtk4::Orientation::Vertical, width).1)
            .max(1);
        let next_h = next.measure(gtk4::Orientation::Vertical, width).1 + ui.tokens.gap as i32 * 2;
        let (shown, footer) = self.paged(
            ui,
            page,
            &rows,
            1,
            row_h,
            0,
            width,
            height - next_h - 2 * ui.tokens.border as i32,
            n,
        );
        if shown.is_empty() {
            page.append(&ui.paragraph(&tr!(t, "shell-library-search-none")));
        } else {
            let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            panel.add_css_class("ki-group");
            panel.set_overflow(gtk4::Overflow::Hidden);
            panel.set_valign(gtk4::Align::Start);
            for r in shown {
                panel.append(r);
            }
            page.append(&panel);
        }
        let spacer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        spacer.set_vexpand(true);
        page.append(&spacer);
        page.append(&next);
        if let Some(f) = footer {
            page.append(&f);
        }
    }

    /// What to do with the chosen books.
    pub(super) fn chosen_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, data: &Data) {
        let t = &self.text;
        let chosen = self.chosen.borrow().clone();
        page.append(&self.title_row(ui, &tr!(t, "shell-choose-count", count = chosen.len())));
        let titles: Vec<String> = chosen
            .iter()
            .filter_map(|fp| data.book(fp).map(|b| b.title.clone()))
            .collect();
        let l = ui.paragraph(&titles.join(", "));
        l.set_lines(3);
        l.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        page.append(&l);
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        let mut rows = vec![
            (
                tr!(t, "shell-chosen-set-series"),
                Screen::Name {
                    what: NameFor::Series,
                },
            ),
            (
                tr!(t, "shell-chosen-set-author"),
                Screen::Name {
                    what: NameFor::Author,
                },
            ),
            (
                tr!(t, "shell-chosen-add-collection"),
                Screen::ChosenCollection,
            ),
            (
                tr!(t, "shell-chosen-status"),
                Screen::Status {
                    fps: chosen.clone(),
                },
            ),
        ];
        if let [one] = chosen.as_slice() {
            rows.push((
                tr!(t, "shell-library-edit-details"),
                Screen::Edit { fp: one.clone() },
            ));
        }
        for (name, to) in rows {
            let row = ui.row(&name, "", true);
            let me = Rc::clone(self);
            row.connect_clicked(move |_| me.push(to.clone()));
            panel.append(&row);
        }
        page.append(&panel);
    }

    /// Back to where choosing started, with nothing chosen.
    pub(super) fn done_choosing(self: &Rc<Self>) {
        {
            let mut stack = self.stack.borrow_mut();
            if let Some(i) = stack
                .iter()
                .rposition(|s| matches!(s, Screen::Choose { .. }))
            {
                stack.truncate(i);
            }
        }
        self.chosen.borrow_mut().clear();
        self.typed.borrow_mut().clear();
        self.draft.replace(None);
        self.redraw();
    }

    /// Type a series or an author for the chosen books, or a series' new name, with the names
    /// already on the device offered under the field.
    pub(super) fn name_page(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        data: &Data,
        what: &NameFor,
    ) {
        let t = &self.text;
        let chosen = self.chosen.borrow().clone();
        let (title, words, field_name) = match what {
            NameFor::Series => (
                tr!(t, "shell-chosen-set-series"),
                tr!(t, "shell-name-series-words", count = chosen.len()),
                tr!(t, "shell-edit-field-series"),
            ),
            NameFor::Author => (
                tr!(t, "shell-chosen-set-author"),
                tr!(t, "shell-name-author-words", count = chosen.len()),
                tr!(t, "shell-edit-field-author"),
            ),
            NameFor::RenameSeries(from) => (
                tr!(t, "shell-series-rename"),
                tr!(t, "shell-name-rename-words", series = from.as_str()),
                tr!(t, "shell-edit-field-series"),
            ),
        };
        page.append(&self.title_row(ui, &title));
        page.append(&ui.paragraph(&words));
        // What the field starts with: the series' name, or what the chosen books share.
        if self.typed.borrow().is_empty() {
            let books: Vec<&Book> = chosen.iter().filter_map(|fp| data.book(fp)).collect();
            let shared = |f: Field| -> String {
                let all: Vec<String> = books.iter().map(|b| shown(b, f)).collect();
                all.first()
                    .filter(|v| all.iter().all(|x| x == *v))
                    .cloned()
                    .unwrap_or_default()
            };
            let start = match what {
                NameFor::Series => shared(Field::Series),
                NameFor::Author => shared(Field::Authors),
                NameFor::RenameSeries(from) => from.clone(),
            };
            self.typed.replace(start);
        }
        let names: Vec<String> = {
            let mut count: HashMap<String, usize> = HashMap::new();
            for b in &data.books {
                match what {
                    NameFor::Author => {
                        for a in &b.authors {
                            *count.entry(a.clone()).or_default() += 1;
                        }
                    }
                    _ => {
                        if let Some((s, _)) = &b.series {
                            *count.entry(s.clone()).or_default() += 1;
                        }
                    }
                }
            }
            let mut v: Vec<(String, usize)> = count.into_iter().collect();
            v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| key(&a.0).cmp(&key(&b.0))));
            v.into_iter().map(|(n, _)| n).collect()
        };
        let field = ui.text_field(&field_name, "");
        let offered = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        offered.add_css_class("ki-group");
        offered.set_overflow(gtk4::Overflow::Hidden);
        offered.set_valign(gtk4::Align::Start);
        let entry = field.last_child().and_downcast::<gtk4::Entry>();
        // The names that match what is typed, filled in again as it changes, without a redraw
        // that would close the keyboard.
        let fill: Rc<dyn Fn(&str)> = {
            let me = Rc::clone(self);
            let ui = ui.clone();
            let offered = offered.clone();
            let entry = entry.clone();
            let names = names.clone();
            Rc::new(move |typed: &str| {
                while let Some(c) = offered.first_child() {
                    offered.remove(&c);
                }
                let last = typed.rsplit(',').next().unwrap_or("").trim().to_owned();
                let found = suggest(&names, &last, SUGGESTIONS);
                offered.set_visible(!found.is_empty());
                for name in found {
                    let row = ui.row(&name, "", false);
                    let e = entry.clone();
                    let me = Rc::clone(&me);
                    row.connect_clicked(move |_| {
                        // An author list keeps the names before the last comma.
                        let typed = me.typed.borrow().clone();
                        let text = match typed.rsplit_once(',') {
                            Some((before, _)) => format!("{before}, {name}"), // text-check: not for people (joins names)
                            None => name.clone(),
                        };
                        if let Some(e) = &e {
                            e.set_text(&text);
                            e.set_position(-1);
                        }
                    });
                    offered.append(&row);
                }
            })
        };
        if let Some(e) = &entry {
            e.set_text(&self.typed.borrow());
            let me = Rc::clone(self);
            let fill = fill.clone();
            e.connect_changed(move |e| {
                let text = e.text().to_string();
                me.typed.replace(text.clone());
                fill(&text);
            });
        }
        page.append(&field);
        fill(&self.typed.borrow());
        page.append(&offered);
        let spacer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        spacer.set_vexpand(true);
        page.append(&spacer);
        let save = ui.button(&tr!(t, "shell-edit-save"), true);
        let me = Rc::clone(self);
        let what = what.clone();
        save.connect_clicked(move |_| {
            let typed = me.typed.borrow().trim().to_owned();
            let fps = me.chosen.borrow().clone();
            match &what {
                NameFor::Series => {
                    let mut e = Edits::new();
                    e.set(Field::Series, &typed);
                    me.change(Change::Edit(fps, e, None));
                    me.done_choosing();
                }
                NameFor::Author => {
                    let mut e = Edits::new();
                    e.set(Field::Authors, &kept(Field::Authors, &typed));
                    me.change(Change::Edit(fps, e, None));
                    me.done_choosing();
                }
                NameFor::RenameSeries(from) => {
                    if typed.is_empty() || typed == *from {
                        me.back();
                        return;
                    }
                    me.change(Change::RenameSeries(from.clone(), typed.clone()));
                    me.back();
                    // The series page now shows the new name.
                    if let Some(Screen::Series { name, .. }) = me.stack.borrow_mut().last_mut() {
                        *name = Some(typed);
                    }
                    me.redraw();
                }
            }
        });
        page.append(&save);
        if let Some(e) = entry {
            glib::idle_add_local_once(move || {
                e.grab_focus();
                e.set_position(-1);
            });
        }
    }

    /// The collection to put the chosen books in.
    pub(super) fn chosen_collection_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, data: &Data) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-chosen-add-collection")));
        let chosen = self.chosen.borrow().clone();
        if data.collections.is_empty() {
            page.append(&ui.paragraph(&tr!(t, "shell-library-no-collections")));
        } else {
            let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            panel.add_css_class("ki-group");
            panel.set_overflow(gtk4::Overflow::Hidden);
            for c in &data.collections {
                let row = ui.row(
                    &c.name,
                    &tr!(t, "shell-library-books", count = c.count),
                    false,
                );
                let me = Rc::clone(self);
                let (id, fps) = (c.id, chosen.clone());
                row.connect_clicked(move |_| {
                    me.change(Change::InCollectionMany(id, fps.clone()));
                    me.done_choosing();
                });
                panel.append(&row);
            }
            page.append(&panel);
        }
        page.append(&self.new_collection_button(ui, chosen));
        page.append(&ui.paragraph(&tr!(t, "shell-library-collections-note")));
    }

    /// Add books and Rename series, on a series' page.
    pub(super) fn series_buttons(self: &Rc<Self>, ui: &Ui, name: &str) -> gtk4::Box {
        let t = &self.text;
        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
        row.set_homogeneous(true);
        let add = ui.button(&tr!(t, "shell-series-add-books"), false);
        let me = Rc::clone(self);
        let n = name.to_owned();
        add.connect_clicked(move |_| {
            me.chosen.borrow_mut().clear();
            me.push(Screen::Choose {
                page: 1,
                series: Some(n.clone()),
            });
        });
        row.append(&add);
        let rename = ui.button(&tr!(t, "shell-series-rename"), false);
        let me = Rc::clone(self);
        let n = name.to_owned();
        rename.connect_clicked(move |_| {
            me.typed.borrow_mut().clear();
            me.push(Screen::Name {
                what: NameFor::RenameSeries(n.clone()),
            });
        });
        row.append(&rename);
        row
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_show_authors_with_commas_and_keep_them_one_to_a_line() {
        assert_eq!(
            kept(Field::Authors, "Ines Calloway, Adela Marlowe"),
            "Ines Calloway\nAdela Marlowe"
        );
        assert_eq!(
            kept(Field::AuthorSort, "Calloway, Ines; Marlowe, Adela"),
            "Calloway, Ines\nMarlowe, Adela"
        );
        assert_eq!(
            authors_shown("Ines Calloway\nAdela Marlowe"),
            "Ines Calloway, Adela Marlowe"
        );
        assert_eq!(
            sort_shown("Calloway, Ines\nMarlowe, Adela"),
            "Calloway, Ines; Marlowe, Adela"
        );
        assert_eq!(kept(Field::Title, "A, B"), "A, B");
    }
}
