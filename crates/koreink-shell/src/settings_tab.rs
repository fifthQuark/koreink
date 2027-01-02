// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Settings tab (docs/10 "Home: Settings tab", docs/20 "Settings in version 1", `Settings.png`,
//! `DefaultReader.png`). One list, two levels deep at most; each row shows its current value. A
//! row is shown only when what it sets works on this device (docs/20): rows for front light,
//! warmth, screen modes, sleep screen, fonts, size of everything, page turn buttons, Wi-Fi,
//! keyboard, sleep and battery, and dictionaries come with their pages.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk4::gio;
use gtk4::prelude::*;
use koreink_text::{Text, tr};

mod accounts_page;
mod backup_page;
pub(crate) use backup_page::{found_backups, read_error_words, whose_words};
mod buttons_page;
mod connect_page;
mod dict_page;
mod fonts_page;
mod gestures_page;
mod home_page;
mod keyboard_edit_page;
mod keyboard_page;
mod mouse_page;
mod pen_page;
mod plugins_page;
mod problems_page;
mod recovery_page;
mod screenshot_page;
mod size_page;
mod sleep_page;
mod system_page;
mod theme_page;
mod timezone_page;
mod topbar_page;
mod update_page;
mod usb_page;
mod users_page;

pub use users_page::lock_now;
mod wifi_page;

use crate::licenses::{self, Component};
use crate::sources;
use crate::ui::{Choice, Footer, Group, Ui};

/// The natural size of `w`, which has no parent yet, across `orientation` for `for_size`. It is
/// measured inside a window that is never shown, so the stylesheet's `window.koreink` rules apply.
pub(crate) fn natural(w: &gtk4::Widget, orientation: gtk4::Orientation, for_size: i32) -> i32 {
    let probe = gtk4::Window::new();
    probe.add_css_class("koreink");
    let holder = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    holder.add_css_class("ki-page");
    probe.set_child(Some(&holder));
    holder.append(w);
    let n = w.measure(orientation, for_size).1;
    holder.remove(w);
    probe.destroy();
    n
}

/// Book formats with a reader each (docs/07, "What the user sees").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// EPUB.
    Epub,
    /// PDF.
    Pdf,
    /// Comic book archives.
    Comics,
    /// FB2, MOBI, DjVu and others.
    Other,
}

impl Format {
    const ALL: [Format; 4] = [Format::Epub, Format::Pdf, Format::Comics, Format::Other];

    /// The content types of the format; the first is the one asked about.
    fn types(self) -> &'static [&'static str] {
        match self {
            Format::Epub => &["application/epub+zip"],
            Format::Pdf => &["application/pdf"],
            Format::Comics => &["application/vnd.comicbook+zip", "application/x-cbz"],
            Format::Other => &[
                "application/x-fictionbook+xml",
                "application/x-mobipocket-ebook",
                "image/vnd.djvu",
            ],
        }
    }

    fn name(self, t: &Text) -> String {
        match self {
            Format::Epub => tr!(t, "shell-settings-format-epub"),
            Format::Pdf => tr!(t, "shell-settings-format-pdf"),
            Format::Comics => tr!(t, "shell-settings-format-comics"),
            Format::Other => tr!(t, "shell-settings-format-other"),
        }
    }

    /// Apps that open any of the format's types, each once, in a steady order.
    fn readers(self) -> Vec<gio::AppInfo> {
        let mut out: Vec<gio::AppInfo> = Vec::new();
        for ty in self.types() {
            for app in gio::AppInfo::all_for_type(ty) {
                if !out.iter().any(|a| a.id() == app.id()) {
                    out.push(app);
                }
            }
        }
        out
    }

    /// The app that opens the format now.
    fn default_reader(self) -> Option<gio::AppInfo> {
        self.types()
            .iter()
            .find_map(|ty| gio::AppInfo::default_for_type(ty, false))
    }

    /// Make `app` open the format, for every type of it the app can open. Saved in
    /// `~/.config/mimeapps.list`, so other apps follow it too (docs/07).
    fn set_reader(self, app: &gio::AppInfo) -> Result<(), String> {
        let can: Vec<String> = app
            .supported_types()
            .iter()
            .map(|s| s.to_string())
            .collect();
        let mut done = false;
        for ty in self.types() {
            if can.iter().any(|c| c == ty) || !done {
                app.set_as_default_for_type(ty).map_err(|e| e.to_string())?;
                done = true;
            }
        }
        Ok(())
    }
}

/// A page under the list.
#[derive(Debug, Clone, PartialEq)]
enum Screen {
    /// Settings > Storage and Time > Time Zone, and a country or a part of the world in it.
    TimeZone(timezone_page::ZoneList),
    /// Home Page: which page the Books tab shows, and its sections.
    HomePage,
    /// How large covers are in the Library.
    LibraryCovers,
    /// The order of the home page's sections.
    HomeOrder,
    /// Default reader, one format at a time.
    Reader(Format),
    /// The book folders.
    Folders,
    /// Choosing a folder or file, showing `dir`, or the places to start from when `None`, for
    /// `purpose`.
    Pick {
        dir: Option<PathBuf>,
        page: u32,
        purpose: PickFor,
    },
    /// Dictionaries.
    Dictionaries,
    /// The first dictionary for books in a language.
    DictFirst { lang: String },
    /// Adding a dictionary: the download list at `page`, and Add from a File.
    DictAdd { page: u32 },
    /// Keyboard.
    Keyboard,
    /// Choosing the keyboard app.
    KeyboardApp,
    /// Adding an on-screen language.
    KeyboardLangAdd,
    /// One on-screen language, by its place in the list.
    KeyboardLang { at: usize },
    /// Editing a language's on-screen layout.
    KeyboardEdit { at: usize },
    /// The layout for Bluetooth and USB keyboards.
    KeyboardReal,
    /// A field to try the keyboard.
    KeyboardTry,
    /// Page turn buttons.
    PageButtons,
    /// Pen: test and choices (docs/06).
    Pen,
    /// Gestures (docs/04, `Gestures.png`).
    Gestures,
    /// What the top bar shows (`TopBar.png`).
    TopBar,
    /// What one gesture does, by its place in the list (`GestureAction.png`).
    GestureAction { at: usize },
    /// The app a gesture opens.
    GestureApp { at: usize },
    /// The edge size for gestures.
    GestureEdge,
    /// Pen > Side Button.
    PenSideButton,
    /// Mouse and touchpad (D96).
    Mouse,
    /// Set up page turn buttons by pressing them.
    ButtonSetup,
    /// Choosing the language the download list shows dictionaries for.
    DictLang { page: u32 },
    /// Fonts.
    Fonts,
    /// One of the two font lists.
    Font(fonts_page::Which),
    /// Size of everything.
    Size,
    /// Sleep and battery.
    SleepBattery,
    /// How long without a touch before sleeping.
    SleepAfter,
    /// How screenshots are saved (docs/25).
    Screenshots,
    /// What the USB port does with a computer (docs/25).
    Usb,
    /// Phones and Computers (docs/22).
    Phones,
    /// A paired phone or computer, by its ID.
    ConnectDevice(String),
    /// Add a phone or computer by its address.
    ConnectAddress,
    /// Text messages through a phone, by the phone's ID.
    Messages(String),
    /// One conversation: the phone's ID and the conversation's number.
    Conversation(String, i64),
    /// Which of Kore Ink's actions paired devices may run.
    ConnectCommands,
    /// A computer's own commands, by its ID.
    TheirCommands(String),
    /// This device as a computer's touchpad and keyboard, by its ID.
    Touchpad(String),
    /// This device as a computer's presenter remote, by its ID.
    Presenter(String),
    /// The sleep picture.
    SleepPicture,
    /// The themes, each drawn small (docs/11).
    Theme,
    /// Changing a theme, shown at once.
    ThemeEdit,
    /// A name for a new theme made from an included one, or a new name for an own theme.
    ThemeName { rename: bool },
    /// Asking before deleting an own theme.
    ThemeDelete,
    /// Wi-Fi.
    Wifi,
    /// A saved network's details: joining it by itself, its password, leaving and forgetting.
    WifiNetwork { ssid: String },
    /// The password for a network, over the Wi-Fi page.
    WifiJoin { ssid: String },
    /// Forgetting the network in use, over the Wi-Fi page.
    WifiForget { ssid: String },
    /// CrossPoint Sync / KOReader Sync account.
    Accounts,
    /// Confirmation before signing out of the sync account.
    AccountsSignOut,
    /// Plugins: installed ones, and installing one from a file (D84).
    Plugins,
    /// One installed plugin.
    Plugin { id: String },
    /// Asking before removing a plugin.
    PluginRemove { id: String },
    /// Installing a plugin from a file that was chosen.
    PluginInstall,
    /// The plugin sources: web addresses of lists of plugins to download (D86).
    PluginSources,
    /// Adding a plugin source.
    PluginSourceAdd,
    /// The plugins on one source's list, by its place in the list of sources.
    PluginSource { at: usize },
    /// The interface language.
    Language,
    /// Storage and time.
    Storage,
    /// About.
    About,
    /// About > Problem Reports (D146).
    Problems,
    /// One problem report, a page of its text.
    Problem { path: PathBuf, page: u32 },
    /// Updating Kore Ink from a file (D82).
    Update,
    /// Normal or testing updates (D97).
    UpdateChannel,
    /// Licenses and credits, a page of them at a time.
    Licenses { page: u32 },
    /// One component's license, a page of its text at a time.
    License { index: usize, page: u32 },
    /// Users (docs/18).
    Users,
    /// One person.
    User { user: String },
    /// A person's name.
    UserRename { user: String },
    /// Adding a person.
    UserAdd,
    /// Asking before removing a person.
    UserRemove { user: String },
    /// The person's own Reading mode.
    ReadingMode,
    /// The person's own PIN: 0 what there is, 1 typing a new one, 2 typing it again.
    Pin { step: u8, first: String },
    /// Changing the person's own password.
    Password,
    /// What opens when the device starts (docs/18).
    WhenStarts,
    /// Signing out so another person can sign in.
    SwitchUser,
    /// An administrator sets a new password for someone else (docs/23).
    PasswordFor { user: String },
    /// Recovery: safe start, going back and reset (docs/23).
    Recovery,
    /// Why the shell started safe, and what to do (docs/23).
    SafeStart,
    /// The device went back to an earlier version by itself.
    WentBack { from: String, to: String },
    /// Going back to the last working version.
    GoBack,
    /// Resetting the device: 0 what goes, 1 holding Reset.
    Reset { step: u8 },
    /// The person's own recovery code.
    RecoveryCode,
    /// Backup and moving to another device (docs/24).
    Backup,
}

/// What the picker chooses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickFor {
    /// A book folder.
    Folder,
    /// A folder holding a dictionary.
    Dictionary,
    /// An update file (D82).
    Update,
    /// A plugin package (D84).
    Plugin,
    /// The owner's own sleep picture (D85).
    Photo,
    /// A theme file (D94).
    Theme,
    /// The one folder Reading mode shows (docs/18).
    ReadingFolder,
    /// The folder a new backup goes in (D110).
    BackupFolder,
    /// A backup to bring back (D110).
    Backup,
}

