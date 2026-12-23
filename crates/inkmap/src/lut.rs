// SPDX-License-Identifier: MIT OR Apache-2.0
//! Lookup tables and the live mapping path (docs/02 "Pipeline", "Dither thresholds", "API").
//!
//! The live path is table lookup plus a dither decided only by panel position, so mapping any
//! rectangle gives exactly the bytes a full-frame map gives there.

use crate::color::{Rgb, bytes, decode, luminance, to_xrgb};
use crate::fit::{
    CfaGamut, ColorMode, PaletteGamut, Tone, cfa_drive_linear, gray_target_y,
    palette_pattern_linear,
};
use crate::profile::{CfaOutput, Dither, Kind, Panel};

/// Bins for one value (luminance or drive) between 0 and 1.
///
/// docs/02 says 256 entries for `mono`. 256 bins of linear luminance are too coarse near black,
/// where a 16-level panel's steps are smallest, so the table has 4096 (8 KB).
pub const BINS: usize = 4096;
/// Grid points per channel for `cfa`, with tetrahedral interpolation.
pub const CFA_GRID: usize = 33;
/// Grid points per channel for `palette`, nearest.
pub const PALETTE_GRID: usize = 32;

/// The 4x4 Bayer matrix. A pixel's rank `m` turns on when `(m + 0.5) / 16 < p`.
pub const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// Mapping quality (docs/03 refresh classes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    /// All levels, dithered.
    Full,
    /// Two levels, black and paper, same thresholds and `text_snap`. On `palette`, black and white
    /// ink. For the `fast` refresh class.
    Fast1Bit,
}

/// A rectangle in panel pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    /// Left.
    pub x: usize,
    /// Top.
    pub y: usize,
    /// Width.
    pub w: usize,
    /// Height.
    pub h: usize,
}

impl Rect {
    /// A rectangle.
    pub fn new(x: usize, y: usize, w: usize, h: usize) -> Rect {
        Rect { x, y, w, h }
    }

    /// This rectangle cut to a `w` by `h` frame.
    pub fn clip(&self, w: usize, h: usize) -> Rect {
        let x0 = self.x.min(w);
        let y0 = self.y.min(h);
        let x1 = self.x.saturating_add(self.w).min(w);
        let y1 = self.y.saturating_add(self.h).min(h);
        Rect {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        }
    }
}

/// Pixels to read, XRGB8888 (`0x00RRGGBB`). `stride` is in pixels.
#[derive(Debug, Clone, Copy)]
pub struct Frame<'a> {
    /// Pixels, row after row.
    pub px: &'a [u32],
    /// Pixels from one row to the next.
    pub stride: usize,
    /// Width.
    pub w: usize,
    /// Height.
    pub h: usize,
}

/// Pixels to write, XRGB8888. `stride` is in pixels.
#[derive(Debug)]
pub struct FrameMut<'a> {
    /// Pixels, row after row.
    pub px: &'a mut [u32],
    /// Pixels from one row to the next.
    pub stride: usize,
    /// Width.
    pub w: usize,
    /// Height.
    pub h: usize,
}

/// Why frames were refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameError {
    /// `stride` is less than `w`, or `px` is shorter than `stride * h`.
    BadLayout,
    /// Source and destination differ in size.
    SizeMismatch,
}

fn layout_ok(len: usize, stride: usize, w: usize, h: usize) -> bool {
    stride >= w
        && (h == 0
            || stride
                .checked_mul(h - 1)
                .and_then(|n| n.checked_add(w))
                .is_some_and(|n| n <= len))
}

impl Frame<'_> {
    fn check(&self) -> Result<(), FrameError> {
        if layout_ok(self.px.len(), self.stride, self.w, self.h) {
            Ok(())
        } else {
            Err(FrameError::BadLayout)
        }
    }
}

impl FrameMut<'_> {
    fn check(&self) -> Result<(), FrameError> {
        if layout_ok(self.px.len(), self.stride, self.w, self.h) {
            Ok(())
        } else {
            Err(FrameError::BadLayout)
        }
    }
}

