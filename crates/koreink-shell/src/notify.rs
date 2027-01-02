// SPDX-License-Identifier: MIT OR Apache-2.0
//! Notifications (docs/25, D136). The shell is the session's notification server
//! (`org.freedesktop.Notifications`), so nothing else draws over the e-ink screen. A notification
//! shows as a banner at the top, in one fast refresh of that strip, and waits in the list in
//! quick settings. While the person reads, nothing is shown but battery warnings (the owner):
//! Kore Ink's own low battery notice is its own window and is never held. The rest wait, and one
//! banner says how many came once the book is left.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use gtk4::gio;
use gtk4::glib::{self, Variant};
use gtk4::prelude::*;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use koreink_text::{Text, tr};
use serde_json::{Value, json};

use crate::ui::Ui;

const NAME: &str = "org.freedesktop.Notifications"; // text-check: not for people (a D-Bus name)
const PATH: &str = "/org/freedesktop/Notifications"; // text-check: not for people (a D-Bus path)
const XML: &str = r#"<node>
  <interface name="org.freedesktop.Notifications">
    <method name="GetCapabilities"><arg type="as" direction="out"/></method>
    <method name="Notify">
      <arg type="s" direction="in"/><arg type="u" direction="in"/><arg type="s" direction="in"/>
      <arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="as" direction="in"/>
      <arg type="a{sv}" direction="in"/><arg type="i" direction="in"/>
      <arg type="u" direction="out"/>
    </method>
    <method name="CloseNotification"><arg type="u" direction="in"/></method>
    <method name="GetServerInformation">
      <arg type="s" direction="out"/><arg type="s" direction="out"/>
      <arg type="s" direction="out"/><arg type="s" direction="out"/>
    </method>
    <signal name="NotificationClosed"><arg type="u"/><arg type="u"/></signal>
    <signal name="ActionInvoked"><arg type="u"/><arg type="s"/></signal>
  </interface>
</node>"#; // text-check: not for people (D-Bus introspection)

/// How many are kept, newest first.
pub const KEPT: usize = 50;
/// How many action buttons a banner shows.
const BUTTONS: usize = 2;
/// How long a banner stays when its app leaves that to the server, as Android's do.
const BANNER_TIME: std::time::Duration = std::time::Duration::from_secs(6);

/// How long a banner stays before it goes by itself, back into the list: `None` stays until it
/// is tapped or swiped. `expire` is the app's own `expire_timeout` in milliseconds: -1 leaves it
/// to the server, 0 asks that it stay. Critical ones and calls stay, as they are what the person
/// has to act on (the owner: "Notifications dont disappear by themselves").
fn banner_time(urgency: Urgency, expire: i32) -> Option<std::time::Duration> {
    match (urgency, expire) {
        (Urgency::Critical | Urgency::Call, _) | (_, 0) => None,
        (_, ms) if ms > 0 => Some(std::time::Duration::from_millis(u64::from(
            ms.unsigned_abs(),
        ))),
        _ => Some(BANNER_TIME),
    }
}

/// The id of Kore Ink's own notifications.
pub const OWN_APP: &str = "Kore Ink"; // text-check: not for people (an app name for D-Bus)

/// How much a notification asks for attention (the spec's `urgency` hint).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Urgency {
    /// Only in the list.
    Low,
    /// A banner, unless the person is reading.
    Normal,
    /// The same, since only battery warnings show while reading (the owner).
    Critical,
    /// A phone ringing: shown even while reading (docs/22, "Calls"). Only Kore Ink's own.
    Call,
}

impl Urgency {
    fn from_byte(b: u8) -> Urgency {
        match b {
            0 => Urgency::Low,
            2 => Urgency::Critical,
            _ => Urgency::Normal,
        }
    }
}

/// One notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// Its number, kept when an app replaces it.
    pub id: u32,
    /// The app's name, as it says it.
    pub app: String,
    /// The app's icon name, if any.
    pub icon: String,
    /// The title.
    pub title: String,
    /// The text, without markup.
    pub body: String,
    /// Action keys and names; `default` is a tap on the notification itself.
    pub actions: Vec<(String, String)>,
    /// How much it asks for attention.
    pub urgency: Urgency,
    /// When it came, in seconds since 1970.
    pub at: i64,
}

