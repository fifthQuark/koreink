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

/// The output scale in use: one of the named sizes, or a number the shell sends, which lets the
/// shell choose its own steps (D80).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scale(
    /// Thousandths.
    u32,
);

impl Scale {
    /// The smallest scale taken.
    pub const MIN: f64 = 0.5;
    /// The largest scale taken.
    pub const MAX: f64 = 2.0;
    /// The largest size one app can have, over the size of everything (D104).
    pub const APP_MAX: f64 = 3.0;

    /// `value`, if it is a scale that can be used.
    pub fn new(value: f64) -> Option<Scale> {
        Scale::within(value, Scale::MAX)
    }

    /// `value`, if it is a size one app can have: 0.5 to 3 (D104).
    pub fn app(value: f64) -> Option<Scale> {
        Scale::within(value, Scale::APP_MAX)
    }

    fn within(value: f64, max: f64) -> Option<Scale> {
        if !(value.is_finite() && (Scale::MIN..=max).contains(&value)) {
            return None;
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "0.5 to 3 checked above"
        )]
        Some(Scale((value * 1000.0).round() as u32))
    }

    /// The output scale.
    pub fn scale(self) -> f64 {
        f64::from(self.0) / 1000.0
    }
}

impl Default for Scale {
    fn default() -> Self {
        Scale(1000)
    }
}

impl From<Size> for Scale {
    fn from(s: Size) -> Self {
        Scale::new(s.scale()).unwrap_or_default()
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
        assert_eq!(Scale::new(0.81).map(Scale::scale), Some(0.81));
        assert_eq!(Scale::new(0.1), None);
        assert_eq!(Scale::new(3.0), None);
        assert_eq!(Scale::app(3.0).map(Scale::scale), Some(3.0));
        assert_eq!(Scale::app(3.1), None);
        assert_eq!(Scale::new(f64::NAN), None);
        assert!((Scale::from(Size::Large).scale() - 1.15).abs() < 1e-9);
        assert!(Size::ALL.windows(2).all(|w| w[0].scale() < w[1].scale()));
    }
}
