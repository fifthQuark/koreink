// SPDX-License-Identifier: MIT OR Apache-2.0
//! Refresh policy (docs/03 "Policy"): a pure state machine. Everything it decides depends only on
//! the events it was given and the times passed in, so recorded event logs replay exactly in
//! tests, with no display.
//!
//! The compositor asks it three things: how to map the next draw ([`Policy::quality`]), how to
//! refresh the changes that came out of it ([`Policy::classify`]), and when it is due
//! ([`Policy::due`], [`Policy::settle_due`]). Input and natural breaks are told to it as they
//! happen.

use std::collections::VecDeque;
use std::time::Duration;

use inkmap::Quality;

pub use crate::ipc::Mode;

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

/// Why a refresh happens, sent with each hint so adapters can choose between waveforms of one
/// class (D46): DU or A2 for `fast`, GL16 or GCC16 for `text`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// Keys are being typed.
    Typing,
    /// Scrolling, dragging or video.
    Motion,
    /// The pen is writing.
    Pen,
    /// A menu or popup.
    Menu,
    /// A page was turned.
    Page,
    /// Redrawing fast areas in full quality after things went quiet.
    Settle,
    /// The device woke up.
    Wake,
    /// Another app came to the front, or Home was opened.
    Switch,
}

impl Why {
    /// The wire name.
    pub fn as_str(self) -> &'static str {
        match self {
            Why::Typing => "typing",
            Why::Motion => "motion",
            Why::Pen => "pen",
            Why::Menu => "menu",
            Why::Page => "page",
            Why::Settle => "settle",
            Why::Wake => "wake",
            Why::Switch => "switch",
        }
    }
}

/// Input the policy cares about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// A key was pressed, not a page key.
    Key,
    /// A finger touched the screen.
    TouchDown,
    /// The last finger lifted.
    TouchUp,
    /// The pen came near the screen.
    PenIn,
    /// The pen went away.
    PenOut,
    /// A mouse or touchpad moved the cursor.
    Pointer,
}

/// Natural breaks, where a flashing clean refresh does not disturb anyone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Break {
    /// A page was turned.
    Page,
    /// Another app came to the front.
    Switch,
    /// Home was opened.
    Home,
    /// The device woke up.
    Wake,
}

/// What one draw changed, measured by the compositor after mapping.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Change {
    /// Changed area as a share of the screen.
    pub area: f64,
    /// Every changed pixel was black or paper white, before and after.
    pub two_level: bool,
    /// Some changed pixel is colored.
    pub color: bool,
    /// Only the cursor moved (D96).
    pub pointer: bool,
}

/// How a draw's changes are to be refreshed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refresh {
    /// The class sent to the driver.
    pub class: RefreshClass,
    /// The reason, if one is known.
    pub why: Option<Why>,
    /// The changed area has color in it.
    pub color: bool,
}

impl Refresh {
    /// A refresh of `class` with no reason and no color.
    pub fn plain(class: RefreshClass) -> Refresh {
        Refresh {
            class,
            why: None,
            color: false,
        }
    }
}

/// Policy settings: the profile's `[refresh]` section plus the person's choices.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// Collect changes this long between draws.
    pub min_interval: Duration,
    /// This many large changes ...
    pub motion_count: u32,
    /// ... within this time means motion.
    pub motion_window: Duration,
    /// "Large" is this share of the screen.
    pub motion_area: f64,
    /// Quiet time before fast areas are redrawn in full quality.
    pub settle: Duration,
    /// A clean refresh is wanted after this many screens' worth of change. 0: never.
    pub full_after_area: f64,
    /// "Full clean every N pages" for readers. 0: off, `full_after_area` applies.
    pub full_every_pages: u32,
    /// The driver chooses waveforms itself (`policy = driver`, D46): no motion or settle rules
    /// here, only hints and natural breaks.
    pub driver: bool,
}

