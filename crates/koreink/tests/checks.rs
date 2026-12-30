// SPDX-License-Identifier: MIT OR Apache-2.0
//! The M2 checks in docs/05, on the headless backend with a manual clock.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::channel;
use std::time::Duration;

use common::{Cmd, compositor, connect, fresh_map, run_for, send};
use inkmap::Rect;

const W: usize = 320;
const H: usize = 240;

fn snapshot(c: &mut koreink::run::Compositor, client: &common::Client) -> Vec<u32> {
    let (tx, rx) = channel();
    send(c, client, Cmd::Snapshot(tx));
    rx.recv().unwrap()
}

/// "With a still screen, no commits for 60 seconds."
#[test]
fn still_screen_makes_no_commits_for_a_minute() {
    let mut c = compositor("generic-mono16", W, H);
    let client = connect(&mut c);
    run_for(&mut c, Duration::from_secs(1));
    let before = c.state.commits.total;
    assert!(before >= 1, "the first frame was committed");
    run_for(&mut c, Duration::from_secs(60));
    assert_eq!(
        c.state.commits.total,
        before,
        "{:?}",
        c.state.commits.entries.last()
    );
    // A client committing the same pixels again changes nothing either.
    for _ in 0..20 {
        send(&mut c, &client, Cmd::Recommit);
    }
    assert_eq!(c.state.commits.total, before);
    client.tx.send(Cmd::Quit).unwrap();
}

/// "Typing one character commits an area near that character, not the full screen."
#[test]
fn typing_one_character_commits_only_near_it() {
    for profile in ["generic-mono16", "example-cfa"] {
        let mut c = compositor(profile, W, H);
        let client = connect(&mut c);
        run_for(&mut c, Duration::from_secs(1));
        let before = c.state.commits.entries.len();
        let glyph = Rect::new(150, 100, 9, 16);
        send(&mut c, &client, Cmd::Fill(glyph, 0x0000_0000));
        let new = &c.state.commits.entries[before..];
        assert_eq!(new.len(), 1, "{profile}: one commit, got {new:?}");
        for r in &new[0].1 {
            assert!(
                r.x + 4 >= glyph.x
                    && r.y + 4 >= glyph.y
                    && r.x + r.w <= glyph.x + glyph.w + 4
                    && r.y + r.h <= glyph.y + glyph.h + 4,
                "{profile}: committed {r:?} for a glyph at {glyph:?}"
            );
        }
        client.tx.send(Cmd::Quit).unwrap();
    }
}

/// "After random activity, the screen equals a fresh full-frame map."
#[test]
fn random_activity_ends_equal_to_a_fresh_map() {
    for profile in ["generic-mono16", "example-cfa", "example-palette6"] {
        let mut c = compositor(profile, W, H);
        let client = connect(&mut c);
        let mut seed = 0x9e37_79b9u32;
        let mut next = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as usize % n
        };
        for _ in 0..60 {
            let x = next(W - 1);
            let y = next(H - 1);
            let r = Rect::new(x, y, 1 + next(W - x), 1 + next(H - y).min(60));
            let color = (next(1 << 24)) as u32;
            client.tx.send(Cmd::Fill(r, color)).unwrap();
            // Sometimes let the compositor draw between changes, sometimes not.
            let steps = next(4);
            while client.done.recv_timeout(Duration::from_millis(1)).is_err() {
                let t = c.now() + Duration::from_millis(10 * steps as u64);
                c.set_time(t);
                c.dispatch(Some(Duration::from_millis(1))).unwrap();
            }
        }
        run_for(&mut c, Duration::from_secs(1));
        let drawn = snapshot(&mut c, &client);
        let want = fresh_map(&c, &drawn);
        let shown = c.state.screen.shown();
        let wrong = shown.iter().zip(&want).filter(|(a, b)| a != b).count();
        assert_eq!(
            wrong, 0,
            "{profile}: {wrong} pixels differ from a fresh map"
        );
        client.tx.send(Cmd::Quit).unwrap();
    }
}

