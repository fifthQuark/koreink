// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Dictionaries (docs/17, "Dictionaries"; docs/design `Dictionaries` and
//! `GetDictionaries`): the dictionaries on this device in lookup order, each on or off, the first
//! for books in a language, similar words, the list of words looked up, and adding one.

use std::path::Path;
use std::rc::Rc;

use gtk4::prelude::*;
use koreink_text::tr;

use super::{Screen, SettingsTab};
use crate::dict_download::{self, Entry, Failed};
use crate::dictionaries::{self, CannotAdd, Config, Dict};
use crate::ui::Footer;
use crate::ui::{Choice, Group, Ui};

/// The book languages offered a first dictionary: the languages Kore Ink ships in (docs/15).
const BOOK_LANGUAGES: [&str; 2] = ["en", "he"];

impl SettingsTab {
    fn dict_config(&self) -> Config {
        Config::load(dictionaries::config_file().as_deref())
    }

    fn save_dict_config(self: &Rc<Self>, c: &Config) {
        if let Some(f) = dictionaries::config_file()
            && c.save(&f).is_err()
        {
            self.note
                .replace(Some(tr!(self.text, "shell-dict-not-saved")));
        }
        self.redraw();
    }

    /// "2 dictionaries", for the row in Settings.
    pub(super) fn dict_count_words(&self) -> String {
        let n = dictionaries::installed(&dictionaries::data_dir()).len();
        tr!(self.text, "shell-dict-count", count = n)
    }

    fn language_name(&self, lang: &str) -> String {
        match lang {
            "he" => tr!(self.text, "shell-dict-lang-he"),
            _ => tr!(self.text, "shell-dict-lang-en"),
        }
    }

