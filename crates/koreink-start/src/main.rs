// SPDX-License-Identifier: MIT OR Apache-2.0
//! `koreink-start`: the two root steps of signing in (docs/18, "Starting and signing in"), run
//! by the shell through pkexec for the person who asked, never for anyone else.
//!
//! ```text
//! koreink-start when-started reading|ask|everything   # administrators: what opens at start
//! koreink-start one-tap on|off                         # the person's own one tap at the greeter
//! koreink-start setup USER reading|ask|everything      # end of first start on a new device
//! koreink-start set-zone AREA/CITY                     # the time zone, where timedated is not
//! ```
//!
//! `setup` is only for the temporary account first start runs as on a ready-made image
//! (`koreink-setup`), and only while `/var/lib/koreink/setup-pending` is there. It gives the
//! person it made what they chose at start, gives them setup's settings file (language and
//! the like) so their own first start goes on in their language, and removes the marker, which
//! ends the temporary account's rights (`50-koreink-setup.rules`).
//!
//! `when-started` writes greetd's `initial_session` for the caller (`koreink_start::set`).
//! `one-tap` puts the caller in `koreink-nopass`, or takes them out; members open at the greeter
//! without a PIN and their session always starts locked in Reading mode.
//!
//! `set-zone` points `/etc/localtime` at a zone that tzdata has, for systems without
//! `systemd-timedated`, such as Alpine (docs/25, D109). It also writes `/etc/timezone`.
//!
//! Exit status: 0 done, 2 misuse, 7 not allowed, 8 cannot read or write, 9 no greetd.

#![forbid(unsafe_code)]

use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

use koreink_start::{
    GREETD_CONFIG, LOCALTIME, ONE_TAP_GROUP, SETUP_PENDING, SETUP_USER, Start, ZONEINFO,
};

/// The longest settings file handed over.
const MAX_SETTINGS: u64 = 256 * 1024;

/// Programs that add a user to a group and take them out: shadow's on Debian, BusyBox's on
/// Alpine.
const GPASSWD: [&str; 2] = ["/usr/bin/gpasswd", "/usr/sbin/gpasswd"]; // text-check: not for people (paths)
const ADDGROUP: [&str; 2] = ["/usr/sbin/addgroup", "/usr/bin/addgroup"]; // text-check: not for people (paths)
const DELGROUP: [&str; 2] = ["/usr/sbin/delgroup", "/usr/bin/delgroup"]; // text-check: not for people (paths)

fn code(n: u8) -> ExitCode {
    ExitCode::from(n)
}

/// A line of `/etc/passwd`: name, ids and home.
#[derive(Debug, Clone)]
struct Account {
    name: String,
    uid: u32,
    gid: u32,
    home: std::path::PathBuf,
}

fn account(name: &str) -> Option<Account> {
    let passwd = std::fs::read_to_string("/etc/passwd").ok()?; // text-check: not for people (a path)
    passwd.lines().find_map(|line| {
        let f: Vec<&str> = line.split(':').collect();
        if f.first() != Some(&name) || f.len() < 7 {
            return None;
        }
        Some(Account {
            name: name.to_owned(),
            uid: f.get(2)?.parse().ok()?,
            gid: f.get(3)?.parse().ok()?,
            home: std::path::PathBuf::from(f.get(5)?),
        })
    })
}

/// The name of the user with id `uid`, from `/etc/passwd`.
fn user_name(uid: u32) -> Option<String> {
    let passwd = std::fs::read_to_string("/etc/passwd").ok()?; // text-check: not for people (a path)
    passwd.lines().find_map(|line| {
        let mut f = line.split(':');
        let name = f.next()?;
        let id = f.nth(1)?.parse::<u32>().ok()?;
        (id == uid).then(|| name.to_owned())
    })
}

/// The person who ran pkexec, when this runs as root through it.
fn caller() -> Option<String> {
    if !rustix::process::geteuid().is_root() {
        return None;
    }
    let uid = std::env::var("PKEXEC_UID").ok()?.parse::<u32>().ok()?;
    user_name(uid).filter(|u| koreink_start::valid_user(u))
}