/// A language offered on the Language page: its tag and its name in itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Language {
    /// BCP 47 tag, such as `ja`.
    pub tag: String,
    /// Its own name, such as 日本語.
    pub name: String,
}

/// Told when something starts (true) or ends (false).
type Changed = Rc<dyn Fn(bool)>;

/// How the Dark mode row reads and sets dark mode.
type DarkSwitch = (Rc<dyn Fn() -> bool>, Rc<dyn Fn(bool)>);

/// The Settings tab.
/// How a sync pass ended, in words, as Settings > Accounts says it.
pub fn sync_outcome_words(t: &Text, o: &crate::sync_run::Outcome) -> String {
    accounts_page::outcome_words(t, o)
}

pub struct SettingsTab {
    text: Rc<Text>,
    stack: RefCell<Vec<Screen>>,
    redraw: RefCell<Option<Rc<dyn Fn()>>>,
    /// Dark mode now, and how to change it; set by the shell.
    dark: RefCell<Option<DarkSwitch>>,
    /// Draws the top bar again, after Settings > Screen > Top Bar changes.
    bar_changed: RefCell<Option<Rc<dyn Fn()>>>,
    /// Called after the book folders change.
    folders_changed: RefCell<Option<Rc<dyn Fn()>>>,
    /// Opens Reading stats (docs/10), which lives with the Library.
    open_stats: RefCell<Option<Rc<dyn Fn()>>>,
    /// Called after the fonts change, to restyle the shell.
    look_changed: RefCell<Option<Rc<dyn Fn()>>>,
    /// A line shown once, such as why a change was not saved.
    note: RefCell<Option<String>>,
    /// Asked once, when a page first needs it.
    languages: RefCell<Option<Vec<Language>>>,
    /// Licenses and credits, read the first time they are shown.
    credits: RefCell<Option<Rc<Vec<Component>>>>,
    busy: Cell<bool>,
    /// Start Again has asked logind to restart the device (D100).
    restarting: Cell<bool>,
    /// The page's width, for wrapping text.
    width: Cell<i32>,
    /// The page of the list shown, from 1, when it takes more than one at larger sizes.
    list_page: Cell<u32>,
    /// The page of a page under the list, from 1, for pages that may not fit.
    sub_page: Cell<u32>,
    /// The download list's language; None is any.
    dict_filter: RefCell<Option<Option<String>>>,
    /// Page turn buttons, as the compositor reports them.
    page_buttons: RefCell<crate::control::PageButtons>,
    /// Mice and touchpads connected now (D96).
    mouse: RefCell<crate::control::Mouse>,
    /// Where Set Up by Pressing is.
    setup: RefCell<buttons_page::Setup>,
    /// Pens, as the compositor reports them.
    pen: RefCell<crate::control::PenState>,
    /// The Pen page's test area.
    pen_test: Rc<pen_page::PenTest>,
    /// The calibration page, while it is open.
    pen_calibration: RefCell<Option<Rc<pen_page::Calibration>>>,
    /// Starts the keyboard app; the shell gives it.
    keyboard_runner: RefCell<Option<Rc<crate::keyboards::Runner>>>,
    /// Page Turn Buttons shows Remote rather than This Device.
    buttons_remote: Cell<bool>,
    /// Quarter turns of the device in Page Turn Buttons' picture.
    buttons_turn: Cell<usize>,
    /// Dictionaries being downloaded, by name.
    dict_busy: RefCell<std::collections::HashSet<String>>,
    /// The compositor has reported a cover sensor.
    has_cover: Cell<bool>,
    /// The Wi-Fi device, when NetworkManager has one. Looked for again while there is none, so
    /// Wi-Fi shows once NetworkManager comes up after the shell.
    wifi: RefCell<Option<crate::wifi::Wifi>>,
    /// State for the Accounts page (CrossPoint Sync / KOReader Sync).
    accounts: RefCell<accounts_page::State>,
    /// Where updating from a file is.
    update: RefCell<update_page::State>,
    /// What Kore Ink's web site offers (D90).
    online: RefCell<update_page::Online>,
    /// Where a whole-system update is (D111).
    whole: RefCell<system_page::Whole>,
    /// Installing a plugin from a file.
    plugins: RefCell<plugins_page::State>,
    /// The lists read from plugin sources, by address (D86).
    plugin_lists: RefCell<std::collections::HashMap<String, plugins_page::ListState>>,
    /// Told true while an update installs and false after, so the device does not sleep.
    updating: RefCell<Option<Changed>>,
    /// The theme editor, while it is open.
    theme_edit: RefCell<Option<theme_page::Edit>>,
    /// The PIN pad on the PIN page.
    pin_pad: Rc<crate::unlock::Pad>,
    /// The keyboard layout being edited.
    kb_edit: RefCell<Option<keyboard_edit_page::Editing>>,
    /// Going back to the last working version (docs/23).
    back: RefCell<recovery_page::Back>,
    /// Reset keeps books.
    keep_books: Cell<bool>,
    /// A recovery code just made, shown once.
    made_code: RefCell<Option<String>>,
    /// Shows Books, from the Safe Start page.
    leave: RefCell<Option<Rc<dyn Fn()>>>,
    /// The Backup page (D110).
    backup: RefCell<backup_page::Backup>,
    /// The time zone search, while the Time Zone page is open.
    zone_filter: RefCell<Option<String>>,
}

impl std::fmt::Debug for SettingsTab {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SettingsTab") // text-check: not for people (debug output)
            .field("stack", &self.stack.borrow())
            .finish_non_exhaustive()
    }
}

impl SettingsTab {
    /// The tab.
    pub fn new(text: Rc<Text>) -> Rc<SettingsTab> {
        Rc::new(SettingsTab {
            text,
            stack: RefCell::new(Vec::new()),
            redraw: RefCell::new(None),
            dark: RefCell::new(None),
            bar_changed: RefCell::new(None),
            folders_changed: RefCell::new(None),
            open_stats: RefCell::new(None),
            look_changed: RefCell::new(None),
            note: RefCell::new(None),
            languages: RefCell::new(None),
            credits: RefCell::new(None),
            busy: Cell::new(false),
            restarting: Cell::new(false),
            width: Cell::new(0),
            list_page: Cell::new(1),
            sub_page: Cell::new(1),
            dict_filter: RefCell::new(None),
            page_buttons: RefCell::new(crate::control::PageButtons::default()),
            mouse: RefCell::new(crate::control::Mouse::default()),
            setup: RefCell::new(buttons_page::Setup::default()),
            pen: RefCell::new(crate::control::PenState::default()),
            pen_test: Rc::new(pen_page::PenTest::default()),
            pen_calibration: RefCell::new(None),
            buttons_remote: Cell::new(false),
            keyboard_runner: RefCell::new(None),
            buttons_turn: Cell::new(0),
            dict_busy: RefCell::new(std::collections::HashSet::new()),
            has_cover: Cell::new(false),
            wifi: RefCell::new(crate::wifi::Wifi::find()),
            accounts: RefCell::new(accounts_page::State::new()),
            update: RefCell::new(update_page::State::default()),
            online: RefCell::new(update_page::Online::default()),
            whole: RefCell::new(system_page::Whole::default()),
            plugins: RefCell::new(plugins_page::State::default()),
            plugin_lists: RefCell::new(std::collections::HashMap::new()),
            updating: RefCell::new(None),
            theme_edit: RefCell::new(None),
            pin_pad: crate::unlock::Pad::new(),
            kb_edit: RefCell::new(None),
            back: RefCell::new(recovery_page::Back::default()),
            keep_books: Cell::new(true),
            made_code: RefCell::new(None),
            leave: RefCell::new(None),
            backup: RefCell::new(backup_page::Backup::default()),
            zone_filter: RefCell::new(None),
        })
    }

    /// The Dark mode row reads `now` and calls `set`.
    pub fn set_dark(&self, now: Rc<dyn Fn() -> bool>, set: Rc<dyn Fn(bool)>) {
        self.dark.replace(Some((now, set)));
    }

    /// What draws the top bar again, from the shell.
    pub fn set_bar_changed(&self, f: Rc<dyn Fn()>) {
        self.bar_changed.replace(Some(f));
    }

    /// Dark mode now, when the shell has connected it.
    pub fn dark_now(&self) -> Option<bool> {
        self.dark.borrow().as_ref().map(|(now, _)| now())
    }

    /// Turn dark mode on or off, as the Dark mode row does.
    pub fn set_dark_mode(&self, on: bool) {
        let set = self.dark.borrow().as_ref().map(|(_, set)| Rc::clone(set));
        if let Some(set) = set {
            set(on);
        }
    }

    /// A card came or went: the pages that list them are drawn again.
    pub fn cards_changed(&self) {
        let shown = matches!(
            self.stack.borrow().last(),
            Some(Screen::Storage | Screen::Folders)
        );
        if shown {
            self.redraw();
        }
    }

    /// `f` runs after the book folders change.
    pub fn on_folders_changed(&self, f: Rc<dyn Fn()>) {
        self.folders_changed.replace(Some(f));
    }

    /// The Reading Stats row runs `go`.
    pub fn on_open_stats(&self, go: Rc<dyn Fn()>) {
        self.open_stats.replace(Some(go));
    }

    /// What starts the keyboard app, so Keyboard App can change it.
    pub fn set_keyboard_runner(&self, r: Rc<crate::keyboards::Runner>) {
        self.keyboard_runner.replace(Some(r));
    }

    /// The device has a cover sensor, so the cover rows show.
    pub fn set_has_cover(&self, has: bool) {
        if self.has_cover.replace(has) != has
            && matches!(self.stack.borrow().last(), Some(Screen::SleepBattery))
        {
            self.redraw();
        }
    }

    /// `f` runs after the fonts change, and draws the page again.
    pub fn on_look_changed(&self, f: Rc<dyn Fn()>) {
        self.look_changed.replace(Some(f));
    }

    /// True when a page under the list is shown.
    pub fn deep(&self) -> bool {
        !self.stack.borrow().is_empty()
    }

    /// Open Settings > Sleep and Battery, as the low battery notice's Change This does.
    pub fn open_sleep_battery(&self) {
        self.go_home();
        self.stack.borrow_mut().push(Screen::SleepBattery);
        self.redraw();
    }

    /// Back to the list.
    pub fn go_home(&self) {
        // Leaving Settings leaves the theme editor too, without saving.
        self.theme_edit.replace(None);
        self.kb_edit.replace(None);
        if crate::themes::draft().is_some() {
            crate::themes::set_draft(None);
            self.fonts_changed();
        }
        self.stack.borrow_mut().clear();
        self.list_page.set(1);
        self.sub_page.set(1);
        self.note.replace(None);
    }

    /// A paragraph as wide as the page, so it is measured at that width and never makes the page
    /// taller than the screen.
    fn para(&self, ui: &Ui, text: &str) -> gtk4::Label {
        let l = ui.paragraph(text);
        l.set_size_request(self.width.get().max(1), -1);
        l
    }

