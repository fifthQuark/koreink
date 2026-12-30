// SPDX-License-Identifier: MIT OR Apache-2.0
//! `koreink-start`: the two root steps of signing in (docs/18, "Starting and signing in"), run
//! by the shell through pkexec for the person who asked, never for anyone else.
//!
//! ```text
//! koreink-start when-started reading|ask|everything   # administrators: what opens at start
//! koreink-start one-tap on|off                         # the person's own one tap at the greeter
//! ```
//!
//! `when-started` writes greetd's `initial_session` for the caller (`koreink_start::set`).
//! `one-tap` puts the caller in `koreink-nopass`, or takes them out; members open at the greeter
//! without a PIN and their session always starts locked in Reading mode.
//!
//! Exit status: 0 done, 2 misuse, 7 not allowed, 8 cannot read or write, 9 no greetd.

#![forbid(unsafe_code)]

use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

use koreink_start::{GREETD_CONFIG, ONE_TAP_GROUP, Start};

/// Programs that add a user to a group and take them out: shadow's on Debian, BusyBox's on
/// Alpine.
const GPASSWD: [&str; 2] = ["/usr/bin/gpasswd", "/usr/sbin/gpasswd"]; // text-check: not for people (paths)
const ADDGROUP: [&str; 2] = ["/usr/sbin/addgroup", "/usr/bin/addgroup"]; // text-check: not for people (paths)
const DELGROUP: [&str; 2] = ["/usr/sbin/delgroup", "/usr/bin/delgroup"]; // text-check: not for people (paths)

fn code(n: u8) -> ExitCode {
    ExitCode::from(n)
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
        ["one-tap", "on"] => one_tap(&user, true),
        ["one-tap", "off"] => one_tap(&user, false),
        _ => code(2),
    }
}
