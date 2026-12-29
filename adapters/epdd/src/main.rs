// SPDX-License-Identifier: MIT OR Apache-2.0
//! `koreink-adapter-epdd`: Kore Ink's refresh adapter for `epdd`, the panel daemon of the owner's
//! Linux port to the Boox Go Color 7 Gen 2 (D46, docs/plans/m3.md).
//!
//! The split is "in between": epdd keeps choosing a waveform for every update; Kore Ink owns the
//! mode of each app, which app is in front and the natural breaks. This adapter turns Kore Ink's
//! messages into lines for epdd's user-writable FIFO, `/run/epd/app`:
//!
//! - A mode message becomes `profile app=ID reset …` with the fields of the matching epdd mode,
//!   so it replaces `epdd-appwatch`. `sat=1.0` is always sent: inkmap already fits the colors,
//!   and a second boost would overdo them.
//! - With `--clean`, a `full` hint for a natural break becomes `clean`. epdd does not take that
//!   line yet; the port has to add it (docs/plans/m3.md).
//!
//! - With `--pen`, a hint whose reason is `pen` (a pen stroke, or the mouse cursor moving, D96)
//!   becomes `pen X Y W H`, the area it covers, so epdd can draw it with its pen fast path. epdd
//!   does not take that line yet; docs/plans/epdd-pen.md says what it would need.
//!
//! Hints are answered at once: epdd reads the screen itself, so there is nothing to wait for.
#![forbid(unsafe_code)]

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use koreink_text::{Text, tr};
use serde_json::{Value, json};

/// epdd's FIFO for profile lines, writable by any user.
const FIFO: &str = "/run/epd/app";

struct Options {
    fifo: PathBuf,
    socket: Option<PathBuf>,
    clean: bool,
    pen: bool,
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
        fifo: PathBuf::from(FIFO),
        socket: None,
        clean: false,
        pen: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = |name: &str| {
            args.next()
                .ok_or_else(|| tr!(text, "adapter-needs-value", option = name))
        };
        match a.as_str() {
            "--help" | "-h" => {
                println!("{}", tr!(text, "adapter-epdd-help"));
                return Ok(None);
            }
            "--fifo" => o.fifo = PathBuf::from(value("--fifo")?),
            "--socket" => o.socket = Some(PathBuf::from(value("--socket")?)),
            "--clean" => o.clean = true,
            "--pen" => o.pen = true,
            other => return Err(tr!(text, "adapter-epdd-unknown-option", option = other)),
        }
    }
    Ok(Some(o))
}

/// What a Kore Ink message means for epdd.
#[derive(Debug, PartialEq, Eq)]
enum Reply {
    /// Answer the compositor with this, and write these lines to the FIFO.
    Answer(Option<Value>, Vec<String>),
}

/// The fields of the epdd mode for a Kore Ink mode, from epdd-appwatch's table.
fn fields(mode: &str) -> &'static str {
    match mode {
        // Crisp: epdd's "quality", never the dithered scroll mode.
        "quality" => "motion=off",
        // Fast and Fastest: epdd's "speed", two levels while anything changes.
        "fast" | "fastest" => "motion=always",
        // Balanced, and anything unknown: epdd's own "balanced" start settings.
        _ => "",
    }
}

/// An app id as epdd takes it: one word with no spaces or control characters.
fn app_word(app: &str) -> Option<&str> {
    (!app.is_empty()
        && app.len() <= 255
        && !app.chars().any(|c| c.is_whitespace() || c.is_control()))
    .then_some(app)
}

/// The area a hint covers, as `X Y W H` in panel pixels: the smallest rectangle holding all its
/// rectangles. `None` without any.
fn covered(v: &Value) -> Option<String> {
    let mut area: Option<(u64, u64, u64, u64)> = None;
    for r in v.get("rects")?.as_array()?.iter().take(256) {
        let n: Vec<u64> = r.as_array()?.iter().filter_map(Value::as_u64).collect();
        let [x, y, w, h] = n.as_slice() else {
            continue;
        };
        if *w == 0 || *h == 0 || x.max(y).max(w).max(h) > &100_000 {
            continue;
        }
        let (x0, y0, x1, y1) = (*x, *y, x + w, y + h);
        area = Some(match area {
            None => (x0, y0, x1, y1),
            Some((a, b, c, d)) => (a.min(x0), b.min(y0), c.max(x1), d.max(y1)),
        });
    }
    let (x0, y0, x1, y1) = area?;
    Some(format!("{x0} {y0} {} {}", x1 - x0, y1 - y0)) // text-check: not for people
}

