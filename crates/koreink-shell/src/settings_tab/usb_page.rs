// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > USB (docs/25, D113): what the port does when a cable to a computer is in.

use std::rc::Rc;

use gtk4::prelude::*;
use koreink_text::tr;
use koreink_usb::Function;

use super::{Screen, SettingsTab};
use crate::ui::{Choice, Ui};

impl SettingsTab {
    /// The port changed: redraw if its page shows.
    pub fn usb_changed(&self) {
        if matches!(self.stack.borrow().last(), Some(Screen::Usb)) {
            self.redraw();
        }
    }

    pub(super) fn usb_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-usb-title")));
        page.append(&self.para(ui, &tr!(t, "shell-usb-intro")));
        let usb = crate::usb::get();
        // What the port really does now, not only what was chosen, so a choice that did not take
        // is not shown as on (Erez, 2.0.1).
        let now = crate::usb::in_effect();
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        let mut first: Option<gtk4::CheckButton> = None;
        for f in crate::usb::choices(self.pen.borrow().any()) {
            let chosen = f == now;
            let b = ui.choice(
                &Choice {
                    name: crate::usb::name(t, &f),
                    note: crate::usb::note(t, &f),
                },
                chosen,
                first.as_ref(),
            );
            b.add_css_class("ki-row");
            first.get_or_insert_with(|| b.clone());
            let usb = usb.clone();
            b.connect_toggled(move |b| {
                if b.is_active()
                    && !chosen
                    && let Some(u) = &usb
                {
                    u.choose(f.clone());
                }
            });
            panel.append(&b);
        }
        for (f, why) in crate::usb::unavailable(t) {
            let b = ui.choice(
                &Choice {
                    name: crate::usb::name(t, &f),
                    note: why,
                },
                false,
                first.as_ref(),
            );
            b.add_css_class("ki-row");
            b.set_sensitive(false);
            panel.append(&b);
        }
        page.append(&panel);
        let Some(usb) = usb else { return };
        let words = match (usb.trouble(), usb.on()) {
            (Some(trouble), _) => trouble,
            (None, Some(Function::Network)) => tr!(
                t,
                "shell-usb-network-address",
                address = koreink_usb::NETWORK_ADDRESS
            ),
            (None, Some(Function::Charge) | None) => String::new(),
            (None, Some(_)) if usb.computer() => tr!(t, "shell-usb-computer"),
            (None, Some(_)) => tr!(t, "shell-usb-no-computer"),
        };
        if !words.is_empty() {
            page.append(&self.para(ui, &words));
        }
        page.append(&self.para(ui, &tr!(t, "shell-usb-reading")));
    }
}
