// SPDX-License-Identifier: MIT OR Apache-2.0
//! What koreink-pin reads from outside must never panic or give more tries (docs/18, docs/05 M4U).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Some(secret) = koreink_pin::read_secret(data) {
        let _ = koreink_pin::check_new(secret);
    }
    if let Ok(text) = std::str::from_utf8(data) {
        let t = koreink_pin::Tries::parse(text);
        // A damaged count never gives a try back: fewer than the most tries only from two
        // plain numbers.
        if t.wrong < koreink_pin::MAX_TRIES {
            let parts: Vec<&str> = text.split_ascii_whitespace().collect();
            assert_eq!(parts.len(), 2);
            assert_eq!(parts.first().and_then(|p| p.parse::<u32>().ok()), Some(t.wrong));
        }
        let _ = t.wait(u64::from(data.len() as u32));
        let _ = koreink_pin::matches(text, "2580");
    }
});
