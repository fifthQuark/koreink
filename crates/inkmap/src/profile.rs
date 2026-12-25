// SPDX-License-Identifier: MIT OR Apache-2.0
//! Panel profiles (docs/02 "Profile format", docs/03 `[refresh]`).
//!
//! Profiles come from files anyone can edit, so the parser never panics, limits sizes, reports the
//! first problem with its line number, and ignores keys it does not know.
#![deny(clippy::indexing_slicing)]

use crate::color::{Rgb, luminance};

/// Largest profile accepted, in bytes.
pub const MAX_PROFILE_BYTES: usize = 64 * 1024;
/// Most inks a `palette` panel may have.
pub const MAX_INKS: usize = 16;
/// Largest side of a mosaic filter pattern.
pub const MAX_PATTERN: usize = 8;

/// The three kinds of panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// One gray level per pixel.
    Mono,
    /// Gray pixels under a red, green and blue filter.
    Cfa,
    /// One of a few fixed inks per pixel.
    Palette,
}

/// What a `cfa` driver wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CfaOutput {
    /// Each channel's level in XRGB8888; the driver applies the filter pattern.
    Rgb,
    /// One gray value per physical pixel, chosen by the filter pattern.
    Mosaic,
}

/// Which stage dithers (docs/03 "Avoiding double processing").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dither {
    /// Kore Ink dithers to the panel's real levels.
    De,
    /// The driver dithers: gamut fit only, 8-bit output.
    Driver,
    /// Nearest level, no dither.
    None,
}

/// A filter channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// Red filter.
    R = 0,
    /// Green filter.
    G = 1,
    /// Blue filter.
    B = 2,
}

/// One ink of a `palette` panel.
#[derive(Debug, Clone, PartialEq)]
pub struct Ink {
    /// Name from the profile, such as `red`.
    pub name: String,
    /// Measured color, linear sRGB relative to paper white.
    pub color: Rgb,
    /// The XRGB8888 value the driver expects for this ink.
    pub out: u32,
}

/// `[refresh]` values (docs/03). Read here, used by the compositor's policy.
#[derive(Debug, Clone, PartialEq)]
pub struct Refresh {
    /// Collect changes for at least this long between commits.
    pub min_interval_ms: u32,
    /// This many large changes ...
    pub motion_count: u32,
    /// ... within this time means motion.
    pub motion_window_ms: u32,
    /// "Large" is this share of the screen.
    pub motion_area: f64,
    /// Quiet time before the high-quality redraw.
    pub settle_ms: u32,
    /// Full refresh after this many screens' worth of change. 0: never.
    pub full_after_area: f64,
    /// `policy = driver`: the driver picks waveforms itself, so the compositor only passes hints
    /// and natural breaks (docs/03, D46). `policy = desktop` (default): the compositor decides.
    pub driver_policy: bool,
    /// How a full refresh cleans the screen: by the driver itself (default), or by committing
    /// plain screens first, for a driver that picks waveforms by what changed (D79, D83).
    pub clean: Clean,
    /// How long each plain screen of a `blank` or `flash` clean is held before the next, so the
    /// driver has drawn it. 0 (default) holds it for `settle_ms`, at least 200 ms.
    pub clean_hold_ms: u32,
}

/// How a full refresh cleans the screen (`[refresh] clean`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Clean {
    /// `driver`: the picture is committed again; the driver or its adapter cleans by itself.
    #[default]
    Driver,
    /// `blank`: a white screen, then the picture.
    Blank,
    /// `flash`: a black screen, a white one, then the picture, so every pixel is driven to both
    /// ends, as a full flashing refresh does.
    Flash,
}

impl Clean {
    /// The plain screens committed before the picture, as `0x00RRGGBB`, in order.
    pub fn screens(self) -> &'static [u32] {
        match self {
            Clean::Driver => &[],
            Clean::Blank => &[0x00FF_FFFF],
            Clean::Flash => &[0x0000_0000, 0x00FF_FFFF],
        }
    }
}

impl Default for Refresh {
    fn default() -> Self {
        Refresh {
            min_interval_ms: 120,
            motion_count: 3,
            motion_window_ms: 600,
            motion_area: 0.10,
            settle_ms: 400,
            full_after_area: 12.0,
            driver_policy: false,
            clean: Clean::Driver,
            clean_hold_ms: 0,
        }
    }
}

