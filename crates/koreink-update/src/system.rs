// SPDX-License-Identifier: MIT OR Apache-2.0
//! Whole-system updates (docs/04 "System updates", D111).
//!
//! The root helper updates every package the distribution has a newer version of, in three
//! stages, so that a power cut at any moment leaves a device that starts:
//!
//! 1. **Looking** reads the distribution's signed package lists again (`apk update`,
//!    `apt-get update`) and asks the package manager what an upgrade would change. Nothing
//!    installed changes.
//! 2. **Downloading** fetches every package the upgrade needs into [`CACHE`], where apk and apt
//!    check each one against the signed lists. Nothing installed changes, and a download that
//!    stops is picked up again the next time.
//! 3. **Installing** writes a [`Journal`] first, then installs from [`CACHE`] with the network
//!    off, so nothing can stop halfway for want of a package. The journal is removed only when
//!    the package manager has finished. If the power goes in between, the journal is still there,
//!    and [`finish`] (the helper's `system resume`, which the start-time service runs before the
//!    session starts) lets the package manager repair what it was doing and installs the rest
//!    from the same downloaded packages.
//!
//! Updates from a file (D82) are journaled the same way, with their checked packages kept until
//! they are installed.
//!
//! Before downloading and again before installing, the helper checks the battery as [`Rule`]
//! says: 40%, or 20% while charging, which a device's data file may raise.

use std::io::{self, BufRead, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::{Kind, Problem, valid_word};

/// Where the packages of a whole-system update are downloaded to. Kept until they are
/// installed, so a stopped download or install can go on.
pub const CACHE: &str = "/var/cache/koreink/system"; // text-check: not for people (a path)
/// The journal of an update being installed. Readable by everyone, so the shell can say that an
/// update stopped.
pub const JOURNAL: &str = "/var/lib/koreink/update/journal.toml"; // text-check: not for people (a path)
/// Files that may raise the battery needed: the device's package ships the first, the device's
/// owner may write the second.
pub const RULE_FILES: [&str; 2] = [
    "/usr/share/koreink/update.toml", // text-check: not for people (a path)
    "/etc/koreink/update.toml",       // text-check: not for people (a path)
];
/// Where the kernel lists batteries and chargers.
pub const SUPPLY_DIR: &str = "/sys/class/power_supply"; // text-check: not for people (a path)

/// How much battery an update needs (docs/04).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule {
    /// Percent needed on battery.
    pub min: u8,
    /// Percent needed with a charger connected.
    pub min_charging: u8,
}

impl Default for Rule {
    fn default() -> Rule {
        Rule {
            min: 40,
            min_charging: 20,
        }
    }
}

impl Rule {
    /// The rule after reading `text`, an `update.toml` with `min_charge` and
    /// `min_charge_charging`. A file may raise the numbers, never lower them, so a device's file
    /// cannot make updates less safe.
    pub fn with(self, text: &str) -> Rule {
        let Ok(doc) = text.parse::<toml_edit::DocumentMut>() else {
            return self;
        };
        let get = |key: &str| {
            doc.get(key)
                .and_then(|v| v.as_integer())
                .and_then(|n| u8::try_from(n.clamp(0, 100)).ok())
        };
        Rule {
            min: get("min_charge").map_or(self.min, |n| n.max(self.min)), // text-check: not for people (a key)
            min_charging: get("min_charge_charging") // text-check: not for people (a key)
                .map_or(self.min_charging, |n| n.max(self.min_charging)),
        }
    }

    /// The rule from [`RULE_FILES`] under `root` (`/` on the device).
    pub fn read(root: &Path) -> Rule {
        RULE_FILES.iter().fold(Rule::default(), |rule, f| {
            let path = root.join(f.trim_start_matches('/'));
            match std::fs::read_to_string(path) {
                Ok(text) => rule.with(&text),
                Err(_) => rule,
            }
        })
    }

    /// The percent needed now, when `charge` is below it.
    pub fn short(&self, charge: Charge) -> Option<u8> {
        let needs = if charge.charging {
            self.min_charging
        } else {
            self.min
        };
        (charge.percent < needs).then_some(needs)
    }
}

/// The battery's charge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Charge {
    /// Percent, 0 to 100.
    pub percent: u8,
    /// True when a charger is connected.
    pub charging: bool,
}