impl Config {
    /// Settings from a profile.
    pub fn from_profile(r: &inkmap::Refresh) -> Config {
        Config {
            min_interval: Duration::from_millis(r.min_interval_ms.into()),
            motion_count: r.motion_count.max(1),
            motion_window: Duration::from_millis(r.motion_window_ms.into()),
            motion_area: r.motion_area,
            settle: Duration::from_millis(r.settle_ms.into()),
            full_after_area: r.full_after_area,
            full_every_pages: 0,
            driver: r.driver_policy,
        }
    }
}

impl Default for Config {
    fn default() -> Config {
        Config::from_profile(&inkmap::Refresh::default())
    }
}

/// How long after the last key typing still counts.
const TYPING: Duration = Duration::from_millis(1000);
/// Touches are ignored this long after the pen leaves (docs/06), and no settle starts.
const PEN_AFTER: Duration = Duration::from_millis(200);
/// How long after the cursor last moved it counts as moving, as [`PEN_AFTER`] for the pen (D96).
const POINTER_AFTER: Duration = PEN_AFTER;

/// The policy's state.
#[derive(Debug, Clone)]
pub struct Policy {
    cfg: Config,
    mode: Mode,
    last_draw: Option<Duration>,
    last_change: Option<Duration>,
    large: VecDeque<Duration>,
    motion: bool,
    typing_until: Option<Duration>,
    pen: bool,
    pen_until: Option<Duration>,
    touching: bool,
    /// Areas drawn fast wait for a settle redraw.
    fast_pending: bool,
    /// The cursor moved until about then.
    pointer_until: Option<Duration>,
    area_sum: f64,
    pages: u32,
    full_wanted: bool,
    /// The reason for the next draw, from a natural break.
    next_why: Option<Why>,
    /// The app in front is for pen drawing (D102): its strokes are `fast` in every mode.
    pen_app: bool,
}

impl Policy {
    /// A policy with these settings, in Balanced mode.
    pub fn new(cfg: Config) -> Policy {
        Policy {
            cfg,
            mode: Mode::Auto,
            last_draw: None,
            last_change: None,
            large: VecDeque::new(),
            motion: false,
            typing_until: None,
            pen: false,
            pen_until: None,
            touching: false,
            fast_pending: false,
            pointer_until: None,
            area_sum: 0.0,
            pages: 0,
            full_wanted: false,
            next_why: None,
            pen_app: false,
        }
    }

    /// The settings.
    pub fn config(&self) -> &Config {
        &self.cfg
    }

    /// Change the settings, keeping the state.
    pub fn set_config(&mut self, cfg: Config) {
        self.cfg = cfg;
    }

    /// The mode now in use.
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Use `mode`, for example when another app comes to the front. True if it changed: the
    /// caller then cleans the screen once, as switching modes needs.
    pub fn set_mode(&mut self, mode: Mode) -> bool {
        let changed = mode != self.mode;
        self.mode = mode;
        if changed {
            self.motion = false;
            self.large.clear();
        }
        changed
    }

    /// Whether the app in front is for pen drawing (D102).
    pub fn set_pen_app(&mut self, on: bool) {
        self.pen_app = on;
    }

    fn pen_active(&self, now: Duration) -> bool {
        self.pen || self.pen_until.is_some_and(|t| now < t)
    }

    /// The cursor is moving, or moved a moment ago.
    fn pointing(&self, now: Duration) -> bool {
        self.pointer_until.is_some_and(|t| now < t)
    }

    fn typing(&self, now: Duration) -> bool {
        self.typing_until.is_some_and(|t| now < t)
    }

    /// True while a person is typing or writing: no flashing refresh then.
    pub fn busy(&self, now: Duration) -> bool {
        self.pen_active(now) || self.typing(now)
    }

    /// True while touches are to be ignored for palm rejection (docs/06).
    pub fn rejects_touch(&self, now: Duration) -> bool {
        self.pen_active(now)
    }

    /// True while a finger is on the screen.
    pub fn touching(&self) -> bool {
        self.touching
    }

    /// Something happened on an input device.
    pub fn input(&mut self, now: Duration, input: Input) {
        match input {
            Input::Key => self.typing_until = Some(now + TYPING),
            Input::TouchDown => self.touching = true,
            Input::TouchUp => self.touching = false,
            Input::PenIn => {
                self.pen = true;
                self.pen_until = None;
            }
            Input::PenOut => {
                self.pen = false;
                self.pen_until = Some(now + PEN_AFTER);
            }
            Input::Pointer => self.pointer_until = Some(now + POINTER_AFTER),
        }
    }

