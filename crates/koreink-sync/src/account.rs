// SPDX-License-Identifier: MIT OR Apache-2.0
//! Sync account storage, shared with `koreink-reader` at
//! `$XDG_CONFIG_HOME/koreink/reader-sync.conf` (or `~/.config/koreink/reader-sync.conf`).
//!
//! Only the lowercase 32-hex MD5 key of the password is stored, never the password itself.
//! Unknown keys in the file are preserved when saving so `koreink-reader` and `koreink-shell`
//! can share the same file cleanly.

use std::path::{Path, PathBuf};

/// Largest account file read.
const MAX_FILE: u64 = 64 * 1024;

/// How often sync can run by itself, in minutes; 0 is never.
pub const EVERY_CHOICES: [u32; 4] = [0, 15, 30, 60];

/// How often sync runs by itself unless changed, in minutes.
pub const EVERY_DEFAULT: u32 = 30;

/// Sync account and preferences stored in `reader-sync.conf`.
#[derive(Clone, PartialEq, Eq)]
pub struct Account {
    /// Server root URL with no trailing slash (e.g. `https://sync.example.org`). There is no
    /// built-in server: the owner types the address of their own (D84).
    pub server: String,
    /// Account user name.
    pub user: String,
    /// Lowercase 32-hex MD5 of the password (per the KOSync / CrossPoint Sync contract).
    pub key: String,
    /// Stable identifier for this device, generated once.
    pub device_id: String,
    /// Whether syncing is turned on.
    pub on: bool,
    /// True when the server responds to CrossPoint Sync's `/api/v1` endpoints.
    pub extended: bool,
    /// Whether to sync bookmarks and highlights/clippings (when `extended` is true).
    pub sync_highlights: bool,
    /// Whether to upload reading sessions/stats (when `extended` is true).
    pub sync_stats: bool,
    /// Whether to write `.sdr` folders beside books (in addition to `koreink-reader`'s notes folder).
    pub share_sdr: bool,
    /// Unix timestamp (seconds) of the last completed sync.
    pub last_sync: Option<i64>,
    /// Sync by itself this often, in minutes, while the device is awake; 0 is never.
    pub every: u32,
    /// Sync before the device sleeps.
    pub on_sleep: bool,
    /// Unrecognized `key = value` lines kept verbatim so future keys are never lost.
    extra: Vec<(String, String)>,
}

impl std::fmt::Debug for Account {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print `key` in debug logs.
        f.debug_struct("Account") // text-check: not for people (debug output)
            .field("server", &self.server)
            .field("user", &self.user)
            .field("has_key", &!self.key.is_empty())
            .field("device_id", &self.device_id)
            .field("on", &self.on)
            .field("extended", &self.extended)
            .field("sync_highlights", &self.sync_highlights)
            .field("sync_stats", &self.sync_stats)
            .field("share_sdr", &self.share_sdr)
            .field("last_sync", &self.last_sync)
            .field("every", &self.every)
            .field("on_sleep", &self.on_sleep)
            .finish_non_exhaustive()
    }
}

impl Default for Account {
    fn default() -> Self {
        Account {
            server: String::new(),
            user: String::new(),
            key: String::new(),
            device_id: String::new(),
            on: false,
            extended: false,
            sync_highlights: true,
            sync_stats: true,
            share_sdr: true,
            last_sync: None,
            every: EVERY_DEFAULT,
            on_sleep: true,
            extra: Vec::new(),
        }
    }
}

/// Default config file path: `$XDG_CONFIG_HOME/koreink/reader-sync.conf`.
pub fn config_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|h| !h.is_empty())
                .map(|h| Path::new(&h).join(".config"))
        })?;
    Some(base.join("koreink").join("reader-sync.conf"))
}

/// Default sync state file path: `$XDG_DATA_HOME/koreink/sync-state.json`.
pub fn state_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|h| !h.is_empty())
                .map(|h| Path::new(&h).join(".local/share"))
        })?;
    Some(base.join("koreink").join("sync-state.json"))
}

/// Default `koreink-reader` notes root: `$XDG_DATA_HOME/koreink-reader/notes`.
pub fn reader_notes_root() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|h| !h.is_empty())
                .map(|h| Path::new(&h).join(".local/share"))
        })?;
    Some(base.join("koreink-reader").join("notes"))
}

/// Servers that versions before D84 filled in by themselves.
const OLD_BUILT_IN: [&str; 2] = [
    "https://sync.koreader.rocks", // text-check: not for people (an address)
    "https://sync.crosspointreader.com", // text-check: not for people (an address)
];

impl Account {
    /// Load the account from the default `reader-sync.conf`, generating a `device_id` if missing.
    pub fn load() -> Account {
        match config_path() {
            Some(p) => Account::load_from(&p),
            None => Account {
                device_id: new_device_id(),
                ..Account::default()
            },
        }
    }

