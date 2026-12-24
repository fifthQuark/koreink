// SPDX-License-Identifier: MIT OR Apache-2.0
//! What Licenses and credits lists (docs/14): Kore Ink first, then the projects a person sees or
//! uses most, then every other component by name, each with its license text. Nothing here is
//! typed by hand: Rust crates come from `cargo about` (`data/licenses/rust-crates.json`, made by
//! `scripts/licenses.sh`), the icons from their own license file, and other installed packages
//! from the system's own records (`/usr/share/doc/*/copyright` and dpkg's status on Debian, the
//! installed database on Alpine, with the license texts in `data/licenses/texts/`).

use std::path::Path;

use koreink_text::{Text, tr};

static RUST: &str = include_str!("../../../data/licenses/rust-crates.json");
static MIT: &str = include_str!("../../../LICENSE-MIT");
static APACHE: &str = include_str!("../../../LICENSE-APACHE");
static PHOSPHOR: &str = include_str!("../../../data/licenses/phosphor-icons.txt");

/// License texts for system packages whose own records name a license without its text, as
/// Alpine's do (docs/14: "with full texts included by us").
const TEXTS: [(&str, &str); 6] = [
    (
        "LGPL-2.1",
        include_str!("../../../data/licenses/texts/LGPL-2.1.txt"),
    ),
    (
        "LGPL-3",
        include_str!("../../../data/licenses/texts/LGPL-3.txt"),
    ),
    (
        "GPL-2",
        include_str!("../../../data/licenses/texts/GPL-2.txt"),
    ),
    (
        "GPL-3",
        include_str!("../../../data/licenses/texts/GPL-3.txt"),
    ),
    (
        "AGPL-3.0",
        include_str!("../../../data/licenses/texts/AGPL-3.0.txt"),
    ),
    (
        "OFL-1.1",
        include_str!("../../../data/licenses/texts/OFL-1.1.txt"),
    ),
];

/// One row of Licenses and credits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Component {
    /// Its name.
    pub name: String,
    /// What it is used for, in the person's language, or the project's own description.
    pub used_for: String,
    /// The license, as short words such as "MIT" or "LGPL 2.1 or later".
    pub license: String,
    /// The version installed or built in, if known.
    pub version: String,
    /// Its website, if known.
    pub site: String,
    /// The full license text, with copyright lines.
    pub text: String,
}

/// A system package shown near the top, with what it is used for.
struct Known {
    /// Package names: Debian's, then Alpine's.
    debian: &'static str,
    alpine: &'static str,
    /// Shown name.
    name: &'static str,
    /// Message id saying what it is used for.
    used_for: &'static str,
}

/// The projects a person sees or uses most, after Kore Ink, in this order (docs/14).
const KNOWN: [Known; 8] = [
    Known {
        debian: "libgtk-4-1",
        alpine: "gtk4.0",
        name: "GTK",
        used_for: "shell-credits-gtk",
    },
    Known {
        debian: "libgtk4-layer-shell0",
        alpine: "gtk4-layer-shell",
        name: "gtk4-layer-shell",
        used_for: "shell-credits-layer-shell",
    },
    Known {
        debian: "fonts-atkinson-hyperlegible",
        alpine: "font-atkinson-hyperlegible",
        name: "Atkinson Hyperlegible",
        used_for: "shell-credits-atkinson",
    },
    Known {
        debian: "fonts-literata",
        alpine: "font-literata",
        name: "Literata",
        used_for: "shell-credits-literata",
    },
    Known {
        debian: "fonts-noto-cjk",
        alpine: "font-noto-cjk",
        name: "Noto Sans CJK",
        used_for: "shell-credits-noto-cjk",
    },
    Known {
        debian: "koreink-reader",
        alpine: "koreink-reader",
        name: "Kore Ink Reader",
        used_for: "shell-credits-reader",
    },
    Known {
        debian: "koreader",
        alpine: "koreader",
        name: "KOReader",
        used_for: "shell-credits-koreader",
    },
    Known {
        debian: "squeekboard",
        alpine: "squeekboard",
        name: "Squeekboard",
        used_for: "shell-credits-squeekboard",
    },
];

