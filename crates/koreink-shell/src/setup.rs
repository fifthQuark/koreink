// SPDX-License-Identifier: MIT OR Apache-2.0
//! First start (docs/18 "First start", docs/20 "First start", `SetupLanguage.png`,
//! `SetupCatalogs.png`, `SetupReading.png`, `Tour.png`). On a system that already has its user,
//! each person gets the steps the first time Kore Ink starts. Each step has Back, Next and Skip;
//! holding Skip skips everything. Choices apply at once. Only steps that work on this device are
//! shown (docs/20): keyboards, Wi-Fi and turning pages come with their pages, and light sliders
//! with a front light. The place is kept in `shell.toml`, so a restart, such as after choosing a
//! language, comes back to the same step.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk4::glib;
use gtk4::prelude::*;
use koreink_text::{Text, tr};

use crate::catalog::Catalog;
use crate::settings_tab::{SettingsTab, offered_languages};
use crate::ui::{Choice, Ui};

/// A step of first start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The interface language.
    Language,
    /// On a new device: the first person, with their name and password (docs/18, step 3).
    User,
    /// On a new device: what opens when it starts, and after sleep (step 4).
    Start,
    /// A PIN: for someone updating from v1 (new in v2), or after a new device's setup.
    Pin,
    /// Reading mode and what follows sleep, for someone updating from v1 (new in v2).
    Reading,
    /// Bringing back a backup from another device (docs/24, D110).
    Restore,
    /// Joining a Wi-Fi network, on a device that has Wi-Fi.
    Wifi,
    /// Signing in to the owner's own sync server (D85).
    Sync,
    /// Where books come from.
    Catalogs,
    /// Adding the owner's own OPDS server, when My Own Server is on in Catalogs (D86).
    OwnServer,
    /// How books look.
    Comfort,
    /// A few slides about Home and the reader.
    Tour,
}

impl Step {
    fn key(self) -> &'static str {
        match self {
            Step::Language => "language",
            Step::User => "user",
            Step::Start => "start",
            Step::Pin => "pin",
            Step::Reading => "reading-mode",
            Step::Restore => "restore",
            Step::Wifi => "wifi",
            Step::Sync => "sync",
            Step::Catalogs => "catalogs",
            Step::OwnServer => "own-server",
            Step::Comfort => "comfort",
            Step::Tour => "tour",
        }
    }
}

/// What to do once first start is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Done {
    /// Add the free catalogs.
    pub free_books: bool,
}

/// The free catalogs offered at first start: Project Gutenberg (D61) and Wikisource (D83).
pub const FREE_BOOKS: [(&str, &str); 2] = [
    // text-check: not for people (an address and a name of its own)
    (
        "https://www.gutenberg.org/ebooks.opds/",
        "Project Gutenberg",
    ),
    // Wikisource's public domain books, as its export service lists them.
    // text-check: not for people (an address and a name of its own)
    (
        "https://ws-export.wmcloud.org/opds/en/Ready_for_export.xml",
        "Wikisource",
    ),
];

/// Text sizes for books, as the built-in reader has them: in KOReader's own unit, pixels on a
/// screen 600 pixels across, growing with the screen.
const SIZES: std::ops::RangeInclusive<u32> = 12..=72;
/// Written beside the size in the reader's file; without it, the size is in points, as earlier
/// versions kept it.
const SIZE_UNIT: &str = "koreink_size_unit = \"koreader\""; // text-check: not for people (a settings file)

/// The fonts for books offered, when installed (docs/15).
const BOOK_FONTS: [&str; 3] = ["Literata", "Bitter", "Atkinson Hyperlegible"];

use crate::tour::SLIDES;

/// What runs when first start is over.
type OnDone = Rc<dyn Fn(Done)>;

/// First start.
pub struct Setup {
    text: Rc<Text>,
    settings: Rc<SettingsTab>,
    steps: RefCell<Vec<Step>>,
    /// The catalog plugin, for adding the owner's own server.
    catalog: Option<Rc<Catalog>>,
    at: Cell<usize>,
    slide: Cell<usize>,
    free: Cell<bool>,
    own: Cell<bool>,
    redraw: RefCell<Option<Rc<dyn Fn()>>>,
    finished: RefCell<Option<OnDone>>,
    note: RefCell<Option<String>>,
    /// The Wi-Fi device, when there is one.
    wifi: Option<crate::wifi::Wifi>,
    /// The network whose password is being typed.
    picked: RefCell<Option<String>>,
    /// The person finished v1's first start: only the new questions are asked.
    updating: bool,
    /// The PIN pad: 0 not shown, 1 the new PIN, 2 typed again.
    pin_typing: Cell<u8>,
    pin_first: RefCell<String>,
    pad: Rc<crate::unlock::Pad>,
    busy: Cell<bool>,
    /// A new device's first start, as the temporary setup account.
    image: bool,
    /// What is typed on the user step: name, user name, password, password again.
    typed: RefCell<[String; 4]>,
    /// The person made on the user step: user name, and whether they have a password.
    made: RefCell<Option<(String, bool)>>,
    /// What opens when the device starts, chosen on the start step.
    start: Cell<koreink_start::Start>,
    /// Bringing back a backup (D110).
    restore: RefCell<Restore>,
    /// The screen's size, for the tour's pictures of whole pages.
    screen: Cell<(i32, i32)>,
}

impl std::fmt::Debug for Setup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Setup") // text-check: not for people (debug output)
            .field("steps", &self.steps)
            .field("at", &self.at.get())
            .finish_non_exhaustive()
    }
}

/// The version of first start a person has been through. Someone who finished v1's is asked
/// v2's new questions once, and keeps everything else (docs/20).
const SETUP_VERSION: &str = "2";
/// Set by a new device's setup when the person has a password: their own first start offers a
/// PIN. Not called setup_…, so it is handed over with their settings.
const FIRST_PIN: &str = "first_start_pin";

/// True when first start has not been finished or skipped, or was v1's.
pub fn needed(path: &Path) -> bool {
    !crate::settings::flag(path, "setup_done") || updating(path)
}

/// True when the person finished an earlier version's first start and not this one.
fn updating(path: &Path) -> bool {
    crate::settings::flag(path, "setup_done")
        && crate::settings::text_value(path, "setup_version").as_deref() != Some(SETUP_VERSION)
}