/// Output for one bin: the lower and upper value, and how many of the 16 ranks show the upper.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Step {
    lo: u8,
    hi: u8,
    k: u8,
}

impl Step {
    #[inline]
    fn pick(self, rank: u8) -> u8 {
        if rank < self.k { self.hi } else { self.lo }
    }
}

/// How many ranks turn on for a fraction `p` between two levels: ranks with `(m + 0.5) / 16 < p`.
fn ranks_on(p: f64) -> u8 {
    (16.0 * p - 0.5).ceil().clamp(0.0, 16.0) as u8
}

/// Gray levels of a panel, as reflectances relative to paper, with their output bytes.
#[derive(Debug, Clone)]
struct Levels {
    y: Vec<f64>,
    black: f64,
    dither: Dither,
    snap: f64,
}

impl Levels {
    fn new(y: Vec<f64>, dither: Dither, snap: f64) -> Levels {
        let black = y.first().copied().unwrap_or(0.0);
        Levels {
            y,
            black,
            dither,
            snap,
        }
    }

    fn byte(&self, i: usize) -> u8 {
        let last = self.y.len().saturating_sub(1).max(1);
        ((i * 255 + last / 2) / last) as u8
    }

    /// Output step for target reflectance `y`.
    fn step(&self, y: f64) -> Step {
        let range = 1.0 - self.black;
        let mut y = y.clamp(self.black, 1.0);
        if y - self.black <= self.snap * range {
            y = self.black;
        } else if 1.0 - y <= self.snap * range {
            y = 1.0;
        }
        if self.dither == Dither::Driver {
            let lk = self.black.cbrt();
            let f = ((y.cbrt() - lk) / (1.0 - lk)).clamp(0.0, 1.0);
            let b = (f * 255.0).round() as u8;
            return Step { lo: b, hi: b, k: 0 };
        }
        let n = self.y.len();
        let upper = self
            .y
            .partition_point(|&v| v <= y)
            .clamp(1, n.saturating_sub(1).max(1));
        let i = upper - 1;
        let (lo, hi) = (
            self.y.get(i).copied().unwrap_or(0.0),
            self.y.get(upper).copied().unwrap_or(1.0),
        );
        let p = if hi > lo {
            ((y - lo) / (hi - lo)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if self.dither == Dither::None {
            let b = self.byte(if p > 0.5 { upper } else { i });
            return Step { lo: b, hi: b, k: 0 };
        }
        Step {
            lo: self.byte(i),
            hi: self.byte(upper),
            k: ranks_on(p),
        }
    }
}

#[derive(Debug, Clone)]
enum Body {
    /// One value per pixel from luminance: `mono`, and `cfa` with Color off.
    Gray { steps: Vec<Step> },
    /// Drive values on a 33³ grid, then one step table per drive value.
    Cfa {
        grid: Vec<[f32; 3]>,
        steps: Vec<Step>,
        mosaic: Option<Mosaic>,
    },
    /// 16 output pixels per grid point, picked by rank.
    Palette { grid: Vec<[u32; 16]> },
}

#[derive(Debug, Clone)]
struct Mosaic {
    /// Channel index per pixel in the cell, row after row.
    channel: Vec<u8>,
    w: usize,
    h: usize,
}

/// A color table for one panel and one [`Tone`].
#[derive(Debug, Clone)]
pub struct Lut {
    key: u64,
    tone: Tone,
    /// sRGB byte to linear light.
    decode: [f32; 256],
    body: Body,
    /// Two-level steps by luminance, for [`Quality::Fast1Bit`].
    fast: Vec<Step>,
    /// Output pixels for the fast path's 0 and 255.
    fast_px: [u32; 2],
}

fn gray_px(b: u8) -> u32 {
    let b = u32::from(b);
    (b << 16) | (b << 8) | b
}

fn bin_value(i: usize) -> f64 {
    i as f64 / (BINS - 1) as f64
}

/// Grid cell (low corner) per sRGB byte for the `cfa` grid.
const CFA_CELL: [u8; 256] = {
    let mut t = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        let c = i * (CFA_GRID - 1) / 255;
        t[i] = if c > CFA_GRID - 2 {
            (CFA_GRID - 2) as u8
        } else {
            c as u8
        };
        i += 1;
    }
    t
};

/// Fraction inside the cell per sRGB byte, computed as `byte * 32 / 255 - cell` in f32.
static CFA_FRAC: std::sync::LazyLock<[f32; 256]> = std::sync::LazyLock::new(|| {
    std::array::from_fn(|i| {
        let pos = i as f32 * (CFA_GRID - 1) as f32 / 255.0;
        pos - f32::from(CFA_CELL.get(i).copied().unwrap_or(0))
    })
});

/// Remembers a per-color result for recently seen source colors. Pages repeat colors a lot,
/// so this skips most interpolations. Results are the same as without it.
struct ColorCache<T> {
    keys: Vec<u32>,
    vals: Vec<T>,
}

impl<T: Copy + Default> ColorCache<T> {
    const SIZE: usize = 2048;

