// SPDX-License-Identifier: MIT OR Apache-2.0
//! Home (docs/04, docs/10): an ordinary window below the bar, with the Home tabs. Only tabs whose
//! pages work are shown (docs/20). For now those are Books, the home page (`books`), Library
//! (`library`), Catalog, when
//! a catalog plugin is installed (`catalog`), and Apps: every installed app with a desktop file,
//! in pages that fit the screen without scrolling. Tapping one starts it full-screen (docs/08).
//! Apps installed or removed while Home is up come and go by themselves (D101).

use std::cell::{Cell, OnceCell, RefCell};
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
use crate::ui::{self, Footer, Tab, Ui};

/// The shell's own app id, which the compositor focuses to show Home.
pub const APP_ID: &str = crate::shell::SHELL_APP_ID;

/// What was typed on a page, kept while it is drawn again.
#[derive(Debug)]
struct Typing {
    /// The field with the cursor, by name, and where the cursor was.
    cursor: Option<(String, i32)>,
    /// Each named field's text.
    texts: Vec<(String, String)>,
}

/// The Home window.
/// Something to do later, such as once unlocked.
struct Then(Box<dyn FnOnce()>);

impl std::fmt::Debug for Then {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Then")
    }
}

#[derive(Debug)]
pub struct Home {
    window: gtk4::ApplicationWindow,
    holder: gtk4::Box,
    /// Shows the part of the page with the field being typed in while the keyboard takes the
    /// bottom of the screen. Moved only by the shell, in one step: no scroll bars, and a finger
    /// cannot drag it.
    view: gtk4::ScrolledWindow,
    ui: RefCell<Ui>,
    text: Rc<Text>,
    page: Cell<u32>,
    size: Cell<(i32, i32)>,
    apps: RefCell<Vec<gio::AppInfo>>,
    /// How many app tiles the Apps page held when it was last drawn.
    per_page: Cell<usize>,
    /// Tells Home when apps are installed or removed; kept so it keeps telling.
    apps_watch: OnceCell<gio::AppInfoMonitor>,
    tab: Cell<Tab>,
    catalog: Rc<Catalog>,
    books: Rc<Books>,
    library: Rc<LibraryTab>,
    settings: Rc<SettingsTab>,
    /// First start, until it is finished or skipped.
    setup: RefCell<Option<Rc<Setup>>>,
    /// Reading mode's lock, as the compositor reports it (docs/18).
    lock: Cell<crate::control::Lock>,
    /// The PIN pad of the Unlock tab.
    pad: Rc<crate::unlock::Pad>,
    /// "Forgot your password?" over the unlock page (docs/23).
    forgot: Rc<crate::forgot::Forgot>,
    /// What to do once Reading mode is unlocked, such as opening a Wi-Fi sign-in page.
    after_unlock: RefCell<Option<Then>>,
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

/// What each app's tile shows, in list order.
fn keys(apps: &[gio::AppInfo]) -> Vec<launch::TileKey> {
    apps.iter().map(launch::tile_key).collect()
}

/// Whether the Apps page at `page` (from 1), with `per_page` tiles, looks different with the
/// list `new` than with `old`: other tiles on it, or another number of pages. A `per_page` of 0
/// means the page was never drawn, so it needs drawing.
pub fn apps_page_changed<T: PartialEq>(old: &[T], new: &[T], per_page: usize, page: u32) -> bool {
    if per_page == 0 {
        return true;
    }
    if pages(old.len(), per_page) != pages(new.len(), per_page) {
        return true;
    }
    let total = pages(new.len(), per_page);
    let first = usize::try_from(page.clamp(1, total) - 1).unwrap_or(0) * per_page;
    let shown_old = old.iter().skip(first).take(per_page);
    !shown_old.eq(new.iter().skip(first).take(per_page))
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
        let port = gtk4::Viewport::new(None::<&gtk4::Adjustment>, None::<&gtk4::Adjustment>);
        port.set_scroll_to_focus(false);
        // Holders, not controls: the cursor never lands on them.
        port.set_focusable(false);
        port.set_child(Some(&holder));
        let view = gtk4::ScrolledWindow::new();
        view.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::External);
        // No dragging and no gliding: e-ink turns pages, it does not scroll (docs/10).
        view.set_kinetic_scrolling(false);
        view.set_overlay_scrolling(false);
        view.set_focusable(false);
        // Never shown: the page is moved by the shell, never by a bar.
        view.hscrollbar().set_visible(false);
        view.vscrollbar().set_visible(false);
        view.set_child(Some(&port));
        let overlay = gtk4::Overlay::new();
        overlay.set_child(Some(&sizer));
        overlay.add_overlay(&view);
        window.set_child(Some(&overlay));
        let langs = vec![text.language().to_string()];
        let catalog = Catalog::new(Source::open(sources::OPDS, langs, false), text.clone());
        let books = Books::new(text.clone());
        let library = LibraryTab::new(text.clone());
        let settings = SettingsTab::new(text.clone());
        let home = Rc::new(Home {
            window,
            holder,
            view,
            ui: RefCell::new(ui),
            text,
            page: Cell::new(1),
            size: Cell::new((0, 0)),
            apps: RefCell::new(Vec::new()),
            per_page: Cell::new(0),
            apps_watch: OnceCell::new(),
            tab: Cell::new(Tab::Books),
            catalog,
            books,
            library,
            settings,
            setup: RefCell::new(None),
            lock: Cell::new(crate::control::Lock::default()),
            pad: crate::unlock::Pad::new(),
            forgot: crate::forgot::Forgot::new(),
            after_unlock: RefCell::new(None),
        });
        // Recovery (docs/23): the Safe Start page first, or what going back by itself did.
        let weak = Rc::downgrade(&home);
        home.settings.on_leave(Rc::new(move || {
            if let Some(home) = weak.upgrade() {
                home.tab.set(Tab::Books);
                glib_idle_draw(&home);
            }
        }));