    fn redraw(&self) {
        let r = self.redraw.borrow().clone();
        if let Some(r) = r {
            r();
        }
    }

    /// `s` is the page Settings shows now.
    fn showing(&self, s: Screen) -> bool {
        self.stack.borrow().last() == Some(&s)
    }

    fn open(self: &Rc<Self>, s: Screen) {
        self.note.replace(None);
        self.sub_page.set(1);
        let setup = s == Screen::ButtonSetup;
        if s == Screen::Update {
            // The site is read again each time the page opens (docs/08), unless downloading.
            self.forget_online();
            self.forget_whole();
        }
        if s == Screen::Backup {
            // What a backup would hold is looked at again each time the page opens.
            self.forget_backup_plan();
        }
        self.stack.borrow_mut().push(s);
        if setup {
            self.start_setup();
        } else {
            self.redraw();
        }
    }

    fn back(self: &Rc<Self>) {
        self.note.replace(None);
        self.sub_page.set(1);
        let left = self.stack.borrow_mut().pop();
        if left == Some(Screen::ButtonSetup) {
            self.stop_setup();
        }
        if left == Some(Screen::TimeZone(timezone_page::ZoneList::Top)) {
            self.zone_filter.replace(None);
        }
        if matches!(left, Some(Screen::KeyboardEdit { .. })) {
            // Back leaves the layout editor without saving.
            self.kb_edit.replace(None);
        }
        if left == Some(Screen::ThemeEdit) {
            // Back leaves the editor without saving, and the theme in use shows again.
            self.leave_editor();
        }
        self.redraw();
    }

    fn title_row(self: &Rc<Self>, ui: &Ui, title: &str) -> gtk4::Box {
        let row = ui.title_row(title);
        if let Some(back) = row.first_child()
            && let Ok(b) = back.downcast::<gtk4::Button>()
        {
            let me = Rc::clone(self);
            b.connect_clicked(move |_| me.back());
        }
        row
    }

    fn opens(self: &Rc<Self>, b: &gtk4::Button, s: Screen) {
        let me = Rc::clone(self);
        b.connect_clicked(move |_| me.open(s.clone()));
    }

