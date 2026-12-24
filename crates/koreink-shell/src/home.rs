// SPDX-License-Identifier: MIT OR Apache-2.0
//! Home (docs/04, docs/10): an ordinary window below the bar, with the Home tabs. Only tabs whose
//! pages work are shown (docs/20). For now those are Books, the home page (`books`), Library
//! (`library`), Catalog, when
//! a catalog plugin is installed (`catalog`), and Apps: every installed app with a desktop file,
//! in pages that fit the screen without scrolling. Tapping one starts it full-screen (docs/08).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::gio;
use gtk4::prelude::*;
use koreink_text::{Text, tr};

use crate::books::Books;
use crate::catalog::Catalog;
use crate::launch;
use crate::library::LibraryTab;
use crate::settings_tab::SettingsTab;
use crate::setup::Setup;
use crate::sources::{self, Source};
use crate::ui::{Footer, Tab, Ui};

/// The shell's own app id, which the compositor focuses to show Home.
pub const APP_ID: &str = crate::shell::SHELL_APP_ID;

/// The Home window.
#[derive(Debug)]
pub struct Home {
    window: gtk4::ApplicationWindow,
    holder: gtk4::Box,
    ui: RefCell<Ui>,
    text: Rc<Text>,
    page: Cell<u32>,
    size: Cell<(i32, i32)>,
    apps: RefCell<Vec<gio::AppInfo>>,
    tab: Cell<Tab>,
    catalog: Rc<Catalog>,
    books: Rc<Books>,
    library: Rc<LibraryTab>,
    settings: Rc<SettingsTab>,
    /// First start, until it is finished or skipped.
    setup: RefCell<Option<Rc<Setup>>>,
}

/// Installed apps to list: those meant to be shown, by name in the person's language order.
pub fn listed_apps(all: Vec<gio::AppInfo>) -> Vec<gio::AppInfo> {
    let mut apps: Vec<gio::AppInfo> = all
        .into_iter()
        .filter(|a| a.should_show())
        .filter(|a| a.id().is_none_or(|id| launch::app_id(&id) != APP_ID))
        .collect();
    apps.sort_by(|a, b| {
        a.display_name()
            .as_gstr()
            .collate(b.display_name().as_str())
    });
    apps
}

/// How many of `count` items fit on a page of `per_page`, as pages: at least one.
pub fn pages(count: usize, per_page: usize) -> u32 {
    let per_page = per_page.max(1);
    u32::try_from(count.div_ceil(per_page).max(1)).unwrap_or(u32::MAX)
}

impl Home {
    /// Make the Home window. It is drawn once its size is known.
    pub fn new(app: &gtk4::Application, ui: Ui) -> Rc<Home> {
        let text = ui.text.clone();
        let window = gtk4::ApplicationWindow::builder()
            .application(app)
            .title(tr!(text, "shell-home-title"))
            .decorated(false)
            .build();
        window.add_css_class("koreink");
        // The drawing area only reports the size the compositor gives the window; the page is
        // laid over it, so it never needs to scroll.
        let sizer = gtk4::DrawingArea::new();
        sizer.set_hexpand(true);
        sizer.set_vexpand(true);
        ui.decorative(&sizer);
        let holder = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        let overlay = gtk4::Overlay::new();
        overlay.set_child(Some(&sizer));
        overlay.add_overlay(&holder);
        window.set_child(Some(&overlay));
        let langs = vec![text.language().to_string()];
        let catalog = Catalog::new(Source::open(sources::OPDS, langs, false), text.clone());
        let books = Books::new(text.clone());
        let library = LibraryTab::new(text.clone());
        let settings = SettingsTab::new(text.clone());
        let home = Rc::new(Home {
            window,
            holder,
            ui: RefCell::new(ui),
            text,
            page: Cell::new(1),
            size: Cell::new((0, 0)),
            apps: RefCell::new(Vec::new()),
            tab: Cell::new(Tab::Books),
            catalog,
            books,
            library,
            settings,
            setup: RefCell::new(None),
        });
        if crate::settings::path().is_some_and(|p| crate::setup::needed(&p)) {
            let setup = Setup::new(
                home.text.clone(),
                Rc::clone(&home.settings),
                home.catalog.available(),
            );
            let weak = Rc::downgrade(&home);
            setup.on_finished(Rc::new(move |done| {
                if let Some(home) = weak.upgrade() {
                    home.setup.replace(None);
                    home.tab.set(Tab::Books);
                    if done.free_books {
                        home.catalog.add_source(crate::setup::FREE_BOOKS);
                    }
                    if done.own_server {
                        home.tab.set(Tab::Catalog);
                        home.catalog.open_add();
                    }
                    glib_idle_draw(&home);
                }
            }));
            home.setup.replace(Some(setup));
        }
        let weak = Rc::downgrade(&home);
        home.settings.on_folders_changed(Rc::new(move || {
            if let Some(home) = weak.upgrade() {
                home.books.folders_changed();
                home.library.folders_changed();
            }
        }));
        let weak = Rc::downgrade(&home);
        home.books.set_library(Rc::new(move || {
            if let Some(home) = weak.upgrade() {
                home.tab.set(Tab::Library);
                home.library.go_home();
                glib_idle_draw(&home);
            }
        }));
        let weak = Rc::downgrade(&home);
        home.books.set_search(Rc::new(move || {
            if let Some(home) = weak.upgrade() {
                home.tab.set(Tab::Library);
                home.library.open_search();
                glib_idle_draw(&home);
            }
        }));
        let weak = Rc::downgrade(&home);
        home.books.set_details(Rc::new(move |fp| {
            if let Some(home) = weak.upgrade() {
                home.tab.set(Tab::Library);
                home.library.open_details(fp);
                glib_idle_draw(&home);
            }
        }));
        let weak = Rc::downgrade(&home);
        sizer.connect_resize(move |_, w, h| {
            if let Some(home) = weak.upgrade()
                && home.size.replace((w, h)) != (w, h)
            {
                home.draw();
            }
        });
        home.reload();
        home
    }

