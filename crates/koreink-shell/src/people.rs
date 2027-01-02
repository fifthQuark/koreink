// SPDX-License-Identifier: MIT OR Apache-2.0
//! People on the device (docs/18): ordinary Linux users, their PIN and their Reading mode.
//!
//! **Users are Linux's own.** The list is read from `/etc/passwd`, so a user made with `useradd`
//! shows here; who is an administrator from the `wheel`, `sudo` and `admin` groups, as polkit's
//! distribution rules see it. Kore Ink keeps no accounts of its own.
//!
//! **Reading mode** is a part of each user, kept in their own `shell.toml`. **The PIN** is kept
//! by `koreink-pin`, as a hash only root can read; the shell asks it whether there is one and
//! changes it through `pkexec`, so the person's password is asked in the permission dialog.

use std::io::Write as _;
use std::path::{Path, PathBuf};

/// Groups whose members can change the device, as the distributions' polkit rules say.
pub const ADMIN_GROUPS: [&str; 3] = ["wheel", "sudo", "admin"];
/// The group whose members open with one tap at the greeter, always locked (docs/18).
pub const NOPASS_GROUP: &str = "koreink-nopass";
/// Where `koreink-pin` is installed.
pub const PIN_HELPER: &str = "/usr/libexec/koreink/koreink-pin"; // text-check: not for people (a path)

/// One person: a Linux user who can sign in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    /// The user name, such as `ari`.
    pub user: String,
    /// The name shown, from the user's full name, or the user name.
    pub name: String,
    /// The user id.
    pub uid: u32,
    /// Can change the device: an administrator.
    pub admin: bool,
}

/// People in the text of `/etc/passwd`: ordinary users (ids 1000 to 59999) who have a shell.
pub fn parse_passwd(passwd: &str) -> Vec<(String, String, u32)> {
    passwd
        .lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split(':').collect();
            let (user, uid, gecos, shell) = (f.first()?, f.get(2)?, f.get(4)?, f.get(6)?);
            let uid = uid.parse::<u32>().ok()?;
            let no_login = shell.ends_with("nologin") || shell.ends_with("/false");
            if !(1000..60000).contains(&uid) || no_login || user.is_empty() {
                return None;
            }
            let full = gecos.split(',').next().unwrap_or("").trim();
            let name = if full.is_empty() { user } else { full };
            Some(((*user).to_owned(), name.to_owned(), uid))
        })
        .collect()
}

/// Members of `group` in the text of `/etc/group`.
pub fn group_members(group_file: &str, group: &str) -> Vec<String> {
    group_file
        .lines()
        .find_map(|line| {
            let f: Vec<&str> = line.split(':').collect();
            (f.first() == Some(&group)).then(|| {
                f.get(3)
                    .map(|m| {
                        m.split(',')
                            .map(str::trim)
                            .filter(|m| !m.is_empty())
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_default()
            })
        })
        .unwrap_or_default()
}

/// Everyone who can sign in, in the order of their user ids, the first user first.
pub fn people_from(passwd: &str, groups: &str) -> Vec<Person> {
    let admins: Vec<String> = ADMIN_GROUPS
        .iter()
        .flat_map(|g| group_members(groups, g))
        .collect();
    let mut people: Vec<Person> = parse_passwd(passwd)
        .into_iter()
        .map(|(user, name, uid)| Person {
            admin: admins.contains(&user),
            user,
            name,
            uid,
        })
        .collect();
    people.sort_by_key(|p| p.uid);
    people
}

/// Everyone on this device.
pub fn people() -> Vec<Person> {
    let read = |p: &str| std::fs::read_to_string(p).unwrap_or_default();
    people_from(
        &read("/etc/passwd"), // text-check: not for people (a path)
        &read("/etc/group"),  // text-check: not for people (a path)
    )
}

/// The user the shell runs as.
pub fn me() -> String {
    gtk4::glib::user_name().to_string_lossy().into_owned()
}

/// True when `user` opens at the greeter with one tap.
pub fn opens_without_secret(user: &str) -> bool {
    let groups = std::fs::read_to_string("/etc/group").unwrap_or_default(); // text-check: not for people (a path)
    group_members(&groups, NOPASS_GROUP)
        .iter()
        .any(|m| m == user)
}

/// The last administrator cannot be removed or made standard (docs/18).
pub fn last_admin(people: &[Person], user: &str) -> bool {
    let admins: Vec<&Person> = people.iter().filter(|p| p.admin).collect();
    admins.len() == 1 && admins.first().is_some_and(|p| p.user == user)
}

/// A user name `useradd` and both distributions accept: a lowercase letter or `_` first, then
/// lowercase letters, digits, `_` and `-`, at most 32.
pub fn valid_user_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-'))
        && name.len() <= 32
}

/// A user name made from a person's name: lowercase letters and digits, as typed in setup.
pub fn user_name_from(name: &str) -> String {
    let mut out: String = name
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        .take(32)
        .collect();
    if out.chars().next().is_none_or(|c| c.is_ascii_digit()) {
        out.insert(0, '_');
        out.truncate(32);
    }
    out
}

// ----- Reading mode -----

thread_local! {
    /// The compositor says the session is locked in Reading mode.
    static LOCKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Note what the compositor says about the lock.
pub fn set_locked(locked: bool) {
    LOCKED.with(|l| l.set(locked));
}

/// The session is locked in Reading mode now.
pub fn locked() -> bool {
    LOCKED.with(std::cell::Cell::get)
}

/// True when the default reader for EPUB is Kore Ink's own. Reading mode always uses it, and
/// says so when another reader is chosen (docs/18).
pub fn default_reader_is_built_in() -> bool {
    use gtk4::prelude::AppInfoExt as _;
    gtk4::gio::AppInfo::default_for_type("application/epub+zip", false)
        .and_then(|a| a.id())
        .is_none_or(|id| id.starts_with("org.koreink.Reader") || id.starts_with("koreink-reader"))
}

/// Open `book` in the built-in reader, started by the compositor (docs/18).
pub fn open_locked(book: &Path) -> Result<(), gtk4::glib::Error> {
    let path = book.to_string_lossy().into_owned();
    crate::control::send(&serde_json::json!({
        "cmd": "start", "role": "reader", "files": [path],
    }))
    .map_err(|e| {
        gtk4::glib::Error::new(
            gtk4::gio::IOErrorEnum::Failed,
            &format!("{e:?}"), // text-check: not for people (a log detail)
        )
    })
}

/// Which books Reading mode shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Books {
    /// All of them.
    #[default]
    All,
    /// Only those in this folder.
    Folder(PathBuf),
}

/// What opens after sleep (docs/18, "After sleep").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AfterSleep {
    /// Nothing is asked.
    AsLeft,
    /// Reading mode, at the same page (suggested).
    #[default]
    Reading,
    /// The full lock screen.
    Ask,
}

