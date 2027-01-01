// SPDX-License-Identifier: MIT OR Apache-2.0
//! The list of updates on Kore Ink's web site (D90). Next to the update files themselves, the
//! site has `index.toml`, signed like an update's own list (`index.toml.sig`):
//!
//! ```toml
//! format = 1
//!
//! [[update]]
//! name = "koreink"          # the package it is compared with: koreink, or koreink-reader
//! version = "0.1.0-r12"    # the update's own version, as in its update.toml
//! packages = "apk"          # or "deb"
//! arch = "aarch64"          # as `apk --print-arch` or `dpkg --print-architecture` says
//! file = "koreink-update-0.1.0-r12-aarch64.zip"   # next to index.toml
//! size = 5600000
//! sha256 = "…"
//! ```
//!
//! Kore Ink and Kore Ink Reader are separate entries, each with its own update file (D90): `name`
//! is the package an entry is compared with, `koreink` when it is left out. The shell reads the
//! list, finds the newest entry of each name for this device's package manager and processor, and
//! compares its version with that package as installed. It downloads the file only when
//! that is newer, checks it against the size and SHA-256 listed here, and then hands it to the same
//! checks and root helper as a file the person picked: the update's own signature still decides
//! what is installed. The list's signature means that what the page offers, and the file it
//! downloads, come from the same key.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

use crate::{Kind, Problem, System, looks_like_update, signed_by, valid_word};

/// The list on the site.
pub const INDEX: &str = "index.toml"; // text-check: not for people (a file name)
/// Its signature, next to it.
pub const INDEX_SIGNATURE: &str = "index.toml.sig"; // text-check: not for people (a file name)
/// The largest list read.
pub const MAX_INDEX: u64 = crate::MAX_MANIFEST;
/// The largest signature read.
pub const MAX_INDEX_SIGNATURE: u64 = crate::MAX_SIGNATURE;

/// The package an entry is compared with when the list names none.
pub const MAIN_PACKAGE: &str = crate::NAME_PREFIX;

/// One update on the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// The package it is compared with, such as `koreink` or `koreink-reader`.
    pub name: String,
    /// The update's version, shown to people and compared with the installed `koreink`.
    pub version: String,
    /// The package manager it is for.
    pub kind: Kind,
    /// The processor it is for.
    pub arch: String,
    /// Its file, next to the list.
    pub file: String,
    /// The file's size in bytes.
    pub size: u64,
    /// The file's SHA-256, in lower-case hexadecimal.
    pub sha256: String,
}

/// Read `index.toml`. Entries that cannot be read are an error, so a damaged list is noticed.
pub fn parse_index(text: &str) -> Result<Vec<Release>, Problem> {
    let doc = text
        .parse::<toml_edit::DocumentMut>()
        .map_err(|_| Problem::NotAnUpdate)?;
    if doc.get("format").and_then(toml_edit::Item::as_integer) != Some(1) {
        return Err(Problem::NotAnUpdate);
    }
    let Some(tables) = doc.get("update") else {
        // A site with nothing on it yet.
        return Ok(Vec::new());
    };
    let tables = tables.as_array_of_tables().ok_or(Problem::NotAnUpdate)?;
    let mut list = Vec::new();
    for t in tables {
        let word = |k: &str| {
            t.get(k)
                .and_then(toml_edit::Item::as_str)
                .filter(|s| valid_word(s))
                .map(str::to_owned)
                .ok_or(Problem::NotAnUpdate)
        };
        let kind = t
            .get("packages")
            .and_then(toml_edit::Item::as_str)
            .and_then(Kind::parse)
            .ok_or(Problem::NotAnUpdate)?;
        let file = word("file")?;
        // A plain name next to the list, so the address cannot lead anywhere else.
        if file.contains(':') || !looks_like_update(&file) {
            return Err(Problem::NotAnUpdate);
        }
        let size = t
            .get("size")
            .and_then(toml_edit::Item::as_integer)
            .and_then(|n| u64::try_from(n).ok())
            .filter(|n| *n > 0 && *n <= crate::MAX_ARCHIVE)
            .ok_or(Problem::NotAnUpdate)?;
        let sha256 = word("sha256")?;
        if sha256.len() != 64
            || !sha256
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(Problem::NotAnUpdate);
        }
        let name = match t.get("name") {
            None => MAIN_PACKAGE.to_owned(),
            Some(_) => word("name")?,
        };
        if !crate::valid_name(&name) {
            return Err(Problem::NotAnUpdate);
        }
        list.push(Release {
            name,
            version: word("version")?,
            kind,
            arch: word("arch")?,
            file,
            size,
            sha256,
        });
    }
    Ok(list)
}

