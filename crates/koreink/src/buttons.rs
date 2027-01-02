// SPDX-License-Identifier: MIT OR Apache-2.0
//! Page turn buttons (docs/04 "Page turn buttons").
//!
//! Built-in buttons, page turners and volume keys are all key presses. A press from a known page
//! button becomes `KEY_PAGEDOWN` (next) or `KEY_PAGEUP` (previous) for the app, decided by where
//! the button sits for the person now. Everything here is pure: the compositor gives presses and
//! the time, and sends the keys this module answers with.
//!
//! How a button gets its meaning, first match wins:
//! 1. What the person chose: `~/.config/koreink/buttons.toml` ([`Chosen`]).
//! 2. A data file for the input device: `/usr/share/koreink/buttons/*.toml` ([`DataFile`]). It
//!    also gives each button's place, so the rule can follow the rotation.
//! 3. The standard keys, if the device already sends them.

use std::collections::HashMap;
use std::time::Duration;

use crate::rotation::Rotation;

/// Linux `KEY_PAGEUP`.
pub const KEY_PAGEUP: u32 = 104;
/// Linux `KEY_PAGEDOWN`.
pub const KEY_PAGEDOWN: u32 = 109;
/// A button held this long is stuck and ignored until it is released (docs/04).
pub const STUCK: Duration = Duration::from_secs(30);
/// Holding repeats only after this long.
pub const HOLD_DELAY: Duration = Duration::from_millis(600);
/// Largest data or settings file read, in bytes.
pub const MAX_FILE: usize = 64 * 1024;

/// Next or previous page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Next,
    Previous,
}

impl Page {
    /// The key the app gets.
    pub fn key(self) -> u32 {
        match self {
            Page::Next => KEY_PAGEDOWN,
            Page::Previous => KEY_PAGEUP,
        }
    }

    fn other(self) -> Page {
        match self {
            Page::Next => Page::Previous,
            Page::Previous => Page::Next,
        }
    }
}

/// An edge of the device held upright.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

/// Where a button sits on the device held upright: an edge, and how far along it (0 is the top or
/// left end, 1 the bottom or right end).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub edge: Edge,
    pub at: f64,
}

impl Place {
    /// The place on a unit square, upright.
    fn point(self) -> (f64, f64) {
        match self.edge {
            Edge::Left => (0.0, self.at),
            Edge::Right => (1.0, self.at),
            Edge::Top => (self.at, 0.0),
            Edge::Bottom => (self.at, 1.0),
        }
    }

    /// Where the person sees it with the picture turned by `r`.
    fn seen(self, r: Rotation) -> (f64, f64) {
        r.to_logical(self.point(), (1.0, 1.0))
    }
}

/// One button from a data file.
#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    /// Kernel name of the input device.
    pub device: String,
    /// Linux key code it sends.
    pub code: u32,
    pub place: Place,
}

/// A data file describing a device's buttons.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DataFile {
    /// Only for this device tree `compatible`, when set.
    pub compatible: Option<String>,
    pub buttons: Vec<Button>,
}

/// Why a data file was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileError {
    pub key: String,
}

fn bad(key: &str) -> FileError {
    FileError {
        key: key.to_owned(),
    }
}

impl DataFile {
    /// Read a data file:
    ///
    /// ```toml
    /// compatible = "vendor,board"   # optional
    /// [[button]]
    /// device = "gpio-keys"
    /// code = 109
    /// edge = "right"
    /// at = 0.6
    /// ```
    pub fn parse(text: &str) -> Result<DataFile, FileError> {
        if text.len() > MAX_FILE {
            return Err(bad(""));
        }
        let doc = text
            .parse::<toml_edit::DocumentMut>()
            .map_err(|_| bad(""))?;
        let mut file = DataFile::default();
        for (key, item) in doc.iter() {
            match key {
                "compatible" => {
                    file.compatible = Some(item.as_str().ok_or_else(|| bad(key))?.to_owned());
                }
                "button" => {
                    let list = item.as_array_of_tables().ok_or_else(|| bad(key))?;
                    for b in list {
                        file.buttons.push(button(b)?);
                    }
                }
                _ => return Err(bad(key)),
            }
        }
        if file.buttons.is_empty() || file.buttons.len() > 16 {
            return Err(bad("button"));
        }
        Ok(file)
    }

