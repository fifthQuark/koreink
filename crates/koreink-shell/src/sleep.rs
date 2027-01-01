// SPDX-License-Identifier: MIT OR Apache-2.0
//! Sleep, the sleep screen and the cover (docs/04, "Sleep, cover and battery"; docs/10, "Sleep
//! screen settings").
//!
//! The compositor asks the shell to sleep when the power key is pressed (`sleep`) or after the
//! time in Settings without input (`idle-sleep`), and reports the cover in its state. The shell
//! shows the sleep picture over everything, then asks logind to suspend. Where there is no
//! logind, as in the simulator, the picture stays until the power key or the cover wakes it.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{gio, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use koreink_text::{Text, tr};

use crate::ui::Ui;

/// What the sleep screen shows (docs/10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Picture {
    /// The cover of the book being read.
    #[default]
    Cover,
    /// The cover alone, filling the screen, with no words over it whatever Extra Information
    /// says (D80).
    CoverAlone,
    /// The screen as it was, under the extra information.
    Page,
    /// A white screen.
    Blank,
    /// A picture of the owner's own, chosen on the Sleep screen page (D85).
    Photo,
}

impl Picture {
    /// Every choice, in the order offered.
    pub const ALL: [Picture; 5] = [
        Picture::Cover,
        Picture::CoverAlone,
        Picture::Photo,
        Picture::Page,
        Picture::Blank,
    ];

    /// True for the choices that show the book's cover.
    pub fn shows_cover(self) -> bool {
        matches!(self, Picture::Cover | Picture::CoverAlone)
    }

    /// True for the choices that fill the screen with a picture, as Cover on the Screen says.
    pub fn is_fitted(self) -> bool {
        self.shows_cover() || self == Picture::Photo
    }

    fn word(self) -> &'static str {
        match self {
            Picture::Cover => "cover",
            Picture::CoverAlone => "cover-alone",
            Picture::Page => "page",
            Picture::Blank => "blank",
            Picture::Photo => "photo",
        }
    }
}

/// How the cover fills the sleep screen (Settings > Sleep screen, D84).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CoverFit {
    /// Fills the whole screen; the edges of a cover of another shape are cut off.
    #[default]
    Crop,
    /// The whole cover, as large as fits, with the page around it.
    Fit,
    /// Fills the whole screen, stretched to its shape.
    Stretch,
    /// The cover's own size, or smaller if it is larger than the screen.
    Original,
}

impl CoverFit {
    /// Every choice, in the order offered.
    pub const ALL: [CoverFit; 4] = [
        CoverFit::Crop,
        CoverFit::Fit,
        CoverFit::Stretch,
        CoverFit::Original,
    ];

    fn word(self) -> &'static str {
        match self {
            CoverFit::Crop => "crop",
            CoverFit::Fit => "fit",
            CoverFit::Stretch => "stretch",
            CoverFit::Original => "original",
        }
    }

    /// How GTK draws it.
    pub fn content_fit(self) -> gtk4::ContentFit {
        match self {
            CoverFit::Crop => gtk4::ContentFit::Cover,
            CoverFit::Fit => gtk4::ContentFit::Contain,
            CoverFit::Stretch => gtk4::ContentFit::Fill,
            CoverFit::Original => gtk4::ContentFit::ScaleDown,
        }
    }
}

/// Minutes offered for Sleep after; 0 is Never.
pub const SLEEP_AFTER: [u32; 6] = [5, 10, 15, 30, 60, 0];

/// Settings > Sleep and battery and Settings > Sleep screen, kept in `shell.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SleepSettings {
    /// Minutes without input before sleeping; 0 never.
    pub after: u32,
    /// Closing the cover sleeps.
    pub cover_sleeps: bool,
    /// Opening the cover wakes, when closing it put the device to sleep.
    pub cover_wakes: bool,
    /// The sleep picture.
    pub picture: Picture,
    /// How the cover fills the screen.
    pub fit: CoverFit,
    /// Extra information on the sleep picture.
    pub extra: bool,
    /// The book's title.
    pub title: bool,
    /// How to wake.
    pub how_to_wake: bool,
    /// The battery.
    pub battery: bool,
    /// When it went to sleep.
    pub when: bool,
    /// The reading journal from the CrossPoint Sync server (D91).
    pub journal: bool,
    /// Tell about a low battery (docs/04, "Low battery").
    pub low_on: bool,
    /// The first notice, in percent, a multiple of 5.
    pub low_first: u8,
    /// The second notice, lower than the first.
    pub low_again: u8,
}

