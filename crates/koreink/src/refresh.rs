// SPDX-License-Identifier: MIT OR Apache-2.0
//! The adapter protocol (docs/03): refresh hints, and the presenter bridge for devices without
//! KMS. The compositor listens on `$XDG_RUNTIME_DIR/koreink-refresh.sock`, mode 0600, JSON lines.
//!
//! Hints are sent before the matching commit; the compositor waits up to 5 ms for the reply and
//! stops waiting after 3 timeouts in a row. A bridge gets two sealed memory buffers and a
//! `present` message per frame; a buffer is never written before the bridge said `done` for it.

use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::os::fd::AsFd;
use std::os::unix::fs::FileExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use inkmap::Rect;

use crate::ipc::LineBuffer;
use crate::policy::{Mode, Refresh, RefreshClass};
use crate::present::Presenter;
use crate::screen::Screen;

/// How long a hint waits for its reply.
pub const HINT_WAIT: Duration = Duration::from_millis(5);
/// Hint timeouts in a row before the compositor stops waiting.
pub const MAX_TIMEOUTS: u32 = 3;
/// How long a bridge may hold both buffers before it counts as stuck.
pub const BRIDGE_WAIT: Duration = Duration::from_millis(1000);

/// The socket path: `KOREINK_REFRESH_SOCKET`, or `koreink-refresh.sock` in `XDG_RUNTIME_DIR`.
pub fn socket_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("KOREINK_REFRESH_SOCKET").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|d| !d.is_empty())
        .map(|d| PathBuf::from(d).join("koreink-refresh.sock"))
}

/// What an adapter says when it connects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hello {
    /// The kernel driver it serves.
    pub driver: String,
    /// Refresh classes it can do.
    pub classes: Vec<String>,
    /// For a presenter bridge: width, height and stride in bytes.
    pub present: Option<(usize, usize, usize)>,
}

/// Parse a hello line. `None` if it is not one.
pub fn parse_hello(line: &[u8]) -> Option<Hello> {
    let v: Value = serde_json::from_slice(line).ok()?;
    if v.get("hello")?.as_u64()? != 1 {
        return None;
    }
    let driver = v.get("driver")?.as_str()?.chars().take(64).collect();
    let classes = v
        .get("classes")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .take(8)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let present = if v.get("present").and_then(Value::as_bool) == Some(true) {
        let n = |k: &str| {
            v.get(k)
                .and_then(Value::as_u64)
                .and_then(|n| usize::try_from(n).ok())
        };
        let (w, h, stride) = (n("width")?, n("height")?, n("stride")?);
        if !(16..=16384).contains(&w)
            || !(16..=16384).contains(&h)
            || stride < w * 4
            || stride > w * 4 + 4096
        {
            return None;
        }
        Some((w, h, stride))
    } else {
        None
    };
    Some(Hello {
        driver,
        classes,
        present,
    })
}

/// One connected adapter.
#[derive(Debug)]
pub struct Link {
    stream: UnixStream,
    lines: LineBuffer,
    ready: std::collections::VecDeque<Vec<u8>>,
    next_id: u64,
    timeouts: u32,
    /// What it said when it connected.
    pub hello: Hello,
}

impl Link {
    /// Wait up to `timeout` for the hello of a newly accepted adapter.
    pub fn handshake(stream: UnixStream, timeout: Duration) -> std::io::Result<Link> {
        stream.set_nonblocking(false)?;
        let mut link = Link {
            stream,
            lines: LineBuffer::default(),
            ready: Default::default(),
            next_id: 1,
            timeouts: 0,
            hello: Hello {
                driver: String::new(),
                classes: Vec::new(),
                present: None,
            },
        };
        let line = link
            .read_line(Instant::now() + timeout)?
            .ok_or_else(|| std::io::Error::new(ErrorKind::TimedOut, "no hello"))?;
        link.hello = parse_hello(&line)
            .ok_or_else(|| std::io::Error::new(ErrorKind::InvalidData, "bad hello"))?;
        Ok(link)
    }