/// "1,000 malformed socket messages do not crash it."
#[test]
fn malformed_control_messages_do_not_crash() {
    let dir = std::env::temp_dir().join(format!("koreink-ctl-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("koreink.sock");
    let mut c = compositor("generic-mono16", 64, 48);
    c.listen_control(&path).unwrap();
    let stream = UnixStream::connect(&path).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_millis(1)))
        .unwrap();
    let mut writer = stream.try_clone().unwrap();
    let mut reader = BufReader::new(stream);
    let mut partial = String::new();
    let mut read_replies = |reader: &mut BufReader<UnixStream>| -> Vec<String> {
        let mut out = Vec::new();
        while reader.read_line(&mut partial).is_ok_and(|n| n > 0) {
            if partial.ends_with('\n') {
                out.push(std::mem::take(&mut partial));
            }
        }
        out
    };

    let mut seed = 12345u32;
    let mut rnd = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize % n.max(1)
    };
    type Shape = dyn Fn(&mut dyn FnMut(usize) -> usize) -> Vec<u8>;
    let shapes: [&Shape; 8] = [
        &|r| {
            (0..r(200))
                .map(|_| r(256) as u8)
                .filter(|b| *b != b'\n')
                .collect()
        },
        &|r| {
            br#"{"cmd":"set-tone","value":"vivid","strength":"#
                .iter()
                .copied()
                .take(r(40))
                .collect()
        },
        &|_| br#"{"cmd":42}"#.to_vec(),
        &|_| br#"{"cmd":"set-color","value":["off"]}"#.to_vec(),
        &|r| {
            format!(
                r#"{{"cmd":"set-tone","value":"gray","contrast":{}}}"#,
                r(100_000) as i64 - 500
            )
            .into_bytes()
        },
        &|r| "[".repeat(r(5000)).into_bytes(),
        &|_| vec![b'x'; 70_000],
        &|r| format!(r#"{{"cmd":"shot","path":"{}"}}"#, "a/".repeat(r(30))).into_bytes(),
    ];
    let mut replies = Vec::new();
    for _ in 0..1000 {
        let mut msg = shapes[rnd(shapes.len())](&mut rnd);
        msg.push(b'\n');
        writer.write_all(&msg).unwrap();
        c.dispatch(Some(Duration::from_millis(1))).unwrap();
        replies.extend(read_replies(&mut reader));
    }
    for _ in 0..200 {
        c.dispatch(Some(Duration::from_millis(1))).unwrap();
        replies.extend(read_replies(&mut reader));
    }
    assert_eq!(
        replies.len(),
        1000,
        "one reply per line, including refused ones"
    );
    // Some lines are valid (a gray tone with contrast in range); every other reply is an error.
    assert!(replies.iter().all(|r| r.contains("\"ok\"")));
    // Still alive and answering.
    writer.write_all(b"{\"cmd\":\"get-state\"}\n").unwrap();
    let mut answer = Vec::new();
    for _ in 0..1000 {
        c.dispatch(Some(Duration::from_millis(1))).unwrap();
        answer.extend(read_replies(&mut reader));
        if !answer.is_empty() {
            break;
        }
    }
    assert!(
        answer.first().is_some_and(|a| a.contains("\"panel\"")),
        "{answer:?}"
    );
    drop(c);
    assert!(!path.exists(), "the socket is removed on exit");
}

/// Gestures that belong to the shell wait until something subscribes, then arrive as `ask`
/// events (docs/01, "Control socket").
#[test]
fn shell_asks_reach_subscribers() {
    use koreink::gesture::Action;
    let dir = std::env::temp_dir().join(format!("koreink-ask-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("koreink.sock");
    let mut c = compositor("generic-mono16", 64, 48);
    c.listen_control(&path).unwrap();
    c.state.gesture_action(Action::QuickSettings);
    c.dispatch(Some(Duration::from_millis(1))).unwrap();
    assert_eq!(
        c.state.shell_asks,
        vec![Action::QuickSettings],
        "kept while nobody listens"
    );

    let stream = UnixStream::connect(&path).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_millis(1)))
        .unwrap();
    let mut writer = stream.try_clone().unwrap();
    let mut reader = BufReader::new(stream);
    writer.write_all(b"{\"cmd\":\"subscribe\"}\n").unwrap();
    let mut lines = Vec::new();
    let mut partial = String::new();
    for _ in 0..500 {
        c.dispatch(Some(Duration::from_millis(1))).unwrap();
        while reader.read_line(&mut partial).is_ok_and(|n| n > 0) {
            if partial.ends_with('\n') {
                lines.push(std::mem::take(&mut partial));
            }
        }
        if lines.iter().any(|l| l.contains("\"ask\"")) {
            break;
        }
    }
    let ask = lines
        .iter()
        .find(|l| l.contains("\"ask\""))
        .unwrap_or_else(|| panic!("no ask in {lines:?}"));
    assert!(ask.contains("\"action\":\"quick-settings\""), "{ask}");
    assert!(c.state.shell_asks.is_empty(), "sent once");

    // `home` from koreinkctl reaches the shell the same way.
    writer.write_all(b"{\"cmd\":\"home\"}\n").unwrap();
    lines.clear();
    for _ in 0..500 {
        c.dispatch(Some(Duration::from_millis(1))).unwrap();
        while reader.read_line(&mut partial).is_ok_and(|n| n > 0) {
            if partial.ends_with('\n') {
                lines.push(std::mem::take(&mut partial));
            }
        }
        if lines.iter().any(|l| l.contains("\"action\":\"home\"")) {
            break;
        }
    }
    assert!(
        lines.iter().any(|l| l.contains("\"action\":\"home\"")),
        "{lines:?}"
    );
}

