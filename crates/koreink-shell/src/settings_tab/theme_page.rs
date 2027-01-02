// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Screen > Theme (docs/11, `Theme.png` and `ThemeEditor.png`): every theme drawn
//! small, Add from a File, and the editor, where a control's color, the corners, borders, shading
//! and spacing change with the result shown at once (D94).

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk4::prelude::*;
use koreink_text::{Text, tr};

use super::{PickFor, Screen, SettingsTab, file_name, shown_path};
use crate::theme::{self, Amount, BorderStyle, Control, Corners, Density, Rgb, Shadow, Theme};
use crate::themes::{self, Entry, Origin};
use crate::ui::{Group, Tile, Ui};

/// The theme editor: which theme is changed, and which control gets the next color.
#[derive(Debug, Clone)]
pub(super) struct Edit {
    /// The file name of the theme changed.
    stem: String,
    /// True when it is the person's own, so Save writes it again.
    own: bool,
    /// The control a swatch colors.
    control: Control,
}

impl SettingsTab {
    /// The name of the theme in use, for the Theme row.
    pub(super) fn theme_name(&self) -> String {
        let chosen = themes::chosen();
        themes::list()
            .into_iter()
            .find(|e| e.stem == chosen)
            .map_or_else(|| Theme::plain().name, |e| e.theme.name)
    }

    /// Where a theme came from, as its card says.
    fn origin_words(&self, o: Origin) -> String {
        let t = &self.text;
        match o {
            Origin::Included => tr!(t, "shell-theme-built-in"),
            Origin::IncludedColor => tr!(t, "shell-theme-built-in-color"),
            Origin::Made => tr!(t, "shell-theme-made"),
            Origin::Added => tr!(t, "shell-theme-added"),
        }
    }

    /// Draw the shell again with the theme now chosen, or with the one being changed.
    fn restyle(self: &Rc<Self>) {
        if !self.fonts_changed() {
            self.redraw();
        }
    }

    /// Stop showing the theme being changed, as when the editor is left.
    pub(super) fn leave_editor(self: &Rc<Self>) {
        self.theme_edit.replace(None);
        if themes::draft().is_some() {
            themes::set_draft(None);
            self.restyle();
        }
    }

