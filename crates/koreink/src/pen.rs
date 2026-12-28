// SPDX-License-Identifier: MIT OR Apache-2.0
//! Pen choices and calibration (docs/06 "Test and calibrate", D94): the pressure curve, the side
//! button and the hand rule from `~/.config/koreink/pen.toml`, the pen devices seen, and the
//! position map fitted from five taps. The map is applied here, in the unrotated panel's
//! coordinates, before rotation, for every backend.

use std::collections::BTreeMap;
use std::time::Duration;

/// Largest `pen.toml` read.
pub const MAX_FILE: usize = 64 * 1024;
/// A tap further than this from the fit is asked for again (docs/06).
pub const REDO_MM: f64 = 3.0;
/// A new calibration undoes itself after this long unless it is kept with the pen (docs/06).
pub const TRIAL: Duration = Duration::from_secs(15);
/// Most pen devices remembered at once.
const MAX_DEVICES: usize = 16;

/// A point in panel pixels.
pub type Point = (f64, f64);

/// A position map: `x' = m0·x + m1·y + m2`, `y' = m3·x + m4·y + m5`, in panel pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Map(pub [f64; 6]);

impl Map {
    /// Changes nothing.
    pub const IDENTITY: Map = Map([1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);

    /// Where `p` lands.
    pub fn apply(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let [a, b, c, d, e, f] = self.0;
        (a * x + b * y + c, d * x + e * y + f)
    }

    /// True for a map a pen could need: finite, keeps its orientation, scales each way by 0.5 to
    /// 2 and turns little. Anything else is a broken file or a bad fit, and is not used.
    pub fn is_sane(&self) -> bool {
        let [a, b, _, d, e, _] = self.0;
        let det = a * e - b * d;
        let sx = a.hypot(d);
        let sy = b.hypot(e);
        self.0.iter().all(|v| v.is_finite())
            && det > 0.25
            && (0.5..=2.0).contains(&sx)
            && (0.5..=2.0).contains(&sy)
            // Under about 20 degrees of turn.
            && d.abs() < 0.35 * sx
            && b.abs() < 0.35 * sy
    }

    /// The least-squares affine map taking each `from` point to its `to` point, or `None` when
    /// the points do not fix one (fewer than three, or all in a line).
    pub fn fit(pairs: &[(Point, Point)]) -> Option<Map> {
        if pairs.len() < 3 {
            return None;
        }
        // Normal equations: (Σ v vᵀ) m = Σ v t, with v = (x, y, 1), once for x' and once for y'.
        let mut a = [[0.0f64; 3]; 3];
        let mut bx = [0.0f64; 3];
        let mut by = [0.0f64; 3];
        for &((x, y), (tx, ty)) in pairs {
            let v = [x, y, 1.0];
            for (row, vi) in a.iter_mut().zip(v) {
                for (cell, vj) in row.iter_mut().zip(v) {
                    *cell += vi * vj;
                }
            }
            for ((sx, sy), vi) in bx.iter_mut().zip(by.iter_mut()).zip(v) {
                *sx += vi * tx;
                *sy += vi * ty;
            }
        }
        let [p, q, r] = solve3(a, bx)?;
        let [s, t, u] = solve3(a, by)?;
        let m = Map([p, q, r, s, t, u]);
        m.0.iter().all(|v| v.is_finite()).then_some(m)
    }
}

/// `a·m = b` by Cramer's rule, or `None` when `a` is (nearly) singular.
fn solve3(a: [[f64; 3]; 3], b: [f64; 3]) -> Option<[f64; 3]> {
    let det = |m: [[f64; 3]; 3]| {
        let [[a, b, c], [d, e, f], [g, h, i]] = m;
        a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g)
    };
    let d = det(a);
    let scale = a.iter().flatten().fold(0.0f64, |m, v| m.max(v.abs()));
    if !d.is_finite() || d.abs() <= 1e-12 * scale.powi(3).max(1.0) {
        return None;
    }
    let mut out = [0.0; 3];
    for (k, slot) in out.iter_mut().enumerate() {
        let mut m = a;
        for (row, bi) in m.iter_mut().zip(b) {
            if let Some(cell) = row.get_mut(k) {
                *cell = bi;
            }
        }
        *slot = det(m) / d;
    }
    Some(out)
}

