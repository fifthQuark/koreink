// SPDX-License-Identifier: MIT OR Apache-2.0
//! docs/02 test 7 on stable Rust: thousands of damaged profiles never panic, always give a line
//! number when the line is known, and the ones that still parse can be built and used.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use inkmap::{Frame, FrameMut, Lut, Panel, Quality, Rect, Tone, map};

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

const PIECES: [&str; 16] = [
    "=",
    "[",
    "]",
    "\n",
    ";",
    "#",
    " 1e309",
    " -1",
    " NaN",
    "kind = palette",
    "ink.x = 1 1 1",
    "levels = 0",
    "pattern = RG/B",
    "\u{0}",
    "é",
    "output = mosaic",
];

fn mutate(rng: &mut Rng, text: &str) -> String {
    let mut s: Vec<char> = text.chars().collect();
    for _ in 0..1 + rng.below(6) {
        let at = rng.below(s.len() + 1);
        match rng.below(4) {
            0 if !s.is_empty() => {
                s.remove(at.min(s.len() - 1));
            }
            1 => {
                let piece = PIECES[rng.below(PIECES.len())];
                s.splice(at..at, piece.chars());
            }
            2 if !s.is_empty() => {
                let i = at.min(s.len() - 1);
                s[i] = char::from(rng.below(128) as u8);
            }
            _ => {
                let end = (at + rng.below(40)).min(s.len());
                let copy: Vec<char> = s[at.min(end)..end].to_vec();
                s.splice(at.min(end)..at.min(end), copy);
                // (splice returns the removed range, which is empty here)
            }
        }
    }
    s.into_iter().collect()
}

#[test]
fn test7_damaged_profiles_never_panic() {
    let sources: Vec<String> = ["generic-mono16", "example-cfa", "example-palette6"]
        .iter()
        .map(|n| {
            std::fs::read_to_string(format!(
                "{}/../../panels/{n}.ini",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap()
        })
        .collect();
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    let (mut ok, mut bad, mut built) = (0, 0, 0);
    for round in 0..20_000 {
        let text = mutate(&mut rng, &sources[round % sources.len()]);
        match Panel::parse(&text) {
            Ok(panel) => {
                ok += 1;
                // Build and use a few of the survivors; tables are slow, so not all of them.
                if built < 12 && round % 7 == 0 {
                    built += 1;
                    let lut = Lut::build(&panel, &Tone::default());
                    let src: Vec<u32> = (0..64).map(|i| (i * 0x040404) & 0xffffff).collect();
                    let mut dst = vec![0; 64];
                    for q in [Quality::Full, Quality::Fast1Bit] {
                        map(
                            &lut,
                            q,
                            Frame {
                                px: &src,
                                stride: 8,
                                w: 8,
                                h: 8,
                            },
                            FrameMut {
                                px: &mut dst,
                                stride: 8,
                                w: 8,
                                h: 8,
                            },
                            Rect::new(0, 0, 8, 8),
                        )
                        .unwrap();
                    }
                    let mut out = vec![0; 64];
                    inkmap::simulate(
                        &panel,
                        Frame {
                            px: &dst,
                            stride: 8,
                            w: 8,
                            h: 8,
                        },
                        FrameMut {
                            px: &mut out,
                            stride: 8,
                            w: 8,
                            h: 8,
                        },
                    )
                    .unwrap();
                }
            }
            Err(e) => {
                bad += 1;
                assert!(
                    e.line <= text.lines().count(),
                    "line {} past the end",
                    e.line
                );
            }
        }
    }
    eprintln!("damaged profiles: {ok} still parse, {bad} refused, {built} built");
    assert!(ok > 100 && bad > 100);
}
