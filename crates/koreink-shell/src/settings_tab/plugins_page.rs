// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Plugins (docs/12, "Installing a plugin"; D84): the plugins that are installed, what
//! each one says it does and reaches, removing one the person installed, and installing one
//! from a file. A plugin is a program, so the page says so before anything is installed, and
//! says when the plugin is not kept apart from the person's files. The unpacking and checks are
//! in `koreink_plugin::install`.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gio, glib};
use koreink_plugin::install::{self, InstallError, Unpacked};
use koreink_plugin::manifest::{Ability, Manifest, Problem};
use koreink_plugin::runner::Sandbox;
use koreink_text::{Text, tr};

use super::{PickFor, Screen, SettingsTab};
use crate::plugin_repo::{self, Failed, Index, Listed};
use crate::ui::{Group, Ui};

/// A plugin source's list, as read so far.
#[derive(Debug, Clone)]
pub(super) enum ListState {
    /// Being read.
    Reading,
    /// Read.
    Got(Index),
    /// It could not be read.
    Failed(Failed),
    /// A plugin on it is being downloaded: its id.
    Downloading(Index, String),
}

/// Where installing a plugin from a file stands.
#[derive(Debug, Default)]
pub(super) enum State {
    /// Nothing chosen.
    #[default]
    Idle,
    /// Unpacking and checking the file.
    Checking(PathBuf),
    /// Checked: what it is, unpacked in `work`, waiting for Install.
    Ready {
        file: PathBuf,
        work: PathBuf,
        unpacked: Box<Unpacked>,
    },
    /// It cannot be installed.
    Refused(PathBuf, InstallError),
    /// Installed: its name.
    Done(String),
}

/// An installed plugin.
#[derive(Debug, Clone)]
pub(super) struct Installed {
    pub manifest: Manifest,
    pub folder: PathBuf,
    /// In the person's own plugins folder, so it can be removed here.
    pub own: bool,
}

/// Every installed plugin, the first of each id in the folders' order (as the shell runs
/// them), sorted by name.
pub(super) fn installed() -> Vec<Installed> {
    let own_dir = crate::sources::own_plugin_dir();
    let mut out: Vec<Installed> = Vec::new();
    for dir in crate::sources::all_plugin_dirs() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut folders: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| !file_name(p).starts_with('.'))
            .collect();
        folders.sort();
        for folder in folders {
            let Ok(text) = std::fs::read_to_string(folder.join("plugin.toml")) else {
                continue;
            };
            let Ok(m) = Manifest::parse(&text) else {
                continue;
            };
            if out.iter().any(|i| i.manifest.id == m.id) {
                continue;
            }
            let own = own_dir.as_deref().is_some_and(|d| folder.starts_with(d));
            out.push(Installed {
                manifest: m,
                folder,
                own,
            });
        }
    }
    out.sort_by_key(|i| glib::CollationKey::from(i.manifest.name.english.as_str()));
    out
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

impl SettingsTab {
    fn langs(&self) -> Vec<String> {
        vec![self.text.language().to_string()]
    }

    pub(super) fn plugin_name(&self, m: &Manifest) -> String {
        let langs = self.langs();
        let l: Vec<&str> = langs.iter().map(String::as_str).collect();
        m.name.get(&l).to_owned()
    }

    /// The words on the Plugins row in Settings.
    pub(super) fn plugins_words(&self) -> String {
        let n = installed().len();
        tr!(self.text, "shell-plugins-count", count = n)
    }