/// Every component, in the order shown, read from this system.
pub fn all(t: &Text) -> Vec<Component> {
    let system = System::read(Path::new("/"));
    let mut out = vec![Component {
        name: tr!(t, "shell-settings-about-name"),
        used_for: tr!(t, "shell-credits-koreink"),
        license: tr!(t, "shell-credits-mit-apache"),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        site: String::new(),
        text: format!("{}\n\n{}", MIT.trim(), APACHE.trim()),
    }];
    let mut crates = rust_crates(RUST);
    // Smithay draws the screen; it is the crate people would most want to thank.
    if let Some(i) = crates.iter().position(|c| c.name == "smithay") {
        let mut s = crates.remove(i);
        s.name = "Smithay".to_owned(); // text-check: not for people (a project's name)
        s.used_for = tr!(t, "shell-credits-smithay");
        out.push(s);
    }
    let mut known = KNOWN.iter().filter_map(|k| system.package(k));
    if let Some(gtk) = known.next() {
        out.push(gtk);
    }
    out.push(Component {
        name: "Phosphor Icons".to_owned(), // text-check: not for people (a project's name)
        used_for: tr!(t, "shell-credits-phosphor"),
        license: "MIT".to_owned(), // text-check: not for people (a license's name)
        version: "2.1.1".to_owned(), // text-check: not for people (a version)
        site: "phosphoricons.com".to_owned(), // text-check: not for people (a website)
        text: PHOSPHOR.trim().to_owned(),
    });
    out.extend(known);
    // Put back what is used for: the found packages carry a message id in used_for.
    for c in &mut out {
        if let Some(k) = KNOWN.iter().find(|k| k.used_for == c.used_for) {
            c.used_for = used_for(t, k.used_for);
        }
    }
    out.extend(crates);
    out
}

/// What a known package is used for, from its message id.
fn used_for(t: &Text, id: &str) -> String {
    match id {
        "shell-credits-gtk" => tr!(t, "shell-credits-gtk"),
        "shell-credits-layer-shell" => tr!(t, "shell-credits-layer-shell"),
        "shell-credits-atkinson" => tr!(t, "shell-credits-atkinson"),
        "shell-credits-literata" => tr!(t, "shell-credits-literata"),
        "shell-credits-noto-cjk" => tr!(t, "shell-credits-noto-cjk"),
        "shell-credits-reader" => tr!(t, "shell-credits-reader"),
        "shell-credits-koreader" => tr!(t, "shell-credits-koreader"),
        "shell-credits-squeekboard" => tr!(t, "shell-credits-squeekboard"),
        _ => String::new(),
    }
}

