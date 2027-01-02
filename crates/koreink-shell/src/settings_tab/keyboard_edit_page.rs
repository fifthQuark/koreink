// SPDX-License-Identifier: MIT OR Apache-2.0
//! Editing a language's on-screen layout (docs/15 "Editing a layout", `KeyboardEdit.png`,
//! D134): Letters, Capitals or Symbols; tap a key, then change what it types, its width or its
//! place, add a key beside it, or remove it. Space, Enter, Delete, Shift, the symbols key and the
//! language key can be moved but not removed. Save writes squeekboard's own layout file; Put
//! Back Standard removes it, kept once for Undo. The layout itself is in
//! [`crate::keyboard_layout`].

use std::rc::Rc;

use gtk4::prelude::*;
use koreink_text::tr;

use super::SettingsTab;
use super::keyboard_page::sources;
use crate::keyboard_layout::{self as layout, Key, Kind, Layout, Problem, Width};
use crate::ui::Ui;

/// The layout being edited, kept while the page is drawn again.
#[derive(Debug, Clone)]
pub(super) struct Editing {
    /// The XKB layout, such as `us`.
    xkb: String,
    layout: Layout,
    /// Letters, Capitals or Symbols.
    view: usize,
    /// The key tapped: its row and place.
    key: Option<(usize, usize)>,
    /// A line to show, such as why the layout was not saved.
    said: Option<String>,
}

/// Width choices, in the order of the page.
const WIDTHS: [Width; 3] = [Width::Narrow, Width::Normal, Width::Wide];

impl SettingsTab {
    /// The name shown on a key.
    fn key_label(&self, k: &Key) -> String {
        let t = &self.text;
        match &k.kind {
            Kind::Text(s) => s.clone(),
            Kind::Shift => tr!(t, "shell-key-shift"),
            Kind::Delete => tr!(t, "shell-key-delete"),
            Kind::Enter => tr!(t, "shell-key-enter"),
            Kind::Space => tr!(t, "shell-key-space"),
            Kind::Symbols => tr!(t, "shell-key-symbols"),
            Kind::Letters => tr!(t, "shell-key-letters"),
            Kind::Language => tr!(t, "shell-key-language"),
        }
    }

    fn problem_words(&self, p: &Problem) -> String {
        let t = &self.text;
        match p {
            Problem::EmptyRow => tr!(t, "shell-layout-empty-row"),
            Problem::EmptyKey => tr!(t, "shell-layout-empty-key"),
            Problem::Missing(k) => {
                let key = self.key_label(&Key {
                    kind: k.clone(),
                    width: Width::Normal,
                    other: Vec::new(),
                });
                tr!(t, "shell-layout-missing", key = key)
            }
        }
    }

    /// Start editing the layout at `at` in the languages list: the person's own, or the
    /// standard one when there is none or it cannot be read.
    fn start_editing(&self, at: usize) -> Option<Editing> {
        let xkb = sources().get(at).cloned()?;
        let (l, said) = match layout::load(&xkb) {
            layout::Saved::Own(l) => (l, None),
            layout::Saved::None => (Layout::standard(&xkb)?, None),
            layout::Saved::Unreadable => (
                Layout::standard(&xkb)?,
                Some(tr!(self.text, "shell-layout-broken")),
            ),
        };
        Some(Editing {
            xkb,
            layout: l,
            view: 0,
            key: None,
            said,
        })
    }

    /// Change the layout being edited with `f`, then draw the page again.
    fn edit_layout(self: &Rc<Self>, f: impl FnOnce(&mut Editing)) {
        if let Some(e) = self.kb_edit.borrow_mut().as_mut() {
            f(e);
        }
        self.redraw();
    }

