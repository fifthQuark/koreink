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
        r#"{"cmd":"set-app-size","app_id":"a","scale":3.0}"#,
        r#"{"cmd":"set-app-size","scale":1.5}"#,
        r#"{"cmd":"set-pen"}"#,
        r#"{"cmd":"set-pen","value":"yes"}"#,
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
    assert_eq!(c.state.state_json()["pen"], false);
    ask(
        &mut c,
        r#"{"cmd":"set-pen","value":true,"app_id":"test.client"}"#,
    );
    let s = c.state.state_json();
    assert_eq!((&s["pen"], &s["app"]["pen"]), (&false.into(), &true.into()));
    ask(&mut c, r#"{"cmd":"set-pen","value":true}"#);
    assert_eq!(c.state.state_json()["pen"], true);
    client.tx.send(Cmd::Quit).unwrap();
}