    fn new() -> ColorCache<T> {
        ColorCache {
            keys: vec![u32::MAX; Self::SIZE],
            vals: vec![T::default(); Self::SIZE],
        }
    }

    #[inline]
    fn get(&mut self, px: u32, compute: impl FnOnce(u32) -> T) -> T {
        let key = px & 0x00ff_ffff;
        let slot = (key.wrapping_mul(0x9e37_79b1) >> 21) as usize % Self::SIZE;
        match (self.keys.get_mut(slot), self.vals.get_mut(slot)) {
            (Some(k), Some(v)) => {
                if *k != key {
                    *k = key;
                    *v = compute(key);
                }
                *v
            }
            _ => compute(key),
        }
    }
}

#[inline]
fn bin_of(v: f32) -> usize {
    ((v.clamp(0.0, 1.0) * (BINS - 1) as f32) + 0.5) as usize
}

impl Lut {
    /// Build the table. Slow (about a second for `cfa`): run it off the main thread and cache the
    /// result with [`Lut::to_bytes`].
    pub fn build(panel: &Panel, tone: &Tone) -> Lut {
        let gray_mode = tone.mode == ColorMode::Gray;
        let fast_black = match panel.kind {
            Kind::Cfa => {
                CfaGamut::new(panel).map_or(panel.black_luminance(), |g| luminance(g.black))
            }
            _ => panel.black_luminance(),
        };
        let two = Levels::new(vec![fast_black, 1.0], Dither::De, panel.text_snap);
        let fast: Vec<Step> = (0..BINS)
            .map(|i| two.step(gray_target_y(bin_value(i), fast_black, tone)))
            .collect();

        let body = match (panel.kind, CfaGamut::new(panel)) {
            (Kind::Mono, _) => Body::Gray {
                steps: gray_steps(panel, panel.black_luminance(), tone),
            },
            (Kind::Cfa, Some(gamut)) if gray_mode => Body::Gray {
                steps: gray_steps(panel, luminance(gamut.black), tone),
            },
            (Kind::Cfa, Some(gamut)) => build_cfa(panel, &gamut, tone),
            (Kind::Palette, _) => build_palette(panel, tone),
            // Unreachable for a parsed profile: the parser refuses `cfa` without a gamut.
            (Kind::Cfa, None) => Body::Gray {
                steps: gray_steps(panel, panel.black_luminance(), tone),
            },
        };
        Lut::build_shell(panel, *tone, fast, body)
    }

    /// The tone this table was built for.
    pub fn tone(&self) -> Tone {
        self.tone
    }

    #[inline]
    fn luma_bin(&self, px: u32) -> usize {
        let [r, g, b] = bytes(px);
        let d = &self.decode;
        let y =
            0.2126 * d[usize::from(r)] + 0.7152 * d[usize::from(g)] + 0.0722 * d[usize::from(b)];
        bin_of(y)
    }

