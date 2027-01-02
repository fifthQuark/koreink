// SPDX-License-Identifier: MIT OR Apache-2.0
//! The running shell: the top bar and quick settings, each a layer-shell surface (docs/04).
//!
//! The bar sits on the top edge and keeps its height for itself, so apps get the rest of the
//! screen. Tapping it, or the `quick-settings` gesture, opens quick settings under it. Only what
//! already works is shown (docs/20): Wi-Fi, airplane mode, sleep, the screen panel and the light
//! sliders arrive with the parts of version 1 that drive them.
//!
//! The clock changes once a minute, on the minute, and the battery is read at the same moment,
//! so the shell wakes once a minute and never polls (docs/08).

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gdk, gio, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use koreink_text::{Text, tr};
use serde_json::json;

use crate::control::{self, Event, State};
use crate::home::Home;
use crate::osk;
use crate::power;
use crate::settings::{self, Settings};
use crate::theme::{self, Control};
use crate::ui::{Tile, Ui};

/// The shell's own app id.
pub const SHELL_APP_ID: &str = "org.koreink.Shell";
/// The bar's layer surface.
const BAR_NAMESPACE: &str = "koreink-bar";
/// Quick settings' layer surface.
const QUICK_NAMESPACE: &str = "koreink-quick-settings";
/// How long a closed panel takes to leave the screen before a clean redraws it.
const CLOSED: std::time::Duration = std::time::Duration::from_millis(300);

/// How the shell sees the screen, fixed at start.
#[derive(Debug, Clone)]
pub struct Start {
    /// Pixels per millimetre.
    pub px_per_mm: f64,
    /// Black-and-white tokens, as on a mono panel.
    pub mono: bool,
    /// Dark mode at start, overriding the saved setting.
    pub dark: Option<bool>,
}

/// The shell while it runs.
#[derive(Debug)]
pub struct Shell {
    app: gtk4::Application,
    text: Rc<Text>,
    display: gdk::Display,
    start: Start,
    css: RefCell<Option<gtk4::CssProvider>>,
    ui: RefCell<Ui>,
    bar: gtk4::ApplicationWindow,
    quick: gtk4::ApplicationWindow,
    home: Rc<Home>,
    sleep: Rc<crate::sleep::Sleep>,
    low: Rc<crate::battery::LowBattery>,
    /// Wi-Fi with a sign-in page (docs/18).
    portal: Rc<crate::portal::SignIn>,
    /// Settings > USB: the port and its pages (docs/25).
    usb: Rc<crate::usb::Usb>,
    /// Phones and Computers over KDE Connect (docs/22).
    connect: Rc<crate::connect::Connect>,
    /// Notifications (docs/25).
    notify: Rc<crate::notify::Notifications>,
    /// SD cards (docs/25).
    cards: Rc<crate::cards::Cards>,
    /// Wi-Fi changes, for Set Automatically's time zone (docs/25).
    zone_watch: RefCell<Option<gio::SignalSubscription>>,
    /// The network the zone was last looked up for, and when.
    zone_checked: RefCell<Option<(String, i64)>>,
    /// The permission dialog (docs/18).
    permission: Rc<crate::permission::Permission>,
    /// The light's level before the light gesture turned it off.
    light_before: Cell<u8>,
    /// Starts the on-screen keyboard app and keeps it running (docs/15).
    keyboard: Rc<crate::keyboards::Runner>,
    /// The Screen panel (docs/10).
    screen: Rc<crate::screen_panel::ScreenPanel>,
    /// Recents (docs/04).
    recents: Rc<crate::recents::Recents>,
    state: RefCell<State>,
    settings: Cell<Settings>,
    settings_path: Option<PathBuf>,
    open: Cell<bool>,
    /// Power was pressed in quick settings: Restart and Turn Off show, to choose or cancel.
    power_asked: Cell<bool>,
    /// Sync was pressed in quick settings: how the pass ends shows under the actions.
    sync_asked: Cell<bool>,
    /// The front light, when the device has one.
    light: Option<crate::light::Lights>,
    level: Cell<crate::light::Level>,
    logind: Option<gio::DBusConnection>,
    /// Saving the light waits until the finger stops for a moment.
    light_save: RefCell<Option<glib::SourceId>>,
}