impl AfterSleep {
    /// All three, in the page's order.
    pub const ALL: [AfterSleep; 3] = [AfterSleep::AsLeft, AfterSleep::Reading, AfterSleep::Ask];

    fn key(self) -> &'static str {
        match self {
            AfterSleep::AsLeft => "as-left",
            AfterSleep::Reading => "reading",
            AfterSleep::Ask => "ask",
        }
    }
}

/// A user's Reading mode, from their `shell.toml` (docs/18, "The user decides").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadingMode {
    /// Offered at all: the device may open in it, and it can be locked to.
    pub on: bool,
    /// All books or one folder.
    pub books: Books,
    /// Get books from Catalog.
    pub catalog: bool,
    /// Plugins inside a book.
    pub plugins: bool,
    /// Join new Wi-Fi networks.
    pub new_wifi: bool,
    /// What opens after sleep.
    pub after_sleep: AfterSleep,
}

impl Default for ReadingMode {
    /// Off until the person turns it on, or setup on a ready-made image does: on a computer
    /// that already has users, and after updating from v1, nothing locks by itself (docs/18).
    fn default() -> Self {
        ReadingMode {
            on: false,
            books: Books::All,
            catalog: true,
            plugins: true,
            new_wifi: false,
            after_sleep: AfterSleep::Reading,
        }
    }
}

const KEY_ON: &str = "reading_mode";
const KEY_BOOKS: &str = "reading_mode_folder";
const KEY_CATALOG: &str = "reading_mode_catalog";
const KEY_PLUGINS: &str = "reading_mode_plugins";
const KEY_WIFI: &str = "reading_mode_new_wifi";
const KEY_AFTER: &str = "after_sleep";

impl ReadingMode {
    /// Read from the settings file at `path`.
    pub fn load(path: &Path) -> ReadingMode {
        let d = ReadingMode::default();
        let flag = |k, def| crate::settings::flag_or(path, k, def);
        ReadingMode {
            on: flag(KEY_ON, d.on),
            books: crate::settings::text_value(path, KEY_BOOKS)
                .filter(|f| !f.is_empty())
                .map_or(Books::All, |f| Books::Folder(PathBuf::from(f))),
            catalog: flag(KEY_CATALOG, d.catalog),
            plugins: flag(KEY_PLUGINS, d.plugins),
            new_wifi: flag(KEY_WIFI, d.new_wifi),
            after_sleep: match crate::settings::text_value(path, KEY_AFTER).as_deref() {
                Some("as-left") => AfterSleep::AsLeft,
                Some("ask") => AfterSleep::Ask,
                _ => AfterSleep::Reading,
            },
        }
    }

    /// What opens on waking and at the start, as the person can choose it now: Reading Mode
    /// only while "Open Without a PIN, for Reading Only" is on, otherwise Ask (D147).
    pub fn when_waking(&self) -> AfterSleep {
        match self.after_sleep {
            AfterSleep::Reading if !self.on => AfterSleep::Ask,
            a => a,
        }
    }

