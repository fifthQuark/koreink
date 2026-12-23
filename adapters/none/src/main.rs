// SPDX-License-Identifier: MIT OR Apache-2.0
//! `koreink-adapter-none`: the refresh adapter for tests (docs/03).
//!
//! Without options it logs each refresh hint and answers it. With `--present` it acts as a
//! presenter bridge for a panel `--size WxH`: it takes the two shared frame buffers and writes
//! each presented frame as a PNG into `--out DIR`, so the bridge path is tested without hardware.
#![forbid(unsafe_code)]

use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::{BufWriter, IoSliceMut, Write};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::FileExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use koreink_text::{Text, tr};
use rustix::net::{RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, recvmsg};
use serde_json::{Value, json};

struct Options {
    present: bool,
    out: PathBuf,
    size: (usize, usize),
    socket: Option<PathBuf>,
}

fn main() -> ExitCode {
    let text = Text::from_env();
    match run(&text) {
        Ok(()) => ExitCode::SUCCESS,
        Err(m) => {
            eprintln!("{m}");
            ExitCode::FAILURE
        }
    }
}

fn options(text: &Text) -> Result<Option<Options>, String> {
    let mut o = Options {
        present: false,
        out: PathBuf::from("."),
        size: (1404, 1872),
        socket: None,
    };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = |name: &str| {
            args.next()
                .ok_or_else(|| tr!(text, "adapter-needs-value", option = name))
        };
        match a.as_str() {
            "--help" | "-h" => {
                println!("{}", tr!(text, "adapter-help"));
                return Ok(None);
            }
            "--present" => o.present = true,
            "--out" => o.out = PathBuf::from(value("--out")?),
            "--socket" => o.socket = Some(PathBuf::from(value("--socket")?)),
            "--size" => {
                let v = value("--size")?;
                o.size = v
                    .split_once('x')
                    .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                    .filter(|&(w, h): &(usize, usize)| {
                        (16..=16384).contains(&w) && (16..=16384).contains(&h)
                    })
                    .ok_or_else(|| tr!(text, "adapter-bad-size", value = v))?;
            }
            other => return Err(tr!(text, "adapter-unknown-option", option = other)),
        }
    }
    Ok(Some(o))
}

fn socket_path(o: &Options) -> Option<PathBuf> {
    o.socket.clone().or_else(|| {
        std::env::var_os("KOREINK_REFRESH_SOCKET")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("XDG_RUNTIME_DIR")
                    .filter(|d| !d.is_empty())
                    .map(|d| PathBuf::from(d).join("koreink-refresh.sock"))
            })
    })
}