impl Shell {
    /// Start the shell: connect to the compositor, then show the bar.
    pub fn run(
        app: &gtk4::Application,
        text: Rc<Text>,
        display: gdk::Display,
        start: Start,
    ) -> Result<Rc<Shell>, String> {
        if !gtk4_layer_shell::is_supported() {
            return Err(tr!(text, "shell-no-compositor"));
        }
        let settings_path = settings::path();
        let mut saved = settings_path
            .as_deref()
            .map(settings::load)
            .unwrap_or_default();
        if let Some(dark) = start.dark {
            saved.dark = dark;
        }
        let ui = Ui::new(
            text.clone(),
            Rc::new(tokens(
                &start,
                saved.dark,
                &settings_path
                    .as_deref()
                    .map(crate::fonts::Fonts::load)
                    .unwrap_or_default(),
            )),
            start.px_per_mm,
        );
        let bar = layer_window(app, &tr!(text, "shell-bar-title"), BAR_NAMESPACE);
        bar.auto_exclusive_zone_enable();
        bar.set_keyboard_mode(KeyboardMode::None);
        let quick = layer_window(app, &tr!(text, "shell-quick-title"), QUICK_NAMESPACE);
        quick.set_keyboard_mode(KeyboardMode::OnDemand);
        let warm = settings_path
            .as_deref()
            .and_then(|p| settings::text_value(p, "warm_light"));
        let light = crate::light::lights(&crate::light::backlight_dir(), warm.as_deref());
        let logind = light
            .as_ref()
            .and_then(|_| gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE).ok());
        let level = light.as_ref().map_or(
            crate::light::Level {
                light: 0,
                warmth: 50,
            },
            crate::light::Lights::level,
        );
        let home = Home::new(app, ui.clone());
        // Counts this start as finished, and the version as working, once Home has run a while
        // (docs/23).
        crate::recovery::home_shown();
        let sleep = crate::sleep::Sleep::new(app, text.clone(), ui.clone());
        let low = crate::battery::LowBattery::new(app, text.clone(), ui.clone());
        let portal = crate::portal::SignIn::new(app, text.clone(), ui.clone());
        let usb = crate::usb::Usb::new(app, text.clone(), ui.clone());
        let connect = crate::connect::Connect::new(app, text.clone(), ui.clone());
        let notify = crate::notify::Notifications::new(app, text.clone(), ui.clone());
        let cards = crate::cards::Cards::new();
        // The permission dialog, and the shell as polkit's agent for the session (docs/18).
        let permission = crate::permission::Permission::new(app, text.clone(), ui.clone());
        permission.start_agent();
        let screen = crate::screen_panel::ScreenPanel::new(app, text.clone(), ui.clone());
        let recents = crate::recents::Recents::new(app, text.clone(), ui.clone());
        let shell = Rc::new(Shell {
            app: app.clone(),
            text,
            display,
            start,
            css: RefCell::new(None),
            ui: RefCell::new(ui),
            bar,
            quick,
            home,
            sleep,
            low,
            portal,
            usb,
            connect,
            notify,
            cards,
            zone_watch: RefCell::new(None),
            zone_checked: RefCell::new(None),
            permission,
            light_before: Cell::new(40),
            keyboard: crate::keyboards::Runner::new(),
            screen,
            recents,
            state: RefCell::new(State::default()),
            settings: Cell::new(saved),
            settings_path,
            open: Cell::new(false),
            power_asked: Cell::new(false),
            sync_asked: Cell::new(false),
            light,
            level: Cell::new(level),
            logind,
            light_save: RefCell::new(None),
        });
        shell.restore_light();
        shell.publish_look();
        let weak = Rc::downgrade(&shell);
        shell.low.on_change(Rc::new(move || {
            if let Some(s) = weak.upgrade() {
                s.set_open(false);
                s.home.show_sleep_battery();
                send(&s.text, &json!({"cmd": "focus", "app_id": SHELL_APP_ID}));
            }
        }));
        let weak = Rc::downgrade(&shell);
        shell.portal.on_unlock(Rc::new(move |then| {
            if let Some(s) = weak.upgrade() {
                s.set_open(false);
                s.home.unlock_then(then);
            }
        }));
        let weak = Rc::downgrade(&shell);
        shell.notify.on_unlock(Rc::new(move |then| {
            if let Some(s) = weak.upgrade() {
                s.set_open(false);
                s.home.unlock_then(then);
            }
        }));
        let weak = Rc::downgrade(&shell);
        shell.notify.on_open_list(Rc::new(move || {
            if let Some(s) = weak.upgrade() {
                s.set_open(true);
            }
        }));
        let weak = Rc::downgrade(&shell);
        shell.notify.on_changed(Rc::new(move || {
            if let Some(s) = weak.upgrade() {
                s.draw_bar();
                if s.open.get() {
                    s.draw_quick();
                }
            }
        }));
        if let Some(w) = crate::wifi::Wifi::find() {
            let weak = Rc::downgrade(&shell);
            let sub = w.watch(move || {
                if let Some(s) = weak.upgrade() {
                    // A new network: phones there hear this device (docs/22, no timers).
                    s.connect.refresh();
                    s.check_zone();
                }
            });
            shell.zone_watch.replace(Some(sub));
        }
        let weak = Rc::downgrade(&shell);
        shell.usb.on_changed(Rc::new(move || {
            if let Some(s) = weak.upgrade() {
                s.home.settings().usb_changed();
            }
        }));
        let weak = Rc::downgrade(&shell);
        shell.usb.on_books_back(Rc::new(move || {
            if let Some(s) = weak.upgrade() {
                s.home.folders_changed();
            }
        }));
        shell.usb.start();
        let weak = Rc::downgrade(&shell);
        shell.connect.on_changed(Rc::new(move || {
            if let Some(s) = weak.upgrade() {
                s.home.settings().connect_changed();
            }
        }));
        shell.connect.start();
        let weak = Rc::downgrade(&shell);
        shell.cards.on_changed(Rc::new(move |ch| {
            let Some(s) = weak.upgrade() else { return };
            s.home.folders_changed();
            let t = &s.text;
            for c in &ch.added {
                let free = crate::cards::free(c).map(|b| crate::settings_tab::size_words(t, b));
                let body = match free {
                    Some(f) => tr!(t, "shell-card-added-free", free = f),
                    None => String::new(),
                };
                crate::notify::own(&tr!(t, "shell-card-added"), &body);
            }
            if !ch.pulled.is_empty() {
                crate::notify::own(
                    &tr!(t, "shell-card-pulled"),
                    &tr!(t, "shell-card-pulled-text"),
                );
            }
        }));
        let weak = Rc::downgrade(&shell);
        shell.portal.on_back(Rc::new(move || {
            if let Some(s) = weak.upgrade() {
                send(&s.text, &json!({"cmd": "focus", "app_id": SHELL_APP_ID}));
            }
        }));
        // The crash catcher (D146): new problem reports are told, and their button opens them.
        let weak = Rc::downgrade(&shell);
        crate::problems::on_show(Rc::new(move || {
            if let Some(s) = weak.upgrade() {
                s.set_open(false);
                s.home.show_problems();
                send(&s.text, &json!({"cmd": "focus", "app_id": SHELL_APP_ID}));
            }
        }));
        crate::problems::start(Rc::clone(&shell.text));
        // Sync by itself every so often while awake, and show passes in quick settings.
        let weak = Rc::downgrade(&shell);
        crate::sync_run::syncer().start_timer(Rc::new(move || {
            weak.upgrade().is_some_and(|s| !s.sleep.asleep())
        }));
        let weak = Rc::downgrade(&shell);
        crate::sync_run::syncer().watch(Rc::new(move || {
            if let Some(s) = weak.upgrade()
                && s.open.get()
            {
                s.draw_quick();
            }
        }));
        // The front light goes off while the device sleeps, and comes back as it was.
        let weak = Rc::downgrade(&shell);
        let slept_locked: Rc<Cell<Option<crate::people::SleepLock>>> = Rc::new(Cell::new(None));
        shell.sleep.on_change(Rc::new(move |asleep| {
            // After sleep (docs/18, D145): the lock is taken as the device goes to sleep, so
            // nothing hidden is ever shown on waking. With "Open Without a PIN, for Reading
            // Only" off, it always asks for the PIN, with nothing to read before it.
            if asleep {
                let rm = crate::people::ReadingMode::saved();
                let lock = crate::people::sleep_lock(&rm, crate::people::can_unlock());
                if let Some(l) = lock {
                    let _ = crate::control::send(&json!({"cmd": "lock", "reading": l.reading}));
                }
                slept_locked.set(lock);
            }
            if !asleep
                && slept_locked.take().is_some_and(|l| l.ask)
                && let Some(s) = weak.upgrade()
            {
                s.home.show_unlock();
            }
            if !asleep {
                // The timer does not count time asleep.
                crate::sync_run::syncer().schedule();
            }
            if !asleep && let Some(s) = weak.upgrade() {
                s.check_battery();
            }
            if let Some(s) = weak.upgrade()
                && let Some(lights) = &s.light
            {
                let level = s.level.get();
                let shown = if asleep {
                    crate::light::Level { light: 0, ..level }
                } else {
                    level
                };
                lights.set(shown, s.logind.as_ref());
            }
        }));
        shell.restyle();
        // The on-screen keyboard app (docs/15).
        shell
            .home
            .settings()
            .set_keyboard_runner(shell.keyboard.clone());
        crate::keyboards::first_settings(shell.text.language().language.as_str());
        shell.keyboard.apply();
        // Whether a lock lets the person read, and the lock a session that opened without a
        // PIN or password starts with (D145). The compositor takes that lock once, so a shell
        // that starts again after a crash does not lock an opened session.
        crate::people::tell_lock_kind();
        if crate::people::lock_at_start() {
            send(&shell.text, &json!({"cmd": "start-lock"}));
        }
        // The compositor asks to sleep after the time in Settings; it keeps no settings.
        send(&shell.text, &crate::sleep::settings().command());
        // The size of everything is the compositor's scale, which it does not keep.
        // Always sent, since even Normal is not the compositor's own 100% (D80).
        let size = shell
            .settings_path
            .as_deref()
            .map(crate::fonts::Everything::load)
            .unwrap_or_default();
        send(&shell.text, &size.command());
        // The Screen panel's settings, kept by the shell for the compositor (D102, D114).
        if let Some(path) = shell.settings_path.as_deref() {
            for cmd in crate::settings::app_screen(path).commands() {
                send(&shell.text, &cmd);
            }
        }
        // The device stays awake while Settings installs an update (D82).
        let weak = Rc::downgrade(&shell);
        shell.home.settings().on_updating(Rc::new(move |on| {
            if let Some(s) = weak.upgrade() {
                s.sleep.hold(on);
            }
        }));
        // Settings > Fonts changes the look.
        let weak = Rc::downgrade(&shell);
        shell.home.settings().on_look_changed(Rc::new(move || {
            if let Some(s) = weak.upgrade() {
                s.restyle();
                // Every line on the screen moves with a new font or size, and a partial
                // refresh left a trace of the old page on the Boox; one full refresh clears
                // it, as for dark mode (D87).
                let text = s.text.clone();
                glib::timeout_add_local_once(CLOSED, move || {
                    send(&text, &control::command("refresh"));
                });
            }
        }));
        // Settings > Screen > Top Bar draws the bar again when a choice changes.
        let weak = Rc::downgrade(&shell);
        shell.home.settings().set_bar_changed(Rc::new(move || {
            if let Some(s) = weak.upgrade() {
                s.draw_bar();
            }
        }));
        // Settings > Dark mode is the same switch as the quick settings tile.
        let now = Rc::downgrade(&shell);
        let set = Rc::downgrade(&shell);
        shell.home.settings().set_dark(
            Rc::new(move || now.upgrade().is_some_and(|s| s.settings.get().dark)),
            Rc::new(move |want| {
                if let Some(s) = set.upgrade() {
                    let dark = s.settings.get().dark;
                    if dark != want {
                        s.flip(Control::Dark, dark);
                    }
                }
            }),
        );
        let keys = gtk4::EventControllerKey::new();
        let weak = Rc::downgrade(&shell);
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                if let Some(s) = weak.upgrade() {
                    s.set_open(false);
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        shell.quick.add_controller(keys);

        let on_event = Rc::downgrade(&shell);
        let on_closed = Rc::downgrade(&shell);
        control::subscribe(
            move |e| {
                if let Some(s) = on_event.upgrade() {
                    s.event(e);
                }
            },
            move || {
                if let Some(s) = on_closed.upgrade() {
                    eprintln!("{}", tr!(s.text, "shell-compositor-gone"));
                    s.app.quit();
                }
            },
        )
        .map_err(|_| tr!(shell.text, "shell-no-compositor"))?;

        shell.draw_bar();
        shell.bar.present();
        shell.home.show();
        shell.home.show_recovery_first();
        Shell::tick(&shell);
        shell.check_battery();
        // Callbacks hold the shell weakly; the application keeps it until it quits.
        let keep = shell.clone();
        app.connect_shutdown(move |_| {
            crate::reading::stop();
            keep.connect.stop();
            keep.quick.set_visible(false);
        });
        Ok(shell)
    }

