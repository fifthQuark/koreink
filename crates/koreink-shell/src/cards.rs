// SPDX-License-Identifier: MIT OR Apache-2.0
//! SD cards and other removable storage (docs/23, D108). UDisks2 finds a card and mounts it as the
//! person; its books join the Library by themselves while it is in (the owner: "Join by
//! themselves"), and leave when it comes out, with their places kept by fingerprint. Eject
//! unmounts it and powers it off. Without UDisks2, cards the system mounted under `/media`,
//! `/run/media` or `/mnt` are still found, without Eject.
//!
//! `KOREINK_UDISKS_BUS=session` talks to a UDisks2 on the session bus, such as the
//! `fake_udisks` example, for the simulator and pictures.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk4::gio;
use gtk4::glib::{self, Variant};
use gtk4::prelude::*;

const UDISKS: &str = "org.freedesktop.UDisks2"; // text-check: not for people (a D-Bus name)
const ROOT: &str = "/org/freedesktop/UDisks2"; // text-check: not for people (a D-Bus path)
const MANAGER: &str = "org.freedesktop.DBus.ObjectManager"; // text-check: not for people (a D-Bus name)
const BLOCK: &str = "org.freedesktop.UDisks2.Block"; // text-check: not for people (a D-Bus name)
const FILESYSTEM: &str = "org.freedesktop.UDisks2.Filesystem"; // text-check: not for people (a D-Bus name)
const DRIVE: &str = "org.freedesktop.UDisks2.Drive"; // text-check: not for people (a D-Bus name)
/// Mounting and checking a card can take a while; ejecting waits for writes to finish.
const TIMEOUT_MS: i32 = 30_000;

/// One card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// UDisks2's object for its file system, or empty when found without UDisks2.
    pub object: String,
    /// Its drive's object, for powering it off.
    pub drive: String,
    /// Its name, or empty.
    pub label: String,
    /// Where it is mounted, if it is.
    pub mount: Option<PathBuf>,
    /// Its size in bytes.
    pub size: u64,
}

impl Card {
    /// True when it can be ejected from here.
    pub fn can_eject(&self) -> bool {
        !self.object.is_empty()
    }
}

/// One object's interfaces and their properties.
pub type Interfaces = HashMap<String, HashMap<String, Variant>>;

/// Every object UDisks2 has: path, then interface, then property.
pub type Objects = HashMap<String, Interfaces>;

/// What to call when cards come or go.
pub type OnChange = Rc<dyn Fn(&Changes)>;

fn prop<'a>(o: &'a Objects, path: &str, iface: &str, name: &str) -> Option<&'a Variant> {
    o.get(path)?.get(iface)?.get(name)
}

fn flag(o: &Objects, path: &str, iface: &str, name: &str) -> bool {
    prop(o, path, iface, name)
        .and_then(Variant::get::<bool>)
        .unwrap_or(false)
}

/// The cards among UDisks2's objects: file systems on removable drives that UDisks2 does not
/// say to leave alone or keep for the system, sorted by object.
pub fn cards_from(o: &Objects) -> Vec<Card> {
    let mut out: Vec<Card> = o
        .iter()
        .filter(|(_, ifaces)| ifaces.contains_key(FILESYSTEM) && ifaces.contains_key(BLOCK))
        .filter_map(|(path, _)| {
            if flag(o, path, BLOCK, "HintIgnore") || flag(o, path, BLOCK, "HintSystem") {
                return None;
            }
            let drive = prop(o, path, BLOCK, "Drive")
                .and_then(|v| v.get::<glib::variant::ObjectPath>())
                .map(|p| p.as_str().to_owned())
                .filter(|p| p != "/")?;
            if !flag(o, &drive, DRIVE, "Removable") && !flag(o, &drive, DRIVE, "MediaRemovable") {
                return None;
            }
            let mount = prop(o, path, FILESYSTEM, "MountPoints")
                .and_then(|v| v.get::<Vec<Vec<u8>>>())
                .and_then(|m| m.into_iter().next())
                .map(|b| {
                    let b: Vec<u8> = b.into_iter().take_while(|c| *c != 0).collect();
                    PathBuf::from(String::from_utf8_lossy(&b).into_owned())
                });
            Some(Card {
                object: path.clone(),
                drive,
                label: prop(o, path, BLOCK, "IdLabel")
                    .and_then(Variant::get::<String>)
                    .unwrap_or_default(),
                mount,
                size: prop(o, path, BLOCK, "Size")
                    .and_then(Variant::get::<u64>)
                    .unwrap_or(0),
            })
        })
        .collect();
    out.sort_by(|a, b| a.object.cmp(&b.object));
    out
}