    pub(super) fn theme_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, height: i32) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-theme-title")));
        if crate::recovery::safe().is_some() {
            page.append(&self.para(ui, &tr!(t, "shell-safe-theme")));
        }
        let all = themes::list();
        let chosen = themes::chosen();
        let in_use = all.iter().find(|e| e.stem == chosen).cloned();
        let mut parts: Vec<gtk4::Widget> = Vec::new();
        if !ui.tokens.corrected.is_empty() {
            parts.push(self.para(ui, &tr!(t, "shell-theme-corrected")).upcast());
        }
        let gap = ui.tokens.gap as i32;
        let width = self.width.get().max(1);
        let card_w = ((width - gap * 4) / 3).max(gap * 8);
        let mut cards: Vec<gtk4::Widget> = all
            .iter()
            .map(|e| self.theme_card(ui, e, e.stem == chosen, card_w).upcast())
            .collect();
        cards.push(self.add_card(ui, card_w).upcast());
        for three in cards.chunks(3) {
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 2);
            row.set_halign(gtk4::Align::Start);
            for c in three {
                row.append(c);
            }
            parts.push(row.upcast());
        }
        if let Some(e) = in_use {
            let mut rows: Vec<gtk4::Widget> = Vec::new();
            let custom = ui.row(
                &tr!(t, "shell-theme-customize", name = e.theme.name.clone()),
                "",
                true,
            );
            let me = Rc::clone(self);
            let edit = e.clone();
            custom.connect_clicked(move |_| me.open_editor(&edit));
            rows.push(custom.upcast());
            if e.origin.own() {
                let manage = ui.row(&tr!(t, "shell-theme-rename-delete"), "", true);
                self.opens(&manage, Screen::ThemeName { rename: true });
                rows.push(manage.upcast());
            }
            parts.push(
                ui.list(vec![Group {
                    heading: None,
                    rows,
                }])
                .upcast(),
            );
        }
        let me = Rc::clone(self);
        self.paged(
            ui,
            page,
            parts,
            height,
            &self.sub_page,
            Rc::new(move |n| {
                me.sub_page.set(n);
                me.redraw();
            }),
        );
    }

    /// One theme on the Theme page: drawn small, its name, and where it came from or In Use.
    fn theme_card(
        self: &Rc<Self>,
        ui: &Ui,
        e: &Entry,
        chosen: bool,
        width: i32,
    ) -> gtk4::ToggleButton {
        let t = &self.text;
        let gap = ui.tokens.gap as i32;
        let b = gtk4::ToggleButton::new();
        b.set_active(chosen);
        b.add_css_class("ki-home-choice");
        let card = gtk4::Box::new(gtk4::Orientation::Vertical, gap / 2);
        card.add_css_class("ki-home-card");
        card.set_overflow(gtk4::Overflow::Hidden);
        if chosen {
            card.add_css_class("selected");
        }
        let inner = width - gap * 2 - ui.tokens.border as i32 * 2;
        card.append(&preview(ui, &e.theme, inner));
        let name = ui.text_label(&e.theme.name);
        name.set_xalign(0.0);
        name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        // The card's width sets the label's, so a long name never widens the page.
        name.set_max_width_chars(1);
        if chosen {
            let bold = gtk4::pango::AttrList::new();
            bold.insert(gtk4::pango::AttrInt::new_weight(gtk4::pango::Weight::Bold));
            name.set_attributes(Some(&bold));
        }
        card.append(&name);
        let from = if chosen {
            tr!(t, "shell-theme-in-use")
        } else {
            self.origin_words(e.origin)
        };
        let note = ui.text_label(&from);
        note.set_xalign(0.0);
        note.set_wrap(true);
        note.set_max_width_chars(1);
        note.add_css_class("ki-note");
        card.append(&note);
        card.set_size_request(width, -1);
        b.set_child(Some(&card));
        ui.named(&b, &e.theme.name);
        b.update_property(&[gtk4::accessible::Property::Description(&from)]);
        let me = Rc::clone(self);
        let stem = e.stem.clone();
        b.connect_toggled(move |b| {
            if chosen {
                if !b.is_active() {
                    b.set_active(true);
                }
                return;
            }
            if let Err(e) = themes::choose(&stem) {
                me.note.replace(Some(tr!(
                    me.text,
                    "shell-not-saved",
                    reason = e.to_string()
                )));
            }
            // Changing the theme reloads the stylesheet and causes one full redraw (docs/11).
            me.restyle();
        });
        b
    }

    /// The card that adds a theme from a file.
    fn add_card(self: &Rc<Self>, ui: &Ui, width: i32) -> gtk4::Button {
        let t = &self.text;
        let b = gtk4::Button::new();
        b.add_css_class("ki-home-choice");
        let card = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32);
        card.add_css_class("ki-home-card");
        card.set_overflow(gtk4::Overflow::Hidden);
        card.add_css_class("ki-add");
        card.set_valign(gtk4::Align::Fill);
        card.set_vexpand(true);
        let inside = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32);
        inside.set_valign(gtk4::Align::Center);
        inside.set_vexpand(true);
        inside.append(&ui.icon("plus", 7.0));
        let words = ui.text_label(&tr!(t, "shell-theme-add"));
        words.set_wrap(true);
        words.set_halign(gtk4::Align::Center);
        words.set_justify(gtk4::Justification::Center);
        inside.append(&words);
        card.append(&inside);
        card.set_size_request(width, -1);
        b.set_child(Some(&card));
        ui.named(&b, &tr!(t, "shell-theme-add"));
        self.opens(
            &b,
            Screen::Pick {
                dir: None,
                page: 1,
                purpose: PickFor::Theme,
            },
        );
        b
    }

    /// Open the editor on `e`, showing it at once.
    fn open_editor(self: &Rc<Self>, e: &Entry) {
        self.theme_edit.replace(Some(Edit {
            stem: e.stem.clone(),
            own: e.origin.own(),
            control: Control::Wifi,
        }));
        themes::set_draft(Some(e.theme.clone()));
        self.note.replace(None);
        self.sub_page.set(1);
        self.stack.borrow_mut().push(Screen::ThemeEdit);
        self.restyle();
    }

    /// Change the theme being edited and show it.
    fn change_draft(self: &Rc<Self>, f: impl FnOnce(&mut Theme)) {
        let Some(mut d) = themes::draft() else {
            return;
        };
        f(&mut d);
        themes::set_draft(Some(d));
        self.note.replace(None);
        self.restyle();
    }

    pub(super) fn theme_edit_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, height: i32) {
        let t = &self.text;
        let (Some(edit), Some(draft)) = (self.theme_edit.borrow().clone(), themes::draft()) else {
            self.back();
            return;
        };
        page.append(&self.title_row(ui, &draft.name));
        let gap = ui.tokens.gap as i32;
        let width = self.width.get().max(1);
        let mut parts: Vec<gtk4::Widget> = Vec::new();
        parts.push(self.para(ui, &tr!(t, "shell-theme-tap-control")).upcast());

        // The controls, three to a row; the chosen one has a thick border.
        let grid = gtk4::Grid::new();
        grid.set_column_spacing(u32::try_from(gap).unwrap_or(0));
        grid.set_row_spacing(u32::try_from(gap).unwrap_or(0));
        grid.set_column_homogeneous(true);
        for (i, control) in themes::EDITED.into_iter().enumerate() {
            let tile = ui.tile(Tile { control, on: true });
            tile.add_css_class("ki-edit-tile");
            // The editor's tiles show the color, not whether the control is on.
            if let Some(words) = tile
                .child()
                .and_then(|c| c.last_child())
                .and_downcast::<gtk4::Box>()
                && let Some(state) = words.last_child()
                && words.first_child() != Some(state.clone())
            {
                words.remove(&state);
            }
            let chosen = control == edit.control;
            if chosen {
                tile.add_css_class("chosen");
            }
            tile.update_state(&[gtk4::accessible::State::Selected(Some(chosen))]);
            tile.set_hexpand(true);
            let me = Rc::clone(self);
            tile.connect_toggled(move |_| {
                if let Some(e) = me.theme_edit.borrow_mut().as_mut() {
                    e.control = control;
                }
                me.redraw();
            });
            let (col, row) = (i % 3, i / 3);
            grid.attach(
                &tile,
                i32::try_from(col).unwrap_or(0),
                i32::try_from(row).unwrap_or(0),
                1,
                1,
            );
        }
        let colors = gtk4::Box::new(gtk4::Orientation::Vertical, gap);
        colors.append(&grid);

        // The colors offered, the chosen control's own marked.
        let swatches = gtk4::Box::new(gtk4::Orientation::Horizontal, gap);
        swatches.set_homogeneous(true);
        let now = draft.control(edit.control);
        let size = ((width - gap * 7) / 8).min(ui.tokens.touch as i32 * 3 / 2);
        for (rgb, word) in themes::SWATCHES.into_iter().zip(swatch_words(t)) {
            let b = gtk4::Button::new();
            b.add_css_class("ki-swatch");
            let chosen = rgb == now;
            b.set_child(Some(&swatch(ui, rgb, chosen, size)));
            ui.named(&b, &word);
            b.update_state(&[gtk4::accessible::State::Selected(Some(chosen))]);
            let me = Rc::clone(self);
            let control = edit.control;
            b.connect_clicked(move |_| {
                me.change_draft(|d| {
                    d.controls.insert(control, rgb);
                });
            });
            swatches.append(&b);
        }
        colors.append(&swatches);
        parts.push(colors.upcast());

        // Corners, borders, shading and spacing.
        let labels = [
            tr!(t, "shell-theme-corners"),
            tr!(t, "shell-theme-borders"),
            tr!(t, "shell-theme-shading"),
            tr!(t, "shell-theme-spacing"),
        ];
        let label_w = labels
            .iter()
            .map(|l| ui.text_width(l, ui.tokens.text_body, false))
            .max()
            .unwrap_or(0)
            + gap * 2;
        let [corners, borders, shading, spacing] = labels;
        let choices: [Choice; 4] = [
            (
                corners,
                vec![
                    tr!(t, "shell-theme-square"),
                    tr!(t, "shell-theme-round"),
                    tr!(t, "shell-theme-rounder"),
                ],
                themes::corner_choice(&draft),
                Rc::new(themes::set_corners),
            ),
            (
                borders,
                vec![
                    tr!(t, "shell-theme-thin"),
                    tr!(t, "shell-theme-medium"),
                    tr!(t, "shell-theme-thick"),
                ],
                themes::border_choice(&draft),
                Rc::new(themes::set_borders),
            ),
            (
                shading,
                vec![
                    tr!(t, "shell-theme-none"),
                    tr!(t, "shell-theme-light"),
                    tr!(t, "shell-theme-medium-shade"),
                    tr!(t, "shell-theme-heavy"),
                ],
                themes::SHADING
                    .iter()
                    .position(|a| *a == draft.shading)
                    .unwrap_or(0),
                Rc::new(|d: &mut Theme, i: usize| {
                    themes::set_shading(d, themes::SHADING.get(i).copied().unwrap_or(Amount::None));
                }),
            ),
            (
                spacing,
                vec![
                    tr!(t, "shell-theme-compact"),
                    tr!(t, "shell-theme-normal"),
                    tr!(t, "shell-theme-roomy"),
                ],
                themes::SPACING
                    .iter()
                    .position(|s| *s == draft.density)
                    .unwrap_or(1),
                Rc::new(|d: &mut Theme, i: usize| {
                    d.density = themes::SPACING.get(i).copied().unwrap_or(Density::Normal);
                }),
            ),
        ];
        let look = gtk4::Box::new(gtk4::Orientation::Vertical, gap);
        for (label, names, at, set) in choices {
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, gap);
            let name = ui.text_label(&label);
            name.set_xalign(0.0);
            name.set_size_request(label_w, -1);
            row.append(&name);
            let me = Rc::clone(self);
            let pick = self.pick_one(
                ui,
                &names,
                at,
                width - label_w - gap,
                Rc::new(move |i| {
                    let set = Rc::clone(&set);
                    me.change_draft(move |d| set(d, i));
                }),
            );
            pick.set_hexpand(true);
            row.append(&pick);
            look.append(&row);
        }
        parts.push(look.upcast());

        // Whether it stays readable here and in black and white (docs/11, "Readability check").
        let mono = theme::tokens(
            &draft,
            &theme::Screen {
                px_per_mm: ui.px_per_mm,
                text_scale: 1.0,
                dark: ui.tokens.dark,
                mono: true,
                two_levels: false,
            },
            &theme::Monitor,
        );
        let readable = if ui.tokens.corrected.is_empty() && mono.corrected.is_empty() {
            tr!(t, "shell-theme-readable")
        } else {
            tr!(t, "shell-theme-corrected")
        };
        let box_ = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        box_.add_css_class("ki-group");
        box_.set_overflow(gtk4::Overflow::Hidden);
        box_.add_css_class("ki-readable");
        let l = ui.paragraph(&readable);
        l.set_size_request(width - gap * 2, -1);
        box_.append(&l);
        parts.push(box_.upcast());

        // Share as a File and Save.
        let buttons = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 2);
        buttons.set_homogeneous(true);
        let share = ui.button(&tr!(t, "shell-theme-share"), false);
        let save = ui.button(&tr!(t, "shell-theme-save"), true);
        let me = Rc::clone(self);
        let shared = edit.clone();
        share.connect_clicked(move |_| me.share_draft(&shared));
        let me = Rc::clone(self);
        save.connect_clicked(move |_| me.save_draft(&edit));
        buttons.append(&share);
        buttons.append(&save);
        parts.push(buttons.upcast());

        let me = Rc::clone(self);
        self.paged(
            ui,
            page,
            parts,
            height,
            &self.sub_page,
            Rc::new(move |n| {
                me.sub_page.set(n);
                me.redraw();
            }),
        );
    }

    /// Share the theme being changed as a file in the home folder.
    fn share_draft(self: &Rc<Self>, edit: &Edit) {
        let Some(theme) = themes::draft() else {
            return;
        };
        let path = themes::list()
            .into_iter()
            .find(|e| e.stem == edit.stem && e.origin.own())
            .and_then(|e| e.path);
        let entry = Entry {
            stem: edit.stem.clone(),
            theme,
            origin: Origin::Made,
            path,
            problems: 0,
        };
        let said = match themes::share(&entry) {
            Ok(p) => tr!(self.text, "shell-theme-shared", file = shown_path(&p)),
            Err(e) => failed_words(&self.text, &e),
        };
        self.note.replace(Some(said));
        self.redraw();
    }

    /// Save: the person's own theme is written again; an included one asks for a new name.
    fn save_draft(self: &Rc<Self>, edit: &Edit) {
        if !edit.own {
            self.open(Screen::ThemeName { rename: false });
            return;
        }
        let Some(theme) = themes::draft() else {
            return;
        };
        let saved = themes::save(&theme, Some(&edit.stem));
        self.after_save(saved, &theme.name);
    }

    /// Use a saved theme and leave the editor, or say why it was not saved.
    fn after_save(self: &Rc<Self>, saved: Result<String, themes::Failed>, name: &str) {
        let t = &self.text;
        let used = saved.map_err(|e| failed_words(t, &e)).and_then(|stem| {
            themes::choose(&stem).map_err(|e| tr!(t, "shell-not-saved", reason = e.to_string()))
        });
        match used {
            Ok(()) => {
                self.stack
                    .borrow_mut()
                    .retain(|s| !matches!(s, Screen::ThemeEdit | Screen::ThemeName { .. }));
                self.theme_edit.replace(None);
                themes::set_draft(None);
                self.sub_page.set(1);
                self.note.replace(Some(tr!(
                    self.text,
                    "shell-theme-saved",
                    name = name.to_owned()
                )));
                self.restyle();
            }
            Err(words) => {
                self.note.replace(Some(words));
                self.redraw();
            }
        }
    }

    /// A name for a new theme, or a new name for the one in use.
    pub(super) fn theme_name_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, rename: bool) {
        let t = &self.text;
        let chosen = themes::chosen();
        let entry = themes::list().into_iter().find(|e| e.stem == chosen);
        let (title, about, start, keep) = if rename {
            let Some(e) = entry.filter(|e| e.origin.own()) else {
                self.back();
                return;
            };
            (
                tr!(t, "shell-theme-rename-delete"),
                String::new(),
                e.theme.name.clone(),
                Some(e.stem),
            )
        } else {
            let Some(d) = themes::draft() else {
                self.back();
                return;
            };
            (
                tr!(t, "shell-theme-new-name"),
                tr!(t, "shell-theme-new-name-about", name = d.name.clone()),
                themes::free_name(&d.name, None),
                None,
            )
        };
        page.append(&self.title_row(ui, &title));
        if !about.is_empty() {
            page.append(&self.para(ui, &about));
        }
        let field = ui.text_field(&tr!(t, "shell-theme-name"), "");
        let entry_w = field.last_child().and_downcast::<gtk4::Entry>();
        if let Some(e) = &entry_w {
            e.set_text(&start);
        }
        page.append(&field);
        let save = ui.button(&tr!(t, "shell-theme-save"), true);
        let me = Rc::clone(self);
        save.connect_clicked(move |_| {
            let typed = entry_w
                .as_ref()
                .map(|e| e.text().to_string())
                .unwrap_or_default();
            let Some(name) = theme::safe_name(&typed) else {
                me.note
                    .replace(Some(tr!(me.text, "shell-theme-name-not-allowed")));
                me.redraw();
                return;
            };
            let name = themes::free_name(&name, keep.as_deref());
            if let Some(stem) = &keep {
                let Some(mut theme) = themes::list()
                    .into_iter()
                    .find(|e| &e.stem == stem)
                    .map(|e| e.theme)
                else {
                    return;
                };
                theme.name = name.clone();
                let saved = themes::save(&theme, Some(stem));
                me.after_save(saved, &name);
            } else if let Some(mut theme) = themes::draft() {
                theme.name = name.clone();
                let saved = themes::save(&theme, None);
                me.after_save(saved, &name);
            }
        });
        page.append(&save);
        if rename {
            let delete = ui.button(&tr!(t, "shell-theme-delete"), false);
            self.opens(&delete, Screen::ThemeDelete);
            page.append(&delete);
        }
    }

    /// Asking before deleting the person's own theme in use.
    pub(super) fn theme_delete_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        let chosen = themes::chosen();
        let Some(e) = themes::list()
            .into_iter()
            .find(|e| e.stem == chosen && e.origin.own())
        else {
            self.back();
            return;
        };
        page.append(&self.title_row(
            ui,
            &tr!(t, "shell-theme-delete-title", name = e.theme.name.clone()),
        ));
        page.append(&self.para(ui, &tr!(t, "shell-theme-delete-words")));
        let buttons = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
        buttons.set_homogeneous(true);
        let cancel = ui.button(&tr!(t, "shell-library-cancel"), false);
        let delete = ui.button(&tr!(t, "shell-theme-delete-button"), true);
        let me = Rc::clone(self);
        cancel.connect_clicked(move |_| me.back());
        let me = Rc::clone(self);
        delete.connect_clicked(move |_| {
            let said = match themes::delete(&e.stem) {
                Ok(()) => tr!(me.text, "shell-theme-deleted", name = e.theme.name.clone()),
                Err(err) => tr!(me.text, "shell-not-saved", reason = err.to_string()),
            };
            me.note.replace(Some(said));
            me.stack
                .borrow_mut()
                .retain(|s| !matches!(s, Screen::ThemeDelete | Screen::ThemeName { .. }));
            me.restyle();
        });
        buttons.append(&cancel);
        buttons.append(&delete);
        page.append(&buttons);
    }

    /// A file was chosen in the picker: add it as a theme and use it.
    pub(super) fn theme_chosen(self: &Rc<Self>, file: &Path) {
        self.stack
            .borrow_mut()
            .retain(|s| !matches!(s, Screen::Pick { .. }));
        let t = &self.text;
        let said = match themes::add(file) {
            Ok((stem, problems)) => {
                let name = themes::list()
                    .into_iter()
                    .find(|e| e.stem == stem)
                    .map(|e| e.theme.name)
                    .unwrap_or_default();
                if let Err(e) = themes::choose(&stem) {
                    tr!(t, "shell-not-saved", reason = e.to_string())
                } else if problems > 0 {
                    tr!(
                        t,
                        "shell-theme-added-with-problems",
                        name = name,
                        count = problems
                    )
                } else {
                    tr!(t, "shell-theme-added-done", name = name)
                }
            }
            Err(e) => failed_words(t, &e),
        };
        self.note.replace(Some(said));
        self.restyle();
    }
}