    /// The bar, for checks.
    pub fn bar_window(&self) -> &gtk4::ApplicationWindow {
        &self.bar
    }

    /// Quick settings, for checks.
    pub fn quick_window(&self) -> &gtk4::ApplicationWindow {
        &self.quick
    }

    /// Home, for checks.
    pub fn home_window(&self) -> &gtk4::ApplicationWindow {
        self.home.window()
    }

    /// Do what a gesture's action asks, as if the compositor had sent it (for the simulator).
    pub fn ask(self: &Rc<Self>, action: &str) {
        self.event(Event::Ask(action.to_owned()));
    }

    /// The components context, for checks.
    pub fn ui(&self) -> Ui {
        self.ui.borrow().clone()
    }

    /// Redraw the clock on the next minute, then every minute after.
    fn tick(shell: &Rc<Shell>) {
        let now = crate::timezone::now().ok();
        let wait = now.map_or(60, |n| 60 - n.second().clamp(0, 59));
        let weak = Rc::downgrade(shell);
        glib::timeout_add_seconds_local_once(u32::try_from(wait).unwrap_or(60), move || {
            if let Some(s) = weak.upgrade() {
                s.draw_bar();
                s.check_battery();
                Shell::tick(&s);
            }
        });
    }

    fn event(self: &Rc<Self>, e: Event) {
        match e {
            Event::State(s) => {
                let s = *s;
                crate::reading::state(s.focused_app.as_deref(), s.idle);
                if self.state.borrow().focused_app != s.focused_app {
                    self.notify.front_changed();
                }
                self.notify.set_reading(crate::reading::reading_now());
                self.sleep.note_state(s.cover, s.cleaning);
                let cover_was = self.state.borrow().cover;
                if let Some(closed) = s.cover
                    && cover_was != Some(closed)
                {
                    self.home.settings().set_has_cover(true);
                    // A first report of "open" is how the cover is, not a change; a first
                    // "closed" is the cover closing, since the sensor speaks only on a change.
                    if cover_was.is_some() || closed {
                        self.sleep.cover(closed);
                    }
                }
                // The bar steps aside for an app that fills the whole screen (docs/04).
                if self.bar.is_visible() == s.full_screen {
                    self.bar.set_visible(!s.full_screen);
                }
                self.screen.update(&s);
                self.recents.update(&s);
                self.home.settings().set_page_buttons(&s.buttons);
                self.home.settings().set_pen(&s.pen);
                self.home.set_lock(s.lock);
                self.usb.set_locked(s.lock.locked);
                self.connect.set_locked(s.lock.locked);
                self.home.settings().set_mouse(&s.mouse);
                self.keyboard
                    .set_devices(&s.buttons.devices, &s.buttons.built_in);
                let changed = *self.state.borrow() != s;
                if changed {
                    let look_changed = {
                        let old = self.state.borrow();
                        old.kind != s.kind || old.color != s.color
                    };
                    *self.state.borrow_mut() = s;
                    if look_changed {
                        self.publish_look();
                    }
                    if self.open.get() {
                        self.draw_quick();
                    }
                }
            }
            Event::Reading { path, app_id } => crate::reading::reported(path, app_id),
            // A press outside an open panel closes it (docs/04). The bar opens and closes quick
            // settings itself.
            Event::Press(layer) => {
                let on = |name: &str| layer.as_deref() == Some(name);
                if self.open.get() && !on(QUICK_NAMESPACE) && !on(BAR_NAMESPACE) {
                    self.set_open(false);
                }
                if self.screen.is_open() && !on(crate::screen_panel::NAMESPACE) {
                    self.screen.hide();
                }
            }
            Event::Button { device, code } => self.home.settings().button_pressed(&device, code),
            Event::Ask(action) => match action.as_str() {
                "quick-settings" => self.set_open(!self.open.get()),
                "recents" => {
                    self.set_open(false);
                    self.recents.toggle();
                }
                "screen-panel" => {
                    self.set_open(false);
                    self.screen.toggle();
                }
                // The light and dark gestures (docs/04).
                "light" => self.toggle_light(),
                "dark" => self.flip(Control::Dark, self.settings.get().dark),
                "home" => self.go_home(),
                "screenshot" => self.screenshot(),
                // While the drawing tablet's screen is blank, the power button brings it back.
                "sleep" => {
                    if !crate::usb::get().is_some_and(|u| u.power_pressed()) {
                        self.sleep.power();
                    }
                }
                "idle-sleep" => self.sleep.idle(),
                _ => {}
            },
        }
    }

