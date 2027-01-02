// SPDX-License-Identifier: MIT OR Apache-2.0
//! Updating Kore Ink from an update file (D82, docs/04 "System updates").
//!
//! An update file is a plain tar archive holding the distribution's own packages, a list of them
//! (`update.toml`) and a signature of that list (`update.toml.sig`):
//!
//! ```toml
//! format = 1
//! version = "0.1.0-r3"     # shown to people
//! packages = "apk"         # or "deb"
//! arch = "aarch64"         # as `apk --print-arch` or `dpkg --print-architecture` says
//!
//! [[package]]
//! name = "koreink"
//! version = "0.1.0-r3"
//! file = "koreink-0.1.0-r3.apk"
//! sha256 = "…"
//! ```
//!
//! `scripts/make-update.sh` makes one. The list is signed with an RSA key, such as the one
//! `abuild-keygen` makes, and checked against the keys in `/etc/koreink/update-keys`, the keys
//! the packages ship in `/usr/share/koreink/update-keys` (D90) and, on
//! Alpine, the keys apk already trusts in `/etc/apk/keys`. The list holds each package's SHA-256,
//! so the signature covers every byte that is installed. On Alpine, apk checks each package's own
//! signature again when it installs it.
//!
//! The shell checks a file as the person, to show what it would install. The root helper
//! (`koreink-update install`, started through polkit's `pkexec`) reads the file again from its
//! standard input, so it never opens a path the person chose, unpacks it into a folder only root
//! can write, checks everything again and only then asks apk or apt to install it. It installs a
//! package only when an older version of it is installed, so an update cannot add packages or go
//! back to an older version.
//!
//! Where an update comes from is a [`Source`]: a file the person picks, or a file the shell
//! downloaded from Kore Ink's web site after reading its signed list of updates ([`Release`],
//! D90). Either way it goes through the same checks.

#![forbid(unsafe_code)]

mod index;
pub mod system;
mod zip;

pub use index::{
    INDEX, INDEX_SIGNATURE, MAIN_PACKAGE, MAX_INDEX, MAX_INDEX_SIGNATURE, Offer, Release,
    index_toml, offers, parse_index, read_index,
};

pub mod kept;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use sha2::{Digest, Sha256};

/// The list of packages inside an update file.
pub const MANIFEST: &str = "update.toml"; // text-check: not for people (a file name)
/// The signature of [`MANIFEST`].
pub const SIGNATURE: &str = "update.toml.sig"; // text-check: not for people (a file name)
/// The root helper, as installed.
pub const HELPER: &str = "/usr/libexec/koreink/koreink-update"; // text-check: not for people (a path)
/// The program that starts the helper as root after asking polkit.
pub const PKEXEC: &str = "pkexec"; // text-check: not for people (a program)
/// Folders of trusted public keys, for every distribution: the device owner's own, and the keys
/// Kore Ink's packages ship for its web site's updates (D90).
pub const KEY_DIRS: [&str; 2] = ["/etc/koreink/update-keys", "/usr/share/koreink/update-keys"]; // text-check: not for people (paths)
/// The keys apk trusts, also trusted on Alpine.
pub const APK_KEY_DIR: &str = "/etc/apk/keys"; // text-check: not for people (a path)

/// A package version as people see it. Version 2 is numbered 2.0.N and never has a release
/// suffix of its own (D139), but Alpine writes `-r0` after every version without one: that is
/// left out, as in 2.0.1 for `2.0.1-r0`. Version 1.5's `-rN` stays, since it is the number.
pub fn for_people(version: &str) -> &str {
    version.strip_suffix("-r0").unwrap_or(version) // text-check: not for people (a version part)
}

/// The largest update file read.
pub const MAX_ARCHIVE: u64 = 1 << 30;
pub(crate) const MAX_MANIFEST: u64 = 64 * 1024;
pub(crate) const MAX_SIGNATURE: u64 = 16 * 1024;
/// Packages an update may hold: Kore Ink's own.
pub(crate) const NAME_PREFIX: &str = "koreink"; // text-check: not for people (a package name)

/// Which package manager the update is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Alpine and Nura: apk.
    Apk,
    /// Debian: dpkg and apt.
    Deb,
}

impl Kind {
    /// The word in `update.toml`, and the end of each package's file name.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Apk => "apk", // text-check: not for people (a format)
            Kind::Deb => "deb", // text-check: not for people (a format)
        }
    }

    pub(crate) fn parse(s: &str) -> Option<Kind> {
        [Kind::Apk, Kind::Deb].into_iter().find(|k| k.word() == s)
    }
}

/// Why an update cannot be used, or why installing it stopped. Each has a code that the helper
/// prints and the shell turns into words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// The file could not be read.
    Unreadable,
    /// Larger than [`MAX_ARCHIVE`].
    TooLarge,
    /// Not an update file: not a tar archive, or no list, or a list that cannot be read.
    NotAnUpdate,
    /// A package is missing or does not match the list.
    Damaged,
    /// No trusted key signed the list.
    NotSigned,
    /// openssl, which checks the signature, is not installed.
    NoChecker,
    /// Made for another distribution or processor.
    WrongSystem,
    /// Everything in it is installed already.
    NothingNew,
    /// It would put back an older version of this package.
    Older(String),
    /// Not enough free space.
    NoSpace,
    /// polkit is not installed, or did not allow it.
    NotAllowed,
    /// Another update is being installed.
    Busy,
    /// The package manager failed.
    InstallFailed,
    /// The battery is below what an update needs: this percent (docs/04).
    LowBattery(u8),
    /// The package lists or packages could not be downloaded.
    Offline,
    /// The person did not go on after the download.
    Cancelled,
    /// The package manager failed, and said why: the package it names, if any, and its own
    /// line. The helper says `install-failed` with a `why` line before it (the owner, 2.0.1); the
    /// shell puts the two together.
    PackageFailed {
        /// The package the line names.
        package: Option<String>,
        /// The package manager's line, in its own words.
        why: String,
    },
}

