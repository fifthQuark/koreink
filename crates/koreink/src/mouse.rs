// SPDX-License-Identifier: MIT OR Apache-2.0
//! Mouse and touchpad (docs/04, "Mouse and touchpad"; D96): the cursor the compositor draws, when
//! it is shown, the push against the top or bottom edge, and the person's settings for pointer
//! devices.
//!
//! Apps get pointer events through `wl_pointer` as on any desktop. What is here is what an e-ink
//! screen needs on top: the cursor is drawn only while a mouse or touchpad is in use, its pictures
//! come from the system's cursor theme without animation, and a push against an edge does what
//! the matching edge swipe does, since a pointer cannot swipe in from outside the screen.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::Duration;

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::memory::MemoryRenderBuffer;
use smithay::input::pointer::{CursorIcon, CursorImageStatus};
use smithay::utils::Transform;

/// How large a cursor is at the normal size, in layout pixels: a size cursor themes have, whose
/// arrow is about 4 mm tall on a 300 ppi panel (a desktop's 24 would be 2 mm). It grows and shrinks with Settings > Size of everything, as everything
/// else does. `XCURSOR_SIZE` changes it, for Kore Ink's cursors and apps' own alike.
pub const CURSOR_PX: u32 = 72;
/// How far the pointer has to be pushed past the top or bottom edge, in millimetres.
pub const PUSH_MM: f64 = 10.0;
/// ... within this time.
pub const PUSH_WITHIN: Duration = Duration::from_millis(1000);
/// Cursor files larger than this are not read.
const MAX_CURSOR_FILE: u64 = 4 * 1024 * 1024;
/// Cursor pictures larger than this, in pixels each way, are left out.
const MAX_CURSOR_PX: u32 = 512;
/// The most pointer devices listed at once.
const MAX_DEVICES: usize = 64;

/// The top or bottom edge, in the picture as the person sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    /// The top edge: the same as a swipe down from the top.
    Top,
    /// The bottom edge: the same as a swipe up from the bottom.
    Bottom,
}

/// Pointer speed, as offered in Settings > Mouse and Touchpad.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Speed {
    /// Slower than libinput's default.
    Slow,
    /// libinput's default.
    #[default]
    Normal,
    /// Faster than libinput's default.
    Fast,
}

impl Speed {
    /// The word in `mouse.toml`.
    pub fn word(self) -> &'static str {
        match self {
            Speed::Slow => "slow",
            Speed::Normal => "normal",
            Speed::Fast => "fast",
        }
    }

    /// The speed a word names.
    pub fn from_word(word: &str) -> Option<Speed> {
        [Speed::Slow, Speed::Normal, Speed::Fast]
            .into_iter()
            .find(|s| s.word() == word)
    }

    /// libinput's pointer acceleration speed, from -1 to 1.
    pub fn libinput(self) -> f64 {
        match self {
            Speed::Slow => -0.5,
            Speed::Normal => 0.0,
            Speed::Fast => 0.5,
        }
    }
}

/// The person's settings for mice and touchpads, from `~/.config/koreink/mouse.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    /// How fast the pointer moves.
    pub speed: Speed,
    /// The right button is the main one.
    pub left_handed: bool,
    /// Content moves the way the fingers or wheel move, as on a touch screen.
    pub natural: bool,
    /// A tap on a touchpad is a click.
    pub tap: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            speed: Speed::Normal,
            left_handed: false,
            natural: false,
            // Most touchpads are bought to tap on; libinput leaves it off by default.
            tap: true,
        }
    }
}

impl Settings {
    /// Read settings from the text of `mouse.toml`. Unknown keys and bad values are left at
    /// their standard values, so a damaged file never takes the mouse away.
    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        let Ok(doc) = text.parse::<toml_edit::DocumentMut>() else {
            return s;
        };
        if let Some(w) = doc.get("speed").and_then(|v| v.as_str()) {
            s.speed = Speed::from_word(w).unwrap_or_default();
        }
        let flag =
            |k: &str, standard: bool| doc.get(k).and_then(|v| v.as_bool()).unwrap_or(standard);
        s.left_handed = flag("left-handed", s.left_handed);
        s.natural = flag("natural-scrolling", s.natural);
        s.tap = flag("tap-to-click", s.tap);
        s
    }

    /// The text of `mouse.toml` for these settings.
    pub fn to_toml(self) -> String {
        // text-check: not for people (a settings file)
        format!(
            "speed = \"{}\"\nleft-handed = {}\nnatural-scrolling = {}\ntap-to-click = {}\n",
            self.speed.word(),
            self.left_handed,
            self.natural,
            self.tap
        )
    }

    /// Read `path`. A missing or unreadable file gives the standard settings.
    pub fn load(path: &Path) -> Settings {
        use std::io::Read;
        let Ok(file) = std::fs::File::open(path) else {
            return Settings::default();
        };
        let mut text = String::new();
        if file.take(64 * 1024).read_to_string(&mut text).is_err() {
            return Settings::default();
        }
        Settings::parse(&text)
    }
}