    /// Tell apps, through the settings portal, how Kore Ink looks now (docs/26).
    fn publish_look(&self) {
        let fonts = self
            .settings_path
            .as_deref()
            .map(crate::fonts::Fonts::load)
            .unwrap_or_default();
        let accent = self.ui.borrow().tokens.colors.accent.0;
        let state = self.state.borrow();
        let mono_panel = if state.kind.is_empty() {
            self.start.mono
        } else {
            state.kind == "mono" || state.color == "none"
        };
        crate::desktop_portal::publish(crate::desktop_portal::settings::Look {
            dark: self.settings.get().dark,
            mono_panel,
            color_on: !mono_panel && state.color != "off",
            accent,
            book_font: fonts.offer.then(|| fonts.book_font.clone()),
            text_factor: fonts.text_size.factor(),
            ui_font: fonts.ui_font,
        });
    }

    /// Work the tokens out again and apply them, after a change of dark mode or fonts.
    fn restyle(&self) {
        let fonts = self
            .settings_path
            .as_deref()
            .map(crate::fonts::Fonts::load)
            .unwrap_or_default();
        let tokens = Rc::new(tokens(&self.start, self.settings.get().dark, &fonts));
        let old = self.css.borrow_mut().take();
        let css = crate::ui::apply_theme(&self.display, &tokens, old.as_ref());
        *self.css.borrow_mut() = Some(css);
        crate::theme::publish(&tokens);
        crate::keyboards::style(
            tokens.colors.text.0,
            tokens.colors.background.0,
            tokens.border,
        );
        let ui = self.ui.borrow().with_tokens(tokens);
        *self.ui.borrow_mut() = ui.clone();
        self.sleep.set_ui(ui.clone());
        self.low.set_ui(ui.clone());
        self.portal.set_ui(ui.clone());
        self.usb.set_ui(ui.clone());
        self.connect.set_ui(ui.clone());
        self.notify.set_ui(ui.clone());
        self.permission.set_ui(ui.clone());
        self.screen.set_ui(ui.clone());
        self.recents.set_ui(ui.clone());
        self.home.set_ui(ui);
        self.publish_look();
    }

