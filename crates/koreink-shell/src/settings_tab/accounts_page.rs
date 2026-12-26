// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Accounts: sign in to a CrossPoint Sync or KOReader Sync compatible account and
//! sync reading places, bookmarks, highlights/notes, and reading stats bidirectionally using
//! KOReader `.sdr` folders (both `koreink-reader`'s notes folder and beside-book `.sdr` folders).
//!
//! Credentials are stored in `$XDG_CONFIG_HOME/koreink/reader-sync.conf`, shared with
//! `koreink-reader` and the Library's CrossPoint Sync forget action (`library.rs`). Only the
//! lowercase MD5 key is saved, never the plain password. There is no built-in server: the
//! owner types their own server's address (D84). Sync runs off the main thread through
//! `sync_run`, when asked here or in quick settings, every so often as set here, and before
//! the device sleeps if set here.

use std::rc::Rc;

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use koreink_sync::{
    Account, Client, EVERY_CHOICES, SyncError, SyncReport, normalize_server, valid_user,
};
use koreink_text::{Text, tr};

use super::SettingsTab;
use crate::ui::{Group, Ui};

/// In-memory UI state for the Accounts page.
#[derive(Debug, Clone)]
pub(super) struct State {
    account: Account,
    /// The server address as typed: there is no built-in server (D84).
    typed_server: String,
    typed_user: String,
    busy: bool,
    status: Option<String>,
    /// The page follows sync passes started anywhere (`sync_run`).
    watching: bool,
}

impl State {
    pub(super) fn new() -> State {
        let account = Account::load();
        State {
            typed_server: account.server.clone(),
            typed_user: account.user.clone(),
            account,
            busy: false,
            status: None,
            watching: false,
        }
    }

    fn reload_account(&mut self) {
        let fresh = Account::load();
        self.typed_server = fresh.server.clone();
        self.typed_user = fresh.user.clone();
        self.account = fresh;
    }
}

impl SettingsTab {
    /// Short status value shown on the Accounts row in Settings.
    pub(super) fn accounts_words(&self) -> String {
        let t = &self.text;
        let st = self.accounts.borrow();
        if st.account.signed_in() {
            if st.account.on {
                st.account.user.clone()
            } else {
                tr!(t, "shell-off")
            }
        } else {
            tr!(t, "shell-accounts-not-signed-in")
        }
    }

