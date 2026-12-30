// SPDX-License-Identifier: MIT OR Apache-2.0
//! PINs for Kore Ink (docs/18, "PIN"): 4 to 8 digits, kept as a slow salted hash, with a count
//! of wrong tries that survives a restart.
//!
//! Ordinary Linux programs never learn that a PIN exists. Only `koreink-pin`, started by
//! `pam_exec` from the PAM files of the greeter and the lock (`koreink-greeter`,
//! `koreink-unlock`), checks one. This crate is the part that can be tested without root:
//! every function takes the folder it works in.
//!
//! **What is stored,** in one folder that only root and the `koreink-pin` group can read:
//!
//! - `USER.pin`: one line, an Argon2id hash in the PHC string format. Written by root only.
//! - `USER.tries`: the wrong tries since the last right one, and when the last one was, as two
//!   numbers. Written by the checker.
//!
//! **Wrong tries.** Each wrong try makes the next one wait longer (1, 2, 4, 8 seconds). After
//! [`MAX_TRIES`] wrong tries the PIN is refused, without being checked, until the password has
//! been used once ([`password_used`]). The count is kept in a file, so a restart does not clear
//! it. A 4-digit PIN can still be guessed by someone who copies the hash file, so a PIN must
//! never unlock encryption.

#![forbid(unsafe_code)]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};

/// Shortest PIN.
pub const MIN_LEN: usize = 4;
/// Longest PIN.
pub const MAX_LEN: usize = 8;
/// Wrong tries before only the password works.
pub const MAX_TRIES: u32 = 5;
/// Where PINs are kept on a device. Only root and the `koreink-pin` group can read it.
pub const DIR: &str = "/var/lib/koreink/pin";
/// Longest stored line read back. A real hash is about 100 bytes.
const MAX_FILE: u64 = 512;
/// Longest wait between tries.
const MAX_WAIT: Duration = Duration::from_secs(30);

/// Why a new PIN is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// Not 4 to 8 characters.
    Length,
    /// Something other than the digits 0 to 9.
    NotDigits,
    /// Too easy to guess: one digit repeated, a run up or down, or two digits taking turns.
    Simple,
}

/// Check that `pin` may be chosen as a new PIN.
pub fn check_new(pin: &str) -> Result<(), Refused> {
    if !pin.chars().all(|c| c.is_ascii_digit()) {
        return Err(Refused::NotDigits);
    }
    let digits: Vec<i8> = pin.bytes().map(|b| (b - b'0') as i8).collect();
    if !(MIN_LEN..=MAX_LEN).contains(&digits.len()) {
        return Err(Refused::Length);
    }
    let steps: Vec<i8> = digits.windows(2).map(|w| w[1] - w[0]).collect();
    // 0000, 1234, 9876, and 8901 or 2109 (runs that wrap past 9).
    let same_step = steps
        .iter()
        .all(|s| s.rem_euclid(10) == steps.first().copied().unwrap_or(0).rem_euclid(10));
    let simple_step = steps
        .first()
        .is_some_and(|s| matches!(s.rem_euclid(10), 0 | 1 | 9));
    if same_step && simple_step {
        return Err(Refused::Simple);
    }
    // 1212, 9090: two digits taking turns.
    if digits
        .iter()
        .enumerate()
        .all(|(i, d)| digits.get(i % 2) == Some(d))
    {
        return Err(Refused::Simple);
    }
    Ok(())
}

/// A user name safe to use as a file name: what `useradd` accepts, and nothing else.
pub fn valid_user(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && !name.starts_with('-')
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

/// What went wrong while reading or writing the folder.
#[derive(Debug)]
pub enum Error {
    /// A user name that is not a plain user name.
    BadUser,
    /// The stored hash cannot be read.
    Damaged,
    /// The folder or a file cannot be read or written.
    Io(std::io::Error),
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

/// The answer to a PIN.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// The PIN is right.
    Right,
    /// The PIN is wrong; this many tries are left before only the password works.
    Wrong {
        /// Tries left.
        left: u32,
    },
    /// The last wrong try was too recent; try again after this long. The PIN was not checked.
    Wait(Duration),
    /// Too many wrong tries: only the password works until it is used once.
    PasswordOnly,
    /// This user has no PIN.
    NoPin,
}

/// Where the hash and the tries of `user` are, in `dir`.
fn paths(dir: &Path, user: &str) -> Result<(PathBuf, PathBuf), Error> {
    if !valid_user(user) {
        return Err(Error::BadUser);
    }
    Ok((
        dir.join(format!("{user}.pin")), // text-check: not for people (a file name)
        dir.join(format!("{user}.tries")), // text-check: not for people (a file name)
    ))
}

/// Argon2id with about 19 MiB and two passes: slow to guess, yet under a second on a small
/// e-reader. The values are kept in each hash, so changing them later keeps old PINs working.
fn hasher() -> Argon2<'static> {
    let params = Params::new(19 * 1024, 2, 1, None).unwrap_or_default();
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
}