    /// The tab's page, under the Home tabs.
    pub fn body(
        self: &Rc<Self>,
        ui: &Ui,
        tabs: gtk4::Box,
        width: i32,
        height: i32,
        redraw: Rc<dyn Fn()>,
    ) -> gtk4::Widget {
        self.redraw.replace(Some(redraw));
        self.width.set(width);
        let page = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 * 2);
        page.add_css_class("ki-page");
        page.set_vexpand(true);
        let top = self.stack.borrow().last().cloned();
        match top {
            None => {
                page.append(&tabs);
                self.list(ui, &page, height);
            }
            Some(Screen::HomePage) => self.home_page(ui, &page),
            Some(Screen::LibraryCovers) => self.covers_page(ui, &page),
            Some(Screen::HomeOrder) => self.home_order_page(ui, &page),
            Some(Screen::Reader(f)) => self.reader_page(ui, &page, f),
            Some(Screen::Folders) => self.folders_page(ui, &page),
            Some(Screen::Pick {
                dir,
                page: n,
                purpose,
            }) => {
                self.pick_page(ui, &page, dir.as_deref(), n, purpose, width, height);
            }
            Some(Screen::Dictionaries) => self.dict_page(ui, &page, height),
            Some(Screen::DictFirst { lang }) => self.dict_first_page(ui, &page, &lang),
            Some(Screen::DictAdd { page: n }) => self.dict_add_page(ui, &page, n, width, height),
            Some(Screen::PageButtons) => self.buttons_page(ui, &page),
            Some(Screen::Pen) => self.pen_page(ui, &page),
            Some(Screen::Gestures) => self.gestures_page(ui, &page),
            Some(Screen::TopBar) => self.top_bar_page(ui, &page),
            Some(Screen::GestureAction { at }) => self.gesture_action_page(ui, &page, at),
            Some(Screen::GestureApp { at }) => self.gesture_app_page(ui, &page, at),
            Some(Screen::GestureEdge) => self.gesture_edge_page(ui, &page),
            Some(Screen::PenSideButton) => self.pen_side_button_page(ui, &page),
            Some(Screen::Mouse) => self.mouse_page(ui, &page, height),
            Some(Screen::Keyboard) => self.keyboard_page(ui, &page, height),
            Some(Screen::KeyboardApp) => self.keyboard_app_page(ui, &page),
            Some(Screen::KeyboardLangAdd) => self.keyboard_lang_add_page(ui, &page),
            Some(Screen::KeyboardLang { at }) => self.keyboard_lang_page(ui, &page, at),
            Some(Screen::KeyboardEdit { at }) => self.keyboard_edit_page(ui, &page, at),
            Some(Screen::KeyboardReal) => self.keyboard_real_page(ui, &page),
            Some(Screen::KeyboardTry) => self.keyboard_try_page(ui, &page),
            Some(Screen::ButtonSetup) => self.button_setup_page(ui, &page),
            Some(Screen::DictLang { page: n }) => self.dict_lang_page(ui, &page, n, width, height),
            Some(Screen::Fonts) => self.fonts_page(ui, &page, height),
            Some(Screen::Font(which)) => self.font_page(ui, &page, which),
            Some(Screen::Size) => self.size_page(ui, &page, height),
            Some(Screen::SleepBattery) => self.sleep_battery_page(ui, &page, height),
            Some(Screen::SleepAfter) => self.sleep_after_page(ui, &page),
            Some(Screen::Screenshots) => self.screenshot_page(ui, &page),
            Some(Screen::Usb) => self.usb_page(ui, &page),
            Some(Screen::Phones) => self.phones_page(ui, &page),
            Some(Screen::ConnectDevice(id)) => self.connect_device_page(ui, &page, &id),
            Some(Screen::ConnectAddress) => self.connect_address_page(ui, &page),
            Some(Screen::Messages(id)) => self.messages_page(ui, &page, &id),
            Some(Screen::ConnectCommands) => self.connect_commands_page(ui, &page),
            Some(Screen::TheirCommands(id)) => self.their_commands_page(ui, &page, &id),
            Some(Screen::Touchpad(id)) => self.touchpad_page(ui, &page, &id),
            Some(Screen::Presenter(id)) => self.presenter_page(ui, &page, &id),
            Some(Screen::Conversation(id, thread)) => {
                self.conversation_page(ui, &page, &id, thread);
            }
            Some(Screen::SleepPicture) => self.sleep_screen_page(ui, &page, height),
            Some(Screen::Theme) => self.theme_page(ui, &page, height),
            Some(Screen::ThemeEdit) => self.theme_edit_page(ui, &page, height),
            Some(Screen::ThemeName { rename }) => self.theme_name_page(ui, &page, rename),
            Some(Screen::ThemeDelete) => self.theme_delete_page(ui, &page),
            Some(Screen::Wifi) => self.wifi_page(ui, &page, height),
            Some(Screen::WifiNetwork { ssid }) => self.wifi_network_page(ui, &page, &ssid),
            Some(Screen::WifiJoin { ssid }) => self.wifi_join_page(ui, &page, &ssid, height),
            Some(Screen::WifiForget { ssid }) => self.wifi_forget_page(ui, &page, &ssid, height),
            Some(Screen::Accounts) => self.accounts_page(ui, &page, width, height),
            Some(Screen::AccountsSignOut) => self.accounts_sign_out_page(ui, &page, height),
            Some(Screen::Plugins) => self.plugins_page(ui, &page, height),
            Some(Screen::Plugin { id }) => self.plugin_page(ui, &page, &id, height),
            Some(Screen::PluginRemove { id }) => self.plugin_remove_page(ui, &page, &id),
            Some(Screen::PluginInstall) => self.plugin_install_page(ui, &page, height),
            Some(Screen::PluginSources) => self.plugin_sources_page(ui, &page, height),
            Some(Screen::PluginSourceAdd) => self.plugin_source_add_page(ui, &page),
            Some(Screen::PluginSource { at }) => self.plugin_source_page(ui, &page, at, height),
            Some(Screen::Language) => self.language_page(ui, &page),
            Some(Screen::Storage) => self.storage_page(ui, &page),
            Some(Screen::TimeZone(list)) => self.timezone_page(ui, &page, &list, height),
            Some(Screen::About) => self.about_page(ui, &page),
            Some(Screen::Problems) => self.problems_page(ui, &page, height),
            Some(Screen::Problem { path, page: n }) => {
                self.problem_page(ui, &page, &path, n, width, height);
            }
            Some(Screen::Update) => self.update_page(ui, &page, height),
            Some(Screen::UpdateChannel) => self.update_channel_page(ui, &page),
            Some(Screen::Licenses { page: n }) => self.licenses_page(ui, &page, n, width, height),
            Some(Screen::Users) => self.users_page(ui, &page),
            Some(Screen::User { user }) => self.user_page(ui, &page, &user, height),
            Some(Screen::UserRename { user }) => self.user_rename_page(ui, &page, &user),
            Some(Screen::UserAdd) => self.user_add_page(ui, &page),
            Some(Screen::UserRemove { user }) => self.user_remove_page(ui, &page, &user),
            Some(Screen::ReadingMode) => self.reading_mode_page(ui, &page, height),
            Some(Screen::Pin { step, first }) => self.pin_page(ui, &page, step, &first),
            Some(Screen::WhenStarts) => self.when_starts_page(ui, &page),
            Some(Screen::SwitchUser) => self.switch_user_page(ui, &page),
            Some(Screen::Password) => self.password_page(ui, &page, None),
            Some(Screen::PasswordFor { user }) => self.password_page(ui, &page, Some(&user)),
            Some(Screen::Recovery) => self.recovery_page(ui, &page),
            Some(Screen::SafeStart) => self.safe_start_page(ui, &page),
            Some(Screen::WentBack { from, to }) => self.went_back_page(ui, &page, &from, &to),
            Some(Screen::GoBack) => self.go_back_page(ui, &page),
            Some(Screen::Reset { step }) => self.reset_page(ui, &page, step),
            Some(Screen::RecoveryCode) => self.recovery_code_page(ui, &page),
            Some(Screen::Backup) => self.backup_page(ui, &page, height),
            Some(Screen::License { index, page: n }) => {
                self.license_page(ui, &page, index, n, width, height);
            }
        }
        if let Some(n) = self.note.borrow().as_ref() {
            page.append(&self.para(ui, n));
        }
        page.upcast()
    }

    /// Show `parts` under what `page` holds, as many as fit in `height`, page `n` of them, with
    /// Previous and Next when they take more than one (docs/10: at larger sizes pages hold fewer
    /// items, and nothing is cut off). A list from [`Ui::list`] fills a page row by row and goes
    /// on at the top of the next one, so lists are as long as the room allows rather than
    /// moving whole to the next page. Pages are laid out for real while they are filled, so what
    /// is measured is what is shown.
    fn paged(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        parts: Vec<gtk4::Widget>,
        height: i32,
        n: &Cell<u32>,
        go: Rc<dyn Fn(u32)>,
    ) {
        let width = self.width.get().max(1);
        let gap = ui.tokens.gap as i32 * 2;
        let used = natural(page.upcast_ref(), gtk4::Orientation::Vertical, width);
        let footer_h = natural(
            ui.footer(Footer { page: 1, pages: 2 }).upcast_ref(),
            gtk4::Orientation::Vertical,
            width,
        );
        let units = units(parts);
        let room = |footer: bool| height - used - if footer { footer_h + gap } else { 0 };
        let probe = Probe::new(gap);
        let all: Vec<usize> = (0..units.len()).collect();
        // Which units go on which page.
        let pages: Vec<Vec<usize>> = if probe.height(&units, &all, width) <= room(false) {
            vec![all]
        } else {
            let mut pages: Vec<Vec<usize>> = vec![Vec::new()];
            for i in 0..units.len() {
                let fits = pages.last().is_some_and(|p| {
                    let mut with = p.clone();
                    with.push(i);
                    p.is_empty() || probe.height(&units, &with, width) <= room(true)
                });
                match pages.last_mut() {
                    Some(p) if fits => p.push(i),
                    _ => pages.push(vec![i]),
                }
            }
            pages
        };
        probe.close();
        let count = u32::try_from(pages.len()).unwrap_or(1);
        let at = n.get().clamp(1, count);
        n.set(at);
        let shown = pages
            .get(usize::try_from(at - 1).unwrap_or(0))
            .cloned()
            .unwrap_or_default();
        lay_out(&units, &shown, page);
        if count > 1 {
            let spacer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            spacer.set_vexpand(true);
            page.append(&spacer);
            let (footer, prev, next) = ui.footer_parts(Footer {
                page: at,
                pages: count,
            });
            for (button, to) in [
                (prev, at.saturating_sub(1).max(1)),
                (next, (at + 1).min(count)),
            ] {
                let go = Rc::clone(&go);
                button.connect_clicked(move |_| go(to));
            }
            page.append(&footer);
        }
    }

    /// One choice of several: side by side when the names fit in `width`, else one under another
    /// (docs/10: nothing is cut off at larger sizes). `pick` gets the index chosen.
    fn pick_one(
        &self,
        ui: &Ui,
        names: &[String],
        at: usize,
        width: i32,
        pick: Rc<dyn Fn(usize)>,
    ) -> gtk4::Widget {
        let seg = ui.segments(names, at);
        if natural(seg.upcast_ref(), gtk4::Orientation::Horizontal, -1) <= width {
            let mut c = seg.first_child();
            let mut i = 0;
            while let Some(w) = c {
                c = w.next_sibling();
                if let Ok(b) = w.downcast::<gtk4::Button>() {
                    let pick = Rc::clone(&pick);
                    b.connect_clicked(move |_| pick(i));
                }
                i += 1;
            }
            return seg.upcast();
        }
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        let mut first: Option<gtk4::CheckButton> = None;
        for (i, name) in names.iter().enumerate() {
            let chosen = i == at;
            let b = ui.choice(
                &Choice {
                    name: name.clone(),
                    note: String::new(),
                },
                chosen,
                first.as_ref(),
            );
            b.add_css_class("ki-row");
            first.get_or_insert_with(|| b.clone());
            let pick = Rc::clone(&pick);
            b.connect_toggled(move |b| {
                if b.is_active() && !chosen {
                    pick(i);
                }
            });
            panel.append(&b);
        }
        panel.upcast()
    }

    fn list(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, height: i32) {
        let t = &self.text;
        let mut groups = Vec::new();

        // Home and reading.
        let mut rows: Vec<gtk4::Widget> = Vec::new();
        let b = ui.row(
            &tr!(t, "shell-settings-home-page"),
            &self.home_page_name(crate::books::home_choice().page),
            true,
        );
        self.opens(&b, Screen::HomePage);
        rows.push(b.upcast());
        let b = ui.row(
            &tr!(t, "shell-settings-library-covers"),
            &self.covers_name(crate::fonts::CoverSize::load_saved()),
            true,
        );
        self.opens(&b, Screen::LibraryCovers);
        rows.push(b.upcast());
        if Format::ALL.iter().any(|f| !f.readers().is_empty()) {
            let now = Format::Epub
                .default_reader()
                .or_else(|| Format::ALL.iter().find_map(|f| f.default_reader()))
                .map(|a| a.display_name().to_string())
                .unwrap_or_default();
            let first = Format::ALL
                .into_iter()
                .find(|f| !f.readers().is_empty())
                .unwrap_or(Format::Epub);
            let b = ui.row(&tr!(t, "shell-settings-default-reader"), &now, true);
            self.opens(&b, Screen::Reader(first));
            rows.push(b.upcast());
        }
        let folders = sources::book_folders().len();
        let b = ui.row(
            &tr!(t, "shell-settings-book-folders"),
            &tr!(t, "shell-settings-folders-count", count = folders),
            true,
        );
        self.opens(&b, Screen::Folders);
        rows.push(b.upcast());
        let b = ui.row(&tr!(t, "shell-dict-title"), &self.dict_count_words(), true);
        self.opens(&b, Screen::Dictionaries);
        rows.push(b.upcast());
        let open_stats = self.open_stats.borrow().clone();
        if let Some(go) = open_stats {
            let time = crate::stats::duration(t, crate::stats::last_week_seconds().unwrap_or(0));
            let b = ui.row(
                &tr!(t, "shell-stats-title"),
                &tr!(t, "shell-stats-row-value", time = time),
                true,
            );
            b.connect_clicked(move |_| go());
            rows.push(b.upcast());
        }
        let b = ui.row(&tr!(t, "shell-plugins-title"), &self.plugins_words(), true);
        self.opens(&b, Screen::Plugins);
        rows.push(b.upcast());
        groups.push(Group {
            heading: Some(tr!(t, "shell-settings-home-reading")),
            rows,
        });

        // Screen.
        let sleep = crate::sleep::settings();
        let mut rows: Vec<gtk4::Widget> = Vec::new();
        let b = ui.row(&tr!(t, "shell-theme-title"), &self.theme_name(), true);
        self.opens(&b, Screen::Theme);
        rows.push(b.upcast());
        let b = ui.row(
            &tr!(t, "shell-sleep-screen"),
            &self.picture_name(sleep.picture),
            true,
        );
        self.opens(&b, Screen::SleepPicture);
        rows.push(b.upcast());
        let b = ui.row(&tr!(t, "shell-topbar-title"), "", true);
        self.opens(&b, Screen::TopBar);
        rows.push(b.upcast());
        if let Some((now, set)) = self.dark.borrow().clone() {
            let row = ui.switch_row(&tr!(t, "shell-settings-dark"), now());
            if let Some(sw) = row.last_child().and_downcast::<gtk4::ToggleButton>() {
                sw.connect_toggled(move |b| set(b.is_active()));
            }
            rows.push(row.upcast());
        }
        let shots = ui.row(&tr!(t, "shell-shot-title"), &self.screenshot_words(), true);
        self.opens(&shots, Screen::Screenshots);
        rows.push(shots.upcast());
        groups.push(Group {
            heading: Some(tr!(t, "shell-settings-screen")),
            rows,
        });

        // Text and size.
        let fonts = ui.row(&tr!(t, "shell-settings-fonts"), &self.fonts().ui_font, true);
        self.opens(&fonts, Screen::Fonts);
        let size = ui.row(
            &tr!(t, "shell-settings-everything"),
            &self.everything_name(self.everything()),
            true,
        );
        self.opens(&size, Screen::Size);
        groups.push(Group {
            heading: Some(tr!(t, "shell-settings-text-size")),
            rows: vec![fonts.upcast(), size.upcast()],
        });

        // Connections.
        let mut conn_rows: Vec<gtk4::Widget> = Vec::new();
        if let Some(w) = &self.wifi() {
            let b = ui.row(&tr!(t, "shell-tile-wifi"), &self.wifi_words(w), true);
            self.opens(&b, Screen::Wifi);
            conn_rows.push(b.upcast());
        }
        let acct = ui.row(
            &tr!(t, "shell-accounts-title"),
            &self.accounts_words(),
            true,
        );
        self.opens(&acct, Screen::Accounts);
        conn_rows.push(acct.upcast());
        let phones = ui.row(&tr!(t, "shell-connect-title"), &self.connect_words(), true);
        self.opens(&phones, Screen::Phones);
        conn_rows.push(phones.upcast());
        groups.push(Group {
            heading: Some(tr!(t, "shell-settings-connections")),
            rows: conn_rows,
        });

        // This device.
        let mut rows: Vec<gtk4::Widget> = Vec::new();
        let langs = self.languages();
        if langs.len() > 1 {
            let now = langs
                .iter()
                .find(|l| {
                    l.tag == self.text.language().language.as_str()
                        || l.tag == self.text.language().to_string()
                })
                .map(|l| l.name.clone())
                .unwrap_or_default();
            let b = ui.row(&tr!(t, "shell-settings-language"), &now, true);
            self.opens(&b, Screen::Language);
            rows.push(b.upcast());
        }
        let b = ui.row(
            &tr!(t, "shell-keyboard-title"),
            &self.keyboard_words(),
            true,
        );
        self.opens(&b, Screen::Keyboard);
        rows.push(b.upcast());
        if let Some(b) = self.pen_row(ui) {
            rows.push(b.upcast());
        }
        let b = ui.row(
            &tr!(t, "shell-gestures-title"),
            &self.gestures_words(),
            true,
        );
        self.opens(&b, Screen::Gestures);
        rows.push(b.upcast());
        if self.page_buttons.borrow().any() {
            let b = ui.row(&tr!(t, "shell-buttons-title"), &self.buttons_words(), true);
            self.opens(&b, Screen::PageButtons);
            rows.push(b.upcast());
        }
        if self.has_mouse() {
            let b = ui.row(&tr!(t, "shell-mouse-title"), &self.mouse_words(), true);
            self.opens(&b, Screen::Mouse);
            rows.push(b.upcast());
        }
        let b = ui.row(
            &tr!(t, "shell-settings-sleep-battery"),
            &self.sleep_after_words(sleep.after),
            true,
        );
        self.opens(&b, Screen::SleepBattery);
        rows.push(b.upcast());
        let b = ui.row(&tr!(t, "shell-users-title"), &self.users_words(), true);
        self.opens(&b, Screen::Users);
        rows.push(b.upcast());
        let b = ui.row(&tr!(t, "shell-backup-title"), &self.backup_words(), true);
        self.opens(&b, Screen::Backup);
        rows.push(b.upcast());
        let free = home_space()
            .map(|(free, _)| size_words(t, free))
            .unwrap_or_default();
        let b = ui.row(&tr!(t, "shell-settings-storage"), &free, true);
        self.opens(&b, Screen::Storage);
        rows.push(b.upcast());
        if crate::usb::shown() {
            let b = ui.row(
                &tr!(t, "shell-usb-title"),
                &crate::usb::name(t, &crate::usb::chosen()),
                true,
            );
            self.opens(&b, Screen::Usb);
            rows.push(b.upcast());
        }
        // Updates are a row of their own, not under About (D97, the owner's ask).
        let b = ui.row(
            &tr!(t, "shell-update-title"),
            &update_page::channel_name(t, crate::update_site::channel()),
            true,
        );
        self.opens(&b, Screen::Update);
        rows.push(b.upcast());
        let b = ui.row(
            &tr!(t, "shell-settings-about"),
            &tr!(t, "shell-settings-version", version = crate::RELEASE),
            true,
        );
        self.opens(&b, Screen::About);
        rows.push(b.upcast());
        groups.push(Group {
            heading: Some(tr!(t, "shell-settings-device")),
            rows,
        });
        let parts = groups
            .into_iter()
            .map(|g| ui.list(vec![g]).upcast())
            .collect();
        let me = Rc::clone(self);
        let go: Rc<dyn Fn(u32)> = Rc::new(move |n| {
            me.list_page.set(n);
            me.redraw();
        });
        self.paged(ui, page, parts, height, &self.list_page, go);
    }

    // ----- Default reader -----

    fn reader_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, format: Format) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-settings-default-reader")));
        let shown: Vec<Format> = Format::ALL
            .into_iter()
            .filter(|f| !f.readers().is_empty())
            .collect();
        let names: Vec<String> = shown.iter().map(|f| f.name(t)).collect();
        let at = shown.iter().position(|f| *f == format).unwrap_or(0);
        let seg = ui.segments(&names, at);
        let mut child = seg.first_child();
        for f in &shown {
            let Some(c) = child else { break };
            child = c.next_sibling();
            if let Ok(b) = c.downcast::<gtk4::Button>() {
                let me = Rc::clone(self);
                let f = *f;
                b.connect_clicked(move |_| {
                    if let Some(top) = me.stack.borrow_mut().last_mut() {
                        *top = Screen::Reader(f);
                    }
                    me.redraw();
                });
            }
        }
        if shown.len() > 1 {
            page.append(&seg);
        }
        let readers = format.readers();
        let now = format.default_reader();
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        let mut first: Option<gtk4::CheckButton> = None;
        for app in readers {
            let chosen = now.as_ref().is_some_and(|n| n.id() == app.id());
            let note = app.description().map(|d| d.to_string()).unwrap_or_default();
            let b = ui.choice(
                &Choice {
                    name: app.display_name().to_string(),
                    note,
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
                if let Err(e) = format.set_reader(&app) {
                    me.note
                        .replace(Some(tr!(me.text, "shell-not-saved", reason = e)));
                }
                me.redraw();
            });
            panel.append(&b);
        }
        page.append(&panel);
    }

    // ----- Book folders -----

    fn folders_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-settings-book-folders")));
        let main = sources::book_folder();
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        for f in sources::book_folders() {
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
            row.add_css_class("ki-row");
            let words = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            words.set_valign(gtk4::Align::Center);
            words.set_hexpand(true);
            let name = ui.text_label(&shown_path(&f));
            name.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
            words.append(&name);
            let on_card = crate::cards::mounted().contains(&f)
                && crate::settings::path()
                    .is_none_or(|p| !crate::settings::book_folders(&p).contains(&f));
            if Some(&f) == main.as_ref() {
                let n = ui.text_label(&tr!(t, "shell-settings-folder-main"));
                n.add_css_class("ki-note");
                words.append(&n);
            } else if on_card {
                // A card's books join by themselves while it is in (docs/25).
                let n = ui.text_label(&tr!(t, "shell-settings-folder-card"));
                n.add_css_class("ki-note");
                words.append(&n);
            } else if !f.is_dir() {
                let n = ui.text_label(&tr!(t, "shell-settings-folder-missing"));
                n.add_css_class("ki-note");
                words.append(&n);
            }
            row.append(&words);
            if Some(&f) != main.as_ref() && !on_card {
                let remove = ui.button(&tr!(t, "shell-settings-folder-remove"), false);
                ui.named(
                    &remove,
                    &tr!(
                        t,
                        "shell-settings-folder-remove-named",
                        folder = shown_path(&f)
                    ),
                );
                remove.set_valign(gtk4::Align::Center);
                let me = Rc::clone(self);
                remove.connect_clicked(move |_| me.change_folders(|all| all.retain(|x| *x != f)));
                row.append(&remove);
            }
            panel.append(&row);
        }
        page.append(&panel);
        if !crate::cards::mounted().is_empty()
            && let Some(path) = crate::settings::path()
        {
            let on = crate::settings::flag(&path, "downloads_to_card");
            let row = ui.switch_row(&tr!(t, "shell-settings-downloads-card"), on);
            if let Some(sw) = row.last_child().and_downcast::<gtk4::ToggleButton>() {
                sw.connect_toggled(move |b| {
                    let _ = crate::settings::save_flag(&path, "downloads_to_card", b.is_active());
                });
            }
            let group = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            group.add_css_class("ki-group");
            group.set_overflow(gtk4::Overflow::Hidden);
            group.append(&row);
            page.append(&group);
        }
        let add = ui.button(&tr!(t, "shell-settings-folder-add"), false);
        self.opens(
            &add,
            Screen::Pick {
                dir: None,
                page: 1,
                purpose: PickFor::Folder,
            },
        );
        page.append(&add);
        page.append(&self.para(ui, &tr!(t, "shell-settings-folders-note")));
    }

    fn change_folders(self: &Rc<Self>, f: impl FnOnce(&mut Vec<PathBuf>)) {
        let Some(path) = crate::settings::path() else {
            return;
        };
        let mut added = crate::settings::book_folders(&path);
        f(&mut added);
        let main = sources::book_folder();
        added.retain(|p| Some(p) != main.as_ref());
        added.dedup();
        match crate::settings::save_book_folders(&path, &added) {
            Ok(()) => {
                let changed = self.folders_changed.borrow().clone();
                if let Some(c) = changed {
                    c();
                }
            }
            Err(e) => {
                self.note.replace(Some(tr!(
                    self.text,
                    "shell-not-saved",
                    reason = e.to_string()
                )));
            }
        }
        self.redraw();
    }

    #[allow(clippy::too_many_arguments)]
    fn pick_page(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        dir: Option<&Path>,
        n: u32,
        purpose: PickFor,
        width: i32,
        height: i32,
    ) {
        let t = &self.text;
        let title = match purpose {
            PickFor::Dictionary => tr!(t, "shell-dict-from-file"),
            PickFor::Folder => tr!(t, "shell-settings-folder-add"),
            PickFor::ReadingFolder => tr!(t, "shell-reading-books-folder"),
            PickFor::Update => tr!(t, "shell-update-choose"),
            PickFor::Plugin => tr!(t, "shell-plugins-choose"),
            PickFor::Photo => tr!(t, "shell-sleep-photo-choose"),
            PickFor::Theme => tr!(t, "shell-theme-choose"),
            PickFor::BackupFolder => tr!(t, "shell-backup-where"),
            PickFor::Backup => tr!(t, "shell-backup-choose"),
        };
        page.append(&self.title_row(ui, &title));
        let (places, here): (Vec<(String, PathBuf)>, Option<PathBuf>) = match dir {
            None => (start_places(t), None),
            Some(d) => (
                subfolders(d)
                    .into_iter()
                    .map(|p| (file_name(&p), p))
                    .collect(),
                Some(d.to_path_buf()),
            ),
        };
        if let Some(h) = &here {
            let line = ui.text_label(&shown_path(h));
            line.set_ellipsize(gtk4::pango::EllipsizeMode::Start);
            page.append(&line);
            if purpose == PickFor::Dictionary {
                page.append(&self.add_dict_button(ui, h));
            } else if purpose == PickFor::Plugin && h.join("plugin.toml").is_file() {
                // A plugin's own folder, not packed (D93).
                let use_it = ui.button(&tr!(t, "shell-plugins-use-folder"), true);
                let me = Rc::clone(self);
                let chosen = h.clone();
                use_it.connect_clicked(move |_| me.plugin_chosen(chosen.clone()));
                page.append(&use_it);
            } else if purpose == PickFor::Folder {
                let main = sources::book_folders();
                let use_it = ui.button(&tr!(t, "shell-settings-folder-use"), true);
                if main.contains(h) {
                    use_it.set_sensitive(false);
                }
                let me = Rc::clone(self);
                let chosen = h.clone();
                use_it.connect_clicked(move |_| {
                    let chosen = chosen.clone();
                    me.stack
                        .borrow_mut()
                        .retain(|s| !matches!(s, Screen::Pick { .. }));
                    me.change_folders(move |all| all.push(chosen));
                });
                page.append(&use_it);
            } else if purpose == PickFor::BackupFolder {
                let save = ui.button(&tr!(t, "shell-backup-save-here"), true);
                let me = Rc::clone(self);
                let chosen = h.clone();
                save.connect_clicked(move |_| me.backup_folder_chosen(chosen.clone()));
                page.append(&save);
            } else if purpose == PickFor::ReadingFolder {
                let use_it = ui.button(&tr!(t, "shell-settings-folder-use"), true);
                let me = Rc::clone(self);
                let chosen = h.clone();
                use_it.connect_clicked(move |_| {
                    me.stack
                        .borrow_mut()
                        .retain(|s| !matches!(s, Screen::Pick { .. }));
                    me.reading_folder_chosen(chosen.clone());
                });
                page.append(&use_it);
            }
        }
        let row_h = ui
            .row("M", "", true)
            .measure(gtk4::Orientation::Vertical, width)
            .1;
        let used = page.measure(gtk4::Orientation::Vertical, width).1;
        let footer_h = ui
            .footer(Footer { page: 1, pages: 2 })
            .measure(gtk4::Orientation::Vertical, width)
            .1;
        let room = height - used - footer_h - ui.tokens.gap as i32 * 6;
        let per = usize::try_from(room / row_h.max(1)).unwrap_or(1).max(1);
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        panel.set_valign(gtk4::Align::Start);
        // Update files in the folder shown, after its folders.
        let files: Vec<PathBuf> = match (&here, purpose) {
            (Some(h), PickFor::Update) => update_files(h),
            (Some(h), PickFor::Plugin) => plugins_page::plugin_files(h),
            (Some(h), PickFor::Photo) => sleep_page::picture_files(h),
            (Some(h), PickFor::Theme) => theme_page::theme_files(h),
            (Some(h), PickFor::Backup) => backup_page::backup_files(h),
            _ => Vec::new(),
        };
        let mut items: Vec<(String, PathBuf, bool)> =
            places.into_iter().map(|(n, p)| (n, p, true)).collect();
        items.extend(files.into_iter().map(|p| (file_name(&p), p, false)));
        let pages = u32::try_from(items.len().div_ceil(per).max(1)).unwrap_or(1);
        let n = n.clamp(1, pages);
        let first = usize::try_from(n - 1).unwrap_or(0) * per;
        for (name, p, folder) in items.into_iter().skip(first).take(per) {
            let b = ui.row(&name, "", folder);
            if folder {
                self.opens(
                    &b,
                    Screen::Pick {
                        dir: Some(p),
                        page: 1,
                        purpose,
                    },
                );
            } else {
                let me = Rc::clone(self);
                b.connect_clicked(move |_| {
                    if purpose == PickFor::Plugin {
                        me.plugin_chosen(p.clone());
                    } else if purpose == PickFor::Photo {
                        me.photo_chosen(&p);
                    } else if purpose == PickFor::Theme {
                        me.theme_chosen(&p);
                    } else if purpose == PickFor::Backup {
                        me.backup_file_chosen(p.clone());
                    } else {
                        me.update_chosen(p.clone());
                    }
                });
            }
            panel.append(&b);
        }
        if panel.first_child().is_none() {
            let none = if purpose == PickFor::Update {
                tr!(t, "shell-update-none-here")
            } else if purpose == PickFor::Plugin {
                tr!(t, "shell-plugins-none-here")
            } else if purpose == PickFor::Photo {
                tr!(t, "shell-sleep-photo-none-here")
            } else if purpose == PickFor::Theme {
                tr!(t, "shell-theme-none-here")
            } else if purpose == PickFor::Backup {
                tr!(t, "shell-backup-none-here")
            } else {
                tr!(t, "shell-settings-folder-none-inside")
            };
            page.append(&self.para(ui, &none));
        } else {
            panel.set_vexpand(true);
            page.append(&panel);
        }
        if pages > 1 {
            let (footer, prev, next) = ui.footer_parts(Footer { page: n, pages });
            for (button, to) in [
                (prev, n.saturating_sub(1).max(1)),
                (next, (n + 1).min(pages)),
            ] {
                let me = Rc::clone(self);
                button.connect_clicked(move |_| {
                    if let Some(Screen::Pick { page, .. }) = me.stack.borrow_mut().last_mut() {
                        *page = to;
                    }
                    me.redraw();
                });
            }
            page.append(&footer);
        }
    }

    // ----- Language -----

    fn languages(&self) -> Vec<Language> {
        if self.languages.borrow().is_none() {
            let found = offered_languages(&koreink_text::locale_dirs());
            self.languages.replace(Some(found));
        }
        self.languages.borrow().clone().unwrap_or_default()
    }

    /// The Wi-Fi device, looking for it again when there was none.
    fn wifi(&self) -> Option<crate::wifi::Wifi> {
        let mut w = self.wifi.borrow_mut();
        if w.is_none() {
            *w = crate::wifi::Wifi::find();
        }
        w.clone()
    }

    fn covers_name(&self, size: crate::fonts::CoverSize) -> String {
        use crate::fonts::CoverSize;
        let t = &self.text;
        match size {
            CoverSize::Small => tr!(t, "shell-covers-small"),
            CoverSize::Medium => tr!(t, "shell-covers-medium"),
            CoverSize::Large => tr!(t, "shell-covers-large"),
        }
    }

    /// Settings > Library Covers: how large covers are in the Library's grid.
    fn covers_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        use crate::fonts::CoverSize;
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-settings-library-covers")));
        page.append(&self.para(ui, &tr!(t, "shell-covers-words")));
        let now = CoverSize::load_saved();
        let names: Vec<String> = CoverSize::ALL
            .iter()
            .map(|s| self.covers_name(*s))
            .collect();
        let at = CoverSize::ALL.iter().position(|s| *s == now).unwrap_or(1);
        let me = Rc::clone(self);
        page.append(&self.pick_one(
            ui,
            &names,
            at,
            self.width.get(),
            Rc::new(move |i| {
                let Some(size) = CoverSize::ALL.get(i) else {
                    return;
                };
                let saved = crate::settings::path()
                    .ok_or_else(|| std::io::Error::other("HOME")) // text-check: not for people (an error kind)
                    .and_then(|p| size.save(&p));
                if let Err(e) = saved {
                    me.note.replace(Some(tr!(
                        me.text,
                        "shell-not-saved",
                        reason = e.to_string()
                    )));
                }
                me.redraw();
            }),
        ));
    }

    fn language_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-settings-language")));
        let now = self.text.language().to_string();
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        let mut first: Option<gtk4::CheckButton> = None;
        for l in self.languages() {
            let chosen = l.tag == now || l.tag == self.text.language().language.as_str();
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
                if !b.is_active() || chosen || me.busy.replace(true) {
                    return;
                }
                let Some(path) = crate::settings::path() else {
                    return;
                };
                match crate::settings::save_language(&path, Some(&l.tag)) {
                    // The shell starts again in the new language: one redraw (docs/15).
                    Ok(()) => {
                        let e = crate::shell::start_again();
                        me.busy.set(false);
                        me.note.replace(Some(tr!(
                            me.text,
                            "shell-not-saved",
                            reason = e.to_string()
                        )));
                        me.redraw();
                    }
                    Err(e) => {
                        me.busy.set(false);
                        me.note.replace(Some(tr!(
                            me.text,
                            "shell-not-saved",
                            reason = e.to_string()
                        )));
                        me.redraw();
                    }
                }
            });
            panel.append(&b);
        }
        page.append(&panel);
        page.append(&self.para(ui, &tr!(t, "shell-settings-language-note")));
    }

    // ----- Storage and time -----

    fn storage_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-settings-storage")));
        let mut space: Vec<gtk4::Widget> = Vec::new();
        if let Some((free, size)) = home_space() {
            space.push(
                ui.row(&tr!(t, "shell-settings-free"), &size_words(t, free), false)
                    .upcast(),
            );
            space.push(
                ui.row(&tr!(t, "shell-settings-size"), &size_words(t, size), false)
                    .upcast(),
            );
        }
        // Each card in, with Eject (docs/25).
        let mut cards: Vec<gtk4::Widget> = Vec::new();
        for c in crate::cards::all()
            .into_iter()
            .filter(|c| c.mount.is_some())
        {
            let name = if c.label.is_empty() {
                tr!(t, "shell-card-name")
            } else {
                c.label.clone()
            };
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
            row.add_css_class("ki-row");
            let words = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
            words.set_hexpand(true);
            words.set_valign(gtk4::Align::Center);
            words.append(&ui.text_label(&name));
            if let Some(free) = crate::cards::free(&c) {
                let line = if c.size > 0 {
                    tr!(
                        t,
                        "shell-card-space",
                        free = size_words(t, free),
                        size = size_words(t, c.size)
                    )
                } else {
                    tr!(t, "shell-card-added-free", free = size_words(t, free))
                };
                let n = ui.text_label(&line);
                n.add_css_class("ki-note");
                words.append(&n);
            }
            row.append(&words);
            if c.can_eject() {
                let eject = ui.button(&tr!(t, "shell-card-eject"), false);
                ui.named(
                    &eject,
                    &tr!(t, "shell-card-eject-named", card = name.as_str()),
                );
                eject.set_valign(gtk4::Align::Center);
                let me = Rc::clone(self);
                let object = c.object.clone();
                eject.connect_clicked(move |b| {
                    b.set_sensitive(false);
                    let me = Rc::clone(&me);
                    crate::cards::eject(&object, move |r| {
                        let said = match r {
                            Ok(()) => tr!(me.text, "shell-card-ejected"),
                            Err(crate::cards::EjectError::Busy) => tr!(me.text, "shell-card-busy"),
                            Err(crate::cards::EjectError::Other(_)) => {
                                tr!(me.text, "shell-card-eject-failed")
                            }
                        };
                        me.note.replace(Some(said));
                        me.redraw();
                    });
                });
                row.append(&eject);
            }
            cards.push(row.upcast());
        }
        let mut time: Vec<gtk4::Widget> = Vec::new();
        let mut zone_row: Option<gtk4::Widget> = None;
        if let Ok(now) = crate::timezone::now() {
            let when = now
                .format("%x %X")
                .map(|s| s.to_string())
                .unwrap_or_default();
            time.push(
                ui.row(&tr!(t, "shell-settings-time"), &when, false)
                    .upcast(),
            );
            let zone = crate::timezone::current();
            let city = zone.rsplit('/').next().unwrap_or(&zone).replace('_', " ");
            // A row that opens the list of zones (docs/25).
            let b = ui.row(&tr!(t, "shell-settings-zone"), &city, true);
            self.opens(&b, Screen::TimeZone(timezone_page::ZoneList::Top));
            zone_row = Some(b.upcast::<gtk4::Widget>());
        }
        for r in space.iter().chain(&time) {
            // Facts, not buttons.
            r.set_can_target(false);
        }
        time.extend(zone_row);
        let mut groups = Vec::new();
        if !space.is_empty() {
            groups.push(Group {
                heading: Some(tr!(t, "shell-settings-storage-heading")),
                rows: space,
            });
        }
        if !cards.is_empty() {
            groups.push(Group {
                heading: Some(tr!(t, "shell-card-heading")),
                rows: cards,
            });
        }
        groups.push(Group {
            heading: Some(tr!(t, "shell-settings-time-heading")),
            rows: time,
        });
        page.append(&ui.list(groups));
        page.append(&self.para(ui, &tr!(t, "shell-settings-time-note")));
    }

    // ----- About -----

    fn about_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-settings-about")));
        // The installed package's version, with its release, when the package manager knows it,
        // so an update shows here (D82).
        use koreink_update::System as _;
        let sys = koreink_update::Real::new();
        let build = sys
            .installed("koreink") // text-check: not for people (a package name)
            .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned());
        // Kore Ink's version as people know it, such as 1.5, and the packages' own as the build
        // (D98).
        let mut rows: Vec<gtk4::Widget> = vec![
            ui.row(
                &tr!(t, "shell-settings-about-name"),
                &tr!(t, "shell-settings-version", version = crate::RELEASE),
                false,
            )
            .upcast(),
            ui.row(
                &tr!(t, "shell-settings-about-build"),
                koreink_update::for_people(&build),
                false,
            )
            .upcast(),
        ];
        // Kore Ink Reader is a separate package with its own version and updates (D90).
        // text-check: not for people (a package name)
        if let Some(reader) = sys.installed("koreink-reader") {
            rows.push(
                ui.row(
                    &tr!(t, "shell-settings-about-reader"),
                    &tr!(
                        t,
                        "shell-settings-version",
                        version = koreink_update::for_people(&reader)
                    ),
                    false,
                )
                .upcast(),
            );
        }
        for r in &rows {
            r.set_can_target(false);
        }
        let recovery = ui.row(
            &tr!(t, "shell-recovery-title"),
            &if crate::recovery::safe().is_some() {
                tr!(t, "shell-safe-title")
            } else {
                String::new()
            },
            true,
        );
        self.opens(&recovery, Screen::Recovery);
        let credits = ui.row(&tr!(t, "shell-credits-title"), "", true);
        self.opens(&credits, Screen::Licenses { page: 1 });
        let problems = ui.row(
            &tr!(t, "shell-problems-title"),
            &self.problems_words(),
            true,
        );
        self.opens(&problems, Screen::Problems);
        rows.push(recovery.upcast());
        rows.push(problems.upcast());
        rows.push(credits.upcast());
        page.append(&ui.list(vec![Group {
            heading: None,
            rows,
        }]));
    }
}