/// The Rust crates in `json`, by name.
pub fn rust_crates(json: &str) -> Vec<Component> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let texts: Vec<&str> = v["texts"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|t| t["text"].as_str().unwrap_or_default())
                .collect()
        })
        .unwrap_or_default();
    let s = |c: &serde_json::Value, k: &str| c[k].as_str().unwrap_or_default().to_owned();
    v["crates"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|c| {
                    let text: Vec<&str> = c["texts"]
                        .as_array()
                        .map(|ix| {
                            ix.iter()
                                .filter_map(|i| i.as_u64())
                                .filter_map(|i| texts.get(usize::try_from(i).ok()?).copied())
                                .collect()
                        })
                        .unwrap_or_default();
                    Component {
                        name: s(c, "name"),
                        used_for: s(c, "about"),
                        license: s(c, "license"),
                        version: s(c, "version"),
                        site: s(c, "site"),
                        text: text.join("\n\n"),
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// What the system's package records say.
struct System {
    root: std::path::PathBuf,
    /// dpkg's status file, on Debian.
    dpkg: Option<String>,
    /// apk's installed database, on Alpine.
    apk: Option<String>,
}

impl System {
    fn read(root: &Path) -> System {
        let read = |p: &str| std::fs::read_to_string(root.join(p)).ok();
        System {
            root: root.to_path_buf(),
            dpkg: read("var/lib/dpkg/status"),
            apk: read("lib/apk/db/installed"),
        }
    }

    /// The package `k` if it is installed, with `used_for` holding its message id for now.
    fn package(&self, k: &Known) -> Option<Component> {
        if let Some(status) = &self.dpkg
            && let Some(fields) = block(status, "Package: ", k.debian, ": ")
            && fields
                .iter()
                .any(|(f, v)| f == "Status" && v.ends_with("installed"))
        {
            let copyright = std::fs::read_to_string(
                self.root
                    .join("usr/share/doc")
                    .join(k.debian)
                    .join("copyright"),
            )
            .ok()?;
            let license = copyright
                .lines()
                .find_map(|l| l.strip_prefix("License:"))
                .map(|l| plain_license(l.trim()))
                .unwrap_or_default();
            // DEP-5 files point to /usr/share/common-licenses for the long texts.
            let mut text = copyright.clone();
            for (id, _) in TEXTS {
                let common = self.root.join("usr/share/common-licenses").join(id);
                if copyright.contains(&format!("/usr/share/common-licenses/{id}")) // text-check: not for people (a path)
                    && let Ok(t) = std::fs::read_to_string(common)
                {
                    text.push_str("\n\n");
                    text.push_str(&t);
                }
            }
            return Some(Component {
                name: k.name.to_owned(),
                used_for: k.used_for.to_owned(),
                license,
                version: field(&fields, "Version"),
                site: field(&fields, "Homepage"),
                text,
            });
        }
        if let Some(db) = &self.apk
            && let Some(fields) = block(db, "P:", k.alpine, ":")
        {
            let id = field(&fields, "L");
            let text = TEXTS
                .iter()
                .filter(|(t, _)| bundled_for(&id).contains(t))
                .map(|(_, body)| *body)
                .collect::<Vec<_>>()
                .join("\n\n");
            return Some(Component {
                name: k.name.to_owned(),
                used_for: k.used_for.to_owned(),
                license: plain_license(&id),
                version: field(&fields, "V"),
                site: field(&fields, "U"),
                text,
            });
        }
        None
    }
}

/// The fields of the record in `db` that starts with `start` and `name`, such as dpkg's
/// "Package: gtk" or apk's "P:gtk". Records are separated by an empty line.
fn block(db: &str, start: &str, name: &str, sep: &str) -> Option<Vec<(String, String)>> {
    let first = format!("{start}{name}");
    let rec = db
        .split("\n\n")
        .find(|r| r.lines().next().is_some_and(|l| l == first) || r.lines().any(|l| l == first))?;
    Some(
        rec.lines()
            .filter_map(|l| l.split_once(sep))
            .map(|(k, v)| (k.to_owned(), v.trim().to_owned()))
            .collect(),
    )
}

fn field(fields: &[(String, String)], name: &str) -> String {
    fields
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.clone())
        .unwrap_or_default()
}

/// The bundled texts that an SPDX or DEP-5 license id needs.
fn bundled_for(id: &str) -> Vec<&'static str> {
    let mut out = Vec::new();
    for part in id.split([' ', '(', ')']).filter(|p| !p.is_empty()) {
        let p = part.trim_end_matches('+');
        let t = match p {
            "LGPL-2.1" | "LGPL-2.1-only" | "LGPL-2.1-or-later" => "LGPL-2.1",
            "LGPL-3.0" | "LGPL-3" | "LGPL-3.0-only" | "LGPL-3.0-or-later" => "LGPL-3",
            "GPL-2.0" | "GPL-2" | "GPL-2.0-only" | "GPL-2.0-or-later" => "GPL-2",
            "GPL-3.0" | "GPL-3" | "GPL-3.0-only" | "GPL-3.0-or-later" => "GPL-3",
            "AGPL-3.0" | "AGPL-3.0-only" | "AGPL-3.0-or-later" => "AGPL-3.0",
            "OFL-1.1" | "OFL-1.1-no-RFN" | "OFL-1.1-RFN" => "OFL-1.1",
            _ => continue,
        };
        if !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

/// A license id in fewer symbols: "LGPL-2.1-or-later" and "LGPL-2.1+" read "LGPL 2.1+".
fn plain_license(id: &str) -> String {
    id.replace("-or-later", "+")
        .replace("-only", "")
        .replace("-no-RFN", "")
        .replace("-RFN", "")
        .replace(" OR ", " / ")
        .replace(" or ", " / ")
        .replace('-', " ")
}

/// Every component as one text file, for "Save all as a file".
pub fn as_file(all: &[Component]) -> String {
    let mut out = String::new();
    for c in all {
        out.push_str(&format!("==== {} {}\n", c.name, c.version)); // text-check: not for people (file layout)
        for line in [&c.used_for, &c.license, &c.site] {
            if !line.is_empty() {
                out.push_str(line);
                out.push('\n');
            }
        }
        out.push('\n');
        out.push_str(c.text.trim());
        out.push_str("\n\n");
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;

    #[test]
    fn every_shipped_crate_has_a_license_text() {
        let crates = rust_crates(RUST);
        assert!(crates.len() > 50, "{}", crates.len());
        for c in &crates {
            assert!(
                !c.text.trim().is_empty(),
                "{} {} has no license text",
                c.name,
                c.version
            );
            assert!(!c.license.is_empty(), "{}", c.name);
        }
        // The file is made again after a dependency changes: every crate in Cargo.lock from a
        // registry is in it, unless it is only used to build or test (data/licenses/not-shipped.txt).
        let lock = include_str!("../../../Cargo.lock");
        let not_shipped = include_str!("../../../data/licenses/not-shipped.txt");
        let mut missing = Vec::new();
        for pkg in lock.split("[[package]]").skip(1) {
            let get = |k: &str| {
                pkg.lines()
                    .find_map(|l| l.strip_prefix(&format!("{k} = \"")))
                    .map(|v| v.trim_end_matches('"').to_owned())
                    .unwrap_or_default()
            };
            if get("source").is_empty() {
                continue;
            }
            let (name, version) = (get("name"), get("version"));
            let listed = crates
                .iter()
                .any(|c| c.name == name && c.version == version);
            let excused = not_shipped.lines().any(|l| l.trim() == name);
            if !listed && !excused {
                missing.push(format!("{name} {version}"));
            }
        }
        assert!(missing.is_empty(), "run scripts/licenses.sh: {missing:?}");
    }

    #[test]
    fn debian_and_alpine_records() {
        let root = std::env::temp_dir().join(format!("koreink-lic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("var/lib/dpkg")).unwrap();
        std::fs::create_dir_all(root.join("usr/share/doc/libgtk-4-1")).unwrap();
        std::fs::create_dir_all(root.join("usr/share/common-licenses")).unwrap();
        std::fs::write(
            root.join("var/lib/dpkg/status"),
            "Package: other\nStatus: install ok installed\n\nPackage: libgtk-4-1\nStatus: install ok installed\nVersion: 4.20.1-1\nHomepage: https://www.gtk.org/\n",
        )
        .unwrap();
        std::fs::write(
            root.join("usr/share/doc/libgtk-4-1/copyright"),
            "Upstream-Name: GTK\nLicense: LGPL-2.1+\n see /usr/share/common-licenses/LGPL-2.1\n",
        )
        .unwrap();
        std::fs::write(
            root.join("usr/share/common-licenses/LGPL-2.1"),
            "THE LGPL TEXT",
        )
        .unwrap();
        let sys = System::read(&root);
        let gtk = sys.package(&KNOWN[0]).unwrap();
        assert_eq!(gtk.version, "4.20.1-1");
        assert_eq!(gtk.license, "LGPL 2.1+");
        assert!(gtk.text.contains("THE LGPL TEXT"));
        assert!(sys.package(&KNOWN[6]).is_none(), "not installed");

        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("lib/apk/db")).unwrap();
        std::fs::write(
            root.join("lib/apk/db/installed"),
            "C:Q1x\nP:gtk4.0\nV:4.22.4-r0\nU:https://www.gtk.org/\nL:LGPL-2.1-or-later\n\nC:Q1y\nP:gtk4-layer-shell\nV:1.3.0-r0\nL:MIT\n",
        )
        .unwrap();
        let sys = System::read(&root);
        let gtk = sys.package(&KNOWN[0]).unwrap();
        assert_eq!(
            (gtk.version.as_str(), gtk.license.as_str()),
            ("4.22.4-r0", "LGPL 2.1+")
        );
        assert!(gtk.text.contains("GNU LESSER GENERAL PUBLIC LICENSE"));
        let layer = sys.package(&KNOWN[1]).unwrap();
        assert_eq!(layer.license, "MIT");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn kore_ink_first_then_the_rest_and_one_file() {
        let t = Text::english();
        let all = all(&t);
        assert_eq!(all[0].name, "Kore Ink");
        assert!(all[0].text.contains("MIT License") && all[0].text.contains("Apache License"));
        assert_eq!(all[1].name, "Smithay");
        assert!(all.iter().any(|c| c.name == "Phosphor Icons"));
        let file = as_file(&all);
        assert!(file.contains("==== Smithay"));
        assert!(file.len() > 100_000);
    }
}
