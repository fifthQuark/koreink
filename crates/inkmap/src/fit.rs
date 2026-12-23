// SPDX-License-Identifier: MIT OR Apache-2.0
//! Gamut fitting and the exact, per-color mapping (docs/02 steps 1 to 3).
//!
//! These functions are slow and exact. Tables in [`crate::Lut`] are built from them, and tests
//! compare them with the reference script.

use crate::color::{
    Rgb, chroma, from_oklab, invert, linear, luminance, mul, oklab, scale_lightness,
};

use crate::profile::{Kind, Panel};

/// Weight of lightness error in the fit.
pub const K_L: f64 = 1.0;
/// Weight of chroma error in the fit, Natural mode.
pub const K_C: f64 = 0.35;
/// Weight of chroma error in Vivid mode.
pub const K_C_VIVID: f64 = 0.8;
/// Chroma factor of Vivid mode.
pub const VIVID_CHROMA: f64 = 1.35;
/// OKLab chroma below this counts as gray (the neutral rule).
pub const NEUTRAL_CHROMA: f64 = 0.02;

/// Color mode, chosen in the Screen panel (docs/02 "Color modes").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ColorMode {
    /// Exact lightness first.
    #[default]
    Natural,
    /// More color, less exact lightness.
    Vivid,
    /// The Color off path.
    Gray,
}

/// Color mode and picture settings. `strength` and `contrast` run from 0 to 100; 50 changes nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Tone {
    /// Color mode.
    pub mode: ColorMode,
    /// Color strength.
    pub strength: u8,
    /// Contrast.
    pub contrast: u8,
}

impl Default for Tone {
    fn default() -> Self {
        Tone {
            mode: ColorMode::Natural,
            strength: 50,
            contrast: 50,
        }
    }
}

impl Tone {
    /// Gray, for "Color off".
    pub fn gray() -> Tone {
        Tone {
            mode: ColorMode::Gray,
            ..Tone::default()
        }
    }

    /// Factor applied to source chroma: 0.5 to 1.5 from strength, times 1.35 in Vivid.
    pub fn chroma_factor(&self) -> f64 {
        let strength = 0.5 + f64::from(self.strength.min(100)) / 100.0;
        match self.mode {
            ColorMode::Vivid => strength * VIVID_CHROMA,
            _ => strength,
        }
    }

    /// Chroma weight of the fit.
    pub fn k_c(&self) -> f64 {
        if self.mode == ColorMode::Vivid {
            K_C_VIVID
        } else {
            K_C
        }
    }

    /// Contrast slope at middle gray: 0.6 at 0, 1.0 at 50, 1.5 at 100.
    ///
    /// D40 proposed 1.6 at the top; 1.5 is the largest slope for which the curve below still never
    /// gets darker as the input gets lighter (docs/02 test 6).
    pub fn contrast_slope(&self) -> f64 {
        let c = f64::from(self.contrast.min(100));
        if c <= 50.0 {
            0.6 + 0.4 * c / 50.0
        } else {
            1.0 + 0.5 * (c - 50.0) / 50.0
        }
    }

    /// Bend lightness around the middle, keeping 0 and 1 fixed: a symmetric cubic with slope `k`
    /// at 0.5 and slope `3 - 2k` at the ends.
    pub fn bend(&self, l: f64) -> f64 {
        let k = self.contrast_slope();
        if (k - 1.0).abs() < 1e-12 {
            return l;
        }
        let x = l - 0.5;
        (0.5 + x * k + 4.0 * (1.0 - k) * x * x * x).clamp(0.0, 1.0)
    }
}

/// The colors a `cfa` panel can show: `K + A * drive`, drive in 0..1 per channel. Values are
/// scaled so that all channels fully on gives paper (docs/02 "Profile format").
#[derive(Debug, Clone)]
pub struct CfaGamut {
    /// Panel black after scaling.
    pub black: Rgb,
    a: [[f64; 3]; 3],
    a_inv: [[f64; 3]; 3],
}