impl Problem {
    /// The code the helper prints.
    pub fn code(&self) -> String {
        match self {
            Problem::Unreadable => "unreadable".into(), // text-check: not for people (a code)
            Problem::TooLarge => "too-large".into(),    // text-check: not for people (a code)
            Problem::NotAnUpdate => "not-an-update".into(), // text-check: not for people (a code)
            Problem::Damaged => "damaged".into(),       // text-check: not for people (a code)
            Problem::NotSigned => "not-signed".into(),  // text-check: not for people (a code)
            Problem::NoChecker => "no-checker".into(),  // text-check: not for people (a code)
            Problem::WrongSystem => "wrong-system".into(), // text-check: not for people (a code)
            Problem::NothingNew => "nothing-new".into(), // text-check: not for people (a code)
            Problem::Older(name) => format!("older {name}"), // text-check: not for people (a code)
            Problem::NoSpace => "no-space".into(),      // text-check: not for people (a code)
            Problem::NotAllowed => "not-allowed".into(), // text-check: not for people (a code)
            Problem::Busy => "busy".into(),             // text-check: not for people (a code)
            Problem::InstallFailed => "install-failed".into(), // text-check: not for people (a code)
            Problem::LowBattery(n) => format!("low-battery {n}"), // text-check: not for people (a code)
            Problem::Offline => "offline".into(), // text-check: not for people (a code)
            Problem::Cancelled => "cancelled".into(), // text-check: not for people (a code)
            Problem::PackageFailed { .. } => "install-failed".into(), // text-check: not for people (a code)
        }
    }

    /// The problem a code names.
    pub fn from_code(code: &str) -> Option<Problem> {
        let (word, rest) = code.split_once(' ').unwrap_or((code, ""));
        Some(match word {
            "unreadable" => Problem::Unreadable,
            "too-large" => Problem::TooLarge,
            "not-an-update" => Problem::NotAnUpdate,
            "damaged" => Problem::Damaged,
            "not-signed" => Problem::NotSigned,
            "no-checker" => Problem::NoChecker,
            "wrong-system" => Problem::WrongSystem,
            "nothing-new" => Problem::NothingNew,
            "older" if valid_name(rest) => Problem::Older(rest.to_owned()),
            "no-space" => Problem::NoSpace,
            "not-allowed" => Problem::NotAllowed,
            "busy" => Problem::Busy,
            "install-failed" => Problem::InstallFailed,
            "low-battery" => Problem::LowBattery(rest.parse().ok().filter(|n| *n <= 100)?),
            "offline" => Problem::Offline,
            "cancelled" => Problem::Cancelled,
            _ => return None,
        })
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.code())
    }
}

impl std::error::Error for Problem {}

/// One package in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// Its name, such as `koreink-shell`.
    pub name: String,
    /// Its version, as the package manager writes it.
    pub version: String,
    /// Its file inside the update.
    pub file: String,
    /// SHA-256 of the file, in lower-case hexadecimal.
    pub sha256: String,
}

/// `update.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    /// The update's version, shown to people.
    pub version: String,
    /// The package manager it is for.
    pub kind: Kind,
    /// The processor it is for.
    pub arch: String,
    /// Its packages.
    pub packages: Vec<Package>,
}

/// A name, version or architecture: printable, no spaces or slashes, not starting with `.` or `-`.
pub(crate) fn valid_word(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && !s.starts_with(['.', '-'])
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-~:".contains(&b))
}

pub(crate) fn valid_name(s: &str) -> bool {
    valid_word(s) && s.starts_with(NAME_PREFIX) && !s.contains(':')
}

/// A package file's name: one plain name ending in the package manager's own ending.
fn valid_file(s: &str, kind: Kind) -> bool {
    valid_word(s)
        && !s.contains(':')
        && s.strip_suffix(kind.word())
            .is_some_and(|stem| stem.ends_with('.') && stem.len() > 1)
}

impl Manifest {
    /// Read `update.toml`.
    pub fn parse(text: &str) -> Result<Manifest, Problem> {
        let doc = text
            .parse::<toml_edit::DocumentMut>()
            .map_err(|_| Problem::NotAnUpdate)?;
        if doc.get("format").and_then(toml_edit::Item::as_integer) != Some(1) {
            return Err(Problem::NotAnUpdate);
        }
        let word = |item: Option<&toml_edit::Item>| {
            item.and_then(toml_edit::Item::as_str)
                .filter(|s| valid_word(s))
                .map(str::to_owned)
                .ok_or(Problem::NotAnUpdate)
        };
        let version = word(doc.get("version"))?;
        let kind = doc
            .get("packages")
            .and_then(toml_edit::Item::as_str)
            .and_then(Kind::parse)
            .ok_or(Problem::NotAnUpdate)?;
        let arch = word(doc.get("arch"))?;
        let tables = doc
            .get("package")
            .and_then(toml_edit::Item::as_array_of_tables)
            .ok_or(Problem::NotAnUpdate)?;
        let mut packages = Vec::new();
        for t in tables {
            let name = word(t.get("name"))?;
            let p = Package {
                version: word(t.get("version"))?,
                file: word(t.get("file"))?,
                sha256: word(t.get("sha256"))?,
                name,
            };
            let hex_ok = p.sha256.len() == 64
                && p.sha256
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
            if !valid_name(&p.name) || !valid_file(&p.file, kind) || !hex_ok {
                return Err(Problem::NotAnUpdate);
            }
            if packages
                .iter()
                .any(|q: &Package| q.name == p.name || q.file == p.file)
            {
                return Err(Problem::NotAnUpdate);
            }
            packages.push(p);
        }
        if packages.is_empty() {
            return Err(Problem::NotAnUpdate);
        }
        Ok(Manifest {
            version,
            kind,
            arch,
            packages,
        })
    }

