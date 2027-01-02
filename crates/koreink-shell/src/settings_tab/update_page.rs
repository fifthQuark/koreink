// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Update Kore Ink (D82, docs/04 "System updates"; under About until D97): choose an update file,
//! see what it would replace, and install it through polkit and the root helper
//! (`koreink-update`). The checks are in the `koreink_update` crate; this page shows them.
//!
//! The page also reads Kore Ink's web site when it opens (D90, `crate::update_site`), and offers
//! the newest update there for download. A downloaded update then goes through the same checks
//! and Install step as a file the person picked.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk4::gio;
use gtk4::prelude::*;
use koreink_text::{Text, tr};
use koreink_update::{FileSource, Offer, Plan, Problem, Release, Said, Stage};

use super::{PickFor, Screen, SettingsTab};
use crate::ui::{Choice, Group, Ui};
use crate::update_site::{self, Channel, Failed, Progress};

/// Start Again: time for the panel to show that the device is restarting (D100).
const RESTART_AFTER: std::time::Duration = std::time::Duration::from_millis(1500);
/// Start Again: when the device is still up this long after logind took the request, the page
/// says so (D100).
const RESTART_LATE: std::time::Duration = std::time::Duration::from_secs(30);

/// Where updating stands.
#[derive(Debug, Clone, Default)]
pub(super) enum State {
    /// Nothing chosen yet.
    #[default]
    Idle,
    /// Reading and checking the file.
    Checking(PathBuf),
    /// Checked: what it would replace.
    Ready(PathBuf, Plan),
    /// It cannot be used.
    Refused(PathBuf, Problem),
    /// Being installed.
    Installing(Plan),
    /// Installed: this version; true when it held only Kore Ink Reader, which needs no restart.
    Done(String, bool),
    /// Installing stopped; true when packages were already being replaced.
    Failed(PathBuf, Problem, bool),
}

/// What Kore Ink's web site offers (D90).
#[derive(Debug, Clone, Default)]
pub(super) enum Online {
    /// Not read since the page opened.
    #[default]
    NotLooked,
    /// Reading the list.
    Looking,
    /// Read: what it offers for each package, with the list each update is on.
    Found(update_site::Offers),
    /// Downloading this update.
    Downloading(Release, Progress),
    /// The list or the download could not be had.
    Failed(Failed),
}

impl SettingsTab {
    /// The page opens: read the site again, unless an update is downloading.
    pub(super) fn forget_online(&self) {
        if !matches!(*self.online.borrow(), Online::Downloading(..)) {
            self.online.replace(Online::NotLooked);
        }
    }

    fn look_online(self: &Rc<Self>) {
        // Normal reads the site's list; Testing the testing list too (D97).
        let urls = update_site::index_urls(update_site::channel());
        self.online.replace(Online::Looking);
        let me = Rc::clone(self);
        gtk4::glib::MainContext::default().spawn_local(async move {
            let got = gio::spawn_blocking(move || update_site::look(&urls, &runtime_dir()))
                .await
                .unwrap_or(Err(Failed::NotAList));
            if matches!(*me.online.borrow(), Online::Looking) {
                me.online.replace(match got {
                    Ok(offers) => Online::Found(offers),
                    Err(f) => Online::Failed(f),
                });
                me.redraw();
            }
        });
    }

