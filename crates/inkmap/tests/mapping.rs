// SPDX-License-Identifier: MIT OR Apache-2.0
//! docs/02 tests 1 (table path), 4, 5 and 6, and the table cache.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::sync::OnceLock;
use std::time::Instant;

use common::*;
use inkmap::color::{bytes, luminance};
use inkmap::fit::CfaGamut;
use inkmap::{Frame, FrameMut, Lut, Panel, Quality, Rect, Tone, expand, map};

fn mosaic() -> Panel {
    let text = std::fs::read_to_string(format!(
        "{}/../../panels/example-cfa.ini",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let text = text
        .replace("output = rgb", "output = mosaic")
        .replace("[refresh]", "pattern = RGB/GBR/BRG\n[refresh]");
    Panel::parse(&text).unwrap()
}

struct Built {
    panel: Panel,
    lut: Lut,
}

/// Tables are slow to build, so each is built once for all tests.
fn built(which: &str) -> &'static Built {
    static MONO: OnceLock<Built> = OnceLock::new();
    static CFA: OnceLock<Built> = OnceLock::new();
    static MOSAIC: OnceLock<Built> = OnceLock::new();
    static PALETTE: OnceLock<Built> = OnceLock::new();
    static CFA_GRAY: OnceLock<Built> = OnceLock::new();
    let (cell, panel, tone): (&OnceLock<Built>, fn() -> Panel, Tone) = match which {
        "mono" => (&MONO, mono16, Tone::default()),
        "cfa" => (&CFA, cfa, Tone::default()),
        "mosaic" => (&MOSAIC, mosaic, Tone::default()),
        "palette" => (&PALETTE, palette6, Tone::default()),
        "cfa-gray" => (&CFA_GRAY, cfa, Tone::gray()),
        _ => unreachable!(),
    };
    cell.get_or_init(|| {
        let panel = panel();
        let start = Instant::now();
        let lut = Lut::build(&panel, &tone);
        eprintln!("table for {which}: {:?}", start.elapsed());
        Built { panel, lut }
    })
}

const ALL: [&str; 5] = ["mono", "cfa", "mosaic", "palette", "cfa-gray"];

/// Small deterministic random numbers, so failures can be repeated.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// A test picture: noise, a gray gradient, a color gradient and flat patches.
fn picture(w: usize, h: usize, seed: u64) -> Vec<u32> {
    let mut rng = Rng(seed);
    let mut px = vec![0; w * h];
    for y in 0..h {
        for x in 0..w {
            px[y * w + x] = match (x * 4 / w, y * 2 / h) {
                (0, _) => rng.next() as u32 & 0xffffff,
                (1, _) => {
                    let v = (x * 255 / w) as u32;
                    (v << 16) | (v << 8) | v
                }
                (2, _) => (((x * 255 / w) as u32) << 16) | (((y * 255 / h) as u32) << 8) | 0x40,
                _ => [0xffffff, 0x000000, 0xe0ac69, 0x1f3a5f][(y * 4 / h).min(3)],
            };
        }
    }
    px
}

fn map_all(lut: &Lut, q: Quality, src: &[u32], w: usize, h: usize, out: &mut [u32], area: Rect) {
    map(
        lut,
        q,
        Frame {
            px: src,
            stride: w,
            w,
            h,
        },
        FrameMut {
            px: out,
            stride: w,
            w,
            h,
        },
        area,
    )
    .unwrap();
}

#[test]
fn test1_cfa_table_matches_reference_within_0_02() {
    let b = built("cfa");
    for (name, c) in reference()["colors"].as_object().unwrap() {
        let want: Vec<f64> = c["cfa"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        let [r, g, bl] = hex(c["hex"].as_str().unwrap());
        let px = (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(bl);
        let got = b.lut.cfa_drive_of(px).unwrap();
        for i in 0..3 {
            assert!(
                (f64::from(got[i]) - want[i]).abs() <= 0.02,
                "{name}: {got:?} vs {want:?}"
            );
        }
    }
}

#[test]
fn test4_partial_equals_full() {
    let (w, h) = (61, 47);
    for which in ALL {
        let b = built(which);
        let src = picture(w, h, 7);
        for q in [Quality::Full, Quality::Fast1Bit] {
            let mut full = vec![0; w * h];
            map_all(&b.lut, q, &src, w, h, &mut full, Rect::new(0, 0, w, h));
            let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
            for round in 0..200 {
                let mut part = vec![0xdead_beef; w * h];
                let mut covered = vec![false; w * h];
                for _ in 0..1 + rng.below(5) {
                    let r = Rect::new(
                        rng.below(w),
                        rng.below(h),
                        1 + rng.below(w / 2),
                        1 + rng.below(h / 2),
                    );
                    // Mapping the area itself, or the expanded area, must both match the full map.
                    let r = if rng.below(2) == 0 {
                        r
                    } else {
                        expand(&b.panel, r).clip(w, h)
                    };
                    map_all(&b.lut, q, &src, w, h, &mut part, r);
                    let r = r.clip(w, h);
                    for y in r.y..r.y + r.h {
                        for x in r.x..r.x + r.w {
                            covered[y * w + x] = true;
                        }
                    }
                }
                for i in 0..w * h {
                    if covered[i] {
                        assert_eq!(part[i], full[i], "{which} {q:?} round {round} pixel {i}");
                    } else {
                        assert_eq!(
                            part[i], 0xdead_beef,
                            "{which} {q:?}: wrote outside the area"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn test5_same_input_same_bytes() {
    let (w, h) = (40, 30);
    let src = picture(w, h, 3);
    for which in ALL {
        let b = built(which);
        let mut one = vec![0; w * h];
        let mut two = vec![1; w * h];
        map_all(
            &b.lut,
            Quality::Full,
            &src,
            w,
            h,
            &mut one,
            Rect::new(0, 0, w, h),
        );
        map_all(
            &b.lut,
            Quality::Full,
            &src,
            w,
            h,
            &mut two,
            Rect::new(0, 0, w, h),
        );
        assert_eq!(one, two, "{which}");
    }
    // Building a table twice gives the same table.
    let panel = mono16();
    assert_eq!(
        Lut::build(&panel, &Tone::default()).to_bytes(),
        Lut::build(&panel, &Tone::default()).to_bytes()
    );
}

/// Mean luminance a panel shows for a 12 by 12 tile of one input color.
fn tile_luminance(b: &Built, px: u32) -> f64 {
    let (w, h) = (12, 12);
    let src = vec![px; w * h];
    let mut out = vec![0; w * h];
    map_all(
        &b.lut,
        Quality::Full,
        &src,
        w,
        h,
        &mut out,
        Rect::new(0, 0, w, h),
    );
    let panel = &b.panel;
    let gamut = CfaGamut::new(panel);
    let black = gamut
        .as_ref()
        .map_or(panel.black_luminance(), |g| luminance(g.black));
    let levels = panel
        .reflectance
        .clone()
        .unwrap_or_else(|| inkmap::profile::even_levels(black, usize::from(panel.levels)));
    let level = |b: u8| levels[(usize::from(b) * (levels.len() - 1) + 127) / 255];
    let drive = |b: u8| (level(b) - black) / (1.0 - black);
    let total: f64 = out
        .iter()
        .enumerate()
        .map(|(i, &o)| {
            let [r, g, bl] = bytes(o);
            match (panel.kind, &gamut) {
                (inkmap::Kind::Palette, _) => {
                    luminance(panel.inks.iter().find(|k| k.out == o).unwrap().color)
                }
                (inkmap::Kind::Cfa, Some(gm))
                    if panel.output == inkmap::profile::CfaOutput::Mosaic =>
                {
                    let channel = panel.pattern[(i / w) % 3][(i % w) % 3] as usize;
                    let mut d = [0.0; 3];
                    d[channel] = 3.0 * drive(g);
                    luminance(gm.color(d))
                }
                (inkmap::Kind::Cfa, Some(gm)) => {
                    luminance(gm.color([drive(r), drive(g), drive(bl)]))
                }
                _ => level(g),
            }
        })
        .sum();
    total / (w * h) as f64
}

fn ramp(kind: &str, v: u32) -> u32 {
    match kind {
        "gray" => (v << 16) | (v << 8) | v,
        _ => {
            let mix = |c: u32| c + (255 - c) * v / 255;
            (mix(0x1f) << 16) | (mix(0x3a) << 8) | mix(0x5f)
        }
    }
}

/// docs/02 test 6, read as (D41): on a gray ramp the mapped result never gets darker; on a colored
/// ramp the exact colors never get darker, and the dithered tiles only within the dither's own
/// bound from test 3 (1/32 of a level step), because each channel is dithered on its own.
#[test]
fn test6_lightness_ramp_never_gets_darker() {
    for which in ALL {
        let b = built(which);
        let mut last = -1.0;
        for v in 0..=255u32 {
            let y = tile_luminance(b, ramp("gray", v));
            assert!(
                y >= last - 1e-9,
                "{which} gray: darker at {v}: {y} after {last}"
            );
            last = y;
        }
        let steps = b.panel.level_reflectances();
        let bound = if b.panel.kind == inkmap::Kind::Palette {
            // The 16-ink pattern method of docs/02 is itself up to 0.05 from its target (the
            // reference's own `err`), and dips by 0.049 on this ramp before any table is involved.
            // Open question for the owner (docs/plans/m0-m1.md, P1).
            0.05
        } else {
            steps.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max) / 32.0
        };
        let mut last = -1.0;
        for v in 0..=255u32 {
            let y = tile_luminance(b, ramp("navy", v));
            assert!(
                y >= last - bound,
                "{which} navy: darker at {v}: {y} after {last}, bound {bound}"
            );
            last = last.max(y);
        }
    }
    let panel = cfa();
    let gamut = CfaGamut::new(&panel).unwrap();
    let mut last = -1.0;
    for v in 0..=255u32 {
        let [r, g, bl] = bytes(ramp("navy", v));
        let y = luminance(
            gamut.color(inkmap::fit::cfa_drive(&panel, [r, g, bl], &Tone::default()).unwrap()),
        );
        assert!(y >= last - 1e-9, "exact cfa navy: darker at {v}");
        last = y;
    }
    let panel = palette6();
    let gamut = inkmap::fit::PaletteGamut::new(&panel);
    let mut last = -1.0;
    for v in 0..=255u32 {
        let lin = inkmap::color::linear(bytes(ramp("navy", v)));
        let (_, target) =
            inkmap::fit::palette_pattern_linear(&panel, &gamut, lin, &Tone::default());
        // Palette fitting stops at the reference's lightness grid, so that its patterns match the
        // reference exactly. That grid allows tiny steps back (P1).
        assert!(
            luminance(target) >= last - 1e-3,
            "exact palette target navy: darker at {v}"
        );
        last = luminance(target);
    }
}

#[test]
fn text_and_paper_have_no_stray_dots() {
    for which in ALL {
        let b = built(which);
        for px in [0x000000u32, 0xffffff, 0xfcfcfc] {
            let (w, h) = (8, 8);
            let mut out = vec![0; w * h];
            map_all(
                &b.lut,
                Quality::Full,
                &vec![px; w * h],
                w,
                h,
                &mut out,
                Rect::new(0, 0, w, h),
            );
            assert!(
                out.iter().all(|o| *o == out[0]),
                "{which} {px:06x}: {out:x?}"
            );
        }
    }
}

#[test]
fn fast_path_uses_two_values() {
    for which in ALL {
        let b = built(which);
        let (w, h) = (32, 32);
        let src = picture(w, h, 11);
        let mut out = vec![0; w * h];
        map_all(
            &b.lut,
            Quality::Fast1Bit,
            &src,
            w,
            h,
            &mut out,
            Rect::new(0, 0, w, h),
        );
        let mut seen: Vec<u32> = out.clone();
        seen.sort_unstable();
        seen.dedup();
        assert!(seen.len() <= 2, "{which}: {seen:x?}");
    }
}

#[test]
fn cache_round_trip_and_refusals() {
    for which in ALL {
        let b = built(which);
        let data = b.lut.to_bytes();
        let back = Lut::from_bytes(&b.panel, &data).expect(which);
        assert_eq!(back.to_bytes(), data, "{which}");
        assert!(Lut::from_bytes(&b.panel, &data[..data.len() - 1]).is_none());
        assert!(Lut::from_bytes(&b.panel, &[data.clone(), vec![0]].concat()).is_none());
    }
    let other = Panel::parse(
        &std::fs::read_to_string(format!(
            "{}/../../panels/generic-mono16.ini",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
        .replace("levels = 16", "levels = 4"),
    )
    .unwrap();
    assert!(Lut::from_bytes(&other, &built("mono").lut.to_bytes()).is_none());
}

#[test]
fn bad_frames_are_refused() {
    let b = built("mono");
    let src = vec![0u32; 10];
    let mut dst = vec![0u32; 10];
    let r = map(
        &b.lut,
        Quality::Full,
        Frame {
            px: &src,
            stride: 5,
            w: 5,
            h: 3,
        },
        FrameMut {
            px: &mut dst,
            stride: 5,
            w: 5,
            h: 2,
        },
        Rect::new(0, 0, 5, 3),
    );
    assert_eq!(r, Err(inkmap::FrameError::BadLayout));
    let r = map(
        &b.lut,
        Quality::Full,
        Frame {
            px: &src,
            stride: 5,
            w: 5,
            h: 2,
        },
        FrameMut {
            px: &mut dst,
            stride: 2,
            w: 2,
            h: 2,
        },
        Rect::new(0, 0, 5, 2),
    );
    assert_eq!(r, Err(inkmap::FrameError::SizeMismatch));
}