/// What to do with a new notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    /// Show the banner.
    Banner,
    /// Only the list.
    List,
}

/// Every notification kept, newest first, and those held while reading.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Store {
    notes: Vec<Note>,
    last: u32,
    /// Came while reading, not shown yet.
    held: u32,
}

impl Store {
    /// Add `note`, replacing the one with id `replaces` if it is still there. Returns its id
    /// and what to show. While `reading`, nothing shows.
    pub fn add(&mut self, mut note: Note, replaces: u32, reading: bool) -> (u32, Show) {
        let id = if replaces != 0 && self.notes.iter().any(|n| n.id == replaces) {
            self.notes.retain(|n| n.id != replaces);
            replaces
        } else {
            self.last = self.last.wrapping_add(1).max(1);
            self.last
        };
        note.id = id;
        let show = match note.urgency {
            Urgency::Low => Show::List,
            Urgency::Call => Show::Banner,
            _ if reading => {
                self.held += 1;
                Show::List
            }
            _ => Show::Banner,
        };
        self.notes.insert(0, note);
        self.notes.truncate(KEPT);
        (id, show)
    }

    /// Take the notification with `id` away. True when it was there.
    pub fn close(&mut self, id: u32) -> bool {
        let before = self.notes.len();
        self.notes.retain(|n| n.id != id);
        self.notes.len() != before
    }

    /// Take every one away; their ids.
    pub fn clear(&mut self) -> Vec<u32> {
        self.held = 0;
        self.notes.drain(..).map(|n| n.id).collect()
    }

    /// The person stopped reading: how many came meanwhile, counted once.
    pub fn take_held(&mut self) -> u32 {
        std::mem::take(&mut self.held)
    }

    /// Newest first.
    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    /// The one with `id`.
    pub fn get(&self, id: u32) -> Option<&Note> {
        self.notes.iter().find(|n| n.id == id)
    }

    /// As kept on disk: no actions, since their apps may be gone by then.
    pub fn to_json(&self) -> Value {
        Value::Array(
            self.notes
                .iter()
                .map(|n| {
                    json!({
                        "id": n.id, "app": n.app, "icon": n.icon, "title": n.title,
                        "body": n.body, "low": n.urgency == Urgency::Low, "at": n.at,
                    })
                })
                .collect(),
        )
    }

    /// From disk; anything unreadable is left out.
    pub fn from_json(v: &Value) -> Store {
        let s = |n: &Value, k: &str| n.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
        let notes: Vec<Note> = v
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|n| {
                        let id = u32::try_from(n.get("id")?.as_u64()?).ok()?;
                        Some(Note {
                            id,
                            app: s(n, "app"),
                            icon: s(n, "icon"),
                            title: s(n, "title"),
                            body: s(n, "body"),
                            actions: Vec::new(),
                            urgency: if n.get("low").and_then(Value::as_bool) == Some(true) {
                                Urgency::Low
                            } else {
                                Urgency::Normal
                            },
                            at: n.get("at").and_then(Value::as_i64).unwrap_or(0),
                        })
                    })
                    .take(KEPT)
                    .collect()
            })
            .unwrap_or_default();
        let last = notes.iter().map(|n| n.id).max().unwrap_or(0);
        Store {
            notes,
            last,
            held: 0,
        }
    }
}

/// The body without markup: tags taken out and the five entities put back, on one line.
pub fn plain(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut in_tag = false;
    for c in body.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if in_tag => {}
            _ => out.push(c),
        }
    }
    let out = out
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Pairs of key and name from the spec's flat list.
pub fn actions(list: &[String]) -> Vec<(String, String)> {
    list.as_chunks::<2>()
        .0
        .iter()
        .map(|[key, name]| (key.clone(), name.clone()))
        .collect()
}

/// Where the list is kept between starts.
fn kept_path() -> Option<PathBuf> {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .map(|d| d.join("koreink/notifications.json"))
}