    /// Whether the file is for this device.
    pub fn applies(&self, compatible: &[String]) -> bool {
        self.compatible
            .as_ref()
            .is_none_or(|c| compatible.iter().any(|d| d == c))
    }
}

fn button(t: &toml_edit::Table) -> Result<Button, FileError> {
    let text = |k: &str| t.get(k).and_then(|v| v.as_str()).ok_or_else(|| bad(k));
    let device = text("device")?.to_owned();
    if device.is_empty() || device.len() > 255 {
        return Err(bad("device"));
    }
    let code = t
        .get("code")
        .and_then(|v| v.as_integer())
        .and_then(|c| u32::try_from(c).ok())
        .filter(|c| (1..0x300).contains(c))
        .ok_or_else(|| bad("code"))?;
    let edge = match text("edge")? {
        "left" => Edge::Left,
        "right" => Edge::Right,
        "top" => Edge::Top,
        "bottom" => Edge::Bottom,
        _ => return Err(bad("edge")),
    };
    let at = t
        .get("at")
        .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
        .filter(|a| (0.0..=1.0).contains(a))
        .ok_or_else(|| bad("at"))?;
    Ok(Button {
        device,
        code,
        place: Place { edge, at },
    })
}

/// Buttons the person chose for one device, by pressing them (docs/04 "Set up by pressing").
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ChosenDevice {
    pub next: Option<u32>,
    pub previous: Option<u32>,
    /// "Reverse the buttons", separate for each device.
    pub reverse: bool,
}

/// `~/.config/koreink/buttons.toml`: choices for each device, remembered by name.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Chosen {
    /// "Follow how I hold it". On at first.
    pub follow: bool,
    pub devices: HashMap<String, ChosenDevice>,
    /// Power and Page Down together take no screenshot. Off at first, so Power and Page Down
    /// take one, as on Android.
    pub power_screenshot_off: bool,
}

impl Chosen {
    /// The settings before anything was chosen.
    pub fn standard() -> Chosen {
        Chosen {
            follow: true,
            devices: HashMap::new(),
            power_screenshot_off: false,
        }
    }

    /// Read the settings file. Parts not understood are left out.
    ///
    /// ```toml
    /// follow = true
    /// power_screenshot = true
    /// [device."Some Page Turner"]
    /// next = 109
    /// previous = 104
    /// reverse = false
    /// ```
    pub fn parse(text: &str) -> Chosen {
        let mut chosen = Chosen::standard();
        if text.len() > MAX_FILE {
            return chosen;
        }
        let Ok(doc) = text.parse::<toml_edit::DocumentMut>() else {
            return chosen;
        };
        if let Some(f) = doc.get("follow").and_then(|v| v.as_bool()) {
            chosen.follow = f;
        }
        if let Some(f) = doc.get("power_screenshot").and_then(|v| v.as_bool()) {
            chosen.power_screenshot_off = !f;
        }
        let Some(devices) = doc.get("device").and_then(|d| d.as_table_like()) else {
            return chosen;
        };
        for (name, t) in devices.iter() {
            let Some(t) = t.as_table_like() else { continue };
            let code = |k: &str| {
                t.get(k)
                    .and_then(|v| v.as_integer())
                    .and_then(|c| u32::try_from(c).ok())
                    .filter(|c| (1..0x300).contains(c))
            };
            chosen.devices.insert(
                name.to_owned(),
                ChosenDevice {
                    next: code("next"),
                    previous: code("previous"),
                    reverse: t.get("reverse").and_then(|v| v.as_bool()).unwrap_or(false),
                },
            );
        }
        chosen
    }
}

/// One of the device's own buttons, for the picture in Settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    pub edge: Edge,
    pub at: f64,
    /// Where it is seen on a unit square, with the picture turned 0, 90, 180 and 270 degrees.
    pub seen: [(f64, f64); 4],
    /// Whether it turns to the next page then.
    pub next: [bool; 4],
}