/// A parsed panel profile.
#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    /// Name for people. Profiles are data, so this is not translated.
    pub name: String,
    /// Kind of panel.
    pub kind: Kind,
    /// True only for colorimeter data.
    pub measured: bool,
    /// `cfa` only.
    pub output: CfaOutput,
    /// Gray levels per pixel or per filtered subpixel.
    pub levels: u16,
    /// Which stage dithers.
    pub dither: Dither,
    /// Device-tree `compatible` string this profile fits.
    pub match_compatible: Option<String>,
    /// KMS connector name this profile fits.
    pub match_output: Option<String>,
    /// DRM driver name of the card that shows this panel, such as `onyx-epd`. Also picks that
    /// card when a device has several (D46).
    pub match_driver: Option<String>,
    /// Panel black, linear sRGB relative to paper white.
    pub black: Rgb,
    /// `cfa`: colors with one filter channel fully on, in R, G, B order.
    pub primaries: Option<[Rgb; 3]>,
    /// `cfa` mosaic: filter channel by row, then column.
    pub pattern: Vec<Vec<Channel>>,
    /// `palette` inks.
    pub inks: Vec<Ink>,
    /// Measured reflectance of each gray level, darkest first, relative to paper.
    pub reflectance: Option<Vec<f64>>,
    /// Paper white against a monitor white, linear sRGB. For `simulate` only.
    pub paper: Rgb,
    /// Values within this share of the range from black or paper snap to it (docs/02).
    pub text_snap: f64,
    /// Refresh policy values.
    pub refresh: Refresh,
}

/// What is wrong in a profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileErrorKind {
    /// Larger than [`MAX_PROFILE_BYTES`].
    TooLarge,
    /// A line that is neither a section, a `key = value` pair nor a comment.
    BadLine,
    /// A `[section]` line that does not close.
    BadSection,
    /// A value that cannot be read for this key. Holds the key.
    BadValue(String),
    /// The same key twice in one section. Holds the key.
    Repeated(String),
    /// A key that must be present is missing. Holds `section.key`.
    Missing(String),
    /// A value outside its allowed range. Holds the key.
    OutOfRange(String),
    /// A `palette` ink with no `out.<name>` and no standard color for its name. Holds the ink.
    NoOutValue(String),
    /// The `cfa` primaries cannot be inverted.
    SingularPrimaries,
}

/// A problem in a profile, with the line it was found on (1-based; 0 means the whole file).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileError {
    /// Line number, 1-based. 0 when the problem is not on one line.
    pub line: usize,
    /// What is wrong.
    pub kind: ProfileErrorKind,
}

impl std::fmt::Display for ProfileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // For logs. Programs show people a translated message made from `kind` and `line`.
        write!(f, "line {}: {:?}", self.line, self.kind) // text-check: not for people
    }
}

impl std::error::Error for ProfileError {}

fn err(line: usize, kind: ProfileErrorKind) -> ProfileError {
    ProfileError { line, kind }
}

/// Standard XRGB values for ink names, used when the profile gives no `out.<name>` (D40).
fn standard_out(name: &str) -> Option<u32> {
    Some(match name {
        "black" => 0x000000,
        "white" => 0xffffff,
        "red" => 0xff0000,
        "green" => 0x00ff00,
        "blue" => 0x0000ff,
        "yellow" => 0xffff00,
        "orange" => 0xff8000,
        "cyan" => 0x00ffff,
        "magenta" => 0xff00ff,
        _ => return None,
    })
}

#[derive(Default)]
struct Raw {
    /// (section, key) -> (value, line)
    values: Vec<(String, String, String, usize)>,
}

impl Raw {
    fn get(&self, section: &str, key: &str) -> Option<(&str, usize)> {
        self.values
            .iter()
            .find(|(s, k, _, _)| s == section && k == key)
            .map(|(_, _, v, l)| (v.as_str(), *l))
    }
}

fn split_comment(line: &str) -> &str {
    // `;` starts a comment anywhere; `#` only at the start, because `out.red = #ff0000` uses it.
    let line = line.split(';').next().unwrap_or_default();
    if line.trim_start().starts_with('#') {
        ""
    } else {
        line
    }
}

