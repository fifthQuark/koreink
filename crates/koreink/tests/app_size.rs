// SPDX-License-Identifier: MIT OR Apache-2.0
//! An app's own size (D102): its window is given fewer or more of its own units, it is drawn to
//! fill the same place on the panel, input lands in its own units, and pen drawing per app is
//! reported in the state.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::sync::mpsc::channel;
use std::time::Duration;

use common::{Client, Cmd, compositor, connect, run_for, send};
use inkmap::Rect;
use koreink::run::Compositor;

const W: usize = 600;
const H: usize = 800;

fn size(c: &mut Compositor, client: &Client) -> (i32, i32) {
    let (tx, rx) = channel();
    client.tx.send(Cmd::Size(tx)).unwrap();
    for _ in 0..1000 {
        run_for(c, Duration::from_millis(10));
        if let Ok(s) = rx.try_recv() {
            return s;
        }
    }
    panic!("no size");
}

fn touches(c: &mut Compositor, client: &Client) -> Vec<(f64, f64)> {
    let (tx, rx) = channel();
    client.tx.send(Cmd::Touches(tx)).unwrap();
    for _ in 0..1000 {
        run_for(c, Duration::from_millis(10));
        if let Ok(t) = rx.try_recv() {
            return t;
        }
    }
    panic!("no touches");
}

/// Ask the compositor through its control socket's parser and handler, as the shell does.
fn ask(c: &mut Compositor, line: &str) {
    koreink::control::handle_line(&mut c.state, 0, Ok(line.as_bytes().to_vec()));
    run_for(c, Duration::from_millis(300));
}

/// The panel level at panel pixel (x, y).
fn shown(c: &Compositor, x: usize, y: usize) -> u32 {
    c.state.screen.shown()[y * W + x]
}

#[test]
fn an_app_drawn_twice_as_large_fills_the_same_place_and_gets_input_in_its_own_units() {
    let mut c = compositor("generic-mono16", W, H);
    let client = connect(&mut c);
    let (w, h) = size(&mut c, &client);
    assert_eq!((w, h), (W as i32, H as i32));

    ask(
        &mut c,
        r#"{"cmd":"set-app-size","app_id":"test.client","scale":2.0}"#,
    );
    assert_eq!(
        size(&mut c, &client),
        (w / 2, h / 2),
        "half as many of its own units"
    );
    assert_eq!(c.state.state_json()["app"]["size"], 2.0);

    // A 20 by 20 black square of its own is 40 by 40 panel pixels.
    send(
        &mut c,
        &client,
        Cmd::Fill(Rect::new(0, 0, W / 2, H / 2), 0x00ff_ffff),
    );
    send(&mut c, &client, Cmd::Fill(Rect::new(10, 10, 20, 20), 0));
    run_for(&mut c, Duration::from_millis(500));
    let black = shown(&c, 30, 30);
    let white = shown(&c, 100, 100);
    assert_ne!(black, white);
    assert_eq!(shown(&c, 21, 21), black);
    assert_eq!(shown(&c, 58, 58), black);
    assert_eq!(shown(&c, 62, 62), white);

    // A finger at panel (300, 400) is at (150, 200) for the app.
    c.state.touch_down(0, (300.0, 400.0), 0);
    c.state.touch_frame();
    c.state.touch_up(0, 10);
    c.state.touch_frame();
    let t = touches(&mut c, &client);
    assert_eq!(t.len(), 1);
    assert!(
        (t[0].0 - 150.0).abs() < 1.0 && (t[0].1 - 200.0).abs() < 1.0,
        "{t:?}"
    );

    // Back to the size of everything else.
    ask(
        &mut c,
        r#"{"cmd":"set-app-size","app_id":"test.client","scale":1.0}"#,
    );
    assert_eq!(size(&mut c, &client), (w, h));
    assert_eq!(c.state.state_json()["app"]["size"], 1.0);
    assert!(c.state.settings.app_sizes.is_empty());
    client.tx.send(Cmd::Quit).unwrap();
}

#[test]
fn sizes_out_of_range_and_pen_drawing_without_a_value_are_refused() {
    for line in [
        r#"{"cmd":"set-app-size","app_id":"a","scale":3.5}"#,
        r#"{"cmd":"set-app-size","app_id":"a","scale":0.4}"#,
        r#"{"cmd":"set-app-size","scale":1.5}"#,
        r#"{"cmd":"set-pen"}"#,
        r#"{"cmd":"set-pen","value":"yes"}"#,
        r#"{"cmd":"set-pen-boost"}"#,
        r#"{"cmd":"set-pen-boost","value":1}"#,
    ] {
        assert_eq!(
            koreink::ipc::parse(line.as_bytes()).err(),
            Some(koreink::ipc::ErrorCode::BadValue),
            "{line}"
        );
    }
}