/// What the compositor tells [`Buttons`] about the moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Situation {
    /// How the picture is turned.
    pub rotation: Rotation,
    /// A right-to-left book is open.
    pub rtl: bool,
}

/// What a key press means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meaning {
    /// Not a page button: the key goes on unchanged.
    Other,
    /// A page button.
    Page(Page),
    /// A device that already sends this page key. It is left alone.
    Already(Page),
}

/// All page buttons known for this device, and the person's choices.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Buttons {
    built_in: Vec<Button>,
    chosen: Chosen,
}

impl Buttons {
    /// Power and Page Down together take a screenshot.
    pub fn power_screenshot(&self) -> bool {
        !self.chosen.power_screenshot_off
    }

    /// The button that turns to the next page with the device upright and a left-to-right book:
    /// Page Down, whatever the picture's turn, so the chord stays on the same button.
    pub fn is_page_down(&self, device: &str, code: u32) -> bool {
        let upright = Situation {
            rotation: crate::rotation::Rotation::R0,
            rtl: false,
        };
        matches!(
            self.meaning(device, code, upright),
            Meaning::Page(Page::Next) | Meaning::Already(Page::Next)
        )
    }

    /// The buttons in the data files that apply here, and the person's choices.
    pub fn new(files: &[DataFile], compatible: &[String], chosen: Chosen) -> Buttons {
        let built_in = files
            .iter()
            .filter(|f| f.applies(compatible))
            .flat_map(|f| f.buttons.iter().cloned())
            .collect();
        Buttons { built_in, chosen }
    }

    /// The input devices that have page buttons of their own, by name, without repeats.
    pub fn built_in_devices(&self) -> Vec<String> {
        let mut out: Vec<String> = self.built_in.iter().map(|b| b.device.clone()).collect();
        out.sort();
        out.dedup();
        out
    }

    /// The device's own buttons for the picture in Settings: each place once, where it is seen
    /// and what it does with the picture turned 0, 90, 180 and 270 degrees, as chosen now.
    pub fn preview(&self) -> Vec<Preview> {
        let turns = [Rotation::R0, Rotation::R90, Rotation::R180, Rotation::R270];
        let mut out: Vec<Preview> = Vec::new();
        for b in &self.built_in {
            if out
                .iter()
                .any(|p| p.edge == b.place.edge && same(p.at, b.place.at))
            {
                continue;
            }
            let reverse = self
                .chosen
                .devices
                .get(&b.device)
                .is_some_and(|c| c.reverse);
            let seen = turns.map(|r| b.place.seen(r));
            let next = turns.map(|r| {
                let p = self.by_place(
                    b,
                    Situation {
                        rotation: r,
                        rtl: false,
                    },
                );
                (if reverse { p.other() } else { p }) == Page::Next
            });
            out.push(Preview {
                edge: b.place.edge,
                at: b.place.at,
                seen,
                next,
            });
        }
        out
    }

    /// What the person chose.
    pub fn chosen(&self) -> &Chosen {
        &self.chosen
    }

    /// Whether the device has page buttons of its own (Settings shows the page then).
    pub fn has_built_in(&self) -> bool {
        !self.built_in.is_empty()
    }

    /// What a press of `code` on input device `device` means now.
    pub fn meaning(&self, device: &str, code: u32, now: Situation) -> Meaning {
        if let Some(c) = self.chosen.devices.get(device) {
            let page = if c.next == Some(code) {
                Some(Page::Next)
            } else if c.previous == Some(code) {
                Some(Page::Previous)
            } else {
                None
            };
            if let Some(p) = page {
                // A remote does not follow the screen; its own setting reverses it.
                let p = if c.reverse { p.other() } else { p };
                return Meaning::Page(self.chosen_by_place(device, code, now, p));
            }
        }
        if let Some(b) = self
            .built_in
            .iter()
            .find(|b| b.device == device && b.code == code)
        {
            let p = self.by_place(b, now);
            let reverse = self.chosen.devices.get(device).is_some_and(|c| c.reverse);
            return Meaning::Page(if reverse { p.other() } else { p });
        }
        match code {
            KEY_PAGEDOWN => Meaning::Already(Page::Next),
            KEY_PAGEUP => Meaning::Already(Page::Previous),
            _ => Meaning::Other,
        }
    }

