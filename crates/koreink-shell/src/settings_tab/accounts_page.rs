// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Accounts: sign in to a CrossPoint Sync or KOReader Sync compatible account and
//! sync reading places, bookmarks, highlights/notes, and reading stats bidirectionally using
//! KOReader `.sdr` folders (both `koreink-reader`'s notes folder and beside-book `.sdr` folders).
//!
//! Credentials are stored in `$XDG_CONFIG_HOME/koreink/reader-sync.conf`, shared with
//! `koreink-reader` and the Library's CrossPoint Sync forget action (`library.rs`). Only the
//! lowercase MD5 key is saved, never the plain password. All network and sync work runs on
//! demand off the main thread; nothing polls in the background (docs/08).

use std::rc::Rc;

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use koreink_library::{Library, ReadingLog};
use koreink_sync::{
    Account, CROSSPOINT_SERVER, Client, KOREADER_SERVER, ServerKind, SyncError, SyncOptions,
    SyncReport, normalize_server, sync_all, valid_user,
};
use koreink_text::{Text, tr};

use super::SettingsTab;
use crate::ui::{Group, Ui};

/// In-memory UI state for the Accounts page.
#[derive(Debug, Clone)]
pub(super) struct State {
    account: Account,
    server_choice: ServerKind,
    own_server: String,
    typed_user: String,
    busy: bool,
    status: Option<String>,
}

impl State {
    pub(super) fn new() -> State {
        let account = Account::load();
        let server_choice = ServerKind::of(&account.server);
        let own_server = if server_choice == ServerKind::Own {
            account.server.clone()
        } else {
            String::new()
        };
        let typed_user = account.user.clone();
        State {
            account,
            server_choice,
            own_server,
            typed_user,
            busy: false,
            status: None,
        }
    }