impl Default for SleepSettings {
    fn default() -> Self {
        SleepSettings {
            after: 10,
            cover_sleeps: true,
            cover_wakes: true,
            picture: Picture::Cover,
            fit: CoverFit::Crop,
            extra: true,
            title: true,
            how_to_wake: true,
            battery: false,
            when: false,
            journal: false,
            low_on: true,
            low_first: 20,
            low_again: 10,
        }
    }
}

impl SleepSettings {
    /// Read from `shell.toml`; what is missing keeps its default.
    pub fn load(path: &Path) -> SleepSettings {
        use crate::settings::{flag_or, text_value};
        let d = SleepSettings::default();
        SleepSettings {
            after: text_value(path, "sleep_after")
                .and_then(|v| v.parse().ok())
                .filter(|m| SLEEP_AFTER.contains(m))
                .unwrap_or(d.after),
            cover_sleeps: flag_or(path, "cover_sleeps", d.cover_sleeps),
            cover_wakes: flag_or(path, "cover_wakes", d.cover_wakes),
            picture: text_value(path, "sleep_picture")
                .and_then(|w| Picture::ALL.into_iter().find(|p| p.word() == w))
                .unwrap_or(d.picture),
            fit: text_value(path, "sleep_cover_fit")
                .and_then(|w| CoverFit::ALL.into_iter().find(|f| f.word() == w))
                .unwrap_or(d.fit),
            extra: flag_or(path, "sleep_extra", d.extra),
            title: flag_or(path, "sleep_title", d.title),
            how_to_wake: flag_or(path, "sleep_how_to_wake", d.how_to_wake),
            battery: flag_or(path, "sleep_battery", d.battery),
            when: flag_or(path, "sleep_when", d.when),
            journal: flag_or(path, "sleep_journal", d.journal),
            low_on: flag_or(path, "low_battery", d.low_on),
            low_first: level(text_value(path, "low_first")).unwrap_or(d.low_first),
            low_again: level(text_value(path, "low_again")).unwrap_or(d.low_again),
        }
        .low_kept_apart()
    }

    /// Again is always lower than First, both between 5 and 50 in steps of 5.
    pub fn low_kept_apart(mut self) -> SleepSettings {
        self.low_first = self.low_first.clamp(10, 50);
        self.low_again = self.low_again.clamp(5, self.low_first - 5);
        self
    }

    /// Write to `shell.toml`, keeping its other settings.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        use crate::settings::{save_flag, save_text_value};
        save_text_value(path, "sleep_after", &self.after.to_string())?;
        save_flag(path, "cover_sleeps", self.cover_sleeps)?;
        save_flag(path, "cover_wakes", self.cover_wakes)?;
        save_text_value(path, "sleep_picture", self.picture.word())?;
        save_text_value(path, "sleep_cover_fit", self.fit.word())?;
        save_flag(path, "sleep_extra", self.extra)?;
        save_flag(path, "sleep_title", self.title)?;
        save_flag(path, "sleep_how_to_wake", self.how_to_wake)?;
        save_flag(path, "sleep_battery", self.battery)?;
        save_flag(path, "sleep_when", self.when)?;
        save_flag(path, "sleep_journal", self.journal)?;
        save_flag(path, "low_battery", self.low_on)?;
        save_text_value(path, "low_first", &self.low_first.to_string())?;
        save_text_value(path, "low_again", &self.low_again.to_string())
    }

    /// The command that tells the compositor when to ask for sleep.
    pub fn command(&self) -> serde_json::Value {
        serde_json::json!({ "cmd": "set-sleep-after", "value": self.after * 60 }) // text-check: not for people (control socket)
    }
}

/// A percent from the settings file: a multiple of 5.
fn level(v: Option<String>) -> Option<u8> {
    v?.trim().parse::<u8>().ok().filter(|p| p % 5 == 0)
}

