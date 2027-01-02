// SPDX-License-Identifier: MIT OR Apache-2.0
//! Control socket messages (docs/01, "Control socket"): one JSON object per line each way.
//!
//! Pure parsing, so it can be tested and fuzzed without a socket. Errors are short codes, not
//! text: `koreinkctl` turns them into translated messages.

use std::path::PathBuf;

use serde_json::{Map, Value, json};

/// Longest request line accepted. Longer lines get [`ErrorCode::TooLong`] and are skipped.
pub const MAX_LINE: usize = 64 * 1024;

/// What a request asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Panel, gray levels, color, mode, rotation, windows.
    GetState,
    /// The state now and whenever it changes.
    Subscribe,
    /// A full clean refresh.
    Refresh,
    /// `off` treats a color panel as grayscale.
    SetColor(ColorSetting),
    /// Refresh mode, for one app if `app_id` is given.
    SetMode {
        /// The mode.
        mode: Mode,
        /// One app, or all.
        app_id: Option<String>,
    },
    /// Color mode, strength and contrast (docs/02).
    SetTone {
        /// The tone.
        tone: inkmap::Tone,
        /// One app, or all.
        app_id: Option<String>,
    },
    /// Pen drawing from the start, for one app or all (D102).
    SetPen {
        /// On or off.
        on: bool,
        /// One app, or all.
        app_id: Option<String>,
    },
    /// Extra speed while the pen is near, for more battery (D108).
    SetPenBoost {
        /// On or off.
        on: bool,
    },
    /// How much larger or smaller one app is drawn than everything else (D102). 1 is the same.
    SetAppSize {
        /// The app.
        app_id: String,
        /// The factor, 0.5 to 3 (D104).
        scale: crate::size::Scale,
    },
    /// A mode remembered for one app.
    SetAppMode {
        /// The app.
        app_id: String,
        /// The mode.
        mode: Mode,
    },
    /// Show Home.
    Home,
    /// Raise and focus an app's window, or the top one.
    Focus {
        /// The app, or the top window.
        app_id: Option<String>,
    },
    /// Ask an app's window, or the focused one, to close.
    Close {
        /// The app, or the focused window.
        app_id: Option<String>,
    },
    /// Turn the picture to this many degrees clockwise, or a further quarter turn.
    Rotate(Option<u32>),
    /// Size of everything (docs/10).
    SetSize(crate::size::Scale),
    /// Settings > Sleep after, in seconds; 0 never sleeps.
    SetSleepAfter(u32),
    /// The Screen panel's "Full clean every N pages" for readers (docs/10); 0 turns it off.
    SetCleanEvery(u32),
    /// As if the power key were pressed: the shell sleeps or wakes.
    Sleep,
    /// A pretend cover, for the simulator and tests: closed or open.
    Cover(bool),
    /// A pretend finger, for the simulator and tests: put down, moved or lifted at a point of
    /// the panel, in pixels. It goes through gestures like a real one.
    Touch {
        /// `down`, `move` or `up`.
        phase: TouchPhase,
        /// Where, in panel pixels.
        x: u32,
        /// Where, in panel pixels.
        y: u32,
    },
    /// A pretend mouse, for the simulator, tests and screenshots (D96). It shows the cursor
    /// like a real one.
    Mouse(MouseDo),
    /// Read `mouse.toml` again and apply it to mice and touchpads (D96).
    ReloadMouse,
    /// A pretend key press and release from input device `device`, for the simulator and tests.
    Key {
        /// The input device's name.
        device: String,
        /// A Linux key code.
        code: u32,
    },
    /// Text typed into the app in front, as from a keyboard: from a paired phone (docs/22, part 5).
    /// With `mods`, one character or `code` is pressed with those modifier keys held.
    Type {
        /// What to type. Empty when `code` is given.
        text: String,
        /// A Linux key code to press instead of text, such as an arrow.
        code: Option<u32>,
        /// Modifier keys held around it, as Linux key codes.
        mods: Vec<u32>,
    },
    /// Read the page buttons' data files and `buttons.toml` again (docs/04).
    ReloadButtons,
    /// Read `pen.toml` again (docs/06). Ends collecting taps and any calibration being tried.
    ReloadPen,
    /// Read `gestures.toml` again (docs/04, D134).
    ReloadGestures,
    /// Calibration (docs/06).
    PenCalibrate(PenCalibrate),
    /// A pretend pen, for the simulator and tests. It counts as built into the screen and goes
    /// through calibration, pressure and the side button like a real one.
    Pen {
        /// What the pen does.
        phase: PenPhase,
        /// Where, in panel pixels.
        x: u32,
        /// Where, in panel pixels.
        y: u32,
        /// 0 to 1000.
        pressure: Option<u16>,
        /// Degrees, x and y.
        tilt: Option<(i16, i16)>,
    },
    /// Use these layouts for real keyboards, such as `us,il` (docs/15).
    SetKeyboardLayout(String),
    /// While on, every key press goes to the shell as a `button` event instead of to an app, for
    /// "Set up by pressing" (docs/04).
    LearnButtons(bool),
    /// A reader says which book it shows, a file at an absolute `path` (docs/10).
    Reading {
        /// The book file.
        path: PathBuf,
    },
    /// An app turned a page by itself, such as a reader after a tap (docs/03): a natural break,
    /// and its next picture is committed over the whole screen.
    PageTurned,
    /// Lock (docs/18). Anyone may lock; nothing here opens the lock except a right secret. To
    /// Reading mode when the person allows it; `reading` false asks for the PIN alone, as After
    /// Sleep's Ask does (D145).
    Lock {
        /// False: the PIN alone, whatever the person allows. Left out: what they allow.
        reading: Option<bool>,
    },
    /// The lock for the start of a session that opened without a PIN or password, taken once
    /// in the compositor's life (D145). `reading` as for [`Request::Lock`].
    StartLock {
        /// False: the PIN alone. Left out: what the person allows.
        reading: Option<bool>,
    },
    /// The person's "Open Without a PIN, for Reading Only": whether a lock lets them read. Only
    /// made stricter while locked (D145).
    LockKind {
        /// Reading is allowed.
        reading: bool,
    },
    /// Check `secret`, a PIN or password, with `koreink-auth`; a right one opens the lock. The
    /// answer comes as a state change: `lock.locked` false, or `lock.tried`.
    Unlock {
        /// What was typed.
        secret: String,
    },
    /// Start a trusted program: the built-in reader with these book files, or keyboard app
    /// `id` from the system's own list. They are shown in Reading mode (docs/18).
    Start {
        /// Which kind.
        role: StartRole,
    },
    /// Send the pen to the computer through the USB drawing tablet at `path` (`/dev/hidgN`),
    /// whose screen is `ratio` wide for each unit of height; without a path, stop (docs/25).
    PenOut {
        /// The HID gadget device, or none to stop.
        path: Option<PathBuf>,
        /// The computer's screen shape, in thousandths: 1778 for 16:9.
        ratio_milli: u32,
        /// What the device's buttons send the computer, like a pen tablet's express keys.
        keys: Vec<(koreink_usb::TabletButton, koreink_usb::TabletKey)>,
    },
    /// Save a PNG of the screen at `path`, which must be absolute.
    Shot {
        /// Where to write.
        path: PathBuf,
        /// Which frame.
        what: ShotKind,
    },
}

