// SPDX-License-Identifier: MIT OR Apache-2.0
//! Size of everything (docs/10, "Size and labels, for everyone"): the output's scale, so buttons,
//! icons and text grow together in Kore Ink and in apps.

/// One of the five sizes in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Size {
    /// 90%. May be below the 9 mm touch minimum.
    Small,
    /// As designed.
    #[default]
    Normal,
    /// 115%.
    Large,
    /// 130%.
    Larger,
    /// 150%.
    Largest,
}

impl Size {
    /// Every size, smallest first.
    pub const ALL: [Size; 5] = [
        Size::Small,
        Size::Normal,
        Size::Large,
        Size::Larger,
        Size::Largest,
    ];

    /// The output scale.
    pub fn scale(self) -> f64 {
        match self {
            Size::Small => 0.9,
            Size::Normal => 1.0,
            Size::Large => 1.15,
            Size::Larger => 1.3,
            Size::Largest => 1.5,
        }
    }

    /// The word used on the control socket and in settings.
    pub fn word(self) -> &'static str {
        match self {
            Size::Small => "small",
            Size::Normal => "normal",
            Size::Large => "large",
            Size::Larger => "larger",
            Size::Largest => "largest",
        }
    }

    /// The size named by `word`.
    pub fn from_word(word: &str) -> Option<Size> {
        Size::ALL.into_iter().find(|s| s.word() == word)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_round_trip_and_scales_grow() {
        for s in Size::ALL {
            assert_eq!(Size::from_word(s.word()), Some(s));
        }
        assert_eq!(Size::from_word("huge"), None);
        assert!(Size::ALL.windows(2).all(|w| w[0].scale() < w[1].scale()));
    }
}