/// What five taps came to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// The map from where the pen reported to where it should have.
    pub map: Map,
    /// Average distance from tap to cross, in millimetres, before and after the map.
    pub before_mm: f64,
    pub after_mm: f64,
    /// The tap to ask for again: the worst one, if it is more than [`REDO_MM`] from the fit.
    pub redo: Option<usize>,
}

/// Fit taps (`raw`, where the pen reported) to crosses (`aim`), both in panel pixels.
pub fn fit(raw: &[(f64, f64)], aim: &[(f64, f64)], px_per_mm: f64) -> Option<Fit> {
    if raw.len() != aim.len() || px_per_mm <= 0.0 {
        return None;
    }
    let pairs: Vec<_> = raw.iter().copied().zip(aim.iter().copied()).collect();
    let map = Map::fit(&pairs)?;
    let dist = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).hypot(a.1 - b.1) / px_per_mm;
    let n = pairs.len() as f64;
    let before_mm = pairs.iter().map(|&(r, t)| dist(r, t)).sum::<f64>() / n;
    let after: Vec<f64> = pairs.iter().map(|&(r, t)| dist(map.apply(r), t)).collect();
    let after_mm = after.iter().sum::<f64>() / n;
    // A bad tap pulls the whole fit towards it, so the tap to ask for again is the one without
    // which the other taps agree best with each other.
    let redo = after
        .iter()
        .any(|e| *e > REDO_MM)
        .then(|| {
            (0..pairs.len())
                .map(|i| {
                    let rest: Vec<_> = pairs
                        .iter()
                        .enumerate()
                        .filter(|(j, _)| *j != i)
                        .map(|(_, p)| *p)
                        .collect();
                    let spread = Map::fit(&rest).map_or(f64::INFINITY, |m| {
                        rest.iter().map(|&(r, t)| dist(m.apply(r), t)).sum::<f64>()
                    });
                    (i, spread)
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| i)
        })
        .flatten();
    let redo = redo.or_else(|| (!map.is_sane()).then_some(0));
    Some(Fit {
        map,
        before_mm,
        after_mm,
        redo,
    })
}

/// How hard a press must be (docs/06 "Pressure"): a curve on pressure before apps get it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Pressure {
    /// A light touch counts for more.
    Soft,
    /// Unchanged.
    #[default]
    Normal,
    /// It takes a firmer press.
    Firm,
}

impl Pressure {
    /// The curve applied to `p` (0 to 1).
    pub fn apply(self, p: f64) -> f64 {
        let p = if p.is_finite() {
            p.clamp(0.0, 1.0)
        } else {
            0.0
        };
        match self {
            Pressure::Soft => p.powf(0.6),
            Pressure::Normal => p,
            Pressure::Firm => p.powf(1.6),
        }
    }

    /// The word in `pen.toml` and the state.
    pub fn key(self) -> &'static str {
        match self {
            Pressure::Soft => "soft",
            Pressure::Normal => "normal",
            Pressure::Firm => "firm",
        }
    }

    fn from_key(s: &str) -> Option<Pressure> {
        match s {
            "soft" => Some(Pressure::Soft),
            "normal" => Some(Pressure::Normal),
            "firm" => Some(Pressure::Firm),
            _ => None,
        }
    }
}

/// What the pen's side button does (docs/06 "Side button").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SideButton {
    /// While held, the pen is an eraser.
    #[default]
    Erase,
    /// Apps get the lower stylus button, which toolkits treat as a right click.
    RightClick,
    /// Apps get nothing.
    Nothing,
}

