// SPDX-License-Identifier: MIT OR Apache-2.0
//! Gestures handled by the compositor (docs/04 "Gestures").
//!
//! [`Table`] is `~/.config/koreink/gestures.toml`: one action per gesture, with optional
//! `[app.<id>]` sections. [`Matcher`] is pure: it gets touches in the coordinates of the picture
//! as the person sees it, with the time, and says what to do. Touches it is unsure about are held
//! and handed back unchanged when they turn out not to be a gesture, so the app sees the whole
//! sequence. A gesture set to Nothing is not watched, so those touches are never held.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

/// A gesture, by its name in the settings file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Gesture {
    EdgeTop,
    EdgeBottom,
    EdgeBottomHold,
    CornerBottomRight,
    CornerBottomLeft,
    TwoDown,
    TwoUp,
    TwoTap,
    SlideLeft,
}

impl Gesture {
    /// Every gesture, in the order of the table in docs/04.
    pub const ALL: [Gesture; 9] = [
        Gesture::EdgeTop,
        Gesture::EdgeBottom,
        Gesture::EdgeBottomHold,
        Gesture::CornerBottomRight,
        Gesture::CornerBottomLeft,
        Gesture::TwoDown,
        Gesture::TwoUp,
        Gesture::TwoTap,
        Gesture::SlideLeft,
    ];

    /// The name in `gestures.toml`.
    pub fn name(self) -> &'static str {
        match self {
            Gesture::EdgeTop => "edge-top",
            Gesture::EdgeBottom => "edge-bottom",
            Gesture::EdgeBottomHold => "edge-bottom-hold",
            Gesture::CornerBottomRight => "corner-bottom-right",
            Gesture::CornerBottomLeft => "corner-bottom-left",
            Gesture::TwoDown => "two-down",
            Gesture::TwoUp => "two-up",
            Gesture::TwoTap => "two-tap",
            Gesture::SlideLeft => "slide-left",
        }
    }

    fn from_name(name: &str) -> Option<Gesture> {
        Gesture::ALL.into_iter().find(|g| g.name() == name)
    }

    fn index(self) -> usize {
        self as usize
    }

    /// The standard action (docs/04).
    pub fn standard(self) -> Action {
        match self {
            Gesture::EdgeTop => Action::QuickSettings,
            Gesture::EdgeBottom => Action::Home,
            Gesture::EdgeBottomHold => Action::Recents,
            Gesture::CornerBottomRight => Action::ScreenPanel,
            Gesture::CornerBottomLeft => Action::Back,
            Gesture::TwoDown => Action::Clean,
            Gesture::TwoUp | Gesture::TwoTap | Gesture::SlideLeft => Action::None,
        }
    }
}

/// What a gesture does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    Home,
    Back,
    Recents,
    ReadingMode,
    QuickSettings,
    ScreenPanel,
    Clean,
    NextRefreshMode,
    Light,
    Dark,
    Rotate,
    Sleep,
    /// Save the screen (docs/25); the shell takes it.
    Screenshot,
    /// No input for the time in Settings > Sleep after. Not a gesture: the compositor asks this
    /// itself, and the shell sleeps unless it already is asleep.
    IdleSleep,
    App(String),
    /// Slides only: follows the finger.
    LightLevel,
    /// Slides only: follows the finger.
    WarmthLevel,
}

impl Action {
    /// Read an action name from the settings file.
    pub fn parse(text: &str) -> Option<Action> {
        Some(match text {
            "none" => Action::None,
            "home" => Action::Home,
            "back" => Action::Back,
            "recents" => Action::Recents,
            "reading-mode" => Action::ReadingMode,
            "quick-settings" => Action::QuickSettings,
            "screen-panel" => Action::ScreenPanel,
            "clean" => Action::Clean,
            "next-refresh-mode" => Action::NextRefreshMode,
            "light" => Action::Light,
            "dark" => Action::Dark,
            "rotate" => Action::Rotate,
            "sleep" => Action::Sleep,
            "screenshot" => Action::Screenshot,
            "light-level" => Action::LightLevel,
            "warmth-level" => Action::WarmthLevel,
            _ => {
                let id = text.strip_prefix("app:")?;
                if id.is_empty() || id.len() > 255 || id.chars().any(char::is_control) {
                    return None;
                }
                Action::App(id.to_owned())
            }
        })
    }

    /// The name in the settings file.
    pub fn name(&self) -> String {
        match self {
            Action::None => "none".into(),
            Action::Home => "home".into(),
            Action::Back => "back".into(),
            Action::Recents => "recents".into(),
            Action::ReadingMode => "reading-mode".into(),
            Action::QuickSettings => "quick-settings".into(),
            Action::ScreenPanel => "screen-panel".into(),
            Action::Clean => "clean".into(),
            Action::NextRefreshMode => "next-refresh-mode".into(),
            Action::Light => "light".into(),
            Action::Dark => "dark".into(),
            Action::Rotate => "rotate".into(),
            Action::Sleep => "sleep".into(),
            Action::Screenshot => "screenshot".into(),
            Action::IdleSleep => "idle-sleep".into(),
            Action::App(id) => format!("app:{id}"), // text-check: not for people (settings file key)
            Action::LightLevel => "light-level".into(),
            Action::WarmthLevel => "warmth-level".into(),
        }
    }
}

