// SPDX-License-Identifier: MIT OR Apache-2.0
//! The shell's side of the compositor's control socket (docs/01, "Control socket"): one JSON
//! object per line each way.
//!
//! Commands use a short connection of their own. [`subscribe`] keeps one connection open and
//! hands each state and ask to a callback from GTK's main loop, so nothing polls (docs/08).

use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use gtk4::gio::prelude::SocketExtManual;
use gtk4::{gio, glib};
use serde_json::{Value, json};

/// Longest line read from the compositor. A longer one is skipped.
pub const MAX_LINE: usize = 1 << 20;

/// How long a command may wait for its reply.
const REPLY_WAIT: Duration = Duration::from_secs(2);

/// The socket path: `KOREINK_SOCKET`, or `koreink.sock` in `XDG_RUNTIME_DIR`. The same rule as
/// the compositor's.
pub fn socket_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("KOREINK_SOCKET").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|d| !d.is_empty())
        .map(|d| PathBuf::from(d).join("koreink.sock"))
}

/// Why a command did not work. Codes, not text: the caller words them for people.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// No socket path, or nothing listening.
    NoCompositor,
    /// The compositor answered with this error code.
    Refused(String),
    /// The reply was missing or not JSON.
    BadReply,
}

/// Reading mode's lock as the compositor reports it (docs/18).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Lock {
    /// Locked now.
    pub locked: bool,
    /// The lock lets the person read, as Reading mode does. Otherwise only the PIN pad shows
    /// (D145).
    pub reading: bool,
    /// A PIN or password is being checked.
    pub checking: bool,
    /// The last one was wrong.
    pub wrong: bool,
    /// The last one could not be checked.
    pub failed: bool,
    /// Apps waiting hidden.
    pub hidden: u32,
}

/// What the compositor reports (docs/01 `get-state`). Fields the shell does not use are left out.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct State {
    /// `mono`, `cfa` or `palette`.
    pub kind: String,
    /// `none` on a black-and-white panel, otherwise `auto` or `off`.
    pub color: String,
    /// The refresh mode for all apps: `auto`, `quality`, `fast` or `fastest`.
    pub mode: String,
    /// Degrees clockwise.
    pub rotation: u32,
    /// The panel's real gray levels, 0 to 1, darkest first.
    pub levels: Vec<f64>,
    /// The app in front, if any.
    pub focused_app: Option<String>,
    /// The title of the window in front, if any.
    pub focused_title: Option<String>,
    /// Every window, in the compositor's order.
    pub windows: Vec<Window>,
    /// No touch, keys or pen for 5 minutes.
    pub idle: bool,
    /// A clean refresh is under way: plain screens, then the picture (D83).
    pub cleaning: bool,
    /// The cover: `Some(true)` closed, `Some(false)` open, `None` when there is no cover sensor.
    pub cover: Option<bool>,
    /// Reading mode's lock, held by the compositor (docs/18).
    pub lock: Lock,
    /// The color mode for all apps: `natural`, `vivid` or `gray`.
    pub tone: String,
    /// Color strength, 0 to 100.
    pub strength: u8,
    /// Contrast, 0 to 100.
    pub contrast: u8,
    /// A full clean every this many page turns in readers; 0 off.
    pub clean_every: u32,
    /// Page turn buttons (docs/04).
    pub buttons: PageButtons,
    /// Pen devices and calibration (docs/06).
    pub pen: PenState,
    /// Mice and touchpads (D96).
    pub mouse: Mouse,
    /// The window in front asked to fill the whole screen, so the bar is hidden.
    pub full_screen: bool,
    /// The app in front's own refresh mode, when it has one.
    pub app_mode: Option<String>,
    /// The app in front's own colors (mode, strength, contrast), when it has them.
    pub app_tone: Option<(String, u8, u8)>,
    /// Pen drawing from the start, for all apps (D102).
    pub pen_drawing: bool,
    /// The app in front's own choice of pen drawing, when it has one (D102).
    pub app_pen: Option<bool>,
    /// Extra speed while the pen is near, for more battery (D108).
    pub pen_boost: bool,
    /// How much larger the app in front is drawn than everything else: 1 is the same (D102).
    pub app_size: f64,
}

/// One window.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Window {
    /// Its app.
    pub app_id: String,
    /// Its title.
    pub title: String,
    /// In front.
    pub focused: bool,
}

