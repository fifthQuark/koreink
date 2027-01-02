// SPDX-License-Identifier: MIT OR Apache-2.0
//! A pretend NetworkManager on the session bus, with one Wi-Fi device and ten networks, enough for the list to go on to a second page at
//! larger sizes, for the
//! simulator and screenshots: run it, then start the shell with `KOREINK_NM_BUS=session`.
//! "Harbor Office" is saved and in use. Any password of 8 or more characters joins a network,
//! except "wrong-password".
#![forbid(unsafe_code)]
#![allow(clippy::expect_used, missing_docs)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gtk4::gio::prelude::*;
use gtk4::glib::Variant;
use gtk4::glib::variant::ObjectPath;
use gtk4::{gio, glib};

const XML: &str = r#"
<node>
  <interface name="org.freedesktop.NetworkManager">
    <method name="GetDevices"><arg type="ao" direction="out"/></method>
    <method name="ActivateConnection">
      <arg type="o" direction="in"/><arg type="o" direction="in"/><arg type="o" direction="in"/>
      <arg type="o" direction="out"/>
    </method>
    <method name="AddAndActivateConnection">
      <arg type="a{sa{sv}}" direction="in"/><arg type="o" direction="in"/><arg type="o" direction="in"/>
      <arg type="o" direction="out"/><arg type="o" direction="out"/>
    </method>
    <property name="WirelessEnabled" type="b" access="readwrite"/>
    <property name="Connectivity" type="u" access="read"/>
    <property name="ConnectivityCheckUri" type="s" access="read"/>
  </interface>
  <interface name="org.freedesktop.NetworkManager.Device">
    <method name="Disconnect"/>
    <property name="DeviceType" type="u" access="read"/>
    <property name="State" type="u" access="read"/>
  </interface>
  <interface name="org.freedesktop.NetworkManager.Device.Wireless">
    <method name="GetAllAccessPoints"><arg type="ao" direction="out"/></method>
    <method name="RequestScan"><arg type="a{sv}" direction="in"/></method>
    <property name="ActiveAccessPoint" type="o" access="read"/>
  </interface>
  <interface name="org.freedesktop.NetworkManager.AccessPoint">
    <property name="Ssid" type="ay" access="read"/>
    <property name="Strength" type="y" access="read"/>
    <property name="Flags" type="u" access="read"/>
    <property name="WpaFlags" type="u" access="read"/>
    <property name="RsnFlags" type="u" access="read"/>
  </interface>
  <interface name="org.freedesktop.NetworkManager.Settings">
    <method name="ListConnections"><arg type="ao" direction="out"/></method>
  </interface>
  <interface name="org.freedesktop.NetworkManager.Settings.Connection">
    <method name="GetSettings"><arg type="a{sa{sv}}" direction="out"/></method>
    <method name="GetSecrets">
      <arg type="s" direction="in"/><arg type="a{sa{sv}}" direction="out"/>
    </method>
    <method name="Update"><arg type="a{sa{sv}}" direction="in"/></method>
    <method name="Delete"/>
  </interface>
</node>"#;

const ROOT: &str = "/org/freedesktop/NetworkManager";
const DEVICE: &str = "/org/freedesktop/NetworkManager/Devices/1";
const SETTINGS: &str = "/org/freedesktop/NetworkManager/Settings";

struct Ap {
    ssid: &'static str,
    strength: u8,
    secured: bool,
}

const APS: [Ap; 10] = [
    Ap {
        ssid: "Harbor Office",
        strength: 82,
        secured: true,
    },
    Ap {
        ssid: "Lighthouse",
        strength: 61,
        secured: true,
    },
    Ap {
        ssid: "Quay Cafe",
        strength: 44,
        secured: false,
    },
    Ap {
        ssid: "Ferry Guest",
        strength: 23,
        secured: true,
    },
    Ap {
        ssid: "Pier Library",
        strength: 20,
        secured: true,
    },
    Ap {
        ssid: "Boathouse",
        strength: 18,
        secured: false,
    },
    Ap {
        ssid: "Dune Cottage",
        strength: 15,
        secured: true,
    },
    Ap {
        ssid: "Tide Pool",
        strength: 12,
        secured: true,
    },
    Ap {
        ssid: "Gull Point",
        strength: 9,
        secured: false,
    },
    Ap {
        ssid: "Signal Tower",
        strength: 6,
        secured: true,
    },
];

#[derive(Default)]
struct Fake {
    enabled: bool,
    /// Saved connections: number to network.
    saved: HashMap<u32, usize>,
    next: u32,
    active: Option<usize>,
    /// Saved connections the device does not join by itself.
    manual: std::collections::HashSet<u32>,
    /// NetworkManager's connectivity: 4 is the internet, 2 a sign-in page.
    connectivity: u32,
}