    fn download_update(self: &Rc<Self>, release: Release, at: koreink_opds::url::Url) {
        if battery_short().is_some() {
            self.redraw();
            return;
        }
        let progress = Progress::default();
        self.online
            .replace(Online::Downloading(release.clone(), progress.clone()));
        self.redraw();
        // The words say how far it is, at most every 2 seconds (docs/08), only while downloading.
        let me = Rc::clone(self);
        let mut shown = 0u8;
        gtk4::glib::timeout_add_seconds_local(2, move || {
            let Online::Downloading(_, p) = &*me.online.borrow() else {
                return gtk4::glib::ControlFlow::Break;
            };
            let now = p.percent();
            let on_page = matches!(me.stack.borrow().last(), Some(Screen::Update));
            if now != shown && on_page {
                shown = now;
                gtk4::glib::idle_add_local_once({
                    let me = Rc::clone(&me);
                    move || me.redraw()
                });
            }
            gtk4::glib::ControlFlow::Continue
        });
        let me = Rc::clone(self);
        gtk4::glib::MainContext::default().spawn_local(async move {
            let r = release.clone();
            let p = progress.clone();
            let got = gio::spawn_blocking(move || {
                update_site::download(&r, &at, &update_site::downloads_dir(), &p)
            })
            .await
            .unwrap_or(Err(Failed::Write));
            match got {
                Ok(path) => {
                    me.online.replace(Online::NotLooked);
                    me.check_update(&FileSource { path });
                }
                Err(f) => {
                    me.online.replace(Online::Failed(f));
                    me.redraw();
                }
            }
        });
    }

    /// `f` is told true while an update installs and false after, so the device does not sleep
    /// halfway (docs/04: closing waits for a running system update).
    pub fn on_updating(&self, f: Rc<dyn Fn(bool)>) {
        self.updating.replace(Some(f));
    }

    pub(super) fn tell_updating(&self, on: bool) {
        let f = self.updating.borrow().clone();
        if let Some(f) = f {
            f(on);
        }
    }

    /// True while an update installs, of Kore Ink or of the whole system.
    pub fn installing_update(&self) -> bool {
        matches!(*self.update.borrow(), State::Installing(_)) || self.whole_working()
    }

    /// A file was chosen in the picker: back to the Update page, and check it.
    pub(super) fn update_chosen(self: &Rc<Self>, path: PathBuf) {
        self.stack
            .borrow_mut()
            .retain(|s| !matches!(s, Screen::Pick { .. }));
        self.check_update(&FileSource { path });
    }

    fn check_update(self: &Rc<Self>, source: &dyn koreink_update::Source) {
        let path = match source.fetch() {
            Ok(p) => p,
            Err(p) => {
                self.update.replace(State::Refused(PathBuf::new(), p));
                self.redraw();
                return;
            }
        };
        self.update.replace(State::Checking(path.clone()));
        self.redraw();
        let me = Rc::clone(self);
        gtk4::glib::MainContext::default().spawn_local(async move {
            let file = path.clone();
            let got = gio::spawn_blocking(move || koreink_update::preview(&file, &runtime_dir()))
                .await
                .unwrap_or(Err(Problem::Unreadable));
            // Only if the person is still waiting for this file.
            if matches!(&*me.update.borrow(), State::Checking(p) if *p == path) {
                me.update.replace(match got {
                    Ok(plan) => State::Ready(path, plan),
                    Err(p) => State::Refused(path, p),
                });
                me.redraw();
            }
        });
    }

    fn install_update(self: &Rc<Self>, path: PathBuf, plan: Plan) {
        if battery_short().is_some() {
            self.redraw();
            return;
        }
        let reader_only = plan.steps.iter().all(|s| s.name.starts_with(READER));
        self.update.replace(State::Installing(plan));
        self.tell_updating(true);
        self.redraw();
        let me = Rc::clone(self);
        gtk4::glib::MainContext::default().spawn_local(async move {
            let file = path.clone();
            let (got, replacing) = gio::spawn_blocking(move || {
                let mut replacing = false;
                let got = koreink_update::run_helper(&file, |s| {
                    if *s == Said::Stage(Stage::Installing) {
                        replacing = true;
                    }
                });
                (got, replacing)
            })
            .await
            .unwrap_or((Err(Problem::InstallFailed), true));
            if got.is_ok() && update_site::downloaded(&path) {
                let _ = std::fs::remove_dir_all(update_site::downloads_dir());
            }
            me.update.replace(match got {
                Ok(v) => State::Done(v, reader_only),
                Err(p) => State::Failed(path, p, replacing),
            });
            me.tell_updating(false);
            me.redraw();
        });
    }

