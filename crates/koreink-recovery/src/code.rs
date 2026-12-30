// SPDX-License-Identifier: MIT OR Apache-2.0
//! Recovery codes (`docs/23`, "A forgotten password"): 16 digits a person writes down, which
//! set a new password once when the old one is forgotten.
//!
//! **What is stored,** in [`DIR`], which only root can read:
//!
//! - `USER.code`: an Argon2id hash of the code, as `koreink-pin` makes for a PIN.
//! - `USER.tries`: wrong tries and when the last one was, as two numbers.
//!
//! **Wrong tries.** Each makes the next one wait longer (1, 2, 4, 8 seconds, up to 30). After
//! [`MAX_TRIES`] the code is refused, without being checked, until [`LOCKED_FOR`] has passed since
//! the last one; then the count starts again. A right code is used up.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// Where codes are kept on a device, readable only by root.
pub const DIR: &str = "/var/lib/koreink/recovery"; // text-check: not for people (a path)
/// Digits in a code.
pub const DIGITS: usize = 16;
/// Wrong tries before the code is refused for a while.
pub const MAX_TRIES: u32 = 5;
/// How long the code is refused after [`MAX_TRIES`] wrong tries.
pub const LOCKED_FOR: Duration = Duration::from_secs(3600);
/// Longest wait between two tries.
const MAX_WAIT: Duration = Duration::from_secs(30);
/// Longest stored file read.
const MAX_FILE: u64 = 512;

/// Something went wrong reading or writing.
#[derive(Debug)]
pub enum Error {
    /// Not a user name Kore Ink accepts.
    BadUser,
    /// The system could not be asked for random numbers, or a file could not be read or written.
    Io(std::io::Error),
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        Error::Io(e)
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::BadUser => f.write_str("not a user name"), // text-check: not for people (log)
            Error::Io(e) => e.fmt(f),
        }
    }
}

/// What checking a code says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// Right. The code is used up.
    Right,
    /// Wrong; this many tries are left before it is refused for a while.
    Wrong {
        /// Tries left.
        left: u32,
    },
    /// Too soon after a wrong try: wait this long.
    Wait(Duration),
    /// Too many wrong tries: refused for this long.
    Refused(Duration),
    /// This user has no code.
    NoCode,
}

/// A new code: [`DIGITS`] random digits.
pub fn new_code() -> Result<String, Error> {
    let mut code = String::with_capacity(DIGITS);
    let mut buf = [0u8; 32];
    while code.len() < DIGITS {
        rustix::rand::getrandom(&mut buf, rustix::rand::GetRandomFlags::empty())
            .map_err(|e| Error::Io(e.into()))?;
        // 250 is a multiple of 10, so every digit is as likely.
        for b in buf.iter().filter(|b| **b < 250) {
            if code.len() == DIGITS {
                break;
            }
            code.push(char::from(b'0' + b % 10));
        }
    }
    Ok(code)
}

