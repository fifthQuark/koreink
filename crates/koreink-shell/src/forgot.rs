// SPDX-License-Identifier: MIT OR Apache-2.0
//! "Forgot your password?" (`docs/23`), from the unlock page: who can set a new one, the
//! person's own recovery code, and, when nothing else helps, resetting the device without a
//! password, which erases everything, books too.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::prelude::*;
use koreink_text::{Text, tr};

use crate::recovery::{self, Outcome};
use crate::ui::Ui;
use crate::unlock::{Pad, PadPage};

/// Where the pages are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
enum Step {
    /// Not shown.
    #[default]
    Off,
    /// The three ways.
    Choose,
    /// Typing the recovery code.
    Code,
    /// Typing a new password, with the code typed.
    Password(String),
    /// What a reset without a password erases.
    Reset,
    /// Holding Reset.
    Hold,
}

/// The pages' state, kept while they are drawn again.
#[derive(Debug, Default)]
pub struct Forgot {
    step: RefCell<Step>,
    pad: Rc<Pad>,
    note: RefCell<Option<String>>,
    busy: Cell<bool>,
}

impl Forgot {
    /// New, not shown.
    pub fn new() -> Rc<Forgot> {
        Rc::new(Forgot {
            pad: Pad::new(),
            ..Forgot::default()
        })
    }

    /// True while a page of it shows.
    pub fn active(&self) -> bool {
        *self.step.borrow() != Step::Off
    }

    /// Show the first page.
    pub fn start(&self) {
        self.go(Step::Choose);
    }

    /// Leave it.
    pub fn stop(&self) {
        self.go(Step::Off);
    }

    fn go(&self, s: Step) {
        self.step.replace(s);
        self.note.replace(None);
        self.pad.clear();
    }

    /// The page for the person `user`, called `name`. `done` goes back to unlocking, with
    /// `password` true when a new password was set.
    pub fn page(
        self: &Rc<Self>,
        ui: &Ui,
        text: &Rc<Text>,
        user: &str,
        name: &str,
        redraw: Rc<dyn Fn()>,
        done: Rc<dyn Fn(bool)>,
    ) -> gtk4::Box {
        let t = text;
        let step = self.step.borrow().clone();
        if step == Step::Code {
            return self.code_page(ui, t, name, redraw);
        }
        let gap = ui.tokens.gap as i32;
        let page = gtk4::Box::new(gtk4::Orientation::Vertical, gap * 2);
        page.add_css_class("ki-page");
        page.set_valign(gtk4::Align::Start);
        page.set_vexpand(true);
        page.set_hexpand(true);
        // Wraps at the page's width, rather than asking for the width of the whole sentence.
        let para = |words: &str| {
            let l = ui.paragraph(words);
            l.set_halign(gtk4::Align::Fill);
            l.set_hexpand(true);
            l.set_max_width_chars(1);
            l.set_xalign(0.0);
            l
        };
        // The page's title, with a back arrow to `s`, as on Settings pages.
        let title_to = |title: &str, s: Step| {
            let row = ui.title_row(title);
            let Some(b) = row.first_child().and_downcast::<gtk4::Button>() else {
                return row;
            };
            let me = Rc::clone(self);
            let r = redraw.clone();
            let d = done.clone();
            b.connect_clicked(move |_| {
                if s == Step::Off {
                    me.stop();
                    d(false);
                } else {
                    me.go(s.clone());
                    r();
                }
            });
            row
        };
        match step {
            Step::Off | Step::Code => {}
            Step::Choose => {
                page.append(&title_to(&tr!(t, "shell-forgot-title"), Step::Off));
                // 1. Another administrator.
                page.append(&ui.heading(&tr!(t, "shell-forgot-ask-heading")));
                let admins: Vec<String> = crate::people::people()
                    .into_iter()
                    .filter(|p| p.admin && p.user != user)
                    .map(|p| p.name)
                    .collect();
                let words = if admins.is_empty() {
                    tr!(t, "shell-forgot-no-admin")
                } else {
                    tr!(t, "shell-forgot-ask", names = admins.join(", "))
                };
                page.append(&para(&words));
                // 2. The recovery code.
                page.append(&ui.heading(&tr!(t, "shell-code-title")));
                if recovery::has_code(user) {
                    page.append(&para(&tr!(t, "shell-forgot-code")));
                    let b = ui.button(&tr!(t, "shell-forgot-use-code"), true);
                    let me = Rc::clone(self);
                    let r = redraw.clone();
                    b.connect_clicked(move |_| {
                        me.go(Step::Code);
                        me.pad.use_pin();
                        r();
                    });
                    page.append(&b);
                } else {
                    page.append(&para(&tr!(t, "shell-forgot-no-code")));
                }
                // 3. Reset.
                page.append(&ui.heading(&tr!(t, "shell-recovery-reset")));
                page.append(&para(&tr!(t, "shell-forgot-reset")));
                let b = ui.button(&tr!(t, "shell-recovery-reset"), false);
                let me = Rc::clone(self);
                let r = redraw.clone();
                b.connect_clicked(move |_| {
                    me.go(Step::Reset);
                    r();
                });
                page.append(&b);
            }
            Step::Password(code) => {
                page.append(&title_to(
                    &tr!(t, "shell-forgot-new-password"),
                    Step::Choose,
                ));
                page.append(&para(&tr!(t, "shell-password-about")));
                let new = ui.text_field(&tr!(t, "shell-password-new"), "");
                let again = ui.text_field(&tr!(t, "shell-password-again"), "");
                let fields: Vec<gtk4::Entry> = [&new, &again]
                    .iter()
                    .filter_map(|b| b.last_child().and_downcast::<gtk4::Entry>())
                    .collect();
                for f in &fields {
                    ui.password(f);
                }
                page.append(&new);
                page.append(&again);
                let save = ui.button(&tr!(t, "shell-password-save"), true);
                save.set_sensitive(!self.busy.get());
                let me = Rc::clone(self);
                let (r, d, t2, u) = (redraw.clone(), done.clone(), t.clone(), user.to_owned());
                save.connect_clicked(move |_| {
                    let (Some(a), Some(b)) = (fields.first(), fields.get(1)) else {
                        return;
                    };
                    let (a, b) = (a.text().to_string(), b.text().to_string());
                    if a.is_empty() || a != b {
                        me.note.replace(Some(tr!(t2, "shell-password-not-same")));
                        r();
                        return;
                    }
                    me.busy.set(true);
                    r();
                    let (me2, r2, d2, t3) = (Rc::clone(&me), r.clone(), d.clone(), t2.clone());
                    recovery::use_code(&u, &code, &a, move |o| {
                        me2.busy.set(false);
                        match o {
                            Outcome::Done(_) => {
                                me2.stop();
                                d2(true);
                            }
                            other => {
                                // Back to the code, with why.
                                me2.go(Step::Code);
                                me2.pad.use_pin();
                                me2.note.replace(Some(code_words(&t3, &other)));
                                r2();
                            }
                        }
                    });
                });
                page.append(&save);
            }
            Step::Reset => {
                page.append(&title_to(&tr!(t, "shell-recovery-reset"), Step::Choose));
                page.append(&para(&tr!(t, "shell-reset-forgotten-goes")));
                page.append(&para(&tr!(t, "shell-reset-stays")));
                let b = ui.button(&tr!(t, "shell-reset-button"), false);
                let me = Rc::clone(self);
                let r = redraw.clone();
                b.connect_clicked(move |_| {
                    me.go(Step::Hold);
                    r();
                });
                page.append(&b);
            }
            Step::Hold => {
                page.append(&title_to(&tr!(t, "shell-recovery-reset"), Step::Reset));
                page.append(&para(&tr!(t, "shell-reset-hold-all")));
                let me = Rc::clone(self);
                let (r, t2) = (redraw.clone(), t.clone());
                let held: Rc<dyn Fn()> = Rc::new(move || {
                    me.note.replace(Some(tr!(t2, "shell-reset-asking")));
                    r();
                    let (me2, r2, t3) = (Rc::clone(&me), r.clone(), t2.clone());
                    recovery::reset(false, true, move |o| {
                        let words = match o {
                            Outcome::Done(_) => tr!(t3, "shell-reset-restarting"),
                            Outcome::NotAllowed => tr!(t3, "shell-update-not-allowed"),
                            _ => tr!(t3, "shell-reset-failed"),
                        };
                        me2.note.replace(Some(words));
                        r2();
                    });
                });
                page.append(&recovery::hold_button(ui, t, held));
            }
        }
        if let Some(n) = self.note.borrow().as_ref() {
            let l = para(n);
            l.set_accessible_role(gtk4::AccessibleRole::Status);
            page.append(&l);
        }
        page
    }

