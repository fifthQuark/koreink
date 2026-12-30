// SPDX-License-Identifier: MIT OR Apache-2.0
//! Talking to greetd, the login service that starts the greeter (docs/18, "Starting and signing
//! in"). greetd gives the greeter a socket in `GREETD_SOCK`; each message is JSON after its
//! length, four bytes in the machine's own byte order. The greeter asks greetd to sign a person
//! in; greetd runs PAM (`koreink-greeter`) and starts the session once the greeter has quit.
//!
//! What a person types goes to greetd and nowhere else, and is overwritten once sent.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The longest message read from greetd. Its messages are a few hundred bytes.
const MAX_MESSAGE: usize = 64 * 1024;
/// How long greetd may take to answer: PAM waits after a wrong try.
const WAIT: Duration = Duration::from_secs(30);
/// Prompts answered for one sign-in before giving up, so a strange PAM file cannot loop.
const MAX_STEPS: usize = 8;

/// The session greetd starts for the person: Kore Ink, the same as from any login manager.
pub const SESSION: &str = "koreink-session"; // text-check: not for people (a program)

/// greetd's socket, when the shell runs as its greeter.
pub fn socket() -> Option<PathBuf> {
    std::env::var_os("GREETD_SOCK")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

/// What greetd says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Response {
    /// Done: signed in, or the session will start.
    Success,
    /// It did not work. `auth` is true when PAM said no, such as for a wrong PIN.
    Error {
        /// PAM refused what was typed.
        auth: bool,
        /// greetd's own description, for the log.
        description: String,
    },
    /// PAM asks something.
    Ask {
        /// What kind of answer.
        kind: AskKind,
        /// PAM's words, such as "Password: ".
        message: String,
    },
}

/// What PAM asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskKind {
    /// Something shown while typed.
    Visible,
    /// A PIN or password.
    Secret,
    /// Words to show; no answer.
    Info,
    /// An error to show; no answer.
    Error,
}

/// How signing in went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The session will start once the greeter quits.
    Started,
    /// The person must type a PIN or password first.
    NeedsSecret,
    /// What was typed is not right.
    Wrong,
    /// Something else went wrong, with greetd's or PAM's words for the log.
    Failed(String),
}

/// A request, as greetd reads it.
fn request(kind: &str, fields: serde_json::Value) -> Vec<u8> {
    let mut v = fields;
    v["type"] = serde_json::Value::from(kind);
    let body = serde_json::to_vec(&v).unwrap_or_default();
    let len = u32::try_from(body.len()).unwrap_or(0);
    let mut out = len.to_ne_bytes().to_vec();
    out.extend_from_slice(&body);
    out
}

/// greetd's answer, from its JSON.
fn response(body: &[u8]) -> Option<Response> {
    let v: serde_json::Value = serde_json::from_slice(body).ok()?;
    match v.get("type")?.as_str()? {
        "success" => Some(Response::Success),
        "error" => Some(Response::Error {
            auth: v.get("error_type").and_then(|e| e.as_str()) == Some("auth_error"),
            description: v
                .get("description")
                .and_then(|d| d.as_str())
                .unwrap_or_default()
                .to_owned(),
        }),
        "auth_message" => {
            let kind = match v.get("auth_message_type")?.as_str()? {
                "visible" => AskKind::Visible,
                "secret" => AskKind::Secret,
                "info" => AskKind::Info,
                "error" => AskKind::Error,
                _ => return None,
            };
            Some(Response::Ask {
                kind,
                message: v
                    .get("auth_message")
                    .and_then(|m| m.as_str())
                    .unwrap_or_default()
                    .to_owned(),
            })
        }
        _ => None,
    }
}

/// Send `message`, overwrite it, and read greetd's answer.
fn ask(stream: &mut UnixStream, mut message: Vec<u8>) -> std::io::Result<Response> {
    let sent = stream.write_all(&message);
    message.fill(0);
    sent?;
    let mut len = [0u8; 4];
    stream.read_exact(&mut len)?;
    let len = usize::try_from(u32::from_ne_bytes(len)).unwrap_or(usize::MAX);
    if len > MAX_MESSAGE {
        return Err(std::io::Error::other("greetd's answer is too long")); // text-check: not for people (log)
    }
    let mut body = vec![0u8; len];
    stream.read_exact(&mut body)?;
    response(&body).ok_or_else(|| std::io::Error::other("greetd's answer is not understood")) // text-check: not for people (log)
}

/// Sign `user` in through greetd's socket at `sock`, answering PAM's question with `secret`,
/// then ask for the Kore Ink session. With no `secret`, a person who needs one is told so and
/// the attempt is cancelled; a member of `koreink-nopass` is let in without one.
pub fn sign_in(sock: &Path, user: &str, secret: Option<&str>) -> Outcome {
    match sign_in_inner(sock, user, secret) {
        Ok(o) => o,
        Err(e) => Outcome::Failed(e.to_string()),
    }
}