    /// The list as `update.toml`, as `scripts/make-update.sh` writes it. Used by tests.
    pub fn to_toml(&self) -> String {
        // text-check: not for people (a file format)
        let mut s = format!(
            "format = 1\nversion = \"{}\"\npackages = \"{}\"\narch = \"{}\"\n",
            self.version,
            self.kind.word(),
            self.arch
        );
        for p in &self.packages {
            // text-check: not for people (a file format)
            s.push_str(&format!(
                "\n[[package]]\nname = \"{}\"\nversion = \"{}\"\nfile = \"{}\"\nsha256 = \"{}\"\n",
                p.name, p.version, p.file, p.sha256
            ));
        }
        s
    }
}

/// What an update file holds, read once from start to end.
#[derive(Debug, Clone, Default)]
pub struct Contents {
    /// `update.toml`, as read.
    pub manifest: Vec<u8>,
    /// `update.toml.sig`, as read.
    pub signature: Vec<u8>,
    /// Every other file: its SHA-256 and size.
    pub files: BTreeMap<String, (String, u64)>,
}

fn hex(bytes: &[u8]) -> String {
    use fmt::Write as _;
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(s, "{b:02x}");
    }
    s
}

/// The SHA-256 of what `r` gives, and how many bytes, copying it to `out` too.
pub(crate) fn hash_copy(
    mut r: impl Read,
    mut out: Option<&mut std::fs::File>,
) -> io::Result<(String, u64)> {
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut n = 0u64;
    loop {
        let got = r.read(&mut buf)?;
        let Some(chunk) = buf.get(..got) else {
            break;
        };
        if chunk.is_empty() {
            break;
        }
        h.update(chunk);
        if let Some(f) = out.as_deref_mut() {
            f.write_all(chunk)?;
        }
        n += got as u64;
    }
    Ok((hex(&h.finalize()), n))
}

/// Read an update file from `r`, and with `unpack_to` write its packages into that folder, which
/// must be empty. Only plain files with plain names are accepted; anything else, such as a
/// folder, a link or a name with a slash, makes it not an update.
pub fn read(r: impl Read, unpack_to: Option<&Path>) -> Result<Contents, Problem> {
    let mut limited = r.take(MAX_ARCHIVE + 1);
    let mut contents = Contents::default();
    let mut total = 0u64;
    {
        let mut archive = tar::Archive::new(&mut limited);
        let entries = archive.entries().map_err(|_| Problem::NotAnUpdate)?;
        for entry in entries {
            let mut entry = entry.map_err(|_| Problem::NotAnUpdate)?;
            if entry.header().entry_type() != tar::EntryType::Regular {
                return Err(Problem::NotAnUpdate);
            }
            let name = {
                let path = entry.path().map_err(|_| Problem::NotAnUpdate)?;
                let name = path.to_str().ok_or(Problem::NotAnUpdate)?;
                let name = name.strip_prefix("./").unwrap_or(name);
                if name.contains('/') || !valid_word(name) {
                    return Err(Problem::NotAnUpdate);
                }
                name.to_owned()
            };
            let size = entry.size();
            total = total.saturating_add(size);
            if total > MAX_ARCHIVE {
                return Err(Problem::TooLarge);
            }
            if name == MANIFEST || name == SIGNATURE {
                let limit = if name == MANIFEST {
                    MAX_MANIFEST
                } else {
                    MAX_SIGNATURE
                };
                if size > limit {
                    return Err(Problem::NotAnUpdate);
                }
                let mut bytes = Vec::new();
                entry
                    .read_to_end(&mut bytes)
                    .map_err(|_| Problem::NotAnUpdate)?;
                let slot = if name == MANIFEST {
                    &mut contents.manifest
                } else {
                    &mut contents.signature
                };
                if !slot.is_empty() {
                    return Err(Problem::NotAnUpdate);
                }
                *slot = bytes;
                continue;
            }
            if contents.files.contains_key(&name) {
                return Err(Problem::NotAnUpdate);
            }
            let mut out = match unpack_to {
                Some(dir) => Some(
                    std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(dir.join(&name))
                        .map_err(|e| write_problem(&e))?,
                ),
                None => None,
            };
            let got = hash_copy(&mut entry, out.as_mut()).map_err(|e| match out {
                Some(_) => write_problem(&e),
                None => Problem::NotAnUpdate,
            })?;
            if got.1 != size {
                return Err(Problem::NotAnUpdate);
            }
            contents.files.insert(name, got);
        }
    }
    if limited.limit() == 0 {
        return Err(Problem::TooLarge);
    }
    if contents.manifest.is_empty() {
        return Err(Problem::NotAnUpdate);
    }
    Ok(contents)
}

/// Read an update file that can be looked at from any place, a tar or a zip archive (D89), as
/// [`read`] does.
pub fn read_file(
    f: &mut (impl Read + io::Seek),
    unpack_to: Option<&Path>,
) -> Result<Contents, Problem> {
    let mut magic = [0u8; 4];
    let got = f.read(&mut magic).map_err(|_| Problem::Unreadable)?;
    f.seek(io::SeekFrom::Start(0))
        .map_err(|_| Problem::Unreadable)?;
    if magic.get(..got) == Some(&zip::MAGIC[..]) {
        zip::read(f, unpack_to)
    } else {
        read(f, unpack_to)
    }
}

