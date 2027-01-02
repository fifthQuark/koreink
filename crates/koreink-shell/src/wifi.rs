// SPDX-License-Identifier: MIT OR Apache-2.0
//! Wi-Fi through NetworkManager's D-Bus interface (CLAUDE.md: standard system services only).
//! The shell turns Wi-Fi on and off, lists networks, joins one with its password and forgets a
//! saved one; NetworkManager keeps the passwords and joins saved networks by itself.
//!
//! `KOREINK_NM_BUS=session` talks to a NetworkManager on the session bus, such as the
//! `fake_network_manager` example, so the simulator and checks need no real one.

use std::collections::HashMap;

use gtk4::gio;
use gtk4::glib::{self, Variant};
use gtk4::prelude::*;

const NM: &str = "org.freedesktop.NetworkManager"; // text-check: not for people (a D-Bus name)
const NM_PATH: &str = "/org/freedesktop/NetworkManager"; // text-check: not for people (a D-Bus path)
const DEVICE: &str = "org.freedesktop.NetworkManager.Device"; // text-check: not for people (a D-Bus name)
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless"; // text-check: not for people (a D-Bus name)
const AP: &str = "org.freedesktop.NetworkManager.AccessPoint"; // text-check: not for people (a D-Bus name)
const SETTINGS: &str = "org.freedesktop.NetworkManager.Settings"; // text-check: not for people (a D-Bus name)
const SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings"; // text-check: not for people (a D-Bus path)
const CONNECTION: &str = "org.freedesktop.NetworkManager.Settings.Connection"; // text-check: not for people (a D-Bus name)
const PROPERTIES: &str = "org.freedesktop.DBus.Properties"; // text-check: not for people (a D-Bus name)

/// NetworkManager's device type for Wi-Fi.
const TYPE_WIFI: u32 = 2;
/// NetworkManager's device state when connected.
const STATE_ACTIVATED: u32 = 100;
/// How long a call may take, in milliseconds. NetworkManager answers at once.
const TIMEOUT_MS: i32 = 3000;

/// What NetworkManager last found out about reaching the internet (its `Connectivity`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Connectivity {
    /// Not checked, or checks are turned off.
    Unknown,
    /// No network.
    None,
    /// The network shows its own sign-in page before it lets anything through.
    Portal,
    /// A network, but not the internet.
    Limited,
    /// The internet.
    Full,
}

impl Connectivity {
    /// From NetworkManager's number.
    pub fn from_nm(n: u32) -> Connectivity {
        match n {
            1 => Connectivity::None,
            2 => Connectivity::Portal,
            3 => Connectivity::Limited,
            4 => Connectivity::Full,
            _ => Connectivity::Unknown,
        }
    }
}

/// One network in range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    /// Its name.
    pub ssid: String,
    /// Signal strength, 0 to 100.
    pub strength: u8,
    /// True when it needs a password.
    pub secured: bool,
    /// Its access point object.
    pub ap: String,
    /// Its saved connection, when NetworkManager knows it.
    pub saved: Option<String>,
    /// True when it is the network in use.
    pub active: bool,
}

/// The Wi-Fi device, through NetworkManager.
#[derive(Debug, Clone)]
pub struct Wifi {
    conn: gio::DBusConnection,
    device: String,
}

impl Wifi {
    /// The first Wi-Fi device, or `None` when there is no NetworkManager or no Wi-Fi.
    pub fn find() -> Option<Wifi> {
        let bus = match std::env::var("KOREINK_NM_BUS").as_deref() {
            Ok("session") => gio::BusType::Session,
            _ => gio::BusType::System,
        };
        let conn = gio::bus_get_sync(bus, gio::Cancellable::NONE).ok()?;
        let devices = call(&conn, NM_PATH, NM, "GetDevices", None)?;
        let (paths,): (Vec<glib::variant::ObjectPath>,) = devices.get()?;
        paths
            .into_iter()
            .map(|p| p.as_str().to_owned())
            .find_map(|d| {
                let kind = get(&conn, &d, DEVICE, "DeviceType")?.get::<u32>()?;
                (kind == TYPE_WIFI).then(|| Wifi {
                    conn: conn.clone(),
                    device: d,
                })
            })
    }

    /// The connection, for watching NetworkManager's changes.
    pub fn connection(&self) -> &gio::DBusConnection {
        &self.conn
    }