/// Why the device went to sleep, which says how it wakes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The power key, or no input for a while.
    Power,
    /// The cover closed.
    Cover,
    /// The battery is almost empty: the device turns off (docs/04, "Low battery").
    Empty,
}

/// What is told about going to sleep and waking.
type Changed = Rc<dyn Fn(bool)>;

/// The sleep screen and its state.
pub struct Sleep {
    text: Rc<Text>,
    window: gtk4::ApplicationWindow,
    asleep: Cell<Option<Why>>,
    /// Asks to sleep right after waking are the key that woke the device: ignored for a moment.
    woke_at: Cell<Option<std::time::Instant>>,
    /// logind, when the system has it.
    logind: Option<gio::DBusConnection>,
    /// Keeps logind from handling the power key and the cover itself while the shell runs.
    _inhibit: Option<gio::UnixFDList>,
    /// Restyles when the theme changes.
    ui: RefCell<Ui>,
    /// logind's word that the device woke, kept while the shell runs.
    resumed: RefCell<Option<gio::SignalSubscription>>,
    /// Told true when the device goes to sleep and false when it wakes, such as for the light.
    changed: RefCell<Option<Changed>>,
    /// An update is being installed: the power key, the cover and the idle time do not sleep
    /// (docs/04, "closing waits for a running system update").
    held: Cell<bool>,
    /// The cover as the compositor last told it: closed, open, or no sensor.
    cover_closed: Cell<Option<bool>>,
    /// A clean refresh is under way in the compositor, so the device waits for it to sleep.
    cleaning: Cell<bool>,
    /// A sync pass runs before the device sleeps (Settings > Accounts, Sync Before Sleep).
    syncing: Cell<bool>,
}

impl std::fmt::Debug for Sleep {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sleep") // text-check: not for people (debug output)
            .field("asleep", &self.asleep.get())
            .field("logind", &self.logind.is_some())
            .finish_non_exhaustive()
    }
}

/// How long a cover's word that it opened is waited for after the device woke under it.
const COVER_WAIT: Duration = Duration::from_millis(1500);
/// Before sleeping: time for the clean refresh of the sleep picture to start and be reported.
const FIRST_WAIT: Duration = Duration::from_millis(1000);
/// How often a running clean is looked at.
const POLL: Duration = Duration::from_millis(250);
/// The longest wait for a clean, so a lost report never keeps the device awake.
const MAX_WAIT: Duration = Duration::from_secs(8);
/// After the clean: time for the panel to finish drawing the picture.
const DRAWN: Duration = Duration::from_millis(800);
/// The longest the device waits, asleep on the screen, for sync before it sleeps.
const SYNC_WAIT: Duration = Duration::from_secs(30);

/// logind on the system bus.
const LOGIND: &str = "org.freedesktop.login1"; // text-check: not for people (a D-Bus name)
const LOGIND_PATH: &str = "/org/freedesktop/login1"; // text-check: not for people (a D-Bus path)
const MANAGER: &str = "org.freedesktop.login1.Manager"; // text-check: not for people (a D-Bus name)

