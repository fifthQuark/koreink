// SPDX-License-Identifier: MIT OR Apache-2.0
//! Telling the session bus how to reach the screen (D103).
//!
//! Programs that D-Bus starts on demand, such as the settings and file chooser portals and apps
//! whose desktop file says `DBusActivatable=true`, get the bus's own environment, not Kore Ink's.
//! The bus usually starts before Kore Ink, so they did not know `WAYLAND_DISPLAY`: a portal's
//! window part failed to start again for every portal on each start of the session, and such
//! apps could not open at all. The shell hands these values to the bus before GTK starts, which
//! is what `dbus-update-activation-environment --systemd` does, without needing that program.

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;

/// The values handed on, when they are set.
pub const SHARED: &[&str] = &[
    "WAYLAND_DISPLAY",
    // `WAYLAND_DISPLAY` is usually a name in this folder.
    "XDG_RUNTIME_DIR",
    "XDG_CURRENT_DESKTOP",
    "XDG_SESSION_TYPE",
    "GSK_RENDERER",
    "XCURSOR_SIZE",
];

/// How long one call may take. The bus answers at once; this only keeps a stuck bus from
/// holding up the shell.
const TIMEOUT_MS: i32 = 2000;

/// The pairs to hand on: each value of [`SHARED`] that `get` has and is not empty.
pub fn pairs(get: impl Fn(&str) -> Option<String>) -> Vec<(String, String)> {
    SHARED
        .iter()
        .filter_map(|k| {
            get(k)
                .filter(|v| !v.is_empty())
                .map(|v| ((*k).to_owned(), v))
        })
        .collect()
}

/// Hand this process's values of [`SHARED`] to the session bus, and to the service manager on
/// the bus when there is one (systemd starts some bus services). Errors are only logged: apps
/// still start without this.
pub fn share() {
    let pairs = pairs(|k| std::env::var(k).ok());
    if pairs.is_empty() {
        return;
    }
    if let Err(e) = share_on(&pairs) {
        eprintln!("koreink-shell: could not share the session's environment: {e}"); // text-check: not for people
    }
}

fn share_on(pairs: &[(String, String)]) -> Result<(), glib::Error> {
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)?;
    let map: std::collections::HashMap<String, String> = pairs.iter().cloned().collect();
    call(
        &bus,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "UpdateActivationEnvironment",
        &(map,).to_variant(),
    )?;
    let manager = call(
        &bus,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        &("org.freedesktop.systemd1",).to_variant(),
    )?;
    if manager.get::<(bool,)>().is_some_and(|(has,)| has) {
        let assignments: Vec<String> = pairs.iter().map(|(k, v)| format!("{k}={v}")).collect();
        call(
            &bus,
            "org.freedesktop.systemd1",
            "/org/freedesktop/systemd1",
            "org.freedesktop.systemd1.Manager",
            "SetEnvironment",
            &(assignments,).to_variant(),
        )?;
    }
    Ok(())
}

fn call(
    bus: &gio::DBusConnection,
    name: &str,
    path: &str,
    interface: &str,
    method: &str,
    args: &glib::Variant,
) -> Result<glib::Variant, glib::Error> {
    bus.call_sync(
        Some(name),
        path,
        interface,
        method,
        Some(args),
        None,
        gio::DBusCallFlags::NONE,
        TIMEOUT_MS,
        gio::Cancellable::NONE,
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn only_set_values_are_handed_on() {
        let got = pairs(|k| match k {
            "WAYLAND_DISPLAY" => Some("wayland-1".into()),
            "GSK_RENDERER" => Some("cairo".into()),
            "XDG_SESSION_TYPE" => Some(String::new()),
            "HOME" => Some("/home/a".into()),
            _ => None,
        });
        assert_eq!(
            got,
            vec![
                ("WAYLAND_DISPLAY".to_owned(), "wayland-1".to_owned()),
                ("GSK_RENDERER".to_owned(), "cairo".to_owned()),
            ]
        );
    }

    #[test]
    fn the_display_and_renderer_are_shared() {
        assert!(SHARED.contains(&"WAYLAND_DISPLAY"));
        assert!(SHARED.contains(&"GSK_RENDERER"));
    }
}
