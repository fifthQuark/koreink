// SPDX-License-Identifier: MIT OR Apache-2.0
//! What opens when the device starts (docs/18, "Starting and signing in"), kept in greetd's own
//! configuration: an `initial_session` for one person opens their session once after each start,
//! locked in Reading mode or with everything open; without one, greetd shows "Who is reading?".
//!
//! The shell reads the file to show the choice; only `koreink-start`, run as root through
//! pkexec, writes it.

#![forbid(unsafe_code)]

/// greetd's configuration.
pub const GREETD_CONFIG: &str = "/etc/greetd/config.toml"; // text-check: not for people (a path)
/// The group whose members open at the greeter with one tap, always locked (docs/18).
pub const ONE_TAP_GROUP: &str = "koreink-nopass"; // text-check: not for people (a group)

/// The temporary account first start runs as on a ready-made image, before anyone has a user.
pub const SETUP_USER: &str = "koreink-setup"; // text-check: not for people (a user name)
/// There while first start on a ready-made image is unfinished; its polkit rule needs it.
pub const SETUP_PENDING: &str = "/var/lib/koreink/setup-pending"; // text-check: not for people (a path)

/// The session, started locked in Reading mode.
const READING: &str = "env KOREINK_START_LOCKED=1 koreink-session"; // text-check: not for people (a command)
/// The session with everything open.
const EVERYTHING: &str = "koreink-session"; // text-check: not for people (a command)

/// What opens when the device starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// The person's session, locked in Reading mode (suggested).
    Reading,
    /// "Who is reading?"
    Ask,
    /// The person's session, everything open.
    Everything,
}

impl Start {
    /// The word on the command line.
    pub fn word(self) -> &'static str {
        match self {
            Start::Reading => "reading",
            Start::Ask => "ask",
            Start::Everything => "everything",
        }
    }

    /// From the word on the command line.
    pub fn from_word(w: &str) -> Option<Start> {
        [Start::Reading, Start::Ask, Start::Everything]
            .into_iter()
            .find(|s| s.word() == w)
    }
}

/// What the configuration says now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Current {
    /// What opens.
    pub start: Start,
    /// Whose session, for [`Start::Reading`] and [`Start::Everything`].
    pub user: Option<String>,
}

/// What opens, from the text of greetd's configuration. An `initial_session` that is not Kore
/// Ink's is shown as Ask: Kore Ink did not set it, and will replace it only when asked.
pub fn read(config: &str) -> Current {
    let ask = Current {
        start: Start::Ask,
        user: None,
    };
    let Ok(doc) = config.parse::<toml_edit::DocumentMut>() else {
        return ask;
    };
    let Some(t) = doc.get("initial_session") else {
        return ask;
    };
    let command = t
        .get("command")
        .and_then(|c| c.as_str())
        .unwrap_or_default();
    let user = t.get("user").and_then(|u| u.as_str()).map(str::to_owned);
    let start = if command == READING {
        Start::Reading
    } else if command == EVERYTHING {
        Start::Everything
    } else {
        return ask;
    };
    Current { start, user }
}

/// The configuration with `start` for `user`. Everything else in the file stays as it was.
pub fn set(config: &str, user: &str, start: Start) -> Result<String, String> {
    let mut doc = config
        .parse::<toml_edit::DocumentMut>()
        .map_err(|e| e.to_string())?;
    match start {
        Start::Ask => {
            doc.remove("initial_session");
        }
        Start::Reading | Start::Everything => {
            let mut t = toml_edit::Table::new();
            t["command"] = toml_edit::value(if start == Start::Reading {
                READING
            } else {
                EVERYTHING
            });
            t["user"] = toml_edit::value(user);
            doc.insert("initial_session", toml_edit::Item::Table(t));
        }
    }
    Ok(doc.to_string())
}

/// A user name made only of the characters Linux tools accept, so it can go into a file and to
/// `gpasswd` safely.
pub fn valid_user(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

/// Where the time zones are.
pub const ZONEINFO: &str = "/usr/share/zoneinfo"; // text-check: not for people (a path)
/// The system's time zone, a link into [`ZONEINFO`].
pub const LOCALTIME: &str = "/etc/localtime"; // text-check: not for people (a path)

/// A time zone name that can only name a file inside [`ZONEINFO`]: parts of letters, digits,
/// `_`, `-` and `+`, joined by `/`, none of them empty or starting with a dot, such as
/// `Europe/Lisbon` or `America/Argentina/Buenos_Aires`.
pub fn valid_zone(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with('.')
                && !part.starts_with('-')
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+'))
        })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn zone_names_stay_inside_zoneinfo() {
        for good in [
            "Europe/Lisbon",
            "America/Argentina/Buenos_Aires",
            "Etc/GMT+3",
            "UTC",
        ] {
            assert!(valid_zone(good), "{good}");
        }
        for bad in [
            "",
            "../etc/shadow",
            "Europe/../../etc",
            "/etc/passwd",
            "Europe//Lisbon",
            "Europe/.hidden",
            "Europe/Lis bon",
            "-rf",
            "Europe/Lisbon\n",
        ] {
            assert!(!valid_zone(bad), "{bad}");
        }
    }

    const DEBIAN: &str = "[terminal]\nvt = 7\n\n# The greeter.\n[default_session]\ncommand = \"koreink-session\"\nuser = \"_greetd\"\n";

    #[test]
    fn starting_in_reading_mode_is_kept_in_greetds_file() {
        let c = set(DEBIAN, "ari", Start::Reading).unwrap();
        assert!(c.contains("# The greeter."), "{c}");
        assert!(c.contains("vt = 7"));
        assert_eq!(
            read(&c),
            Current {
                start: Start::Reading,
                user: Some("ari".into())
            }
        );
        let c = set(&c, "noa", Start::Everything).unwrap();
        assert_eq!(read(&c).start, Start::Everything);
        assert_eq!(read(&c).user.as_deref(), Some("noa"));
        let c = set(&c, "noa", Start::Ask).unwrap();
        assert_eq!(read(&c).start, Start::Ask);
        assert!(!c.contains("initial_session"));
        assert!(c.contains("[default_session]"));
    }

    #[test]
    fn someone_elses_first_session_reads_as_ask() {
        let c = format!("{DEBIAN}[initial_session]\ncommand = \"sway\"\nuser = \"ari\"\n");
        assert_eq!(read(&c).start, Start::Ask);
        assert_eq!(read("not toml [").start, Start::Ask);
        assert!(set("not toml [", "ari", Start::Ask).is_err());
    }

    #[test]
    fn words_and_names() {
        for s in [Start::Reading, Start::Ask, Start::Everything] {
            assert_eq!(Start::from_word(s.word()), Some(s));
        }
        assert_eq!(Start::from_word("all"), None);
        assert!(valid_user("ari"));
        assert!(!valid_user("-a"));
        assert!(!valid_user("ari\nuser = \"root\""));
        assert!(!valid_user(""));
    }
}
