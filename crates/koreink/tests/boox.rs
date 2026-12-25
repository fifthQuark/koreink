// SPDX-License-Identifier: MIT OR Apache-2.0
//! Fixes from the first run on the Boox Go Color 7 Gen 2 (D79): a clean that redraws every pixel
//! on a `clean = blank` panel, full-screen apps, press and hold as a right click, and page turns
//! that apps report.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::sync::mpsc::channel;
use std::time::Duration;

use common::{Client, Cmd, compositor, connect, fresh_map, run_for, send};
use inkmap::Rect;
use koreink::run::Compositor;

fn snapshot(c: &mut Compositor, client: &Client) -> Vec<u32> {
    let (tx, rx) = channel();
    client.tx.send(Cmd::Snapshot(tx)).unwrap();
    for _ in 0..1000 {
        run_for(c, Duration::from_millis(10));
        if let Ok(s) = rx.try_recv() {
            return s;
        }
    }
    panic!("no snapshot");
}

fn buttons(c: &mut Compositor, client: &Client) -> (Vec<u32>, bool) {
    let (tx, rx) = channel();
    client.tx.send(Cmd::Buttons(tx)).unwrap();
    for _ in 0..1000 {
        run_for(c, Duration::from_millis(10));
        if let Ok(b) = rx.try_recv() {
            return b;
        }
    }
    panic!("no buttons");
}

#[test]
fn a_clean_on_a_flash_panel_shows_black_then_white_then_everything() {
    let (w, h) = (240, 320);
    let mut c = compositor("onyx-gocolor7-gen2", w, h);
    assert_eq!(c.state.screen.panel().refresh.clean, inkmap::Clean::Flash);
    let client = connect(&mut c);
    send(
        &mut c,
        &client,
        Cmd::Fill(Rect::new(20, 20, 100, 60), 0x0000_0000),
    );
    let snap = snapshot(&mut c, &client);
    let picture = fresh_map(&c, &snap);
    assert!(c.state.screen.shown() == &picture[..]);

    let before = c.state.commits.entries.len();
    let start = c.now();
    c.state.full_refresh();
    assert_eq!(
        c.state.state_json()["cleaning"],
        true,
        "reported while it runs"
    );
    run_for(&mut c, Duration::from_millis(3000));
    assert_eq!(
        c.state.state_json()["cleaning"],
        false,
        "and no more once done"
    );
    assert!(
        c.state.screen.shown() == &picture[..],
        "the picture shows again"
    );
    let new = &c.state.commits.entries[before..];
    assert_eq!(
        new.len(),
        3,
        "a black screen, a white one, then the picture"
    );
    for (_, rects) in new {
        assert_eq!(
            rects.iter().map(|r| r.w * r.h).sum::<usize>(),
            w * h,
            "both are committed whole"
        );
    }
    let hold = Duration::from_millis(c.state.screen.panel().refresh.clean_hold_ms.into());
    assert!(hold >= Duration::from_millis(500));
    assert!(new[0].0 >= start && new[1].0 >= new[0].0 + hold && new[2].0 >= new[1].0 + hold);
}

#[test]
fn a_clean_elsewhere_has_no_blank_screen() {
    let mut c = compositor("generic-mono16", 240, 320);
    assert_eq!(c.state.screen.panel().refresh.clean, inkmap::Clean::Driver);
    let client = connect(&mut c);
    send(
        &mut c,
        &client,
        Cmd::Fill(Rect::new(20, 20, 100, 60), 0x0000_0000),
    );
    let snap = snapshot(&mut c, &client);
    let picture = fresh_map(&c, &snap);
    c.state.full_refresh();
    run_for(&mut c, Duration::from_millis(150));
    assert!(c.state.screen.shown() == &picture[..]);
}

#[test]
fn a_full_screen_app_is_reported_and_keeps_the_whole_screen() {
    let (w, h) = (240, 320);
    let mut c = compositor("generic-mono16", w, h);
    let client = connect(&mut c);
    send(&mut c, &client, Cmd::FullScreen(true));
    let s = c.state.state_json();
    assert_eq!(s["windows"][0]["fullscreen"], true);
    let (tx, rx) = channel();
    client.tx.send(Cmd::Size(tx)).unwrap();
    run_for(&mut c, Duration::from_millis(100));
    assert_eq!(rx.recv().unwrap(), (w as i32, h as i32));
    send(&mut c, &client, Cmd::FullScreen(false));
    assert_eq!(c.state.state_json()["windows"][0]["fullscreen"], false);
}

#[test]
fn holding_a_finger_still_on_an_app_is_a_right_click() {
    // 600×800 at about 300 pixels per inch, so the middle is far from the edges' gestures.
    let mut c = compositor("generic-mono16", 600, 800);
    let client = connect(&mut c);

    // A tap is a tap.
    c.state.touch_down(0, (300.0, 400.0), 0);
    c.state.touch_frame();
    run_for(&mut c, Duration::from_millis(100));
    c.state.touch_up(0, 100);
    c.state.touch_frame();
    run_for(&mut c, Duration::from_millis(800));
    assert_eq!(buttons(&mut c, &client), (vec![], false));

    // Held still: the touch is cancelled and the app gets a right click.
    c.state.touch_down(0, (300.0, 400.0), 2000);
    c.state.touch_frame();
    run_for(&mut c, Duration::from_millis(900));
    c.state.touch_up(0, 2900);
    c.state.touch_frame();
    run_for(&mut c, Duration::from_millis(100));
    assert_eq!(buttons(&mut c, &client), (vec![0x111], true));

    // A finger that moves is a drag, not a hold.
    c.state.touch_down(0, (300.0, 400.0), 4000);
    c.state.touch_frame();
    run_for(&mut c, Duration::from_millis(100));
    c.state.touch_motion(0, (300.0, 470.0), 4100);
    c.state.touch_frame();
    run_for(&mut c, Duration::from_millis(700));
    c.state.touch_up(0, 4800);
    c.state.touch_frame();
    run_for(&mut c, Duration::from_millis(100));
    assert_eq!(buttons(&mut c, &client), (vec![], false));
}

#[test]
fn a_page_turned_by_an_app_redraws_the_whole_screen() {
    let (w, h) = (240, 320);
    let mut c = compositor("generic-mono16", w, h);
    let client = connect(&mut c);
    send(
        &mut c,
        &client,
        Cmd::Fill(Rect::new(20, 20, 40, 20), 0x0000_0000),
    );
    let small = c.state.commits.entries.last().unwrap().1.clone();
    assert!(small.iter().map(|r| r.w * r.h).sum::<usize>() < w * h / 4);

    c.state.app_page_turned();
    send(
        &mut c,
        &client,
        Cmd::Fill(Rect::new(20, 60, 40, 20), 0x0000_0000),
    );
    let whole = c.state.commits.entries.last().unwrap().1.clone();
    assert_eq!(whole.iter().map(|r| r.w * r.h).sum::<usize>(), w * h);

    // Only the next picture.
    send(
        &mut c,
        &client,
        Cmd::Fill(Rect::new(20, 100, 40, 20), 0x0000_0000),
    );
    let after = c.state.commits.entries.last().unwrap().1.clone();
    assert!(after.iter().map(|r| r.w * r.h).sum::<usize>() < w * h / 4);
}