impl SettingsTab {
    fn credits(&self) -> Rc<Vec<Component>> {
        if self.credits.borrow().is_none() {
            self.credits
                .replace(Some(Rc::new(licenses::all(&self.text))));
        }
        self.credits.borrow().clone().unwrap_or_default()
    }

    /// A footer for `pages` pages that sets the page of the screen on top.
    fn pager(self: &Rc<Self>, ui: &Ui, n: u32, pages: u32) -> gtk4::CenterBox {
        let (footer, prev, next) = ui.footer_parts(Footer { page: n, pages });
        for (button, to) in [
            (prev, n.saturating_sub(1).max(1)),
            (next, (n + 1).min(pages)),
        ] {
            let me = Rc::clone(self);
            button.connect_clicked(move |_| {
                if let Some(
                    Screen::Licenses { page }
                    | Screen::License { page, .. }
                    | Screen::Problem { page, .. }
                    | Screen::Pick { page, .. },
                ) = me.stack.borrow_mut().last_mut()
                {
                    *page = to;
                }
                me.redraw();
            });
        }
        footer
    }

    fn licenses_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, n: u32, width: i32, height: i32) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-credits-title")));
        let credits = self.credits();
        let Some(first_credit) = credits.first() else {
            return;
        };
        let save = gtk4::Button::new();
        save.add_css_class("ki-button");
        let with_icon = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
        with_icon.set_halign(gtk4::Align::Center);
        with_icon.append(&ui.icon("floppy-disk", 4.0));
        with_icon.append(&ui.text_label(&tr!(t, "shell-credits-save")));
        save.set_child(Some(&with_icon));
        ui.named(&save, &tr!(t, "shell-credits-save"));
        {
            let me = Rc::clone(self);
            let credits = Rc::clone(&credits);
            save.connect_clicked(move |_| {
                let note = match save_credits(&credits) {
                    Ok(p) => tr!(me.text, "shell-credits-saved", file = shown_path(&p)),
                    Err(e) => tr!(me.text, "shell-not-saved", reason = e.to_string()),
                };
                me.note.replace(Some(note));
                me.redraw();
            });
        }
        let intro = self.para(ui, &tr!(t, "shell-credits-intro"));
        let probe = self.credit_row(ui, first_credit, 0);
        let row_h = probe.measure(gtk4::Orientation::Vertical, width).1.max(1);
        let footer_h = ui
            .footer(Footer { page: 1, pages: 2 })
            .measure(gtk4::Orientation::Vertical, width)
            .1;
        let used = page.measure(gtk4::Orientation::Vertical, width).1
            + intro.measure(gtk4::Orientation::Vertical, width).1
            + save.measure(gtk4::Orientation::Vertical, width).1
            + footer_h;
        let room = height - used - ui.tokens.gap as i32 * 10;
        let per = usize::try_from(room / row_h).unwrap_or(1).max(1);
        // Without the intro on later pages, more rows fit.
        let intro_rows =
            usize::try_from(intro.measure(gtk4::Orientation::Vertical, width).1 / row_h)
                .unwrap_or(0);
        let later = per + intro_rows;
        let rest = credits.len().saturating_sub(per);
        let pages = u32::try_from(1 + rest.div_ceil(later.max(1))).unwrap_or(1);
        let n = n.clamp(1, pages);
        let (first, take) = if n == 1 {
            page.append(&intro);
            (0, per)
        } else {
            (per + usize::try_from(n - 2).unwrap_or(0) * later, later)
        };
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        panel.set_valign(gtk4::Align::Start);
        for (i, c) in credits.iter().enumerate().skip(first).take(take) {
            panel.append(&self.credit_row(ui, c, i));
        }
        panel.set_vexpand(true);
        page.append(&panel);
        page.append(&save);
        if pages > 1 {
            page.append(&self.pager(ui, n, pages));
        }
    }

    /// A component's row: name and what it is for, the license, and an arrow.
    fn credit_row(self: &Rc<Self>, ui: &Ui, c: &Component, index: usize) -> gtk4::Button {
        let b = gtk4::Button::new();
        b.add_css_class("ki-row");
        let inner = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
        let words = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        words.set_hexpand(true);
        words.set_valign(gtk4::Align::Center);
        let name = ui.text_label(&c.name);
        name.add_css_class("ki-heading");
        words.append(&name);
        if !c.used_for.is_empty() {
            let u = ui.text_label(&c.used_for);
            u.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            u.set_max_width_chars(40);
            words.append(&u);
        }
        inner.append(&words);
        let lic = ui.text_label(&c.license);
        lic.set_xalign(1.0);
        lic.set_max_width_chars(14);
        lic.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        lic.set_valign(gtk4::Align::Center);
        inner.append(&lic);
        inner.append(&ui.icon("caret-right", 4.0));
        b.set_child(Some(&inner));
        ui.named(&b, &c.name);
        b.update_property(&[gtk4::accessible::Property::Description(&c.license)]);
        let me = Rc::clone(self);
        b.connect_clicked(move |_| me.open(Screen::License { index, page: 1 }));
        b
    }

    fn license_page(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        index: usize,
        n: u32,
        width: i32,
        height: i32,
    ) {
        let t = &self.text;
        let credits = self.credits();
        let Some(c) = credits.get(index) else { return };
        page.append(&self.title_row(ui, &c.name));
        let mut facts: Vec<gtk4::Widget> = Vec::new();
        if !c.version.is_empty() {
            facts.push(
                ui.row(&tr!(t, "shell-credits-version"), &c.version, false)
                    .upcast(),
            );
        }
        if !c.site.is_empty() {
            let site = c
                .site
                .trim_start_matches("https://") // text-check: not for people (a web address)
                .trim_start_matches("http://") // text-check: not for people (a web address)
                .trim_end_matches('/');
            facts.push(
                ui.row(&tr!(t, "shell-credits-website"), site, false)
                    .upcast(),
            );
        }
        for f in &facts {
            f.set_can_target(false);
        }
        let facts_h: i32 = facts
            .iter()
            .map(|f| f.measure(gtk4::Orientation::Vertical, width).1)
            .sum();
        if !facts.is_empty() && n <= 1 {
            page.append(&ui.list(vec![Group {
                heading: None,
                rows: facts,
            }]));
        }
        // The text, split into pages that fit: about how many characters fit on a line, and
        // how many lines in the room left.
        let probe = ui.text_label("M");
        let line_h = probe.measure(gtk4::Orientation::Vertical, -1).1.max(1);
        let char_w = probe.measure(gtk4::Orientation::Horizontal, -1).1.max(1);
        let inner_w = width - ui.tokens.row_padding as i32 * 2 - ui.tokens.border as i32 * 2;
        // Most letters are narrower than M.
        let per_line = usize::try_from(inner_w * 3 / (char_w * 2))
            .unwrap_or(40)
            .max(10);
        let footer_h = ui
            .footer(Footer { page: 1, pages: 2 })
            .measure(gtk4::Orientation::Vertical, width)
            .1;
        let used = page.measure(gtk4::Orientation::Vertical, width).1 + footer_h;
        let room = height - used - ui.tokens.gap as i32 * 8 - ui.tokens.row_padding as i32 * 2;
        let lines_first = usize::try_from(room / line_h).unwrap_or(10).max(4);
        // Later pages have no version and website rows, so more lines fit.
        let lines_later = lines_first + usize::try_from(facts_h / line_h).unwrap_or(0);
        let parts = split_pages(&reflow(&c.text), per_line, lines_first, lines_later);
        let pages = u32::try_from(parts.len().max(1)).unwrap_or(1);
        let n = n.clamp(1, pages);
        let body = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        body.add_css_class("ki-group");
        body.set_overflow(gtk4::Overflow::Hidden);
        let words = ui.text_label(
            parts
                .get(usize::try_from(n - 1).unwrap_or(0))
                .map_or("", String::as_str),
        );
        words.set_wrap(true);
        words.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        words.set_size_request(inner_w.max(1), -1);
        words.set_ellipsize(gtk4::pango::EllipsizeMode::None);
        let pad = ui.tokens.row_padding as i32;
        words.set_margin_start(pad);
        words.set_margin_end(pad);
        words.set_margin_top(pad);
        words.set_margin_bottom(pad);
        words.set_valign(gtk4::Align::Start);
        body.append(&words);
        body.set_vexpand(true);
        body.set_valign(gtk4::Align::Start);
        page.append(&body);
        if pages > 1 {
            page.append(&self.pager(ui, n, pages));
        }
    }
}