fn run(text: &Text) -> Result<(), String> {
    let Some(o) = options(text)? else {
        return Ok(());
    };
    let path = socket_path(&o).ok_or_else(|| tr!(text, "adapter-no-runtime-dir"))?;
    // The compositor may still be starting: try for ten seconds.
    let deadline = Instant::now() + Duration::from_secs(10);
    let stream = loop {
        match UnixStream::connect(&path) {
            Ok(s) => break s,
            Err(_) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(100)),
            Err(_) => {
                return Err(tr!(
                    text,
                    "adapter-no-compositor",
                    path = path.display().to_string()
                ));
            }
        }
    };
    let (w, h) = o.size;
    let stride = w * 4;
    let mut hello =
        json!({"hello": 1, "driver": "none", "classes": ["fast", "text", "quality", "full"]});
    if o.present {
        hello["present"] = json!(true);
        hello["width"] = json!(w);
        hello["height"] = json!(h);
        hello["stride"] = json!(stride);
        std::fs::create_dir_all(&o.out).map_err(|e| {
            tr!(
                text,
                "adapter-cannot-write",
                path = o.out.display().to_string(),
                reason = e.to_string()
            )
        })?;
    }
    let lost = |e: std::io::Error| tr!(text, "adapter-lost", reason = e.to_string());
    send(&stream, &hello).map_err(lost)?;

    let mut fds: VecDeque<OwnedFd> = VecDeque::new();
    let mut buffers: HashMap<u64, File> = HashMap::new();
    let mut pending = Vec::new();
    let mut frames = 0u64;
    loop {
        let mut buf = [0u8; 8192];
        let n = recv(&stream, &mut buf, &mut fds).map_err(lost)?;
        if n == 0 {
            return Ok(());
        }
        pending.extend_from_slice(buf.get(..n).unwrap_or_default());
        while let Some(i) = pending.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = pending.drain(..=i).collect();
            let v: Value = serde_json::from_slice(&line).unwrap_or(Value::Null);
            if let Some(n) = v.get("buffer").and_then(Value::as_u64) {
                if let Some(fd) = fds.pop_front() {
                    buffers.insert(n, File::from(fd));
                }
                continue;
            }
            if let Some(mode) = v.get("mode").and_then(Value::as_str) {
                let app = v.get("app").and_then(Value::as_str).unwrap_or("-");
                eprintln!("mode {mode} app {app}"); // text-check: not for people
                continue;
            }
            let Some(id) = v.get("id").and_then(Value::as_u64) else {
                continue;
            };
            let class = v.get("class").and_then(Value::as_str).unwrap_or("");
            let why = v.get("why").and_then(Value::as_str).unwrap_or("-");
            let color = v.get("color").and_then(Value::as_bool).unwrap_or(false);
            let rects = v.get("rects").cloned().unwrap_or(Value::Null);
            match v.get("present").and_then(Value::as_u64) {
                Some(b) => {
                    frames += 1;
                    let file = o.out.join(format!("frame-{frames:05}.png")); // text-check: not for people
                    if let Some(buffer) = buffers.get(&b) {
                        write_png(buffer, w, h, stride, &file).map_err(|e| {
                            tr!(
                                text,
                                "adapter-cannot-write",
                                path = file.display().to_string(),
                                reason = e.to_string()
                            )
                        })?;
                    }
                    let shown = file.display();
                    eprintln!("present {id} buffer {b} {class} why {why} {rects} -> {shown}"); // text-check: not for people
                    send(&stream, &json!({"id": id, "done": true})).map_err(lost)?;
                }
                None => {
                    eprintln!("hint {id} {class} why {why} color {color} {rects}"); // text-check: not for people
                    send(&stream, &json!({"id": id, "ok": true})).map_err(lost)?;
                }
            }
        }
        if pending.len() > 1 << 20 {
            pending.clear();
        }
    }
}

fn send(stream: &UnixStream, v: &Value) -> std::io::Result<()> {
    let mut s = v.to_string();
    s.push('\n');
    (&*stream).write_all(s.as_bytes())
}

fn recv(
    stream: &UnixStream,
    buf: &mut [u8],
    fds: &mut VecDeque<OwnedFd>,
) -> std::io::Result<usize> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(4))];
    let mut control = RecvAncillaryBuffer::new(&mut space);
    let msg = recvmsg(
        stream.as_fd(),
        &mut [IoSliceMut::new(buf)],
        &mut control,
        RecvFlags::CMSG_CLOEXEC,
    )?;
    for m in control.drain() {
        if let RecvAncillaryMessage::ScmRights(received) = m {
            fds.extend(received);
        }
    }
    Ok(msg.bytes)
}

fn write_png(
    buffer: &File,
    w: usize,
    h: usize,
    stride: usize,
    path: &std::path::Path,
) -> std::io::Result<()> {
    let mut raw = vec![0u8; stride * h];
    buffer.read_exact_at(&mut raw, 0)?;
    // Buffers hold XRGB8888 little-endian: bytes are blue, green, red, unused.
    let rgb: Vec<u8> = raw
        .chunks_exact(stride)
        .flat_map(|row| row.as_chunks::<4>().0.iter().take(w))
        .flat_map(|&[b, g, r, _]| [r, g, b])
        .collect();
    let file = File::create(path)?;
    let mut enc = png::Encoder::new(
        BufWriter::new(file),
        u32::try_from(w).unwrap_or(0),
        u32::try_from(h).unwrap_or(0),
    );
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(std::io::Error::other)?;
    writer
        .write_image_data(&rgb)
        .map_err(std::io::Error::other)?;
    writer.finish().map_err(std::io::Error::other)
}
