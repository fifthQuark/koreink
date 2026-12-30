// SPDX-License-Identifier: MIT OR Apache-2.0
//! "Who is reading?" (docs/18, "Starting and signing in"; docs/design `Login`): the greeter that
//! greetd shows after the device starts and after signing out. It lists everyone. A person who
//! turned on Reading mode (a member of `koreink-nopass`) opens it with one tap; anyone else types
//! a PIN or the password on the same pad as everywhere else. Language, Sleep and Turn Off are at
//! the bottom.
//!
//! The greeter decides nothing: greetd asks PAM (`koreink-greeter`), and the session script starts
//! a one-tap session locked.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gio, glib};
use koreink_text::{Direction, Text, tr};

use crate::greetd::Outcome;
use crate::people::{self, Person};
use crate::theme::Tokens;
use crate::ui::{Group, Ui};
use crate::unlock::{Pad, PadPage};

/// Which page shows.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Page {
    /// Who is reading?
    People,
    /// The PIN pad for one person: user name and name.
    Pad(String, String),
    /// The languages the greeter can show.
    Languages,
}

/// The greeter's one window.
pub struct Greeter {
    app: gtk4::Application,
    window: gtk4::ApplicationWindow,
    holder: gtk4::Box,
    text: RefCell<Rc<Text>>,
    ui: RefCell<Ui>,
    tokens: Rc<Tokens>,
    px_per_mm: f64,
    /// greetd's socket; none when shown for pictures or tests.
    sock: Option<PathBuf>,
    page: RefCell<Page>,
    pad: Rc<Pad>,
    /// "Forgot your password?" over the pad (docs/23).
    forgot: Rc<crate::forgot::Forgot>,
    /// greetd is checking: taps wait.
    busy: Cell<bool>,
    /// A line on the people page, such as why signing in did not work.
    note: RefCell<Option<String>>,
    clock: RefCell<Option<gtk4::Label>>,
}

impl std::fmt::Debug for Greeter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Greeter") // text-check: not for people (debug output)
            .field("page", &self.page)
            .finish_non_exhaustive()
    }
}

/// True when the shell should be the greeter: `--greeter`, or started by greetd.
pub fn wanted(asked: bool) -> bool {
    asked || crate::greetd::socket().is_some()
}

impl Greeter {
    /// Show the greeter.
    pub fn run(
        app: &gtk4::Application,
        text: Rc<Text>,
        tokens: Rc<Tokens>,
        px_per_mm: f64,
    ) -> Rc<Greeter> {
        let ui = Ui::new(text.clone(), tokens.clone(), px_per_mm);
        let window = gtk4::ApplicationWindow::builder()
            .application(app)
            .title(tr!(text, "shell-greeter-window"))
            .decorated(false)
            .build();
        window.add_css_class("koreink");
        let holder = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        holder.set_vexpand(true);
        window.set_child(Some(&holder));
        let g = Rc::new(Greeter {
            app: app.clone(),
            window,
            holder,
            text: RefCell::new(text),
            ui: RefCell::new(ui),
            tokens,
            px_per_mm,
            sock: crate::greetd::socket(),
            page: RefCell::new(Page::People),
            pad: Pad::new(),
            forgot: crate::forgot::Forgot::new(),
            busy: Cell::new(false),
            note: RefCell::new(None),
            clock: RefCell::new(None),
        });
        g.draw();
        g.window.present();
        Greeter::tick(&g);
        g
    }

    /// The controls, for `--press` and the label check.
    pub fn ui(&self) -> Ui {
        self.ui.borrow().clone()
    }

    /// The clock moves on the minute; only its words change, not the page.
    fn tick(g: &Rc<Greeter>) {
        let now = glib::DateTime::now_local().ok();
        let wait = now.map_or(60, |n| 60 - n.second().clamp(0, 59));
        let weak = Rc::downgrade(g);
        glib::timeout_add_seconds_local_once(u32::try_from(wait).unwrap_or(60), move || {
            if let Some(g) = weak.upgrade() {
                if let Some(l) = g.clock.borrow().as_ref() {
                    l.set_text(&g.time());
                }
                Greeter::tick(&g);
            }
        });
    }

    fn time(&self) -> String {
        let t = self.text.borrow();
        glib::DateTime::now_local()
            .ok()
            .map_or_else(String::new, |n| {
                tr!(
                    t,
                    "shell-clock",
                    hours = format!("{:02}", n.hour()),
                    minutes = format!("{:02}", n.minute())
                )
            })
    }