/// The server, the banner and the list.
pub struct Notifications {
    text: Rc<Text>,
    window: gtk4::ApplicationWindow,
    ui: RefCell<Ui>,
    store: RefCell<Store>,
    conn: RefCell<Option<gio::DBusConnection>>,
    reading: Cell<bool>,
    /// Quick settings is open, so the list shows new ones itself.
    list_open: Cell<bool>,
    /// The notification on the banner, if any.
    shown: Cell<Option<u32>>,
    /// Counts banners shown, so a timer only takes away the banner it was set for.
    banner_round: Cell<u64>,
    /// The apps' own `expire_timeout`, by id, for how long their banner stays.
    expire: RefCell<std::collections::HashMap<u32, i32>>,
    /// The list changed: redraw the bar and quick settings.
    changed: RefCell<Option<Rc<dyn Fn()>>>,
    /// Opens Home's Unlock page, then does what it is given.
    unlock: RefCell<Option<crate::portal::Unlock>>,
    /// Opens quick settings, where the list is.
    open_list: RefCell<Option<Rc<dyn Fn()>>>,
    /// Kore Ink's own notifications with buttons: what each does, by id.
    own_actions: RefCell<std::collections::HashMap<u32, OwnAction>>,
    /// A phone's notifications: what to do when the person dismisses one here, by id.
    on_dismiss: RefCell<std::collections::HashMap<u32, Rc<dyn Fn()>>>,
    /// Told of every notification that is not a phone's, to pass on to phones (docs/22).
    on_added: RefCell<Option<Added>>,
    /// A phone's notification is being added, so it is not passed back.
    adding_device: Cell<bool>,
}

/// Told of a new notification that is not a phone's.
pub type Added = Rc<dyn Fn(&Note)>;

/// What one of Kore Ink's own notification buttons does, given the button's key.
pub type OwnAction = Rc<dyn Fn(&str)>;

impl std::fmt::Debug for Notifications {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Notifications")
            .field("store", &self.store.borrow())
            .finish_non_exhaustive()
    }
}

thread_local! {
    static SERVER: RefCell<std::rc::Weak<Notifications>> = const { RefCell::new(std::rc::Weak::new()) };
}

/// Kore Ink's own notification, such as "Screenshot saved".
pub fn own(title: &str, body: &str) {
    if let Some(n) = SERVER.with(|s| s.borrow().upgrade()) {
        n.add(
            Note {
                id: 0,
                app: OWN_APP.to_owned(),
                icon: String::new(),
                title: title.to_owned(),
                body: body.to_owned(),
                actions: Vec::new(),
                urgency: Urgency::Normal,
                at: glib::real_time() / 1_000_000,
            },
            0,
        );
    }
}

/// A notification from a paired phone or computer (docs/22). `then` gets the button pressed;
/// `dismissed` runs when the person takes it away here. Returns its id.
pub fn device(
    note: (&str, &str, &str),
    buttons: Vec<(String, String)>,
    urgency: Urgency,
    replaces: u32,
    then: OwnAction,
    dismissed: Rc<dyn Fn()>,
) -> Option<u32> {
    let n = SERVER.with(|s| s.borrow().upgrade())?;
    let (app, title, body) = note;
    n.adding_device.set(true);
    let id = n.add(
        Note {
            id: 0,
            app: app.to_owned(),
            icon: String::new(),
            title: title.to_owned(),
            body: body.to_owned(),
            actions: buttons,
            urgency,
            at: glib::real_time() / 1_000_000,
        },
        replaces,
    );
    n.adding_device.set(false);
    n.own_actions.borrow_mut().insert(id, then);
    n.on_dismiss.borrow_mut().insert(id, dismissed);
    Some(id)
}

/// Take away a notification that its phone took away.
pub fn remove(id: u32) {
    if let Some(n) = SERVER.with(|s| s.borrow().upgrade()) {
        n.on_dismiss.borrow_mut().remove(&id);
        n.close(id, 3);
    }
}

/// Be told of every notification but a phone's, to pass on to phones.
pub fn on_added(f: Added) {
    if let Some(n) = SERVER.with(|s| s.borrow().upgrade()) {
        n.on_added.replace(Some(f));
    }
}