/// How wide the edges that start gestures are (docs/04 "Edge size").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum EdgeSize {
    Small,
    #[default]
    Normal,
    Large,
}

impl EdgeSize {
    /// Width in millimetres.
    pub fn mm(self) -> f64 {
        match self {
            EdgeSize::Small => 3.0,
            EdgeSize::Normal => 5.0,
            EdgeSize::Large => 8.0,
        }
    }
}

/// The actions in effect for one app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Actions([Action; 9]);

impl Actions {
    /// The action for `g`.
    pub fn get(&self, g: Gesture) -> &Action {
        self.0.get(g.index()).unwrap_or(&Action::None)
    }

    fn set(&mut self, g: Gesture, a: Action) {
        if let Some(slot) = self.0.get_mut(g.index()) {
            *slot = a;
        }
    }

    /// Whether the matcher watches `g` at all.
    pub fn watched(&self, g: Gesture) -> bool {
        *self.get(g) != Action::None
    }

    /// Every gesture off.
    pub fn none() -> Actions {
        Actions(std::array::from_fn(|_| Action::None))
    }

    /// The standard set.
    pub fn standard() -> Actions {
        Actions(Gesture::ALL.map(Gesture::standard))
    }

    /// Whether some gesture leads Home. If none does, the way out applies (docs/04).
    pub fn reaches_home(&self) -> bool {
        self.0.contains(&Action::Home)
    }
}

/// A problem in `gestures.toml`. The line is left out and the rest still works.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// The key, with its section.
    pub key: String,
}

/// The gestures settings file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    pub edge_size: EdgeSize,
    /// Gestures work over apps too, not only over Kore Ink's own pages (`in-apps`, D134). The
    /// way out (`edge-bottom` twice) works either way.
    pub in_apps: bool,
    /// A finger held still on an app is a right click, which opens its menu (docs/04).
    pub hold_right_click: bool,
    all: Actions,
    apps: HashMap<String, Actions>,
}

impl Default for Table {
    fn default() -> Self {
        Table {
            edge_size: EdgeSize::default(),
            in_apps: true,
            hold_right_click: true,
            all: Actions::standard(),
            apps: HashMap::new(),
        }
    }
}

/// The app id of Kore Ink's own pages, the shell: gestures always work over it.
pub const SHELL_APP_ID: &str = "org.koreink.Shell"; // text-check: not for people (an app id)

/// Largest settings file read, in bytes.
const MAX_FILE: usize = 64 * 1024;

impl Table {
    /// Read `gestures.toml`. Anything not understood is skipped and reported; a file that is not
    /// TOML at all gives the standard table and one problem.
    pub fn parse(text: &str) -> (Table, Vec<Problem>) {
        let mut table = Table::default();
        let mut problems = Vec::new();
        let problem = |key: &str| Problem {
            key: key.to_owned(),
        };
        if text.len() > MAX_FILE {
            return (table, vec![problem("")]);
        }
        let Ok(doc) = text.parse::<toml_edit::DocumentMut>() else {
            return (table, vec![problem("")]);
        };
        // Lines for all apps first, so app sections start from them wherever they stand.
        let mut app_sections = None;
        for (key, item) in doc.iter() {
            match key {
                "edge-size" => match item.as_str() {
                    Some("small") => table.edge_size = EdgeSize::Small,
                    Some("normal") => table.edge_size = EdgeSize::Normal,
                    Some("large") => table.edge_size = EdgeSize::Large,
                    _ => problems.push(problem(key)),
                },
                "in-apps" => match item.as_bool() {
                    Some(on) => table.in_apps = on,
                    None => problems.push(problem(key)),
                },
                "hold-right-click" => match item.as_bool() {
                    Some(on) => table.hold_right_click = on,
                    None => problems.push(problem(key)),
                },
                "app" => app_sections = Some(item),
                _ => {
                    if !read_line(&mut table.all, key, item) {
                        problems.push(problem(key));
                    }
                }
            }
        }
        if let Some(item) = app_sections {
            match item.as_table_like() {
                None => problems.push(problem("app")),
                Some(apps) => {
                    for (id, section) in apps.iter() {
                        let Some(section) = section.as_table_like() else {
                            problems.push(problem(&format!("app.{id}"))); // text-check: not for people (settings file key)
                            continue;
                        };
                        let mut actions = table.all.clone();
                        for (k, v) in section.iter() {
                            if k == "off" {
                                match v.as_bool() {
                                    Some(true) => actions = Actions::none(),
                                    Some(false) => {}
                                    None => problems.push(problem(&format!("app.{id}.off"))), // text-check: not for people (settings file key)
                                }
                            } else if !read_line(&mut actions, k, v) {
                                problems.push(problem(&format!("app.{id}.{k}"))); // text-check: not for people (settings file key)
                            }
                        }
                        table.apps.insert(id.to_owned(), actions);
                    }
                }
            }
        }
        (table, problems)
    }