    /// Load the account from `path`. Does not write to disk unless a missing `device_id` is saved
    /// by the caller.
    pub fn load_from(path: &Path) -> Account {
        let mut a = std::fs::metadata(path)
            .ok()
            .filter(|m| m.is_file() && m.len() <= MAX_FILE)
            .and_then(|_| std::fs::read_to_string(path).ok())
            .map(|s| Account::parse(&s))
            .unwrap_or_default();
        if a.device_id.is_empty() {
            a.device_id = new_device_id();
        }
        a
    }

    /// Parse `reader-sync.conf` contents.
    pub fn parse(text: &str) -> Account {
        let mut a = Account::default();
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let k = k.trim();
            let v = v.trim();
            match k {
                "server" => a.server = v.trim_end_matches('/').to_owned(),
                "user" => a.user = v.to_owned(),
                "key" => a.key = v.to_owned(),
                "device_id" => a.device_id = v.to_owned(),
                "on" => a.on = v == "true",
                "extended" => a.extended = v == "true",
                "sync_highlights" => a.sync_highlights = v != "false",
                "sync_stats" => a.sync_stats = v != "false",
                "share_sdr" => a.share_sdr = v != "false",
                "last_sync" => a.last_sync = v.parse::<i64>().ok().filter(|t| *t > 0),
                "sync_every" => {
                    a.every = v
                        .parse::<u32>()
                        .ok()
                        .filter(|m| EVERY_CHOICES.contains(m))
                        .unwrap_or(EVERY_DEFAULT);
                }
                "sync_on_sleep" => a.on_sleep = v != "false",
                other => a.extra.push((other.to_owned(), v.to_owned())),
            }
        }
        // Older versions filled in another project's server before anyone signed in. With no
        // sign-in behind it, that address is not the owner's choice, so it is not shown (D85).
        if a.key.is_empty() && OLD_BUILT_IN.contains(&a.server.as_str()) {
            a.server.clear();
        }
        a
    }

    /// Serialize to `reader-sync.conf` text, matching `koreink-reader`'s format.
    pub fn format(&self) -> String {
        let mut out = String::new();
        // text-check: not for people (config file format)
        out.push_str(&format!(
            "server = {}\nuser = {}\nkey = {}\ndevice_id = {}\non = {}\nextended = {}\nsync_highlights = {}\nsync_stats = {}\nshare_sdr = {}\nsync_every = {}\nsync_on_sleep = {}\n",
            self.server.trim_end_matches('/'),
            self.user,
            self.key,
            self.device_id,
            self.on,
            self.extended,
            self.sync_highlights,
            self.sync_stats,
            self.share_sdr,
            self.every,
            self.on_sleep,
        ));
        if let Some(ts) = self.last_sync {
            // text-check: not for people (config file format)
            out.push_str(&format!("last_sync = {ts}\n"));
        }
        for (k, v) in &self.extra {
            // text-check: not for people (config file format)
            out.push_str(&format!("{k} = {v}\n"));
        }
        out
    }

    /// Save to the default `reader-sync.conf` with `0600` permissions.
    pub fn save(&self) -> std::io::Result<()> {
        let p = config_path().ok_or_else(|| std::io::Error::other("no config directory"))?;
        self.save_to(&p)
    }

    /// Save atomically to `path` with owner-only (`0600`) permissions on Unix.
    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("conf.new");
        std::fs::write(&tmp, self.format())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
        }
        std::fs::rename(tmp, path)
    }

    /// True when server, user name, and auth key are all present.
    pub fn signed_in(&self) -> bool {
        !self.server.is_empty() && !self.user.is_empty() && !self.key.is_empty()
    }

    /// True when the account is signed in and syncing is enabled.
    pub fn active(&self) -> bool {
        self.signed_in() && self.on
    }

    /// Clear credentials while keeping `server`, `user`, and `device_id` for easy re-sign-in.
    /// Whether sync should run by itself at `now` (Unix seconds): on, signed in, set to run
    /// every so often, and that long since the last sync.
    pub fn due(&self, now: i64) -> bool {
        self.active()
            && self.every > 0
            && self
                .last_sync
                .is_none_or(|t| now.saturating_sub(t) >= i64::from(self.every) * 60)
    }

    pub fn sign_out(&mut self) {
        self.key.clear();
        self.on = false;
        self.extended = false;
    }

    /// Compute the KOSync / CrossPoint Sync auth key (lowercase MD5 hex of the password).
    pub fn key_for(password: &str) -> String {
        koreink_library::md5::hex(password.as_bytes())
    }
}

/// Normalize and validate a server URL. Allows `https://` and `http://` with a non-empty host.
pub fn normalize_server(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    let rest = if let Some(r) = trimmed.strip_prefix("https://") {
        r
    } else {
        trimmed.strip_prefix("http://")?
    };
    let authority = rest.split('/').next().unwrap_or("");
    if authority.is_empty() || authority.contains(char::is_whitespace) {
        return None;
    }
    if trimmed.contains(['\r', '\n']) {
        return None;
    }
    Some(trimmed.to_owned())
}