/// The device's battery, from the kernel's power supply folders. `None` when it has none, such
/// as a computer on mains power, where the charge rule does not apply.
pub fn read_charge(dir: &Path) -> Option<Charge> {
    let read = |p: &Path, f: &str| {
        std::fs::read_to_string(p.join(f))
            .ok()
            .map(|s| s.trim().to_owned())
    };
    let mut battery = None;
    let mut mains = false;
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        match read(&p, "type").as_deref() {
            Some("Battery") => {
                // A pen's or a mouse's battery is not the device's.
                if read(&p, "scope").as_deref() == Some("Device") {
                    continue;
                }
                let Some(percent) = read(&p, "capacity").and_then(|c| c.parse::<u8>().ok()) else {
                    continue;
                };
                let status = read(&p, "status").unwrap_or_default();
                let charging = matches!(status.as_str(), "Charging" | "Full");
                battery.get_or_insert(Charge {
                    percent: percent.min(100),
                    charging,
                });
            }
            Some("Mains" | "USB" | "USB_C" | "USB_PD") => {
                mains |= read(&p, "online").as_deref() == Some("1");
            }
            _ => {}
        }
    }
    battery.map(|b| Charge {
        charging: b.charging || mains,
        ..b
    })
}

/// Check the battery against the rule; `Problem::LowBattery` says how much is needed.
pub fn check_charge(rule: Rule, charge: Option<Charge>) -> Result<(), Problem> {
    match charge.and_then(|c| rule.short(c)) {
        Some(needs) => Err(Problem::LowBattery(needs)),
        None => Ok(()),
    }
}

/// One package an upgrade changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// The package's name.
    pub name: String,
    /// The version installed now, or `None` for a package the upgrade adds.
    pub from: Option<String>,
    /// The version it installs.
    pub to: String,
}

impl Change {
    /// The line the helper prints, after `change `.
    pub fn words(&self) -> String {
        format!(
            "{} {} {}",
            self.name,
            self.from.as_deref().unwrap_or("-"),
            self.to
        ) // text-check: not for people (protocol)
    }

    /// Read [`Change::words`].
    pub fn parse(s: &str) -> Option<Change> {
        let mut w = s.split(' ');
        let (name, from, to) = (w.next()?, w.next()?, w.next()?);
        if w.next().is_some()
            || !valid_word(name)
            || !valid_word(to)
            || (from != "-" && !valid_word(from))
        {
            return None;
        }
        Some(Change {
            name: name.to_owned(),
            from: (from != "-").then(|| from.to_owned()),
            to: to.to_owned(),
        })
    }
}

/// What `apk upgrade --simulate` says it would do:
/// `( 1/12) Upgrading musl (1.2.6-r2 -> 1.2.6-r5)` or `(3/4) Installing foo (1.0-r0)`.
pub fn apk_changes(out: &str) -> Vec<Change> {
    out.lines()
        .filter_map(|l| {
            let rest = l.trim_start().strip_prefix('(')?;
            let (_, rest) = rest.split_once(')')?;
            let mut w = rest.split_whitespace();
            let verb = w.next()?;
            let name = w.next()?;
            let versions: Vec<&str> = w
                .map(|x| x.trim_matches(|c| c == '(' || c == ')'))
                .collect();
            let (from, to) = match (verb, versions.as_slice()) {
                ("Upgrading" | "Downgrading" | "Replacing", [from, "->", to]) => {
                    (Some((*from).to_owned()), (*to).to_owned())
                }
                ("Installing", [to]) => (None, (*to).to_owned()),
                _ => return None,
            };
            (valid_word(name) && valid_word(&to) && from.as_deref().is_none_or(valid_word)).then(
                || Change {
                    name: name.to_owned(),
                    from,
                    to,
                },
            )
        })
        .collect()
}

/// What `apk list --upgradable` says: `musl-1.2.6-r9 x86_64 {musl} (MIT) [upgradable from:
/// musl-1.2.6-r6]`, one package a line.
pub fn apk_upgradable(out: &str) -> Vec<Change> {
    out.lines()
        .filter_map(|l| {
            let (new, rest) = l.trim().split_once(' ')?;
            let old = rest
                .split_once("[upgradable from: ")? // text-check: not for people (apk's words)
                .1
                .strip_suffix(']')?;
            let (name, to) = apk_name_version(new)?;
            let (old_name, from) = apk_name_version(old)?;
            (name == old_name && valid_word(name) && valid_word(to) && valid_word(from)).then(
                || Change {
                    name: name.to_owned(),
                    from: Some(from.to_owned()),
                    to: to.to_owned(),
                },
            )
        })
        .collect()
}

/// `musl-utils-1.2.6-r9` as `("musl-utils", "1.2.6-r9")`.
fn apk_name_version(nv: &str) -> Option<(&str, &str)> {
    let (rest, release) = nv.rsplit_once('-')?;
    if !release.starts_with('r') {
        return None;
    }
    let (name, _) = rest.rsplit_once('-')?;
    Some((name, &nv[name.len() + 1..]))
}

