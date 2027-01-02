// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Home Page (docs/10 "Home pages", `HomeSettings.png`): the two built-in pages, each
//! drawn small, and the sections, each turned on or off, with Change the Order. Pages offered by
//! plugins and Find More Home Pages come with the Plugins page in version 2 (docs/20).

use std::rc::Rc;

use gtk4::prelude::*;
use koreink_text::tr;

use super::{Screen, SettingsTab};
use crate::books::{self, HomePage, Section};
use crate::ui::{Group, Ui};

impl SettingsTab {
    /// The name of a home page.
    pub(super) fn home_page_name(&self, page: HomePage) -> String {
        match page {
            HomePage::BookList => tr!(self.text, "shell-home-book-list"),
            HomePage::CurrentBook => tr!(self.text, "shell-home-current-book"),
        }
    }

    /// The name of a section.
    fn section_name(&self, s: Section) -> String {
        match s {
            Section::Continue => tr!(self.text, "shell-books-continue-reading"),
            Section::Recent => tr!(self.text, "shell-books-recent-books"),
        }
    }

    /// The page saved in Settings, or the note that it was not.
    fn saved(self: &Rc<Self>, ok: bool) {
        if !ok {
            self.note
                .replace(Some(tr!(self.text, "shell-home-not-saved")));
        }
        self.redraw();
    }

    pub(super) fn home_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-settings-home-page")));
        let choice = books::home_choice();
        let gap = ui.tokens.gap as i32;

        // The pages, side by side, each drawn small.
        let cards = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 3);
        cards.set_halign(gtk4::Align::Start);
        let width = self.width.get();
        // Three across in the design, with room left for a plugin's page in version 2.
        let card_w = ((width - gap * 6) / 3).max(gap * 8);
        for p in HomePage::ALL {
            let chosen = p == choice.page;
            let b = gtk4::ToggleButton::new();
            b.set_active(chosen);
            b.add_css_class("ki-home-choice");
            let col = gtk4::Box::new(gtk4::Orientation::Vertical, gap);
            let frame = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            frame.add_css_class("ki-home-card");
            frame.set_overflow(gtk4::Overflow::Hidden);
            if chosen {
                frame.add_css_class("selected");
            }
            frame.append(&preview(ui, p, card_w - gap * 2));
            col.append(&frame);
            let name = ui.text_label(&self.home_page_name(p));
            name.set_xalign(0.0);
            if chosen {
                // Bold at the same size, so both names stay on one line.
                let bold = gtk4::pango::AttrList::new();
                bold.insert(gtk4::pango::AttrInt::new_weight(gtk4::pango::Weight::Bold));
                name.set_attributes(Some(&bold));
            }
            col.append(&name);
            let from = ui.text_label(&tr!(t, "shell-home-built-in"));
            from.set_xalign(0.0);
            from.add_css_class("ki-note");
            col.append(&from);
            col.set_size_request(card_w, -1);
            b.set_child(Some(&col));
            ui.named(&b, &self.home_page_name(p));
            b.update_property(&[gtk4::accessible::Property::Description(&tr!(
                t,
                "shell-home-built-in"
            ))]);
            let me = Rc::clone(self);
            b.connect_toggled(move |b| {
                if chosen {
                    // Tapping the chosen page keeps it chosen.
                    if !b.is_active() {
                        b.set_active(true);
                    }
                    return;
                }
                me.saved(books::save_home_page(p));
            });
            cards.append(&b);
        }
        page.append(&cards);

        // Sections: each on or off, then the order.
        let mut rows: Vec<gtk4::Widget> = Vec::new();
        for (s, on) in &choice.sections {
            let row = ui.switch_row(&self.section_name(*s), *on);
            if let Some(sw) = row.last_child().and_downcast::<gtk4::ToggleButton>() {
                let me = Rc::clone(self);
                let s = *s;
                sw.connect_toggled(move |b| {
                    let ok = books::save_shown(s, b.is_active());
                    if !ok {
                        me.saved(false);
                    }
                });
            }
            rows.push(row.upcast());
        }
        let order = ui.row(&tr!(t, "shell-home-order"), "", true);
        self.opens(&order, Screen::HomeOrder);
        rows.push(order.upcast());
        page.append(&ui.list(vec![Group {
            heading: Some(tr!(t, "shell-home-sections")),
            rows,
        }]));
    }

    /// Change the Order: each section with Move Up and Move Down.
    pub(super) fn home_order_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-home-order")));
        let order: Vec<Section> = books::home_choice()
            .sections
            .iter()
            .map(|(s, _)| *s)
            .collect();
        let gap = ui.tokens.gap as i32;
        let mut rows: Vec<gtk4::Widget> = Vec::new();
        for (i, s) in order.iter().enumerate() {
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, gap);
            row.add_css_class("ki-row");
            let name = ui.text_label(&self.section_name(*s));
            name.set_hexpand(true);
            name.set_xalign(0.0);
            row.append(&name);
            for (up, icon, words) in [
                (
                    true,
                    "caret-up",
                    tr!(t, "shell-home-move-up", section = self.section_name(*s)),
                ),
                (
                    false,
                    "caret-down",
                    tr!(t, "shell-home-move-down", section = self.section_name(*s)),
                ),
            ] {
                let to = if up { i.checked_sub(1) } else { Some(i + 1) };
                let Some(to) = to.filter(|to| *to < order.len()) else {
                    // Keeps the buttons in line on the first and last rows.
                    let space = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
                    space.set_size_request(ui.tokens.touch as i32, -1);
                    row.append(&space);
                    continue;
                };
                let b = gtk4::Button::new();
                b.add_css_class("ki-action");
                b.set_child(Some(&ui.icon(icon, 5.0)));
                b.set_size_request(ui.tokens.touch as i32, ui.tokens.touch as i32);
                ui.named(&b, &words);
                let me = Rc::clone(self);
                let mut moved = order.clone();
                moved.swap(i, to);
                b.connect_clicked(move |_| me.saved(books::save_order(&moved)));
                row.append(&b);
            }
            rows.push(row.upcast());
        }
        page.append(&ui.list(vec![Group {
            heading: None,
            rows,
        }]));
    }
}

