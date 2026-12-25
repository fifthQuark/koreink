// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Size of everything (docs/10, "Size and labels, for everyone"; docs/design
//! SizeSettings).

use std::rc::Rc;

use gtk4::prelude::*;
use koreink_text::tr;

use super::{Screen, SettingsTab};
use crate::fonts::{Everything, TextSize};
use crate::ui::{Group, Ui};

impl SettingsTab {
    /// The saved size of everything.
    pub fn everything(&self) -> Everything {
        crate::settings::path()
            .as_deref()
            .map(Everything::load)
            .unwrap_or_default()
    }

    /// The name of `size`, as on the page.
    pub(super) fn everything_name(&self, size: Everything) -> String {
        let t = &self.text;
        match size {
            Everything::Smallest => tr!(t, "shell-size-smallest"),
            Everything::Small => tr!(t, "shell-fonts-small"),
            Everything::Normal => tr!(t, "shell-fonts-normal"),
            Everything::Large => tr!(t, "shell-fonts-large"),
            Everything::Larger => tr!(t, "shell-fonts-larger"),
            Everything::Largest => tr!(t, "shell-size-largest"),
        }
    }

    /// Save `size` and tell the compositor, which makes everything larger at once.
    fn set_everything(self: &Rc<Self>, size: Everything) {
        let saved = crate::settings::path()
            .ok_or_else(|| std::io::Error::other("HOME")) // text-check: not for people (an error kind)
            .and_then(|p| size.save(&p));
        if let Err(e) = saved {
            self.note.replace(Some(tr!(
                self.text,
                "shell-not-saved",
                reason = e.to_string()
            )));
        }
        crate::shell::send(&self.text, &size.command());
        self.redraw();
    }

    pub(super) fn size_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, height: i32) {
        let t = &self.text;
        let now = self.everything();
        page.append(&self.title_row(ui, &tr!(t, "shell-settings-everything")));
        let mut parts: Vec<gtk4::Widget> =
            vec![self.para(ui, &tr!(t, "shell-size-words")).upcast()];

        let names: Vec<String> = Everything::ALL
            .iter()
            .map(|s| self.everything_name(*s))
            .collect();
        let at = Everything::ALL.iter().position(|s| *s == now).unwrap_or(2);
        let me = Rc::clone(self);
        let choose = self.pick_one(
            ui,
            &names,
            at,
            self.width.get(),
            Rc::new(move |i| {
                if let Some(size) = Everything::ALL.get(i) {
                    me.set_everything(*size);
                }
            }),
        );
        let fits = choose.has_css_class("ki-segments");
        if fits {
            parts.push(choose);
        } else {
            // The list goes first, so the choice is on the first page.
            parts.insert(0, choose);
        }

        // How a page looks at this size: the page itself has changed already, so the sample is
        // a few familiar controls that do nothing.
        let sample = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 * 2);
        let folders = ui.row(
            &tr!(t, "shell-settings-book-folders"),
            &tr!(t, "shell-settings-folders-count", count = 1),
            true,
        );
        let dark = ui.switch_row(&tr!(t, "shell-settings-dark"), false);
        sample.append(&ui.list(vec![Group {
            heading: None,
            rows: vec![folders.upcast(), dark.upcast()],
        }]));
        let buttons = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
        buttons.set_homogeneous(true);
        for (icon, name) in [
            ("broom", tr!(t, "shell-action-clean")),
            ("device-rotate", tr!(t, "shell-action-rotate")),
        ] {
            let b = ui.action(icon, &name);
            b.set_css_classes(&["ki-button"]);
            buttons.append(&b);
        }
        sample.append(&buttons);
        // Seen, not used: it takes no taps and is hidden from screen readers.
        sample.set_can_target(false);
        sample.set_can_focus(false);
        ui.decorative(&sample);
        // When the sizes are listed one under another the page is already at a large size, and
        // shows itself.
        if fits {
            parts.push(sample.upcast());
        }
        if matches!(now, Everything::Small | Everything::Smallest) {
            parts.push(self.para(ui, &tr!(t, "shell-size-small-note")).upcast());
        }

        // Text alone, on the Fonts page.
        let text_size = self.fonts().text_size;
        let size_name = match text_size {
            TextSize::Smallest => tr!(t, "shell-size-smallest"),
            TextSize::Small => tr!(t, "shell-fonts-small"),
            TextSize::Normal => tr!(t, "shell-fonts-normal"),
            TextSize::Large => tr!(t, "shell-fonts-large"),
            TextSize::Larger => tr!(t, "shell-fonts-larger"),
        };
        let b = ui.row(&tr!(t, "shell-size-text-only"), &size_name, true);
        self.opens(&b, Screen::Fonts);
        parts.push(
            ui.list(vec![Group {
                heading: None,
                rows: vec![b.upcast()],
            }])
            .upcast(),
        );
        let note = self.para(ui, &tr!(t, "shell-size-books-note"));
        note.add_css_class("ki-note");
        parts.push(note.upcast());
        let me = Rc::clone(self);
        let go: Rc<dyn Fn(u32)> = Rc::new(move |n| {
            me.sub_page.set(n);
            me.redraw();
        });
        self.paged(ui, page, parts, height, &self.sub_page, go);
    }
}