/// The package manager's own words on why it failed, from what it printed: the package, when a
/// line names one, and the line. apk says `ERROR: name-1.0-r0.post-upgrade: script exited with
/// error 1`; dpkg says `dpkg: error processing package name (--configure):`, apt `E: ...`.
pub fn failure(kind: Kind, lines: &[String]) -> Option<(Option<String>, String)> {
    let clean = |l: &str| -> String {
        l.chars()
            .filter(|c| !c.is_control())
            .take(200)
            .collect::<String>()
            .trim()
            .to_owned()
    };
    match kind {
        Kind::Apk => {
            let line = lines
                .iter()
                .find_map(|l| l.trim().strip_prefix("ERROR: "))?;
            let package = line
                .split_once(':')
                .map(|(p, _)| p.split('.').next().unwrap_or(p))
                .and_then(apk_name_version)
                .map(|(n, _)| n.to_owned())
                .filter(|n| valid_word(n));
            Some((package, clean(line)))
        }
        Kind::Deb => {
            let package = lines.iter().find_map(|l| {
                let rest = l.trim().strip_prefix("dpkg: error processing package ")?;
                let name = rest.split_whitespace().next()?;
                let name = name.split(':').next().unwrap_or(name);
                valid_word(name).then(|| name.to_owned())
            });
            let line = lines
                .iter()
                .rev()
                .find_map(|l| l.trim().strip_prefix("E: "))
                .or_else(|| {
                    lines
                        .iter()
                        .find(|l| l.trim().starts_with("dpkg: error"))
                        .map(String::as_str)
                })?;
            Some((package, clean(line)))
        }
    }
}

/// What `apt-get -s upgrade` says it would do: `Inst bash [5.3-4+b1] (5.3-4+b2 Debian:testing
/// [amd64])`, or with no `[old]` for a new package.
pub fn apt_changes(out: &str) -> Vec<Change> {
    out.lines()
        .filter_map(|l| {
            let rest = l.strip_prefix("Inst ")?;
            let (name, rest) = rest.split_once(' ')?;
            let (from, rest) = match rest.strip_prefix('[') {
                Some(r) => {
                    let (v, r) = r.split_once("] ")?;
                    (Some(v.to_owned()), r)
                }
                None => (None, rest),
            };
            let to = rest.strip_prefix('(')?.split(' ').next()?.to_owned();
            (valid_word(name) && valid_word(&to) && from.as_deref().is_none_or(valid_word)).then(
                || Change {
                    name: name.to_owned(),
                    from,
                    to,
                },
            )
        })
        .collect()
}

/// The percent in one line of progress: apk's `--progress-fd` gives `done/total`, apt's
/// `APT::Status-Fd` gives `pmstatus:package:percent:words` (and `dlstatus:` while downloading).
pub fn progress(line: &str) -> Option<u8> {
    let line = line.trim();
    let percent = if let Some(rest) = line
        .strip_prefix("pmstatus:")
        .or_else(|| line.strip_prefix("dlstatus:"))
    {
        rest.split(':').nth(1)?.parse::<f64>().ok()?
    } else {
        let first = line.split(' ').next()?;
        let (done, total) = first.split_once('/')?;
        let (done, total) = (done.parse::<u64>().ok()?, total.parse::<u64>().ok()?);
        if total == 0 {
            return None;
        }
        done as f64 * 100.0 / total as f64
    };
    (percent.is_finite() && percent >= 0.0).then(|| percent.min(100.0) as u8)
}

/// What an update being installed was, written before anything is replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Journal {
    /// The package manager.
    pub kind: Kind,
    /// What is installed.
    pub what: Journaled,
    /// What it changes.
    pub changes: Vec<Change>,
}

/// Where an update being installed takes its packages from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Journaled {
    /// A whole-system upgrade, from packages downloaded to this folder.
    System(PathBuf),
    /// An update from a file (D82): these checked packages, in a folder only root can write.
    File(PathBuf, Vec<String>),
}

impl Journal {
    /// The journal as a file.
    pub fn to_toml(&self) -> String {
        let q = quote;
        let mut s = format!("format = 1\npackages = {}\n", q(self.kind.word())); // text-check: not for people (a file format)
        match &self.what {
            Journaled::System(dir) => {
                let dir = q(&dir.to_string_lossy());
                s.push_str(&format!("from = \"system\"\ndir = {dir}\n")); // text-check: not for people (a file format)
            }
            Journaled::File(dir, files) => {
                let dir = q(&dir.to_string_lossy());
                let list: Vec<String> = files.iter().map(|f| q(f)).collect();
                let list = list.join(", ");
                s.push_str(&format!("from = \"file\"\ndir = {dir}\nfiles = [{list}]\n")); // text-check: not for people (a file format)
            }
        }
        for c in &self.changes {
            let (name, to) = (q(&c.name), q(&c.to));
            s.push_str(&format!("\n[[change]]\nname = {name}\nto = {to}\n")); // text-check: not for people (a file format)
            if let Some(f) = &c.from {
                s.push_str(&format!("from = {}\n", q(f))); // text-check: not for people (a file format)
            }
        }
        s
    }