/// The Argon2id hash of `pin`, salted with 16 random bytes.
pub fn hash(pin: &str) -> Result<String, Error> {
    let mut salt = [0u8; 16];
    rustix::rand::getrandom(&mut salt, rustix::rand::GetRandomFlags::empty())
        .map_err(|e| Error::Io(e.into()))?;
    let salt = SaltString::encode_b64(&salt).map_err(|_| Error::Damaged)?;
    hasher()
        .hash_password(pin.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|_| Error::Damaged)
}

/// True when `pin` matches `stored`, a hash from [`hash`]. A damaged hash never matches.
pub fn matches(stored: &str, pin: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(stored.trim()) else {
        return false;
    };
    if parsed.algorithm.as_str() != "argon2id" {
        return false;
    }
    // The cost is read from the hash; a damaged one must not ask for gigabytes or hours.
    match Params::try_from(&parsed) {
        Ok(p) if p.m_cost() <= 256 * 1024 && p.t_cost() <= 16 && p.p_cost() <= 4 => {}
        _ => return false,
    }
    hasher().verify_password(pin.as_bytes(), &parsed).is_ok()
}

/// Read at most [`MAX_FILE`] bytes of `path`, or `None` when it does not exist.
fn read_small(path: &Path) -> Result<Option<String>, Error> {
    use std::io::Read as _;
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let mut text = String::new();
    file.take(MAX_FILE)
        .read_to_string(&mut text)
        .map_err(|_| Error::Damaged)?;
    Ok(Some(text))
}

/// Write `text` to `path` through a new file, so a cut in power leaves the old or the new one.
fn write_whole(path: &Path, text: &str, mode: u32) -> Result<(), Error> {
    use std::os::unix::fs::OpenOptionsExt as _;
    let tmp = path.with_extension("new");
    let _ = std::fs::remove_file(&tmp);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Wrong tries since the last right one, and when the last was, in seconds since 1970.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tries {
    /// Wrong tries.
    pub wrong: u32,
    /// When the last wrong try was.
    pub last: u64,
}

impl Tries {
    /// Read from the text of a tries file. Anything damaged counts as the most tries, so
    /// damaging the file never gives more tries.
    pub fn parse(text: &str) -> Tries {
        let mut parts = text.split_ascii_whitespace();
        let wrong = parts.next().and_then(|p| p.parse::<u32>().ok());
        let last = parts.next().and_then(|p| p.parse::<u64>().ok());
        match (wrong, last, parts.next()) {
            (Some(wrong), Some(last), None) => Tries { wrong, last },
            _ => Tries {
                wrong: MAX_TRIES,
                last: 0,
            },
        }
    }

    fn line(&self) -> String {
        format!("{} {}\n", self.wrong, self.last) // text-check: not for people (numbers)
    }

    /// How long to wait after the last wrong try, at `now`.
    pub fn wait(&self, now: u64) -> Duration {
        if self.wrong == 0 {
            return Duration::ZERO;
        }
        let shift = self.wrong.saturating_sub(1).min(5);
        let needed = Duration::from_secs(1u64 << shift).min(MAX_WAIT);
        let since = Duration::from_secs(now.saturating_sub(self.last));
        if now < self.last {
            // The clock went back: wait the whole time again.
            return needed;
        }
        needed.saturating_sub(since)
    }
}

fn read_tries(path: &Path) -> Result<Tries, Error> {
    Ok(read_small(path)?.map_or_else(Tries::default, |t| Tries::parse(&t)))
}

/// What a person may see before typing: whether `user` has a PIN and how many tries are left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    /// A PIN is set.
    pub has_pin: bool,
    /// Wrong tries left before only the password works.
    pub left: u32,
    /// How long until the next try.
    pub wait: Duration,
}

/// The status of `user` in `dir` at `now`.
pub fn status(dir: &Path, user: &str, now: u64) -> Result<Status, Error> {
    let (pin, tries) = paths(dir, user)?;
    let has_pin = read_small(&pin)?.is_some();
    let t = read_tries(&tries)?;
    Ok(Status {
        has_pin,
        left: MAX_TRIES.saturating_sub(t.wrong),
        wait: t.wait(now),
    })
}

