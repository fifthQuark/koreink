// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tokens: a theme worked out for one screen, in pixels and the colors the panel really shows
//! (docs/10 "Sizes", docs/11 "Shading on e-ink", "Readability check" and "Dark mode").

use std::collections::BTreeMap;

use super::file::{
    Amount, BorderPlaces, BorderStyle, Colors, Control, Corners, Density, Divider, Rgb, Rows,
    ShadeKind, ShadePlaces, Shadow, Theme,
};

/// Smallest contrast allowed between text and what is behind it, after mapping (docs/11).
pub const MIN_CONTRAST: f64 = 4.5;

/// Millimetres in a typographic point.
const MM_PER_PT: f64 = 25.4 / 72.0;

/// What the panel shows for a color: the [`Panel`](inkmap::Panel) mapping, or a stand-in in
/// tests.
pub trait Seen {
    /// Relative luminance of `color` as the panel shows it, 0 for black to 1 for paper white.
    fn luminance(&self, color: Rgb) -> f64;
    /// True when the panel shows `color` without dithering: every pixel the same.
    fn flat(&self, color: Rgb) -> bool;
}

/// [`Seen`] through `inkmap`, for one panel and tone.
#[derive(Debug)]
pub struct Inkmap {
    panel: inkmap::Panel,
    lut: inkmap::Lut,
    white: f64,
}

/// Side of the square patch mapped to see a color. Large enough for every dither and mosaic
/// pattern to repeat.
const PATCH: usize = 24;

impl Inkmap {
    /// Build the mapping for `panel` with `tone`.
    pub fn new(panel: inkmap::Panel, tone: &inkmap::Tone) -> Inkmap {
        let lut = inkmap::Lut::build(&panel, tone);
        let mut me = Inkmap {
            panel,
            lut,
            white: 1.0,
        };
        me.white = me
            .patch(Rgb::WHITE)
            .map_or(1.0, |(l, _)| l.max(f64::EPSILON));
        me
    }

    /// Mean luminance of the simulated patch, and whether the mapped pixels are all equal.
    fn patch(&self, color: Rgb) -> Option<(f64, bool)> {
        let [r, g, b] = color.0;
        let px = (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b);
        let src = vec![px; PATCH * PATCH];
        let mut mapped = vec![0u32; PATCH * PATCH];
        let mut shown = vec![0u32; PATCH * PATCH];
        let frame = |px| inkmap::Frame {
            px,
            stride: PATCH,
            w: PATCH,
            h: PATCH,
        };
        inkmap::map(
            &self.lut,
            inkmap::Quality::Full,
            frame(&src),
            inkmap::FrameMut {
                px: &mut mapped,
                stride: PATCH,
                w: PATCH,
                h: PATCH,
            },
            inkmap::Rect::new(0, 0, PATCH, PATCH),
        )
        .ok()?;
        inkmap::simulate(
            &self.panel,
            frame(&mapped),
            inkmap::FrameMut {
                px: &mut shown,
                stride: PATCH,
                w: PATCH,
                h: PATCH,
            },
        )
        .ok()?;
        let flat = mapped.windows(2).all(|w| w.first() == w.last());
        let sum: f64 = shown
            .iter()
            .map(|&p| inkmap::color::luminance(inkmap::color::linear(inkmap::color::bytes(p))))
            .sum();
        #[expect(clippy::cast_precision_loss, reason = "a few hundred pixels")]
        let mean = sum / shown.len() as f64;
        Some((mean, flat))
    }
}

impl Seen for Inkmap {
    fn luminance(&self, color: Rgb) -> f64 {
        self.patch(color)
            .map_or(0.0, |(l, _)| (l / self.white).clamp(0.0, 1.0))
    }

    fn flat(&self, color: Rgb) -> bool {
        self.patch(color).is_some_and(|(_, flat)| flat)
    }
}

/// [`Seen`] for a monitor: sRGB as it is. Used when no panel is known, and in tests.
#[derive(Debug, Clone, Copy, Default)]
pub struct Monitor;

impl Seen for Monitor {
    fn luminance(&self, color: Rgb) -> f64 {
        inkmap::color::luminance(inkmap::color::linear(color.0))
    }

    fn flat(&self, _: Rgb) -> bool {
        true
    }
}

/// The screen the tokens are for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    /// Pixels per millimetre in the stylesheet's units: the panel's pixels per millimetre divided
    /// by the compositor's scale ("Size of everything").
    pub px_per_mm: f64,
    /// The person's text size, 1.0 for normal (Settings > Fonts).
    pub text_scale: f64,
    /// Dark mode.
    pub dark: bool,
    /// Black-and-white panel, fixed inks, or color off: use `[color.mono]`.
    pub mono: bool,
    /// The panel shows only black and white, so flat shading becomes dots.
    pub two_levels: bool,
}