fn lex(text: &str) -> Result<Raw, ProfileError> {
    let mut raw = Raw::default();
    let mut section = String::new();
    for (i, line) in text.lines().enumerate() {
        let n = i + 1;
        let line = split_comment(line).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            let name = rest
                .strip_suffix(']')
                .ok_or(err(n, ProfileErrorKind::BadSection))?;
            section = name.trim().to_ascii_lowercase();
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or(err(n, ProfileErrorKind::BadLine))?;
        let key = key.trim().to_ascii_lowercase();
        if key.is_empty() {
            return Err(err(n, ProfileErrorKind::BadLine));
        }
        if raw.get(&section, &key).is_some() {
            return Err(err(n, ProfileErrorKind::Repeated(key)));
        }
        raw.values
            .push((section.clone(), key, value.trim().to_owned(), n));
    }
    Ok(raw)
}

fn number(value: &str, line: usize, key: &str, lo: f64, hi: f64) -> Result<f64, ProfileError> {
    let v: f64 = value
        .parse()
        .map_err(|_| err(line, ProfileErrorKind::BadValue(key.to_owned())))?;
    if !v.is_finite() || v < lo || v > hi {
        return Err(err(line, ProfileErrorKind::OutOfRange(key.to_owned())));
    }
    Ok(v)
}

fn integer(value: &str, line: usize, key: &str, lo: u32, hi: u32) -> Result<u32, ProfileError> {
    let v: u32 = value
        .parse()
        .map_err(|_| err(line, ProfileErrorKind::BadValue(key.to_owned())))?;
    if v < lo || v > hi {
        return Err(err(line, ProfileErrorKind::OutOfRange(key.to_owned())));
    }
    Ok(v)
}

fn rgb(value: &str, line: usize, key: &str) -> Result<Rgb, ProfileError> {
    let parts: Vec<&str> = value.split_whitespace().collect();
    let [r, g, b] = parts.as_slice() else {
        return Err(err(line, ProfileErrorKind::BadValue(key.to_owned())));
    };
    Ok([
        number(r, line, key, 0.0, 2.0)?,
        number(g, line, key, 0.0, 2.0)?,
        number(b, line, key, 0.0, 2.0)?,
    ])
}

fn hex(value: &str, line: usize, key: &str) -> Result<u32, ProfileError> {
    let digits = value.strip_prefix('#').unwrap_or(value);
    if digits.len() != 6 {
        return Err(err(line, ProfileErrorKind::BadValue(key.to_owned())));
    }
    u32::from_str_radix(digits, 16)
        .map_err(|_| err(line, ProfileErrorKind::BadValue(key.to_owned())))
}

fn boolean(value: &str, line: usize, key: &str) -> Result<bool, ProfileError> {
    match value {
        "true" | "yes" | "1" => Ok(true),
        "false" | "no" | "0" => Ok(false),
        _ => Err(err(line, ProfileErrorKind::BadValue(key.to_owned()))),
    }
}

fn pattern(value: &str, line: usize) -> Result<Vec<Vec<Channel>>, ProfileError> {
    let bad = || err(line, ProfileErrorKind::BadValue("pattern".to_owned()));
    let mut rows = Vec::new();
    for row in value.split('/') {
        let row: Vec<Channel> = row
            .trim()
            .chars()
            .map(|c| match c.to_ascii_uppercase() {
                'R' => Ok(Channel::R),
                'G' => Ok(Channel::G),
                'B' => Ok(Channel::B),
                _ => Err(bad()),
            })
            .collect::<Result<_, _>>()?;
        rows.push(row);
    }
    let width = rows.first().map_or(0, Vec::len);
    if width == 0
        || width > MAX_PATTERN
        || rows.len() > MAX_PATTERN
        || rows.iter().any(|r| r.len() != width)
    {
        return Err(bad());
    }
    Ok(rows)
}