/// `$XDG_CONFIG_HOME/koreink/mouse.toml`, or `~/.config/koreink/mouse.toml`.
pub fn settings_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".config")))?;
    Some(base.join("koreink").join("mouse.toml"))
}

/// A cursor picture from the theme, ready to draw.
#[derive(Debug, Clone)]
pub struct Shape {
    /// The picture, at buffer scale 1.
    pub buffer: MemoryRenderBuffer,
    /// The point of the picture that is the pointer's position, in its pixels.
    pub hot: (i32, i32),
    /// Width and height in pixels.
    pub size: (i32, i32),
}

/// A pointer push against an edge that has not done its action yet.
#[derive(Debug, Clone, Copy)]
struct Push {
    edge: Edge,
    amount: f64,
    since: Duration,
    done: bool,
}

/// Everything about the mouse that is not an app's business.
#[derive(Debug, Default)]
pub struct Mouse {
    /// The cursor is drawn. True after a mouse or touchpad moved or clicked, false after a
    /// finger or the pen touched the screen, or when the last pointer device went away.
    pub shown: bool,
    /// What the app under the pointer asked for.
    pub image: Option<CursorImageStatus>,
    /// The person's settings.
    pub settings: Settings,
    /// Pointer devices connected now, by name.
    pub devices: BTreeSet<String>,
    /// Pointer devices that are touchpads, by name.
    pub touchpads: BTreeSet<String>,
    /// Cursor pictures loaded so far, by icon and size; `None` when the theme has none.
    shapes: HashMap<(CursorIcon, u32), Option<Shape>>,
    push: Option<Push>,
}

impl Mouse {
    /// No cursor shown yet, with these settings.
    pub fn with_settings(settings: Settings) -> Mouse {
        Mouse {
            settings,
            ..Mouse::default()
        }
    }

    /// Show the cursor. True if it was hidden.
    pub fn show(&mut self) -> bool {
        !std::mem::replace(&mut self.shown, true)
    }

    /// Hide the cursor. True if it was shown.
    pub fn hide(&mut self) -> bool {
        self.push = None;
        std::mem::replace(&mut self.shown, false)
    }

    /// A pointer device was connected. `touchpad` when it has a touchpad's gestures.
    pub fn device_added(&mut self, name: String, touchpad: bool) {
        if self.devices.len() >= MAX_DEVICES {
            return;
        }
        if touchpad {
            self.touchpads.insert(name.clone());
        }
        self.devices.insert(name);
    }

    /// A device went away. True if it was a pointer device.
    pub fn device_removed(&mut self, name: &str) -> bool {
        self.touchpads.remove(name);
        self.devices.remove(name)
    }

    /// The pointer moved by `dy` (layout pixels, down is positive) while held against `edge`, or
    /// left the edges (`None`). Returns the edge once the push reaches `needed` within
    /// [`PUSH_WITHIN`]; then not again until the pointer leaves that edge.
    pub fn push(
        &mut self,
        now: Duration,
        edge: Option<Edge>,
        dy: f64,
        needed: f64,
    ) -> Option<Edge> {
        let Some(edge) = edge else {
            self.push = None;
            return None;
        };
        // Only movement towards the edge counts.
        let toward = match edge {
            Edge::Top => -dy,
            Edge::Bottom => dy,
        };
        if toward <= 0.0 {
            return None;
        }
        let p = match self.push {
            Some(p) if p.edge == edge && (p.done || now.saturating_sub(p.since) <= PUSH_WITHIN) => {
                p
            }
            _ => Push {
                edge,
                amount: 0.0,
                since: now,
                done: false,
            },
        };
        let mut p = p;
        p.amount += toward;
        let fire = !p.done && p.amount >= needed;
        if fire {
            p.done = true;
        }
        self.push = Some(p);
        fire.then_some(edge)
    }

    /// The picture for `icon`, about `size` pixels tall, from the system's cursor theme. The
    /// theme's other names for the icon are tried, then the standard arrow.
    pub fn shape(&mut self, icon: CursorIcon, size: u32) -> Option<Shape> {
        if let Some(found) = self.shapes.get(&(icon, size)) {
            return found.clone();
        }
        let found = load_shape(icon, size).or_else(|| {
            (icon != CursorIcon::Default)
                .then(|| load_shape(CursorIcon::Default, size))
                .flatten()
        });
        if self.shapes.len() < 64 {
            self.shapes.insert((icon, size), found.clone());
        }
        found
    }
}

/// The cursor size: `XCURSOR_SIZE` when it is a sensible number, else [`CURSOR_PX`]. Programs
/// Kore Ink starts get the same in their environment, so apps that draw their own cursor match.
pub fn cursor_size() -> u32 {
    std::env::var("XCURSOR_SIZE")
        .ok()
        .and_then(|v| v.trim().parse::<u32>().ok())
        .filter(|n| (8..=256).contains(n))
        .unwrap_or(CURSOR_PX)
}