/// Turn one message from Kore Ink into the answer and the FIFO lines.
fn translate(v: &Value, clean: bool, pen: bool) -> Reply {
    if let Some(mode) = v.get("mode").and_then(Value::as_str) {
        let app = v.get("app").and_then(Value::as_str).and_then(app_word);
        let mut line = String::from("profile");
        if let Some(a) = app {
            line.push_str(" app=");
            line.push_str(a);
        }
        line.push_str(" reset");
        let f = fields(mode);
        if !f.is_empty() {
            line.push(' ');
            line.push_str(f);
        }
        line.push_str(" sat=1.0");
        return Reply::Answer(None, vec![line]);
    }
    let Some(id) = v.get("id").and_then(Value::as_u64) else {
        return Reply::Answer(None, Vec::new());
    };
    let class = v.get("class").and_then(Value::as_str).unwrap_or("");
    let why = v.get("why").and_then(Value::as_str).unwrap_or("");
    let mut lines = Vec::new();
    // A full hint with no reason is a clean asked for by hand, such as Clean in quick settings.
    if clean && class == "full" && matches!(why, "page" | "switch" | "wake" | "") {
        lines.push("clean".to_owned());
    }
    if pen
        && why == "pen"
        && let Some(area) = covered(v)
    {
        lines.push(format!("pen {area}")); // text-check: not for people
    }
    Reply::Answer(Some(json!({"id": id, "ok": true})), lines)
}

/// Write lines to epdd's FIFO. If epdd is not running nobody reads it; the lines are dropped
/// rather than waiting, and the next mode change tries again.
fn write_fifo(path: &Path, lines: &[String]) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    if lines.is_empty() {
        return Ok(());
    }
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32)
        .open(path)?;
    let mut all = lines.join("\n");
    all.push('\n');
    // One write under PIPE_BUF bytes is atomic, so lines from others never cut into ours.
    f.write_all(all.as_bytes())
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
    use std::io::BufRead;
    let Some(o) = options(text)? else {
        return Ok(());
    };
    let path = socket_path(&o).ok_or_else(|| tr!(text, "adapter-no-runtime-dir"))?;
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
    let lost = |e: std::io::Error| tr!(text, "adapter-lost", reason = e.to_string());
    let hello =
        json!({"hello": 1, "driver": "epdd", "classes": ["fast", "text", "quality", "full"]});
    send(&stream, &hello).map_err(lost)?;
    let reader = std::io::BufReader::new(stream.try_clone().map_err(lost)?);
    for line in reader.split(b'\n') {
        let line = line.map_err(lost)?;
        if line.len() > 1 << 20 {
            continue;
        }
        let v: Value = serde_json::from_slice(&line).unwrap_or(Value::Null);
        let Reply::Answer(answer, lines) = translate(&v, o.clean, o.pen);
        if let Err(e) = write_fifo(&o.fifo, &lines) {
            eprintln!("epdd fifo {}: {e}", o.fifo.display()); // text-check: not for people
        }
        if let Some(a) = answer {
            send(&stream, &a).map_err(lost)?;
        }
    }
    Ok(())
}