    /// The class to ask for: `class`, or the next one down that the adapter has.
    pub fn class_for(&self, class: RefreshClass) -> &'static str {
        let order = [
            RefreshClass::Full,
            RefreshClass::Quality,
            RefreshClass::Text,
            RefreshClass::Fast,
        ];
        order
            .iter()
            .skip_while(|c| **c != class)
            .find(|c| self.hello.classes.iter().any(|h| h == c.as_str()))
            .map_or(class.as_str(), |c| c.as_str())
    }

    fn read_line(&mut self, deadline: Instant) -> std::io::Result<Option<Vec<u8>>> {
        loop {
            if let Some(l) = self.ready.pop_front() {
                return Ok(Some(l));
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(None);
            }
            self.stream.set_read_timeout(Some(left))?;
            let mut buf = [0u8; 4096];
            match (&self.stream).read(&mut buf) {
                Ok(0) => {
                    return Err(std::io::Error::new(
                        ErrorKind::UnexpectedEof,
                        "adapter left",
                    ));
                }
                Ok(n) => {
                    for l in self
                        .lines
                        .push(buf.get(..n).unwrap_or_default())
                        .into_iter()
                        .flatten()
                    {
                        self.ready.push_back(l);
                    }
                }
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    return Ok(None);
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
    }

    /// Wait until `deadline` for a reply to `id` with `key` set to true. `Ok(false)` on timeout.
    fn wait_reply(&mut self, id: u64, key: &str, deadline: Instant) -> std::io::Result<bool> {
        while let Some(line) = self.read_line(deadline)? {
            let v: Value = serde_json::from_slice(&line).unwrap_or(Value::Null);
            if v.get("id").and_then(Value::as_u64) == Some(id)
                && v.get(key) == Some(&Value::Bool(true))
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn send(&mut self, v: &Value) -> std::io::Result<()> {
        let mut s = v.to_string();
        s.push('\n');
        self.stream.write_all(s.as_bytes())
    }

    fn id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Send a hint before a commit and wait briefly for the reply. `Err` means the adapter is gone.
    pub fn hint(&mut self, refresh: Refresh, rects: &[Rect]) -> std::io::Result<()> {
        let id = self.id();
        let msg = self.message(id, refresh, rects, None);
        self.send(&msg)?;
        if self.timeouts >= MAX_TIMEOUTS {
            // Stopped waiting; drop replies that still arrive.
            while self.read_line(Instant::now())?.is_some() {}
            return Ok(());
        }
        if self.wait_reply(id, "ok", Instant::now() + HINT_WAIT)? {
            self.timeouts = 0;
        } else {
            self.timeouts += 1;
        }
        Ok(())
    }
}

impl Link {
    /// A hint or present message: id, class, why, color, rectangles, and the buffer for a bridge.
    fn message(&self, id: u64, refresh: Refresh, rects: &[Rect], present: Option<usize>) -> Value {
        let mut m = serde_json::Map::new();
        m.insert("id".into(), json!(id));
        if let Some(i) = present {
            m.insert("present".into(), json!(i));
        }
        m.insert("class".into(), json!(self.class_for(refresh.class)));
        if let Some(why) = refresh.why {
            m.insert("why".into(), json!(why.as_str()));
        }
        m.insert("color".into(), json!(refresh.color));
        m.insert("rects".into(), json!(rect_list(rects)));
        Value::Object(m)
    }

    /// Tell the adapter which mode is in use, which app is in front and whether that app is
    /// for pen drawing, so the panel can be ready for the pen from the start (D102). No reply is
    /// expected. `boost` is false when the pen should save battery instead of being as fast as it
    /// can (D108).
    pub fn mode(
        &mut self,
        mode: Mode,
        app: Option<&str>,
        pen: bool,
        boost: bool,
    ) -> std::io::Result<()> {
        self.send(&json!({
            "mode": mode.as_str(), "app": app, "pen": pen, "pen_boost": boost,
        }))
    }
}

fn rect_list(rects: &[Rect]) -> Vec<[usize; 4]> {
    rects.iter().map(|r| [r.x, r.y, r.w, r.h]).collect()
}

/// Accept one adapter on `listener` if one is waiting.
pub fn accept(listener: &UnixListener) -> Option<Link> {
    let (stream, _) = listener.accept().ok()?;
    Link::handshake(stream, Duration::from_secs(2)).ok()
}

/// Bind the adapter socket, replacing a stale one, with mode 0600.
pub fn bind(path: &std::path::Path) -> std::io::Result<UnixListener> {
    use std::os::unix::fs::PermissionsExt;
    if UnixStream::connect(path).is_ok() {
        return Err(std::io::Error::new(
            ErrorKind::AddrInUse,
            path.display().to_string(),
        ));
    }
    let _ = std::fs::remove_file(path);
    let listener = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

/// The presenter for a bridge: two shared buffers, each brought fully up to date from the shown
/// frame before it is handed over.
#[derive(Debug)]
pub struct Bridge {
    link: Option<Link>,
    w: usize,
    h: usize,
    stride: usize,
    buffers: [File; 2],
    sent: [bool; 2],
    busy: [Option<u64>; 2],
    dirty: [Vec<Rect>; 2],
    last: usize,
}

impl Bridge {
    /// Set up buffers for the bridge that said `link.hello`.
    pub fn new(link: Link) -> std::io::Result<Bridge> {
        let (w, h, stride) = link
            .hello
            .present
            .ok_or_else(|| std::io::Error::new(ErrorKind::InvalidInput, "not a bridge"))?;
        let size = (stride * h) as u64;
        let buffers = [
            crate::sys::sealed_memfd("koreink-frame-0", size)?,
            crate::sys::sealed_memfd("koreink-frame-1", size)?,
        ];
        let full = Rect::new(0, 0, w, h);
        Ok(Bridge {
            link: Some(link),
            w,
            h,
            stride,
            buffers,
            sent: [false; 2],
            busy: [None; 2],
            dirty: [vec![full], vec![full]],
            last: 1,
        })
    }

    /// The panel size the bridge reported.
    pub fn size(&self) -> (usize, usize) {
        (self.w, self.h)
    }

    /// A restarted bridge: hand it new copies of everything.
    pub fn reattach(&mut self, link: Link) -> bool {
        if link.hello.present != Some((self.w, self.h, self.stride)) {
            return false;
        }
        let full = Rect::new(0, 0, self.w, self.h);
        self.link = Some(link);
        self.sent = [false; 2];
        self.busy = [None; 2];
        self.dirty = [vec![full], vec![full]];
        true
    }

    /// Collect `done` replies until `deadline`; true once a buffer is free.
    fn free_buffer(&mut self, deadline: Instant) -> std::io::Result<Option<usize>> {
        let Some(link) = self.link.as_mut() else {
            return Ok(None);
        };
        loop {
            let pick = [(self.last + 1) % 2, self.last];
            if let Some(&i) = pick
                .iter()
                .find(|&&i| self.busy.get(i).is_some_and(Option::is_none))
            {
                return Ok(Some(i));
            }
            let Some(line) = link.read_line(deadline)? else {
                return Ok(None);
            };
            let v: Value = serde_json::from_slice(&line).unwrap_or(Value::Null);
            if v.get("done") == Some(&Value::Bool(true))
                && let Some(id) = v.get("id").and_then(Value::as_u64)
            {
                for b in &mut self.busy {
                    if *b == Some(id) {
                        *b = None;
                    }
                }
            }
        }
    }

    fn write_rects(&self, i: usize, screen: &Screen, rects: &[Rect]) -> std::io::Result<()> {
        let Some(file) = self.buffers.get(i) else {
            return Ok(());
        };
        let shown = screen.shown();
        let mut row = Vec::new();
        for r in rects {
            let r = r.clip(self.w, self.h);
            for y in r.y..r.y + r.h {
                let start = y * self.w + r.x;
                let Some(src) = shown.get(start..start + r.w) else {
                    continue;
                };
                row.clear();
                row.extend(src.iter().flat_map(|p| (p & 0x00ff_ffff).to_le_bytes()));
                file.write_all_at(&row, (y * self.stride + r.x * 4) as u64)?;
            }
        }
        Ok(())
    }

    fn present_to(&mut self, screen: &Screen, refresh: Refresh) -> std::io::Result<()> {
        let Some(i) = self.free_buffer(Instant::now() + BRIDGE_WAIT)? else {
            return Err(std::io::Error::new(
                ErrorKind::TimedOut,
                "bridge holds both buffers",
            ));
        };
        let dirty = std::mem::take(self.dirty.get_mut(i).ok_or(ErrorKind::InvalidInput)?);
        self.write_rects(i, screen, &dirty)?;
        let Some(link) = self.link.as_mut() else {
            return Ok(());
        };
        if !self.sent.get(i).copied().unwrap_or(true) {
            let line = format!("{}\n", json!({"buffer": i})); // text-check: not for people
            let fd = self.buffers.get(i).ok_or(ErrorKind::InvalidInput)?.as_fd();
            crate::sys::send_with_fd(&link.stream, line.as_bytes(), fd)?;
            if let Some(s) = self.sent.get_mut(i) {
                *s = true;
            }
        }
        let id = link.id();
        let msg = link.message(id, refresh, &dirty, Some(i));
        link.send(&msg)?;
        if let Some(b) = self.busy.get_mut(i) {
            *b = Some(id);
        }
        self.last = i;
        Ok(())
    }
}

impl Presenter for Bridge {
    fn present(&mut self, screen: &Screen, rects: &[Rect], refresh: Refresh, _simulate: bool) {
        let full = Rect::new(0, 0, self.w, self.h);
        for d in &mut self.dirty {
            for &r in rects {
                crate::screen::add_rect(d, r);
            }
            if d.len() > 64 {
                *d = vec![full];
            }
        }
        if self.link.is_some() && self.present_to(screen, refresh).is_err() {
            // The bridge died or is stuck. Keep the session; a restarted bridge gets everything.
            self.link = None;
        }
    }

    fn attach_bridge(&mut self, link: Link) -> bool {
        self.reattach(link)
    }

    fn wants_bridge(&self) -> bool {
        self.link.is_none()
    }
}
