// SPDX-License-Identifier: MIT OR Apache-2.0
//! Touchpad, keyboard and presenter packets (docs/22, part 5), written from the protocol's facts.
//!
//! A phone's touchpad sends `kdeconnect.mousepad.request` with a move (`dx`, `dy`), a scroll
//! (`scroll` with `dy`), a click (`singleclick`, `doubleclick`, `middleclick`, `rightclick`), a held
//! button (`singlehold`, `singlerelease`), text (`key`) or a numbered special key (`specialKey`),
//! with `shift`, `ctrl`, `alt` and `super`. `sendAck` asks for the same body back as
//! `kdeconnect.mousepad.echo` with `isAck`. A presenter remote sends `kdeconnect.presenter` with a
//! move, or `stop`. `kdeconnect.mousepad.keyboardstate` says whether a text box has the focus.

use serde_json::{Map, Value, json};

use crate::{Packet, kind};

/// One thing a touchpad or keyboard packet asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    /// Move the pointer by this much.
    Move(f64, f64),
    /// Scroll by this much; positive is down.
    Scroll(f64),
    /// Press and let go of a button.
    Click(Button),
    /// Two clicks of the first button.
    DoubleClick,
    /// Hold the first button down, or let it go.
    Hold(bool),
    /// Type this text, with these modifiers.
    Text(String, Vec<&'static str>),
    /// Press this Linux key, with these modifiers.
    Key(u32, Vec<&'static str>),
}

/// A mouse button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    /// The first (left) button.
    Left,
    /// The second (right) button.
    Right,
    /// The middle button.
    Middle,
}

impl Button {
    /// The word the compositor's `mouse` request takes.
    pub fn word(self) -> &'static str {
        match self {
            Button::Left => "left",
            Button::Right => "right",
            Button::Middle => "middle",
        }
    }
}

/// KDE's special key numbers and the Linux key each means. Numbers not listed mean nothing.
const SPECIAL: [(u64, u32); 27] = [
    (1, 14),   // Backspace
    (2, 15),   // Tab
    (4, 105),  // Left
    (5, 103),  // Up
    (6, 106),  // Right
    (7, 108),  // Down
    (8, 104),  // Page Up
    (9, 109),  // Page Down
    (10, 102), // Home
    (11, 107), // End
    (12, 28),  // Enter
    (13, 111), // Delete
    (14, 1),   // Escape
    (15, 99),  // SysRq
    (16, 70),  // Scroll Lock
    (21, 59),  // F1 to F10
    (22, 60),
    (23, 61),
    (24, 62),
    (25, 63),
    (26, 64),
    (27, 65),
    (28, 66),
    (29, 67),
    (30, 68),
    (31, 87), // F11
    (32, 88), // F12
];

/// The Linux key for KDE's special key `n`.
pub fn special_key(n: u64) -> Option<u32> {
    SPECIAL.iter().find(|(k, _)| *k == n).map(|(_, code)| *code)
}

/// KDE's special key number for Linux key `code`, to send.
pub fn special_number(code: u32) -> Option<u64> {
    SPECIAL.iter().find(|(_, c)| *c == code).map(|(n, _)| *n)
}

fn flag(body: &Map<String, Value>, k: &str) -> bool {
    body.get(k).and_then(Value::as_bool) == Some(true)
}

fn number(body: &Map<String, Value>, k: &str) -> Option<f64> {
    body.get(k)
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && v.abs() <= 10_000.0)
}

/// The modifiers held in a touchpad packet.
fn modifiers(body: &Map<String, Value>) -> Vec<&'static str> {
    ["shift", "ctrl", "alt", "super"]
        .into_iter()
        .filter(|m| flag(body, m))
        .collect()
}

