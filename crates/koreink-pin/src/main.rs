// SPDX-License-Identifier: MIT OR Apache-2.0
//! `koreink-pin`: checks and changes Kore Ink PINs (docs/18, "PIN").
//!
//! ```text
//! koreink-pin check            # from pam_exec expose_authtok: the PIN of PAM_USER on stdin
//! koreink-pin password-used    # from pam_exec expose_authtok, after the password worked
//! koreink-pin status           # the caller's own: "pin yes|no", "left N", "wait S"
//! koreink-pin set-own          # through pkexec: the caller's new PIN on stdin
//! koreink-pin clear-own        # through pkexec: remove the caller's PIN
//! koreink-pin set USER         # through pkexec, for an administrator: USER's new PIN on stdin
//! koreink-pin clear USER       # through pkexec, for an administrator
//! ```
//!
//! **How it is installed.** Owned by root, group `koreink-pin`, mode 2755 (set-group-id), so it
//! can read and count tries in [`koreink_pin::DIR`] (root, group `koreink-pin`, 2770) while the
//! lock screen runs it as the person. Run as anyone but root, it only ever looks at the caller's
//! own user, whatever `PAM_USER` says, so a program cannot use it to guess someone else's PIN,
//! and every check it makes counts against the same tries.
//!
//! `password-used` checks the password itself with Linux-PAM's `unix_chkpwd`, the same helper
//! `pam_unix` uses, before it gives the PIN back; so calling it by hand cannot clear the tries.
//!
//! Exit status: 0 right or done, 1 wrong, 2 misuse, 3 wait, 4 password only, 5 no PIN,
//! 6 refused new PIN, 7 not allowed, 8 cannot read or write.

#![forbid(unsafe_code)]

use std::io::{Read as _, Write as _};
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

use koreink_pin::{Answer, Refused};

/// The longest standard input read: a password, with room to spare.
const MAX_INPUT: u64 = 4096;
/// Where Linux-PAM keeps its password helper, on Debian and on Alpine.
const CHKPWD: [&str; 3] = [
    "/usr/sbin/unix_chkpwd", // text-check: not for people (a path)
    "/sbin/unix_chkpwd",     // text-check: not for people (a path)
    "/usr/bin/unix_chkpwd",  // text-check: not for people (a path)
];

fn code(n: u8) -> ExitCode {
    ExitCode::from(n)
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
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

/// The user a check is for. Root (greetd) may name any user through `PAM_USER`; anyone else
/// gets their own user and nothing else.
fn target_user() -> Option<String> {
    let real = rustix::process::getuid();
    let own = user_name(real.as_raw());
    if real.is_root() {
        return std::env::var("PAM_USER").ok().or(own);
    }
    let own = own?;
    match std::env::var("PAM_USER") {
        Ok(asked) if asked != own => None,
        _ => Some(own),
    }
}

/// The user who ran pkexec.
fn pkexec_caller() -> Option<String> {
    let uid = std::env::var("PKEXEC_UID").ok()?.parse::<u32>().ok()?;
    user_name(uid)
}

fn read_stdin() -> Vec<u8> {
    let mut buf = Vec::new();
    let _ = std::io::stdin()
        .lock()
        .take(MAX_INPUT)
        .read_to_end(&mut buf);
    buf
}

/// True when Linux-PAM's own helper says `password` is `user`'s password.
fn password_right(user: &str, password: &[u8]) -> bool {
    let Some(helper) = CHKPWD.iter().find(|p| Path::new(p).exists()) else {
        return false;
    };
    let secret = password
        .iter()
        .position(|b| *b == 0)
        .map_or(password, |end| password.get(..end).unwrap_or_default());
    let Ok(mut child) = Command::new(helper)
        .args([user, "nonull"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .env_clear()
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        // unix_chkpwd reads the password up to a NUL.
        let _ = stdin.write_all(secret);
        let _ = stdin.write_all(&[0]);
    }
    child.wait().is_ok_and(|s| s.success())
}

fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let dir = Path::new(koreink_pin::DIR);
    match args.as_slice() {
        ["check"] => check(dir),
        ["password-used"] => password_used(dir),
        ["status"] => status(dir),
        ["set-own"] => change(dir, pkexec_caller(), true),
        ["clear-own"] => change(dir, pkexec_caller(), false),
        ["set", user] => change(dir, Some((*user).to_owned()), true),
        ["clear", user] => change(dir, Some((*user).to_owned()), false),
        _ => {
            eprintln!(
                "usage: koreink-pin check|password-used|status|set-own|clear-own|set USER|clear USER"
            ); // text-check: not for people (usage)
            code(2)
        }
    }
}

fn check(dir: &Path) -> ExitCode {
    let Some(user) = target_user() else {
        return code(7);
    };
    let input = read_stdin();
    let Some(pin) = koreink_pin::read_secret(&input) else {
        return code(1);
    };
    match koreink_pin::check(dir, &user, pin, now()) {
        Ok(Answer::Right) => code(0),
        Ok(Answer::Wrong { .. }) => code(1),
        Ok(Answer::Wait(_)) => code(3),
        Ok(Answer::PasswordOnly) => code(4),
        Ok(Answer::NoPin) => code(5),
        Err(_) => code(8),
    }
}

fn password_used(dir: &Path) -> ExitCode {
    let Some(user) = target_user() else {
        return code(7);
    };
    let input = read_stdin();
    if !password_right(&user, &input) {
        return code(1);
    }
    match koreink_pin::password_used(dir, &user) {
        Ok(()) => code(0),
        Err(_) => code(8),
    }
}

fn status(dir: &Path) -> ExitCode {
    let Some(user) = target_user() else {
        return code(7);
    };
    match koreink_pin::status(dir, &user, now()) {
        Ok(s) => {
            // Lines for the shell, not for people.
            say(if s.has_pin { "pin yes" } else { "pin no" }); // text-check: not for people
            say(&format!("left {}", s.left)); // text-check: not for people
            say(&format!("wait {}", s.wait.as_secs())); // text-check: not for people
            code(0)
        }
        Err(_) => code(8),
    }
}

/// Set or clear a PIN, as root. pkexec's policy decides who may: the caller's own needs the
/// caller's password, another user's an administrator's.
fn change(dir: &Path, user: Option<String>, set: bool) -> ExitCode {
    if !rustix::process::geteuid().is_root() {
        return code(7);
    }
    let Some(user) = user.filter(|u| koreink_pin::valid_user(u) && user_exists(u)) else {
        return code(2);
    };
    if let Err(e) = std::fs::create_dir_all(dir) {
        let _ = e;
        return code(8);
    }
    if !set {
        return match koreink_pin::clear(dir, &user) {
            Ok(()) => code(0),
            Err(_) => code(8),
        };
    }
    let input = read_stdin();
    let Some(pin) = koreink_pin::read_secret(&input) else {
        say("refused length"); // text-check: not for people
        return code(6);
    };
    if let Err(r) = koreink_pin::check_new(pin) {
        say(match r {
            Refused::Length => "refused length", // text-check: not for people
            Refused::NotDigits => "refused digits", // text-check: not for people
            Refused::Simple => "refused simple", // text-check: not for people
        });
        return code(6);
    }
    match koreink_pin::set(dir, &user, pin) {
        Ok(()) => code(0),
        Err(_) => code(8),
    }
}

fn user_exists(user: &str) -> bool {
    std::fs::read_to_string("/etc/passwd") // text-check: not for people (a path)
        .is_ok_and(|p| p.lines().any(|l| l.split(':').next() == Some(user)))
}