    /// The window, for checks.
    pub fn window(&self) -> &gtk4::ApplicationWindow {
        &self.window
    }

    /// The Settings tab, for the shell to connect dark mode.
    pub fn settings(&self) -> &Rc<SettingsTab> {
        &self.settings
    }

    /// Use these components from now on, as after a change of dark mode.
    pub fn set_ui(self: &Rc<Self>, ui: Ui) {
        *self.ui.borrow_mut() = ui;
        self.draw();
    }

    /// Read the installed apps again.
    pub fn reload(self: &Rc<Self>) {
        *self.apps.borrow_mut() = listed_apps(launch::apps());
        self.draw();
    }

    /// Show Home on top, with the tab shown last at its top page.
    /// Show Settings > Sleep and Battery.
    pub fn show_sleep_battery(self: &Rc<Self>) {
        self.catalog.go_home();
        self.library.go_home();
        self.settings.open_sleep_battery();
        self.tab.set(Tab::Settings);
        self.draw();
        self.window.present();
    }

    /// Show Home.
    pub fn show(self: &Rc<Self>) {
        if self.catalog.deep() || self.library.deep() || self.settings.deep() {
            self.catalog.go_home();
            self.library.go_home();
            self.settings.go_home();
            self.draw();
        }
        // A book may have been opened, or added, since Home was last seen.
        self.books.refresh();
        self.library.refresh();
        self.window.present();
    }

    /// The tabs to show: only those whose pages work (docs/20).
    fn shown_tabs(&self) -> Vec<Tab> {
        if self.catalog.available() {
            vec![
                Tab::Books,
                Tab::Library,
                Tab::Catalog,
                Tab::Apps,
                Tab::Settings,
            ]
        } else {
            vec![Tab::Books, Tab::Library, Tab::Apps, Tab::Settings]
        }
    }

    fn tabs_row(self: &Rc<Self>, ui: &Ui, width: i32) -> gtk4::Box {
        let shown = self.shown_tabs();
        let (row, buttons) = ui.tabs(&shown, self.tab.get(), width);
        for (tab, b) in shown.into_iter().zip(buttons) {
            let weak = Rc::downgrade(self);
            b.connect_clicked(move |_| {
                if let Some(home) = weak.upgrade()
                    && home.tab.replace(tab) != tab
                {
                    home.page.set(1);
                    home.draw();
                }
            });
        }
        row
    }

    fn set_body(&self, body: &impl IsA<gtk4::Widget>) {
        while let Some(child) = self.holder.first_child() {
            self.holder.remove(&child);
        }
        self.holder.append(body);
    }