    /// True when Wi-Fi is switched on.
    pub fn enabled(&self) -> bool {
        get(&self.conn, NM_PATH, NM, "WirelessEnabled")
            .and_then(|v| v.get::<bool>())
            .unwrap_or(false)
    }

    /// Switch Wi-Fi on or off.
    pub fn set_enabled(&self, on: bool) {
        let args = (NM, "WirelessEnabled", on.to_variant()).to_variant();
        let _ = call(&self.conn, NM_PATH, PROPERTIES, "Set", Some(&args));
    }

    /// The name of the network in use, once connected.
    pub fn connected(&self) -> Option<String> {
        let state = get(&self.conn, &self.device, DEVICE, "State")?.get::<u32>()?;
        if state != STATE_ACTIVATED {
            return None;
        }
        let ap = object(get(
            &self.conn,
            &self.device,
            WIRELESS,
            "ActiveAccessPoint",
        )?)?;
        ssid(&self.conn, &ap)
    }

    /// Whether the network in use reaches the internet, or shows a sign-in page first.
    pub fn connectivity(&self) -> Connectivity {
        get(&self.conn, NM_PATH, NM, "Connectivity")
            .and_then(|v| v.get::<u32>())
            .map_or(Connectivity::Unknown, Connectivity::from_nm)
    }

    /// The address NetworkManager checks the internet with, when it is a plain `http` one: a
    /// network with a sign-in page answers it with that page.
    pub fn check_address(&self) -> Option<String> {
        let uri = get(&self.conn, NM_PATH, NM, "ConnectivityCheckUri")?.get::<String>()?;
        uri.starts_with("http://").then_some(uri) // text-check: not for people (a URI scheme)
    }

    /// Call `f` whenever NetworkManager's own properties change, such as its connectivity.
    /// Dropping the result stops it.
    pub fn watch(&self, f: impl Fn() + 'static) -> gio::SignalSubscription {
        self.conn.subscribe_to_signal(
            None,
            Some(PROPERTIES),
            Some("PropertiesChanged"), // text-check: not for people (a D-Bus signal)
            Some(NM_PATH),
            Some(NM),
            gio::DBusSignalFlags::NONE,
            move |_| f(),
        )
    }

    /// Ask the device to look for networks again. The list changes a few seconds later.
    pub fn scan(&self) {
        let opts: HashMap<String, Variant> = HashMap::new();
        let _ = call(
            &self.conn,
            &self.device,
            WIRELESS,
            "RequestScan",
            Some(&(opts,).to_variant()),
        );
    }

    /// The networks in range, one row per name: the one in use first, then saved ones, then by
    /// strength.
    pub fn networks(&self) -> Vec<Network> {
        let saved = self.saved();
        let active = get(&self.conn, &self.device, WIRELESS, "ActiveAccessPoint")
            .and_then(object)
            .filter(|_| self.connected().is_some());
        let Some(list) = call(
            &self.conn,
            &self.device,
            WIRELESS,
            "GetAllAccessPoints",
            None,
        ) else {
            return Vec::new();
        };
        let Some((paths,)) = list.get::<(Vec<glib::variant::ObjectPath>,)>() else {
            return Vec::new();
        };
        let mut out: Vec<Network> = Vec::new();
        for p in paths {
            let ap = p.as_str().to_owned();
            let Some(name) = ssid(&self.conn, &ap).filter(|n| !n.is_empty()) else {
                continue;
            };
            let strength = get(&self.conn, &ap, AP, "Strength")
                .and_then(|v| v.get::<u8>())
                .unwrap_or(0)
                .min(100);
            let flag = |n: &str| {
                get(&self.conn, &ap, AP, n)
                    .and_then(|v| v.get::<u32>())
                    .unwrap_or(0)
            };
            let secured = flag("Flags") & 1 != 0 || flag("WpaFlags") != 0 || flag("RsnFlags") != 0;
            let n = Network {
                active: active.as_deref() == Some(ap.as_str()),
                saved: saved.get(&name).cloned(),
                ssid: name,
                strength,
                secured,
                ap,
            };
            match out.iter_mut().find(|o| o.ssid == n.ssid) {
                Some(o) if n.active || (!o.active && n.strength > o.strength) => *o = n,
                Some(_) => {}
                None => out.push(n),
            }
        }
        out.sort_by(|a, b| {
            b.active
                .cmp(&a.active)
                .then(b.saved.is_some().cmp(&a.saved.is_some()))
                .then(b.strength.cmp(&a.strength))
                .then(a.ssid.cmp(&b.ssid))
        });
        out
    }