/// Read an update file from a stream, a tar or a zip archive (D89). A tar archive is read as it
/// comes; a zip archive is first copied to `spill`, a new file in a folder only the caller can
/// write, because a zip lists its files at its end.
pub fn read_stream(
    mut r: impl Read,
    spill: &Path,
    unpack_to: Option<&Path>,
) -> Result<Contents, Problem> {
    let mut magic = Vec::with_capacity(4);
    (&mut r)
        .take(4)
        .read_to_end(&mut magic)
        .map_err(|_| Problem::Unreadable)?;
    if magic != zip::MAGIC {
        return read(io::Cursor::new(magic).chain(r), unpack_to);
    }
    let mut out = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(spill)
        .map_err(|e| write_problem(&e))?;
    out.write_all(&magic).map_err(|e| write_problem(&e))?;
    let copied =
        io::copy(&mut (&mut r).take(MAX_ARCHIVE), &mut out).map_err(|e| write_problem(&e))?;
    let mut one = [0u8; 1];
    if copied + 4 > MAX_ARCHIVE || r.read(&mut one).map_err(|_| Problem::Unreadable)? > 0 {
        return Err(Problem::TooLarge);
    }
    zip::read(&mut io::BufReader::new(out), unpack_to)
}

/// The problem an error writing a file is: no space, or anything else.
pub fn write_problem(e: &io::Error) -> Problem {
    // ENOSPC, without libc.
    if e.raw_os_error() == Some(28) {
        Problem::NoSpace
    } else {
        Problem::Unreadable
    }
}

/// Public keys (`*.pub`) in `dirs`, sorted by name.
pub fn trusted_keys(dirs: &[&Path]) -> Vec<PathBuf> {
    let mut keys: Vec<PathBuf> = dirs
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|e| e.flatten())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "pub") && p.is_file())
        .collect();
    keys.sort();
    keys
}

/// The key in `keys` that signed `manifest`, checked with `openssl dgst -sha256 -verify`. The two
/// are written into `scratch`, a folder only the caller can write.
pub fn signed_by(
    manifest: &[u8],
    signature: &[u8],
    keys: &[PathBuf],
    scratch: &Path,
) -> Result<PathBuf, Problem> {
    if signature.is_empty() || keys.is_empty() {
        return Err(Problem::NotSigned);
    }
    let m = scratch.join(MANIFEST);
    let s = scratch.join(SIGNATURE);
    std::fs::write(&m, manifest).map_err(|e| write_problem(&e))?;
    std::fs::write(&s, signature).map_err(|e| write_problem(&e))?;
    let mut found = Err(Problem::NotSigned);
    for key in keys {
        let run = Command::new("openssl") // text-check: not for people (a program)
            .args(["dgst", "-sha256", "-verify"]) // text-check: not for people (arguments)
            .arg(key)
            .arg("-signature") // text-check: not for people (an argument)
            .arg(&s)
            .arg(&m)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        match run {
            Ok(st) if st.success() => {
                found = Ok(key.clone());
                break;
            }
            Ok(_) => {}
            Err(_) => {
                found = Err(Problem::NoChecker);
                break;
            }
        }
    }
    let _ = std::fs::remove_file(&m);
    let _ = std::fs::remove_file(&s);
    found
}

/// What the system has installed, and how it compares versions.
pub trait System {
    /// The package manager.
    fn kind(&self) -> Option<Kind>;
    /// The processor, as the package manager names it.
    fn arch(&self) -> Option<String>;
    /// The installed version of `name`, or `None` when it is not installed.
    fn installed(&self, name: &str) -> Option<String>;
    /// How version `a` compares with version `b`.
    fn compare(&self, a: &str, b: &str) -> Option<Ordering>;
}

/// The running system, asked through apk or dpkg.
#[derive(Debug, Clone, Copy)]
pub struct Real {
    kind: Option<Kind>,
}

impl Real {
    /// The running system; finds its package manager once.
    pub fn new() -> Real {
        let kind = if output("apk", &["--print-arch"]).is_some_and(|(ok, _)| ok) {
            Some(Kind::Apk)
        } else if output("dpkg", &["--print-architecture"]).is_some_and(|(ok, _)| ok) {
            Some(Kind::Deb)
        } else {
            None
        };
        Real { kind }
    }
}

impl Default for Real {
    fn default() -> Real {
        Real::new()
    }
}

fn output(program: &str, args: &[&str]) -> Option<(bool, String)> {
    let out = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    Some((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    ))
}

impl System for Real {
    fn kind(&self) -> Option<Kind> {
        self.kind
    }

    fn arch(&self) -> Option<String> {
        let (ok, out) = match self.kind()? {
            Kind::Apk => output("apk", &["--print-arch"])?,
            Kind::Deb => output("dpkg", &["--print-architecture"])?,
        };
        let a = out.trim();
        (ok && valid_word(a)).then(|| a.to_owned())
    }

    fn installed(&self, name: &str) -> Option<String> {
        match self.kind()? {
            Kind::Apk => {
                // "koreink-shell-0.1.0-r2 x86_64 {koreink} (MIT OR Apache-2.0) [installed]"
                let (ok, out) = output("apk", &["list", "--installed", "--", name])?;
                if !ok {
                    return None;
                }
                out.lines().find_map(|l| apk_list_version(l, name))
            }
            Kind::Deb => {
                let (ok, out) = output(
                    "dpkg-query",
                    &["-W", "-f", "${db:Status-Status} ${Version}", "--", name], // text-check: not for people (a format)
                )?;
                let v = out.strip_prefix("installed ")?.trim();
                (ok && valid_word(v)).then(|| v.to_owned())
            }
        }
    }

