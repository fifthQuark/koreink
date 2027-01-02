// SPDX-License-Identifier: MIT OR Apache-2.0
//! The control socket server (docs/01, "Control socket"): `$XDG_RUNTIME_DIR/koreink.sock`,
//! mode 0600, one JSON object per line each way.
//!
//! A bad or very long line gets an error reply and never stops the compositor. A client that does
//! not read its replies is disconnected once [`MAX_PENDING`] bytes wait for it.

use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use smithay::reexports::calloop::generic::Generic;
use smithay::reexports::calloop::{
    Interest, LoopHandle, Mode as LoopMode, PostAction, RegistrationToken,
};

use crate::ipc::{self, ErrorCode, LineBuffer, Request};
use crate::state::Koreink;

/// Most reply bytes kept for a client that does not read.
pub const MAX_PENDING: usize = 1 << 20;

/// Most clients at once.
pub const MAX_CLIENTS: usize = 64;

/// The socket path: `KOREINK_SOCKET`, or `koreink.sock` in `XDG_RUNTIME_DIR`.
pub fn socket_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("KOREINK_SOCKET").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|d| !d.is_empty())
        .map(|d| PathBuf::from(d).join("koreink.sock"))
}

#[derive(Debug)]
struct Conn {
    writer: UnixStream,
    lines: LineBuffer,
    out: Vec<u8>,
    subscribed: bool,
    token: Option<RegistrationToken>,
}

/// Connected control clients.
#[derive(Debug, Default)]
pub struct Control {
    conns: HashMap<u64, Conn>,
    next_id: u64,
    path: Option<PathBuf>,
}

impl Control {
    /// Bytes waiting to be written to some client.
    pub fn has_output(&self) -> bool {
        self.conns.values().any(|c| !c.out.is_empty())
    }

    /// Number of connected clients.
    pub fn clients(&self) -> usize {
        self.conns.len()
    }

    fn send(&mut self, id: u64, text: &str) {
        if let Some(c) = self.conns.get_mut(&id) {
            c.out.extend_from_slice(text.as_bytes());
        }
    }

