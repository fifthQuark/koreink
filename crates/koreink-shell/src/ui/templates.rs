// SPDX-License-Identifier: MIT OR Apache-2.0
//! The page frame and the six templates of docs/10: Grid, List, Detail, Choice, Panel and Message.
//! A new screen uses one of these; a seventh needs a reason in docs/00.

use gtk4::prelude::*;
use koreink_text::tr;

use super::{Choice, Ui};

/// Page footer: which page of how many.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Footer {
    /// This page, from 1.
    pub page: u32,
    /// Pages in all. The footer is hidden when there is one.
    pub pages: u32,
}

/// A group of rows with an optional heading above its panel.
#[derive(Debug)]
pub struct Group {
    /// Heading, or `None`.
    pub heading: Option<String>,
    /// The rows, made with [`Ui::row`], [`Ui::switch_row`], [`Ui::slider_row`] or
    /// [`Ui::stepper_row`].
    pub rows: Vec<gtk4::Widget>,
}

fn vbox(spacing: i32) -> gtk4::Box {
    gtk4::Box::new(gtk4::Orientation::Vertical, spacing)
}

impl Ui {
    /// The page frame: bar, title row, body, footer (docs/10, "Page frame"). The body fits the
    /// screen and never scrolls. The running shell has no bar here: its bar is a surface of its
    /// own above every page.
    pub fn frame(
        &self,
        bar: Option<&gtk4::Button>,
        title: &impl IsA<gtk4::Widget>,
        body: &impl IsA<gtk4::Widget>,
        footer: Option<Footer>,
    ) -> gtk4::Box {
        let page = vbox(0);
        if let Some(bar) = bar {
            page.append(bar);
        }
        let inner = vbox(self.tokens.gap as i32 * 2);
        inner.add_css_class("ki-page");
        inner.set_vexpand(true);
        inner.append(title);
        body.set_vexpand(true);
        inner.append(body);
        if let Some(f) = footer.filter(|f| f.pages > 1) {
            inner.append(&self.footer(f));
        }
        page.append(&inner);
        page
    }

    /// Page footer: Previous, "2 of 5", Next. Previous is hidden on the first page and Next on the
    /// last, without moving the rest.
    pub fn footer(&self, f: Footer) -> gtk4::CenterBox {
        self.footer_parts(f).0
    }

    /// The footer and its Previous and Next buttons, for pages that act on them.
    pub fn footer_parts(&self, f: Footer) -> (gtk4::CenterBox, gtk4::Button, gtk4::Button) {
        let t = &self.text;
        let bar = gtk4::CenterBox::new();
        bar.add_css_class("ki-footer");
        let prev = self.button(&tr!(t, "shell-previous"), false);
        prev.set_css_classes(&["ki-action"]);
        prev.set_opacity(if f.page > 1 { 1.0 } else { 0.0 });
        prev.set_sensitive(f.page > 1);
        let next = self.button(&tr!(t, "shell-next"), false);
        next.set_css_classes(&["ki-action", "next"]);
        next.set_opacity(if f.page < f.pages { 1.0 } else { 0.0 });
        next.set_sensitive(f.page < f.pages);
        let at = self.progress(&tr!(t, "shell-page-of", page = f.page, pages = f.pages));
        at.remove_css_class("ki-note");
        bar.set_start_widget(Some(&prev));
        bar.set_center_widget(Some(&at));
        bar.set_end_widget(Some(&next));
        self.add_pager(&prev, &next);
        (bar, prev, next)
    }

    /// List template: groups of rows, each group in one bordered panel with its heading above.
    pub fn list(&self, groups: Vec<Group>) -> gtk4::Box {
        let body = vbox(0);
        // Marks a list a paged page may split between rows (settings_tab::paged).
        body.add_css_class("ki-list");
        for g in groups {
            if let Some(h) = g.heading {
                let l = self.heading(&h);
                l.add_css_class("ki-group-heading");
                body.append(&l);
            }
            let panel = vbox(0);
            panel.add_css_class("ki-group");
            panel.set_overflow(gtk4::Overflow::Hidden);
            for r in g.rows {
                r.add_css_class("ki-row");
                panel.append(&r);
            }
            body.append(&panel);
        }
        body
    }

    /// Columns for a grid `width` pixels wide, and the width of each, so that a column is about a
    /// cover wide (docs/10). Rounded, so covers stay near that width rather than always growing.
    pub fn grid_cell(&self, width: i32) -> (i32, i32) {
        self.grid_cell_with(width, self.tokens.cover_width as i32)
    }

    /// [`Ui::grid_cell`] for covers about `cover` pixels wide, such as the Library's own size.
    pub fn grid_cell_with(&self, width: i32, cover: i32) -> (i32, i32) {
        let gap = self.tokens.gap as i32;
        let cell = cover + gap;
        let columns = (f64::from(width + gap) / f64::from(cell.max(1))).round();
        #[expect(clippy::cast_possible_truncation, reason = "clamped to 2..=12 next")]
        let columns = (columns as i32).clamp(2, 12);
        (columns, (width - gap * (columns - 1)) / columns)
    }