/// What `start` starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartRole {
    /// `koreink-reader` with these absolute book paths.
    Reader(Vec<String>),
    /// The keyboard app with this id.
    Keyboard(String),
}

/// A step of calibrating the pen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PenCalibrate {
    /// Collect taps: the pen's positions pass unmapped.
    Start,
    /// Fit taps to crosses: `[cross x, cross y, tap x, tap y]` for each of five, in points of the
    /// turned picture (a full-screen page), and try the map for 15 seconds.
    Fit(Vec<[i32; 4]>),
    /// Stop collecting, and drop a calibration being tried.
    Cancel,
}

/// What a pretend mouse does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseDo {
    /// Go to a point of the panel, in pixels.
    MoveTo(u32, u32),
    /// Move by this much in layout pixels, as a real mouse does; it can push against an edge.
    MoveBy(i32, i32),
    /// Press (`true`) or release a button, a Linux button code.
    Button(u32, bool),
    /// Turn the wheel by this many notches; down is positive.
    Scroll(i32),
}

/// What a pretend pen does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PenPhase {
    /// Came near.
    Near,
    /// Tip down.
    Down,
    /// Moved.
    Move,
    /// Tip up.
    Up,
    /// Went away.
    Away,
    /// Side button pressed.
    Press,
    /// Side button released.
    Release,
}

/// What a pretend finger does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchPhase {
    /// Put down.
    Down,
    /// Moved.
    Move,
    /// Lifted.
    Up,
}

/// `set-color` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorSetting {
    /// Color where the panel has it.
    Auto,
    /// Grayscale.
    Off,
}

/// Refresh modes (docs/03 "Modes").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// Balanced.
    #[default]
    Auto,
    /// Crisp.
    Quality,
    /// Fast.
    Fast,
    /// Fastest.
    Fastest,
}