impl Setup {
    /// First start, with the steps that work here. `catalog` says whether a catalog plugin is
    /// installed.
    pub fn new(
        text: Rc<Text>,
        settings: Rc<SettingsTab>,
        catalog: Option<Rc<Catalog>>,
    ) -> Rc<Setup> {
        let mut steps = Vec::new();
        let updating = crate::settings::path().is_some_and(|p| updating(&p));
        let image = crate::people::in_image_setup();
        if image {
            // A new device: the language, then who it is for. Everything else is the person's
            // own first start, in their own session (docs/18).
            if offered_languages(&koreink_text::locale_dirs()).len() > 1 {
                steps.push(Step::Language);
            }
            steps.push(Step::User);
            steps.push(Step::Start);
        } else if updating {
            // Updated from v1: their language, Wi-Fi, catalogs and look stay as they are.
            if crate::people::pin_status().is_some_and(|s| !s.has_pin) {
                steps.push(Step::Pin);
            }
            steps.push(Step::Reading);
        } else if offered_languages(&koreink_text::locale_dirs()).len() > 1 {
            steps.push(Step::Language);
        }
        let wifi = crate::wifi::Wifi::find();
        // After a new device's setup, the person's own first start offers a PIN.
        let ask_pin = !image
            && !updating
            && crate::settings::path().is_some_and(|p| crate::settings::flag(&p, FIRST_PIN))
            && crate::people::pin_status().is_some_and(|s| !s.has_pin);
        if ask_pin {
            steps.push(Step::Pin);
        }
        if !updating && !image {
            // Someone moving from another device brings everything over first (docs/24).
            steps.push(Step::Restore);
            if wifi.is_some() {
                steps.push(Step::Wifi);
            }
            steps.push(Step::Sync);
            if catalog.is_some() {
                steps.push(Step::Catalogs);
            }
        }
        // Back on the own-server step after a restart: My Own Server was on.
        let saved =
            crate::settings::path().and_then(|p| crate::settings::text_value(&p, "setup_step"));
        let own = catalog.is_some() && saved.as_deref() == Some(Step::OwnServer.key());
        if own && let Some(i) = steps.iter().position(|s| *s == Step::Catalogs) {
            steps.insert(i + 1, Step::OwnServer);
        }
        if !updating && !image {
            steps.push(Step::Comfort);
            steps.push(Step::Tour);
        }
        // Back where it was, after a restart.
        let at = saved
            .and_then(|k| steps.iter().position(|s| s.key() == k))
            .unwrap_or(0);
        Rc::new(Setup {
            text,
            settings,
            steps: RefCell::new(steps),
            catalog,
            at: Cell::new(at),
            slide: Cell::new(0),
            free: Cell::new(true),
            own: Cell::new(own),
            redraw: RefCell::new(None),
            finished: RefCell::new(None),
            note: RefCell::new(None),
            wifi,
            picked: RefCell::new(None),
            updating,
            pin_typing: Cell::new(0),
            pin_first: RefCell::new(String::new()),
            pad: crate::unlock::Pad::new(),
            busy: Cell::new(false),
            image,
            typed: RefCell::new(Default::default()),
            // Back after a restart: the person made is the only one there.
            made: RefCell::new(if image {
                crate::people::people().into_iter().next().map(|p| {
                    let has_password = p.user != "reader"; // text-check: not for people (a user name)
                    (p.user, has_password)
                })
            } else {
                None
            }),
            start: Cell::new(koreink_start::Start::Reading),
            restore: RefCell::new(Restore::List),
            screen: Cell::new((600, 800)),
        })
    }

    /// `f` runs when first start is over, with what to do next.
    pub fn on_finished(&self, f: Rc<dyn Fn(Done)>) {
        self.finished.replace(Some(f));
    }

    fn redraw(&self) {
        let r = self.redraw.borrow().clone();
        if let Some(r) = r {
            r();
        }
    }

    fn go(self: &Rc<Self>, at: usize) {
        self.at
            .set(at.min(self.steps.borrow().len().saturating_sub(1)));
        self.slide.set(0);
        self.note.replace(None);
        if let (Some(p), Some(step)) = (
            crate::settings::path(),
            self.steps.borrow().get(self.at.get()),
        ) {
            let _ = crate::settings::save_text_value(&p, "setup_step", step.key());
        }
        self.redraw();
    }

    fn next(self: &Rc<Self>) {
        let at = self.at.get();
        if at + 1 >= self.steps.borrow().len() {
            self.finish(false);
        } else {
            self.go(at + 1);
        }
    }

    /// End first start. Skipping everything adds no catalog.
    fn finish(self: &Rc<Self>, everything_skipped: bool) {
        if self.image {
            self.finish_image();
            return;
        }
        if let Some(p) = crate::settings::path()
            && let Err(e) = crate::settings::save_flag(&p, "setup_done", true)
                .and_then(|()| crate::settings::save_text_value(&p, "setup_version", SETUP_VERSION))
        {
            self.note.replace(Some(tr!(
                self.text,
                "shell-not-saved",
                reason = e.to_string()
            )));
            self.redraw();
            return;
        }
        // Someone updating already has their catalogs.
        let done = if everything_skipped || self.updating {
            Done::default()
        } else {
            Done {
                free_books: self.free.get(),
            }
        };
        let f = self.finished.borrow().clone();
        if let Some(f) = f {
            f(done);
        }
    }

    /// The end of a new device's setup: the person gets their choice and setup's settings, and
    /// the device signs out to "Who is reading?", where they open their own session.
    fn finish_image(self: &Rc<Self>) {
        let Some((user, has_password)) = self.made.borrow().clone() else {
            // Nobody made yet, as after holding Skip: make Reader first.
            self.make_reader(true);
            return;
        };
        if let Some(p) = crate::settings::path() {
            let _ = crate::settings::save_flag(&p, FIRST_PIN, has_password);
            let mut rm = crate::people::ReadingMode::load(&p);
            rm.on = has_password && self.start.get() == koreink_start::Start::Reading;
            let _ = rm.save(&p);
        }
        let start = if has_password {
            self.start.get()
        } else {
            koreink_start::Start::Everything
        };
        self.busy.set(true);
        self.redraw();
        let me = Rc::clone(self);
        crate::people::finish_image_setup(&user, start, move |r| {
            me.busy.set(false);
            match r {
                Ok(()) if crate::people::sign_out() => {}
                _ => {
                    me.note
                        .replace(Some(tr!(me.text, "shell-setup-finish-failed")));
                    me.redraw();
                }
            }
        });
    }

    /// Skip on the user step: a user called Reader with no password (docs/18).
    fn make_reader(self: &Rc<Self>, then_finish: bool) {
        let t = &self.text;
        let user = "reader"; // text-check: not for people (a user name)
        if crate::people::people().iter().any(|p| p.user == user) {
            self.made.replace(Some((user.to_owned(), false)));
            self.after_made(then_finish);
            return;
        }
        self.busy.set(true);
        self.redraw();
        let me = Rc::clone(self);
        // An ordinary user: no password, so no administrator rights either (docs/18).
        crate::people::add_user(
            &tr!(t, "shell-setup-reader-name"),
            user,
            false,
            None,
            move |r| {
                me.busy.set(false);
                match r {
                    Ok(()) => {
                        me.made.replace(Some((user.to_owned(), false)));
                        me.after_made(then_finish);
                    }
                    Err(_) => {
                        me.note.replace(Some(tr!(me.text, "shell-users-failed")));
                        me.redraw();
                    }
                }
            },
        );
    }

    /// After the person is made: on to the start step, which is left out for Reader.
    fn after_made(self: &Rc<Self>, then_finish: bool) {
        let has_password = self.made.borrow().as_ref().is_some_and(|m| m.1);
        if !has_password {
            self.steps.borrow_mut().retain(|s| *s != Step::Start);
        }
        if then_finish {
            self.finish_image();
        } else {
            self.next();
        }
    }