    fn draw(self: &Rc<Self>) {
        let (width, height) = self.size.get();
        if width <= 0 || height <= 0 {
            return;
        }
        let ui = self.ui.borrow().clone();
        let gap = ui.tokens.gap as i32;
        let margin = ui.tokens.margin as i32;
        let inner_width = (width - 2 * margin).max(1);

        let weak = Rc::downgrade(self);
        let redraw: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(home) = weak.upgrade() {
                // After the current event, so a page is never rebuilt under its own button.
                glib_idle_draw(&home);
            }
        });
        let setup = self.setup.borrow().clone();
        if let Some(setup) = setup {
            let body = setup.body(&ui, inner_width, redraw);
            self.set_body(&body);
            return;
        }
        let tabs = self.tabs_row(&ui, inner_width);
        match self.tab.get() {
            Tab::Catalog => {
                let body = self
                    .catalog
                    .body(&ui, tabs, inner_width, height - margin, redraw);
                self.set_body(&body);
                return;
            }
            Tab::Library => {
                let body = self
                    .library
                    .body(&ui, tabs, inner_width, height - margin, redraw);
                self.set_body(&body);
                return;
            }
            Tab::Settings => {
                let body = self
                    .settings
                    .body(&ui, tabs, inner_width, height - margin, redraw);
                self.set_body(&body);
                return;
            }
            Tab::Books => {
                let body = self
                    .books
                    .body(&ui, tabs, inner_width, height - margin, redraw);
                self.set_body(&body);
                return;
            }
            _ => {}
        }
        let (columns, cell) = ui.grid_cell(inner_width);
        let apps = self.apps.borrow();
        // How many rows fit: measure one tile, the tabs and the footer.
        let probe = ui.app_tile_for(None, "M");
        let tile_h = probe.measure(gtk4::Orientation::Vertical, cell).1.max(1);
        let tabs_h = tabs.measure(gtk4::Orientation::Vertical, inner_width).1;
        let footer_h = ui
            .footer(Footer { page: 1, pages: 2 })
            .measure(gtk4::Orientation::Vertical, inner_width)
            .1;
        let row_gap = gap * 2;
        let body_h = height - margin - tabs_h - footer_h - 2 * row_gap;
        let rows = ((body_h + row_gap) / (tile_h + row_gap)).max(1);
        let per_page = usize::try_from(rows * columns).unwrap_or(1).max(1);
        let total = pages(apps.len(), per_page);
        let page = self.page.get().clamp(1, total);
        self.page.set(page);

        let first = usize::try_from(page - 1).unwrap_or(0) * per_page;
        let tiles: Vec<gtk4::Widget> = apps
            .iter()
            .skip(first)
            .take(per_page)
            .map(|app| {
                let b = ui.app_tile_for(app.icon().as_ref(), &app.display_name());
                let app = app.clone();
                let text = self.text.clone();
                b.connect_clicked(move |_| {
                    if let Err(e) = launch::launch(&app, &[]) {
                        let name = app.display_name();
                        eprintln!(
                            "{}",
                            tr!(
                                text,
                                "shell-app-cannot-start",
                                app = name.as_str(),
                                reason = e.to_string()
                            )
                        );
                    }
                });
                b.upcast()
            })
            .collect();
        let body: gtk4::Widget = if apps.is_empty() {
            ui.paragraph(&tr!(self.text, "shell-no-apps")).upcast()
        } else {
            ui.grid(tiles, inner_width).upcast()
        };

        let inner = gtk4::Box::new(gtk4::Orientation::Vertical, row_gap);
        inner.add_css_class("ki-page");
        inner.set_vexpand(true);
        inner.append(&tabs);
        body.set_vexpand(true);
        inner.append(&body);
        if total > 1 {
            let (footer, prev, next) = ui.footer_parts(Footer { page, pages: total });
            for (button, step) in [(prev, -1i64), (next, 1)] {
                let weak = Rc::downgrade(self);
                button.connect_clicked(move |_| {
                    if let Some(home) = weak.upgrade() {
                        let to = i64::from(home.page.get()) + step;
                        home.page.set(u32::try_from(to.max(1)).unwrap_or(1));
                        home.draw();
                    }
                });
            }
            inner.append(&footer);
        }
        self.set_body(&inner);
    }
}

fn glib_idle_draw(home: &Rc<Home>) {
    let weak = Rc::downgrade(home);
    gtk4::glib::idle_add_local_once(move || {
        if let Some(home) = weak.upgrade() {
            home.draw();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_round_up_and_never_reach_zero() {
        assert_eq!(pages(0, 8), 1);
        assert_eq!(pages(8, 8), 1);
        assert_eq!(pages(9, 8), 2);
        assert_eq!(pages(9, 0), 9);
    }
}
