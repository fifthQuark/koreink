// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Users (docs/18; docs/design `Users`, `UserPage`, `ReadingMode`): the people on the
//! device, one person's page, their Reading mode and their PIN.
//!
//! People are Linux's own users. Adding, removing and changing them goes to AccountsService,
//! whose polkit rules ask for a password in the permission dialog; the PIN goes to
//! `koreink-pin` through pkexec. Reading mode is the person's own, kept in their settings.

use std::rc::Rc;

use gtk4::prelude::*;
use koreink_text::tr;

use super::{Screen, SettingsTab};
use crate::people::{self, AfterSleep, Books, Person, ReadingMode};
use crate::ui::{Group, Ui};

impl SettingsTab {
    /// The value of the Users row: how many people.
    pub(super) fn users_words(&self) -> String {
        tr!(
            self.text,
            "shell-users-count",
            count = people::people().len()
        )
    }

    /// What a person's row says under their name.
    fn person_line(&self, p: &Person, me: &str) -> String {
        let t = &self.text;
        match (p.user == me, p.admin) {
            (true, true) => tr!(t, "shell-users-you-admin"),
            (true, false) => tr!(t, "shell-users-you"),
            (false, true) => tr!(t, "shell-users-admin"),
            (false, false) => tr!(t, "shell-users-standard"),
        }
    }

    /// Say why a change was not made, at the bottom of the page.
    fn user_refused(self: &Rc<Self>, r: &people::Refused) {
        let t = &self.text;
        let words = match r {
            people::Refused::NotAllowed => tr!(t, "shell-users-not-allowed"),
            people::Refused::Failed(_) => tr!(t, "shell-users-failed"),
        };
        self.note.replace(Some(words));
        self.redraw();
    }

    /// After a change: back one page, or say why it did not happen.
    fn user_changed(self: &Rc<Self>, r: Result<(), people::Refused>, back: bool) {
        self.busy.set(false);
        match r {
            Ok(()) => {
                if back {
                    self.back();
                } else {
                    self.redraw();
                }
            }
            Err(e) => self.user_refused(&e),
        }
    }

    pub(super) fn users_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-users-title")));
        let head = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
        let heading = ui.heading(&tr!(t, "shell-users-people"));
        heading.set_hexpand(true);
        heading.set_xalign(0.0);
        head.append(&heading);
        let add = ui.action("user-plus", &tr!(t, "shell-users-add"));
        add.set_css_classes(&["ki-button"]);
        self.opens(&add, Screen::UserAdd);
        head.append(&add);
        page.append(&head);
        let me = people::me();
        let rows: Vec<gtk4::Widget> = people::people()
            .iter()
            .map(|p| {
                let icon = ui.icon("user", 7.0);
                ui.decorative(&icon);
                let b = ui.group_row(
                    None,
                    icon.upcast_ref(),
                    &p.name,
                    &self.person_line(p, &me),
                    "",
                );
                self.opens(
                    &b,
                    Screen::User {
                        user: p.user.clone(),
                    },
                );
                b.upcast()
            })
            .collect();
        page.append(&ui.list(vec![Group {
            heading: None,
            rows,
        }]));

