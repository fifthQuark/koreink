// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > About > Recovery, the Safe Start page, going back, reset and the recovery code
//! (`docs/23`, D132). The work is done by the root helper, through `crate::recovery`.

use std::rc::Rc;

use gtk4::prelude::*;
use koreink_text::tr;

use super::{Screen, SettingsTab};
use crate::recovery::{self, Outcome, Safe};
use crate::ui::{Group, Ui};

/// Where going back stands.
#[derive(Debug, Clone, Default)]
pub(super) enum Back {
    /// Not started.
    #[default]
    Idle,
    /// The helper is installing.
    Going,
    /// This version is installed again.
    Done(String),
    /// It did not work.
    Failed(koreink_update::Problem),
}

impl SettingsTab {
    /// Open the Safe Start page, as the shell does when it starts safe.
    pub fn open_safe_start(&self) {
        self.go_home();
        self.stack.borrow_mut().push(Screen::SafeStart);
        self.redraw();
    }

    /// Open the page that says the device went back to an earlier version by itself.
    pub fn open_went_back(&self, from: String, to: String) {
        self.go_home();
        self.stack.borrow_mut().push(Screen::WentBack { from, to });
        self.redraw();
    }

    /// `f` shows Books, for Keep Using Safe Start and OK.
    pub fn on_leave(&self, f: Rc<dyn Fn()>) {
        self.leave.replace(Some(f));
    }

    fn leave_settings(&self) {
        self.go_home();
        let f = self.leave.borrow().clone();
        if let Some(f) = f {
            f();
        }
    }