impl Mode {
    /// The wire name.
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Auto => "auto",
            Mode::Quality => "quality",
            Mode::Fast => "fast",
            Mode::Fastest => "fastest",
        }
    }
}

/// Which frame `shot` saves (docs/01).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShotKind {
    /// What the panel is sent.
    Mapped,
    /// The frame before mapping.
    Source,
    /// How the panel should look (`inkmap::simulate`).
    Simulated,
}

/// Why a request failed. Sent as `{"ok":false,"error":"<code>"}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    /// Not JSON.
    BadJson,
    /// JSON, but not an object with a `cmd` string.
    NotAnObject,
    /// `cmd` is not known.
    UnknownCommand,
    /// A field has a wrong or missing value.
    BadValue,
    /// The line is longer than [`MAX_LINE`].
    TooLong,
    /// The command arrives in a later milestone.
    NotYet,
    /// No window matches.
    NoWindow,
    /// The shell is not running.
    NoShell,
    /// The request was valid but could not be done.
    Failed,
    /// Not while locked in Reading mode.
    Locked,
}

impl ErrorCode {
    /// The wire name.
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::BadJson => "bad-json",
            ErrorCode::NotAnObject => "not-an-object",
            ErrorCode::UnknownCommand => "unknown-command",
            ErrorCode::BadValue => "bad-value",
            ErrorCode::TooLong => "too-long",
            ErrorCode::NotYet => "not-yet",
            ErrorCode::NoWindow => "no-window",
            ErrorCode::NoShell => "no-shell",
            ErrorCode::Failed => "failed",
            ErrorCode::Locked => "locked",
        }
    }
}

/// `{"ok":false,"error":"<code>"}` and a newline.
pub fn error_reply(code: ErrorCode) -> String {
    line(&json!({"ok": false, "error": code.as_str()}))
}

/// `{"ok":true}` with `fields` added, and a newline.
pub fn ok_reply(fields: Map<String, Value>) -> String {
    let mut m = fields;
    m.insert("ok".into(), Value::Bool(true));
    line(&Value::Object(m))
}

fn line(v: &Value) -> String {
    let mut s = v.to_string();
    s.push('\n');
    s
}

