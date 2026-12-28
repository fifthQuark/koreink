// SPDX-License-Identifier: MIT OR Apache-2.0
//! Finding panel profiles and caching color tables (docs/01 "Configuration", docs/02).
//! `inkmap` does no file I/O, so it happens here.

use std::path::{Path, PathBuf};

use inkmap::{Lut, Panel, Tone};

/// Folders searched for profiles, most specific first: `KOREINK_PANEL_DIR`, `/etc/koreink/panels`,
/// `/usr/share/koreink/panels`, and in development builds the repository's `panels/`.
pub fn panel_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(d) = std::env::var_os("KOREINK_PANEL_DIR") {
        dirs.push(PathBuf::from(d));
    }
    dirs.push(PathBuf::from("/etc/koreink/panels"));
    dirs.push(PathBuf::from("/usr/share/koreink/panels"));
    if cfg!(debug_assertions) || std::env::var_os("KOREINK_DEV").is_some() {
        dirs.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../panels"));
    }
    dirs
}

/// Folders searched for page button data files (docs/04), most specific first:
/// `KOREINK_BUTTON_DIR`, `/etc/koreink/buttons`, `/usr/share/koreink/buttons`, and in development
/// builds the repository's `buttons/`.
pub fn button_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(d) = std::env::var_os("KOREINK_BUTTON_DIR") {
        dirs.push(PathBuf::from(d));
    }
    dirs.push(PathBuf::from("/etc/koreink/buttons"));
    dirs.push(PathBuf::from("/usr/share/koreink/buttons"));
    if cfg!(debug_assertions) || std::env::var_os("KOREINK_DEV").is_some() {
        dirs.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../buttons"));
    }
    dirs
}

/// Read a small text file, at most `max` bytes.
fn read_small(path: &Path, max: usize) -> Option<String> {
    use std::io::Read;
    let file = std::fs::File::open(path).ok()?;
    let mut text = String::new();
    file.take(max as u64 + 1).read_to_string(&mut text).ok()?;
    (text.len() <= max).then_some(text)
}

/// The page buttons of this device and the person's choices. A file with a problem is left out
/// and named in the second value; a file name found earlier wins over the same name later.
pub fn page_buttons() -> (crate::buttons::Buttons, Vec<PathBuf>) {
    use crate::buttons::{Buttons, Chosen, DataFile, MAX_FILE};
    let mut seen = std::collections::HashSet::new();
    let mut files = Vec::new();
    let mut bad = Vec::new();
    for dir in button_dirs() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "toml"))
            .collect();
        paths.sort();
        for path in paths.into_iter().take(256) {
            let Some(name) = path.file_name().map(|n| n.to_owned()) else {
                continue;
            };
            if !seen.insert(name) {
                continue;
            }
            match read_small(&path, MAX_FILE).map(|t| DataFile::parse(&t)) {
                Some(Ok(f)) => files.push(f),
                _ => bad.push(path),
            }
        }
    }
    let chosen = crate::gesture::settings_path()
        .map(|p| p.with_file_name("buttons.toml"))
        .and_then(|p| read_small(&p, MAX_FILE))
        .map_or_else(Chosen::standard, |t| Chosen::parse(&t));
    (Buttons::new(&files, &device_compatible(), chosen), bad)
}

/// The person's pen choices from `~/.config/koreink/pen.toml` (docs/06, D94). A missing or broken
/// file gives the defaults.
pub fn pen_settings() -> crate::pen::Settings {
    crate::gesture::settings_path()
        .map(|p| p.with_file_name("pen.toml"))
        .and_then(|p| read_small(&p, crate::pen::MAX_FILE))
        .map_or_else(crate::pen::Settings::default, |t| {
            crate::pen::Settings::parse(&t)
        })
}

/// The layouts for real keyboards from `~/.config/koreink/keyboard.toml`, such as `us,il`:
/// `hardware_layout = "us,il"`. Only plain layout names are taken.
pub fn keyboard_layout() -> Option<String> {
    let path = crate::gesture::settings_path()?.with_file_name("keyboard.toml");
    let text = read_small(&path, 4096)?;
    let doc = text.parse::<toml_edit::DocumentMut>().ok()?;
    let layout = doc.get("hardware_layout")?.as_str()?.to_owned();
    valid_layout(&layout).then_some(layout)
}