/// What a `kdeconnect.mousepad.request` asks for. Anything else in it is ignored.
pub fn mousepad_from(p: &Packet) -> Option<Input> {
    if p.kind != kind::MOUSEPAD_REQUEST {
        return None;
    }
    let b = &p.body;
    let mods = modifiers(b);
    if let Some(text) = b.get("key").and_then(Value::as_str)
        && !text.is_empty()
    {
        // Control characters other than a new line are never typed.
        let text: String = text
            .chars()
            .filter(|c| *c == '\n' || !c.is_control())
            .take(1000)
            .collect();
        return (!text.is_empty()).then_some(Input::Text(text, mods));
    }
    if let Some(n) = b.get("specialKey").and_then(Value::as_u64)
        && n != 0
    {
        return special_key(n).map(|code| Input::Key(code, mods));
    }
    for (k, button) in [
        ("singleclick", Button::Left),
        ("rightclick", Button::Right),
        ("middleclick", Button::Middle),
    ] {
        if flag(b, k) {
            return Some(Input::Click(button));
        }
    }
    if flag(b, "doubleclick") {
        return Some(Input::DoubleClick);
    }
    if flag(b, "singlehold") {
        return Some(Input::Hold(true));
    }
    if flag(b, "singlerelease") {
        return Some(Input::Hold(false));
    }
    let (dx, dy) = (
        number(b, "dx").unwrap_or(0.0),
        number(b, "dy").unwrap_or(0.0),
    );
    if flag(b, "scroll") {
        return (dy != 0.0).then_some(Input::Scroll(dy));
    }
    (dx != 0.0 || dy != 0.0).then_some(Input::Move(dx, dy))
}

/// The answer a packet with `sendAck` asks for, or none.
pub fn echo(p: &Packet) -> Option<Packet> {
    if p.kind != kind::MOUSEPAD_REQUEST || !flag(&p.body, "sendAck") {
        return None;
    }
    let mut body = p.body.clone();
    body.remove("sendAck");
    body.insert("isAck".into(), Value::Bool(true));
    Some(Packet::new(kind::MOUSEPAD_ECHO, Value::Object(body)))
}

/// What a presenter packet asks for: a move of the pointer, or `None` for stop.
pub fn presenter_from(p: &Packet) -> Option<Option<(f64, f64)>> {
    if p.kind != kind::PRESENTER {
        return None;
    }
    if flag(&p.body, "stop") {
        return Some(None);
    }
    let (dx, dy) = (number(&p.body, "dx")?, number(&p.body, "dy")?);
    Some(Some((dx, dy)))
}

/// Tell the other side whether a text box has the focus here, so it offers its keyboard.
pub fn keyboard_state(on: bool) -> Packet {
    Packet::new(kind::MOUSEPAD_KEYBOARDSTATE, json!({"state": on}))
}

/// A touchpad packet to send to a computer (this device as its touchpad and keyboard).
pub fn mousepad_packet(what: &Input) -> Packet {
    let mut b = serde_json::Map::new();
    let mods = |b: &mut serde_json::Map<String, Value>, mods: &[&str]| {
        for m in mods {
            b.insert((*m).into(), Value::Bool(true));
        }
    };
    match what {
        Input::Move(dx, dy) => {
            b.insert("dx".into(), json!(dx));
            b.insert("dy".into(), json!(dy));
        }
        Input::Scroll(dy) => {
            b.insert("scroll".into(), Value::Bool(true));
            b.insert("dx".into(), json!(0.0));
            b.insert("dy".into(), json!(dy));
        }
        Input::Click(button) => {
            let k = match button {
                Button::Left => "singleclick",
                Button::Right => "rightclick",
                Button::Middle => "middleclick",
            };
            b.insert(k.into(), Value::Bool(true));
        }
        Input::DoubleClick => {
            b.insert("doubleclick".into(), Value::Bool(true));
        }
        Input::Hold(down) => {
            let k = if *down { "singlehold" } else { "singlerelease" };
            b.insert(k.into(), Value::Bool(true));
        }
        Input::Text(text, m) => {
            b.insert("key".into(), Value::String(text.clone()));
            mods(&mut b, m);
        }
        Input::Key(code, m) => {
            if let Some(n) = special_number(*code) {
                b.insert("specialKey".into(), json!(n));
            }
            mods(&mut b, m);
        }
    }
    Packet::new(kind::MOUSEPAD_REQUEST, Value::Object(b))
}

