// SPDX-License-Identifier: MIT OR Apache-2.0
//! The time zone (docs/25, D109): the list of zones from tzdata, country names from iso-codes,
//! setting the system's zone through `systemd-timedated` or, where it is not (Alpine),
//! `koreink-start set-zone`, and the zone nearest a place, for Set Automatically.

use std::path::Path;

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;

const ZONEINFO: &str = "/usr/share/zoneinfo"; // text-check: not for people (a path)
/// The tables, best first: zone1970 groups zones by country; zonenow (newer tzdata without
/// tzdata-legacy) has no countries.
const TABLES: [&str; 3] = ["zone1970.tab", "zone.tab", "zonenow.tab"]; // text-check: not for people (file names)
const ISO_JSON: &str = "/usr/share/iso-codes/json/iso_3166-1.json"; // text-check: not for people (a path)
const ISO_DOMAIN: &str = "iso_3166-1"; // text-check: not for people (a gettext domain)
const HELPER: &str = "/usr/libexec/koreink/koreink-start"; // text-check: not for people (a path)

thread_local! {
    /// The zone chosen here since the shell started. GLib keeps the zone it read at the start,
    /// so the shell's own clock, and apps it starts, use this one until the next start.
    static CHOSEN: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Now, in the system's zone, including one just chosen in Settings.
pub fn now() -> Result<glib::DateTime, glib::BoolError> {
    let tz = CHOSEN
        .with_borrow(Clone::clone)
        .map(|id| glib::TimeZone::new(Some(&id)));
    match tz {
        Some(tz) => glib::DateTime::now(&tz),
        None => glib::DateTime::now_local(),
    }
}

/// The zone chosen since the shell started, for the apps it starts (`TZ`).
pub fn chosen() -> Option<String> {
    CHOSEN.with_borrow(Clone::clone)
}

/// One zone.
#[derive(Debug, Clone, PartialEq)]
pub struct Zone {
    /// Its name in tzdata, such as `America/Argentina/Buenos_Aires`.
    pub id: String,
    /// Countries it is used in, two letters each; empty when the table does not say.
    pub countries: Vec<String>,
    /// Its place: latitude and longitude in degrees.
    pub at: (f64, f64),
    /// tzdata's note, such as "most of Spain".
    pub note: String,
}

impl Zone {
    /// The city, as tzdata writes it: `Buenos Aires`.
    pub fn city(&self) -> String {
        self.id
            .rsplit('/')
            .next()
            .unwrap_or(&self.id)
            .replace('_', " ")
    }

    /// The part of the world, as tzdata writes it: `America`.
    pub fn region(&self) -> &str {
        self.id.split('/').next().unwrap_or(&self.id)
    }
}

/// `+4230+00131` or `-334452+1511225`: degrees, minutes and maybe seconds.
pub fn coordinates(s: &str) -> Option<(f64, f64)> {
    let split = s[1..].find(['+', '-'])? + 1;
    let (lat, lon) = s.split_at(split);
    let one = |p: &str, deg: usize| -> Option<f64> {
        let sign = match p.chars().next()? {
            '+' => 1.0,
            '-' => -1.0,
            _ => return None,
        };
        let d = p.get(1..)?;
        if !d.chars().all(|c| c.is_ascii_digit()) || !(d.len() == deg + 2 || d.len() == deg + 4) {
            return None;
        }
        let num = |a: usize, b: usize| d.get(a..b)?.parse::<f64>().ok();
        let mut v = num(0, deg)? + num(deg, deg + 2)? / 60.0;
        if d.len() == deg + 4 {
            v += num(deg + 2, deg + 4)? / 3600.0;
        }
        Some(sign * v)
    };
    Some((one(lat, 2)?, one(lon, 3)?))
}

/// Zones from a tzdata table: codes, coordinates, name, and maybe a note, by tabs.
pub fn parse_table(text: &str) -> Vec<Zone> {
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(|l| {
            let mut f = l.split('\t');
            let codes = f.next()?;
            let at = coordinates(f.next()?)?;
            let id = f.next()?.to_owned();
            let note = f.next().unwrap_or("").to_owned();
            let countries = codes
                .split(',')
                .filter(|c| c.len() == 2 && *c != "XX")
                .map(str::to_owned)
                .collect();
            Some(Zone {
                id,
                countries,
                at,
                note,
            })
        })
        .collect()
}

/// Every zone tzdata has here, from the best table there is.
pub fn zones() -> Vec<Zone> {
    TABLES
        .iter()
        .find_map(|t| std::fs::read_to_string(Path::new(ZONEINFO).join(t)).ok())
        .map(|t| parse_table(&t))
        .unwrap_or_default()
}

/// Country names in English, by code, from iso-codes, else tzdata's `iso3166.tab`.
pub fn country_names() -> std::collections::HashMap<String, String> {
    if let Some(v) = std::fs::read_to_string(ISO_JSON)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    {
        let list = v.get("3166-1").and_then(serde_json::Value::as_array);
        if let Some(list) = list {
            return list
                .iter()
                .filter_map(|c| {
                    let code = c.get("alpha_2")?.as_str()?;
                    let name = c.get("common_name").or_else(|| c.get("name"))?.as_str()?;
                    Some((code.to_owned(), name.to_owned()))
                })
                .collect();
        }
    }
    std::fs::read_to_string(Path::new(ZONEINFO).join("iso3166.tab")) // text-check: not for people (a file name)
        .map(|t| {
            t.lines()
                .filter(|l| !l.starts_with('#'))
                .filter_map(|l| l.split_once('\t'))
                .map(|(c, n)| (c.to_owned(), n.to_owned()))
                .collect()
        })
        .unwrap_or_default()
}

/// A country's name in the language in use, through iso-codes' own translations.
pub fn translated(name: &str) -> String {
    glib::dgettext(Some(ISO_DOMAIN), name).to_string()
}

/// The zone nearest a place, by distance on the globe; only those used in a country when the
/// table says so.
pub fn nearest(zones: &[Zone], lat: f64, lon: f64) -> Option<&Zone> {
    let rad = |d: f64| d.to_radians();
    let dist = |z: &Zone| {
        let (a, b) = (rad(lat), rad(z.at.0));
        let dl = rad(z.at.1 - lon);
        // The central angle; enough to compare.
        (a.sin() * b.sin() + a.cos() * b.cos() * dl.cos())
            .clamp(-1.0, 1.0)
            .acos()
    };
    zones.iter().min_by(|x, y| dist(x).total_cmp(&dist(y)))
}

/// The system's zone now: the link `/etc/localtime`, else `/etc/timezone`, else GLib's.
pub fn current() -> String {
    if let Some(id) = chosen() {
        return id;
    }
    if let Ok(target) = std::fs::read_link("/etc/localtime") // text-check: not for people (a path)
        && let Some(id) = target
            .to_string_lossy()
            .split_once("zoneinfo/")
            .map(|(_, id)| id.to_owned())
    {
        return id;
    }
    if let Ok(t) = std::fs::read_to_string("/etc/timezone") // text-check: not for people (a path)
        && !t.trim().is_empty()
    {
        return t.trim().to_owned();
    }
    glib::DateTime::now_local()
        .map(|n| n.timezone().identifier().to_string())
        .unwrap_or_default()
}

/// Set the system's zone to `id`, then call `then` with whether it worked: through
/// `systemd-timedated` where it runs, which asks polkit, else `koreink-start` through pkexec.
pub fn set(id: &str, then: impl FnOnce(bool) + 'static) {
    if !koreink_start::valid_zone(id) {
        then(false);
        return;
    }
    let id = id.to_owned();
    let bus = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE).ok();
    let Some(bus) = bus else {
        helper(&id, then);
        return;
    };
    let args = (id.as_str(), true).to_variant();
    bus.call(
        Some("org.freedesktop.timedate1"),
        "/org/freedesktop/timedate1",
        "org.freedesktop.timedate1",
        "SetTimezone",
        Some(&args),
        None,
        gio::DBusCallFlags::ALLOW_INTERACTIVE_AUTHORIZATION,
        -1,
        gio::Cancellable::NONE,
        move |r| match r {
            Ok(_) => {
                CHOSEN.with_borrow_mut(|c| *c = Some(id));
                then(true);
            }
            Err(e) if is_missing(&e) => helper(&id, then),
            Err(_) => then(false),
        },
    );
}