/// Why a theme was not saved, shared or added, in words.
fn failed_words(t: &Text, e: &themes::Failed) -> String {
    match e {
        themes::Failed::TooLarge => tr!(t, "shell-theme-too-large"),
        themes::Failed::NotTheme => tr!(t, "shell-theme-not-theme"),
        e => tr!(t, "shell-not-saved", reason = e.to_string()),
    }
}

/// One row of the editor: its name, the choices, the one chosen, and what choosing does.
type Choice = (String, Vec<String>, usize, Rc<dyn Fn(&mut Theme, usize)>);

/// The swatch colors' names, in the order of [`themes::SWATCHES`].
fn swatch_words(t: &Text) -> Vec<String> {
    vec![
        tr!(t, "shell-theme-green"),
        tr!(t, "shell-theme-blue"),
        tr!(t, "shell-theme-violet"),
        tr!(t, "shell-theme-pink"),
        tr!(t, "shell-theme-orange"),
        tr!(t, "shell-theme-yellow"),
        tr!(t, "shell-theme-gray"),
        tr!(t, "shell-theme-white"),
    ]
}

/// Theme files in `dir`, for Add from a File.
pub(super) fn theme_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| theme::EXTENSIONS.contains(&e))
        })
        .collect();
    out.sort_by_key(|p| gtk4::glib::CollationKey::from(file_name(p).as_str()));
    out
}