    fn draw(self: &Rc<Self>) {
        while let Some(c) = self.holder.first_child() {
            self.holder.remove(&c);
        }
        let ui = self.ui.borrow().clone();
        self.holder.append(&self.top(&ui));
        let page = self.page.borrow().clone();
        let body = match page {
            Page::People => self.people_page(&ui).upcast(),
            Page::Pad(user, name) => self.pad_page(&ui, user, name),
            Page::Languages => self.languages_page(&ui),
        };
        self.holder.append(&body);
    }

    fn redraw_fn(self: &Rc<Self>) -> Rc<dyn Fn()> {
        let weak = Rc::downgrade(self);
        Rc::new(move || {
            if let Some(g) = weak.upgrade() {
                g.draw();
            }
        })
    }

    /// The time at the start, the battery at the end.
    fn top(&self, ui: &Ui) -> gtk4::CenterBox {
        let row = gtk4::CenterBox::new();
        row.add_css_class("ki-page");
        let clock = ui.text_label(&self.time());
        row.set_start_widget(Some(&clock));
        self.clock.replace(Some(clock));
        if let Some(b) = crate::power::battery(&crate::power::supply_dir()) {
            let t = self.text.borrow();
            row.set_end_widget(Some(&ui.text_label(&tr!(
                t,
                "shell-percent",
                value = b.percent
            ))));
        }
        row
    }