    /// Saved Wi-Fi connections, by network name.
    fn saved(&self) -> HashMap<String, String> {
        let mut out = HashMap::new();
        let Some(list) = call(&self.conn, SETTINGS_PATH, SETTINGS, "ListConnections", None) else {
            return out;
        };
        let Some((paths,)) = list.get::<(Vec<glib::variant::ObjectPath>,)>() else {
            return out;
        };
        for p in paths {
            let Some(s) = call(&self.conn, p.as_str(), CONNECTION, "GetSettings", None) else {
                continue;
            };
            let Some((settings,)) = s.get::<(HashMap<String, HashMap<String, Variant>>,)>() else {
                continue;
            };
            let name = settings
                .get("802-11-wireless")
                .and_then(|w| w.get("ssid"))
                .and_then(|v| v.get::<Vec<u8>>())
                .map(|b| String::from_utf8_lossy(&b).into_owned());
            if let Some(name) = name {
                out.insert(name, p.as_str().to_owned());
            }
        }
        out
    }

    /// Join `n`: a saved network as it was saved, another with `password` when it needs one.
    /// NetworkManager keeps the new connection, so it is joined by itself next time.
    pub fn join(&self, n: &Network, password: Option<&str>) -> Result<(), String> {
        let ap = path(&n.ap)?;
        let device = path(&self.device)?;
        let result = match &n.saved {
            Some(saved) if password.is_none() => {
                let args = (path(saved)?, device, ap).to_variant();
                self.conn.call_sync(
                    Some(NM),
                    NM_PATH,
                    NM,
                    "ActivateConnection",
                    Some(&args),
                    None,
                    gio::DBusCallFlags::NONE,
                    TIMEOUT_MS,
                    gio::Cancellable::NONE,
                )
            }
            _ => {
                if let Some(saved) = &n.saved {
                    // A new password for a saved network: start again from the new one.
                    let _ = call(&self.conn, saved, CONNECTION, "Delete", None);
                }
                let mut settings: HashMap<String, HashMap<String, Variant>> = HashMap::new();
                if let Some(pw) = password.filter(|_| n.secured) {
                    let mut security = HashMap::new();
                    security.insert("key-mgmt".to_owned(), "wpa-psk".to_variant());
                    security.insert("psk".to_owned(), pw.to_variant());
                    settings.insert("802-11-wireless-security".to_owned(), security);
                }
                let args = (settings, device, ap).to_variant();
                self.conn.call_sync(
                    Some(NM),
                    NM_PATH,
                    NM,
                    "AddAndActivateConnection",
                    Some(&args),
                    None,
                    gio::DBusCallFlags::NONE,
                    TIMEOUT_MS,
                    gio::Cancellable::NONE,
                )
            }
        };
        result.map(|_| ()).map_err(|e| e.message().to_owned())
    }

    /// The saved settings of `n`, or None when it is not saved.
    fn settings_of(&self, n: &Network) -> Option<Settings> {
        let saved = n.saved.as_deref()?;
        let s = call(&self.conn, saved, CONNECTION, "GetSettings", None)?;
        let (settings,): (Settings,) = s.get()?;
        Some(settings)
    }

    /// True when the device joins `n` by itself when it is in range, as NetworkManager does
    /// unless told not to. A network that is not saved is never joined by itself.
    pub fn auto_join(&self, n: &Network) -> bool {
        self.settings_of(n).is_some_and(|s| auto_join_in(&s))
    }

