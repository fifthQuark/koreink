// SPDX-License-Identifier: MIT OR Apache-2.0
//! The runner against a fake plugin: hello, progress, limits, errors, stuck, cancel, crash, and
//! bubblewrap where it is installed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use koreink_plugin::manifest::Manifest;
use koreink_plugin::protocol::{self, ErrorKind, Folders, Hello};
use koreink_plugin::runner::{Dirs, Plugin, RunError, Sandbox, command};
use serde_json::json;

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake")
}

fn dirs(name: &str) -> Dirs {
    let root = std::env::temp_dir().join(format!("koreink-runner-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let d = Dirs {
        data: root.join("data"),
        cache: root.join("cache"),
        download: root.join("download"),
    };
    for p in [&d.data, &d.cache, &d.download] {
        std::fs::create_dir_all(p).unwrap();
    }
    d
}

fn hello(d: &Dirs) -> Hello {
    Hello {
        langs: vec!["en".into()],
        folders: Folders {
            data: d.data.display().to_string(),
            cache: d.cache.display().to_string(),
            download: d.download.display().to_string(),
        },
        screen: (600, 800),
        color: false,
        dark: false,
    }
}

fn start(
    name: &str,
    sandbox: &Sandbox,
    stuck: Duration,
) -> (Plugin, Dirs, Arc<Mutex<Vec<String>>>) {
    let manifest =
        Manifest::parse(&std::fs::read_to_string(folder().join("plugin.toml")).unwrap()).unwrap();
    let d = dirs(name);
    let mut cmd = command(&manifest, &folder(), &d, sandbox);
    let log = Arc::new(Mutex::new(Vec::new()));
    let l = log.clone();
    let p = Plugin::start_with(
        &mut cmd,
        &hello(&d),
        move |line| l.lock().unwrap().push(line.to_owned()),
        stuck,
    )
    .unwrap();
    (p, d, log)
}

#[test]
fn hello_progress_limits_and_errors() {
    let (mut p, _, log) = start("basic", &Sandbox::None, Duration::from_secs(10));
    assert_eq!(p.hello.name.as_deref(), Some("Fake"));
    let mut seen = Vec::new();
    let answer = p
        .call(
            protocol::list(None, None),
            |text, part| seen.push((text.map(str::to_owned), part)),
            |_| {},
        )
        .unwrap();
    assert_eq!(seen, vec![(Some("Looking".into()), Some(0.5))]);
    let page = protocol::page(&answer);
    assert_eq!(
        page.items.len(),
        1,
        "the over-long line and the stray answer were skipped"
    );
    assert_eq!(page.items[0].title, "One");
    match p.call(protocol::content("b1", "/x", None), |_, _| {}, |_| {}) {
        Err(RunError::Plugin(e)) => {
            assert_eq!(e.kind, ErrorKind::Offline);
            assert_eq!(e.message, "No network");
        }
        other => panic!("{other:?}"),
    }
    assert!(log.lock().unwrap().iter().any(|l| l == "hello from stderr"));
    p.stop();
}

#[test]
fn a_silent_plugin_is_stuck_and_stopped() {
    let (mut p, _, _) = start("stuck", &Sandbox::None, Duration::from_millis(300));
    match p.call(json!({"method": "slow"}), |_, _| {}, |_| {}) {
        Err(RunError::Stuck) => {}
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        p.call(protocol::list(None, None), |_, _| {}, |_| {}),
        Err(RunError::Crashed)
    ));
}

#[test]
fn a_request_can_be_cancelled_from_another_thread() {
    let (mut p, _, _) = start("cancel", &Sandbox::None, Duration::from_secs(10));
    let c = p.canceller();
    let r = p.call(
        json!({"method": "slow"}),
        |_, _| {},
        move |id| {
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(100));
                c.cancel(id);
            });
        },
    );
    assert!(matches!(r, Err(RunError::Cancelled)), "{r:?}");
    // Still usable afterwards.
    assert!(
        p.call(protocol::list(None, None), |_, _| {}, |_| {})
            .is_ok()
    );
}

#[test]
fn a_crash_is_reported() {
    let (mut p, _, _) = start("crash", &Sandbox::None, Duration::from_secs(10));
    assert!(matches!(
        p.call(json!({"method": "crash"}), |_, _| {}, |_| {}),
        Err(RunError::Crashed)
    ));
}

/// "A plugin cannot write outside the paths it was given, with bubblewrap installed" (docs/12).
#[test]
fn bubblewrap_keeps_a_plugin_to_its_folders() {
    let Sandbox::Bubblewrap(bwrap) = Sandbox::detect() else {
        eprintln!("bubblewrap is not installed; skipped");
        return;
    };
    // Some containers forbid the namespaces bubblewrap needs.
    if !std::process::Command::new(&bwrap)
        .args(["--ro-bind", "/", "/", "true"])
        .status()
        .is_ok_and(|s| s.success())
    {
        eprintln!("bubblewrap cannot run here; skipped");
        return;
    }
    let secret_dir = std::env::temp_dir().join(format!("koreink-secret-{}", std::process::id()));
    std::fs::create_dir_all(&secret_dir).unwrap();
    let secret = secret_dir.join("diary.txt");
    std::fs::write(&secret, "private").unwrap();
    let (mut p, d, _) = start(
        "bwrap",
        &Sandbox::Bubblewrap(bwrap),
        Duration::from_secs(10),
    );
    let read = p.call(json!({"method": "read", "path": secret}), |_, _| {}, |_| {});
    assert!(
        matches!(read, Err(RunError::Plugin(_))),
        "read outside: {read:?}"
    );
    let outside = secret_dir.join("planted.txt");
    let wrote = p.call(
        json!({"method": "write", "path": outside}),
        |_, _| {},
        |_| {},
    );
    assert!(matches!(wrote, Err(RunError::Plugin(_))), "{wrote:?}");
    assert!(!outside.exists());
    let inside = d.download.join("book.epub");
    p.call(
        json!({"method": "write", "path": inside}),
        |_, _| {},
        |_| {},
    )
    .unwrap();
    assert!(inside.exists(), "its download folder is writable");
}