/// What the compositor reports about pens (docs/06, D95).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PenState {
    /// Pen devices connected now.
    pub devices: Vec<PenDevice>,
    /// Calibration taps are being collected.
    pub collecting: bool,
    /// The device whose new calibration is being tried, for 15 seconds.
    pub trying: Option<String>,
}

/// One pen device.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PenDevice {
    /// The name its calibration is saved under.
    pub key: String,
    /// Built into the screen, so it can be calibrated.
    pub built_in: bool,
    /// It has a saved calibration.
    pub calibrated: bool,
}

impl PenState {
    fn from_json(v: Option<&Value>) -> PenState {
        let Some(v) = v else {
            return PenState::default();
        };
        PenState {
            devices: v
                .get("devices")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .take(16)
                        .filter_map(|d| {
                            Some(PenDevice {
                                key: d.get("key")?.as_str()?.to_owned(),
                                built_in: d.get("built_in").and_then(Value::as_bool) == Some(true),
                                calibrated: d.get("calibrated").and_then(Value::as_bool)
                                    == Some(true),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default(),
            collecting: v.get("collecting").and_then(Value::as_bool) == Some(true),
            trying: v.get("trying").and_then(Value::as_str).map(str::to_owned),
        }
    }

    /// Any pen at all: Settings shows Pen.
    pub fn any(&self) -> bool {
        !self.devices.is_empty()
    }

    /// The pen built into the screen, which can be calibrated.
    pub fn built_in(&self) -> Option<&PenDevice> {
        self.devices.iter().find(|d| d.built_in)
    }
}

/// What the compositor reports about page turn buttons.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PageButtons {
    /// Input devices with page buttons of their own, from the device's data file.
    pub built_in: Vec<String>,
    /// Input devices with keys connected now.
    pub devices: Vec<String>,
    /// "Follow how I hold it".
    pub follow: bool,
    /// Buttons chosen for each device: next, previous, and "Reverse the buttons".
    pub chosen: std::collections::BTreeMap<String, ChosenButtons>,
    /// "Set up by pressing" is listening.
    pub learning: bool,
    /// The device's own buttons, for the picture in Settings.
    pub preview: Vec<PreviewButton>,
}

/// One of the device's own buttons: where it is seen on a unit square, and whether it turns to
/// the next page, with the picture turned 0, 90, 180 and 270 degrees.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PreviewButton {
    /// Where it is seen.
    pub seen: [(f64, f64); 4],
    /// Whether it is next.
    pub next: [bool; 4],
}

/// Buttons chosen for one device.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChosenButtons {
    /// The key code for next page.
    pub next: Option<u32>,
    /// The key code for previous page.
    pub previous: Option<u32>,
    /// Reversed.
    pub reverse: bool,
}

impl PageButtons {
    fn from_json(v: Option<&Value>) -> PageButtons {
        let Some(v) = v else {
            return PageButtons::default();
        };
        let names = |k: &str| -> Vec<String> {
            v.get(k)
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .take(64)
                        .collect()
                })
                .unwrap_or_default()
        };
        let code = |c: &Value, k: &str| {
            c.get(k)
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())
        };
        PageButtons {
            built_in: names("built_in"),
            devices: names("devices"),
            follow: v.get("follow").and_then(Value::as_bool).unwrap_or(true),
            chosen: v
                .get("chosen")
                .and_then(Value::as_object)
                .map(|o| {
                    o.iter()
                        .take(64)
                        .map(|(name, c)| {
                            (
                                name.clone(),
                                ChosenButtons {
                                    next: code(c, "next"),
                                    previous: code(c, "previous"),
                                    reverse: c
                                        .get("reverse")
                                        .and_then(Value::as_bool)
                                        .unwrap_or(false),
                                },
                            )
                        })
                        .collect()
                })
                .unwrap_or_default(),
            learning: v.get("learning").and_then(Value::as_bool).unwrap_or(false),
            preview: v
                .get("preview")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .take(8)
                        .filter_map(|p| {
                            let mut b = PreviewButton::default();
                            let seen = p.get("seen")?.as_array()?;
                            let next = p.get("next")?.as_array()?;
                            for i in 0..4 {
                                let xy = seen.get(i)?.as_array()?;
                                let x = xy.first()?.as_f64()?;
                                let y = xy.get(1)?.as_f64()?;
                                if let (Some(s), Some(n)) = (b.seen.get_mut(i), b.next.get_mut(i)) {
                                    *s = (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
                                    *n = next.get(i)?.as_bool()?;
                                }
                            }
                            Some(b)
                        })
                        .collect()
                })
                .unwrap_or_default(),
        }
    }

    /// Whether Settings offers the Page Turn Buttons page: the device has buttons, or a device
    /// with keys is connected or was set up.
    pub fn any(&self) -> bool {
        !self.built_in.is_empty() || !self.devices.is_empty() || !self.chosen.is_empty()
    }
}