/// Parse one request line, without its newline. Unknown fields are ignored.
pub fn parse(line: &[u8]) -> Result<Request, ErrorCode> {
    if line.len() > MAX_LINE {
        return Err(ErrorCode::TooLong);
    }
    let value: Value = serde_json::from_slice(line).map_err(|_| ErrorCode::BadJson)?;
    let obj = value.as_object().ok_or(ErrorCode::NotAnObject)?;
    let cmd = obj
        .get("cmd")
        .and_then(Value::as_str)
        .ok_or(ErrorCode::NotAnObject)?;
    let text = |key: &str| obj.get(key).and_then(Value::as_str);
    let optional_bool = |key: &str| match obj.get(key) {
        None => Ok(None),
        Some(v) => v.as_bool().map(Some).ok_or(ErrorCode::BadValue),
    };
    let app_id = || -> Result<Option<String>, ErrorCode> {
        match obj.get("app_id") {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) if !s.is_empty() && s.len() <= 256 => Ok(Some(s.clone())),
            Some(_) => Err(ErrorCode::BadValue),
        }
    };
    let mode = |v: Option<&str>| match v {
        Some("auto") => Ok(Mode::Auto),
        Some("quality") => Ok(Mode::Quality),
        Some("fast") => Ok(Mode::Fast),
        Some("fastest") => Ok(Mode::Fastest),
        _ => Err(ErrorCode::BadValue),
    };
    let percent = |key: &str| -> Result<u8, ErrorCode> {
        match obj.get(key) {
            None => Ok(50),
            Some(v) => v
                .as_u64()
                .filter(|n| *n <= 100)
                .and_then(|n| u8::try_from(n).ok())
                .ok_or(ErrorCode::BadValue),
        }
    };
    Ok(match cmd {
        "get-state" => Request::GetState,
        "subscribe" => Request::Subscribe,
        "refresh" => Request::Refresh,
        "set-color" => Request::SetColor(match text("value") {
            Some("auto") => ColorSetting::Auto,
            Some("off") => ColorSetting::Off,
            _ => return Err(ErrorCode::BadValue),
        }),
        "set-mode" => Request::SetMode {
            mode: mode(text("value"))?,
            app_id: app_id()?,
        },
        "set-tone" => {
            let tone_mode = match text("value") {
                Some("natural") => inkmap::ColorMode::Natural,
                Some("vivid") => inkmap::ColorMode::Vivid,
                Some("gray") => inkmap::ColorMode::Gray,
                _ => return Err(ErrorCode::BadValue),
            };
            Request::SetTone {
                tone: inkmap::Tone {
                    mode: tone_mode,
                    strength: percent("strength")?,
                    contrast: percent("contrast")?,
                },
                app_id: app_id()?,
            }
        }
        "set-pen" => Request::SetPen {
            on: obj
                .get("value")
                .and_then(Value::as_bool)
                .ok_or(ErrorCode::BadValue)?,
            app_id: app_id()?,
        },
        "set-pen-boost" => Request::SetPenBoost {
            on: obj
                .get("value")
                .and_then(Value::as_bool)
                .ok_or(ErrorCode::BadValue)?,
        },
        "set-app-size" => Request::SetAppSize {
            app_id: app_id()?.ok_or(ErrorCode::BadValue)?,
            scale: obj
                .get("scale")
                .and_then(Value::as_f64)
                .and_then(crate::size::Scale::app)
                .ok_or(ErrorCode::BadValue)?,
        },
        "set-app-mode" => Request::SetAppMode {
            app_id: app_id()?.ok_or(ErrorCode::BadValue)?,
            mode: mode(text("value"))?,
        },
        "home" => Request::Home,
        "reading" => {
            let path = PathBuf::from(
                text("path")
                    .filter(|p| p.len() <= 4096)
                    .ok_or(ErrorCode::BadValue)?,
            );
            if !path.is_absolute() {
                return Err(ErrorCode::BadValue);
            }
            Request::Reading { path }
        }
        "page-turned" => Request::PageTurned,
        "lock" => Request::Lock {
            reading: optional_bool("reading")?,
        },
        "start-lock" => Request::StartLock {
            reading: optional_bool("reading")?,
        },
        "lock-kind" => Request::LockKind {
            reading: obj
                .get("reading")
                .and_then(Value::as_bool)
                .ok_or(ErrorCode::BadValue)?,
        },
        "unlock" => Request::Unlock {
            secret: text("secret")
                .filter(|t| !t.is_empty() && t.len() <= 1024 && !t.contains('\0'))
                .ok_or(ErrorCode::BadValue)?
                .to_owned(),
        },
        "start" => Request::Start {
            role: match text("role") {
                Some("reader") => {
                    let files: Vec<String> = match obj.get("files") {
                        None => Vec::new(),
                        Some(Value::Array(a)) if a.len() <= 64 => a
                            .iter()
                            .map(|v| {
                                v.as_str()
                                    .filter(|p| crate::lock::reader_arg(p))
                                    .map(str::to_owned)
                                    .ok_or(ErrorCode::BadValue)
                            })
                            .collect::<Result<_, _>>()?,
                        Some(_) => return Err(ErrorCode::BadValue),
                    };
                    StartRole::Reader(files)
                }
                Some("keyboard") => StartRole::Keyboard(
                    text("id")
                        .filter(|i| !i.is_empty() && i.len() <= 64)
                        .ok_or(ErrorCode::BadValue)?
                        .to_owned(),
                ),
                _ => return Err(ErrorCode::BadValue),
            },
        },
        "focus" => Request::Focus { app_id: app_id()? },
        "close" => Request::Close { app_id: app_id()? },
        "rotate" => match obj.get("value") {
            None => Request::Rotate(None),
            Some(d) => Request::Rotate(Some(
                d.as_u64()
                    .and_then(|d| u32::try_from(d).ok())
                    .filter(|d| matches!(d, 0 | 90 | 180 | 270))
                    .ok_or(ErrorCode::BadValue)?,
            )),
        },
        "set-sleep-after" => Request::SetSleepAfter(
            obj.get("value")
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .filter(|v| *v <= 24 * 60 * 60)
                .ok_or(ErrorCode::BadValue)?,
        ),
        "set-clean-every" => Request::SetCleanEvery(
            obj.get("value")
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .filter(|v| *v <= 1000)
                .ok_or(ErrorCode::BadValue)?,
        ),
        "sleep" => Request::Sleep,
        "key" => Request::Key {
            device: text("device")
                .filter(|d| !d.is_empty() && d.len() <= 256)
                .ok_or(ErrorCode::BadValue)?
                .to_owned(),
            code: obj
                .get("code")
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .filter(|v| (1..0x300).contains(v))
                .ok_or(ErrorCode::BadValue)?,
        },
        "type" => {
            let text = text("text").unwrap_or_default();
            if text.chars().count() > 1000 || text.contains('\0') {
                return Err(ErrorCode::BadValue);
            }
            let code = match obj.get("code") {
                None => None,
                Some(v) => Some(
                    v.as_u64()
                        .and_then(|v| u32::try_from(v).ok())
                        .filter(|v| (1..0x300).contains(v))
                        .ok_or(ErrorCode::BadValue)?,
                ),
            };
            let mods = match obj.get("mods") {
                None => Vec::new(),
                Some(Value::Array(a)) => a
                    .iter()
                    .map(|m| match m.as_str() {
                        // KEY_LEFTSHIFT, KEY_LEFTCTRL, KEY_LEFTALT, KEY_LEFTMETA.
                        Some("shift") => Ok(42),
                        Some("ctrl") => Ok(29),
                        Some("alt") => Ok(56),
                        Some("super") => Ok(125),
                        _ => Err(ErrorCode::BadValue),
                    })
                    .collect::<Result<_, _>>()?,
                Some(_) => return Err(ErrorCode::BadValue),
            };
            if text.is_empty() == code.is_none() {
                return Err(ErrorCode::BadValue);
            }
            Request::Type {
                text: text.to_owned(),
                code,
                mods,
            }
        }
        "reload-buttons" => Request::ReloadButtons,
        "set-keyboard-layout" => Request::SetKeyboardLayout(
            text("value")
                .filter(|l| crate::tables::valid_layout(l))
                .ok_or(ErrorCode::BadValue)?
                .to_owned(),
        ),
        "learn-buttons" => Request::LearnButtons(
            obj.get("value")
                .and_then(Value::as_bool)
                .ok_or(ErrorCode::BadValue)?,
        ),
        "touch" => {
            let coord = |k: &str| {
                obj.get(k)
                    .and_then(Value::as_u64)
                    .filter(|v| *v <= 100_000)
                    .and_then(|v| u32::try_from(v).ok())
                    .ok_or(ErrorCode::BadValue)
            };
            let phase = match text("phase") {
                Some("down") => TouchPhase::Down,
                Some("move") => TouchPhase::Move,
                Some("up") => TouchPhase::Up,
                _ => return Err(ErrorCode::BadValue),
            };
            // Lifting needs no point.
            let (x, y) = if phase == TouchPhase::Up {
                (0, 0)
            } else {
                (coord("x")?, coord("y")?)
            };
            Request::Touch { phase, x, y }
        }
        "reload-pen" => Request::ReloadPen,
        "reload-gestures" => Request::ReloadGestures,
        "pen-calibrate" => Request::PenCalibrate(match text("value") {
            Some("start") => PenCalibrate::Start,
            Some("cancel") => PenCalibrate::Cancel,
            Some("fit") => {
                let points = obj
                    .get("points")
                    .and_then(Value::as_array)
                    .filter(|a| a.len() == 5)
                    .ok_or(ErrorCode::BadValue)?;
                let mut out = Vec::with_capacity(5);
                for p in points {
                    let nums: Vec<i32> = p
                        .as_array()
                        .ok_or(ErrorCode::BadValue)?
                        .iter()
                        .map(|v| {
                            v.as_f64()
                                .filter(|f| f.is_finite() && f.abs() <= 100_000.0)
                                .map(|f| f.round() as i32)
                                .ok_or(ErrorCode::BadValue)
                        })
                        .collect::<Result<_, _>>()?;
                    out.push(
                        <[i32; 4]>::try_from(nums.as_slice()).map_err(|_| ErrorCode::BadValue)?,
                    );
                }
                PenCalibrate::Fit(out)
            }
            _ => return Err(ErrorCode::BadValue),
        }),
        "pen" => {
            let phase = match text("phase") {
                Some("near") => PenPhase::Near,
                Some("down") => PenPhase::Down,
                Some("move") => PenPhase::Move,
                Some("up") => PenPhase::Up,
                Some("away") => PenPhase::Away,
                Some("press") => PenPhase::Press,
                Some("release") => PenPhase::Release,
                _ => return Err(ErrorCode::BadValue),
            };
            let coord = |k: &str| match obj.get(k) {
                None => Ok(0),
                Some(v) => v
                    .as_u64()
                    .filter(|v| *v <= 100_000)
                    .and_then(|v| u32::try_from(v).ok())
                    .ok_or(ErrorCode::BadValue),
            };
            let pressure = match obj.get("pressure") {
                None => None,
                Some(v) => Some(
                    v.as_f64()
                        .filter(|p| (0.0..=1.0).contains(p))
                        .map(|p| (p * 1000.0).round() as u16)
                        .ok_or(ErrorCode::BadValue)?,
                ),
            };
            let tilt = match obj.get("tilt") {
                None => None,
                Some(v) => {
                    let a = v
                        .as_array()
                        .filter(|a| a.len() == 2)
                        .ok_or(ErrorCode::BadValue)?;
                    let deg = |i: usize| {
                        a.get(i)
                            .and_then(Value::as_i64)
                            .filter(|d| (-90..=90).contains(d))
                            .and_then(|d| i16::try_from(d).ok())
                            .ok_or(ErrorCode::BadValue)
                    };
                    Some((deg(0)?, deg(1)?))
                }
            };
            Request::Pen {
                phase,
                x: coord("x")?,
                y: coord("y")?,
                pressure,
                tilt,
            }
        }
        "mouse" => {
            let coord = |k: &str| {
                obj.get(k)
                    .and_then(Value::as_u64)
                    .filter(|v| *v <= 100_000)
                    .and_then(|v| u32::try_from(v).ok())
                    .ok_or(ErrorCode::BadValue)
            };
            let by = |k: &str| {
                obj.get(k)
                    .and_then(Value::as_i64)
                    .filter(|v| v.abs() <= 10_000)
                    .and_then(|v| i32::try_from(v).ok())
                    .ok_or(ErrorCode::BadValue)
            };
            // BTN_LEFT, BTN_RIGHT and BTN_MIDDLE.
            let button = match text("button") {
                None | Some("left") => 0x110,
                Some("right") => 0x111,
                Some("middle") => 0x112,
                Some(_) => return Err(ErrorCode::BadValue),
            };
            Request::Mouse(match text("do") {
                Some("move") => MouseDo::MoveTo(coord("x")?, coord("y")?),
                Some("move-by") => MouseDo::MoveBy(by("dx")?, by("dy")?),
                Some("press") => MouseDo::Button(button, true),
                Some("release") => MouseDo::Button(button, false),
                Some("scroll") => MouseDo::Scroll(
                    obj.get("notches")
                        .and_then(Value::as_i64)
                        .filter(|n| (-20..=20).contains(n) && *n != 0)
                        .and_then(|n| i32::try_from(n).ok())
                        .ok_or(ErrorCode::BadValue)?,
                ),
                _ => return Err(ErrorCode::BadValue),
            })
        }
        "reload-mouse" => Request::ReloadMouse,
        "cover" => Request::Cover(match text("value") {
            Some("closed") => true,
            Some("open") => false,
            _ => return Err(ErrorCode::BadValue),
        }),
        // A named size, or the shell's own scale as a number (D80).
        "set-size" => Request::SetSize(match obj.get("scale") {
            Some(v) => v
                .as_f64()
                .and_then(crate::size::Scale::new)
                .ok_or(ErrorCode::BadValue)?,
            None => text("value")
                .and_then(crate::size::Size::from_word)
                .map(crate::size::Scale::from)
                .ok_or(ErrorCode::BadValue)?,
        }),
        "pen-out" => {
            let path = text("path").map(PathBuf::from);
            let ratio = obj
                .get("ratio")
                .and_then(Value::as_f64)
                .unwrap_or(16.0 / 9.0);
            if path.as_ref().is_some_and(|p| !p.is_absolute())
                || !(ratio.is_finite() && (0.1..=10.0).contains(&ratio))
            {
                return Err(ErrorCode::BadValue);
            }
            // In range by the check above, so the cast keeps the value.
            let ratio_milli = (ratio * 1000.0).round() as u32;
            // {"previous": "undo", ...}: what the device's buttons send (express keys).
            let keys = match obj.get("keys") {
                None => Vec::new(),
                Some(Value::Object(m)) => {
                    let mut keys = Vec::new();
                    for (b, k) in m {
                        let b = koreink_usb::TabletButton::parse(b).ok_or(ErrorCode::BadValue)?;
                        let k = k
                            .as_str()
                            .and_then(koreink_usb::TabletKey::parse)
                            .ok_or(ErrorCode::BadValue)?;
                        keys.push((b, k));
                    }
                    keys
                }
                Some(_) => return Err(ErrorCode::BadValue),
            };
            Request::PenOut {
                path,
                ratio_milli,
                keys,
            }
        }
        "shot" => {
            let path = PathBuf::from(text("path").ok_or(ErrorCode::BadValue)?);
            if !path.is_absolute() {
                return Err(ErrorCode::BadValue);
            }
            let what = match text("what") {
                None | Some("mapped") => ShotKind::Mapped,
                Some("source") => ShotKind::Source,
                Some("simulated") => ShotKind::Simulated,
                Some(_) => return Err(ErrorCode::BadValue),
            };
            Request::Shot { path, what }
        }
        _ => return Err(ErrorCode::UnknownCommand),
    })
}

