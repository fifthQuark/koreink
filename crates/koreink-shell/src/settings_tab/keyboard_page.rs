// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Keyboard (docs/15, "On-screen keyboard"; design `Keyboard` and `KeyboardApp`;
//! D75): the keyboard app, opening on a tap, size, the on-screen languages, the layout for real
//! keyboards, and a field to try it. Squeekboard keeps these in its own settings (GSettings), so
//! the shell writes them there; a row shows only when the keyboard app follows it and the
//! settings exist on this system.

use std::rc::Rc;

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use koreink_text::tr;
use serde_json::json;

use super::{Screen, SettingsTab};
use crate::keyboards;
use crate::shell::send;
use crate::ui::{Choice, Group, Ui};

const A11Y: &str = "org.gnome.desktop.a11y.applications";
const SOURCES: &str = "org.gnome.desktop.input-sources";
const SQUEEKBOARD: &str = "sm.puri.Squeekboard";
/// Size: Small, Normal, Large, as squeekboard's height multipliers.
const SCALES: [f64; 3] = [0.85, 1.0, 1.2];
/// The on-screen languages offered to add: an XKB layout and the language it types (ISO 639-3).
pub(super) const LAYOUTS: [(&str, &str); 16] = [
    ("us", "eng"),
    ("il", "heb"),
    ("ara", "ara"),
    ("de", "deu"),
    ("fr", "fra"),
    ("es", "spa"),
    ("it", "ita"),
    ("pt", "por"),
    ("nl", "nld"),
    ("se", "swe"),
    ("pl", "pol"),
    ("cz", "ces"),
    ("gr", "ell"),
    ("ru", "rus"),
    ("ua", "ukr"),
    ("tr", "tur"),
];

/// GSettings for `schema`, when it is installed.
fn settings(schema: &str) -> Option<gio::Settings> {
    let source = gio::SettingsSchemaSource::default()?;
    source.lookup(schema, true)?;
    Some(gio::Settings::new(schema))
}

/// The on-screen layouts, in order: XKB ids such as `us`.
pub(super) fn sources() -> Vec<String> {
    let Some(s) = settings(SOURCES) else {
        return Vec::new();
    };
    s.value("sources")
        .get::<Vec<(String, String)>>()
        .unwrap_or_default()
        .into_iter()
        .filter(|(kind, _)| kind == "xkb")
        .map(|(_, id)| id)
        .collect()
}

fn save_sources(ids: &[String]) -> bool {
    let Some(s) = settings(SOURCES) else {
        return false;
    };
    let v: Vec<(String, String)> = ids.iter().map(|i| ("xkb".to_owned(), i.clone())).collect();
    s.set_value("sources", &v.to_variant()).is_ok()
}

/// `~/.config/koreink/keyboard.toml`, read by the compositor at start.
fn keyboard_file() -> Option<std::path::PathBuf> {
    crate::settings::path().and_then(|p| p.parent().map(|d| d.join("keyboard.toml")))
}

/// The layout for real keyboards, such as `us` or `us,il`; empty for the system's.
fn hardware_layout() -> String {
    keyboard_file()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| t.parse::<toml_edit::DocumentMut>().ok())
        .and_then(|d| d.get("hardware_layout")?.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn save_hardware_layout(layout: &str) -> bool {
    let Some(path) = keyboard_file() else {
        return false;
    };
    let mut doc = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| t.parse::<toml_edit::DocumentMut>().ok())
        .unwrap_or_default();
    doc.insert("hardware_layout", toml_edit::value(layout));
    let tmp = path.with_extension("toml.new");
    path.parent()
        .is_some_and(|d| std::fs::create_dir_all(d).is_ok())
        && std::fs::write(&tmp, doc.to_string()).is_ok()
        && std::fs::rename(&tmp, &path).is_ok()
}

impl SettingsTab {
    /// The language an XKB layout types, by name.
    pub(super) fn layout_name(&self, id: &str) -> String {
        match LAYOUTS.iter().find(|(l, _)| *l == id) {
            Some((_, lang)) => self.list_language(lang),
            None => id.to_owned(),
        }
    }

    /// The chosen keyboard app, for the Settings row and the page.
    fn keyboard_app(&self) -> Option<keyboards::App> {
        let id = keyboards::chosen();
        keyboards::all().into_iter().find(|a| a.id == id)
    }

