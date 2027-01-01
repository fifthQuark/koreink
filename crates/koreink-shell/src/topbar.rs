// SPDX-License-Identifier: MIT OR Apache-2.0
//! What the top bar shows (docs/10 "Top bar settings", `TopBar.png`, D134): the clock, Wi-Fi,
//! the front light and the battery, each Always, When On or Hidden (the battery: Percent, Icon,
//! Icon and Percent, or Hidden), and the clock's 24 or 12 hours. Kept in `shell.toml` as
//! `bar_clock`, `bar_clock_hours`, `bar_wifi`, `bar_light` and `bar_battery`.
//! An icon that is off shows as off: Wi-Fi with a line through it, the light dimmed. Tapping the
//! bar always opens quick settings, even with everything hidden.

use std::path::Path;

/// When an icon is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Show {
    /// On or off, it shows, with its off icon when off.
    Always,
    /// Only while it is on.
    #[default]
    WhenOn,
    /// Never.
    Hidden,
}

impl Show {
    /// Every choice, in the order of the page.
    pub const ALL: [Show; 3] = [Show::Always, Show::WhenOn, Show::Hidden];

    fn key(self) -> &'static str {
        match self {
            Show::Always => "always",
            Show::WhenOn => "when-on",
            Show::Hidden => "hidden",
        } // text-check: not for people (settings values)
    }

    fn from_key(k: &str) -> Option<Show> {
        Show::ALL.into_iter().find(|s| s.key() == k)
    }
}

/// How the battery shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Battery {
    /// "78%".
    #[default]
    Percent,
    /// An icon that empties with the battery.
    Icon,
    /// A battery drawn with the number inside it (the owner).
    IconPercent,
    /// Not shown.
    Hidden,
}

impl Battery {
    /// Every choice, in the order of the page.
    pub const ALL: [Battery; 4] = [
        Battery::Percent,
        Battery::Icon,
        Battery::IconPercent,
        Battery::Hidden,
    ];

    fn key(self) -> &'static str {
        match self {
            Battery::Percent => "percent",
            Battery::Icon => "icon",
            Battery::IconPercent => "icon-percent",
            Battery::Hidden => "hidden",
        } // text-check: not for people (settings values)
    }

    fn from_key(k: &str) -> Option<Battery> {
        Battery::ALL.into_iter().find(|s| s.key() == k)
    }
}

/// The top bar's choices. Out of the box: the clock, Wi-Fi and the light when on, and the
/// battery as a percent, as the bar was before these choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choices {
    /// The clock: Always or Hidden.
    pub clock: bool,
    /// The clock counts 24 hours; false is 12 with AM and PM (the owner).
    pub clock_24: bool,
    /// Wi-Fi.
    pub wifi: Show,
    /// The front light.
    pub light: Show,
    /// The battery.
    pub battery: Battery,
}

impl Default for Choices {
    fn default() -> Choices {
        Choices {
            clock: true,
            clock_24: true,
            wifi: Show::WhenOn,
            light: Show::WhenOn,
            battery: Battery::Percent,
        }
    }
}

/// One part of the bar, for saving.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// The clock.
    Clock(bool),
    /// 24 hours, or 12 with AM and PM.
    Clock24(bool),
    /// Wi-Fi.
    Wifi(Show),
    /// The front light.
    Light(Show),
    /// The battery.
    Battery(Battery),
}

impl Choices {
    /// The choices saved in `path` (`shell.toml`); anything missing or not understood is the
    /// default.
    pub fn load(path: &Path) -> Choices {
        let d = Choices::default();
        let show = |key: &str, d: Show| {
            crate::settings::text_value(path, key)
                .and_then(|v| Show::from_key(&v))
                .unwrap_or(d)
        };
        Choices {
            clock: crate::settings::text_value(path, "bar_clock")
                .map_or(d.clock, |v| v != "hidden"),
            clock_24: crate::settings::text_value(path, "bar_clock_hours")
                .map_or(d.clock_24, |v| v != "12"),
            wifi: show("bar_wifi", d.wifi),
            light: show("bar_light", d.light),
            battery: crate::settings::text_value(path, "bar_battery")
                .and_then(|v| Battery::from_key(&v))
                .unwrap_or(d.battery),
        }
    }

    /// Save one part.
    pub fn save(path: &Path, part: Part) -> std::io::Result<()> {
        let (key, value) = match part {
            Part::Clock(on) => ("bar_clock", if on { "always" } else { "hidden" }),
            Part::Clock24(on) => ("bar_clock_hours", if on { "24" } else { "12" }),
            Part::Wifi(s) => ("bar_wifi", s.key()),
            Part::Light(s) => ("bar_light", s.key()),
            Part::Battery(b) => ("bar_battery", b.key()),
        }; // text-check: not for people (settings keys and values)
        crate::settings::save_text_value(path, key, value)
    }