/// `code` in four groups of four, as it is shown and written down.
pub fn shown(code: &str) -> String {
    let digits: Vec<char> = code.chars().collect();
    digits
        .chunks(4)
        .map(|c| c.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The digits of a typed code, without spaces; `None` unless it is [`DIGITS`] digits.
pub fn typed(text: &str) -> Option<String> {
    let digits: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    (digits.len() == DIGITS && digits.chars().all(|c| c.is_ascii_digit())).then_some(digits)
}

fn paths(dir: &Path, user: &str) -> Result<(PathBuf, PathBuf), Error> {
    if !koreink_pin::valid_user(user) {
        return Err(Error::BadUser);
    }
    Ok((
        dir.join(format!("{user}.code")), // text-check: not for people (a file name)
        dir.join(format!("{user}.tries")), // text-check: not for people (a file name)
    ))
}

fn read_small(path: &Path) -> Result<Option<String>, Error> {
    use std::io::Read as _;
    match std::fs::File::open(path) {
        Ok(f) => {
            let mut s = String::new();
            f.take(MAX_FILE).read_to_string(&mut s)?;
            Ok(Some(s))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn write_whole(path: &Path, text: &str) -> Result<(), Error> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    let tmp = path.with_extension("new");
    let _ = std::fs::remove_file(&tmp);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

fn remove(path: &Path) -> Result<(), Error> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// True when `user` has a code in `dir`.
pub fn has(dir: &Path, user: &str) -> Result<bool, Error> {
    let (code, _) = paths(dir, user)?;
    Ok(read_small(&code)?.is_some())
}

/// Keep `code` for `user` in `dir`, replacing any other, with no wrong tries.
pub fn set(dir: &Path, user: &str, code: &str) -> Result<(), Error> {
    let (code_path, tries) = paths(dir, user)?;
    let h = koreink_pin::hash(code).map_err(|_| Error::Io(std::io::Error::other("hash")))?; // text-check: not for people (an error kind)
    write_whole(&code_path, &format!("{h}\n"))?;
    remove(&tries)
}

/// Remove the code of `user` from `dir`.
pub fn clear(dir: &Path, user: &str) -> Result<(), Error> {
    let (code, tries) = paths(dir, user)?;
    remove(&code)?;
    remove(&tries)
}

/// Check `typed` for `user` in `dir` at `now` (seconds since 1970), counting a wrong try. A right
/// code is removed, so it works once.
pub fn check(dir: &Path, user: &str, typed: &str, now: u64) -> Result<Answer, Error> {
    let (code_path, tries_path) = paths(dir, user)?;
    let Some(stored) = read_small(&code_path)? else {
        return Ok(Answer::NoCode);
    };
    let mut tries = read_small(&tries_path)?
        .map(|t| koreink_pin::Tries::parse(&t))
        .unwrap_or_default();
    let since = Duration::from_secs(now.saturating_sub(tries.last));
    if tries.wrong >= MAX_TRIES {
        if now >= tries.last && since >= LOCKED_FOR {
            tries = koreink_pin::Tries::default();
        } else {
            return Ok(Answer::Refused(LOCKED_FOR.saturating_sub(since)));
        }
    }
    let wait = tries.wait(now).min(MAX_WAIT);
    if !wait.is_zero() {
        return Ok(Answer::Wait(wait));
    }
    // Counted before checking, so stopping halfway never saves a try.
    let counted = koreink_pin::Tries {
        wrong: tries.wrong.saturating_add(1),
        last: now,
    };
    write_whole(
        &tries_path,
        &format!("{} {}\n", counted.wrong, counted.last), // text-check: not for people (numbers)
    )?;
    let right = self::typed(typed).is_some_and(|t| koreink_pin::matches(&stored, &t));
    if right {
        clear(dir, user)?;
        return Ok(Answer::Right);
    }
    Ok(Answer::Wrong {
        left: MAX_TRIES.saturating_sub(counted.wrong),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "koreink-code-{name}-{}", // text-check: not for people (a folder name)
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn codes_are_sixteen_digits() {
        let a = new_code().unwrap();
        let b = new_code().unwrap();
        assert_eq!(a.len(), DIGITS);
        assert!(a.chars().all(|c| c.is_ascii_digit()));
        assert_ne!(a, b);
        assert_eq!(shown("1234567812345678"), "1234 5678 1234 5678");
        assert_eq!(
            typed("1234 5678 1234 5678").as_deref(),
            Some("1234567812345678")
        );
        assert_eq!(typed("1234"), None);
        assert_eq!(typed("123456781234567x"), None);
    }

    #[test]
    fn a_code_works_once() {
        let dir = temp("once");
        let code = new_code().unwrap();
        assert_eq!(check(&dir, "erez", &code, 100).unwrap(), Answer::NoCode);
        set(&dir, "erez", &code).unwrap();
        assert!(has(&dir, "erez").unwrap());
        assert_eq!(
            check(&dir, "erez", &shown(&code), 100).unwrap(),
            Answer::Right
        );
        assert!(!has(&dir, "erez").unwrap());
        assert_eq!(check(&dir, "erez", &code, 200).unwrap(), Answer::NoCode);
        assert!(matches!(set(&dir, "../root", &code), Err(Error::BadUser)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn wrong_tries_wait_then_refuse_for_an_hour() {
        let dir = temp("tries");
        let code = new_code().unwrap();
        set(&dir, "erez", &code).unwrap();
        let wrong = "0000000000000000";
        let mut now = 1000;
        for left in (0..MAX_TRIES).rev() {
            assert_eq!(
                check(&dir, "erez", wrong, now).unwrap(),
                Answer::Wrong { left }
            );
            // Right away again: wait.
            if left > 0 {
                assert!(matches!(
                    check(&dir, "erez", wrong, now).unwrap(),
                    Answer::Wait(_)
                ));
            }
            now += 60;
        }
        // Even the right code is refused now.
        assert!(matches!(
            check(&dir, "erez", &code, now).unwrap(),
            Answer::Refused(_)
        ));
        now += LOCKED_FOR.as_secs();
        assert_eq!(check(&dir, "erez", &code, now).unwrap(), Answer::Right);
        let _ = std::fs::remove_dir_all(dir);
    }
}