/// A home page drawn small, as in `HomeSettings.png`: grey blocks for covers and text, black for
/// the main button, outlined for the Continue Reading row.
fn preview(ui: &Ui, page: HomePage, width: i32) -> gtk4::DrawingArea {
    let a = gtk4::DrawingArea::new();
    let height = width * 21 / 20;
    a.set_content_width(width);
    a.set_content_height(height);
    let (fg, bg) = (ui.tokens.colors.text, ui.tokens.colors.background);
    let line = f64::from(ui.tokens.border.max(1));
    a.set_draw_func(move |_, cr, w, h| {
        let (w, h) = (f64::from(w), f64::from(h));
        let grey = |cr: &gtk4::cairo::Context| {
            // Halfway between the page and the text, as the design's grey.
            let [r1, g1, b1] = fg.0;
            let [r2, g2, b2] = bg.0;
            let mid = |a: u8, b: u8| (f64::from(a) + f64::from(b)) / 2.0 / 255.0;
            cr.set_source_rgb(mid(r1, r2), mid(g1, g2), mid(b1, b2));
        };
        let solid = |cr: &gtk4::cairo::Context| {
            let [r, g, b] = fg.0;
            cr.set_source_rgb(
                f64::from(r) / 255.0,
                f64::from(g) / 255.0,
                f64::from(b) / 255.0,
            );
        };
        let gap = w * 0.03;
        // Rows of four covers from `top` to `bottom`.
        let covers = |cr: &gtk4::cairo::Context, top: f64, bottom: f64, rows: u32| {
            grey(cr);
            let cw = (w - 3.0 * gap) / 4.0;
            let ch = (bottom - top - f64::from(rows - 1) * gap) / f64::from(rows);
            for r in 0..rows {
                for c in 0..4 {
                    cr.rectangle(
                        f64::from(c) * (cw + gap),
                        top + f64::from(r) * (ch + gap),
                        cw,
                        ch,
                    );
                }
            }
            let _ = cr.fill();
        };
        match page {
            HomePage::BookList => {
                // Continue Reading, outlined, then two rows of covers.
                let row_h = h * 0.2;
                solid(cr);
                cr.set_line_width(line);
                let r = row_h * 0.2;
                let (x, y, rw, rh) = (line, line, w - 2.0 * line, row_h - line);
                cr.new_sub_path();
                cr.arc(x + rw - r, y + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
                cr.arc(x + rw - r, y + rh - r, r, 0.0, std::f64::consts::FRAC_PI_2);
                cr.arc(
                    x + r,
                    y + rh - r,
                    r,
                    std::f64::consts::FRAC_PI_2,
                    std::f64::consts::PI,
                );
                cr.arc(
                    x + r,
                    y + r,
                    r,
                    std::f64::consts::PI,
                    1.5 * std::f64::consts::PI,
                );
                cr.close_path();
                let _ = cr.stroke();
                covers(cr, row_h + gap * 2.0, h, 2);
            }
            HomePage::CurrentBook => {
                // A large cover, two lines of title, the black Continue, then four covers.
                let top_h = h * 0.5;
                grey(cr);
                cr.rectangle(0.0, 0.0, w * 0.42, top_h);
                let _ = cr.fill();
                let x = w * 0.42 + gap * 1.5;
                cr.rectangle(x, 0.0, w - x, top_h * 0.12);
                cr.rectangle(x, top_h * 0.2, (w - x) * 0.6, top_h * 0.09);
                let _ = cr.fill();
                solid(cr);
                cr.rectangle(x, top_h * 0.78, w - x, top_h * 0.22);
                let _ = cr.fill();
                covers(cr, top_h + gap * 2.0, h, 1);
            }
        }
    });
    ui.decorative(&a);
    a
}