    /// Start Again after an update: restart the device through logind (D100). The page says so
    /// first, so the panel shows it before the device goes down; a refusal, or a device still up
    /// after [`RESTART_LATE`], is shown on the page instead of nothing happening.
    pub(super) fn restart_device(self: &Rc<Self>) {
        if self.restarting.replace(true) {
            return;
        }
        self.note
            .replace(Some(tr!(self.text, "shell-update-restarting")));
        self.redraw();
        let me = Rc::clone(self);
        gtk4::glib::timeout_add_local_once(RESTART_AFTER, move || {
            let after = Rc::clone(&me);
            crate::sleep::restart(move |got| match got {
                Err(reason) => after.restart_stopped(tr!(
                    after.text,
                    "shell-update-restart-failed",
                    reason = reason
                )),
                Ok(()) => {
                    let late = Rc::clone(&after);
                    gtk4::glib::timeout_add_local_once(RESTART_LATE, move || {
                        late.restart_stopped(tr!(late.text, "shell-update-restart-late"));
                    });
                }
            });
        });
    }

    /// The device did not restart: say why, and let Start Again be tapped again.
    fn restart_stopped(&self, words: String) {
        self.restarting.set(false);
        let after_update =
            self.showing(Screen::Update) && matches!(*self.update.borrow(), State::Done(_, false));
        let after_system = matches!(*self.whole.borrow(), super::system_page::Whole::Done(_));
        if after_update || after_system {
            self.note.replace(Some(words));
            self.redraw();
        }
    }