fn ap_path(i: usize) -> String {
    format!("{ROOT}/AccessPoint/{}", i + 1)
}

fn conn_path(n: u32) -> String {
    format!("{SETTINGS}/{n}")
}

fn op(p: &str) -> ObjectPath {
    ObjectPath::try_from(p.to_owned())
        .unwrap_or_else(|_| ObjectPath::try_from("/".to_owned()).expect("root"))
}

fn ap_index(p: &str) -> Option<usize> {
    p.strip_prefix(&format!("{ROOT}/AccessPoint/"))?
        .parse::<usize>()
        .ok()?
        .checked_sub(1)
        .filter(|i| *i < APS.len())
}

fn main() {
    let state = Rc::new(RefCell::new(Fake {
        enabled: true,
        next: 2,
        connectivity: 4,
        ..Fake::default()
    }));
    // FAKE_NM_PORTAL=2: in use is the third network, which shows a sign-in page first;
    // FAKE_NM_ONLINE_AFTER=20: and lets us through after 20 seconds.
    let portal = std::env::var("FAKE_NM_PORTAL")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|i| *i < APS.len());
    if std::env::var("FAKE_NM_CONNECTED").as_deref() != Ok("0") {
        let mut s = state.borrow_mut();
        s.saved.insert(1, 0);
        s.active = Some(0);
    }
    if let Some(i) = portal {
        let mut s = state.borrow_mut();
        s.saved.insert(1, i);
        s.active = Some(i);
        s.connectivity = 2;
    }
    let node = gio::DBusNodeInfo::for_xml(XML).expect("introspection");
    let conn =
        gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).expect("session bus");
    let iface = |n: &str| node.lookup_interface(n).expect("interface");
    let mut ids = Vec::new();
    let reg = |path: &str, name: &str, ids: &mut Vec<gio::RegistrationId>| {
        let s = state.clone();
        let s2 = state.clone();
        let s3 = state.clone();
        let id = conn
            .register_object(path, &iface(name))
            .method_call(move |c, _, path, iface, method, args, inv| {
                let reply = handle(&s, &c, path, iface.unwrap_or(""), method, &args);
                inv.return_value(reply.as_ref());
            })
            .property(move |_, _, path, iface, prop| property(&s2.borrow(), path, iface, prop))
            .set_property(move |_, _, _, _, prop, value| {
                if prop == "WirelessEnabled" {
                    let on = value.get::<bool>().unwrap_or(true);
                    let mut s = s3.borrow_mut();
                    s.enabled = on;
                    if !on {
                        s.active = None;
                    }
                    true
                } else {
                    false
                }
            })
            .build()
            .expect("register");
        ids.push(id);
    };
    reg(ROOT, "org.freedesktop.NetworkManager", &mut ids);
    reg(DEVICE, "org.freedesktop.NetworkManager.Device", &mut ids);
    reg(
        DEVICE,
        "org.freedesktop.NetworkManager.Device.Wireless",
        &mut ids,
    );
    for i in 0..APS.len() {
        reg(
            &ap_path(i),
            "org.freedesktop.NetworkManager.AccessPoint",
            &mut ids,
        );
    }
    reg(
        SETTINGS,
        "org.freedesktop.NetworkManager.Settings",
        &mut ids,
    );
    for n in 1..20 {
        reg(
            &conn_path(n),
            "org.freedesktop.NetworkManager.Settings.Connection",
            &mut ids,
        );
    }
    let _owner = gio::bus_own_name_on_connection(
        &conn,
        "org.freedesktop.NetworkManager",
        gio::BusNameOwnerFlags::NONE,
        |_, _| {},
        |_, _| {},
    );
    if let Some(secs) = std::env::var("FAKE_NM_ONLINE_AFTER")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
    {
        let s = state.clone();
        let c = conn.clone();
        glib::timeout_add_seconds_local_once(secs, move || {
            s.borrow_mut().connectivity = 4;
            let changed: HashMap<String, Variant> =
                HashMap::from([("Connectivity".to_owned(), 4_u32.to_variant())]);
            let _ = c.emit_signal(
                None,
                ROOT,
                "org.freedesktop.DBus.Properties",
                "PropertiesChanged",
                Some(
                    &(
                        "org.freedesktop.NetworkManager",
                        changed,
                        Vec::<String>::new(),
                    )
                        .to_variant(),
                ),
            );
        });
    }
    glib::MainLoop::new(None, false).run();
}