/// Cards the system mounted, from `/proc/self/mountinfo`, when there is no UDisks2: mounts under
/// `/media`, `/run/media` or `/mnt` with a file system cards use.
pub fn cards_from_mountinfo(text: &str) -> Vec<Card> {
    const KINDS: [&str; 6] = ["vfat", "exfat", "ntfs", "ntfs3", "ext4", "f2fs"]; // text-check: not for people (file system names)
    const PLACES: [&str; 3] = ["/media/", "/run/media/", "/mnt/"]; // text-check: not for people (paths)
    text.lines()
        .filter_map(|line| {
            let (left, right) = line.split_once(" - ")?;
            let mount = left.split(' ').nth(4)?;
            let kind = right.split(' ').next()?;
            let mount = mount.replace("\\040", " ");
            (KINDS.contains(&kind) && PLACES.iter().any(|p| mount.starts_with(p))).then(|| Card {
                object: String::new(),
                drive: String::new(),
                label: Path::new(&mount)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                mount: Some(PathBuf::from(mount)),
                size: 0,
            })
        })
        .collect()
}

/// What changed between two lists of cards.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    /// Cards that came in, or were mounted.
    pub added: Vec<Card>,
    /// Cards that went while mounted, without Eject.
    pub pulled: Vec<Card>,
}

/// What changed from `before` to `now`; `ejected` are the objects Eject was used on.
pub fn changes(before: &[Card], now: &[Card], ejected: &[String]) -> Changes {
    let key = |c: &Card| {
        if c.object.is_empty() {
            c.mount
                .as_ref()
                .map(|m| m.display().to_string())
                .unwrap_or_default()
        } else {
            c.object.clone()
        }
    };
    let mounted_before = |k: &str| before.iter().any(|b| key(b) == k && b.mount.is_some());
    let added = now
        .iter()
        .filter(|c| c.mount.is_some() && !mounted_before(&key(c)))
        .cloned()
        .collect();
    let pulled = before
        .iter()
        .filter(|b| b.mount.is_some())
        .filter(|b| !now.iter().any(|c| key(c) == key(b)))
        .filter(|b| !ejected.contains(&b.object))
        .cloned()
        .collect();
    Changes { added, pulled }
}

thread_local! {
    static MOUNTED: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

/// Where the cards in now are mounted, for the book folders.
pub fn mounted() -> Vec<PathBuf> {
    MOUNTED.with_borrow(Clone::clone)
}

/// Free space on a mounted card, in bytes.
pub fn free(card: &Card) -> Option<u64> {
    let m = card.mount.as_ref()?;
    let info = gio::File::for_path(m)
        .query_filesystem_info("filesystem::free", gio::Cancellable::NONE) // text-check: not for people (a GIO attribute)
        .ok()?;
    Some(info.attribute_uint64("filesystem::free")) // text-check: not for people (a GIO attribute)
}

/// Why Eject did not work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EjectError {
    /// A file on it is open, such as a book.
    Busy,
    /// Anything else, with UDisks2's words.
    Other(String),
}

/// UDisks2 and what it last said.
pub struct Cards {
    conn: Option<gio::DBusConnection>,
    cards: RefCell<Vec<Card>>,
    ejected: RefCell<Vec<String>>,
    /// Cards in at the start: their first mount is not news.
    known: RefCell<Vec<String>>,
    listening: RefCell<Option<gio::SignalSubscription>>,
    changed: RefCell<Option<OnChange>>,
    /// A change is waiting to be read, so a burst of signals is read once.
    pending: std::cell::Cell<bool>,
}

impl std::fmt::Debug for Cards {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cards")
            .field("cards", &self.cards.borrow())
            .finish_non_exhaustive()
    }
}

thread_local! {
    static ALL: RefCell<std::rc::Weak<Cards>> = const { RefCell::new(std::rc::Weak::new()) };
}

/// The cards as last read, for Settings.
pub fn all() -> Vec<Card> {
    ALL.with(|a| a.borrow().upgrade())
        .map(|c| c.cards.borrow().clone())
        .unwrap_or_default()
}

/// Eject the card with UDisks2 object `object`, then call `then`.
pub fn eject(object: &str, then: impl FnOnce(Result<(), EjectError>) + 'static) {
    match ALL.with(|a| a.borrow().upgrade()) {
        Some(c) => c.eject(object, then),
        None => then(Err(EjectError::Other(String::new()))),
    }
}