    /// Whether the device joins `n` by itself. Its password and the rest stay as saved.
    pub fn set_auto_join(&self, n: &Network, on: bool) -> Result<(), String> {
        let saved = n.saved.as_deref().ok_or_else(|| n.ssid.clone())?;
        let mut settings = self.settings_of(n).ok_or_else(|| n.ssid.clone())?;
        // NetworkManager replaces the whole connection, so its password goes back in with it.
        let secrets = (
            "802-11-wireless-security", // text-check: not for people (a NetworkManager setting)
        )
            .to_variant();
        if let Some(v) = call(&self.conn, saved, CONNECTION, "GetSecrets", Some(&secrets))
            && let Some((got,)) = v.get::<(Settings,)>()
        {
            merge(&mut settings, got);
        }
        settings
            .entry("connection".to_owned()) // text-check: not for people (a NetworkManager setting)
            .or_default()
            .insert("autoconnect".to_owned(), on.to_variant()); // text-check: not for people (a NetworkManager setting)
        self.conn
            .call_sync(
                Some(NM),
                saved,
                CONNECTION,
                "Update",
                Some(&(settings,).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                TIMEOUT_MS,
                gio::Cancellable::NONE,
            )
            .map(|_| ())
            .map_err(|e| e.message().to_owned())
    }

    /// Leave the network in use, keeping it saved. The device does not join it again by itself
    /// until it is joined by hand.
    pub fn leave(&self) {
        let _ = call(&self.conn, &self.device, DEVICE, "Disconnect", None);
    }

    /// Forget a saved network and leave it, if it is in use.
    pub fn forget(&self, n: &Network) {
        if let Some(saved) = &n.saved {
            let _ = call(&self.conn, saved, CONNECTION, "Delete", None);
        }
    }
}

/// A connection's settings, as NetworkManager gives them: setting name, then key and value.
type Settings = HashMap<String, HashMap<String, Variant>>;

/// `connection.autoconnect`, which is true when left out.
fn auto_join_in(s: &Settings) -> bool {
    s.get("connection") // text-check: not for people (a NetworkManager setting)
        .and_then(|c| c.get("autoconnect")) // text-check: not for people (a NetworkManager setting)
        .and_then(Variant::get::<bool>)
        .unwrap_or(true)
}

/// Put `more` into `into`, key by key.
fn merge(into: &mut Settings, more: Settings) {
    for (name, keys) in more {
        into.entry(name).or_default().extend(keys);
    }
}

fn path(p: &str) -> Result<glib::variant::ObjectPath, String> {
    glib::variant::ObjectPath::try_from(p.to_owned()).map_err(|e| e.to_string())
}

fn object(v: Variant) -> Option<String> {
    let p = v.get::<glib::variant::ObjectPath>()?;
    (p.as_str() != "/").then(|| p.as_str().to_owned())
}

fn ssid(conn: &gio::DBusConnection, ap: &str) -> Option<String> {
    let bytes = get(conn, ap, AP, "Ssid")?.get::<Vec<u8>>()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn call(
    conn: &gio::DBusConnection,
    path: &str,
    iface: &str,
    method: &str,
    args: Option<&Variant>,
) -> Option<Variant> {
    conn.call_sync(
        Some(NM),
        path,
        iface,
        method,
        args,
        None,
        gio::DBusCallFlags::NONE,
        TIMEOUT_MS,
        gio::Cancellable::NONE,
    )
    .ok()
}

/// One property, unwrapped from its variant.
fn get(conn: &gio::DBusConnection, path: &str, iface: &str, name: &str) -> Option<Variant> {
    let v = call(
        conn,
        path,
        PROPERTIES,
        "Get",
        Some(&(iface, name).to_variant()),
    )?;
    // The reply is (v); taking a Variant out of it opens the box.
    let (inner,): (Variant,) = v.get()?;
    Some(inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_network_joins_by_itself_unless_told_not_to() {
        let mut s = Settings::new();
        assert!(auto_join_in(&s));
        s.entry("connection".into())
            .or_default()
            .insert("autoconnect".into(), false.to_variant());
        assert!(!auto_join_in(&s));
    }

    #[test]
    fn the_password_goes_back_with_the_settings() {
        let mut s = Settings::new();
        s.entry("802-11-wireless-security".into())
            .or_default()
            .insert("key-mgmt".into(), "wpa-psk".to_variant());
        let mut secrets = Settings::new();
        secrets
            .entry("802-11-wireless-security".into())
            .or_default()
            .insert("psk".into(), "harbor-office".to_variant());
        merge(&mut s, secrets);
        let security = &s["802-11-wireless-security"];
        assert_eq!(
            security["key-mgmt"].get::<String>().as_deref(),
            Some("wpa-psk")
        );
        assert_eq!(
            security["psk"].get::<String>().as_deref(),
            Some("harbor-office")
        );
    }
}