fn send(stream: &UnixStream, v: &Value) -> std::io::Result<()> {
    let mut s = v.to_string();
    s.push('\n');
    (&*stream).write_all(s.as_bytes())
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;

    fn lines(v: Value, clean: bool) -> Vec<String> {
        let Reply::Answer(_, l) = translate(&v, clean, false);
        l
    }

    #[test]
    fn modes_become_epdd_profiles() {
        let cases = [
            (
                "quality",
                "profile app=org.gnome.Papers reset motion=off sat=1.0",
            ),
            ("auto", "profile app=org.gnome.Papers reset sat=1.0"),
            (
                "fast",
                "profile app=org.gnome.Papers reset motion=always sat=1.0",
            ),
            (
                "fastest",
                "profile app=org.gnome.Papers reset motion=always sat=1.0",
            ),
        ];
        for (mode, want) in cases {
            assert_eq!(
                lines(json!({"mode": mode, "app": "org.gnome.Papers"}), false),
                vec![want]
            );
        }
        // No app in front, or one whose id could break the line: the profile for everyone.
        assert_eq!(
            lines(json!({"mode": "auto", "app": null}), false),
            vec!["profile reset sat=1.0"]
        );
        assert_eq!(
            lines(json!({"mode": "auto", "app": "evil reset\nprofile"}), false),
            vec!["profile reset sat=1.0"]
        );
    }

    #[test]
    fn hints_are_answered_and_natural_breaks_clean_when_asked() {
        let hint = json!({"id": 7, "class": "full", "why": "page", "color": true, "rects": []});
        let Reply::Answer(answer, l) = translate(&hint, true, false);
        assert_eq!(answer, Some(json!({"id": 7, "ok": true})));
        assert_eq!(l, vec!["clean"]);
        assert!(
            lines(hint.clone(), false).is_empty(),
            "off until epdd takes clean"
        );
        // Settling and typing are epdd's own business.
        for (class, why) in [
            ("quality", "settle"),
            ("fast", "typing"),
            ("full", "settle"),
        ] {
            assert!(lines(json!({"id": 1, "class": class, "why": why}), true).is_empty());
        }
        // Garbage is ignored.
        assert_eq!(
            translate(&json!(null), true, true),
            Reply::Answer(None, Vec::new())
        );
    }

    #[test]
    fn pen_steps_become_pen_lines_when_asked() {
        let step = json!({"id": 3, "class": "text", "why": "pen",
            "rects": [[100, 100, 72, 72], [140, 100, 72, 72]]});
        let Reply::Answer(answer, l) = translate(&step, false, true);
        assert_eq!(answer, Some(json!({"id": 3, "ok": true})));
        assert_eq!(l, vec!["pen 100 100 112 72"]);
        // Off unless asked, until epdd takes the line.
        let Reply::Answer(_, l) = translate(&step, false, false);
        assert!(l.is_empty());
        // Other reasons, no area, or nonsense: nothing.
        for v in [
            json!({"id": 4, "class": "fast", "why": "typing", "rects": [[0, 0, 5, 5]]}),
            json!({"id": 5, "class": "fast", "why": "pen", "rects": []}),
            json!({"id": 6, "class": "fast", "why": "pen", "rects": [[0, 0, 0, 5], ["a"], [1, 2, 3]]}),
            json!({"id": 7, "class": "fast", "why": "pen"}),
        ] {
            let Reply::Answer(_, l) = translate(&v, false, true);
            assert!(l.is_empty(), "{v}");
        }
    }

    #[test]
    fn lines_reach_a_fake_epdd_fifo() {
        let dir = std::env::temp_dir().join(format!("koreink-epdd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let fifo = dir.join("app");
        rustix::fs::mkfifoat(
            rustix::fs::CWD,
            &fifo,
            rustix::fs::Mode::from_raw_mode(0o622),
        )
        .unwrap();
        // Nobody reading: dropped at once, no hang.
        let start = Instant::now();
        assert!(write_fifo(&fifo, &["profile reset sat=1.0".into()]).is_err());
        assert!(start.elapsed() < Duration::from_secs(1));
        // A reader, as epdd: it gets whole lines.
        let reader = {
            let fifo = fifo.clone();
            std::thread::spawn(move || std::fs::read_to_string(fifo).unwrap())
        };
        let mut sent = false;
        for _ in 0..200 {
            if write_fifo(
                &fifo,
                &["profile app=a reset sat=1.0".into(), "clean".into()],
            )
            .is_ok()
            {
                sent = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(sent);
        assert_eq!(
            reader.join().unwrap(),
            "profile app=a reset sat=1.0\nclean\n"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