    /// The actions for the app in front. With gestures off inside apps, an app other than Kore
    /// Ink's own pages gets none, and the way out still leads Home.
    pub fn for_app(&self, app: Option<&str>) -> Actions {
        if !self.in_apps && app.is_some_and(|a| a != SHELL_APP_ID) {
            return Actions::none();
        }
        app.and_then(|a| self.apps.get(a))
            .unwrap_or(&self.all)
            .clone()
    }
}

/// One `gesture = "action"` line. Slides alone may follow the finger.
fn read_line(actions: &mut Actions, key: &str, item: &toml_edit::Item) -> bool {
    let (Some(g), Some(a)) = (
        Gesture::from_name(key),
        item.as_str().and_then(Action::parse),
    ) else {
        return false;
    };
    if matches!(a, Action::LightLevel | Action::WarmthLevel) && g != Gesture::SlideLeft {
        return false;
    }
    actions.set(g, a);
    true
}

/// Where the gestures settings file is: `$XDG_CONFIG_HOME/koreink/gestures.toml`, else
/// `~/.config/koreink/gestures.toml`.
pub fn settings_path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::Path::new(&h).join(".config")))?;
    Some(base.join("koreink").join("gestures.toml"))
}

/// Read the gestures settings file. A missing file is the standard table with no problems.
pub fn load(path: &std::path::Path) -> (Table, Vec<Problem>) {
    use std::io::Read;
    let Ok(file) = std::fs::File::open(path) else {
        return (Table::default(), Vec::new());
    };
    let mut text = String::new();
    match file.take(MAX_FILE as u64 + 1).read_to_string(&mut text) {
        Ok(_) => Table::parse(&text),
        Err(_) => (Table::default(), vec![Problem { key: String::new() }]),
    }
}

/// A touch event, in the coordinates of the picture as shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Touch {
    Down {
        slot: i32,
        at: (f64, f64),
        time: u32,
    },
    Motion {
        slot: i32,
        at: (f64, f64),
        time: u32,
    },
    Up {
        slot: i32,
        time: u32,
    },
}

/// What the matcher says to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Out {
    /// Give this touch to the app.
    Deliver(Touch),
    /// A gesture was made.
    Act(Gesture, Action),
}

/// Distance a swipe from an edge must travel, in millimetres.
const SWIPE_MM: f64 = 10.0;
/// Two-finger swipes travel at least this far (docs/04).
const TWO_SWIPE_MM: f64 = 20.0;
/// Movement still counted as holding still, in millimetres.
const SLOP_MM: f64 = 2.0;
/// Corners are a quarter of the bottom edge, at least this wide (docs/04).
const CORNER_MM: f64 = 20.0;
/// Undecided two-finger touches are held at most this long (docs/04).
const TWO_WAIT: Duration = Duration::from_millis(150);
/// A swipe up from the bottom held this long is "and hold".
const HOLD: Duration = Duration::from_millis(500);
/// A touch on an edge that has not become a gesture by then goes to the app.
const EDGE_WAIT: Duration = Duration::from_secs(1);
/// The way out: two swipes up from the bottom within this time mean Home (docs/04).
const WAY_OUT: Duration = Duration::from_secs(2);

/// Size of the picture and of a millimetre on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub size: (f64, f64),
    pub px_per_mm: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Edge {
    Top,
    Bottom,
    Left,
}

#[derive(Clone, Debug, PartialEq)]
enum Phase {
    Idle,
    /// Touches go to the app until every finger is up.
    Passing,
    /// A gesture was made: the rest of the touches go nowhere.
    Swallow,
    /// One finger started on an edge.
    Edge {
        edge: Edge,
        slot: i32,
        start: (f64, f64),
        since: Duration,
        /// When it travelled far enough to be a swipe up from the bottom.
        swiped: Option<Duration>,
    },
    /// One finger is down; a second may follow.
    One {
        slot: i32,
        start: (f64, f64),
        since: Duration,
    },
    /// Two fingers are down or have just been.
    Two {
        since: Duration,
        start: [(i32, (f64, f64)); 2],
        now: [(f64, f64); 2],
        up: u8,
    },
}

/// The gesture matcher. Pure: no clock, no I/O.
#[derive(Clone, Debug)]
pub struct Matcher {
    actions: Actions,
    geometry: Geometry,
    edge_mm: f64,
    phase: Phase,
    held: Vec<Touch>,
    down: HashSet<i32>,
    last_bottom: Option<Duration>,
}

impl Matcher {
    /// A matcher with these actions on this picture.
    pub fn new(actions: Actions, geometry: Geometry, edge: EdgeSize) -> Matcher {
        Matcher {
            actions,
            geometry,
            edge_mm: edge.mm(),
            phase: Phase::Idle,
            held: Vec::new(),
            down: HashSet::new(),
            last_bottom: None,
        }
    }