    /// A natural break happened. True if the screen should be cleaned now with a `full`
    /// refresh; the caller then draws everything and calls [`Policy::full_done`].
    pub fn natural_break(&mut self, now: Duration, b: Break) -> bool {
        self.next_why = Some(match b {
            Break::Page => Why::Page,
            Break::Switch | Break::Home => Why::Switch,
            Break::Wake => Why::Wake,
        });
        if b == Break::Wake {
            return true;
        }
        if b == Break::Page && self.cfg.full_every_pages > 0 {
            self.pages += 1;
            return self.pages >= self.cfg.full_every_pages && !self.busy(now);
        }
        self.full_wanted && !self.busy(now)
    }

    /// A `full` refresh was drawn: the ghost count starts again.
    pub fn full_done(&mut self) {
        self.full_wanted = false;
        self.area_sum = 0.0;
        self.pages = 0;
        self.fast_pending = false;
        self.motion = false;
        self.large.clear();
    }

    /// When changes collected by `now` should be drawn: at once after an idle period, while
    /// the pen writes or while the cursor moves, otherwise `min_interval` after the last draw.
    pub fn due(&self, now: Duration) -> Duration {
        if self.pen_active(now) || self.pointing(now) {
            return now;
        }
        match self.last_draw {
            Some(t) => now.max(t + self.cfg.min_interval),
            None => now,
        }
    }

    fn settle_wait(&self) -> Duration {
        match self.mode {
            Mode::Fast => self.cfg.settle * 2,
            _ => self.cfg.settle,
        }
    }

    /// When fast areas should be redrawn in full quality, if they are waiting. Never while the
    /// pen is near, and not before it has been gone a moment.
    pub fn settle_due(&self, now: Duration) -> Option<Duration> {
        if !self.fast_pending || self.cfg.driver || self.mode == Mode::Fastest {
            return None;
        }
        let mut at = self.last_change.unwrap_or(now) + self.settle_wait();
        // Not while the cursor moves either: as for the pen, after it rests.
        if let Some(t) = self.pointer_until {
            at = at.max(t + self.settle_wait());
        }
        if self.pen {
            return Some(now.max(at) + self.settle_wait());
        }
        Some(match self.pen_until {
            Some(t) => at.max(t + self.settle_wait()),
            None => at,
        })
    }

    /// How to map the next draw: two levels while in motion or in Fastest mode. Never while the
    /// pen writes or the cursor moves, whose strokes and steps keep their grays.
    pub fn quality(&self, now: Duration) -> Quality {
        if self.cfg.driver || self.mode == Mode::Quality {
            return Quality::Full;
        }
        if self.mode == Mode::Fastest
            || (self.motion && !self.pen_active(now) && !self.pointing(now))
        {
            Quality::Fast1Bit
        } else {
            Quality::Full
        }
    }

    /// The draw at `now` changed the screen as `c`: record it and choose its refresh.
    pub fn classify(&mut self, now: Duration, c: Change) -> Refresh {
        self.last_draw = Some(now);
        self.last_change = Some(now);
        if self.cfg.full_after_area > 0.0 && self.cfg.full_every_pages == 0 {
            self.area_sum += c.area;
            if self.area_sum >= self.cfg.full_after_area {
                self.full_wanted = true;
            }
        }
        let pen = self.pen_active(now);
        let typing = self.typing(now);
        if !self.cfg.driver && c.area >= self.cfg.motion_area && !pen && !typing && !c.pointer {
            self.large.push_back(now);
            while self
                .large
                .front()
                .is_some_and(|&t| now.saturating_sub(t) > self.cfg.motion_window)
            {
                self.large.pop_front();
            }
            let needed = if self.mode == Mode::Fast {
                1
            } else {
                self.cfg.motion_count
            };
            if self.large.len() >= needed as usize {
                self.motion = true;
            }
        }
        let break_why = self.next_why.take();
        // Only the cursor moved: the stylus's own path, so adapters and drivers give the cursor
        // what they give pen strokes: reason `pen`, drawn at once, `fast` (in every mode), and
        // under a driver's own policy what the pen gets there (D96).
        if c.pointer {
            let class = if self.cfg.driver {
                RefreshClass::Text
            } else {
                self.fast_pending = true;
                RefreshClass::Fast
            };
            return Refresh {
                class,
                why: Some(Why::Pen),
                color: c.color,
            };
        }
        let why = if pen {
            Some(Why::Pen)
        } else if typing {
            Some(Why::Typing)
        } else if self.motion && !self.cfg.driver {
            Some(Why::Motion)
        } else {
            break_why
        };
        let class = if self.cfg.driver {
            RefreshClass::Text
        } else {
            self.class_for(c, pen)
        };
        Refresh {
            class,
            why,
            color: c.color,
        }
    }