/// Kore Ink's own notification with buttons, `(key, name)`; `then` gets the key pressed.
pub fn own_ask(title: &str, body: &str, buttons: Vec<(String, String)>, then: OwnAction) {
    if let Some(n) = SERVER.with(|s| s.borrow().upgrade()) {
        let id = n.add(
            Note {
                id: 0,
                app: OWN_APP.to_owned(),
                icon: String::new(),
                title: title.to_owned(),
                body: body.to_owned(),
                actions: buttons,
                urgency: Urgency::Normal,
                at: glib::real_time() / 1_000_000,
            },
            0,
        );
        n.own_actions.borrow_mut().insert(id, then);
    }
}

impl Notifications {
    /// The banner window, not shown yet, the list as kept, and the server on the session bus.
    pub fn new(app: &gtk4::Application, text: Rc<Text>, ui: Ui) -> Rc<Notifications> {
        let window = gtk4::ApplicationWindow::builder()
            .application(app)
            .title(tr!(text, "shell-notify-window"))
            .decorated(false)
            .build();
        window.add_css_class("koreink");
        window.add_css_class("ki-see-through");
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace(Some("koreink-notification"));
        for edge in [Edge::Top, Edge::Left, Edge::Right] {
            window.set_anchor(edge, true);
        }
        window.set_keyboard_mode(KeyboardMode::None);
        let store = kept_path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .map(|v| Store::from_json(&v))
            .unwrap_or_default();
        let n = Rc::new(Notifications {
            text,
            window,
            ui: RefCell::new(ui),
            store: RefCell::new(store),
            conn: RefCell::new(None),
            reading: Cell::new(false),
            list_open: Cell::new(false),
            shown: Cell::new(None),
            banner_round: Cell::new(0),
            expire: RefCell::new(std::collections::HashMap::new()),
            changed: RefCell::new(None),
            unlock: RefCell::new(None),
            open_list: RefCell::new(None),
            own_actions: RefCell::new(std::collections::HashMap::new()),
            on_dismiss: RefCell::new(std::collections::HashMap::new()),
            on_added: RefCell::new(None),
            adding_device: Cell::new(false),
        });
        SERVER.with(|s| *s.borrow_mut() = Rc::downgrade(&n));
        n.serve();
        n
    }

    /// Use these components from now on.
    pub fn set_ui(&self, ui: Ui) {
        *self.ui.borrow_mut() = ui;
    }

    /// What to call when the list changes.
    pub fn on_changed(&self, f: Rc<dyn Fn()>) {
        self.changed.replace(Some(f));
    }

    /// How to unlock first in Reading mode.
    pub fn on_unlock(&self, f: crate::portal::Unlock) {
        self.unlock.replace(Some(f));
    }

    /// How to open the list.
    pub fn on_open_list(&self, f: Rc<dyn Fn()>) {
        self.open_list.replace(Some(f));
    }

    /// How many are in the list.
    pub fn waiting(&self) -> usize {
        self.store.borrow().notes().len()
    }

    fn serve(self: &Rc<Self>) {
        let me = Rc::clone(self);
        gio::bus_get(gio::BusType::Session, gio::Cancellable::NONE, move |bus| {
            let Ok(bus) = bus else { return };
            let Ok(node) = gio::DBusNodeInfo::for_xml(XML) else {
                return;
            };
            let Some(iface) = node.lookup_interface(NAME) else {
                return;
            };
            let me2 = Rc::clone(&me);
            if bus
                .register_object(PATH, &iface)
                .method_call(move |_, _, _, _, method, params, inv| {
                    me2.call(method, &params, inv);
                })
                .build()
                .is_err()
            {
                return;
            }
            // Owned until the shell stops, taking it from a server that was there first.
            let _owned = gio::bus_own_name_on_connection(
                &bus,
                NAME,
                gio::BusNameOwnerFlags::REPLACE,
                |_, _| {},
                |_, _| {},
            );
            me.conn.replace(Some(bus));
        });
    }