    /// Next on the user step: make the person, an administrator with a password.
    fn make_user(self: &Rc<Self>) {
        let t = &self.text;
        let [n, u, p, again] = self.typed.borrow().clone();
        if let Some((made, _)) = self.made.borrow().as_ref()
            && *made == u
        {
            self.next();
            return;
        }
        let problem = if n.trim().is_empty() {
            Some(tr!(t, "shell-users-need-name"))
        } else if !crate::people::valid_user_name(&u) {
            Some(tr!(t, "shell-users-bad-user-name"))
        } else if crate::people::people().iter().any(|q| q.user == u) {
            Some(tr!(t, "shell-users-taken"))
        } else if p.is_empty() {
            Some(tr!(t, "shell-users-need-password"))
        } else if p != again {
            Some(tr!(t, "shell-password-not-same"))
        } else {
            None
        };
        if let Some(w) = problem {
            self.note.replace(Some(w));
            self.redraw();
            return;
        }
        self.busy.set(true);
        self.note.replace(None);
        self.redraw();
        let me = Rc::clone(self);
        let user = u.clone();
        crate::people::add_user(n.trim(), &u, true, Some(&p), move |r| {
            me.busy.set(false);
            match r {
                Ok(()) => {
                    // Forget the password once it is set.
                    me.typed.borrow_mut()[2].clear();
                    me.typed.borrow_mut()[3].clear();
                    me.made.replace(Some((user, true)));
                    me.after_made(false);
                }
                Err(_) => {
                    me.note.replace(Some(tr!(me.text, "shell-users-failed")));
                    me.redraw();
                }
            }
        });
    }

    /// The size of the whole screen, for the tour's pictures.
    pub fn set_screen(&self, width: i32, height: i32) {
        if width > 0 && height > 0 {
            self.screen.set((width, height));
        }
    }

    /// The page, filling the screen below the bar.
    pub fn body(self: &Rc<Self>, ui: &Ui, width: i32, redraw: Rc<dyn Fn()>) -> gtk4::Widget {
        self.redraw.replace(Some(redraw));
        let t = &self.text;
        let gap = ui.tokens.gap as i32;
        let page = gtk4::Box::new(gtk4::Orientation::Vertical, gap * 2);
        page.add_css_class("ki-page");
        page.set_vexpand(true);
        let Some(step) = self.steps.borrow().get(self.at.get()).copied() else {
            return page.upcast();
        };
        // Typing a PIN fills the page.
        if step == Step::Pin && self.pin_typing.get() > 0 {
            page.append(&self.pin_pad(ui));
            return page.upcast();
        }
        let in_tour = step == Step::Tour;

        // Step 2 of 4, and Skip; hold Skip to skip everything.
        let top = gtk4::Box::new(gtk4::Orientation::Horizontal, gap);
        let count = if in_tour {
            tr!(
                t,
                "shell-setup-tour-count",
                slide = self.slide.get() + 1,
                slides = SLIDES.len()
            )
        } else {
            tr!(
                t,
                "shell-setup-step-count",
                step = self.at.get() + 1,
                steps = self.steps.borrow().len()
            )
        };
        let where_ = ui.text_label(&count);
        where_.set_hexpand(true);
        top.append(&where_);
        let skip = ui.button(&tr!(t, "shell-setup-skip"), false);
        {
            let me = Rc::clone(self);
            skip.connect_clicked(move |_| {
                let at_user = me.steps.borrow().get(me.at.get()) == Some(&Step::User);
                if at_user && me.made.borrow().is_none() {
                    me.make_reader(false);
                } else {
                    me.next();
                }
            });
        }
        {
            let me = Rc::clone(self);
            ui.on_hold(
                &skip,
                &tr!(t, "shell-setup-skip"),
                Rc::new(move || me.finish(true)),
            );
        }
        skip.update_property(&[gtk4::accessible::Property::Description(&tr!(
            t,
            "shell-setup-skip-hold"
        ))]);
        top.append(&skip);
        page.append(&top);
        if !in_tour {
            page.append(&self.progress());
        }

        let (title, words) = match step {
            Step::Language => (
                tr!(t, "shell-setup-language-title"),
                tr!(t, "shell-setup-language-words"),
            ),
            Step::User => (
                tr!(t, "shell-setup-me-title"),
                tr!(t, "shell-setup-me-words"),
            ),
            Step::Start => (
                tr!(t, "shell-start-title"),
                tr!(t, "shell-setup-start-words"),
            ),
            Step::Pin if self.updating => (
                tr!(t, "shell-setup-pin-title"),
                tr!(t, "shell-setup-pin-words"),
            ),
            Step::Pin => (
                tr!(t, "shell-setup-pin-new-title"),
                tr!(t, "shell-setup-pin-new-words"),
            ),
            Step::Reading => (
                tr!(t, "shell-reading-title"),
                tr!(t, "shell-setup-reading-words"),
            ),
            // The Wi-Fi step needs no words under its title (the owner, 2026-12-24).
            Step::Restore => (
                tr!(t, "shell-setup-restore-title"),
                tr!(t, "shell-setup-restore-words"),
            ),
            Step::Wifi => (tr!(t, "shell-setup-wifi-title"), String::new()),
            Step::Sync => (
                tr!(t, "shell-setup-sync-title"),
                tr!(t, "shell-setup-sync-words"),
            ),
            Step::Catalogs => (
                tr!(t, "shell-setup-catalogs-title"),
                tr!(t, "shell-setup-catalogs-words"),
            ),
            // The form says what to type; words under the title would push Next off the screen.
            Step::OwnServer => (tr!(t, "shell-setup-own-title"), String::new()),
            Step::Comfort => (
                tr!(t, "shell-setup-comfort-title"),
                tr!(t, "shell-setup-comfort-words"),
            ),
            Step::Tour => self.slide_words(),
        };
        let heading = ui.text_label(&title);
        heading.add_css_class("ki-big-title");
        heading.set_accessible_role(gtk4::AccessibleRole::Heading);
        heading.set_wrap(true);
        heading.set_size_request(width, -1);
        if in_tour {
            heading.set_xalign(0.5);
        }
        let sub = ui.paragraph(&words);
        sub.set_size_request(width, -1);
        if in_tour {
            sub.set_xalign(0.5);
            sub.set_justify(gtk4::Justification::Center);
        }
        let head = gtk4::Box::new(gtk4::Orientation::Vertical, gap / 2);
        head.append(&heading);
        if !words.is_empty() {
            head.append(&sub);
        }
        page.append(&head);

        let content = gtk4::Box::new(gtk4::Orientation::Vertical, gap * 2);
        content.set_vexpand(true);
        let mut unseen: Option<gtk4::Widget> = None;
        match step {
            Step::Language => self.language(ui, &content),
            Step::User => self.user_step(ui, &content),
            Step::Start => self.start_step(ui, &content),
            Step::Pin => self.pin_step(ui, &content),
            Step::Reading => self.reading_step(ui, &content),
            Step::Restore => self.restore_step(ui, &content),
            Step::Wifi => self.wifi_step(ui, &content),
            Step::Sync => self.sync_step(ui, &content, width),
            Step::Catalogs => self.catalogs(ui, &content),
            Step::OwnServer => self.own_server(ui, &content),
            Step::Comfort => self.comfort(ui, &content, width),
            Step::Tour => unseen = Some(self.tour(ui, &content)),
        }
        page.append(&content);
        if let Some(n) = self.note.borrow().as_ref() {
            let l = ui.paragraph(n);
            l.set_size_request(width, -1);
            page.append(&l);
        }

        // Back and Next, Next twice as wide (SetupCatalogs.png).
        let bottom = gtk4::Grid::new();
        bottom.set_column_homogeneous(true);
        bottom.set_column_spacing(u32::try_from(gap * 2).unwrap_or(16));
        let first = self.at.get() == 0 && self.slide.get() == 0;
        if !first {
            let back = ui.button(&tr!(t, "shell-setup-back"), false);
            let me = Rc::clone(self);
            back.connect_clicked(move |_| {
                if in_tour && me.slide.get() > 0 {
                    me.slide.set(me.slide.get() - 1);
                    me.redraw();
                } else {
                    let at = me.at.get().saturating_sub(1);
                    me.go(at);
                }
            });
            bottom.attach(&back, 0, 0, 1, 1);
        }
        let last_slide = in_tour && self.slide.get() + 1 >= SLIDES.len();
        let next_words = if last_slide {
            tr!(t, "shell-setup-start-reading")
        } else {
            tr!(t, "shell-setup-next")
        };
        let next = ui.button(&next_words, true);
        {
            let me = Rc::clone(self);
            next.connect_clicked(move |_| {
                if in_tour && me.slide.get() + 1 < SLIDES.len() {
                    me.slide.set(me.slide.get() + 1);
                    me.redraw();
                } else if me.steps.borrow().get(me.at.get()) == Some(&Step::User) {
                    me.make_user();
                } else {
                    me.next();
                }
            });
        }
        if first {
            bottom.attach(&next, 0, 0, 3, 1);
        } else {
            bottom.attach(&next, 1, 0, 2, 1);
        }
        page.append(&bottom);
        match unseen {
            // The tour's page at full size lies under the slide, unseen, so its picture can be
            // drawn.
            Some(u) => {
                let o = gtk4::Overlay::new();
                let base = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
                base.set_vexpand(true);
                base.set_hexpand(true);
                o.set_child(Some(&base));
                o.add_overlay(&u);
                // The slide hides the page under it.
                let over = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
                over.add_css_class("ki-over");
                over.append(&page);
                o.add_overlay(&over);
                o.upcast()
            }
            None => page.upcast(),
        }
    }

