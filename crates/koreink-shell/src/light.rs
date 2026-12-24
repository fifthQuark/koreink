// SPDX-License-Identifier: MIT OR Apache-2.0
//! The front light, through the kernel's `backlight` class, set through logind (docs/03). Only
//! the standard files are read: `brightness` and `max_brightness`. No device names in code
//! (CLAUDE.md, "No hardware code"): which light is the warm one is a setting, `warm_light` in
//! `shell.toml`, that a device's own defaults give.
//!
//! People see two numbers: the light, 0 to 100, and its warmth, 0 to 100. With one light, or no
//! warm light named, every light follows the light alone. With a warm light, warmth shares the
//! light between the two: at 50 both are as bright as the light, toward 0 only the white one,
//! toward 100 only the warm one.

use std::path::{Path, PathBuf};

use gtk4::gio;
use gtk4::prelude::*;

/// Where the kernel lists lights. `KOREINK_BACKLIGHT` points elsewhere, so the simulator and
/// tests can pretend to have a front light; then the files are written directly.
pub fn backlight_dir() -> PathBuf {
    std::env::var_os("KOREINK_BACKLIGHT")
        .filter(|p| !p.is_empty())
        .map_or_else(|| PathBuf::from("/sys/class/backlight"), PathBuf::from)
}

/// One light the kernel offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Led {
    /// Its name in the backlight class, as logind wants it.
    pub name: String,
    /// Its folder.
    pub dir: PathBuf,
    /// The largest raw value.
    pub max: u32,
}

impl Led {
    /// The raw value now.
    fn raw(&self) -> Option<u32> {
        small_number(&self.dir.join("brightness"))
    }
}

/// The front light: the white lights and the warm one, if one is named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lights {
    /// Lights that follow the light alone, or the white share when there is a warm light.
    pub white: Vec<Led>,
    /// The warm light, when `warm_light` names one that is there.
    pub warm: Option<Led>,
}

/// The two numbers people choose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Level {
    /// 0 to 100.
    pub light: u8,
    /// 0 to 100; 50 when there is no warm light.
    pub warmth: u8,
}

/// The lights under `dir`, or `None` when there is none, as on most test machines.
pub fn lights(dir: &Path, warm_name: Option<&str>) -> Option<Lights> {
    let mut leds: Vec<Led> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|e| {
            let dir = e.path();
            let name = e.file_name().to_str()?.to_owned();
            let max = small_number(&dir.join("max_brightness")).filter(|m| *m > 0)?;
            Some(Led { name, dir, max })
        })
        .collect();
    if leds.is_empty() {
        return None;
    }
    leds.sort_by(|a, b| a.name.cmp(&b.name));
    let warm = warm_name
        .and_then(|w| leds.iter().position(|l| l.name == w))
        .map(|i| leds.remove(i));
    if leds.is_empty() {
        // Only the warm light: it is the light.
        return warm.map(|w| Lights {
            white: vec![w],
            warm: None,
        });
    }
    Some(Lights { white: leds, warm })
}

/// A percent, 0 to 100, as a raw value up to `max`. Eyes see small changes in dim light, so
/// the curve is a square: 50% is a quarter of the raw range. Anything above 0 is at least 1.
pub fn raw_for(percent: u8, max: u32) -> u32 {
    let p = u64::from(percent.min(100));
    let raw = (p * p * u64::from(max) + 5_000) / 10_000;
    let raw = u32::try_from(raw).unwrap_or(max).min(max);
    if percent > 0 { raw.max(1) } else { 0 }
}

/// The percent that gives `raw` out of `max`, the reverse of [`raw_for`].
pub fn percent_for(raw: u32, max: u32) -> u8 {
    if max == 0 || raw == 0 {
        return 0;
    }
    let share = f64::from(raw.min(max)) / f64::from(max);
    let p = (share.sqrt() * 100.0).round().clamp(1.0, 100.0);
    // Clamped to 1..=100 above.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped"
    )]
    let p = p as u8;
    p
}

/// The white and warm shares of `level`, each 0 to 100.
pub fn shares(level: Level) -> (u8, u8) {
    let l = u32::from(level.light.min(100));
    let w = u32::from(level.warmth.min(100));
    let white = (l * (200 - 2 * w).min(100) / 100).min(100);
    let warm = (l * (2 * w).min(100) / 100).min(100);
    // Both are at most 100.
    (
        u8::try_from(white).unwrap_or(100),
        u8::try_from(warm).unwrap_or(100),
    )
}