    /// Grid template: tiles in as many columns as fit, each about a cover wide.
    pub fn grid(&self, tiles: Vec<gtk4::Widget>, width: i32) -> gtk4::Grid {
        self.grid_with(tiles, width, self.tokens.cover_width as i32)
    }

    /// [`Ui::grid`] for covers about `cover` pixels wide.
    pub fn grid_with(&self, tiles: Vec<gtk4::Widget>, width: i32, cover: i32) -> gtk4::Grid {
        let g = gtk4::Grid::new();
        let gap = self.tokens.gap as i32;
        g.set_row_spacing(gap as u32 * 2);
        g.set_column_spacing(gap as u32);
        g.set_column_homogeneous(true);
        g.set_valign(gtk4::Align::Start);
        let (columns, _) = self.grid_cell_with(width, cover);
        let n = tiles.len();
        for (i, t) in tiles.into_iter().enumerate() {
            let i = i32::try_from(i).unwrap_or(i32::MAX);
            g.attach(&t, i % columns, i / columns, 1, 1);
        }
        // A short first row keeps its covers' size and starts at the reading side: the empty
        // places are filled, so the columns do not spread a few covers across the page (D87).
        let n = i32::try_from(n).unwrap_or(i32::MAX);
        for i in n..columns {
            let empty = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            empty.set_hexpand(true);
            g.attach(&empty, i, 0, 1, 1);
        }
        g
    }

    /// Detail template: a picture beside the title, facts and actions, then rows, then one
    /// action at the bottom.
    pub fn detail(
        &self,
        picture: &impl IsA<gtk4::Widget>,
        title: &str,
        facts: &[String],
        actions: &[gtk4::Button],
        rows: Group,
        last: Option<&gtk4::Button>,
    ) -> gtk4::Box {
        let body = vbox(self.tokens.group_gap as i32);
        let top = gtk4::Box::new(gtk4::Orientation::Horizontal, self.tokens.gap as i32 * 2);
        top.append(picture);
        let side = vbox(self.tokens.gap as i32);
        side.set_hexpand(true);
        let t = self.paragraph(title);
        t.add_css_class("ki-big-title");
        t.set_accessible_role(gtk4::AccessibleRole::Heading);
        side.append(&t);
        for f in facts {
            side.append(&self.text_label(f));
        }
        let buttons = vbox(self.tokens.gap as i32);
        buttons.set_vexpand(true);
        buttons.set_valign(gtk4::Align::End);
        for a in actions {
            buttons.append(a);
        }
        side.append(&buttons);
        top.append(&side);
        body.append(&top);
        body.append(&self.list(vec![rows]));
        if let Some(b) = last {
            let spacer = vbox(0);
            spacer.set_vexpand(true);
            body.append(&spacer);
            body.append(b);
        }
        body
    }

    /// Choice template: pick one, applied at once, with no Save button. `segments` picks which
    /// list is shown when there are several, such as one per file format.
    pub fn choice_page(
        &self,
        segments: Option<&gtk4::Box>,
        options: &[Choice],
        selected: usize,
        after: &[gtk4::Widget],
    ) -> gtk4::Box {
        let body = vbox(self.tokens.group_gap as i32);
        if let Some(s) = segments {
            body.append(s);
        }
        let panel = vbox(0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        let mut first: Option<gtk4::CheckButton> = None;
        for (i, o) in options.iter().enumerate() {
            let b = self.choice(o, i == selected, first.as_ref());
            b.add_css_class("ki-row");
            first.get_or_insert_with(|| b.clone());
            panel.append(&b);
        }
        body.append(&panel);
        for w in after {
            body.append(w);
        }
        body
    }

    /// Panel template: a sheet over the top of the page, with the page still visible below.
    pub fn panel(
        &self,
        sheet: &impl IsA<gtk4::Widget>,
        below: &impl IsA<gtk4::Widget>,
    ) -> gtk4::Overlay {
        let o = gtk4::Overlay::new();
        o.set_child(Some(below));
        let s = vbox(0);
        s.add_css_class("ki-sheet");
        s.set_vexpand(false);
        s.set_valign(gtk4::Align::Start);
        s.append(sheet);
        o.add_overlay(&s);
        o
    }

    /// Message template: a box at the bottom of the screen with a title, words, an optional
    /// field, and at most two buttons. `main` is the one bold action, placed at the end.
    pub fn message(
        &self,
        title: &str,
        words: &str,
        field: Option<&gtk4::Box>,
        other: Option<&gtk4::Button>,
        main: &gtk4::Button,
    ) -> gtk4::Box {
        let outer = vbox(0);
        outer.set_valign(gtk4::Align::End);
        let m = vbox(self.tokens.gap as i32 * 2);
        m.add_css_class("ki-message");
        m.set_accessible_role(gtk4::AccessibleRole::AlertDialog);
        let t = self.heading(title);
        t.set_css_classes(&["ki-message-title"]);
        m.append(&t);
        m.append(&self.paragraph(words));
        if let Some(f) = field {
            m.append(f);
        }
        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, self.tokens.gap as i32 * 2);
        row.set_homogeneous(true);
        if let Some(b) = other {
            row.append(b);
        }
        row.append(main);
        m.append(&row);
        outer.append(&m);
        outer
    }
}