    fn draw_bar(self: &Rc<Self>) {
        let ui = self.ui.borrow().clone();
        let bar = self
            .settings_path
            .as_deref()
            .map(crate::topbar::Choices::load)
            .unwrap_or_default();
        let time = crate::timezone::now()
            .ok()
            .filter(|_| bar.clock)
            .map(|n| crate::topbar::clock_text(&self.text, n.hour(), n.minute(), bar.clock_24));
        let battery = power::battery(&power::supply_dir()).map(|b| b.percent);
        // What shows follows Settings > Screen > Top Bar (docs/10, D134). Wi-Fi counts as on
        // while connected.
        let wifi = crate::wifi::Wifi::find().map(|w| w.connected().is_some());
        let light = self.light.as_ref().map(|_| self.level.get().light > 0);
        let mut icons = bar.icons(wifi, light, battery);
        // Notifications waiting in quick settings (docs/25).
        if self.notify.waiting() > 0 {
            icons.insert(0, "bell");
        }
        let button = ui.bar_with(
            time.as_deref(),
            &icons,
            bar.percent(battery),
            bar.badge(battery),
            self.open.get(),
        );
        let weak = Rc::downgrade(self);
        button.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                s.set_open(!s.open.get());
            }
        });
        self.bar.set_child(Some(&button));
    }

    /// Set Automatically (docs/25): when Wi-Fi joins a network not looked up in the last day,
    /// ask GeoClue where the device is, and offer the nearest zone if it is not the zone now.
    fn check_zone(self: &Rc<Self>) {
        const DAY: i64 = 24 * 60 * 60;
        let on = self
            .settings_path
            .as_deref()
            .is_some_and(|p| crate::settings::flag(p, "zone_auto"));
        let Some(net) = crate::wifi::Wifi::find().and_then(|w| w.connected()) else {
            return;
        };
        if !on {
            return;
        }
        let now = glib::real_time() / 1_000_000;
        let fresh = self
            .zone_checked
            .borrow()
            .as_ref()
            .is_some_and(|(n, at)| *n == net && now - at < DAY);
        if fresh {
            return;
        }
        self.zone_checked.replace(Some((net, now)));
        let text = self.text.clone();
        crate::geo::locate(move |at| {
            let Some((lat, lon)) = at else { return };
            let zones = crate::timezone::zones();
            let Some(z) = crate::timezone::nearest(&zones, lat, lon) else {
                return;
            };
            let now = crate::timezone::current();
            if z.id == now {
                return;
            }
            let city = z.city();
            let id = z.id.clone();
            let now_city = now.rsplit('/').next().unwrap_or(&now).replace('_', " ");
            crate::notify::own_ask(
                &tr!(text, "shell-zone-ask", city = city.as_str()),
                &tr!(
                    text,
                    "shell-zone-ask-text",
                    city = city.as_str(),
                    now = now_city
                ),
                vec![
                    ("not-now".to_owned(), tr!(text, "shell-zone-not-now")), // text-check: not for people (a key)
                    ("change".to_owned(), tr!(text, "shell-zone-change")), // text-check: not for people (a key)
                ],
                Rc::new(move |key| {
                    if key == "change" {
                        // text-check: not for people (a key)
                        let city = id.rsplit('/').next().unwrap_or(&id).replace('_', " ");
                        let text = text.clone();
                        crate::timezone::set(&id, move |ok| {
                            if ok {
                                crate::notify::own(
                                    &tr!(text, "shell-zone-set", city = city.as_str()),
                                    "",
                                );
                            }
                        });
                    }
                }),
            );
        });
    }

    /// Save the screen (docs/25), as Settings > Screen > Screenshots says.
    fn screenshot(self: &Rc<Self>) {
        let eink = crate::screenshot::eink();
        let blocked = self.permission.showing() || self.home.unlock_showing();
        crate::screenshot::take(&self.text, eink, blocked);
    }

    /// Show Home over the apps, and close quick settings.
    fn go_home(self: &Rc<Self>) {
        self.set_open(false);
        self.home.show();
        send(&self.text, &json!({"cmd": "focus", "app_id": SHELL_APP_ID}));
    }

    /// Open or close quick settings.
    pub fn set_open(self: &Rc<Self>, open: bool) {
        if self.open.replace(open) == open {
            return;
        }
        // While the list is open, the banner's notification and new ones are in it.
        self.notify.set_list_open(open);
        if open {
            self.draw_quick();
            self.quick.present();
        } else {
            self.power_asked.set(false);
            self.sync_asked.set(false);
            self.quick.set_visible(false);
        }
        self.draw_bar();
    }

    fn draw_quick(self: &Rc<Self>) {
        let ui = self.ui.borrow().clone();
        let state = self.state.borrow().clone();
        let t = &self.text;
        let col = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32);
        col.add_css_class("ki-page");
        if let Some(row) = self.app_row(&ui, &state) {
            col.append(&row);
        }
        let tiles = gtk4::Grid::new();
        tiles.set_row_spacing(ui.tokens.gap);
        tiles.set_column_spacing(ui.tokens.gap);
        tiles.set_column_homogeneous(true);
        let mut shown: Vec<(Control, bool)> = Vec::new();
        // Wi-Fi first, as in the design; only when the device has it (docs/10).
        let wifi = crate::wifi::Wifi::find();
        if let Some(w) = &wifi {
            shown.push((Control::Wifi, w.enabled()));
        }
        if state.has_color() {
            shown.push((Control::Color, state.color == "auto"));
        }
        shown.push((Control::Dark, self.settings.get().dark));
        shown.push((
            Control::Fast,
            matches!(state.mode.as_str(), "fast" | "fastest"),
        ));
        // Three across, as in the design, unless the screen is narrower than 85 mm.
        let width = self.bar.width();
        let columns = if width > 0 && width < ui.px(85.0) {
            2
        } else {
            3
        };
        for (i, (control, on)) in shown.into_iter().enumerate() {
            let tile = ui.tile(Tile { control, on });
            let weak = Rc::downgrade(self);
            tile.connect_clicked(move |_| {
                if let Some(s) = weak.upgrade() {
                    s.flip(control, on);
                }
            });
            let i = i32::try_from(i).unwrap_or(0);
            tiles.attach(&tile, i % columns, i / columns, 1, 1);
        }
        col.append(&tiles);
        // The action buttons, laid out in rows below so none is pushed off a narrow screen.
        let mut actions: Vec<gtk4::Button> = Vec::new();
        // Clean closes quick settings first, so what is cleaned is the page under it.
        let b = ui.action("broom", &tr!(t, "shell-action-clean"));
        let weak = Rc::downgrade(self);
        b.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                s.set_open(false);
                let text = s.text.clone();
                glib::timeout_add_local_once(CLOSED, move || {
                    send(&text, &control::command("refresh"));
                });
            }
        });
        actions.push(b);
        let b = ui.action("device-rotate", &tr!(t, "shell-action-rotate"));
        let text = self.text.clone();
        b.connect_clicked(move |_| send(&text, &control::command("rotate")));
        actions.push(b);
        // Screen opens the Screen panel (docs/10, "Quick settings panel").
        let b = ui.action("faders", &tr!(t, "shell-action-screen"));
        let weak = Rc::downgrade(self);
        b.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                s.set_open(false);
                s.screen.toggle();
            }
        });
        actions.push(b);
        // Screenshot closes quick settings first, so the picture is of the page under it.
        let b = ui.action("camera", &tr!(t, "shell-action-screenshot"));
        let weak = Rc::downgrade(self);
        b.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                s.set_open(false);
                glib::timeout_add_local_once(std::time::Duration::from_secs(1), move || {
                    s.screenshot();
                });
            }
        });
        actions.push(b);
        // Sync, when an account is signed in and sync is on (Settings > Accounts).
        let syncer = crate::sync_run::syncer();
        if koreink_sync::Account::load().active() {
            let words = if syncer.running() {
                tr!(t, "shell-action-syncing")
            } else {
                tr!(t, "shell-action-sync")
            };
            let b = ui.action("arrows-clockwise", &words);
            b.set_sensitive(!syncer.running());
            let weak = Rc::downgrade(self);
            b.connect_clicked(move |_| {
                if let Some(s) = weak.upgrade() {
                    s.sync_asked.set(true);
                    crate::sync_run::syncer().run(None);
                }
            });
            actions.push(b);
        }
        // Power, where logind lets this session restart or turn off: it asks first, with
        // Restart and Turn Off, so a stray tap does nothing (the owner, 2026-12-25).
        let can_restart = crate::sleep::can(crate::sleep::Power::Restart);
        let can_off = crate::sleep::can(crate::sleep::Power::Off);
        if can_restart || can_off {
            let b = ui.action("power", &tr!(t, "shell-action-power"));
            let weak = Rc::downgrade(self);
            b.connect_clicked(move |_| {
                if let Some(s) = weak.upgrade() {
                    s.power_asked.set(!s.power_asked.get());
                    s.draw_quick();
                }
            });
            actions.push(b);
        }
        for row in action_rows(actions) {
            col.append(&row);
        }
        if self.sync_asked.get()
            && !syncer.running()
            && let Some(o) = syncer.last()
        {
            let words = crate::settings_tab::sync_outcome_words(t, &o);
            let l = ui.paragraph(&words);
            l.set_accessible_role(gtk4::AccessibleRole::Status);
            col.append(&l);
        }
        if self.power_asked.get() && (can_restart || can_off) {
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
            row.set_homogeneous(true);
            let choices = [
                (
                    can_restart,
                    crate::sleep::Power::Restart,
                    tr!(t, "shell-power-restart"),
                ),
                (can_off, crate::sleep::Power::Off, tr!(t, "shell-power-off")),
            ];
            for (can, what, words) in choices {
                if !can {
                    continue;
                }
                let b = ui.button(&words, false);
                let weak = Rc::downgrade(self);
                b.connect_clicked(move |_| {
                    if let Some(s) = weak.upgrade() {
                        s.set_open(false);
                        glib::timeout_add_local_once(CLOSED, move || crate::sleep::power(what));
                    }
                });
                row.append(&b);
            }
            col.append(&row);
        }
        // Notifications, newest first (docs/25).
        if let Some(list) = self.notify.list(&ui, 3) {
            col.append(&list);
        }
        if let Some(lights) = &self.light {
            // At the bottom, near the thumb (docs/10, "Quick settings panel").
            let level = self.level.get();
            let sliders = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            sliders.add_css_class("ki-group");
            sliders.set_overflow(gtk4::Overflow::Hidden);
            let weak = Rc::downgrade(self);
            sliders.append(&ui.live_slider_row(
                "sun",
                &tr!(t, "shell-front-light"),
                level.light,
                move |p| {
                    if let Some(s) = weak.upgrade() {
                        let l = s.level.get();
                        s.set_light(crate::light::Level { light: p, ..l });
                    }
                },
            ));
            if lights.warm.is_some() {
                let weak = Rc::downgrade(self);
                sliders.append(&ui.live_slider_row(
                    "sun-horizon",
                    &tr!(t, "shell-warmth"),
                    level.warmth,
                    move |p| {
                        if let Some(s) = weak.upgrade() {
                            let l = s.level.get();
                            s.set_light(crate::light::Level { warmth: p, ..l });
                        }
                    },
                ));
            }
            col.append(&sliders);
        }
        let sheet = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        sheet.add_css_class("ki-sheet");
        sheet.append(&col);
        self.quick.set_child(Some(&sheet));
    }

    /// The app in front, with Home and Close, and the keyboard button. These show only in
    /// quick settings, never on the bar (the owner, 2026-12-24).
    fn app_row(self: &Rc<Self>, ui: &Ui, state: &State) -> Option<gtk4::Box> {
        let t = &self.text;
        let app = state
            .focused_app
            .as_deref()
            .filter(|a| *a != crate::shell::SHELL_APP_ID);
        let keyboard = osk::available();
        if app.is_none() && !keyboard {
            return None;
        }
        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
        if let Some(app) = app {
            let title = state.focused_title.as_deref().unwrap_or(app);
            let l = ui.heading(title);
            l.set_hexpand(true);
            l.set_xalign(0.0);
            l.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            row.append(&l);
            let home = ui.button(&tr!(t, "shell-home"), false);
            let weak = Rc::downgrade(self);
            home.connect_clicked(move |_| {
                if let Some(s) = weak.upgrade() {
                    s.go_home();
                }
            });
            row.append(&home);
            let close = ui.button(&tr!(t, "shell-close-app"), false);
            let text = self.text.clone();
            let app = app.to_owned();
            close.connect_clicked(move |_| {
                send(&text, &json!({"cmd": "close", "app_id": app}));
            });
            row.append(&close);
        } else {
            let spacer = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
            spacer.set_hexpand(true);
            row.append(&spacer);
        }
        if keyboard {
            let b = ui.button(&tr!(t, "shell-keyboard"), false);
            let text = self.text.clone();
            b.connect_clicked(move |_| {
                if let Err(e) = osk::show() {
                    eprintln!(
                        "{}",
                        tr!(text, "shell-action-failed", reason = e.to_string())
                    );
                }
            });
            row.append(&b);
        }
        Some(row)
    }

    /// Read the battery: a low battery notice, or turning off at 3% (docs/04).
    fn check_battery(self: &Rc<Self>) {
        let Some(b) = power::battery(&power::supply_dir()) else {
            return;
        };
        self.connect.set_battery(b.percent, b.charging);
        if self.sleep.asleep() {
            return;
        }
        if let Some(crate::battery::Act::TurnOff) = self.low.check(b, &crate::sleep::settings()) {
            self.sleep.sleep(crate::sleep::Why::Empty);
        }
    }

    /// Set the front light, then save it once the finger stops for a moment.
    /// The light gesture: the front light off, or back on at the level it had.
    fn toggle_light(self: &Rc<Self>) {
        if self.light.is_none() {
            return;
        }
        let l = self.level.get();
        if l.light > 0 {
            self.light_before.set(l.light);
            self.set_light(crate::light::Level { light: 0, ..l });
        } else {
            let back = self.light_before.get().max(1);
            self.set_light(crate::light::Level { light: back, ..l });
        }
        if self.open.get() {
            self.draw_quick();
        }
    }

    fn set_light(self: &Rc<Self>, level: crate::light::Level) {
        let Some(lights) = &self.light else { return };
        let was_on = self.level.get().light > 0;
        self.level.set(level);
        lights.set(level, self.logind.as_ref());
        if was_on != (level.light > 0) {
            self.draw_bar();
        }
        if let Some(id) = self.light_save.borrow_mut().take() {
            id.remove();
        }
        let weak = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
            if let Some(s) = weak.upgrade() {
                s.light_save.borrow_mut().take();
                s.save_light();
            }
        });
        self.light_save.replace(Some(id));
    }

    fn save_light(&self) {
        let Some(p) = &self.settings_path else { return };
        let l = self.level.get();
        for (key, v) in [("light", l.light), ("warmth", l.warmth)] {
            if let Err(e) = settings::save_text_value(p, key, &v.to_string()) {
                eprintln!(
                    "{}",
                    tr!(self.text, "shell-not-saved", reason = e.to_string())
                );
            }
        }
    }

    /// The light as it was last chosen, since the device may start with it off or full.
    fn restore_light(self: &Rc<Self>) {
        let (Some(lights), Some(p)) = (&self.light, &self.settings_path) else {
            return;
        };
        let number = |key: &str| {
            settings::text_value(p, key)
                .and_then(|v| v.trim().parse::<u8>().ok())
                .map(|v| v.min(100))
        };
        let now = self.level.get();
        let level = crate::light::Level {
            light: number("light").unwrap_or(now.light),
            warmth: number("warmth").unwrap_or(now.warmth),
        };
        if level != now {
            self.level.set(level);
            lights.set(level, self.logind.as_ref());
        }
    }

    /// A tile was tapped: it was `on` when drawn.
    fn flip(self: &Rc<Self>, control: Control, on: bool) {
        match control {
            Control::Color => send(
                &self.text,
                &json!({"cmd": "set-color", "value": if on { "off" } else { "auto" }}),
            ),
            Control::Wifi => {
                if let Some(w) = crate::wifi::Wifi::find() {
                    w.set_enabled(!on);
                }
                let weak = Rc::downgrade(self);
                glib::timeout_add_local_once(std::time::Duration::from_millis(600), move || {
                    if let Some(s) = weak.upgrade() {
                        s.draw_bar();
                        if s.open.get() {
                            s.draw_quick();
                        }
                    }
                });
            }
            Control::Fast => crate::screen_panel::send_kept(
                &self.text,
                &json!({"cmd": "set-mode", "value": if on { "auto" } else { "fast" }}),
            ),
            Control::Dark => {
                let s = Settings { dark: !on };
                self.settings.set(s);
                if let Some(p) = &self.settings_path
                    && let Err(e) = settings::save(p, s)
                {
                    eprintln!(
                        "{}",
                        tr!(self.text, "shell-not-saved", reason = e.to_string())
                    );
                }
                self.restyle();
                self.draw_bar();
                self.draw_quick();
                // Changing dark mode causes one full refresh (docs/11).
                send(&self.text, &control::command("refresh"));
            }
            _ => {}
        }
    }
}