/// Check `pin` for `user` in `dir` at `now`, counting a wrong try.
pub fn check(dir: &Path, user: &str, pin: &str, now: u64) -> Result<Answer, Error> {
    let (pin_path, tries_path) = paths(dir, user)?;
    let Some(stored) = read_small(&pin_path)? else {
        return Ok(Answer::NoPin);
    };
    let tries = read_tries(&tries_path)?;
    if tries.wrong >= MAX_TRIES {
        return Ok(Answer::PasswordOnly);
    }
    let wait = tries.wait(now);
    if !wait.is_zero() {
        return Ok(Answer::Wait(wait));
    }
    // Count the try before checking, so stopping the checker halfway never saves a try.
    let counted = Tries {
        wrong: tries.wrong.saturating_add(1),
        last: now,
    };
    write_whole(&tries_path, &counted.line(), 0o660)?;
    if matches(&stored, pin) {
        write_whole(&tries_path, &Tries::default().line(), 0o660)?;
        return Ok(Answer::Right);
    }
    Ok(Answer::Wrong {
        left: MAX_TRIES.saturating_sub(counted.wrong),
    })
}

/// The password of `user` was used: the PIN works again.
pub fn password_used(dir: &Path, user: &str) -> Result<(), Error> {
    let (_, tries) = paths(dir, user)?;
    if read_tries(&tries)? == Tries::default() {
        return Ok(());
    }
    write_whole(&tries, &Tries::default().line(), 0o660)
}

/// Set the PIN of `user` in `dir`, after [`check_new`]. Clears wrong tries.
pub fn set(dir: &Path, user: &str, pin: &str) -> Result<(), Error> {
    let (pin_path, tries) = paths(dir, user)?;
    let line = format!("{}\n", hash(pin)?); // text-check: not for people (a hash)
    write_whole(&pin_path, &line, 0o640)?;
    write_whole(&tries, &Tries::default().line(), 0o660)
}