impl State {
    /// True when the panel can show color at all.
    pub fn has_color(&self) -> bool {
        self.color != "none" && !self.kind.is_empty() && self.kind != "mono"
    }

    /// Read a state object. Missing or odd fields keep their defaults.
    pub fn from_json(v: &Value) -> State {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
        let focused = v.get("windows").and_then(Value::as_array).and_then(|ws| {
            ws.iter()
                .find(|w| w.get("focused").and_then(Value::as_bool) == Some(true))
        });
        let field = |k: &str| {
            focused
                .and_then(|w| w.get(k))
                .and_then(Value::as_str)
                .filter(|a| !a.is_empty())
                .map(str::to_owned)
        };
        let focused_app = field("app_id");
        let focused_title = field("title");
        let full_screen = focused
            .and_then(|w| w.get("fullscreen"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        // Only when it is about the app in front.
        let own = v.get("app").filter(|a| {
            a.get("app_id").and_then(Value::as_str).is_some()
                && a.get("app_id").and_then(Value::as_str) == focused_app.as_deref()
        });
        State {
            kind: s("kind"),
            color: s("color"),
            mode: s("mode"),
            rotation: v
                .get("rotation")
                .and_then(Value::as_u64)
                .and_then(|r| u32::try_from(r).ok())
                .unwrap_or(0),
            levels: v
                .get("levels")
                .and_then(Value::as_array)
                .map(|l| {
                    l.iter()
                        .filter_map(Value::as_f64)
                        .filter(|x| x.is_finite())
                        .collect()
                })
                .unwrap_or_default(),
            focused_app,
            focused_title,
            windows: v
                .get("windows")
                .and_then(Value::as_array)
                .map(|ws| {
                    ws.iter()
                        .take(64)
                        .map(|w| {
                            let f =
                                |k: &str| w.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
                            Window {
                                app_id: f("app_id"),
                                title: f("title"),
                                focused: w.get("focused").and_then(Value::as_bool) == Some(true),
                            }
                        })
                        .collect()
                })
                .unwrap_or_default(),
            idle: v.get("idle").and_then(Value::as_bool).unwrap_or(false),
            cleaning: v.get("cleaning").and_then(Value::as_bool).unwrap_or(false),
            lock: Lock {
                locked: v.pointer("/lock/locked").and_then(Value::as_bool) == Some(true),
                reading: v.pointer("/lock/reading").and_then(Value::as_bool) == Some(true),
                checking: v.pointer("/lock/checking").and_then(Value::as_bool) == Some(true),
                wrong: v.pointer("/lock/tried").and_then(Value::as_str) == Some("wrong"),
                failed: v.pointer("/lock/tried").and_then(Value::as_str) == Some("failed"),
                hidden: v
                    .pointer("/lock/hidden")
                    .and_then(Value::as_u64)
                    .and_then(|n| u32::try_from(n).ok())
                    .unwrap_or(0),
            },
            cover: match v.get("cover").and_then(Value::as_str) {
                Some("closed") => Some(true),
                Some("open") => Some(false),
                _ => None,
            },
            tone: v
                .pointer("/tone/value")
                .and_then(Value::as_str)
                .unwrap_or("natural")
                .to_owned(),
            strength: percent(v.pointer("/tone/strength"), 50),
            contrast: percent(v.pointer("/tone/contrast"), 50),
            clean_every: v
                .get("clean_every")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(0),
            buttons: PageButtons::from_json(v.get("page_buttons")),
            pen: PenState::from_json(v.get("pen")),
            mouse: Mouse::from_json(v.get("mouse")),
            full_screen,
            app_mode: own
                .and_then(|a| a.get("mode"))
                .and_then(Value::as_str)
                .map(str::to_owned),
            app_tone: own.and_then(|a| a.get("tone")).and_then(|t| {
                Some((
                    t.get("value").and_then(Value::as_str)?.to_owned(),
                    percent(t.get("strength"), 50),
                    percent(t.get("contrast"), 50),
                ))
            }),
            pen_drawing: v
                .get("pen_drawing")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            app_pen: own
                .and_then(|a| a.get("pen_drawing"))
                .and_then(Value::as_bool),
            pen_boost: v.get("pen_boost").and_then(Value::as_bool).unwrap_or(true),
            app_size: own
                .and_then(|a| a.get("size"))
                .and_then(Value::as_f64)
                .filter(|k| k.is_finite() && (0.5..=3.0).contains(k))
                .unwrap_or(1.0),
        }
    }
}

/// Mice and touchpads connected now, as the compositor reports them (D96).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Mouse {
    /// Their names.
    pub devices: Vec<String>,
    /// One of them is a touchpad.
    pub touchpad: bool,
}

impl Mouse {
    fn from_json(v: Option<&Value>) -> Mouse {
        let Some(v) = v else {
            return Mouse::default();
        };
        Mouse {
            devices: v
                .get("devices")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .take(64)
                        .collect()
                })
                .unwrap_or_default(),
            touchpad: v.get("touchpad").and_then(Value::as_bool).unwrap_or(false),
        }
    }
}