impl Sleep {
    /// The sleep screen, hidden, for `app`.
    pub fn new(app: &gtk4::Application, text: Rc<Text>, ui: Ui) -> Rc<Sleep> {
        let window = gtk4::ApplicationWindow::builder()
            .application(app)
            .title(tr!(text, "shell-sleep-title"))
            .decorated(false)
            .build();
        window.add_css_class("koreink");
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace(Some("koreink-sleep"));
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            window.set_anchor(edge, true);
        }
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::Exclusive);
        let logind = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE)
            .ok()
            .filter(can_suspend);
        let inhibit = logind.as_ref().and_then(inhibit);
        let sleep = Rc::new(Sleep {
            text,
            window,
            asleep: Cell::new(None),
            woke_at: Cell::new(None),
            logind,
            _inhibit: inhibit,
            ui: RefCell::new(ui),
            resumed: RefCell::new(None),
            changed: RefCell::new(None),
            held: Cell::new(false),
            cover_closed: Cell::new(None),
            cleaning: Cell::new(false),
            syncing: Cell::new(false),
        });
        if let Some(c) = &sleep.logind {
            let weak = Rc::downgrade(&sleep);
            let sub = c.subscribe_to_signal(
                Some(LOGIND),
                Some(MANAGER),
                Some("PrepareForSleep"),
                Some(LOGIND_PATH),
                None,
                gio::DBusSignalFlags::NONE,
                move |signal| {
                    let going = signal.parameters.get::<(bool,)>().is_some_and(|(g,)| g);
                    if !going && let Some(s) = weak.upgrade() {
                        s.resumed();
                    }
                },
            );
            sleep.resumed.replace(Some(sub));
        }
        sleep
    }

    /// The compositor's state: the cover and whether a clean is under way.
    pub fn note_state(&self, cover_closed: Option<bool>, cleaning: bool) {
        self.cover_closed.set(cover_closed);
        self.cleaning.set(cleaning);
    }

    /// The device woke. Asleep with the cover closed, it wakes only once the cover opens: the
    /// cover's own word comes a moment after the device wakes, so it is waited for, and if the
    /// cover is still closed the device goes back to sleep with the picture still shown. Any
    /// other sleep wakes at once (D83).
    fn resumed(self: &Rc<Self>) {
        if self.asleep.get() != Some(Why::Cover) {
            self.wake();
            return;
        }
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(COVER_WAIT, move || {
            let Some(s) = weak.upgrade() else { return };
            // The cover opening, or the power key, has woken it already.
            if s.asleep.get() != Some(Why::Cover) {
                return;
            }
            match (s.cover_closed.get(), s.logind.clone()) {
                (Some(true), Some(c)) => suspend(&c),
                _ => s.wake(),
            }
        });
    }

    /// Suspend, or turn off for an empty battery, once the sleep picture is drawn: after a
    /// moment for the clean refresh to start, then for as long as it runs, then a moment more for
    /// the panel to finish drawing the picture (D83). Also for as long as sync before sleep runs,
    /// up to `SYNC_WAIT` (D84). Never if the device woke meanwhile.
    fn stop_when_drawn(self: &Rc<Self>, c: gio::DBusConnection, waited: Duration) {
        let weak = Rc::downgrade(self);
        let step = if waited.is_zero() { FIRST_WAIT } else { POLL };
        glib::timeout_add_local_once(step, move || {
            let Some(s) = weak.upgrade() else { return };
            let waited = waited + step;
            match s.asleep.get() {
                None => {}
                Some(_)
                    if (s.cleaning.get() && waited < MAX_WAIT)
                        || (s.syncing.get() && waited < SYNC_WAIT) =>
                {
                    s.stop_when_drawn(c, waited);
                }
                Some(_) => {
                    let weak = Rc::downgrade(&s);
                    glib::timeout_add_local_once(DRAWN, move || {
                        match weak.upgrade().and_then(|s| s.asleep.get()) {
                            Some(Why::Empty) => power_off(&c),
                            Some(_) => suspend(&c),
                            None => {}
                        }
                    });
                }
            }
        });
    }

    /// Use these components from now on.
    pub fn set_ui(&self, ui: Ui) {
        *self.ui.borrow_mut() = ui;
    }

    /// Call `f` with true on going to sleep and false on waking.
    pub fn on_change(&self, f: Rc<dyn Fn(bool)>) {
        self.changed.replace(Some(f));
    }

    fn tell(&self, asleep: bool) {
        // Time asleep is not reading time (D91).
        crate::reading::asleep(asleep);
        let f = self.changed.borrow().clone();
        if let Some(f) = f {
            f(asleep);
        }
    }

    /// True while the sleep screen shows.
    pub fn asleep(&self) -> bool {
        self.asleep.get().is_some()
    }

    /// The power key: sleep, or wake when asleep.
    pub fn power(self: &Rc<Self>) {
        if self.asleep.get() == Some(Why::Empty) {
            // Turning off; nothing to wake.
            return;
        }
        if self.asleep() {
            self.wake();
        } else if self
            .woke_at
            .get()
            .is_none_or(|t| t.elapsed() > std::time::Duration::from_secs(2))
        {
            self.sleep(Why::Power);
        }
    }

    /// No input for the time in Settings: sleep, unless asleep already.
    pub fn idle(self: &Rc<Self>) {
        if !self.asleep() {
            self.sleep(Why::Power);
        }
    }

    /// The cover closed or opened, as the settings say.
    pub fn cover(self: &Rc<Self>, closed: bool) {
        let s = settings();
        if closed && s.cover_sleeps && !self.asleep() {
            self.sleep(Why::Cover);
        } else if !closed && s.cover_wakes && self.asleep.get() == Some(Why::Cover) {
            self.wake();
        }
    }

    /// While `on`, only an empty battery sleeps the device, as while an update installs.
    pub fn hold(&self, on: bool) {
        self.held.set(on);
    }

    /// Show the sleep picture, then suspend when the system can.
    pub fn sleep(self: &Rc<Self>, why: Why) {
        if self.held.get() && why != Why::Empty {
            return;
        }
        let s = settings();
        self.asleep.set(Some(why));
        let ui = self.ui.borrow().clone();
        let (w, h) = screen_size(&self.window);
        let content = picture(&ui, &self.text, &s, why, w, h);
        if s.picture == Picture::Page {
            self.window.add_css_class("ki-see-through");
        } else {
            self.window.remove_css_class("ki-see-through");
        }
        self.window.set_child(Some(&content));
        self.window.present();
        self.tell(true);
        // The picture is drawn once, cleanly, before the device stops.
        crate::shell::send(&self.text, &serde_json::json!({ "cmd": "refresh" })); // text-check: not for people (control socket)
        // Sync first, if Settings > Accounts says so; not for an empty battery (D84).
        if why != Why::Empty && koreink_sync::Account::load().on_sleep {
            self.syncing.set(true);
            let weak = Rc::downgrade(self);
            crate::sync_run::syncer().run(Some(Box::new(move || {
                if let Some(s) = weak.upgrade() {
                    s.syncing.set(false);
                }
            })));
        }
        if let Some(c) = self.logind.clone() {
            self.stop_when_drawn(c, Duration::ZERO);
        }
    }

    /// Hide the sleep picture.
    pub fn wake(&self) {
        if self.asleep.take().is_some() {
            self.woke_at.set(Some(std::time::Instant::now()));
            self.window.set_visible(false);
            self.window.set_child(None::<&gtk4::Widget>);
            self.tell(false);
            // The whole screen is drawn again cleanly once the sleep picture is gone, so no
            // trace of it or older pages stays (docs/04).
            let text = self.text.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
                crate::shell::send(&text, &serde_json::json!({ "cmd": "refresh" })); // text-check: not for people (control socket)
            });
        }
    }
}