impl SideButton {
    /// The word in `pen.toml` and the state.
    pub fn key(self) -> &'static str {
        match self {
            SideButton::Erase => "erase",
            SideButton::RightClick => "right-click",
            SideButton::Nothing => "nothing",
        }
    }

    fn from_key(s: &str) -> Option<SideButton> {
        match s {
            "erase" => Some(SideButton::Erase),
            "right-click" => Some(SideButton::RightClick),
            "nothing" => Some(SideButton::Nothing),
            _ => None,
        }
    }
}

/// The person's pen choices, from `pen.toml`. Anything missing or broken keeps its default.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub pressure: Pressure,
    pub side_button: SideButton,
    /// Touches are ignored while the pen is near (docs/06 "Palm rejection").
    pub ignore_hand: bool,
    /// Saved calibrations, by [`device_key`].
    pub maps: BTreeMap<String, Map>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            pressure: Pressure::Normal,
            side_button: SideButton::Erase,
            ignore_hand: true,
            maps: BTreeMap::new(),
        }
    }
}

impl Settings {
    /// Read `pen.toml`:
    ///
    /// ```toml
    /// pressure = "soft"          # soft, normal or firm
    /// side_button = "erase"      # erase, right-click or nothing
    /// ignore_hand = true
    /// [calibration."2d1f:0095:Pen"]
    /// matrix = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0]
    /// ```
    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        let Ok(doc) = text.parse::<toml_edit::DocumentMut>() else {
            return s;
        };
        if let Some(p) = doc
            .get("pressure")
            .and_then(|v| v.as_str())
            .and_then(Pressure::from_key)
        {
            s.pressure = p;
        }
        if let Some(b) = doc
            .get("side_button")
            .and_then(|v| v.as_str())
            .and_then(SideButton::from_key)
        {
            s.side_button = b;
        }
        if let Some(b) = doc.get("ignore_hand").and_then(|v| v.as_bool()) {
            s.ignore_hand = b;
        }
        if let Some(t) = doc.get("calibration").and_then(|v| v.as_table_like()) {
            for (key, item) in t.iter().take(MAX_DEVICES) {
                let Some(arr) = item
                    .as_table_like()
                    .and_then(|d| d.get("matrix"))
                    .and_then(|m| m.as_array())
                else {
                    continue;
                };
                let nums: Vec<f64> = arr
                    .iter()
                    .filter_map(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
                    .collect();
                if let Ok(m) = <[f64; 6]>::try_from(nums.as_slice()) {
                    let map = Map(m);
                    if map.is_sane() {
                        s.maps.insert(key.to_owned(), map);
                    }
                }
            }
        }
        s
    }
}

/// The name a pen's calibration is saved under: vendor, product and name (docs/06).
pub fn device_key(usb_id: Option<(u32, u32)>, name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).take(128).collect();
    match usb_id {
        // text-check: not for people (a file key)
        Some((v, p)) => format!("{v:04x}:{p:04x}:{name}"),
        // text-check: not for people (a file key)
        None => format!("-:-:{name}"),
    }
}

/// A pen device libinput reported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub name: String,
    /// Built into the screen, so it can be calibrated (docs/06).
    pub built_in: bool,
}

/// A calibration being tried.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trial {
    pub map: Map,
    /// When it undoes itself.
    pub until: Duration,
}

/// Pens seen, the choices, and calibration in progress.
#[derive(Clone, Debug, Default)]
pub struct Pens {
    /// By [`device_key`].
    pub devices: BTreeMap<String, Device>,
    pub settings: Settings,
    /// Taps for a calibration are being collected: positions pass unmapped.
    pub capture: bool,
    /// A new calibration being tried, by device key.
    pub trial: Option<(String, Trial)>,
    /// The device whose tip last touched, while collecting taps.
    pub last_tip: Option<String>,
}