/// Splits a byte stream into lines, refusing lines longer than [`MAX_LINE`] without holding them.
#[derive(Debug, Default)]
pub struct LineBuffer {
    buf: Vec<u8>,
    skipping: bool,
}

impl LineBuffer {
    /// Add bytes; returns each complete line, or [`ErrorCode::TooLong`] once for an overlong one.
    pub fn push(&mut self, mut data: &[u8]) -> Vec<Result<Vec<u8>, ErrorCode>> {
        let mut out = Vec::new();
        while !data.is_empty() {
            let nl = data.iter().position(|&b| b == b'\n');
            let (part, rest) = match nl {
                Some(i) => (
                    data.get(..i).unwrap_or_default(),
                    data.get(i + 1..).unwrap_or_default(),
                ),
                None => (data, &[][..]),
            };
            if !self.skipping {
                if self.buf.len() + part.len() > MAX_LINE {
                    self.buf.clear();
                    self.skipping = true;
                    out.push(Err(ErrorCode::TooLong));
                } else {
                    self.buf.extend_from_slice(part);
                }
            }
            if nl.is_some() {
                if !self.skipping {
                    out.push(Ok(std::mem::take(&mut self.buf)));
                }
                self.skipping = false;
            }
            data = rest;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests() {
        assert_eq!(
            parse(br#"{"cmd":"get-state","x":1}"#),
            Ok(Request::GetState)
        );
        assert_eq!(
            parse(br#"{"cmd":"set-color","value":"off"}"#),
            Ok(Request::SetColor(ColorSetting::Off))
        );
        assert_eq!(
            parse(br#"{"cmd":"set-clean-every","value":12}"#),
            Ok(Request::SetCleanEvery(12))
        );
        assert!(parse(br#"{"cmd":"set-clean-every","value":-1}"#).is_err());
        assert_eq!(
            parse(br#"{"cmd":"key","device":"gpio-keys","code":109}"#),
            Ok(Request::Key {
                device: "gpio-keys".into(),
                code: 109
            })
        );
        assert!(parse(br#"{"cmd":"key","device":"","code":109}"#).is_err());
        assert_eq!(
            parse(r#"{"cmd":"type","text":"שלום a"}"#.as_bytes()),
            Ok(Request::Type {
                text: "שלום a".into(),
                code: None,
                mods: vec![]
            })
        );
        assert_eq!(
            parse(br#"{"cmd":"type","code":105,"mods":["ctrl","shift"]}"#),
            Ok(Request::Type {
                text: String::new(),
                code: Some(105),
                mods: vec![29, 42]
            })
        );
        assert!(parse(br#"{"cmd":"type"}"#).is_err());
        assert!(parse(br#"{"cmd":"type","text":"a","code":30}"#).is_err());
        assert!(parse(br#"{"cmd":"type","text":"a","mods":["hyper"]}"#).is_err());
        assert!(parse(br#"{"cmd":"key","device":"x","code":9999}"#).is_err());
        assert_eq!(
            parse(br#"{"cmd":"learn-buttons","value":true}"#),
            Ok(Request::LearnButtons(true))
        );
        assert_eq!(
            parse(br#"{"cmd":"reload-buttons"}"#),
            Ok(Request::ReloadButtons)
        );
        assert_eq!(
            parse(br#"{"cmd":"reload-gestures"}"#),
            Ok(Request::ReloadGestures)
        );
        assert_eq!(
            parse(br#"{"cmd":"set-keyboard-layout","value":"us,il"}"#),
            Ok(Request::SetKeyboardLayout("us,il".into()))
        );
        assert!(parse(br#"{"cmd":"set-keyboard-layout","value":"us;rm -rf"}"#).is_err());
        assert!(parse(br#"{"cmd":"set-keyboard-layout","value":""}"#).is_err());
        assert!(parse(br#"{"cmd":"set-clean-every","value":5000}"#).is_err());
        assert_eq!(
            parse(br#"{"cmd":"set-tone","value":"vivid","strength":70}"#),
            Ok(Request::SetTone {
                tone: inkmap::Tone {
                    mode: inkmap::ColorMode::Vivid,
                    strength: 70,
                    contrast: 50
                },
                app_id: None
            })
        );
        assert_eq!(
            parse(br#"{"cmd":"set-tone","value":"vivid","strength":101}"#),
            Err(ErrorCode::BadValue)
        );
        assert_eq!(
            parse(br#"{"cmd":"shot","path":"rel.png"}"#),
            Err(ErrorCode::BadValue)
        );
        assert_eq!(
            parse(br#"{"cmd":"pen-out","path":"/dev/hidg0","ratio":1.6}"#),
            Ok(Request::PenOut {
                path: Some(PathBuf::from("/dev/hidg0")),
                ratio_milli: 1600,
                keys: Vec::new(),
            })
        );
        assert_eq!(
            parse(br#"{"cmd":"pen-out"}"#),
            Ok(Request::PenOut {
                path: None,
                ratio_milli: 1778,
                keys: Vec::new(),
            })
        );
        assert_eq!(
            parse(br#"{"cmd":"pen-out","path":"/dev/hidg0","keys":{"previous":"undo","volume-up":"pan"}}"#),
            Ok(Request::PenOut {
                path: Some(PathBuf::from("/dev/hidg0")),
                ratio_milli: 1778,
                keys: vec![
                    (koreink_usb::TabletButton::Previous, koreink_usb::TabletKey::Undo),
                    (koreink_usb::TabletButton::VolumeUp, koreink_usb::TabletKey::Pan),
                ],
            })
        );
        assert_eq!(
            parse(br#"{"cmd":"pen-out","path":"/dev/hidg0","keys":{"power":"undo"}}"#),
            Err(ErrorCode::BadValue),
            "the power button is never a key"
        );
        assert_eq!(
            parse(br#"{"cmd":"pen-out","path":"hidg0"}"#),
            Err(ErrorCode::BadValue)
        );
        assert_eq!(
            parse(br#"{"cmd":"pen-out","ratio":0}"#),
            Err(ErrorCode::BadValue)
        );
        assert_eq!(
            parse(br#"{"cmd":"reading","path":"/home/a/Books/b.epub"}"#),
            Ok(Request::Reading {
                path: PathBuf::from("/home/a/Books/b.epub")
            })
        );
        assert_eq!(
            parse(br#"{"cmd":"reading","path":"b.epub"}"#),
            Err(ErrorCode::BadValue)
        );
        assert_eq!(parse(br#"{"cmd":"reading"}"#), Err(ErrorCode::BadValue));
        assert_eq!(parse(br#"{"cmd":"page-turned"}"#), Ok(Request::PageTurned));
        assert_eq!(
            parse(br#"{"cmd":"mouse","do":"move","x":10,"y":20}"#),
            Ok(Request::Mouse(MouseDo::MoveTo(10, 20)))
        );
        assert_eq!(
            parse(br#"{"cmd":"mouse","do":"move-by","dx":-3,"dy":40}"#),
            Ok(Request::Mouse(MouseDo::MoveBy(-3, 40)))
        );
        assert_eq!(
            parse(br#"{"cmd":"mouse","do":"press","button":"right"}"#),
            Ok(Request::Mouse(MouseDo::Button(0x111, true)))
        );
        assert_eq!(
            parse(br#"{"cmd":"mouse","do":"release"}"#),
            Ok(Request::Mouse(MouseDo::Button(0x110, false)))
        );
        assert_eq!(
            parse(br#"{"cmd":"mouse","do":"scroll","notches":-2}"#),
            Ok(Request::Mouse(MouseDo::Scroll(-2)))
        );
        assert!(parse(br#"{"cmd":"mouse","do":"scroll","notches":0}"#).is_err());
        assert!(parse(br#"{"cmd":"mouse","do":"press","button":"fourth"}"#).is_err());
        assert!(parse(br#"{"cmd":"mouse","do":"move-by","dx":1e9,"dy":0}"#).is_err());
        assert!(parse(br#"{"cmd":"mouse","do":"fly"}"#).is_err());
        assert_eq!(
            parse(br#"{"cmd":"reload-mouse"}"#),
            Ok(Request::ReloadMouse)
        );
        assert_eq!(parse(b"[1]"), Err(ErrorCode::NotAnObject));
        assert_eq!(parse(b"{"), Err(ErrorCode::BadJson));
        assert_eq!(parse(br#"{"cmd":"dance"}"#), Err(ErrorCode::UnknownCommand));
    }

    #[test]
    fn lines_split_and_overlong_lines_are_refused_once() {
        let mut b = LineBuffer::default();
        assert!(b.push(b"{\"cmd\":").is_empty());
        assert_eq!(
            b.push(b"1}\nab\n"),
            vec![Ok(b"{\"cmd\":1}".to_vec()), Ok(b"ab".to_vec())]
        );
        let long = vec![b'x'; MAX_LINE + 10];
        assert_eq!(b.push(&long), vec![Err(ErrorCode::TooLong)]);
        assert!(b.push(&long).is_empty());
        assert_eq!(b.push(b"tail\nok\n"), vec![Ok(b"ok".to_vec())]);
    }

    #[test]
    fn replies() {
        assert_eq!(
            error_reply(ErrorCode::NotYet),
            "{\"error\":\"not-yet\",\"ok\":false}\n"
        );
        assert_eq!(ok_reply(Map::new()), "{\"ok\":true}\n");
    }
}
