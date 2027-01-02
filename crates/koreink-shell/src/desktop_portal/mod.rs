// SPDX-License-Identifier: MIT OR Apache-2.0
//! Kore Ink's backend for the freedesktop portals (docs/26): `org.freedesktop.impl.portal.desktop.koreink`.
//! `xdg-desktop-portal` passes apps' requests here, as `koreink-portals.conf` says: Settings,
//! FileChooser, AppChooser, Screenshot, Inhibit and Access. GTK's backend answers the rest.
//!
//! **Its own thread.** GTK asks the settings portal while it starts, and waits for the answer;
//! the portal then asks this backend. So the backend runs on a thread of its own, with its own
//! bus connection and main loop, and answers Settings there at once. Requests that need a page
//! (a file, a screenshot, a question) go to the shell's main thread by number; the main thread
//! answers with [`reply`], and the worker returns the answer to the portal.
//!
//! The name is taken before GTK starts ([`claim`]), so the portal finds Kore Ink the first time
//! any program asks. Nothing else runs: the thread waits for calls.

pub mod settings;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};

use gtk4::gio::{self, prelude::SettingsExt};
use gtk4::glib::{self, Variant, prelude::ToVariant};

/// The backend's name on the session bus.
pub const NAME: &str = "org.freedesktop.impl.portal.desktop.koreink";
/// Where the portal looks for every backend interface.
const PATH: &str = "/org/freedesktop/portal/desktop";

const XML: &str = r#"<node>
  <interface name="org.freedesktop.impl.portal.Settings">
    <method name="ReadAll"><arg type="as" name="namespaces" direction="in"/><arg type="a{sa{sv}}" name="value" direction="out"/></method>
    <method name="Read"><arg type="s" name="namespace" direction="in"/><arg type="s" name="key" direction="in"/><arg type="v" name="value" direction="out"/></method>
    <signal name="SettingChanged"><arg type="s" name="namespace"/><arg type="s" name="key"/><arg type="v" name="value"/></signal>
    <property name="version" type="u" access="read"/>
  </interface>
  <interface name="org.freedesktop.impl.portal.FileChooser">
    <method name="OpenFile"><arg type="o" name="handle" direction="in"/><arg type="s" name="app_id" direction="in"/><arg type="s" name="parent_window" direction="in"/><arg type="s" name="title" direction="in"/><arg type="a{sv}" name="options" direction="in"/><arg type="u" name="response" direction="out"/><arg type="a{sv}" name="results" direction="out"/></method>
    <method name="SaveFile"><arg type="o" name="handle" direction="in"/><arg type="s" name="app_id" direction="in"/><arg type="s" name="parent_window" direction="in"/><arg type="s" name="title" direction="in"/><arg type="a{sv}" name="options" direction="in"/><arg type="u" name="response" direction="out"/><arg type="a{sv}" name="results" direction="out"/></method>
    <method name="SaveFiles"><arg type="o" name="handle" direction="in"/><arg type="s" name="app_id" direction="in"/><arg type="s" name="parent_window" direction="in"/><arg type="s" name="title" direction="in"/><arg type="a{sv}" name="options" direction="in"/><arg type="u" name="response" direction="out"/><arg type="a{sv}" name="results" direction="out"/></method>
    <property name="version" type="u" access="read"/>
  </interface>
  <interface name="org.freedesktop.impl.portal.AppChooser">
    <method name="ChooseApplication"><arg type="o" name="handle" direction="in"/><arg type="s" name="app_id" direction="in"/><arg type="s" name="parent_window" direction="in"/><arg type="as" name="choices" direction="in"/><arg type="a{sv}" name="options" direction="in"/><arg type="u" name="response" direction="out"/><arg type="a{sv}" name="results" direction="out"/></method>
    <method name="UpdateChoices"><arg type="o" name="handle" direction="in"/><arg type="as" name="choices" direction="in"/></method>
    <property name="version" type="u" access="read"/>
  </interface>
  <interface name="org.freedesktop.impl.portal.Screenshot">
    <method name="Screenshot"><arg type="o" name="handle" direction="in"/><arg type="s" name="app_id" direction="in"/><arg type="s" name="parent_window" direction="in"/><arg type="a{sv}" name="options" direction="in"/><arg type="u" name="response" direction="out"/><arg type="a{sv}" name="results" direction="out"/></method>
    <method name="PickColor"><arg type="o" name="handle" direction="in"/><arg type="s" name="app_id" direction="in"/><arg type="s" name="parent_window" direction="in"/><arg type="a{sv}" name="options" direction="in"/><arg type="u" name="response" direction="out"/><arg type="a{sv}" name="results" direction="out"/></method>
    <property name="version" type="u" access="read"/>
  </interface>
  <interface name="org.freedesktop.impl.portal.Access">
    <method name="AccessDialog"><arg type="o" name="handle" direction="in"/><arg type="s" name="app_id" direction="in"/><arg type="s" name="parent_window" direction="in"/><arg type="s" name="title" direction="in"/><arg type="s" name="subtitle" direction="in"/><arg type="s" name="body" direction="in"/><arg type="a{sv}" name="options" direction="in"/><arg type="u" name="response" direction="out"/><arg type="a{sv}" name="results" direction="out"/></method>
  </interface>
  <interface name="org.freedesktop.impl.portal.Inhibit">
    <method name="Inhibit"><arg type="o" name="handle" direction="in"/><arg type="s" name="app_id" direction="in"/><arg type="s" name="window" direction="in"/><arg type="u" name="flags" direction="in"/><arg type="a{sv}" name="options" direction="in"/></method>
    <method name="CreateMonitor"><arg type="o" name="handle" direction="in"/><arg type="o" name="session_handle" direction="in"/><arg type="s" name="app_id" direction="in"/><arg type="s" name="window" direction="in"/><arg type="u" name="response" direction="out"/></method>
    <method name="QueryEndResponse"><arg type="o" name="session_handle" direction="in"/></method>
    <signal name="StateChanged"><arg type="o" name="session_handle"/><arg type="a{sv}" name="state"/></signal>
  </interface>