/// Set `cr`'s color.
fn paint(cr: &gtk4::cairo::Context, c: Rgb) {
    let [r, g, b] = c.0;
    cr.set_source_rgb(
        f64::from(r) / 255.0,
        f64::from(g) / 255.0,
        f64::from(b) / 255.0,
    );
}

/// A rectangle with `r` rounded corners.
fn rounded(cr: &gtk4::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let pi = std::f64::consts::PI;
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -pi / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, pi / 2.0);
    cr.arc(x + r, y + h - r, r, pi / 2.0, pi);
    cr.arc(x + r, y + r, r, pi, 3.0 * pi / 2.0);
    cr.close_path();
}

/// One color offered in the editor: a square in that color, with a thick border when chosen.
fn swatch(ui: &Ui, rgb: Rgb, chosen: bool, size: i32) -> gtk4::DrawingArea {
    let a = gtk4::DrawingArea::new();
    a.set_content_width(size);
    a.set_content_height(size * 4 / 5);
    let line = f64::from(ui.tokens.border.max(2));
    let (fg, accent) = (ui.tokens.colors.border, ui.tokens.colors.accent);
    let corner = f64::from(ui.tokens.corner);
    a.set_draw_func(move |_, cr, w, h| {
        let (w, h) = (f64::from(w), f64::from(h));
        let lw = if chosen { line * 2.5 } else { line };
        rounded(cr, lw / 2.0, lw / 2.0, w - lw, h - lw, corner);
        paint(cr, rgb);
        let _ = cr.fill_preserve();
        paint(cr, if chosen { accent } else { fg });
        cr.set_line_width(lw);
        let _ = cr.stroke();
    });
    ui.decorative(&a);
    a
}

