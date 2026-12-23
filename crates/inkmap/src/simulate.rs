// SPDX-License-Identifier: MIT OR Apache-2.0
//! How a mapped frame should look on the panel (docs/01 "Simulation"): the panel's gray paper,
//! its real gray levels, weak colors and, on mosaic panels, the filter pattern.

use crate::color::{Rgb, bytes, luminance, to_xrgb};
use crate::fit::CfaGamut;
use crate::lut::{Frame, FrameError, FrameMut};
use crate::profile::{CfaOutput, Dither, Kind, Panel};

/// Reflectance (relative to paper) shown for an output byte.
fn reflectance(panel: &Panel, levels: &[f64], black: f64, b: u8) -> f64 {
    if panel.dither == Dither::Driver {
        let lk = black.cbrt();
        return (lk + (1.0 - lk) * f64::from(b) / 255.0).powi(3);
    }
    let last = levels.len().saturating_sub(1);
    let i = (usize::from(b) * last + 127) / 255;
    levels.get(i).copied().unwrap_or(1.0)
}

fn on_paper(panel: &Panel, c: Rgb) -> u32 {
    to_xrgb(std::array::from_fn(|i| c[i].max(0.0) * panel.paper[i]))
}

/// Draw `mapped` as the panel would show it into `out`, which has the same size.
pub fn simulate(panel: &Panel, mapped: Frame<'_>, out: FrameMut<'_>) -> Result<(), FrameError> {
    let ok = |len: usize, stride: usize| {
        stride >= mapped.w && (mapped.h == 0 || stride * (mapped.h - 1) + mapped.w <= len)
    };
    if !ok(mapped.px.len(), mapped.stride) || !ok(out.px.len(), out.stride) {
        return Err(FrameError::BadLayout);
    }
    if mapped.w != out.w || mapped.h != out.h {
        return Err(FrameError::SizeMismatch);
    }
    let gamut = CfaGamut::new(panel);
    let black = match &gamut {
        Some(g) => luminance(g.black),
        None => panel.black_luminance(),
    };
    let levels = panel
        .reflectance
        .clone()
        .unwrap_or_else(|| crate::profile::even_levels(black, usize::from(panel.levels)));
    let drive = |b: u8| {
        let y = reflectance(panel, &levels, black, b);
        ((y - black) / (1.0 - black)).clamp(0.0, 1.0)
    };
    for y in 0..mapped.h {
        for x in 0..mapped.w {
            let Some(&px) = mapped.px.get(y * mapped.stride + x) else {
                continue;
            };
            let [r, g, b] = bytes(px);
            let color: Rgb = match (panel.kind, &gamut) {
                (Kind::Mono, _) => [reflectance(panel, &levels, black, g); 3],
                (Kind::Cfa, Some(gamut)) if panel.output == CfaOutput::Mosaic => {
                    let row = panel.pattern.get(y % panel.pattern.len().max(1));
                    let channel = row
                        .and_then(|r| r.get(x % r.len().max(1)))
                        .map_or(0, |c| *c as usize);
                    // One subpixel carries a third of its cell's light.
                    let mut d = [0.0; 3];
                    if let Some(slot) = d.get_mut(channel) {
                        *slot = 3.0 * drive(g);
                    }
                    gamut.color(d)
                }
                (Kind::Cfa, Some(gamut)) => gamut.color([drive(r), drive(g), drive(b)]),
                (Kind::Palette, _) => {
                    let nearest = panel.inks.iter().min_by_key(|ink| {
                        let o = bytes(ink.out);
                        let [dr, dg, db] =
                            [0, 1, 2].map(|i| i32::from(o[i]) - i32::from([r, g, b][i]));
                        dr * dr + dg * dg + db * db
                    });
                    nearest.map_or([1.0; 3], |ink| ink.color)
                }
                (Kind::Cfa, None) => [reflectance(panel, &levels, black, g); 3],
            };
            if let Some(slot) = out.px.get_mut(y * out.stride + x) {
                *slot = on_paper(panel, color);
            }
        }
    }
    Ok(())
}