    fn people_page(self: &Rc<Self>, ui: &Ui) -> gtk4::Box {
        let t = self.text.borrow().clone();
        let gap = ui.tokens.gap as i32;
        let page = gtk4::Box::new(gtk4::Orientation::Vertical, gap * 3);
        page.add_css_class("ki-page");
        page.set_vexpand(true);
        let middle = gtk4::Box::new(gtk4::Orientation::Vertical, gap * 3);
        middle.set_vexpand(true);
        middle.set_valign(gtk4::Align::Center);
        let title = ui.text_label(&tr!(t, "shell-greeter-title"));
        title.add_css_class("ki-big-title");
        title.set_accessible_role(gtk4::AccessibleRole::Heading);
        title.set_halign(gtk4::Align::Center);
        middle.append(&title);

        let everyone = people::people();
        let has_pins = std::path::Path::new(people::PIN_HELPER).exists();
        if everyone.is_empty() {
            let none = ui.paragraph(&tr!(t, "shell-greeter-nobody"));
            none.set_justify(gtk4::Justification::Center);
            middle.append(&none);
        } else {
            let rows: Vec<gtk4::Widget> = everyone
                .iter()
                .map(|p| {
                    self.person_row(ui, &t, p, people::opens_without_secret(&p.user), has_pins)
                })
                .collect();
            middle.append(&ui.list(vec![Group {
                heading: None,
                rows,
            }]));
        }
        if let Some(note) = self.note.borrow().as_ref() {
            let n = ui.paragraph(note);
            n.set_accessible_role(gtk4::AccessibleRole::Status);
            n.set_justify(gtk4::Justification::Center);
            middle.append(&n);
        }
        page.append(&middle);

        let bottom = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 2);
        bottom.set_homogeneous(true);
        let language = icon_word_button(ui, "globe", &tr!(t, "shell-settings-language"));
        {
            let weak = Rc::downgrade(self);
            language.connect_clicked(move |_| {
                if let Some(g) = weak.upgrade() {
                    g.go(Page::Languages);
                }
            });
        }
        if crate::settings_tab::offered_languages(&koreink_text::locale_dirs()).len() > 1 {
            bottom.append(&language);
        }
        let sleep = icon_word_button(ui, "moon", &tr!(t, "shell-greeter-sleep"));
        sleep.connect_clicked(|_| crate::sleep::power(crate::sleep::Power::Sleep));
        bottom.append(&sleep);
        let off = icon_word_button(ui, "power", &tr!(t, "shell-power-off"));
        off.connect_clicked(|_| crate::sleep::power(crate::sleep::Power::Off));
        bottom.append(&off);
        page.append(&bottom);
        page
    }

    fn person_row(
        self: &Rc<Self>,
        ui: &Ui,
        t: &Text,
        p: &Person,
        one_tap: bool,
        has_pins: bool,
    ) -> gtk4::Widget {
        let icon = ui.icon("user", 7.0);
        ui.decorative(&icon);
        let line = if one_tap {
            tr!(t, "shell-greeter-reading")
        } else if has_pins {
            tr!(t, "shell-greeter-pin")
        } else {
            tr!(t, "shell-greeter-password")
        };
        let b = ui.group_row(None, icon.upcast_ref(), &p.name, &line, "");
        let weak = Rc::downgrade(self);
        let user = p.user.clone();
        let name = p.name.clone();
        b.connect_clicked(move |_| {
            if let Some(g) = weak.upgrade() {
                g.pick(user.clone(), name.clone());
            }
        });
        b.upcast()
    }

    fn go(self: &Rc<Self>, page: Page) {
        self.forgot.stop();
        self.page.replace(page);
        self.draw();
    }

    /// Try to open `user` with one tap; ask for a PIN when that is needed.
    fn pick(self: &Rc<Self>, user: String, name: String) {
        if self.busy.get() {
            return;
        }
        self.note.replace(None);
        self.pad.clear();
        let Some(sock) = self.sock.clone() else {
            // Not started by greetd, as for pictures: show the pad.
            self.go(Page::Pad(user, name));
            return;
        };
        self.busy.set(true);
        let weak = Rc::downgrade(self);
        let asked = user.clone();
        glib::spawn_future_local(async move {
            let outcome = gio::spawn_blocking(move || crate::greetd::sign_in(&sock, &asked, None))
                .await
                .unwrap_or_else(|_| Outcome::Failed(String::new()));
            if let Some(g) = weak.upgrade() {
                g.busy.set(false);
                match outcome {
                    Outcome::NeedsSecret | Outcome::Wrong => g.go(Page::Pad(user, name)),
                    other => g.after(other),
                }
            }
        });
    }

    /// Send what was typed on the pad.
    fn try_secret(self: &Rc<Self>, user: String, mut secret: String) {
        let Some(sock) = self.sock.clone() else {
            let t = self.text.borrow().clone();
            self.pad.say(tr!(t, "shell-greeter-no-service"));
            self.draw();
            return;
        };
        self.busy.set(true);
        self.draw();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let outcome = gio::spawn_blocking(move || {
                let o = crate::greetd::sign_in(&sock, &user, Some(&secret));
                // Overwrite it before letting it go.
                let n = secret.len();
                secret.replace_range(.., &"0".repeat(n));
                o
            })
            .await
            .unwrap_or_else(|_| Outcome::Failed(String::new()));
            if let Some(g) = weak.upgrade() {
                g.busy.set(false);
                g.after(outcome);
            }
        });
    }

    /// What follows greetd's answer.
    fn after(self: &Rc<Self>, outcome: Outcome) {
        let t = self.text.borrow().clone();
        match outcome {
            // greetd starts the session once the greeter has quit.
            Outcome::Started => self.app.quit(),
            Outcome::Wrong | Outcome::NeedsSecret => {
                self.pad.say(tr!(t, "shell-pin-wrong-password"));
                self.draw();
            }
            Outcome::Failed(why) => {
                if !why.is_empty() {
                    eprintln!(
                        "{}",
                        tr!(t, "shell-greeter-failed-log", reason = why.as_str())
                    );
                }
                let said = tr!(t, "shell-greeter-failed");
                if matches!(*self.page.borrow(), Page::Pad(..)) {
                    self.pad.say(said);
                } else {
                    self.note.replace(Some(said));
                }
                self.draw();
            }
        }
    }

    fn pad_page(self: &Rc<Self>, ui: &Ui, user: String, name: String) -> gtk4::Widget {
        let t = self.text.borrow().clone();
        if self.forgot.active() {
            let weak = Rc::downgrade(self);
            let done: Rc<dyn Fn(bool)> = Rc::new(move |set| {
                if let Some(g) = weak.upgrade() {
                    if set {
                        g.pad.use_password();
                        let t = g.text.borrow().clone();
                        g.pad.say(tr!(t, "shell-forgot-password-set"));
                    }
                    g.draw();
                }
            });
            return self
                .forgot
                .page(ui, &t, &user, &name, self.redraw_fn(), done)
                .upcast();
        }
        let forgot = Rc::clone(&self.forgot);
        let redraw = self.redraw_fn();
        let forgot_open: Rc<dyn Fn()> = Rc::new(move || {
            forgot.start();
            redraw();
        });
        let has_pins = std::path::Path::new(people::PIN_HELPER).exists();
        if !has_pins && !self.pad.password_shown() {
            self.pad.use_password();
        }
        let weak = Rc::downgrade(self);
        let back: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(g) = weak.upgrade() {
                g.go(Page::People);
            }
        });
        let weak = Rc::downgrade(self);
        let open: Rc<dyn Fn(String)> = Rc::new(move |secret| {
            if let Some(g) = weak.upgrade() {
                g.try_secret(user.clone(), secret);
            }
        });
        let page = self.pad.page(
            ui,
            PadPage {
                name,
                why: None,
                open_name: tr!(t, "shell-pin-open"),
                open,
                back,
                checking: self.busy.get(),
                password_too: has_pins,
                redraw: self.redraw_fn(),
                forgot: Some(forgot_open),
            },
        );
        page.upcast()
    }

    fn languages_page(self: &Rc<Self>, ui: &Ui) -> gtk4::Widget {
        let t = self.text.borrow().clone();
        let page = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 * 2);
        page.add_css_class("ki-page");
        let title = ui.title_row(&tr!(t, "shell-settings-language"));
        page.append(&title);
        // The title row's back arrow is its first button.
        if let Some(back) = first_button(title.upcast_ref()) {
            let weak = Rc::downgrade(self);
            back.connect_clicked(move |_| {
                if let Some(g) = weak.upgrade() {
                    g.go(Page::People);
                }
            });
        }
        let now = t.language().to_string();
        let mut first: Option<gtk4::CheckButton> = None;
        let mut rows: Vec<gtk4::Widget> = Vec::new();
        for l in crate::settings_tab::offered_languages(&koreink_text::locale_dirs()) {
            let chosen = now == l.tag || now.split('-').next() == Some(l.tag.as_str());
            let option = crate::ui::Choice {
                name: l.name.clone(),
                note: String::new(),
            };
            let b = ui.choice(&option, chosen, first.as_ref());
            if first.is_none() {
                first = Some(b.clone());
            }
            let weak = Rc::downgrade(self);
            let tag = l.tag.clone();
            b.connect_toggled(move |b| {
                if b.is_active()
                    && let Some(g) = weak.upgrade()
                {
                    // After the toggle has finished: the page is drawn again.
                    let tag = tag.clone();
                    glib::idle_add_local_once(move || g.set_language(&tag));
                }
            });
            rows.push(b.upcast());
        }
        page.append(&ui.list(vec![Group {
            heading: None,
            rows,
        }]));
        page.upcast()
    }

    /// Show the greeter in another language. Only the greeter changes: each person's own
    /// language is in their own settings.
    fn set_language(self: &Rc<Self>, tag: &str) {
        let Some(lang) = koreink_text::parse_posix_locale(tag) else {
            return;
        };
        let text = Rc::new(Text::new(&[lang], &koreink_text::locale_dirs()));
        gtk4::Widget::set_default_direction(if text.direction() == Direction::Rtl {
            gtk4::TextDirection::Rtl
        } else {
            gtk4::TextDirection::Ltr
        });
        self.ui
            .replace(Ui::new(text.clone(), self.tokens.clone(), self.px_per_mm));
        self.window
            .set_title(Some(&tr!(text, "shell-greeter-window")));
        self.text.replace(text);
        self.go(Page::People);
    }
}

/// A button with an icon before its word, as at the bottom of the greeter.
fn icon_word_button(ui: &Ui, icon: &str, word: &str) -> gtk4::Button {
    let b = ui.button(word, false);
    let inner = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
    inner.set_halign(gtk4::Align::Center);
    let i = ui.icon(icon, crate::ui::ICON_MM);
    ui.decorative(&i);
    inner.append(&i);
    inner.append(&ui.text_label(word));
    b.set_child(Some(&inner));
    b
}

/// The first button inside `w`, depth first.
fn first_button(w: &gtk4::Widget) -> Option<gtk4::Button> {
    if let Some(b) = w.downcast_ref::<gtk4::Button>() {
        return Some(b.clone());
    }
    let mut c = w.first_child();
    while let Some(child) = c {
        if let Some(b) = first_button(&child) {
            return Some(b);
        }
        c = child.next_sibling();
    }
    None
}