/// Start the shell again in the same process, as after a change of language, so the compositor
/// keeps it as its shell. Returns only if that fails.
/// The compositor started this shell itself and starts it again when it ends (docs/18): it
/// was given its connection in `WAYLAND_SOCKET`.
static KEPT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Note how this shell was started. Call before GTK, which takes `WAYLAND_SOCKET` away.
pub fn note_start() {
    KEPT.store(
        std::env::var_os("WAYLAND_SOCKET").is_some(), // text-check: not for people (a variable)
        std::sync::atomic::Ordering::Relaxed,
    );
}

/// Start the shell again. A shell the compositor started ends, and the compositor starts the new
/// one as itself, trusted and alone: on 2.0.1 a shell that replaced itself came back as an
/// ordinary app, beside what was left of the old one (two top bars). Otherwise, as when
/// developing, it replaces itself.
pub fn start_again() -> std::io::Error {
    use std::os::unix::process::CommandExt as _;
    if KEPT.load(std::sync::atomic::Ordering::Relaxed) {
        std::process::exit(0);
    }
    match std::env::current_exe() {
        Ok(exe) => std::process::Command::new(installed(exe))
            .args(std::env::args_os().skip(1))
            .exec(),
        Err(e) => e,
    }
}

/// The program at the path this one was started from. Once an update has replaced it, Linux names
/// the running one `… (deleted)`; the new one is at the path without that (D100).
fn installed(exe: PathBuf) -> PathBuf {
    if exe.exists() {
        return exe;
    }
    exe.to_str()
        .and_then(|p| p.strip_suffix(" (deleted)")) // text-check: not for people (what Linux adds)
        .map_or(exe.clone(), PathBuf::from)
}