fn first_existing(paths: &[&'static str]) -> Option<&'static str> {
    paths.iter().copied().find(|p| Path::new(p).exists())
}

/// End of first start on a new device: `person` gets `start`, the one tap if it is Reading
/// mode, and setup's settings file; then the temporary account's rights end.
fn setup(caller: &str, person: &str, start: Start) -> ExitCode {
    if caller != SETUP_USER || !Path::new(SETUP_PENDING).exists() {
        return code(7);
    }
    let Some(who) = account(person).filter(|a| a.uid >= 1000 && a.uid < 60000) else {
        return code(2);
    };
    let done = when_started(&who.name, start);
    if done != ExitCode::SUCCESS {
        return done;
    }
    if start == Start::Reading {
        let tapped = one_tap(&who.name, true);
        if tapped != ExitCode::SUCCESS {
            return tapped;
        }
    }
    if let Some(from) = account(SETUP_USER) {
        hand_over_settings(&from, &who);
    }
    if std::fs::remove_file(SETUP_PENDING).is_err() {
        return code(8);
    }
    ExitCode::SUCCESS
}

/// Copy setup's `shell.toml` to `to`'s own, unless they have one. Read without following links
/// and only when it is setup's own plain file, so the temporary account cannot hand over a
/// file it could not read itself.
fn hand_over_settings(from: &Account, to: &Account) {
    use rustix::fs::{Mode, OFlags};
    let rel = ".config/koreink/shell.toml"; // text-check: not for people (a path)
    let target = to.home.join(rel);
    if target.exists() {
        return;
    }
    let Ok(fd) = rustix::fs::open(
        from.home.join(rel),
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    ) else {
        return;
    };
    let Ok(st) = rustix::fs::fstat(&fd) else {
        return;
    };
    let regular =
        rustix::fs::FileType::from_raw_mode(st.st_mode) == rustix::fs::FileType::RegularFile;
    if !regular || st.st_uid != from.uid {
        return;
    }
    let mut text = String::new();
    let file = std::fs::File::from(fd);
    if std::io::Read::read_to_string(&mut std::io::Read::take(file, MAX_SETTINGS), &mut text)
        .is_err()
    {
        return;
    }
    // Where setup was is not the person's own first start.
    let kept: String = text
        .lines()
        .filter(|l| !l.trim_start().starts_with("setup_"))
        .map(|l| format!("{l}\n"))
        .collect();
    let config = to.home.join(".config");
    let dir = config.join("koreink");
    for d in [&config, &dir] {
        if !d.exists() && std::fs::create_dir(d).is_ok() {
            let _ = std::os::unix::fs::chown(d, Some(to.uid), Some(to.gid));
        }
    }
    if std::fs::write(&target, kept).is_ok() {
        let _ = std::os::unix::fs::chown(&target, Some(to.uid), Some(to.gid));
    }
}

fn when_started(user: &str, start: Start) -> ExitCode {
    let Ok(old) = std::fs::read_to_string(GREETD_CONFIG) else {
        return code(9);
    };
    let Ok(new) = koreink_start::set(&old, user, start) else {
        return code(8);
    };
    // Written beside it, then moved over it, so a power cut leaves one whole file.
    let tmp = format!("{GREETD_CONFIG}.koreink"); // text-check: not for people (a path)
    let written = std::fs::write(&tmp, new)
        .and_then(|()| {
            std::fs::set_permissions(&tmp, std::os::unix::fs::PermissionsExt::from_mode(0o644))
        })
        .and_then(|()| std::fs::File::open(&tmp)?.sync_all())
        .and_then(|()| std::fs::rename(&tmp, GREETD_CONFIG));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
        return code(8);
    }
    ExitCode::SUCCESS
}

fn one_tap(user: &str, on: bool) -> ExitCode {
    let command = if let Some(g) = first_existing(&GPASSWD) {
        let mut c = Command::new(g);
        c.args([if on { "-a" } else { "-d" }, user, ONE_TAP_GROUP]);
        c
    } else if let Some(g) = first_existing(if on { &ADDGROUP } else { &DELGROUP }) {
        let mut c = Command::new(g);
        c.args([user, ONE_TAP_GROUP]);
        c
    } else {
        return code(8);
    };
    let mut command = command;
    let done = command
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    match done {
        Ok(s) if s.success() => ExitCode::SUCCESS,
        // Taking out someone who is not in the group is done already.
        Ok(_) if !on && !in_group(user) => ExitCode::SUCCESS,
        _ => code(8),
    }
}

fn in_group(user: &str) -> bool {
    std::fs::read_to_string("/etc/group") // text-check: not for people (a path)
        .unwrap_or_default()
        .lines()
        .find(|l| l.split(':').next() == Some(ONE_TAP_GROUP))
        .and_then(|l| l.split(':').nth(3))
        .is_some_and(|m| m.split(',').any(|u| u == user))
}

/// Point the system's time zone at `zone`, which must be a file tzdata has.
fn set_zone(zone: &str) -> ExitCode {
    let file = Path::new(ZONEINFO).join(zone);
    // A name check, then the file itself: a real file, and still inside zoneinfo once links
    // are followed.
    let inside = std::fs::canonicalize(&file)
        .ok()
        .zip(std::fs::canonicalize(ZONEINFO).ok())
        .is_some_and(|(f, root)| f.starts_with(root) && f.is_file());
    if !inside {
        return code(2);
    }
    // Made beside it, then moved over it, so the system always has a zone.
    let tmp = format!("{LOCALTIME}.koreink"); // text-check: not for people (a path)
    let _ = std::fs::remove_file(&tmp);
    let linked =
        std::os::unix::fs::symlink(&file, &tmp).and_then(|()| std::fs::rename(&tmp, LOCALTIME));
    if linked.is_err() {
        let _ = std::fs::remove_file(&tmp);
        return code(8);
    }
    let _ = std::fs::write("/etc/timezone", format!("{zone}\n")); // text-check: not for people (a path)
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let Some(user) = caller() else {
        return code(7);
    };
    match args.as_slice() {
        ["when-started", what] => match Start::from_word(what) {
            Some(s) => when_started(&user, s),
            None => code(2),
        },
        ["set-zone", zone] if koreink_start::valid_zone(zone) => set_zone(zone),
        ["one-tap", "on"] => one_tap(&user, true),
        ["one-tap", "off"] => one_tap(&user, false),
        ["setup", person, what] if koreink_start::valid_user(person) => {
            match Start::from_word(what) {
                Some(s) => setup(&user, person, s),
                None => code(2),
            }
        }
        _ => code(2),
    }
}
