// SPDX-License-Identifier: MIT OR Apache-2.0
//! Refresh adapter rules (docs/03 "Adapter protocol", D46): hints carry `why` and `color`, the
//! mode and app are announced, a silent adapter stops being waited for, and a crashed adapter
//! never stops drawing.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use common::{Client, Cmd, compositor, connect, run_for, send};
use inkmap::Rect;
use koreink::policy::{Input, Refresh, RefreshClass, Why};
use koreink::refresh::{HINT_WAIT, Link, MAX_TIMEOUTS};
use koreink::run::Compositor;
use serde_json::Value;

const W: usize = 320;
const H: usize = 240;

/// How a fake adapter behaves after its hello.
#[derive(Clone, Copy)]
enum Behaves {
    /// Answers every hint.
    Answers,
    /// Never answers.
    Silent,
    /// Hangs up at once.
    Crashes,
}

/// Start a fake adapter on one end of a socket pair. Returns the compositor's end, already
/// past the handshake, and the messages the adapter receives.
fn fake_adapter(b: Behaves) -> (Link, Receiver<Value>) {
    let (ours, theirs) = UnixStream::pair().unwrap();
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut out = theirs.try_clone().unwrap();
        out.write_all(b"{\"hello\":1,\"driver\":\"test\",\"classes\":[\"fast\",\"text\",\"quality\",\"full\"]}\n")
            .unwrap();
        if let Behaves::Crashes = b {
            return;
        }
        for line in BufReader::new(theirs).lines() {
            let Ok(line) = line else { return };
            let v: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
            if let (Behaves::Answers, Some(id)) = (b, v.get("id").and_then(Value::as_u64)) {
                let _ = out.write_all(format!("{{\"id\":{id},\"ok\":true}}\n").as_bytes());
            }
            if tx.send(v).is_err() {
                return;
            }
        }
    });
    let link = Link::handshake(ours, Duration::from_secs(2)).unwrap();
    (link, rx)
}

/// Send `cmd` without [`send`]'s half-second pause: wait for the client with the clock standing
/// still, so how fast its thread runs cannot change the times the policy sees, then let 20 ms
/// pass.
fn push(c: &mut Compositor, client: &Client, cmd: Cmd) {
    client.tx.send(cmd).unwrap();
    let mut answered = false;
    for _ in 0..100_000 {
        c.dispatch(Some(Duration::from_millis(2))).unwrap();
        if client.done.try_recv().is_ok() {
            answered = true;
            break;
        }
    }
    assert!(answered, "client did not answer");
    run_for(c, Duration::from_millis(20));
}

fn messages(rx: &Receiver<Value>) -> Vec<Value> {
    let mut out = Vec::new();
    while let Ok(v) = rx.recv_timeout(Duration::from_millis(200)) {
        out.push(v);
    }
    out
}

#[test]
fn hints_say_why_and_whether_there_is_color() {
    let mut c = compositor("generic-mono16", W, H);
    let client = connect(&mut c);
    send(
        &mut c,
        &client,
        Cmd::Fill(Rect::new(0, 0, W, H), 0x00ff_ffff),
    );
    run_for(&mut c, Duration::from_secs(2));
    let (link, rx) = fake_adapter(Behaves::Answers);
    c.state.adapter_connected(link);
    // Typing black text on white: two levels, so `fast`, because of typing.
    c.state.note_input(Input::Key);
    send(&mut c, &client, Cmd::Fill(Rect::new(40, 40, 8, 12), 0));
    run_for(&mut c, Duration::from_secs(2));
    let got = messages(&rx);
    let mode = got.iter().find(|v| v.get("mode").is_some()).unwrap();
    assert_eq!(mode["mode"], "auto");
    assert_eq!(mode["app"], "test.client");
    assert_eq!(mode["pen"], false);
    let hint = got.iter().find(|v| v.get("id").is_some()).unwrap();
    assert_eq!(hint["class"], "fast");
    assert_eq!(hint["why"], "typing");
    assert_eq!(hint["color"], false);
    // An app set for pen drawing is announced so (D102), at once.
    c.state.settings.app_pen.insert("test.client".into(), true);
    c.state.mode_changed();
    let got = messages(&rx);
    let mode = got.iter().find(|v| v.get("mode").is_some()).unwrap();
    assert_eq!(
        (&mode["app"], &mode["pen"]),
        (&"test.client".into(), &true.into())
    );
    // So is turning off the extra speed for the pen (D108).
    assert_eq!(mode["pen_boost"], true);
    c.state.set_pen_boost(false);
    let got = messages(&rx);
    let mode = got.iter().find(|v| v.get("mode").is_some()).unwrap();
    assert_eq!(mode["pen_boost"], false);
    client.tx.send(Cmd::Quit).unwrap();

    // A colored picture on a color panel says so.
    let mut c = compositor("example-cfa", W, H);
    let client = connect(&mut c);
    run_for(&mut c, Duration::from_secs(2));
    let (link, rx) = fake_adapter(Behaves::Answers);
    c.state.adapter_connected(link);
    send(
        &mut c,
        &client,
        Cmd::Fill(Rect::new(10, 10, 200, 150), 0x00c0_3020),
    );
    run_for(&mut c, Duration::from_secs(2));
    let got = messages(&rx);
    let hint = got.iter().find(|v| v.get("id").is_some()).unwrap();
    assert_eq!(hint["color"], true);
    client.tx.send(Cmd::Quit).unwrap();
}

