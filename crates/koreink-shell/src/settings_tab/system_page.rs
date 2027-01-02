// SPDX-License-Identifier: MIT OR Apache-2.0
//! System updates on Settings > About > Update Kore Ink (docs/04 "System updates", D111): look for
//! newer packages of the whole system, then download and install them through polkit and the root
//! helper (`koreink-update system`). While files are replaced, the page fills the screen with plain
//! words, the percentage and "Keep it plugged in", drawn before anything is replaced.
//!
//! The helper finishes an update that a power cut stopped, from the packages already on the
//! device. When the page finds one, it offers to finish it.

use std::path::Path;
use std::rc::Rc;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use gtk4::gio;
use gtk4::prelude::*;
use koreink_text::{Text, tr};
use koreink_update::system::{self, Change, Journal, Rule};
use koreink_update::{Problem, Said, Stage};

use super::SettingsTab;
use crate::ui::{Group, Ui};

/// Rows of packages shown before "and N more".
const SHOWN: usize = 4;

/// Where a whole-system update is.
#[derive(Debug, Clone, Default)]
pub(super) enum Whole {
    /// Not looked for since the page opened.
    #[default]
    NotLooked,
    /// The helper reads the package lists again.
    Looking,
    /// What an upgrade would change; empty when the system is up to date.
    Found(Vec<Change>),
    /// Downloading, waiting, installing or finishing, as the helper says.
    Working(Arc<Mutex<Run>>),
    /// Done: how many packages changed.
    Done(String),
    /// Stopped; true when files were already being replaced.
    Failed(Problem, bool),
}

/// What the helper last said while working.
#[derive(Debug, Default)]
pub(super) struct Run {
    stage: Option<Stage>,
    percent: u8,
    /// Sends the answer to "ready": go on, or stop with the download kept.
    go: Option<mpsc::Sender<bool>>,
}

/// The battery rule, as the device's data files set it.
pub(super) fn rule() -> Rule {
    Rule::read(Path::new("/"))
}

/// The battery's level when it is too low to update, with the rule, or `None` when there is
/// enough or no battery at all.
pub(super) fn battery_short() -> Option<u8> {
    let b = crate::power::battery(&crate::power::supply_dir())?;
    rule()
        .short(system::Charge {
            percent: b.percent,
            charging: b.charging,
        })
        .map(|_| b.percent)
}

/// An update that the power, or anything else, stopped before it finished.
fn stopped() -> bool {
    !matches!(Journal::read(Path::new(system::JOURNAL)), Ok(None))
}

impl SettingsTab {
    /// True while files of the whole system are being replaced: the page fills the screen.
    pub(super) fn whole_replacing(&self) -> bool {
        match &*self.whole.borrow() {
            Whole::Working(run) => run.lock().is_ok_and(|r| {
                matches!(
                    r.stage,
                    Some(Stage::Ready | Stage::Installing | Stage::Finishing)
                )
            }),
            _ => false,
        }
    }

    /// True while the helper is working on a system update.
    pub(super) fn whole_working(&self) -> bool {
        matches!(&*self.whole.borrow(), Whole::Working(_))
    }

    /// The page opens: look again, unless an update is working.
    pub(super) fn forget_whole(&self) {
        if !self.whole_working() {
            self.whole.replace(Whole::NotLooked);
        }
    }

    fn look_whole(self: &Rc<Self>) {
        self.whole.replace(Whole::Looking);
        self.redraw();
        let me = Rc::clone(self);
        gtk4::glib::MainContext::default().spawn_local(async move {
            let got = gio::spawn_blocking(|| {
                let mut changes = Vec::new();
                let got = koreink_update::run_system("look", |s| {
                    if let Said::Change(c) = s {
                        changes.push(c.clone());
                    }
                    false
                });
                got.map(|_| changes)
            })
            .await
            .unwrap_or(Err(Problem::InstallFailed));
            me.whole.replace(match got {
                Ok(changes) => Whole::Found(changes),
                Err(p) => Whole::Failed(p, false),
            });
            me.redraw();
        });
    }