    /// The choices When the Device Wakes or Starts offers now, in the page's order (D147).
    pub fn waking_choices(&self) -> Vec<AfterSleep> {
        AfterSleep::ALL
            .into_iter()
            .filter(|a| self.on || *a != AfterSleep::Reading)
            .collect()
    }

    /// The saved one, or the default.
    pub fn saved() -> ReadingMode {
        crate::settings::path()
            .as_deref()
            .map(ReadingMode::load)
            .unwrap_or_default()
    }

    /// Write to the settings file at `path`.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        crate::settings::save_flag(path, KEY_ON, self.on)?;
        let folder = match &self.books {
            Books::All => String::new(),
            Books::Folder(f) => f.display().to_string(),
        };
        crate::settings::save_text_value(path, KEY_BOOKS, &folder)?;
        crate::settings::save_flag(path, KEY_CATALOG, self.catalog)?;
        crate::settings::save_flag(path, KEY_PLUGINS, self.plugins)?;
        crate::settings::save_flag(path, KEY_WIFI, self.new_wifi)?;
        crate::settings::save_text_value(path, KEY_AFTER, self.after_sleep.key())
    }
}

// ----- When the PIN is asked (D145) -----

/// How the device locks as it goes to sleep, and whether the PIN pad opens on waking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SleepLock {
    /// The lock lets the person read, as Reading mode does. Otherwise it asks for the PIN alone.
    pub reading: bool,
    /// Open on the PIN pad on waking.
    pub ask: bool,
}

/// What locks as the device goes to sleep, and at the start of a session that opened by itself
/// (docs/18, "After sleep"; D145, D147): the person's When the Device Wakes or Starts. As I Left
/// It locks nothing, and the PIN or password is then asked only for changes to the device.
/// Reading Mode is offered only with "Open Without a PIN, for Reading Only" on; with it off, it
/// counts as Ask, the PIN alone. Nothing locks when there is nothing to unlock with.
pub fn sleep_lock(rm: &ReadingMode, can_unlock: bool) -> Option<SleepLock> {
    if !can_unlock {
        return None;
    }
    match rm.when_waking() {
        AfterSleep::AsLeft => None,
        AfterSleep::Reading => Some(SleepLock {
            reading: true,
            ask: false,
        }),
        AfterSleep::Ask => Some(SleepLock {
            reading: false,
            ask: true,
        }),
    }
}

/// Login services that ask for a password, or whose sessions Kore Ink locks by itself: a
/// session they opened needs no lock of its own at the start. greetd with Kore Ink's greeter
/// starts one-tap and Reading mode sessions locked through `koreink-session` (docs/18).
const SERVICES_THAT_ASK: [&str; 14] = [
    "koreink-greeter",
    "greetd",
    "gdm-password",
    "gdm-fingerprint",
    "gdm-smartcard",
    "lightdm",
    "sddm",
    "plasmalogin",
    "cosmic-greeter",
    "ly",
    "lemurs",
    "login",
    "sshd",
    "koreink-unlock",
];

/// True when the login service that opened the session asked for a PIN or password. An
/// automatic sign-in, such as postmarketOS's tinydm or any `*-autologin`, did not; nor did a
/// session with no known service.
pub fn service_asked(service: Option<&str>) -> bool {
    service.is_some_and(|s| !s.contains("autologin") && SERVICES_THAT_ASK.contains(&s))
}

/// The login service that opened this session, from logind, such as `gdm-password`.
pub fn session_service() -> Option<String> {
    use gtk4::gio;
    use gtk4::glib::variant::ToVariant;
    let bus = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE).ok()?;
    let call = |method: &str, args: gtk4::glib::Variant| {
        bus.call_sync(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
            method,
            Some(&args),
            None,
            gio::DBusCallFlags::NONE,
            2000,
            gio::Cancellable::NONE,
        )
        .ok()
        .and_then(|v| v.get::<(gtk4::glib::variant::ObjectPath,)>())
        .map(|(p,)| p.as_str().to_owned())
    };
    let path = std::env::var("XDG_SESSION_ID")
        .ok()
        .filter(|s| !s.is_empty())
        .and_then(|id| call("GetSession", (id,).to_variant()))
        .or_else(|| call("GetSessionByPID", (std::process::id(),).to_variant()))?;
    let got = bus
        .call_sync(
            Some("org.freedesktop.login1"),
            &path,
            "org.freedesktop.DBus.Properties",
            "Get",
            Some(&("org.freedesktop.login1.Session", "Service").to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            2000,
            gio::Cancellable::NONE,
        )
        .ok()?;
    let (value,) = got.get::<(gtk4::glib::Variant,)>()?;
    value.get::<String>().filter(|s| !s.is_empty())
}