/// Write every license to one text file in the home folder. Returns its path.
fn save_credits(all: &[Component]) -> std::io::Result<PathBuf> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))?;
    let file = home.join("kore-ink-licenses.txt"); // text-check: not for people (a file name)
    let tmp = home.join(".kore-ink-licenses.txt.new"); // text-check: not for people (a file name)
    std::fs::write(&tmp, licenses::as_file(all))?;
    std::fs::rename(&tmp, &file)?;
    Ok(file)
}

/// A part of a paged page: whole, or one row of a list that may be split between pages.
enum Unit {
    Whole(gtk4::Widget),
    Row {
        /// Which group of which list.
        group: usize,
        row: gtk4::Widget,
        /// The group's heading, on its first row.
        heading: Option<gtk4::Widget>,
    },
}

/// `parts` as units, with lists taken apart into their rows.
fn units(parts: Vec<gtk4::Widget>) -> Vec<Unit> {
    let mut out = Vec::new();
    let mut group = 0;
    for part in parts {
        let body = match part.clone().downcast::<gtk4::Box>() {
            Ok(b) if part.has_css_class("ki-list") => b,
            _ => {
                out.push(Unit::Whole(part));
                continue;
            }
        };
        let mut heading: Option<gtk4::Widget> = None;
        let mut child = body.first_child();
        while let Some(c) = child {
            child = c.next_sibling();
            body.remove(&c);
            let panel = match c.clone().downcast::<gtk4::Box>() {
                Ok(p) if c.has_css_class("ki-group") => p,
                _ => {
                    // A heading, kept with the first row of the group under it.
                    if let Some(h) = heading.replace(c) {
                        out.push(Unit::Whole(h));
                    }
                    continue;
                }
            };
            let mut r = panel.first_child();
            let mut first = true;
            while let Some(row) = r {
                r = row.next_sibling();
                panel.remove(&row);
                out.push(Unit::Row {
                    group,
                    row,
                    heading: if first { heading.take() } else { None },
                });
                first = false;
            }
            group += 1;
        }
        if let Some(h) = heading.take() {
            out.push(Unit::Whole(h));
        }
    }
    out
}