    /// How far through: one part filled for each step done.
    fn progress(&self) -> gtk4::Box {
        let bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        bar.add_css_class("ki-progress");
        bar.set_homogeneous(true);
        bar.set_overflow(gtk4::Overflow::Hidden);
        for i in 0..self.steps.borrow().len() {
            let part = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
            if i <= self.at.get() {
                part.add_css_class("done");
            }
            bar.append(&part);
        }
        bar.set_accessible_role(gtk4::AccessibleRole::Presentation);
        bar
    }

    // ----- 1 Language -----

    fn language(self: &Rc<Self>, ui: &Ui, content: &gtk4::Box) {
        let now = self.text.language();
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        let mut first: Option<gtk4::CheckButton> = None;
        for l in offered_languages(&koreink_text::locale_dirs()) {
            let chosen = l.tag == now.to_string() || l.tag == now.language.as_str();
            let b = ui.choice(
                &Choice {
                    name: l.name.clone(),
                    note: String::new(),
                },
                chosen,
                first.as_ref(),
            );
            b.add_css_class("ki-row");
            first.get_or_insert_with(|| b.clone());
            let me = Rc::clone(self);
            b.connect_toggled(move |b| {
                if !b.is_active() || chosen {
                    return;
                }
                let Some(path) = crate::settings::path() else {
                    return;
                };
                // The rest of first start is in the new language at once (docs/18).
                let saved = crate::settings::save_language(&path, Some(&l.tag)).and_then(|()| {
                    crate::settings::save_text_value(&path, "setup_step", Step::Language.key())
                });
                let e = match saved {
                    Ok(()) => crate::shell::start_again(),
                    Err(e) => e,
                };
                me.note.replace(Some(tr!(
                    me.text,
                    "shell-not-saved",
                    reason = e.to_string()
                )));
                me.redraw();
            });
            panel.append(&b);
        }
        content.append(&panel);
    }

    // ----- A new device: who it is for, and what opens -----

    fn user_step(self: &Rc<Self>, ui: &Ui, content: &gtk4::Box) {
        let t = &self.text;
        let names = [
            tr!(t, "shell-users-name"),
            tr!(t, "shell-users-user-name"),
            tr!(t, "shell-password-title"),
            tr!(t, "shell-setup-password-again"),
        ];
        let mut entries: Vec<gtk4::Entry> = Vec::new();
        for (i, name) in names.iter().enumerate() {
            let field = ui.text_field(name, "");
            if let Some(e) = field.last_child().and_downcast::<gtk4::Entry>() {
                if i >= 2 {
                    ui.password(&e);
                }
                e.set_text(&self.typed.borrow()[i]);
                e.set_sensitive(!self.busy.get());
                let me = Rc::clone(self);
                e.connect_changed(move |e| {
                    me.typed.borrow_mut()[i] = e.text().to_string();
                });
                entries.push(e);
            }
            content.append(&field);
        }
        // The user name follows the name until it is typed in itself.
        if let (Some(n), Some(u)) = (entries.first(), entries.get(1)) {
            let u = u.clone();
            n.connect_changed(move |n| {
                if u.text().is_empty() || !u.has_focus() {
                    u.set_text(&crate::people::user_name_from(&n.text()));
                }
            });
        }
        let skip = ui.paragraph(&tr!(t, "shell-setup-me-skip"));
        skip.add_css_class("ki-note");
        content.append(&skip);
    }

    fn start_step(self: &Rc<Self>, ui: &Ui, content: &gtk4::Box) {
        use koreink_start::Start;
        let t = &self.text;
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        let mut first: Option<gtk4::CheckButton> = None;
        for (start, name, note) in [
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
        ] {
            let chosen = self.start.get() == start;
            let b = ui.choice(&Choice { name, note }, chosen, first.as_ref());
            b.add_css_class("ki-row");
            first.get_or_insert_with(|| b.clone());
            let me = Rc::clone(self);
            b.connect_toggled(move |b| {
                if b.is_active() && me.start.get() != start {
                    me.start.set(start);
                    me.redraw();
                }
            });
            panel.append(&b);
        }
        content.append(&panel);
        self.after_sleep(ui, content);
    }

    /// After Sleep: as left, Reading mode, or ask. Kept in this account's settings, which go
    /// to the person at the end of a new device's setup.
    fn after_sleep(self: &Rc<Self>, ui: &Ui, content: &gtk4::Box) {
        use crate::people::{AfterSleep, ReadingMode};
        let t = &self.text;
        let rm = ReadingMode::saved();
        let after = ui.heading(&tr!(t, "shell-reading-after-sleep"));
        after.set_xalign(0.0);
        content.append(&after);
        let names: Vec<String> = AfterSleep::ALL
            .iter()
            .map(|a| match a {
                AfterSleep::AsLeft => tr!(t, "shell-reading-as-left"),
                AfterSleep::Reading => tr!(t, "shell-reading-title"),
                AfterSleep::Ask => tr!(t, "shell-reading-ask"),
            })
            .collect();
        let at = AfterSleep::ALL
            .iter()
            .position(|a| *a == rm.after_sleep)
            .unwrap_or(1);
        let row = ui.segments(&names, at);
        let mut child = row.first_child();
        let mut i = 0;
        while let Some(c) = child {
            if let Some(b) = c.downcast_ref::<gtk4::Button>() {
                let me = Rc::clone(self);
                let which = AfterSleep::ALL.get(i).copied();
                b.connect_clicked(move |_| {
                    let Some(a) = which else { return };
                    if let Some(p) = crate::settings::path() {
                        let mut rm = ReadingMode::load(&p);
                        rm.after_sleep = a;
                        if let Err(e) = rm.save(&p) {
                            me.note.replace(Some(tr!(
                                me.text,
                                "shell-not-saved",
                                reason = e.to_string()
                            )));
                        }
                    }
                    me.redraw();
                });
            }
            i += 1;
            child = c.next_sibling();
        }
        content.append(&row);
    }