/// timedated is not on this system.
fn is_missing(e: &glib::Error) -> bool {
    matches!(
        e.kind::<gio::DBusError>(),
        Some(gio::DBusError::ServiceUnknown | gio::DBusError::NameHasNoOwner)
    ) || gio::DBusError::remote_error(e).is_some_and(|n| {
        n.ends_with("ServiceUnknown") || n.ends_with("NameHasNoOwner") // text-check: not for people (D-Bus errors)
    })
}

fn helper(id: &str, then: impl FnOnce(bool) + 'static) {
    let p = gio::Subprocess::newv(
        &[
            std::ffi::OsStr::new("pkexec"), // text-check: not for people (a program)
            std::ffi::OsStr::new(HELPER),
            std::ffi::OsStr::new("set-zone"), // text-check: not for people (a command)
            std::ffi::OsStr::new(id),
        ],
        gio::SubprocessFlags::NONE,
    );
    match p {
        Err(_) => then(false),
        Ok(p) => {
            let id = id.to_owned();
            p.wait_check_async(gio::Cancellable::NONE, move |r| {
                if r.is_ok() {
                    CHOSEN.with_borrow_mut(|c| *c = Some(id));
                }
                then(r.is_ok());
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "# comment\n\
ES\t+4024-00341\tEurope/Madrid\tSpain (mainland)\n\
ES\t+2806-01524\tAtlantic/Canary\tCanary Islands\n\
PT\t+3843-00908\tEurope/Lisbon\tPortugal (mainland)\n\
AR\t-3436-05827\tAmerica/Argentina/Buenos_Aires\tBuenos Aires (BA, CF)\n\
XX\t+211825-1575130\tPacific/Honolulu\tHawaii\n";

    #[test]
    fn tables_and_places_are_read() {
        let z = parse_table(TABLE);
        assert_eq!(z.len(), 5);
        assert_eq!(z[0].countries, vec!["ES".to_owned()]);
        assert!(z[4].countries.is_empty(), "XX is no country");
        assert_eq!(z[3].city(), "Buenos Aires");
        assert_eq!(z[3].region(), "America");
        let (lat, lon) = z[3].at;
        assert!((lat + 34.6).abs() < 0.01 && (lon + 58.45).abs() < 0.01);
        let (lat, lon) = z[4].at;
        assert!((lat - 21.3069).abs() < 0.001 && (lon + 157.858).abs() < 0.001);
        assert_eq!(coordinates("+4230"), None);
        assert_eq!(coordinates("x4230+00131"), None);
    }

    #[test]
    fn the_nearest_zone_is_chosen() {
        let z = parse_table(TABLE);
        // Porto is nearer Lisbon than Madrid.
        assert_eq!(
            nearest(&z, 41.15, -8.61).map(|z| z.id.as_str()),
            Some("Europe/Lisbon")
        );
        assert_eq!(
            nearest(&z, 28.4, -16.3).map(|z| z.id.as_str()),
            Some("Atlantic/Canary")
        );
        assert_eq!(nearest(&[], 0.0, 0.0), None);
    }
}
