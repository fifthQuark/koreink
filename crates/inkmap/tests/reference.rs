// SPDX-License-Identifier: MIT OR Apache-2.0
//! docs/02 tests 1 and 2 against the reference script's values (tests/data/reference.json).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use common::*;
use inkmap::Tone;
use inkmap::fit::{cfa_drive, mono_target, palette_pattern};

#[test]
fn test1_mono_matches_reference_within_0_002() {
    let panel = mono16();
    for (name, c) in reference()["colors"].as_object().unwrap() {
        let want = c["mono"].as_f64().unwrap();
        let got = mono_target(&panel, hex(c["hex"].as_str().unwrap()), &Tone::default());
        assert!((got - want).abs() <= 0.002, "{name}: {got} vs {want}");
    }
}

#[test]
fn test1_cfa_matches_reference_within_0_02() {
    let panel = cfa();
    for (name, c) in reference()["colors"].as_object().unwrap() {
        let want: Vec<f64> = c["cfa"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        let got = cfa_drive(&panel, hex(c["hex"].as_str().unwrap()), &Tone::default()).unwrap();
        for i in 0..3 {
            assert!(
                (got[i] - want[i]).abs() <= 0.02,
                "{name}: {got:?} vs {want:?}"
            );
        }
    }
}

#[test]
fn palette_ink_counts_match_reference() {
    let panel = palette6();
    for (name, c) in reference()["colors"].as_object().unwrap() {
        let picks = palette_pattern(&panel, hex(c["hex"].as_str().unwrap()), &Tone::default());
        assert_eq!(picks.len(), 16);
        let mut got = std::collections::BTreeMap::new();
        for k in picks {
            *got.entry(panel.inks[k].name.clone()).or_insert(0u64) += 1;
        }
        let want: std::collections::BTreeMap<String, u64> = c["palette"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.as_u64().unwrap()))
            .collect();
        assert_eq!(got, want, "{name}");
    }
}

#[test]
fn test2_grays_stay_gray() {
    let (cfa, palette) = (cfa(), palette6());
    for tone in [
        Tone::default(),
        Tone {
            mode: inkmap::ColorMode::Vivid,
            strength: 100,
            contrast: 80,
        },
    ] {
        for v in 0..=255u8 {
            let d = cfa_drive(&cfa, [v, v, v], &tone).unwrap();
            assert!(
                (d[0] - d[1]).abs() < 1e-6 && (d[1] - d[2]).abs() < 1e-6,
                "{v}: {d:?}"
            );
            for k in palette_pattern(&palette, [v, v, v], &tone) {
                let ink = &palette.inks[k].name;
                assert!(ink == "black" || ink == "white", "{v}: {ink}");
            }
        }
    }
}