    #[inline]
    fn cfa_drive(&self, grid: &[[f32; 3]], px: u32) -> [f32; 3] {
        let [r, g, b] = bytes(px);
        let (cell, f) = (&CFA_CELL, &*CFA_FRAC);
        let base = [
            cell[usize::from(r)],
            cell[usize::from(g)],
            cell[usize::from(b)],
        ]
        .map(usize::from);
        let f = [f[usize::from(r)], f[usize::from(g)], f[usize::from(b)]];
        // Tetrahedral interpolation: walk from the low corner to the high one, moving first along
        // the axis with the largest fraction. Ties keep axis order r, g, b.
        let (o0, o1, o2) = if f[0] >= f[1] {
            if f[1] >= f[2] {
                (0, 1, 2)
            } else if f[0] >= f[2] {
                (0, 2, 1)
            } else {
                (2, 0, 1)
            }
        } else if f[0] >= f[2] {
            (1, 0, 2)
        } else if f[1] >= f[2] {
            (1, 2, 0)
        } else {
            (2, 1, 0)
        };
        let stride = [CFA_GRID * CFA_GRID, CFA_GRID, 1];
        let i0 = base[0] * stride[0] + base[1] * stride[1] + base[2];
        let i1 = i0 + stride[o0];
        let i2 = i1 + stride[o1];
        let i3 = i2 + stride[o2];
        let weights = [1.0 - f[o0], f[o0] - f[o1], f[o1] - f[o2], f[o2]];
        let mut out = [0.0f32; 3];
        for (idx, w) in [i0, i1, i2, i3].into_iter().zip(weights) {
            let v = grid.get(idx).copied().unwrap_or_default();
            for c in 0..3 {
                out[c] += w * v[c];
            }
        }
        out
    }

    /// The mapped pixel at panel position (`x`, `y`) for `px`, outside a mosaic.
    #[inline]
    fn map_px(&self, q: Quality, px: u32, x: usize, y: usize) -> u32 {
        let rank = BAYER[y & 3][x & 3];
        if q == Quality::Fast1Bit {
            let step = self
                .fast
                .get(self.luma_bin(px))
                .copied()
                .unwrap_or_default();
            return self.fast_px[usize::from(step.pick(rank) != 0)];
        }
        match &self.body {
            Body::Gray { steps } => gray_px(
                steps
                    .get(self.luma_bin(px))
                    .copied()
                    .unwrap_or_default()
                    .pick(rank),
            ),
            Body::Cfa { grid, steps, .. } => {
                let d = self.cfa_drive(grid, px);
                let ch = d.map(|v| steps.get(bin_of(v)).copied().unwrap_or_default().pick(rank));
                (u32::from(ch[0]) << 16) | (u32::from(ch[1]) << 8) | u32::from(ch[2])
            }
            Body::Palette { grid } => {
                let idx = bytes(px).map(|c| (usize::from(c) * (PALETTE_GRID - 1) + 127) / 255);
                let cell = grid.get((idx[0] * PALETTE_GRID + idx[1]) * PALETTE_GRID + idx[2]);
                cell.and_then(|c| c.get(usize::from(rank)))
                    .copied()
                    .unwrap_or_default()
            }
        }
    }

    /// The table's interpolated drive values for a pixel, on a `cfa` panel in color. For tests.
    #[doc(hidden)]
    pub fn cfa_drive_of(&self, px: u32) -> Option<[f32; 3]> {
        match &self.body {
            Body::Cfa { grid, .. } => Some(self.cfa_drive(grid, px)),
            _ => None,
        }
    }