    pub(super) fn dict_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, height: i32) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-dict-title")));
        let c = self.dict_config();
        let installed = dictionaries::installed(&dictionaries::data_dir());
        let ordered = c.ordered(&installed);

        // On this device, with Add.
        let head = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
        let h = ui.heading(&tr!(t, "shell-dict-on-device"));
        h.set_hexpand(true);
        h.set_xalign(0.0);
        head.append(&h);
        let add = ui.button(&tr!(t, "shell-dict-add"), false);
        self.opens(&add, Screen::DictAdd { page: 1 });
        head.append(&add);
        let mut parts: Vec<gtk4::Widget> = vec![head.upcast()];
        if ordered.is_empty() {
            parts.push(self.para(ui, &tr!(t, "shell-dict-none")).upcast());
        } else {
            let rows = ordered
                .iter()
                .enumerate()
                .map(|(i, d)| self.dict_row(ui, d, i > 0, &c, &installed).upcast())
                .collect();
            parts.push(
                ui.list(vec![Group {
                    heading: None,
                    rows,
                }])
                .upcast(),
            );
        }

        // Looking up words.
        let mut rows: Vec<gtk4::Widget> = Vec::new();
        for lang in BOOK_LANGUAGES {
            let now = c
                .first_for(lang)
                .filter(|n| installed.iter().any(|d| &d.name == n))
                .map_or_else(|| tr!(t, "shell-dict-first-none"), str::to_owned);
            let b = ui.row(
                &tr!(
                    t,
                    "shell-dict-first-for",
                    language = self.language_name(lang)
                ),
                &now,
                true,
            );
            self.opens(
                &b,
                Screen::DictFirst {
                    lang: lang.to_owned(),
                },
            );
            rows.push(b.upcast());
        }
        for (similar, words, on) in [
            (true, tr!(t, "shell-dict-similar"), c.similar),
            (false, tr!(t, "shell-dict-history"), c.history),
        ] {
            let row = ui.switch_row(&words, on);
            if let Some(sw) = row.last_child().and_downcast::<gtk4::ToggleButton>() {
                let me = Rc::clone(self);
                sw.connect_toggled(move |b| {
                    let mut c = me.dict_config();
                    if similar {
                        c.similar = b.is_active();
                    } else {
                        c.history = b.is_active();
                    }
                    me.save_dict_config(&c);
                });
            }
            rows.push(row.upcast());
        }
        parts.push(
            ui.list(vec![Group {
                heading: Some(tr!(t, "shell-dict-looking-up")),
                rows,
            }])
            .upcast(),
        );
        if dictionaries::lookups_file().exists() {
            let clear = ui.button(&tr!(t, "shell-dict-clear-history"), false);
            clear.set_halign(gtk4::Align::Start);
            let me = Rc::clone(self);
            clear.connect_clicked(move |_| {
                let _ = std::fs::remove_file(dictionaries::lookups_file());
                me.note
                    .replace(Some(tr!(me.text, "shell-dict-history-cleared")));
                me.redraw();
            });
            parts.push(clear.upcast());
        }
        let me = Rc::clone(self);
        let go: Rc<dyn Fn(u32)> = Rc::new(move |n| {
            me.sub_page.set(n);
            me.redraw();
        });
        self.paged(ui, page, parts, height, &self.sub_page, go);
    }

    /// One dictionary: its name and size, an arrow to move it up, and On or Off.
    fn dict_row(
        self: &Rc<Self>,
        ui: &Ui,
        d: &Dict,
        can_move: bool,
        c: &Config,
        installed: &[Dict],
    ) -> gtk4::Box {
        let t = &self.text;
        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
        row.add_css_class("ki-row");
        let words = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        words.set_hexpand(true);
        words.set_valign(gtk4::Align::Center);
        let name = ui.text_label(&d.name);
        name.add_css_class("ki-heading");
        name.set_xalign(0.0);
        words.append(&name);
        let size = ui.text_label(&tr!(t, "shell-dict-words", count = d.words));
        size.set_xalign(0.0);
        words.append(&size);
        row.append(&words);
        let up = ui.icon_button(
            "caret-up",
            &tr!(t, "shell-dict-move-up", name = d.name.clone()),
        );
        up.set_valign(gtk4::Align::Center);
        up.set_sensitive(can_move);
        let me = Rc::clone(self);
        let (n, all) = (d.name.clone(), installed.to_vec());
        up.connect_clicked(move |_| {
            let mut c = me.dict_config();
            c.move_up(&all, &n);
            me.save_dict_config(&c);
        });
        row.append(&up);
        let sw = ui.switch(&d.name, !c.off.contains(&d.name));
        sw.set_valign(gtk4::Align::Center);
        let me = Rc::clone(self);
        let n = d.name.clone();
        sw.connect_toggled(move |b| {
            let mut c = me.dict_config();
            c.set_on(&n, b.is_active());
            me.save_dict_config(&c);
        });
        row.append(&sw);
        row
    }

    /// The first dictionary for books in `lang`: None, or one of those installed.
    pub(super) fn dict_first_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, lang: &str) {
        let t = &self.text;
        page.append(&self.title_row(
            ui,
            &tr!(
                t,
                "shell-dict-first-for",
                language = self.language_name(lang)
            ),
        ));
        let c = self.dict_config();
        let installed = dictionaries::installed(&dictionaries::data_dir());
        let now = c.first_for(lang).map(str::to_owned);
        let mut names: Vec<Option<String>> = vec![None];
        names.extend(installed.iter().map(|d| Some(d.name.clone())));
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        let mut first: Option<gtk4::CheckButton> = None;
        for n in names {
            let shown = n.clone().unwrap_or_else(|| tr!(t, "shell-dict-first-none"));
            let chosen = n == now
                || (n.is_none()
                    && now
                        .as_ref()
                        .is_none_or(|w| !installed.iter().any(|d| &d.name == w)));
            let b = ui.choice(
                &Choice {
                    name: shown,
                    note: String::new(),
                },
                chosen,
                first.as_ref(),
            );
            b.add_css_class("ki-row");
            first.get_or_insert_with(|| b.clone());
            let me = Rc::clone(self);
            let lang = lang.to_owned();
            b.connect_toggled(move |b| {
                if b.is_active() && !chosen {
                    let mut c = me.dict_config();
                    c.set_first(&lang, n.as_deref());
                    if let Some(f) = dictionaries::config_file() {
                        let _ = c.save(&f);
                    }
                    me.back();
                }
            });
            panel.append(&b);
        }
        page.append(&panel);
    }

    /// The name of a language on the download list, from its ISO 639-3 code.
    pub(super) fn list_language(&self, code: &str) -> String {
        let t = &self.text;
        match code {
            "afr" => tr!(t, "shell-lang-afr"),
            "ara" => tr!(t, "shell-lang-ara"),
            "ast" => tr!(t, "shell-lang-ast"),
            "bre" => tr!(t, "shell-lang-bre"),
            "bul" => tr!(t, "shell-lang-bul"),
            "cat" => tr!(t, "shell-lang-cat"),
            "ces" => tr!(t, "shell-lang-ces"),
            "ckb" => tr!(t, "shell-lang-ckb"),
            "cym" => tr!(t, "shell-lang-cym"),
            "dan" => tr!(t, "shell-lang-dan"),
            "deu" => tr!(t, "shell-lang-deu"),
            "ell" => tr!(t, "shell-lang-ell"),
            "eng" => tr!(t, "shell-lang-eng"),
            "fra" => tr!(t, "shell-lang-fra"),
            "gla" => tr!(t, "shell-lang-gla"),
            "gle" => tr!(t, "shell-lang-gle"),
            "hin" => tr!(t, "shell-lang-hin"),
            "hrv" => tr!(t, "shell-lang-hrv"),
            "hun" => tr!(t, "shell-lang-hun"),
            "isl" => tr!(t, "shell-lang-isl"),
            "ita" => tr!(t, "shell-lang-ita"),
            "jpn" => tr!(t, "shell-lang-jpn"),
            "kha" => tr!(t, "shell-lang-kha"),
            "kmr" => tr!(t, "shell-lang-kmr"),
            "kur" => tr!(t, "shell-lang-kur"),
            "lat" => tr!(t, "shell-lang-lat"),
            "lit" => tr!(t, "shell-lang-lit"),
            "mkd" => tr!(t, "shell-lang-mkd"),
            "nld" => tr!(t, "shell-lang-nld"),
            "nno" => tr!(t, "shell-lang-nno"),
            "nob" => tr!(t, "shell-lang-nob"),
            "oci" => tr!(t, "shell-lang-oci"),
            "pol" => tr!(t, "shell-lang-pol"),
            "por" => tr!(t, "shell-lang-por"),
            "rom" => tr!(t, "shell-lang-rom"),
            "rus" => tr!(t, "shell-lang-rus"),
            "san" => tr!(t, "shell-lang-san"),
            "slk" => tr!(t, "shell-lang-slk"),
            "slv" => tr!(t, "shell-lang-slv"),
            "spa" => tr!(t, "shell-lang-spa"),
            "srp" => tr!(t, "shell-lang-srp"),
            "swe" => tr!(t, "shell-lang-swe"),
            "swh" => tr!(t, "shell-lang-swh"),
            "tur" => tr!(t, "shell-lang-tur"),
            "wol" => tr!(t, "shell-lang-wol"),
            "heb" => tr!(t, "shell-lang-heb"),
            "ukr" => tr!(t, "shell-lang-ukr"),
            _ => code.to_owned(),
        }
    }

    /// A licence as people read it, such as "GNU GPL 2.0 or Later", from its SPDX expression.
    fn licence_words(&self, spdx: &str) -> String {
        let t = &self.text;
        let one = |id: &str| -> String {
            let (id, later) = match id.strip_suffix("-or-later") {
                Some(i) => (i, true),
                None => (id.strip_suffix("-only").unwrap_or(id), false),
            };
            let named = if let Some(v) = id.strip_prefix("GPL-") {
                tr!(t, "shell-licence-gpl", version = v.to_owned())
            } else if let Some(v) = id.strip_prefix("GFDL-") {
                tr!(t, "shell-licence-fdl", version = v.to_owned())
            } else if let Some(v) = id.strip_prefix("CC-BY-SA-") {
                tr!(t, "shell-licence-by-sa", version = v.to_owned())
            } else {
                id.to_owned()
            };
            if later {
                tr!(t, "shell-licence-or-later", licence = named)
            } else {
                named
            }
        };
        spdx.split(" AND ")
            .map(one)
            .reduce(|a, b| tr!(t, "shell-licence-and", first = a, second = b))
            .unwrap_or_default()
    }

    /// The languages the list shows; the first time, English words in an English Kore Ink.
    fn dict_filter(&self) -> (Option<String>, Option<String>) {
        self.dict_filter
            .borrow_mut()
            .get_or_insert_with(|| {
                let from =
                    (self.text.language().language.as_str() == "en").then(|| "eng".to_owned());
                (from, None)
            })
            .clone()
    }

    /// Add a dictionary: the download list filtered by language, and Add from a File (D73).
    pub(super) fn dict_add_page(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        n: u32,
        width: i32,
        height: i32,
    ) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-dict-add-title")));
        let (from, to) = self.dict_filter();
        let filters = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
        filters.set_homogeneous(true);
        for (is_from, chosen) in [(true, &from), (false, &to)] {
            let shown = chosen
                .as_deref()
                .map_or_else(|| tr!(t, "shell-dict-any"), |c| self.list_language(c));
            let words = if is_from {
                tr!(t, "shell-dict-from", language = shown)
            } else {
                tr!(t, "shell-dict-to", language = shown)
            };
            let b = gtk4::Button::new();
            b.add_css_class("ki-row");
            let inner = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
            let l = ui.text_label(&words);
            l.set_hexpand(true);
            l.set_xalign(0.0);
            l.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            inner.append(&l);
            inner.append(&ui.icon("caret-down", 4.0));
            b.set_child(Some(&inner));
            ui.named(&b, &words);
            self.opens(
                &b,
                Screen::DictLang {
                    from: is_from,
                    page: 1,
                },
            );
            let boxed = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            boxed.add_css_class("ki-group");
            boxed.append(&b);
            filters.append(&boxed);
        }
        page.append(&filters);

        let dir = dictionaries::data_dir();
        let mut shown: Vec<(String, Entry)> = dict_download::list()
            .into_iter()
            .filter(|e| from.as_ref().is_none_or(|f| *f == e.from))
            .filter(|e| to.as_ref().is_none_or(|w| *w == e.to))
            .map(|e| (self.pair_name(&e), e))
            .collect();
        // In the order of their names in this language.
        shown.sort_by_key(|a| a.0.to_lowercase());
        let shown: Vec<Entry> = shown.into_iter().map(|(_, e)| e).collect();
        let from_file = ui.row(
            &tr!(t, "shell-dict-from-file"),
            &tr!(t, "shell-dict-stardict"),
            true,
        );
        self.opens(
            &from_file,
            Screen::Pick {
                dir: None,
                page: 1,
                for_dict: true,
            },
        );
        let file_group = ui.list(vec![Group {
            heading: None,
            rows: vec![from_file.upcast()],
        }]);
        if shown.is_empty() {
            page.append(&self.para(ui, &tr!(t, "shell-dict-none-to-download")));
            page.append(&file_group);
            return;
        }
        // As many rows as fit, with Add from a File and the page footer under them.
        let sample = self.download_row(ui, &shown[0], &dir);
        let row_h = sample.measure(gtk4::Orientation::Vertical, width).1;
        let used = page.measure(gtk4::Orientation::Vertical, width).1;
        let file_h = file_group.measure(gtk4::Orientation::Vertical, width).1;
        let footer_h = ui
            .footer(Footer { page: 1, pages: 2 })
            .measure(gtk4::Orientation::Vertical, width)
            .1;
        let room = height - used - file_h - footer_h - ui.tokens.gap as i32 * 4;
        let per = usize::try_from(room / row_h.max(1)).unwrap_or(1).max(1);
        let pages = u32::try_from(shown.len().div_ceil(per).max(1)).unwrap_or(1);
        let n = n.clamp(1, pages);
        let first = usize::try_from(n - 1).unwrap_or(0) * per;
        let rows = shown
            .iter()
            .skip(first)
            .take(per)
            .map(|e| self.download_row(ui, e, &dir).upcast())
            .collect();
        let list = ui.list(vec![Group {
            heading: None,
            rows,
        }]);
        list.set_vexpand(true);
        list.set_valign(gtk4::Align::Start);
        page.append(&list);
        page.append(&file_group);
        if pages > 1 {
            let (footer, prev, next) = ui.footer_parts(Footer { page: n, pages });
            for (button, to) in [
                (prev, n.saturating_sub(1).max(1)),
                (next, (n + 1).min(pages)),
            ] {
                let me = Rc::clone(self);
                button.connect_clicked(move |_| {
                    if let Some(Screen::DictAdd { page }) = me.stack.borrow_mut().last_mut() {
                        *page = to;
                    }
                    me.redraw();
                });
            }
            page.append(&footer);
        }
    }

    /// "English to French".
    fn pair_name(&self, e: &Entry) -> String {
        tr!(
            self.text,
            "shell-dict-pair",
            from = self.list_language(&e.from),
            to = self.list_language(&e.to)
        )
    }

    /// One dictionary to download: its languages, licence and size, and Download, Downloading
    /// or On This Device.
    fn download_row(self: &Rc<Self>, ui: &Ui, e: &Entry, dir: &Path) -> gtk4::Box {
        let t = &self.text;
        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
        row.add_css_class("ki-row");
        row.set_margin_top(ui.tokens.gap as i32 / 2);
        row.set_margin_bottom(ui.tokens.gap as i32 / 2);
        let words = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        words.set_hexpand(true);
        words.set_valign(gtk4::Align::Center);
        let pair = self.pair_name(e);
        let name = ui.text_label(&pair);
        name.add_css_class("ki-heading");
        name.set_xalign(0.0);
        name.set_wrap(true);
        words.append(&name);
        // Sizes under 1 MB show as 1 MB, as in the design.
        let mb = e.size.div_ceil(1024 * 1024).max(1);
        let about = ui.text_label(&tr!(
            t,
            "shell-dict-licence-size",
            licence = self.licence_words(&e.licence),
            size = tr!(t, "shell-settings-mb", size = mb)
        ));
        about.set_xalign(0.0);
        about.set_wrap(true);
        words.append(&about);
        row.append(&words);
        if dict_download::on_device(e, dir) {
            row.append(&ui.text_label(&tr!(t, "shell-dict-on-device-short")));
        } else if self.dict_busy.borrow().contains(&e.name) {
            row.append(&ui.text_label(&tr!(t, "shell-dict-downloading")));
        } else {
            let b = ui.button(&tr!(t, "shell-dict-download"), false);
            b.set_valign(gtk4::Align::Center);
            ui.named(&b, &tr!(t, "shell-dict-download-this", name = pair.clone()));
            let me = Rc::clone(self);
            let e = e.clone();
            b.connect_clicked(move |_| me.start_download(e.clone(), pair.clone()));
            row.append(&b);
        }
        row
    }

    /// Download `e` off the main thread, then say how it went.
    fn start_download(self: &Rc<Self>, e: Entry, pair: String) {
        if !self.dict_busy.borrow_mut().insert(e.name.clone()) {
            return;
        }
        self.redraw();
        let me = Rc::clone(self);
        gtk4::glib::MainContext::default().spawn_local(async move {
            let dir = dictionaries::data_dir();
            let entry = e.clone();
            let got = gtk4::gio::spawn_blocking(move || dict_download::download(&entry, &dir))
                .await
                .unwrap_or(Err(Failed::Write));
            me.dict_busy.borrow_mut().remove(&e.name);
            let t = &me.text;
            let said = match got {
                Ok(d) => tr!(t, "shell-dict-added", name = d.name),
                Err(Failed::AlreadyThere) => tr!(t, "shell-dict-already"),
                Err(Failed::Offline) => tr!(t, "shell-dict-offline", name = pair),
                Err(Failed::Server) => tr!(t, "shell-dict-server", name = pair),
                Err(Failed::NotTheFile | Failed::NotADictionary) => {
                    tr!(t, "shell-dict-not-the-file", name = pair)
                }
                Err(Failed::Write) => tr!(t, "shell-dict-not-copied"),
            };
            me.note.replace(Some(said));
            me.redraw();
        });
    }

    /// Choosing the language of the words (`from`) or of the definitions the list shows.
    pub(super) fn dict_lang_page(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        from: bool,
        n: u32,
        width: i32,
        height: i32,
    ) {
        let t = &self.text;
        let title = if from {
            tr!(t, "shell-dict-from-title")
        } else {
            tr!(t, "shell-dict-to-title")
        };
        page.append(&self.title_row(ui, &title));
        // One line saying what the choice is for (the owner, 2026-12-24).
        let what = if from {
            tr!(t, "shell-dict-from-words")
        } else {
            tr!(t, "shell-dict-to-words")
        };
        let what = ui.paragraph(&what);
        what.set_size_request(width.max(1), -1);
        page.append(&what);
        let (f, w) = self.dict_filter();
        let now = if from { f.clone() } else { w.clone() };
        let list = dict_download::list();
        // Only languages that have a dictionary with the other side's choice.
        let other = if from { &w } else { &f };
        let fits: Vec<Entry> = list
            .into_iter()
            .filter(|e| {
                other
                    .as_ref()
                    .is_none_or(|o| if from { e.to == *o } else { e.from == *o })
            })
            .collect();
        let mut codes: Vec<Option<String>> = vec![None];
        let mut named: Vec<(String, String)> = dict_download::languages(&fits, from)
            .into_iter()
            .map(|c| (self.list_language(&c), c))
            .collect();
        named.sort();
        codes.extend(named.into_iter().map(|(_, c)| Some(c)));
        // Two columns, as many lines as fit, then pages.
        let line_h = ui
            .choice(
                &Choice {
                    name: "M".into(), // text-check: not for people (a measure)
                    note: String::new(),
                },
                false,
                None,
            )
            .measure(gtk4::Orientation::Vertical, width)
            .1;
        let used = page.measure(gtk4::Orientation::Vertical, width).1;
        let footer_h = ui
            .footer(Footer { page: 1, pages: 2 })
            .measure(gtk4::Orientation::Vertical, width)
            .1;
        let room = height - used - footer_h - ui.tokens.gap as i32 * 6;
        let per = usize::try_from(room / line_h.max(1)).unwrap_or(1).max(1) * 2;
        let pages = u32::try_from(codes.len().div_ceil(per).max(1)).unwrap_or(1);
        let n = n.clamp(1, pages);
        let skip = usize::try_from(n - 1).unwrap_or(0) * per;
        let grid = gtk4::Grid::new();
        grid.set_column_homogeneous(true);
        grid.add_css_class("ki-group");
        grid.set_valign(gtk4::Align::Start);
        let mut first: Option<gtk4::CheckButton> = None;
        for (i, code) in codes.into_iter().enumerate().skip(skip).take(per) {
            let shown = code
                .as_deref()
                .map_or_else(|| tr!(t, "shell-dict-any"), |c| self.list_language(c));
            let chosen = code == now;
            let b = ui.choice(
                &Choice {
                    name: shown,
                    note: String::new(),
                },
                chosen,
                first.as_ref(),
            );
            first.get_or_insert_with(|| b.clone());
            let me = Rc::clone(self);
            b.connect_toggled(move |b| {
                if b.is_active() && !chosen {
                    let (mut f, mut w) = me.dict_filter();
                    if from {
                        f = code.clone();
                    } else {
                        w = code.clone();
                    }
                    me.dict_filter.replace(Some((f, w)));
                    {
                        let mut stack = me.stack.borrow_mut();
                        stack.pop();
                        if let Some(Screen::DictAdd { page }) = stack.last_mut() {
                            *page = 1;
                        }
                    }
                    me.redraw();
                }
            });
            let at = i - skip;
            let line = i32::try_from(at / 2).unwrap_or(0);
            let column = i32::try_from(at % 2).unwrap_or(0);
            grid.attach(&b, column, line, 1, 1);
        }
        grid.set_vexpand(true);
        page.append(&grid);
        if pages > 1 {
            let (footer, prev, next) = ui.footer_parts(Footer { page: n, pages });
            for (button, to) in [
                (prev, n.saturating_sub(1).max(1)),
                (next, (n + 1).min(pages)),
            ] {
                let me = Rc::clone(self);
                button.connect_clicked(move |_| {
                    if let Some(Screen::DictLang { page, .. }) = me.stack.borrow_mut().last_mut() {
                        *page = to;
                    }
                    me.redraw();
                });
            }
            page.append(&footer);
        }
    }

    /// On the folder picker: add the dictionary in the folder shown, when it holds one.
    pub(super) fn add_dict_button(self: &Rc<Self>, ui: &Ui, dir: &Path) -> gtk4::Button {
        let t = &self.text;
        let found = dictionaries::in_folder(dir);
        let words = match &found {
            Some((_, d)) => tr!(t, "shell-dict-add-this", name = d.name.clone()),
            None => tr!(t, "shell-dict-add-none-here"),
        };
        let b = ui.button(&words, true);
        b.set_sensitive(found.is_some());
        let me = Rc::clone(self);
        let dir = dir.to_owned();
        b.connect_clicked(move |_| {
            let said = match dictionaries::add_from(&dir, &dictionaries::data_dir()) {
                Ok(d) => tr!(me.text, "shell-dict-added", name = d.name),
                Err(CannotAdd::AlreadyThere) => tr!(me.text, "shell-dict-already"),
                Err(CannotAdd::NotADictionary) => tr!(me.text, "shell-dict-add-none-here"),
                Err(CannotAdd::Copy) => tr!(me.text, "shell-dict-not-copied"),
            };
            {
                let mut stack = me.stack.borrow_mut();
                stack.retain(|s| !matches!(s, Screen::Pick { .. } | Screen::DictAdd { .. }));
            }
            me.sub_page.set(1);
            me.note.replace(Some(said));
            me.redraw();
        });
        b
    }
}