fn sign_in_inner(sock: &Path, user: &str, secret: Option<&str>) -> std::io::Result<Outcome> {
    let mut s = UnixStream::connect(sock)?;
    s.set_read_timeout(Some(WAIT))?;
    s.set_write_timeout(Some(WAIT))?;
    let mut answer = ask(
        &mut s,
        request("create_session", serde_json::json!({ "username": user })),
    )?;
    let mut secret = secret;
    for _ in 0..MAX_STEPS {
        match answer {
            Response::Success => {
                let started = ask(
                    &mut s,
                    request(
                        "start_session",
                        serde_json::json!({ "cmd": [SESSION], "env": [] }),
                    ),
                )?;
                return Ok(match started {
                    Response::Success => Outcome::Started,
                    Response::Error { description, .. } => {
                        cancel(&mut s);
                        Outcome::Failed(description)
                    }
                    Response::Ask { .. } => {
                        cancel(&mut s);
                        Outcome::Failed(String::new())
                    }
                });
            }
            Response::Error { auth, description } => {
                cancel(&mut s);
                return Ok(if auth {
                    Outcome::Wrong
                } else {
                    Outcome::Failed(description)
                });
            }
            Response::Ask {
                kind: AskKind::Secret | AskKind::Visible,
                ..
            } => {
                // Only one answer is typed: a second question, such as a new password, is
                // not something the greeter can ask.
                let Some(typed) = secret.take() else {
                    cancel(&mut s);
                    return Ok(Outcome::NeedsSecret);
                };
                answer = ask(
                    &mut s,
                    request(
                        "post_auth_message_response",
                        serde_json::json!({ "response": typed }),
                    ),
                )?;
            }
            Response::Ask { .. } => {
                answer = ask(
                    &mut s,
                    request(
                        "post_auth_message_response",
                        serde_json::json!({ "response": null }),
                    ),
                )?;
            }
        }
    }
    cancel(&mut s);
    Ok(Outcome::Failed(String::new()))
}

/// Stop the attempt, so the next one starts afresh.
fn cancel(s: &mut UnixStream) {
    let _ = ask(s, request("cancel_session", serde_json::json!({})));
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;
    use std::os::unix::net::UnixListener;

    fn write_response(s: &mut UnixStream, v: serde_json::Value) {
        let body = serde_json::to_vec(&v).unwrap();
        s.write_all(&(body.len() as u32).to_ne_bytes()).unwrap();
        s.write_all(&body).unwrap();
    }

    /// A pretend greetd: one person, `ari`, with the PIN 2580; `noa` is in koreink-nopass.
    fn fake_greetd(name: &str) -> (PathBuf, std::thread::JoinHandle<Vec<String>>) {
        let dir =
            std::env::temp_dir().join(format!("koreink-greetd-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sock");
        let listener = UnixListener::bind(&path).unwrap();
        let handle = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut seen = Vec::new();
            let mut user = String::new();
            loop {
                let mut len = [0u8; 4];
                if s.read_exact(&mut len).is_err() {
                    break;
                }
                let mut body = vec![0u8; u32::from_ne_bytes(len) as usize];
                s.read_exact(&mut body).unwrap();
                let r: serde_json::Value = serde_json::from_slice(&body).unwrap();
                let kind = r["type"].as_str().unwrap().to_owned();
                seen.push(kind.clone());
                let reply = match kind.as_str() {
                    "create_session" => {
                        user = r["username"].as_str().unwrap().to_owned();
                        if user == "noa" {
                            serde_json::json!({"type": "success"})
                        } else {
                            serde_json::json!({"type": "auth_message",
                                "auth_message_type": "secret", "auth_message": "Password: "})
                        }
                    }
                    "post_auth_message_response" => {
                        if user == "ari" && r["response"] == "2580" {
                            serde_json::json!({"type": "success"})
                        } else {
                            serde_json::json!({"type": "error", "error_type": "auth_error",
                                "description": "pam_authenticate"})
                        }
                    }
                    "start_session" => {
                        assert_eq!(r["cmd"][0], SESSION);
                        serde_json::json!({"type": "success"})
                    }
                    _ => serde_json::json!({"type": "success"}),
                };
                write_response(&mut s, reply);
            }
            seen
        });
        (path, handle)
    }

    #[test]
    fn a_right_pin_starts_the_session() {
        let (sock, h) = fake_greetd("right");
        assert_eq!(sign_in(&sock, "ari", Some("2580")), Outcome::Started);
        let seen = h.join().unwrap();
        assert_eq!(
            seen,
            [
                "create_session",
                "post_auth_message_response",
                "start_session"
            ]
        );
    }

    #[test]
    fn a_wrong_pin_is_wrong_and_cancelled() {
        let (sock, h) = fake_greetd("wrong");
        assert_eq!(sign_in(&sock, "ari", Some("1111")), Outcome::Wrong);
        assert_eq!(h.join().unwrap().last().unwrap(), "cancel_session");
    }

    #[test]
    fn without_a_pin_the_pad_is_needed() {
        let (sock, h) = fake_greetd("needs");
        assert_eq!(sign_in(&sock, "ari", None), Outcome::NeedsSecret);
        assert_eq!(h.join().unwrap(), ["create_session", "cancel_session"]);
    }

    #[test]
    fn one_tap_for_reading_mode() {
        let (sock, h) = fake_greetd("nopass");
        assert_eq!(sign_in(&sock, "noa", None), Outcome::Started);
        assert_eq!(h.join().unwrap(), ["create_session", "start_session"]);
    }

    #[test]
    fn answers_are_read() {
        assert_eq!(
            response(br#"{"type":"auth_message","auth_message_type":"info","auth_message":"Hi"}"#),
            Some(Response::Ask {
                kind: AskKind::Info,
                message: "Hi".into()
            })
        );
        assert_eq!(response(br#"{"type":"nonsense"}"#), None);
        let r = request("cancel_session", serde_json::json!({}));
        let len = u32::from_ne_bytes(r[..4].try_into().unwrap()) as usize;
        assert_eq!(len, r.len() - 4);
    }

    #[test]
    fn no_service_is_a_failure() {
        let missing = std::env::temp_dir().join("koreink-no-greetd-here");
        assert!(matches!(sign_in(&missing, "ari", None), Outcome::Failed(_)));
    }
}