/// Readers' `reading` reports and the idle flag reach the shell (docs/10, Reading stats).
#[test]
fn reading_and_idle_reach_subscribers() {
    let dir = std::env::temp_dir().join(format!("koreink-reading-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("koreink.sock");
    let mut c = compositor("generic-mono16", 64, 48);
    c.listen_control(&path).unwrap();
    let stream = UnixStream::connect(&path).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_millis(1)))
        .unwrap();
    let mut writer = stream.try_clone().unwrap();
    let mut reader = BufReader::new(stream);
    let mut partial = String::new();
    let mut read_until = |c: &mut koreink::run::Compositor, want: &str| -> Vec<String> {
        let mut lines = Vec::new();
        for _ in 0..500 {
            c.dispatch(Some(Duration::from_millis(1))).unwrap();
            while reader.read_line(&mut partial).is_ok_and(|n| n > 0) {
                if partial.ends_with('\n') {
                    lines.push(std::mem::take(&mut partial));
                }
            }
            if lines.iter().any(|l| l.contains(want)) {
                break;
            }
        }
        lines
    };
    writer.write_all(b"{\"cmd\":\"subscribe\"}\n").unwrap();
    let first = read_until(&mut c, "\"idle\"");
    assert!(
        first.iter().any(|l| l.contains("\"idle\":false")),
        "{first:?}"
    );

    writer
        .write_all(b"{\"cmd\":\"reading\",\"path\":\"/home/a/Books/b.epub\"}\n")
        .unwrap();
    let lines = read_until(&mut c, "\"event\":\"reading\"");
    let event = lines
        .iter()
        .find(|l| l.contains("\"event\":\"reading\""))
        .unwrap_or_else(|| panic!("no reading event in {lines:?}"));
    assert!(
        event.contains("\"path\":\"/home/a/Books/b.epub\""),
        "{event}"
    );

    // Five minutes without input: idle.
    let later = c.now() + koreink::state::IDLE_AFTER + Duration::from_secs(1);
    c.set_time(later);
    let lines = read_until(&mut c, "\"idle\":true");
    assert!(
        lines.iter().any(|l| l.contains("\"idle\":true")),
        "{lines:?}"
    );
    assert!(c.state.idle);
}