        if crate::settings::path().is_some_and(|p| crate::setup::needed(&p)) {
            let setup = Setup::new(
                home.text.clone(),
                Rc::clone(&home.settings),
                home.catalog.available().then(|| Rc::clone(&home.catalog)),
            );
            let weak = Rc::downgrade(&home);
            setup.on_finished(Rc::new(move |done| {
                if let Some(home) = weak.upgrade() {
                    home.setup.replace(None);
                    home.tab.set(Tab::Books);
                    if done.free_books {
                        home.catalog.add_sources(&crate::setup::FREE_BOOKS);
                    }
                    // The own server is added in its own step of first start; Catalog does
                    // not open Add Source again after the tour (D87).
                    home.catalog.setup_over();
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
        // Reading stats lives with the Library; Back from it goes to where it was opened.
        for from in [Tab::Books, Tab::Settings] {
            let weak = Rc::downgrade(&home);
            let open: Rc<dyn Fn()> = Rc::new(move || {
                if let Some(home) = weak.upgrade() {
                    let back = Rc::downgrade(&home);
                    home.tab.set(Tab::Library);
                    home.library.open_stats(Rc::new(move || {
                        if let Some(home) = back.upgrade() {
                            home.tab.set(from);
                            glib_idle_draw(&home);
                        }
                    }));
                    glib_idle_draw(&home);
                }
            });
            match from {
                Tab::Books => home.books.set_stats(open),
                _ => home.settings.on_open_stats(open),
            }
        }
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
            if let Some(home) = weak.upgrade() {
                home.resized(w, h);
            }
        });
        // A tap outside the text fields puts the keyboard away (docs/15).
        let tap = gtk4::GestureClick::new();
        tap.set_button(0);
        tap.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let weak = Rc::downgrade(&home);
        tap.connect_pressed(move |_, _, x, y| {
            if let Some(home) = weak.upgrade() {
                home.tapped(x, y);
            }
        });
        home.window.add_controller(tap);
        // The wheel turns the page and never scrolls it (D96).
        home.ui.borrow().wheel_pages(&home.window);
        let weak = Rc::downgrade(&home);
        home.window.connect_focus_widget_notify(move |_| {
            if let Some(home) = weak.upgrade() {
                home.show_field_later();
            }
        });
        home.reload();
        // After the first listing, which is when GIO starts watching the desktop files.
        let weak = Rc::downgrade(&home);
        let watch = launch::watch_apps(move || {
            if let Some(home) = weak.upgrade() {
                home.apps_changed();
            }
        });
        let _ = home.apps_watch.set(watch);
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

    /// Apps were installed, removed or changed. The list is read again; the page is drawn again
    /// only when the Apps tab shows and what it shows changed: the tiles on the page shown, or
    /// the number of pages. Nothing else on the screen is touched (D101).
    fn apps_changed(self: &Rc<Self>) {
        let new = listed_apps(launch::apps());
        let old = self.apps.replace(new);
        let new = self.apps.borrow();
        let shown = self.tab.get() == Tab::Apps && self.setup.borrow().is_none();
        let changed = apps_page_changed(
            &keys(&old),
            &keys(&new),
            self.per_page.get(),
            self.page.get(),
        );
        drop(new);
        if shown && changed {
            self.draw();
        }
    }

    /// Show Home on top, with the tab shown last at its top page.
    /// Show Settings > About > Problem Reports (D146).
    pub fn show_problems(self: &Rc<Self>) {
        self.catalog.go_home();
        self.library.go_home();
        self.settings.open_problems();
        self.tab.set(Tab::Settings);
        self.draw();
        self.window.present();
    }

    /// Show Settings > Sleep and Battery.
    pub fn show_sleep_battery(self: &Rc<Self>) {
        self.catalog.go_home();
        self.library.go_home();
        self.settings.open_sleep_battery();
        self.tab.set(Tab::Settings);
        self.draw();
        self.window.present();
    }

    /// After Home first shows: the Safe Start page, or what going back by itself did
    /// (docs/23). Not during first start, and not while locked, when Settings cannot be seen.
    pub fn show_recovery_first(self: &Rc<Self>) {
        if self.setup.borrow().is_some() || self.lock.get().locked {
            return;
        }
        if crate::recovery::safe().is_some() {
            self.settings.open_safe_start();
        } else if let Some(b) = crate::recovery::went_back_untold()
            && b.by_itself
        {
            self.settings.open_went_back(b.from, b.to);
        } else {
            return;
        }
        self.tab.set(Tab::Settings);
        self.draw();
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

    /// The compositor's lock changed: in Reading mode Home shows only Books, Library, Catalog
    /// when allowed, and Unlock in the gear's place (docs/18). The compositor holds the lock;
    /// this only draws fewer pages.
    pub fn set_lock(self: &Rc<Self>, lock: crate::control::Lock) {
        let was = self.lock.replace(lock);
        if was == lock {
            return;
        }
        crate::people::set_locked(lock.locked);
        if was.locked != lock.locked {
            self.forgot.stop();
        }
        if was.locked && !lock.locked {
            // Opened: the gear was pressed, so its page opens straight away. A lock that asked
            // for the PIN alone opens as the person left it, with Books under their apps (D145).
            self.pad.clear();
            let then = self.after_unlock.take().map(|t| t.0);
            if self.tab.get() == Tab::Unlock {
                self.tab.set(if then.is_some() || !was.reading {
                    Tab::Books
                } else {
                    Tab::Settings
                });
            }
            if let Some(f) = then {
                f();
            }
        } else if lock.locked && !was.locked {
            self.pad.clear();
            self.after_unlock.take();
            self.catalog.go_home();
            self.library.go_home();
            self.settings.go_home();
            self.tab.set(if lock.reading {
                Tab::Books
            } else {
                Tab::Unlock
            });
        } else if lock.locked && was.reading && !lock.reading {
            // The lock now asks for the PIN alone.
            self.tab.set(Tab::Unlock);
        } else if lock.locked && !lock.checking && (lock.wrong || lock.failed) && was.checking {
            let words = if lock.failed {
                tr!(self.text, "shell-pin-cannot-check")
            } else {
                crate::unlock::wrong_words(&self.text, crate::people::pin_status())
            };
            self.pad.say(words);
        }
        self.draw();
    }

    /// Unlock: the PIN pad, or the password when the person has no PIN.
    fn unlock_page(self: &Rc<Self>, ui: &Ui, redraw: Rc<dyn Fn()>) -> gtk4::Box {
        let t = &self.text;
        let me = crate::people::me();
        let user = me.clone();
        let name = crate::people::people()
            .into_iter()
            .find(|p| p.user == me)
            .map_or(me, |p| p.name);
        if self.forgot.active() {
            let weak = Rc::downgrade(self);
            let done: Rc<dyn Fn(bool)> = Rc::new(move |set| {
                if let Some(home) = weak.upgrade() {
                    if set {
                        home.pad.use_password();
                        home.pad.say(tr!(home.text, "shell-forgot-password-set"));
                    }
                    glib_idle_draw(&home);
                }
            });
            return self.forgot.page(ui, &self.text, &user, &name, redraw, done);
        }
        let forgot = Rc::clone(&self.forgot);
        let r = redraw.clone();
        let forgot_open: Rc<dyn Fn()> = Rc::new(move || {
            forgot.start();
            r();
        });
        let status = crate::people::pin_status();
        let has_pin = status.is_some_and(|s| s.has_pin && s.left > 0);
        let weak = Rc::downgrade(self);
        // Nothing to go back to while the lock asks for the PIN alone (D145).
        let back: Option<Rc<dyn Fn()>> = self.lock_lets_read().then(|| {
            Rc::new(move || {
                if let Some(home) = weak.upgrade() {
                    home.tab.set(Tab::Books);
                    home.draw();
                }
            }) as Rc<dyn Fn()>
        });
        let text = self.text.clone();
        let pad = Rc::clone(&self.pad);
        let r = redraw.clone();
        let open: Rc<dyn Fn(String)> = Rc::new(move |secret| {
            let sent =
                crate::control::send(&serde_json::json!({"cmd": "unlock", "secret": secret}));
            if sent.is_err() {
                pad.say(tr!(text, "shell-pin-cannot-check"));
                r();
            }
        });
        if !has_pin && !self.pad.password_shown() {
            self.pad.use_password();
        }
        self.pad.page(
            ui,
            crate::unlock::PadPage {
                name,
                why: (!has_pin && status.is_some_and(|s| s.has_pin))
                    .then(|| tr!(t, "shell-pin-password-only")),
                open_name: tr!(t, "shell-pin-open"),
                open,
                back,
                checking: self.lock.get().checking,
                password_too: has_pin,
                redraw,
                forgot: Some(forgot_open),
            },
        )
    }

    /// Show the PIN pad, as After Sleep's Ask does (docs/18).
    /// The book folders changed outside Settings, such as a card coming or going.
    pub fn folders_changed(&self) {
        self.books.folders_changed();
        self.library.folders_changed();
        self.settings.cards_changed();
    }

    /// True while the PIN pad shows, so no screenshot is taken of it.
    pub fn unlock_showing(&self) -> bool {
        self.tab.get() == Tab::Unlock && self.window.is_visible()
    }

    /// Show the Unlock page, and do `then` once unlocked.
    pub fn unlock_then(self: &Rc<Self>, then: Box<dyn FnOnce()>) {
        self.after_unlock.replace(Some(Then(then)));
        self.show_unlock();
    }

    pub fn show_unlock(self: &Rc<Self>) {
        self.tab.set(Tab::Unlock);
        self.draw();
        self.window.present();
    }

    /// False while locked with the PIN alone, when nothing can be read before it (D145).
    fn lock_lets_read(&self) -> bool {
        let lock = self.lock.get();
        !lock.locked || lock.reading
    }

    /// The tabs to show: only those whose pages work (docs/20).
    fn shown_tabs(&self) -> Vec<Tab> {
        if !self.lock_lets_read() {
            return vec![Tab::Unlock];
        }
        if self.lock.get().locked {
            let mut tabs = vec![Tab::Books, Tab::Library];
            if self.catalog.available() && crate::people::ReadingMode::saved().catalog {
                tabs.push(Tab::Catalog);
            }
            tabs.push(Tab::Unlock);
            return tabs;
        }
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

    /// The window got a new size. When the keyboard comes up under a text field, the page
    /// stays as it is, so nothing typed is lost, and shows the part with the field; when the
    /// keyboard goes, the whole page shows again. Any other size draws the page for it.
    fn resized(self: &Rc<Self>, w: i32, h: i32) {
        let (built_w, built_h) = self.size.get();
        if (w, h) == (built_w, built_h)
            || (w == built_w && h < built_h && ui::typing_in(&self.holder).is_some())
        {
            self.show_field_later();
            return;
        }
        self.size.set((w, h));
        self.draw();
    }

    /// A tap in the window. Outside a text field, while one has the cursor or the keyboard was
    /// opened with its button, the cursor leaves the field and the keyboard goes away. The tap
    /// itself still does what it does.
    fn tapped(&self, x: f64, y: f64) {
        if ui::typing_in(&self.holder).is_none() && !crate::osk::opened_by_hand() {
            return;
        }
        let on_field = self
            .window
            .pick(x, y, gtk4::PickFlags::DEFAULT)
            .is_some_and(|w| ui::entry_of(&w).is_some());
        if !on_field {
            GtkWindowExt::set_focus(&self.window, None::<&gtk4::Widget>);
            crate::osk::hide();
        }
    }

    /// Once the window is laid out, show the part of the page with the field being typed in.
    fn show_field_later(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        gtk4::glib::idle_add_local_once(move || {
            if let Some(home) = weak.upgrade() {
                home.show_field();
            }
        });
    }

    /// While the keyboard leaves the window shorter than its page, move the page in one step
    /// so the field being typed in shows, with its name above it. The keyboard never covers
    /// it, and the fields below it come into view as Enter moves to them (docs/15).
    fn show_field(&self) {
        let adj = self.view.vadjustment();
        let room = f64::from(self.view.height());
        let page = f64::from(self.size.get().1);
        if room >= page {
            adj.set_value(0.0);
            return;
        }
        let Some(field) = ui::typing_in(&self.holder) else {
            return;
        };
        // The field with its name, when it has one above it.
        let shown: gtk4::Widget = field
            .parent()
            .filter(|p| p.height() < field.height() * 3)
            .unwrap_or_else(|| field.clone().upcast());
        let Some(b) = shown.compute_bounds(&self.holder) else {
            return;
        };
        let top = f64::from(b.y());
        let bottom = top + f64::from(b.height());
        let now = adj.value();
        if top >= now && bottom <= now + room {
            return;
        }
        let gap = f64::from(self.ui.borrow().tokens.gap);
        adj.set_value((top - gap).clamp(0.0, (page - room).max(0.0)));
    }

    /// Draw the page again. A text field being typed in keeps its text and the cursor, and the
    /// other fields keep what was typed in them, so a page drawn again while the person types
    /// (a list that changed, the keyboard coming) loses nothing.
    fn draw(self: &Rc<Self>) {
        let kept = self.typing();
        self.build();
        if let Some(kept) = kept {
            self.restore(kept);
        }
        let (_, height) = self.size.get();
        // The page keeps its height when the keyboard makes the window shorter.
        self.holder.set_size_request(-1, height);
        self.show_field_later();
    }

    /// What is typed on the page now, while a field has the cursor.
    fn typing(&self) -> Option<Typing> {
        let field = ui::typing_in(&self.holder)?;
        let ui = self.ui.borrow();
        let fields = ui.named_fields(&self.holder);
        let cursor = ui
            .name_of(field.upcast_ref())
            .map(|name| (name, field.position()));
        Some(Typing {
            cursor,
            texts: fields
                .into_iter()
                .map(|(name, e)| (name, e.text().to_string()))
                .collect(),
        })
    }

    /// Put back what was typed into the fields of the same names on the page drawn again.
    fn restore(&self, kept: Typing) {
        let ui = self.ui.borrow();
        let fields = ui.named_fields(&self.holder);
        let find = |name: &str| {
            fields
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, e)| e.clone())
        };
        for (name, text) in &kept.texts {
            if let Some(e) = find(name)
                && e.text() != *text
            {
                e.set_text(text);
            }
        }
        if let Some((name, at)) = kept.cursor
            && let Some(e) = find(&name)
        {
            e.grab_focus_without_selecting();
            e.set_position(at);
        }
    }

    fn build(self: &Rc<Self>) {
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
        // A lock that asks for the PIN alone shows the PIN pad and nothing else, first start
        // included (D145).
        if !self.lock_lets_read() {
            self.tab.set(Tab::Unlock);
            let body = self.unlock_page(&ui, redraw);
            self.set_body(&body);
            return;
        }
        let setup = self.setup.borrow().clone();
        if let Some(setup) = setup {
            // The bar is above Home: the tour's pictures are of the whole screen.
            let bar = ui.tokens.touch as i32;
            setup.set_screen(width, self.size.get().1 + bar);
            let body = setup.body(&ui, inner_width, redraw);
            self.set_body(&body);
            return;
        }
        let shown = self.shown_tabs();
        if !shown.contains(&self.tab.get()) {
            self.tab.set(if shown.contains(&Tab::Books) {
                Tab::Books
            } else {
                Tab::Unlock
            });
        }
        if self.tab.get() == Tab::Unlock {
            let body = self.unlock_page(&ui, redraw);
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
        self.per_page.set(per_page);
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

    #[test]
    fn apps_page_is_drawn_again_only_when_what_it_shows_changes() {
        // Four tiles a page, page 1 shown.
        let old = ["a", "b", "c", "d", "e"];
        // Same list: nothing to draw.
        assert!(!apps_page_changed(&old, &old, 4, 1));
        // An app on page 2 changes, page 1 shown: nothing to draw.
        assert!(!apps_page_changed(&old, &["a", "b", "c", "d", "f"], 4, 1));
        // ... but page 2 shown: draw.
        assert!(apps_page_changed(&old, &["a", "b", "c", "d", "f"], 4, 2));
        // A new app sorted onto page 1.
        assert!(apps_page_changed(
            &old,
            &["a", "aa", "b", "c", "d", "e"],
            4,
            1
        ));
        // A removed app takes away page 2: the footer changes.
        assert!(apps_page_changed(&old, &["a", "b", "c", "d"], 4, 1));
        // A new page appears.
        assert!(apps_page_changed(
            &["a", "b", "c", "d"],
            &["a", "b", "c", "d", "e"],
            4,
            1
        ));
        // Never drawn yet.
        assert!(apps_page_changed(&old, &old, 0, 1));
        // From an empty list (the "no apps" line) to one app.
        assert!(apps_page_changed::<&str>(&[], &["a"], 4, 1));
    }
}