/// Append the units `shown` to `page`, putting rows of one group that are shown together back
/// into one list.
fn lay_out(units: &[Unit], shown: &[usize], page: &gtk4::Box) {
    let mut open: Option<(usize, gtk4::Box)> = None;
    for &i in shown {
        match units.get(i) {
            Some(Unit::Whole(w)) => {
                open = None;
                page.append(w);
            }
            Some(Unit::Row {
                group,
                row,
                heading,
            }) => {
                let panel = match &open {
                    Some((g, panel)) if g == group => panel.clone(),
                    _ => {
                        let body = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
                        body.add_css_class("ki-list");
                        if let Some(h) = heading {
                            body.append(h);
                        }
                        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
                        panel.add_css_class("ki-group");
                        panel.set_overflow(gtk4::Overflow::Hidden);
                        body.append(&panel);
                        page.append(&body);
                        open = Some((*group, panel.clone()));
                        panel
                    }
                };
                panel.append(row);
            }
            None => {}
        }
    }
}

/// A window that is never shown, where a page is laid out to be measured.
struct Probe {
    window: gtk4::Window,
    holder: gtk4::Box,
    gap: i32,
}

impl Probe {
    fn new(gap: i32) -> Probe {
        let window = gtk4::Window::new();
        window.add_css_class("koreink");
        let holder = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        holder.add_css_class("ki-page");
        window.set_child(Some(&holder));
        Probe {
            window,
            holder,
            gap,
        }
    }

