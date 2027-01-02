// SPDX-License-Identifier: MIT OR Apache-2.0
//! Two copies of koreink-connect on this machine find each other by address, show the same code,
//! pair, Ping, send a low battery, files, links and text, a notification, unpair, refuse while locked, and survive junk (docs/22, D115).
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

    // Files, links and text (docs/22, part 2): a book to the book folder, the rest to the other.
    let (books, other) = (dir.join("books"), dir.join("other")); // text-check: not for people
    a.send(json!({"cmd": "folders", "books": books, "other": other}));
    let big: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    let src = dir.join("My Book.epub"); // text-check: not for people
    std::fs::write(&src, &big).unwrap();
    b.send(json!({"cmd": "send-file", "id": a_id, "path": src}));
    let got = a.wait("received", |v| is(v, "received"));
    assert_eq!(got["book"], true);
    b.wait("sent", |v| is(v, "sent"));
    assert_eq!(std::fs::read(books.join("My Book.epub")).unwrap(), big);
    let note = dir.join("notes.jpg"); // text-check: not for people
    std::fs::write(&note, b"x").unwrap();
    b.send(json!({"cmd": "send-file", "id": a_id, "path": note}));
    a.wait("received", |v| is(v, "received") && v["book"] == false);
    assert!(other.join("notes.jpg").exists());
    // The same name again is kept beside the first.
    b.send(json!({"cmd": "send-file", "id": a_id, "path": src}));
    a.wait("second copy", |v| {
        is(v, "received")
            && v["path"]
                .as_str()
                .is_some_and(|p| p.ends_with("My Book (2).epub"))
    });
    assert!(
        !std::fs::read_dir(&books).unwrap().any(|e| e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with('.'))
    );
    b.send(json!({"cmd": "send-url", "id": a_id, "url": "https://example.org/"}));
    a.wait("link", |v| {
        is(v, "share-url") && v["url"] == "https://example.org/"
    });
    b.send(json!({"cmd": "send-text", "id": a_id, "text": "hello"}));
    a.wait("text", |v| is(v, "share-text") && v["text"] == "hello");
    // This device's notifications go to a paired device as its own (docs/22, part 3).
    b.send(
        json!({"cmd": "send-note", "id": a_id, "key": "k1", "app": "Kore Ink",
                  "title": "Battery low", "text": "12% left"}),
    );
    let n = a.wait("note", |v| is(v, "phone-note"));
    assert_eq!(n["title"], "Battery low");
    assert_eq!(n["key"], "k1");
    // A phone's call and messages, with the caller named from its contacts. A copy stands in for
    // the phone with `raw`, which only debug builds have (main.rs), so the packages' release
    // check leaves this part to `scripts/check.sh`.
    let b_id = a.seen.iter().find(|v| is(v, "phone-note")).unwrap()["id"].clone();
    if cfg!(debug_assertions) {
        let raw =
            |kind: &str, body: Value| json!({"cmd": "raw", "id": a_id, "type": kind, "body": body});
        b.send(raw(
            "kdeconnect.contacts.response_uids_timestamps",
            json!({"uids": ["7"], "7": 3}),
        ));
        b.send(raw(
            "kdeconnect.contacts.response_vcards",
            json!({"uids": ["7"], "7": "BEGIN:VCARD\nFN:Dana\nTEL:+972 50 123 4567\nEND:VCARD"}),
        ));
        std::thread::sleep(Duration::from_millis(300));
        b.send(raw(
            "kdeconnect.telephony",
            json!({"event": "ringing", "phoneNumber": "050-1234567"}),
        ));
        let call = a.wait("call", |v| is(v, "call"));
        assert_eq!(call["contact"], "Dana");
        assert_eq!(call["call"], "ringing");
        b.send(raw("kdeconnect.sms.messages", json!({"messages": [
            {"thread_id": 4, "_id": 1, "addresses": [{"address": "0501234567"}], "body": "Hi", "date": 5, "type": 1, "read": 0}
        ]})));
        let m = a.wait("messages", |v| is(v, "messages"));
        assert_eq!(m["messages"][0]["names"][0], "Dana");
        assert_eq!(m["id"], b_id);
    }
    // Part 4: the clipboard, Kore Ink's commands, lock and finding (docs/22).
    b.send(json!({"cmd": "clipboard", "id": a_id, "text": "copied"}));
    a.wait("clipboard", |v| is(v, "clipboard") && v["text"] == "copied");
    a.send(json!({"cmd": "commands", "list": [{"key": "next-page", "name": "Next Page"}]}));
    b.send(json!({"cmd": "ask-theirs", "id": a_id}));
    let list = b.wait("their commands", |v| is(v, "their-commands"));
    assert_eq!(list["commands"][0][0], "next-page");
    b.send(json!({"cmd": "run-theirs", "id": a_id, "key": "next-page"}));
    a.wait("run", |v| is(v, "run-command") && v["key"] == "next-page");
    b.send(json!({"cmd": "lock-them", "id": a_id}));
    a.wait("lock", |v| is(v, "lock"));
    b.send(json!({"cmd": "find", "id": a_id}));
    a.wait("find", |v| is(v, "find-me"));
    // Part 5: one as the other's touchpad, keyboard and presenter (docs/22).
    b.send(json!({"cmd": "pad", "id": a_id, "do": "move", "dx": 4, "dy": -2}));
    let m = a.wait("move", |v| is(v, "input") && v["do"] == "move");
    assert_eq!(
        (m["dx"].as_f64(), m["dy"].as_f64()),
        (Some(4.0), Some(-2.0))
    );
    b.send(json!({"cmd": "pad", "id": a_id, "do": "type", "text": "שלום", "mods": []}));
    a.wait("type", |v| {
        is(v, "input") && v["do"] == "type" && v["text"] == "שלום"
    });
    b.send(json!({"cmd": "pad", "id": a_id, "do": "key", "code": 109}));
    a.wait("key", |v| {
        is(v, "input") && v["do"] == "key" && v["code"] == 109
    });
    b.send(json!({"cmd": "present", "id": a_id, "dx": 0.1, "dy": 0.0}));
    a.wait("point", |v| is(v, "input") && v["do"] == "point");
    b.wait("keyboard", |v| is(v, "their-keyboard") && v["on"] == true);
    a.send(json!({"cmd": "locked", "value": true}));
    // Locked, a move is dropped and a page key still comes.
    b.send(json!({"cmd": "pad", "id": a_id, "do": "move", "dx": 9, "dy": 9}));
    b.send(json!({"cmd": "pad", "id": a_id, "do": "key", "code": 104}));
    a.wait("locked key", |v| is(v, "input") && v["code"] == 104);
    assert!(!a.seen.iter().any(|v| is(v, "input") && v["dx"] == 9));
    b.send(json!({"cmd": "send-text", "id": a_id, "text": "while locked"}));
    a.wait("refused", |v| is(v, "share-refused-locked"));
    a.send(json!({"cmd": "locked", "value": false}));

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