    /// Read a journal.
    pub fn parse(text: &str) -> Option<Journal> {
        let doc = text.parse::<toml_edit::DocumentMut>().ok()?;
        let s = |t: &dyn toml_edit::TableLike, k: &str| -> Option<String> {
            t.get(k)?.as_str().map(str::to_owned)
        };
        let root = doc.as_table();
        if root.get("format")?.as_integer()? != 1 {
            return None;
        }
        let kind = Kind::parse(&s(root, "packages")?)?;
        let dir = PathBuf::from(s(root, "dir")?);
        if !dir.is_absolute() {
            return None;
        }
        let what = match s(root, "from")?.as_str() {
            "system" => Journaled::System(dir),
            "file" => {
                let files: Option<Vec<String>> = root
                    .get("files")?
                    .as_array()?
                    .iter()
                    .map(|v| {
                        v.as_str()
                            .filter(|f| valid_word(f) && !f.contains(':'))
                            .map(str::to_owned)
                    })
                    .collect();
                Journaled::File(dir, files?)
            }
            _ => return None,
        };
        let mut changes = Vec::new();
        if let Some(list) = root.get("change").and_then(|c| c.as_array_of_tables()) {
            for t in list {
                let name = s(t, "name")?;
                let to = s(t, "to")?;
                let from = s(t, "from");
                if !valid_word(&name) || !valid_word(&to) || !from.as_deref().is_none_or(valid_word)
                {
                    return None;
                }
                changes.push(Change { name, from, to });
            }
        }
        Some(Journal {
            kind,
            what,
            changes,
        })
    }

    /// The journal at `path`, if an update was stopped. A journal that cannot be read still
    /// means one was.
    pub fn read(path: &Path) -> Result<Option<Journal>, Problem> {
        match std::fs::read_to_string(path) {
            Ok(text) => Journal::parse(&text).map(Some).ok_or(Problem::Unreadable),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(_) => Err(Problem::Unreadable),
        }
    }

    /// Write the journal to `path` so that it survives a power cut: a new file, flushed to the
    /// disk, renamed over the old one, and the folder flushed too.
    pub fn write(&self, path: &Path) -> Result<(), Problem> {
        let dir = path.parent().ok_or(Problem::Unreadable)?;
        std::fs::create_dir_all(dir).map_err(|e| crate::write_problem(&e))?;
        let tmp = dir.join(".journal.toml.new"); // text-check: not for people (a file name)
        {
            let mut f = std::fs::File::create(&tmp).map_err(|e| crate::write_problem(&e))?;
            f.write_all(self.to_toml().as_bytes())
                .and_then(|()| f.sync_all())
                .map_err(|e| crate::write_problem(&e))?;
        }
        std::fs::rename(&tmp, path).map_err(|e| crate::write_problem(&e))?;
        sync_dir(dir);
        Ok(())
    }
}

/// `s` as a TOML string.
fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", u32::from(c))), // text-check: not for people (an escape)
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Remove the journal: the update is installed.
pub fn clear_journal(path: &Path) {
    let _ = std::fs::remove_file(path);
    if let Some(dir) = path.parent() {
        sync_dir(dir);
    }
}

fn sync_dir(dir: &Path) {
    if let Ok(d) = std::fs::File::open(dir) {
        let _ = d.sync_all();
    }
}

/// The package manager's commands for each stage. Kept apart from running them, so the tests can
/// check them without a package manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The package manager.
    pub kind: Kind,
    /// Where packages are downloaded to.
    pub cache: PathBuf,
}

/// One program and its arguments.
pub type Cmd = (&'static str, Vec<String>);

fn strings(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| (*s).to_owned()).collect()
}

impl Plan {
    fn apk(&self, rest: &[&str]) -> Cmd {
        let mut a = strings(&["--cache-dir"]);
        a.push(self.cache.to_string_lossy().into_owned());
        a.extend(strings(&["--no-interactive"]));
        a.extend(strings(rest));
        ("apk", a)
    }

    fn apt(&self, rest: &[&str]) -> Cmd {
        let mut a = strings(&["-q", "-y", "-o"]);
        let cache = self.cache.to_string_lossy();
        a.push(format!("Dir::Cache::archives={cache}")); // text-check: not for people (an option)
        a.extend(strings(&[
            // Keep the device's own settings files; a new one is put beside them.
            "-o",
            "Dpkg::Options::=--force-confdef",
            "-o",
            "Dpkg::Options::=--force-confold",
        ]));
        a.extend(strings(rest));
        ("apt-get", a) // text-check: not for people (a program)
    }

    /// Read the signed package lists again.
    pub fn refresh(&self) -> Cmd {
        match self.kind {
            Kind::Apk => self.apk(&["update"]),
            Kind::Deb => self.apt(&["update"]),
        }
    }

    /// Say what an upgrade would change, changing nothing. For apk this is `list --upgradable`,
    /// which only reads: on the Boox (2.0.1) `upgrade --simulate` really installed the upgrade.
    pub fn simulate(&self) -> Cmd {
        match self.kind {
            Kind::Apk => self.apk(&["list", "--upgradable"]),
            // `upgrade` never removes a package; `--with-new-pkgs` lets it add new dependencies.
            Kind::Deb => self.apt(&["-s", "upgrade", "--with-new-pkgs"]),
        }
    }