impl Pens {
    /// Remember a pen device. False when there are already too many.
    pub fn add(&mut self, key: String, device: Device) -> bool {
        if self.devices.len() >= MAX_DEVICES && !self.devices.contains_key(&key) {
            return false;
        }
        self.devices.insert(key, device);
        true
    }

    /// The map for pen `key` now.
    pub fn map_for(&self, key: &str) -> Map {
        if self.capture {
            return Map::IDENTITY;
        }
        if let Some((k, t)) = &self.trial
            && k == key
        {
            return t.map;
        }
        self.settings
            .maps
            .get(key)
            .copied()
            .unwrap_or(Map::IDENTITY)
    }

    /// When the trial ends.
    pub fn deadline(&self) -> Option<Duration> {
        self.trial.as_ref().map(|(_, t)| t.until)
    }

    /// End the trial if its time is up. True when it ended.
    pub fn tick(&mut self, now: Duration) -> bool {
        if self.deadline().is_some_and(|d| now >= d) {
            self.trial = None;
            return true;
        }
        false
    }

    /// Start collecting taps.
    pub fn start(&mut self) {
        self.capture = true;
        self.trial = None;
        self.last_tip = None;
    }

    /// Stop collecting taps and drop any trial.
    pub fn cancel(&mut self) {
        self.capture = false;
        self.trial = None;
        self.last_tip = None;
    }

    /// New choices from the file; a trial ends, kept or not, and so does collecting.
    pub fn reload(&mut self, settings: Settings) {
        self.settings = settings;
        self.cancel();
    }

    /// Try `map` for pen `key` until `now` + [`TRIAL`].
    pub fn try_map(&mut self, key: String, map: Map, now: Duration) {
        self.capture = false;
        self.trial = Some((
            key,
            Trial {
                map,
                until: now + TRIAL,
            },
        ));
    }
}