/// A theme drawn small, as in `Theme.png`: its title row and four quick settings tiles in its own
/// colors, corners, borders, shading and shadow. Always drawn as in light mode, like a picture.
fn preview(ui: &Ui, t: &Theme, width: i32) -> gtk4::Overlay {
    let height = width * 11 / 20;
    let a = gtk4::DrawingArea::new();
    a.set_content_width(width);
    a.set_content_height(height);
    let (w, h) = (f64::from(width), f64::from(height));
    // The preview is drawn about a third of real size.
    let mm = w / 45.0;
    let line = (t.border_mm * mm * 1.6).max(1.5);
    let double = t.border == BorderStyle::Double;
    let no_border = t.border == BorderStyle::None;
    let radius = if t.corners == Corners::Rounded {
        t.corner_mm * mm
    } else {
        0.0
    };
    let shadow = t.shadow == Shadow::Hard;
    let ink = t.colors.border;
    let paper = t.colors.background;
    let band = title_fill(t);
    let hatch = t.shade_kind == theme::ShadeKind::Hatch;
    let fills: Vec<Rgb> = TILES.iter().map(|c| t.control(*c)).collect();
    let tiles = tile_rects(w, h);
    let rects = tiles.clone();
    a.set_draw_func(move |_, cr, _, _| {
        let stroke = |cr: &gtk4::cairo::Context, x: f64, y: f64, bw: f64, bh: f64, r: f64| {
            if no_border {
                return;
            }
            paint(cr, ink);
            cr.set_line_width(if double { line / 3.0 } else { line });
            rounded(cr, x, y, bw, bh, r);
            let _ = cr.stroke();
            if double {
                let d = line;
                rounded(
                    cr,
                    x + d,
                    y + d,
                    bw - d * 2.0,
                    bh - d * 2.0,
                    (r - d).max(0.0),
                );
                let _ = cr.stroke();
            }
        };
        // The page.
        let half = line / 2.0;
        rounded(cr, half, half, w - line, h - line, radius * 1.5);
        paint(cr, paper);
        let _ = cr.fill();
        // The title row.
        let title_h = h * 0.18;
        if let Some(fill) = band {
            cr.save().ok();
            rounded(cr, half, half, w - line, h - line, radius * 1.5);
            cr.clip();
            cr.rectangle(0.0, 0.0, w, title_h);
            paint(cr, fill);
            let _ = cr.fill();
            if hatch {
                paint(cr, ink);
                cr.set_line_width(1.0);
                let step = (mm * 1.2).max(3.0);
                let mut x = -title_h;
                while x < w {
                    cr.move_to(x, title_h);
                    cr.line_to(x + title_h, 0.0);
                    x += step;
                }
                let _ = cr.stroke();
            }
            cr.restore().ok();
        }
        paint(cr, ink);
        cr.set_line_width(line.max(1.0));
        cr.move_to(half, title_h);
        cr.line_to(w - half, title_h);
        let _ = cr.stroke();
        stroke(cr, half, half, w - line, h - line, radius * 1.5);
        // The tiles.
        for ((x, y, bw, bh), fill) in rects.iter().zip(&fills) {
            if shadow {
                let off = line * 1.5;
                paint(cr, ink);
                rounded(cr, x + off, y + off, *bw, *bh, radius);
                let _ = cr.fill();
            }
            paint(cr, *fill);
            rounded(cr, *x, *y, *bw, *bh, radius);
            let _ = cr.fill();
            stroke(cr, *x, *y, *bw, *bh, radius);
        }
    });
    ui.decorative(&a);
    let o = gtk4::Overlay::new();
    o.set_child(Some(&a));
    // The tiles' icons, on top of the drawing, black as on every light tile.
    let fixed = gtk4::Fixed::new();
    let icon_mm = (h * 0.2 / ui.px_per_mm.max(0.1)).min(5.0);
    let icon_px = f64::from(ui.px(icon_mm));
    for ((x, y, bw, bh), icon) in tiles.iter().zip(ICONS) {
        let img = ui.icon(icon, icon_mm);
        img.add_css_class("ki-preview-icon");
        ui.decorative(&img);
        fixed.put(&img, x + (bw - icon_px) / 2.0, y + (bh - icon_px) / 2.0);
    }
    fixed.set_can_target(false);
    o.add_overlay(&fixed);
    o
}