</node>"#;

const REQUEST_XML: &str = r#"<node>
  <interface name="org.freedesktop.impl.portal.Request">
    <method name="Close"/>
  </interface>
</node>"#;

const SETTINGS: &str = "org.freedesktop.impl.portal.Settings"; // text-check: not for people (D-Bus name)
/// The interfaces that make pages, in [`XML`].
const INTERFACES: [&str; 6] = [
    SETTINGS,
    "org.freedesktop.impl.portal.FileChooser",
    "org.freedesktop.impl.portal.AppChooser",
    "org.freedesktop.impl.portal.Screenshot",
    "org.freedesktop.impl.portal.Access",
    "org.freedesktop.impl.portal.Inhibit",
];

/// The portal's answers: done, cancelled by the person, or ended another way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Response {
    /// Done.
    Done = 0,
    /// The person cancelled.
    Cancelled = 1,
    /// Not possible, or ended another way.
    Other = 2,
}

/// A request for the main thread.
#[derive(Debug, Clone)]
pub struct Call {
    /// Its number, for [`reply`].
    pub id: u64,
    /// The interface's last part, such as `FileChooser`.
    pub interface: String,
    /// The method, such as `OpenFile`, or `Close` when the app gave up on request `id`.
    pub method: String,
    /// The request's object, which an app can close.
    pub handle: String,
    /// The calling app's id, empty when the portal could not tell.
    pub app_id: String,
    /// The method's arguments, as sent.
    pub params: Variant,
}

/// The worker's side: its main loop and the look apps are told.
struct Worker {
    context: glib::MainContext,
    look: Mutex<settings::Look>,
}

static WORKER: OnceLock<Arc<Worker>> = OnceLock::new();

thread_local! {
    /// On the main thread: what handles calls, once the shell is up.
    static HANDLER: RefCell<Option<Rc<dyn Fn(Call)>>> = const { RefCell::new(None) };
    /// On the worker thread: calls waiting for the main thread's answer.
    static PENDING: RefCell<HashMap<u64, Waiting>> = RefCell::new(HashMap::new());
    /// On the worker thread: the bus connection.
    static CONN: RefCell<Option<gio::DBusConnection>> = const { RefCell::new(None) };
}