/// Settings > Sleep after asks the shell to sleep once after that long without input, and the
/// pretend cover shows in the state (docs/04, "Sleep, cover and battery").
#[test]
fn sleep_after_and_the_cover() {
    use koreink::gesture::Action;
    let dir = std::env::temp_dir().join(format!("koreink-sleep-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("koreink.sock");
    let mut c = compositor("generic-mono16", 64, 48);
    c.listen_control(&path).unwrap();
    let stream = UnixStream::connect(&path).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_millis(1)))
        .unwrap();
    let mut writer = stream.try_clone().unwrap();
    let mut reader = BufReader::new(stream);
    let mut partial = String::new();
    let mut read_until = |c: &mut koreink::run::Compositor, want: &str| -> Vec<String> {
        let mut lines = Vec::new();
        for _ in 0..500 {
            c.dispatch(Some(Duration::from_millis(1))).unwrap();
            while reader.read_line(&mut partial).is_ok_and(|n| n > 0) {
                if partial.ends_with('\n') {
                    lines.push(std::mem::take(&mut partial));
                }
            }
            if lines.iter().any(|l| l.contains(want)) {
                break;
            }
        }
        lines
    };
    writer
        .write_all(b"{\"cmd\":\"set-sleep-after\",\"value\":600}\n")
        .unwrap();
    read_until(&mut c, "\"ok\":true");
    assert_eq!(c.state.sleep_after, Some(Duration::from_secs(600)));
    c.set_time(c.now() + Duration::from_secs(599));
    c.dispatch(Some(Duration::from_millis(1))).unwrap();
    assert!(c.state.shell_asks.is_empty(), "not yet");
    c.set_time(c.now() + Duration::from_secs(2));
    c.dispatch(Some(Duration::from_millis(1))).unwrap();
    assert_eq!(c.state.shell_asks, vec![Action::IdleSleep], "asked once");
    c.set_time(c.now() + Duration::from_secs(900));
    c.dispatch(Some(Duration::from_millis(1))).unwrap();
    assert_eq!(c.state.shell_asks, vec![Action::IdleSleep], "and not again");

    assert_eq!(c.state.cover, None, "no cover sensor yet");
    writer
        .write_all(b"{\"cmd\":\"cover\",\"value\":\"closed\"}\n")
        .unwrap();
    writer.write_all(b"{\"cmd\":\"get-state\"}\n").unwrap();
    let lines = read_until(&mut c, "\"cover\":\"closed\"");
    assert!(
        lines.iter().any(|l| l.contains("\"cover\":\"closed\"")),
        "{lines:?}"
    );
    writer
        .write_all(b"{\"cmd\":\"set-sleep-after\",\"value\":-1}\n")
        .unwrap();
    let lines = read_until(&mut c, "\"ok\":false");
    assert!(
        lines.iter().any(|l| l.contains("\"ok\":false")),
        "{lines:?}"
    );
}

/// "Killing the shell leaves apps running, and it returns by itself" (docs/05, M4): a kept
/// program that ends is started again, and the apps' connections stay.
#[test]
fn a_kept_program_returns_by_itself_and_apps_stay() {
    use koreink::keep::{Backoff, Event, Program};
    use std::cell::RefCell;
    use std::rc::Rc;
    let dir = std::env::temp_dir().join(format!("koreink-keep-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let runs = dir.join("runs");
    let _ = std::fs::remove_file(&runs);
    let mut c = compositor("generic-mono16", 64, 48);
    let client = connect(&mut c);
    let events = Rc::new(RefCell::new(Vec::new()));
    let seen = events.clone();
    c.keep(
        Program {
            program: "/bin/sh".into(),
            args: vec![
                "-c".into(),
                "echo \"run ${KOREINK_SAFE:-normal}\" >> \"$RUNS\"".into(),
            ],
            env: vec![("RUNS".into(), runs.display().to_string())],
            trusted: None,
            safe_env: vec![("KOREINK_SAFE".into(), "crashed".into())],
        },
        Backoff {
            first: Duration::from_millis(50),
            most: Duration::from_millis(200),
            steady: Duration::from_secs(60),
        },
        move |_, e| seen.borrow_mut().push(e.clone()),
    )
    .unwrap();
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_secs(10)
        && std::fs::read_to_string(&runs).map_or(0, |t| t.lines().count()) < 4
    {
        c.dispatch(Some(Duration::from_millis(10))).unwrap();
    }
    let lines: Vec<String> = std::fs::read_to_string(&runs)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect();
    assert!(lines.len() >= 4, "started {} times", lines.len());
    // Three quick failures in a row, and the next start is safe (docs/23).
    assert_eq!(lines[..3], ["run normal", "run normal", "run normal"]);
    assert_eq!(lines[3], "run crashed");
    let waits: Vec<Duration> = events
        .borrow()
        .iter()
        .filter_map(|e| match e {
            Event::Ended { wait, .. } => Some(*wait),
            _ => None,
        })
        .collect();
    assert!(waits.len() >= 2, "{:?}", events.borrow());
    assert!(waits[1] > waits[0], "waits grow: {waits:?}");
    // The app is still connected: it draws and its commit arrives.
    send(
        &mut c,
        &client,
        Cmd::Fill(Rect::new(0, 0, 8, 8), 0xff00_0000),
    );
    client.tx.send(Cmd::Quit).unwrap();
}