/// A picture drawn as Cover on the Screen says.
fn fitted(t: &gtk4::gdk::Texture, fit: CoverFit) -> gtk4::Picture {
    let p = gtk4::Picture::for_paintable(t);
    p.set_content_fit(fit.content_fit());
    p.set_hexpand(true);
    p.set_vexpand(true);
    p
}

/// Where the owner's own sleep picture is kept: a copy, so it stays when the file it came
/// from is moved or deleted (D85).
pub fn photo_path() -> Option<std::path::PathBuf> {
    let p = glib::user_data_dir().join("koreink/sleep-picture"); // text-check: not for people
    p.is_file().then_some(p)
}

/// Where the reading journal from the sync server is kept between syncs (D91).
pub fn journal_path() -> std::path::PathBuf {
    glib::user_data_dir().join("koreink/sleep-journal.png") // text-check: not for people
}

/// Whether the reading journal can be offered: signed in to a server that speaks CrossPoint
/// Sync, with reading stats synced.
pub fn journal_offered() -> bool {
    let a = koreink_sync::Account::load();
    a.active() && a.extended && a.sync_stats
}

/// What a sync pass needs to fetch the reading journal for the sleep screen, when it shows.
pub fn journal_request() -> Option<koreink_sync::SleepJournal> {
    let s = settings();
    if !(s.extra && s.journal && s.picture != Picture::CoverAlone && journal_offered()) {
        return None;
    }
    let (width, height) = gtk4::gdk::Display::default()
        .and_then(|d| d.monitors().item(0))
        .and_then(|m| m.downcast::<gtk4::gdk::Monitor>().ok())
        .map(|m| {
            let f = m.scale_factor().max(1);
            (m.geometry().width() * f, m.geometry().height() * f)
        })
        .filter(|(w, h)| *w > 0 && *h > 0)
        .unwrap_or((600, 800));
    Some(koreink_sync::SleepJournal {
        width: u32::try_from(width).unwrap_or(600),
        height: u32::try_from(height).unwrap_or(800),
        timezone: glib::TimeZone::local().identifier().to_string(),
        path: journal_path(),
    })
}