    /// The app in front or its settings changed. Takes effect at the next first finger.
    pub fn set_actions(&mut self, actions: Actions, edge: EdgeSize) {
        self.actions = actions;
        self.edge_mm = edge.mm();
    }

    /// The picture turned or changed size. Touches in progress are forgotten.
    pub fn set_geometry(&mut self, geometry: Geometry) {
        self.geometry = geometry;
        self.reset();
    }

    /// Forget touches in progress, held ones included (they were cancelled).
    pub fn reset(&mut self) {
        self.phase = Phase::Idle;
        self.held.clear();
        self.down.clear();
    }

    /// The actions in effect.
    pub fn actions(&self) -> &Actions {
        &self.actions
    }

    fn mm(&self, mm: f64) -> f64 {
        mm * self.geometry.px_per_mm
    }

    /// When [`Matcher::tick`] next has something to decide.
    pub fn deadline(&self) -> Option<Duration> {
        match &self.phase {
            Phase::Edge { since, swiped, .. } => Some(match swiped {
                Some(t) => *t + HOLD,
                None => *since + EDGE_WAIT,
            }),
            Phase::One { since, .. } | Phase::Two { since, .. } => Some(*since + TWO_WAIT),
            _ => None,
        }
    }

    /// Time passed with no touch.
    pub fn tick(&mut self, now: Duration) -> Vec<Out> {
        if self.deadline().is_none_or(|d| now < d) {
            return Vec::new();
        }
        if let Phase::Edge {
            swiped: Some(_),
            start,
            ..
        } = self.phase
        {
            // Swiped up from the bottom and held: "and hold" (or the plain swipe if hold is off).
            let g = if self.in_corner(start).is_none()
                && self.actions.watched(Gesture::EdgeBottomHold)
            {
                Gesture::EdgeBottomHold
            } else {
                self.bottom_gesture(start)
            };
            return self.bottom_swipe(now, g);
        }
        self.release()
    }

    /// One touch event at `now`.
    pub fn touch(&mut self, now: Duration, t: Touch) -> Vec<Out> {
        match t {
            Touch::Down { slot, .. } => {
                self.down.insert(slot);
            }
            Touch::Up { slot, .. } => {
                self.down.remove(&slot);
            }
            Touch::Motion { .. } => {}
        }
        let out = match self.phase.clone() {
            Phase::Idle => self.first(now, t),
            Phase::Passing => vec![Out::Deliver(t)],
            Phase::Swallow => Vec::new(),
            Phase::Edge {
                edge,
                slot,
                start,
                swiped,
                ..
            } => self.on_edge(now, t, edge, slot, start, swiped),
            Phase::One { slot, start, .. } => self.on_one(now, t, slot, start),
            Phase::Two { .. } => self.on_two(t),
        };
        if self.down.is_empty() && matches!(self.phase, Phase::Passing | Phase::Swallow) {
            self.phase = Phase::Idle;
        }
        out
    }

    fn first(&mut self, now: Duration, t: Touch) -> Vec<Out> {
        let Touch::Down { slot, at, .. } = t else {
            // A finger we never saw go down: not ours to judge.
            self.phase = Phase::Passing;
            return vec![Out::Deliver(t)];
        };
        let h = self.geometry.size.1;
        let band = self.mm(self.edge_mm);
        let a = &self.actions;
        let bottom_watched = [
            Gesture::EdgeBottom,
            Gesture::EdgeBottomHold,
            Gesture::CornerBottomLeft,
            Gesture::CornerBottomRight,
        ]
        .into_iter()
        .any(|g| a.watched(g))
            || !a.reaches_home();
        let edge = if at.1 < band && a.watched(Gesture::EdgeTop) {
            Some(Edge::Top)
        } else if at.1 >= h - band && bottom_watched {
            Some(Edge::Bottom)
        } else if at.0 < band && a.watched(Gesture::SlideLeft) {
            Some(Edge::Left)
        } else {
            None
        };
        self.held.push(t);
        if let Some(edge) = edge {
            self.phase = Phase::Edge {
                edge,
                slot,
                start: at,
                since: now,
                swiped: None,
            };
            return Vec::new();
        }
        if [Gesture::TwoDown, Gesture::TwoUp, Gesture::TwoTap]
            .into_iter()
            .any(|g| a.watched(g))
        {
            self.phase = Phase::One {
                slot,
                start: at,
                since: now,
            };
            return Vec::new();
        }
        self.release()
    }

