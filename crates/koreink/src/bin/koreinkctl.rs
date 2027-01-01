// SPDX-License-Identifier: MIT OR Apache-2.0
//! `koreinkctl`, the command-line control program (docs/01). It sends one request on the control
//! socket and prints the answer: JSON for `get-state` and `subscribe`, nothing for other commands
//! that succeed, and a translated message for errors.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::ExitCode;

use koreink_text::{Text, tr};
use serde_json::{Map, Value, json};

enum Exit {
    Ok,
    Usage(String),
    Fail(String),
}

fn main() -> ExitCode {
    let text = Text::from_env();
    match run(&text) {
        Exit::Ok => ExitCode::SUCCESS,
        Exit::Usage(m) => {
            eprintln!("{m}");
            ExitCode::from(2)
        }
        Exit::Fail(m) => {
            eprintln!("{m}");
            ExitCode::FAILURE
        }
    }
}

fn run(text: &Text) -> Exit {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((command, rest)) = args.split_first() else {
        return Exit::Usage(tr!(text, "ctl-no-command"));
    };
    let request = match build(text, command, rest) {
        Ok(Some(r)) => r,
        Ok(None) => return Exit::Ok,
        Err(e) => return e,
    };
    let Some(path) = koreink::control::socket_path() else {
        return Exit::Fail(tr!(text, "ctl-no-runtime-dir"));
    };
    let stream = match UnixStream::connect(&path) {
        Ok(s) => s,
        Err(_) => {
            return Exit::Fail(tr!(
                text,
                "ctl-not-running",
                path = path.display().to_string()
            ));
        }
    };
    let subscribe = command == "subscribe";
    let mut writer = match stream.try_clone() {
        Ok(w) => w,
        Err(e) => return Exit::Fail(tr!(text, "ctl-lost", reason = e.to_string())),
    };
    let mut line = request.to_string();
    line.push('\n');
    if let Err(e) = writer.write_all(line.as_bytes()) {
        return Exit::Fail(tr!(text, "ctl-lost", reason = e.to_string()));
    }
    let reader = BufReader::new(stream);
    for answer in reader.lines() {
        let answer = match answer {
            Ok(a) => a,
            Err(e) => return Exit::Fail(tr!(text, "ctl-lost", reason = e.to_string())),
        };
        let value: Value = serde_json::from_str(&answer).unwrap_or(Value::Null);
        if value.get("ok") != Some(&Value::Bool(true)) {
            let code = value.get("error").and_then(Value::as_str).unwrap_or("");
            return Exit::Fail(error_message(text, code));
        }
        if matches!(command.as_str(), "get-state" | "subscribe") {
            let mut fields: Map<String, Value> = value.as_object().cloned().unwrap_or_default();
            fields.remove("ok");
            println!("{}", Value::Object(fields));
        }
        if !subscribe {
            return Exit::Ok;
        }
    }
    if subscribe {
        Exit::Fail(tr!(text, "ctl-lost", reason = String::new()))
    } else {
        Exit::Ok
    }
}