    fn compare(&self, a: &str, b: &str) -> Option<Ordering> {
        match self.kind()? {
            Kind::Apk => {
                let (_, out) = output("apk", &["version", "-t", a, b])?;
                match out.trim() {
                    "<" => Some(Ordering::Less),
                    "=" => Some(Ordering::Equal),
                    ">" => Some(Ordering::Greater),
                    _ => None,
                }
            }
            Kind::Deb => {
                let is = |op: &str| {
                    Command::new("dpkg")
                        .args(["--compare-versions", a, op, b])
                        .status()
                        .ok()
                        .map(|s| s.success())
                };
                if is("lt")? {
                    Some(Ordering::Less)
                } else if is("gt")? {
                    Some(Ordering::Greater)
                } else {
                    Some(Ordering::Equal)
                }
            }
        }
    }
}

/// The version in one line of `apk list --installed NAME`.
fn apk_list_version(line: &str, name: &str) -> Option<String> {
    let first = line.split_whitespace().next()?;
    let v = first.strip_prefix(name)?.strip_prefix('-')?;
    (v.starts_with(|c: char| c.is_ascii_digit()) && valid_word(v)).then(|| v.to_owned())
}

/// One package an update replaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// Its name.
    pub name: String,
    /// The version installed now.
    pub from: String,
    /// The version it brings.
    pub to: String,
    /// Its file inside the update.
    pub file: String,
    /// The file's size.
    pub bytes: u64,
}

/// What installing an update would do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The update's version.
    pub version: String,
    /// The package manager.
    pub kind: Kind,
    /// The packages it replaces, in the list's order.
    pub steps: Vec<Step>,
    /// Going back to a version this device kept (D132): packages may be older than those
    /// installed.
    pub back: bool,
}

impl Plan {
    /// The size of the packages it installs.
    pub fn bytes(&self) -> u64 {
        self.steps.iter().map(|s| s.bytes).sum()
    }
}

/// Check everything in `c`: the list, its signature against `keys`, every package against the
/// list, and the list against what `sys` has installed. `scratch` is a folder only the caller can
/// write, for the signature check.
pub fn check(
    c: &Contents,
    keys: &[PathBuf],
    scratch: &Path,
    sys: &impl System,
) -> Result<Plan, Problem> {
    let text = std::str::from_utf8(&c.manifest).map_err(|_| Problem::NotAnUpdate)?;
    let m = Manifest::parse(text)?;
    signed_by(&c.manifest, &c.signature, keys, scratch)?;
    // Every file listed, with the listed contents, and nothing else.
    if c.files.len() != m.packages.len() {
        return Err(Problem::Damaged);
    }
    for p in &m.packages {
        match c.files.get(&p.file) {
            Some((sha, _)) if *sha == p.sha256 => {}
            _ => return Err(Problem::Damaged),
        }
    }
    plan(&m, &c.files, sys)
}

/// Which packages `m` replaces on `sys`: those installed in an older version. Refuses the whole
/// update when one would go back to an older version, so an old update cannot undo a fix.
pub fn plan(
    m: &Manifest,
    files: &BTreeMap<String, (String, u64)>,
    sys: &impl System,
) -> Result<Plan, Problem> {
    if sys.kind() != Some(m.kind) || sys.arch().as_deref() != Some(m.arch.as_str()) {
        return Err(Problem::WrongSystem);
    }
    let mut steps = Vec::new();
    for p in &m.packages {
        let Some(now) = sys.installed(&p.name) else {
            continue;
        };
        match sys.compare(&p.version, &now) {
            Some(Ordering::Greater) => steps.push(Step {
                name: p.name.clone(),
                from: now,
                to: p.version.clone(),
                file: p.file.clone(),
                bytes: files.get(&p.file).map_or(0, |f| f.1),
            }),
            Some(Ordering::Equal) => {}
            Some(Ordering::Less) => return Err(Problem::Older(p.name.clone())),
            None => return Err(Problem::NotAnUpdate),
        }
    }
    if steps.is_empty() {
        return Err(Problem::NothingNew);
    }
    Ok(Plan {
        version: m.version.clone(),
        kind: m.kind,
        steps,
        back: false,
    })
}

/// Check a version this device kept (D132, `docs/23`) as [`check`] does, for going back to it:
/// the same signature and package checks, but a package may be older than the one installed.
/// Only the root helper calls this, and only for a folder it kept itself.
pub fn check_back(
    c: &Contents,
    keys: &[PathBuf],
    scratch: &Path,
    sys: &impl System,
) -> Result<Plan, Problem> {
    let text = std::str::from_utf8(&c.manifest).map_err(|_| Problem::NotAnUpdate)?;
    let m = Manifest::parse(text)?;
    signed_by(&c.manifest, &c.signature, keys, scratch)?;
    if c.files.len() != m.packages.len() {
        return Err(Problem::Damaged);
    }
    for p in &m.packages {
        match c.files.get(&p.file) {
            Some((sha, _)) if *sha == p.sha256 => {}
            _ => return Err(Problem::Damaged),
        }
    }
    plan_back(&m, &c.files, sys)
}