/// A presenter packet to send: a move, or stop.
pub fn presenter_packet(moved: Option<(f64, f64)>) -> Packet {
    match moved {
        Some((dx, dy)) => Packet::new(kind::PRESENTER, json!({"dx": dx, "dy": dy})),
        None => Packet::new(kind::PRESENTER, json!({"stop": true})),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(body: Value) -> Option<Input> {
        mousepad_from(&Packet::new(kind::MOUSEPAD_REQUEST, body))
    }

    #[test]
    fn touchpad_packets() {
        assert_eq!(
            pad(json!({"dx": 3.5, "dy": -2})),
            Some(Input::Move(3.5, -2.0))
        );
        assert_eq!(pad(json!({"dx": 0, "dy": 0})), None);
        assert_eq!(
            pad(json!({"scroll": true, "dx": 0, "dy": 4})),
            Some(Input::Scroll(4.0))
        );
        assert_eq!(
            pad(json!({"singleclick": true})),
            Some(Input::Click(Button::Left))
        );
        assert_eq!(
            pad(json!({"rightclick": true})),
            Some(Input::Click(Button::Right))
        );
        assert_eq!(pad(json!({"doubleclick": true})), Some(Input::DoubleClick));
        assert_eq!(pad(json!({"singlehold": true})), Some(Input::Hold(true)));
        assert_eq!(
            pad(json!({"key": "שלום"})),
            Some(Input::Text("שלום".into(), vec![]))
        );
        assert_eq!(
            pad(json!({"key": "c", "ctrl": true})),
            Some(Input::Text("c".into(), vec!["ctrl"]))
        );
        assert_eq!(pad(json!({"key": "\u{7}"})), None);
        assert_eq!(pad(json!({"specialKey": 9})), Some(Input::Key(109, vec![])));
        assert_eq!(pad(json!({"specialKey": 32})), Some(Input::Key(88, vec![])));
        assert_eq!(pad(json!({"specialKey": 3})), None);
        assert_eq!(
            pad(json!({"dx": 1e9, "dy": 1})),
            Some(Input::Move(0.0, 1.0))
        );
        assert_eq!(
            mousepad_from(&Packet::new(kind::PING, json!({"dx": 1}))),
            None
        );
    }

    #[test]
    fn echo_and_presenter() {
        let p = Packet::new(kind::MOUSEPAD_REQUEST, json!({"key": "a", "sendAck": true}));
        let e = echo(&p).expect("an echo");
        assert_eq!(e.kind, kind::MOUSEPAD_ECHO);
        assert_eq!(Value::Object(e.body), json!({"key": "a", "isAck": true}));
        assert!(echo(&Packet::new(kind::MOUSEPAD_REQUEST, json!({"key": "a"}))).is_none());
        let pr = |b| presenter_from(&Packet::new(kind::PRESENTER, b));
        assert_eq!(pr(json!({"dx": 0.5, "dy": 1})), Some(Some((0.5, 1.0))));
        assert_eq!(pr(json!({"stop": true})), Some(None));
        assert_eq!(pr(json!({})), None);
    }

    #[test]
    fn sending_round_trips() {
        for i in [
            Input::Move(2.0, -1.0),
            Input::Scroll(-3.0),
            Input::Click(Button::Middle),
            Input::DoubleClick,
            Input::Hold(false),
            Input::Text("hi".into(), vec!["shift"]),
            Input::Key(105, vec!["alt"]),
        ] {
            assert_eq!(
                mousepad_from(&mousepad_packet(&i)),
                Some(i.clone()),
                "{i:?}"
            );
        }
        for n in 1..=32 {
            if let Some(code) = special_key(n) {
                assert_eq!(special_number(code), Some(n));
            }
        }
    }
}