    /// Run the helper's `system install` or `system resume`.
    fn run_whole(self: &Rc<Self>, what: &'static str) {
        if battery_short().is_some() {
            self.redraw();
            return;
        }
        let (tx, rx) = mpsc::channel();
        let run = Arc::new(Mutex::new(Run {
            go: Some(tx),
            ..Run::default()
        }));
        self.whole.replace(Whole::Working(Arc::clone(&run)));
        self.tell_updating(true);
        self.redraw();
        // The words follow the helper at most every 2 seconds (docs/08), only while it works.
        let me = Rc::clone(self);
        let mut drawn = (None, 0u8);
        gtk4::glib::timeout_add_seconds_local(2, move || {
            let Whole::Working(run) = &*me.whole.borrow() else {
                return gtk4::glib::ControlFlow::Break;
            };
            let Ok(mut r) = run.lock() else {
                return gtk4::glib::ControlFlow::Break;
            };
            if r.stage == Some(Stage::Ready) {
                // Installing goes on in the background, whatever page shows (the owner, 2.0.1).
                if let Some(go) = r.go.take() {
                    let _ = go.send(battery_short().is_none());
                }
            }
            let now = (r.stage, r.percent);
            drop(r);
            if now != drawn {
                drawn = now;
                gtk4::glib::idle_add_local_once({
                    let me = Rc::clone(&me);
                    move || me.redraw()
                });
            }
            gtk4::glib::ControlFlow::Continue
        });
        let me = Rc::clone(self);
        gtk4::glib::MainContext::default().spawn_local(async move {
            let shared = Arc::clone(&run);
            let (got, replacing) = gio::spawn_blocking(move || {
                let mut replacing = false;
                let got = koreink_update::run_system(what, |s| {
                    let Ok(mut r) = shared.lock() else {
                        return false;
                    };
                    match s {
                        Said::Stage(st) => {
                            r.stage = Some(*st);
                            r.percent = 0;
                            replacing |= matches!(st, Stage::Installing | Stage::Finishing);
                        }
                        Said::Progress(n) => r.percent = *n,
                        _ => {}
                    }
                    if *s == Said::Stage(Stage::Ready) {
                        drop(r);
                        return rx.recv().unwrap_or(false);
                    }
                    true
                });
                (got, replacing)
            })
            .await
            .unwrap_or((Err(Problem::InstallFailed), true));
            me.whole.replace(match got.clone() {
                Ok(n) => Whole::Done(n),
                Err(p) => Whole::Failed(p, replacing),
            });
            me.tell_updating(false);
            me.redraw();
            // The person may be anywhere by now: a notification says how it ended.
            if what != "look" {
                me.tell_whole_ended(got);
            }
        });
    }

    /// A system update ended while the person may be on another page: done, with Restart, or
    /// why it stopped.
    fn tell_whole_ended(self: &Rc<Self>, got: Result<String, Problem>) {
        let t = &self.text;
        match got {
            Ok(n) => {
                let n: u32 = n.parse().unwrap_or(0);
                if n == 0 {
                    return;
                }
                let me = Rc::clone(self);
                crate::notify::own_ask(
                    &tr!(t, "shell-system-done-title"),
                    &tr!(t, "shell-system-done", count = n),
                    vec![(
                        "restart".to_owned(), // text-check: not for people (a key)
                        tr!(t, "shell-update-start-again"),
                    )],
                    Rc::new(move |_| me.restart_device()),
                );
            }
            Err(Problem::Cancelled | Problem::NothingNew) => {}
            Err(p) => crate::notify::own(
                &tr!(t, "shell-system-stopped-title"),
                &whole_problem_words(t, &p),
            ),
        }
    }

    /// How far installing is, while files are replaced. The person may leave the page.
    pub(super) fn whole_full_page(&self, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        let (stage, percent) = match &*self.whole.borrow() {
            Whole::Working(run) => run
                .lock()
                .map(|r| (r.stage, r.percent))
                .unwrap_or((None, 0)),
            _ => (None, 0),
        };
        let title = ui.text_label(&tr!(t, "shell-system-installing-title"));
        title.add_css_class("ki-big-title");
        title.set_accessible_role(gtk4::AccessibleRole::Heading);
        page.append(&title);
        let words = if stage == Some(Stage::Finishing) {
            tr!(
                t,
                "shell-system-finishing-percent",
                percent = u32::from(percent)
            )
        } else {
            tr!(
                t,
                "shell-system-installing-percent",
                percent = u32::from(percent)
            )
        };
        let shown = ui.progress(&words);
        shown.add_css_class("ki-stat-number");
        page.append(&shown);
        page.append(&self.para(ui, &tr!(t, "shell-system-keep-plugged-in")));
    }