/// The request for `command`, or `None` when it was only `--help` or `--version`.
fn build(text: &Text, command: &str, rest: &[String]) -> Result<Option<Value>, Exit> {
    let mut app: Option<String> = None;
    let mut strength = 50u64;
    let mut contrast = 50u64;
    let mut what = "mapped";
    let mut free: Vec<&str> = Vec::new();
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .map(String::as_str)
                .ok_or_else(|| Exit::Usage(tr!(text, "ctl-needs-value", option = name)))
        };
        let mut percent = |name: &str| -> Result<u64, Exit> {
            value(name)?
                .parse::<u64>()
                .ok()
                .filter(|n| *n <= 100)
                .ok_or_else(|| Exit::Usage(tr!(text, "ctl-bad-number", option = name)))
        };
        match a.as_str() {
            "--app" => app = Some(value("--app")?.to_owned()),
            "--strength" => strength = percent("--strength")?,
            "--contrast" => contrast = percent("--contrast")?,
            "--source" => what = "source",
            "--simulated" => what = "simulated",
            other if other.starts_with("--") => {
                return Err(Exit::Usage(tr!(text, "ctl-unknown-option", option = other)));
            }
            other => free.push(other),
        }
    }
    let one = |choices: &[&str]| -> Result<String, Exit> {
        match free.as_slice() {
            [v] if choices.is_empty() || choices.contains(v) => Ok((*v).to_owned()),
            _ => Err(Exit::Usage(tr!(
                text,
                "ctl-bad-arguments",
                command = command
            ))),
        }
    };
    let none = || -> Result<(), Exit> {
        if free.is_empty() {
            Ok(())
        } else {
            Err(Exit::Usage(tr!(
                text,
                "ctl-bad-arguments",
                command = command
            )))
        }
    };
    let request = match command {
        "--help" | "-h" => {
            println!("{}", tr!(text, "ctl-help"));
            return Ok(None);
        }
        "--version" => {
            println!("{}", tr!(text, "ctl-version", version = koreink::VERSION));
            return Ok(None);
        }
        "get-state" | "subscribe" | "refresh" | "home" | "sleep" | "reload-buttons"
        | "reload-gestures" | "reload-mouse" | "page-turned" | "lock" => {
            none()?;
            json!({"cmd": command})
        }
        "rotate" => match free.as_slice() {
            [] => json!({"cmd": command}),
            _ => {
                let deg: u32 = one(&["0", "90", "180", "270"])?.parse().unwrap_or(0);
                json!({"cmd": command, "value": deg})
            }
        },
        "set-color" => json!({"cmd": command, "value": one(&["auto", "off"])?}),
        "cover" => json!({"cmd": command, "value": one(&["open", "closed"])?}),
        "touch" => match free.as_slice() {
            [phase, x, y] if matches!(*phase, "down" | "move") => {
                let n = |v: &str| {
                    v.parse::<u32>()
                        .map_err(|_| Exit::Usage(tr!(text, "ctl-bad-arguments", command = command)))
                };
                json!({"cmd": command, "phase": phase, "x": n(x)?, "y": n(y)?})
            }
            [phase] if *phase == "up" => json!({"cmd": command, "phase": "up"}),
            _ => {
                return Err(Exit::Usage(tr!(
                    text,
                    "ctl-bad-arguments",
                    command = command
                )));
            }
        },
        "pen" => match free.as_slice() {
            [phase, x, y] if matches!(*phase, "near" | "down" | "move" | "up" | "away") => {
                let n = |v: &str| {
                    v.parse::<u32>()
                        .map_err(|_| Exit::Usage(tr!(text, "ctl-bad-arguments", command = command)))
                };
                json!({"cmd": command, "phase": phase, "x": n(x)?, "y": n(y)?})
            }
            _ => {
                return Err(Exit::Usage(tr!(
                    text,
                    "ctl-bad-arguments",
                    command = command
                )));
            }
        },
        "mouse" => {
            let bad = || Exit::Usage(tr!(text, "ctl-bad-arguments", command = command));
            let n = |v: &str| v.parse::<i64>().map_err(|_| bad());
            match free.as_slice() {
                ["move", x, y] => json!({"cmd": command, "do": "move", "x": n(x)?, "y": n(y)?}),
                ["move-by", dx, dy] => {
                    json!({"cmd": command, "do": "move-by", "dx": n(dx)?, "dy": n(dy)?})
                }
                [what @ ("press" | "release")] => json!({"cmd": command, "do": what}),
                [what @ ("press" | "release"), button] => {
                    json!({"cmd": command, "do": what, "button": button})
                }
                ["scroll", notches] => {
                    json!({"cmd": command, "do": "scroll", "notches": n(notches)?})
                }
                _ => return Err(bad()),
            }
        }
        "key" => match free.as_slice() {
            [device, code] => {
                let code: u32 = code
                    .parse()
                    .map_err(|_| Exit::Usage(tr!(text, "ctl-bad-arguments", command = command)))?;
                json!({"cmd": command, "device": device, "code": code})
            }
            _ => {
                return Err(Exit::Usage(tr!(
                    text,
                    "ctl-bad-arguments",
                    command = command
                )));
            }
        },
        "set-sleep-after" => {
            let minutes: u32 = one(&[])?
                .parse()
                .map_err(|_| Exit::Usage(tr!(text, "ctl-bad-arguments", command = command)))?;
            json!({"cmd": command, "value": minutes.saturating_mul(60)})
        }
        "set-size" => json!({
            "cmd": command,
            "value": one(&["small", "normal", "large", "larger", "largest"])?,
        }),
        "set-mode" => json!({
            "cmd": command,
            "value": one(&["auto", "quality", "fast", "fastest"])?,
            "app_id": app,
        }),
        "set-pen" => json!({
            "cmd": command,
            "value": one(&["on", "off"])? == "on",
            "app_id": app,
        }),
        "set-pen-boost" => json!({
            "cmd": command,
            "value": one(&["on", "off"])? == "on",
        }),
        "set-app-size" => match free.as_slice() {
            [id, percent] => {
                let p: u32 = percent
                    .parse()
                    .ok()
                    .filter(|p| (50..=300).contains(p))
                    .ok_or_else(|| {
                        Exit::Usage(tr!(text, "ctl-bad-arguments", command = command))
                    })?;
                json!({"cmd": command, "app_id": id, "scale": f64::from(p) / 100.0})
            }
            _ => {
                return Err(Exit::Usage(tr!(
                    text,
                    "ctl-bad-arguments",
                    command = command
                )));
            }
        },
        "set-tone" => json!({
            "cmd": command,
            "value": one(&["natural", "vivid", "gray"])?,
            "strength": strength,
            "contrast": contrast,
            "app_id": app,
        }),
        "focus" | "close" => {
            let target = match free.as_slice() {
                [] => None,
                [a] => Some((*a).to_owned()),
                _ => {
                    return Err(Exit::Usage(tr!(
                        text,
                        "ctl-bad-arguments",
                        command = command
                    )));
                }
            };
            json!({"cmd": command, "app_id": target})
        }
        "reading" => {
            let file = PathBuf::from(one(&[])?);
            // The shell finds the book by its full path.
            let file = std::path::absolute(&file).unwrap_or(file);
            json!({"cmd": command, "path": file})
        }
        "shot" => {
            let file = PathBuf::from(one(&[])?);
            // The compositor writes the file, so give it a full path.
            let file = std::path::absolute(&file).unwrap_or(file);
            json!({"cmd": command, "path": file, "what": what})
        }
        other => {
            return Err(Exit::Usage(tr!(
                text,
                "ctl-unknown-command",
                command = other
            )));
        }
    };
    Ok(Some(request))
}

fn error_message(text: &Text, code: &str) -> String {
    match code {
        "bad-json" | "not-an-object" | "too-long" => tr!(text, "ctl-error-bad-request"),
        "unknown-command" => tr!(text, "ctl-error-unknown-command"),
        "bad-value" => tr!(text, "ctl-error-bad-value"),
        "not-yet" => tr!(text, "ctl-error-not-yet"),
        "no-window" => tr!(text, "ctl-error-no-window"),
        "no-shell" => tr!(text, "ctl-error-no-shell"),
        "locked" => tr!(text, "ctl-error-locked"),
        _ => tr!(text, "ctl-error-failed"),
    }
}