#[test]
fn pen_drawing_is_kept_per_app_and_for_all_apps() {
    let mut c = compositor("generic-mono16", W, H);
    let client = connect(&mut c);
    assert_eq!(c.state.state_json()["pen_drawing"], false);
    ask(
        &mut c,
        r#"{"cmd":"set-pen","value":true,"app_id":"test.client"}"#,
    );
    let s = c.state.state_json();
    assert_eq!(
        (&s["pen_drawing"], &s["app"]["pen_drawing"]),
        (&false.into(), &true.into())
    );
    ask(&mut c, r#"{"cmd":"set-pen","value":true}"#);
    assert_eq!(c.state.state_json()["pen_drawing"], true);
    client.tx.send(Cmd::Quit).unwrap();
}

/// The pen in the log of `tests/pen.rs`.
fn pen() -> (
    smithay::wayland::tablet_manager::TabletDescriptor,
    smithay::backend::input::TabletToolDescriptor,
) {
    use smithay::backend::input::{TabletToolCapabilities, TabletToolDescriptor, TabletToolType};
    (
        smithay::wayland::tablet_manager::TabletDescriptor {
            name: "Test Pen".into(),
            usb_id: Some((0x2d1f, 0x0095)),
            syspath: None,
        },
        TabletToolDescriptor {
            tool_type: TabletToolType::Pen,
            hardware_serial: 7,
            hardware_id_wacom: 0,
            capabilities: TabletToolCapabilities::PRESSURE,
        },
    )
}

fn pen_seen(c: &mut Compositor, client: &Client) -> Vec<common::PenSeen> {
    let (tx, rx) = channel();
    client.tx.send(Cmd::Pen(tx)).unwrap();
    for _ in 0..1000 {
        run_for(c, Duration::from_millis(10));
        if let Ok(p) = rx.try_recv() {
            return p;
        }
    }
    panic!("no pen");
}

/// What the app saw: where a finger landed, where the pen moved, and its window size.
struct Seen {
    touch: (f64, f64),
    moves: Vec<(f64, f64)>,
    size: (i32, i32),
}

/// Where a finger and the pen land for the app, at panel `p`, with the app at `percent`.
fn input_at(percent: u32, p: (f64, f64)) -> Seen {
    use koreink::state::PenAxes;
    let mut c = compositor("generic-mono16", W, H);
    let client = connect(&mut c);
    ask(
        &mut c,
        &format!(
            r#"{{"cmd":"set-app-size","app_id":"test.client","scale":{}}}"#,
            f64::from(percent) / 100.0
        ),
    );
    let s = size(&mut c, &client);
    c.state.touch_down(0, p, 0);
    c.state.touch_frame();
    c.state.touch_up(0, 10);
    c.state.touch_frame();
    let t = touches(&mut c, &client);
    let (tablet, tool) = pen();
    let q = (p.0 + 20.0, p.1 + 30.0);
    c.state.pen_proximity(&tablet, &tool, p, true, 20);
    c.state
        .pen_motion(&tablet, &tool, p, PenAxes::default(), 20);
    c.state.pen_tip(&tablet, &tool, p, true, 30);
    c.state
        .pen_motion(&tablet, &tool, q, PenAxes::default(), 40);
    c.state.pen_tip(&tablet, &tool, q, false, 50);
    c.state.pen_proximity(&tablet, &tool, q, false, 60);
    run_for(&mut c, Duration::from_millis(100));
    let moves: Vec<(f64, f64)> = pen_seen(&mut c, &client)
        .into_iter()
        .filter_map(|s| match s {
            common::PenSeen::Motion(x, y) => Some((x, y)),
            _ => None,
        })
        .collect();
    client.tx.send(Cmd::Quit).unwrap();
    Seen {
        touch: t[0],
        moves,
        size: s,
    }
}

#[test]
fn touch_and_pen_land_in_the_apps_own_units_at_70_and_150_percent() {
    for percent in [70, 100, 150] {
        let k = f64::from(percent) / 100.0;
        let p = (300.0, 400.0);
        let Seen { touch, moves, size } = input_at(percent, p);
        let close =
            |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1.0 && (a.1 - b.1).abs() < 1.0;
        let want = (p.0 / k, p.1 / k);
        assert!(
            close(touch, want),
            "{percent}%: touch at {touch:?}, not {want:?}"
        );
        assert!(!moves.is_empty(), "{percent}%: no pen motion");
        assert!(
            moves.iter().any(|m| close(*m, want)),
            "{percent}%: pen at {moves:?}, not {want:?}"
        );
        let then = ((p.0 + 20.0) / k, (p.1 + 30.0) / k);
        assert!(
            moves.iter().any(|m| close(*m, then)),
            "{percent}%: pen stroke at {moves:?}, not {then:?}"
        );
        #[expect(clippy::cast_possible_truncation, reason = "test sizes")]
        let want_size = ((W as f64 / k).round() as i32, (H as f64 / k).round() as i32);
        assert!(
            (size.0 - want_size.0).abs() <= 1 && (size.1 - want_size.1).abs() <= 1,
            "{percent}%: window {size:?}, not {want_size:?}"
        );
    }
}

#[test]
fn an_app_that_does_not_take_its_new_size_keeps_its_input_as_it_was() {
    let mut c = compositor("generic-mono16", W, H);
    let client = connect(&mut c);
    let before = size(&mut c, &client);
    client.tx.send(Cmd::Answer(false)).unwrap();
    run_for(&mut c, Duration::from_millis(50));
    ask(
        &mut c,
        r#"{"cmd":"set-app-size","app_id":"test.client","scale":1.5}"#,
    );
    run_for(&mut c, Duration::from_millis(100));
    let p = (300.0, 400.0);
    c.state.touch_down(0, p, 0);
    c.state.touch_frame();
    c.state.touch_up(0, 10);
    c.state.touch_frame();
    let t = touches(&mut c, &client);
    assert!(
        (t[0].0 - p.0).abs() < 1.0 && (t[0].1 - p.1).abs() < 1.0,
        "touch at {:?}, not {p:?}: input moved to a size the app never took",
        t[0]
    );
    // It was asked for the new size all the same, in case it answers later.
    let asked = size(&mut c, &client);
    assert!(asked.0 < before.0, "asked {asked:?}, was {before:?}");
    client.tx.send(Cmd::Quit).unwrap();
}