    /// The Settings row's value: the keyboard app's name, or None.
    pub(super) fn keyboard_words(&self) -> String {
        self.keyboard_app()
            .map_or_else(|| tr!(self.text, "shell-keyboard-none"), |a| a.name)
    }

    pub(super) fn keyboard_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, height: i32) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-keyboard-title")));
        let app = self.keyboard_app();
        let follows = |what: &str| app.as_ref().is_some_and(|a| a.supports(what));
        let mut parts: Vec<gtk4::Widget> = Vec::new();

        // On-screen keyboard.
        let mut rows: Vec<gtk4::Widget> = Vec::new();
        let b = ui.row(&tr!(t, "shell-keyboard-app"), &self.keyboard_words(), true);
        self.opens(&b, Screen::KeyboardApp);
        rows.push(b.upcast());
        if follows("open-on-tap")
            && let Some(s) = settings(A11Y)
        {
            let row = ui.switch_row(
                &tr!(t, "shell-keyboard-open-on-tap"),
                s.boolean("screen-keyboard-enabled"),
            );
            if let Some(sw) = row.last_child().and_downcast::<gtk4::ToggleButton>() {
                sw.connect_toggled(move |b| {
                    let _ = s.set_boolean("screen-keyboard-enabled", b.is_active());
                });
            }
            rows.push(row.upcast());
        }
        if follows("size")
            && let Some(s) = settings(SQUEEKBOARD)
        {
            let now = s.double("scale-in-vertical-screen-orientation");
            let at = SCALES
                .iter()
                .enumerate()
                .min_by(|a, b| (a.1 - now).abs().total_cmp(&(b.1 - now).abs()))
                .map_or(1, |(i, _)| i);
            let names = [
                tr!(t, "shell-keyboard-small"),
                tr!(t, "shell-keyboard-normal"),
                tr!(t, "shell-keyboard-large"),
            ];
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
            let l = ui.text_label(&tr!(t, "shell-keyboard-size"));
            l.set_hexpand(true);
            l.set_xalign(0.0);
            row.append(&l);
            let seg = ui.segments(&names, at);
            let mut c = seg.first_child();
            let mut i = 0;
            while let Some(w) = c {
                c = w.next_sibling();
                if let (Ok(button), Some(scale)) = (w.downcast::<gtk4::Button>(), SCALES.get(i)) {
                    let (s, scale, me) = (s.clone(), *scale, Rc::clone(self));
                    button.connect_clicked(move |_| {
                        let _ = s.set_double("scale-in-vertical-screen-orientation", scale);
                        let _ = s.set_double("scale-in-horizontal-screen-orientation", scale);
                        me.redraw();
                    });
                }
                i += 1;
            }
            row.append(&seg);
            rows.push(row.upcast());
        }
        parts.push(
            ui.list(vec![Group {
                heading: Some(tr!(t, "shell-keyboard-on-screen")),
                rows,
            }])
            .upcast(),
        );
        if app.is_some() && !follows("size") {
            parts.push(
                self.para(ui, &tr!(t, "shell-keyboard-own-settings"))
                    .upcast(),
            );
        }
        if self.keyboard_fell_back() {
            parts.push(self.para(ui, &tr!(t, "shell-keyboard-fell-back")).upcast());
        }

        // Languages, with Add.
        if follows("languages") && settings(SOURCES).is_some() {
            let head = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
            let h = ui.heading(&tr!(t, "shell-keyboard-languages"));
            h.set_hexpand(true);
            h.set_xalign(0.0);
            head.append(&h);
            let add = ui.button(&tr!(t, "shell-keyboard-add"), false);
            self.opens(&add, Screen::KeyboardLangAdd);
            head.append(&add);
            parts.push(head.upcast());
            let ids = sources();
            if ids.is_empty() {
                parts.push(
                    self.para(ui, &tr!(t, "shell-keyboard-languages-none"))
                        .upcast(),
                );
            } else {
                let rows = ids
                    .iter()
                    .enumerate()
                    .map(|(i, id)| {
                        let b = ui.row(
                            &self.layout_name(id),
                            &if matches!(
                                crate::keyboard_layout::load(id),
                                crate::keyboard_layout::Saved::Own(_)
                            ) {
                                tr!(t, "shell-keyboard-own")
                            } else {
                                tr!(t, "shell-keyboard-standard")
                            },
                            true,
                        );
                        self.opens(&b, Screen::KeyboardLang { at: i });
                        b.upcast()
                    })
                    .collect();
                parts.push(
                    ui.list(vec![Group {
                        heading: None,
                        rows,
                    }])
                    .upcast(),
                );
            }
        }

        // Other keyboards.
        let hw = hardware_layout();
        let hw_words = if hw.is_empty() {
            tr!(t, "shell-keyboard-system")
        } else {
            self.layouts_words(&hw)
        };
        let real = ui.row(&tr!(t, "shell-keyboard-real"), &hw_words, true);
        self.opens(&real, Screen::KeyboardReal);
        let try_it = ui.row(&tr!(t, "shell-keyboard-try"), "", true);
        self.opens(&try_it, Screen::KeyboardTry);
        parts.push(
            ui.list(vec![Group {
                heading: Some(tr!(t, "shell-keyboard-other")),
                rows: vec![real.upcast(), try_it.upcast()],
            }])
            .upcast(),
        );
        let me = Rc::clone(self);
        let go: Rc<dyn Fn(u32)> = Rc::new(move |n| {
            me.sub_page.set(n);
            me.redraw();
        });
        self.paged(ui, page, parts, height, &self.sub_page, go);
    }

    /// "English and Hebrew" for `us,il`.
    fn layouts_words(&self, layout: &str) -> String {
        layout
            .split(',')
            .map(|l| self.layout_name(l))
            .reduce(|a, b| tr!(self.text, "shell-keyboard-and", first = a, second = b))
            .unwrap_or_default()
    }

    fn keyboard_fell_back(&self) -> bool {
        self.keyboard_runner
            .borrow()
            .as_ref()
            .is_some_and(|r| r.fell_back.get())
    }

    /// Keyboard App: the installed ones, then None (design `KeyboardApp`).
    pub(super) fn keyboard_app_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-keyboard-app")));
        let now = keyboards::chosen();
        let mut choices: Vec<(String, String, String)> = keyboards::all()
            .into_iter()
            .map(|a| {
                let note = match a.id.as_str() {
                    "squeekboard" => tr!(t, "shell-keyboard-about-squeekboard"),
                    "wvkbd" => tr!(t, "shell-keyboard-about-wvkbd"),
                    _ => String::new(),
                };
                (a.id, a.name, note)
            })
            .collect();
        choices.push((
            "none".into(),
            tr!(t, "shell-keyboard-none"),
            tr!(t, "shell-keyboard-about-none"),
        ));
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        let mut first: Option<gtk4::CheckButton> = None;
        for (id, name, note) in choices {
            let chosen = id == now;
            let b = ui.choice(&Choice { name, note }, chosen, first.as_ref());
            b.add_css_class("ki-row");
            first.get_or_insert_with(|| b.clone());
            let me = Rc::clone(self);
            b.connect_toggled(move |b| {
                if b.is_active() && !chosen {
                    if let Some(p) = crate::settings::path() {
                        let _ = crate::settings::save_text_value(&p, keyboards::SETTING, &id);
                    }
                    if let Some(r) = me.keyboard_runner.borrow().as_ref() {
                        r.chose();
                    }
                    me.back();
                }
            });
            panel.append(&b);
        }
        page.append(&panel);
        page.append(&self.para(ui, &tr!(t, "shell-keyboard-app-about")));
    }

    /// Adding an on-screen language.
    pub(super) fn keyboard_lang_add_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-keyboard-add-title")));
        let have = sources();
        let mut offer: Vec<(String, &str)> = LAYOUTS
            .iter()
            .filter(|(l, _)| !have.iter().any(|h| h == l))
            .map(|(l, _)| (self.layout_name(l), *l))
            .collect();
        offer.sort();
        let grid = gtk4::Grid::new();
        grid.set_column_homogeneous(true);
        grid.add_css_class("ki-group");
        grid.set_overflow(gtk4::Overflow::Hidden);
        for (i, (name, id)) in offer.into_iter().enumerate() {
            let b = ui.row(&name, "", false);
            let me = Rc::clone(self);
            let id = id.to_owned();
            b.connect_clicked(move |_| {
                let mut ids = sources();
                ids.push(id.clone());
                if !save_sources(&ids) {
                    me.note
                        .replace(Some(tr!(me.text, "shell-keyboard-not-saved")));
                }
                me.back();
            });
            let line = i32::try_from(i / 2).unwrap_or(0);
            let column = i32::try_from(i % 2).unwrap_or(0);
            grid.attach(&b, column, line, 1, 1);
        }
        page.append(&grid);
    }

    /// One on-screen language: move it up or remove it. Editing its layout comes later (D75).
    pub(super) fn keyboard_lang_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, at: usize) {
        let t = &self.text;
        let ids = sources();
        let Some(id) = ids.get(at).cloned() else {
            page.append(&self.title_row(ui, &tr!(t, "shell-keyboard-languages")));
            return;
        };
        page.append(&self.title_row(ui, &self.layout_name(&id)));
        let mut rows: Vec<gtk4::Widget> = Vec::new();
        if at > 0 {
            let up = ui.row(&tr!(t, "shell-keyboard-move-up"), "", false);
            let me = Rc::clone(self);
            up.connect_clicked(move |_| {
                let mut ids = sources();
                if at < ids.len() {
                    ids.swap(at, at - 1);
                    let _ = save_sources(&ids);
                }
                me.back();
            });
            rows.push(up.upcast());
        }
        if ids.len() > 1 {
            let remove = ui.row(&tr!(t, "shell-keyboard-remove"), "", false);
            let me = Rc::clone(self);
            remove.connect_clicked(move |_| {
                let mut ids = sources();
                if at < ids.len() && ids.len() > 1 {
                    ids.remove(at);
                    let _ = save_sources(&ids);
                }
                me.back();
            });
            rows.push(remove.upcast());
        }
        let edit = ui.row(&tr!(t, "shell-layout-edit"), "", true);
        self.opens(&edit, Screen::KeyboardEdit { at });
        rows.push(edit.upcast());
        page.append(&ui.list(vec![Group {
            heading: None,
            rows,
        }]));
    }

    /// Bluetooth and USB keyboards: the system's layout, each on-screen language alone, or the
    /// on-screen languages together (switched with Alt and Shift).
    pub(super) fn keyboard_real_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-keyboard-real")));
        let now = hardware_layout();
        let ids = sources();
        let mut choices: Vec<(String, String, String)> = vec![(
            String::new(),
            tr!(t, "shell-keyboard-system"),
            String::new(),
        )];
        for id in &ids {
            choices.push((id.clone(), self.layout_name(id), String::new()));
        }
        if ids.len() > 1 {
            let all = ids.iter().take(4).cloned().collect::<Vec<_>>().join(",");
            choices.push((
                all.clone(),
                self.layouts_words(&all),
                tr!(t, "shell-keyboard-switch"),
            ));
        }
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        let mut first: Option<gtk4::CheckButton> = None;
        for (layout, name, note) in choices {
            let chosen = layout == now;
            let b = ui.choice(&Choice { name, note }, chosen, first.as_ref());
            b.add_css_class("ki-row");
            first.get_or_insert_with(|| b.clone());
            let me = Rc::clone(self);
            b.connect_toggled(move |b| {
                if b.is_active() && !chosen {
                    let saved = save_hardware_layout(&layout);
                    // An empty layout is the system's own, used again from the next start.
                    let use_now = if layout.is_empty() { "us" } else { &layout };
                    send(
                        &me.text,
                        &json!({"cmd": "set-keyboard-layout", "value": use_now}),
                    );
                    if !saved {
                        me.note
                            .replace(Some(tr!(me.text, "shell-keyboard-not-saved")));
                    }
                    me.back();
                }
            });
            panel.append(&b);
        }
        page.append(&panel);
    }

    /// Try It: a field to type in.
    pub(super) fn keyboard_try_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-keyboard-try")));
        let field = ui.text_field(
            &tr!(t, "shell-keyboard-try-field"),
            &tr!(t, "shell-keyboard-try-hint"),
        );
        page.append(&field);
        // Focus the field once the page is shown, so the keyboard opens as it would in an app.
        let f = field.clone();
        glib::idle_add_local_once(move || {
            if let Some(e) = f.last_child() {
                e.grab_focus();
            }
        });
    }
}