    /// Settings > Plugins.
    pub(super) fn plugins_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, height: i32) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-plugins-title")));
        let mut parts: Vec<gtk4::Widget> = Vec::new();
        if crate::recovery::safe().is_some() {
            parts.push(self.para(ui, &tr!(t, "shell-safe-plugins")).upcast());
        }
        let all = installed();
        if all.is_empty() {
            parts.push(self.para(ui, &tr!(t, "shell-plugins-none")).upcast());
        } else {
            let mut rows: Vec<gtk4::Widget> = Vec::new();
            for p in all {
                let value = if p.own {
                    tr!(t, "shell-plugins-yours")
                } else {
                    tr!(t, "shell-plugins-built-in")
                };
                let b = ui.row(&self.plugin_name(&p.manifest), &value, true);
                self.opens(&b, Screen::Plugin { id: p.manifest.id });
                rows.push(b.upcast());
            }
            parts.push(
                ui.list(vec![Group {
                    heading: None,
                    rows,
                }])
                .upcast(),
            );
        }
        // Plugins to download, from the owner's own sources (D86).
        let n = plugin_repo::sources().len();
        let sources = ui.row(
            &tr!(t, "shell-plugins-sources"),
            &tr!(t, "shell-plugins-sources-count", count = n),
            true,
        );
        self.opens(&sources, Screen::PluginSources);
        parts.push(
            ui.list(vec![Group {
                heading: None,
                rows: vec![sources.upcast()],
            }])
            .upcast(),
        );
        let add = ui.button(&tr!(t, "shell-plugins-install"), true);
        let me = Rc::clone(self);
        add.connect_clicked(move |_| me.choose_plugin_file());
        parts.push(add.upcast());
        parts.push(self.para(ui, &tr!(t, "shell-plugins-about")).upcast());
        let me = Rc::clone(self);
        let go: Rc<dyn Fn(u32)> = Rc::new(move |n| {
            me.sub_page.set(n);
            me.redraw();
        });
        self.paged(ui, page, parts, height, &self.sub_page, go);
    }

    fn choose_plugin_file(self: &Rc<Self>) {
        self.forget_install();
        self.open(Screen::Pick {
            dir: None,
            page: 1,
            purpose: PickFor::Plugin,
        });
    }

    /// Throw away a package unpacked but not installed.
    fn forget_install(&self) {
        if let State::Ready { work, .. } = self.plugins.replace(State::Idle) {
            let _ = std::fs::remove_dir_all(work);
        }
    }

    /// One installed plugin: what it is, what it says it does and reaches, and Remove.
    pub(super) fn plugin_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, id: &str, height: i32) {
        let t = &self.text;
        let Some(p) = installed().into_iter().find(|p| p.manifest.id == id) else {
            page.append(&self.title_row(ui, &tr!(t, "shell-plugins-title")));
            page.append(&self.para(ui, &tr!(t, "shell-plugins-gone")));
            return;
        };
        page.append(&self.title_row(ui, &self.plugin_name(&p.manifest)));
        let mut parts = self.plugin_facts(ui, &p.manifest);
        let place = if p.own {
            tr!(t, "shell-plugins-yours")
        } else {
            tr!(t, "shell-plugins-built-in")
        };
        let where_row = ui.row(&tr!(t, "shell-plugins-installed"), &place, false);
        where_row.set_can_target(false);
        let mut rows: Vec<gtk4::Widget> = vec![where_row.upcast()];
        if let Some(v) = &p.manifest.version {
            let row = ui.row(&tr!(t, "shell-plugins-version"), v, false);
            row.set_can_target(false);
            rows.push(row.upcast());
        }
        parts.insert(
            0,
            ui.list(vec![Group {
                heading: None,
                rows,
            }])
            .upcast(),
        );
        if p.own {
            // A newer copy comes from a file or a folder like the first one, or from a plugin
            // source's list, where it shows Update (D93).
            let update = ui.button(&tr!(t, "shell-plugins-update-from-file"), false);
            let me = Rc::clone(self);
            update.connect_clicked(move |_| me.choose_plugin_file());
            parts.push(update.upcast());
            let remove = ui.button(&tr!(t, "shell-plugins-remove"), false);
            self.opens(&remove, Screen::PluginRemove { id: id.to_owned() });
            parts.push(remove.upcast());
        } else {
            parts.push(
                self.para(ui, &tr!(t, "shell-plugins-built-in-words"))
                    .upcast(),
            );
        }
        let me = Rc::clone(self);
        let go: Rc<dyn Fn(u32)> = Rc::new(move |n| {
            me.sub_page.set(n);
            me.redraw();
        });
        self.paged(ui, page, parts, height, &self.sub_page, go);
    }

    /// Asking before removing a plugin the person installed.
    pub(super) fn plugin_remove_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, id: &str) {
        let t = &self.text;
        let Some(p) = installed()
            .into_iter()
            .find(|p| p.manifest.id == id && p.own)
        else {
            self.back();
            return;
        };
        let name = self.plugin_name(&p.manifest);
        page.append(&self.title_row(
            ui,
            &tr!(t, "shell-plugins-remove-title", name = name.clone()),
        ));
        page.append(&self.para(ui, &tr!(t, "shell-plugins-remove-words")));
        let buttons = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
        buttons.set_homogeneous(true);
        let cancel = ui.button(&tr!(t, "shell-library-cancel"), false);
        let remove = ui.button(&tr!(t, "shell-plugins-remove"), true);
        let me = Rc::clone(self);
        cancel.connect_clicked(move |_| me.back());
        let me = Rc::clone(self);
        remove.connect_clicked(move |_| {
            let said = match install::remove(&p.folder) {
                Ok(()) => tr!(me.text, "shell-plugins-removed", name = name.clone()),
                Err(e) => tr!(me.text, "shell-not-saved", reason = e.to_string()),
            };
            me.note.replace(Some(said));
            me.stack
                .borrow_mut()
                .retain(|s| !matches!(s, Screen::Plugin { .. } | Screen::PluginRemove { .. }));
            me.sub_page.set(1);
            me.redraw();
        });
        buttons.append(&cancel);
        buttons.append(&remove);
        page.append(&buttons);
    }

    /// A file was chosen in the picker: unpack and check it.
    pub(super) fn plugin_chosen(self: &Rc<Self>, file: PathBuf) {
        self.stack
            .borrow_mut()
            .retain(|s| !matches!(s, Screen::Pick { .. }));
        self.stack.borrow_mut().push(Screen::PluginInstall);
        self.forget_install();
        self.plugins.replace(State::Checking(file.clone()));
        self.redraw();
        let Some(work_root) = install_work_dir() else {
            self.plugins
                .replace(State::Refused(file, InstallError::Unreadable));
            self.redraw();
            return;
        };
        let me = Rc::clone(self);
        glib::MainContext::default().spawn_local(async move {
            let f = file.clone();
            let work = work_root.join(format!("{}-{}", std::process::id(), glib::monotonic_time()));
            let w = work.clone();
            let got = gio::spawn_blocking(move || install::unpack(&f, &w))
                .await
                .unwrap_or(Err(InstallError::Unreadable));
            let waiting = matches!(&*me.plugins.borrow(), State::Checking(p) if *p == file);
            if !waiting {
                let _ = std::fs::remove_dir_all(&work);
                return;
            }
            me.plugins.replace(match got {
                Ok(unpacked) => State::Ready {
                    file,
                    work,
                    unpacked: Box::new(unpacked),
                },
                Err(e) => {
                    let _ = std::fs::remove_dir_all(&work);
                    State::Refused(file, e)
                }
            });
            me.redraw();
        });
    }

    /// Installing from a file: checking, what it is with Install, or why it cannot be.
    pub(super) fn plugin_install_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, height: i32) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-plugins-install")));
        let mut parts: Vec<gtk4::Widget> = Vec::new();
        let state = std::mem::take(&mut *self.plugins.borrow_mut());
        match &state {
            State::Idle => {
                parts.push(self.choose_other(ui, true).upcast());
            }
            State::Checking(f) => {
                parts.push(self.file_words(ui, f).upcast());
                parts.push(self.para(ui, &tr!(t, "shell-plugins-checking")).upcast());
            }
            State::Refused(f, e) => {
                parts.push(self.file_words(ui, f).upcast());
                parts.push(self.para(ui, &refused_words(t, e)).upcast());
                parts.push(self.choose_other(ui, true).upcast());
            }
            State::Done(name) => {
                parts.push(
                    self.para(
                        ui,
                        &tr!(t, "shell-plugins-installed-now", name = name.clone()),
                    )
                    .upcast(),
                );
            }
            State::Ready { file, unpacked, .. } => {
                parts.push(self.file_words(ui, file).upcast());
                let m = &unpacked.manifest;
                let name = self.plugin_name(m);
                parts.push(
                    self.para(ui, &tr!(t, "shell-plugins-ready", name = name.clone()))
                        .upcast(),
                );
                parts.extend(self.plugin_facts(ui, m));
                if let Some(same) = installed().into_iter().find(|p| p.manifest.id == m.id) {
                    let words = match (same.own, &same.manifest.version, &m.version) {
                        (true, Some(old), Some(new)) if old != new => tr!(
                            t,
                            "shell-plugins-updates",
                            old = old.clone(),
                            new = new.clone()
                        ),
                        (true, _, _) => tr!(t, "shell-plugins-replaces"),
                        (false, _, _) => tr!(t, "shell-plugins-replaces-built-in"),
                    };
                    parts.push(self.para(ui, &words).upcast());
                }
                let warn = self.para(ui, &tr!(t, "shell-plugins-warning"));
                warn.add_css_class("ki-heading");
                parts.push(warn.upcast());
                let buttons =
                    gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
                buttons.set_homogeneous(true);
                let cancel = ui.button(&tr!(t, "shell-library-cancel"), false);
                let go = ui.button(&tr!(t, "shell-plugins-install-button"), true);
                let me = Rc::clone(self);
                cancel.connect_clicked(move |_| {
                    me.forget_install();
                    me.back();
                });
                let me = Rc::clone(self);
                go.connect_clicked(move |_| me.install_now());
                buttons.append(&cancel);
                buttons.append(&go);
                parts.push(buttons.upcast());
            }
        }
        self.plugins.replace(state);
        let me = Rc::clone(self);
        let go: Rc<dyn Fn(u32)> = Rc::new(move |n| {
            me.sub_page.set(n);
            me.redraw();
        });
        self.paged(ui, page, parts, height, &self.sub_page, go);
    }

    fn install_now(self: &Rc<Self>) {
        let State::Ready { work, unpacked, .. } = self.plugins.replace(State::Idle) else {
            return;
        };
        let name = self.plugin_name(&unpacked.manifest);
        let said = match crate::sources::own_plugin_dir() {
            Some(dir) => install::install(&unpacked, &dir),
            None => Err(InstallError::Unreadable),
        };
        let _ = std::fs::remove_dir_all(&work);
        match said {
            Ok(_) => {
                self.plugins.replace(State::Done(name));
            }
            Err(e) => {
                self.plugins.replace(State::Refused(PathBuf::new(), e));
            }
        }
        self.sub_page.set(1);
        self.redraw();
    }

    fn choose_other(self: &Rc<Self>, ui: &Ui, main: bool) -> gtk4::Button {
        let b = ui.button(&tr!(self.text, "shell-plugins-choose"), main);
        let me = Rc::clone(self);
        b.connect_clicked(move |_| me.choose_plugin_file());
        b
    }

    fn file_words(&self, ui: &Ui, f: &Path) -> gtk4::Label {
        let l = ui.text_label(&super::shown_path(f));
        l.set_ellipsize(gtk4::pango::EllipsizeMode::Start);
        l
    }

    /// What a plugin says about itself: its description, what it adds, the network it says it
    /// uses, and whether it is kept apart from the person's files.
    fn plugin_facts(&self, ui: &Ui, m: &Manifest) -> Vec<gtk4::Widget> {
        let t = &self.text;
        let langs = self.langs();
        let l: Vec<&str> = langs.iter().map(String::as_str).collect();
        let mut parts: Vec<gtk4::Widget> = Vec::new();
        if let Some(d) = &m.description {
            parts.push(self.para(ui, d.get(&l)).upcast());
        }
        let mut adds: Vec<String> = Vec::new();
        if m.has(Ability::List) {
            adds.push(tr!(t, "shell-plugins-adds-books"));
        }
        if m.has(Ability::Search) {
            adds.push(tr!(t, "shell-plugins-adds-search"));
        }
        if !m.opens.is_empty() {
            adds.push(tr!(
                t,
                "shell-plugins-adds-opens",
                types = m.opens.join(", ")
            ));
        }
        if m.home || !m.home_pages.is_empty() {
            adds.push(tr!(t, "shell-plugins-adds-home"));
        }
        if m.reader.is_some() || m.has(Ability::Reader) {
            adds.push(tr!(t, "shell-plugins-adds-reader"));
        }
        let mut rows: Vec<gtk4::Widget> = adds
            .into_iter()
            .map(|a| {
                let l = ui.paragraph(&a);
                l.add_css_class("ki-row");
                l.upcast()
            })
            .collect();
        if rows.is_empty() {
            let l = ui.paragraph(&tr!(t, "shell-plugins-adds-nothing"));
            l.add_css_class("ki-row");
            rows.push(l.upcast());
        }
        parts.push(
            ui.list(vec![Group {
                heading: Some(tr!(t, "shell-plugins-adds")),
                rows,
            }])
            .upcast(),
        );
        let net = if m.network.is_empty() {
            tr!(t, "shell-plugins-network-none")
        } else if m.network.iter().any(|n| n == "*") {
            tr!(t, "shell-plugins-network-any")
        } else {
            tr!(t, "shell-plugins-network", places = m.network.join(", "))
        };
        parts.push(self.para(ui, &net).upcast());
        let kept = if matches!(Sandbox::detect(), Sandbox::None) {
            tr!(t, "shell-plugins-not-kept-apart")
        } else {
            tr!(t, "shell-plugins-kept-apart")
        };
        parts.push(self.para(ui, &kept).upcast());
        let id = ui.text_label(&m.id);
        id.add_css_class("ki-caption");
        parts.push(id.upcast());
        parts
    }
}

