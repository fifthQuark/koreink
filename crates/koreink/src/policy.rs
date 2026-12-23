// SPDX-License-Identifier: MIT OR Apache-2.0
//! Refresh policy (docs/03): a pure state machine. Milestone M2 has only the first rule, "collect";
//! classification, settling, ghost clearing and modes come in M3.

use std::time::Duration;

/// Refresh classes (docs/03), from fastest to cleanest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshClass {
    /// Two levels, some ghosting.
    Fast,
    /// All levels, no flash.
    Text,
    /// All levels, best grays.
    Quality,
    /// The whole screen flashes clean.
    Full,
}

impl RefreshClass {
    /// The wire name.
    pub fn as_str(self) -> &'static str {
        match self {
            RefreshClass::Fast => "fast",
            RefreshClass::Text => "text",
            RefreshClass::Quality => "quality",
            RefreshClass::Full => "full",
        }
    }
}

/// Decides when collected changes are drawn.
#[derive(Debug, Clone)]
pub struct Scheduler {
    min_interval: Duration,
    last_draw: Option<Duration>,
}

impl Scheduler {
    /// `min_interval` is the profile's `min_interval_ms`.
    pub fn new(min_interval: Duration) -> Scheduler {
        Scheduler {
            min_interval,
            last_draw: None,
        }
    }

    /// When changes collected by `now` should be drawn: at once after an idle period, so taps
    /// feel immediate, otherwise `min_interval` after the last draw.
    pub fn due(&self, now: Duration) -> Duration {
        match self.last_draw {
            Some(t) => now.max(t + self.min_interval),
            None => now,
        }
    }

    /// Record a draw at `now`.
    pub fn drew(&mut self, now: Duration) {
        self.last_draw = Some(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_draws_at_once_busy_waits() {
        let ms = Duration::from_millis;
        let mut s = Scheduler::new(ms(120));
        assert_eq!(s.due(ms(1000)), ms(1000));
        s.drew(ms(1000));
        assert_eq!(s.due(ms(1010)), ms(1120));
        assert_eq!(s.due(ms(5000)), ms(5000));
    }
}
