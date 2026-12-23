// SPDX-License-Identifier: MIT OR Apache-2.0
//! The profile parser must never panic, whatever it is given (docs/02 test 7).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        if let Ok(panel) = inkmap::Panel::parse(text) {
            let _ = panel.level_reflectances();
            let _ = panel.cache_key();
        }
    }
});
