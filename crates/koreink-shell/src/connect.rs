// SPDX-License-Identifier: MIT OR Apache-2.0
//! Phones and computers (docs/22, first part): starts `koreink-connect` while Settings >
//! Phones and Computers is on, talks to it over its socket, and shows the pairing dialog.
//! Everything the person sees is drawn here; the program has no window.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use koreink_text::{Text, tr};
use serde_json::{Value, json};

use crate::ui::Ui;

/// `shell.toml`: Phones and Computers is on.
pub const KEY: &str = "connect"; // text-check: not for people (a settings key)

/// A file coming from or going to a device, while it moves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moving {
    pub n: u64,
    pub id: String,
    pub file: String,
    pub incoming: bool,
    pub done: u64,
    pub total: u64,
}

impl Moving {
    /// Percent moved, 0 to 100.
    pub fn percent(&self) -> u32 {
        if self.total == 0 {
            return 100;
        }
        u32::try_from(self.done.saturating_mul(100) / self.total)
            .unwrap_or(100)
            .min(100)
    }
}

/// A text message through a phone (docs/22, "Text messages").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sms {
    pub thread: i64,
    pub id: i64,
    pub addresses: Vec<String>,
    /// The contacts' names for `addresses`, or the numbers.
    pub names: Vec<String>,
    pub body: String,
    /// Milliseconds since 1970.
    pub date: i64,
    pub sent: bool,
    pub read: bool,
    pub attachments: usize,
}

impl Sms {
    fn from(v: &Value) -> Option<Sms> {
        let strings = |k: &str| -> Vec<String> {
            v.get(k)
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default()
        };
        Some(Sms {
            thread: v.get("thread")?.as_i64()?,
            id: v.get("id").and_then(Value::as_i64).unwrap_or(0),
            addresses: strings("addresses"),
            names: strings("names"),
            body: v
                .get("body")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            date: v.get("date").and_then(Value::as_i64).unwrap_or(0),
            sent: v.get("sent").and_then(Value::as_bool).unwrap_or(false),
            read: v.get("read").and_then(Value::as_bool).unwrap_or(true),
            attachments: v
                .get("attachments")
                .and_then(Value::as_u64)
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or(0),
        })
    }

    /// Who the conversation is with, as shown: names joined.
    pub fn who(&self) -> String {
        if self.names.is_empty() {
            self.addresses.join(", ")
        } else {
            self.names.join(", ")
        }
    }
}

/// A device the program knows: paired, or in reach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dev {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub paired: bool,
    pub connected: bool,
    pub battery: Option<(u8, bool)>,
    /// A phone's mobile signal: its kind, such as "4G", and strength 0 to 4.
    pub signal: Option<(String, u8)>,
}

impl Dev {
    fn from(v: &Value) -> Option<Dev> {
        Some(Dev {
            id: v.get("id")?.as_str()?.to_owned(),
            name: v.get("name")?.as_str()?.to_owned(),
            kind: v.get("type")?.as_str()?.to_owned(),
            paired: v.get("paired")?.as_bool()?,
            connected: v.get("connected")?.as_bool()?,
            battery: v.get("battery").and_then(|b| {
                Some((
                    u8::try_from(b.get("charge")?.as_u64()?.min(100)).ok()?,
                    b.get("charging")?.as_bool()?,
                ))
            }),
            signal: v.get("signal").and_then(|s| {
                Some((
                    s.get("kind")?.as_str()?.to_owned(),
                    u8::try_from(s.get("strength")?.as_u64()?.min(4)).ok()?,
                ))
            }),
        })
    }

    /// The icon for its kind.
    pub fn icon(&self) -> &'static str {
        match self.kind.as_str() {
            "phone" | "tablet" => "device-mobile",
            "laptop" => "laptop",
            "tv" => "television-simple",
            _ => "desktop",
        }
    }
}

/// A name from another device, kept in its own direction: a Latin name in a Hebrew sentence keeps
/// its quotes on the right sides.
pub fn isolated(name: &str) -> String {
    format!("\u{2068}{name}\u{2069}") // text-check: not for people (direction marks)
}

/// A device's name as shown: always in quotes, as KDE asks (docs/22).
pub fn quoted(text: &Text, name: &str) -> String {
    tr!(text, "shell-connect-quoted", name = isolated(name))
}

/// This device's name for others: its model, else its host name.
/// `shell.toml`: the name the person gave this device for phones and computers.
const NAME_KEY: &str = "connect_name";

/// A name others see: letters, digits, spaces and dashes, at most 32, as KDE asks.
pub fn clean_device_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-')
        .take(32)
        .collect();
    clean.trim().to_owned()
}

/// Save this device's name; phones and computers see it when the program starts again.
pub fn save_device_name(name: &str) -> bool {
    let clean = clean_device_name(name);
    if clean.is_empty() {
        return false;
    }
    crate::settings::path()
        .is_some_and(|p| crate::settings::save_text_value(&p, NAME_KEY, &clean).is_ok())
}

pub fn device_name() -> String {
    // The name the person gave on Phones and Computers comes first.
    let given = crate::settings::path()
        .and_then(|p| crate::settings::text_value(&p, NAME_KEY))
        .map(|n| clean_device_name(&n))
        .filter(|n| !n.is_empty());
    if let Some(n) = given {
        return n;
    }
    let model = std::fs::read_to_string("/proc/device-tree/model") // text-check: not for people (a path)
        .or_else(|_| std::fs::read_to_string("/sys/class/dmi/id/product_name")) // text-check: not for people (a path)
        .ok()
        .map(|m| m.trim_end_matches('\0').trim().to_owned())
        .filter(|m| !m.is_empty());
    let name = model.unwrap_or_else(|| glib::host_name().to_string());
    let clean = clean_device_name(&name);
    if clean.is_empty() {
        "Kore Ink".into() // text-check: not for people (a fallback device name)
    } else {
        clean
    }
}

/// Where the program is: beside the shell while developing, else with Kore Ink's helpers.
fn program() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("koreink-connect")))
        .filter(|p| cfg!(debug_assertions) && p.exists())
        .unwrap_or_else(|| PathBuf::from("/usr/libexec/koreink/koreink-connect")) // text-check: not for people (a path)
}

fn socket_path() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("koreink-connect.sock"))
}

/// The switch in `shell.toml`; off at first.
/// Where files that are not books go: the Downloads folder.
fn downloads() -> PathBuf {
    glib::user_special_dir(glib::UserDirectory::Downloads)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Downloads")))
        .unwrap_or_else(|| PathBuf::from("/tmp")) // text-check: not for people (a path)
}

/// Open a received file with its default app.
fn open_file(path: &std::path::Path) {
    let file = gio::File::for_path(path);
    let _ = gio::AppInfo::launch_default_for_uri(&file.uri(), None::<&gio::AppLaunchContext>);
}