/// Check whether a username matches the CrossPoint Sync rule (`[A-Za-z0-9._@+-]`, 1..=64 chars).
pub fn valid_user(user: &str) -> bool {
    let u = user.trim();
    !u.is_empty()
        && u.len() <= 64
        && u.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'@' | b'+' | b'-'))
}

/// The device name shown to other devices: hostname or `"Kore Ink"`.
pub fn device_name() -> String {
    std::fs::read_to_string("/etc/hostname")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty() && s.len() < 64)
        .unwrap_or_else(|| "Kore Ink".to_owned())
}

/// Generate a 32-char lowercase hex random device id.
pub fn new_device_id() -> String {
    use std::io::Read;
    let mut bytes = [0u8; 16];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom")
        && f.read_exact(&mut bytes).is_ok()
    {
        return hex_bytes(&bytes);
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    // text-check: not for people (device identifier)
    let seed = format!("{now}-{}", std::process::id());
    koreink_library::md5::hex(seed.as_bytes())
}

fn hex_bytes(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        // text-check: not for people (hex encoding)
        out.push_str(&format!("{b:02x}"));
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn key_matches_koreader_and_crosspoint() {
        assert_eq!(
            Account::key_for("secret"),
            "5ebe2294ecd0e0f08eab7690d2a6ee69"
        );
    }

    #[test]
    fn round_trip_preserves_unknown_keys_and_matches_reader_format() {
        let input = "\
server = https://sync.example.org/
user = alice
key = 5ebe2294ecd0e0f08eab7690d2a6ee69
device_id = abc123
on = true
extended = true
sync_highlights = false
future_key = keep_me
last_sync = 1752345678
";
        let a = Account::parse(input);
        assert_eq!(a.server, "https://sync.example.org");
        assert_eq!(a.every, EVERY_DEFAULT, "not in the file yet");
        assert!(a.on_sleep);
        assert_eq!(a.user, "alice");
        assert!(a.signed_in());
        assert!(a.active());
        assert!(a.extended);
        assert!(!a.sync_highlights);
        assert!(a.sync_stats);
        assert!(a.share_sdr);
        assert_eq!(a.last_sync, Some(1_752_345_678));

        let saved = a.format();
        assert!(saved.contains("future_key = keep_me"));
        assert_eq!(Account::parse(&saved), a);

        let dir = std::env::temp_dir().join(format!("koreink-sync-acct-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let p = dir.join("reader-sync.conf");
        a.save_to(&p).unwrap();
        let loaded = Account::load_from(&p);
        assert_eq!(loaded, a);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_old_built_in_server_with_no_sign_in_is_dropped() {
        let a = Account::parse("server = https://sync.crosspointreader.com/\ndevice_id = d\n");
        assert_eq!(a.server, "");
        let a = Account::parse("server = https://sync.koreader.rocks\n");
        assert_eq!(a.server, "");
        // Signed in there: the owner chose it, so it stays.
        let a = Account::parse("server = https://sync.koreader.rocks\nuser = a\nkey = k\n");
        assert_eq!(a.server, "https://sync.koreader.rocks");
        // Their own server stays, signed in or not.
        let a = Account::parse("server = https://sync.example.org\n");
        assert_eq!(a.server, "https://sync.example.org");
    }

    #[test]
    fn how_often_and_before_sleep_are_kept() {
        let mut a = Account::parse(
            "server = https://s.example.org\nuser = a\nkey = k\non = true\nsync_every = 15\nsync_on_sleep = false\n",
        );
        assert_eq!(a.every, 15);
        assert!(!a.on_sleep);
        assert_eq!(Account::parse(&a.format()), a);
        assert_eq!(
            Account::parse("sync_every = 7\n").every,
            EVERY_DEFAULT,
            "only the offered choices"
        );

        // Due once that long has passed since the last sync, and never when set to 0.
        assert!(a.due(1_000), "never synced");
        a.last_sync = Some(1_000);
        assert!(!a.due(1_000 + 14 * 60));
        assert!(a.due(1_000 + 15 * 60));
        a.every = 0;
        assert!(!a.due(1_000_000));
        a.every = 15;
        a.on = false;
        assert!(!a.due(1_000_000), "sync is off");
    }

    #[test]
    fn normalize_and_validate() {
        assert_eq!(
            normalize_server("  https://sync.example.org/sub/  "),
            Some("https://sync.example.org/sub".into())
        );
        assert_eq!(
            normalize_server("http://192.168.1.5:8080/"),
            Some("http://192.168.1.5:8080".into())
        );
        assert_eq!(normalize_server("ftp://example.org"), None);
        assert_eq!(normalize_server("https://"), None);
        assert_eq!(normalize_server("https://bad host/"), None);

        assert!(valid_user("alice.smith+1@example.org"));
        assert!(!valid_user(""));
        assert!(!valid_user("has space"));
        assert!(!valid_user(&"a".repeat(65)));
    }
}
