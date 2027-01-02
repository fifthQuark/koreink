// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Screen > Screenshots (docs/25, D112): Original Colors or E-ink Look.

use std::rc::Rc;

use koreink_text::tr;

use super::SettingsTab;
use crate::ui::{Choice, Ui};

impl SettingsTab {
    /// The row's words: the choice now.
    pub(super) fn screenshot_words(&self) -> String {
        if crate::screenshot::eink() {
            tr!(&self.text, "shell-shot-eink")
        } else {
            tr!(&self.text, "shell-shot-original")
        }
    }

    pub(super) fn screenshot_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        use gtk4::prelude::*;
        let t = &self.text;
        let now = crate::screenshot::eink();
        page.append(&self.title_row(ui, &tr!(t, "shell-shot-title")));
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        let mut first: Option<gtk4::CheckButton> = None;
        for (eink, name, note) in [
            (
                false,
                tr!(t, "shell-shot-original"),
                tr!(t, "shell-shot-original-note"),
            ),
            (
                true,
                tr!(t, "shell-shot-eink"),
                tr!(t, "shell-shot-eink-note"),
            ),
        ] {
            let chosen = eink == now;
            let b = ui.choice(&Choice { name, note }, chosen, first.as_ref());
            b.add_css_class("ki-row");
            first.get_or_insert_with(|| b.clone());
            let me = Rc::clone(self);
            b.connect_toggled(move |b| {
                if b.is_active()
                    && !chosen
                    && let Some(path) = crate::settings::path()
                {
                    let _ = crate::settings::save_flag(&path, crate::screenshot::EINK_KEY, eink);
                    // The mark is drawn from the choice saved, so the page shows it again; on
                    // 2.0.2 it did not, and the tap looked like it did nothing.
                    me.redraw();
                }
            });
            panel.append(&b);
        }
        page.append(&panel);
        // Power and Page Down together, as on Android (docs/25).
        let chord = ui.switch_row(
            &tr!(t, "shell-shot-power"),
            super::buttons_page::power_screenshot(),
        );
        if let Some(sw) = chord.last_child().and_downcast::<gtk4::ToggleButton>() {
            let me = Rc::clone(self);
            sw.connect_toggled(move |s| {
                if !super::buttons_page::set_power_screenshot(s.is_active()) {
                    me.note
                        .replace(Some(tr!(me.text, "shell-buttons-not-saved")));
                    me.redraw();
                }
            });
        }
        let group = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        group.add_css_class("ki-group");
        group.append(&chord);
        page.append(&group);
        page.append(&self.para(ui, &tr!(t, "shell-shot-power-words")));
        page.append(&self.para(ui, &tr!(t, "shell-shot-where")));
        if let Some(note) = self.note.borrow().clone() {
            page.append(&self.para(ui, &note));
        }
    }
}