impl Panel {
    /// Read a profile. The first problem is returned, with its line.
    pub fn parse(text: &str) -> Result<Panel, ProfileError> {
        if text.len() > MAX_PROFILE_BYTES {
            return Err(err(0, ProfileErrorKind::TooLarge));
        }
        let raw = lex(text)?;
        let missing = |what: &str| err(0, ProfileErrorKind::Missing(what.to_owned()));

        let (kind_text, kind_line) = raw
            .get("panel", "kind")
            .ok_or_else(|| missing("panel.kind"))?;
        let kind = match kind_text {
            "mono" => Kind::Mono,
            "cfa" => Kind::Cfa,
            "palette" => Kind::Palette,
            _ => {
                return Err(err(
                    kind_line,
                    ProfileErrorKind::BadValue("kind".to_owned()),
                ));
            }
        };
        let name = raw
            .get("panel", "name")
            .map(|(v, _)| v.to_owned())
            .unwrap_or_default();
        let measured = match raw.get("panel", "measured") {
            Some((v, l)) => boolean(v, l, "measured")?,
            None => false,
        };
        let output = match raw.get("panel", "output") {
            None | Some(("rgb", _)) => CfaOutput::Rgb,
            Some(("mosaic", _)) => CfaOutput::Mosaic,
            Some((_, l)) => return Err(err(l, ProfileErrorKind::BadValue("output".to_owned()))),
        };
        let levels = match raw.get("panel", "levels") {
            Some((v, l)) => integer(v, l, "levels", 2, 256)? as u16,
            None => 16,
        };
        let dither = match raw.get("panel", "dither") {
            None | Some(("de", _)) => Dither::De,
            Some(("driver", _)) => Dither::Driver,
            Some(("none", _)) => Dither::None,
            Some((_, l)) => return Err(err(l, ProfileErrorKind::BadValue("dither".to_owned()))),
        };
        let text_snap = match raw.get("panel", "text_snap") {
            Some((v, l)) => number(v, l, "text_snap", 0.0, 0.2)?,
            None => 0.02,
        };
        let nonempty = |v: &str| (!v.is_empty()).then(|| v.to_owned());
        let match_compatible = raw
            .get("match", "compatible")
            .and_then(|(v, _)| nonempty(v));
        let match_output = raw.get("match", "output").and_then(|(v, _)| nonempty(v));
        let match_driver = raw.get("match", "driver").and_then(|(v, _)| nonempty(v));

        let color = |key: &str| -> Result<Option<Rgb>, ProfileError> {
            raw.get("color", key)
                .map(|(v, l)| rgb(v, l, key))
                .transpose()
        };
        let black = color("black")?.ok_or_else(|| missing("color.black"))?;
        let paper = color("paper")?.unwrap_or([0.78, 0.77, 0.73]);

        let primaries = if kind == Kind::Cfa {
            let r = color("red")?.ok_or_else(|| missing("color.red"))?;
            let g = color("green")?.ok_or_else(|| missing("color.green"))?;
            let b = color("blue")?.ok_or_else(|| missing("color.blue"))?;
            Some([r, g, b])
        } else {
            None
        };

        let pattern = match (kind, output, raw.get("color", "pattern")) {
            (Kind::Cfa, CfaOutput::Mosaic, Some((v, l))) if !v.is_empty() => pattern(v, l)?,
            (Kind::Cfa, CfaOutput::Mosaic, _) => return Err(missing("color.pattern")),
            _ => Vec::new(),
        };

        let mut inks = Vec::new();
        if kind == Kind::Palette {
            for (section, key, value, line) in &raw.values {
                let Some(ink) = key.strip_prefix("ink.") else {
                    continue;
                };
                if section != "color" {
                    continue;
                }
                if ink.is_empty() || inks.len() >= MAX_INKS {
                    return Err(err(*line, ProfileErrorKind::BadValue(key.clone())));
                }
                let color = rgb(value, *line, key)?;
                let out_key = format!("out.{ink}"); // text-check: not for people
                let out = match raw.get("color", &out_key) {
                    Some((v, l)) => hex(v, l, &out_key)?,
                    None => standard_out(ink)
                        .ok_or(err(*line, ProfileErrorKind::NoOutValue(ink.to_owned())))?,
                };
                inks.push(Ink {
                    name: ink.to_owned(),
                    color,
                    out,
                });
            }
            for needed in ["black", "white"] {
                if !inks.iter().any(|i| i.name == needed) {
                    return Err(missing(&format!("color.ink.{needed}"))); // text-check: not for people
                }
            }
        }

        let reflectance = match raw.get("color", "reflectance") {
            Some((v, l)) => {
                let values: Vec<f64> = v
                    .split_whitespace()
                    .map(|x| number(x, l, "reflectance", 0.0, 1.5))
                    .collect::<Result<_, _>>()?;
                let increasing = values.windows(2).all(|w| matches!(w, [a, b] if a < b));
                if values.len() != usize::from(levels) || !increasing {
                    return Err(err(l, ProfileErrorKind::BadValue("reflectance".to_owned())));
                }
                Some(values)
            }
            None => None,
        };

        let mut refresh = Refresh::default();
        let ms = |key: &str, slot: &mut u32| -> Result<(), ProfileError> {
            if let Some((v, l)) = raw.get("refresh", key) {
                *slot = integer(v, l, key, 0, 600_000)?;
            }
            Ok(())
        };
        ms("min_interval_ms", &mut refresh.min_interval_ms)?;
        ms("motion_count", &mut refresh.motion_count)?;
        ms("motion_window_ms", &mut refresh.motion_window_ms)?;
        ms("settle_ms", &mut refresh.settle_ms)?;
        ms("clean_hold_ms", &mut refresh.clean_hold_ms)?;
        if let Some((v, l)) = raw.get("refresh", "motion_area") {
            refresh.motion_area = number(v, l, "motion_area", 0.0, 1.0)?;
        }
        if let Some((v, l)) = raw.get("refresh", "full_after_area") {
            refresh.full_after_area = number(v, l, "full_after_area", 0.0, 1000.0)?;
        }
        refresh.driver_policy = match raw.get("refresh", "policy") {
            None | Some(("desktop", _)) => false,
            Some(("driver", _)) => true,
            Some((_, l)) => return Err(err(l, ProfileErrorKind::BadValue("policy".to_owned()))),
        };
        refresh.clean = match raw.get("refresh", "clean") {
            None | Some(("driver", _)) => Clean::Driver,
            Some(("blank", _)) => Clean::Blank,
            Some(("flash", _)) => Clean::Flash,
            Some((_, l)) => return Err(err(l, ProfileErrorKind::BadValue("clean".to_owned()))),
        };

        let panel = Panel {
            name,
            kind,
            measured,
            output,
            levels,
            dither,
            match_compatible,
            match_output,
            match_driver,
            black,
            primaries,
            pattern,
            inks,
            reflectance,
            paper,
            text_snap,
            refresh,
        };
        if kind == Kind::Cfa && crate::fit::CfaGamut::new(&panel).is_none() {
            return Err(err(0, ProfileErrorKind::SingularPrimaries));
        }
        Ok(panel)
    }