    /// The System Updates part of the Update page. True when it shows the page's main button.
    pub(super) fn whole_part(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) -> bool {
        let t = &self.text;
        page.append(&ui.heading(&tr!(t, "shell-system-heading")));
        let state = self.whole.borrow().clone();
        if matches!(state, Whole::NotLooked | Whole::Found(_)) && stopped() {
            page.append(&self.para(ui, &tr!(t, "shell-system-stopped")));
            self.whole_button(ui, page, tr!(t, "shell-system-finish"), "resume");
            return true;
        }
        match state {
            Whole::NotLooked => {
                page.append(&self.para(ui, &tr!(t, "shell-system-words")));
                let b = ui.button(&tr!(t, "shell-system-look"), false);
                let me = Rc::clone(self);
                b.connect_clicked(move |_| me.look_whole());
                page.append(&b);
                false
            }
            Whole::Looking => {
                page.append(&ui.progress(&tr!(t, "shell-system-looking")));
                false
            }
            Whole::Found(changes) if changes.is_empty() => {
                page.append(&self.para(ui, &tr!(t, "shell-system-up-to-date")));
                false
            }
            Whole::Found(changes) => {
                page.append(&self.changes_list(ui, &changes));
                page.append(&self.para(ui, &tr!(t, "shell-system-before")));
                self.whole_button(ui, page, tr!(t, "shell-system-install"), "install");
                true
            }
            Whole::Working(run) => {
                let (stage, percent) = run
                    .lock()
                    .map(|r| (r.stage, r.percent))
                    .unwrap_or((None, 0));
                let words = match stage {
                    Some(Stage::Downloading) => {
                        tr!(t, "shell-system-downloading", percent = u32::from(percent))
                    }
                    _ => tr!(t, "shell-system-looking"),
                };
                page.append(&ui.progress(&words));
                false
            }
            Whole::Done(n) => {
                let n: u32 = n.parse().unwrap_or(0);
                page.append(&self.para(ui, &tr!(t, "shell-system-done", count = n)));
                let again = ui.button(&tr!(t, "shell-update-start-again"), true);
                // Start Again restarts the device, as after a Kore Ink update (D100): the
                // system's own services were replaced too (2.0.1 restarted only the shell).
                again.set_sensitive(!self.restarting.get());
                let me = Rc::clone(self);
                again.connect_clicked(move |_| me.restart_device());
                page.append(&again);
                true
            }
            Whole::Failed(problem, replacing) => {
                page.append(&self.para(ui, &whole_problem_words(t, &problem)));
                if replacing {
                    page.append(&self.para(ui, &tr!(t, "shell-system-stopped")));
                    self.whole_button(ui, page, tr!(t, "shell-system-finish"), "resume");
                    true
                } else {
                    if !matches!(problem, Problem::LowBattery(_) | Problem::NothingNew) {
                        page.append(&self.para(ui, &tr!(t, "shell-update-nothing-changed")));
                    }
                    let b = ui.button(&tr!(t, "shell-update-look-again"), false);
                    let me = Rc::clone(self);
                    b.connect_clicked(move |_| me.look_whole());
                    page.append(&b);
                    false
                }
            }
        }
    }

    /// The main button that installs or finishes, or Charge First when the battery is low.
    fn whole_button(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, label: String, what: &'static str) {
        let t = &self.text;
        if let Some(now) = battery_short() {
            page.append(&self.charge_words(ui, now));
            let b = ui.button(&tr!(t, "shell-update-charge-first"), true);
            b.set_sensitive(false);
            page.append(&b);
            return;
        }
        let b = ui.button(&label, true);
        let me = Rc::clone(self);
        b.connect_clicked(move |_| me.run_whole(what));
        page.append(&b);
    }

    /// The packages an upgrade changes: the first few, then how many more.
    fn changes_list(&self, ui: &Ui, changes: &[Change]) -> gtk4::Widget {
        let t = &self.text;
        let mut rows: Vec<gtk4::Widget> = changes
            .iter()
            .take(SHOWN)
            .map(|c| {
                let value = match &c.from {
                    Some(from) => tr!(
                        t,
                        "shell-update-from-to",
                        from = from.clone(),
                        to = c.to.clone()
                    ),
                    None => tr!(t, "shell-system-new-package", version = c.to.clone()),
                };
                ui.row(&c.name, &value, false).upcast()
            })
            .collect();
        if changes.len() > SHOWN {
            let more = u32::try_from(changes.len() - SHOWN).unwrap_or(u32::MAX);
            rows.push(
                ui.row(&tr!(t, "shell-system-more", count = more), "", false)
                    .upcast(),
            );
        }
        for r in &rows {
            r.set_can_target(false);
        }
        ui.list(vec![Group {
            heading: Some(tr!(
                t,
                "shell-system-count",
                count = u32::try_from(changes.len()).unwrap_or(u32::MAX)
            )),
            rows,
        }])
        .upcast()
    }
}

/// Why a system update did not happen, in words.
fn whole_problem_words(t: &Text, p: &Problem) -> String {
    match p {
        Problem::Offline => tr!(t, "shell-system-offline"),
        Problem::NothingNew => tr!(t, "shell-system-up-to-date"),
        Problem::Cancelled => tr!(t, "shell-system-cancelled"),
        Problem::LowBattery(needs) => tr!(t, "shell-system-low-battery", needs = u32::from(*needs)),
        other => super::update_page::problem_words(t, other),
    }
}
