// SPDX-License-Identifier: MIT OR Apache-2.0
//! The battery, read from the kernel's `power_supply` class (docs/04). Only the standard files
//! are read: `type`, `capacity` and `status`. No device names (CLAUDE.md, "No hardware code").

use std::path::{Path, PathBuf};

/// Where the kernel lists power supplies. `KOREINK_POWER_SUPPLY` points elsewhere, so the
/// simulator and tests can pretend to have a battery.
pub fn supply_dir() -> PathBuf {
    std::env::var_os("KOREINK_POWER_SUPPLY")
        .filter(|p| !p.is_empty())
        .map_or_else(|| PathBuf::from("/sys/class/power_supply"), PathBuf::from)
}

/// The battery's charge now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    /// Percent, 0 to 100.
    pub percent: u8,
    /// True while it is charging.
    pub charging: bool,
}

/// The first battery under `dir`, or `None` when there is none, as on most test machines.
pub fn battery(dir: &Path) -> Option<Battery> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    entries.sort();
    entries.iter().find_map(|p| {
        if small_file(&p.join("type"))?.trim() != "Battery" {
            return None;
        }
        let percent: u8 = small_file(&p.join("capacity"))?
            .trim()
            .parse::<u32>()
            .ok()?
            .min(100)
            .try_into()
            .ok()?;
        let charging = small_file(&p.join("status")).is_some_and(|s| s.trim() == "Charging");
        Some(Battery { percent, charging })
    })
}

/// A short sysfs file, or `None` if it is missing or too long to be one.
fn small_file(p: &Path) -> Option<String> {
    let text = std::fs::read_to_string(p).ok()?;
    (text.len() <= 64).then_some(text)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn supply(root: &Path, name: &str, files: &[(&str, &str)]) {
        let d = root.join(name);
        std::fs::create_dir_all(&d).unwrap();
        for (f, v) in files {
            std::fs::write(d.join(f), v).unwrap();
        }
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("koreink-power-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn finds_the_battery_among_other_supplies() {
        let d = temp("find");
        supply(&d, "AC", &[("type", "Mains\n"), ("online", "1\n")]);
        supply(
            &d,
            "BAT0",
            &[
                ("type", "Battery\n"),
                ("capacity", "78\n"),
                ("status", "Charging\n"),
            ],
        );
        assert_eq!(
            battery(&d),
            Some(Battery {
                percent: 78,
                charging: true
            })
        );
    }

    #[test]
    fn no_battery_and_bad_values_give_none() {
        let d = temp("none");
        assert_eq!(battery(&d), None);
        supply(&d, "BAT0", &[("type", "Battery\n"), ("capacity", "lots\n")]);
        assert_eq!(battery(&d), None);
        assert_eq!(battery(&d.join("missing")), None);
    }

    #[test]
    fn capacity_over_100_is_100() {
        let d = temp("over");
        supply(&d, "b", &[("type", "Battery"), ("capacity", "104")]);
        assert_eq!(battery(&d).map(|b| b.percent), Some(100));
    }
}