/// True when a device's kernel properties (sysfs `properties`, a hex bitmap) mark it as built into
/// the screen (`INPUT_PROP_DIRECT`), as libinput reads it when libwacom does not know the device.
pub fn direct_from_properties(text: &str) -> bool {
    const INPUT_PROP_DIRECT: u64 = 1 << 1;
    text.split_whitespace()
        .last()
        .and_then(|w| u64::from_str_radix(w, 16).ok())
        .is_some_and(|bits| bits & INPUT_PROP_DIRECT != 0)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    const PX_PER_MM: f64 = 300.0 / 25.4;

    fn close(a: (f64, f64), b: (f64, f64), tol: f64) -> bool {
        (a.0 - b.0).hypot(a.1 - b.1) <= tol
    }

    /// The five crosses of a 1264×1680 panel.
    fn crosses() -> Vec<(f64, f64)> {
        vec![
            (120.0, 120.0),
            (1144.0, 120.0),
            (1144.0, 1560.0),
            (120.0, 1560.0),
            (632.0, 840.0),
        ]
    }

    /// A pen that reports shifted, scaled and slightly turned positions.
    fn skewed(p: (f64, f64)) -> (f64, f64) {
        let (s, c) = 0.02f64.sin_cos();
        let (x, y) = (p.0 * 1.03, p.1 * 0.98);
        (c * x - s * y + 14.0, s * x + c * y - 9.0)
    }

    #[test]
    fn fit_undoes_a_shifted_scaled_turned_pen() {
        let aim = crosses();
        let raw: Vec<_> = aim.iter().map(|&p| skewed(p)).collect();
        let f = fit(&raw, &aim, PX_PER_MM).unwrap();
        assert!(f.redo.is_none());
        assert!(f.before_mm > 1.0);
        assert!(f.after_mm < 0.01);
        // Anywhere on the panel, not only at the crosses, within 0.5 mm.
        for x in [0.0, 300.0, 900.0, 1263.0] {
            for y in [0.0, 700.0, 1679.0] {
                assert!(close(f.map.apply(skewed((x, y))), (x, y), 0.5 * PX_PER_MM));
            }
        }
        assert!(f.map.is_sane());
    }

    #[test]
    fn a_bad_tap_is_asked_for_again() {
        let aim = crosses();
        let mut raw: Vec<_> = aim.iter().map(|&p| skewed(p)).collect();
        raw[2].0 += 200.0;
        let f = fit(&raw, &aim, PX_PER_MM).unwrap();
        assert_eq!(f.redo, Some(2));
    }

    #[test]
    fn taps_in_a_line_fit_nothing() {
        let pts = [(0.0, 0.0), (1.0, 1.0), (2.0, 2.0), (3.0, 3.0), (4.0, 4.0)];
        assert!(fit(&pts, &pts, PX_PER_MM).is_none());
        assert!(fit(&pts[..2], &pts[..2], PX_PER_MM).is_none());
    }

    #[test]
    fn random_taps_give_no_usable_map() {
        // Taps nowhere near the crosses: either refused or asked for again, never kept as is.
        let aim = crosses();
        let raw = vec![
            (900.0, 30.0),
            (40.0, 1500.0),
            (600.0, 600.0),
            (1200.0, 1600.0),
            (10.0, 10.0),
        ];
        match fit(&raw, &aim, PX_PER_MM) {
            None => {}
            Some(f) => assert!(f.redo.is_some()),
        }
    }

    #[test]
    fn pressure_curves() {
        assert_eq!(Pressure::Normal.apply(0.3), 0.3);
        assert!(Pressure::Soft.apply(0.3) > 0.3);
        assert!(Pressure::Firm.apply(0.3) < 0.3);
        for p in [Pressure::Soft, Pressure::Normal, Pressure::Firm] {
            assert_eq!(p.apply(0.0), 0.0);
            assert_eq!(p.apply(1.0), 1.0);
            assert_eq!(p.apply(f64::NAN), 0.0);
            assert_eq!(p.apply(7.0), 1.0);
        }
    }

    #[test]
    fn settings_file() {
        let s = Settings::parse(
            "pressure = \"firm\"\nside_button = \"nothing\"\nignore_hand = false\n\
             [calibration.\"2d1f:0095:Pen\"]\nmatrix = [1.01, 0.0, 3, 0.0, 0.99, -2.5]\n\
             [calibration.\"bad\"]\nmatrix = [0, 0, 0, 0, 0, 0]\n",
        );
        assert_eq!(s.pressure, Pressure::Firm);
        assert_eq!(s.side_button, SideButton::Nothing);
        assert!(!s.ignore_hand);
        assert_eq!(
            s.maps.get("2d1f:0095:Pen"),
            Some(&Map([1.01, 0.0, 3.0, 0.0, 0.99, -2.5]))
        );
        assert!(!s.maps.contains_key("bad"));
        assert_eq!(Settings::parse("not toml ["), Settings::default());
        assert_eq!(Settings::parse("pressure = 5"), Settings::default());
    }

    #[test]
    fn trial_undoes_itself() {
        let mut p = Pens::default();
        let m = Map([1.0, 0.0, 5.0, 0.0, 1.0, 5.0]);
        p.start();
        assert_eq!(p.map_for("a"), Map::IDENTITY);
        p.try_map("a".into(), m, Duration::from_secs(10));
        assert_eq!(p.map_for("a"), m);
        assert_eq!(p.map_for("b"), Map::IDENTITY);
        assert!(!p.tick(Duration::from_secs(24)));
        assert!(p.tick(Duration::from_secs(25)));
        assert_eq!(p.map_for("a"), Map::IDENTITY);
    }

    #[test]
    fn keys_and_properties() {
        assert_eq!(device_key(Some((0x2d1f, 0x95)), "Pen"), "2d1f:0095:Pen");
        assert_eq!(device_key(None, "A\nB"), "-:-:AB");
        assert!(direct_from_properties("2\n"));
        assert!(direct_from_properties("0 3"));
        assert!(!direct_from_properties("1"));
        assert!(!direct_from_properties(""));
    }
}