/// Check `index`'s signature against `keys` and read it. `scratch` is a folder only the caller
/// can write, for the signature check.
pub fn read_index(
    index: &[u8],
    signature: &[u8],
    keys: &[PathBuf],
    scratch: &Path,
) -> Result<Vec<Release>, Problem> {
    if index.len() as u64 > MAX_INDEX || signature.len() as u64 > MAX_INDEX_SIGNATURE {
        return Err(Problem::NotAnUpdate);
    }
    signed_by(index, signature, keys, scratch)?;
    let text = std::str::from_utf8(index).map_err(|_| Problem::NotAnUpdate)?;
    parse_index(text)
}

/// What the list offers this device, for one package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Offer {
    /// A newer version than the one installed, which is `installed`.
    Newer {
        /// The update.
        release: Release,
        /// The version installed now.
        installed: String,
    },
    /// Nothing newer: the installed version, which is as new as the list's newest.
    Current(String),
    /// The installed version is newer than anything on the list, as when a testing version was
    /// installed and the device now reads only the normal list (D97). Nothing is offered: an
    /// update never goes back to an older version.
    Ahead {
        /// The version installed now.
        installed: String,
        /// The newest version on the list.
        newest: String,
    },
}

/// What `list` offers `sys`, one entry for each package on it that is installed, in the list's
/// order with `koreink` first. A package that is not installed through the package manager, as
/// when it was built by hand, is left out: an update only replaces installed packages.
pub fn offers(list: &[Release], sys: &impl System) -> Vec<(String, Offer)> {
    let (Some(kind), Some(arch)) = (sys.kind(), sys.arch()) else {
        return Vec::new();
    };
    let mut names: Vec<&str> = Vec::new();
    for r in list {
        if !names.contains(&r.name.as_str()) {
            names.push(&r.name);
        }
    }
    names.sort_by_key(|n| *n != MAIN_PACKAGE);
    let mut found = Vec::new();
    for name in names {
        let mut newest: Option<&Release> = None;
        for r in list
            .iter()
            .filter(|r| r.name == name && r.kind == kind && r.arch == arch)
        {
            newest = match newest {
                Some(n) if sys.compare(&r.version, &n.version) != Some(Ordering::Greater) => {
                    Some(n)
                }
                _ => Some(r),
            };
        }
        let (Some(newest), Some(now)) = (newest, sys.installed(name)) else {
            continue;
        };
        let offer = match sys.compare(&newest.version, &now) {
            Some(Ordering::Greater) => Offer::Newer {
                release: newest.clone(),
                installed: now,
            },
            Some(Ordering::Less) => Offer::Ahead {
                installed: now,
                newest: newest.version.clone(),
            },
            None | Some(Ordering::Equal) => Offer::Current(now),
        };
        found.push((name.to_owned(), offer));
    }
    found
}