/// Remove the PIN of `user` from `dir`.
pub fn clear(dir: &Path, user: &str) -> Result<(), Error> {
    let (pin, tries) = paths(dir, user)?;
    for p in [pin, tries] {
        match std::fs::remove_file(&p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

/// The PIN as `pam_exec` gives it with `expose_authtok`: the text up to the first NUL or line
/// end. `None` when it is longer than any PIN or not text.
pub fn read_secret(bytes: &[u8]) -> Option<&str> {
    let end = bytes
        .iter()
        .position(|b| matches!(b, 0 | b'\n'))
        .unwrap_or(bytes.len());
    let s = std::str::from_utf8(bytes.get(..end)?).ok()?;
    (s.len() <= MAX_LEN).then_some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> tempdir::Dir {
        tempdir::Dir::new()
    }

    mod tempdir {
        /// A folder removed at the end of a test.
        pub struct Dir(pub std::path::PathBuf);
        impl Dir {
            pub fn new() -> Dir {
                use std::sync::atomic::{AtomicU32, Ordering};
                static N: AtomicU32 = AtomicU32::new(0);
                let p = std::env::temp_dir().join(format!(
                    "koreink-pin-test-{}-{}",
                    std::process::id(),
                    N.fetch_add(1, Ordering::Relaxed)
                ));
                std::fs::create_dir_all(&p).unwrap();
                Dir(p)
            }
        }
        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    #[test]
    fn simple_pins_are_refused() {
        for pin in [
            "0000", "1111", "1234", "4321", "0123", "9876", "8901", "2109", "1212", "9090",
            "12345678", "123456",
        ] {
            assert_eq!(check_new(pin), Err(Refused::Simple), "{pin}");
        }
        for pin in ["2580", "1357", "4826", "1123", "90210", "73914028"] {
            assert_eq!(check_new(pin), Ok(()), "{pin}");
        }
        assert_eq!(check_new("123"), Err(Refused::Length));
        assert_eq!(check_new("123456789"), Err(Refused::Length));
        assert_eq!(check_new("12a4"), Err(Refused::NotDigits));
        assert_eq!(check_new("١٢٣٤"), Err(Refused::NotDigits));
        assert_eq!(check_new(""), Err(Refused::Length));
    }

    #[test]
    fn user_names_are_plain() {
        assert!(valid_user("ari"));
        assert!(valid_user("noa_2"));
        for bad in [
            "",
            "../root",
            "a/b",
            "-x",
            ".x",
            "a b",
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        ] {
            assert!(!valid_user(bad), "{bad}");
        }
    }

    #[test]
    fn right_and_wrong() {
        let d = dir();
        set(&d.0, "ari", "2580").unwrap();
        assert_eq!(check(&d.0, "ari", "2580", 100).unwrap(), Answer::Right);
        assert_eq!(
            check(&d.0, "ari", "1357", 100).unwrap(),
            Answer::Wrong { left: 4 }
        );
        // Too soon after a wrong try: not even checked.
        assert_eq!(
            check(&d.0, "ari", "2580", 100).unwrap(),
            Answer::Wait(Duration::from_secs(1))
        );
        assert_eq!(check(&d.0, "ari", "2580", 101).unwrap(), Answer::Right);
        assert_eq!(check(&d.0, "noa", "2580", 101).unwrap(), Answer::NoPin);
    }

    #[test]
    fn five_wrong_tries_then_only_the_password() {
        let d = dir();
        set(&d.0, "ari", "2580").unwrap();
        let mut now = 1000;
        for left in (0..MAX_TRIES).rev() {
            assert_eq!(
                check(&d.0, "ari", "1357", now).unwrap(),
                Answer::Wrong { left }
            );
            now += 60;
        }
        // A restart reads the same file: the right PIN is still refused.
        assert_eq!(
            check(&d.0, "ari", "2580", now).unwrap(),
            Answer::PasswordOnly
        );
        password_used(&d.0, "ari").unwrap();
        assert_eq!(check(&d.0, "ari", "2580", now).unwrap(), Answer::Right);
    }

    #[test]
    fn waits_grow() {
        let t = |wrong| Tries { wrong, last: 10 };
        assert_eq!(t(0).wait(10), Duration::ZERO);
        assert_eq!(t(1).wait(10), Duration::from_secs(1));
        assert_eq!(t(2).wait(10), Duration::from_secs(2));
        assert_eq!(t(4).wait(10), Duration::from_secs(8));
        assert_eq!(t(4).wait(15), Duration::from_secs(3));
        assert_eq!(t(9).wait(10), Duration::from_secs(30));
        // The clock went back.
        assert_eq!(t(1).wait(5), Duration::from_secs(1));
    }

    #[test]
    fn damaged_files_give_no_more_tries() {
        assert_eq!(
            Tries::parse("x"),
            Tries {
                wrong: MAX_TRIES,
                last: 0
            }
        );
        assert_eq!(
            Tries::parse("1 2 3"),
            Tries {
                wrong: MAX_TRIES,
                last: 0
            }
        );
        assert_eq!(Tries::parse("2 30\n"), Tries { wrong: 2, last: 30 });
        let d = dir();
        set(&d.0, "ari", "2580").unwrap();
        std::fs::write(d.0.join("ari.tries"), "garbage").unwrap();
        assert_eq!(check(&d.0, "ari", "2580", 5).unwrap(), Answer::PasswordOnly);
        std::fs::write(d.0.join("ari.pin"), "garbage").unwrap();
        password_used(&d.0, "ari").unwrap();
        assert_eq!(
            check(&d.0, "ari", "2580", 5).unwrap(),
            Answer::Wrong { left: 4 }
        );
    }

    #[test]
    fn status_and_clear() {
        let d = dir();
        let s = status(&d.0, "ari", 0).unwrap();
        assert!(!s.has_pin);
        set(&d.0, "ari", "2580").unwrap();
        let _ = check(&d.0, "ari", "1111", 50).unwrap();
        let s = status(&d.0, "ari", 50).unwrap();
        assert_eq!(
            (s.has_pin, s.left, s.wait),
            (true, 4, Duration::from_secs(1))
        );
        clear(&d.0, "ari").unwrap();
        assert!(!status(&d.0, "ari", 50).unwrap().has_pin);
        assert!(matches!(status(&d.0, "../x", 0), Err(Error::BadUser)));
    }

    #[test]
    fn hashes_are_salted_argon2id() {
        let a = hash("2580").unwrap();
        let b = hash("2580").unwrap();
        assert_ne!(a, b);
        assert!(a.starts_with("$argon2id$"));
        assert!(matches(&a, "2580"));
        assert!(!matches(&a, "2581"));
        assert!(!matches(
            "$argon2i$v=19$m=8,t=1,p=1$c2FsdHNhbHQ$aGFzaGhhc2hoYXNo",
            "x"
        ));
        let huge = a.replacen("m=19456", "m=4000000", 1);
        assert!(!matches(&huge, "2580"));
    }

    #[test]
    fn secrets_from_pam_exec() {
        assert_eq!(read_secret(b"2580\0"), Some("2580"));
        assert_eq!(read_secret(b"2580\n"), Some("2580"));
        assert_eq!(read_secret(b"2580"), Some("2580"));
        assert_eq!(read_secret(b"123456789\0"), None);
        assert_eq!(read_secret(&[0xff, 0]), None);
    }
}
