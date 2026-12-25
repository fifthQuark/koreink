// SPDX-License-Identifier: MIT OR Apache-2.0
//! Opening the on-screen keyboard by hand (docs/15: "the keyboard icon opens it"), through
//! squeekboard's own D-Bus service, `sm.puri.OSK0`. Kore Ink writes no keyboard of its own.
//!
//! The button is shown only while that service is running, so it always works when seen
//! (docs/20). Another keyboard app with the same service works the same way.

use std::cell::Cell;
use std::time::Duration;

use gtk4::gio;
use gtk4::glib;
use gtk4::glib::variant::ToVariant;

const NAME: &str = "sm.puri.OSK0";
const PATH: &str = "/sm/puri/OSK0";
/// How long a call may wait. The bus is local, so this is only a guard.
const WAIT: Duration = Duration::from_millis(300);

fn bus() -> Option<gio::DBusConnection> {
    gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>).ok()
}

fn timeout() -> i32 {
    i32::try_from(WAIT.as_millis()).unwrap_or(300)
}

/// True when an on-screen keyboard service is running.
pub fn available() -> bool {
    let Some(bus) = bus() else {
        return false;
    };
    bus.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        Some(&(NAME,).to_variant()),
        Some(glib::VariantTy::new("(b)").unwrap_or(glib::VariantTy::ANY)),
        gio::DBusCallFlags::NONE,
        timeout(),
        None::<&gio::Cancellable>,
    )
    .ok()
    .and_then(|v| v.get::<(bool,)>())
    .is_some_and(|(owned,)| owned)
}

thread_local! {
    /// Opened with the keyboard button rather than by a text field, so the next tap outside
    /// a field in Home puts it away (docs/15).
    static BY_HAND: Cell<bool> = const { Cell::new(false) };
}

/// True when the keyboard was last opened with the keyboard button.
pub fn opened_by_hand() -> bool {
    BY_HAND.with(Cell::get)
}

/// Put the keyboard away. Nothing waits for the answer; with no keyboard running there is
/// nothing to put away.
pub fn hide() {
    BY_HAND.with(|b| b.set(false));
    let Some(bus) = bus() else {
        return;
    };
    bus.call(
        Some(NAME),
        PATH,
        NAME,
        "SetVisible",
        Some(&(false,).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        timeout(),
        None::<&gio::Cancellable>,
        |_| {},
    );
}

/// Show the on-screen keyboard.
pub fn show() -> Result<(), glib::Error> {
    BY_HAND.with(|b| b.set(true));
    let bus = bus().ok_or_else(|| {
        glib::Error::new(gio::IOErrorEnum::NotConnected, "no session bus") // text-check: not for people (log detail)
    })?;
    bus.call_sync(
        Some(NAME),
        PATH,
        NAME,
        "SetVisible",
        Some(&(true,).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        timeout(),
        None::<&gio::Cancellable>,
    )
    .map(|_| ())
}