    /// Write what can be written without blocking; drop clients that fall too far behind.
    /// Returns the registrations to remove from the event loop.
    fn flush(&mut self) -> Vec<RegistrationToken> {
        let mut dead = Vec::new();
        for (&id, c) in &mut self.conns {
            while !c.out.is_empty() {
                match c.writer.write(&c.out) {
                    Ok(0) => {
                        dead.push(id);
                        break;
                    }
                    Ok(n) => {
                        c.out.drain(..n.min(c.out.len()));
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(e) if e.kind() == ErrorKind::Interrupted => {}
                    Err(_) => {
                        dead.push(id);
                        break;
                    }
                }
            }
            if c.out.len() > MAX_PENDING {
                dead.push(id);
            }
        }
        dead.iter()
            .filter_map(|id| self.conns.remove(id))
            .filter_map(|c| c.token)
            .collect()
    }
}

impl Drop for Control {
    fn drop(&mut self) {
        if let Some(p) = &self.path {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Bind the socket at `path` and serve it on `handle`'s loop. A stale socket from a crashed run
/// is replaced; a live one is an error.
pub fn listen(
    handle: &LoopHandle<'static, Koreink>,
    state: &mut Koreink,
    path: &Path,
) -> std::io::Result<()> {
    if UnixStream::connect(path).is_ok() {
        return Err(std::io::Error::new(
            ErrorKind::AddrInUse,
            path.display().to_string(),
        ));
    }
    let _ = std::fs::remove_file(path);
    let listener = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    listener.set_nonblocking(true)?;
    state.control.path = Some(path.to_path_buf());
    let loop_handle = handle.clone();
    handle
        .insert_source(
            Generic::new(listener, Interest::READ, LoopMode::Level),
            move |_, listener, state| {
                loop {
                    match listener.accept() {
                        Ok((stream, _)) => accept(&loop_handle, state, stream),
                        Err(e) if e.kind() == ErrorKind::Interrupted => {}
                        Err(_) => break,
                    }
                }
                Ok(PostAction::Continue)
            },
        )
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok(())
}

fn accept(handle: &LoopHandle<'static, Koreink>, state: &mut Koreink, stream: UnixStream) {
    if state.control.conns.len() >= MAX_CLIENTS || stream.set_nonblocking(true).is_err() {
        return;
    }
    let Ok(writer) = stream.try_clone() else {
        return;
    };
    let id = state.control.next_id;
    state.control.next_id += 1;
    state.control.conns.insert(
        id,
        Conn {
            writer,
            lines: LineBuffer::default(),
            out: Vec::new(),
            subscribed: false,
            token: None,
        },
    );
    let token = handle.insert_source(
        Generic::new(stream, Interest::READ, LoopMode::Level),
        move |_, stream, state| {
            let mut buf = [0u8; 4096];
            loop {
                match (&**stream).read(&mut buf) {
                    Ok(0) => {
                        state.control.conns.remove(&id);
                        return Ok(PostAction::Remove);
                    }
                    Ok(n) => {
                        let data = buf.get(..n).unwrap_or_default();
                        let lines = match state.control.conns.get_mut(&id) {
                            Some(c) => c.lines.push(data),
                            None => return Ok(PostAction::Remove),
                        };
                        for line in lines {
                            handle_line(state, id, line);
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(PostAction::Continue),
                    Err(e) if e.kind() == ErrorKind::Interrupted => {}
                    Err(_) => {
                        state.control.conns.remove(&id);
                        return Ok(PostAction::Remove);
                    }
                }
            }
        },
    );
    match token {
        Ok(t) => {
            if let Some(c) = state.control.conns.get_mut(&id) {
                c.token = Some(t);
            }
        }
        Err(_) => {
            state.control.conns.remove(&id);
        }
    }
}

/// Answer one request line from client `id`.
pub fn handle_line(state: &mut Koreink, id: u64, line: Result<Vec<u8>, ErrorCode>) {
    let reply = match line.and_then(|l| ipc::parse(&l)) {
        Ok(request) => match answer(state, id, request) {
            Ok(fields) => ipc::ok_reply(fields),
            Err(code) => ipc::error_reply(code),
        },
        Err(code) => ipc::error_reply(code),
    };
    state.control.send(id, &reply);
}

fn answer(state: &mut Koreink, id: u64, request: Request) -> Result<Map<String, Value>, ErrorCode> {
    let none = Map::new();
    match request {
        Request::GetState => Ok(state.state_json()),
        Request::Subscribe => {
            if let Some(c) = state.control.conns.get_mut(&id) {
                c.subscribed = true;
            }
            Ok(state.state_json())
        }
        Request::Refresh => {
            state.full_refresh();
            Ok(none)
        }
        Request::SetColor(c) => {
            state.settings.color = Some(c);
            state.settings_changed();
            Ok(none)
        }
        Request::SetMode { mode, app_id } => {
            match app_id {
                Some(app) => {
                    state.settings.app_modes.insert(app, mode);
                }
                None => state.settings.mode = mode,
            }
            state.mode_changed();
            Ok(none)
        }
        Request::SetPen { on, app_id } => {
            match app_id {
                Some(app) => {
                    state.settings.app_pen.insert(app, on);
                }
                None => state.settings.pen = on,
            }
            state.mode_changed();
            Ok(none)
        }
        Request::SetPenBoost { on } => {
            state.set_pen_boost(on);
            Ok(none)
        }
        Request::SetAppSize { app_id, scale } => {
            if (scale.scale() - 1.0).abs() < 1e-9 {
                state.settings.app_sizes.remove(&app_id);
            } else if state.settings.app_sizes.len() < 256
                || state.settings.app_sizes.contains_key(&app_id)
            {
                state.settings.app_sizes.insert(app_id.clone(), scale);
            } else {
                return Err(ErrorCode::Failed);
            }
            state.app_size_changed(&app_id);
            Ok(none)
        }
        Request::SetAppMode { app_id, mode } => {
            state.settings.app_modes.insert(app_id, mode);
            state.mode_changed();
            Ok(none)
        }
        Request::SetTone { tone, app_id } => {
            match app_id {
                Some(app) => {
                    state.settings.app_tones.insert(app, tone);
                }
                None => state.settings.tone = tone,
            }
            state.settings_changed();
            Ok(none)
        }
        // The shell shows Home; without a subscribed shell there is nothing to show.
        Request::Home => {
            if state.control.conns.values().any(|c| c.subscribed) {
                state.gesture_action(crate::gesture::Action::Home);
                Ok(none)
            } else {
                Err(ErrorCode::NoShell)
            }
        }
        Request::Rotate(deg) => {
            let r = match deg {
                Some(d) => crate::rotation::Rotation::from_degrees(d).ok_or(ErrorCode::BadValue)?,
                None => state.rotation.next(),
            };
            state.set_rotation(r);
            Ok(none)
        }
        Request::SetSleepAfter(seconds) => {
            state.sleep_after =
                (seconds > 0).then(|| std::time::Duration::from_secs(u64::from(seconds)));
            Ok(none)
        }
        Request::SetCleanEvery(pages) => {
            let mut cfg = state.policy.config().clone();
            cfg.full_every_pages = pages;
            state.policy.set_config(cfg);
            state.state_changed = true;
            Ok(none)
        }
        // Like the power key: the shell sleeps or wakes, so it must be there.
        Request::Sleep => {
            if state.control.conns.values().any(|c| c.subscribed) {
                state.gesture_action(crate::gesture::Action::Sleep);
                Ok(none)
            } else {
                Err(ErrorCode::NoShell)
            }
        }
        Request::Cover(closed) => {
            state.set_cover(closed);
            Ok(none)
        }
        Request::Touch { phase, x, y } => {
            let (x, y) = (f64::from(x), f64::from(y));
            let time = u32::try_from(state.now().as_millis()).unwrap_or(u32::MAX);
            match phase {
                crate::ipc::TouchPhase::Down => state.touch_down(PRETEND_SLOT, (x, y), time),
                crate::ipc::TouchPhase::Move => state.touch_motion(PRETEND_SLOT, (x, y), time),
                crate::ipc::TouchPhase::Up => state.touch_up(PRETEND_SLOT, time),
            }
            state.touch_frame();
            Ok(none)
        }
        Request::Mouse(what) => {
            let time = u32::try_from(state.now().as_millis()).unwrap_or(u32::MAX);
            // A pretend mouse is a connected mouse, so Settings shows its page.
            if !state.mouse.devices.contains(PRETEND_MOUSE) {
                state.pointer_device_added(PRETEND_MOUSE.to_owned(), false);
            }
            match what {
                crate::ipc::MouseDo::MoveTo(x, y) => {
                    let at = state.panel_to_logical((f64::from(x), f64::from(y)));
                    state.pointer_used();
                    state.pointer_moved_to(at, time);
                }
                crate::ipc::MouseDo::MoveBy(dx, dy) => {
                    state.pointer_moved_by((f64::from(dx), f64::from(dy)).into(), time);
                }
                crate::ipc::MouseDo::Button(button, pressed) => {
                    state.pointer_button(button, pressed, time);
                }
                crate::ipc::MouseDo::Scroll(notches) => {
                    use smithay::backend::input::{Axis, AxisSource};
                    let frame = smithay::input::pointer::AxisFrame::new(time)
                        .source(AxisSource::Wheel)
                        .value(Axis::Vertical, f64::from(notches) * 15.0)
                        .v120(Axis::Vertical, notches * 120);
                    state.pointer_axis(frame);
                }
            }
            Ok(none)
        }
        Request::ReloadMouse => {
            state.reload_mouse();
            Ok(none)
        }
        Request::Key { device, code } => {
            for pressed in [true, false] {
                if !state.page_key(&device, code, pressed) && pressed {
                    state.tap_key(code);
                }
            }
            Ok(none)
        }
        Request::Type { text, code, mods } => {
            match code {
                Some(code) => state.tap_key_with(code + 8, &mods),
                None => state.type_text(&text, &mods),
            }
            Ok(none)
        }
        Request::ReloadGestures => {
            // A file with mistakes still works for the lines that are right (docs/04).
            let table = crate::gesture::settings_path()
                .map(|p| crate::gesture::load(&p).0)
                .unwrap_or_default();
            state.set_gestures(table);
            Ok(none)
        }
        Request::ReloadPen => {
            state.reload_pen(crate::tables::pen_settings());
            Ok(none)
        }
        Request::PenCalibrate(step) => match step {
            ipc::PenCalibrate::Start => {
                state.pen_calibrate_start();
                Ok(none)
            }
            ipc::PenCalibrate::Cancel => {
                state.pen_calibrate_cancel();
                Ok(none)
            }
            ipc::PenCalibrate::Fit(points) => {
                let points: Vec<[f64; 4]> = points.iter().map(|p| p.map(f64::from)).collect();
                let (key, fit) = state.pen_calibrate_fit(&points)?;
                let mut m = Map::new();
                m.insert("device".into(), Value::from(key));
                m.insert("before_mm".into(), Value::from(fit.before_mm));
                m.insert("after_mm".into(), Value::from(fit.after_mm));
                match fit.redo {
                    Some(i) => {
                        m.insert("redo".into(), Value::from(i));
                    }
                    None => {
                        m.insert("matrix".into(), Value::from(fit.map.0.to_vec()));
                        m.insert("seconds".into(), Value::from(crate::pen::TRIAL.as_secs()));
                    }
                }
                Ok(m)
            }
        },
        Request::Pen {
            phase,
            x,
            y,
            pressure,
            tilt,
        } => {
            pretend_pen(state, phase, (f64::from(x), f64::from(y)), pressure, tilt);
            Ok(none)
        }
        Request::ReloadButtons => {
            state.buttons = crate::tables::page_buttons().0;
            state.state_changed = true;
            Ok(none)
        }
        Request::SetKeyboardLayout(layout) => {
            let keyboard = state.seat.get_keyboard().ok_or(ErrorCode::Failed)?;
            let xkb = smithay::input::keyboard::XkbConfig {
                layout: &layout,
                options: layout
                    .contains(',')
                    .then(|| "grp:alt_shift_toggle".to_owned()),
                ..Default::default()
            };
            keyboard
                .set_xkb_config(state, xkb)
                .map_err(|_| ErrorCode::BadValue)?;
            Ok(none)
        }
        Request::LearnButtons(on) => {
            state.learning = on.then(|| (state.now(), 0));
            state.state_changed = true;
            Ok(none)
        }
        Request::SetSize(size) => {
            state.set_size(size);
            Ok(none)
        }
        Request::Focus { app_id } => {
            let w = state
                .find_window(app_id.as_deref())
                .ok_or(ErrorCode::NoWindow)?;
            state.focus(Some(w));
            Ok(none)
        }
        // A hidden app cannot be found, and nothing is closed from the locked screen.
        Request::Close { .. } if state.lock.locked => Err(ErrorCode::Locked),
        Request::Close { app_id } => {
            let w = state
                .find_window(app_id.as_deref())
                .ok_or(ErrorCode::NoWindow)?;
            if let Some(t) = w.toplevel() {
                t.send_close();
            }
            Ok(none)
        }
        // Passed on to the shell, which knows the book; the reader in front is the one reading.
        Request::Reading { path } => {
            let path = path.to_str().ok_or(ErrorCode::BadValue)?.to_owned();
            let focused = state.focused_app_id();
            if state.reading_reports.len() < 64 {
                state.reading_reports.push((path, focused));
            }
            Ok(none)
        }
        Request::PageTurned => {
            state.app_page_turned();
            Ok(none)
        }
        Request::Lock { reading } => {
            state.lock_to(reading);
            Ok(none)
        }
        Request::StartLock { reading } => {
            state.start_lock(reading);
            Ok(none)
        }
        Request::LockKind { reading } => {
            if state.set_reading_default(reading) {
                Ok(none)
            } else {
                Err(ErrorCode::Locked)
            }
        }
        Request::Unlock { secret } => {
            if !state.lock.locked {
                return Ok(none);
            }
            if crate::lock::check(state, secret) {
                Ok(none)
            } else {
                Err(ErrorCode::Failed)
            }
        }
        Request::Start { role } => {
            let (program, args, trust) = match role {
                // While the lock asks for the PIN alone, no book opens (D145).
                ipc::StartRole::Reader(_) if state.lock.locked && !state.lock.reading => {
                    return Err(ErrorCode::Locked);
                }
                ipc::StartRole::Reader(files) => {
                    let mut args = Vec::new();
                    if state.lock.locked {
                        // The reader's own locked setting: no links to apps, no saving or
                        // sharing elsewhere (docs/18).
                        args.push("--locked".to_owned());
                    }
                    args.extend(files);
                    (
                        std::path::PathBuf::from(crate::lock::READER),
                        args,
                        crate::lock::Trust::Reader,
                    )
                }
                ipc::StartRole::Keyboard(id) => {
                    let command = crate::lock::keyboard_command(&crate::lock::keyboard_dirs(), &id)
                        .ok_or(ErrorCode::BadValue)?;
                    let (program, args) = command.split_first().ok_or(ErrorCode::BadValue)?;
                    (
                        std::path::PathBuf::from(program),
                        args.to_vec(),
                        crate::lock::Trust::Keyboard,
                    )
                }
            };
            let env = state.lock.env.clone();
            let dh = state.dh.clone();
            let pid = crate::lock::spawn_trusted(&dh, &program, &args, &env, trust)
                .map_err(|_| ErrorCode::Failed)?;
            let mut m = Map::new();
            m.insert("pid".into(), Value::from(pid));
            Ok(m)
        }
        Request::PenOut {
            path,
            ratio_milli,
            keys,
        } => {
            let ratio = f64::from(ratio_milli) / 1000.0;
            let out = match path {
                Some(p) => {
                    let mut out =
                        crate::pen_out::PenOut::open(&p, ratio).ok_or(ErrorCode::Failed)?;
                    out.set_keys(keys);
                    Some(out)
                }
                None => None,
            };
            state.set_pen_out(out);
            Ok(none)
        }
        Request::Shot { path, what } => {
            crate::shot::save(&state.screen, what, &path).map_err(|_| ErrorCode::Failed)?;
            Ok(none)
        }
    }
}

/// The device name of the pretend mouse.
const PRETEND_MOUSE: &str = "koreink-pretend-mouse";

/// The touch slot of a pretend finger, apart from real ones.
const PRETEND_SLOT: i32 = 9;

/// Send the state to subscribers if it changed, and write waiting replies. Called once per loop.
pub fn after_dispatch(handle: &LoopHandle<'static, Koreink>, state: &mut Koreink) {
    if std::mem::take(&mut state.state_changed) {
        let mut fields = state.state_json();
        fields.insert("event".into(), Value::String("state".into()));
        let text = ipc::ok_reply(fields);
        let ids: Vec<u64> = state
            .control
            .conns
            .iter()
            .filter(|(_, c)| c.subscribed)
            .map(|(&id, _)| id)
            .collect();
        for id in ids {
            state.control.send(id, &text);
        }
    }
    // Gestures that belong to the shell go to everyone subscribed, as `ask` events. They wait
    // while nobody is subscribed, such as while the shell restarts.
    if !state.shell_asks.is_empty() && state.control.conns.values().any(|c| c.subscribed) {
        let ids: Vec<u64> = state
            .control
            .conns
            .iter()
            .filter(|(_, c)| c.subscribed)
            .map(|(&id, _)| id)
            .collect();
        for action in std::mem::take(&mut state.shell_asks) {
            let mut fields = Map::new();
            fields.insert("event".into(), Value::String("ask".into()));
            fields.insert("action".into(), Value::String(action.name()));
            let text = ipc::ok_reply(fields);
            for &id in &ids {
                state.control.send(id, &text);
            }
        }
    }
    // Buttons pressed while "Set up by pressing" listens.
    if !state.learned.is_empty() && state.control.conns.values().any(|c| c.subscribed) {
        let ids: Vec<u64> = state
            .control
            .conns
            .iter()
            .filter(|(_, c)| c.subscribed)
            .map(|(&id, _)| id)
            .collect();
        for (device, code) in std::mem::take(&mut state.learned) {
            let mut fields = Map::new();
            fields.insert("event".into(), Value::String("button".into()));
            fields.insert("device".into(), Value::String(device));
            fields.insert("code".into(), Value::from(code));
            let text = ipc::ok_reply(fields);
            for &id in &ids {
                state.control.send(id, &text);
            }
        }
    }
    // Presses while a panel is open; dropped while nobody listens, since they are only for now.
    let presses = std::mem::take(&mut state.panel_presses);
    if !presses.is_empty() {
        let ids: Vec<u64> = state
            .control
            .conns
            .iter()
            .filter(|(_, c)| c.subscribed)
            .map(|(&id, _)| id)
            .collect();
        for layer in presses {
            let mut fields = Map::new();
            fields.insert("event".into(), Value::String("press".into()));
            fields.insert("layer".into(), layer.map_or(Value::Null, Value::String));
            let text = ipc::ok_reply(fields);
            for &id in &ids {
                state.control.send(id, &text);
            }
        }
    }
    if !state.reading_reports.is_empty() && state.control.conns.values().any(|c| c.subscribed) {
        let ids: Vec<u64> = state
            .control
            .conns
            .iter()
            .filter(|(_, c)| c.subscribed)
            .map(|(&id, _)| id)
            .collect();
        for (path, app) in std::mem::take(&mut state.reading_reports) {
            let mut fields = Map::new();
            fields.insert("event".into(), Value::String("reading".into()));
            fields.insert("path".into(), Value::String(path));
            fields.insert("app_id".into(), app.map_or(Value::Null, Value::String));
            let text = ipc::ok_reply(fields);
            for &id in &ids {
                state.control.send(id, &text);
            }
        }
    }
    for token in state.control.flush() {
        handle.remove(token);
    }
}

/// A pretend pen event (`{"cmd":"pen"}`), for the simulator and tests. The pretend pen is built into
/// the screen.
fn pretend_pen(
    state: &mut Koreink,
    phase: ipc::PenPhase,
    p: (f64, f64),
    pressure: Option<u16>,
    tilt: Option<(i16, i16)>,
) {
    use smithay::backend::input::{TabletToolCapabilities, TabletToolDescriptor, TabletToolType};
    use smithay::wayland::tablet_manager::TabletDescriptor;
    let tablet = TabletDescriptor {
        name: "Pretend Pen".into(), // text-check: not for people (a device name)
        usb_id: None,
        syspath: None,
    };
    let tool = TabletToolDescriptor {
        tool_type: TabletToolType::Pen,
        hardware_serial: 1,
        hardware_id_wacom: 0,
        capabilities: TabletToolCapabilities::PRESSURE | TabletToolCapabilities::TILT,
    };
    state.pen_device_added(&tablet, true);
    let time = u32::try_from(state.now().as_millis()).unwrap_or(u32::MAX);
    let axes = crate::state::PenAxes {
        pressure: pressure.map(|v| f64::from(v) / 1000.0),
        tilt: tilt.map(|(a, b)| (f64::from(a), f64::from(b))),
        distance: None,
    };
    match phase {
        ipc::PenPhase::Near => {
            state.pen_proximity(&tablet, &tool, p, true, time);
            state.pen_motion(&tablet, &tool, p, axes, time);
        }
        ipc::PenPhase::Down => {
            state.pen_motion(&tablet, &tool, p, axes, time);
            state.pen_tip(&tablet, &tool, p, true, time);
        }
        ipc::PenPhase::Move => state.pen_motion(&tablet, &tool, p, axes, time),
        ipc::PenPhase::Up => state.pen_tip(&tablet, &tool, p, false, time),
        ipc::PenPhase::Away => state.pen_proximity(&tablet, &tool, p, false, time),
        ipc::PenPhase::Press | ipc::PenPhase::Release => {
            let pressed = phase == ipc::PenPhase::Press;
            state.pen_button(&tablet, &tool, BTN_STYLUS, pressed, time);
        }
    }
}

/// Linux `BTN_STYLUS`: the pretend pen's side button.
const BTN_STYLUS: u32 = 0x14b;