    /// Serialize, for the table cache. The bytes include the profile's [`Panel::cache_key`].
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"KILUT1");
        out.extend_from_slice(&self.key.to_le_bytes());
        out.extend_from_slice(&[self.tone.mode as u8, self.tone.strength, self.tone.contrast]);
        let steps = |out: &mut Vec<u8>, s: &[Step]| {
            s.iter()
                .for_each(|s| out.extend_from_slice(&[s.lo, s.hi, s.k]))
        };
        steps(&mut out, &self.fast);
        match &self.body {
            Body::Gray { steps: s } => {
                out.push(0);
                steps(&mut out, s);
            }
            Body::Cfa { grid, steps: s, .. } => {
                out.push(1);
                grid.iter()
                    .flatten()
                    .for_each(|v| out.extend_from_slice(&v.to_le_bytes()));
                steps(&mut out, s);
            }
            Body::Palette { grid } => {
                out.push(2);
                grid.iter()
                    .flatten()
                    .for_each(|v| out.extend_from_slice(&v.to_le_bytes()));
            }
        }
        out
    }

    /// Read a table written by [`Lut::to_bytes`]. `None` if the bytes are damaged or were made for
    /// another profile or library version.
    pub fn from_bytes(panel: &Panel, data: &[u8]) -> Option<Lut> {
        let mut r = Reader(data);
        if r.take(6)? != b"KILUT1" {
            return None;
        }
        let key = u64::from_le_bytes(r.take(8)?.try_into().ok()?);
        if key != panel.cache_key() {
            return None;
        }
        let [mode, strength, contrast] = r.take(3)?.try_into().ok()?;
        let mode = match mode {
            0 => ColorMode::Natural,
            1 => ColorMode::Vivid,
            2 => ColorMode::Gray,
            _ => return None,
        };
        let tone = Tone {
            mode,
            strength,
            contrast,
        };
        let fast = r.steps(BINS)?;
        let body = match r.take(1)?.first()? {
            0 => Body::Gray {
                steps: r.steps(BINS)?,
            },
            1 if panel.kind == Kind::Cfa => {
                let n = CFA_GRID * CFA_GRID * CFA_GRID;
                let mut grid = Vec::with_capacity(n);
                for _ in 0..n {
                    grid.push([r.f32()?, r.f32()?, r.f32()?]);
                }
                Body::Cfa {
                    grid,
                    steps: r.steps(BINS)?,
                    mosaic: mosaic_of(panel),
                }
            }
            2 if panel.kind == Kind::Palette => {
                let n = PALETTE_GRID * PALETTE_GRID * PALETTE_GRID;
                let mut grid = Vec::with_capacity(n);
                for _ in 0..n {
                    let mut cell = [0u32; 16];
                    for v in &mut cell {
                        *v = r.u32()?;
                    }
                    grid.push(cell);
                }
                Body::Palette { grid }
            }
            _ => return None,
        };
        if !r.0.is_empty() {
            return None;
        }
        Some(Lut::build_shell(panel, tone, fast, body))
    }

    fn build_shell(panel: &Panel, tone: Tone, fast: Vec<Step>, body: Body) -> Lut {
        let out_of = |name: &str| panel.inks.iter().find(|i| i.name == name).map(|i| i.out);
        let fast_px = match panel.kind {
            Kind::Palette => [
                out_of("black").unwrap_or(0),
                out_of("white").unwrap_or(0xffffff),
            ],
            _ => [0, 0xffffff],
        };
        Lut {
            key: panel.cache_key(),
            tone,
            decode: std::array::from_fn(|i| decode(i as f64 / 255.0) as f32),
            body,
            fast,
            fast_px,
        }
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(head)
    }
    fn f32(&mut self) -> Option<f32> {
        Some(f32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn steps(&mut self, n: usize) -> Option<Vec<Step>> {
        let raw = self.take(n.checked_mul(3)?)?;
        Some(
            raw.as_chunks::<3>()
                .0
                .iter()
                .map(|&[lo, hi, k]| Step {
                    lo,
                    hi,
                    k: k.min(16),
                })
                .collect(),
        )
    }
}

fn gray_steps(panel: &Panel, black: f64, tone: &Tone) -> Vec<Step> {
    let y = match panel.kind {
        Kind::Mono => panel.level_reflectances(),
        _ => panel
            .reflectance
            .clone()
            .unwrap_or_else(|| crate::profile::even_levels(black, usize::from(panel.levels))),
    };
    let levels = Levels::new(y, panel.dither, panel.text_snap);
    (0..BINS)
        .map(|i| levels.step(gray_target_y(bin_value(i), black, tone)))
        .collect()
}

fn mosaic_of(panel: &Panel) -> Option<Mosaic> {
    if panel.kind != Kind::Cfa || panel.output != CfaOutput::Mosaic {
        return None;
    }
    let h = panel.pattern.len();
    let w = panel.pattern.first().map_or(0, Vec::len);
    let channel = panel.pattern.iter().flatten().map(|c| *c as u8).collect();
    (w > 0 && h > 0).then_some(Mosaic { channel, w, h })
}

fn build_cfa(panel: &Panel, gamut: &CfaGamut, tone: &Tone) -> Body {
    let n = CFA_GRID - 1;
    let node = |i: usize| decode(i as f64 / n as f64);
    // Each red slice is independent: build them on all cores.
    let slice = |r: usize| -> Vec<[f32; 3]> {
        let mut out = Vec::with_capacity(CFA_GRID * CFA_GRID);
        for g in 0..CFA_GRID {
            for b in 0..CFA_GRID {
                out.push(
                    cfa_drive_linear(gamut, [node(r), node(g), node(b)], tone).map(|v| v as f32),
                );
            }
        }
        out
    };
    let grid: Vec<[f32; 3]> = in_parallel(CFA_GRID, slice).into_iter().flatten().collect();
    // One step table by drive: drive d shows reflectance black + d * (1 - black) per subpixel.
    let black = luminance(gamut.black);
    let y = panel
        .reflectance
        .clone()
        .unwrap_or_else(|| crate::profile::even_levels(black, usize::from(panel.levels)));
    let levels = Levels::new(y, panel.dither, panel.text_snap);
    let steps = (0..BINS)
        .map(|i| levels.step(black + bin_value(i) * (1.0 - black)))
        .collect();
    Body::Cfa {
        grid,
        steps,
        mosaic: mosaic_of(panel),
    }
}

fn build_palette(panel: &Panel, tone: &Tone) -> Body {
    let gamut = PaletteGamut::new(panel);
    let n = PALETTE_GRID - 1;
    let node = |i: usize| decode(i as f64 / n as f64);
    let outs: Vec<u32> = panel.inks.iter().map(|i| i.out).collect();
    let inks: Vec<Rgb> = panel.inks.iter().map(|i| i.color).collect();
    let distance =
        |ink: &Rgb, target: &Rgb| -> f64 { (0..3).map(|c| (ink[c] - target[c]).powi(2)).sum() };
    let cell_for = |rgb: Rgb| -> [u32; 16] {
        let (picks, target) = palette_pattern_linear(panel, &gamut, rgb, tone);
        match panel.dither {
            Dither::De => std::array::from_fn(|m| {
                picks
                    .get(m)
                    .and_then(|&k| outs.get(k))
                    .copied()
                    .unwrap_or(0)
            }),
            Dither::Driver => [to_xrgb(target); 16],
            Dither::None => {
                let nearest = inks
                    .iter()
                    .enumerate()
                    .min_by(|(_, a), (_, b)| distance(a, &target).total_cmp(&distance(b, &target)))
                    .map(|(k, _)| k);
                [nearest.and_then(|k| outs.get(k)).copied().unwrap_or(0); 16]
            }
        }
    };
    let slice = |r: usize| -> Vec<[u32; 16]> {
        let mut out = Vec::with_capacity(PALETTE_GRID * PALETTE_GRID);
        for g in 0..PALETTE_GRID {
            for b in 0..PALETTE_GRID {
                out.push(cell_for([node(r), node(g), node(b)]));
            }
        }
        out
    };
    let grid: Vec<[u32; 16]> = in_parallel(PALETTE_GRID, slice)
        .into_iter()
        .flatten()
        .collect();
    Body::Palette { grid }
}

/// `f(0)`, `f(1)`, ... `f(n - 1)`, spread over the available cores, in order.
fn in_parallel<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let threads = std::thread::available_parallelism()
        .map_or(1, |t| t.get())
        .min(n)
        .max(1);
    if threads == 1 {
        return (0..n).map(f).collect();
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut results: Vec<(usize, T)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if i >= n {
                            break done;
                        }
                        done.push((i, f(i)));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .filter_map(|w| w.join().ok())
            .flatten()
            .collect()
    });
    if results.len() != n {
        // Only if a worker panicked, which the lints rule out: build the rest here.
        return (0..n).map(f).collect();
    }
    results.sort_by_key(|(i, _)| *i);
    results.into_iter().map(|(_, t)| t).collect()
}