    /// Download everything the upgrade needs, checked against the signed lists.
    pub fn download(&self) -> Cmd {
        match self.kind {
            Kind::Apk => self.apk(&["--progress-fd", "1", "cache", "download", "--upgrade"]),
            Kind::Deb => self.apt(&["-d", "-o", "APT::Status-Fd=1", "upgrade", "--with-new-pkgs"]),
        }
    }

    /// Install the downloaded upgrade with the network off.
    /// Each step comes with the share of the whole it is, in percent, so progress never goes
    /// back: apk 3 first updates itself in a step of its own (its "preupgrade"), which is run
    /// apart here.
    pub fn install(&self) -> Vec<(Cmd, u8)> {
        match self.kind {
            Kind::Apk => vec![
                (
                    self.apk(&[
                        "--no-network",
                        "--progress-fd",
                        "1",
                        "upgrade",
                        "--preupgrade-only",
                    ]),
                    10,
                ),
                (
                    self.apk(&[
                        "--no-network",
                        "--progress-fd",
                        "1",
                        "upgrade",
                        "--preupgrade=no",
                    ]),
                    90,
                ),
            ],
            Kind::Deb => vec![(
                self.apt(&[
                    "--no-download",
                    "-o",
                    "APT::Status-Fd=1",
                    "upgrade",
                    "--with-new-pkgs",
                ]),
                100,
            )],
        }
    }

    /// Let the package manager repair what it was doing when the power went, before
    /// [`Plan::install`] runs again. `reinstall` are downloaded packages to put in again whole,
    /// because the cut came while they were being unpacked ([`must_reinstall`]).
    pub fn repair(&self, reinstall: &[PathBuf]) -> Vec<Cmd> {
        match self.kind {
            // `apk fix` reinstalls the packages its database marks as broken.
            Kind::Apk => vec![self.apk(&["--no-network", "fix"])],
            Kind::Deb => {
                let configure = (
                    "dpkg",
                    strings(&["--configure", "-a", "--force-confdef", "--force-confold"]),
                );
                let mut cmds = vec![configure.clone()];
                if !reinstall.is_empty() {
                    let mut c = (
                        "dpkg",
                        strings(&["-i", "--force-confdef", "--force-confold", "--"]),
                    );
                    c.1.extend(reinstall.iter().map(|p| p.to_string_lossy().into_owned()));
                    cmds.push(c);
                    cmds.push(configure);
                }
                cmds.push(self.apt(&["--no-download", "-f", "install"]));
                cmds
            }
        }
    }

    /// The command that lists each installed package's state, for [`must_reinstall`].
    pub fn states(&self) -> Option<Cmd> {
        match self.kind {
            Kind::Apk => None,
            Kind::Deb => Some((
                "dpkg-query",
                strings(&["-W", "-f", "${db:Status-Abbrev}|${Package}\n"]),
            )),
        }
    }

    /// Install an update file's packages, from `dir` (D82).
    pub fn install_files(&self, dir: &Path, files: &[String]) -> Cmd {
        let paths = files
            .iter()
            .map(|f| dir.join(f).to_string_lossy().into_owned());
        match self.kind {
            Kind::Apk => {
                let mut c = (
                    "apk",
                    strings(&["add", "--no-interactive", "--progress-fd", "1", "--"]),
                );
                c.1.extend(paths);
                c
            }
            Kind::Deb => {
                // apt rather than dpkg, so a new dependency comes with it.
                let mut c = self.apt(&[
                    "-o",
                    "APT::Status-Fd=1",
                    "install",
                    "--no-install-recommends",
                    "--",
                ]);
                c.1.extend(paths);
                c
            }
        }
    }
}

/// The packages that dpkg says must be installed again, from `dpkg-query`'s
/// `${db:Status-Abbrev}|${Package}` lines: those whose third letter is `R`, as after a power cut
/// while one was unpacked. Each comes with its downloaded file in `cache`, when there is one.
pub fn must_reinstall(states: &str, cache: &Path) -> Vec<PathBuf> {
    let files: Vec<String> = std::fs::read_dir(cache)
        .map(|r| {
            r.flatten()
                .filter_map(|e| e.file_name().to_str().map(str::to_owned))
                .filter(|n| n.ends_with(".deb"))
                .collect()
        })
        .unwrap_or_default();
    states
        .lines()
        .filter_map(|l| {
            let (abbrev, name) = l.split_once('|')?;
            if abbrev.chars().nth(2) != Some('R') {
                return None;
            }
            let name = name.trim();
            let name = name.split(':').next()?;
            let prefix = format!("{name}_"); // text-check: not for people (a file name)
            let file = files.iter().find(|f| f.starts_with(&prefix))?;
            Some(cache.join(file))
        })
        .collect()
}