/// Cursor themes to look in, first found wins: `XCURSOR_THEME`, the system's `default`, then
/// Adwaita, which GTK brings on most systems and Kore Ink's packages ask for (docs/09).
fn themes() -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(t) = std::env::var("XCURSOR_THEME")
        && !t.is_empty()
        && t.len() <= 128
        && !t.contains(['/', '\0'])
    {
        out.push(t);
    }
    out.push("default".to_owned());
    out.push("Adwaita".to_owned());
    out
}

fn load_shape(icon: CursorIcon, size: u32) -> Option<Shape> {
    let names: Vec<&str> = std::iter::once(icon.name())
        .chain(icon.alt_names().iter().copied())
        .collect();
    for theme in themes() {
        let theme = xcursor::CursorTheme::load(&theme);
        for name in &names {
            if let Some(path) = theme.load_icon(name)
                && let Some(shape) = read_shape(&path, size)
            {
                return Some(shape);
            }
        }
    }
    None
}

/// The picture nearest `size` in the cursor file at `path`, first frame only: Kore Ink draws no
/// animation (CLAUDE.md), so a busy cursor stands still.
fn read_shape(path: &Path, size: u32) -> Option<Shape> {
    use std::io::Read;
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_CURSOR_FILE + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_CURSOR_FILE {
        return None;
    }
    let images = xcursor::parser::parse_xcursor(&bytes)?;
    let nearest = images
        .iter()
        .filter(|i| {
            i.width > 0 && i.height > 0 && i.width <= MAX_CURSOR_PX && i.height <= MAX_CURSOR_PX
        })
        .min_by_key(|i| i.size.abs_diff(size))?
        .size;
    let image = images.iter().find(|i| {
        i.size == nearest
            && i.width > 0
            && i.height > 0
            && i.width <= MAX_CURSOR_PX
            && i.height <= MAX_CURSOR_PX
    })?;
    let (w, h) = (
        i32::try_from(image.width).ok()?,
        i32::try_from(image.height).ok()?,
    );
    if image.pixels_rgba.len() < (image.width * image.height * 4) as usize {
        return None;
    }
    Some(Shape {
        // RGBA bytes are ABGR8888 in DRM's little-endian names.
        buffer: MemoryRenderBuffer::from_slice(
            &image.pixels_rgba,
            Fourcc::Abgr8888,
            (w, h),
            1,
            Transform::Normal,
            None,
        ),
        hot: (
            i32::try_from(image.xhot.min(image.width)).ok()?,
            i32::try_from(image.yhot.min(image.height)).ok()?,
        ),
        size: (w, h),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_and_bad_values_fall_back() {
        let s = Settings {
            speed: Speed::Fast,
            left_handed: true,
            natural: true,
            tap: false,
        };
        assert_eq!(Settings::parse(&s.to_toml()), s);
        let odd = Settings::parse("speed = \"warp\"\nleft-handed = 3\nnatural-scrolling = true\n");
        assert_eq!(
            odd,
            Settings {
                natural: true,
                ..Settings::default()
            }
        );
        assert_eq!(Settings::parse("not toml ["), Settings::default());
    }

    #[test]
    fn a_push_fires_once_and_only_toward_the_edge() {
        let mut m = Mouse::default();
        let ms = Duration::from_millis;
        assert_eq!(m.push(ms(0), Some(Edge::Top), -40.0, 100.0), None);
        // Moving away from the edge does not count.
        assert_eq!(m.push(ms(10), Some(Edge::Top), 30.0, 100.0), None);
        assert_eq!(
            m.push(ms(20), Some(Edge::Top), -70.0, 100.0),
            Some(Edge::Top)
        );
        assert_eq!(m.push(ms(30), Some(Edge::Top), -500.0, 100.0), None);
        // Leaving the edge starts again.
        assert_eq!(m.push(ms(40), None, 0.0, 100.0), None);
        assert_eq!(m.push(ms(50), Some(Edge::Bottom), 60.0, 100.0), None);
        // Too slow: a new push starts after a second.
        assert_eq!(m.push(ms(1200), Some(Edge::Bottom), 60.0, 100.0), None);
        assert_eq!(
            m.push(ms(1300), Some(Edge::Bottom), 60.0, 100.0),
            Some(Edge::Bottom)
        );
    }

    #[test]
    fn hiding_forgets_a_push() {
        let mut m = Mouse::default();
        assert!(m.show());
        assert!(!m.show());
        let ms = Duration::from_millis;
        assert_eq!(m.push(ms(0), Some(Edge::Top), -90.0, 100.0), None);
        assert!(m.hide());
        assert_eq!(m.push(ms(10), Some(Edge::Top), -20.0, 100.0), None);
    }
}
