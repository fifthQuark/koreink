// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > About > Update Kore Ink (D82, docs/04 "System updates"): choose an update file,
//! see what it would replace, and install it through polkit and the root helper
//! (`koreink-update`). The checks are in the `koreink_update` crate; this page shows them.
//!
//! Where the file comes from is a `koreink_update::Source`. Today the person picks a file; a
//! later web address source hands the same kind of file to the same page.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk4::gio;
use gtk4::prelude::*;
use koreink_text::{Text, tr};
use koreink_update::{FileSource, Plan, Problem, Said, Stage};

use super::{PickFor, Screen, SettingsTab};
use crate::ui::{Group, Ui};

/// Battery needed to install: 40%, or 20% while charging (docs/04).
const NEEDS: u8 = 40;
const NEEDS_CHARGING: u8 = 20;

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
    /// Installed: this version.
    Done(String),
    /// Installing stopped; true when packages were already being replaced.
    Failed(PathBuf, Problem, bool),
}

impl SettingsTab {
    /// `f` is told true while an update installs and false after, so the device does not sleep
    /// halfway (docs/04: closing waits for a running system update).
    pub fn on_updating(&self, f: Rc<dyn Fn(bool)>) {
        self.updating.replace(Some(f));
    }

    fn tell_updating(&self, on: bool) {
        let f = self.updating.borrow().clone();
        if let Some(f) = f {
            f(on);
        }
    }

    /// True while an update installs.
    pub fn installing_update(&self) -> bool {
        matches!(*self.update.borrow(), State::Installing(_))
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
            me.update.replace(match got {
                Ok(v) => State::Done(v),
                Err(p) => State::Failed(path, p, replacing),
            });
            me.tell_updating(false);
            me.redraw();
        });
    }

    pub(super) fn update_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        let title = self.title_row(ui, &tr!(t, "shell-update-title"));
        let state = self.update.borrow().clone();
        if matches!(state, State::Installing(_)) {
            // Nothing leaves this page while files are replaced.
            if let Some(back) = title.first_child() {
                back.set_sensitive(false);
            }
        }
        page.append(&title);
        match state {
            State::Idle => {
                page.append(&self.para(ui, &tr!(t, "shell-update-words")));
                page.append(&self.choose_button(ui, &tr!(t, "shell-update-choose"), true));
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
            State::Done(v) => {
                page.append(&self.para(ui, &tr!(t, "shell-update-done", version = v)));
                let again = ui.button(&tr!(t, "shell-update-start-again"), true);
                let me = Rc::clone(self);
                again.connect_clicked(move |_| {
                    let e = crate::shell::start_again();
                    me.note.replace(Some(tr!(
                        me.text,
                        "shell-not-saved",
                        reason = e.to_string()
                    )));
                    me.redraw();
                });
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
            page.append(&self.para(
                ui,
                &tr!(
                    t,
                    "shell-update-charge-words",
                    needs = u32::from(NEEDS),
                    charging = u32::from(NEEDS_CHARGING),
                    now = u32::from(now)
                ),
            ));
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
            ui.row(&tr!(t, "shell-update-version"), &plan.version, false)
                .upcast(),
        ];
        for s in &plan.steps {
            rows.push(
                ui.row(
                    &s.name,
                    &tr!(
                        t,
                        "shell-update-from-to",
                        from = s.from.clone(),
                        to = s.to.clone()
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
        let line = ui.text_label(&super::shown_path(p));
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
fn battery_short() -> Option<u8> {
    let b = crate::power::battery(&crate::power::supply_dir())?;
    let needs = if b.charging { NEEDS_CHARGING } else { NEEDS };
    (b.percent < needs).then_some(b.percent)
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

/// Why an update was not installed, in words.
fn problem_words(t: &Text, p: &Problem) -> String {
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
    }
}