impl Cards {
    /// Start: UDisks2 on the system bus (or the session's, for checks), or the mount table.
    pub fn new() -> Rc<Cards> {
        let bus = match std::env::var("KOREINK_UDISKS_BUS").as_deref() {
            Ok("session") => gio::BusType::Session,
            _ => gio::BusType::System,
        };
        let conn = gio::bus_get_sync(bus, gio::Cancellable::NONE).ok();
        let c = Rc::new(Cards {
            conn,
            cards: RefCell::new(Vec::new()),
            ejected: RefCell::new(Vec::new()),
            known: RefCell::new(Vec::new()),
            listening: RefCell::new(None),
            changed: RefCell::new(None),
            pending: std::cell::Cell::new(false),
        });
        ALL.with(|a| *a.borrow_mut() = Rc::downgrade(&c));
        if let Some(conn) = &c.conn {
            let weak = Rc::downgrade(&c);
            let sub = conn.subscribe_to_signal(
                Some(UDISKS),
                None,
                None,
                None,
                None,
                gio::DBusSignalFlags::NONE,
                move |_| {
                    if let Some(c) = weak.upgrade() {
                        c.soon();
                    }
                },
            );
            c.listening.replace(Some(sub));
        }
        // The first reading is not news: cards in at the start add no message.
        let first = c.read();
        c.known
            .replace(first.iter().map(|c| c.object.clone()).collect());
        c.mount_new(&first);
        c.cards.replace(first);
        let _ = c.publish();
        c
    }

    /// What to call when cards come or go.
    pub fn on_changed(&self, f: OnChange) {
        self.changed.replace(Some(f));
    }

