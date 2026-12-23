// SPDX-License-Identifier: MIT OR Apache-2.0
//! docs/02 speed target: a full 1872x1404 frame, and one line of text (1404x60), per profile.
//! `cargo bench -p inkmap`. Run under `taskset -c 0` to see one core.
#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]

use criterion::{Criterion, criterion_group, criterion_main};
use inkmap::{Frame, FrameMut, Lut, Panel, Quality, Rect, Tone, map};

const W: usize = 1872;
const H: usize = 1404;

fn panel(name: &str, mosaic: bool) -> Panel {
    let path = format!("{}/../../panels/{name}.ini", env!("CARGO_MANIFEST_DIR"));
    let mut text = std::fs::read_to_string(path).unwrap();
    if mosaic {
        text = text
            .replace("output = rgb", "output = mosaic")
            .replace("[refresh]", "pattern = RGB/GBR/BRG\n[refresh]");
    }
    Panel::parse(&text).unwrap()
}

/// Mostly white page with black text-like strokes and a photo-like block.
fn page() -> Vec<u32> {
    let mut px = vec![0xffffff; W * H];
    let mut seed = 0x1234_5678u32;
    for y in 0..H {
        for x in 0..W {
            let i = y * W + x;
            if y > 900 && x < 900 {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                px[i] = ((x as u32 * 255 / 900) << 16) | ((y as u32 % 256) << 8) | (seed & 0xff);
            } else if (y / 30) % 2 == 0 && (x / 7) % 3 != 0 {
                px[i] = if (x + y) % 5 == 0 { 0x404040 } else { 0x000000 };
            }
        }
    }
    px
}

fn bench(c: &mut Criterion) {
    let src = page();
    let mut dst = vec![0u32; W * H];
    let profiles = [
        ("mono16", panel("generic-mono16", false)),
        ("cfa", panel("example-cfa", false)),
        ("cfa-mosaic", panel("example-cfa", true)),
        ("palette6", panel("example-palette6", false)),
    ];
    for (name, p) in &profiles {
        c.bench_function(&format!("build table {name}"), |b| {
            b.iter(|| Lut::build(p, &Tone::default()))
        });
        let lut = Lut::build(p, &Tone::default());
        for (q, qn) in [(Quality::Full, "full"), (Quality::Fast1Bit, "fast")] {
            for (area, an) in [
                (Rect::new(0, 0, W, H), "frame"),
                (Rect::new(0, 600, 1404, 60), "text line"),
            ] {
                c.bench_function(&format!("map {name} {qn} {an}"), |b| {
                    b.iter(|| {
                        map(
                            &lut,
                            q,
                            Frame {
                                px: &src,
                                stride: W,
                                w: W,
                                h: H,
                            },
                            FrameMut {
                                px: &mut dst,
                                stride: W,
                                w: W,
                                h: H,
                            },
                            area,
                        )
                        .unwrap()
                    })
                });
            }
        }
    }
}

criterion_group! {
    name = benches;
    config = Criterion::default().sample_size(10).measurement_time(std::time::Duration::from_secs(3));
    targets = bench
}
criterion_main!(benches);
