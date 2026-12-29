// SPDX-License-Identifier: MIT OR Apache-2.0
//! Mouse and touchpad through the whole compositor (docs/04, "Mouse and touchpad"; D96): the
//! cursor appears only while a mouse is used, is drawn above everything and goes when a finger
//! touches; clicks and the wheel reach apps; a push against an edge does that edge's action.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
// Setting the cursor theme's environment before any thread starts needs `unsafe` since Rust 2024.
#![allow(unsafe_code)]

mod common;

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Once;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use common::{Client, Cmd, compositor, connect, run_for};
use koreink::gesture::Action;
use koreink::run::Compositor;
use smithay::backend::input::{Axis, AxisSource};
use smithay::input::pointer::AxisFrame;

const W: usize = 600;
const H: usize = 800;
const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;

/// A cursor theme of one plain picture, so the test does not depend on the system's theme: a
/// 24 by 24 black square, its hot spot at the top left. Xcursor's file format: a header, a table
/// of contents, then one image chunk of ARGB pixels.
fn test_theme() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("koreink-mouse-test-{}", std::process::id()));
    let cursors = dir.join("koreink-test").join("cursors");
    std::fs::create_dir_all(&cursors).unwrap();
    let side = 24u32;
    let mut f: Vec<u8> = Vec::new();
    let put = |v: u32, f: &mut Vec<u8>| f.extend_from_slice(&v.to_le_bytes());
    // File header: magic, header size, version, entries in the table.
    f.extend_from_slice(b"Xcur");
    put(16, &mut f);
    put(0x1_0000, &mut f);
    put(1, &mut f);
    // Table entry: image type, nominal size, where the chunk starts.
    put(0xfffd_0002, &mut f);
    put(side, &mut f);
    put(16 + 12, &mut f);
    // Image chunk: header size, type, size, version, width, height, hot x, hot y, delay.
    for v in [36, 0xfffd_0002, side, 1, side, side, 0, 0, 0] {
        put(v, &mut f);
    }
    for _ in 0..side * side {
        put(0xff00_0000, &mut f);
    }
    std::fs::write(cursors.join("default"), &f).unwrap();
    dir
}

fn setup() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let dir = test_theme();
        // SAFETY: called once, before this test binary starts any compositor or client thread
        // that reads the environment.
        unsafe {
            std::env::set_var("XCURSOR_PATH", &dir);
            std::env::set_var("XCURSOR_THEME", "koreink-test");
        }
    });
}

/// A compositor with a mouse plugged in.
fn with_mouse() -> Compositor {
    let mut c = compositor("generic-mono16", W, H);
    c.state.pointer_device_added("USB Mouse".into(), false);
    c
}

fn buttons(c: &mut Compositor, client: &Client) -> Vec<u32> {
    let (tx, rx) = channel();
    client.tx.send(Cmd::Buttons(tx)).unwrap();
    for _ in 0..1000 {
        run_for(c, Duration::from_millis(10));
        if let Ok(b) = rx.try_recv() {
            return b.0;
        }
    }
    panic!("no buttons");
}

fn time(c: &Compositor) -> u32 {
    c.now().as_millis() as u32
}

/// Is the panel pixel at (x, y) dark on the shadow (what is combined) now?
fn dark(c: &Compositor, x: usize, y: usize) -> bool {
    let p = c.state.screen.shadow()[y * W + x];
    (p & 0xff) < 0x40 && ((p >> 8) & 0xff) < 0x40 && ((p >> 16) & 0xff) < 0x40
}

#[test]
fn the_cursor_shows_with_the_mouse_and_goes_with_a_finger() {
    setup();
    let mut c = with_mouse();
    let _client = connect(&mut c);
    run_for(&mut c, Duration::from_millis(500));
    assert!(!c.state.mouse.shown, "no cursor before a mouse is used");
    assert!(!dark(&c, 305, 405));

    // A mouse moves the pointer to about the middle.
    let start = c.state.seat.get_pointer().unwrap().current_location();
    let t = time(&c);
    c.state
        .pointer_moved_by((300.0 - start.x, 400.0 - start.y).into(), t);
    run_for(&mut c, Duration::from_millis(500));
    assert!(c.state.mouse.shown);
    assert!(dark(&c, 305, 405), "the cursor is drawn at the pointer");
    assert!(
        !dark(&c, 295, 395),
        "the hot spot is the picture's top left"
    );

    // Moving on leaves nothing behind.
    let t = time(&c);
    c.state.pointer_moved_by((100.0, 0.0).into(), t);
    run_for(&mut c, Duration::from_millis(500));
    assert!(dark(&c, 405, 405));
    assert!(!dark(&c, 305, 405));

    // A finger hides it.
    let t = time(&c);
    c.state.touch_down(0, (50.0, 600.0), t);
    c.state.touch_frame();
    c.state.touch_up(0, t + 50);
    c.state.touch_frame();
    run_for(&mut c, Duration::from_millis(500));
    assert!(!c.state.mouse.shown);
    assert!(!dark(&c, 405, 405));
}

