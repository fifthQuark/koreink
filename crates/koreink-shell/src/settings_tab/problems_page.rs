// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > About > Problem Reports (D146): the reports the crash catcher kept, newest first,
//! each opening to its text, with Delete and Delete All.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk4::prelude::*;
use koreink_text::problems;
use koreink_text::tr;

use super::{Screen, SettingsTab, split_pages};
use crate::problems::{program_name, when};
use crate::ui::{Footer, Group, Ui};

impl SettingsTab {
    /// The About row's words: how many reports there are.
    pub(super) fn problems_words(&self) -> String {
        let n = problems::list().len();
        if n == 0 {
            String::new()
        } else {
            tr!(
                self.text,
                "shell-problems-count",
                count = i64::try_from(n).unwrap_or(i64::MAX)
            )
        }
    }

    /// Open Problem Reports over the list, as the notification's button does.
    pub fn open_problems(&self) {
        self.go_home();
        self.stack.borrow_mut().push(Screen::About);
        self.stack.borrow_mut().push(Screen::Problems);
        self.redraw();
    }

    pub(super) fn problems_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, height: i32) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-problems-title")));
        let all = problems::list();
        if all.is_empty() {
            page.append(&self.para(ui, &tr!(t, "shell-problems-none")));
            return;
        }
        let rows: Vec<gtk4::Widget> = all
            .iter()
            .map(|r| {
                let row = ui.row(&program_name(t, &r.program), &when(r.at), true);
                self.opens(
                    &row,
                    Screen::Problem {
                        path: r.path.clone(),
                        page: 1,
                    },
                );
                row.upcast()
            })
            .collect();
        let mut parts: Vec<gtk4::Widget> = vec![
            ui.list(vec![Group {
                heading: None,
                rows,
            }])
            .upcast(),
        ];
        let folder = problems::dir()
            .map(|d| d.display().to_string())
            .unwrap_or_default();
        parts.push(
            self.para(ui, &tr!(t, "shell-problems-where", folder = folder))
                .upcast(),
        );
        let delete_all = ui.button(&tr!(t, "shell-problems-delete-all"), false);
        delete_all.set_halign(gtk4::Align::Start);
        let me = Rc::clone(self);
        delete_all.connect_clicked(move |_| {
            for r in problems::list() {
                let _ = std::fs::remove_file(&r.path);
            }
            me.redraw();
        });
        parts.push(delete_all.upcast());
        let me = Rc::clone(self);
        let go: Rc<dyn Fn(u32)> = Rc::new(move |n| {
            me.sub_page.set(n);
            me.redraw();
        });
        self.paged(ui, page, parts, height, &self.sub_page, go);
    }

    pub(super) fn problem_page(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        path: &Path,
        n: u32,
        width: i32,
        height: i32,
    ) {
        let t = &self.text;
        let Some(r) = problems::read(path) else {
            self.back();
            return;
        };
        page.append(&self.title_row(ui, &program_name(t, &r.program)));
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let delete = ui.button(&tr!(t, "shell-problems-delete"), false);
        delete.set_halign(gtk4::Align::Start);
        let me = Rc::clone(self);
        let file: PathBuf = path.to_owned();
        delete.connect_clicked(move |_| {
            let _ = std::fs::remove_file(&file);
            me.back();
        });
        // The text in pages that fit, as a license's is shown.
        let probe = ui.text_label("M");
        let line_h = probe.measure(gtk4::Orientation::Vertical, -1).1.max(1);
        let char_w = probe.measure(gtk4::Orientation::Horizontal, -1).1.max(1);
        let inner_w = width - ui.tokens.row_padding as i32 * 2 - ui.tokens.border as i32 * 2;
        let per_line = usize::try_from(inner_w * 3 / (char_w * 2))
            .unwrap_or(40)
            .max(10);
        let footer_h = ui
            .footer(Footer { page: 1, pages: 2 })
            .measure(gtk4::Orientation::Vertical, width)
            .1;
        let delete_h = delete.measure(gtk4::Orientation::Vertical, width).1;
        let used = page.measure(gtk4::Orientation::Vertical, width).1 + footer_h + delete_h;
        let room = height - used - ui.tokens.gap as i32 * 10 - ui.tokens.row_padding as i32 * 2;
        let lines = usize::try_from(room / line_h).unwrap_or(10).max(4);
        // Line by line, as written: a report's lines are not a paragraph.
        let parts = split_pages(&text, per_line, lines, lines);
        let pages = u32::try_from(parts.len().max(1)).unwrap_or(1);
        let n = n.clamp(1, pages);
        let body = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        body.add_css_class("ki-group");
        let words = ui.text_label(
            parts
                .get(usize::try_from(n - 1).unwrap_or(0))
                .map_or("", String::as_str),
        );
        words.set_wrap(true);
        words.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        words.set_size_request(inner_w.max(1), -1);
        words.set_ellipsize(gtk4::pango::EllipsizeMode::None);
        let pad = ui.tokens.row_padding as i32;
        words.set_margin_start(pad);
        words.set_margin_end(pad);
        words.set_margin_top(pad);
        words.set_margin_bottom(pad);
        words.set_valign(gtk4::Align::Start);
        body.append(&words);
        body.set_vexpand(true);
        body.set_valign(gtk4::Align::Start);
        page.append(&body);
        page.append(&delete);
        if pages > 1 {
            page.append(&self.pager(ui, n, pages));
        }
    }
}