/// Keep a copy of `from` as the owner's own sleep picture, if it is a picture that can be
/// shown.
pub fn set_photo(from: &Path) -> Result<(), String> {
    gtk4::gdk::Texture::from_filename(from).map_err(|e| e.to_string())?;
    let dir = glib::user_data_dir().join("koreink"); // text-check: not for people
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tmp = dir.join(".sleep-picture.new"); // text-check: not for people
    std::fs::copy(from, &tmp).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dir.join("sleep-picture")).map_err(|e| e.to_string()) // text-check: not for people
}

/// The saved sleep settings.
pub fn settings() -> SleepSettings {
    crate::settings::path()
        .as_deref()
        .map(SleepSettings::load)
        .unwrap_or_default()
}

fn screen_size(w: &impl IsA<gtk4::Widget>) -> (i32, i32) {
    let display = w.display();
    display
        .monitors()
        .item(0)
        .and_then(|m| m.downcast::<gtk4::gdk::Monitor>().ok())
        .map(|m| (m.geometry().width(), m.geometry().height()))
        .filter(|(w, h)| *w > 0 && *h > 0)
        .unwrap_or((600, 800))
}

/// The sleep picture for a screen `width` by `height`, as it shows when sleeping, or smaller as
/// the preview on the Sleep screen page.
pub fn picture(
    ui: &Ui,
    text: &Text,
    s: &SleepSettings,
    why: Why,
    width: i32,
    height: i32,
) -> gtk4::Widget {
    let book = koreink_library::Library::open_default()
        .ok()
        .and_then(|l| l.current().ok().flatten());
    let page = gtk4::Overlay::new();
    page.set_size_request(width, height);
    let back = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    back.set_hexpand(true);
    back.set_vexpand(true);
    if s.picture != Picture::Page {
        // The page's colour without its margin, so a picture fills the whole screen (D87).
        back.add_css_class("ki-sleep-page");
    }
    if s.picture == Picture::Photo {
        // The owner's own picture; with none chosen, or one gone, the screen stays white.
        let pic = photo_path().and_then(|p| gtk4::gdk::Texture::from_filename(p).ok());
        if let Some(t) = pic {
            back.append(&fitted(&t, s.fit));
        }
    } else if s.picture.shows_cover()
        && let Some(b) = &book
    {
        let pic = match b.cover.as_deref() {
            Some(p) => gtk4::gdk::Texture::from_filename(p).map_err(|e| e.to_string()),
            None => Err(tr!(text, "shell-sleep-no-cover-found")),
        };
        match pic {
            Ok(t) => back.append(&fitted(&t, s.fit)),
            Err(reason) => {
                // Said in the log, so a cover that does not show can be looked into.
                eprintln!(
                    "{}",
                    tr!(
                        text,
                        "shell-sleep-no-cover-log",
                        title = b.title.as_str(),
                        reason = reason
                    )
                );
                // The drawn cover follows Cover on the Screen too: filling the screen, or as
                // large as fits, or the size it has on Home (D85).
                let tile_w = match s.fit {
                    CoverFit::Crop | CoverFit::Stretch => width.max(height * 3 / 4),
                    CoverFit::Fit => width.min(height * 3 / 4),
                    CoverFit::Original => width * 3 / 5,
                };
                let tile = ui.cover_tile(&b.title, &b.authors.join(", "), false, tile_w);
                tile.set_halign(gtk4::Align::Center);
                tile.set_valign(gtk4::Align::Center);
                tile.set_vexpand(true);
                tile.set_can_target(false);
                back.append(&tile);
            }
        }
    }
    page.set_child(Some(&back));
    // The cover alone has no words over it, but an empty battery is still said.
    let extra = s.extra && s.picture != Picture::CoverAlone;
    // The reading journal from the sync server, as the last sync fetched it, at the top (D91).
    if extra
        && s.journal
        && journal_offered()
        && let Ok(t) = gtk4::gdk::Texture::from_filename(journal_path())
    {
        let j = gtk4::Picture::for_paintable(&t);
        j.set_content_fit(gtk4::ContentFit::Contain);
        j.set_hexpand(true);
        j.set_vexpand(true);
        j.set_can_target(false);
        page.add_overlay(&j);
    }
    if extra || why == Why::Empty {
        let mut lines: Vec<(String, bool)> = Vec::new();
        if why == Why::Empty {
            lines.push((tr!(text, "shell-battery-charge"), true));
        }
        if extra
            && s.title
            && let Some(b) = &book
        {
            lines.push((b.title.clone(), true));
        }
        if extra && s.how_to_wake && why != Why::Empty {
            lines.push((
                match why {
                    Why::Cover if s.cover_wakes => tr!(text, "shell-sleep-wake-cover"),
                    _ => tr!(text, "shell-sleep-wake-power"),
                },
                false,
            ));
        }
        if extra
            && s.battery
            && let Some(b) = crate::power::battery(&crate::power::supply_dir())
        {
            lines.push((
                tr!(text, "shell-sleep-battery", percent = u32::from(b.percent)),
                false,
            ));
        }
        if extra
            && s.when
            && let Some(now) = crate::timezone::now().ok()
        {
            let time = tr!(
                text,
                "shell-clock",
                hours = format!("{:02}", now.hour()),
                minutes = format!("{:02}", now.minute())
            );
            lines.push((tr!(text, "shell-sleep-since", time = time), false));
        }
        if !lines.is_empty() {
            let info = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            info.add_css_class("ki-sleep-info");
            for (line, bold) in lines {
                let l = ui.paragraph(&line);
                if bold {
                    l.add_css_class("ki-heading");
                }
                info.append(&l);
            }
            info.set_valign(gtk4::Align::End);
            info.set_margin_start(ui.tokens.margin as i32);
            info.set_margin_end(ui.tokens.margin as i32);
            info.set_margin_bottom(ui.tokens.margin as i32);
            page.add_overlay(&info);
        }
    }
    page.upcast()
}