    fn soon(self: &Rc<Self>) {
        if self.pending.replace(true) {
            return;
        }
        let me = Rc::clone(self);
        glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
            me.pending.set(false);
            me.update();
        });
    }

    fn update(self: &Rc<Self>) {
        let now = self.read();
        self.mount_new(&now);
        let before = self.cards.replace(now.clone());
        let mut ch = changes(&before, &now, &self.ejected.borrow());
        {
            let mut known = self.known.borrow_mut();
            ch.added.retain(|c| !known.contains(&c.object));
            // Known only until it is mounted or gone.
            known.retain(|o| now.iter().any(|c| c.object == *o && c.mount.is_none()));
        }
        // A card ejected and gone is no longer waited for.
        self.ejected
            .borrow_mut()
            .retain(|o| now.iter().any(|c| c.object == *o));
        let moved = self.publish();
        if moved || ch != Changes::default() {
            let f = self.changed.borrow().clone();
            if let Some(f) = f {
                f(&ch);
            }
        }
    }

    /// Keep where the cards are mounted for the book folders; true when that changed.
    fn publish(&self) -> bool {
        let paths: Vec<PathBuf> = self
            .cards
            .borrow()
            .iter()
            .filter_map(|c| c.mount.clone())
            .collect();
        MOUNTED.with_borrow_mut(|m| {
            let moved = *m != paths;
            *m = paths;
            moved
        })
    }

    fn read(&self) -> Vec<Card> {
        if let Some(objects) = self.conn.as_ref().and_then(managed_objects) {
            return cards_from(&objects);
        }
        std::fs::read_to_string("/proc/self/mountinfo") // text-check: not for people (a path)
            .map(|t| cards_from_mountinfo(&t))
            .unwrap_or_default()
    }

    /// Mount every card that is in but not mounted, as the person. The next signal reads the
    /// mount point.
    fn mount_new(&self, cards: &[Card]) {
        let Some(conn) = &self.conn else { return };
        for c in cards.iter().filter(|c| c.mount.is_none() && c.can_eject()) {
            if self.ejected.borrow().contains(&c.object) {
                continue;
            }
            let opts: HashMap<String, Variant> = HashMap::new();
            conn.call(
                Some(UDISKS),
                &c.object,
                FILESYSTEM,
                "Mount",
                Some(&(opts,).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                TIMEOUT_MS,
                gio::Cancellable::NONE,
                |_| {},
            );
        }
    }

    fn eject(self: &Rc<Self>, object: &str, then: impl FnOnce(Result<(), EjectError>) + 'static) {
        let Some(conn) = self.conn.clone() else {
            then(Err(EjectError::Other(String::new())));
            return;
        };
        let drive = self
            .cards
            .borrow()
            .iter()
            .find(|c| c.object == object)
            .map(|c| c.drive.clone())
            .unwrap_or_default();
        self.ejected.borrow_mut().push(object.to_owned());
        let opts: HashMap<String, Variant> = HashMap::new();
        let me = Rc::clone(self);
        let obj = object.to_owned();
        conn.clone().call(
            Some(UDISKS),
            object,
            FILESYSTEM,
            "Unmount",
            Some(&(opts.clone(),).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            TIMEOUT_MS,
            gio::Cancellable::NONE,
            move |r| match r {
                Err(e) => {
                    me.ejected.borrow_mut().retain(|o| *o != obj);
                    let busy = e.message().contains("busy") || e.message().contains("DeviceBusy"); // text-check: not for people (UDisks2's words)
                    then(Err(if busy {
                        EjectError::Busy
                    } else {
                        EjectError::Other(e.message().to_owned())
                    }));
                }
                Ok(_) => {
                    // Powering off may not be offered for every reader; the card is safe once
                    // unmounted.
                    if !drive.is_empty() {
                        conn.call(
                            Some(UDISKS),
                            &drive,
                            DRIVE,
                            "PowerOff",
                            Some(&(opts,).to_variant()),
                            None,
                            gio::DBusCallFlags::NONE,
                            TIMEOUT_MS,
                            gio::Cancellable::NONE,
                            |_| {},
                        );
                    }
                    me.update();
                    then(Ok(()));
                }
            },
        );
    }
}

fn managed_objects(conn: &gio::DBusConnection) -> Option<Objects> {
    let reply = conn
        .call_sync(
            Some(UDISKS),
            ROOT,
            MANAGER,
            "GetManagedObjects",
            None,
            None,
            gio::DBusCallFlags::NONE,
            3000,
            gio::Cancellable::NONE,
        )
        .ok()?;
    let (objects,): (HashMap<glib::variant::ObjectPath, Interfaces>,) = reply.get()?;
    Some(
        objects
            .into_iter()
            .map(|(p, i)| (p.as_str().to_owned(), i))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn objects(removable: bool, mounted: bool, system: bool) -> Objects {
        let block = "/org/freedesktop/UDisks2/block_devices/mmcblk0p1";
        let drive = "/org/freedesktop/UDisks2/drives/SD_card";
        let path = glib::variant::ObjectPath::try_from(drive.to_owned()).unwrap_or_else(|_| {
            unreachable!("a valid path");
        });
        let mut b = HashMap::new();
        b.insert("Drive".to_owned(), path.to_variant());
        b.insert("IdLabel".to_owned(), "TRAVEL".to_variant());
        b.insert("Size".to_owned(), 32_000_000_000_u64.to_variant());
        b.insert("HintSystem".to_owned(), system.to_variant());
        let mut f = HashMap::new();
        let points: Vec<Vec<u8>> = if mounted {
            vec![b"/run/media/ari/TRAVEL\0".to_vec()]
        } else {
            Vec::new()
        };
        f.insert("MountPoints".to_owned(), points.to_variant());
        let mut d = HashMap::new();
        d.insert("Removable".to_owned(), removable.to_variant());
        let mut o = Objects::new();
        o.insert(
            block.to_owned(),
            HashMap::from([(BLOCK.to_owned(), b), (FILESYSTEM.to_owned(), f)]),
        );
        o.insert(drive.to_owned(), HashMap::from([(DRIVE.to_owned(), d)]));
        o
    }

    #[test]
    fn a_removable_file_system_is_a_card() {
        let c = cards_from(&objects(true, true, false));
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].label, "TRAVEL");
        assert_eq!(c[0].mount, Some(PathBuf::from("/run/media/ari/TRAVEL")));
        assert_eq!(c[0].size, 32_000_000_000);
        assert!(c[0].can_eject());
        assert_eq!(cards_from(&objects(true, false, false))[0].mount, None);
        assert!(
            cards_from(&objects(false, true, false)).is_empty(),
            "built in"
        );
        assert!(
            cards_from(&objects(true, true, true)).is_empty(),
            "the system's"
        );
    }

    #[test]
    fn the_mount_table_finds_cards_without_udisks() {
        let t = "36 25 179:1 / / rw - ext4 /dev/root rw\n\
                 40 36 179:33 / /media/ari/My\\040Card rw,nosuid - vfat /dev/mmcblk1p1 rw\n\
                 41 36 0:5 / /mnt/proc rw - proc proc rw\n";
        let c = cards_from_mountinfo(t);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].label, "My Card");
        assert!(!c[0].can_eject());
    }

    #[test]
    fn coming_and_going_with_and_without_eject() {
        let card = cards_from(&objects(true, true, false));
        let unmounted = cards_from(&objects(true, false, false));
        assert_eq!(changes(&[], &card, &[]).added, card, "in and mounted");
        assert_eq!(changes(&unmounted, &card, &[]).added, card, "mounted now");
        assert_eq!(changes(&card, &card, &[]), Changes::default());
        assert_eq!(changes(&card, &[], &[]).pulled, card, "pulled out");
        let ejected = vec![card[0].object.clone()];
        assert_eq!(changes(&card, &[], &ejected), Changes::default());
        assert_eq!(
            changes(&unmounted, &[], &[]),
            Changes::default(),
            "never mounted"
        );
    }
}