/// The list as `scripts/site/updates.sh` writes it. Used by tests.
pub fn index_toml(list: &[Release]) -> String {
    let mut s = String::from("format = 1\n"); // text-check: not for people (a file format)
    for r in list {
        // text-check: not for people (a file format)
        s.push_str(&format!(
            "\n[[update]]\nname = \"{}\"\nversion = \"{}\"\npackages = \"{}\"\narch = \"{}\"\nfile = \"{}\"\nsize = {}\nsha256 = \"{}\"\n",
            r.name,
            r.version,
            r.kind.word(),
            r.arch,
            r.file,
            r.size,
            r.sha256
        ));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(file: &str) -> String {
        format!(
            "format = 1\n[[update]]\nversion = \"0.1.0-r12\"\npackages = \"apk\"\narch = \"aarch64\"\nfile = \"{file}\"\nsize = 10\nsha256 = \"{}\"\n",
            "a".repeat(64)
        )
    }

    #[test]
    fn a_list_is_read() {
        let l = parse_index(&one("koreink-update-0.1.0-r12-aarch64.zip")).unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].kind, Kind::Apk);
        assert_eq!(l[0].size, 10);
        assert_eq!(parse_index(&index_toml(&l)).unwrap(), l);
        assert_eq!(parse_index("format = 1\n").unwrap(), Vec::new());
    }

    #[test]
    fn files_stay_next_to_the_list() {
        for bad in [
            "../koreink-update-1.zip",
            "sub/koreink-update-1.zip",
            "https://elsewhere.example/koreink-update-1.zip",
            "koreink-update-1.apk",
            "other.zip",
        ] {
            assert_eq!(parse_index(&one(bad)), Err(Problem::NotAnUpdate), "{bad}");
        }
        assert_eq!(parse_index("format = 2\n"), Err(Problem::NotAnUpdate));
        assert_eq!(parse_index("<html>"), Err(Problem::NotAnUpdate));
    }

    struct Sys(Option<&'static str>);

    impl System for Sys {
        fn kind(&self) -> Option<Kind> {
            Some(Kind::Apk)
        }
        fn arch(&self) -> Option<String> {
            Some("aarch64".into())
        }
        fn installed(&self, _: &str) -> Option<String> {
            self.0.map(str::to_owned)
        }
        fn compare(&self, a: &str, b: &str) -> Option<Ordering> {
            let r = |v: &str| v.rsplit_once("-r")?.1.parse::<u32>().ok();
            Some(r(a)?.cmp(&r(b)?))
        }
    }

    fn release(version: &str, kind: Kind, arch: &str) -> Release {
        Release {
            name: MAIN_PACKAGE.into(),
            version: version.into(),
            kind,
            arch: arch.into(),
            file: format!("koreink-update-{version}-{arch}.zip"),
            size: 1,
            sha256: "a".repeat(64),
        }
    }

    #[test]
    fn the_newest_for_this_device_is_offered() {
        let mut reader = release("0.1.0-r3", Kind::Apk, "aarch64");
        reader.name = "koreink-reader".into();
        let list = vec![
            reader.clone(),
            release("0.1.0-r12", Kind::Apk, "aarch64"),
            release("0.1.0-r14", Kind::Apk, "x86_64"),
            release("0.1.0-r13", Kind::Apk, "aarch64"),
            release("0.1.0+r15", Kind::Deb, "arm64"),
        ];
        let got = offers(&list, &Sys(Some("0.1.0-r11")));
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].0, "koreink");
        assert_eq!(
            got[0].1,
            Offer::Newer {
                release: list[3].clone(),
                installed: "0.1.0-r11".into()
            }
        );
        assert_eq!(got[1].0, "koreink-reader");
        assert_eq!(
            offers(&list, &Sys(Some("0.1.0-r13")))[0].1,
            Offer::Current("0.1.0-r13".into())
        );
        assert_eq!(
            offers(&list, &Sys(Some("0.1.0-r20")))[0].1,
            Offer::Ahead {
                installed: "0.1.0-r20".into(),
                newest: "0.1.0-r13".into()
            }
        );
        assert!(offers(&list, &Sys(None)).is_empty());
        assert!(offers(&list[2..3], &Sys(Some("0.1.0-r11"))).is_empty());
    }

    #[test]
    fn names_are_kore_ink_packages() {
        let with = |name: &str| {
            one("koreink-update-1-aarch64.zip")
                .replace("[[update]]\n", &format!("[[update]]\nname = \"{name}\"\n"))
        };
        assert_eq!(
            parse_index(&with("koreink-reader")).unwrap()[0].name,
            "koreink-reader"
        );
        assert_eq!(parse_index(&with("busybox")), Err(Problem::NotAnUpdate));
        assert_eq!(
            parse_index(&one("koreink-update-1-aarch64.zip")).unwrap()[0].name,
            "koreink"
        );
    }
}