    /// The icons the bar shows, in its order, for what is there and on: `wifi` and `light` are
    /// `None` when the device has none, else whether they are on. `battery` is the percent when
    /// there is a battery. The battery icon, when chosen, comes last.
    pub fn icons(
        self,
        wifi: Option<bool>,
        light: Option<bool>,
        battery: Option<u8>,
    ) -> Vec<&'static str> {
        let mut out = Vec::new();
        let mut one = |show: Show, on: Option<bool>, on_icon, off_icon| match (show, on) {
            (Show::Always, Some(true)) | (Show::WhenOn, Some(true)) => out.push(on_icon),
            (Show::Always, Some(false)) => out.push(off_icon),
            _ => {}
        };
        one(self.wifi, wifi, "wifi-high", "wifi-slash");
        one(self.light, light, "sun", "sun-dim");
        if self.battery == Battery::Icon
            && let Some(p) = battery
        {
            out.push(battery_icon(p));
        }
        out
    }

    /// The percent to show beside the icons, when the battery shows as a percent.
    pub fn percent(self, battery: Option<u8>) -> Option<u8> {
        battery.filter(|_| self.battery == Battery::Percent)
    }

    /// The percent to draw inside a battery, when the battery shows as Icon and Percent.
    pub fn badge(self, battery: Option<u8>) -> Option<u8> {
        battery.filter(|_| self.battery == Battery::IconPercent)
    }
}

/// The time as the clock shows it: "14:05", or "2:05 PM" with 12 hours.
pub fn clock_text(t: &koreink_text::Text, hour: i32, minute: i32, h24: bool) -> String {
    use koreink_text::tr;
    if h24 {
        return tr!(
            t,
            "shell-clock",
            hours = format!("{hour:02}"),
            minutes = format!("{minute:02}")
        );
    }
    let ampm = if hour < 12 {
        tr!(t, "shell-clock-am")
    } else {
        tr!(t, "shell-clock-pm")
    };
    let h = match hour % 12 {
        0 => 12,
        h => h,
    };
    tr!(
        t,
        "shell-clock-12",
        hours = h.to_string(),
        minutes = format!("{minute:02}"),
        ampm = ampm
    )
}

/// The time now as this person's clock shows it, with their 24 or 12 hours.
pub fn clock_now(t: &koreink_text::Text, hour: i32, minute: i32) -> String {
    let h24 = crate::settings::path().is_none_or(|p| Choices::load(&p).clock_24);
    clock_text(t, hour, minute, h24)
}

/// The battery icon for a charge: full, high, medium, low or empty.
pub fn battery_icon(percent: u8) -> &'static str {
    match percent {
        90.. => "battery-full",
        60..=89 => "battery-high",
        35..=59 => "battery-medium",
        10..=34 => "battery-low",
        _ => "battery-empty",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_follow_the_choices_and_what_is_on() {
        let d = Choices::default();
        // As before: Wi-Fi and the light only when on, the battery as a percent.
        assert_eq!(
            d.icons(Some(true), Some(false), Some(78)),
            vec!["wifi-high"]
        );
        assert_eq!(d.percent(Some(78)), Some(78));
        let all = Choices {
            clock: false,
            clock_24: true,
            wifi: Show::Always,
            light: Show::Always,
            battery: Battery::Icon,
        };
        assert_eq!(
            all.icons(Some(false), Some(false), Some(50)),
            vec!["wifi-slash", "sun-dim", "battery-medium"]
        );
        assert_eq!(all.percent(Some(50)), None);
        // Nothing for hardware that is not there, or for hidden parts.
        assert!(all.icons(None, None, None).is_empty());
        let hidden = Choices {
            clock: false,
            clock_24: true,
            wifi: Show::Hidden,
            light: Show::Hidden,
            battery: Battery::Hidden,
        };
        assert!(hidden.icons(Some(true), Some(true), Some(9)).is_empty());
        assert_eq!(hidden.percent(Some(9)), None);
        // Icon and Percent: no icon in the list and no percent beside it, a battery with 64 in it.
        let both = Choices {
            battery: Battery::IconPercent,
            ..Choices::default()
        };
        assert_eq!(both.icons(Some(false), None, Some(64)), Vec::<&str>::new());
        assert_eq!(both.percent(Some(64)), None);
        assert_eq!(both.badge(Some(64)), Some(64));
        assert_eq!(Choices::default().badge(Some(64)), None);
    }

    #[test]
    fn battery_icons_empty_with_the_battery() {
        assert_eq!(battery_icon(100), "battery-full");
        assert_eq!(battery_icon(60), "battery-high");
        assert_eq!(battery_icon(35), "battery-medium");
        assert_eq!(battery_icon(10), "battery-low");
        assert_eq!(battery_icon(3), "battery-empty");
    }

    #[test]
    fn choices_are_saved_and_read_back() -> std::io::Result<()> {
        let dir = std::env::temp_dir().join(format!("koreink-topbar-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("shell.toml");
        std::fs::write(&path, "dark = true\nbar_wifi = \"sometimes\"\n")?;
        assert_eq!(Choices::load(&path), Choices::default());
        Choices::save(&path, Part::Clock(false))?;
        Choices::save(&path, Part::Wifi(Show::Always))?;
        Choices::save(&path, Part::Battery(Battery::IconPercent))?;
        Choices::save(&path, Part::Clock24(false))?;
        let c = Choices::load(&path);
        assert!(!c.clock);
        assert_eq!(c.wifi, Show::Always);
        assert_eq!(c.light, Show::WhenOn);
        assert_eq!(c.battery, Battery::IconPercent);
        assert!(!c.clock_24);
        assert!(std::fs::read_to_string(&path)?.contains("dark = true"));
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