/// Devices whose books open when they arrive, space-separated IDs in the settings file.
const OPEN_BOOKS: &str = "connect_open_books";
/// Devices whose notifications are not shown here (shown at first).
pub const NOTES_OFF: &str = "connect_notes_off";
/// Devices that get this device's notifications (off at first, as in KDE).
pub const SEND_NOTES: &str = "connect_send_notes";
/// Devices whose calls are not shown here (shown at first).
pub const CALLS_OFF: &str = "connect_calls_off";
/// Devices whose clipboard is taken by itself (off at first: it can hold passwords).
pub const CLIPBOARD_AUTO: &str = "connect_clipboard_auto";
/// Kore Ink's actions paired devices may run (none at first).
pub const COMMANDS: &str = "connect_commands";
/// Devices that may not move the pointer or type here (they may at first, as in KDE).
pub const INPUT_OFF: &str = "connect_input_off";

/// Linux page keys a phone's touchpad, keyboard or presenter may send while locked, and the page
/// key each becomes: Page Up, Left and Up go back; Page Down, Right and Down go on.
fn locked_page_key(code: u64) -> Option<u64> {
    match code {
        103..=105 => Some(104),
        109 | 106 | 108 => Some(109),
        _ => None,
    }
}

/// Whole steps out of `rest + by`, keeping what is left over for next time.
fn steps(rest: &Cell<f64>, by: f64, per: f64) -> i64 {
    let total = rest.get() + by / per;
    let whole = total.trunc();
    rest.set(total - whole);
    // At most 10 000, the compositor's limit for one move.
    whole.clamp(-10_000.0, 10_000.0) as i64
}

/// Kore Ink's own actions a phone may run (docs/22, "Run commands"): key and name. Page turns
/// work in Reading mode too; the others do not.
pub fn actions(t: &Text) -> Vec<(String, String)> {
    [
        ("next-page", tr!(t, "shell-connect-action-next")),
        ("previous-page", tr!(t, "shell-connect-action-previous")),
        ("clean", tr!(t, "shell-connect-action-clean")),
        ("lock", tr!(t, "shell-connect-action-lock")),
        ("sleep", tr!(t, "shell-connect-action-sleep")),
    ]
    .into_iter()
    .map(|(k, n)| (k.to_owned(), n))
    .collect()
}

/// Whether `id` is in the space-separated list kept as `key` in the settings file.
pub fn in_list(key: &str, id: &str) -> bool {
    crate::settings::path()
        .and_then(|p| crate::settings::text_value(&p, key))
        .is_some_and(|v| v.split_whitespace().any(|x| x == id))
}

/// For the lists of devices a thing is off for: true unless `id` is listed.
pub fn in_list_default_on(key: &str, id: &str) -> bool {
    !in_list(key, id)
}