    fn call(self: &Rc<Self>, method: &str, params: &Variant, inv: gio::DBusMethodInvocation) {
        match method {
            "GetCapabilities" => {
                let caps = vec!["body".to_owned(), "actions".to_owned()]; // text-check: not for people (spec words)
                inv.return_value(Some(&(caps,).to_variant()));
            }
            "GetServerInformation" => {
                let info = (
                    OWN_APP,
                    OWN_APP,
                    env!("CARGO_PKG_VERSION"),
                    "1.2", // text-check: not for people (the spec's version)
                );
                inv.return_value(Some(&info.to_variant()));
            }
            "CloseNotification" => {
                if let Some((id,)) = params.get::<(u32,)>() {
                    self.close(id, 3);
                }
                inv.return_value(None);
            }
            "Notify" => {
                let Some((app, replaces, icon, title, body, list, hints, timeout)) = params.get::<(
                    String,
                    u32,
                    String,
                    String,
                    String,
                    Vec<String>,
                    glib::VariantDict,
                    i32,
                )>(
                ) else {
                    inv.return_dbus_error(
                        "org.freedesktop.DBus.Error.InvalidArgs",
                        "bad arguments", // text-check: not for people (a D-Bus error)
                    );
                    return;
                };
                let urgency = hints
                    .lookup::<u8>("urgency")
                    .ok()
                    .flatten()
                    .map_or(Urgency::Normal, Urgency::from_byte);
                let note = Note {
                    id: 0,
                    app,
                    icon,
                    title: plain(&title),
                    body: plain(&body),
                    actions: actions(&list),
                    urgency,
                    at: glib::real_time() / 1_000_000,
                };
                let id = self.add_timed(note, replaces, timeout);
                inv.return_value(Some(&(id,).to_variant()));
            }
            _ => inv.return_dbus_error("org.freedesktop.DBus.Error.UnknownMethod", method),
        }
    }

    fn add(self: &Rc<Self>, note: Note, replaces: u32) -> u32 {
        self.add_timed(note, replaces, -1)
    }

    /// Add `note`; its banner goes by itself after `expire` milliseconds, or the usual time
    /// with -1 (the spec's `expire_timeout`).
    fn add_timed(self: &Rc<Self>, note: Note, replaces: u32, expire: i32) -> u32 {
        if !self.adding_device.get() {
            let f = self.on_added.borrow().clone();
            if let Some(f) = f {
                f(&note);
            }
        }
        let (id, show) = self
            .store
            .borrow_mut()
            .add(note, replaces, self.reading.get());
        self.expire.borrow_mut().insert(id, expire);
        if !self.list_open.get() && (show == Show::Banner || self.shown.get() == Some(id)) {
            self.banner(id);
        }
        self.changed();
        id
    }

    /// Take a notification away; `reason` as the spec counts: 2 by the person, 3 by the app.
    pub fn close(self: &Rc<Self>, id: u32, reason: u32) {
        self.own_actions.borrow_mut().remove(&id);
        self.expire.borrow_mut().remove(&id);
        // A phone's notification dismissed here is dismissed on the phone too (docs/22).
        let dismissed = self.on_dismiss.borrow_mut().remove(&id);
        if let (Some(f), 2) = (dismissed, reason) {
            f();
        }
        if self.store.borrow_mut().close(id) {
            self.signal("NotificationClosed", &(id, reason).to_variant());
        }
        if self.shown.get() == Some(id) {
            self.hide();
        }
        self.changed();
    }

    /// Clear All in the list.
    pub fn clear(self: &Rc<Self>) {
        let ids = self.store.borrow_mut().clear();
        for id in ids {
            self.signal("NotificationClosed", &(id, 2_u32).to_variant());
        }
        self.hide();
        self.changed();
    }

    /// Whether a book is being read now. Leaving it shows one banner for what came meanwhile.
    pub fn set_reading(self: &Rc<Self>, reading: bool) {
        if self.reading.replace(reading) == reading {
            return;
        }
        if reading {
            self.hide();
            return;
        }
        let held = self.store.borrow_mut().take_held();
        if held > 0 {
            self.summary(held);
        }
    }

    /// Quick settings opened or closed: while open, the list shows new ones and no banner does.
    pub fn set_list_open(&self, open: bool) {
        self.list_open.set(open);
        if open {
            self.hide();
        }
    }