    fn reload_account(&mut self) {
        let fresh = Account::load();
        self.server_choice = ServerKind::of(&fresh.server);
        self.own_server = if self.server_choice == ServerKind::Own {
            fresh.server.clone()
        } else {
            String::new()
        };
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
        // Refresh from disk if idle, in case `koreink-reader` changed the account.
        if !self.accounts.borrow().busy {
            let mut st = self.accounts.borrow_mut();
            let disk = Account::load();
            if disk.signed_in() != st.account.signed_in()
                || disk.user != st.account.user
                || disk.server != st.account.server
                || disk.on != st.account.on
                || disk.extended != st.account.extended
                || disk.last_sync != st.account.last_sync
            {
                st.reload_account();
            }
        }
        let snapshot = self.accounts.borrow().clone();
        let parts = if snapshot.account.signed_in() {
            self.accounts_signed_in_parts(ui, &snapshot)
        } else {
            self.accounts_signed_out_parts(ui, &snapshot, width)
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
        width: i32,
    ) -> Vec<gtk4::Widget> {
        let t = &self.text;
        let mut parts: Vec<gtk4::Widget> = Vec::new();
        parts.push(self.para(ui, &tr!(t, "shell-accounts-about")).upcast());

        let names = [
            tr!(t, "shell-accounts-crosspoint"),
            tr!(t, "shell-accounts-koreader"),
            tr!(t, "shell-accounts-own"),
        ];
        let at = match snapshot.server_choice {
            ServerKind::CrossPoint => 0,
            ServerKind::KoReader => 1,
            ServerKind::Own => 2,
        };
        let me = Rc::clone(self);
        let server_pick = self.pick_one(
            ui,
            &names,
            at,
            width,
            Rc::new(move |i| {
                let mut st = me.accounts.borrow_mut();
                st.server_choice = match i {
                    0 => ServerKind::CrossPoint,
                    1 => ServerKind::KoReader,
                    _ => ServerKind::Own,
                };
                st.status = None;
                drop(st);
                me.redraw();
            }),
        );
        parts.push(server_pick);

        let own_entry = if snapshot.server_choice == ServerKind::Own {
            let field = ui.text_field(
                &tr!(t, "shell-accounts-server-address"),
                "https://sync.example.org", // text-check: not for people (example URL)
            );
            let entry = field.last_child().and_downcast::<gtk4::Entry>();
            if let Some(e) = &entry {
                e.set_text(&snapshot.own_server);
                e.set_input_purpose(gtk4::InputPurpose::Url);
                e.set_sensitive(!snapshot.busy);
                let me = Rc::clone(self);
                e.connect_changed(move |e| {
                    me.accounts.borrow_mut().own_server = e.text().to_string();
                });
            }
            parts.push(field.upcast());
            entry
        } else {
            None
        };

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
            e.set_visibility(false);
            e.set_input_purpose(gtk4::InputPurpose::Password);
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
            let own_e = own_entry.clone();
            let user_e = user_entry.clone();
            let pw_e = pw_entry.clone();
            btn.connect_clicked(move |_| {
                let raw_server = match me.accounts.borrow().server_choice {
                    ServerKind::CrossPoint => CROSSPOINT_SERVER.to_owned(),
                    ServerKind::KoReader => KOREADER_SERVER.to_owned(),
                    ServerKind::Own => own_e
                        .as_ref()
                        .map(|e| e.text().to_string())
                        .unwrap_or_else(|| me.accounts.borrow().own_server.clone()),
                };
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

    fn accounts_signed_in_parts(self: &Rc<Self>, ui: &Ui, snapshot: &State) -> Vec<gtk4::Widget> {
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
                me.redraw();
            });
        }
        rows.push(sync_sw.upcast());

        let server_row = ui.row(
            &tr!(t, "shell-accounts-server"),
            &server_label(t, &acct.server),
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
        if self.accounts.borrow().busy {
            return;
        }
        let account = self.accounts.borrow().account.clone();
        if !account.active() {
            return;
        }
        {
            let mut st = self.accounts.borrow_mut();
            st.busy = true;
            st.status = Some(tr!(self.text, "shell-accounts-syncing"));
        }
        self.redraw();

        let offset_minutes = local_utc_offset_minutes();
        let me = Rc::clone(self);
        glib::MainContext::default().spawn_local(async move {
            let mut acct = account;
            let result = gio::spawn_blocking(move || {
                let lib = Library::open_default().map_err(|e| SyncError::Local(e.to_string()))?;
                let log = ReadingLog::open_default().ok();
                let opts = SyncOptions {
                    utc_offset_minutes: offset_minutes,
                    notes_root: None,
                    state_file: None,
                };
                let report = sync_all(&mut acct, &lib, log.as_ref(), &opts)?;
                let _ = acct.save();
                Ok::<(Account, SyncReport), SyncError>((acct, report))
            })
            .await
            .unwrap_or(Err(SyncError::Offline));

            {
                let mut st = me.accounts.borrow_mut();
                st.busy = false;
                match result {
                    Ok((updated, report)) => {
                        st.account = updated;
                        st.status = Some(report_words(&me.text, &report));
                    }
                    Err(e) => {
                        st.status = Some(error_words(&me.text, &e));
                    }
                }
            }
            me.redraw();
        });
    }
}

fn server_label(t: &Text, url: &str) -> String {
    match ServerKind::of(url) {
        ServerKind::CrossPoint => tr!(t, "shell-accounts-crosspoint"),
        ServerKind::KoReader => tr!(t, "shell-accounts-koreader"),
        ServerKind::Own => url
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .to_owned(),
    }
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

fn local_utc_offset_minutes() -> i32 {
    glib::DateTime::now_local()
        .ok()
        .and_then(|d| i32::try_from(d.utc_offset().0 / 60_000_000).ok())
        .unwrap_or(0)
}

fn format_local_time(unix_secs: i64) -> Option<String> {
    let dt = glib::DateTime::from_unix_local(unix_secs).ok()?;
    // text-check: not for people (date format pattern)
    dt.format("%Y-%m-%d %H:%M").ok().map(|s| s.to_string())
}