/// Extra pixels `map` reads around `area`: whole filter cells on a mosaic panel, otherwise none.
/// The result is not clipped to the frame.
pub fn expand(panel: &Panel, area: Rect) -> Rect {
    let Some(m) = mosaic_of(panel) else {
        return area;
    };
    let x0 = area.x / m.w * m.w;
    let y0 = area.y / m.h * m.h;
    let x1 = area
        .x
        .saturating_add(area.w)
        .div_ceil(m.w)
        .saturating_mul(m.w);
    let y1 = area
        .y
        .saturating_add(area.h)
        .div_ceil(m.h)
        .saturating_mul(m.h);
    Rect {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    }
}

/// Map `area` of `src` into `dst` (docs/02). `area` is in panel coordinates and is clipped to the
/// frame. Pixels outside `area` are not written.
pub fn map(
    lut: &Lut,
    q: Quality,
    src: Frame<'_>,
    dst: FrameMut<'_>,
    area: Rect,
) -> Result<(), FrameError> {
    src.check()?;
    dst.check()?;
    if src.w != dst.w || src.h != dst.h {
        return Err(FrameError::SizeMismatch);
    }
    let area = area.clip(src.w, src.h);
    if area.w == 0 || area.h == 0 {
        return Ok(());
    }
    match (&lut.body, q) {
        (
            Body::Cfa {
                grid,
                steps,
                mosaic: Some(m),
            },
            Quality::Full,
        ) => map_mosaic(lut, grid, steps, m, src, dst, area),
        (
            Body::Cfa {
                grid,
                steps,
                mosaic: None,
            },
            Quality::Full,
        ) => {
            let mut cache = ColorCache::<[Step; 3]>::new();
            let steps_of = |px| {
                lut.cfa_drive(grid, px)
                    .map(|v| steps.get(bin_of(v)).copied().unwrap_or_default())
            };
            for y in area.y..area.y + area.h {
                let s = y * src.stride;
                let d = y * dst.stride;
                let (Some(srow), Some(drow)) = (
                    src.px.get(s + area.x..s + area.x + area.w),
                    dst.px.get_mut(d + area.x..d + area.x + area.w),
                ) else {
                    continue;
                };
                let ranks = BAYER[y & 3];
                for (i, (out, &px)) in drow.iter_mut().zip(srow).enumerate() {
                    let rank = ranks[(area.x + i) & 3];
                    let ch = cache.get(px, steps_of).map(|s| s.pick(rank));
                    *out = (u32::from(ch[0]) << 16) | (u32::from(ch[1]) << 8) | u32::from(ch[2]);
                }
            }
        }
        _ => {
            for y in area.y..area.y + area.h {
                let s = y * src.stride;
                let d = y * dst.stride;
                let (Some(srow), Some(drow)) = (
                    src.px.get(s + area.x..s + area.x + area.w),
                    dst.px.get_mut(d + area.x..d + area.x + area.w),
                ) else {
                    continue;
                };
                for (i, (out, &px)) in drow.iter_mut().zip(srow).enumerate() {
                    *out = lut.map_px(q, px, area.x + i, y);
                }
            }
        }
    }
    Ok(())
}