/// Turning off or restarting, from quick settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Power {
    /// Turn the device off.
    Off,
    /// Turn it off and on again.
    Restart,
    /// Sleep now, as from the greeter, which has no sleep picture of its own.
    Sleep,
}

impl Power {
    fn method(self) -> (&'static str, &'static str) {
        match self {
            Power::Off => ("CanPowerOff", "PowerOff"),
            Power::Restart => ("CanReboot", "Reboot"),
            Power::Sleep => ("CanSuspend", "Suspend"),
        }
    }
}

/// True when logind can do `what` for this session without asking for a password.
pub fn can(what: Power) -> bool {
    // For pictures in debug builds, where no logind runs.
    if cfg!(debug_assertions) && std::env::var_os("KOREINK_FAKE_POWER").is_some() {
        return true;
    }
    logind_bus().is_ok_and(|c| answer_is_yes(&c, what.method().0))
}

/// Ask logind to do `what`. Nothing is saved first: settings are saved as they change. A refusal
/// goes to the log only, since quick settings has closed by then; Start Again uses [`restart`].
pub fn power(what: Power) {
    ask_logind(what, |got| {
        if let Err(reason) = got {
            eprintln!("logind: {reason}"); // text-check: not for people (the log)
        }
    });
}

/// Restart the device through logind, as Start Again does after an update (D100). `done` gets
/// why it could not be asked, or nothing once logind has taken it; the device then goes down, so
/// a caller still showing a page a while later should say that it did not.
pub fn restart(done: impl FnOnce(Result<(), String>) + 'static) {
    ask_logind(Power::Restart, done);
}