/// A text color that was replaced because it was too faint on its background (docs/11).
#[derive(Debug, Clone, PartialEq)]
pub struct Corrected {
    /// Which pair, such as `text on background` or `text on control wifi`.
    pub pair: String,
    /// The theme's text color.
    pub was: Rgb,
    /// Black or white, whichever reads better.
    pub now: Rgb,
    /// Contrast of the theme's color after mapping.
    pub contrast: f64,
}

/// A theme worked out for one screen. Components use these and nothing else.
#[derive(Debug, Clone, PartialEq)]
pub struct Tokens {
    /// Theme name.
    pub name: String,
    /// Dark mode.
    pub dark: bool,
    /// Colors after mono and dark mode, with text corrected for contrast.
    pub colors: Colors,
    /// Text on each control's color when on.
    pub controls: BTreeMap<Control, (Rgb, Rgb)>,
    /// Fill and text of shaded things, or `None` when the theme does not shade.
    pub shade: Option<(Rgb, Rgb)>,
    /// How shading is drawn on this panel: `flat` turns into `dots` on two-level panels.
    pub shade_kind: ShadeKind,
    /// Where shading goes.
    pub shade_places: ShadePlaces,
    /// Corner style.
    pub corners: Corners,
    /// Corner radius in pixels.
    pub corner: u32,
    /// Border style.
    pub border_style: BorderStyle,
    /// Border width in pixels, at least 2.
    pub border: u32,
    /// Where borders go.
    pub border_places: BorderPlaces,
    /// Line between rows in pixels: half the border, at least 1.
    pub divider: u32,
    /// Divider style.
    pub divider_style: Divider,
    /// List style.
    pub rows: Rows,
    /// Shadow.
    pub shadow: Shadow,
    /// Smallest touch target in pixels (9 mm, never made smaller by density).
    pub touch: u32,
    /// List row height in pixels.
    pub row: u32,
    /// Padding inside a row in pixels.
    pub row_padding: u32,
    /// Page margin in pixels.
    pub margin: u32,
    /// Gap between things in pixels.
    pub gap: u32,
    /// Gap between groups in pixels.
    pub group_gap: u32,
    /// Body text in pixels.
    pub text_body: u32,
    /// Title text in pixels.
    pub text_title: u32,
    /// Caption text in pixels.
    pub text_caption: u32,
    /// Font family, or `None` for the system font.
    pub font: Option<String>,
    /// Bold headings.
    pub bold_headings: bool,
    /// All of Kore Ink's text in bold, from Settings > Fonts (docs/15).
    pub bold_text: bool,
    /// The font offered to readers for books and articles, or `None` when it is not offered.
    pub reading_font: Option<String>,
    /// Books in bold, for readers that follow the offered font.
    pub reading_bold: bool,
    /// Icon theme.
    pub icons: String,
    /// Cover width in pixels, for picking the grid's columns.
    pub cover_width: u32,
    /// Text colors that were replaced.
    pub corrected: Vec<Corrected>,
}

/// Contrast ratio between two luminances, as WCAG counts it.
pub fn contrast(a: f64, b: f64) -> f64 {
    let (hi, lo) = if a > b { (a, b) } else { (b, a) };
    (hi + 0.05) / (lo + 0.05)
}