    /// The layout editor (`KeyboardEdit.png`).
    pub(super) fn keyboard_edit_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, at: usize) {
        let t = &self.text;
        let fresh = self
            .kb_edit
            .borrow()
            .as_ref()
            .is_none_or(|e| sources().get(at) != Some(&e.xkb));
        if fresh {
            let e = self.start_editing(at);
            self.kb_edit.replace(e);
        }
        let Some(e) = self.kb_edit.borrow().clone() else {
            page.append(&self.title_row(ui, &tr!(t, "shell-keyboard-languages")));
            page.append(&self.para(ui, &tr!(t, "shell-layout-none")));
            return;
        };
        page.append(&self.title_row(
            ui,
            &tr!(t, "shell-layout-title", language = self.layout_name(&e.xkb)),
        ));
        let gap = ui.tokens.gap as i32;

        // Letters, Capitals, Symbols.
        let names = [
            tr!(t, "shell-layout-letters"),
            tr!(t, "shell-layout-capitals"),
            tr!(t, "shell-layout-symbols"),
        ];
        let seg = ui.segments(&names, e.view);
        let mut child = seg.first_child();
        let mut i = 0;
        while let Some(w) = child {
            if let Ok(b) = w.clone().downcast::<gtk4::Button>() {
                let me = Rc::clone(self);
                let view = i;
                b.connect_clicked(move |_| {
                    me.edit_layout(|e| {
                        e.view = view;
                        e.key = None;
                    })
                });
            }
            i += 1;
            child = w.next_sibling();
        }
        page.append(&seg);

        // The keyboard, laid out as it types: left to right in every language. Keys sit on a grid
        // of fifths of a key, so their widths keep their proportions and each row is centred.
        let board = gtk4::Grid::new();
        board.add_css_class("ki-group");
        board.set_overflow(gtk4::Overflow::Hidden);
        board.set_direction(gtk4::TextDirection::Ltr);
        board.set_column_homogeneous(true);
        board.set_row_spacing(ui.tokens.gap / 2);
        board.set_margin_top(0);
        let rows = e.layout.views.get(e.view).cloned().unwrap_or_default();
        let total = rows
            .iter()
            .map(|row| row.iter().map(|k| fifths(k.width)).sum::<i32>())
            .max()
            .unwrap_or(1);
        let mut labels: Vec<(gtk4::Label, (usize, usize))> = Vec::new();
        for (r, row) in rows.iter().enumerate() {
            let used: i32 = row.iter().map(|k| fifths(k.width)).sum();
            let mut col = (total - used) / 2;
            for (c, k) in row.iter().enumerate() {
                let label = self.key_label(k);
                let b = gtk4::Button::new();
                let l = ui.text_label(&label);
                l.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                l.set_xalign(0.5);
                if k.kind == Kind::Language {
                    // As on the keyboard: a globe, its name for screen readers.
                    let pic = ui.icon("globe", 4.0);
                    ui.decorative(&pic);
                    b.set_child(Some(&pic));
                } else {
                    b.set_child(Some(&l));
                }
                b.set_css_classes(&["ki-button", "ki-key"]);
                let chosen = e.key == Some((r, c));
                if chosen {
                    b.add_css_class("main");
                }
                b.update_state(&[gtk4::accessible::State::Selected(Some(chosen))]);
                b.set_margin_start(gap / 4);
                b.set_margin_end(gap / 4);
                ui.named(&b, &tr!(t, "shell-layout-key", key = label.as_str()));
                let me = Rc::clone(self);
                b.connect_clicked(move |_| me.edit_layout(|e| e.key = Some((r, c))));
                labels.push((l, (r, c)));
                #[expect(clippy::cast_possible_wrap, reason = "a handful of rows")]
                board.attach(&b, col, r as i32, fifths(k.width), 1);
                col += fifths(k.width);
            }
        }
        page.append(&board);

        let chosen = e
            .key
            .and_then(|(r, c)| rows.get(r).and_then(|row| row.get(c)).cloned());
        // Move Left, Move Right, Add a Key, Remove.
        let tools = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        tools.add_css_class("ki-group");
        tools.set_overflow(gtk4::Overflow::Hidden);
        tools.set_homogeneous(true);
        // Left and right are the keyboard's own, which runs left to right in every language: the
        // tools keep that order, and their arrows are not mirrored.
        tools.set_direction(gtk4::TextDirection::Ltr);
        let (left, right) = if ui.rtl() {
            ("caret-right", "caret-left")
        } else {
            ("caret-left", "caret-right")
        };
        for (icon, name, what) in [
            (left, tr!(t, "shell-layout-move-left"), Tool::Left),
            (right, tr!(t, "shell-layout-move-right"), Tool::Right),
            ("plus", tr!(t, "shell-layout-add"), Tool::Add),
            ("trash", tr!(t, "shell-layout-remove"), Tool::Remove),
        ] {
            let b = gtk4::Button::new();
            b.set_direction(gtk4::TextDirection::Ltr);
            b.add_css_class("ki-action");
            let col = gtk4::Box::new(gtk4::Orientation::Vertical, gap / 2);
            let pic = ui.icon(icon, 5.0);
            ui.decorative(&pic);
            col.append(&pic);
            let l = ui.text_label(&name);
            l.set_xalign(0.5);
            l.set_justify(gtk4::Justification::Center);
            col.append(&l);
            b.set_child(Some(&col));
            ui.named(&b, &name);
            let usable = match (&chosen, what) {
                (None, _) => false,
                (Some(k), Tool::Remove) => !k.kind.required(),
                _ => true,
            };
            b.set_sensitive(usable);
            let me = Rc::clone(self);
            b.connect_clicked(move |_| me.edit_layout(|e| tool(e, what)));
            tools.append(&b);
        }
        page.append(&tools);

        // What the key types, and its width.
        if let Some(k) = &chosen {
            let group = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            group.add_css_class("ki-group");
            group.set_overflow(gtk4::Overflow::Hidden);
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, gap);
            row.add_css_class("ki-row");
            let types = tr!(t, "shell-layout-types");
            let n = ui.text_label(&types);
            n.set_hexpand(true);
            n.set_xalign(0.0);
            row.append(&n);
            let entry = ui.field();
            ui.named(&entry, &types);
            entry.set_max_length(8);
            entry.set_width_chars(3);
            entry.set_max_width_chars(4);
            entry.set_hexpand(false);
            match &k.kind {
                Kind::Text(s) => entry.set_text(s),
                _ => {
                    entry.set_text(&self.key_label(k));
                    entry.set_sensitive(false);
                }
            }
            let me = Rc::clone(self);
            let at = e.key;
            entry.connect_changed(move |en| {
                let text = en.text().to_string();
                if let Some(ed) = me.kb_edit.borrow_mut().as_mut()
                    && let Some((r, c)) = at
                    && let Some(key) = ed
                        .layout
                        .views
                        .get_mut(ed.view)
                        .and_then(|v| v.get_mut(r))
                        .and_then(|row| row.get_mut(c))
                    && matches!(key.kind, Kind::Text(_))
                {
                    key.kind = Kind::Text(text.clone());
                }
                // The key shows what it will type at once, without drawing the page again.
                for (l, place) in &labels {
                    if Some(*place) == at {
                        l.set_text(&text);
                    }
                }
            });
            row.append(&entry);
            group.append(&row);
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, gap);
            row.add_css_class("ki-row");
            let wname = tr!(t, "shell-layout-width");
            let n = ui.text_label(&wname);
            n.set_hexpand(true);
            n.set_xalign(0.0);
            row.append(&n);
            let names = [
                tr!(t, "shell-layout-narrow"),
                tr!(t, "shell-layout-normal"),
                tr!(t, "shell-layout-wide"),
            ];
            let now = WIDTHS.iter().position(|w| *w == k.width).unwrap_or(1);
            let seg = ui.segments(&names, now);
            let mut child = seg.first_child();
            let mut i = 0;
            while let Some(w) = child {
                if let Ok(b) = w.clone().downcast::<gtk4::Button>() {
                    let choice = names.get(i).cloned().unwrap_or_default();
                    ui.named(&b, &tr!(t, "shell-layout-width-choice", choice = choice));
                    let me = Rc::clone(self);
                    let width = WIDTHS[i.min(2)];
                    b.connect_clicked(move |_| {
                        me.edit_layout(|e| {
                            if let Some((r, c)) = e.key
                                && let Some(key) = e
                                    .layout
                                    .views
                                    .get_mut(e.view)
                                    .and_then(|v| v.get_mut(r))
                                    .and_then(|row| row.get_mut(c))
                            {
                                key.width = width;
                            }
                        });
                    });
                }
                i += 1;
                child = w.next_sibling();
            }
            row.append(&seg);
            group.append(&row);
            page.append(&group);
        }

        let spacer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        spacer.set_vexpand(true);
        page.append(&spacer);
        let buttons = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 2);
        buttons.set_homogeneous(true);
        let undo = layout::can_undo(&e.xkb);
        let back = if undo {
            ui.button(&tr!(t, "shell-layout-undo"), false)
        } else {
            ui.button(&tr!(t, "shell-layout-standard"), false)
        };
        let me = Rc::clone(self);
        let xkb = e.xkb.clone();
        back.connect_clicked(move |_| {
            let ok = if undo {
                layout::undo(&xkb)
            } else {
                layout::put_back(&xkb)
            };
            let said = match ok {
                Ok(()) if undo => tr!(me.text, "shell-layout-undone"),
                Ok(()) => tr!(me.text, "shell-layout-standard-done"),
                Err(err) => tr!(me.text, "shell-layout-not-saved", reason = err.to_string()),
            };
            // Read the layout again: the person's own, or the standard one.
            let at = sources().iter().position(|s| *s == xkb).unwrap_or(0);
            let fresh = me.start_editing(at);
            me.kb_edit.replace(fresh);
            me.edit_layout(|e| e.said = Some(said));
        });
        buttons.append(&back);
        let save = ui.button(&tr!(t, "shell-layout-save"), true);
        let me = Rc::clone(self);
        save.connect_clicked(move |_| {
            let Some(e) = me.kb_edit.borrow().clone() else {
                return;
            };
            let said = match e.layout.check() {
                Err(p) => me.problem_words(&p),
                Ok(()) => match layout::save(&e.xkb, &e.layout) {
                    Ok(()) => tr!(me.text, "shell-layout-saved"),
                    Err(err) => tr!(me.text, "shell-layout-not-saved", reason = err.to_string()),
                },
            };
            me.edit_layout(|e| e.said = Some(said));
        });
        buttons.append(&save);
        page.append(&buttons);
        // What just happened, in place of the note, so the page keeps its height.
        let said = e
            .said
            .clone()
            .unwrap_or_else(|| tr!(t, "shell-layout-note"));
        page.append(&self.para(ui, &said));
    }
}