/// Layout names are letters, digits, `_` and `-`, up to four separated by commas.
pub fn valid_layout(layout: &str) -> bool {
    !layout.is_empty()
        && layout.len() <= 64
        && layout.split(',').count() <= 4
        && layout.split(',').all(|l| {
            !l.is_empty()
                && l.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
}

/// Where a profile was found, by path or by name (`mono16` also finds `generic-mono16.ini`).
pub fn find_panel(name: &str) -> Option<PathBuf> {
    let direct = Path::new(name);
    if name.ends_with(".ini") && direct.is_file() {
        return Some(direct.to_path_buf());
    }
    for dir in panel_dirs() {
        for prefix in ["", "generic-", "example-"] {
            let path = dir.join(format!("{prefix}{name}.ini")); // text-check: not for people
            if path.is_file() {
                return Some(path);
            }
        }
    }
    None
}

/// Why a profile could not be used.
#[derive(Debug)]
pub enum PanelError {
    /// No profile with that name or path.
    NotFound(String),
    /// The file could not be read.
    Read(PathBuf, std::io::Error),
    /// The file is not a valid profile.
    Parse(PathBuf, inkmap::ProfileError),
}

/// Read and parse the profile `name`.
pub fn load_panel(name: &str) -> Result<Panel, PanelError> {
    let path = find_panel(name).ok_or_else(|| PanelError::NotFound(name.to_owned()))?;
    let text = std::fs::read_to_string(&path).map_err(|e| PanelError::Read(path.clone(), e))?;
    Panel::parse(&text).map_err(|e| PanelError::Parse(path, e))
}

/// Profile used when nothing else is chosen or matches (docs/01).
pub const FALLBACK_PANEL: &str = "generic-mono16";

/// The device-tree `compatible` strings of this machine, most specific first. Empty without a
/// device tree, as on PCs and virtual machines.
pub fn device_compatible() -> Vec<String> {
    // For the simulator: pretend to be a device, such as `onyx,gocolor7-gen2`.
    if (cfg!(debug_assertions) || std::env::var_os("KOREINK_DEV").is_some())
        && let Some(c) = std::env::var("KOREINK_COMPATIBLE")
            .ok()
            .filter(|c| !c.is_empty())
    {
        return vec![c];
    }
    std::fs::read("/proc/device-tree/compatible")
        .map(|b| {
            b.split(|&c| c == 0)
                .filter(|s| !s.is_empty())
                .map(|s| String::from_utf8_lossy(s).into_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// Every profile in [`panel_dirs`] that parses, by file name, the first folder winning.
fn all_panels() -> Vec<(String, Panel)> {
    let mut seen = std::collections::BTreeMap::new();
    for dir in panel_dirs() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for path in paths {
            let Some(name) = path.file_stem().and_then(|n| n.to_str()) else {
                continue;
            };
            if path.extension().is_none_or(|e| e != "ini") || seen.contains_key(name) {
                continue;
            }
            let panel = std::fs::read_to_string(&path)
                .ok()
                .and_then(|t| Panel::parse(&t).ok());
            if let Some(panel) = panel {
                seen.insert(name.to_owned(), panel);
            }
        }
    }
    seen.into_iter().collect()
}

/// The profile whose `[match]` fits: a `compatible` string first, in the device's own order,
/// then the output name. Ties go to the first file name in sort order.
pub fn matching_panel(
    panels: Vec<(String, Panel)>,
    compatible: &[String],
    output: Option<&str>,
) -> Option<Panel> {
    for c in compatible {
        if let Some(i) = panels
            .iter()
            .position(|(_, p)| p.match_compatible.as_deref() == Some(c.as_str()))
        {
            return panels.into_iter().nth(i).map(|(_, p)| p);
        }
    }
    let output = output?;
    panels
        .into_iter()
        .find(|(_, p)| p.match_output.as_deref() == Some(output))
        .map(|(_, p)| p)
}

/// Choose the profile: `explicit` if given, else one whose `[match]` fits this device or
/// `output`, else [`FALLBACK_PANEL`].
pub fn choose_panel(explicit: Option<&str>, output: Option<&str>) -> Result<Panel, PanelError> {
    if let Some(name) = explicit {
        return load_panel(name);
    }
    match matching_panel(all_panels(), &device_compatible(), output) {
        Some(p) => Ok(p),
        None => load_panel(FALLBACK_PANEL),
    }
}

/// The screen driver the profile for this device asks for (`[match] driver`), before any screen
/// is opened: the profile named by `explicit`, else one matching the device tree.
pub fn wanted_driver(explicit: Option<&str>) -> Option<String> {
    let panel = match explicit {
        Some(name) => load_panel(name).ok(),
        None => matching_panel(all_panels(), &device_compatible(), None),
    };
    panel.and_then(|p| p.match_driver)
}

/// Names a DRM card is known by without opening it: the name of its device and of the kernel
/// driver bound to that device, from sysfs. `card` is a path such as `/dev/dri/card0`.
pub fn card_names(card: &Path) -> Vec<String> {
    let Some(name) = card.file_name() else {
        return Vec::new();
    };
    let device = Path::new("/sys/class/drm").join(name).join("device");
    let base = |p: &Path| {
        std::fs::canonicalize(p)
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
    };
    [base(&device), base(&device.join("driver"))]
        .into_iter()
        .flatten()
        .collect()
}

/// Which card to open. With a wanted driver, only a card known by that name, and an error
/// (`Err(driver)`) if there is none: on some tablets another card belongs to the panel's own
/// refresh program and must never be opened. Without one, `primary`, else the first card.
pub fn pick_card(
    cards: &[(PathBuf, Vec<String>)],
    primary: Option<&Path>,
    wanted: Option<&str>,
) -> Result<Option<PathBuf>, String> {
    if let Some(w) = wanted {
        return cards
            .iter()
            .find(|(_, names)| names.iter().any(|n| n == w))
            .map(|(p, _)| Some(p.clone()))
            .ok_or_else(|| w.to_owned());
    }
    Ok(primary
        .map(Path::to_path_buf)
        .or_else(|| cards.first().map(|(p, _)| p.clone())))
}

/// `$XDG_CACHE_HOME/koreink`, or `~/.cache/koreink`.
pub fn cache_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("XDG_CACHE_HOME").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d).join("koreink"));
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache/koreink"))
}

fn cache_file(panel: &Panel, tone: &Tone) -> Option<PathBuf> {
    let (key, mode, strength, contrast) = (
        panel.cache_key(),
        tone.mode as u8,
        tone.strength,
        tone.contrast,
    );
    let name = format!("{key:016x}-{mode}-{strength}-{contrast}.lut"); // text-check: not for people
    cache_dir().map(|d| d.join(name))
}

/// The color table for `panel` and `tone`: from the cache if it is there and valid, otherwise built
/// and saved. Slow when built (about a second for `cfa`): call it off the main loop.
pub fn table(panel: &Panel, tone: &Tone) -> Lut {
    let file = cache_file(panel, tone);
    if let Some(lut) = file
        .as_ref()
        .and_then(|f| std::fs::read(f).ok())
        .and_then(|bytes| Lut::from_bytes(panel, &bytes))
        .filter(|lut| lut.tone() == *tone)
    {
        return lut;
    }
    let lut = Lut::build(panel, tone);
    if let Some(f) = file {
        // A missing cache only costs time, so errors are ignored. Write then rename, so a crash
        // never leaves half a file.
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = f.with_extension("tmp");
        if std::fs::write(&tmp, lut.to_bytes()).is_ok() {
            let _ = std::fs::rename(&tmp, &f);
        }
    }
    lut
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel(name: &str, compatible: &str, output: &str) -> (String, Panel) {
        let text = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../panels/generic-mono16.ini"),
        )
        .unwrap_or_default()
        .replace("compatible =", &format!("compatible = {compatible}"))
        .replace("output =", &format!("output = {output}"));
        let mut p = Panel::parse(&text)
            .ok()
            .unwrap_or_else(|| panic!("profile {name}"));
        p.name = name.to_owned();
        (name.to_owned(), p)
    }

    fn pick(compatible: &[&str], output: Option<&str>) -> Option<String> {
        let panels = vec![
            panel("a", "", "DSI-1"),
            panel("b", "vendor,board", ""),
            panel("c", "vendor,soc", "Virtual-1"),
        ];
        let compatible: Vec<String> = compatible.iter().map(|s| (*s).to_owned()).collect();
        matching_panel(panels, &compatible, output).map(|p| p.name)
    }

    #[test]
    fn match_order() {
        // The most specific compatible string wins, even over a fitting output.
        assert_eq!(
            pick(&["vendor,board", "vendor,soc"], Some("Virtual-1")).as_deref(),
            Some("b")
        );
        assert_eq!(pick(&["vendor,soc"], Some("DSI-1")).as_deref(), Some("c"));
        assert_eq!(pick(&["other"], Some("DSI-1")).as_deref(), Some("a"));
        assert_eq!(pick(&[], Some("HDMI-A-1")), None);
        assert_eq!(pick(&[], None), None);
    }

    #[test]
    fn the_wanted_card_is_the_only_one_opened() {
        use std::path::PathBuf;
        let card = |n: &str, names: &[&str]| {
            (
                PathBuf::from(format!("/dev/dri/{n}")),
                names.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            )
        };
        // As on the Go Color 7 Gen 2: the panel's card, the GPU, and the DSI link of epdd.
        let cards = [
            card("card0", &["onyx-epd", "faux_driver"]),
            card("card1", &["5900000.gpu", "msm_adreno"]),
            card("card2", &["ae00000.display-controller", "msm_dpu"]),
        ];
        let primary = Some(std::path::Path::new("/dev/dri/card2"));
        assert_eq!(
            super::pick_card(&cards, primary, Some("onyx-epd")),
            Ok(Some(PathBuf::from("/dev/dri/card0")))
        );
        // Missing: an error, never the primary card.
        assert_eq!(
            super::pick_card(&cards[1..], primary, Some("onyx-epd")),
            Err("onyx-epd".to_owned())
        );
        // No driver asked for: the primary card, else the first.
        assert_eq!(
            super::pick_card(&cards, primary, None),
            Ok(Some(PathBuf::from("/dev/dri/card2")))
        );
        assert_eq!(
            super::pick_card(&cards, None, None),
            Ok(Some(PathBuf::from("/dev/dri/card0")))
        );
    }
}