/// Work out `theme` for `screen`, seeing colors through `seen`.
pub fn tokens(theme: &Theme, screen: &Screen, seen: &dyn Seen) -> Tokens {
    let ppm = if screen.px_per_mm.is_finite() && screen.px_per_mm > 0.0 {
        screen.px_per_mm
    } else {
        300.0 / 25.4
    };
    let text_scale = if screen.text_scale.is_finite() {
        screen.text_scale.clamp(0.5, 3.0)
    } else {
        1.0
    };
    let px = |mm: f64| -> u32 { to_px(mm * ppm) };
    let space = match theme.density {
        Density::Compact => 0.8,
        Density::Normal => 1.0,
        Density::Roomy => 1.25,
    };
    let mut colors = base_colors(theme, screen);
    let mut corrected = Vec::new();
    let mut readable = |pair: String, fg: Rgb, bg: Rgb| -> Rgb {
        let (lf, lb) = (seen.luminance(fg), seen.luminance(bg));
        let c = contrast(lf, lb);
        if c >= MIN_CONTRAST {
            return fg;
        }
        let now = best_text(bg, seen);
        corrected.push(Corrected {
            pair,
            was: fg,
            now,
            contrast: c,
        });
        now
    };
    colors.text = readable("text on background".into(), colors.text, colors.background);
    colors.on_accent = readable(
        "on_accent on accent".into(),
        colors.on_accent,
        colors.accent,
    );

    // Shaded and colored fills stay light in dark mode too, with black or white text,
    // whichever reads better on this panel (docs/11, "Dark mode").
    let controls = Control::ALL
        .into_iter()
        .map(|c| {
            let fill = if screen.mono {
                mono_gray(theme.control(c), screen, seen)
            } else {
                theme.control(c)
            };
            (c, (fill, best_text(fill, seen)))
        })
        .collect();
    let shade_kind = match theme.shade_kind {
        ShadeKind::Flat if screen.two_levels => ShadeKind::Dots,
        k => k,
    };
    let shade = shade_fill(theme.shading, screen, seen).map(|fill| (fill, best_text(fill, seen)));

    let border = px(theme.border_mm).max(2);
    Tokens {
        name: theme.name.clone(),
        dark: screen.dark,
        colors,
        controls,
        shade,
        shade_kind,
        shade_places: theme.shade_places,
        corners: theme.corners,
        corner: if theme.corners == Corners::Square {
            0
        } else {
            px(theme.corner_mm)
        },
        border_style: theme.border,
        border: if theme.border == BorderStyle::None {
            0
        } else {
            border
        },
        border_places: theme.border_places,
        divider: (border / 2).max(1),
        divider_style: theme.divider,
        rows: theme.rows,
        shadow: theme.shadow,
        touch: px(9.0),
        row: px(11.0 * space).max(px(9.0)),
        row_padding: px(3.0 * space),
        margin: px(5.0 * space),
        gap: px(2.5 * space),
        group_gap: px(5.0 * space).max(px(3.0)),
        text_body: px(10.0 * MM_PER_PT * text_scale),
        text_title: px(13.0 * MM_PER_PT * text_scale),
        text_caption: px(8.0 * MM_PER_PT * text_scale),
        font: theme.font.clone(),
        bold_headings: theme.bold_headings,
        bold_text: false,
        reading_font: None,
        reading_bold: false,
        icons: theme.icons.clone(),
        cover_width: px(28.0),
        corrected,
    }
}

fn to_px(v: f64) -> u32 {
    if !v.is_finite() || v <= 0.0 {
        return 0;
    }
    // Clamped first, so the conversion cannot overflow.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0..=65535"
    )]
    let p = v.round().min(65_535.0) as u32;
    p
}

/// The six colors after `[color.mono]` and dark mode.
fn base_colors(theme: &Theme, screen: &Screen) -> Colors {
    let mut c = theme.colors;
    if screen.mono {
        let m = theme.mono;
        c.background = m.background.unwrap_or(c.background);
        c.text = m.text.unwrap_or(c.text);
        c.accent = m.accent.unwrap_or(c.accent);
        c.on_accent = m.on_accent.unwrap_or(c.on_accent);
        c.selected = m.selected.unwrap_or(c.selected);
        c.border = m.border.unwrap_or(c.border);
    }
    if screen.dark {
        c.background = Rgb::BLACK;
        c.text = Rgb::WHITE;
        c.border = Rgb::WHITE;
        c.accent = if screen.mono {
            Rgb::WHITE
        } else {
            Rgb([0x8f, 0xc0, 0xea])
        };
        c.on_accent = Rgb::BLACK;
    }
    c
}

/// Black or white, whichever has more contrast with `bg` on this panel.
fn best_text(bg: Rgb, seen: &dyn Seen) -> Rgb {
    let l = seen.luminance(bg);
    let on_black = contrast(seen.luminance(Rgb::BLACK), l);
    let on_white = contrast(seen.luminance(Rgb::WHITE), l);
    if on_black >= on_white {
        Rgb::BLACK
    } else {
        Rgb::WHITE
    }
}

/// On black-and-white panels and with color off, every control color is the same flat gray
/// (docs/11: "A control's color is decoration").
fn mono_gray(_: Rgb, screen: &Screen, seen: &dyn Seen) -> Rgb {
    shade_fill(Amount::Light, screen, seen).unwrap_or(Rgb([0xcc, 0xcc, 0xcc]))
}

/// The fill for an amount of shading: the gray nearest the wanted lightness that the panel shows
/// without dithering (docs/11, "Shading on e-ink").
fn shade_fill(amount: Amount, _screen: &Screen, seen: &dyn Seen) -> Option<Rgb> {
    let want = match amount {
        Amount::None => return None,
        Amount::Light => 0.62,
        Amount::Medium => 0.42,
        Amount::Heavy => 0.25,
    };
    let mut best: Option<(f64, Rgb)> = None;
    // Every gray, because a level may be met by one value only.
    for v in 0..=255u8 {
        let gray = Rgb([v, v, v]);
        if !seen.flat(gray) {
            continue;
        }
        let d = (seen.luminance(gray) - want).abs();
        if best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, gray));
        }
    }
    Some(best.map_or(Rgb([0xcc, 0xcc, 0xcc]), |(_, g)| g))
}