/// One call waiting: how to answer it, and its request object.
struct Waiting {
    inv: Option<gio::DBusMethodInvocation>,
    handle: String,
    object: Option<gio::RegistrationId>,
}

/// Start the backend and take its name, waiting up to two seconds for the bus to say so.
/// `look` is what apps are told until the shell says more. Without a session bus, nothing runs.
pub fn claim(look: settings::Look) {
    if WORKER.get().is_some() {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel::<bool>();
    let spawned = std::thread::Builder::new()
        .name("koreink-portal".to_owned()) // text-check: not for people (a thread name)
        .spawn(move || {
            let context = glib::MainContext::new();
            let worker = Arc::new(Worker {
                context: context.clone(),
                look: Mutex::new(look),
            });
            let _ = context.with_thread_default(|| {
                let ok = serve(&worker, tx.clone());
                if !ok {
                    let _ = tx.send(false);
                    return;
                }
                let _ = WORKER.set(Arc::clone(&worker));
                glib::MainLoop::new(Some(&context), false).run();
            });
        });
    if spawned.is_ok() {
        let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
    }
}

/// Connect, offer the interfaces and ask for the name. Told true once the name is ours.
fn serve(worker: &Arc<Worker>, tx: std::sync::mpsc::Sender<bool>) -> bool {
    let Ok(address) = gio::dbus_address_get_for_bus_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return false;
    };
    let Ok(conn) = gio::DBusConnection::for_address_sync(
        &address,
        gio::DBusConnectionFlags::AUTHENTICATION_CLIENT | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
        None,
        gio::Cancellable::NONE,
    ) else {
        return false;
    };
    let Ok(node) = gio::DBusNodeInfo::for_xml(XML) else {
        return false;
    };
    for name in INTERFACES {
        let Some(iface) = node.lookup_interface(name) else {
            return false;
        };
        let w = Arc::clone(worker);
        let registered = conn
            .register_object(PATH, &iface)
            .method_call(move |conn, _sender, _path, iface, method, params, inv| {
                call(&w, &conn, iface.unwrap_or_default(), method, params, inv);
            })
            .property(|_, _, _, iface, _| version(iface).to_variant())
            .build();
        if registered.is_err() {
            return false;
        }
    }
    CONN.with(|c| c.replace(Some(conn.clone())));
    let tx2 = tx.clone();
    // Kept for as long as the thread runs, which is as long as the shell does.
    let owner = gio::bus_own_name_on_connection(
        &conn,
        NAME,
        gio::BusNameOwnerFlags::REPLACE | gio::BusNameOwnerFlags::ALLOW_REPLACEMENT,
        move |_, _| {
            let _ = tx.send(true);
        },
        move |_, _| {
            let _ = tx2.send(false);
        },
    );
    std::mem::forget(owner);
    true
}

/// The interface's version, as the portal asks.
fn version(iface: &str) -> u32 {
    match iface {
        SETTINGS | "org.freedesktop.impl.portal.Screenshot" => 2, // text-check: not for people (D-Bus name)
        "org.freedesktop.impl.portal.FileChooser" => 4, // text-check: not for people (D-Bus name)
        _ => 1,
    }
}

