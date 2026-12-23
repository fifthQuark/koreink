// SPDX-License-Identifier: MIT OR Apache-2.0
//! The presenter bridge protocol (docs/03): two sealed buffers, `present` messages, `done`
//! replies, and buffers that are never written before their `done`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fs::File;
use std::io::Write;
use std::os::unix::fs::FileExt;
use std::os::unix::net::UnixStream;
use std::time::Duration;

use inkmap::{Lut, Panel, Quality, Rect, Tone};
use koreink::policy::{Refresh, RefreshClass};
use koreink::present::Presenter;
use koreink::refresh::{Bridge, Link};
use koreink::screen::Screen;
use serde_json::Value;

const W: usize = 64;
const H: usize = 32;

fn screen() -> Screen {
    let path = format!(
        "{}/../../panels/generic-mono16.ini",
        env!("CARGO_MANIFEST_DIR")
    );
    let panel = Panel::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    let lut = Lut::build(&panel, &Tone::default());
    Screen::new(panel, lut, W, H)
}

/// The bridge's side: reads messages, keeps buffers, answers `done` only when told to.
struct FakeBridge {
    stream: UnixStream,
    pending: Vec<u8>,
    fds: Vec<std::os::fd::OwnedFd>,
    buffers: Vec<Option<File>>,
}

impl FakeBridge {
    fn next(&mut self) -> Value {
        loop {
            if let Some(i) = self.pending.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = self.pending.drain(..=i).collect();
                let v: Value = serde_json::from_slice(&line).unwrap();
                if let Some(n) = v.get("buffer").and_then(Value::as_u64) {
                    self.buffers[n as usize] = Some(File::from(self.fds.remove(0)));
                    continue;
                }
                return v;
            }
            let mut buf = [0u8; 4096];
            let n = koreink::sys::recv_with_fds(&self.stream, &mut buf, &mut self.fds).unwrap();
            assert!(n > 0, "compositor closed the bridge");
            self.pending.extend_from_slice(&buf[..n]);
        }
    }

    fn pixel(&self, buffer: usize, x: usize, y: usize) -> u32 {
        let mut b = [0u8; 4];
        self.buffers[buffer]
            .as_ref()
            .unwrap()
            .read_exact_at(&mut b, ((y * W + x) * 4) as u64)
            .unwrap();
        u32::from_le_bytes(b)
    }

    fn done(&mut self, id: u64) {
        writeln!(self.stream, "{{\"id\":{id},\"done\":true}}").unwrap();
    }
}

#[test]
fn frames_go_through_two_buffers_and_wait_for_done() {
    let (ours, theirs) = UnixStream::pair().unwrap();
    let hello = format!(
        "{{\"hello\":1,\"driver\":\"test\",\"present\":true,\"width\":{W},\"height\":{H},\"stride\":{},\"classes\":[\"text\",\"full\"]}}\n",
        W * 4
    );
    (&theirs).write_all(hello.as_bytes()).unwrap();
    let link = Link::handshake(ours, Duration::from_secs(1)).unwrap();
    let mut bridge = Bridge::new(link).unwrap();
    let mut fake = FakeBridge {
        stream: theirs,
        pending: Vec::new(),
        fds: Vec::new(),
        buffers: vec![None, None],
    };
    let mut s = screen();
    let full = s.full();

    // Frame 1: all white, into buffer 0.
    let changed = s.update(&[full], Quality::Full);
    bridge.present(&s, &changed, Refresh::plain(RefreshClass::Text), false);
    let m1 = fake.next();
    assert_eq!(m1["present"], 0);
    assert_eq!(m1["class"], "text");
    assert_eq!(fake.pixel(0, 5, 5), s.shown()[5 * W + 5]);

    // Frame 2 while buffer 0 is still held: goes to buffer 1.
    s.shadow_mut()[3 * W + 4] = 0;
    let changed = s.update(&[Rect::new(4, 3, 1, 1)], Quality::Full);
    bridge.present(&s, &changed, Refresh::plain(RefreshClass::Full), false);
    let m2 = fake.next();
    assert_eq!(m2["present"], 1);
    assert_eq!(m2["class"], "full");
    assert_eq!(
        fake.pixel(1, 4, 3),
        s.shown()[3 * W + 4],
        "buffer 1 brought fully up to date"
    );
    assert_eq!(fake.pixel(1, 5, 5), s.shown()[5 * W + 5]);
    assert_ne!(
        fake.pixel(0, 4, 3),
        s.shown()[3 * W + 4],
        "buffer 0 untouched while held"
    );

    // Frame 3: both buffers held; the compositor waits for a done. Release buffer 0 from
    // another thread after a moment.
    let id1 = m1["id"].as_u64().unwrap();
    let release = fake.stream.try_clone().unwrap();
    let t = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        writeln!(&release, "{{\"id\":{id1},\"done\":true}}").unwrap();
    });
    s.shadow_mut()[10 * W + 10] = 0;
    let changed = s.update(&[Rect::new(10, 10, 1, 1)], Quality::Full);
    bridge.present(&s, &changed, Refresh::plain(RefreshClass::Text), false);
    t.join().unwrap();
    let m3 = fake.next();
    assert_eq!(m3["present"], 0);
    // Buffer 0 now has both changes, not only frame 3's.
    assert_eq!(fake.pixel(0, 4, 3), s.shown()[3 * W + 4]);
    assert_eq!(fake.pixel(0, 10, 10), s.shown()[10 * W + 10]);
    fake.done(m2["id"].as_u64().unwrap());
}