/// Run each of `steps`, saying progress through `told` as a share of the whole. False at the
/// first step that fails.
pub fn run_steps(steps: &[(Cmd, u8)], told: impl FnMut(u8)) -> bool {
    run_steps_kept(steps, told).0
}

/// [`run_steps`], also giving back the failed step's last lines, as [`run_kept`] does.
pub fn run_steps_kept(steps: &[(Cmd, u8)], mut told: impl FnMut(u8)) -> (bool, Vec<String>) {
    let mut done = 0u32;
    for (cmd, share) in steps {
        let share = u32::from(*share);
        let (ok, kept) = run_kept(cmd, |l| {
            if let Some(n) = progress(l) {
                let whole = (done + share * u32::from(n) / 100).min(100);
                told(u8::try_from(whole).unwrap_or(100));
            }
        });
        if !ok {
            return (false, kept);
        }
        done += share;
    }
    (true, Vec::new())
}

/// Run `cmd`, with its standard output read line by line into `line`, and what it says for
/// people sent to standard error for the log. True when it succeeded.
pub fn run(cmd: &Cmd, line: impl FnMut(&str)) -> bool {
    run_kept(cmd, line).0
}

/// How many of a command's last lines [`run_kept`] keeps, for [`failure`].
const KEPT_LINES: usize = 200;

/// [`run`], also giving back the last lines it printed on either output, so a failure can be
/// told in the package manager's own words.
pub fn run_kept(cmd: &Cmd, mut line: impl FnMut(&str)) -> (bool, Vec<String>) {
    let (program, args) = cmd;
    let child = Command::new(program)
        .args(args)
        .env("DEBIAN_FRONTEND", "noninteractive") // text-check: not for people (a setting)
        .env("LC_ALL", "C") // text-check: not for people (a setting)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let Ok(mut child) = child else {
        return (false, Vec::new());
    };
    // Its errors, passed on to the log as they come and kept.
    let errors = child.stderr.take().and_then(|e| {
        std::thread::Builder::new()
            .name("stderr".into())
            .spawn(move || {
                let mut kept = Vec::new();
                let mut err = io::stderr();
                for l in io::BufReader::new(e).lines() {
                    let Ok(l) = l else { break };
                    let _ = writeln!(err, "{l}"); // text-check: not for people (a log line)
                    if kept.len() >= KEPT_LINES {
                        kept.remove(0);
                    }
                    kept.push(l);
                }
                kept
            })
            .ok()
    });
    let mut kept = Vec::new();
    if let Some(out) = child.stdout.take() {
        let mut err = io::stderr();
        for l in io::BufReader::new(out).lines() {
            let Ok(l) = l else { break };
            let _ = writeln!(err, "{l}"); // text-check: not for people (a log line)
            line(&l);
            if kept.len() >= KEPT_LINES {
                kept.remove(0);
            }
            kept.push(l);
        }
    }
    let ok = child.wait().is_ok_and(|s| s.success());
    if let Some(e) = errors.and_then(|t| t.join().ok()) {
        kept.extend(e);
    }
    (ok, kept)
}

