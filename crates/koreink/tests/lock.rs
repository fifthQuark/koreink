// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reading mode's lock in the compositor (docs/18, "How it is enforced").
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::sync::mpsc::channel;
use std::time::Duration;

use common::{Cmd, compositor, connect, connect_trusted, run_for, send};
use koreink::lock::Trust;

fn request(c: &mut koreink::run::Compositor, line: &str) {
    koreink::control::handle_line(&mut c.state, 1, Ok(line.as_bytes().to_vec()));
    run_for(c, Duration::from_millis(50));
}

fn touches(c: &mut koreink::run::Compositor, client: &common::Client) -> Vec<(f64, f64)> {
    let (tx, rx) = channel();
    send(c, client, Cmd::Touches(tx));
    rx.recv().unwrap()
}

fn tap(c: &mut koreink::run::Compositor) {
    for phase in ["down", "up"] {
        request(
            c,
            &format!(r#"{{"cmd":"touch","phase":"{phase}","x":30,"y":30}}"#),
        );
    }
}

/// A checker that takes "2580" and nothing else, in place of koreink-auth.
fn checker() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("koreink-lock-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("check.sh");
    std::fs::write(
        &path,
        "#!/bin/sh\nread -r secret || true\ncase \"$secret\" in 2580*) exit 0 ;; *) exit 1 ;; esac\n",
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn wait_for_check(c: &mut koreink::run::Compositor) {
    for _ in 0..500 {
        run_for(c, Duration::from_millis(20));
        if !c.state.lock.checking {
            return;
        }
    }
    panic!("the check never ended");
}

#[test]
fn locked_apps_are_hidden_and_come_back() {
    let mut c = compositor("generic-mono16", 64, 48);
    c.set_checker(checker());
    let app = connect(&mut c);
    // An app that gives itself the shell's app id is still an app.
    send(&mut c, &app, Cmd::AppId("org.koreink.Shell".into()));
    assert_eq!(c.state.space.elements().count(), 1);
    tap(&mut c);
    assert_eq!(
        touches(&mut c, &app).len(),
        1,
        "the app gets touches before"
    );

    request(&mut c, r#"{"cmd":"lock"}"#);
    assert!(c.state.lock.locked);
    assert_eq!(c.state.space.elements().count(), 0, "hidden while locked");
    assert_eq!(c.state.hidden_count(), 1);
    tap(&mut c);
    assert!(touches(&mut c, &app).is_empty(), "no input while hidden");
    let state = c.state.state_json();
    assert_eq!(state["windows"].as_array().map(Vec::len), Some(0));
    assert_eq!(state["lock"]["locked"], true);

    // A window opened while locked waits hidden too.
    let late = connect(&mut c);
    assert_eq!(c.state.space.elements().count(), 0);
    assert_eq!(c.state.hidden_count(), 2);

    // Nothing but a right secret opens it.
    request(&mut c, r#"{"cmd":"close"}"#);
    request(&mut c, r#"{"cmd":"focus","app_id":"test.client"}"#);
    request(&mut c, r#"{"cmd":"unlock","secret":"1111"}"#);
    wait_for_check(&mut c);
    assert!(c.state.lock.locked);
    assert_eq!(c.state.lock.tried, Some(koreink::lock::Tried::Wrong));
    assert_eq!(c.state.space.elements().count(), 0);

    request(&mut c, r#"{"cmd":"unlock","secret":"2580"}"#);
    wait_for_check(&mut c);
    assert!(!c.state.lock.locked);
    assert_eq!(c.state.space.elements().count(), 2, "both come back");
    assert_eq!(c.state.hidden_count(), 0);
    for client in [app, late] {
        client.tx.send(Cmd::Quit).unwrap();
        client.thread.join().unwrap();
    }
}

#[test]
fn the_shell_and_reader_stay_shown() {
    let mut c = compositor("generic-mono16", 64, 48);
    let shell = connect_trusted(&mut c, Trust::Shell);
    let reader = connect_trusted(&mut c, Trust::Reader);
    let app = connect(&mut c);
    request(&mut c, r#"{"cmd":"lock"}"#);
    assert_eq!(c.state.space.elements().count(), 2);
    assert_eq!(c.state.hidden_count(), 1);
    // The reader on top gets the touch.
    tap(&mut c);
    assert_eq!(touches(&mut c, &reader).len(), 1);
    assert!(touches(&mut c, &app).is_empty());
    for client in [shell, reader, app] {
        client.tx.send(Cmd::Quit).unwrap();
        client.thread.join().unwrap();
    }
    run_for(&mut c, Duration::from_millis(200));
    assert_eq!(c.state.hidden_count(), 0, "gone apps are forgotten");
}

#[test]
fn no_checker_keeps_it_locked() {
    let mut c = compositor("generic-mono16", 64, 48);
    c.set_checker("/nonexistent/koreink-auth".into());
    c.lock();
    request(&mut c, r#"{"cmd":"unlock","secret":"2580"}"#);
    wait_for_check(&mut c);
    assert!(c.state.lock.locked);
    assert_eq!(c.state.lock.tried, Some(koreink::lock::Tried::Failed));
    // Unknown and odd requests never open it either.
    for line in [
        r#"{"cmd":"unlock"}"#,
        r#"{"cmd":"unlock","secret":""}"#,
        r#"{"cmd":"unlock","secret":2580}"#,
        r#"{"cmd":"start","role":"reader","files":["--help"]}"#,
        r#"{"cmd":"start","role":"keyboard","id":"../../bin/sh"}"#,
        r#"{"cmd":"start","role":"shell"}"#,
    ] {
        request(&mut c, line);
        assert!(c.state.lock.locked, "{line}");
    }
}
