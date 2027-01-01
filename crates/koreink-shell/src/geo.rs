// SPDX-License-Identifier: MIT OR Apache-2.0
//! Where the device is, for the time zone's Set Automatically (docs/25, D138): one answer from
//! GeoClue, the standard location service, at city accuracy, then it stops. GeoClue's Wi-Fi
//! location sends the names of nearby networks to a location service (BeaconDB by default);
//! Settings says so beside the switch, which is off at first.
//!
//! `KOREINK_GEOCLUE_BUS=session` talks to a GeoClue on the session bus, for checks.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gtk4::gio;
use gtk4::glib::{self, Variant};
use gtk4::prelude::*;

const GEOCLUE: &str = "org.freedesktop.GeoClue2"; // text-check: not for people (a D-Bus name)
const MANAGER: &str = "/org/freedesktop/GeoClue2/Manager"; // text-check: not for people (a D-Bus path)
const MANAGER_IFACE: &str = "org.freedesktop.GeoClue2.Manager"; // text-check: not for people (a D-Bus name)
const CLIENT_IFACE: &str = "org.freedesktop.GeoClue2.Client"; // text-check: not for people (a D-Bus name)
const LOCATION_IFACE: &str = "org.freedesktop.GeoClue2.Location"; // text-check: not for people (a D-Bus name)
const PROPERTIES: &str = "org.freedesktop.DBus.Properties"; // text-check: not for people (a D-Bus name)
/// GeoClue's accuracy for a city.
const CITY: u32 = 4;
/// How long to wait for an answer.
const WAIT: Duration = Duration::from_secs(30);

/// Where the answer goes, once.
type Answer = Rc<RefCell<Option<Box<dyn FnOnce(Option<(f64, f64)>)>>>>;

fn call(
    conn: &gio::DBusConnection,
    path: &str,
    iface: &str,
    method: &str,
    args: Option<&Variant>,
) -> Option<Variant> {
    conn.call_sync(
        Some(GEOCLUE),
        path,
        iface,
        method,
        args,
        None,
        gio::DBusCallFlags::NONE,
        5000,
        gio::Cancellable::NONE,
    )
    .ok()
}

fn get(conn: &gio::DBusConnection, path: &str, name: &str) -> Option<f64> {
    let v = call(
        conn,
        path,
        PROPERTIES,
        "Get",
        Some(&(LOCATION_IFACE, name).to_variant()),
    )?;
    let (inner,): (Variant,) = v.get()?;
    inner.get::<f64>()
}

/// Ask once where the device is; `then` gets latitude and longitude, or `None` when GeoClue is
/// not there, says no, or has no answer in 30 seconds.
pub fn locate(then: impl FnOnce(Option<(f64, f64)>) + 'static) {
    let bus = match std::env::var("KOREINK_GEOCLUE_BUS").as_deref() {
        Ok("session") => gio::BusType::Session,
        _ => gio::BusType::System,
    };
    let Some(conn) = gio::bus_get_sync(bus, gio::Cancellable::NONE).ok() else {
        then(None);
        return;
    };
    let client = call(&conn, MANAGER, MANAGER_IFACE, "GetClient", None)
        .and_then(|v| v.get::<(glib::variant::ObjectPath,)>())
        .map(|(p,)| p.as_str().to_owned());
    let Some(client) = client else {
        then(None);
        return;
    };
    let set = |name: &str, value: Variant| {
        call(
            &conn,
            &client,
            PROPERTIES,
            "Set",
            Some(&(CLIENT_IFACE, name, value).to_variant()),
        )
    };
    let _ = set("DesktopId", crate::shell::SHELL_APP_ID.to_variant());
    let _ = set("RequestedAccuracyLevel", CITY.to_variant());
    let then: Answer = Rc::new(RefCell::new(Some(Box::new(then))));
    let sub: Rc<RefCell<Option<gio::SignalSubscription>>> = Rc::new(RefCell::new(None));
    let finish = {
        let then = then.clone();
        let sub = sub.clone();
        let conn = conn.clone();
        let client = client.clone();
        Rc::new(move |at: Option<(f64, f64)>| {
            sub.borrow_mut().take();
            let _ = call(&conn, &client, CLIENT_IFACE, "Stop", None);
            if let Some(f) = then.borrow_mut().take() {
                f(at);
            }
        })
    };
    let f = finish.clone();
    let c2 = conn.clone();
    let s = conn.subscribe_to_signal(
        Some(GEOCLUE),
        Some(CLIENT_IFACE),
        Some("LocationUpdated"), // text-check: not for people (a D-Bus signal)
        Some(&client),
        None,
        gio::DBusSignalFlags::NONE,
        move |sig| {
            let new = sig
                .parameters
                .get::<(glib::variant::ObjectPath, glib::variant::ObjectPath)>()
                .map(|(_, n)| n.as_str().to_owned());
            let at =
                new.and_then(|p| Some((get(&c2, &p, "Latitude")?, get(&c2, &p, "Longitude")?)));
            f(at);
        },
    );
    sub.replace(Some(s));
    if call(&conn, &client, CLIENT_IFACE, "Start", None).is_none() {
        finish(None);
        return;
    }
    glib::timeout_add_local_once(WAIT, move || finish(None));
}

/// True when GeoClue is running or can be started.
pub fn available() -> bool {
    let bus = match std::env::var("KOREINK_GEOCLUE_BUS").as_deref() {
        Ok("session") => gio::BusType::Session,
        _ => gio::BusType::System,
    };
    let Some(conn) = gio::bus_get_sync(bus, gio::Cancellable::NONE).ok() else {
        return false;
    };
    ["ListNames", "ListActivatableNames"].iter().any(|m| {
        conn.call_sync(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            m,
            None,
            None,
            gio::DBusCallFlags::NONE,
            3000,
            gio::Cancellable::NONE,
        )
        .ok()
        .and_then(|v| v.get::<(Vec<String>,)>())
        .is_some_and(|(names,)| names.iter().any(|n| n == GEOCLUE))
    })
}