/// Put `id` in the list kept as `key`, or take it out.
pub fn set_in_list(key: &str, id: &str, on: bool) {
    let Some(p) = crate::settings::path() else {
        return;
    };
    let mut ids: Vec<String> = crate::settings::text_value(&p, key)
        .map(|v| {
            v.split_whitespace()
                .filter(|x| *x != id)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    if on {
        ids.push(id.to_owned());
    }
    let _ = crate::settings::save_text_value(&p, key, &ids.join(" "));
}

/// Books from `id` open when they arrive ("Open books when they arrive", off at first).
pub fn open_books(id: &str) -> bool {
    in_list(OPEN_BOOKS, id)
}

/// Turn "Open books when they arrive" on or off for `id`.
pub fn set_open_books(id: &str, on: bool) {
    set_in_list(OPEN_BOOKS, id, on);
}

/// Addresses added by hand, space-separated in the settings file: announced to each time.
const ADDRESSES: &str = "connect_addresses";

/// The addresses added by hand (docs/22 "Add by address").
pub fn addresses() -> Vec<String> {
    crate::settings::path()
        .and_then(|p| crate::settings::text_value(&p, ADDRESSES))
        .map(|v| {
            v.split_whitespace()
                .filter(|a| valid_address(a))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// An IP address, or a host name of letters, digits, dots and dashes (as koreink-connect checks).
pub fn valid_address(a: &str) -> bool {
    if a.parse::<std::net::IpAddr>().is_ok() {
        return true;
    }
    !a.is_empty()
        && a.len() <= 253
        && !a.starts_with(['.', '-'])
        && a.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        && a.chars().any(|c| c.is_ascii_alphabetic())
}

pub fn enabled() -> bool {
    crate::settings::path().is_some_and(|p| crate::settings::flag(&p, KEY))
}

/// A pair request from someone, waiting for the person.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Request {
    id: String,
    name: String,
    kind: String,
    code: String,
}

type Callback = Rc<dyn Fn()>;

thread_local! {
    static CONNECT: RefCell<Option<Rc<Connect>>> = const { RefCell::new(None) };
}

/// The one [`Connect`].
pub fn get() -> Option<Rc<Connect>> {
    CONNECT.with_borrow(Clone::clone)
}

/// The program, its devices and the pairing dialog.
pub struct Connect {
    text: Rc<Text>,
    ui: RefCell<Ui>,
    window: gtk4::ApplicationWindow,
    pad: Rc<crate::unlock::Pad>,
    process: RefCell<Option<gio::Subprocess>>,
    out: RefCell<Option<gio::OutputStream>>,
    devices: RefCell<Vec<Dev>>,
    request: RefCell<Option<Request>>,
    /// Our own request: the device and the code it should show.
    waiting: RefCell<Option<(String, String)>>,
    /// The PIN pad shows, for Accept.
    asking_pin: Cell<bool>,
    locked: Cell<bool>,
    changed: RefCell<Option<Callback>>,
    /// Files moving now.
    moving: RefCell<Vec<Moving>>,
    /// A phone's notifications shown here: (device, the phone's key) to our id.
    notes: RefCell<std::collections::HashMap<(String, String), u32>>,
    /// The ringing call's notification, by device.
    ringing: RefCell<std::collections::HashMap<String, u32>>,
    /// Text messages by device, then by conversation, oldest first.
    sms: RefCell<std::collections::HashMap<String, std::collections::BTreeMap<i64, Vec<Sms>>>>,
    /// Numbers for this device's notifications sent to phones.
    sent_notes: Cell<u32>,
    /// A computer's own commands, by device: key and name.
    theirs: RefCell<std::collections::HashMap<String, Vec<(String, String)>>>,
    /// "Here I am": the screen that flashes while a phone looks for this device.
    here: RefCell<Option<gtk4::ApplicationWindow>>,
    /// Bumped at each start, so an old connection's reads stop.
    generation: Cell<u32>,
    /// What is left of a phone's pointer moves and scrolls after whole steps: x, y, scroll.
    rest: [Cell<f64>; 3],
}

impl std::fmt::Debug for Connect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Connect")
            .field("devices", &self.devices.borrow().len())
            .finish_non_exhaustive()
    }
}

impl Connect {
    pub fn new(app: &gtk4::Application, text: Rc<Text>, ui: Ui) -> Rc<Connect> {
        let window = gtk4::ApplicationWindow::builder()
            .application(app)
            .title(tr!(text, "shell-connect-title"))
            .decorated(false)
            .build();
        window.add_css_class("koreink");
        window.add_css_class("ki-see-through");
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace(Some("koreink-connect-pair"));
        for edge in [Edge::Left, Edge::Right] {
            window.set_anchor(edge, true);
        }
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::OnDemand);
        let c = Rc::new(Connect {
            text,
            ui: RefCell::new(ui),
            window,
            pad: crate::unlock::Pad::new(),
            process: RefCell::new(None),
            out: RefCell::new(None),
            devices: RefCell::new(Vec::new()),
            request: RefCell::new(None),
            waiting: RefCell::new(None),
            asking_pin: Cell::new(false),
            locked: Cell::new(false),
            changed: RefCell::new(None),
            moving: RefCell::new(Vec::new()),
            notes: RefCell::new(std::collections::HashMap::new()),
            ringing: RefCell::new(std::collections::HashMap::new()),
            sms: RefCell::new(std::collections::HashMap::new()),
            sent_notes: Cell::new(0),
            theirs: RefCell::new(std::collections::HashMap::new()),
            here: RefCell::new(None),
            generation: Cell::new(0),
            rest: [Cell::new(0.0), Cell::new(0.0), Cell::new(0.0)],
        });
        CONNECT.with_borrow_mut(|x| *x = Some(Rc::clone(&c)));
        c
    }

    pub fn set_ui(&self, ui: Ui) {
        *self.ui.borrow_mut() = ui;
    }

    /// Settings redraws when the devices change.
    pub fn on_changed(&self, f: Callback) {
        self.changed.replace(Some(f));
    }

    fn tell_changed(&self) {
        let f = self.changed.borrow().clone();
        if let Some(f) = f {
            f();
        }
    }

    pub fn devices(&self) -> Vec<Dev> {
        self.devices.borrow().clone()
    }

    /// The code our own request should show on `id`, while it waits.
    pub fn waiting_code(&self, id: &str) -> Option<String> {
        self.waiting
            .borrow()
            .as_ref()
            .filter(|(w, _)| w == id)
            .map(|(_, c)| c.clone())
    }

    pub fn running(&self) -> bool {
        self.process.borrow().is_some()
    }

    /// Turn Phones and Computers on or off, and keep it.
    pub fn set_enabled(self: &Rc<Self>, on: bool) {
        if let Some(p) = crate::settings::path() {
            let _ = crate::settings::save_flag(&p, KEY, on);
        }
        if on {
            self.start()
        } else {
            self.stop()
        }
        self.tell_changed();
    }

    /// Start the program, if Phones and Computers is on and it is not running.
    pub fn start(self: &Rc<Self>) {
        if !enabled() || self.running() {
            return;
        }
        // This device's notifications go to phones where the person turned that on (docs/22).
        let weak = Rc::downgrade(self);
        crate::notify::on_added(Rc::new(move |n: &crate::notify::Note| {
            if let Some(me) = weak.upgrade() {
                me.pass_on(n);
            }
        }));
        let bin = program();
        let name = device_name();
        let argv = [bin.as_os_str(), "--name".as_ref(), name.as_ref()]; // text-check: not for people (an argument)
        let Ok(p) = gio::Subprocess::newv(&argv, gio::SubprocessFlags::NONE) else {
            return;
        };
        self.process.replace(Some(p));
        let generation = self.generation.get().wrapping_add(1);
        self.generation.set(generation);
        self.attach(generation, 0);
    }

    /// Stop it: every connection closes, and no port stays open (docs/22).
    /// Start again, as after a new name: paired devices see it at once.
    pub fn restart(self: &Rc<Self>) {
        if self.running() {
            self.stop();
            self.start();
        }
    }

    pub fn stop(&self) {
        self.generation.set(self.generation.get().wrapping_add(1));
        self.out.replace(None);
        if let Some(p) = self.process.take() {
            p.force_exit();
        }
        self.devices.borrow_mut().clear();
        self.request.replace(None);
        self.waiting.replace(None);
        self.window.set_visible(false);
    }

    /// Connect to the program's socket, trying for a few seconds while it starts.
    fn attach(self: &Rc<Self>, generation: u32, tries: u32) {
        let Some(path) = socket_path() else { return };
        let weak = Rc::downgrade(self);
        let client = gio::SocketClient::new();
        let addr = gio::UnixSocketAddress::new(&path);
        client.connect_async(&addr, gio::Cancellable::NONE, move |r| {
            let Some(s) = weak.upgrade() else { return };
            if s.generation.get() != generation {
                return;
            }
            match r {
                Ok(conn) => s.read(conn, generation),
                Err(_) if tries < 25 => {
                    let weak = Rc::downgrade(&s);
                    glib::timeout_add_local_once(
                        std::time::Duration::from_millis(200),
                        move || {
                            if let Some(s) = weak.upgrade() {
                                s.attach(generation, tries + 1);
                            }
                        },
                    );
                }
                Err(_) => {}
            }
        });
    }

    fn read(self: &Rc<Self>, conn: gio::SocketConnection, generation: u32) {
        self.out.replace(Some(conn.output_stream()));
        self.send(&json!({"cmd": "locked", "value": self.locked.get()}));
        for a in addresses() {
            self.send(&json!({"cmd": "add", "address": a}));
        }
        self.send_commands();
        // Books go to the main book folder, the Library's first; the rest to Downloads (docs/22).
        if let Some(books) = crate::sources::book_folder() {
            self.send(&json!({"cmd": "folders", "books": books, "other": downloads()}));
        }
        let input = gio::DataInputStream::new(&conn.input_stream());
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let _keep = conn;
            loop {
                let Ok(Some(line)) = input.read_line_utf8_future(glib::Priority::DEFAULT).await
                else {
                    break;
                };
                let Some(s) = weak.upgrade() else { break };
                if s.generation.get() != generation {
                    break;
                }
                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                    s.event(&v);
                }
            }
        });
    }

    fn send(&self, v: &Value) {
        let Some(out) = self.out.borrow().clone() else {
            return;
        };
        let mut line = v.to_string();
        line.push('\n');
        let _ = out.write_all(line.as_bytes(), gio::Cancellable::NONE);
    }

    pub fn refresh(&self) {
        self.send(&json!({"cmd": "refresh"}));
    }

    pub fn pair(&self, id: &str) {
        self.send(&json!({"cmd": "pair", "id": id}));
    }

    pub fn unpair(&self, id: &str) {
        set_open_books(id, false);
        for key in [NOTES_OFF, SEND_NOTES, CALLS_OFF, CLIPBOARD_AUTO] {
            set_in_list(key, id, false);
        }
        self.sms.borrow_mut().remove(id);
        self.send(&json!({"cmd": "unpair", "id": id}));
    }

    /// Tell the program which of Kore Ink's actions paired devices may run.
    pub fn send_commands(&self) {
        let list: Vec<Value> = actions(&self.text)
            .into_iter()
            .filter(|(k, _)| in_list(COMMANDS, k))
            .map(|(k, n)| json!({"key": k, "name": n}))
            .collect();
        self.send(&json!({"cmd": "commands", "list": list}));
    }

    /// A computer's own commands, once asked for.
    pub fn their_commands(&self, id: &str) -> Vec<(String, String)> {
        self.theirs.borrow().get(id).cloned().unwrap_or_default()
    }

    /// Ask a computer for its commands, run one, lock it, or make a phone ring.
    pub fn ask_theirs(&self, id: &str) {
        self.send(&json!({"cmd": "ask-theirs", "id": id}));
    }

    pub fn run_theirs(&self, id: &str, key: &str) {
        self.send(&json!({"cmd": "run-theirs", "id": id, "key": key}));
    }

    pub fn lock_them(&self, id: &str) {
        self.send(&json!({"cmd": "lock-them", "id": id}));
    }

    pub fn find(&self, id: &str) {
        self.send(&json!({"cmd": "find", "id": id}));
    }

    /// This device as `id`'s touchpad or keyboard: `what` is a `pad` command's fields, such as
    /// `{"do": "move", "dx": 3, "dy": 1}` (docs/22, part 5).
    pub fn pad(&self, id: &str, what: Value) {
        let mut v = what;
        if let Some(o) = v.as_object_mut() {
            o.insert("cmd".into(), json!("pad"));
            o.insert("id".into(), json!(id));
        }
        self.send(&v);
    }

    /// This device as `id`'s presenter remote: move the pointer by a part of its screen, or stop.
    pub fn present(&self, id: &str, moved: Option<(f64, f64)>) {
        self.send(&match moved {
            Some((dx, dy)) => json!({"cmd": "present", "id": id, "dx": dx, "dy": dy}),
            None => json!({"cmd": "present", "id": id, "stop": true}),
        });
    }

    /// A paired device's touchpad, keyboard or presenter: the pointer and keys go to the
    /// compositor. In Reading mode only page turns go (docs/22, Reading mode).
    fn input(&self, v: &Value) {
        let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default();
        let num = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        if in_list(INPUT_OFF, text("id")) {
            return;
        }
        let code = v.get("code").and_then(Value::as_u64);
        let no_mods = v
            .get("mods")
            .and_then(Value::as_array)
            .is_none_or(Vec::is_empty);
        if self.locked.get() {
            if let Some(page) = code
                .filter(|_| text("do") == "key" && no_mods)
                .and_then(locked_page_key)
            {
                let _ = crate::control::send(
                    &json!({"cmd": "key", "device": "kde-connect", "code": page}),
                ); // text-check: not for people (a device name)
            }
            return;
        }
        let [rx, ry, rs] = &self.rest;
        let cmd = match text("do") {
            "move" => {
                let (dx, dy) = (steps(rx, num("dx"), 1.0), steps(ry, num("dy"), 1.0));
                if dx == 0 && dy == 0 {
                    return;
                }
                json!({"cmd": "mouse", "do": "move-by", "dx": dx, "dy": dy})
            }
            // A presenter moves by a part of the screen.
            "point" => {
                let (w, h) = screen_size();
                let (dx, dy) = (steps(rx, num("dx") * w, 1.0), steps(ry, num("dy") * h, 1.0));
                if dx == 0 && dy == 0 {
                    return;
                }
                json!({"cmd": "mouse", "do": "move-by", "dx": dx, "dy": dy})
            }
            "scroll" => {
                // About ten of a phone's scroll units to a wheel notch.
                let n = steps(rs, num("dy"), 10.0).clamp(-20, 20);
                if n == 0 {
                    return;
                }
                json!({"cmd": "mouse", "do": "scroll", "notches": n})
            }
            "click" | "double-click" => {
                let button = match text("button") {
                    "right" => "right",
                    "middle" => "middle",
                    _ => "left",
                };
                let times = if text("do") == "double-click" { 2 } else { 1 };
                for _ in 0..times {
                    for press in ["press", "release"] {
                        let _ = crate::control::send(
                            &json!({"cmd": "mouse", "do": press, "button": button}),
                        );
                    }
                }
                return;
            }
            "press" | "release" => json!({"cmd": "mouse", "do": text("do")}),
            "type" => {
                json!({"cmd": "type", "text": text("text"), "mods": v.get("mods").cloned().unwrap_or(json!([]))})
            }
            "key" => match code {
                // Alone, a key goes through page button translation like the device's own.
                Some(code) if no_mods => {
                    json!({"cmd": "key", "device": "kde-connect", "code": code})
                } // text-check: not for people (a device name)
                Some(code) => {
                    json!({"cmd": "type", "code": code, "mods": v.get("mods").cloned().unwrap_or(json!([]))})
                }
                None => return,
            },
            _ => return,
        };
        let _ = crate::control::send(&cmd);
    }

    /// Send this device's clipboard text to `id` (Send Clipboard, docs/22).
    pub fn send_clipboard(self: &Rc<Self>, id: &str) {
        let Some(d) = gtk4::gdk::Display::default() else {
            return;
        };
        let me = Rc::clone(self);
        let id = id.to_owned();
        glib::MainContext::default().spawn_local(async move {
            if let Ok(Some(text)) = d.clipboard().read_text_future().await {
                me.send(&json!({"cmd": "clipboard", "id": id, "text": text.as_str()}));
            }
        });
    }

    /// Run one of Kore Ink's actions for a paired device. In Reading mode only page turns.
    fn run_action(&self, key: &str) {
        if !in_list(COMMANDS, key) {
            return;
        }
        let page = match key {
            "next-page" => Some(109),
            "previous-page" => Some(104),
            _ => None,
        };
        let cmd = match (key, page) {
            (_, Some(code)) => json!({"cmd": "key", "device": "kde-connect", "code": code}), // text-check: not for people (a device name)
            _ if self.locked.get() => return,
            ("clean", _) => json!({"cmd": "refresh"}),
            ("lock", _) => json!({"cmd": "lock"}),
            ("sleep", _) => json!({"cmd": "sleep"}),
            _ => return,
        };
        let _ = crate::control::send(&cmd);
    }

    /// "Here I am" (`KdeHereIAm`): the screen turns black and white each second until touched.
    fn here_i_am(self: &Rc<Self>, name: &str) {
        if self.here.borrow().is_some() {
            return;
        }
        let Some(app) = gio::Application::default().and_downcast::<gtk4::Application>() else {
            return;
        };
        let t = &self.text;
        let w = gtk4::ApplicationWindow::builder()
            .application(&app)
            .title(tr!(t, "shell-connect-here-title"))
            .decorated(false)
            .build();
        w.add_css_class("koreink");
        w.init_layer_shell();
        w.set_layer(Layer::Overlay);
        w.set_namespace(Some("koreink-connect-here"));
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            w.set_anchor(edge, true);
        }
        w.set_exclusive_zone(-1);
        let page = gtk4::Box::new(
            gtk4::Orientation::Vertical,
            self.ui.borrow().tokens.gap as i32 * 3,
        );
        page.add_css_class("ki-here");
        // The whole screen flips; the words sit in the middle.
        page.set_vexpand(true);
        let first = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        first.set_vexpand(true);
        page.append(&first);
        let big = gtk4::Label::new(Some(&tr!(t, "shell-connect-here-big")));
        big.add_css_class("ki-here-big");
        big.set_wrap(true);
        big.set_justify(gtk4::Justification::Center);
        let who = gtk4::Label::new(Some(&tr!(
            t,
            "shell-connect-here-who",
            name = isolated(name)
        )));
        who.set_wrap(true);
        who.set_justify(gtk4::Justification::Center);
        let stop = gtk4::Label::new(Some(&tr!(t, "shell-connect-here-stop")));
        page.append(&big);
        page.append(&who);
        page.append(&stop);
        let last = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        last.set_vexpand(true);
        page.append(&last);
        w.set_child(Some(&page));
        let weak = Rc::downgrade(self);
        let touch = gtk4::GestureClick::new();
        touch.connect_pressed(move |_, _, _, _| {
            if let Some(me) = weak.upgrade() {
                me.stop_here();
            }
        });
        w.add_controller(touch);
        // Black and white each second, for at most two minutes (docs/22: no sound needed).
        let flips = Rc::new(Cell::new(0u32));
        let pw = page.clone();
        let weak = Rc::downgrade(self);
        glib::timeout_add_seconds_local(1, move || {
            let Some(me) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if me.here.borrow().is_none() {
                return glib::ControlFlow::Break;
            }
            flips.set(flips.get() + 1);
            if flips.get() > 120 {
                me.stop_here();
                return glib::ControlFlow::Break;
            }
            if pw.has_css_class("ki-here-dark") {
                pw.remove_css_class("ki-here-dark");
            } else {
                pw.add_css_class("ki-here-dark");
            }
            glib::ControlFlow::Continue
        });
        w.present();
        self.here.replace(Some(w));
    }

    fn stop_here(&self) {
        if let Some(w) = self.here.take() {
            w.destroy();
        }
    }

    /// Send one of this device's notifications to each paired device that takes them. Nothing
    /// goes while Reading mode is locked.
    fn pass_on(&self, n: &crate::notify::Note) {
        if self.locked.get() {
            return;
        }
        for d in self.reachable() {
            if in_list(SEND_NOTES, &d.id) {
                let k = self.sent_notes.get().wrapping_add(1);
                self.sent_notes.set(k);
                let key = format!("koreink-{k}"); // text-check: not for people (a key)
                self.send(&json!({"cmd": "send-note", "id": d.id, "key": key,
                                  "app": n.app, "title": n.title, "text": n.body}));
            }
        }
    }

    /// The conversations through phone `id`: the newest message of each, newest first.
    pub fn conversations(&self, id: &str) -> Vec<Sms> {
        let mut out: Vec<Sms> = self
            .sms
            .borrow()
            .get(id)
            .map(|c| c.values().filter_map(|m| m.last().cloned()).collect())
            .unwrap_or_default();
        out.sort_by_key(|m| std::cmp::Reverse(m.date));
        out
    }

    /// One conversation's messages, oldest first.
    pub fn conversation(&self, id: &str, thread: i64) -> Vec<Sms> {
        self.sms
            .borrow()
            .get(id)
            .and_then(|c| c.get(&thread).cloned())
            .unwrap_or_default()
    }

    /// Ask the phone for its conversations, or for one of them.
    pub fn ask_messages(&self, id: &str, thread: Option<i64>) {
        match thread {
            Some(t) => self.send(&json!({"cmd": "conversation", "id": id, "thread": t})),
            None => self.send(&json!({"cmd": "conversations", "id": id})),
        }
    }

    /// Send a text message through phone `id` to everyone in a conversation.
    pub fn send_sms(&self, id: &str, addresses: &[String], text: &str) {
        self.send(&json!({"cmd": "send-sms", "id": id, "addresses": addresses, "text": text}));
    }

    fn phone_note(self: &Rc<Self>, v: &Value) {
        let text = |k: &str| {
            v.get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let (id, key) = (text("id"), text("key"));
        if !in_list_default_on(NOTES_OFF, &id) {
            return;
        }
        let t = &self.text;
        let from = isolated(&text("name"));
        // In Reading mode only that there is one (docs/22).
        let (title, body, buttons) = if self.locked.get() {
            (
                tr!(t, "shell-connect-note-locked", name = from.clone()),
                String::new(),
                Vec::new(),
            )
        } else {
            let app = text("app");
            let title = text("title");
            let head = if app.is_empty() || app == title {
                title
            } else {
                tr!(
                    t,
                    "shell-connect-note-title",
                    app = isolated(&app),
                    title = isolated(&title)
                )
            };
            let buttons: Vec<(String, String)> = v
                .get("actions")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(|n| (n.to_owned(), n.to_owned()))
                        .collect()
                })
                .unwrap_or_default();
            (head, text("text"), buttons)
        };
        let urgency = if v.get("silent").and_then(Value::as_bool).unwrap_or(false) {
            crate::notify::Urgency::Low
        } else {
            crate::notify::Urgency::Normal
        };
        let replaces = self
            .notes
            .borrow()
            .get(&(id.clone(), key.clone()))
            .copied()
            .unwrap_or(0);
        let weak = Rc::downgrade(self);
        let (i2, k2) = (id.clone(), key.clone());
        let pressed: crate::notify::OwnAction = Rc::new(move |action: &str| {
            if let Some(me) = weak.upgrade() {
                me.send(&json!({"cmd": "note-action", "id": i2, "key": k2, "action": action}));
            }
        });
        let weak = Rc::downgrade(self);
        let (i3, k3) = (id.clone(), key.clone());
        let dismissed: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(me) = weak.upgrade() {
                me.notes.borrow_mut().remove(&(i3.clone(), k3.clone()));
                me.send(&json!({"cmd": "note-dismiss", "id": i3, "key": k3}));
            }
        });
        let app = tr!(t, "shell-connect-note-app", name = from);
        if let Some(n) = crate::notify::device(
            (&app, &title, &body),
            buttons,
            urgency,
            replaces,
            pressed,
            dismissed,
        ) {
            self.notes.borrow_mut().insert((id, key), n);
        }
    }

    fn call(self: &Rc<Self>, v: &Value) {
        let text = |k: &str| {
            v.get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let id = text("id");
        if !in_list_default_on(CALLS_OFF, &id) {
            return;
        }
        let t = &self.text;
        let from = isolated(&text("name"));
        let caller = if self.locked.get() {
            String::new()
        } else {
            let c = text("contact");
            if c.is_empty() { text("number") } else { c }
        };
        let old = self.ringing.borrow_mut().remove(&id);
        if let Some(n) = old {
            crate::notify::remove(n);
        }
        let on = tr!(t, "shell-connect-call-on", name = from.clone());
        match text("call").as_str() {
            "ringing" => {
                let title = if caller.is_empty() {
                    tr!(t, "shell-connect-call-ringing-unknown", name = from.clone())
                } else {
                    tr!(t, "shell-connect-call-ringing", caller = isolated(&caller))
                };
                let weak = Rc::downgrade(self);
                let i2 = id.clone();
                let pressed: crate::notify::OwnAction = Rc::new(move |key: &str| {
                    if let (Some(me), "mute") = (weak.upgrade(), key) {
                        me.send(&json!({"cmd": "mute", "id": i2}));
                    }
                });
                let app = tr!(t, "shell-connect-note-app", name = from);
                if let Some(n) = crate::notify::device(
                    (&app, &title, &on),
                    vec![("mute".to_owned(), tr!(t, "shell-connect-mute"))],
                    crate::notify::Urgency::Call,
                    0,
                    pressed,
                    Rc::new(|| {}),
                ) {
                    self.ringing.borrow_mut().insert(id, n);
                }
            }
            "missed" => {
                let title = if caller.is_empty() {
                    tr!(t, "shell-connect-call-missed-unknown", name = from)
                } else {
                    tr!(t, "shell-connect-call-missed", caller = isolated(&caller))
                };
                crate::notify::own(&title, &on);
            }
            _ => {}
        }
    }

    /// Files moving to or from `id` now.
    pub fn moving(&self, id: &str) -> Vec<Moving> {
        self.moving
            .borrow()
            .iter()
            .filter(|m| m.id == id)
            .cloned()
            .collect()
    }

    /// Paired devices that are connected now, for "Send to".
    pub fn reachable(&self) -> Vec<Dev> {
        self.devices
            .borrow()
            .iter()
            .filter(|d| d.paired && d.connected)
            .cloned()
            .collect()
    }

    /// Send a file to a paired device (docs/22, "Send to").
    pub fn send_file(&self, id: &str, path: &std::path::Path) {
        self.send(&json!({"cmd": "send-file", "id": id, "path": path}));
    }

    pub fn ping(&self, id: &str) {
        self.send(&json!({"cmd": "ping", "id": id}));
    }

    /// A phone or computer on a network that blocks broadcasts.
    pub fn add_address(&self, address: &str) -> bool {
        let a = address.trim();
        if !valid_address(a) {
            return false;
        }
        let mut all = addresses();
        if !all.iter().any(|x| x == a) {
            all.push(a.to_owned());
            if let Some(p) = crate::settings::path() {
                let _ = crate::settings::save_text_value(&p, ADDRESSES, &all.join(" "));
            }
        }
        self.send(&json!({"cmd": "add", "address": a}));
        true
    }

    /// Reading mode locked or opened: while locked no pairing (docs/22 "Reading mode").
    pub fn set_locked(&self, locked: bool) {
        if self.locked.replace(locked) != locked {
            self.send(&json!({"cmd": "locked", "value": locked}));
            if locked && self.request.borrow().is_some() {
                self.decline();
            }
        }
    }

    /// This device's battery changed.
    pub fn set_battery(&self, charge: u8, charging: bool) {
        self.send(&json!({"cmd": "battery", "charge": charge, "charging": charging}));
    }

    fn event(self: &Rc<Self>, v: &Value) {
        let t = Rc::clone(&self.text);
        let text = |k: &str| {
            v.get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        match text("event").as_str() {
            "devices" => {
                let list = v
                    .get("devices")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Dev::from).collect())
                    .unwrap_or_default();
                self.devices.replace(list);
                self.tell_changed();
            }
            "pair-request" => {
                self.request.replace(Some(Request {
                    id: text("id"),
                    name: text("name"),
                    kind: text("type"),
                    code: text("code"),
                }));
                self.asking_pin.set(false);
                self.pad.clear();
                self.show();
            }
            "pair-waiting" => {
                self.waiting.replace(Some((text("id"), text("code"))));
                self.tell_changed();
            }
            "pair-ended" => {
                let id = text("id");
                if self.request.borrow().as_ref().is_some_and(|r| r.id == id) {
                    self.request.replace(None);
                    self.window.set_visible(false);
                }
                let was_ours = self
                    .waiting
                    .borrow()
                    .as_ref()
                    .is_some_and(|(w, _)| *w == id);
                if was_ours {
                    self.waiting.replace(None);
                }
                let paired = v.get("paired").and_then(Value::as_bool).unwrap_or(false);
                let name = self.name_of(&id);
                if paired {
                    crate::notify::own(&tr!(t, "shell-connect-paired", name = isolated(&name)), "");
                } else if was_ours {
                    crate::notify::own(
                        &tr!(t, "shell-connect-not-paired", name = isolated(&name)),
                        "",
                    );
                }
                self.tell_changed();
            }
            "pair-refused-locked" => {
                crate::notify::own(
                    &tr!(
                        t,
                        "shell-connect-unlock-first",
                        name = isolated(&text("name"))
                    ),
                    &tr!(t, "shell-connect-unlock-first-text"),
                );
            }
            "ping" => {
                let body = v
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                crate::notify::own(
                    &tr!(t, "shell-connect-ping", name = isolated(&text("name"))),
                    &body,
                );
            }
            "receiving" | "sending" | "progress" => {
                let n = v.get("transfer").and_then(Value::as_u64).unwrap_or(0);
                let m = Moving {
                    n,
                    id: text("id"),
                    file: text("file"),
                    incoming: text("event") == "receiving"
                        || self.moving.borrow().iter().any(|m| m.n == n && m.incoming),
                    done: v.get("done").and_then(Value::as_u64).unwrap_or(0),
                    total: v.get("total").and_then(Value::as_u64).unwrap_or(0),
                };
                let mut all = self.moving.borrow_mut();
                all.retain(|x| x.n != n);
                all.push(m);
                drop(all);
                self.tell_changed();
            }
            "received" => {
                let n = v.get("transfer").and_then(Value::as_u64).unwrap_or(0);
                self.moving.borrow_mut().retain(|x| x.n != n);
                self.tell_changed();
                let path = std::path::PathBuf::from(text("path"));
                let book = v.get("book").and_then(Value::as_bool).unwrap_or(false);
                let file = path
                    .file_name()
                    .map(|f| f.to_string_lossy().into_owned())
                    .unwrap_or_else(|| text("file"));
                let title = tr!(t, "shell-connect-received", file = isolated(&file));
                let from = isolated(&text("name"));
                let body = if book {
                    tr!(t, "shell-connect-received-book", name = from)
                } else {
                    tr!(t, "shell-connect-received-other", name = from)
                };
                if book && open_books(&text("id")) {
                    open_file(&path);
                    crate::notify::own(&title, &body);
                } else {
                    let open = tr!(t, "shell-connect-open");
                    crate::notify::own_ask(
                        &title,
                        &body,
                        vec![("open".to_owned(), open)],
                        Rc::new(move |key| {
                            if key == "open" {
                                open_file(&path);
                            }
                        }),
                    );
                }
            }
            "sent" | "failed" => {
                let n = v.get("transfer").and_then(Value::as_u64).unwrap_or(0);
                let incoming = self.moving.borrow().iter().any(|m| m.n == n && m.incoming);
                self.moving.borrow_mut().retain(|x| x.n != n);
                self.tell_changed();
                let (file, name) = (isolated(&text("file")), isolated(&text("name")));
                if text("event") == "sent" {
                    crate::notify::own(&tr!(t, "shell-connect-sent", file = file, name = name), "");
                } else {
                    let title = if incoming {
                        tr!(t, "shell-connect-not-received", file = file)
                    } else {
                        tr!(t, "shell-connect-not-sent", file = file)
                    };
                    let why = match text("why").as_str() {
                        "space" => tr!(t, "shell-connect-why-space"),
                        "folder" => tr!(t, "shell-connect-why-folder"),
                        "no-answer" => tr!(t, "shell-connect-why-no-answer", name = name),
                        _ => tr!(t, "shell-connect-why-network", name = name),
                    };
                    crate::notify::own(&title, &why);
                }
            }
            "phone-note" => self.phone_note(v),
            "clipboard" => {
                // Only from a device whose "Share the Clipboard by Itself" is on (docs/22).
                if in_list(CLIPBOARD_AUTO, &text("id"))
                    && let Some(d) = gtk4::gdk::Display::default()
                {
                    d.clipboard().set_text(&text("text"));
                }
            }
            "run-command" => self.run_action(&text("key")),
            "lock" => {
                let _ = crate::control::send(&json!({"cmd": "lock"}));
                crate::notify::own(
                    &tr!(t, "shell-connect-locked-by", name = isolated(&text("name"))),
                    "",
                );
            }
            "find-me" => self.here_i_am(&text("name")),
            "input" => self.input(v),
            "their-commands" => {
                let list: Vec<(String, String)> = v
                    .get("commands")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|c| {
                                Some((
                                    c.get(0)?.as_str()?.to_owned(),
                                    c.get(1)?.as_str()?.to_owned(),
                                ))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                self.theirs.borrow_mut().insert(text("id"), list);
                self.tell_changed();
            }
            "phone-note-gone" => {
                let n = self.notes.borrow_mut().remove(&(text("id"), text("key")));
                if let Some(n) = n {
                    crate::notify::remove(n);
                }
            }
            "call" => self.call(v),
            "messages" => {
                let id = text("id");
                let list: Vec<Sms> = v
                    .get("messages")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Sms::from).collect())
                    .unwrap_or_default();
                let mut all = self.sms.borrow_mut();
                let threads = all.entry(id).or_default();
                for m in list {
                    let thread = threads.entry(m.thread).or_default();
                    thread.retain(|x| x.id != m.id || m.id == 0);
                    thread.push(m);
                    thread.sort_by_key(|x| x.date);
                    // Only the newest 200 of a conversation are kept here.
                    let extra = thread.len().saturating_sub(200);
                    thread.drain(..extra);
                }
                drop(all);
                self.tell_changed();
            }
            "share-url" => {
                // A link opens in the default browser (docs/22); the notice says where it came from.
                let url = text("url");
                let _ = gio::AppInfo::launch_default_for_uri(&url, None::<&gio::AppLaunchContext>);
                crate::notify::own(
                    &tr!(t, "shell-connect-link", name = isolated(&text("name"))),
                    &url,
                );
            }
            "share-text" => {
                let body = text("text");
                if let Some(d) = gtk4::gdk::Display::default() {
                    d.clipboard().set_text(&body);
                }
                let shown: String = body.chars().take(300).collect();
                crate::notify::own(
                    &tr!(t, "shell-connect-text", name = isolated(&text("name"))),
                    &shown,
                );
            }
            "share-refused-locked" => {
                crate::notify::own(
                    &tr!(
                        t,
                        "shell-connect-share-locked",
                        name = isolated(&text("name"))
                    ),
                    &tr!(t, "shell-connect-share-locked-text"),
                );
            }
            "battery-low" => {
                let charge = v.get("charge").and_then(Value::as_u64).unwrap_or(0);
                crate::notify::own(
                    &tr!(
                        t,
                        "shell-connect-battery-low",
                        name = isolated(&text("name"))
                    ),
                    &tr!(t, "shell-connect-battery-left", percent = charge),
                );
            }
            _ => {}
        }
    }

    fn name_of(&self, id: &str) -> String {
        self.devices
            .borrow()
            .iter()
            .find(|d| d.id == id)
            .map(|d| d.name.clone())
            .unwrap_or_default()
    }

    fn decline(&self) {
        if let Some(r) = self.request.take() {
            self.send(&json!({"cmd": "decline", "id": r.id}));
        }
        self.asking_pin.set(false);
        self.window.set_visible(false);
    }

    fn accept(&self) {
        if let Some(r) = self.request.take() {
            self.send(&json!({"cmd": "accept", "id": r.id}));
        }
        self.asking_pin.set(false);
        self.window.set_visible(false);
    }

    /// Accept: a paired device can send files, type and run commands, so the PIN is asked
    /// first when the person has one (docs/22).
    fn accept_pressed(self: &Rc<Self>) {
        let has_pin = crate::people::pin_status().is_some_and(|s| s.has_pin);
        if has_pin {
            self.asking_pin.set(true);
            self.show();
        } else {
            self.accept();
        }
    }

    fn check_pin(self: &Rc<Self>, pin: String) {
        let weak = Rc::downgrade(self);
        let Ok(p) = gio::Subprocess::newv(
            &[
                std::ffi::OsStr::new(crate::people::PIN_HELPER),
                std::ffi::OsStr::new("check"), // text-check: not for people (a command)
            ],
            gio::SubprocessFlags::STDIN_PIPE,
        ) else {
            return;
        };
        let mut input = pin.into_bytes();
        input.push(0);
        let p2 = p.clone();
        p.communicate_async(
            Some(&glib::Bytes::from_owned(input)),
            gio::Cancellable::NONE,
            move |_| {
                let Some(s) = weak.upgrade() else { return };
                if p2.has_exited() && p2.exit_status() == 0 {
                    s.accept();
                } else {
                    let status = crate::people::pin_status();
                    s.pad.say(crate::unlock::wrong_words(&s.text, status));
                    s.show();
                }
            },
        );
    }

    /// The pairing dialog, or the PIN pad after Accept.
    fn show(self: &Rc<Self>) {
        let Some(r) = self.request.borrow().clone() else {
            self.window.set_visible(false);
            return;
        };
        let ui = self.ui.borrow().clone();
        let t = &self.text;
        let gap = ui.tokens.gap as i32;
        let outer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        outer.add_css_class("ki-page");
        // The code floats over the page, as drawn (docs/22); the PIN pad takes the whole screen.
        for edge in [Edge::Top, Edge::Bottom] {
            self.window.set_anchor(edge, self.asking_pin.get());
        }
        self.window.set_css_classes(if self.asking_pin.get() {
            &["koreink"]
        } else {
            &["koreink", "ki-see-through"]
        });
        if self.asking_pin.get() {
            let weak = Rc::downgrade(self);
            let weak2 = Rc::downgrade(self);
            let weak3 = Rc::downgrade(self);
            let page = self.pad.page(
                &ui,
                crate::unlock::PadPage {
                    name: crate::people::me(),
                    why: Some(tr!(t, "shell-connect-pin-why", name = quoted(t, &r.name))),
                    open_name: tr!(t, "shell-connect-accept"),
                    open: Rc::new(move |pin| {
                        if let Some(s) = weak.upgrade() {
                            s.check_pin(pin);
                        }
                    }),
                    back: Some(Rc::new(move || {
                        if let Some(s) = weak2.upgrade() {
                            s.decline();
                        }
                    })),
                    checking: false,
                    password_too: false,
                    redraw: Rc::new(move || {
                        if let Some(s) = weak3.upgrade() {
                            s.show();
                        }
                    }),
                    forgot: None,
                },
            );
            outer.append(&page);
        } else {
            let card = gtk4::Box::new(gtk4::Orientation::Vertical, gap * 2);
            card.add_css_class("ki-message");
            card.set_valign(gtk4::Align::Center);
            card.set_vexpand(true);
            card.set_accessible_role(gtk4::AccessibleRole::AlertDialog);
            let top = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 2);
            let dev = Dev {
                id: r.id.clone(),
                name: r.name.clone(),
                kind: r.kind.clone(),
                paired: false,
                connected: true,
                battery: None,
                signal: None,
            };
            let icon = ui.icon(dev.icon(), 8.0);
            ui.decorative(&icon);
            top.append(&icon);
            let title = ui.heading(&tr!(
                t,
                "shell-connect-pair-title",
                name = quoted(t, &r.name)
            ));
            title.set_css_classes(&["ki-message-title"]);
            title.set_xalign(0.0);
            title.set_wrap(true);
            top.append(&title);
            card.append(&top);
            let check = ui.paragraph(&tr!(t, "shell-connect-pair-check"));
            check.set_xalign(0.0);
            card.append(&check);
            card.append(&code_boxes(&ui, t, &r.code));
            let why = ui.paragraph(&tr!(t, "shell-connect-pair-why"));
            why.set_xalign(0.0);
            card.append(&why);
            let buttons = gtk4::Box::new(gtk4::Orientation::Horizontal, gap * 2);
            buttons.set_homogeneous(true);
            let decline = ui.button(&tr!(t, "shell-connect-decline"), false);
            let accept = ui.button(&tr!(t, "shell-connect-accept"), true);
            let weak = Rc::downgrade(self);
            decline.connect_clicked(move |_| {
                if let Some(s) = weak.upgrade() {
                    s.decline();
                }
            });
            let weak = Rc::downgrade(self);
            accept.connect_clicked(move |_| {
                if let Some(s) = weak.upgrade() {
                    s.accept_pressed();
                }
            });
            buttons.append(&decline);
            buttons.append(&accept);
            card.append(&buttons);
            let after = ui.paragraph(&tr!(t, "shell-connect-pair-after"));
            after.set_halign(gtk4::Align::Center);
            card.append(&after);
            outer.append(&card);
        }
        self.window.set_child(Some(&outer));
        self.window.present();
    }
}

