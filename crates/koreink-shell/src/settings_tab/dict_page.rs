// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Dictionaries (docs/17, "Dictionaries"; docs/design `Dictionaries` and
//! `GetDictionaries`): the dictionaries on this device in lookup order, each on or off, the first
//! for books in a language, similar words, the list of words looked up, and adding one.

use std::path::Path;
use std::rc::Rc;

use gtk4::prelude::*;
use koreink_text::tr;

use super::{Screen, SettingsTab};
use crate::dictionaries::{self, CannotAdd, Config, Dict};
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
        self.opens(&add, Screen::DictAdd);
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

    /// Add a dictionary: from a StarDict folder on this device. Downloads come later (D71).
    pub(super) fn dict_add_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-dict-add-title")));
        let b = ui.row(
            &tr!(t, "shell-dict-from-file"),
            &tr!(t, "shell-dict-stardict"),
            true,
        );
        self.opens(
            &b,
            Screen::Pick {
                dir: None,
                page: 1,
                for_dict: true,
            },
        );
        page.append(&ui.list(vec![Group {
            heading: None,
            rows: vec![b.upcast()],
        }]));
        page.append(&self.para(ui, &tr!(t, "shell-dict-from-file-words")));
        page.append(&self.para(ui, &tr!(t, "shell-dict-downloads-later")));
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
                stack.retain(|s| !matches!(s, Screen::Pick { .. } | Screen::DictAdd));
            }
            me.sub_page.set(1);
            me.note.replace(Some(said));
            me.redraw();
        });
        b
    }
}