    /// For a button that was set up by pressing: if the data file knows its place, the place rule
    /// applies, set up upright. Otherwise what was chosen.
    fn chosen_by_place(&self, device: &str, code: u32, now: Situation, chosen: Page) -> Page {
        match self
            .built_in
            .iter()
            .find(|b| b.device == device && b.code == code)
        {
            Some(b) => {
                let upright = self.by_place(
                    b,
                    Situation {
                        rotation: Rotation::R0,
                        rtl: false,
                    },
                );
                let turned = self.by_place(b, now);
                if upright == chosen {
                    turned
                } else {
                    turned.other()
                }
            }
            None => chosen,
        }
    }

    /// The place rule (docs/04): stacked, the lower one is next; side by side, the right one
    /// (the left one in a right-to-left book). Pairs are found on each edge; two single buttons on
    /// different edges are a pair too; a button alone is always next.
    fn by_place(&self, b: &Button, now: Situation) -> Page {
        let rotation = if self.chosen.follow {
            now.rotation
        } else {
            Rotation::R0
        };
        // Entries at the same place are one physical button sending different codes.
        let places = |edge: Edge| -> Vec<Place> {
            let mut out: Vec<Place> = Vec::new();
            for o in self
                .built_in
                .iter()
                .filter(|o| o.device == b.device && o.place.edge == edge)
            {
                if !out.iter().any(|p| same(p.at, o.place.at)) {
                    out.push(o.place);
                }
            }
            out
        };
        let mine = places(b.place.edge);
        let partner = if mine.len() >= 2 {
            // The nearest other button on this edge.
            mine.into_iter()
                .filter(|p| !same(p.at, b.place.at))
                .min_by(|x, y| {
                    (x.at - b.place.at)
                        .abs()
                        .total_cmp(&(y.at - b.place.at).abs())
                })
        } else {
            // Two buttons alone on their edges are a pair too.
            let singles: Vec<Place> = [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom]
                .into_iter()
                .map(places)
                .filter(|p| p.len() == 1)
                .flatten()
                .collect();
            if singles.len() == 2 {
                singles.into_iter().find(|p| p.edge != b.place.edge)
            } else {
                None
            }
        };
        let Some(partner) = partner else {
            return Page::Next;
        };
        let me = b.place.seen(rotation);
        let them = partner.seen(rotation);
        let (dx, dy) = (me.0 - them.0, me.1 - them.1);
        if dy.abs() > dx.abs() {
            if dy > 0.0 { Page::Next } else { Page::Previous }
        } else {
            let right = dx > 0.0;
            if right != now.rtl {
                Page::Next
            } else {
                Page::Previous
            }
        }
    }
}

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// What to send.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Send {
    /// Press and release this key once.
    Tap(u32),
}

/// One held page button.
#[derive(Clone, Debug, PartialEq)]
struct Held {
    device: String,
    code: u32,
    page: Page,
    since: Duration,
    /// A refresh finished since the last page was sent.
    refreshed: bool,
    stuck: bool,
}

/// Presses and holds of page buttons. One press, one page, sent at once; holding repeats no
/// faster than the screen finishes (docs/04 "Behavior").
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Presses {
    held: Vec<Held>,
}

impl Presses {
    /// A page button went down.
    pub fn press(&mut self, now: Duration, device: &str, code: u32, page: Page) -> Vec<Send> {
        self.held
            .retain(|h| !(h.device == device && h.code == code));
        self.held.push(Held {
            device: device.to_owned(),
            code,
            page,
            since: now,
            refreshed: false,
            stuck: false,
        });
        vec![Send::Tap(page.key())]
    }