/// The 8-character code in large boxes, read out one character at a time.
pub fn code_boxes(ui: &Ui, t: &Text, code: &str) -> gtk4::Box {
    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
    row.set_halign(gtk4::Align::Center);
    // The code reads left to right in every language, as on the other device.
    row.set_direction(gtk4::TextDirection::Ltr);
    let spelled: Vec<String> = code.chars().map(String::from).collect();
    ui.named(
        &row,
        &tr!(t, "shell-connect-code", code = spelled.join(" ")),
    );
    for ch in code.chars() {
        let l = gtk4::Label::new(Some(&ch.to_string()));
        l.add_css_class("ki-code-box");
        row.append(&l);
    }
    row
}

/// The screen's size in logical pixels, for a presenter's moves.
fn screen_size() -> (f64, f64) {
    gtk4::gdk::Display::default()
        .and_then(|d| d.monitors().item(0))
        .and_downcast::<gtk4::gdk::Monitor>()
        .map_or((1000.0, 1400.0), |m| {
            let g = m.geometry();
            (f64::from(g.width()), f64::from(g.height()))
        })
}

#[cfg(test)]
mod tests {
    #[test]
    fn phone_moves_and_page_keys() {
        use std::cell::Cell;
        let rest = Cell::new(0.0);
        assert_eq!(super::steps(&rest, 2.6, 1.0), 2);
        assert_eq!(super::steps(&rest, 0.5, 1.0), 1);
        assert!((rest.get() - 0.1).abs() < 1e-9);
        let rest = Cell::new(0.0);
        assert_eq!(super::steps(&rest, 7.0, 10.0), 0);
        assert_eq!(super::steps(&rest, 7.0, 10.0), 1);
        assert_eq!(super::steps(&rest, -1e9, 1.0), -10_000);
        assert_eq!(super::locked_page_key(106), Some(109));
        assert_eq!(super::locked_page_key(105), Some(104));
        assert_eq!(super::locked_page_key(28), None);
    }

    use super::*;

    #[test]
    fn devices_read_from_the_program() {
        let v = json!({"id": "a1", "name": "Pixel", "type": "phone", "paired": true,
                       "connected": true, "battery": {"charge": 64, "charging": true}});
        let d = Dev::from(&v).unwrap();
        assert_eq!(d.battery, Some((64, true)));
        assert_eq!(d.icon(), "device-mobile");
        let v = json!({"id": "a1", "name": "PC", "type": "desktop", "paired": false,
                       "connected": true, "battery": null});
        assert_eq!(Dev::from(&v).unwrap().battery, None);
        assert!(Dev::from(&json!({"id": "x"})).is_none());
    }

    #[test]
    fn names_for_others_are_plain() {
        let n = device_name();
        assert!(!n.is_empty() && n.chars().count() <= 32);
        assert!(
            n.chars()
                .all(|c| c.is_alphanumeric() || c == ' ' || c == '-')
        );
    }
}