/// How much of a row a key takes, in fifths of a normal key.
fn fifths(w: Width) -> i32 {
    match w {
        Width::Narrow => 4,
        Width::Normal => 5,
        Width::Wide => 8,
        Width::Space => 20,
    }
}

/// A tool under the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Left,
    Right,
    Add,
    Remove,
}

/// Do `what` to the chosen key.
fn tool(e: &mut Editing, what: Tool) {
    let Some((r, c)) = e.key else { return };
    let Some(row) = e.layout.views.get_mut(e.view).and_then(|v| v.get_mut(r)) else {
        return;
    };
    if c >= row.len() {
        return;
    }
    match what {
        Tool::Left if c > 0 => {
            row.swap(c, c - 1);
            e.key = Some((r, c - 1));
        }
        Tool::Right if c + 1 < row.len() => {
            row.swap(c, c + 1);
            e.key = Some((r, c + 1));
        }
        Tool::Add => {
            row.insert(c + 1, Key::text(""));
            e.key = Some((r, c + 1));
        }
        Tool::Remove if !row[c].kind.required() => {
            row.remove(c);
            e.key = None;
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_move_add_and_remove_but_keep_the_required_keys() {
        let Some(l) = Layout::standard("us") else {
            unreachable!("XKB knows us");
        };
        let mut e = Editing {
            xkb: "us".into(),
            layout: l,
            view: 0,
            key: Some((0, 0)),
            said: None,
        };
        tool(&mut e, Tool::Left);
        assert_eq!(e.key, Some((0, 0)), "nothing left of the first key");
        tool(&mut e, Tool::Right);
        assert_eq!(e.key, Some((0, 1)));
        assert_eq!(e.layout.views[0][0][1], Key::text("q"));
        tool(&mut e, Tool::Add);
        assert_eq!(e.layout.views[0][0][2], Key::text(""));
        assert_eq!(e.layout.check(), Err(Problem::EmptyKey));
        tool(&mut e, Tool::Remove);
        assert_eq!(e.layout.check(), Ok(()));
        // Shift stays.
        e.key = Some((2, 0));
        tool(&mut e, Tool::Remove);
        assert_eq!(e.layout.views[0][2][0].kind, Kind::Shift);
    }
}