/// True unless AccountsService says the person has no password, or a locked one. When it
/// cannot say, a password is taken to be there, as for any ordinary Linux account.
pub fn has_password() -> bool {
    use gtk4::gio;
    use gtk4::glib::variant::ToVariant;
    let Ok(bus) = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE) else {
        return true;
    };
    let call = |path: &str, iface: &str, method: &str, args: gtk4::glib::Variant| {
        bus.call_sync(
            Some(ACCOUNTS),
            path,
            iface,
            method,
            Some(&args),
            None,
            gio::DBusCallFlags::NONE,
            2000,
            gio::Cancellable::NONE,
        )
        .ok()
    };
    let Some(path) = call(
        ACCOUNTS_PATH,
        ACCOUNTS,
        "FindUserByName",
        (me(),).to_variant(),
    )
    .and_then(|v| v.get::<(gtk4::glib::variant::ObjectPath,)>())
    .map(|(p,)| p.as_str().to_owned()) else {
        return true;
    };
    let property = |name: &str| {
        call(
            &path,
            "org.freedesktop.DBus.Properties",
            "Get",
            (USER_IFACE, name).to_variant(),
        )
        .and_then(|v| v.get::<(gtk4::glib::Variant,)>())
        .map(|(v,)| v)
    };
    let mode = property("PasswordMode").and_then(|v| v.get::<i32>());
    let locked = property("Locked").and_then(|v| v.get::<bool>());
    password_usable(mode, locked)
}

/// AccountsService's PasswordMode (0 regular, 1 set at next sign-in, 2 none) and Locked: true
/// when a password can be typed. Unknown counts as usable.
pub fn password_usable(mode: Option<i32>, locked: Option<bool>) -> bool {
    mode != Some(2) && locked != Some(true)
}

/// The person can open a lock: they have a PIN or a password (docs/18, "No PIN and no
/// password set").
pub fn can_unlock() -> bool {
    pin_status().is_some_and(|s| s.has_pin) || has_password()
}

/// The lock this session should start with (D145, D147): it opened without a PIN or password,
/// such as an automatic sign-in, the person's When the Device Wakes or Starts is not As I Left
/// It, and they have something to open it with. Sessions opened without one at Kore Ink's
/// greeter are already started locked by `koreink-session`.
pub fn lock_at_start() -> Option<SleepLock> {
    if in_image_setup() {
        return None;
    }
    let lock = sleep_lock(&ReadingMode::saved(), true)?;
    (!service_asked(session_service().as_deref()) && can_unlock()).then_some(lock)
}

/// Tell the compositor whether a lock lets the person read: their "Open Without a PIN, for
/// Reading Only". Sent when the shell starts and when the switch changes (D145).
pub fn tell_lock_kind() {
    let _ = crate::control::send(&serde_json::json!({
        "cmd": "lock-kind",
        "reading": ReadingMode::saved().on,
    }));
}

// ----- PIN -----

/// What `koreink-pin status` says about the person's own PIN.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PinStatus {
    /// A PIN is set.
    pub has_pin: bool,
    /// Wrong tries left before only the password works.
    pub left: u32,
    /// Seconds until the next try.
    pub wait: u64,
}

/// Read `koreink-pin status`'s lines.
pub fn parse_pin_status(out: &str) -> PinStatus {
    let mut s = PinStatus::default();
    for line in out.lines() {
        let mut w = line.split_whitespace();
        match (w.next(), w.next()) {
            (Some("pin"), Some(v)) => s.has_pin = v == "yes",
            (Some("left"), Some(v)) => s.left = v.parse().unwrap_or(0),
            (Some("wait"), Some(v)) => s.wait = v.parse().unwrap_or(0),
            _ => {}
        }
    }
    s
}

/// The person's own PIN, or `None` when `koreink-pin` is not installed.
pub fn pin_status() -> Option<PinStatus> {
    let out = std::process::Command::new(PIN_HELPER)
        .arg("status")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| parse_pin_status(&String::from_utf8_lossy(&out.stdout)))
}

/// Why a new PIN was not set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinRefused {
    /// Not 4 to 8 digits.
    Length,
    /// Too easy to guess.
    Simple,
    /// The password was not given, or was wrong.
    NotAllowed,
    /// `koreink-pin` is not installed or failed.
    Failed,
}

/// Check a new PIN before asking for a password: the same rules `koreink-pin` uses.
pub fn check_new_pin(pin: &str) -> Result<(), PinRefused> {
    if !(4..=8).contains(&pin.len()) || !pin.bytes().all(|b| b.is_ascii_digit()) {
        return Err(PinRefused::Length);
    }
    let d: Vec<i32> = pin.bytes().map(|b| i32::from(b - b'0')).collect();
    let steps: Vec<i32> = d.windows(2).map(|w| (w[1] - w[0]).rem_euclid(10)).collect();
    let first = steps.first().copied().unwrap_or(0);
    if steps.iter().all(|s| *s == first) && matches!(first, 0 | 1 | 9) {
        return Err(PinRefused::Simple);
    }
    if d.iter().enumerate().all(|(i, x)| d.get(i % 2) == Some(x)) {
        return Err(PinRefused::Simple);
    }
    Ok(())
}