    /// How tall the units `these` are, laid out as on the page, at `width`.
    fn height(&self, units: &[Unit], these: &[usize], width: i32) -> i32 {
        let page = gtk4::Box::new(gtk4::Orientation::Vertical, self.gap);
        self.holder.append(&page);
        lay_out(units, these, &page);
        let h = page.measure(gtk4::Orientation::Vertical, width).1;
        // Give the widgets back, so they can be laid out again.
        for &i in these {
            let (w, heading) = match units.get(i) {
                Some(Unit::Whole(w)) => (w, None),
                Some(Unit::Row { row, heading, .. }) => (row, heading.as_ref()),
                None => continue,
            };
            for w in std::iter::once(w).chain(heading) {
                if let Some(parent) = w.parent().and_downcast::<gtk4::Box>() {
                    parent.remove(w);
                }
            }
        }
        self.holder.remove(&page);
        h
    }

    fn close(self) {
        self.window.destroy();
    }
}

/// License text with its hard line breaks joined, so it wraps to the screen: lines of one
/// paragraph become one line, while indented lines, such as lists of names, stay as they are.
pub fn reflow(text: &str) -> String {
    let mut out = String::new();
    let mut open = false;
    for line in text.lines() {
        let t = line.trim_end();
        if t.trim().is_empty() {
            out.push_str("\n\n");
            open = false;
        } else if t.starts_with([' ', '\t']) || !open || is_field(t) {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(t);
            // A paragraph goes on after its first line; a list line or a field does not.
            open = !t.starts_with([' ', '\t']) && !is_field(t);
        } else {
            out.push(' ');
            out.push_str(t.trim_start());
        }
    }
    // Collapse the gaps left by runs of empty lines.
    while out.contains("\n\n\n") {
        out = out.replace("\n\n\n", "\n\n");
    }
    out.trim().to_owned()
}

/// A line such as "License: MIT" in a Debian copyright file, which starts a line of its own.
fn is_field(line: &str) -> bool {
    line.split_once(':').is_some_and(|(k, _)| {
        !k.is_empty() && k.len() < 30 && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    })
}

/// `text` in pages: the first holds `first` lines and the others `later`, of `per_line`
/// characters. Lines stay whole; a long one counts as the lines it wraps to.
pub fn split_pages(text: &str, per_line: usize, first: usize, later: usize) -> Vec<String> {
    let mut pages: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut used = 0;
    for line in text.trim().lines() {
        let line = line.trim_end();
        let need = line.chars().count().div_ceil(per_line.max(1)).max(1);
        let room = if pages.is_empty() { first } else { later };
        if used + need > room && !cur.is_empty() {
            pages.push(std::mem::take(&mut cur).trim_end().to_owned());
            used = 0;
            if line.is_empty() {
                continue;
            }
        }
        cur.push_str(line);
        cur.push('\n');
        used += need;
    }
    if !cur.trim().is_empty() {
        pages.push(cur.trim_end().to_owned());
    }
    pages
}

/// The languages to offer: those with a message file at least 90% done (docs/15), each named in
/// itself by its `shell-language-name` message. English is always offered.
pub fn offered_languages(dirs: &[PathBuf]) -> Vec<Language> {
    let ids = |text: &str| -> Vec<String> {
        text.lines()
            .filter(|l| !l.starts_with(['#', ' ', '\t']) && l.contains(" ="))
            .filter_map(|l| l.split(" =").next())
            .map(|id| id.trim().to_owned())
            .collect()
    };
    // Each language names itself, from its own message file.
    let name_of = |tag: &str| -> Option<String> {
        let lang = koreink_text::parse_posix_locale(tag)?;
        let own = Text::new(&[lang], dirs);
        Some(tr!(own, "shell-language-name").replace(['\u{2068}', '\u{2069}'], ""))
    };
    let english = dirs
        .iter()
        .find_map(|d| std::fs::read_to_string(d.join("en").join("koreink.ftl")).ok())
        .unwrap_or_default();
    let all = ids(&english);
    let mut out = vec![Language {
        tag: "en".to_owned(),
        name: tr!(Text::english(), "shell-language-name"),
    }];
    for d in dirs {
        let Ok(entries) = std::fs::read_dir(d) else {
            continue;
        };
        let mut tags: Vec<String> = entries
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| {
                n != "en"
                    && !n.is_empty()
                    && n.len() < 36
                    && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            })
            .collect();
        tags.sort();
        for tag in tags {
            if out.iter().any(|l| l.tag == tag) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(d.join(&tag).join("koreink.ftl")) else {
                continue;
            };
            let have = ids(&text);
            let done = all.iter().filter(|id| have.contains(id)).count();
            if all.is_empty()
                || done * 10 < all.len() * 9
                || !have.iter().any(|id| id == "shell-language-name")
            {
                continue;
            }
            if let Some(name) = name_of(&tag) {
                out.push(Language { tag, name });
            }
        }
    }
    out
}

/// Where to start choosing a folder: the home folder, and memory cards that are in.
fn start_places(t: &Text) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    if let Some(h) = std::env::var_os("HOME").map(PathBuf::from) {
        out.push((tr!(t, "shell-settings-folder-home"), h));
    }
    for root in ["/media", "/run/media", "/mnt"] {
        for p in subfolders(Path::new(root)) {
            // /run/media/<user>/<card>
            if root == "/run/media" {
                out.extend(subfolders(&p).into_iter().map(|c| (file_name(&c), c)));
            } else {
                out.push((file_name(&p), p));
            }
        }
    }
    out
}

/// Update files inside `dir`, sorted by name (D82).
fn update_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| koreink_update::looks_like_update(&e.file_name().to_string_lossy()))
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    out.sort_by_key(|p| gtk4::glib::CollationKey::from(file_name(p).as_str()));
    out
}

/// Folders inside `dir`, hidden ones left out, sorted by name.
fn subfolders(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    out.sort_by_key(|p| gtk4::glib::CollationKey::from(file_name(p).as_str()));
    out
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.to_string_lossy().into_owned())
}

/// A folder as people read it: `~/Books` for one in the home folder.
fn shown_path(p: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from)
        && let Ok(rest) = p.strip_prefix(&home)
    {
        if rest.as_os_str().is_empty() {
            return "~".to_owned(); // text-check: not for people (a path)
        }
        return format!("~/{}", rest.to_string_lossy()); // text-check: not for people (a path)
    }
    p.to_string_lossy().into_owned()
}

/// Free and whole space where the home folder is, in bytes.
fn home_space() -> Option<(u64, u64)> {
    let home = std::env::var_os("HOME")?;
    let info = gio::File::for_path(home)
        .query_filesystem_info("filesystem::free,filesystem::size", gio::Cancellable::NONE)
        .ok()?;
    Some((
        info.attribute_uint64("filesystem::free"),
        info.attribute_uint64("filesystem::size"),
    ))
}

/// "21 GB" or "800 MB".
pub fn size_words(t: &Text, bytes: u64) -> String {
    const GB: u64 = 1_000_000_000;
    const MB: u64 = 1_000_000;
    if bytes >= 10 * GB {
        tr!(t, "shell-settings-gb", size = bytes / GB)
    } else if bytes >= GB {
        // One decimal for small sizes: "2.5 GB".
        tr!(
            t,
            "shell-settings-gb-tenths",
            whole = bytes / GB,
            tenths = (bytes % GB) / (GB / 10)
        )
    } else {
        tr!(t, "shell-settings-mb", size = bytes / MB)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn languages_at_least_90_percent_done_named_in_themselves() {
        let d = std::env::temp_dir().join(format!("koreink-langs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for (tag, text) in [
            (
                "en",
                "shell-language-name = English\na = A\nb = B\nc = C\nd = D\ne = E\nf = F\ng = G\nh = H\ni = I\n",
            ),
            (
                "ja",
                "shell-language-name = 日本語\na = A\nb = B\nc = C\nd = D\ne = E\nf = F\ng = G\nh = H\ni = I\n",
            ),
            ("he", "shell-language-name = עברית\na = A\n"),
            ("bad tag", "shell-language-name = X\n"),
        ] {
            std::fs::create_dir_all(d.join(tag)).unwrap();
            std::fs::write(d.join(tag).join("koreink.ftl"), text).unwrap();
        }
        let got = offered_languages(std::slice::from_ref(&d));
        assert_eq!(
            got,
            vec![
                Language {
                    tag: "en".into(),
                    name: "English".into()
                },
                Language {
                    tag: "ja".into(),
                    name: "日本語".into()
                },
            ]
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn license_text_is_reflowed_but_lists_stay() {
        assert_eq!(
            reflow("Format: x\nSource: y\nPermission is\ngiven"),
            "Format: x\nSource: y\nPermission is given"
        );
        let text = "MIT License\n\nPermission is hereby granted,\nfree of charge.\n\n\n\nCopyright:\n 2009 A\n 2010 B\n";
        assert_eq!(
            reflow(text),
            "MIT License\n\nPermission is hereby granted, free of charge.\n\nCopyright:\n 2009 A\n 2010 B"
        );
    }

    #[test]
    fn license_text_in_pages() {
        let text = (1..=30)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let pages = split_pages(&text, 40, 10, 12);
        assert_eq!(pages.len(), 3);
        assert!(pages[0].starts_with("line 1\n") && pages[0].ends_with("line 10"));
        assert!(pages[1].starts_with("line 11") && pages[1].ends_with("line 22"));
        assert_eq!(pages.concat().matches("line").count(), 30);
        // A long line counts as the lines it wraps to.
        let long = "x".repeat(100);
        assert_eq!(split_pages(&format!("{long}\n{long}"), 40, 3, 3).len(), 2);
    }

    #[test]
    fn paths_and_sizes_as_people_read_them() {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        assert_eq!(shown_path(&home.join("Books")), "~/Books");
        assert_eq!(shown_path(Path::new("/media/card")), "/media/card");
        let t = Text::english();
        let plain = |s: String| s.replace(['\u{2068}', '\u{2069}'], "");
        assert_eq!(plain(size_words(&t, 21_400_000_000)), "21 GB");
        assert_eq!(plain(size_words(&t, 2_500_000_000)), "2.5 GB");
        assert_eq!(plain(size_words(&t, 800_000_000)), "800 MB");
    }
}