impl Lights {
    /// The level the lights show now.
    pub fn level(&self) -> Level {
        let pct = |l: &Led| l.raw().map_or(0, |r| percent_for(r, l.max));
        let white = self.white.first().map_or(0, pct);
        match &self.warm {
            None => Level {
                light: white,
                warmth: 50,
            },
            Some(w) => {
                let warm = pct(w);
                let light = white.max(warm);
                // The reverse of `shares`: the dimmer light's share says how far from 50.
                let warmth = if light == 0 {
                    50
                } else if warm >= white {
                    100 - u32::from(white) * 50 / u32::from(light)
                } else {
                    u32::from(warm) * 50 / u32::from(light)
                };
                Level {
                    light,
                    warmth: u8::try_from(warmth.min(100)).unwrap_or(50),
                }
            }
        }
    }

    /// Set every light for `level`, through logind, or by writing the files when they are not
    /// the kernel's own (the simulator).
    pub fn set(&self, level: Level, logind: Option<&gio::DBusConnection>) {
        let (white, warm) = match &self.warm {
            None => (level.light, 0),
            Some(_) => shares(level),
        };
        for l in &self.white {
            write(l, raw_for(white, l.max), logind);
        }
        if let Some(w) = &self.warm {
            write(w, raw_for(warm, w.max), logind);
        }
    }
}

fn write(led: &Led, raw: u32, logind: Option<&gio::DBusConnection>) {
    let kernel = led.dir.starts_with("/sys/");
    match logind {
        Some(c) if kernel => c.call(
            Some("org.freedesktop.login1"), // text-check: not for people (a D-Bus name)
            "/org/freedesktop/login1/session/auto", // text-check: not for people (a D-Bus path)
            "org.freedesktop.login1.Session", // text-check: not for people (a D-Bus name)
            "SetBrightness",
            Some(&("backlight", led.name.as_str(), raw).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            -1,
            gio::Cancellable::NONE,
            |_| {},
        ),
        _ => {
            let _ = std::fs::write(led.dir.join("brightness"), format!("{raw}\n"));
        }
    }
}

/// A short sysfs number, or `None` if it is missing, too long or not a number.
fn small_number(p: &Path) -> Option<u32> {
    let text = std::fs::read_to_string(p).ok()?;
    if text.len() > 16 {
        return None;
    }
    text.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn led(root: &Path, name: &str, max: u32, now: u32) {
        let d = root.join(name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("max_brightness"), format!("{max}\n")).unwrap();
        std::fs::write(d.join("brightness"), format!("{now}\n")).unwrap();
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("koreink-light-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_curve_goes_both_ways() {
        assert_eq!(raw_for(0, 255), 0);
        assert_eq!(raw_for(1, 255), 1);
        assert_eq!(raw_for(50, 100), 25);
        assert_eq!(raw_for(100, 255), 255);
        for p in [1_u8, 10, 33, 50, 77, 100] {
            assert!(
                percent_for(raw_for(p, 10_000), 10_000).abs_diff(p) <= 1,
                "{p}"
            );
        }
        assert_eq!(percent_for(0, 255), 0);
    }

    #[test]
    fn warmth_shares_the_light() {
        let l = |light, warmth| shares(Level { light, warmth });
        assert_eq!(l(80, 50), (80, 80));
        assert_eq!(l(80, 0), (80, 0));
        assert_eq!(l(80, 100), (0, 80));
        assert_eq!(l(80, 25), (80, 40));
        assert_eq!(l(0, 30), (0, 0));
    }

    #[test]
    fn lights_are_found_and_set() {
        let d = temp("set");
        led(&d, "a-white", 100, 0);
        led(&d, "b-warm", 200, 0);
        assert_eq!(lights(&temp("none"), None), None);
        let one = lights(&d, None).unwrap();
        assert_eq!(one.white.len(), 2);
        assert!(one.warm.is_none());
        let two = lights(&d, Some("b-warm")).unwrap();
        assert_eq!(two.white.len(), 1);
        two.set(
            Level {
                light: 60,
                warmth: 75,
            },
            None,
        );
        assert_eq!(small_number(&d.join("a-white/brightness")), Some(9));
        assert_eq!(small_number(&d.join("b-warm/brightness")), Some(72));
        let back = two.level();
        assert_eq!(back.light, 60);
        assert!(back.warmth.abs_diff(75) <= 2, "{back:?}");
    }
}
