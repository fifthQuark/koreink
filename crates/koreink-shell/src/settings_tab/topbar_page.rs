// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Screen > Top Bar (docs/10 "Top bar settings", `TopBar.png`, D134): a preview of
//! the bar, then the clock, Wi-Fi, the front light and the battery, each with its choices. Rows
//! for hardware the device does not have are left out. The choices are in [`crate::topbar`].

use std::rc::Rc;

use gtk4::prelude::*;
use koreink_text::tr;

use super::SettingsTab;
use crate::topbar::{Battery, Choices, Part, Show};
use crate::ui::Ui;

impl SettingsTab {
    fn show_name(&self, s: Show) -> String {
        match s {
            Show::Always => tr!(self.text, "shell-topbar-always"),
            Show::WhenOn => tr!(self.text, "shell-topbar-when-on"),
            Show::Hidden => tr!(self.text, "shell-topbar-hidden"),
        }
    }

    fn battery_name(&self, b: Battery) -> String {
        match b {
            Battery::Percent => tr!(self.text, "shell-topbar-percent"),
            Battery::Icon => tr!(self.text, "shell-topbar-icon"),
            Battery::IconPercent => tr!(self.text, "shell-topbar-icon-percent"),
            Battery::Hidden => tr!(self.text, "shell-topbar-hidden"),
        }
    }

    /// Save one part, draw the bar again, and show the page with the new choice.
    fn save_bar(self: &Rc<Self>, part: Part) {
        let Some(path) = crate::settings::path() else {
            return;
        };
        if let Err(e) = Choices::save(&path, part) {
            self.note.replace(Some(tr!(
                self.text,
                "shell-not-saved",
                reason = e.to_string()
            )));
        }
        let f = self.bar_changed.borrow().clone();
        if let Some(f) = f {
            f();
        }
        self.redraw();
    }

    /// One row: an icon, the name, and its choices side by side.
    fn bar_row(
        self: &Rc<Self>,
        ui: &Ui,
        icon: &str,
        name: &str,
        choices: &[String],
        selected: usize,
        chosen: Rc<dyn Fn(usize)>,
    ) -> gtk4::Box {
        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
        row.add_css_class("ki-row");
        let pic = ui.icon(icon, 5.0);
        ui.decorative(&pic);
        row.append(&pic);
        let n = ui.text_label(name);
        n.set_hexpand(true);
        n.set_xalign(0.0);
        row.append(&n);
        let seg = ui.segments(choices, selected);
        seg.set_valign(gtk4::Align::Center);
        let mut child = seg.first_child();
        let mut i = 0;
        while let Some(w) = child {
            if let Ok(b) = w.clone().downcast::<gtk4::Button>() {
                // Each choice says which part it is for, for screen readers.
                let choice = choices.get(i).cloned().unwrap_or_default();
                ui.named(
                    &b,
                    &tr!(
                        self.text,
                        "shell-topbar-choice",
                        part = name,
                        choice = choice
                    ),
                );
                let f = Rc::clone(&chosen);
                let at = i;
                b.connect_clicked(move |_| f(at));
            }
            i += 1;
            child = w.next_sibling();
        }
        row.append(&seg);
        row
    }

    /// Top Bar (`TopBar.png`).
    pub(super) fn top_bar_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-topbar-title")));
        let c = crate::settings::path()
            .map(|p| Choices::load(&p))
            .unwrap_or_default();
        let has_wifi = crate::wifi::Wifi::find().is_some();
        let has_light = crate::light::lights(&crate::light::backlight_dir(), None).is_some();
        let has_battery = crate::power::battery(&crate::power::supply_dir()).is_some();

        // The preview shows Wi-Fi and the front light on, at 78%, as the note says.
        let h = ui.heading(&tr!(t, "shell-topbar-preview"));
        h.set_xalign(0.0);
        page.append(&h);
        let time = crate::topbar::clock_text(t, 22, 42, c.clock_24);
        let icons = c.icons(
            has_wifi.then_some(true),
            has_light.then_some(true),
            has_battery.then_some(78),
        );
        let bar = ui.bar_with(
            c.clock.then_some(time.as_str()),
            &icons,
            c.percent(has_battery.then_some(78)),
            c.badge(has_battery.then_some(78)),
            false,
        );
        bar.set_can_target(false);
        bar.set_focusable(false);
        let frame = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        frame.add_css_class("ki-group");
        frame.set_overflow(gtk4::Overflow::Hidden);
        frame.append(&bar);
        page.append(&frame);

        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        let me = Rc::clone(self);
        panel.append(&self.bar_row(
            ui,
            "clock",
            &tr!(t, "shell-topbar-clock"),
            &[self.show_name(Show::Always), self.show_name(Show::Hidden)],
            usize::from(!c.clock),
            Rc::new(move |i| me.save_bar(Part::Clock(i == 0))),
        ));
        // 24 hours, or 12 with AM and PM (the owner).
        let me = Rc::clone(self);
        panel.append(&self.bar_row(
            ui,
            "clock",
            &tr!(t, "shell-topbar-hours"),
            &[tr!(t, "shell-topbar-24"), tr!(t, "shell-topbar-12")],
            usize::from(!c.clock_24),
            Rc::new(move |i| me.save_bar(Part::Clock24(i == 0))),
        ));
        let shows: Vec<String> = Show::ALL.iter().map(|s| self.show_name(*s)).collect();
        let at = |s: Show| Show::ALL.iter().position(|x| *x == s).unwrap_or(1);
        if has_wifi {
            let me = Rc::clone(self);
            panel.append(&self.bar_row(
                ui,
                "wifi-high",
                &tr!(t, "shell-topbar-wifi"),
                &shows,
                at(c.wifi),
                Rc::new(move |i| me.save_bar(Part::Wifi(Show::ALL[i.min(2)]))),
            ));
        }
        if has_light {
            let me = Rc::clone(self);
            panel.append(&self.bar_row(
                ui,
                "sun",
                &tr!(t, "shell-topbar-light"),
                &shows,
                at(c.light),
                Rc::new(move |i| me.save_bar(Part::Light(Show::ALL[i.min(2)]))),
            ));
        }
        if has_battery {
            let names: Vec<String> = Battery::ALL.iter().map(|b| self.battery_name(*b)).collect();
            let me = Rc::clone(self);
            panel.append(
                &self.bar_row(
                    ui,
                    "battery-high",
                    &tr!(t, "shell-topbar-battery"),
                    &names,
                    Battery::ALL
                        .iter()
                        .position(|b| *b == c.battery)
                        .unwrap_or(0),
                    Rc::new(move |i| me.save_bar(Part::Battery(Battery::ALL[i.min(3)]))),
                ),
            );
        }
        page.append(&panel);
        page.append(&ui.paragraph(&tr!(t, "shell-topbar-note")));
        if let Some(n) = self.note.borrow().clone() {
            page.append(&ui.paragraph(&n));
        }
    }
}
