// SPDX-License-Identifier: MIT OR Apache-2.0
//! Two copies of koreink-connect on this machine find each other by address, show the same code,
//! pair, Ping, send a low battery, unpair, refuse while locked, and survive junk (docs/22, D114).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

struct Copy {
    child: Child,
    out: UnixStream,
    events: Receiver<Value>,
    seen: Vec<Value>,
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Copy {
    fn start(dir: &Path, tag: &str) -> Copy {
        let socket = dir.join(format!("{tag}.sock")); // text-check: not for people
        let child = Command::new(env!("CARGO_BIN_EXE_koreink-connect"))
            .args(["--name", tag, "--data"]) // text-check: not for people
            .arg(dir.join(tag))
            .arg("--socket") // text-check: not for people
            .arg(&socket)
            .spawn()
            .unwrap();
        let start = Instant::now();
        let out = loop {
            if let Ok(s) = UnixStream::connect(&socket) {
                break s;
            }
            assert!(start.elapsed() < Duration::from_secs(10), "no socket");
            std::thread::sleep(Duration::from_millis(50));
        };
        let (tx, events) = channel();
        let read = out.try_clone().unwrap();
        std::thread::spawn(move || {
            for line in BufReader::new(read).lines() {
                let Ok(line) = line else { return };
                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                    let _ = tx.send(v);
                }
            }
        });
        let mut c = Copy {
            child,
            out,
            events,
            seen: Vec::new(),
        };
        c.send(json!({"cmd": "locked", "value": false}));
        c
    }

    fn send(&mut self, v: Value) {
        self.out.write_all(format!("{v}\n").as_bytes()).unwrap(); // text-check: not for people
    }

    /// Wait for an event that `pred` accepts, up to 10 seconds.
    fn wait(&mut self, what: &str, pred: impl Fn(&Value) -> bool) -> Value {
        let end = Instant::now() + Duration::from_secs(10);
        if let Some(v) = self.seen.iter().find(|v| pred(v)) {
            return v.clone();
        }
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            if let Ok(v) = self.events.recv_timeout(left) {
                self.seen.push(v.clone());
                if pred(&v) {
                    return v;
                }
            }
        }
        panic!("no {what}: {:?}", self.seen);
    }

    fn forget(&mut self) {
        while self.events.try_recv().is_ok() {}
        self.seen.clear();
    }
}

fn is(v: &Value, event: &str) -> bool {
    v["event"] == event
}

#[test]
fn two_copies_pair() {
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pair-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut a = Copy::start(&dir, "a");
    std::thread::sleep(Duration::from_millis(300));
    let mut b = Copy::start(&dir, "b");
    b.send(json!({"cmd": "add", "address": "127.0.0.1"}));
    let devs = b.wait("a device", |v| {
        is(v, "devices") && v["devices"].as_array().is_some_and(|d| !d.is_empty())
    });
    let a_id = devs["devices"][0]["id"].as_str().unwrap().to_owned();

    b.send(json!({"cmd": "pair", "id": a_id}));
    let waiting = b.wait("pair-waiting", |v| is(v, "pair-waiting"));
    let req = a.wait("pair-request", |v| is(v, "pair-request"));
    assert_eq!(waiting["code"], req["code"]);
    assert_eq!(req["code"].as_str().unwrap().len(), 8);
    a.send(json!({"cmd": "accept", "id": req["id"]}));
    a.wait("paired", |v| is(v, "pair-ended") && v["paired"] == true);
    b.wait("paired", |v| is(v, "pair-ended") && v["paired"] == true);

    b.send(json!({"cmd": "ping", "id": a_id}));
    b.send(json!({"cmd": "battery", "charge": 12, "charging": false}));
    a.wait("ping", |v| is(v, "ping"));
    a.wait("low battery", |v| is(v, "battery-low") && v["charge"] == 12);

    a.forget();
    b.send(json!({"cmd": "unpair", "id": a_id}));
    a.wait("unpaired", |v| is(v, "pair-ended") && v["paired"] == false);
    std::thread::sleep(Duration::from_millis(300));
    for t in ["a", "b"] {
        let left = std::fs::read_dir(dir.join(t).join("trusted")).map_or(0, Iterator::count); // text-check: not for people
        assert_eq!(left, 0, "{t} still trusts");
    }

    // Locked: a request is refused, with no code shown.
    a.send(json!({"cmd": "locked", "value": true}));
    b.send(json!({"cmd": "pair", "id": a_id}));
    a.wait("refused", |v| is(v, "pair-refused-locked"));
    assert!(!a.seen.iter().any(|v| is(v, "pair-request")));

    // Junk on the TCP port never stops it.
    let port = 1716;
    for junk in [
        b"{\"type\":\"kdeconnect.identity\",\"body\":{\"deviceId\":\"x y\"}}\n".to_vec(), // text-check: not for people
        vec![0u8; 10_000],
        b"not json\n".to_vec(), // text-check: not for people
    ] {
        if let Ok(mut c) = std::net::TcpStream::connect(("127.0.0.1", port)) {
            let _ = c.write_all(&junk);
        }
    }
    std::thread::sleep(Duration::from_millis(500));
    assert!(a.child.try_wait().unwrap().is_none(), "a stopped");
    assert!(b.child.try_wait().unwrap().is_none(), "b stopped");
    drop((a, b));
    let _ = std::fs::remove_dir_all(&dir);
}