    fn class_for(&mut self, c: Change, pen: bool) -> RefreshClass {
        let crisp = self.mode == Mode::Quality;
        if self.mode == Mode::Fastest || (pen && self.pen_app) {
            if pen {
                self.fast_pending = true;
            }
            return RefreshClass::Fast;
        }
        if (pen || self.motion) && !crisp {
            self.fast_pending = true;
            return RefreshClass::Fast;
        }
        if c.two_level && !crisp {
            return RefreshClass::Fast;
        }
        if c.area >= self.cfg.motion_area {
            RefreshClass::Quality
        } else {
            RefreshClass::Text
        }
    }

    /// Fast areas are being redrawn in full quality now.
    pub fn settled(&mut self, now: Duration) -> Refresh {
        self.fast_pending = false;
        self.motion = false;
        self.large.clear();
        self.last_draw = Some(now);
        Refresh {
            class: RefreshClass::Quality,
            why: Some(Why::Settle),
            color: false,
        }
    }

    /// True while fast areas wait for their settle redraw.
    pub fn fast_pending(&self) -> bool {
        self.fast_pending
    }

    /// True while motion rules are active.
    pub fn in_motion(&self) -> bool {
        self.motion
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    /// One recorded event.
    enum Ev {
        In(Input),
        Brk(Break),
        Draw(Change),
    }

    /// One refresh seen while replaying: time, refresh, mapping quality, preceded by a clean.
    type Seen = (u64, Refresh, Quality, bool);

    /// Replay `log` the way the compositor does: draws at due times, settles when due. Each
    /// `Draw` stands for changes collected at that time.
    fn replay(p: &mut Policy, log: &[(u64, Ev)], until: u64) -> Vec<Seen> {
        let mut out = Vec::new();
        let mut full = false;
        let settle = |p: &mut Policy, now: Duration, out: &mut Vec<Seen>| {
            if let Some(s) = p.settle_due(now)
                && s <= now
            {
                out.push((s.as_millis() as u64, p.settled(s), Quality::Full, false));
            }
        };
        for (t, ev) in log {
            let now = ms(*t);
            settle(p, now, &mut out);
            match ev {
                Ev::In(i) => p.input(now, *i),
                Ev::Brk(b) => {
                    if p.natural_break(now, *b) {
                        p.full_done();
                        full = true;
                    }
                }
                Ev::Draw(c) => {
                    let due = p.due(now);
                    let q = p.quality(due);
                    let r = p.classify(due, *c);
                    out.push((due.as_millis() as u64, r, q, std::mem::take(&mut full)));
                }
            }
        }
        settle(p, ms(until), &mut out);
        out
    }

    fn small_text() -> Change {
        Change {
            area: 0.002,
            two_level: true,
            color: false,
            pointer: false,
        }
    }

    fn scroll() -> Change {
        Change {
            area: 0.6,
            two_level: false,
            color: false,
            pointer: false,
        }
    }

    #[test]
    fn idle_draws_at_once_busy_waits() {
        let mut p = Policy::new(Config::default());
        assert_eq!(p.due(ms(1000)), ms(1000));
        p.classify(ms(1000), small_text());
        assert_eq!(p.due(ms(1010)), ms(1120));
        assert_eq!(p.due(ms(5000)), ms(5000));
    }

    #[test]
    fn typing_is_fast_and_never_flashes() {
        let mut p = Policy::new(Config::default());
        let mut log = Vec::new();
        for i in 0..20u64 {
            log.push((1000 + i * 150, Ev::In(Input::Key)));
            log.push((1000 + i * 150 + 5, Ev::Draw(small_text())));
        }
        log.push((4500, Ev::Brk(Break::Switch)));
        let out = replay(&mut p, &log, 6000);
        assert_eq!(out.len(), 20);
        for (_, r, q, full) in &out {
            assert_eq!(r.class, RefreshClass::Fast);
            assert_eq!(r.why, Some(Why::Typing));
            assert_eq!(*q, Quality::Full);
            assert!(!full);
        }
        // Two-level changes are already final: nothing to settle.
        assert!(!p.fast_pending());
    }

    #[test]
    fn scrolling_goes_two_level_then_settles() {
        let mut p = Policy::new(Config::default());
        let mut log = vec![(900, Ev::In(Input::TouchDown))];
        for i in 0..8u64 {
            log.push((1000 + i * 130, Ev::Draw(scroll())));
        }
        log.push((2100, Ev::In(Input::TouchUp)));
        let out = replay(&mut p, &log, 4000);
        // The first large changes are drawn in full; from the third on, motion: two levels.
        assert_eq!(out[0].1.class, RefreshClass::Quality);
        assert_eq!(out[1].1.class, RefreshClass::Quality);
        assert_eq!(out[2].1.class, RefreshClass::Fast);
        assert_eq!(out[2].2, Quality::Full);
        for (_, r, q, _) in &out[3..8] {
            assert_eq!(r.class, RefreshClass::Fast);
            assert_eq!(r.why, Some(Why::Motion));
            assert_eq!(*q, Quality::Fast1Bit);
        }
        // Then one settle redraw in full quality, settle_ms after the last change.
        let (t, r, q, _) = out[8];
        assert_eq!(t, 1000 + 7 * 130 + 400);
        assert_eq!(
            (r.class, r.why, q),
            (RefreshClass::Quality, Some(Why::Settle), Quality::Full)
        );
        assert_eq!(out.len(), 9);
        assert!(!p.in_motion());
    }

    #[test]
    fn crisp_never_uses_fast() {
        let mut p = Policy::new(Config::default());
        p.set_mode(Mode::Quality);
        let mut log = vec![(500, Ev::In(Input::Key)), (510, Ev::Draw(small_text()))];
        for i in 0..6u64 {
            log.push((3000 + i * 130, Ev::Draw(scroll())));
        }
        for (_, r, q, _) in replay(&mut p, &log, 6000) {
            assert_ne!(r.class, RefreshClass::Fast);
            assert_eq!(q, Quality::Full);
        }
    }

    #[test]
    fn fastest_is_always_two_level_and_never_settles() {
        let mut p = Policy::new(Config::default());
        p.set_mode(Mode::Fastest);
        let log: Vec<_> = (0..5u64)
            .map(|i| (1000 + i * 200, Ev::Draw(scroll())))
            .collect();
        let out = replay(&mut p, &log, 9000);
        assert_eq!(out.len(), 5);
        for (_, r, q, _) in out {
            assert_eq!((r.class, q), (RefreshClass::Fast, Quality::Fast1Bit));
        }
    }

    #[test]
    fn fast_mode_starts_motion_at_once_and_settles_later() {
        let mut p = Policy::new(Config::default());
        p.set_mode(Mode::Fast);
        let log = vec![(1000, Ev::Draw(scroll())), (1200, Ev::Draw(scroll()))];
        let out = replay(&mut p, &log, 5000);
        assert_eq!(out[0].1.class, RefreshClass::Fast);
        assert_eq!(out[1].2, Quality::Fast1Bit);
        assert_eq!(out[2].0, 1200 + 800);
    }

    #[test]
    fn page_turns_clean_every_n_pages_and_not_while_typing() {
        let mut p = Policy::new(Config {
            full_every_pages: 3,
            ..Config::default()
        });
        let page = Change {
            area: 0.9,
            two_level: false,
            color: false,
            pointer: false,
        };
        let mut log = Vec::new();
        for i in 0..6u64 {
            let t = 1000 + i * 3000;
            log.push((t, Ev::Brk(Break::Page)));
            log.push((t + 10, Ev::Draw(page)));
        }
        let out = replay(&mut p, &log, 30000);
        let fulls: Vec<bool> = out.iter().map(|o| o.3).collect();
        assert_eq!(fulls, vec![false, false, true, false, false, true]);
        for (_, r, _, _) in &out {
            assert_eq!(r.why, Some(Why::Page));
            assert_eq!(r.class, RefreshClass::Quality);
        }
        // Typing holds the clean back to a later page.
        let mut p = Policy::new(p.config().clone());
        for t in [100, 200] {
            assert!(!p.natural_break(ms(t), Break::Page));
        }
        p.input(ms(250), Input::Key);
        assert!(!p.natural_break(ms(300), Break::Page));
        assert!(p.natural_break(ms(2000), Break::Page));
    }

    #[test]
    fn ghost_area_waits_for_a_natural_break() {
        let mut p = Policy::new(Config {
            full_after_area: 2.0,
            ..Config::default()
        });
        let big = Change {
            area: 0.5,
            two_level: false,
            color: false,
            pointer: false,
        };
        for i in 0..4u64 {
            p.classify(ms(1000 + i * 1000), big);
        }
        // Enough change for a clean, but only at a break, and never while writing.
        p.input(ms(5000), Input::PenIn);
        assert!(!p.natural_break(ms(5010), Break::Switch));
        p.input(ms(5100), Input::PenOut);
        assert!(!p.natural_break(ms(5200), Break::Switch));
        assert!(p.natural_break(ms(5400), Break::Home));
        p.full_done();
        assert!(!p.natural_break(ms(6000), Break::Switch));
        assert!(p.natural_break(ms(7000), Break::Wake));
    }

    #[test]
    fn video_stays_fast_until_it_stops() {
        // 25 frames a second of a picture filling a fifth of the screen.
        let mut p = Policy::new(Config::default());
        let frame = Change {
            area: 0.2,
            two_level: false,
            color: true,
            pointer: false,
        };
        let log: Vec<_> = (0..50u64)
            .map(|i| (1000 + i * 40, Ev::Draw(frame)))
            .collect();
        let out = replay(&mut p, &log, 10000);
        let fast = out
            .iter()
            .filter(|o| o.1.class == RefreshClass::Fast)
            .count();
        assert!(fast >= 45, "{fast}");
        assert!(
            out.iter()
                .all(|o| o.1.color || o.1.why == Some(Why::Settle))
        );
        assert_eq!(out.last().map(|o| o.1.why), Some(Some(Why::Settle)));
        assert_eq!(
            out.iter().filter(|o| o.1.why == Some(Why::Settle)).count(),
            1
        );
    }

    #[test]
    fn pen_draws_at_once_and_settles_after_it_leaves() {
        let mut p = Policy::new(Config::default());
        let stroke = Change {
            area: 0.001,
            two_level: false,
            color: false,
            pointer: false,
        };
        p.classify(ms(990), stroke);
        p.input(ms(1000), Input::PenIn);
        for t in [1005, 1010, 1020] {
            assert_eq!(p.due(ms(t)), ms(t));
            let r = p.classify(ms(t), stroke);
            assert_eq!((r.class, r.why), (RefreshClass::Fast, Some(Why::Pen)));
        }
        assert!(p.rejects_touch(ms(1030)));
        assert!(p.settle_due(ms(1050)).is_some_and(|t| t > ms(1050)));
        p.input(ms(1100), Input::PenOut);
        assert!(p.rejects_touch(ms(1250)));
        assert!(!p.rejects_touch(ms(1301)));
        // Settles only once the pen has been gone for a while.
        assert!(p.settle_due(ms(1100)).is_some_and(|t| t >= ms(1300)));
    }

    #[test]
    fn an_app_for_pen_drawing_draws_strokes_fast_even_in_crisp() {
        let stroke = Change {
            area: 0.001,
            two_level: false,
            color: false,
            pointer: false,
        };
        let mut p = Policy::new(Config::default());
        p.set_mode(Mode::Quality);
        p.input(ms(1000), Input::PenIn);
        assert_eq!(p.classify(ms(1000), stroke).class, RefreshClass::Text);
        p.set_pen_app(true);
        let r = p.classify(ms(1010), stroke);
        assert_eq!((r.class, r.why), (RefreshClass::Fast, Some(Why::Pen)));
        assert!(p.fast_pending(), "settled in full quality afterwards");
        // Without the pen, Crisp is Crisp.
        p.input(ms(1100), Input::PenOut);
        assert_eq!(p.classify(ms(2000), stroke).class, RefreshClass::Text);
    }

    #[test]
    fn driver_policy_only_hints() {
        let mut p = Policy::new(Config {
            driver: true,
            ..Config::default()
        });
        p.input(ms(900), Input::Key);
        let r = p.classify(ms(1000), small_text());
        assert_eq!((r.class, r.why), (RefreshClass::Text, Some(Why::Typing)));
        for i in 0..6u64 {
            assert_eq!(p.quality(ms(3000 + i * 130)), Quality::Full);
            let r = p.classify(ms(3000 + i * 130), scroll());
            assert_eq!(r.class, RefreshClass::Text);
        }
        assert_eq!(p.settle_due(ms(5000)), None);
        assert!(p.natural_break(ms(6000), Break::Wake));
    }

    #[test]
    fn a_moving_cursor_takes_the_pens_path() {
        let cursor = Change {
            area: 0.001,
            two_level: false,
            color: false,
            pointer: true,
        };
        let pen = |p: &mut Policy, at: u64| {
            p.input(ms(at), Input::PenIn);
            let r = p.classify(ms(at), cursor);
            p.input(ms(at), Input::PenOut);
            r
        };
        for mode in [Mode::Auto, Mode::Quality, Mode::Fast] {
            let mut p = Policy::new(Config::default());
            p.set_mode(mode);
            p.input(ms(0), Input::Pointer);
            assert_eq!(
                p.quality(ms(0)),
                Quality::Full,
                "{mode:?}: grays kept, as for the pen"
            );
            let r = p.classify(ms(0), cursor);
            assert_eq!(
                (r.class, r.why),
                (RefreshClass::Fast, Some(Why::Pen)),
                "{mode:?}"
            );
            assert!(p.fast_pending());
            assert!(!p.in_motion(), "the rest of the screen keeps its own rules");
            // Settles only after the mouse rests.
            assert!(p.settle_due(ms(10)).unwrap() >= ms(200) + Config::default().settle);
        }
        // The same hint a pen stroke gets.
        let mut a = Policy::new(Config::default());
        let mut b = Policy::new(Config::default());
        a.input(ms(0), Input::Pointer);
        let r = a.classify(ms(0), cursor);
        let s = pen(&mut b, 0);
        assert_eq!((r.class, r.why), (s.class, s.why));
        // Drawn at once while the mouse moves, as while the pen writes.
        let mut p = Policy::new(Config::default());
        p.classify(ms(0), small_text());
        assert_eq!(p.due(ms(20)), ms(120));
        p.input(ms(20), Input::Pointer);
        assert_eq!(p.due(ms(20)), ms(20));
        assert_eq!(p.due(ms(300)), ms(300));
        // Under a driver's own policy: what the pen gets there, and no settle pass of ours.
        let mut d = Policy::new(Config {
            driver: true,
            ..Config::default()
        });
        let mut e = Policy::new(Config {
            driver: true,
            ..Config::default()
        });
        d.input(ms(0), Input::Pointer);
        let r = d.classify(ms(0), cursor);
        let s = pen(&mut e, 0);
        assert_eq!((r.class, r.why), (s.class, s.why));
        assert_eq!(r.why, Some(Why::Pen));
        assert!(d.settle_due(ms(10)).is_none());
    }
}