    /// Another app came to the front: the banner goes with what it was about.
    pub fn front_changed(&self) {
        self.hide();
    }

    fn hide(&self) {
        self.shown.set(None);
        self.window.set_visible(false);
    }

    fn changed(&self) {
        if let Some(p) = kept_path() {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&p, self.store.borrow().to_json().to_string());
        }
        let f = self.changed.borrow().clone();
        if let Some(f) = f {
            f();
        }
    }

    fn signal(&self, name: &str, args: &Variant) {
        if let Some(c) = self.conn.borrow().as_ref() {
            let _ = c.emit_signal(None, PATH, NAME, name, Some(args));
        }
    }

    /// The person tapped the notification or one of its buttons.
    fn act(self: &Rc<Self>, id: u32, key: Option<String>) {
        let locked = crate::people::locked();
        let me = Rc::clone(self);
        let go = move || {
            let own = me.own_actions.borrow_mut().remove(&id);
            match (own, key) {
                (Some(f), Some(k)) => f(&k),
                (None, Some(k)) => me.signal("ActionInvoked", &(id, k).to_variant()),
                _ => {}
            }
            me.close(id, 2);
        };
        let unlock = self.unlock.borrow().clone();
        match unlock {
            // Actions need the PIN in Reading mode (docs/25).
            Some(f) if locked => {
                self.hide();
                f(Box::new(go));
            }
            _ => go(),
        }
    }

    fn banner(self: &Rc<Self>, id: u32) {
        let Some(note) = self.store.borrow().get(id).cloned() else {
            return;
        };
        self.shown.set(Some(id));
        let locked = crate::people::locked();
        let ui = self.ui.borrow().clone();
        let t = &self.text;
        let body = if locked {
            tr!(t, "shell-notify-locked")
        } else {
            note.body.clone()
        };
        let buttons: Vec<(String, String)> = if locked {
            Vec::new()
        } else {
            note.actions
                .iter()
                .filter(|(k, _)| k != "default")
                .take(BUTTONS)
                .cloned()
                .collect()
        };
        let card = self.card(&ui, &note, &body, &buttons, id);
        let me = Rc::clone(self);
        let has_default = note.actions.iter().any(|(k, _)| k == "default");
        let g = gtk4::GestureClick::new();
        g.connect_released(move |_, _, _, _| {
            if has_default {
                me.act(id, Some("default".to_owned())); // text-check: not for people (the spec's key)
            } else {
                me.hide();
                let f = me.open_list.borrow().clone();
                if let Some(f) = f {
                    f();
                }
            }
        });
        card.add_controller(g);
        // A swipe up puts it away without opening anything.
        let drag = gtk4::GestureDrag::new();
        let me = Rc::clone(self);
        let up = f64::from(ui.px(6.0));
        drag.connect_drag_end(move |_, _, dy| {
            if dy < -up {
                me.close(id, 2);
            }
        });
        card.add_controller(drag);
        self.present(&card);
        let expire = self.expire.borrow().get(&id).copied().unwrap_or(-1);
        self.hide_later(id, banner_time(note.urgency, expire));
    }

    /// Take the banner for `id` away after `after`, leaving it in the list. A newer banner, or
    /// this one shown again, keeps it.
    fn hide_later(self: &Rc<Self>, id: u32, after: Option<std::time::Duration>) {
        let round = self.banner_round.get() + 1;
        self.banner_round.set(round);
        let Some(after) = after else {
            return;
        };
        let me = Rc::downgrade(self);
        glib::timeout_add_local_once(after, move || {
            if let Some(me) = me.upgrade()
                && me.banner_round.get() == round
                && me.shown.get() == Some(id)
            {
                me.hide();
            }
        });
    }

    fn summary(self: &Rc<Self>, held: u32) {
        let ui = self.ui.borrow().clone();
        let t = &self.text;
        let note = Note {
            id: 0,
            app: OWN_APP.to_owned(),
            icon: String::new(),
            title: tr!(t, "shell-notify-held", count = i64::from(held)),
            body: tr!(t, "shell-notify-held-open"),
            actions: Vec::new(),
            urgency: Urgency::Normal,
            at: 0,
        };
        let card = self.card(&ui, &note, &note.body, &[], 0);
        let me = Rc::clone(self);
        let g = gtk4::GestureClick::new();
        g.connect_released(move |_, _, _, _| {
            me.hide();
            let f = me.open_list.borrow().clone();
            if let Some(f) = f {
                f();
            }
        });
        card.add_controller(g);
        self.shown.set(Some(0));
        self.present(&card);
        self.hide_later(0, Some(BANNER_TIME));
    }

    fn present(&self, card: &gtk4::Box) {
        let outer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        outer.add_css_class("ki-page");
        outer.append(card);
        self.window.set_child(Some(&outer));
        self.window.present();
    }

    /// The banner's card: icon, title, one line, and buttons. Also used for the list's rows.
    fn card(
        self: &Rc<Self>,
        ui: &Ui,
        note: &Note,
        body: &str,
        buttons: &[(String, String)],
        id: u32,
    ) -> gtk4::Box {
        let gap = ui.tokens.gap as i32;
        let card = gtk4::Box::new(gtk4::Orientation::Vertical, gap);
        card.add_css_class("ki-message");
        card.set_accessible_role(gtk4::AccessibleRole::Alert);
        let top = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 2);
        top.append(&self.icon(ui, note));
        let words = gtk4::Box::new(gtk4::Orientation::Vertical, gap / 2);
        words.set_hexpand(true);
        let title = ui.heading(&note.title);
        title.set_css_classes(&["ki-message-title"]);
        title.set_xalign(0.0);
        title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        words.append(&title);
        if !body.is_empty() {
            let l = ui.paragraph(body);
            l.set_xalign(0.0);
            l.set_wrap(false);
            l.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            words.append(&l);
        }
        top.append(&words);
        card.append(&top);
        if !buttons.is_empty() {
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 2);
            row.set_homogeneous(true);
            for (key, name) in buttons {
                let b = ui.button(name, false);
                let me = Rc::clone(self);
                let key = key.clone();
                b.connect_clicked(move |_| me.act(id, Some(key.clone())));
                row.append(&b);
            }
            card.append(&row);
        }
        ui.named(
            &card,
            &tr!(self.text, "shell-notify-named", title = note.title.as_str()),
        );
        card
    }

    fn icon(&self, ui: &Ui, note: &Note) -> gtk4::Image {
        let themed = !note.icon.is_empty()
            && gtk4::gdk::Display::default()
                .is_some_and(|d| gtk4::IconTheme::for_display(&d).has_icon(&note.icon));
        let image = if themed {
            let i = gtk4::Image::from_icon_name(&note.icon);
            i.set_pixel_size(ui.px(8.0));
            i
        } else {
            ui.icon("bell", 8.0)
        };
        image.set_valign(gtk4::Align::Start);
        ui.decorative(&image);
        image
    }

    /// The list for quick settings: newest first, at most `rows`, then Clear All.
    pub fn list(self: &Rc<Self>, ui: &Ui, rows: usize) -> Option<gtk4::Box> {
        let notes: Vec<Note> = self.store.borrow().notes().to_vec();
        if notes.is_empty() {
            return None;
        }
        let t = &self.text;
        let gap = ui.tokens.gap as i32;
        let col = gtk4::Box::new(gtk4::Orientation::Vertical, gap);
        let head = gtk4::Box::new(gtk4::Orientation::Horizontal, gap);
        let h = ui.heading(&tr!(
            t,
            "shell-notify-heading",
            count = i64::try_from(notes.len()).unwrap_or(i64::MAX)
        ));
        h.set_xalign(0.0);
        h.set_hexpand(true);
        head.append(&h);
        let clear = ui.button(&tr!(t, "shell-notify-clear"), false);
        let me = Rc::clone(self);
        clear.connect_clicked(move |_| me.clear());
        head.append(&clear);
        col.append(&head);
        let locked = crate::people::locked();
        for note in notes.iter().take(rows) {
            let body = if locked {
                tr!(t, "shell-notify-locked")
            } else {
                note.body.clone()
            };
            let card = self.card(ui, note, &body, &[], note.id);
            let me = Rc::clone(self);
            let id = note.id;
            let default = note.actions.iter().any(|(k, _)| k == "default");
            let g = gtk4::GestureClick::new();
            g.connect_released(move |_, _, _, _| {
                me.act(id, default.then(|| "default".to_owned())); // text-check: not for people (the spec's key)
            });
            card.add_controller(g);
            col.append(&card);
        }
        if notes.len() > rows {
            col.append(&ui.paragraph(&tr!(
                t,
                "shell-notify-more",
                count = i64::try_from(notes.len() - rows).unwrap_or(i64::MAX)
            )));
        }
        Some(col)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banners_go_by_themselves_unless_they_need_the_person() {
        let six = Some(BANNER_TIME);
        assert_eq!(banner_time(Urgency::Normal, -1), six);
        assert_eq!(banner_time(Urgency::Low, -1), six);
        assert_eq!(
            banner_time(Urgency::Normal, 2500),
            Some(std::time::Duration::from_millis(2500))
        );
        assert_eq!(
            banner_time(Urgency::Normal, 0),
            None,
            "the app asked it to stay"
        );
        assert_eq!(banner_time(Urgency::Critical, -1), None);
        assert_eq!(banner_time(Urgency::Call, 3000), None);
    }

    fn note(title: &str, urgency: Urgency) -> Note {
        Note {
            id: 0,
            app: "Mail".into(),
            icon: String::new(),
            title: title.into(),
            body: String::new(),
            actions: Vec::new(),
            urgency,
            at: 0,
        }
    }

    #[test]
    fn nothing_shows_while_reading_and_the_count_is_told_once() {
        let mut s = Store::default();
        assert_eq!(
            s.add(note("a", Urgency::Normal), 0, false),
            (1, Show::Banner)
        );
        assert_eq!(
            s.add(note("b", Urgency::Critical), 0, true),
            (2, Show::List)
        );
        assert_eq!(s.add(note("c", Urgency::Normal), 0, true), (3, Show::List));
        assert_eq!(s.add(note("d", Urgency::Low), 0, false), (4, Show::List));
        assert_eq!(s.take_held(), 2);
        assert_eq!(s.take_held(), 0);
        assert_eq!(s.notes()[0].title, "d", "newest first");
    }

    #[test]
    fn replacing_keeps_the_id_and_the_list_stays_short() {
        let mut s = Store::default();
        let (id, _) = s.add(note("1 of 3", Urgency::Normal), 0, false);
        let (again, _) = s.add(note("2 of 3", Urgency::Normal), id, false);
        assert_eq!(again, id);
        assert_eq!(s.notes().len(), 1);
        let (other, _) = s.add(note("gone", Urgency::Normal), 99, false);
        assert_ne!(other, 99, "an id that is not there gets a new one");
        for i in 0..60 {
            s.add(note(&i.to_string(), Urgency::Normal), 0, false);
        }
        assert_eq!(s.notes().len(), KEPT);
        assert!(s.close(s.notes()[0].id));
        assert_eq!(s.clear().len(), KEPT - 1);
    }

    #[test]
    fn kept_on_disk_without_actions() {
        let mut s = Store::default();
        let mut n = note("Hi", Urgency::Low);
        n.actions = vec![("default".into(), "Open".into())];
        s.add(n, 0, false);
        let back = Store::from_json(&s.to_json());
        assert_eq!(back.notes()[0].title, "Hi");
        assert_eq!(back.notes()[0].urgency, Urgency::Low);
        assert!(back.notes()[0].actions.is_empty());
        let mut back = back;
        assert_eq!(back.add(note("next", Urgency::Normal), 0, false).0, 2);
        assert_eq!(Store::from_json(&json!("nonsense")), Store::default());
    }

    #[test]
    fn markup_is_taken_out() {
        assert_eq!(
            plain("<b>Dana</b>: see you &amp; Tom\n at <i>5</i> &lt;3"),
            "Dana: see you & Tom at 5 <3"
        );
        assert_eq!(
            actions(&["default".into(), "Open".into(), "odd".into()]),
            vec![("default".to_owned(), "Open".to_owned())]
        );
    }
}