    /// A button came up. Returns whether it was a held page button (so its release is not sent).
    pub fn release(&mut self, device: &str, code: u32) -> bool {
        let before = self.held.len();
        self.held
            .retain(|h| !(h.device == device && h.code == code));
        self.held.len() != before
    }

    /// Whether any page button is down. The rotation rule waits until none is.
    pub fn any_held(&self) -> bool {
        !self.held.is_empty()
    }

    /// The meaning a held button had when it went down.
    pub fn held_page(&self, device: &str, code: u32) -> Option<Page> {
        self.held
            .iter()
            .find(|h| h.device == device && h.code == code)
            .map(|h| h.page)
    }

    /// A refresh finished: held buttons may turn one more page.
    pub fn refreshed(&mut self, now: Duration) -> Vec<Send> {
        let mut out = Vec::new();
        for h in &mut self.held {
            if h.stuck {
                continue;
            }
            if now.saturating_sub(h.since) >= STUCK {
                h.stuck = true;
                continue;
            }
            if now.saturating_sub(h.since) >= HOLD_DELAY {
                out.push(Send::Tap(h.page.key()));
            } else {
                h.refreshed = true;
            }
        }
        out
    }

    /// When [`Presses::tick`] has something to do.
    pub fn deadline(&self) -> Option<Duration> {
        self.held
            .iter()
            .filter(|h| h.refreshed && !h.stuck)
            .map(|h| h.since + HOLD_DELAY)
            .min()
    }