    /// Reflectance of each gray level relative to paper, darkest first. Measured if the profile
    /// gives them, else evenly spaced in OKLab lightness from the panel's black to paper.
    pub fn level_reflectances(&self) -> Vec<f64> {
        if let Some(r) = &self.reflectance {
            return r.clone();
        }
        let black = self.black_luminance();
        even_levels(black, usize::from(self.levels))
    }

    /// Luminance of the panel's black relative to paper. For `cfa`, after scaling so that all
    /// channels on gives paper.
    pub fn black_luminance(&self) -> f64 {
        match (self.kind, crate::fit::CfaGamut::new(self)) {
            (Kind::Cfa, Some(g)) => luminance(g.black),
            _ => luminance(self.black),
        }
    }

    /// The `[panel]`, `[color]` and `[refresh]` values in a fixed form, for [`Panel::cache_key`].
    fn canonical(&self) -> String {
        // text-check: not for people
        format!("{self:?}")
    }

    /// A key for cached tables: changes with the profile's values and with this library's version.
    pub fn cache_key(&self) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in self
            .canonical()
            .bytes()
            .chain(env!("CARGO_PKG_VERSION").bytes())
        {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        hash
    }
}

/// `n` reflectances evenly spaced in OKLab lightness from `black` to 1.
pub fn even_levels(black: f64, n: usize) -> Vec<f64> {
    let lk = black.cbrt();
    let last = (n.max(2) - 1) as f64;
    (0..n.max(2))
        .map(|i| (lk + (1.0 - lk) * i as f64 / last).powi(3))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CFA: &str = "[panel]\nkind = cfa\nlevels = 16\n[color]\nblack = 0.08 0.08 0.08\n\
        red = 0.50 0.20 0.19\ngreen = 0.25 0.49 0.22\nblue = 0.17 0.23 0.51\n";

    #[test]
    fn reads_a_cfa_profile_with_comments() {
        let text =
            format!("; top comment\n# hash comment\n{CFA}[refresh]\nsettle_ms = 500 ; tuned\n");
        let p = Panel::parse(&text).unwrap();
        assert_eq!(p.kind, Kind::Cfa);
        assert_eq!(p.levels, 16);
        assert_eq!(p.refresh.settle_ms, 500);
        assert_eq!(p.refresh.min_interval_ms, 120);
        assert!(!p.measured);
    }

    #[test]
    fn errors_have_line_numbers() {
        let e = Panel::parse("[panel]\nkind = mono\n[color]\nblack = 0.1 x 0.1\n").unwrap_err();
        assert_eq!(e, err(4, ProfileErrorKind::BadValue("black".into())));
        let e =
            Panel::parse("[panel]\nkind = mono\nlevels = 1\n[color]\nblack = 0 0 0\n").unwrap_err();
        assert_eq!(e, err(3, ProfileErrorKind::OutOfRange("levels".into())));
        let e = Panel::parse("[panel\n").unwrap_err();
        assert_eq!(e, err(1, ProfileErrorKind::BadSection));
        let e = Panel::parse("[panel]\nkind = mono\nkind = cfa\n").unwrap_err();
        assert_eq!(e, err(3, ProfileErrorKind::Repeated("kind".into())));
        let e = Panel::parse("[panel]\njust words\n").unwrap_err();
        assert_eq!(e.line, 2);
    }

    #[test]
    fn missing_values_are_named() {
        let e = Panel::parse("[panel]\nkind = cfa\n[color]\nblack = 0 0 0\n").unwrap_err();
        assert_eq!(e.kind, ProfileErrorKind::Missing("color.red".into()));
        let e = Panel::parse("[panel]\nkind = mono\n").unwrap_err();
        assert_eq!(e.kind, ProfileErrorKind::Missing("color.black".into()));
    }

    #[test]
    fn palette_out_values_and_hash_colors() {
        let p = Panel::parse(
            "[panel]\nkind = palette\n[color]\nblack = 0.05 0.05 0.05\nink.black = 0.05 0.05 0.05\n\
             ink.white = 1 1 1\nink.teal = 0.1 0.3 0.3\nout.teal = #008080\n",
        )
        .unwrap();
        assert_eq!(p.inks.len(), 3);
        assert_eq!(p.inks[2].out, 0x008080);
        let e = Panel::parse("[panel]\nkind = palette\n[color]\nblack = 0 0 0\nink.black = 0 0 0\nink.white = 1 1 1\nink.teal = 0.1 0.3 0.3\n")
            .unwrap_err();
        assert_eq!(e, err(7, ProfileErrorKind::NoOutValue("teal".into())));
    }

    #[test]
    fn mosaic_needs_a_regular_pattern() {
        let ok = format!("{CFA}pattern = RGB/GBR/BRG\n")
            .replace("kind = cfa", "kind = cfa\noutput = mosaic");
        assert_eq!(Panel::parse(&ok).unwrap().pattern.len(), 3);
        let bad =
            format!("{CFA}pattern = RG/GBR\n").replace("kind = cfa", "kind = cfa\noutput = mosaic");
        assert!(Panel::parse(&bad).is_err());
    }

    #[test]
    fn singular_primaries_are_refused() {
        let text = CFA.replace("green = 0.25 0.49 0.22", "green = 0.50 0.20 0.19");
        assert_eq!(
            Panel::parse(&text).unwrap_err().kind,
            ProfileErrorKind::SingularPrimaries
        );
    }

    #[test]
    fn hostile_input_is_refused_without_panic() {
        assert_eq!(
            Panel::parse(&"x".repeat(MAX_PROFILE_BYTES + 1))
                .unwrap_err()
                .kind,
            ProfileErrorKind::TooLarge
        );
        for text in [
            "=",
            "[]",
            "[panel]\nkind = mono\n[color]\nblack = NaN 0 0",
            "[panel]\nkind=mono\nlevels=99999999999",
        ] {
            assert!(Panel::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn cache_key_follows_values() {
        let a = Panel::parse(CFA).unwrap();
        let b = Panel::parse(&CFA.replace("levels = 16", "levels = 4")).unwrap();
        assert_ne!(a.cache_key(), b.cache_key());
        assert_eq!(a.cache_key(), Panel::parse(CFA).unwrap().cache_key());
    }
}