static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// A call arriving on the worker thread.
fn call(
    worker: &Arc<Worker>,
    conn: &gio::DBusConnection,
    iface: &str,
    method: &str,
    params: Variant,
    inv: gio::DBusMethodInvocation,
) {
    if iface == SETTINGS {
        let look = worker.look.lock().map(|l| l.clone()).unwrap_or_default();
        match method {
            "ReadAll" => {
                let patterns = params.get::<(Vec<String>,)>().map(|p| p.0).unwrap_or_default();
                let all = settings::read_all(&look, &patterns);
                inv.return_value(Some(&Variant::tuple_from_iter([all])));
            }
            "Read" => {
                let Some((ns, key)) = params.get::<(String, String)>() else {
                    invalid(inv);
                    return;
                };
                match settings::read(&look, &ns, &key) {
                    Some(v) => inv.return_value(Some(&Variant::tuple_from_iter([Variant::from_variant(&v)]))),
                    None => inv.return_dbus_error(
                        "org.freedesktop.portal.Error.NotFound",
                        "not found", // text-check: not for people (a D-Bus error)
                    ),
                }
            }
            _ => invalid(inv),
        }
        return;
    }
    let short = iface.rsplit('.').next().unwrap_or_default().to_owned();
    // Every other method starts with the request's object path, then the app's id.
    let handle = params
        .try_child_value(0)
        .and_then(|v| v.str().map(str::to_owned))
        .unwrap_or_default();
    let app_id = match method {
        "CreateMonitor" => params.try_child_value(2),
        _ => params.try_child_value(1),
    }
    .and_then(|v| v.str().map(str::to_owned))
    .unwrap_or_default();
    match (short.as_str(), method) {
        ("Inhibit", "CreateMonitor") => {
            // Kore Ink has no log-out question to tell about.
            inv.return_value(Some(&(Response::Other as u32,).to_variant()));
            return;
        }
        ("Inhibit", "QueryEndResponse") | ("AppChooser", "UpdateChoices") => {
            inv.return_value(None);
            return;
        }
        _ => {}
    }
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let object = request_object(conn, &handle, id);
    // Inhibit has no answer: it lasts until its request object is closed.
    let inv = if short == "Inhibit" {
        inv.return_value(None);
        None
    } else {
        Some(inv)
    };
    PENDING.with(|p| {
        p.borrow_mut().insert(
            id,
            Waiting {
                inv,
                handle: handle.clone(),
                object,
            },
        );
    });
    to_main(Call {
        id,
        interface: short,
        method: method.to_owned(),
        handle,
        app_id,
        params,
    });
}

/// The request's object, which the portal closes when the app gives up.
fn request_object(conn: &gio::DBusConnection, handle: &str, id: u64) -> Option<gio::RegistrationId> {
    if !Variant::is_object_path(handle) {
        return None;
    }
    let node = gio::DBusNodeInfo::for_xml(REQUEST_XML).ok()?;
    let iface = node.lookup_interface("org.freedesktop.impl.portal.Request")?; // text-check: not for people (D-Bus name)
    conn.register_object(handle, &iface)
        .method_call(move |_, _, _, _, _, _, inv| {
            inv.return_value(None);
            closed(id);
        })
        .build()
        .ok()
}

/// The app closed request `id`: answer it as ended and tell the main thread.
fn closed(id: u64) {
    let w = PENDING.with(|p| p.borrow_mut().remove(&id));
    let Some(w) = w else { return };
    let handle = w.handle.clone();
    finish(w, Response::Other, None);
    to_main(Call {
        id,
        interface: String::new(),
        method: "Close".to_owned(), // text-check: not for people (D-Bus method)
        handle,
        app_id: String::new(),
        params: ().to_variant(),
    });
}

/// Answer a waiting call and take its request object away.
fn finish(w: Waiting, r: Response, results: Option<Variant>) {
    if let Some(inv) = w.inv {
        let results = results.unwrap_or_else(|| glib::VariantDict::new(None).end());
        inv.return_value(Some(&Variant::tuple_from_iter([(r as u32).to_variant(), results])));
    }
    if let Some(object) = w.object {
        CONN.with(|c| {
            if let Some(conn) = c.borrow().as_ref() {
                let _ = conn.unregister_object(object);
            }
        });
    }
}

fn invalid(inv: gio::DBusMethodInvocation) {
    inv.return_dbus_error(
        "org.freedesktop.DBus.Error.InvalidArgs",
        "bad arguments", // text-check: not for people (a D-Bus error)
    );
}