        // Starting and switching (docs/18): only where greetd shows "Who is reading?".
        let mut device: Vec<gtk4::Widget> = Vec::new();
        if people::greeter_installed() {
            let b = ui.row(
                &tr!(t, "shell-start-title"),
                &self.start_value(&people::when_started()),
                true,
            );
            self.opens(&b, Screen::WhenStarts);
            device.push(b.upcast());
        }
        if people::can_switch_user() {
            let b = ui.row(&tr!(t, "shell-switch-user"), "", true);
            self.opens(&b, Screen::SwitchUser);
            device.push(b.upcast());
        }
        if !device.is_empty() {
            page.append(&ui.list(vec![Group {
                heading: Some(tr!(t, "shell-users-this-device")),
                rows: device,
            }]));
        }
    }

    /// The Users page's words for what opens at start.
    fn start_value(&self, c: &koreink_start::Current) -> String {
        let t = &self.text;
        let name = c
            .user
            .as_ref()
            .and_then(|u| people::people().into_iter().find(|p| &p.user == u))
            .map_or_else(|| c.user.clone().unwrap_or_default(), |p| p.name);
        match c.start {
            koreink_start::Start::Ask => tr!(t, "shell-start-ask"),
            koreink_start::Start::Reading => {
                tr!(t, "shell-start-value-reading", name = name.as_str())
            }
            koreink_start::Start::Everything => {
                tr!(t, "shell-start-value-everything", name = name.as_str())
            }
        }
    }

    /// When the Device Starts: Reading mode, Ask, or everything, for the person themselves.
    pub(super) fn when_starts_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        use koreink_start::Start;
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-start-title")));
        let now = people::when_started();
        let me = people::me();
        let mine = now.user.as_deref() == Some(me.as_str());
        let options = [
            (
                Start::Reading,
                tr!(t, "shell-start-reading"),
                tr!(t, "shell-start-reading-note"),
            ),
            (
                Start::Ask,
                tr!(t, "shell-start-ask"),
                tr!(t, "shell-start-ask-note"),
            ),
            (
                Start::Everything,
                tr!(t, "shell-start-everything"),
                tr!(t, "shell-start-everything-note"),
            ),
        ];
        let mut first: Option<gtk4::CheckButton> = None;
        let mut rows: Vec<gtk4::Widget> = Vec::new();
        for (start, name, note) in options {
            // Someone else's start shows as theirs on the Users page; here only Ask is shared.
            let chosen = now.start == start && (start == Start::Ask || mine);
            let b = ui.choice(&crate::ui::Choice { name, note }, chosen, first.as_ref());
            b.set_sensitive(!self.busy.get());
            if first.is_none() {
                first = Some(b.clone());
            }
            let me2 = Rc::clone(self);
            b.connect_toggled(move |b| {
                if !b.is_active() || chosen {
                    return;
                }
                me2.busy.set(true);
                let me3 = Rc::clone(&me2);
                people::set_when_started(start, move |r| me3.user_changed(r, false));
            });
            rows.push(b.upcast());
        }
        page.append(&ui.list(vec![Group {
            heading: None,
            rows,
        }]));
        if now.start != Start::Ask && !mine {
            let value = self.start_value(&now);
            page.append(&self.para(
                ui,
                &tr!(t, "shell-start-someone-else", now = value.as_str()),
            ));
        }
    }

    /// Switch User: sign out, so the greeter asks who is reading (docs/18).
    pub(super) fn switch_user_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-switch-user")));
        let cancel = ui.button(&tr!(t, "shell-library-cancel"), false);
        let go = ui.button(&tr!(t, "shell-switch-user-sign-out"), true);
        let me = Rc::clone(self);
        cancel.connect_clicked(move |_| me.back());
        let me = Rc::clone(self);
        go.connect_clicked(move |_| {
            if !people::sign_out() {
                me.note
                    .replace(Some(tr!(me.text, "shell-switch-user-failed")));
                me.redraw();
            }
        });
        let m = ui.message(
            &tr!(t, "shell-switch-user-title"),
            &tr!(t, "shell-switch-user-words"),
            None,
            Some(&cancel),
            &go,
        );
        self.overlay(page, &m);
    }

    pub(super) fn user_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, user: &str, height: i32) {
        let t = &self.text;
        let all = people::people();
        let Some(p) = all.iter().find(|p| p.user == user).cloned() else {
            page.append(&self.title_row(ui, &tr!(t, "shell-users-title")));
            page.append(&self.para(ui, &tr!(t, "shell-users-gone")));
            return;
        };
        let me = people::me();
        let own = p.user == me;
        let i_am_admin = all.iter().any(|q| q.user == me && q.admin);
        page.append(&self.title_row(ui, &p.name));
        let mut parts: Vec<gtk4::Widget> = Vec::new();

        // Account.
        let name = ui.row(&tr!(t, "shell-users-name"), &p.name, true);
        self.opens(
            &name,
            Screen::UserRename {
                user: p.user.clone(),
            },
        );
        let user_name = ui.row(&tr!(t, "shell-users-user-name"), &p.user, false);
        user_name.set_can_target(false);
        let admin = ui.switch_row(&tr!(t, "shell-users-can-change"), p.admin);
        // There must always be one administrator; only an administrator makes another.
        let last = people::last_admin(&all, &p.user);
        if let Some(sw) = admin.last_child().and_downcast::<gtk4::ToggleButton>() {
            sw.set_sensitive(!last && (i_am_admin || own));
            let me2 = Rc::clone(self);
            let u = p.user.clone();
            sw.connect_toggled(move |b| {
                me2.busy.set(true);
                let me3 = Rc::clone(&me2);
                people::set_admin(&u, b.is_active(), move |r| me3.user_changed(r, false));
            });
        }
        let mut account = vec![name.upcast(), user_name.upcast(), admin.upcast()];
        if last {
            account.push(self.para(ui, &tr!(t, "shell-users-last-admin")).upcast());
        }
        parts.push(
            ui.list(vec![Group {
                heading: Some(tr!(t, "shell-users-account")),
                rows: account,
            }])
            .upcast(),
        );

        // Signing in and Reading mode are the person's own.
        if own {
            let pin = people::pin_status();
            let mut rows: Vec<gtk4::Widget> = Vec::new();
            if let Some(s) = pin {
                let b = ui.row(
                    &tr!(t, "shell-users-pin"),
                    &if s.has_pin {
                        tr!(t, "shell-on")
                    } else {
                        tr!(t, "shell-off")
                    },
                    true,
                );
                self.opens(
                    &b,
                    Screen::Pin {
                        step: 0,
                        first: String::new(),
                    },
                );
                rows.push(b.upcast());
            }
            let b = ui.row(&tr!(t, "shell-users-change-password"), "", true);
            self.opens(&b, Screen::Password);
            rows.push(b.upcast());
            // For a forgotten password (docs/23).
            let code = ui.row(
                &tr!(t, "shell-code-title"),
                &if crate::recovery::has_code(&p.user) {
                    tr!(t, "shell-on")
                } else {
                    tr!(t, "shell-off")
                },
                true,
            );
            self.opens(&code, Screen::RecoveryCode);
            rows.push(code.upcast());
            parts.push(
                ui.list(vec![Group {
                    heading: Some(tr!(t, "shell-users-signing-in")),
                    rows,
                }])
                .upcast(),
            );

            let rm = ReadingMode::saved();
            let on = ui.switch_row(&tr!(t, "shell-users-reading-open"), rm.on);
            if let Some(sw) = on.last_child().and_downcast::<gtk4::ToggleButton>() {
                sw.set_sensitive(!self.busy.get());
                let me2 = Rc::clone(self);
                sw.connect_toggled(move |b| {
                    let want = b.is_active();
                    if want == ReadingMode::saved().on {
                        return;
                    }
                    me2.busy.set(true);
                    let me3 = Rc::clone(&me2);
                    people::turn_reading_mode(want, move |r| me3.user_changed(r, false));
                });
            }
            let mut rows: Vec<gtk4::Widget> = vec![on.upcast()];
            if rm.on {
                let b = ui.row(&tr!(t, "shell-users-what-stays-open"), "", true);
                self.opens(&b, Screen::ReadingMode);
                rows.push(b.upcast());
                let b = ui.row(&tr!(t, "shell-reading-lock-now"), "", true);
                b.connect_clicked(|_| lock_now());
                rows.push(b.upcast());
            }
            parts.push(
                ui.list(vec![Group {
                    heading: Some(tr!(t, "shell-reading-title")),
                    rows,
                }])
                .upcast(),
            );
            self.waking_choice(ui, &rm, &mut parts);
        } else if i_am_admin {
            // Someone who forgot their password asks an administrator (docs/23).
            let b = ui.button(&tr!(t, "shell-users-set-password"), false);
            self.opens(
                &b,
                Screen::PasswordFor {
                    user: p.user.clone(),
                },
            );
            parts.push(b.upcast());
        }
        if !own && i_am_admin && !last {
            let b = ui.button(&tr!(t, "shell-users-remove"), false);
            self.opens(
                &b,
                Screen::UserRemove {
                    user: p.user.clone(),
                },
            );
            parts.push(b.upcast());
        }
        let me2 = Rc::clone(self);
        let go: Rc<dyn Fn(u32)> = Rc::new(move |n| {
            me2.sub_page.set(n);
            me2.redraw();
        });
        self.paged(ui, page, parts, height, &self.sub_page, go);
    }

    /// When the Device Wakes or Starts (D147): As I Left It, Reading Mode while "Open Without a
    /// PIN, for Reading Only" is on, or Ask for the PIN, with a line on what the choice does.
    fn waking_choice(self: &Rc<Self>, ui: &Ui, rm: &ReadingMode, parts: &mut Vec<gtk4::Widget>) {
        let t = &self.text;
        // One part, so a page never ends between the heading and its choices.
        let part = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32);
        let heading = ui.heading(&tr!(t, "shell-wake-heading"));
        heading.set_xalign(0.0);
        part.append(&heading);
        let choices = rm.waking_choices();
        let names: Vec<String> = choices
            .iter()
            .map(|a| match a {
                AfterSleep::AsLeft => tr!(t, "shell-reading-as-left"),
                AfterSleep::Reading => tr!(t, "shell-reading-title"),
                AfterSleep::Ask => tr!(t, "shell-wake-ask"),
            })
            .collect();
        let now = rm.when_waking();
        let at = choices.iter().position(|a| *a == now).unwrap_or(0);
        let me = Rc::clone(self);
        part.append(&self.pick_one(
            ui,
            &names,
            at,
            self.width.get(),
            Rc::new(move |i| {
                if let Some(a) = choices.get(i) {
                    let mut rm = ReadingMode::saved();
                    rm.after_sleep = *a;
                    me.save_reading_mode(&rm);
                }
            }),
        ));
        let words = match now {
            AfterSleep::AsLeft => tr!(t, "shell-wake-as-left-words"),
            AfterSleep::Reading => tr!(t, "shell-wake-reading-words"),
            AfterSleep::Ask => tr!(t, "shell-wake-ask-words"),
        };
        let words = self.para(ui, &words);
        words.add_css_class("ki-note");
        part.append(&words);
        parts.push(part.upcast());
    }

    fn save_reading_mode(self: &Rc<Self>, rm: &ReadingMode) {
        let saved = crate::settings::path()
            .ok_or_else(|| std::io::Error::other("HOME")) // text-check: not for people (an error kind)
            .and_then(|p| rm.save(&p));
        if let Err(e) = saved {
            self.note.replace(Some(tr!(
                self.text,
                "shell-not-saved",
                reason = e.to_string()
            )));
        }
        self.redraw();
    }

    pub(super) fn reading_mode_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, height: i32) {
        let t = &self.text;
        let rm = ReadingMode::saved();
        page.append(&self.title_row(ui, &tr!(t, "shell-reading-title")));
        let mut parts: Vec<gtk4::Widget> = Vec::new();
        let open = ui.heading(&tr!(t, "shell-reading-open-heading"));
        open.set_xalign(0.0);
        parts.push(open.upcast());
        let words = self.para(ui, &tr!(t, "shell-reading-open-words"));
        words.add_css_class("ki-message");
        parts.push(words.upcast());

        // Also open.
        let mut rows: Vec<gtk4::Widget> = Vec::new();
        let books_row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
        books_row.add_css_class("ki-row");
        let l = ui.text_label(&tr!(t, "shell-reading-books"));
        l.set_hexpand(true);
        l.set_xalign(0.0);
        books_row.append(&l);
        let names = [
            tr!(t, "shell-reading-books-all"),
            tr!(t, "shell-reading-books-folder"),
        ];
        let seg = ui.segments(&names, usize::from(rm.books != Books::All));
        let mut b = seg.first_child();
        let mut i = 0;
        while let Some(w) = b {
            if let Ok(button) = w.clone().downcast::<gtk4::Button>() {
                let me = Rc::clone(self);
                let all = i == 0;
                button.connect_clicked(move |_| {
                    if all {
                        let mut rm = ReadingMode::saved();
                        rm.books = Books::All;
                        me.save_reading_mode(&rm);
                    } else {
                        me.open(Screen::Pick {
                            dir: None,
                            page: 1,
                            purpose: super::PickFor::ReadingFolder,
                        });
                    }
                });
            }
            i += 1;
            b = w.next_sibling();
        }
        books_row.append(&seg);
        rows.push(books_row.upcast());
        if let Books::Folder(f) = &rm.books {
            rows.push(self.para(ui, &super::shown_path(f)).upcast());
        }
        type Set = fn(&mut ReadingMode, bool);
        let switches: [(String, bool, Set); 3] = [
            (tr!(t, "shell-reading-catalog"), rm.catalog, |r, on| {
                r.catalog = on
            }),
            (tr!(t, "shell-reading-plugins"), rm.plugins, |r, on| {
                r.plugins = on
            }),
            (tr!(t, "shell-reading-new-wifi"), rm.new_wifi, |r, on| {
                r.new_wifi = on
            }),
        ];
        for (name, on, set) in switches {
            let row = ui.switch_row(&name, on);
            if let Some(sw) = row.last_child().and_downcast::<gtk4::ToggleButton>() {
                let me = Rc::clone(self);
                sw.connect_toggled(move |b| {
                    let mut rm = ReadingMode::saved();
                    set(&mut rm, b.is_active());
                    me.save_reading_mode(&rm);
                });
            }
            rows.push(row.upcast());
        }
        parts.push(
            ui.list(vec![Group {
                heading: Some(tr!(t, "shell-reading-also-open")),
                rows,
            }])
            .upcast(),
        );

        let locked = ui.heading(&tr!(t, "shell-reading-always-locked"));
        locked.set_xalign(0.0);
        parts.push(locked.upcast());
        let words = self.para(ui, &tr!(t, "shell-reading-locked-words"));
        words.add_css_class("ki-message");
        parts.push(words.upcast());
        // Said plainly in Settings (docs/18, "What it cannot do").
        let limits = self.para(ui, &tr!(t, "shell-reading-limits"));
        limits.add_css_class("ki-note");
        parts.push(limits.upcast());
        if !crate::people::default_reader_is_built_in() {
            let n = self.para(ui, &tr!(t, "shell-reading-built-in-reader"));
            n.add_css_class("ki-note");
            parts.push(n.upcast());
        }

        let lock = ui.action("lock-simple", &tr!(t, "shell-reading-lock-now"));
        lock.set_css_classes(&["ki-button", "main"]);
        lock.connect_clicked(|_| lock_now());
        parts.push(lock.upcast());
        let me = Rc::clone(self);
        let go: Rc<dyn Fn(u32)> = Rc::new(move |n| {
            me.sub_page.set(n);
            me.redraw();
        });
        self.paged(ui, page, parts, height, &self.sub_page, go);
    }

    /// A folder was chosen for Reading mode's books.
    pub(super) fn reading_folder_chosen(self: &Rc<Self>, dir: std::path::PathBuf) {
        let mut rm = ReadingMode::saved();
        rm.books = Books::Folder(dir);
        self.save_reading_mode(&rm);
    }

    /// Setting the PIN: type it, type it again, then the password is asked. `step` 0 shows what
    /// there is now, with Change and Remove; 1 and 2 are the two typings.
    pub(super) fn pin_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, step: u8, first: &str) {
        let t = &self.text;
        let status = people::pin_status().unwrap_or_default();
        if step == 0 {
            page.append(&self.title_row(ui, &tr!(t, "shell-users-pin")));
            page.append(&self.para(ui, &tr!(t, "shell-pin-about")));
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
            row.set_homogeneous(true);
            let set = ui.button(
                &if status.has_pin {
                    tr!(t, "shell-pin-change")
                } else {
                    tr!(t, "shell-pin-set")
                },
                true,
            );
            self.opens(
                &set,
                Screen::Pin {
                    step: 1,
                    first: String::new(),
                },
            );
            if status.has_pin {
                let remove = ui.button(&tr!(t, "shell-pin-remove"), false);
                let me = Rc::clone(self);
                remove.connect_clicked(move |_| {
                    let me2 = Rc::clone(&me);
                    people::change_own_pin(None, move |r| me2.pin_done(r));
                });
                row.append(&remove);
            }
            row.append(&set);
            page.append(&row);
            return;
        }
        let pad = Rc::clone(&self.pin_pad);
        let me = Rc::clone(self);
        let redraw: Rc<dyn Fn()> = Rc::new(move || me.redraw());
        let me = Rc::clone(self);
        let first_typed = first.to_owned();
        let open: Rc<dyn Fn(String)> = Rc::new(move |typed| {
            if step == 1 {
                match people::check_new_pin(&typed) {
                    Ok(()) => {
                        me.pin_pad.clear();
                        me.stack.borrow_mut().pop();
                        me.open(Screen::Pin {
                            step: 2,
                            first: typed,
                        });
                    }
                    Err(r) => {
                        me.pin_pad.say(me.pin_refused_words(r));
                        me.redraw();
                    }
                }
            } else if typed == first_typed {
                me.pin_pad.clear();
                let me2 = Rc::clone(&me);
                people::change_own_pin(Some(typed), move |r| me2.pin_done(r));
            } else {
                me.pin_pad.clear();
                me.stack.borrow_mut().pop();
                me.open(Screen::Pin {
                    step: 1,
                    first: String::new(),
                });
                me.pin_pad.say(tr!(me.text, "shell-pin-not-same"));
                me.redraw();
            }
        });
        let me = Rc::clone(self);
        page.append(&pad.page(
            ui,
            crate::unlock::PadPage {
                name: if step == 1 {
                    tr!(t, "shell-pin-new")
                } else {
                    tr!(t, "shell-pin-again")
                },
                why: Some(tr!(t, "shell-pin-rules")),
                open_name: tr!(t, "shell-pin-next"),
                open,
                back: Some(Rc::new(move || me.back())),
                checking: self.busy.get(),
                password_too: false,
                redraw,
                forgot: None,
            },
        ));
    }

    fn pin_refused_words(&self, r: people::PinRefused) -> String {
        crate::unlock::refused_words(&self.text, r)
    }

    fn pin_done(self: &Rc<Self>, r: Result<(), people::PinRefused>) {
        // Back to the PIN's page, which shows what there is now.
        while matches!(self.stack.borrow().last(), Some(Screen::Pin { step, .. }) if *step > 0) {
            self.stack.borrow_mut().pop();
        }
        if let Err(e) = r {
            self.note.replace(Some(self.pin_refused_words(e)));
        }
        self.redraw();
    }

    /// Change the person's own password, or with `for_user` set someone else's, as an
    /// administrator (docs/23).
    pub(super) fn password_page(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        for_user: Option<&str>,
    ) {
        let t = &self.text;
        match for_user {
            None => {
                page.append(&self.title_row(ui, &tr!(t, "shell-users-change-password")));
                page.append(&self.para(ui, &tr!(t, "shell-password-about")));
            }
            Some(u) => {
                let name = people::people()
                    .into_iter()
                    .find(|p| p.user == u)
                    .map_or_else(|| u.to_owned(), |p| p.name);
                page.append(&self.title_row(ui, &tr!(t, "shell-users-set-password")));
                page.append(&self.para(ui, &tr!(t, "shell-password-for", name = name)));
            }
        }
        let user = for_user.map_or_else(people::me, str::to_owned);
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
        let me = Rc::clone(self);
        save.connect_clicked(move |_| {
            let (Some(a), Some(b)) = (fields.first(), fields.get(1)) else {
                return;
            };
            let (a, b) = (a.text().to_string(), b.text().to_string());
            if a.is_empty() || a != b {
                me.note
                    .replace(Some(tr!(me.text, "shell-password-not-same")));
                me.redraw();
                return;
            }
            me.busy.set(true);
            let me2 = Rc::clone(&me);
            people::set_password(&user, &a, move |r| me2.user_changed(r, true));
        });
        page.append(&save);
    }

    pub(super) fn user_rename_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, user: &str) {
        let t = &self.text;
        let now = people::people()
            .into_iter()
            .find(|p| p.user == user)
            .map(|p| p.name)
            .unwrap_or_default();
        page.append(&self.title_row(ui, &tr!(t, "shell-users-name")));
        let field = ui.text_field(&tr!(t, "shell-users-name"), "");
        let entry = field.last_child().and_downcast::<gtk4::Entry>();
        if let Some(e) = &entry {
            e.set_text(&now);
        }
        page.append(&field);
        let save = ui.button(&tr!(t, "shell-password-save"), true);
        let me = Rc::clone(self);
        let user = user.to_owned();
        save.connect_clicked(move |_| {
            let Some(name) = entry.as_ref().map(|e| e.text().trim().to_owned()) else {
                return;
            };
            if name.is_empty() {
                return;
            }
            let me2 = Rc::clone(&me);
            people::set_name(&user, &name, move |r| me2.user_changed(r, true));
        });
        page.append(&save);
    }

    pub(super) fn user_add_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-users-add-title")));
        page.append(&self.para(ui, &tr!(t, "shell-setup-user-words")));
        let name = ui.text_field(&tr!(t, "shell-users-name"), "");
        let user = ui.text_field(&tr!(t, "shell-users-user-name"), "");
        let pass = ui.text_field(&tr!(t, "shell-password-title"), "");
        let entry = |b: &gtk4::Box| b.last_child().and_downcast::<gtk4::Entry>();
        let (name_e, user_e, pass_e) = (entry(&name), entry(&user), entry(&pass));
        if let Some(p) = &pass_e {
            ui.password(p);
        }
        // The user name follows the name until it is typed in itself.
        if let (Some(n), Some(u)) = (&name_e, &user_e) {
            let u = u.clone();
            n.connect_changed(move |n| {
                if u.text().is_empty() || !u.has_focus() {
                    u.set_text(&people::user_name_from(&n.text()));
                }
            });
        }
        page.append(&name);
        page.append(&user);
        page.append(&pass);
        let admin = ui.switch_row(&tr!(t, "shell-users-can-change"), false);
        let admin_sw = admin.last_child().and_downcast::<gtk4::ToggleButton>();
        page.append(&ui.list(vec![Group {
            heading: None,
            rows: vec![admin.upcast()],
        }]));
        let add = ui.button(&tr!(t, "shell-users-add"), true);
        let me = Rc::clone(self);
        add.connect_clicked(move |_| {
            let get = |e: &Option<gtk4::Entry>| {
                e.as_ref().map(|e| e.text().to_string()).unwrap_or_default()
            };
            let (n, u, p) = (get(&name_e), get(&user_e), get(&pass_e));
            let t = &me.text;
            let problem = if n.trim().is_empty() {
                Some(tr!(t, "shell-users-need-name"))
            } else if !people::valid_user_name(&u) {
                Some(tr!(t, "shell-users-bad-user-name"))
            } else if people::people().iter().any(|q| q.user == u) {
                Some(tr!(t, "shell-users-taken"))
            } else if p.is_empty() {
                Some(tr!(t, "shell-users-need-password"))
            } else {
                None
            };
            if let Some(w) = problem {
                me.note.replace(Some(w));
                me.redraw();
                return;
            }
            let a = admin_sw.as_ref().is_some_and(ToggleButtonExt::is_active);
            me.busy.set(true);
            let me2 = Rc::clone(&me);
            people::add_user(n.trim(), &u, a, Some(&p), move |r| {
                me2.user_changed(r, true)
            });
        });
        page.append(&add);
    }

    pub(super) fn user_remove_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, user: &str) {
        let t = &self.text;
        let Some(p) = people::people().into_iter().find(|p| p.user == user) else {
            self.back();
            return;
        };
        page.append(&self.title_row(ui, &p.name));
        let cancel = ui.button(&tr!(t, "shell-library-cancel"), false);
        let remove = ui.button(&tr!(t, "shell-users-remove"), true);
        let me = Rc::clone(self);
        cancel.connect_clicked(move |_| me.back());
        let me = Rc::clone(self);
        let uid = p.uid;
        remove.connect_clicked(move |_| {
            let me2 = Rc::clone(&me);
            people::remove_user(uid, move |r| {
                if r.is_ok() {
                    // Off the person's page too, which is gone.
                    me2.stack.borrow_mut().pop();
                }
                me2.user_changed(r, true);
            });
        });
        let m = ui.message(
            &tr!(t, "shell-users-remove-title", name = p.name.as_str()),
            &tr!(t, "shell-users-remove-words"),
            None,
            Some(&cancel),
            &remove,
        );
        self.overlay(page, &m);
    }
}

/// Lock to Reading mode now: the compositor holds the lock (docs/18).
pub fn lock_now() {
    let _ = crate::control::send(&serde_json::json!({"cmd": "lock"}));
}