    // ----- New in v2, for someone updating: a PIN, and Reading mode -----

    fn pin_step(self: &Rc<Self>, ui: &Ui, content: &gtk4::Box) {
        let t = &self.text;
        if crate::people::pin_status().is_some_and(|s| s.has_pin) {
            content.append(&ui.paragraph(&tr!(t, "shell-setup-pin-done")));
            return;
        }
        content.append(&ui.paragraph(&tr!(t, "shell-pin-about")));
        let set = ui.button(&tr!(t, "shell-pin-set"), false);
        set.set_halign(gtk4::Align::Start);
        let me = Rc::clone(self);
        set.connect_clicked(move |_| {
            me.note.replace(None);
            me.pin_typing.set(1);
            me.redraw();
        });
        content.append(&set);
    }

    /// The pad for a new PIN, typed twice, then set through pkexec, which asks for the
    /// password in the permission dialog.
    fn pin_pad(self: &Rc<Self>, ui: &Ui) -> gtk4::Box {
        let t = &self.text;
        let step = self.pin_typing.get();
        let me = Rc::clone(self);
        let open: Rc<dyn Fn(String)> = Rc::new(move |typed| {
            if me.pin_typing.get() == 1 {
                match crate::people::check_new_pin(&typed) {
                    Ok(()) => {
                        me.pad.clear();
                        me.pin_first.replace(typed);
                        me.pin_typing.set(2);
                    }
                    Err(r) => me.pad.say(crate::unlock::refused_words(&me.text, r)),
                }
                me.redraw();
            } else if typed == *me.pin_first.borrow() {
                me.pad.clear();
                me.busy.set(true);
                me.redraw();
                let me2 = Rc::clone(&me);
                crate::people::change_own_pin(Some(typed), move |r| {
                    me2.busy.set(false);
                    me2.pin_typing.set(0);
                    me2.pin_first.replace(String::new());
                    if let Err(e) = r {
                        me2.note
                            .replace(Some(crate::unlock::refused_words(&me2.text, e)));
                    }
                    me2.redraw();
                });
            } else {
                me.pad.clear();
                me.pin_first.replace(String::new());
                me.pin_typing.set(1);
                me.pad.say(tr!(me.text, "shell-pin-not-same"));
                me.redraw();
            }
        });
        let me = Rc::clone(self);
        let back: Rc<dyn Fn()> = Rc::new(move || {
            me.pin_typing.set(0);
            me.pin_first.replace(String::new());
            me.redraw();
        });
        let me = Rc::clone(self);
        let redraw: Rc<dyn Fn()> = Rc::new(move || me.redraw());
        self.pad.page(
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
                back: Some(back),
                checking: self.busy.get(),
                password_too: false,
                redraw,
                forgot: None,
            },
        )
    }

    fn reading_step(self: &Rc<Self>, ui: &Ui, content: &gtk4::Box) {
        use crate::people::ReadingMode;
        let t = &self.text;
        let rm = ReadingMode::saved();
        let on = ui.switch_row(&tr!(t, "shell-users-reading-open"), rm.on);
        on.add_css_class("ki-row");
        if let Some(sw) = on.last_child().and_downcast::<gtk4::ToggleButton>() {
            sw.set_sensitive(!self.busy.get());
            let me = Rc::clone(self);
            sw.connect_toggled(move |b| {
                let want = b.is_active();
                if want == ReadingMode::saved().on {
                    return;
                }
                me.busy.set(true);
                let me2 = Rc::clone(&me);
                crate::people::turn_reading_mode(want, move |r| {
                    me2.busy.set(false);
                    if r.is_err() {
                        me2.note
                            .replace(Some(tr!(me2.text, "shell-users-not-allowed")));
                    }
                    me2.redraw();
                });
            });
        }
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        panel.append(&on);
        content.append(&panel);
        if !rm.on {
            return;
        }
        self.after_sleep(ui, content);
    }

    // ----- 2 Catalogs -----

    // ----- Wi-Fi -----

    /// The five strongest networks; a tap joins one, or asks for its password below the list.
    fn wifi_step(self: &Rc<Self>, ui: &Ui, content: &gtk4::Box) {
        let t = &self.text;
        let Some(w) = self.wifi.clone() else { return };
        if !w.enabled() {
            let on = ui.button(&tr!(t, "shell-setup-wifi-on"), true);
            let me = Rc::clone(self);
            on.connect_clicked(move |_| {
                w.set_enabled(true);
                me.redraw_in(std::time::Duration::from_secs(2));
            });
            on.set_halign(gtk4::Align::Start);
            content.append(&on);
            return;
        }
        let networks: Vec<crate::wifi::Network> = w.networks().into_iter().take(5).collect();
        if networks.is_empty() {
            content.append(&ui.paragraph(&tr!(t, "shell-wifi-looking")));
            w.scan();
            self.redraw_in(std::time::Duration::from_secs(3));
            return;
        }
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        let picked = self.picked.borrow().clone();
        for n in networks {
            let state = if n.active {
                tr!(t, "shell-wifi-connected")
            } else if n.saved.is_some() {
                tr!(t, "shell-wifi-saved")
            } else if !n.secured {
                tr!(t, "shell-wifi-open")
            } else {
                String::new()
            };
            let row = ui.row(&n.ssid, &state, false);
            if picked.as_deref() == Some(n.ssid.as_str()) {
                row.add_css_class("selected");
            }
            let me = Rc::clone(self);
            row.connect_clicked(move |_| {
                if n.active {
                    return;
                }
                if n.saved.is_some() || !n.secured {
                    me.picked.replace(None);
                    me.join_wifi(&n, None);
                } else {
                    me.note.replace(None);
                    me.picked.replace(Some(n.ssid.clone()));
                    me.redraw();
                }
            });
            panel.append(&row);
        }
        content.append(&panel);
        if let Some(name) = picked {
            let field = ui.text_field(&tr!(t, "shell-wifi-password"), "");
            let entry = field.last_child().and_downcast::<gtk4::Entry>();
            if let Some(e) = &entry {
                ui.password(e);
            }
            content.append(&field);
            let join = ui.button(&tr!(t, "shell-wifi-join"), true);
            join.set_halign(gtk4::Align::End);
            let me = Rc::clone(self);
            let typed = entry.clone();
            let go = Rc::new(move || {
                let pw = typed
                    .as_ref()
                    .map(|e| e.text().to_string())
                    .unwrap_or_default();
                let n = me
                    .wifi
                    .as_ref()
                    .and_then(|w| w.networks().into_iter().find(|n| n.ssid == name));
                me.picked.replace(None);
                if let Some(n) = n {
                    me.join_wifi(&n, Some(&pw));
                }
            });
            let g = go.clone();
            join.connect_clicked(move |_| g());
            if let Some(e) = &entry {
                e.connect_activate(move |_| go());
                e.grab_focus();
            }
            content.append(&join);
        }
    }

    fn join_wifi(self: &Rc<Self>, n: &crate::wifi::Network, password: Option<&str>) {
        let Some(w) = self.wifi.clone() else { return };
        let t = &self.text;
        let note = match w.join(n, password) {
            Ok(()) => tr!(t, "shell-wifi-joining", network = n.ssid.as_str()),
            Err(e) => tr!(
                t,
                "shell-wifi-failed",
                network = n.ssid.as_str(),
                reason = e
            ),
        };
        self.note.replace(Some(note));
        self.redraw();
        let me = Rc::clone(self);
        let name = n.ssid.clone();
        glib::timeout_add_local_once(std::time::Duration::from_secs(5), move || {
            let joined = me.wifi.as_ref().and_then(crate::wifi::Wifi::connected);
            let t = &me.text;
            me.note
                .replace(Some(if joined.as_deref() == Some(name.as_str()) {
                    tr!(t, "shell-wifi-joined", network = name.as_str())
                } else {
                    tr!(t, "shell-wifi-not-joined", network = name.as_str())
                }));
            me.redraw();
        });
    }

    /// Sign in to the owner's own sync server, as in Settings > Accounts (D85).
    fn sync_step(self: &Rc<Self>, ui: &Ui, content: &gtk4::Box, width: i32) {
        let weak = Rc::downgrade(self);
        let redraw: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(me) = weak.upgrade() {
                me.redraw();
            }
        });
        for part in self.settings.setup_sync_parts(ui, width, redraw) {
            content.append(&part);
        }
    }

    /// My Own Server on or off: the step that adds it comes right after Catalogs (D86).
    fn set_own(self: &Rc<Self>, on: bool) {
        self.own.set(on);
        let mut steps = self.steps.borrow_mut();
        let there = steps.iter().position(|s| *s == Step::OwnServer);
        match (on, there) {
            (true, None) => {
                if let Some(i) = steps.iter().position(|s| *s == Step::Catalogs) {
                    steps.insert(i + 1, Step::OwnServer);
                }
            }
            (false, Some(i)) => {
                steps.remove(i);
            }
            _ => {}
        }
        drop(steps);
        self.redraw();
    }

    /// Add the owner's own OPDS server, with the same form as Add Source in Catalog.
    fn own_server(self: &Rc<Self>, ui: &Ui, content: &gtk4::Box) {
        let Some(catalog) = &self.catalog else { return };
        let weak = Rc::downgrade(self);
        let redraw: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(me) = weak.upgrade() {
                me.redraw();
            }
        });
        catalog.setup_add(ui, content, redraw);
    }

    fn redraw_in(self: &Rc<Self>, wait: std::time::Duration) {
        let me = Rc::clone(self);
        glib::timeout_add_local_once(wait, move || me.redraw());
    }

    fn catalogs(self: &Rc<Self>, ui: &Ui, content: &gtk4::Box) {
        let t = &self.text;
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        let rows: [(&str, String, String, &Cell<bool>); 2] = [
            (
                "books",
                tr!(t, "shell-setup-free-books"),
                tr!(t, "shell-setup-free-books-note"),
                &self.free,
            ),
            (
                "globe",
                tr!(t, "shell-setup-own-server"),
                tr!(t, "shell-setup-own-server-note"),
                &self.own,
            ),
        ];
        for (icon, name, note, cell) in rows {
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
            row.add_css_class("ki-row");
            row.append(&ui.icon(icon, 6.0));
            let words = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            words.set_valign(gtk4::Align::Center);
            words.set_hexpand(true);
            let n = ui.text_label(&name);
            n.add_css_class("ki-heading");
            words.append(&n);
            words.append(&ui.text_label(&note));
            row.append(&words);
            let sw = ui.switch(&name, cell.get());
            sw.set_valign(gtk4::Align::Center);
            let me = Rc::clone(self);
            let is_free = icon == "books";
            sw.connect_toggled(move |b| {
                if is_free {
                    me.free.set(b.is_active());
                } else {
                    me.set_own(b.is_active());
                }
            });
            row.append(&sw);
            panel.append(&row);
        }
        content.append(&panel);
    }

    // ----- 3 Reading comfort -----

    fn comfort(self: &Rc<Self>, ui: &Ui, content: &gtk4::Box, width: i32) {
        let t = &self.text;
        let conf = reader_conf();
        let mut look = conf.as_deref().map(ReaderLook::read).unwrap_or_default();
        // The font is Settings > Fonts' font for books, which the built-in reader follows.
        look.font = self.settings.fonts().book_font;
        // The sample, as the built-in reader would set it on this screen.
        let sample = ui.paragraph(&tr!(t, "shell-setup-sample"));
        sample.set_size_request(width - ui.tokens.row_padding as i32 * 2, -1);
        let attrs = gtk4::pango::AttrList::new();
        attrs.insert(gtk4::pango::AttrString::new_family(&look.font));
        let short = content
            .root()
            .map(|r| r.width().min(r.height()))
            .filter(|s| *s > 0)
            .unwrap_or(600);
        let px = f64::from(look.size) * f64::from(short) / 600.0;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a font size in Pango units"
        )]
        attrs.insert(gtk4::pango::AttrSize::new_size_absolute(
            (px * f64::from(gtk4::pango::SCALE)) as i32,
        ));
        sample.set_attributes(Some(&attrs));
        sample.set_lines(5);
        sample.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        let frame = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        frame.add_css_class("ki-group");
        frame.set_overflow(gtk4::Overflow::Hidden);
        let pad = ui.tokens.row_padding as i32;
        sample.set_margin_start(pad);
        sample.set_margin_end(pad);
        sample.set_margin_top(pad);
        sample.set_margin_bottom(pad);
        frame.append(&sample);
        content.append(&frame);

        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        // Text size.
        let size_row = ui.stepper_row(
            &tr!(t, "shell-setup-text-size"),
            &tr!(t, "shell-setup-size-value", size = look.size),
        );
        let mut buttons = Vec::new();
        let mut c = size_row.first_child();
        while let Some(w) = c {
            c = w.next_sibling();
            collect_buttons(&w, &mut buttons);
        }
        if let [minus, plus] = buttons.as_slice() {
            for (b, d, can) in [
                (minus, -1i32, look.size > *SIZES.start()),
                (plus, 1, look.size < *SIZES.end()),
            ] {
                b.set_sensitive(can);
                let me = Rc::clone(self);
                b.connect_clicked(move |_| {
                    me.change_look(|l| {
                        l.size = l
                            .size
                            .saturating_add_signed(d)
                            .clamp(*SIZES.start(), *SIZES.end())
                    });
                });
            }
        }
        panel.append(&size_row);
        // Font, among those installed.
        let installed = installed_fonts(content);
        if installed.len() > 1 {
            let names: Vec<String> = installed
                .iter()
                .map(|f| f.split_whitespace().next().unwrap_or(f).to_owned())
                .collect();
            let at = installed.iter().position(|f| *f == look.font).unwrap_or(0);
            let seg = ui.segments(&names, at);
            let mut c = seg.first_child();
            for f in installed {
                let Some(w) = c else { break };
                c = w.next_sibling();
                if let Ok(b) = w.downcast::<gtk4::Button>() {
                    let me = Rc::clone(self);
                    b.connect_clicked(move |_| {
                        let f = f.clone();
                        me.change_look(move |l| l.font = f);
                    });
                }
            }
            panel.append(&self.setting(ui, &tr!(t, "shell-setup-font"), &seg));
        }
        // Light or dark.
        if let Some(dark) = self.settings.dark_now() {
            let seg = ui.segments(
                &[tr!(t, "shell-setup-light"), tr!(t, "shell-setup-dark")],
                usize::from(dark),
            );
            let mut c = seg.first_child();
            for want in [false, true] {
                let Some(w) = c else { break };
                c = w.next_sibling();
                if let Ok(b) = w.downcast::<gtk4::Button>() {
                    let me = Rc::clone(self);
                    b.connect_clicked(move |_| {
                        me.settings.set_dark_mode(want);
                        me.redraw();
                    });
                }
            }
            panel.append(&self.setting(ui, &tr!(t, "shell-setup-look"), &seg));
        }
        content.append(&panel);
    }

    fn setting(&self, ui: &Ui, name: &str, control: &gtk4::Box) -> gtk4::Box {
        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
        row.add_css_class("ki-row");
        let n = ui.text_label(name);
        n.set_hexpand(true);
        row.append(&n);
        control.set_valign(gtk4::Align::Center);
        control.set_size_request(ui.tokens.touch as i32 * 5, -1);
        row.append(control);
        row
    }

    /// Change the look of books for all books: the size in the built-in reader's file, the font
    /// in Settings > Fonts.
    fn change_look(self: &Rc<Self>, f: impl FnOnce(&mut ReaderLook)) {
        let Some(file) = reader_conf() else { return };
        let mut look = ReaderLook::read(&file);
        look.font = self.settings.fonts().book_font;
        let before = look.font.clone();
        f(&mut look);
        let mut saved = look.write(&file);
        if look.font != before
            && let Some(path) = crate::settings::path()
        {
            let mut fonts = crate::fonts::Fonts::load(&path);
            fonts.book_font = look.font.clone();
            saved = saved.and(fonts.save(&path));
            // Readers that follow the offered font see the new one.
            self.settings.fonts_changed();
        }
        if let Err(e) = saved {
            self.note.replace(Some(tr!(
                self.text,
                "shell-not-saved",
                reason = e.to_string()
            )));
        }
        self.redraw();
    }

    // ----- 4 Tour -----

    fn slide_words(&self) -> (String, String) {
        let slide = SLIDES
            .get(self.slide.get())
            .copied()
            .unwrap_or(crate::tour::Slide::Home);
        // Slide 2 also says that in Reading mode the gear is a lock (docs/18).
        let locked =
            crate::people::ReadingMode::saved().on && crate::people::pin_status().is_some();
        crate::tour::words(&self.text, slide, locked)
    }

    /// The slide's picture, and the full-size page behind it.
    fn tour(&self, ui: &Ui, content: &gtk4::Box) -> gtk4::Widget {
        let slide = SLIDES
            .get(self.slide.get())
            .copied()
            .unwrap_or(crate::tour::Slide::Home);
        let (width, height) = self.screen.get();
        let shown = crate::tour::show(ui, slide, width, height);
        shown.picture.set_vexpand(true);
        shown.picture.set_valign(gtk4::Align::Center);
        shown.picture.set_halign(gtk4::Align::Center);
        content.append(&shown.picture);
        shown.unseen
    }
}