    fn on_edge(
        &mut self,
        now: Duration,
        t: Touch,
        edge: Edge,
        slot: i32,
        start: (f64, f64),
        swiped: Option<Duration>,
    ) -> Vec<Out> {
        self.held.push(t);
        let swipe = self.mm(SWIPE_MM);
        match t {
            Touch::Down { .. } => self.release(),
            Touch::Up { slot: s, .. } if s == slot => {
                if swiped.is_some() {
                    let g = self.bottom_gesture(start);
                    self.bottom_swipe(now, g)
                } else {
                    self.release()
                }
            }
            Touch::Motion { slot: s, at, .. } if s == slot => {
                let (dx, dy) = (at.0 - start.0, at.1 - start.1);
                match edge {
                    Edge::Top if dy >= swipe => self.fire(Gesture::EdgeTop),
                    Edge::Top if dx.abs() >= swipe => self.release(),
                    Edge::Left if dy.abs() >= swipe && dy.abs() > dx.abs() => {
                        self.fire(Gesture::SlideLeft)
                    }
                    Edge::Left if dx >= swipe => self.release(),
                    Edge::Bottom if swiped.is_none() && -dy >= swipe => {
                        let g = self.bottom_gesture(start);
                        if self.in_corner(start).is_some()
                            || !self.actions.watched(Gesture::EdgeBottomHold)
                        {
                            return self.bottom_swipe(now, g);
                        }
                        // Lifting or holding decides which.
                        if let Phase::Edge { swiped, .. } = &mut self.phase {
                            *swiped = Some(now);
                        }
                        Vec::new()
                    }
                    Edge::Bottom if swiped.is_none() && dx.abs() >= swipe => self.release(),
                    _ => Vec::new(),
                }
            }
            _ => Vec::new(),
        }
    }

    fn in_corner(&self, at: (f64, f64)) -> Option<Gesture> {
        let w = self.geometry.size.0;
        let corner = (w / 4.0).max(self.mm(CORNER_MM));
        if at.0 < corner {
            Some(Gesture::CornerBottomLeft)
        } else if at.0 >= w - corner {
            Some(Gesture::CornerBottomRight)
        } else {
            None
        }
    }

    fn bottom_gesture(&self, start: (f64, f64)) -> Gesture {
        self.in_corner(start).unwrap_or(Gesture::EdgeBottom)
    }

    /// A swipe up from the bottom was made. With no gesture leading Home, two within
    /// [`WAY_OUT`] mean Home whatever they are set to.
    fn bottom_swipe(&mut self, now: Duration, g: Gesture) -> Vec<Out> {
        if !self.actions.reaches_home() {
            let again = self
                .last_bottom
                .is_some_and(|t| now.saturating_sub(t) <= WAY_OUT);
            if again {
                self.last_bottom = None;
                self.held.clear();
                self.phase = Phase::Swallow;
                return vec![Out::Act(Gesture::EdgeBottom, Action::Home)];
            }
            self.last_bottom = Some(now);
        }
        if self.actions.watched(g) {
            self.fire(g)
        } else {
            self.release()
        }
    }

    fn on_one(&mut self, now: Duration, t: Touch, slot: i32, start: (f64, f64)) -> Vec<Out> {
        self.held.push(t);
        match t {
            Touch::Down { slot: s, at, .. } if s != slot => {
                self.phase = Phase::Two {
                    since: now,
                    start: [(slot, start), (s, at)],
                    now: [start, at],
                    up: 0,
                };
                Vec::new()
            }
            Touch::Motion { at, .. } if dist(at, start) <= self.mm(SLOP_MM) => Vec::new(),
            _ => self.release(),
        }
    }

    fn on_two(&mut self, t: Touch) -> Vec<Out> {
        self.held.push(t);
        let Phase::Two {
            start,
            now: mut at_now,
            mut up,
            since,
        } = self.phase.clone()
        else {
            return Vec::new();
        };
        let which = |slot: i32| start.iter().position(|(s, _)| *s == slot);
        match t {
            Touch::Down { .. } => return self.release(),
            Touch::Motion { slot, at, .. } => {
                let Some(i) = which(slot) else {
                    return self.release();
                };
                if let Some(p) = at_now.get_mut(i) {
                    *p = at;
                }
            }
            Touch::Up { slot, .. } => {
                if which(slot).is_none() {
                    return self.release();
                }
                up += 1;
            }
        }
        let [(_, s0), (_, s1)] = start;
        let [n0, n1] = at_now;
        let (d0, d1) = ((n0.0 - s0.0, n0.1 - s0.1), (n1.0 - s1.0, n1.1 - s1.1));
        let slop = self.mm(SLOP_MM);
        let far = self.mm(TWO_SWIPE_MM);
        let vertical = |d: (f64, f64)| d.1.abs() > d.0.abs();
        if vertical(d0)
            && vertical(d1)
            && d0.1.signum() == d1.1.signum()
            && d0.1.abs() >= far
            && d1.1.abs() >= far
        {
            let g = if d0.1 > 0.0 {
                Gesture::TwoDown
            } else {
                Gesture::TwoUp
            };
            return if self.actions.watched(g) {
                self.fire(g)
            } else {
                self.release()
            };
        }
        let moved = |d: (f64, f64)| d.0.hypot(d.1) > slop;
        // Fingers moving apart or together (a pinch), or one alone: the app's.
        let opposite = moved(d0) && moved(d1) && (d0.0 * d1.0 + d0.1 * d1.1) < 0.0;
        if opposite {
            return self.release();
        }
        if up >= 2 {
            return if !moved(d0) && !moved(d1) && self.actions.watched(Gesture::TwoTap) {
                self.fire(Gesture::TwoTap)
            } else {
                self.release()
            };
        }
        self.phase = Phase::Two {
            since,
            start,
            now: at_now,
            up,
        };
        Vec::new()
    }