#[test]
fn clicks_reach_the_app_under_the_pointer() {
    setup();
    let mut c = with_mouse();
    let client = connect(&mut c);
    run_for(&mut c, Duration::from_millis(500));
    let t = time(&c);
    c.state.pointer_moved_to((200.0, 300.0).into(), t);
    for b in [BTN_LEFT, BTN_RIGHT] {
        c.state.pointer_button(b, true, t);
        c.state.pointer_button(b, false, t + 20);
    }
    let frame = AxisFrame::new(t)
        .source(AxisSource::Wheel)
        .value(Axis::Vertical, 15.0)
        .v120(Axis::Vertical, 120);
    c.state.pointer_axis(frame);
    assert_eq!(buttons(&mut c, &client), vec![BTN_LEFT, BTN_RIGHT]);
    assert!(c.state.mouse.shown, "a click shows the cursor too");
}

#[test]
fn a_moving_cursor_is_drawn_fast_and_settled_later() {
    setup();
    let mut c = with_mouse();
    let _client = connect(&mut c);
    run_for(&mut c, Duration::from_millis(1000));
    let t = time(&c);
    c.state.pointer_moved_to((100.0, 100.0).into(), t);
    c.state.pointer_used();
    run_for(&mut c, Duration::from_millis(100));
    for i in 1..=5 {
        let t = time(&c);
        c.state
            .pointer_moved_by((10.0 * f64::from(i), 0.0).into(), t);
        run_for(&mut c, Duration::from_millis(60));
    }
    assert!(
        c.state.policy.fast_pending(),
        "cursor moves wait for a settle pass"
    );
    run_for(&mut c, Duration::from_secs(3));
    assert!(
        !c.state.policy.fast_pending(),
        "and get it once the mouse rests"
    );
}

#[test]
fn pushing_against_the_top_opens_quick_settings_and_the_bottom_goes_home() {
    setup();
    let mut c = compositor("generic-mono16", W, H);
    let _client = connect(&mut c);
    run_for(&mut c, Duration::from_millis(500));
    let t = time(&c);
    c.state.pointer_moved_to((300.0, 5.0).into(), t);
    // A small bump against the edge does nothing.
    c.state.pointer_moved_by((0.0, -30.0).into(), t);
    run_for(&mut c, Duration::from_millis(50));
    assert!(c.state.shell_asks.is_empty());
    // About a centimetre more, quickly, does what a swipe down from the top does.
    for _ in 0..8 {
        let t = time(&c);
        c.state.pointer_moved_by((0.0, -20.0).into(), t);
        run_for(&mut c, Duration::from_millis(20));
    }
    assert_eq!(c.state.shell_asks, vec![Action::QuickSettings]);
    // Only once per push.
    let t = time(&c);
    c.state.pointer_moved_by((0.0, -300.0).into(), t);
    assert_eq!(c.state.shell_asks.len(), 1);
    c.state.shell_asks.clear();

    let t = time(&c);
    c.state.pointer_moved_by((0.0, 2000.0).into(), t);
    let t = time(&c);
    c.state.pointer_moved_by((0.0, 200.0).into(), t);
    assert_eq!(c.state.shell_asks, vec![Action::Home]);
}

#[test]
fn a_push_follows_the_gestures_table() {
    setup();
    let mut c = compositor("generic-mono16", W, H);
    let (table, problems) = koreink::gesture::Table::parse("edge-top = \"none\"\n");
    assert!(problems.is_empty());
    c.state.set_gestures(table);
    let t = time(&c);
    c.state.pointer_moved_to((300.0, 0.0).into(), t);
    c.state.pointer_moved_by((0.0, -400.0).into(), t);
    assert!(c.state.shell_asks.is_empty());
}

#[test]
fn the_state_lists_mice_and_touchpads_and_the_cursor_goes_with_the_last() {
    setup();
    let mut c = compositor("generic-mono16", W, H);
    c.state.pointer_device_added("USB Mouse".into(), false);
    c.state.pointer_device_added("Touchpad".into(), true);
    let state = c.state.state_json();
    let mouse = &state["mouse"];
    assert_eq!(
        mouse["devices"],
        serde_json::json!(["Touchpad", "USB Mouse"])
    );
    assert_eq!(mouse["touchpad"], true);
    assert_eq!(mouse["tap"], true);
    c.state.pointer_used();
    c.state.pointer_device_removed("Touchpad");
    assert!(c.state.mouse.shown);
    c.state.pointer_device_removed("USB Mouse");
    assert!(!c.state.mouse.shown);
    assert_eq!(c.state.state_json()["mouse"]["touchpad"], false);
}