    pub(super) fn update_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, height: i32) {
        let t = &self.text;
        let title = self.title_row(ui, &tr!(t, "shell-update-title"));
        if self.whole_replacing() {
            // The page says how far it is; the person may leave it and go on using the device,
            // as on Android (the owner, 2.0.1): a notification says when it is done.
            page.append(&title);
            self.whole_full_page(ui, page);
            return;
        }
        let state = self.update.borrow().clone();
        if matches!(state, State::Installing(_)) {
            // Nothing leaves this page while an update of Kore Ink itself installs.
            if let Some(back) = title.first_child() {
                back.set_sensitive(false);
            }
        }
        page.append(&title);
        // Everything under the title turns pages, as on the other Settings pages (docs/10).
        let body = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        self.update_body(ui, &body, state);
        let mut parts = Vec::new();
        while let Some(c) = body.first_child() {
            body.remove(&c);
            parts.push(c);
        }
        let me = Rc::clone(self);
        let go: Rc<dyn Fn(u32)> = Rc::new(move |n| {
            me.sub_page.set(n);
            me.redraw();
        });
        self.paged(ui, page, parts, height, &self.sub_page, go);
    }

    /// What the Update page shows under its title, before it is split into pages.
    fn update_body(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, state: State) {
        let t = &self.text;
        let installing = matches!(state, State::Installing(_));
        let mut main_used = false;
        if !installing {
            main_used = self.whole_part(ui, page);
            if self.whole_working() {
                return;
            }
            page.append(&ui.heading(&tr!(t, "shell-update-koreink-heading")));
        }
        match state {
            State::Idle => {
                // Normal or Testing (D97), above what the site offers for it.
                let channel = ui.row(
                    &tr!(t, "shell-update-channel"),
                    &channel_name(t, update_site::channel()),
                    true,
                );
                self.opens(&channel, Screen::UpdateChannel);
                page.append(&ui.list(vec![Group {
                    heading: None,
                    rows: vec![channel.upcast()],
                }]));
                let main_used = self.online_part(ui, page, main_used) || main_used;
                page.append(&ui.heading(&tr!(t, "shell-update-file-heading")));
                page.append(&self.para(ui, &tr!(t, "shell-update-words")));
                page.append(&self.choose_button(ui, &tr!(t, "shell-update-choose"), !main_used));
            }
            State::Checking(p) => {
                page.append(&self.file_line(ui, &p));
                page.append(&self.para(ui, &tr!(t, "shell-update-checking")));
            }
            State::Refused(p, problem) => {
                if !p.as_os_str().is_empty() {
                    page.append(&self.file_line(ui, &p));
                }
                page.append(&self.para(ui, &problem_words(t, &problem)));
                page.append(&self.choose_button(ui, &tr!(t, "shell-update-choose-other"), true));
            }
            State::Ready(p, plan) => self.ready_page(ui, page, &p, &plan),
            State::Installing(plan) => {
                page.append(&self.plan_list(ui, &plan));
                page.append(&self.para(ui, &tr!(t, "shell-update-installing")));
            }
            State::Done(v, true) => {
                page.append(&self.para(
                    ui,
                    &tr!(
                        t,
                        "shell-update-done-reader",
                        version = koreink_update::for_people(&v)
                    ),
                ));
                let more = ui.button(&tr!(t, "shell-update-look-for-more"), true);
                let me = Rc::clone(self);
                more.connect_clicked(move |_| {
                    me.update.replace(State::Idle);
                    me.online.replace(Online::NotLooked);
                    me.redraw();
                });
                page.append(&more);
            }
            State::Done(v, false) => {
                page.append(&self.para(
                    ui,
                    &tr!(
                        t,
                        "shell-update-done",
                        version = koreink_update::for_people(&v)
                    ),
                ));
                // Start Again restarts the device, so the compositor, the adapter and the shell
                // all start in the new version (D100).
                let again = ui.button(&tr!(t, "shell-update-start-again"), true);
                again.set_sensitive(!self.restarting.get());
                let me = Rc::clone(self);
                again.connect_clicked(move |_| me.restart_device());
                page.append(&again);
            }
            State::Failed(p, problem, replacing) => {
                page.append(&self.para(ui, &problem_words(t, &problem)));
                let after = if replacing {
                    tr!(t, "shell-update-stopped-halfway")
                } else {
                    tr!(t, "shell-update-nothing-changed")
                };
                page.append(&self.para(ui, &after));
                if p.is_file() {
                    let again = ui.button(&tr!(t, "shell-update-try-again"), true);
                    let me = Rc::clone(self);
                    again.connect_clicked(move |_| {
                        me.check_update(&FileSource { path: p.clone() });
                    });
                    page.append(&again);
                }
                page.append(&self.choose_button(ui, &tr!(t, "shell-update-choose-other"), false));
            }
        }
    }

    /// Settings > Update Kore Ink > Update Channel (D97): Normal or Testing, with what Testing means.
    pub(super) fn update_channel_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        let now = update_site::channel();
        page.append(&self.title_row(ui, &tr!(t, "shell-update-channel")));
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        let mut first: Option<gtk4::CheckButton> = None;
        for c in Channel::ALL {
            let chosen = c == now;
            let note = match c {
                Channel::Normal => tr!(t, "shell-update-channel-normal-note"),
                Channel::Testing => tr!(t, "shell-update-channel-testing-note"),
            };
            let b = ui.choice(
                &Choice {
                    name: channel_name(t, c),
                    note,
                },
                chosen,
                first.as_ref(),
            );
            b.add_css_class("ki-row");
            first.get_or_insert_with(|| b.clone());
            let me = Rc::clone(self);
            b.connect_toggled(move |b| {
                if b.is_active() && !chosen {
                    if let Err(e) = update_site::save_channel(c) {
                        me.note.replace(Some(tr!(
                            me.text,
                            "shell-not-saved",
                            reason = e.to_string()
                        )));
                    }
                    // The Update page reads the lists again for the new channel.
                    me.forget_online();
                    me.redraw();
                }
            });
            panel.append(&b);
        }
        page.append(&panel);
        page.append(&self.para(ui, &tr!(t, "shell-update-channel-warning")));
    }

    /// The part of the page about the web site. True when it shows the page's main button.
    fn online_part(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, main_taken: bool) -> bool {
        let t = &self.text;
        if matches!(*self.online.borrow(), Online::NotLooked) {
            self.look_online();
        }
        let site = update_site::index_url()
            .map(|u| update_site::site_name(&u))
            .unwrap_or_default();
        page.append(&ui.heading(&tr!(t, "shell-update-site-heading", site = site.clone())));
        if update_site::channel() == update_site::Channel::Testing {
            page.append(&self.para(ui, &tr!(t, "shell-update-testing-on")));
        }
        let online = self.online.borrow().clone();
        let look_again = |main: bool| {
            let b = ui.button(&tr!(t, "shell-update-look-again"), main);
            let me = Rc::clone(self);
            b.connect_clicked(move |_| {
                me.look_online();
                me.redraw();
            });
            b
        };
        match online {
            Online::NotLooked | Online::Looking => {
                page.append(&ui.progress(&tr!(t, "shell-update-site-looking", site = site)));
                false
            }
            Online::Found(offers) if offers.is_empty() => {
                page.append(&self.para(ui, &tr!(t, "shell-update-site-none", site = site)));
                page.append(&look_again(false));
                false
            }
            Online::Found(offers) => {
                // Kore Ink and Kore Ink Reader are separate entries, each with its own Download.
                let mut main_used = main_taken;
                let short = battery_short();
                for update_site::Found { name, offer, at } in offers {
                    page.append(&self.offer_list(ui, &name, &offer));
                    let release = match offer {
                        Offer::Newer { release, .. } => release,
                        // A testing version kept after going back to Normal (D97).
                        Offer::Ahead { installed, newest } => {
                            page.append(&self.para(
                                ui,
                                &tr!(
                                    t,
                                    "shell-update-ahead",
                                    name = product_name(t, &name),
                                    installed = koreink_update::for_people(&installed),
                                    newest = koreink_update::for_people(&newest),
                                    site = site.clone()
                                ),
                            ));
                            continue;
                        }
                        Offer::Current(_) => continue,
                    };
                    let product = product_name(t, &name);
                    if let Some(now) = short {
                        if !main_used {
                            page.append(&self.charge_words(ui, now));
                            let b = ui.button(&tr!(t, "shell-update-charge-first"), true);
                            b.set_sensitive(false);
                            page.append(&b);
                        }
                    } else {
                        let b = ui.button(
                            &tr!(t, "shell-update-download-named", name = product),
                            !main_used,
                        );
                        let me = Rc::clone(self);
                        b.connect_clicked(move |_| me.download_update(release.clone(), at.clone()));
                        page.append(&b);
                    }
                    main_used = true;
                }
                if !main_used {
                    page.append(&self.para(ui, &tr!(t, "shell-update-all-current", site = site)));
                    page.append(&look_again(false));
                }
                main_used
            }
            Online::Downloading(release, progress) => {
                page.append(&self.offer_list(
                    ui,
                    &release.name,
                    &Offer::Newer {
                        installed: String::new(),
                        release: release.clone(),
                    },
                ));
                page.append(&ui.progress(&tr!(
                    t,
                    "shell-update-downloading",
                    percent = u32::from(progress.percent())
                )));
                let b = ui.button(&tr!(t, "shell-update-stop"), false);
                b.connect_clicked(move |_| progress.stop());
                page.append(&b);
                false
            }
            Online::Failed(f) => {
                page.append(&self.para(ui, &site_words(t, f, &site)));
                page.append(&look_again(false));
                false
            }
        }
    }

    /// One package's entry: its name as the heading, the version installed, and the new version
    /// and the download's size when there is one.
    fn offer_list(&self, ui: &Ui, name: &str, offer: &Offer) -> gtk4::Widget {
        let t = &self.text;
        let row =
            |label: &str, value: &str| -> gtk4::Widget { ui.row(label, value, false).upcast() };
        let rows = match offer {
            Offer::Current(now) | Offer::Ahead { installed: now, .. } => vec![
                row(
                    &tr!(t, "shell-update-installed"),
                    koreink_update::for_people(now),
                ),
                row(
                    &tr!(t, "shell-update-new-version"),
                    &tr!(t, "shell-update-none-newer"),
                ),
            ],
            Offer::Newer { release, installed } => {
                // Sizes under 1 MB show as 1 MB, as on the Dictionaries page.
                let mb = release.size.div_ceil(1024 * 1024).max(1);
                let mut rows = Vec::new();
                if !installed.is_empty() {
                    rows.push(row(
                        &tr!(t, "shell-update-installed"),
                        koreink_update::for_people(installed),
                    ));
                }
                rows.push(row(
                    &tr!(t, "shell-update-new-version"),
                    koreink_update::for_people(&release.version),
                ));
                rows.push(row(
                    &tr!(t, "shell-update-size"),
                    &tr!(t, "shell-settings-mb", size = mb),
                ));
                rows
            }
        };
        for r in &rows {
            r.set_can_target(false);
        }
        ui.list(vec![Group {
            heading: Some(product_name(t, name)),
            rows,
        }])
        .upcast()
    }

    pub(super) fn charge_words(&self, ui: &Ui, now: u8) -> gtk4::Label {
        let rule = super::system_page::rule();
        self.para(
            ui,
            &tr!(
                self.text,
                "shell-update-charge-words",
                needs = u32::from(rule.min),
                charging = u32::from(rule.min_charging),
                now = u32::from(now)
            ),
        )
    }

    fn ready_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, path: &Path, plan: &Plan) {
        let t = &self.text;
        page.append(&self.file_line(ui, path));
        page.append(&self.plan_list(ui, plan));
        // Room to unpack and install: three times the packages' size.
        let short_of_space = root_free().is_some_and(|free| free < plan.bytes().saturating_mul(3));
        let short_of_charge = battery_short();
        if short_of_space {
            page.append(&self.para(ui, &problem_words(t, &Problem::NoSpace)));
        } else if let Some(now) = short_of_charge {
            page.append(&self.charge_words(ui, now));
            let b = ui.button(&tr!(t, "shell-update-charge-first"), true);
            b.set_sensitive(false);
            page.append(&b);
        } else {
            page.append(&self.para(ui, &tr!(t, "shell-update-before")));
            let b = ui.button(&tr!(t, "shell-update-install"), true);
            let me = Rc::clone(self);
            let path = path.to_path_buf();
            let plan = plan.clone();
            b.connect_clicked(move |_| me.install_update(path.clone(), plan.clone()));
            page.append(&b);
        }
        page.append(&self.choose_button(ui, &tr!(t, "shell-update-choose-other"), false));
    }

    /// The update's version, and each package with the version it replaces.
    fn plan_list(&self, ui: &Ui, plan: &Plan) -> gtk4::Widget {
        let t = &self.text;
        let mut rows: Vec<gtk4::Widget> = vec![
            ui.row(
                &tr!(t, "shell-update-version"),
                koreink_update::for_people(&plan.version),
                false,
            )
            .upcast(),
        ];
        for s in &plan.steps {
            rows.push(
                ui.row(
                    &s.name,
                    &tr!(
                        t,
                        "shell-update-from-to",
                        from = koreink_update::for_people(&s.from),
                        to = koreink_update::for_people(&s.to)
                    ),
                    false,
                )
                .upcast(),
            );
        }
        for r in &rows {
            r.set_can_target(false);
        }
        ui.list(vec![Group {
            heading: Some(tr!(t, "shell-update-replaces")),
            rows,
        }])
        .upcast()
    }

    fn file_line(&self, ui: &Ui, p: &Path) -> gtk4::Label {
        let shown = if update_site::downloaded(p) {
            let site = update_site::index_url()
                .map(|u| update_site::site_name(&u))
                .unwrap_or_default();
            tr!(self.text, "shell-update-from-site", site = site)
        } else {
            super::shown_path(p)
        };
        let line = ui.text_label(&shown);
        line.set_ellipsize(gtk4::pango::EllipsizeMode::Start);
        line
    }

    fn choose_button(self: &Rc<Self>, ui: &Ui, label: &str, main: bool) -> gtk4::Button {
        let b = ui.button(label, main);
        let me = Rc::clone(self);
        b.connect_clicked(move |_| {
            me.update.replace(State::Idle);
            me.open(Screen::Pick {
                dir: None,
                page: 1,
                purpose: PickFor::Update,
            });
        });
        b
    }
}