    /// A gesture: held touches are dropped, the rest go nowhere.
    fn fire(&mut self, g: Gesture) -> Vec<Out> {
        self.held.clear();
        self.phase = if self.down.is_empty() {
            Phase::Idle
        } else {
            Phase::Swallow
        };
        vec![Out::Act(g, self.actions.get(g).clone())]
    }

    /// Not a gesture: every held touch goes to the app, in order, and so does the rest.
    fn release(&mut self) -> Vec<Out> {
        self.phase = if self.down.is_empty() {
            Phase::Idle
        } else {
            Phase::Passing
        };
        self.held.drain(..).map(Out::Deliver).collect()
    }
}

fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;

    /// A 1264×1680 picture at 300 pixels per inch, like the Go Color 7 Gen 2.
    const PPMM: f64 = 300.0 / 25.4;
    const W: f64 = 1264.0;
    const H: f64 = 1680.0;

    fn geometry() -> Geometry {
        Geometry {
            size: (W, H),
            px_per_mm: PPMM,
        }
    }

    fn mm(v: f64) -> f64 {
        v * PPMM
    }

    /// A recorded touch: milliseconds since the start, and the event.
    type Rec = (u64, Touch);

    fn down(ms: u64, slot: i32, x: f64, y: f64) -> Rec {
        (
            ms,
            Touch::Down {
                slot,
                at: (x, y),
                time: ms as u32,
            },
        )
    }
    fn mv(ms: u64, slot: i32, x: f64, y: f64) -> Rec {
        (
            ms,
            Touch::Motion {
                slot,
                at: (x, y),
                time: ms as u32,
            },
        )
    }
    fn up(ms: u64, slot: i32) -> Rec {
        (
            ms,
            Touch::Up {
                slot,
                time: ms as u32,
            },
        )
    }

    /// One finger from `a` to `b` in `steps` moves over `ms`, starting at `t0`.
    fn line(t0: u64, slot: i32, a: (f64, f64), b: (f64, f64), ms: u64, steps: u64) -> Vec<Rec> {
        let mut out = vec![down(t0, slot, a.0, a.1)];
        for i in 1..=steps {
            let f = i as f64 / steps as f64;
            out.push(mv(
                t0 + ms * i / steps,
                slot,
                a.0 + (b.0 - a.0) * f,
                a.1 + (b.1 - a.1) * f,
            ));
        }
        out.push(up(t0 + ms + 10, slot));
        out
    }

    /// Two fingers moving together, each from its start by `d`.
    fn two(
        t0: u64,
        a: (f64, f64),
        b: (f64, f64),
        da: (f64, f64),
        db: (f64, f64),
        ms: u64,
    ) -> Vec<Rec> {
        let mut out = vec![down(t0, 0, a.0, a.1), down(t0 + 20, 1, b.0, b.1)];
        let steps = 6;
        for i in 1..=steps {
            let f = i as f64 / steps as f64;
            let t = t0 + 20 + ms * i / steps;
            out.push(mv(t, 0, a.0 + da.0 * f, a.1 + da.1 * f));
            out.push(mv(t, 1, b.0 + db.0 * f, b.1 + db.1 * f));
        }
        out.push(up(t0 + 30 + ms, 0));
        out.push(up(t0 + 40 + ms, 1));
        out
    }

    /// Play a recording, ticking every 10 ms between events, as the compositor does.
    fn play(m: &mut Matcher, rec: &[Rec]) -> Vec<Out> {
        let mut out = Vec::new();
        let mut t = 0;
        for (ms, ev) in rec {
            while t < *ms {
                out.extend(m.tick(Duration::from_millis(t)));
                t += 10;
            }
            out.extend(m.touch(Duration::from_millis(*ms), *ev));
        }
        for extra in 0..300 {
            out.extend(m.tick(Duration::from_millis(t + extra * 10)));
        }
        out
    }

    fn acts(out: &[Out]) -> Vec<(Gesture, Action)> {
        out.iter()
            .filter_map(|o| match o {
                Out::Act(g, a) => Some((*g, a.clone())),
                Out::Deliver(_) => None,
            })
            .collect()
    }

    fn delivered(out: &[Out]) -> Vec<Touch> {
        out.iter()
            .filter_map(|o| match o {
                Out::Deliver(t) => Some(*t),
                Out::Act(..) => None,
            })
            .collect()
    }

    fn standard() -> Matcher {
        Matcher::new(Actions::standard(), geometry(), EdgeSize::Normal)
    }

    fn events(rec: &[Rec]) -> Vec<Touch> {
        rec.iter().map(|(_, t)| *t).collect()
    }

    #[test]
    fn swipes_from_the_edges_do_their_actions() {
        let cases = [
            (
                line(0, 0, (600.0, 5.0), (600.0, 400.0), 200, 8),
                Gesture::EdgeTop,
                Action::QuickSettings,
            ),
            (
                line(0, 0, (600.0, H - 5.0), (600.0, H - 400.0), 200, 8),
                Gesture::EdgeBottom,
                Action::Home,
            ),
            (
                line(0, 0, (W - 50.0, H - 5.0), (W - 60.0, H - 400.0), 200, 8),
                Gesture::CornerBottomRight,
                Action::ScreenPanel,
            ),
            (
                line(0, 0, (50.0, H - 5.0), (60.0, H - 400.0), 200, 8),
                Gesture::CornerBottomLeft,
                Action::Back,
            ),
        ];
        for (rec, g, a) in cases {
            let out = play(&mut standard(), &rec);
            assert_eq!(acts(&out), vec![(g, a)], "{}", g.name());
            assert!(
                delivered(&out).is_empty(),
                "{}: a gesture reaches no app",
                g.name()
            );
        }
    }

    #[test]
    fn swipe_up_and_hold_opens_recents() {
        let mut rec = vec![down(0, 0, 600.0, H - 4.0)];
        for i in 1..=6 {
            rec.push(mv(i * 30, 0, 600.0, H - 4.0 - 60.0 * i as f64));
        }
        rec.push(up(900, 0));
        let out = play(&mut standard(), &rec);
        assert_eq!(acts(&out), vec![(Gesture::EdgeBottomHold, Action::Recents)]);
    }

    #[test]
    fn touches_away_from_the_edges_reach_the_app_unchanged() {
        // One finger scrolling in the middle: held for the two-finger wait, then passed on whole.
        let rec = line(0, 0, (600.0, 900.0), (600.0, 500.0), 300, 10);
        let out = play(&mut standard(), &rec);
        assert!(acts(&out).is_empty());
        assert_eq!(delivered(&out), events(&rec));
    }

    #[test]
    fn a_tap_on_an_edge_reaches_the_app() {
        let rec = vec![down(0, 0, 600.0, 3.0), up(60, 0)];
        let out = play(&mut standard(), &rec);
        assert!(acts(&out).is_empty());
        assert_eq!(delivered(&out), events(&rec));
    }

    #[test]
    fn a_sideways_drag_along_the_top_reaches_the_app() {
        let rec = line(0, 0, (100.0, 10.0), (900.0, 20.0), 300, 10);
        let out = play(&mut standard(), &rec);
        assert!(acts(&out).is_empty());
        assert_eq!(delivered(&out), events(&rec));
    }

    #[test]
    fn two_finger_swipe_down_cleans_the_screen() {
        let d = (0.0, mm(30.0));
        let rec = two(0, (400.0, 600.0), (800.0, 600.0), d, d, 120);
        let out = play(&mut standard(), &rec);
        assert_eq!(acts(&out), vec![(Gesture::TwoDown, Action::Clean)]);
        assert!(delivered(&out).is_empty());
    }

    #[test]
    fn pinch_zoom_reaches_the_app() {
        // Fingers moving apart, quickly and slowly: either way the app gets every event in order.
        for ms in [100, 600] {
            let rec = two(
                0,
                (500.0, 800.0),
                (700.0, 800.0),
                (-mm(25.0), 0.0),
                (mm(25.0), 0.0),
                ms,
            );
            let out = play(&mut standard(), &rec);
            assert!(acts(&out).is_empty(), "{ms} ms");
            assert_eq!(delivered(&out), events(&rec), "{ms} ms");
        }
        // A pinch along the vertical, too.
        let rec = two(
            0,
            (600.0, 700.0),
            (600.0, 900.0),
            (0.0, -mm(25.0)),
            (0.0, mm(25.0)),
            100,
        );
        let out = play(&mut standard(), &rec);
        assert!(acts(&out).is_empty());
        assert_eq!(delivered(&out), events(&rec));
    }

    #[test]
    fn a_slow_two_finger_scroll_goes_to_the_app() {
        // 20 mm, but over a second: not decided within 150 ms, so it is the app's.
        let d = (0.0, mm(25.0));
        let rec = two(0, (400.0, 600.0), (800.0, 600.0), d, d, 1000);
        let out = play(&mut standard(), &rec);
        assert!(acts(&out).is_empty());
        assert_eq!(delivered(&out), events(&rec));
    }

    #[test]
    fn nothing_is_held_when_nothing_is_watched() {
        let mut m = Matcher::new(Actions::none(), geometry(), EdgeSize::Normal);
        // Without Home the bottom edge is still watched for the way out; everything else is not.
        for t in [
            Touch::Down {
                slot: 0,
                at: (600.0, 900.0),
                time: 0,
            },
            Touch::Motion {
                slot: 0,
                at: (600.0, 850.0),
                time: 5,
            },
            Touch::Down {
                slot: 1,
                at: (700.0, 2.0),
                time: 6,
            },
            Touch::Up { slot: 0, time: 9 },
            Touch::Up { slot: 1, time: 9 },
        ] {
            assert_eq!(m.touch(Duration::ZERO, t), vec![Out::Deliver(t)]);
        }
    }

    #[test]
    fn with_every_gesture_set_to_nothing_home_can_still_be_reached() {
        let (table, problems) = Table::parse(
            &Gesture::ALL
                .iter()
                .map(|g| format!("{} = \"none\"\n", g.name()))
                .collect::<String>(),
        );
        assert!(problems.is_empty());
        let mut m = Matcher::new(table.for_app(None), geometry(), EdgeSize::Normal);
        let swipe = |t0| line(t0, 0, (600.0, H - 5.0), (600.0, H - 400.0), 150, 6);
        // The first swipe is the app's; the second within two seconds is Home.
        let mut rec = swipe(0);
        rec.extend(swipe(1200));
        let out = play(&mut m, &rec);
        assert_eq!(acts(&out), vec![(Gesture::EdgeBottom, Action::Home)]);
        assert_eq!(delivered(&out), events(&swipe(0)));
        // Two swipes too far apart are both the app's.
        let mut m = Matcher::new(table.for_app(None), geometry(), EdgeSize::Normal);
        let mut rec = swipe(0);
        rec.extend(swipe(2600));
        assert!(acts(&play(&mut m, &rec)).is_empty());
        // The same for an app that turned gestures off.
        let (table, _) = Table::parse("[app.\"org.example.Draw\"]\noff = true\n");
        let mut m = Matcher::new(
            table.for_app(Some("org.example.Draw")),
            geometry(),
            EdgeSize::Normal,
        );
        let mut rec = swipe(0);
        rec.extend(swipe(1000));
        assert_eq!(
            acts(&play(&mut m, &rec)),
            vec![(Gesture::EdgeBottom, Action::Home)]
        );
    }

    #[test]
    fn the_settings_file_is_read_line_by_line() {
        let (table, problems) = Table::parse(
            "edge-size = \"large\"\n\
             two-tap = \"rotate\"\n\
             slide-left = \"light-level\"\n\
             edge-top = \"light-level\"\n\
             two-up = \"app:org.koreader.KOReader\"\n\
             bogus = \"home\"\n\
             [app.\"org.example.Game\"]\n\
             edge-top = \"none\"\n",
        );
        assert_eq!(table.edge_size, EdgeSize::Large);
        let all = table.for_app(None);
        assert_eq!(*all.get(Gesture::TwoTap), Action::Rotate);
        assert_eq!(*all.get(Gesture::SlideLeft), Action::LightLevel);
        assert_eq!(*all.get(Gesture::EdgeTop), Action::QuickSettings);
        assert_eq!(
            *all.get(Gesture::TwoUp),
            Action::App("org.koreader.KOReader".into())
        );
        assert_eq!(
            problems,
            vec![
                Problem {
                    key: "edge-top".into()
                },
                Problem {
                    key: "bogus".into()
                }
            ]
        );
        let game = table.for_app(Some("org.example.Game"));
        assert_eq!(*game.get(Gesture::EdgeTop), Action::None);
        assert_eq!(
            *game.get(Gesture::TwoTap),
            Action::Rotate,
            "app sections start from the lines for all"
        );
        // Not TOML at all: the standard table.
        let (table, problems) = Table::parse("[[[");
        assert_eq!(table, Table::default());
        assert_eq!(problems.len(), 1);
    }

    #[test]
    fn gestures_can_be_kept_to_kore_inks_own_pages() {
        let (table, problems) = Table::parse("in-apps = false\ntwo-tap = \"rotate\"\n");
        assert!(problems.is_empty());
        assert!(!table.in_apps);
        // Over the shell, and with no app in front, gestures work.
        assert_eq!(*table.for_app(None).get(Gesture::TwoTap), Action::Rotate);
        assert_eq!(
            *table.for_app(Some(SHELL_APP_ID)).get(Gesture::EdgeTop),
            Action::QuickSettings
        );
        // Over an app, none, so the app gets every touch, and the way out still leads Home.
        let app = table.for_app(Some("org.example.Draw"));
        assert_eq!(app, Actions::none());
        assert!(!app.reaches_home());
        let (bad, problems) = Table::parse("in-apps = \"no\"\n");
        assert!(bad.in_apps);
        assert_eq!(
            problems,
            vec![Problem {
                key: "in-apps".into()
            }]
        );
    }

    #[test]
    fn hostile_files_never_panic() {
        for text in [
            "app = 3",
            "[app]\nx = 1",
            "edge-top = 4",
            "edge-top = \"app:\"",
            "[app.\"\"]\noff = \"yes\"",
            "edge-size = [1, 2]",
        ] {
            let _ = Table::parse(text);
        }
        let big = "a".repeat(MAX_FILE + 1);
        assert_eq!(Table::parse(&big).1.len(), 1);
    }
}