impl SettingsTab {
    /// Settings > Plugins > Plugin Sources: the owner's sources, and Add a Source (D86).
    pub(super) fn plugin_sources_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, height: i32) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-plugins-sources")));
        let mut parts: Vec<gtk4::Widget> = Vec::new();
        let list = plugin_repo::sources();
        if list.is_empty() {
            parts.push(
                self.para(ui, &tr!(t, "shell-plugins-sources-none"))
                    .upcast(),
            );
        } else {
            let lists = self.plugin_lists.borrow();
            let rows: Vec<gtk4::Widget> = list
                .iter()
                .enumerate()
                .map(|(at, url)| {
                    let name = match lists.get(url) {
                        Some(ListState::Got(i) | ListState::Downloading(i, _)) => {
                            i.name.as_ref().map(|n| self.words(n))
                        }
                        _ => None,
                    };
                    let shown = shown_address(url);
                    let b = match name {
                        Some(n) => ui.row(&n, &shown, true),
                        None => ui.row(&shown, "", true),
                    };
                    self.opens(&b, Screen::PluginSource { at });
                    b.upcast()
                })
                .collect();
            parts.push(
                ui.list(vec![Group {
                    heading: None,
                    rows,
                }])
                .upcast(),
            );
        }
        let add = ui.button(&tr!(t, "shell-plugins-source-add"), true);
        self.opens(&add, Screen::PluginSourceAdd);
        parts.push(add.upcast());
        parts.push(
            self.para(ui, &tr!(t, "shell-plugins-sources-about"))
                .upcast(),
        );
        let me = Rc::clone(self);
        let go: Rc<dyn Fn(u32)> = Rc::new(move |n| {
            me.sub_page.set(n);
            me.redraw();
        });
        self.paged(ui, page, parts, height, &self.sub_page, go);
    }

    /// Typing a source's address. Add reads its list first, so a mistyped address is said at
    /// once.
    pub(super) fn plugin_source_add_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-plugins-source-add")));
        let field = ui.text_field(&tr!(t, "shell-plugins-source-address"), "");
        let entry = field.last_child().and_downcast::<gtk4::Entry>();
        if let Some(e) = &entry {
            e.set_input_purpose(gtk4::InputPurpose::Url);
        }
        page.append(&field);
        page.append(&self.para(ui, &tr!(t, "shell-plugins-source-add-about")));
        let add = ui.button(&tr!(t, "shell-plugins-source-add-button"), true);
        let me = Rc::clone(self);
        add.connect_clicked(move |b| {
            let typed = entry
                .as_ref()
                .map(|e| e.text().to_string())
                .unwrap_or_default();
            let url = match plugin_repo::address(&typed) {
                Ok(u) => u,
                Err(e) => {
                    me.note.replace(Some(failed_words(&me.text, e)));
                    me.redraw();
                    return;
                }
            };
            b.set_sensitive(false);
            me.note
                .replace(Some(tr!(me.text, "shell-plugins-source-reading")));
            me.redraw();
            let me = Rc::clone(&me);
            glib::MainContext::default().spawn_local(async move {
                let u = url.clone();
                let got = gio::spawn_blocking(move || plugin_repo::fetch(&u))
                    .await
                    .unwrap_or(Err(Failed::Offline));
                match got {
                    Ok(index) => {
                        let key = url.to_string();
                        let mut all = plugin_repo::sources();
                        if !all.contains(&key) {
                            all.push(key.clone());
                        }
                        if let Err(e) = plugin_repo::save(&all) {
                            me.note.replace(Some(tr!(
                                me.text,
                                "shell-not-saved",
                                reason = e.to_string()
                            )));
                            me.redraw();
                            return;
                        }
                        me.plugin_lists
                            .borrow_mut()
                            .insert(key.clone(), ListState::Got(index));
                        let at = all.iter().position(|a| *a == key).unwrap_or(0);
                        me.stack
                            .borrow_mut()
                            .retain(|s| !matches!(s, Screen::PluginSourceAdd));
                        me.open(Screen::PluginSource { at });
                    }
                    Err(e) => {
                        me.note.replace(Some(failed_words(&me.text, e)));
                        me.redraw();
                    }
                }
            });
        });
        let spacer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        spacer.set_vexpand(true);
        page.append(&spacer);
        page.append(&add);
    }

    /// One source: its plugins, each with Install, and Remove This Source.
    pub(super) fn plugin_source_page(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        at: usize,
        height: i32,
    ) {
        let t = &self.text;
        let Some(url) = plugin_repo::sources().get(at).cloned() else {
            page.append(&self.title_row(ui, &tr!(t, "shell-plugins-sources")));
            return;
        };
        let state = self.plugin_lists.borrow().get(&url).cloned();
        let title = match &state {
            Some(ListState::Got(i) | ListState::Downloading(i, _)) => {
                i.name.as_ref().map(|n| self.words(n))
            }
            _ => None,
        }
        .unwrap_or_else(|| shown_address(&url));
        page.append(&self.title_row(ui, &title));
        let mut parts: Vec<gtk4::Widget> = Vec::new();
        match state {
            None => {
                self.read_list(&url);
                parts.push(
                    self.para(ui, &tr!(t, "shell-plugins-source-reading"))
                        .upcast(),
                );
            }
            Some(ListState::Reading) => {
                parts.push(
                    self.para(ui, &tr!(t, "shell-plugins-source-reading"))
                        .upcast(),
                );
            }
            Some(ListState::Failed(e)) => {
                parts.push(self.para(ui, &failed_words(t, e)).upcast());
                let again = ui.button(&tr!(t, "shell-catalog-again"), false);
                let me = Rc::clone(self);
                let u = url.clone();
                again.connect_clicked(move |_| me.read_list(&u));
                parts.push(again.upcast());
            }
            Some(ListState::Got(index)) => {
                parts.extend(self.listed_plugins(ui, &url, &index, None));
            }
            Some(ListState::Downloading(index, id)) => {
                parts.extend(self.listed_plugins(ui, &url, &index, Some(&id)));
            }
        }
        let remove = ui.button(&tr!(t, "shell-plugins-source-remove"), false);
        let me = Rc::clone(self);
        let u = url.clone();
        remove.connect_clicked(move |_| {
            let left: Vec<String> = plugin_repo::sources()
                .into_iter()
                .filter(|a| *a != u)
                .collect();
            if let Err(e) = plugin_repo::save(&left) {
                me.note.replace(Some(tr!(
                    me.text,
                    "shell-not-saved",
                    reason = e.to_string()
                )));
                me.redraw();
                return;
            }
            me.plugin_lists.borrow_mut().remove(&u);
            me.back();
        });
        parts.push(remove.upcast());
        let me = Rc::clone(self);
        let go: Rc<dyn Fn(u32)> = Rc::new(move |n| {
            me.sub_page.set(n);
            me.redraw();
        });
        self.paged(ui, page, parts, height, &self.sub_page, go);
    }

    /// Each plugin on a list: name and version, what it does, and Install, Update or
    /// Installed.
    fn listed_plugins(
        self: &Rc<Self>,
        ui: &Ui,
        url: &str,
        index: &Index,
        downloading: Option<&str>,
    ) -> Vec<gtk4::Widget> {
        let t = &self.text;
        if index.plugins.is_empty() {
            return vec![
                self.para(ui, &tr!(t, "shell-plugins-source-empty"))
                    .upcast(),
            ];
        }
        let have = installed();
        let mut parts: Vec<gtk4::Widget> = Vec::new();
        for p in &index.plugins {
            let card = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 / 2);
            card.add_css_class("ki-group");
            card.set_overflow(gtk4::Overflow::Hidden);
            card.add_css_class("ki-row");
            let name = ui.text_label(&tr!(
                t,
                "shell-plugins-name-version",
                name = self.words(&p.name),
                version = p.version.clone()
            ));
            name.add_css_class("ki-heading");
            name.set_xalign(0.0);
            card.append(&name);
            if let Some(d) = &p.description {
                // Not as wide as the page: the card's own padding is inside it.
                card.append(&ui.paragraph(&self.words(d)));
            }
            let there = have.iter().find(|i| i.manifest.id == p.id);
            // The version installed, when its plugin.toml gives one (D93).
            let installed_version = there.and_then(|i| i.manifest.version.clone());
            if let Some(v) = &installed_version {
                let l = ui.text_label(&tr!(
                    t,
                    "shell-plugins-installed-version",
                    version = v.clone()
                ));
                l.set_xalign(0.0);
                card.append(&l);
            }
            let newer =
                matches!(&installed_version, Some(v) if !p.version.is_empty() && *v != p.version);
            let (words, can) = match (downloading, there) {
                (Some(id), _) if id == p.id => (tr!(t, "shell-plugins-downloading"), false),
                (_, Some(_)) if newer => {
                    (tr!(t, "shell-plugins-update-button"), downloading.is_none())
                }
                // The same version, or one that says no version, so it may be older.
                (_, Some(_)) => (tr!(t, "shell-plugins-again-button"), downloading.is_none()),
                (_, None) => (tr!(t, "shell-plugins-get-button"), downloading.is_none()),
            };
            let b = ui.button(&words, false);
            b.set_sensitive(can);
            let me = Rc::clone(self);
            let u = url.to_owned();
            let listed = p.clone();
            b.connect_clicked(move |_| me.download_plugin(&u, &listed));
            card.append(&b);
            parts.push(card.upcast());
        }
        parts
    }

    fn words(&self, w: &koreink_plugin::manifest::Text) -> String {
        let langs = self.langs();
        let l: Vec<&str> = langs.iter().map(String::as_str).collect();
        w.get(&l).to_owned()
    }

    /// Read a source's list again.
    fn read_list(self: &Rc<Self>, url: &str) {
        let Ok(u) = plugin_repo::address(url) else {
            self.plugin_lists
                .borrow_mut()
                .insert(url.to_owned(), ListState::Failed(Failed::Address));
            self.redraw();
            return;
        };
        self.plugin_lists
            .borrow_mut()
            .insert(url.to_owned(), ListState::Reading);
        self.redraw();
        let me = Rc::clone(self);
        let key = url.to_owned();
        glib::MainContext::default().spawn_local(async move {
            let got = gio::spawn_blocking(move || plugin_repo::fetch(&u))
                .await
                .unwrap_or(Err(Failed::Offline));
            me.plugin_lists.borrow_mut().insert(
                key,
                match got {
                    Ok(i) => ListState::Got(i),
                    Err(e) => ListState::Failed(e),
                },
            );
            me.redraw();
        });
    }

    /// Download a listed plugin, check it against the list, then show it on the Install page,
    /// as for a file. A plugin kept as a folder on the source comes down as a folder.
    fn download_plugin(self: &Rc<Self>, url: &str, p: &Listed) {
        let Some(dir) = install_work_dir().map(|d| d.with_file_name("plugin-downloads")) else {
            return;
        };
        let index = match self.plugin_lists.borrow().get(url) {
            Some(ListState::Got(i)) => i.clone(),
            _ => return,
        };
        self.plugin_lists.borrow_mut().insert(
            url.to_owned(),
            ListState::Downloading(index.clone(), p.id.clone()),
        );
        self.note.replace(None);
        self.redraw();
        let me = Rc::clone(self);
        let key = url.to_owned();
        let listed = p.clone();
        glib::MainContext::default().spawn_local(async move {
            let d = dir.clone();
            // Only the latest download is kept.
            let _ = std::fs::remove_dir_all(&d);
            let got = gio::spawn_blocking(move || plugin_repo::download(&listed, &d))
                .await
                .unwrap_or(Err(Failed::Offline));
            me.plugin_lists
                .borrow_mut()
                .insert(key, ListState::Got(index));
            match got {
                Ok(file) => me.plugin_chosen(file),
                Err(e) => {
                    me.note.replace(Some(failed_words(&me.text, e)));
                    me.redraw();
                }
            }
        });
    }
}