/// The battery's level when it is too low to install, or `None` when there is enough or no
/// battery at all.
pub(super) fn battery_short() -> Option<u8> {
    super::system_page::battery_short()
}

/// Free space where packages are installed.
fn root_free() -> Option<u64> {
    let info = gio::File::for_path("/")
        .query_filesystem_info("filesystem::free", gio::Cancellable::NONE)
        .ok()?;
    Some(info.attribute_uint64("filesystem::free"))
}

/// A folder for the signature check that only this user can open.
fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(std::env::temp_dir)
}

/// Kore Ink Reader's package, whose updates are their own entry (D90).
const READER: &str = "koreink-reader"; // text-check: not for people (a package name)

/// An update channel's name for people (D97).
pub(super) fn channel_name(t: &Text, c: Channel) -> String {
    match c {
        Channel::Normal => tr!(t, "shell-update-channel-normal"),
        Channel::Testing => tr!(t, "shell-update-channel-testing"),
    }
}

/// A package's name for people: Kore Ink, Kore Ink Reader, or the package's own name.
fn product_name(t: &Text, package: &str) -> String {
    match package {
        koreink_update::MAIN_PACKAGE => tr!(t, "shell-update-product-koreink"),
        READER => tr!(t, "shell-update-product-reader"),
        other => other.to_owned(),
    }
}