    /// Render Settings > Accounts.
    pub(super) fn accounts_page(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        width: i32,
        height: i32,
    ) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-accounts-title")));
        self.follow_sync();
        self.accounts_refresh();
        let snapshot = self.accounts.borrow().clone();
        let parts = if snapshot.account.signed_in() {
            self.accounts_signed_in_parts(ui, &snapshot, width)
        } else {
            self.accounts_signed_out_parts(ui, &snapshot, true)
        };
        let me = Rc::clone(self);
        let go: Rc<dyn Fn(u32)> = Rc::new(move |n| {
            me.sub_page.set(n);
            me.redraw();
        });
        self.paged(ui, page, parts, height, &self.sub_page, go);
    }

    /// Confirmation message before signing out, over the Accounts page.
    pub(super) fn accounts_sign_out_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, height: i32) {
        let _ = height;
        let t = &self.text;
        let user = self.accounts.borrow().account.user.clone();
        page.append(&self.title_row(ui, &tr!(t, "shell-accounts-title")));
        let cancel = ui.button(&tr!(t, "shell-library-cancel"), false);
        let confirm = ui.button(&tr!(t, "shell-accounts-sign-out"), true);
        let me = Rc::clone(self);
        cancel.connect_clicked(move |_| me.back());
        let me = Rc::clone(self);
        confirm.connect_clicked(move |_| {
            {
                let mut st = me.accounts.borrow_mut();
                st.account.sign_out();
                if let Err(e) = st.account.save() {
                    st.status = Some(tr!(me.text, "shell-not-saved", reason = e.to_string()));
                } else {
                    st.status = Some(tr!(me.text, "shell-accounts-signed-out"));
                }
            }
            crate::sync_run::syncer().schedule();
            me.stack.borrow_mut().pop();
            me.sub_page.set(1);
            me.redraw();
        });
        let m = ui.message(
            &tr!(t, "shell-accounts-sign-out-title", user = user),
            &tr!(t, "shell-accounts-sign-out-words"),
            None,
            Some(&cancel),
            &confirm,
        );
        m.set_valign(gtk4::Align::End);
        m.set_vexpand(true);
        page.append(&m);
    }

    fn accounts_signed_out_parts(
        self: &Rc<Self>,
        ui: &Ui,
        snapshot: &State,
        about: bool,
    ) -> Vec<gtk4::Widget> {
        let t = &self.text;
        let mut parts: Vec<gtk4::Widget> = Vec::new();
        if about {
            parts.push(self.para(ui, &tr!(t, "shell-accounts-about")).upcast());
        }

        // No address, not even an example in grey: the owner types their own (D84, D85).
        let server_field = ui.text_field(&tr!(t, "shell-accounts-server-address"), "");
        let server_entry = server_field.last_child().and_downcast::<gtk4::Entry>();
        if let Some(e) = &server_entry {
            e.set_text(&snapshot.typed_server);
            e.set_input_purpose(gtk4::InputPurpose::Url);
            e.set_sensitive(!snapshot.busy);
            let me = Rc::clone(self);
            e.connect_changed(move |e| {
                me.accounts.borrow_mut().typed_server = e.text().to_string();
            });
        }
        parts.push(server_field.upcast());

        let user_field = ui.text_field(&tr!(t, "shell-accounts-user"), "");
        let user_entry = user_field.last_child().and_downcast::<gtk4::Entry>();
        if let Some(e) = &user_entry {
            e.set_text(&snapshot.typed_user);
            e.set_sensitive(!snapshot.busy);
            let me = Rc::clone(self);
            e.connect_changed(move |e| {
                me.accounts.borrow_mut().typed_user = e.text().to_string();
            });
        }
        parts.push(user_field.upcast());

        let pw_field = ui.text_field(&tr!(t, "shell-accounts-password"), "");
        let pw_entry = pw_field.last_child().and_downcast::<gtk4::Entry>();
        if let Some(e) = &pw_entry {
            ui.password(e);
            e.set_sensitive(!snapshot.busy);
        }
        parts.push(pw_field.upcast());

        let buttons = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
        buttons.set_homogeneous(true);
        let create = ui.button(&tr!(t, "shell-accounts-create"), false);
        let sign_in = ui.button(&tr!(t, "shell-accounts-sign-in"), true);
        create.set_sensitive(!snapshot.busy);
        sign_in.set_sensitive(!snapshot.busy);

        for (btn, creating) in [(&create, true), (&sign_in, false)] {
            let me = Rc::clone(self);
            let server_e = server_entry.clone();
            let user_e = user_entry.clone();
            let pw_e = pw_entry.clone();
            btn.connect_clicked(move |_| {
                let raw_server = server_e
                    .as_ref()
                    .map(|e| e.text().to_string())
                    .unwrap_or_else(|| me.accounts.borrow().typed_server.clone());
                let user = user_e
                    .as_ref()
                    .map(|e| e.text().trim().to_owned())
                    .unwrap_or_else(|| me.accounts.borrow().typed_user.trim().to_owned());
                let password = pw_e
                    .as_ref()
                    .map(|e| e.text().to_string())
                    .unwrap_or_default();
                me.submit_sign_in(&raw_server, &user, &password, creating);
            });
        }
        buttons.append(&create);
        buttons.append(&sign_in);
        parts.push(buttons.upcast());

        if let Some(status) = &snapshot.status {
            let p = self.para(ui, status);
            if snapshot.busy {
                p.set_accessible_role(gtk4::AccessibleRole::Status);
            }
            parts.push(p.upcast());
        }

        parts
    }

    fn accounts_signed_in_parts(
        self: &Rc<Self>,
        ui: &Ui,
        snapshot: &State,
        width: i32,
    ) -> Vec<gtk4::Widget> {
        let t = &self.text;
        let acct = &snapshot.account;
        let mut parts: Vec<gtk4::Widget> = Vec::new();

        // Account status group.
        let mut rows: Vec<gtk4::Widget> = Vec::new();
        let sync_sw = ui.switch_row(&tr!(t, "shell-accounts-sync"), acct.on);
        if let Some(sw) = sync_sw.last_child().and_downcast::<gtk4::ToggleButton>() {
            sw.set_sensitive(!snapshot.busy);
            let me = Rc::clone(self);
            sw.connect_toggled(move |b| {
                let on = b.is_active();
                {
                    let mut st = me.accounts.borrow_mut();
                    st.account.on = on;
                    if let Err(e) = st.account.save() {
                        st.status = Some(tr!(me.text, "shell-not-saved", reason = e.to_string()));
                    }
                }
                crate::sync_run::syncer().schedule();
                me.redraw();
            });
        }
        rows.push(sync_sw.upcast());

        let server_row = ui.row(
            &tr!(t, "shell-accounts-server"),
            &server_label(&acct.server),
            false,
        );
        server_row.set_can_target(false);
        rows.push(server_row.upcast());

        let user_row = ui.row(&tr!(t, "shell-accounts-user"), &acct.user, false);
        user_row.set_can_target(false);
        rows.push(user_row.upcast());

        let kind_words = if acct.extended {
            tr!(t, "shell-accounts-kind-full")
        } else {
            tr!(t, "shell-accounts-kind-place")
        };
        let kind_row = ui.row(&tr!(t, "shell-accounts-syncs"), &kind_words, false);
        kind_row.set_can_target(false);
        rows.push(kind_row.upcast());

        let last_words = match acct.last_sync {
            Some(ts) => format_local_time(ts).unwrap_or_else(|| tr!(t, "shell-accounts-never")),
            None => tr!(t, "shell-accounts-never"),
        };
        let last_row = ui.row(&tr!(t, "shell-accounts-last-sync"), &last_words, false);
        last_row.set_can_target(false);
        rows.push(last_row.upcast());

        parts.push(
            ui.list(vec![Group {
                heading: Some(tr!(t, "shell-accounts-group")),
                rows,
            }])
            .upcast(),
        );

        parts.extend(self.accounts_when_parts(ui, acct, width));

        // What to sync (highlights, stats, and beside-book .sdr sharing).
        let mut opt_rows: Vec<gtk4::Widget> = Vec::new();
        if acct.extended {
            let hl = ui.switch_row(&tr!(t, "shell-accounts-highlights"), acct.sync_highlights);
            if let Some(sw) = hl.last_child().and_downcast::<gtk4::ToggleButton>() {
                sw.set_sensitive(!snapshot.busy);
                let me = Rc::clone(self);
                sw.connect_toggled(move |b| {
                    let mut st = me.accounts.borrow_mut();
                    st.account.sync_highlights = b.is_active();
                    if let Err(e) = st.account.save() {
                        st.status = Some(tr!(me.text, "shell-not-saved", reason = e.to_string()));
                    }
                    drop(st);
                    me.redraw();
                });
            }
            opt_rows.push(hl.upcast());

            let stats = ui.switch_row(&tr!(t, "shell-accounts-stats"), acct.sync_stats);
            if let Some(sw) = stats.last_child().and_downcast::<gtk4::ToggleButton>() {
                sw.set_sensitive(!snapshot.busy);
                let me = Rc::clone(self);
                sw.connect_toggled(move |b| {
                    let mut st = me.accounts.borrow_mut();
                    st.account.sync_stats = b.is_active();
                    if let Err(e) = st.account.save() {
                        st.status = Some(tr!(me.text, "shell-not-saved", reason = e.to_string()));
                    }
                    drop(st);
                    me.redraw();
                });
            }
            opt_rows.push(stats.upcast());
        }

        let share = ui.switch_row(&tr!(t, "shell-accounts-share-sdr"), acct.share_sdr);
        if let Some(sw) = share.last_child().and_downcast::<gtk4::ToggleButton>() {
            sw.set_sensitive(!snapshot.busy);
            let me = Rc::clone(self);
            sw.connect_toggled(move |b| {
                let mut st = me.accounts.borrow_mut();
                st.account.share_sdr = b.is_active();
                if let Err(e) = st.account.save() {
                    st.status = Some(tr!(me.text, "shell-not-saved", reason = e.to_string()));
                }
                drop(st);
                me.redraw();
            });
        }
        opt_rows.push(share.upcast());

        parts.push(
            ui.list(vec![Group {
                heading: Some(tr!(t, "shell-accounts-what-heading")),
                rows: opt_rows,
            }])
            .upcast(),
        );

        let buttons = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
        buttons.set_homogeneous(true);
        let sign_out = ui.button(&tr!(t, "shell-accounts-sign-out"), false);
        let sync_now = ui.button(&tr!(t, "shell-accounts-sync-now"), true);
        sign_out.set_sensitive(!snapshot.busy);
        sync_now.set_sensitive(!snapshot.busy && acct.on);
        let me = Rc::clone(self);
        sign_out.connect_clicked(move |_| me.open(super::Screen::AccountsSignOut));
        let me = Rc::clone(self);
        sync_now.connect_clicked(move |_| me.run_sync_now());
        buttons.append(&sign_out);
        buttons.append(&sync_now);
        parts.push(buttons.upcast());

        if let Some(status) = &snapshot.status {
            let p = self.para(ui, status);
            if snapshot.busy {
                p.set_accessible_role(gtk4::AccessibleRole::Status);
            }
            parts.push(p.upcast());
        }

        parts.push(self.para(ui, &tr!(t, "shell-accounts-sdr-note")).upcast());

        parts
    }

    /// Read the account again if idle, in case `koreink-reader` changed it.
    fn accounts_refresh(&self) {
        if !self.accounts.borrow().busy {
            let mut st = self.accounts.borrow_mut();
            let disk = Account::load();
            if disk.signed_in() != st.account.signed_in()
                || disk.user != st.account.user
                || disk.server != st.account.server
                || disk.on != st.account.on
                || disk.extended != st.account.extended
                || disk.last_sync != st.account.last_sync
                || disk.every != st.account.every
                || disk.on_sleep != st.account.on_sleep
            {
                st.reload_account();
            }
        }
    }

    /// When to sync: by itself every so often, and before the device sleeps.
    fn accounts_when_parts(
        self: &Rc<Self>,
        ui: &Ui,
        acct: &Account,
        width: i32,
    ) -> Vec<gtk4::Widget> {
        let t = &self.text;
        let mut parts: Vec<gtk4::Widget> = Vec::new();
        let mut when_rows: Vec<gtk4::Widget> = Vec::new();
        let names: Vec<String> = EVERY_CHOICES
            .iter()
            .map(|&m| match m {
                0 => tr!(t, "shell-accounts-every-never"),
                60 => tr!(t, "shell-accounts-every-hour"),
                m => tr!(t, "shell-accounts-every-minutes", minutes = m),
            })
            .collect();
        let at = EVERY_CHOICES
            .iter()
            .position(|&m| m == acct.every)
            .unwrap_or(0);
        let me = Rc::clone(self);
        let every = self.pick_one(
            ui,
            &names,
            at,
            width,
            Rc::new(move |i| {
                let mut st = me.accounts.borrow_mut();
                st.account.every = EVERY_CHOICES.get(i).copied().unwrap_or(0);
                if let Err(e) = st.account.save() {
                    st.status = Some(tr!(me.text, "shell-not-saved", reason = e.to_string()));
                }
                drop(st);
                crate::sync_run::syncer().schedule();
                me.redraw();
            }),
        );
        let every_box = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32);
        every_box.append(&self.para(ui, &tr!(t, "shell-accounts-every")));
        every_box.append(&every);
        parts.push(every_box.upcast());
        let on_sleep = ui.switch_row(&tr!(t, "shell-accounts-on-sleep"), acct.on_sleep);
        if let Some(sw) = on_sleep.last_child().and_downcast::<gtk4::ToggleButton>() {
            let me = Rc::clone(self);
            sw.connect_toggled(move |b| {
                let mut st = me.accounts.borrow_mut();
                st.account.on_sleep = b.is_active();
                if let Err(e) = st.account.save() {
                    st.status = Some(tr!(me.text, "shell-not-saved", reason = e.to_string()));
                }
                drop(st);
                me.redraw();
            });
        }
        when_rows.push(on_sleep.upcast());
        parts.push(
            ui.list(vec![Group {
                heading: None,
                rows: when_rows,
            }])
            .upcast(),
        );
        parts
    }

    /// The sync step of first start: the sign-in form, or once signed in, when to sync
    /// (D85). `redraw` draws first start again.
    pub(crate) fn setup_sync_parts(
        self: &Rc<Self>,
        ui: &Ui,
        width: i32,
        redraw: Rc<dyn Fn()>,
    ) -> Vec<gtk4::Widget> {
        self.redraw.replace(Some(redraw));
        self.follow_sync();
        self.accounts_refresh();
        let snapshot = self.accounts.borrow().clone();
        if !snapshot.account.signed_in() {
            return self.accounts_signed_out_parts(ui, &snapshot, false);
        }
        let t = &self.text;
        let mut parts: Vec<gtk4::Widget> = vec![
            self.para(
                ui,
                &tr!(
                    t,
                    "shell-setup-sync-signed-in",
                    user = snapshot.account.user.clone(),
                    server = server_label(&snapshot.account.server)
                ),
            )
            .upcast(),
        ];
        parts.extend(self.accounts_when_parts(ui, &snapshot.account, width));
        parts
    }

    fn submit_sign_in(
        self: &Rc<Self>,
        raw_server: &str,
        user: &str,
        password: &str,
        creating: bool,
    ) {
        let t = &self.text;
        let Some(server) = normalize_server(raw_server) else {
            self.accounts.borrow_mut().status = Some(tr!(t, "shell-accounts-bad-server"));
            self.redraw();
            return;
        };
        if !valid_user(user) || password.is_empty() {
            self.accounts.borrow_mut().status = Some(tr!(t, "shell-accounts-fill-in"));
            self.redraw();
            return;
        }
        let mut candidate = self.accounts.borrow().account.clone();
        candidate.server = server;
        candidate.user = user.to_owned();
        candidate.key = Account::key_for(password);
        candidate.on = true;

        {
            let mut st = self.accounts.borrow_mut();
            st.busy = true;
            st.typed_user = user.to_owned();
            st.status = Some(tr!(t, "shell-accounts-checking"));
        }
        self.redraw();

        let me = Rc::clone(self);
        glib::MainContext::default().spawn_local(async move {
            let probe = candidate.clone();
            let result = gio::spawn_blocking(move || {
                let client = Client::new(&probe);
                if creating {
                    client.create_account()?;
                }
                client.check_auth()?;
                Ok::<bool, SyncError>(client.speaks_extended())
            })
            .await
            .unwrap_or(Err(SyncError::Offline));

            {
                let mut st = me.accounts.borrow_mut();
                st.busy = false;
                match result {
                    Ok(extended) => {
                        candidate.extended = extended;
                        if let Err(e) = candidate.save() {
                            st.status =
                                Some(tr!(me.text, "shell-not-saved", reason = e.to_string()));
                        } else {
                            st.account = candidate;
                            st.status = Some(tr!(me.text, "shell-accounts-signed-in"));
                            crate::sync_run::syncer().schedule();
                        }
                    }
                    Err(e) => {
                        st.status = Some(error_words(&me.text, &e));
                    }
                }
            }
            me.sub_page.set(1);
            me.redraw();
        });
    }

    fn run_sync_now(self: &Rc<Self>) {
        if !self.accounts.borrow().account.active() {
            return;
        }
        crate::sync_run::syncer().run(None);
    }

    /// Show passes started anywhere (here, quick settings, the timer, sleep) while they run,
    /// and how the last one ended.
    fn follow_sync(self: &Rc<Self>) {
        if self.accounts.borrow().watching {
            return;
        }
        self.accounts.borrow_mut().watching = true;
        let me = Rc::downgrade(self);
        crate::sync_run::syncer().watch(Rc::new(move || {
            let Some(me) = me.upgrade() else { return };
            let s = crate::sync_run::syncer();
            {
                let mut st = me.accounts.borrow_mut();
                st.busy = s.running();
                st.status = if s.running() {
                    Some(tr!(me.text, "shell-accounts-syncing"))
                } else {
                    s.last().map(|o| outcome_words(&me.text, &o))
                };
                if !s.running() {
                    let typed = st.typed_server.clone();
                    st.reload_account();
                    if !st.account.signed_in() {
                        st.typed_server = typed;
                    }
                }
            }
            if me.showing(super::Screen::Accounts) {
                me.redraw();
            }
        }));
    }
}