fn ask_logind(what: Power, done: impl FnOnce(Result<(), String>) + 'static) {
    let c = match logind_bus() {
        Ok(c) => c,
        Err(e) => return done(Err(reason(e.message()))),
    };
    c.call(
        Some(LOGIND),
        LOGIND_PATH,
        MANAGER,
        what.method().1,
        Some(&(false,).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        -1,
        gio::Cancellable::NONE,
        move |got| done(got.map(|_| ()).map_err(|e| reason(e.message()))),
    );
}

/// The system bus, where logind is; `KOREINK_LOGIND_BUS=session` uses the session bus instead,
/// for a pretend logind in the simulator.
fn logind_bus() -> Result<gio::DBusConnection, glib::Error> {
    let bus = match std::env::var("KOREINK_LOGIND_BUS").as_deref() {
        Ok("session") => gio::BusType::Session,
        _ => gio::BusType::System,
    };
    gio::bus_get_sync(bus, gio::Cancellable::NONE)
}

/// A D-Bus error's own words, without GDBus's `GDBus.Error:name: ` in front.
fn reason(message: &str) -> String {
    message
        .strip_prefix("GDBus.Error:") // text-check: not for people (GDBus's prefix)
        .and_then(|rest| rest.split_once(": "))
        .map_or(message, |(_, words)| words)
        .to_owned()
}

fn can_suspend(c: &gio::DBusConnection) -> bool {
    answer_is_yes(c, "CanSuspend")
}

/// logind's answer to one of its `Can…` questions is "yes".
fn answer_is_yes(c: &gio::DBusConnection, question: &str) -> bool {
    c.call_sync(
        Some(LOGIND),
        LOGIND_PATH,
        MANAGER,
        question,
        None,
        Some(glib::VariantTy::new("(s)").unwrap_or(glib::VariantTy::ANY)),
        gio::DBusCallFlags::NONE,
        2000,
        gio::Cancellable::NONE,
    )
    .ok()
    .and_then(|v| v.get::<(String,)>())
    .is_some_and(|(answer,)| answer == "yes")
}

/// Take the power key, the sleep key and the cover from logind, so only the shell acts on them.
fn inhibit(c: &gio::DBusConnection) -> Option<gio::UnixFDList> {
    let args = (
        "handle-power-key:handle-suspend-key:handle-lid-switch",
        "Kore Ink",
        "Kore Ink shows the sleep picture first", // text-check: not for people (logind's log)
        "block",
    );
    c.call_with_unix_fd_list_sync(
        Some(LOGIND),
        LOGIND_PATH,
        MANAGER,
        "Inhibit",
        Some(&args.to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        2000,
        gio::UnixFDList::NONE,
        gio::Cancellable::NONE,
    )
    .ok()
    .and_then(|(_, fds)| fds)
}

fn power_off(c: &gio::DBusConnection) {
    c.call(
        Some(LOGIND),
        LOGIND_PATH,
        MANAGER,
        "PowerOff",
        Some(&(false,).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        -1,
        gio::Cancellable::NONE,
        |_| {},
    );
}

fn suspend(c: &gio::DBusConnection) {
    c.call(
        Some(LOGIND),
        LOGIND_PATH,
        MANAGER,
        "Suspend",
        Some(&(false,).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        -1,
        gio::Cancellable::NONE,
        |_| {},
    );
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn a_refusal_is_told_in_logind_s_own_words() {
        assert_eq!(
            reason(
                "GDBus.Error:org.freedesktop.DBus.Error.InteractiveAuthorizationRequired: Interactive authentication required."
            ),
            "Interactive authentication required."
        );
        assert_eq!(
            reason("Could not connect: No such file or directory"),
            "Could not connect: No such file or directory"
        );
    }

    #[test]
    fn sleep_settings_are_kept() {
        let d = std::env::temp_dir().join(format!("koreink-sleep-set-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = d.join("shell.toml");
        assert_eq!(SleepSettings::load(&p), SleepSettings::default());
        let s = SleepSettings {
            after: 30,
            cover_sleeps: false,
            picture: Picture::Page,
            fit: CoverFit::Stretch,
            battery: true,
            ..SleepSettings::default()
        };
        s.save(&p).unwrap();
        assert_eq!(SleepSettings::load(&p), s);
        assert_eq!(s.command()["value"], 1800);
        // Only the offered times are used.
        crate::settings::save_text_value(&p, "sleep_after", "7").unwrap();
        assert_eq!(SleepSettings::load(&p).after, 10);
        let _ = std::fs::remove_dir_all(&d);
    }
}
