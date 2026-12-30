// SPDX-License-Identifier: MIT OR Apache-2.0
//! `koreink-auth`: is this the person's own PIN or password? (docs/18, "How it is enforced").
//!
//! The compositor starts it when someone leaves Reading mode, writes what was typed to its
//! standard input, and unlocks only when it ends with status 0. It asks PAM, through the
//! `koreink-unlock` service, exactly as the login screen does; that file tries the PIN first
//! (`koreink-pin`, through `pam_exec`) and then the password (`pam_unix`, which uses its own
//! helper to read the password file). It always checks the user it runs as, never one it is
//! told, so it cannot be used to guess someone else's secret.
//!
//! Exit status: 0 right, 1 wrong, 2 misuse, 3 PAM could not be started.

#![deny(unsafe_code)]

mod pam;

use std::io::Read as _;
use std::process::ExitCode;

/// The PAM service: `/etc/pam.d/koreink-unlock`.
const SERVICE: &str = "koreink-unlock"; // text-check: not for people (a PAM service)
/// The longest secret read.
const MAX: u64 = 4096;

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

fn main() -> ExitCode {
    if std::env::args().len() != 1 {
        eprintln!("usage: koreink-auth < SECRET"); // text-check: not for people (usage)
        return ExitCode::from(2);
    }
    let Some(user) = user_name(rustix::process::getuid().as_raw()) else {
        return ExitCode::from(2);
    };
    let mut input = Vec::new();
    let _ = std::io::stdin().lock().take(MAX).read_to_end(&mut input);
    let end = input
        .iter()
        .position(|b| matches!(b, 0 | b'\n'))
        .unwrap_or(input.len());
    input.truncate(end);
    if input.is_empty() {
        return ExitCode::from(1);
    }
    let answer = pam::authenticate(SERVICE, &user, &input);
    // Do not keep the secret around longer than needed.
    input.iter_mut().for_each(|b| *b = 0);
    match answer {
        pam::Answer::Right => ExitCode::SUCCESS,
        pam::Answer::Wrong => ExitCode::from(1),
        pam::Answer::CannotStart => ExitCode::from(3),
    }
}