fn collect_buttons(w: &gtk4::Widget, out: &mut Vec<gtk4::Button>) {
    if let Ok(b) = w.clone().downcast::<gtk4::Button>() {
        out.push(b);
        return;
    }
    let mut c = w.first_child();
    while let Some(ch) = c {
        c = ch.next_sibling();
        collect_buttons(&ch, out);
    }
}

/// The fonts for books that are installed, in the order offered.
fn installed_fonts(w: &impl IsA<gtk4::Widget>) -> Vec<String> {
    let families: Vec<String> = w
        .pango_context()
        .list_families()
        .iter()
        .map(|f| f.name().to_string())
        .collect();
    BOOK_FONTS
        .iter()
        .filter(|f| families.iter().any(|n| n == *f))
        .map(|f| (*f).to_owned())
        .collect()
}

/// The built-in reader's settings for all books: `~/.config/koreink/reader.conf`.
fn reader_conf() -> Option<PathBuf> {
    crate::settings::path().and_then(|p| p.parent().map(|d| d.join("reader.conf")))
}

/// The part of the built-in reader's look that first start sets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReaderLook {
    /// Text size, in the reader's unit (`SIZES`).
    pub size: u32,
    /// Font for books, kept in Settings > Fonts rather than the reader's file.
    pub font: String,
}