/// Which packages going back to `m` replaces on `sys`: those installed in another version.
pub fn plan_back(
    m: &Manifest,
    files: &BTreeMap<String, (String, u64)>,
    sys: &impl System,
) -> Result<Plan, Problem> {
    if sys.kind() != Some(m.kind) || sys.arch().as_deref() != Some(m.arch.as_str()) {
        return Err(Problem::WrongSystem);
    }
    let mut steps = Vec::new();
    for p in &m.packages {
        let Some(now) = sys.installed(&p.name) else {
            continue;
        };
        match sys.compare(&p.version, &now) {
            Some(Ordering::Equal) => {}
            Some(_) => steps.push(Step {
                name: p.name.clone(),
                from: now,
                to: p.version.clone(),
                file: p.file.clone(),
                bytes: files.get(&p.file).map_or(0, |f| f.1),
            }),
            None => return Err(Problem::NotAnUpdate),
        }
    }
    if steps.is_empty() {
        return Err(Problem::NothingNew);
    }
    Ok(Plan {
        version: m.version.clone(),
        kind: m.kind,
        steps,
        back: true,
    })
}

/// Read an update kept in a folder (D132): `update.toml`, `update.toml.sig` and the packages, as
/// [`save_folder`] wrote them. Anything else in the folder makes it damaged.
pub fn read_folder(dir: &Path) -> Result<Contents, Problem> {
    let mut contents = Contents::default();
    let entries = std::fs::read_dir(dir).map_err(|_| Problem::Unreadable)?;
    for e in entries {
        let e = e.map_err(|_| Problem::Unreadable)?;
        let name = e.file_name();
        let name = name.to_str().ok_or(Problem::Damaged)?.to_owned();
        let ft = e.file_type().map_err(|_| Problem::Unreadable)?;
        if !ft.is_file() || !valid_word(&name) {
            return Err(Problem::Damaged);
        }
        let path = e.path();
        if name == MANIFEST || name == SIGNATURE {
            let limit = if name == MANIFEST {
                MAX_MANIFEST
            } else {
                MAX_SIGNATURE
            };
            let mut bytes = Vec::new();
            std::fs::File::open(&path)
                .and_then(|f| f.take(limit + 1).read_to_end(&mut bytes))
                .map_err(|_| Problem::Unreadable)?;
            if bytes.len() as u64 > limit {
                return Err(Problem::Damaged);
            }
            if name == MANIFEST {
                contents.manifest = bytes;
            } else {
                contents.signature = bytes;
            }
            continue;
        }
        let f = std::fs::File::open(&path).map_err(|_| Problem::Unreadable)?;
        let got = hash_copy(f, None).map_err(|_| Problem::Unreadable)?;
        contents.files.insert(name, got);
    }
    if contents.manifest.is_empty() {
        return Err(Problem::NotAnUpdate);
    }
    Ok(contents)
}

/// Write the list and its signature from `c` into `dir`, beside the packages unpacked there, so
/// the folder can be kept and read again with [`read_folder`] (D132).
pub fn save_folder(c: &Contents, dir: &Path) -> io::Result<()> {
    std::fs::write(dir.join(MANIFEST), &c.manifest)?;
    std::fs::write(dir.join(SIGNATURE), &c.signature)
}

/// Read and check the update file at `path` as the person, without unpacking it, to show what it
/// would install. Uses a private folder in `runtime` for the signature check.
pub fn preview(path: &Path, runtime: &Path) -> Result<Plan, Problem> {
    let f = std::fs::File::open(path).map_err(|_| Problem::Unreadable)?;
    if f.metadata().map_err(|_| Problem::Unreadable)?.len() > MAX_ARCHIVE {
        return Err(Problem::TooLarge);
    }
    let c = read_file(&mut io::BufReader::new(f), None)?;
    let sys = Real::new();
    let scratch = private_dir(runtime, "koreink-update-check")?; // text-check: not for people (a folder name)
    let got = check(&c, &keys_for(sys.kind()), &scratch, &sys);
    let _ = std::fs::remove_dir_all(&scratch);
    got
}

/// The trusted keys for a system with package manager `kind`.
pub fn keys_for(kind: Option<Kind>) -> Vec<PathBuf> {
    let mut dirs: Vec<&Path> = KEY_DIRS.iter().map(Path::new).collect();
    if kind == Some(Kind::Apk) {
        dirs.push(Path::new(APK_KEY_DIR));
    }
    trusted_keys(&dirs)
}

/// A new folder `<stem>-<pid>-<n>` in `base` that only this user can open.
pub fn private_dir(base: &Path, stem: &str) -> Result<PathBuf, Problem> {
    use std::os::unix::fs::DirBuilderExt as _;
    let pid = std::process::id();
    for n in 0..1000u32 {
        let p = base.join(format!("{stem}-{pid}-{n}")); // text-check: not for people (a folder name)
        match std::fs::DirBuilder::new().mode(0o700).create(&p) {
            Ok(()) => return Ok(p),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(write_problem(&e)),
        }
    }
    Err(Problem::Unreadable)
}

/// Install the packages `plan` replaces, from `dir`. Output from apk or apt goes to standard
/// error, for the log.
pub fn install(plan: &Plan, dir: &Path) -> Result<(), Problem> {
    let files: Vec<PathBuf> = plan.steps.iter().map(|s| dir.join(&s.file)).collect();
    let mut cmd = match plan.kind {
        Kind::Apk => {
            let mut c = Command::new("apk");
            c.args(["add", "--no-interactive"]);
            c
        }
        Kind::Deb => {
            // apt rather than dpkg, so a new dependency comes with it.
            let mut c = Command::new("apt-get"); // text-check: not for people (a program)
            c.args(["install", "-y", "--no-install-recommends"])
                .env("DEBIAN_FRONTEND", "noninteractive"); // text-check: not for people (a setting)
            if plan.back {
                c.arg("--allow-downgrades");
            }
            c
        }
    };
    let st = cmd
        .arg("--")
        .args(&files)
        .stdin(Stdio::null())
        .stdout(io::stderr())
        .status()
        .map_err(|_| Problem::InstallFailed)?;
    if st.success() {
        Ok(())
    } else {
        Err(Problem::InstallFailed)
    }
}