/// Hand a call to the main thread; ended at once when the shell has no handler yet.
fn to_main(call: Call) {
    let main = glib::MainContext::default();
    // Variants are plain data, safe to send; the handler lives on the main thread.
    let id = call.id;
    let interface = call.interface;
    let method = call.method;
    let handle = call.handle;
    let app_id = call.app_id;
    let params = call.params;
    main.invoke(move || {
        let call = Call {
            id,
            interface,
            method,
            handle,
            app_id,
            params,
        };
        let h = HANDLER.with(|h| h.borrow().clone());
        match h {
            Some(h) => h(call),
            None if call.method != "Close" => reply(call.id, Response::Other, None),
            None => {}
        }
    });
}

/// On the main thread: handle calls from now on.
pub fn on_call(f: Rc<dyn Fn(Call)>) {
    HANDLER.with(|h| h.replace(Some(f)));
}

/// On the main thread: answer request `id`. An Inhibit request is released instead.
pub fn reply(id: u64, r: Response, results: Option<Variant>) {
    let Some(worker) = WORKER.get() else { return };
    worker.context.invoke(move || {
        let w = PENDING.with(|p| p.borrow_mut().remove(&id));
        if let Some(w) = w {
            finish(w, r, results);
        }
    });
}

/// On the main thread: what apps are told changed. Tells apps that listen, key by key.
pub fn publish(look: settings::Look) {
    let Some(worker) = WORKER.get() else { return };
    let changed = match worker.look.lock() {
        Ok(mut l) => {
            let c = settings::changes(&l, &look);
            *l = look.clone();
            c
        }
        Err(_) => return,
    };
    write_gsettings(&look);
    if changed.is_empty() {
        return;
    }
    let pairs: Vec<(String, String, Variant)> = changed
        .into_iter()
        .map(|(ns, k, v)| (ns.to_owned(), k.to_owned(), v.variant()))
        .collect();
    worker.context.invoke(move || {
        CONN.with(|c| {
            let Some(conn) = c.borrow().clone() else { return };
            for (ns, k, v) in &pairs {
                let args = Variant::tuple_from_iter([ns.to_variant(), k.to_variant(), Variant::from_variant(v)]);
                let _ = conn.emit_signal(None, PATH, SETTINGS, "SettingChanged", Some(&args));
            }
        });
    });
}

/// The same values into GSettings, for apps that read it directly, when the schema is there.
fn write_gsettings(look: &settings::Look) {
    let Some(source) = gio::SettingsSchemaSource::default() else {
        return;
    };
    let Some(schema) = source.lookup(settings::INTERFACE, true) else {
        return;
    };
    let s = gio::Settings::new(settings::INTERFACE);
    for ((key, ns), v) in settings::values(look) {
        if ns != settings::INTERFACE || !schema.has_key(key) {
            continue;
        }
        let value = v.variant();
        if schema.key(key).value_type() == value.type_() && s.value(key) != value {
            let _ = s.set_value(key, &value);
        }
    }
}

/// An `a{sv}` of options, for reading.
pub fn options(params: &Variant, at: usize) -> glib::VariantDict {
    glib::VariantDict::new(params.try_child_value(at).as_ref())
}

/// Builds an `a{sv}` answer.
pub fn results(pairs: &[(&str, Variant)]) -> Variant {
    let d = glib::VariantDict::new(None);
    for (k, v) in pairs {
        d.insert_value(k, v);
    }
    d.end()
}

/// True once the backend is running, so pages may wait on it.
pub fn running() -> bool {
    WORKER.get().is_some()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
    use super::*;

    #[test]
    fn the_interfaces_are_well_formed() {
        let node = gio::DBusNodeInfo::for_xml(XML).unwrap();
        for i in INTERFACES {
            assert!(node.lookup_interface(i).is_some(), "{i}");
        }
        assert!(gio::DBusNodeInfo::for_xml(REQUEST_XML).is_ok());
    }

    #[test]
    fn answers_are_built_as_the_portal_reads_them() {
        let r = results(&[("uris", vec!["file:///a".to_owned()].to_variant())]);
        assert_eq!(r.type_().as_str(), "a{sv}");
        let d = glib::VariantDict::new(Some(&r));
        assert_eq!(d.lookup::<Vec<String>>("uris").unwrap().unwrap(), ["file:///a"]);
    }
}