/// Why the site's list or update could not be had, in words.
fn site_words(t: &Text, f: Failed, site: &str) -> String {
    let site = site.to_owned();
    match f {
        Failed::Offline => tr!(t, "shell-update-site-offline", site = site),
        Failed::NotAList => tr!(t, "shell-update-site-not-a-list", site = site),
        Failed::NotSigned => tr!(t, "shell-update-site-not-signed", site = site),
        Failed::NoChecker => tr!(t, "shell-update-no-checker"),
        Failed::NotTheFile => tr!(t, "shell-update-site-damaged"),
        Failed::Write => tr!(t, "shell-update-site-write"),
        Failed::Stopped => tr!(t, "shell-update-site-stopped"),
    }
}

/// Why an update was not installed, in words.
pub(super) fn problem_words(t: &Text, p: &Problem) -> String {
    match p {
        Problem::Unreadable => tr!(t, "shell-update-unreadable"),
        Problem::TooLarge => tr!(t, "shell-update-too-large"),
        Problem::NotAnUpdate => tr!(t, "shell-update-not-an-update"),
        Problem::Damaged => tr!(t, "shell-update-damaged"),
        Problem::NotSigned => tr!(t, "shell-update-not-signed"),
        Problem::NoChecker => tr!(t, "shell-update-no-checker"),
        Problem::WrongSystem => tr!(t, "shell-update-wrong-system"),
        Problem::NothingNew => tr!(t, "shell-update-nothing-new"),
        Problem::Older(name) => tr!(t, "shell-update-older", name = name.clone()),
        Problem::NoSpace => tr!(t, "shell-update-no-space"),
        Problem::NotAllowed => tr!(t, "shell-update-not-allowed"),
        Problem::Busy => tr!(t, "shell-update-busy"),
        Problem::InstallFailed => tr!(t, "shell-update-install-failed"),
        Problem::PackageFailed {
            package: Some(package),
            why,
        } => tr!(
            t,
            "shell-update-package-failed",
            package = package.clone(),
            why = why.clone()
        ),
        Problem::PackageFailed { package: None, why } => {
            tr!(t, "shell-update-install-failed-why", why = why.clone())
        }
        Problem::LowBattery(needs) => {
            tr!(t, "shell-system-low-battery", needs = u32::from(*needs))
        }
        Problem::Offline => tr!(t, "shell-system-offline"),
        Problem::Cancelled => tr!(t, "shell-system-cancelled"),
    }
}
