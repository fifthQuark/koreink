// SPDX-License-Identifier: MIT OR Apache-2.0
//! Typing a PIN or password on the device's own screen (docs/18; docs/design `Pin`): the PIN
//! pad for leaving Reading mode, and the same pad for anything else that asks for a PIN, such
//! as the permission dialog and, later, pairing a phone (`docs/22`).
//!
//! The shell only collects what is typed. Whether it is right is decided elsewhere: leaving
//! Reading mode is checked by the compositor, through `koreink-auth` and PAM.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::prelude::*;
use koreink_text::{Text, tr};

use crate::ui::Ui;

/// The longest PIN or password kept while typing.
const MAX_TYPED: usize = 256;

/// What is typed on a PIN pad, kept while the page is drawn again.
#[derive(Debug, Default)]
pub struct Pad {
    typed: RefCell<String>,
    /// Typing the password with the keyboard instead of the PIN with the pad.
    password: Cell<bool>,
    /// A line under the name: what went wrong, or what to do.
    message: RefCell<Option<String>>,
}

/// What a pad page needs to be drawn.
pub struct PadPage {
    /// Whose PIN: the person's name.
    pub name: String,
    /// Says why it is asked, under the name, when it is not the usual "Press Open when done".
    pub why: Option<String>,
    /// The name of the button that sends it: Open, Allow, Unlock.
    pub open_name: String,
    /// What was typed, when Open is pressed.
    pub open: Rc<dyn Fn(String)>,
    /// Leave without typing. None where there is nothing to go back to: a lock that asks for
    /// the PIN alone (D145).
    pub back: Option<Rc<dyn Fn()>>,
    /// A check is under way: Open waits.
    pub checking: bool,
    /// The password can be typed instead.
    pub password_too: bool,
    /// Draw the page again.
    pub redraw: Rc<dyn Fn()>,
    /// Opens "Forgot your password?" (docs/23), where it is offered.
    pub forgot: Option<Rc<dyn Fn()>>,
}