/// Send a command; a failure is logged, since the tile shows the state the compositor reports.
pub(crate) fn send(text: &Text, cmd: &serde_json::Value) {
    if let Err(e) = control::send(cmd) {
        let reason = match e {
            control::Failure::NoCompositor => "no-compositor".to_owned(), // text-check: not for people (code)
            control::Failure::BadReply => "bad-reply".to_owned(), // text-check: not for people (code)
            control::Failure::Refused(code) => code,
        };
        eprintln!("{}", tr!(text, "shell-action-failed", reason = reason));
    }
}

/// What apps are told before the shell is up: the saved dark mode and fonts (docs/26).
pub fn first_look(dark: bool) -> crate::desktop_portal::settings::Look {
    let path = settings::path();
    let saved = path.as_deref().map(settings::load).unwrap_or_default();
    let fonts = path
        .as_deref()
        .map(crate::fonts::Fonts::load)
        .unwrap_or_default();
    crate::desktop_portal::settings::Look {
        dark: dark || saved.dark,
        book_font: fonts.offer.then(|| fonts.book_font.clone()),
        text_factor: fonts.text_size.factor(),
        ui_font: fonts.ui_font,
        ..crate::desktop_portal::settings::Look::default()
    }
}

fn tokens(start: &Start, dark: bool, fonts: &crate::fonts::Fonts) -> theme::Tokens {
    let screen = theme::Screen {
        px_per_mm: start.px_per_mm,
        text_scale: fonts.text_size.scale(),
        dark,
        mono: start.mono,
        two_levels: false,
    };
    let mut t = theme::tokens(&crate::themes::current(), &screen, &theme::Monitor);
    fonts.apply(&mut t);
    t
}