/// `cfa` mosaic: per filter cell, average the color difference (channel minus neutral) over the
/// cell, keep each pixel's own neutral part, then write the channel its filter shows. Thresholds
/// go by cell position so the pattern does not beat against the filter.
fn map_mosaic(
    lut: &Lut,
    grid: &[[f32; 3]],
    steps: &[Step],
    m: &Mosaic,
    src: Frame<'_>,
    dst: FrameMut<'_>,
    area: Rect,
) {
    let cells = expand_cells(area, m.w, m.h);
    let mut drives = vec![[0.0f32; 3]; m.w * m.h];
    let mut cache = ColorCache::<[f32; 3]>::new();
    for (cx, cy) in cells {
        let (x0, y0) = (cx * m.w, cy * m.h);
        let mut diff = [0.0f32; 3];
        let mut count = 0.0f32;
        for j in 0..m.h {
            for i in 0..m.w {
                let (x, y) = (x0 + i, y0 + j);
                let slot = j * m.w + i;
                if x >= src.w || y >= src.h {
                    continue;
                }
                let px = src.px.get(y * src.stride + x).copied().unwrap_or_default();
                let d = cache.get(px, |px| lut.cfa_drive(grid, px));
                let neutral = (d[0] + d[1] + d[2]) / 3.0;
                for c in 0..3 {
                    diff[c] += d[c] - neutral;
                }
                count += 1.0;
                if let Some(s) = drives.get_mut(slot) {
                    *s = [neutral, 0.0, 0.0];
                }
            }
        }
        if count == 0.0 {
            continue;
        }
        let diff = diff.map(|v| v / count);
        let rank = BAYER[cy & 3][cx & 3];
        for j in 0..m.h {
            for i in 0..m.w {
                let (x, y) = (x0 + i, y0 + j);
                if x < area.x || y < area.y || x >= area.x + area.w || y >= area.y + area.h {
                    continue;
                }
                let slot = j * m.w + i;
                let channel = usize::from(m.channel.get(slot).copied().unwrap_or(0)).min(2);
                let neutral = drives.get(slot).map_or(0.0, |d| d[0]);
                let v = neutral + diff[channel];
                let b = steps.get(bin_of(v)).copied().unwrap_or_default().pick(rank);
                if let Some(out) = dst.px.get_mut(y * dst.stride + x) {
                    *out = gray_px(b);
                }
            }
        }
    }
}