    /// Typing the 16 digits on the number pad.
    fn code_page(
        self: &Rc<Self>,
        ui: &Ui,
        t: &Rc<Text>,
        name: &str,
        redraw: Rc<dyn Fn()>,
    ) -> gtk4::Box {
        if let Some(n) = self.note.take() {
            self.pad.say(n);
        }
        let me = Rc::clone(self);
        let r = redraw.clone();
        let t2 = t.clone();
        let open: Rc<dyn Fn(String)> = Rc::new(move |typed| {
            let digits: String = typed.chars().filter(char::is_ascii_digit).collect();
            if digits.len() == 16 {
                me.step.replace(Step::Password(digits));
                me.note.replace(None);
            } else {
                me.pad.say(tr!(t2, "shell-forgot-code-length"));
            }
            r();
        });
        let me = Rc::clone(self);
        let r = redraw.clone();
        let back: Rc<dyn Fn()> = Rc::new(move || {
            me.go(Step::Choose);
            r();
        });
        self.pad.page(
            ui,
            PadPage {
                name: name.to_owned(),
                why: Some(tr!(t, "shell-forgot-type-code")),
                open_name: tr!(t, "shell-forgot-next"),
                open,
                back: Some(back),
                checking: self.busy.get(),
                password_too: false,
                redraw,
                forgot: None,
            },
        )
    }
}

/// Why the code did not set a password, in words.
fn code_words(t: &Text, o: &Outcome) -> String {
    match o {
        Outcome::Wrong(left) => tr!(t, "shell-forgot-code-wrong", left = *left),
        Outcome::Wait(s) => tr!(t, "shell-forgot-code-wait", seconds = *s),
        Outcome::Refused(s) => tr!(t, "shell-forgot-code-refused", minutes = s.div_ceil(60)),
        Outcome::NoCode => tr!(t, "shell-forgot-no-code"),
        Outcome::NotAllowed => tr!(t, "shell-update-not-allowed"),
        Outcome::Done(_) | Outcome::Failed => tr!(t, "shell-forgot-code-failed"),
    }
}