fn handle(
    s: &Rc<RefCell<Fake>>,
    _c: &gio::DBusConnection,
    path: &str,
    _iface: &str,
    method: &str,
    args: &Variant,
) -> Option<Variant> {
    let mut f = s.borrow_mut();
    match method {
        "GetDevices" => Some((vec![op(DEVICE)],).to_variant()),
        "GetAllAccessPoints" => {
            let aps: Vec<ObjectPath> = if f.enabled {
                (0..APS.len()).map(|i| op(&ap_path(i))).collect()
            } else {
                Vec::new()
            };
            Some((aps,).to_variant())
        }
        "RequestScan" => None,
        "ListConnections" => {
            let mut c: Vec<u32> = f.saved.keys().copied().collect();
            c.sort_unstable();
            Some((c.into_iter().map(|n| op(&conn_path(n))).collect::<Vec<_>>(),).to_variant())
        }
        "GetSettings" => {
            let n = path.rsplit('/').next()?.parse::<u32>().ok()?;
            let ap = *f.saved.get(&n)?;
            let mut wifi: HashMap<String, Variant> = HashMap::new();
            wifi.insert("ssid".into(), APS[ap].ssid.as_bytes().to_vec().to_variant());
            let mut all: HashMap<String, HashMap<String, Variant>> = HashMap::new();
            all.insert("802-11-wireless".into(), wifi);
            let mut c: HashMap<String, Variant> = HashMap::new();
            c.insert("autoconnect".into(), (!f.manual.contains(&n)).to_variant());
            all.insert("connection".into(), c);
            Some((all,).to_variant())
        }
        "GetSecrets" => {
            let all: HashMap<String, HashMap<String, Variant>> = HashMap::new();
            Some((all,).to_variant())
        }
        "Update" => {
            let n = path.rsplit('/').next()?.parse::<u32>().ok()?;
            let (settings,): (HashMap<String, HashMap<String, Variant>>,) = args.get()?;
            let auto = settings
                .get("connection")
                .and_then(|c| c.get("autoconnect"))
                .and_then(|v| v.get::<bool>())
                .unwrap_or(true);
            if auto {
                f.manual.remove(&n);
            } else {
                f.manual.insert(n);
            }
            None
        }
        "Disconnect" => {
            f.active = None;
            None
        }
        "Delete" => {
            let n = path.rsplit('/').next()?.parse::<u32>().ok()?;
            if let Some(ap) = f.saved.remove(&n)
                && f.active == Some(ap)
            {
                f.active = None;
            }
            None
        }
        "ActivateConnection" => {
            let (_, _, ap): (ObjectPath, ObjectPath, ObjectPath) = args.get()?;
            f.active = ap_index(ap.as_str());
            Some((op("/org/freedesktop/NetworkManager/ActiveConnection/1"),).to_variant())
        }
        "AddAndActivateConnection" => {
            let (settings, _, ap): (
                HashMap<String, HashMap<String, Variant>>,
                ObjectPath,
                ObjectPath,
            ) = args.get()?;
            let i = ap_index(ap.as_str())?;
            let psk = settings
                .get("802-11-wireless-security")
                .and_then(|s| s.get("psk"))
                .and_then(|v| v.get::<String>());
            let ok = !APS[i].secured || psk.is_some_and(|p| p.len() >= 8 && p != "wrong-password");
            let n = f.next;
            f.next += 1;
            f.saved.insert(n, i);
            f.active = ok.then_some(i);
            Some(
                (
                    op(&conn_path(n)),
                    op("/org/freedesktop/NetworkManager/ActiveConnection/1"),
                )
                    .to_variant(),
            )
        }
        _ => None,
    }
}

fn property(f: &Fake, path: &str, _iface: &str, prop: &str) -> Variant {
    match prop {
        "WirelessEnabled" => f.enabled.to_variant(),
        "Connectivity" => f.connectivity.to_variant(),
        "ConnectivityCheckUri" => "http://check.example/".to_variant(),
        "DeviceType" => 2_u32.to_variant(),
        "State" => {
            let s: u32 = match (f.enabled, f.active) {
                (false, _) => 20,
                (true, None) => 30,
                (true, Some(_)) => 100,
            };
            s.to_variant()
        }
        "ActiveAccessPoint" => op(&f.active.map_or_else(|| "/".to_owned(), ap_path)).to_variant(),
        _ => {
            let Some(i) = ap_index(path) else {
                return 0_u32.to_variant();
            };
            let ap = &APS[i];
            match prop {
                "Ssid" => ap.ssid.as_bytes().to_vec().to_variant(),
                "Strength" => ap.strength.to_variant(),
                "Flags" => u32::from(ap.secured).to_variant(),
                "RsnFlags" => (if ap.secured { 0x188_u32 } else { 0 }).to_variant(),
                _ => 0_u32.to_variant(),
            }
        }
    }
}