/// A percentage from the state, or `default`.
fn percent(v: Option<&Value>, default: u8) -> u8 {
    v.and_then(Value::as_u64)
        .and_then(|n| u8::try_from(n.min(100)).ok())
        .unwrap_or(default)
}

/// One line from the compositor, as the shell understands it.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The state, at first and after each change.
    State(Box<State>),
    /// A gesture asked the shell for something, such as `quick-settings` or `home`
    /// (docs/04, "Actions").
    Ask(String),
    /// A reader in front, `app_id`, says it shows the book at `path` (`koreinkctl reading`).
    Reading {
        /// The book file.
        path: String,
        /// The app in front.
        app_id: Option<String>,
    },
    /// A press while a panel is open, on the layer named `layer` (such as
    /// `koreink-quick-settings`), or on anything else when `None`.
    Press(Option<String>),
    /// While "Set up by pressing" listens: a key pressed on input device `device`.
    Button {
        /// The input device's name.
        device: String,
        /// The Linux key code.
        code: u32,
    },
}

/// Read one line. Replies without `event` are the state that answers `subscribe`.
pub fn parse_event(line: &[u8]) -> Option<Event> {
    let v: Value = serde_json::from_slice(line).ok()?;
    if v.get("ok").and_then(Value::as_bool) != Some(true) {
        return None;
    }
    match v.get("event").and_then(Value::as_str) {
        None | Some("state") => Some(Event::State(Box::new(State::from_json(&v)))),
        Some("ask") => v
            .get("action")
            .and_then(Value::as_str)
            .map(|a| Event::Ask(a.to_owned())),
        Some("reading") => v
            .get("path")
            .and_then(Value::as_str)
            .map(|p| Event::Reading {
                path: p.to_owned(),
                app_id: v.get("app_id").and_then(Value::as_str).map(str::to_owned),
            }),
        Some("press") => Some(Event::Press(
            v.get("layer").and_then(Value::as_str).map(str::to_owned),
        )),
        Some("button") => Some(Event::Button {
            device: v.get("device").and_then(Value::as_str)?.to_owned(),
            code: v
                .get("code")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())?,
        }),
        Some(_) => None,
    }
}

/// Send one command and wait briefly for its reply.
pub fn send(cmd: &Value) -> Result<(), Failure> {
    ask(cmd).map(|_| ())
}

/// Send one command and return the compositor's whole answer, when it says ok.
pub fn ask(cmd: &Value) -> Result<Value, Failure> {
    let path = socket_path().ok_or(Failure::NoCompositor)?;
    let mut stream = UnixStream::connect(path).map_err(|_| Failure::NoCompositor)?;
    stream
        .set_read_timeout(Some(REPLY_WAIT))
        .map_err(|_| Failure::NoCompositor)?;
    let mut line = cmd.to_string();
    line.push('\n');
    stream
        .write_all(line.as_bytes())
        .map_err(|_| Failure::NoCompositor)?;
    let mut reply = Vec::new();
    BufReader::new(stream.take(MAX_LINE as u64))
        .read_until(b'\n', &mut reply)
        .map_err(|_| Failure::BadReply)?;
    let v: Value = serde_json::from_slice(&reply).map_err(|_| Failure::BadReply)?;
    if v.get("ok").and_then(Value::as_bool) == Some(true) {
        Ok(v)
    } else {
        Err(Failure::Refused(
            v.get("error")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
        ))
    }
}