/// Set (`Some`) or remove (`None`) the person's own PIN, through pkexec, which asks for their
/// password in the permission dialog. Runs `then` on the main loop with the outcome.
pub fn change_own_pin(pin: Option<String>, then: impl FnOnce(Result<(), PinRefused>) + 'static) {
    let (send, receive) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("koreink-pin".into())
        .spawn(move || {
            let _ = send.send(run_pin_helper(pin));
        });
    if spawned.is_err() {
        then(Err(PinRefused::Failed));
        return;
    }
    let mut then = Some(then);
    gtk4::glib::timeout_add_local(std::time::Duration::from_millis(200), move || match receive
        .try_recv()
    {
        Ok(answer) => {
            if let Some(t) = then.take() {
                t(answer);
            }
            gtk4::glib::ControlFlow::Break
        }
        Err(std::sync::mpsc::TryRecvError::Empty) => gtk4::glib::ControlFlow::Continue,
        Err(_) => gtk4::glib::ControlFlow::Break,
    });
}

fn run_pin_helper(pin: Option<String>) -> Result<(), PinRefused> {
    let verb = if pin.is_some() {
        "set-own"
    } else {
        "clear-own"
    };
    let mut child = std::process::Command::new("pkexec")
        .args([PIN_HELPER, verb])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|_| PinRefused::Failed)?;
    if let Some(mut stdin) = child.stdin.take() {
        if let Some(p) = &pin {
            let _ = stdin.write_all(p.as_bytes());
        }
        let _ = stdin.write_all(b"\n");
    }
    let out = child.wait_with_output().map_err(|_| PinRefused::Failed)?;
    match out.status.code() {
        Some(0) => Ok(()),
        Some(6) if String::from_utf8_lossy(&out.stdout).contains("simple") => {
            Err(PinRefused::Simple)
        }
        Some(6) => Err(PinRefused::Length),
        // pkexec: 126 the password was not given, 127 not allowed.
        Some(126 | 127) => Err(PinRefused::NotAllowed),
        _ => Err(PinRefused::Failed),
    }
}

// ----- Starting and signing in, through greetd -----

/// The root helper for what opens at start and the one tap at the greeter.
pub const START_HELPER: &str = "/usr/libexec/koreink/koreink-start"; // text-check: not for people (a path)

/// True when greetd shows "Who is reading?" here and the helper to change it is installed.
pub fn greeter_installed() -> bool {
    std::path::Path::new(koreink_start::GREETD_CONFIG).exists()
        && std::path::Path::new(START_HELPER).exists()
}

/// What opens when the device starts, from greetd's file.
pub fn when_started() -> koreink_start::Current {
    koreink_start::read(&std::fs::read_to_string(koreink_start::GREETD_CONFIG).unwrap_or_default())
}

/// Choose what opens when the device starts, for the person themselves. An administrator's
/// password is asked in the permission dialog.
pub fn set_when_started(
    start: koreink_start::Start,
    then: impl FnOnce(Result<(), Refused>) + 'static,
) {
    run_start_helper(vec!["when-started".into(), start.word().into()], then);
}

/// Let the person open at the greeter with one tap, in Reading mode, or stop it. Their own
/// password is asked in the permission dialog.
pub fn set_one_tap(on: bool, then: impl FnOnce(Result<(), Refused>) + 'static) {
    run_start_helper(
        vec!["one-tap".into(), if on { "on" } else { "off" }.into()],
        then,
    );
}

fn run_start_helper(args: Vec<String>, then: impl FnOnce(Result<(), Refused>) + 'static) {
    let (send, receive) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("koreink-start".into())
        .spawn(move || {
            let status = std::process::Command::new("pkexec")
                .arg(START_HELPER)
                .args(&args)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
            let answer = match status.map(|s| s.code()) {
                Ok(Some(0)) => Ok(()),
                // pkexec: 126 the password was not given, 127 not allowed; the helper: 7.
                Ok(Some(126 | 127 | 7)) => Err(Refused::NotAllowed),
                Ok(c) => Err(Refused::Failed(format!("{c:?}"))), // text-check: not for people (log)
                Err(e) => Err(Refused::Failed(e.to_string())),
            };
            let _ = send.send(answer);
        });
    if spawned.is_err() {
        then(Err(Refused::Failed(String::new())));
        return;
    }
    let mut then = Some(then);
    gtk4::glib::timeout_add_local(std::time::Duration::from_millis(200), move || match receive
        .try_recv()
    {
        Ok(answer) => {
            if let Some(t) = then.take() {
                t(answer);
            }
            gtk4::glib::ControlFlow::Break
        }
        Err(std::sync::mpsc::TryRecvError::Empty) => gtk4::glib::ControlFlow::Continue,
        Err(_) => gtk4::glib::ControlFlow::Break,
    });
}