/// The four controls a preview shows, and their icons.
const TILES: [Control; 4] = [
    Control::Wifi,
    Control::Bluetooth,
    Control::Airplane,
    Control::Fast,
];
const ICONS: [&str; 4] = ["wifi-high", "bluetooth", "airplane", "lightning"];

/// Where a preview's four tiles go, two by two under the title row.
fn tile_rects(w: f64, h: f64) -> Vec<(f64, f64, f64, f64)> {
    let pad = w * 0.07;
    let top = h * 0.18 + pad * 0.8;
    let gap = w * 0.05;
    let bw = (w - pad * 2.0 - gap) / 2.0;
    let bh = (h - top - pad * 0.9 - gap) / 2.0;
    let mut v = Vec::new();
    for row in 0..2 {
        for col in 0..2 {
            v.push((
                pad + f64::from(col) * (bw + gap),
                top + f64::from(row) * (bh + gap),
                bw,
                bh,
            ));
        }
    }
    v
}

/// The title row's fill in a preview: the theme's shading, in its control color when it has
/// one, or none.
fn title_fill(t: &Theme) -> Option<Rgb> {
    if t.shading == Amount::None || !t.shade_places.title {
        return None;
    }
    if themes::colored(t) {
        return Some(t.control_on);
    }
    Some(match t.shading {
        Amount::Light => Rgb([0xdd, 0xdd, 0xdd]),
        Amount::Medium => Rgb([0xaa, 0xaa, 0xaa]),
        _ => t.colors.text,
    })
}
