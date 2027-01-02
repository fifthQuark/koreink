// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Wi-Fi (docs/10, "Home: Settings tab"; docs/20, "Buttons and connections"): Wi-Fi
//! on or off, the networks in range, joining one with its password, and forgetting a saved one.
//! NetworkManager keeps the passwords and joins saved networks by itself.

use std::rc::Rc;
use std::time::Duration;

use gtk4::glib;
use gtk4::prelude::*;
use koreink_text::tr;

use super::{Screen, SettingsTab};
use crate::ui::{Group, Ui};
use crate::wifi::{Network, Wifi};

impl SettingsTab {
    /// "Connected to Harbor Office", "On" or "Off", for the Wi-Fi row.
    pub(super) fn wifi_words(&self, w: &Wifi) -> String {
        let t = &self.text;
        if !w.enabled() {
            tr!(t, "shell-off")
        } else if let Some(n) = w.connected() {
            n
        } else {
            tr!(t, "shell-on")
        }
    }

    pub(super) fn wifi_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, height: i32) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-tile-wifi")));
        let Some(w) = self.wifi() else {
            page.append(&self.para(ui, &tr!(t, "shell-wifi-none")));
            return;
        };
        let on = w.enabled();
        let switch = ui.switch_row(&tr!(t, "shell-tile-wifi"), on);
        if let Some(sw) = switch.last_child().and_downcast::<gtk4::ToggleButton>() {
            let me = Rc::clone(self);
            let w = w.clone();
            sw.connect_toggled(move |b| {
                w.set_enabled(b.is_active());
                me.note.replace(None);
                me.redraw_soon(Duration::from_millis(600));
            });
        }
        let mut parts: Vec<gtk4::Widget> = vec![
            ui.list(vec![Group {
                heading: None,
                rows: vec![switch.upcast()],
            }])
            .upcast(),
        ];
        if on
            && w.connectivity() == crate::wifi::Connectivity::Portal
            && let Some(net) = w.connected()
        {
            // The network still wants its sign-in page, even after Not now (docs/18).
            parts.push(
                self.para(ui, &tr!(t, "shell-portal-needed", network = net.as_str()))
                    .upcast(),
            );
            let sign_in = ui.button(&tr!(t, "shell-portal-sign-in"), true);
            sign_in.connect_clicked(|_| crate::portal::ask_again());
            sign_in.set_halign(gtk4::Align::Start);
            parts.push(sign_in.upcast());
        }
        if on {
            let networks = w.networks();
            if networks.is_empty() {
                parts.push(self.para(ui, &tr!(t, "shell-wifi-looking")).upcast());
            }
            // One list, as long as the page has room for; it goes on at the top of the next.
            if !networks.is_empty() {
                let rows = networks
                    .iter()
                    .map(|n| self.network_row(ui, n).upcast())
                    .collect();
                parts.push(
                    ui.list(vec![Group {
                        heading: Some(tr!(t, "shell-wifi-networks")),
                        rows,
                    }])
                    .upcast(),
                );
            }
            let again = ui.button(&tr!(t, "shell-wifi-look-again"), false);
            let me = Rc::clone(self);
            let w2 = w.clone();
            again.connect_clicked(move |_| {
                w2.scan();
                me.redraw_soon(Duration::from_secs(3));
            });
            again.set_halign(gtk4::Align::Start);
            parts.push(again.upcast());
        }
        let me = Rc::clone(self);
        let go: Rc<dyn Fn(u32)> = Rc::new(move |n| {
            me.sub_page.set(n);
            me.redraw();
        });
        self.paged(ui, page, parts, height, &self.sub_page, go);
    }

    fn network_row(self: &Rc<Self>, ui: &Ui, n: &Network) -> gtk4::Button {
        let t = &self.text;
        let state = if n.active
            && self
                .wifi()
                .is_some_and(|w| w.connectivity() == crate::wifi::Connectivity::Portal)
        {
            tr!(t, "shell-portal-row")
        } else if n.active {
            tr!(t, "shell-wifi-connected")
        } else if n.saved.is_some() {
            tr!(t, "shell-wifi-saved")
        } else if !n.secured {
            tr!(t, "shell-wifi-open")
        } else {
            String::new()
        };
        let row = ui.row(&n.ssid, &state, !n.active);
        let me = Rc::clone(self);
        let n = n.clone();
        row.connect_clicked(move |_| {
            if n.active || n.saved.is_some() {
                // Its details, where it can be joined, changed, left or forgotten (Android's
                // saved network page).
                me.open(Screen::WifiNetwork {
                    ssid: n.ssid.clone(),
                });
            } else if !n.secured {
                me.join(&n, None);
            } else {
                me.open(Screen::WifiJoin {
                    ssid: n.ssid.clone(),
                });
            }
        });
        row
    }

    /// A saved network, or the one in use: whether the device joins it by itself, a new
    /// password, and joining, leaving or forgetting it.
    pub(super) fn wifi_network_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, ssid: &str) {
        let t = &self.text;
        page.append(&self.title_row(ui, ssid));
        let network = self
            .wifi()
            .and_then(|w| w.networks().into_iter().find(|n| n.ssid == ssid));
        let (Some(w), Some(n)) = (self.wifi(), network) else {
            // Gone out of range or forgotten meanwhile.
            page.append(&self.para(ui, &tr!(t, "shell-wifi-gone", network = ssid)));
            return;
        };
        let state = if n.active {
            tr!(t, "shell-wifi-connected")
        } else {
            tr!(t, "shell-wifi-saved")
        };
        let mut rows: Vec<gtk4::Widget> = vec![
            ui.row(&tr!(t, "shell-wifi-state"), &state, false).upcast(),
            ui.row(
                &tr!(t, "shell-wifi-signal"),
                &tr!(t, "shell-wifi-strength", percent = i64::from(n.strength)),
                false,
            )
            .upcast(),
        ];
        if n.saved.is_some() {
            let auto = ui.switch_row(&tr!(t, "shell-wifi-auto-join"), w.auto_join(&n));
            if let Some(sw) = auto.last_child().and_downcast::<gtk4::ToggleButton>() {
                let me = Rc::clone(self);
                let (w, n) = (w.clone(), n.clone());
                sw.connect_toggled(move |b| {
                    if let Err(e) = w.set_auto_join(&n, b.is_active()) {
                        me.note.replace(Some(tr!(
                            me.text,
                            "shell-wifi-change-failed",
                            network = n.ssid.as_str(),
                            reason = e
                        )));
                        me.redraw();
                    }
                });
            }
            rows.push(auto.upcast());
        }
        if n.secured {
            let pw = ui.row(&tr!(t, "shell-wifi-change-password"), "", true);
            self.opens(
                &pw,
                Screen::WifiJoin {
                    ssid: n.ssid.clone(),
                },
            );
            rows.push(pw.upcast());
        }
        page.append(&ui.list(vec![Group {
            heading: None,
            rows,
        }]));
        let buttons = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
        let forget = ui.button(&tr!(t, "shell-wifi-forget"), false);
        self.opens(
            &forget,
            Screen::WifiForget {
                ssid: n.ssid.clone(),
            },
        );
        let me = Rc::clone(self);
        if n.active {
            let leave = ui.button(&tr!(t, "shell-wifi-leave"), false);
            let (w, name) = (w.clone(), n.ssid.clone());
            leave.connect_clicked(move |_| {
                w.leave();
                me.note
                    .replace(Some(tr!(me.text, "shell-wifi-left", network = name.as_str())));
                me.to_wifi();
                me.redraw_soon(Duration::from_millis(600));
            });
            buttons.append(&leave);
        } else {
            let join = ui.button(&tr!(t, "shell-wifi-join"), true);
            let n2 = n.clone();
            join.connect_clicked(move |_| {
                me.to_wifi();
                me.join(&n2, None);
            });
            buttons.append(&join);
        }
        buttons.append(&forget);
        page.append(&buttons);
        if let Some(note) = self.note.borrow().clone() {
            page.append(&self.para(ui, &note));
        }
    }

    /// Back to the Wi-Fi page itself, from a network's details or a message over them.
    fn to_wifi(&self) {
        let mut stack = self.stack.borrow_mut();
        while stack.len() > 1 && stack.last() != Some(&Screen::Wifi) {
            stack.pop();
        }
    }

    /// The password message over the Wi-Fi page.
    pub(super) fn wifi_join_page(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        ssid: &str,
        height: i32,
    ) {
        let _ = height;
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-tile-wifi")));
        // From a saved network's details this is a new password for it.
        let saved = self
            .wifi()
            .and_then(|w| w.networks().into_iter().find(|n| n.ssid == ssid))
            .is_some_and(|n| n.saved.is_some());
        let field = ui.text_field(&tr!(t, "shell-wifi-password"), "");
        let entry = field.last_child().and_downcast::<gtk4::Entry>();
        if let Some(e) = &entry {
            ui.password(e);
        }
        let cancel = ui.button(&tr!(t, "shell-library-cancel"), false);
        let join = ui.button(&tr!(t, "shell-wifi-join"), true);
        let me = Rc::clone(self);
        cancel.connect_clicked(move |_| me.back());
        let me = Rc::clone(self);
        let name = ssid.to_owned();
        let typed = entry.clone();
        let go = Rc::new(move || {
            let pw = typed
                .as_ref()
                .map(|e| e.text().to_string())
                .unwrap_or_default();
            let network = me
                .wifi()
                .and_then(|w| w.networks().into_iter().find(|n| n.ssid == name));
            me.to_wifi();
            if let Some(n) = network {
                me.join(&n, Some(&pw));
            } else {
                me.redraw();
            }
        });
        let g = go.clone();
        join.connect_clicked(move |_| g());
        if let Some(e) = &entry {
            e.connect_activate(move |_| go());
        }
        let (title, words) = if saved {
            (
                tr!(t, "shell-wifi-password-title", network = ssid),
                tr!(t, "shell-wifi-password-words"),
            )
        } else {
            (
                tr!(t, "shell-wifi-join-title", network = ssid),
                tr!(t, "shell-wifi-join-words"),
            )
        };
        let m = ui.message(
            &title,
            &words,
            Some(&field),
            Some(&cancel),
            &join,
        );
        self.overlay(page, &m);
        if let Some(e) = entry {
            e.grab_focus();
        }
    }

    /// The question before forgetting a saved network.
    pub(super) fn wifi_forget_page(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        ssid: &str,
        height: i32,
    ) {
        let _ = height;
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-tile-wifi")));
        let cancel = ui.button(&tr!(t, "shell-library-cancel"), false);
        let forget = ui.button(&tr!(t, "shell-wifi-forget"), true);
        let me = Rc::clone(self);
        cancel.connect_clicked(move |_| me.back());
        let me = Rc::clone(self);
        let name = ssid.to_owned();
        forget.connect_clicked(move |_| {
            if let Some(w) = &me.wifi()
                && let Some(n) = w.networks().into_iter().find(|n| n.ssid == name)
            {
                w.forget(&n);
            }
            me.to_wifi();
            me.redraw_soon(Duration::from_millis(600));
        });
        let m = ui.message(
            &tr!(t, "shell-wifi-forget-title", network = ssid),
            &tr!(t, "shell-wifi-forget-words"),
            None,
            Some(&cancel),
            &forget,
        );
        self.overlay(page, &m);
    }

    /// Join `n`, then say whether it worked once NetworkManager has had a moment.
    fn join(self: &Rc<Self>, n: &Network, password: Option<&str>) {
        let Some(w) = self.wifi() else { return };
        let t = &self.text;
        let note = match w.join(n, password) {
            Ok(()) => tr!(t, "shell-wifi-joining", network = n.ssid.as_str()),
            Err(e) => tr!(
                t,
                "shell-wifi-failed",
                network = n.ssid.as_str(),
                reason = e
            ),
        };
        self.note.replace(Some(note));
        self.redraw();
        let me = Rc::clone(self);
        let name = n.ssid.clone();
        glib::timeout_add_local_once(Duration::from_secs(5), move || {
            let joined = me.wifi().as_ref().and_then(Wifi::connected);
            let t = &me.text;
            me.note
                .replace(Some(if joined.as_deref() == Some(name.as_str()) {
                    tr!(t, "shell-wifi-joined", network = name.as_str())
                } else {
                    tr!(t, "shell-wifi-not-joined", network = name.as_str())
                }));
            me.redraw();
        });
    }

    /// Redraw after NetworkManager has had `wait` to change.
    fn redraw_soon(self: &Rc<Self>, wait: Duration) {
        let me = Rc::clone(self);
        glib::timeout_add_local_once(wait, move || me.redraw());
    }

    /// A message at the bottom, over the page.
    pub(super) fn overlay(&self, page: &gtk4::Box, m: &gtk4::Box) {
        m.set_valign(gtk4::Align::End);
        m.set_vexpand(true);
        page.append(m);
    }
}
