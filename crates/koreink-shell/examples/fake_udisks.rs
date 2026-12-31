// SPDX-License-Identifier: MIT OR Apache-2.0
//! A pretend UDisks2 on the session bus, with one SD card, for the simulator and pictures: run
//! it, then start the shell with `KOREINK_UDISKS_BUS=session`. The card "TRAVEL" (32 GB) mounts
//! at `FAKE_UDISKS_DIR`; with `FAKE_UDISKS_IN_AFTER=8` it goes in 8 seconds after the start,
//! otherwise it is in from the start. Eject unmounts it and takes it away.
#![forbid(unsafe_code)]
#![allow(clippy::expect_used, missing_docs)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gtk4::gio::prelude::*;
use gtk4::glib::Variant;
use gtk4::glib::variant::ObjectPath;
use gtk4::{gio, glib};

const XML: &str = r#"<node>
  <interface name="org.freedesktop.DBus.ObjectManager">
    <method name="GetManagedObjects"><arg type="a{oa{sa{sv}}}" direction="out"/></method>
  </interface>
  <interface name="org.freedesktop.UDisks2.Filesystem">
    <method name="Mount"><arg type="a{sv}" direction="in"/><arg type="s" direction="out"/></method>
    <method name="Unmount"><arg type="a{sv}" direction="in"/></method>
  </interface>
  <interface name="org.freedesktop.UDisks2.Drive">
    <method name="PowerOff"><arg type="a{sv}" direction="in"/></method>
  </interface>
</node>"#;

const ROOT: &str = "/org/freedesktop/UDisks2";
const BLOCK: &str = "/org/freedesktop/UDisks2/block_devices/mmcblk1p1";
const DRIVE: &str = "/org/freedesktop/UDisks2/drives/SD_TRAVEL";

#[derive(Default)]
struct Fake {
    present: bool,
    mounted: bool,
    dir: String,
}

fn objects(f: &Fake) -> Variant {
    type Props = HashMap<String, Variant>;
    let mut all: HashMap<ObjectPath, HashMap<String, Props>> = HashMap::new();
    if f.present {
        let mut block: Props = HashMap::new();
        block.insert(
            "Drive".into(),
            ObjectPath::try_from(DRIVE.to_owned())
                .expect("path")
                .to_variant(),
        );
        block.insert("IdLabel".into(), "TRAVEL".to_variant());
        block.insert("Size".into(), 32_000_000_000_u64.to_variant());
        block.insert("HintIgnore".into(), false.to_variant());
        block.insert("HintSystem".into(), false.to_variant());
        let mut fs: Props = HashMap::new();
        let points: Vec<Vec<u8>> = if f.mounted {
            let mut p = f.dir.clone().into_bytes();
            p.push(0);
            vec![p]
        } else {
            Vec::new()
        };
        fs.insert("MountPoints".into(), points.to_variant());
        let mut drive: Props = HashMap::new();
        drive.insert("Removable".into(), true.to_variant());
        all.insert(
            ObjectPath::try_from(BLOCK.to_owned()).expect("path"),
            HashMap::from([
                ("org.freedesktop.UDisks2.Block".to_owned(), block),
                ("org.freedesktop.UDisks2.Filesystem".to_owned(), fs),
            ]),
        );
        all.insert(
            ObjectPath::try_from(DRIVE.to_owned()).expect("path"),
            HashMap::from([("org.freedesktop.UDisks2.Drive".to_owned(), drive)]),
        );
    }
    (all,).to_variant()
}

fn changed(c: &gio::DBusConnection) {
    // Any signal from UDisks2 makes the shell read the objects again.
    let none: HashMap<String, Variant> = HashMap::new();
    let _ = c.emit_signal(
        None,
        BLOCK,
        "org.freedesktop.DBus.Properties",
        "PropertiesChanged",
        Some(
            &(
                "org.freedesktop.UDisks2.Filesystem",
                none,
                Vec::<String>::new(),
            )
                .to_variant(),
        ),
    );
}

fn main() {
    let dir = std::env::var("FAKE_UDISKS_DIR").unwrap_or_else(|_| "/tmp/TRAVEL".to_owned());
    let later = std::env::var("FAKE_UDISKS_IN_AFTER")
        .ok()
        .and_then(|v| v.parse::<u32>().ok());
    let state = Rc::new(RefCell::new(Fake {
        present: later.is_none(),
        mounted: false,
        dir,
    }));
    let node = gio::DBusNodeInfo::for_xml(XML).expect("introspection");
    let conn =
        gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).expect("session bus");
    let mut ids = Vec::new();
    for (path, iface) in [
        (ROOT, "org.freedesktop.DBus.ObjectManager"),
        (BLOCK, "org.freedesktop.UDisks2.Filesystem"),
        (DRIVE, "org.freedesktop.UDisks2.Drive"),
    ] {
        let s = state.clone();
        let id = conn
            .register_object(path, &node.lookup_interface(iface).expect("interface"))
            .method_call(move |c, _, _, _, method, _, inv| {
                let reply = {
                    let mut f = s.borrow_mut();
                    match method {
                        "GetManagedObjects" => Some(objects(&f)),
                        "Mount" => {
                            f.mounted = true;
                            Some((f.dir.clone(),).to_variant())
                        }
                        "Unmount" => {
                            f.mounted = false;
                            None
                        }
                        "PowerOff" => {
                            f.present = false;
                            None
                        }
                        _ => None,
                    }
                };
                inv.return_value(reply.as_ref());
                if method != "GetManagedObjects" {
                    changed(&c);
                }
            })
            .build()
            .expect("register");
        ids.push(id);
    }
    let _owner = gio::bus_own_name_on_connection(
        &conn,
        "org.freedesktop.UDisks2",
        gio::BusNameOwnerFlags::NONE,
        |_, _| {},
        |_, _| {},
    );
    if let Some(secs) = later {
        let s = state.clone();
        let c = conn.clone();
        glib::timeout_add_seconds_local_once(secs, move || {
            s.borrow_mut().present = true;
            changed(&c);
        });
    }
    glib::MainLoop::new(None, false).run();
}