/// How a sync pass ended, in words.
pub(crate) fn outcome_words(t: &Text, o: &crate::sync_run::Outcome) -> String {
    match o {
        crate::sync_run::Outcome::Done(r) => report_words(t, r),
        crate::sync_run::Outcome::Failed(e) => error_words(t, e),
    }
}

/// The server's address without `https://`.
fn server_label(url: &str) -> String {
    url.trim_start_matches("https://")
        .trim_start_matches("http://")
        .to_owned()
}

fn error_words(t: &Text, err: &SyncError) -> String {
    match err {
        SyncError::Offline => tr!(t, "shell-accounts-offline"),
        SyncError::Certificate => tr!(t, "shell-accounts-certificate"),
        SyncError::BadAddress => tr!(t, "shell-accounts-bad-server"),
        SyncError::Unauthorized => tr!(t, "shell-accounts-wrong"),
        SyncError::Taken => tr!(t, "shell-accounts-taken"),
        SyncError::Forbidden => tr!(t, "shell-accounts-forbidden"),
        SyncError::Server(code) => tr!(t, "shell-accounts-server-error", code = *code),
        SyncError::InvalidResponse => tr!(t, "shell-accounts-bad-response"),
        SyncError::Local(reason) => tr!(t, "shell-action-failed", reason = reason.clone()),
    }
}

fn report_words(t: &Text, r: &SyncReport) -> String {
    if r.total_changes() == 0 {
        return tr!(t, "shell-accounts-up-to-date", books = r.books_checked);
    }
    tr!(
        t,
        "shell-accounts-synced",
        books = r.books_checked,
        pulled = r.progress_pulled,
        pushed = r.progress_pushed,
        notes = r.bookmarks_pulled + r.bookmarks_pushed + r.clippings_pulled + r.clippings_pushed,
        sessions = r.sessions_pushed
    )
}

fn format_local_time(unix_secs: i64) -> Option<String> {
    let dt = glib::DateTime::from_unix_local(unix_secs).ok()?;
    // text-check: not for people (date format pattern)
    dt.format("%Y-%m-%d %H:%M").ok().map(|s| s.to_string())
}