fn expand_cells(area: Rect, w: usize, h: usize) -> impl Iterator<Item = (usize, usize)> {
    let (cx0, cy0) = (area.x / w, area.y / h);
    let (cx1, cy1) = ((area.x + area.w).div_ceil(w), (area.y + area.h).div_ceil(h));
    (cy0..cy1).flat_map(move |cy| (cx0..cx1).map(move |cx| (cx, cy)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_on_matches_thresholds() {
        for i in 0..=1000 {
            let p = f64::from(i) / 1000.0;
            let want = (0..16).filter(|m| (f64::from(*m) + 0.5) / 16.0 < p).count() as u8;
            assert_eq!(ranks_on(p), want, "{p}");
        }
    }

    /// docs/02 test 3: a dithered tile's average is within 1/32 of a level step of the target,
    /// before `text_snap`. Continuous targets, as in the reference script.
    #[test]
    fn test3_dither_keeps_average() {
        for n in [2usize, 4, 16] {
            let y = crate::profile::even_levels(0.07, n);
            let levels = Levels::new(y.clone(), Dither::De, 0.0);
            let step_max = y.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
            let level_of = |b: u8| (usize::from(b) * (n - 1) + 127) / 255;
            for i in 0..=2000 {
                let target = y[0] + (1.0 - y[0]) * f64::from(i) / 2000.0;
                let s = levels.step(target);
                let mean = (0..16u8).map(|m| y[level_of(s.pick(m))]).sum::<f64>() / 16.0;
                // The reference allows the same tiny epsilon: at 4 levels the bound is met exactly.
                assert!(
                    (mean - target).abs() <= step_max / 32.0 + 1e-9,
                    "n={n} target={target} mean={mean}"
                );
            }
        }
    }

    #[test]
    fn bayer_is_a_permutation() {
        let mut seen = [false; 16];
        BAYER
            .iter()
            .flatten()
            .for_each(|&m| seen[usize::from(m)] = true);
        assert!(seen.iter().all(|s| *s));
    }

    #[test]
    fn clip_and_expand() {
        assert_eq!(
            Rect::new(5, 5, 100, 100).clip(50, 40),
            Rect::new(5, 5, 45, 35)
        );
        assert_eq!(Rect::new(60, 5, 10, 10).clip(50, 40).w, 0);
        assert_eq!(expand_cells(Rect::new(4, 1, 3, 3), 3, 3).count(), 2 * 2);
    }
}