/// What the helper is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Reading and checking the update.
    Checking,
    /// Installing it: from here, files are being replaced.
    Installing,
    /// Reading the distribution's package lists again (whole-system updates, D111).
    Looking,
    /// Downloading the packages of a whole-system update.
    Downloading,
    /// Downloaded and checked: the helper waits for `go` on its standard input, so the shell can
    /// draw the installing page before anything is replaced.
    Ready,
    /// Finishing an update that the power, or anything else, stopped.
    Finishing,
}

impl Stage {
    fn word(self) -> &'static str {
        match self {
            Stage::Checking => "checking",
            Stage::Installing => "installing",
            Stage::Looking => "looking",
            Stage::Downloading => "downloading",
            Stage::Ready => "ready",
            Stage::Finishing => "finishing",
        }
    }
}

/// One line the helper prints on its standard output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    /// It started a stage.
    Stage(Stage),
    /// It finished: this version is installed.
    Done(String),
    /// It stopped.
    Failed(Problem),
    /// How far the current stage is, in percent.
    Progress(u8),
    /// A package a whole-system update would change.
    Change(system::Change),
    /// Why the package manager failed, in its words, said before `failed install-failed`.
    Why(Option<String>, String),
}

impl Said {
    /// The line, without its newline.
    pub fn line(&self) -> String {
        match self {
            Said::Stage(s) => format!("stage {}", s.word()), // text-check: not for people (protocol)
            Said::Progress(n) => format!("progress {n}"), // text-check: not for people (protocol)
            Said::Change(c) => format!("change {}", c.words()), // text-check: not for people (protocol)
            Said::Done(v) => format!("done {v}"), // text-check: not for people (protocol)
            Said::Failed(p) => format!("failed {}", p.code()), // text-check: not for people (protocol)
            Said::Why(package, why) => format!(
                "why {} {}", // text-check: not for people (protocol)
                package.as_deref().unwrap_or("-"),
                one_line(why)
            ),
        }
    }

    /// Read a line.
    pub fn parse(line: &str) -> Option<Said> {
        let (word, rest) = line.trim_end().split_once(' ')?;
        match (word, rest) {
            ("stage", w) => [
                Stage::Checking,
                Stage::Installing,
                Stage::Looking,
                Stage::Downloading,
                Stage::Ready,
                Stage::Finishing,
            ]
            .into_iter()
            .find(|s| s.word() == w)
            .map(Said::Stage),
            ("progress", n) => n.parse().ok().filter(|n| *n <= 100).map(Said::Progress),
            ("change", c) => system::Change::parse(c).map(Said::Change),
            ("done", v) if valid_word(v) => Some(Said::Done(v.to_owned())),
            ("failed", code) => Problem::from_code(code).map(Said::Failed),
            ("why", rest) => {
                let (package, why) = rest.split_once(' ')?;
                let package = (package != "-").then(|| package.to_owned());
                if package.as_deref().is_some_and(|p| !valid_name(p)) {
                    return None;
                }
                Some(Said::Why(package, one_line(why)))
            }
            _ => None,
        }
    }
}

/// A package manager's line as it may be shown: no control characters, at most 200 characters.
pub fn one_line(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Where an update comes from: a file the person picks, or one the shell downloaded from Kore
/// Ink's web site (D90). Either way the file then goes through [`preview`] and [`run_helper`].
pub trait Source: fmt::Debug {
    /// The update file, on this device.
    fn fetch(&self) -> Result<PathBuf, Problem>;
}

/// An update file the person picked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSource {
    /// Where it is.
    pub path: PathBuf,
}

impl Source for FileSource {
    fn fetch(&self) -> Result<PathBuf, Problem> {
        if self.path.is_file() {
            Ok(self.path.clone())
        } else {
            Err(Problem::Unreadable)
        }
    }
}

/// True when the name looks like an update file, for the file picker.
pub fn looks_like_update(name: &str) -> bool {
    name.starts_with("koreink-update") // text-check: not for people (a file name)
        && (name.ends_with(".tar") || name.ends_with(".zip")) // text-check: not for people (file names)
}

/// Install the update at `file` through `pkexec` and the root helper, telling `told` each line
/// the helper prints. Returns the version installed.
pub fn run_helper(file: &Path, told: impl FnMut(&Said)) -> Result<String, Problem> {
    run_with(
        PKEXEC.as_ref(),
        &[HELPER.as_ref(), "install".as_ref()],
        file,
        told,
    )
}

/// `install-failed` with the helper's `why` line before it is [`Problem::PackageFailed`].
fn with_why(p: Problem, why: Option<(Option<String>, String)>) -> Problem {
    match (p, why) {
        (Problem::InstallFailed, Some((package, why))) if !why.is_empty() => {
            Problem::PackageFailed { package, why }
        }
        (p, _) => p,
    }
}