/// Bytes in the files of `dir`, not counting folders inside it.
pub fn folder_size(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .map(|r| {
            r.flatten()
                .filter_map(|e| e.metadata().ok())
                .filter(|m| m.is_file())
                .map(|m| m.len())
                .sum()
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rule_only_goes_up() {
        let r = Rule::default();
        assert_eq!(
            r.with("min_charge = 50\nmin_charge_charging = 30"),
            Rule {
                min: 50,
                min_charging: 30
            }
        );
        assert_eq!(r.with("min_charge = 10\nmin_charge_charging = 5"), r);
        assert_eq!(
            r.with("min_charge = 400"),
            Rule {
                min: 100,
                min_charging: 20
            }
        );
        assert_eq!(r.with("not toml ["), r);
        let c = |percent, charging| Charge { percent, charging };
        assert_eq!(r.short(c(39, false)), Some(40));
        assert_eq!(r.short(c(40, false)), None);
        assert_eq!(r.short(c(19, true)), Some(20));
        assert_eq!(r.short(c(25, true)), None);
        assert_eq!(check_charge(r, None), Ok(()));
        assert_eq!(
            check_charge(r, Some(c(5, true))),
            Err(Problem::LowBattery(20))
        );
    }

    #[test]
    fn rule_files() {
        let root = std::env::temp_dir().join(format!("koreink-rule-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("usr/share/koreink")).unwrap();
        std::fs::create_dir_all(root.join("etc/koreink")).unwrap();
        std::fs::write(
            root.join("usr/share/koreink/update.toml"),
            "min_charge = 60\n",
        )
        .unwrap();
        std::fs::write(
            root.join("etc/koreink/update.toml"),
            "min_charge = 45\nmin_charge_charging = 35\n",
        )
        .unwrap();
        assert_eq!(
            Rule::read(&root),
            Rule {
                min: 60,
                min_charging: 35
            }
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn charge_from_sysfs() {
        let d = std::env::temp_dir().join(format!("koreink-supply-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let put = |dev: &str, f: &str, v: &str| {
            std::fs::create_dir_all(d.join(dev)).unwrap();
            std::fs::write(d.join(dev).join(f), format!("{v}\n")).unwrap();
        };
        assert_eq!(read_charge(&d), None);
        std::fs::create_dir_all(&d).unwrap();
        put("pen", "type", "Battery");
        put("pen", "scope", "Device");
        put("pen", "capacity", "3");
        put("battery", "type", "Battery");
        put("battery", "capacity", "57");
        put("battery", "status", "Discharging");
        assert_eq!(
            read_charge(&d),
            Some(Charge {
                percent: 57,
                charging: false
            })
        );
        put("usb", "type", "USB");
        put("usb", "online", "1");
        assert_eq!(
            read_charge(&d),
            Some(Charge {
                percent: 57,
                charging: true
            })
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn apk_upgradable_list() {
        let out = "musl-utils-1.2.6-r9 x86_64 {musl} (MIT AND BSD-2-Clause) [upgradable from: musl-utils-1.2.6-r6]\n\
alpine-release-3.26.0_alpha20261225-r0 x86_64 {alpine-base} (MIT) [upgradable from: alpine-release-3.25.0_alpha20261128-r0]\n\
WARNING: something\n";
        assert_eq!(
            apk_upgradable(out),
            vec![
                Change {
                    name: "musl-utils".into(),
                    from: Some("1.2.6-r6".into()),
                    to: "1.2.6-r9".into()
                },
                Change {
                    name: "alpine-release".into(),
                    from: Some("3.25.0_alpha20261128-r0".into()),
                    to: "3.26.0_alpha20261225-r0".into()
                },
            ]
        );
    }

    #[test]
    fn the_looking_command_only_reads() {
        // `upgrade --simulate` installed the upgrade on the Boox with 2.0.1.
        let p = Plan {
            kind: Kind::Apk,
            cache: PathBuf::from("/c"),
        };
        let (program, args) = p.simulate();
        assert_eq!(program, "apk");
        assert!(args.iter().any(|a| a == "list"), "{args:?}");
        assert!(
            !args
                .iter()
                .any(|a| a == "upgrade" || a == "add" || a == "fix")
        );
    }

    #[test]
    fn failures_in_the_package_managers_words() {
        let lines = |t: &str| t.lines().map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(
            failure(
                Kind::Apk,
                &lines(
                    "(10/14) Upgrading systemd (263-r1 -> 263-r2)\nERROR: systemd-263-r2.post-upgrade: script exited with error 1\n1 error; 1387.1 MiB in 644 packages"
                )
            ),
            Some((
                Some("systemd".into()),
                "systemd-263-r2.post-upgrade: script exited with error 1".into()
            ))
        );
        assert_eq!(
            failure(Kind::Apk, &lines("ERROR: unable to select packages:")),
            Some((None, "unable to select packages:".into()))
        );
        assert_eq!(
            failure(Kind::Apk, &lines("1 error; 8 MiB in 16 packages")),
            None
        );
        assert_eq!(
            failure(
                Kind::Deb,
                &lines(
                    "dpkg: error processing package udev (--configure):\n installed udev package post-installation script subprocess returned error exit status 1\nE: Sub-process /usr/bin/dpkg returned an error code (1)"
                )
            ),
            Some((
                Some("udev".into()),
                "Sub-process /usr/bin/dpkg returned an error code (1)".into()
            ))
        );
    }

    #[test]
    fn apk_simulate() {
        let out = "WARNING: This simulation might not reliable as a preupgrade is available.\n\
( 1/12) Upgrading musl (1.2.6-r2 -> 1.2.6-r5)\n\
( 2/12) Installing libfoo (2.0-r1)\n\
( 3/12) Purging old (1-r0)\n\
OK: 8 MiB in 16 packages\n";
        assert_eq!(
            apk_changes(out),
            vec![
                Change {
                    name: "musl".into(),
                    from: Some("1.2.6-r2".into()),
                    to: "1.2.6-r5".into()
                },
                Change {
                    name: "libfoo".into(),
                    from: None,
                    to: "2.0-r1".into()
                },
            ]
        );
    }

    #[test]
    fn apt_simulate() {
        let out = "Inst debianutils [5.24] (5.25 Debian:testing [amd64])\n\
Conf debianutils (5.25 Debian:testing [amd64])\n\
Inst libc-gconv-modules-extra [2.43-9] (2.44-6 Debian:testing [amd64]) [libc6:amd64 ]\n\
Inst libnew1 (1.0-1 Debian:testing [amd64])\n";
        assert_eq!(
            apt_changes(out),
            vec![
                Change {
                    name: "debianutils".into(),
                    from: Some("5.24".into()),
                    to: "5.25".into()
                },
                Change {
                    name: "libc-gconv-modules-extra".into(),
                    from: Some("2.43-9".into()),
                    to: "2.44-6".into()
                },
                Change {
                    name: "libnew1".into(),
                    from: None,
                    to: "1.0-1".into()
                },
            ]
        );
    }

    #[test]
    fn progress_lines() {
        assert_eq!(progress("2235070/4126555 install"), Some(54));
        assert_eq!(progress("4126555/4126555 install"), Some(100));
        assert_eq!(
            progress("pmstatus:bash:6.5041:Installed bash (amd64)"),
            Some(6)
        );
        assert_eq!(
            progress("dlstatus:3:42.0:Retrieving file 3 of 30"),
            Some(42)
        );
        assert_eq!(progress("( 6/10) Upgrading libssl3"), None);
        assert_eq!(progress("0/0"), None);
        assert_eq!(progress("Executing busybox.trigger"), None);
    }

    #[test]
    fn change_lines() {
        let c = Change {
            name: "zlib".into(),
            from: None,
            to: "1.4-r0".into(),
        };
        assert_eq!(Change::parse(&c.words()), Some(c));
        assert_eq!(Change::parse("a b"), None);
        assert_eq!(Change::parse("../x 1 2"), None);
    }

    #[test]
    fn reinstall_after_a_cut() {
        let d = std::env::temp_dir().join(format!("koreink-reinst-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for f in [
            "libc-gconv-modules-extra_2.44-6_amd64.deb",
            "libc6_2.44-6_amd64.deb",
            "bash_5.3_amd64.deb",
        ] {
            std::fs::write(d.join(f), "").unwrap();
        }
        let states = "ii |bash\niHR|libc-gconv-modules-extra:amd64\niU |libc6\niHR|gone\n";
        assert_eq!(
            must_reinstall(states, &d),
            vec![d.join("libc-gconv-modules-extra_2.44-6_amd64.deb")]
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn journals_go_both_ways() {
        for what in [
            Journaled::System(PathBuf::from(CACHE)),
            Journaled::File(
                PathBuf::from("/var/cache/koreink/update-1-0/files"),
                vec!["koreink-0.2-r0.apk".into()],
            ),
        ] {
            let j = Journal {
                kind: Kind::Apk,
                what,
                changes: vec![
                    Change {
                        name: "musl".into(),
                        from: Some("1".into()),
                        to: "2".into(),
                    },
                    Change {
                        name: "new\"one".replace('"', ""),
                        from: None,
                        to: "3".into(),
                    },
                ],
            };
            assert_eq!(Journal::parse(&j.to_toml()), Some(j));
        }
        assert_eq!(
            Journal::parse(
                "format = 1\npackages = \"apk\"\nfrom = \"system\"\ndir = \"relative\"\n"
            ),
            None
        );
        assert_eq!(Journal::parse("format = 2\n"), None);
    }

    #[test]
    fn journal_on_disk() {
        let d = std::env::temp_dir().join(format!("koreink-journal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = d.join("update/journal.toml");
        assert_eq!(Journal::read(&p), Ok(None));
        let j = Journal {
            kind: Kind::Deb,
            what: Journaled::System(PathBuf::from("/x")),
            changes: vec![],
        };
        j.write(&p).unwrap();
        assert_eq!(Journal::read(&p), Ok(Some(j)));
        std::fs::write(&p, "garbage").unwrap();
        assert_eq!(Journal::read(&p), Err(Problem::Unreadable));
        clear_journal(&p);
        assert_eq!(Journal::read(&p), Ok(None));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn commands() {
        let p = Plan {
            kind: Kind::Deb,
            cache: PathBuf::from("/c"),
        };
        let (prog, args) = p.install().remove(0).0;
        assert_eq!(prog, "apt-get");
        assert!(args.contains(&"--no-download".to_owned()));
        assert!(args.contains(&"Dir::Cache::archives=/c".to_owned()));
        assert!(!args.contains(&"dist-upgrade".to_owned()));
        let p = Plan {
            kind: Kind::Apk,
            cache: PathBuf::from("/c"),
        };
        let steps = p.install();
        assert_eq!(steps.iter().map(|s| u32::from(s.1)).sum::<u32>(), 100);
        let (prog, args) = steps[1].0.clone();
        assert_eq!(prog, "apk");
        assert_eq!(args[..2], ["--cache-dir".to_owned(), "/c".to_owned()]);
        assert!(args.contains(&"--no-network".to_owned()));
        assert_eq!(p.repair(&[]).len(), 1);
        let d = Plan {
            kind: Kind::Deb,
            cache: PathBuf::from("/c"),
        };
        assert_eq!(d.repair(&[]).len(), 2);
        assert_eq!(d.repair(&[PathBuf::from("/c/a_1_amd64.deb")]).len(), 4);
    }
}
