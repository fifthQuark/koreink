// SPDX-License-Identifier: MIT OR Apache-2.0
//! A pretend GeoClue on the session bus, for the simulator and pictures: run it, then start the
//! shell with `KOREINK_GEOCLUE_BUS=session`. Every client is told it is in Lisbon, or at
//! `FAKE_GEO_LAT` and `FAKE_GEO_LON`, a second after it starts.
#![forbid(unsafe_code)]
#![allow(clippy::expect_used, missing_docs)]

use gtk4::gio::prelude::*;
use gtk4::glib::Variant;
use gtk4::glib::variant::ObjectPath;
use gtk4::{gio, glib};

const XML: &str = r#"<node>
  <interface name="org.freedesktop.GeoClue2.Manager">
    <method name="GetClient"><arg type="o" direction="out"/></method>
  </interface>
  <interface name="org.freedesktop.GeoClue2.Client">
    <method name="Start"/>
    <method name="Stop"/>
    <property name="DesktopId" type="s" access="readwrite"/>
    <property name="RequestedAccuracyLevel" type="u" access="readwrite"/>
    <signal name="LocationUpdated"><arg type="o"/><arg type="o"/></signal>
  </interface>
  <interface name="org.freedesktop.GeoClue2.Location">
    <property name="Latitude" type="d" access="read"/>
    <property name="Longitude" type="d" access="read"/>
  </interface>
</node>"#;

const MANAGER: &str = "/org/freedesktop/GeoClue2/Manager";
const CLIENT: &str = "/org/freedesktop/GeoClue2/Client/1";
const LOCATION: &str = "/org/freedesktop/GeoClue2/Location/1";

fn main() {
    let lat: f64 = std::env::var("FAKE_GEO_LAT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(38.72);
    let lon: f64 = std::env::var("FAKE_GEO_LON")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(-9.14);
    let node = gio::DBusNodeInfo::for_xml(XML).expect("introspection");
    let conn =
        gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).expect("session bus");
    let iface = |n: &str| node.lookup_interface(n).expect("interface");
    let mut ids = Vec::new();
    ids.push(
        conn.register_object(MANAGER, &iface("org.freedesktop.GeoClue2.Manager"))
            .method_call(|_, _, _, _, _, _, inv| {
                let p = ObjectPath::try_from(CLIENT.to_owned()).expect("path");
                inv.return_value(Some(&(p,).to_variant()));
            })
            .build()
            .expect("register"),
    );
    ids.push(
        conn.register_object(CLIENT, &iface("org.freedesktop.GeoClue2.Client"))
            .method_call(|c, _, _, _, method, _, inv| {
                inv.return_value(None);
                if method == "Start" {
                    glib::timeout_add_seconds_local_once(1, move || {
                        let old = ObjectPath::try_from("/".to_owned()).expect("path");
                        let new = ObjectPath::try_from(LOCATION.to_owned()).expect("path");
                        let _ = c.emit_signal(
                            None,
                            CLIENT,
                            "org.freedesktop.GeoClue2.Client",
                            "LocationUpdated",
                            Some(&(old, new).to_variant()),
                        );
                    });
                }
            })
            .property(|_, _, _, _, _| "".to_variant())
            .set_property(|_, _, _, _, _, _| true)
            .build()
            .expect("register"),
    );
    ids.push(
        conn.register_object(LOCATION, &iface("org.freedesktop.GeoClue2.Location"))
            .property(move |_, _, _, _, prop| -> Variant {
                if prop == "Latitude" {
                    lat.to_variant()
                } else {
                    lon.to_variant()
                }
            })
            .build()
            .expect("register"),
    );
    let _owner = gio::bus_own_name_on_connection(
        &conn,
        "org.freedesktop.GeoClue2",
        gio::BusNameOwnerFlags::NONE,
        |_, _| {},
        |_, _| {},
    );
    glib::MainLoop::new(None, false).run();
}