impl CfaGamut {
    /// `None` for a panel that is not `cfa` or whose primaries cannot be inverted.
    pub fn new(panel: &Panel) -> Option<CfaGamut> {
        let [r, g, b] = panel.primaries?;
        let k = panel.black;
        let w: Rgb = std::array::from_fn(|i| r[i] + g[i] + b[i] - 2.0 * k[i]);
        if w.iter().any(|v| *v <= 1e-6) {
            return None;
        }
        let scale = |c: Rgb| -> Rgb { std::array::from_fn(|i| c[i] / w[i]) };
        let black = scale(k);
        let cols = [scale(r), scale(g), scale(b)]
            .map(|p| std::array::from_fn::<f64, 3, _>(|i| p[i] - black[i]));
        let a = std::array::from_fn(|row| std::array::from_fn(|col| cols[col][row]));
        let a_inv = invert(&a)?;
        Some(CfaGamut { black, a, a_inv })
    }

    /// Drive values for a linear color, not clamped.
    pub fn drive(&self, c: Rgb) -> Rgb {
        mul(&self.a_inv, std::array::from_fn(|i| c[i] - self.black[i]))
    }

    /// The color shown for given drive values.
    pub fn color(&self, drive: Rgb) -> Rgb {
        let d = mul(&self.a, drive);
        std::array::from_fn(|i| self.black[i] + d[i])
    }

    /// Whether the panel can show this linear color.
    pub fn inside(&self, c: Rgb) -> bool {
        self.drive(c).iter().all(|d| *d > -1e-6 && *d < 1.0 + 1e-6)
    }
}

/// The colors a `palette` panel can mix: the convex hull of its inks.
#[derive(Debug, Clone)]
pub struct PaletteGamut {
    faces: Vec<(Rgb, f64)>,
    black: Rgb,
    white: Rgb,
}