impl Default for ReaderLook {
    fn default() -> Self {
        ReaderLook {
            size: 22,
            font: BOOK_FONTS[0].to_owned(),
        }
    }
}

impl ReaderLook {
    /// Read `file`, in the reader's `key = value` form; what is missing keeps its default.
    pub fn read(file: &Path) -> ReaderLook {
        let mut look = ReaderLook::default();
        let Ok(text) = std::fs::read_to_string(file) else {
            return look;
        };
        let in_points = !text.lines().any(|l| l.trim() == SIZE_UNIT);
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let v = v.trim();
            if k.trim() == "copt_font_size"
                && let Some(n) = v.parse::<f64>().ok().filter(|n| n.is_finite())
            {
                // 12 points was the reader's default, as 22 is now.
                let n = if in_points { n * 22.0 / 12.0 } else { n };
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "clamped"
                )]
                let n = n
                    .round()
                    .clamp(f64::from(*SIZES.start()), f64::from(*SIZES.end()))
                    as u32;
                look.size = n;
            }
        }
        look
    }

    /// Write the size into `file`, keeping its other lines. A font for all books from an earlier
    /// first start is taken out, so the reader follows Settings > Fonts.
    pub fn write(&self, file: &Path) -> std::io::Result<()> {
        let old = std::fs::read_to_string(file).unwrap_or_default();
        let mut lines: Vec<String> = old
            .lines()
            .filter(|l| {
                let k = l.split_once('=').map(|(k, _)| k.trim());
                !matches!(
                    k,
                    Some("copt_font_size" | "font_face" | "koreink_size_unit")
                )
            })
            .map(str::to_owned)
            .collect();
        lines.push(format!("copt_font_size = {}", self.size)); // text-check: not for people (a settings file)
        lines.push(SIZE_UNIT.to_owned());
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = file.with_extension("conf.new");
        std::fs::write(&tmp, lines.join("\n") + "\n")?;
        std::fs::rename(&tmp, file)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn reader_look_keeps_the_readers_other_settings() {
        let d = std::env::temp_dir().join(format!("koreink-setup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let f = d.join("reader.conf");
        assert_eq!(ReaderLook::read(&f), ReaderLook::default());
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            &f,
            "# by the reader\ncopt_line_spacing = 120\ncopt_font_size = 99\n",
        )
        .unwrap();
        assert_eq!(ReaderLook::read(&f).size, 72, "clamped");
        // A size in points from an earlier version: 12 points is 22 now.
        let old = d.join("old.conf");
        std::fs::write(&old, "copt_font_size = 12\n").unwrap();
        assert_eq!(ReaderLook::read(&old).size, 22);
        let look = ReaderLook {
            size: 14,
            font: "Bitter".into(),
        };
        look.write(&f).unwrap();
        assert_eq!(ReaderLook::read(&f).size, 14);
        let text = std::fs::read_to_string(&f).unwrap();
        assert!(text.contains("copt_line_spacing = 120") && text.contains("# by the reader"));
        assert_eq!(text.matches("copt_font_size").count(), 1);
        assert_eq!(text.matches(SIZE_UNIT).count(), 1);
        look.write(&f).unwrap();
        let text = std::fs::read_to_string(&f).unwrap();
        assert_eq!(text.matches(SIZE_UNIT).count(), 1, "written once");
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// Where the first start's Bring Back a Backup? step stands (docs/24, D110).
#[derive(Debug, Clone)]
enum Restore {
    /// The backups found on cards and drives.
    List,
    /// Checking one.
    Checking(PathBuf, koreink_backup::Progress),
    /// Checked: whose it is.
    Ready(PathBuf, Box<koreink_backup::Manifest>),
    /// It cannot be brought back: why.
    Refused(String),
    /// Being brought back.
    Restoring(koreink_backup::Progress),
}

impl Setup {
    fn restore_busy(&self) -> bool {
        matches!(
            *self.restore.borrow(),
            Restore::Checking(..) | Restore::Restoring(_)
        )
    }

    /// Redraw while a backup is checked or brought back, at most every 2 seconds (docs/08).
    fn watch_restore(self: &Rc<Self>, progress: koreink_backup::Progress) {
        let me = Rc::clone(self);
        let mut shown = 0u8;
        gtk4::glib::timeout_add_seconds_local(2, move || {
            if !me.restore_busy() {
                return gtk4::glib::ControlFlow::Break;
            }
            let now = progress.percent();
            if now != shown {
                shown = now;
                me.redraw();
            }
            gtk4::glib::ControlFlow::Continue
        });
    }

    fn check_backup(self: &Rc<Self>, file: PathBuf) {
        let Some(places) = koreink_backup::Places::from_env() else {
            return;
        };
        let progress = koreink_backup::Progress::default();
        self.restore
            .replace(Restore::Checking(file.clone(), progress.clone()));
        self.redraw();
        self.watch_restore(progress.clone());
        let me = Rc::clone(self);
        gtk4::glib::MainContext::default().spawn_local(async move {
            let f = file.clone();
            let got =
                gtk4::gio::spawn_blocking(move || koreink_backup::check(&f, &places, &progress))
                    .await
                    .unwrap_or(Err(koreink_backup::ReadError::Stopped));
            if !matches!(&*me.restore.borrow(), Restore::Checking(p, _) if *p == file) {
                return;
            }
            me.restore.replace(match got {
                Ok(c) => Restore::Ready(file, Box::new(c.manifest)),
                Err(e) => Restore::Refused(crate::settings_tab::read_error_words(&me.text, &e)),
            });
            me.redraw();
        });
    }

    /// Bring the backup back, then carry on at the next step after Kore Ink starts again: the
    /// backup's settings say first start was done on the old device.
    fn bring_back(self: &Rc<Self>, file: PathBuf) {
        let Some(places) = koreink_backup::Places::from_env() else {
            return;
        };
        let progress = koreink_backup::Progress::default();
        self.restore.replace(Restore::Restoring(progress.clone()));
        self.redraw();
        self.watch_restore(progress.clone());
        let next = self
            .steps
            .borrow()
            .get(self.at.get() + 1)
            .map_or(Step::Tour.key(), |s| s.key());
        let me = Rc::clone(self);
        gtk4::glib::MainContext::default().spawn_local(async move {
            let got = gtk4::gio::spawn_blocking(move || {
                koreink_backup::restore(&file, &places, &progress)
            })
            .await
            .unwrap_or(Err(koreink_backup::ReadError::Stopped));
            match got {
                Ok(_) => {
                    if let Some(p) = crate::settings::path() {
                        let _ =
                            crate::settings::save_flag(&p, "setup_done", false).and_then(|()| {
                                crate::settings::save_text_value(&p, "setup_step", next)
                            });
                    }
                    let e = crate::shell::start_again();
                    me.restore.replace(Restore::List);
                    me.note.replace(Some(tr!(
                        me.text,
                        "shell-not-saved",
                        reason = e.to_string()
                    )));
                }
                Err(e) => {
                    let words = crate::settings_tab::read_error_words(&me.text, &e);
                    me.restore.replace(Restore::Refused(words));
                }
            }
            me.redraw();
        });
    }

    fn restore_step(self: &Rc<Self>, ui: &Ui, content: &gtk4::Box) {
        let t = &self.text;
        let state = self.restore.borrow().clone();
        match state {
            Restore::List => {
                let found = crate::settings_tab::found_backups();
                if found.is_empty() {
                    content.append(&ui.paragraph(&tr!(t, "shell-setup-restore-none")));
                    let again = ui.button(&tr!(t, "shell-setup-restore-look-again"), false);
                    let me = Rc::clone(self);
                    again.connect_clicked(move |_| me.redraw());
                    content.append(&again);
                    return;
                }
                let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
                panel.add_css_class("ki-group");
                panel.set_overflow(gtk4::Overflow::Hidden);
                for f in found.into_iter().take(5) {
                    let name = f
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let folder = f
                        .parent()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let b = ui.row(&name, &folder, true);
                    let me = Rc::clone(self);
                    b.connect_clicked(move |_| me.check_backup(f.clone()));
                    panel.append(&b);
                }
                content.append(&panel);
            }
            Restore::Checking(_, progress) => {
                content.append(&ui.progress(&tr!(
                    t,
                    "shell-backup-checking",
                    percent = u32::from(progress.percent())
                )));
            }
            Restore::Ready(file, manifest) => {
                content.append(&ui.paragraph(&crate::settings_tab::whose_words(t, &manifest)));
                content.append(&ui.paragraph(&tr!(t, "shell-backup-what-happens")));
                let go = ui.button(&tr!(t, "shell-backup-bring-back-now"), true);
                let me = Rc::clone(self);
                go.connect_clicked(move |_| me.bring_back(file.clone()));
                content.append(&go);
                let other = ui.button(&tr!(t, "shell-backup-choose-other"), false);
                let me = Rc::clone(self);
                other.connect_clicked(move |_| {
                    me.restore.replace(Restore::List);
                    me.redraw();
                });
                content.append(&other);
            }
            Restore::Refused(words) => {
                content.append(&ui.paragraph(&words));
                content.append(&ui.paragraph(&tr!(t, "shell-backup-nothing-changed")));
                let other = ui.button(&tr!(t, "shell-backup-choose-other"), false);
                let me = Rc::clone(self);
                other.connect_clicked(move |_| {
                    me.restore.replace(Restore::List);
                    me.redraw();
                });
                content.append(&other);
            }
            Restore::Restoring(progress) => {
                content.append(&ui.progress(&tr!(
                    t,
                    "shell-backup-restoring",
                    percent = u32::from(progress.percent())
                )));
            }
        }
    }
}