#[test]
fn a_silent_adapter_stops_being_waited_for() {
    let (mut link, _rx) = fake_adapter(Behaves::Silent);
    let hint = Refresh {
        class: RefreshClass::Text,
        why: Some(Why::Page),
        color: false,
    };
    let start = Instant::now();
    for _ in 0..50 {
        link.hint(hint, &[Rect::new(0, 0, 10, 10)]).unwrap();
    }
    let spent = start.elapsed();
    // Only the first MAX_TIMEOUTS hints wait; the other 47 go out at once.
    assert!(spent >= HINT_WAIT * MAX_TIMEOUTS, "{spent:?}");
    assert!(
        spent < HINT_WAIT * MAX_TIMEOUTS + Duration::from_millis(40),
        "{spent:?}"
    );
}

#[test]
fn a_crashed_adapter_never_stops_drawing() {
    let mut c = compositor("generic-mono16", W, H);
    let client = connect(&mut c);
    run_for(&mut c, Duration::from_secs(1));
    let (link, _rx) = fake_adapter(Behaves::Crashes);
    c.state.adapter_connected(link);
    std::thread::sleep(Duration::from_millis(50));
    let before = c.state.commits.total;
    for i in 0..5 {
        send(
            &mut c,
            &client,
            Cmd::Fill(Rect::new(10 + i * 20, 10, 10, 10), 0),
        );
        run_for(&mut c, Duration::from_millis(500));
    }
    assert!(c.state.adapter.is_none(), "the dead adapter was dropped");
    assert_eq!(
        c.state.commits.total,
        before + 5,
        "every change was still drawn"
    );
    // A restarted adapter is used again.
    let (link, rx) = fake_adapter(Behaves::Answers);
    c.state.adapter_connected(link);
    send(&mut c, &client, Cmd::Fill(Rect::new(200, 100, 10, 10), 0));
    run_for(&mut c, Duration::from_millis(500));
    assert!(messages(&rx).iter().any(|v| v.get("id").is_some()));
    client.tx.send(Cmd::Quit).unwrap();
}

#[test]
fn scrolling_switches_to_two_levels_then_settles_to_full_quality() {
    let mut c = compositor("generic-mono16", W, H);
    let client = connect(&mut c);
    let (link, rx) = fake_adapter(Behaves::Answers);
    c.state.adapter_connected(link);
    run_for(&mut c, Duration::from_millis(300));
    let _ = messages(&rx);
    // A finger drags while the app moves a large gray band down, frame after frame.
    c.state.note_input(Input::TouchDown);
    // One frame every 80 ms, as when scrolling.
    for i in 0..8 {
        push(
            &mut c,
            &client,
            Cmd::Fill(Rect::new(0, 0, W, H), 0x00ff_ffff),
        );
        push(
            &mut c,
            &client,
            Cmd::Fill(Rect::new(0, 20 * i, W, 60), 0x0080_8080),
        );
        run_for(&mut c, Duration::from_millis(40));
    }
    c.state.note_input(Input::TouchUp);
    run_for(&mut c, Duration::from_secs(3));
    let hints = messages(&rx);
    let class = |v: &Value| {
        v.get("class")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let why = |v: &Value| {
        v.get("why")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let fast = hints
        .iter()
        .position(|v| class(v) == "fast" && why(v) == "motion");
    let settle = hints.iter().rposition(|v| why(v) == "settle");
    assert!(fast.is_some(), "moving content is drawn fast: {hints:?}");
    assert!(settle > fast, "and settles afterwards: {hints:?}");
    let last = &hints[settle.unwrap()];
    assert_eq!(class(last), "quality");
    // Once settled, the panel shows exactly a full-quality map of what the app drew.
    let (tx, snap) = channel();
    client.tx.send(Cmd::Snapshot(tx)).unwrap();
    let mut drawn = None;
    for _ in 0..500 {
        run_for(&mut c, Duration::from_millis(10));
        if let Ok(s) = snap.try_recv() {
            drawn = Some(s);
            break;
        }
    }
    let want = common::fresh_map(&c, &drawn.unwrap());
    assert!(
        c.state.screen.shown() == want.as_slice(),
        "settled screen is full quality"
    );
}

#[test]
fn a_fast_draw_in_full_quality_still_settles() {
    let mut c = compositor("generic-mono16", W, H);
    let client = connect(&mut c);
    let (link, rx) = fake_adapter(Behaves::Answers);
    c.state.adapter_connected(link);
    run_for(&mut c, Duration::from_secs(1));
    let _ = messages(&rx);
    // Three large changes in a row, then nothing: motion starts with the last one, which was
    // mapped in full quality before motion was known, yet is hinted `fast`.
    c.state.note_input(Input::TouchDown);
    for color in [0x0080_8080, 0x0040_4040, 0x00a0_a0a0] {
        push(&mut c, &client, Cmd::Fill(Rect::new(0, 0, W, H / 2), color));
        run_for(&mut c, Duration::from_millis(130));
    }
    c.state.note_input(Input::TouchUp);
    run_for(&mut c, Duration::from_secs(3));
    let hints = messages(&rx);
    let last_fast = hints
        .iter()
        .rposition(|v| v["class"] == "fast")
        .expect("the last change is drawn fast");
    let settle = hints
        .iter()
        .rposition(|v| v["why"] == "settle")
        .expect("and the panel is redrawn in full quality afterwards");
    assert!(settle > last_fast, "{hints:?}");
    assert_eq!(hints[settle]["class"], "quality");
    assert_eq!(
        hints[settle]["rects"], hints[last_fast]["rects"],
        "the settle covers what was drawn fast"
    );
    client.tx.send(Cmd::Quit).unwrap();
}