fn sub(a: Rgb, b: Rgb) -> Rgb {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: Rgb, b: Rgb) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: Rgb, b: Rgb) -> Rgb {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

impl PaletteGamut {
    /// The hull of the panel's inks. Black and white inks must exist (checked by the parser).
    pub fn new(panel: &Panel) -> PaletteGamut {
        let points: Vec<Rgb> = panel.inks.iter().map(|i| i.color).collect();
        let find = |name: &str| {
            panel
                .inks
                .iter()
                .find(|i| i.name == name)
                .map_or([0.0; 3], |i| i.color)
        };
        let mut faces = Vec::new();
        for (i, &p) in points.iter().enumerate() {
            for (j, &q) in points.iter().enumerate().skip(i + 1) {
                for &r in points.iter().skip(j + 1) {
                    let n = cross(sub(q, p), sub(r, p));
                    let len = dot(n, n).sqrt();
                    if len < 1e-12 {
                        continue;
                    }
                    let n = n.map(|v| v / len);
                    let d = dot(n, p);
                    let side: Vec<f64> = points.iter().map(|&x| dot(n, x) - d).collect();
                    if side.iter().all(|s| *s <= 1e-9) {
                        faces.push((n, d));
                    } else if side.iter().all(|s| *s >= -1e-9) {
                        faces.push((n.map(|v| -v), -d));
                    }
                }
            }
        }
        PaletteGamut {
            faces,
            black: find("black"),
            white: find("white"),
        }
    }

    /// Whether the inks can mix this linear color.
    pub fn inside(&self, c: Rgb) -> bool {
        if self.faces.is_empty() {
            // Flat hull, such as black and white only: the line between them.
            let axis = sub(self.white, self.black);
            let t = (dot(sub(c, self.black), axis) / dot(axis, axis).max(1e-12)).clamp(0.0, 1.0);
            let on: Rgb = std::array::from_fn(|i| self.black[i] + t * axis[i]);
            let off = sub(c, on);
            return dot(off, off) < 1e-10;
        }
        self.faces.iter().all(|(n, d)| dot(*n, c) - d <= 1e-7)
    }
}

/// Constant-hue gamut fit (docs/02 step 2). Among colors `inside` accepts at the hue of `lab`, pick
/// the lightness and chroma minimizing `kL*(L-L0)^2 + kC*(C-C0)^2`.
///
/// The reference searches 401 lightness steps. This searches every 10th, then the 21 steps around
/// the best: the same grid, about 6 times faster.
pub fn fit(lab: Rgb, inside: impl Fn(Rgb) -> bool, k_c: f64) -> Rgb {
    fit_with(lab, inside, k_c, true)
}

/// [`fit`], optionally stopping at the reference's 401-step lightness grid (`refine = false`).
/// `palette` stops there: its 16-ink patterns follow the reference exactly that way.
pub fn fit_with(lab: Rgb, inside: impl Fn(Rgb) -> bool, k_c: f64, refine: bool) -> Rgb {
    let l0 = lab[0];
    let c0 = chroma(lab);
    if c0 < 1e-4 {
        return [l0, 0.0, 0.0];
    }
    let u = [lab[1] / c0, lab[2] / c0];
    let at = |l: f64, c: f64| from_oklab([l, u[0] * c, u[1] * c]);
    let max_chroma = |l: f64, iterations: u32| -> f64 {
        if inside(at(l, c0)) {
            return c0;
        }
        let (mut lo, mut hi) = (0.0, c0);
        for _ in 0..iterations {
            let m = 0.5 * (lo + hi);
            if inside(at(l, m)) { lo = m } else { hi = m }
        }
        lo
    };
    let error = |l: f64, iterations: u32| -> Option<f64> {
        if !inside(from_oklab([l, 0.0, 0.0])) {
            return None;
        }
        let c = max_chroma(l, iterations);
        Some(K_L * (l - l0).powi(2) + k_c * (c - c0).powi(2))
    };
    // A color the panel can already show needs no fit. The reference would land within half a
    // grid step of it, so this shortcut is only taken when refining.
    if refine && inside(lab) {
        return lab;
    }
    let best_of = |steps: &mut dyn Iterator<Item = i32>| -> Option<(f64, i32)> {
        steps
            .filter_map(|s| error(f64::from(s) / 400.0, 20).map(|e| (e, s)))
            .fold(None, |best: Option<(f64, i32)>, (e, s)| match best {
                Some((be, _)) if be <= e => best,
                _ => Some((e, s)),
            })
    };
    let Some((_, coarse)) = best_of(&mut (0..=40).map(|i| i * 10)) else {
        return [l0, 0.0, 0.0];
    };
    let Some((_, step)) = best_of(&mut ((coarse - 10).max(0)..=(coarse + 10).min(400))) else {
        return [l0, 0.0, 0.0];
    };
    if !refine {
        let l = f64::from(step) / 400.0;
        let c = max_chroma(l, 30);
        return [l, u[0] * c, u[1] * c];
    }
    // Refine between the neighboring grid steps, so that the result moves smoothly with the input
    // (docs/02 test 6). The reference stops at the grid; this stays within one step of it.
    let (mut lo, mut hi) = (
        f64::from(step - 1).max(0.0) / 400.0,
        f64::from(step + 1).min(400.0) / 400.0,
    );
    let score = |l: f64| error(l, 22).unwrap_or(f64::INFINITY);
    // Golden-section search: one new evaluation per round.
    const R: f64 = 0.618_033_988_749_894_9;
    let (mut a, mut b) = (hi - R * (hi - lo), lo + R * (hi - lo));
    let (mut fa, mut fb) = (score(a), score(b));
    for _ in 0..16 {
        if fa <= fb {
            hi = b;
            (b, fb) = (a, fa);
            a = hi - R * (hi - lo);
            fa = score(a);
        } else {
            lo = a;
            (a, fa) = (b, fb);
            b = lo + R * (hi - lo);
            fb = score(b);
        }
    }
    let mut l = 0.5 * (lo + hi);
    if !score(l).is_finite() {
        l = f64::from(step) / 400.0;
    }
    let c = max_chroma(l, 30);
    [l, u[0] * c, u[1] * c]
}

/// Source color in OKLab after contrast and color strength.
pub fn toned_oklab(rgb8: [u8; 3], tone: &Tone) -> Rgb {
    toned_oklab_linear(linear(rgb8), tone)
}

/// [`toned_oklab`] for a linear color.
pub fn toned_oklab_linear(lin: Rgb, tone: &Tone) -> Rgb {
    let lab = oklab(lin);
    let f = if tone.mode == ColorMode::Gray {
        0.0
    } else {
        tone.chroma_factor()
    };
    [tone.bend(lab[0]), lab[1] * f, lab[2] * f]
}

/// Target reflectance on a gray panel whose black has luminance `black`, relative to paper
/// (docs/02 step 3a).
pub fn gray_target(rgb8: [u8; 3], black: f64, tone: &Tone) -> f64 {
    gray_target_y(luminance(linear(rgb8)), black, tone)
}

/// [`gray_target`] for a linear luminance `y`.
pub fn gray_target_y(y: f64, black: f64, tone: &Tone) -> f64 {
    let lk = black.cbrt();
    (lk + (1.0 - lk) * tone.bend(y.cbrt())).powi(3)
}

/// Exact `mono` target reflectance.
pub fn mono_target(panel: &Panel, rgb8: [u8; 3], tone: &Tone) -> f64 {
    gray_target(rgb8, panel.black_luminance(), tone)
}

/// Exact `cfa` drive values, 0..1 per channel (docs/02 step 3b). `None` if the panel is not `cfa`.
pub fn cfa_drive(panel: &Panel, rgb8: [u8; 3], tone: &Tone) -> Option<Rgb> {
    Some(cfa_drive_linear(&CfaGamut::new(panel)?, linear(rgb8), tone))
}

/// [`cfa_drive`] for a linear color.
pub fn cfa_drive_linear(gamut: &CfaGamut, lin: Rgb, tone: &Tone) -> Rgb {
    if tone.mode == ColorMode::Gray {
        let black = luminance(gamut.black);
        let y = gray_target_y(luminance(lin), black, tone);
        let d = ((y - black) / (1.0 - black)).clamp(0.0, 1.0);
        return [d; 3];
    }
    let lab = scale_lightness(toned_oklab_linear(lin, tone), oklab(gamut.black)[0]);
    let fitted = fit(lab, |c| gamut.inside(c), tone.k_c());
    gamut.drive(from_oklab(fitted)).map(|d| d.clamp(0.0, 1.0))
}

/// Exact `palette` pattern: 16 ink indices whose average is the fitted target, sorted by
/// luminance (docs/02 step 3c). Empty if the panel is not `palette`.
pub fn palette_pattern(panel: &Panel, rgb8: [u8; 3], tone: &Tone) -> Vec<usize> {
    if panel.kind != Kind::Palette {
        return Vec::new();
    }
    palette_pattern_linear(panel, &PaletteGamut::new(panel), linear(rgb8), tone).0
}

/// [`palette_pattern`] for a linear color, with the fitted target color.
pub fn palette_pattern_linear(
    panel: &Panel,
    gamut: &PaletteGamut,
    lin: Rgb,
    tone: &Tone,
) -> (Vec<usize>, Rgb) {
    let inks: Vec<Rgb> = panel.inks.iter().map(|i| i.color).collect();
    let src = toned_oklab_linear(lin, tone);
    let neutral = tone.mode == ColorMode::Gray || chroma(src) < NEUTRAL_CHROMA;
    let black_l = oklab(gamut.black)[0];
    let target = from_oklab(fit_with(
        scale_lightness(src, black_l),
        |c| gamut.inside(c),
        tone.k_c(),
        false,
    ));
    let allowed: Vec<usize> = (0..inks.len())
        .filter(|&k| {
            !neutral
                || panel
                    .inks
                    .get(k)
                    .is_some_and(|i| i.name == "black" || i.name == "white")
        })
        .collect();
    let mut total = [0.0; 3];
    let mut picks = Vec::with_capacity(16);
    for i in 0..16 {
        let want: Rgb = std::array::from_fn(|c| target[c] * f64::from(i + 1) - total[c]);
        let mut best: Option<(f64, usize)> = None;
        for &k in &allowed {
            let Some(&ink) = inks.get(k) else { continue };
            let d = sub(ink, want);
            let e = dot(d, d);
            if best.is_none_or(|(be, _)| e < be) {
                best = Some((e, k));
            }
        }
        let Some((_, k)) = best else { break };
        picks.push(k);
        if let Some(ink) = inks.get(k) {
            total = std::array::from_fn(|c| total[c] + ink[c]);
        }
    }
    picks.sort_by(|&a, &b| {
        let la = inks.get(a).map_or(0.0, |c| luminance(*c));
        let lb = inks.get(b).map_or(0.0, |c| luminance(*c));
        la.total_cmp(&lb).then(a.cmp(&b))
    });
    (picks, target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_curve_keeps_ends_and_never_falls() {
        for contrast in [0u8, 25, 50, 75, 100] {
            let tone = Tone {
                contrast,
                ..Tone::default()
            };
            assert!(tone.bend(0.0).abs() < 1e-12 && (tone.bend(1.0) - 1.0).abs() < 1e-12);
            let mut last = -1.0;
            for i in 0..=1000 {
                let v = tone.bend(f64::from(i) / 1000.0);
                assert!(v >= last - 1e-12, "contrast {contrast} at {i}");
                last = v;
            }
        }
    }

    #[test]
    fn strength_fifty_is_neutral() {
        assert!((Tone::default().chroma_factor() - 1.0).abs() < 1e-12);
        assert!((Tone::default().bend(0.3) - 0.3).abs() < 1e-12);
    }
}