    /// Time passed: a hold whose refresh finished before the hold delay repeats now.
    pub fn tick(&mut self, now: Duration) -> Vec<Send> {
        let mut out = Vec::new();
        for h in &mut self.held {
            if h.refreshed && !h.stuck && now.saturating_sub(h.since) >= HOLD_DELAY {
                h.refreshed = false;
                out.push(Send::Tap(h.page.key()));
            }
        }
        out
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;

    fn upright() -> Situation {
        Situation {
            rotation: Rotation::R0,
            rtl: false,
        }
    }

    fn turned(deg: u32) -> Situation {
        Situation {
            rotation: Rotation::from_degrees(deg).unwrap(),
            rtl: false,
        }
    }

    /// Two buttons stacked on the right edge, as in the example in docs/04.
    fn right_pair() -> Buttons {
        let file = DataFile::parse(
            "[[button]]\ndevice = \"keys\"\ncode = 1\nedge = \"right\"\nat = 0.4\n\
             [[button]]\ndevice = \"keys\"\ncode = 2\nedge = \"right\"\nat = 0.6\n",
        )
        .unwrap();
        Buttons::new(&[file], &[], Chosen::standard())
    }

    const UPPER: u32 = 1;
    const LOWER: u32 = 2;

    #[test]
    fn the_preview_agrees_with_the_buttons() {
        let b = right_pair();
        let preview = b.preview();
        assert_eq!(preview.len(), 2);
        for (i, deg) in [0, 90, 180, 270].into_iter().enumerate() {
            for p in &preview {
                let code = if same(p.at, 0.4) { UPPER } else { LOWER };
                assert_eq!(
                    p.next[i],
                    page(&b, code, turned(deg)) == Page::Next,
                    "{deg} {code}"
                );
            }
        }
        // Upright, the lower one is next and seen on the right edge.
        let lower = preview.iter().find(|p| same(p.at, 0.6)).unwrap();
        assert!(lower.next[0]);
        assert!(same(lower.seen[0].0, 1.0));
    }

    fn page(b: &Buttons, code: u32, s: Situation) -> Page {
        match b.meaning("keys", code, s) {
            Meaning::Page(p) => p,
            Meaning::Other | Meaning::Already(_) => panic!("not a page button"),
        }
    }

    #[test]
    fn the_rule_follows_the_rotation_as_in_the_example() {
        let b = right_pair();
        // Upright: the lower one is next.
        assert_eq!(page(&b, LOWER, upright()), Page::Next);
        assert_eq!(page(&b, UPPER, upright()), Page::Previous);
        // The device turned a quarter clockwise (the picture a quarter the other way, 270): the
        // buttons are at the bottom, and the upper one is on the right.
        assert_eq!(page(&b, UPPER, turned(270)), Page::Next);
        assert_eq!(page(&b, LOWER, turned(270)), Page::Previous);
        // A quarter the other way: the lower one is on the right and stays next.
        assert_eq!(page(&b, LOWER, turned(90)), Page::Next);
        assert_eq!(page(&b, UPPER, turned(90)), Page::Previous);
        // Upside down they change places.
        assert_eq!(page(&b, UPPER, turned(180)), Page::Next);
        assert_eq!(page(&b, LOWER, turned(180)), Page::Previous);
    }

    #[test]
    fn right_to_left_books_swap_only_side_by_side_buttons() {
        let b = right_pair();
        let rtl = |deg| Situation {
            rotation: Rotation::from_degrees(deg).unwrap(),
            rtl: true,
        };
        // Stacked: unchanged.
        assert_eq!(page(&b, LOWER, rtl(0)), Page::Next);
        // Side by side (lower on the right at 90): the left one is next.
        assert_eq!(page(&b, UPPER, rtl(90)), Page::Next);
        assert_eq!(page(&b, LOWER, rtl(90)), Page::Previous);
    }

    #[test]
    fn reverse_stays_reversed_in_every_rotation() {
        let mut chosen = Chosen::standard();
        chosen.devices.insert(
            "keys".into(),
            ChosenDevice {
                reverse: true,
                ..Default::default()
            },
        );
        let files = [DataFile::parse(
            "[[button]]\ndevice = \"keys\"\ncode = 1\nedge = \"right\"\nat = 0.4\n\
             [[button]]\ndevice = \"keys\"\ncode = 2\nedge = \"right\"\nat = 0.6\n",
        )
        .unwrap()];
        let b = Buttons::new(&files, &[], chosen);
        let plain = right_pair();
        for deg in [0, 90, 180, 270] {
            for code in [UPPER, LOWER] {
                assert_ne!(page(&b, code, turned(deg)), page(&plain, code, turned(deg)));
            }
        }
    }

    #[test]
    fn follow_off_keeps_the_upright_meaning() {
        let mut b = right_pair();
        b.chosen.follow = false;
        for deg in [0, 90, 180, 270] {
            assert_eq!(page(&b, LOWER, turned(deg)), Page::Next);
        }
    }

    #[test]
    fn a_single_button_is_always_next() {
        let file =
            DataFile::parse("[[button]]\ndevice = \"k\"\ncode = 5\nedge = \"left\"\nat = 0.5\n")
                .unwrap();
        let b = Buttons::new(&[file], &[], Chosen::standard());
        for deg in [0, 90, 180, 270] {
            assert_eq!(b.meaning("k", 5, turned(deg)), Meaning::Page(Page::Next));
        }
    }

    #[test]
    fn a_pair_on_each_side_is_two_pairs() {
        let file = DataFile::parse(
            "[[button]]\ndevice = \"k\"\ncode = 1\nedge = \"left\"\nat = 0.4\n\
             [[button]]\ndevice = \"k\"\ncode = 2\nedge = \"left\"\nat = 0.6\n\
             [[button]]\ndevice = \"k\"\ncode = 3\nedge = \"right\"\nat = 0.4\n\
             [[button]]\ndevice = \"k\"\ncode = 4\nedge = \"right\"\nat = 0.6\n",
        )
        .unwrap();
        let b = Buttons::new(&[file], &[], Chosen::standard());
        let m = |c| b.meaning("k", c, upright());
        assert_eq!(
            [m(1), m(2), m(3), m(4)],
            [
                Meaning::Page(Page::Previous),
                Meaning::Page(Page::Next),
                Meaning::Page(Page::Previous),
                Meaning::Page(Page::Next)
            ]
        );
    }

    #[test]
    fn devices_disagree_so_codes_come_from_the_files() {
        // Recorded key events from the table in docs/04: Kobo 193/194, some Kindles 104/109,
        // other Kindles the opposite, reMarkable 1 105/106, Bookeen 158/407.
        let cases: [(&str, u32, u32); 5] = [
            ("kobo", 193, 194),
            ("kindle-a", 104, 109),
            ("kindle-b", 109, 104),
            ("remarkable1", 105, 106),
            ("bookeen", 158, 407),
        ];
        let mut files = Vec::new();
        for (dev, prev, next) in cases {
            files.push(
                DataFile::parse(&format!(
                    "[[button]]\ndevice = \"{dev}\"\ncode = {prev}\nedge = \"right\"\nat = 0.3\n\
                     [[button]]\ndevice = \"{dev}\"\ncode = {next}\nedge = \"right\"\nat = 0.7\n"
                ))
                .unwrap(),
            );
        }
        let b = Buttons::new(&files, &[], Chosen::standard());
        for (dev, prev, next) in cases {
            assert_eq!(
                b.meaning(dev, next, upright()),
                Meaning::Page(Page::Next),
                "{dev}"
            );
            assert_eq!(
                b.meaning(dev, prev, upright()),
                Meaning::Page(Page::Previous),
                "{dev}"
            );
            // Bookeen's 407 is above 255 yet still reaches apps, as a page key.
            assert!(Page::Next.key() <= 255);
        }
        // An ordinary keyboard's arrows are left alone; its page keys stay page keys.
        assert_eq!(b.meaning("AT keyboard", 105, upright()), Meaning::Other);
        assert_eq!(
            b.meaning("AT keyboard", 109, upright()),
            Meaning::Already(Page::Next)
        );
    }

    #[test]
    fn a_remote_set_up_by_pressing_does_not_follow_the_screen() {
        let mut chosen = Chosen::standard();
        chosen.devices.insert(
            "Page Turner".into(),
            ChosenDevice {
                next: Some(28),
                previous: Some(57),
                reverse: false,
            },
        );
        let b = Buttons::new(&[], &[], chosen);
        for deg in [0, 90, 180, 270] {
            assert_eq!(
                b.meaning("Page Turner", 28, turned(deg)),
                Meaning::Page(Page::Next)
            );
            assert_eq!(
                b.meaning("Page Turner", 57, turned(deg)),
                Meaning::Page(Page::Previous)
            );
        }
        // The same codes from another device are untouched.
        assert_eq!(b.meaning("keyboard", 28, upright()), Meaning::Other);
    }

    #[test]
    fn files_only_apply_to_their_device() {
        let file = DataFile::parse(
            "compatible = \"onyx,gocolor7-gen2\"\n\
             [[button]]\ndevice = \"gpio-keys\"\ncode = 115\nedge = \"right\"\nat = 0.4\n",
        )
        .unwrap();
        let here = Buttons::new(
            std::slice::from_ref(&file),
            &["onyx,gocolor7-gen2".into()],
            Chosen::standard(),
        );
        let elsewhere = Buttons::new(&[file], &["pine64,pinenote".into()], Chosen::standard());
        assert_eq!(
            here.meaning("gpio-keys", 115, upright()),
            Meaning::Page(Page::Next)
        );
        assert_eq!(
            elsewhere.meaning("gpio-keys", 115, upright()),
            Meaning::Other
        );
    }

    #[test]
    fn bad_files_are_refused() {
        for text in [
            "",
            "[[button]]\ndevice = \"k\"\ncode = 0\nedge = \"right\"\nat = 0.5",
            "[[button]]\ndevice = \"k\"\ncode = 5\nedge = \"middle\"\nat = 0.5",
            "[[button]]\ndevice = \"k\"\ncode = 5\nedge = \"right\"\nat = 2",
            "[[button]]\ncode = 5\nedge = \"right\"\nat = 0.5",
            "button = 3",
            "extra = 1\n[[button]]\ndevice = \"k\"\ncode = 5\nedge = \"right\"\nat = 0.5",
        ] {
            assert!(DataFile::parse(text).is_err(), "{text}");
        }
        // The settings file is forgiving instead.
        let c = Chosen::parse("follow = false\n[device.\"x\"]\nnext = \"no\"\nprevious = 104\n");
        assert!(!c.follow);
        assert_eq!(c.devices["x"].next, None);
        assert_eq!(c.devices["x"].previous, Some(104));
        assert_eq!(Chosen::parse("[[["), Chosen::standard());
    }

    #[test]
    fn one_press_one_page_and_holding_waits_for_the_screen() {
        let ms = Duration::from_millis;
        let mut p = Presses::default();
        assert_eq!(
            p.press(ms(0), "k", 2, Page::Next),
            vec![Send::Tap(KEY_PAGEDOWN)]
        );
        // A refresh finishes before the hold delay: the repeat waits for the delay.
        assert!(p.refreshed(ms(300)).is_empty());
        assert_eq!(p.deadline(), Some(HOLD_DELAY));
        assert!(p.tick(ms(500)).is_empty());
        assert_eq!(p.tick(ms(600)), vec![Send::Tap(KEY_PAGEDOWN)]);
        // From then on, one page after each finished refresh, never faster.
        assert!(p.tick(ms(700)).is_empty());
        assert_eq!(p.refreshed(ms(900)), vec![Send::Tap(KEY_PAGEDOWN)]);
        assert_eq!(p.refreshed(ms(1300)), vec![Send::Tap(KEY_PAGEDOWN)]);
        assert!(p.release("k", 2));
        assert!(p.refreshed(ms(1700)).is_empty());
        assert!(!p.release("k", 2));
    }

    #[test]
    fn a_stuck_button_is_ignored_after_thirty_seconds() {
        let mut p = Presses::default();
        p.press(Duration::ZERO, "k", 2, Page::Next);
        assert!(!p.refreshed(Duration::from_secs(29)).is_empty());
        assert!(p.refreshed(Duration::from_secs(30)).is_empty());
        assert!(p.refreshed(Duration::from_secs(40)).is_empty());
        assert!(p.release("k", 2));
        // Pressed again, it works again.
        assert_eq!(
            p.press(Duration::from_secs(41), "k", 2, Page::Next),
            vec![Send::Tap(KEY_PAGEDOWN)]
        );
    }

    #[test]
    fn the_meaning_stays_while_a_button_is_held() {
        let b = right_pair();
        let mut p = Presses::default();
        let Meaning::Page(first) = b.meaning("keys", LOWER, upright()) else {
            panic!()
        };
        p.press(Duration::ZERO, "keys", LOWER, first);
        // The screen turns upside down while it is held: repeats keep the first meaning.
        assert_eq!(page(&b, LOWER, turned(180)), Page::Previous);
        assert_eq!(p.held_page("keys", LOWER), Some(Page::Next));
        assert_eq!(
            p.refreshed(Duration::from_secs(1)),
            vec![Send::Tap(KEY_PAGEDOWN)]
        );
    }

    #[test]
    fn the_go_color_7_gen_2_file_follows_the_rule() {
        let text = include_str!("../../../buttons/onyx-gocolor7-gen2.toml");
        let file = DataFile::parse(text).unwrap();
        let b = Buttons::new(
            &[file],
            &["onyx,gocolor7-gen2".into(), "qcom,sm6350".into()],
            Chosen::standard(),
        );
        let m = |code, deg| b.meaning("gpio-keys", code, turned(deg));
        // Upright: lower is next, whichever code the kernel sends.
        for (code, want) in [
            (109, Page::Next),
            (114, Page::Next),
            (115, Page::Previous),
            (104, Page::Previous),
        ] {
            assert_eq!(m(code, 0), Meaning::Page(want), "code {code}");
        }
        // Device turned a quarter clockwise (picture at 270): the upper one is on the right.
        assert_eq!(m(115, 270), Meaning::Page(Page::Next));
        assert_eq!(m(109, 270), Meaning::Page(Page::Previous));
        // Upside down they change places.
        assert_eq!(m(115, 180), Meaning::Page(Page::Next));
        // The cover switch and power key are not page buttons.
        assert_eq!(m(116, 0), Meaning::Other);
    }
}