    pub(super) fn recovery_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-recovery-title")));
        let mut rows: Vec<gtk4::Widget> = Vec::new();
        if recovery::safe().is_some() {
            let b = ui.row(&tr!(t, "shell-recovery-start-normally"), "", true);
            b.connect_clicked(|_| {
                let _ = recovery::start_again(false);
            });
            rows.push(b.upcast());
        } else {
            let b = ui.row(&tr!(t, "shell-recovery-start-safely"), "", true);
            b.connect_clicked(|_| {
                let _ = recovery::start_again(true);
            });
            rows.push(b.upcast());
        }
        if let Some(v) = recovery::back_to() {
            let b = ui.row(
                &tr!(
                    t,
                    "shell-recovery-go-back",
                    version = koreink_update::for_people(&v).to_owned()
                ),
                "",
                true,
            );
            self.opens(&b, Screen::GoBack);
            rows.push(b.upcast());
        }
        let b = ui.row(&tr!(t, "shell-recovery-reset"), "", true);
        self.opens(&b, Screen::Reset { step: 0 });
        rows.push(b.upcast());
        page.append(&ui.list(vec![Group {
            heading: None,
            rows,
        }]));
        let words = if recovery::safe().is_some() {
            tr!(t, "shell-recovery-safe-now")
        } else {
            tr!(t, "shell-recovery-about")
        };
        page.append(&self.para(ui, &words));
    }

    pub(super) fn safe_start_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-safe-title")));
        let why = match recovery::safe() {
            Some(Safe::Crashed) => tr!(t, "shell-safe-crashed"),
            Some(Safe::Chosen) => tr!(t, "shell-safe-chosen"),
            Some(Safe::Starts) | None => tr!(t, "shell-safe-starts"),
        };
        page.append(&self.para(ui, &why));
        page.append(&self.para(ui, &tr!(t, "shell-safe-kept")));
        let normal = ui.button(&tr!(t, "shell-recovery-start-normally"), true);
        normal.connect_clicked(|_| {
            let _ = recovery::start_again(false);
        });
        page.append(&normal);
        if let Some(v) = recovery::back_to() {
            let b = ui.button(
                &tr!(
                    t,
                    "shell-recovery-go-back",
                    version = koreink_update::for_people(&v).to_owned()
                ),
                false,
            );
            self.opens(&b, Screen::GoBack);
            page.append(&b);
        }
        let plugins = ui.button(&tr!(t, "shell-plugins-title"), false);
        self.opens(&plugins, Screen::Plugins);
        page.append(&plugins);
        let keep = ui.button(&tr!(t, "shell-safe-keep"), false);
        let me = Rc::clone(self);
        keep.connect_clicked(move |_| me.leave_settings());
        page.append(&keep);
    }

    pub(super) fn went_back_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, from: &str, to: &str) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-went-back-title")));
        page.append(&self.para(
            ui,
            &tr!(
                t,
                "shell-went-back",
                from = koreink_update::for_people(from).to_owned(),
                to = koreink_update::for_people(to).to_owned()
            ),
        ));
        let ok = ui.button(&tr!(t, "shell-recovery-ok"), true);
        let me = Rc::clone(self);
        ok.connect_clicked(move |_| me.leave_settings());
        page.append(&ok);
    }

    pub(super) fn go_back_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        let title = self.title_row(ui, &tr!(t, "shell-recovery-go-back-title"));
        let state = self.back.borrow().clone();
        if matches!(state, Back::Going)
            && let Some(back) = title.first_child()
        {
            back.set_sensitive(false);
        }
        page.append(&title);
        match state {
            Back::Idle => {
                let Some(v) = recovery::back_to() else {
                    page.append(&self.para(ui, &tr!(t, "shell-recovery-back-nothing")));
                    return;
                };
                page.append(&self.para(
                    ui,
                    &tr!(
                        t,
                        "shell-recovery-back-words",
                        version = koreink_update::for_people(&v).to_owned()
                    ),
                ));
                if let Some(now) = super::update_page::battery_short() {
                    page.append(&self.charge_words(ui, now));
                    let b = ui.button(&tr!(t, "shell-update-charge-first"), true);
                    b.set_sensitive(false);
                    page.append(&b);
                    return;
                }
                let b = ui.button(&tr!(t, "shell-recovery-go-back-button"), true);
                let me = Rc::clone(self);
                b.connect_clicked(move |_| {
                    me.back.replace(Back::Going);
                    me.tell_updating(true);
                    me.redraw();
                    let me2 = Rc::clone(&me);
                    recovery::go_back(move |r| {
                        me2.back.replace(match r {
                            Ok(v) => Back::Done(v),
                            Err(p) => Back::Failed(p),
                        });
                        me2.tell_updating(false);
                        me2.redraw();
                    });
                });
                page.append(&b);
            }
            Back::Going => {
                page.append(&self.para(ui, &tr!(t, "shell-recovery-going-back")));
            }
            Back::Done(v) => {
                page.append(&self.para(
                    ui,
                    &tr!(
                        t,
                        "shell-recovery-back-done",
                        version = koreink_update::for_people(&v).to_owned()
                    ),
                ));
                let again = ui.button(&tr!(t, "shell-update-start-again"), true);
                again.connect_clicked(|_| crate::sleep::power(crate::sleep::Power::Restart));
                page.append(&again);
            }
            Back::Failed(p) => {
                page.append(&self.para(ui, &recovery::back_problem_words(t, &p)));
                let again = ui.button(&tr!(t, "shell-update-try-again"), true);
                let me = Rc::clone(self);
                again.connect_clicked(move |_| {
                    me.back.replace(Back::Idle);
                    me.redraw();
                });
                page.append(&again);
            }
        }
    }

    pub(super) fn reset_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, step: u8) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-recovery-reset")));
        if step == 0 {
            page.append(&self.para(ui, &tr!(t, "shell-reset-goes")));
            page.append(&self.para(ui, &tr!(t, "shell-reset-stays")));
            let keep = ui.switch_row(&tr!(t, "shell-reset-keep-books"), self.keep_books.get());
            if let Some(sw) = keep.last_child().and_downcast::<gtk4::ToggleButton>() {
                let me = Rc::clone(self);
                sw.connect_toggled(move |b| me.keep_books.set(b.is_active()));
            }
            page.append(&ui.list(vec![Group {
                heading: None,
                rows: vec![keep.upcast()],
            }]));
            let next = ui.button(&tr!(t, "shell-reset-button"), false);
            let me = Rc::clone(self);
            next.connect_clicked(move |_| {
                if let Some(Screen::Reset { step }) = me.stack.borrow_mut().last_mut() {
                    *step = 1;
                }
                me.redraw();
            });
            page.append(&next);
            return;
        }
        let words = if self.keep_books.get() {
            tr!(t, "shell-reset-hold-keeping")
        } else {
            tr!(t, "shell-reset-hold-all")
        };
        page.append(&self.para(ui, &words));
        let me = Rc::clone(self);
        let done: Rc<dyn Fn()> = Rc::new(move || {
            let me2 = Rc::clone(&me);
            me.note.replace(Some(tr!(me.text, "shell-reset-asking")));
            me.redraw();
            recovery::reset(me.keep_books.get(), false, move |o| {
                let words = match o {
                    Outcome::Done(_) => tr!(me2.text, "shell-reset-restarting"),
                    Outcome::NotAllowed => tr!(me2.text, "shell-update-not-allowed"),
                    _ => tr!(me2.text, "shell-reset-failed"),
                };
                me2.note.replace(Some(words));
                me2.redraw();
            });
        });
        page.append(&recovery::hold_button(ui, t, done));
    }

    pub(super) fn recovery_code_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-code-title")));
        let made = self.made_code.borrow().clone();
        if let Some(code) = made {
            page.append(&self.para(ui, &tr!(t, "shell-code-write-down")));
            let shown = ui.heading(&koreink_recovery_shown(&code));
            shown.set_selectable(false);
            // Read digit by digit by a screen reader, not as one large number.
            shown.update_property(&[gtk4::accessible::Property::Label(&tr!(
                t,
                "shell-code-digits",
                digits = code.chars().map(String::from).collect::<Vec<_>>().join(" ")
            ))]);
            page.append(&shown);
            page.append(&self.para(ui, &tr!(t, "shell-code-once")));
            let done = ui.button(&tr!(t, "shell-code-written"), true);
            let me = Rc::clone(self);
            done.connect_clicked(move |_| {
                me.made_code.replace(None);
                me.redraw();
            });
            page.append(&done);
            return;
        }
        let has = recovery::has_code(&crate::people::me());
        page.append(&self.para(ui, &tr!(t, "shell-code-about")));
        page.append(&self.para(
            ui,
            &if has {
                tr!(t, "shell-code-have")
            } else {
                tr!(t, "shell-code-none")
            },
        ));
        let make = ui.button(
            &if has {
                tr!(t, "shell-code-make-new")
            } else {
                tr!(t, "shell-code-make")
            },
            true,
        );
        make.set_sensitive(!self.busy.get());
        let me = Rc::clone(self);
        make.connect_clicked(move |_| {
            me.busy.set(true);
            me.redraw();
            let me2 = Rc::clone(&me);
            recovery::make_code(move |o| {
                me2.busy.set(false);
                match o {
                    Outcome::Done(Some(code)) => {
                        me2.made_code.replace(Some(code));
                    }
                    Outcome::NotAllowed => {
                        me2.note
                            .replace(Some(tr!(me2.text, "shell-users-not-allowed")));
                    }
                    _ => {
                        me2.note.replace(Some(tr!(me2.text, "shell-users-failed")));
                    }
                }
                me2.redraw();
            });
        });
        page.append(&make);
        if has {
            let clear = ui.button(&tr!(t, "shell-code-remove"), false);
            clear.set_sensitive(!self.busy.get());
            let me = Rc::clone(self);
            clear.connect_clicked(move |_| {
                me.busy.set(true);
                let me2 = Rc::clone(&me);
                recovery::clear_code(move |o| {
                    me2.busy.set(false);
                    if o == Outcome::NotAllowed {
                        me2.note
                            .replace(Some(tr!(me2.text, "shell-users-not-allowed")));
                    } else if o != Outcome::Done(None) {
                        me2.note.replace(Some(tr!(me2.text, "shell-users-failed")));
                    }
                    me2.redraw();
                });
            });
            page.append(&clear);
        }
    }
}

/// A code in four groups of four, isolated so a right-to-left page keeps its order.
fn koreink_recovery_shown(code: &str) -> String {
    let digits: Vec<char> = code.chars().collect();
    let groups: Vec<String> = digits.chunks(4).map(|c| c.iter().collect()).collect();
    // LEFT-TO-RIGHT ISOLATE ... POP DIRECTIONAL ISOLATE: digits read left to right everywhere.
    format!("\u{2066}{}\u{2069}", groups.join(" "))
}