/// A source's address as shown, and as it can be typed: without `https://`, and only the domain
/// when the list is at its top.
fn shown_address(url: &str) -> String {
    let a = url.trim_start_matches("https://"); // text-check: not for people (a scheme)
    a.strip_suffix(plugin_repo::LIST)
        .and_then(|a| a.strip_suffix('/'))
        .filter(|a| !a.trim_start_matches("http://").contains('/')) // text-check: not for people (a scheme)
        .unwrap_or(a)
        .to_owned()
}

fn failed_words(t: &Text, e: Failed) -> String {
    match e {
        Failed::Address => tr!(t, "shell-plugins-source-bad-address"),
        Failed::Offline => tr!(t, "shell-plugins-source-offline"),
        Failed::NotAList => tr!(t, "shell-plugins-source-not-a-list"),
        Failed::NotTheFile => tr!(t, "shell-plugins-source-not-the-file"),
        Failed::Write => tr!(t, "shell-plugins-no-space"),
    }
}

/// Where packages are unpacked before installing: in the cache, on the same disk as the
/// plugins folder where it can be, so installing is a rename.
fn install_work_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .map(|c| c.join("koreink/plugin-install"))
}

/// Plugin packages inside `dir`, sorted by name.
pub(super) fn plugin_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| install::looks_like_package(&e.file_name().to_string_lossy()))
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    out.sort_by_key(|p| glib::CollationKey::from(file_name(p).as_str()));
    out
}

fn refused_words(t: &Text, e: &InstallError) -> String {
    match e {
        InstallError::NotAPlugin => tr!(t, "shell-plugins-not-a-plugin"),
        InstallError::NoManifest => tr!(t, "shell-plugins-no-manifest"),
        InstallError::Manifest(Problem::Protocol(_)) => tr!(t, "shell-plugins-newer"),
        InstallError::Manifest(_) => tr!(t, "shell-plugins-bad-manifest"),
        InstallError::NoProgram => tr!(t, "shell-plugins-no-program"),
        InstallError::TooLarge => tr!(t, "shell-plugins-too-large"),
        InstallError::NoSpace => tr!(t, "shell-plugins-no-space"),
        InstallError::Unreadable => tr!(t, "shell-plugins-unreadable"),
    }
}