/// A window made into a layer surface across the top edge.
fn layer_window(app: &gtk4::Application, title: &str, namespace: &str) -> gtk4::ApplicationWindow {
    let w = gtk4::ApplicationWindow::builder()
        .application(app)
        .title(title)
        .decorated(false)
        .build();
    w.add_css_class("koreink");
    w.init_layer_shell();
    w.set_layer(Layer::Top);
    w.set_namespace(Some(namespace));
    for edge in [Edge::Top, Edge::Left, Edge::Right] {
        w.set_anchor(edge, true);
    }
    w
}

/// Quick settings' action buttons in even rows of at most [`ACTIONS_PER_ROW`], so that six
/// buttons on a narrow screen make two rows of three instead of running off its edge.
fn action_rows(buttons: Vec<gtk4::Button>) -> Vec<gtk4::Box> {
    let n = buttons.len().max(1);
    let rows = n.div_ceil(ACTIONS_PER_ROW);
    let per_row = n.div_ceil(rows);
    let mut out = Vec::new();
    for chunk in buttons.chunks(per_row) {
        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        row.set_homogeneous(true);
        for b in chunk {
            row.append(b);
        }
        out.push(row);
    }
    out
}

/// The most action buttons in one row of quick settings.
const ACTIONS_PER_ROW: usize = 4;
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starting_again_after_an_update_uses_the_new_program() {
        let here = std::env::temp_dir();
        assert_eq!(installed(here.clone()), here);
        let gone = here.join("koreink-shell-not-here (deleted)");
        assert_eq!(installed(gone), here.join("koreink-shell-not-here"));
    }
}
