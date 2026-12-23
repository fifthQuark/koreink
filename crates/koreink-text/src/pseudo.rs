// SPDX-License-Identifier: MIT OR Apache-2.0
//! The two made-up test languages (docs/15), generated from English.

use std::borrow::Cow;

use unic_langid::LanguageIdentifier;

const SMALL: [char; 26] = [
    'å', 'ƀ', 'ç', 'ð', 'é', 'ƒ', 'ĝ', 'ĥ', 'î', 'ĵ', 'ķ', 'ļ', 'ɱ', 'ñ', 'ö', 'þ', 'ǫ', 'ŕ', 'š',
    'ţ', 'û', 'ṽ', 'ŵ', 'ẋ', 'ý', 'ž',
];
const CAPITAL: [char; 26] = [
    'Å', 'Ɓ', 'Ç', 'Ð', 'É', 'Ƒ', 'Ĝ', 'Ĥ', 'Î', 'Ĵ', 'Ķ', 'Ļ', 'Ḿ', 'Ñ', 'Ö', 'Þ', 'Ǫ', 'Ŕ', 'Š',
    'Ţ', 'Û', 'Ṽ', 'Ŵ', 'Ẋ', 'Ý', 'Ž',
];

pub(crate) fn is_test_language(tag: &LanguageIdentifier) -> bool {
    let tag = tag.to_string();
    crate::TEST_LANGUAGES.contains(&tag.as_str())
}

pub(crate) fn transform_for(tag: &LanguageIdentifier) -> Option<fn(&str) -> Cow<'_, str>> {
    match tag.to_string().as_str() {
        "en-XA" => Some(accented),
        "ar-XB" => Some(mirrored),
        _ => None,
    }
}

/// `en-XA`: every Latin letter accented, vowels doubled, padded to at least 140% of the length,
/// and wrapped in brackets so a cut-off end is easy to see.
fn accented(s: &str) -> Cow<'_, str> {
    if s.trim().is_empty() {
        return Cow::Borrowed(s);
    }
    let original = s.chars().count();
    let mut out = String::with_capacity(s.len() * 2);
    out.push('⟦');
    for c in s.chars() {
        let (small, index) = match c {
            'a'..='z' => (true, c as usize - 'a' as usize),
            'A'..='Z' => (false, c as usize - 'A' as usize),
            _ => {
                out.push(c);
                continue;
            }
        };
        let table = if small { &SMALL } else { &CAPITAL };
        let Some(&mapped) = table.get(index) else {
            out.push(c);
            continue;
        };
        out.push(mapped);
        if matches!(c, 'a' | 'e' | 'i' | 'o' | 'u') {
            out.push(mapped);
        }
    }
    let target = (original * 14).div_ceil(10) + 1;
    while out.chars().count() < target {
        out.push('·');
    }
    out.push('⟧');
    Cow::Owned(out)
}

/// `ar-XB`: English forced right to left, so it reads mirrored and finds layout that assumes a
/// direction.
fn mirrored(s: &str) -> Cow<'_, str> {
    if s.trim().is_empty() {
        return Cow::Borrowed(s);
    }
    Cow::Owned(format!("\u{202E}{s}\u{202C}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accented_is_long_and_has_no_plain_letters() {
        let s = "Open the book";
        let a = accented(s);
        assert!(a.chars().count() * 10 >= s.chars().count() * 14);
        assert!(!a.chars().any(|c| c.is_ascii_alphabetic()));
        assert!(a.starts_with('⟦') && a.ends_with('⟧'));
    }

    #[test]
    fn mirrored_wraps_in_override() {
        assert_eq!(mirrored("Back"), "\u{202E}Back\u{202C}");
        assert_eq!(mirrored(" "), " ");
    }
}