#[test]
fn no_cursor_without_a_mouse_or_touchpad() {
    setup();
    let mut c = compositor("generic-mono16", W, H);
    let client = connect(&mut c);
    run_for(&mut c, Duration::from_millis(500));
    // Pointer events with no mouse or touchpad connected, as some screens send for a finger
    // or pen: they still reach the app, but no cursor appears.
    let t = time(&c);
    c.state.pointer_moved_to((300.0, 400.0).into(), t);
    c.state.pointer_button(BTN_LEFT, true, t);
    c.state.pointer_button(BTN_LEFT, false, t + 20);
    c.state.pointer_moved_by((10.0, 0.0).into(), t + 30);
    run_for(&mut c, Duration::from_millis(500));
    assert_eq!(buttons(&mut c, &client), vec![BTN_LEFT]);
    assert!(!c.state.mouse.shown);
    assert!(!dark(&c, 315, 405));

    // Plugged in and used: the cursor appears. Unplugged: it goes, and plugging it back in
    // brings it only once the mouse moves.
    c.state.pointer_device_added("USB Mouse".into(), false);
    assert!(!c.state.mouse.shown, "plugging in alone shows nothing");
    let t = time(&c);
    c.state.pointer_moved_by((10.0, 0.0).into(), t);
    run_for(&mut c, Duration::from_millis(500));
    assert!(c.state.mouse.shown);
    assert!(dark(&c, 325, 405));
    c.state.pointer_device_removed("USB Mouse");
    run_for(&mut c, Duration::from_millis(500));
    assert!(!c.state.mouse.shown);
    assert!(!dark(&c, 325, 405));
    c.state.pointer_device_added("USB Mouse".into(), false);
    run_for(&mut c, Duration::from_millis(500));
    assert!(!c.state.mouse.shown);
}

/// A fake refresh adapter that answers every hint and passes on what it is sent.
fn fake_adapter() -> (koreink::refresh::Link, Receiver<serde_json::Value>) {
    let (ours, theirs) = UnixStream::pair().unwrap();
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut out = theirs.try_clone().unwrap();
        out.write_all(
            b"{\"hello\":1,\"driver\":\"test\",\"classes\":[\"fast\",\"text\",\"quality\",\"full\"]}\n",
        )
        .unwrap();
        for line in BufReader::new(theirs).lines() {
            let Ok(line) = line else { return };
            let v: serde_json::Value = serde_json::from_str(&line).unwrap_or_default();
            if let Some(id) = v.get("id").and_then(serde_json::Value::as_u64) {
                let _ = out.write_all(format!("{{\"id\":{id},\"ok\":true}}\n").as_bytes());
            }
            if tx.send(v).is_err() {
                return;
            }
        }
    });
    let link = koreink::refresh::Link::handshake(ours, Duration::from_secs(2)).unwrap();
    (link, rx)
}

fn hints(rx: &Receiver<serde_json::Value>) -> Vec<serde_json::Value> {
    let mut out = Vec::new();
    while let Ok(v) = rx.recv_timeout(Duration::from_millis(200)) {
        if v.get("id").is_some() {
            out.push(v);
        }
    }
    out
}

#[test]
fn the_cursor_moves_as_pen_strokes_do_in_every_mode_and_on_the_boox() {
    setup();
    for (panel, mode) in [
        ("generic-mono16", None),
        ("generic-mono16", Some(koreink::policy::Mode::Quality)),
        // epdd chooses waveforms itself there (`policy = driver`).
        ("onyx-gocolor7-gen2", None),
    ] {
        let mut c = compositor(panel, W, H);
        c.state.pointer_device_added("USB Mouse".into(), false);
        let _client = connect(&mut c);
        if let Some(m) = mode {
            c.state.settings.mode = m;
            c.state.mode_changed();
        }
        run_for(&mut c, Duration::from_secs(2));
        let (link, rx) = fake_adapter();
        c.state.adapter_connected(link);
        let t = time(&c);
        c.state.pointer_moved_to((100.0, 100.0).into(), t);
        c.state.pointer_used();
        run_for(&mut c, Duration::from_millis(50));
        let before = c.state.commits.total;
        let t = time(&c);
        c.state.pointer_moved_by((40.0, 0.0).into(), t);
        // Drawn at once, without waiting for the usual collect interval.
        run_for(&mut c, Duration::from_millis(20));
        assert!(
            c.state.commits.total > before,
            "{panel} {mode:?}: drawn at once"
        );
        let got = hints(&rx);
        // The same hints as a pen stroke: reason `pen`, `fast`, or under epdd's own policy
        // what a pen stroke gets there.
        let class = if panel == "onyx-gocolor7-gen2" {
            "text"
        } else {
            "fast"
        };
        let moved: Vec<_> = got.iter().filter(|h| h["why"] == "pen").collect();
        assert!(!moved.is_empty(), "{panel} {mode:?}: {got:?}");
        assert!(
            moved.iter().all(|h| h["class"] == class),
            "{panel} {mode:?}: {got:?}"
        );
        // What the cursor passed over is redrawn in full quality once the mouse rests.
        run_for(&mut c, Duration::from_secs(2));
        assert!(!c.state.policy.fast_pending(), "{panel} {mode:?}");
    }
}