/// Turn Reading mode on or off for the person. Where greetd asks who is reading, it is also the
/// one tap there, which needs their own password once; then it is saved.
pub fn turn_reading_mode(want: bool, then: impl FnOnce(Result<(), Refused>) + 'static) {
    let save = move || -> Result<(), Refused> {
        let path = crate::settings::path().ok_or_else(|| Refused::Failed(String::new()))?;
        let mut rm = ReadingMode::load(&path);
        rm.on = want;
        rm.save(&path).map_err(|e| Refused::Failed(e.to_string()))?;
        tell_lock_kind();
        Ok(())
    };
    if greeter_installed() && want != opens_without_secret(&me()) {
        set_one_tap(want, move |r| then(r.and_then(|()| save())));
    } else {
        then(save());
    }
}

/// True when this is first start on a ready-made image, before anyone has a user: the shell
/// runs as the temporary setup account and the marker is there (docs/18).
pub fn in_image_setup() -> bool {
    me() == koreink_start::SETUP_USER && std::path::Path::new(koreink_start::SETUP_PENDING).exists()
}

/// End first start on a new device: `user` gets `start` and setup's settings, and the
/// temporary account's rights end.
pub fn finish_image_setup(
    user: &str,
    start: koreink_start::Start,
    then: impl FnOnce(Result<(), Refused>) + 'static,
) {
    run_start_helper(
        vec!["setup".into(), user.to_owned(), start.word().into()],
        then,
    );
}

/// Sign out, so the greeter asks who is reading: Switch User (docs/18). logind ends this
/// session; the person's settings are saved as they change.
pub fn sign_out() -> bool {
    use gtk4::glib::variant::ToVariant;
    let Some(id) = std::env::var("XDG_SESSION_ID")
        .ok()
        .filter(|s| !s.is_empty())
    else {
        return false;
    };
    let Ok(c) = gtk4::gio::bus_get_sync(gtk4::gio::BusType::System, gtk4::gio::Cancellable::NONE)
    else {
        return false;
    };
    c.call_sync(
        Some("org.freedesktop.login1"),
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
        "TerminateSession",
        Some(&(id,).to_variant()),
        None,
        gtk4::gio::DBusCallFlags::NONE,
        5000,
        gtk4::gio::Cancellable::NONE,
    )
    .is_ok()
}

/// True when Switch User can work: a greeter to come back to, and a session logind knows.
pub fn can_switch_user() -> bool {
    std::path::Path::new(koreink_start::GREETD_CONFIG).exists()
        && std::env::var_os("XDG_SESSION_ID").is_some_and(|s| !s.is_empty())
}

// ----- Changing users, through AccountsService -----

/// Why a change to a user did not happen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Nobody gave a password in the permission dialog, or it was not allowed.
    NotAllowed,
    /// AccountsService is not running, or said no for another reason, in English.
    Failed(String),
}

const ACCOUNTS: &str = "org.freedesktop.Accounts";
const ACCOUNTS_PATH: &str = "/org/freedesktop/Accounts";
const USER_IFACE: &str = "org.freedesktop.Accounts.User";
/// Long enough for a person to type a password in the permission dialog.
const ASK_WAIT_MS: i32 = 5 * 60 * 1000;

fn refused(e: &gtk4::glib::Error) -> Refused {
    let name = gtk4::gio::DBusError::remote_error(e).map(|n| n.to_string());
    match name.as_deref() {
        Some(n) if n.ends_with("PermissionDenied") || n.ends_with("NotAuthorized") => {
            Refused::NotAllowed
        }
        _ => Refused::Failed(e.message().to_owned()),
    }
}

/// Call AccountsService on the system bus, letting polkit ask for a password in the permission
/// dialog; `then` gets the answer on the main loop.
fn accounts_call(
    path: &str,
    iface: &str,
    method: &str,
    args: gtk4::glib::Variant,
    then: impl FnOnce(Result<gtk4::glib::Variant, Refused>) + 'static,
) {
    use gtk4::gio;
    let path = path.to_owned();
    let iface = iface.to_owned();
    let method = method.to_owned();
    gio::bus_get(
        gio::BusType::System,
        gio::Cancellable::NONE,
        move |bus| match bus {
            Err(e) => then(Err(Refused::Failed(e.message().to_owned()))),
            Ok(bus) => bus.call(
                Some(ACCOUNTS),
                &path,
                &iface,
                &method,
                Some(&args),
                None,
                gio::DBusCallFlags::ALLOW_INTERACTIVE_AUTHORIZATION,
                ASK_WAIT_MS,
                gio::Cancellable::NONE,
                move |r| then(r.map_err(|e| refused(&e))),
            ),
        },
    );
}