/// [`run_helper`] with another program, for tests.
pub fn run_with(
    program: &std::ffi::OsStr,
    args: &[&std::ffi::OsStr],
    file: &Path,
    mut told: impl FnMut(&Said),
) -> Result<String, Problem> {
    let input = std::fs::File::open(file).map_err(|_| Problem::Unreadable)?;
    let mut child = Command::new(program)
        .args(args)
        .stdin(input)
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| Problem::NotAllowed)?;
    let mut result = None;
    let mut why = None;
    if let Some(out) = child.stdout.take() {
        for line in io::BufReader::new(out).lines() {
            let Ok(line) = line else { break };
            let Some(said) = Said::parse(&line) else {
                continue;
            };
            told(&said);
            match said {
                Said::Done(v) => result = Some(Ok(v)),
                Said::Failed(p) => result = Some(Err(with_why(p, why.take()))),
                Said::Why(package, w) => why = Some((package, w)),
                _ => {}
            }
        }
    }
    let status = child.wait().map_err(|_| Problem::InstallFailed)?;
    match result {
        Some(r) => r,
        // pkexec exits 126 when polkit said no or the dialog was dismissed, and 127 when it could
        // not ask; the helper itself never started.
        None if matches!(status.code(), Some(126 | 127)) => Err(Problem::NotAllowed),
        None => Err(Problem::InstallFailed),
    }
}

/// Run one of the helper's whole-system commands (`system look`, `system install` or
/// `system resume`, D111) through `pkexec`, telling `told` each line it prints. When the helper
/// is [`Stage::Ready`], `told` answers whether to go on: true writes `go`, false stops it with the
/// download kept. Returns what `done` said.
pub fn run_system(what: &str, told: impl FnMut(&Said) -> bool) -> Result<String, Problem> {
    run_system_with(
        PKEXEC.as_ref(),
        &[HELPER.as_ref(), "system".as_ref(), what.as_ref()],
        told,
    )
}

/// [`run_system`] with another program, for tests.
pub fn run_system_with(
    program: &std::ffi::OsStr,
    args: &[&std::ffi::OsStr],
    mut told: impl FnMut(&Said) -> bool,
) -> Result<String, Problem> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| Problem::NotAllowed)?;
    let mut input = child.stdin.take();
    let mut result = None;
    let mut why = None;
    if let Some(out) = child.stdout.take() {
        for line in io::BufReader::new(out).lines() {
            let Ok(line) = line else { break };
            let Some(said) = Said::parse(&line) else {
                continue;
            };
            let go = told(&said);
            match said {
                Said::Done(v) => result = Some(Ok(v)),
                Said::Failed(p) => result = Some(Err(with_why(p, why.take()))),
                Said::Why(package, w) => why = Some((package, w)),
                Said::Stage(Stage::Ready) => {
                    if go {
                        if let Some(i) = input.as_mut() {
                            let _ = i.write_all(b"go\n").and_then(|()| i.flush());
                        }
                    } else {
                        input = None;
                    }
                }
                _ => {}
            }
        }
    }
    drop(input);
    let status = child.wait().map_err(|_| Problem::InstallFailed)?;
    match result {
        Some(r) => r,
        None if matches!(status.code(), Some(126 | 127)) => Err(Problem::NotAllowed),
        None => Err(Problem::InstallFailed),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn versions_for_people_leave_out_only_alpines_r0() {
        assert_eq!(super::for_people("2.0.1-r0"), "2.0.1");
        assert_eq!(super::for_people("2.0.1"), "2.0.1");
        assert_eq!(super::for_people("0.1.0-r22"), "0.1.0-r22");
        assert_eq!(super::for_people("0.1.0-r20"), "0.1.0-r20");
    }

    use super::*;

    #[test]
    fn codes_go_both_ways() {
        for p in [
            Problem::Unreadable,
            Problem::TooLarge,
            Problem::NotAnUpdate,
            Problem::Damaged,
            Problem::NotSigned,
            Problem::NoChecker,
            Problem::WrongSystem,
            Problem::NothingNew,
            Problem::Older("koreink-shell".into()),
            Problem::NoSpace,
            Problem::NotAllowed,
            Problem::Busy,
            Problem::InstallFailed,
            Problem::LowBattery(40),
            Problem::Offline,
            Problem::Cancelled,
        ] {
            assert_eq!(Problem::from_code(&p.code()), Some(p.clone()));
            assert_eq!(
                Said::parse(&Said::Failed(p.clone()).line()),
                Some(Said::Failed(p))
            );
        }
        assert_eq!(Problem::from_code("older ../etc"), None);
        assert_eq!(
            Said::parse("done 0.1.0-r3\n"),
            Some(Said::Done("0.1.0-r3".into()))
        );
        assert_eq!(Said::parse("done ../x y"), None);
    }

    #[test]
    fn names_and_files() {
        assert!(valid_name("koreink-shell"));
        assert!(!valid_name("busybox"));
        assert!(!valid_name("koreink/../x"));
        assert!(valid_file("koreink-0.1.0-r3.apk", Kind::Apk));
        assert!(!valid_file("koreink-0.1.0-r3.apk", Kind::Deb));
        assert!(!valid_file(".apk", Kind::Apk));
        assert!(!valid_file("a/b.apk", Kind::Apk));
        assert!(valid_file("koreink_0.1.0-3_arm64.deb", Kind::Deb));
        assert!(looks_like_update("koreink-update-0.1.0-r3-aarch64.tar"));
        assert!(!looks_like_update("notes.tar"));
    }

    #[test]
    fn apk_list_lines() {
        let l = "koreink-shell-0.1.0-r2 x86_64 {koreink} (MIT OR Apache-2.0) [installed]";
        assert_eq!(
            apk_list_version(l, "koreink-shell").as_deref(),
            Some("0.1.0-r2")
        );
        assert_eq!(apk_list_version(l, "koreink"), None);
    }
}
