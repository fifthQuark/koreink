// SPDX-License-Identifier: MIT OR Apache-2.0
//! Gestures through the whole compositor: touches that are not gestures reach the app, and
//! gestures do their actions (docs/04, docs/05 M3).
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
use koreink::gesture::Action;
use koreink::run::Compositor;

/// 600×800 at about 300 pixels per inch: 51 × 68 mm.
const W: usize = 600;
const H: usize = 800;
const MM: f64 = 300.0 / 25.4;

/// Two fingers from `a` and `b`, each moved by its own offset over `ms`.
fn two_fingers(
    c: &mut Compositor,
    a: (f64, f64),
    b: (f64, f64),
    da: (f64, f64),
    db: (f64, f64),
    ms: u64,
) {
    let s = &mut c.state;
    s.touch_down(0, a, 0);
    s.touch_frame();
    run_for(c, Duration::from_millis(20));
    c.state.touch_down(1, b, 20);
    c.state.touch_frame();
    let steps = 6;
    for i in 1..=steps {
        run_for(c, Duration::from_millis(ms / steps));
        let f = i as f64 / steps as f64;
        let t = 20 + (ms * i / steps) as u32;
        c.state.touch_motion(0, (a.0 + da.0 * f, a.1 + da.1 * f), t);
        c.state.touch_motion(1, (b.0 + db.0 * f, b.1 + db.1 * f), t);
        c.state.touch_frame();
    }
    c.state.touch_up(0, 30 + ms as u32);
    c.state.touch_up(1, 40 + ms as u32);
    c.state.touch_frame();
    run_for(c, Duration::from_millis(300));
}

fn touches_seen(c: &mut Compositor, client: &Client) -> Vec<(f64, f64)> {
    let (tx, rx) = channel();
    client.tx.send(Cmd::Touches(tx)).unwrap();
    for _ in 0..1000 {
        run_for(c, Duration::from_millis(10));
        if let Ok(t) = rx.try_recv() {
            return t;
        }
    }
    panic!("client did not answer");
}

fn ready() -> (Compositor, Client) {
    let mut c = compositor("generic-mono16", W, H);
    let client = connect(&mut c);
    send(&mut c, &client, Cmd::Fill(Rect::new(0, 0, 10, 10), 0));
    run_for(&mut c, Duration::from_secs(2));
    (c, client)
}

#[test]
fn pinch_zoom_reaches_the_app() {
    let (mut c, client) = ready();
    let commits = c.state.commits.total;
    two_fingers(
        &mut c,
        (250.0, 400.0),
        (350.0, 400.0),
        (-20.0 * MM, 0.0),
        (20.0 * MM, 0.0),
        300,
    );
    let seen = touches_seen(&mut c, &client);
    assert_eq!(
        seen,
        vec![(250.0, 400.0), (350.0, 400.0)],
        "both fingers reached the app"
    );
    assert!(c.state.shell_asks.is_empty());
    // Nothing on screen changed, so nothing was committed.
    assert_eq!(c.state.commits.total, commits);
}

#[test]
fn two_finger_swipe_down_cleans_the_screen_and_reaches_no_app() {
    let (mut c, client) = ready();
    let before = c.state.commits.total;
    let d = (0.0, 30.0 * MM);
    two_fingers(&mut c, (200.0, 200.0), (400.0, 200.0), d, d, 100);
    assert!(
        touches_seen(&mut c, &client).is_empty(),
        "a gesture reaches no app"
    );
    let full = Rect::new(0, 0, W, H);
    assert!(
        c.state
            .commits
            .entries
            .iter()
            .rev()
            .take((c.state.commits.total - before) as usize)
            .any(|(_, rects)| rects.contains(&full)),
        "the whole screen was refreshed"
    );
}

#[test]
fn swipe_up_from_the_bottom_asks_the_shell_for_home() {
    let (mut c, client) = ready();
    let (x, y) = (300.0, H as f64 - 3.0);
    c.state.touch_down(0, (x, y), 0);
    c.state.touch_frame();
    for i in 1..=6 {
        run_for(&mut c, Duration::from_millis(30));
        c.state.touch_motion(0, (x, y - 40.0 * i as f64), 30 * i);
        c.state.touch_frame();
    }
    c.state.touch_up(0, 200);
    c.state.touch_frame();
    run_for(&mut c, Duration::from_millis(100));
    assert_eq!(c.state.shell_asks, vec![Action::Home]);
    assert!(touches_seen(&mut c, &client).is_empty());
}