/// Call a method of user `user`'s AccountsService object.
fn user_call(
    user: &str,
    method: &'static str,
    args: gtk4::glib::Variant,
    then: impl FnOnce(Result<(), Refused>) + 'static,
) {
    use gtk4::glib::variant::ToVariant;
    accounts_call(
        ACCOUNTS_PATH,
        ACCOUNTS,
        "FindUserByName",
        (user,).to_variant(),
        move |found| match found.map(|v| v.get::<(gtk4::glib::variant::ObjectPath,)>()) {
            Ok(Some((path,))) => {
                accounts_call(path.as_str(), USER_IFACE, method, args, move |r| {
                    then(r.map(|_| ()));
                });
            }
            Ok(None) => then(Err(Refused::Failed(String::new()))),
            Err(e) => then(Err(e)),
        },
    );
}

/// The `crypt` string of `password`, SHA-512 as the distributions use, made by `openssl`.
pub fn crypt(password: &str) -> Option<String> {
    let mut child = std::process::Command::new("openssl")
        .args(["passwd", "-6", "-stdin"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(password.as_bytes()).ok()?;
        stdin.write_all(b"\n").ok()?;
    }
    let out = child.wait_with_output().ok()?;
    let line = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (out.status.success() && line.starts_with("$6$")).then_some(line)
}

/// Add a user: `name` shown, `user` as the user name, an administrator or not, with
/// `password`. Needs an administrator's password.
pub fn add_user(
    name: &str,
    user: &str,
    admin: bool,
    password: Option<&str>,
    then: impl FnOnce(Result<(), Refused>) + 'static,
) {
    use gtk4::glib::variant::ToVariant;
    // No password: anyone holding the device signs in, as for Reader (docs/18).
    let crypted = match password {
        Some(p) => match crypt(p) {
            Some(c) => Some(c),
            None => {
                then(Err(Refused::Failed(String::new())));
                return;
            }
        },
        None => None,
    };
    let kind: i32 = i32::from(admin);
    accounts_call(
        ACCOUNTS_PATH,
        ACCOUNTS,
        "CreateUser",
        (user, name, kind).to_variant(),
        move |made| match made.map(|v| v.get::<(gtk4::glib::variant::ObjectPath,)>()) {
            Ok(Some((path,))) => match crypted {
                Some(c) => accounts_call(
                    path.as_str(),
                    USER_IFACE,
                    "SetPassword",
                    (c.as_str(), "").to_variant(),
                    move |r| then(r.map(|_| ())),
                ),
                // AccountsService's password mode 2: none.
                None => accounts_call(
                    path.as_str(),
                    USER_IFACE,
                    "SetPasswordMode",
                    (2i32,).to_variant(),
                    move |r| then(r.map(|_| ())),
                ),
            },
            Ok(None) => then(Err(Refused::Failed(String::new()))),
            Err(e) => then(Err(e)),
        },
    );
}

/// Remove `uid`'s user, keeping their files.
pub fn remove_user(uid: u32, then: impl FnOnce(Result<(), Refused>) + 'static) {
    use gtk4::glib::variant::ToVariant;
    accounts_call(
        ACCOUNTS_PATH,
        ACCOUNTS,
        "DeleteUser",
        (i64::from(uid), false).to_variant(),
        move |r| then(r.map(|_| ())),
    );
}

/// Make `user` an administrator or a standard user.
pub fn set_admin(user: &str, admin: bool, then: impl FnOnce(Result<(), Refused>) + 'static) {
    use gtk4::glib::variant::ToVariant;
    user_call(
        user,
        "SetAccountType",
        (i32::from(admin),).to_variant(),
        then,
    );
}

/// Change the name shown for `user`.
pub fn set_name(user: &str, name: &str, then: impl FnOnce(Result<(), Refused>) + 'static) {
    use gtk4::glib::variant::ToVariant;
    user_call(user, "SetRealName", (name,).to_variant(), then);
}

/// Change `user`'s password.
pub fn set_password(user: &str, password: &str, then: impl FnOnce(Result<(), Refused>) + 'static) {
    use gtk4::glib::variant::ToVariant;
    let Some(crypted) = crypt(password) else {
        then(Err(Refused::Failed(String::new())));
        return;
    };
    user_call(
        user,
        "SetPassword",
        (crypted.as_str(), "").to_variant(),
        then,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWD: &str = "root:x:0:0:root:/root:/bin/sh\n\
        daemon:x:1:1::/:/usr/sbin/nologin\n\
        noa:x:1001:1001:Noa Levi,,,:/home/noa:/bin/bash\n\
        ari:x:1000:1000:Ari:/home/ari:/bin/sh\n\
        backup:x:1002:1002::/home/b:/bin/false\n\
        kid:x:1003:1003::/home/kid:/bin/sh\n";
    const GROUP: &str = "root:x:0:\nwheel:x:10:ari\nsudo:x:27:\nkoreink-nopass:x:990:ari,kid\n";

    #[test]
    fn people_are_linux_users() {
        let p = people_from(PASSWD, GROUP);
        let users: Vec<&str> = p.iter().map(|p| p.user.as_str()).collect();
        assert_eq!(users, ["ari", "noa", "kid"]);
        assert_eq!(p[1].name, "Noa Levi");
        assert_eq!(p[2].name, "kid");
        assert!(p[0].admin && !p[1].admin);
        assert!(last_admin(&p, "ari"));
        assert!(!last_admin(&p, "noa"));
        assert_eq!(group_members(GROUP, NOPASS_GROUP), ["ari", "kid"]);
    }

    #[test]
    fn user_names() {
        assert!(valid_user_name("ari"));
        assert!(valid_user_name("_x-1"));
        assert!(!valid_user_name("Ari"));
        assert!(!valid_user_name("1ari"));
        assert!(!valid_user_name(""));
        assert_eq!(user_name_from("Ari Cohen"), "aricohen");
        assert_eq!(user_name_from("נועה"), "_");
        assert_eq!(user_name_from("2pac"), "_2pac");
    }

    #[test]
    fn pins_follow_koreink_pin() {
        for p in ["1234", "0000", "4321", "1212", "8901", "123"] {
            assert!(check_new_pin(p).is_err(), "{p}");
        }
        for p in ["2580", "1357", "90210"] {
            assert_eq!(check_new_pin(p), Ok(()), "{p}");
        }
    }

    #[test]
    fn pin_status_lines() {
        let s = parse_pin_status("pin yes\nleft 3\nwait 4\n");
        assert_eq!(
            s,
            PinStatus {
                has_pin: true,
                left: 3,
                wait: 4
            }
        );
        assert_eq!(parse_pin_status(""), PinStatus::default());
    }

    #[test]
    fn with_reading_mode_off_waking_asks_for_the_pin_alone_or_nothing() {
        let mut rm = ReadingMode::default();
        assert!(!rm.on);
        assert_eq!(rm.waking_choices(), [AfterSleep::AsLeft, AfterSleep::Ask]);
        for after in [AfterSleep::Reading, AfterSleep::Ask] {
            rm.after_sleep = after;
            assert_eq!(rm.when_waking(), AfterSleep::Ask);
            assert_eq!(
                sleep_lock(&rm, true),
                Some(SleepLock {
                    reading: false,
                    ask: true
                }),
                "{after:?}"
            );
            assert_eq!(sleep_lock(&rm, false), None, "nothing to unlock with");
        }
        // As I Left It: nothing is asked on waking or at the start (D147).
        rm.after_sleep = AfterSleep::AsLeft;
        assert_eq!(sleep_lock(&rm, true), None);
    }

    #[test]
    fn with_reading_mode_on_sleep_follows_after_sleep() {
        let mut rm = ReadingMode {
            on: true,
            ..ReadingMode::default()
        };
        rm.after_sleep = AfterSleep::AsLeft;
        assert_eq!(sleep_lock(&rm, true), None);
        rm.after_sleep = AfterSleep::Reading;
        assert_eq!(
            sleep_lock(&rm, true),
            Some(SleepLock {
                reading: true,
                ask: false
            })
        );
        rm.after_sleep = AfterSleep::Ask;
        assert_eq!(
            sleep_lock(&rm, true),
            Some(SleepLock {
                reading: false,
                ask: true
            })
        );
        assert_eq!(sleep_lock(&rm, false), None);
    }

    #[test]
    fn automatic_sign_ins_did_not_ask() {
        for s in [
            "koreink-greeter",
            "greetd",
            "gdm-password",
            "lightdm",
            "sddm",
            "login",
        ] {
            assert!(service_asked(Some(s)), "{s}");
        }
        for s in [
            "tinydm",
            "gdm-autologin",
            "lightdm-autologin",
            "sddm-autologin",
            "",
        ] {
            assert!(!service_asked(Some(s)), "{s}");
        }
        assert!(!service_asked(None));
    }

    #[test]
    fn a_password_is_usable_unless_told_otherwise() {
        assert!(password_usable(None, None));
        assert!(password_usable(Some(0), Some(false)));
        assert!(password_usable(Some(1), None));
        assert!(!password_usable(Some(2), Some(false)));
        assert!(!password_usable(Some(0), Some(true)));
    }

    #[test]
    fn reading_mode_is_kept() {
        let dir = std::env::temp_dir().join(format!("koreink-rm-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("shell.toml");
        assert_eq!(ReadingMode::load(&path), ReadingMode::default());
        let r = ReadingMode {
            on: true,
            books: Books::Folder(PathBuf::from("/home/ari/Books/Lend")),
            catalog: false,
            plugins: true,
            new_wifi: true,
            after_sleep: AfterSleep::Ask,
        };
        r.save(&path).unwrap();
        assert_eq!(ReadingMode::load(&path), r);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