impl std::fmt::Debug for PadPage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PadPage") // text-check: not for people (debug output)
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl Pad {
    /// A new, empty pad.
    pub fn new() -> Rc<Pad> {
        Rc::new(Pad::default())
    }

    /// Forget what was typed, and any message.
    pub fn clear(&self) {
        let mut t = self.typed.borrow_mut();
        // Overwrite before letting it go.
        let n = t.len();
        t.replace_range(.., &"0".repeat(n));
        t.clear();
        self.message.replace(None);
        self.password.set(false);
    }

    /// Show `message` under the name, and forget what was typed.
    pub fn say(&self, message: String) {
        let pw = self.password.get();
        self.clear();
        self.password.set(pw);
        self.message.replace(Some(message));
    }

    /// The password field is shown instead of the pad.
    pub fn password_shown(&self) -> bool {
        self.password.get()
    }

    /// Show the number pad, as for a recovery code (docs/23).
    pub fn use_pin(&self) {
        self.password.set(false);
    }

    /// Show the password field: the person has no PIN, or it no longer works.
    pub fn use_password(&self) {
        self.password.set(true);
    }

    fn type_digit(&self, d: char) {
        let mut t = self.typed.borrow_mut();
        if t.len() < MAX_TYPED {
            t.push(d);
        }
    }

    /// The page: the person, a line, the dots, the keys, then Back and Use Password.
    pub fn page(self: &Rc<Self>, ui: &Ui, p: PadPage) -> gtk4::Box {
        let t = &ui.text;
        let gap = ui.tokens.gap as i32;
        let page = gtk4::Box::new(gtk4::Orientation::Vertical, gap * 2);
        page.set_halign(gtk4::Align::Center);
        page.set_valign(gtk4::Align::Center);
        page.set_vexpand(true);
        let person = ui.icon("user", 10.0);
        ui.decorative(&person);
        page.append(&person);
        let name = ui.heading(&p.name);
        name.set_halign(gtk4::Align::Center);
        page.append(&name);
        let line = self
            .message
            .borrow()
            .clone()
            .or_else(|| p.why.clone())
            .unwrap_or_else(|| {
                if self.password.get() {
                    tr!(t, "shell-pin-password-line", button = p.open_name.as_str())
                } else {
                    tr!(t, "shell-pin-line", button = p.open_name.as_str())
                }
            });
        let words = ui.paragraph(&line);
        words.set_justify(gtk4::Justification::Center);
        words.set_halign(gtk4::Align::Center);
        // Read out when it changes, such as after a wrong PIN.
        words.set_accessible_role(gtk4::AccessibleRole::Status);
        page.append(&words);

        let open = ui.button(&p.open_name, true);
        open.set_sensitive(!p.checking);
        {
            let me = Rc::clone(self);
            let send = p.open.clone();
            open.connect_clicked(move |_| {
                let typed = std::mem::take(&mut *me.typed.borrow_mut());
                if !typed.is_empty() {
                    me.message.replace(None);
                    send(typed);
                }
            });
        }

        if self.password.get() {
            let field = ui.field();
            ui.password(&field);
            ui.named(&field, &tr!(t, "shell-pin-password-field"));
            field.set_text(&self.typed.borrow());
            let me = Rc::clone(self);
            field.connect_changed(move |e| {
                let s: String = e.text().chars().take(MAX_TYPED).collect();
                me.typed.replace(s);
            });
            let o = open.clone();
            field.connect_activate(move |_| o.emit_clicked());
            page.append(&field);
            page.append(&open);
            field.grab_focus();
        } else {
            let dots = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 2);
            dots.set_halign(gtk4::Align::Center);
            let typed = self.typed.borrow().chars().count();
            for i in 0..typed.clamp(4, 16) {
                let d = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
                d.add_css_class("ki-pin-dot");
                if i < typed {
                    d.add_css_class("filled");
                }
                dots.append(&d);
            }
            ui.decorative(&dots);
            // The count is read out, never the digits.
            dots.set_accessible_role(gtk4::AccessibleRole::Status);
            dots.update_property(&[gtk4::accessible::Property::Label(&tr!(
                t,
                "shell-pin-typed",
                count = typed
            ))]);
            page.append(&dots);
            let keys = gtk4::Grid::new();
            keys.set_row_spacing(u32::try_from(gap * 2).unwrap_or(8));
            keys.set_column_spacing(u32::try_from(gap * 2).unwrap_or(8));
            keys.set_column_homogeneous(true);
            keys.set_row_homogeneous(true);
            // Keys keep their places in right-to-left languages, as on a phone.
            keys.set_direction(gtk4::TextDirection::Ltr);
            let key_size = ui.tokens.touch as i32 * 3 / 2;
            for (i, d) in ['1', '2', '3', '4', '5', '6', '7', '8', '9']
                .iter()
                .enumerate()
            {
                let b = self.digit_key(ui, *d, key_size, &p.redraw);
                let i = i32::try_from(i).unwrap_or(0);
                keys.attach(&b, i % 3, i / 3, 1, 1);
            }
            let erase = ui.icon_button("backspace", &tr!(t, "shell-pin-erase"));
            erase.set_css_classes(&["ki-button"]);
            erase.set_size_request(key_size, key_size);
            let me = Rc::clone(self);
            let redraw = p.redraw.clone();
            erase.connect_clicked(move |_| {
                me.typed.borrow_mut().pop();
                redraw();
            });
            keys.attach(&erase, 0, 3, 1, 1);
            keys.attach(&self.digit_key(ui, '0', key_size, &p.redraw), 1, 3, 1, 1);
            open.set_size_request(key_size, key_size);
            keys.attach(&open, 2, 3, 1, 1);
            keys.set_halign(gtk4::Align::Center);
            page.append(&keys);
        }

        let below = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 2);
        below.set_homogeneous(true);
        if let Some(go_back) = p.back.clone() {
            let back = ui.button(&tr!(t, "shell-back"), false);
            let me = Rc::clone(self);
            back.connect_clicked(move |_| {
                me.clear();
                go_back();
            });
            below.append(&back);
        }
        if p.password_too {
            let other = if self.password.get() {
                tr!(t, "shell-pin-use-pin")
            } else {
                tr!(t, "shell-pin-use-password")
            };
            let b = ui.button(&other, false);
            let me = Rc::clone(self);
            let redraw = p.redraw.clone();
            b.connect_clicked(move |_| {
                let pw = !me.password.get();
                me.clear();
                me.password.set(pw);
                redraw();
            });
            below.append(&b);
        }
        page.append(&below);
        if let Some(forgot) = p.forgot.clone() {
            let b = ui.button(&tr!(t, "shell-forgot-button"), false);
            let me = Rc::clone(self);
            b.connect_clicked(move |_| {
                me.clear();
                forgot();
            });
            page.append(&b);
        }
        page
    }

    fn digit_key(
        self: &Rc<Self>,
        ui: &Ui,
        d: char,
        size: i32,
        redraw: &Rc<dyn Fn()>,
    ) -> gtk4::Button {
        let n = d.to_digit(10).unwrap_or(0);
        let shown = tr!(ui.text, "shell-pin-digit", digit = n);
        let b = ui.button(&shown, false);
        b.set_size_request(size, size);
        let me = Rc::clone(self);
        let redraw = redraw.clone();
        b.connect_clicked(move |_| {
            me.type_digit(d);
            redraw();
        });
        b
    }
}

/// The line after a wrong try: how many tries are left, or that only the password works now.
pub fn wrong_words(t: &Text, status: Option<crate::people::PinStatus>) -> String {
    match status {
        Some(s) if s.has_pin && s.left == 0 => tr!(t, "shell-pin-password-only"),
        Some(s) if s.has_pin && s.wait > 0 => {
            tr!(t, "shell-pin-wait", seconds = s.wait, left = s.left)
        }
        Some(s) if s.has_pin => tr!(t, "shell-pin-wrong", left = s.left),
        _ => tr!(t, "shell-pin-wrong-password"),
    }
}

/// Why a new PIN was not set.
pub fn refused_words(t: &Text, r: crate::people::PinRefused) -> String {
    match r {
        crate::people::PinRefused::Length => tr!(t, "shell-pin-rules"),
        crate::people::PinRefused::Simple => tr!(t, "shell-pin-too-simple"),
        crate::people::PinRefused::NotAllowed => tr!(t, "shell-users-not-allowed"),
        crate::people::PinRefused::Failed => tr!(t, "shell-users-failed"),
    }
}