/// `{"cmd": name}` with no other fields.
pub fn command(name: &str) -> Value {
    json!({ "cmd": name })
}

/// Splits a byte stream into lines, skipping lines longer than [`MAX_LINE`] without holding them.
#[derive(Debug, Default)]
pub struct Lines {
    buf: Vec<u8>,
    skipping: bool,
}

impl Lines {
    /// Add bytes; return the complete lines, without their newlines.
    pub fn push(&mut self, mut bytes: &[u8]) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        while let Some(i) = bytes.iter().position(|&b| b == b'\n') {
            let (head, rest) = bytes.split_at(i);
            if !self.skipping && self.buf.len() + head.len() <= MAX_LINE {
                self.buf.extend_from_slice(head);
                out.push(std::mem::take(&mut self.buf));
            }
            self.buf.clear();
            self.skipping = false;
            bytes = rest.get(1..).unwrap_or_default();
        }
        if !self.skipping {
            if self.buf.len() + bytes.len() > MAX_LINE {
                self.buf.clear();
                self.skipping = true;
            } else {
                self.buf.extend_from_slice(bytes);
            }
        }
        out
    }
}

/// Keep a `subscribe` connection open and call `on_event` from GTK's main loop for each line.
/// `on_closed` is called once if the compositor goes away.
pub fn subscribe(
    on_event: impl Fn(Event) + 'static,
    on_closed: impl FnOnce() + 'static,
) -> Result<(), Failure> {
    let path = socket_path().ok_or(Failure::NoCompositor)?;
    let mut stream = UnixStream::connect(path).map_err(|_| Failure::NoCompositor)?;
    stream
        .write_all(b"{\"cmd\":\"subscribe\"}\n")
        .map_err(|_| Failure::NoCompositor)?;
    stream
        .set_nonblocking(true)
        .map_err(|_| Failure::NoCompositor)?;
    // GLib watches a copy of the socket; the stream reads from the same connection.
    let watched = stream.try_clone().map_err(|_| Failure::NoCompositor)?;
    let socket = gio::Socket::from_fd(OwnedFd::from(watched)).map_err(|_| Failure::NoCompositor)?;
    let mut lines = Lines::default();
    let mut on_closed = Some(on_closed);
    let source = SocketExtManual::create_source(
        &socket,
        glib::IOCondition::IN | glib::IOCondition::HUP | glib::IOCondition::ERR,
        None::<&gio::Cancellable>,
        None,
        glib::Priority::DEFAULT,
        move |_, _| {
            let mut chunk = [0u8; 8192];
            loop {
                match stream.read(&mut chunk) {
                    Ok(0) => {
                        if let Some(f) = on_closed.take() {
                            f();
                        }
                        return glib::ControlFlow::Break;
                    }
                    Ok(n) => {
                        for line in lines.push(chunk.get(..n).unwrap_or_default()) {
                            if let Some(e) = parse_event(&line) {
                                on_event(e);
                            }
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {
                        return glib::ControlFlow::Continue;
                    }
                    Err(e) if e.kind() == ErrorKind::Interrupted => {}
                    Err(_) => {
                        if let Some(f) = on_closed.take() {
                            f();
                        }
                        return glib::ControlFlow::Break;
                    }
                }
            }
        },
    );
    source.attach(None);
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;

    #[test]
    fn reads_state_and_focused_app() {
        let line = br#"{"ok":true,"event":"state","kind":"cfa","color":"auto","mode":"fast","rotation":90,"levels":[0.03,0.5,0.8],"tone":{"value":"vivid","strength":70,"contrast":40},"clean_every":12,"windows":[{"app_id":"org.a","focused":false},{"app_id":"koreader","title":"Book","focused":true}]}"#;
        let Some(Event::State(s)) = parse_event(line) else {
            panic!("not a state");
        };
        assert_eq!(s.kind, "cfa");
        assert!(s.has_color());
        assert_eq!(s.mode, "fast");
        assert_eq!(s.rotation, 90);
        assert_eq!(s.levels, vec![0.03, 0.5, 0.8]);
        assert_eq!(s.focused_app.as_deref(), Some("koreader"));
        assert_eq!(s.focused_title.as_deref(), Some("Book"));
        assert_eq!(s.windows.len(), 2);
        assert_eq!(s.windows[0].app_id, "org.a");
        assert_eq!((s.tone.as_str(), s.strength, s.contrast), ("vivid", 70, 40));
        assert_eq!(s.clean_every, 12);
        assert!(!s.buttons.any());
        let Some(Event::State(s)) = parse_event(
            br#"{"ok":true,"page_buttons":{"built_in":["gpio-keys"],"devices":[],"follow":false,"chosen":{"Turner":{"next":109,"previous":104,"reverse":true}},"learning":true}}"#,
        ) else {
            panic!()
        };
        assert!(s.buttons.any() && s.buttons.learning && !s.buttons.follow);
        assert_eq!(s.buttons.chosen["Turner"].next, Some(109));
        assert_eq!(
            parse_event(br#"{"ok":true,"event":"button","device":"Turner","code":104}"#),
            Some(Event::Button {
                device: "Turner".into(),
                code: 104
            })
        );
    }

    #[test]
    fn reads_full_screen_the_apps_own_settings_and_presses() {
        let line = br#"{"ok":true,"event":"state","mode":"auto","tone":{"value":"natural"},"app":{"app_id":"koreader","mode":"quality","tone":{"value":"gray","strength":10,"contrast":80}},"windows":[{"app_id":"koreader","focused":true,"fullscreen":true}]}"#;
        let Some(Event::State(s)) = parse_event(line) else {
            panic!("not a state");
        };
        assert!(s.full_screen);
        assert_eq!(s.mode, "auto");
        assert_eq!(s.app_mode.as_deref(), Some("quality"));
        assert_eq!(s.app_tone, Some(("gray".to_owned(), 10, 80)));
        // Settings of an app that is not in front are not shown as its own.
        let line = br#"{"ok":true,"event":"state","app":{"app_id":"other","mode":"fast"},"windows":[{"app_id":"koreader","focused":true}]}"#;
        let Some(Event::State(s)) = parse_event(line) else {
            panic!("not a state");
        };
        assert!(!s.full_screen);
        assert_eq!(s.app_mode, None);
        assert_eq!(
            parse_event(br#"{"ok":true,"event":"press","layer":"koreink-bar"}"#),
            Some(Event::Press(Some("koreink-bar".to_owned())))
        );
        assert_eq!(
            parse_event(br#"{"ok":true,"event":"press","layer":null}"#),
            Some(Event::Press(None))
        );
    }

    #[test]
    fn subscribe_reply_without_event_is_state() {
        let Some(Event::State(s)) = parse_event(br#"{"ok":true,"kind":"mono","color":"none"}"#)
        else {
            panic!("not a state");
        };
        assert!(!s.has_color());
        assert_eq!(s.focused_app, None);
        assert_eq!(
            (s.tone.as_str(), s.strength, s.clean_every),
            ("natural", 50, 0)
        );
    }

    #[test]
    fn reads_asks_and_ignores_the_rest() {
        assert_eq!(
            parse_event(br#"{"ok":true,"event":"ask","action":"quick-settings"}"#),
            Some(Event::Ask("quick-settings".into()))
        );
        assert_eq!(parse_event(br#"{"ok":false,"error":"bad-json"}"#), None);
        assert_eq!(parse_event(br#"{"ok":true,"event":"later"}"#), None);
        assert_eq!(parse_event(b"not json"), None);
        assert_eq!(parse_event(br#"{"ok":true,"event":"ask"}"#), None);
    }

    #[test]
    fn odd_fields_keep_defaults() {
        let Some(Event::State(s)) = parse_event(
            br#"{"ok":true,"kind":7,"rotation":-1,"levels":[1,"x",null],"windows":"no"}"#,
        ) else {
            panic!("not a state");
        };
        assert_eq!(s.kind, "");
        assert_eq!(s.rotation, 0);
        assert_eq!(s.levels, vec![1.0]);
        assert_eq!(s.focused_app, None);
    }

    #[test]
    fn lines_split_and_skip_long_ones() {
        let mut l = Lines::default();
        assert_eq!(l.push(b"ab"), Vec::<Vec<u8>>::new());
        assert_eq!(l.push(b"c\nd\n"), vec![b"abc".to_vec(), b"d".to_vec()]);
        let long = vec![b'x'; MAX_LINE + 1];
        assert!(l.push(&long).is_empty());
        assert!(l.push(b"yyy").is_empty());
        assert_eq!(l.push(b"\nok\n"), vec![b"ok".to_vec()]);
    }
}
