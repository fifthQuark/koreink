// SPDX-License-Identifier: MIT OR Apache-2.0
//! Running a plugin (docs/12 and docs/13): start, `hello`, requests with progress, timeout,
//! cancel, line limits, bubblewrap, and stopping.
//!
//! One plugin process is driven from one thread at a time. A helper thread reads its output and
//! hands each line over a channel, so waiting for an answer never polls. The host stops a plugin
//! that has been idle for [`IDLE`].

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::manifest::Manifest;
use crate::protocol::{self, Hello, HelloReply, Incoming, MAX_LINE, PluginError};

/// How long a plugin may take to answer its hello.
const STARTING: Duration = Duration::from_secs(10);

/// A request with no message for this long is stuck (docs/13, "Limits").
pub const STUCK: Duration = Duration::from_secs(30);
/// A plugin unused for this long is stopped.
pub const IDLE: Duration = Duration::from_secs(60);
/// Stack size for helper threads, set because musl's default is small (docs/09).
const THREAD_STACK: usize = 256 * 1024;

/// How a plugin is fenced in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sandbox {
    /// Through bubblewrap at this path: the plugin sees the system read-only, its own program
    /// folder and the three folders it was given, and nothing of the person's files.
    Bubblewrap(PathBuf),
    /// Run as is. The host tells the person that the plugin can read their files (docs/12).
    None,
}

impl Sandbox {
    /// Bubblewrap when `bwrap` is installed, else none.
    pub fn detect() -> Sandbox {
        for dir in ["/usr/bin", "/bin", "/usr/local/bin"] {
            let p = Path::new(dir).join("bwrap");
            if p.is_file() {
                return Sandbox::Bubblewrap(p);
            }
        }
        Sandbox::None
    }
}

/// Folders given to a plugin. Each must exist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dirs {
    /// Settings and secrets, mode 0700.
    pub data: PathBuf,
    /// Cache.
    pub cache: PathBuf,
    /// Where it writes files for `content` and `cover`.
    pub download: PathBuf,
}

/// Why a call did not give an answer.
#[derive(Debug)]
pub enum RunError {
    /// The program could not be started.
    CannotStart(std::io::Error),
    /// It ended or closed its output.
    Crashed,
    /// No message for [`STUCK`]; it has been stopped.
    Stuck,
    /// The host cancelled the request.
    Cancelled,
    /// It answered with an error.
    Plugin(PluginError),
    /// Its answer to `hello` was not usable.
    BadHello,
}

enum Line {
    Message(Incoming),
    Closed,
    Cancel(u64),
}

/// Cancels the request in progress from another thread.
#[derive(Debug, Clone)]
pub struct Canceller(Sender<Line>);

impl std::fmt::Debug for Line {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Line::Message(m) => write!(f, "{m:?}"),
            Line::Closed => f.write_str("Closed"), // text-check: not for people (debug output)
            Line::Cancel(id) => write!(f, "Cancel({id})"), // text-check: not for people (debug output)
        }
    }
}

impl Canceller {
    /// Stop request `id`, which [`Plugin::call`] reported through its `started` callback.
    pub fn cancel(&self, id: u64) {
        let _ = self.0.send(Line::Cancel(id));
    }
}

/// A running plugin.
#[derive(Debug)]
pub struct Plugin {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<Line>,
    sender: Sender<Line>,
    next_id: u64,
    last_used: Instant,
    stuck: Duration,
    /// What it said about itself.
    pub hello: HelloReply,
}

/// The first `name` in a folder on `PATH` that is a file.
fn on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .filter(|d| d.is_absolute())
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

/// Folders the sandbox shares with the plugin, read only.
const BOUND: &[&str] = &["/usr", "/etc", "/opt", "/lib", "/lib64", "/bin", "/sbin"];

/// Files a plugin needs to reach the network: names, hosts and certificates.
const NETWORK_FILES: &[&str] = &[
    "/etc/resolv.conf",
    "/etc/hosts",
    "/etc/nsswitch.conf",
    "/etc/gai.conf",
    "/etc/ssl/certs/ca-certificates.crt",
    "/etc/ssl/cert.pem",
    "/etc/pki/tls/certs/ca-bundle.crt",
];

/// Where links among `files` lead outside the `bound` folders, each step of a chain of links.
fn outside_targets(files: &[&str], bound: &[&str]) -> Vec<PathBuf> {
    let inside = |p: &Path| bound.iter().any(|b| p.starts_with(b));
    let mut out = Vec::new();
    for file in files {
        let mut at = PathBuf::from(file);
        for _ in 0..8 {
            let Ok(next) = std::fs::read_link(&at) else {
                break;
            };
            let next = plain(&match at.parent() {
                Some(dir) if next.is_relative() => dir.join(next),
                _ => next,
            });
            if !inside(&next) && !out.contains(&next) {
                out.push(next.clone());
            }
            at = next;
        }
    }
    out
}

/// `path` with `.` and `..` worked out by name, as a link's target is read.
fn plain(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// The command that runs `manifest`'s program from `folder` inside `sandbox`.
pub fn command(manifest: &Manifest, folder: &Path, dirs: &Dirs, sandbox: &Sandbox) -> Command {
    let program = if manifest.exec.contains('/') {
        folder.join(&manifest.exec)
    } else {
        // Found on the host's PATH now, so the same program runs inside the sandbox.
        on_path(&manifest.exec).unwrap_or_else(|| PathBuf::from(&manifest.exec))
    };
    let mut cmd = match sandbox {
        Sandbox::None => {
            let mut c = Command::new(&program);
            c.current_dir(folder);
            c
        }
        Sandbox::Bubblewrap(bwrap) => {
            let mut c = Command::new(bwrap);
            c.args(["--die-with-parent", "--new-session", "--unshare-all"]);
            // Network is the plugin's job; protocol 1 states it and does not enforce it (docs/12).
            c.arg("--share-net");
            for dir in ["/usr", "/etc", "/opt"] {
                c.args(["--ro-bind-try", dir, dir]);
            }
            // Distributions differ: some have /lib and /bin as folders, some as links into /usr.
            for dir in ["/lib", "/lib64", "/bin", "/sbin"] {
                c.args(["--ro-bind-try", dir, dir]);
            }
            // A file in /etc can be a link into /run, such as resolv.conf when NetworkManager or
            // resolvconf keeps it there; without its target the plugin cannot look up any name.
            for target in outside_targets(NETWORK_FILES, BOUND) {
                c.arg("--ro-bind-try").arg(&target).arg(&target);
            }
            c.args(["--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp"]);
            c.arg("--ro-bind").arg(folder).arg(folder);
            // Kore Ink's words, where `KOREINK_LOCALE_DIR` puts them outside `/usr`, as in the
            // simulator, so a plugin speaks the person's language there too.
            if let Some(dir) = std::env::var_os("KOREINK_LOCALE_DIR").map(PathBuf::from)
                && dir.is_absolute()
            {
                c.arg("--ro-bind-try").arg(&dir).arg(&dir);
            }
            // The program itself, when it lives outside the folders above.
            if program.is_absolute() {
                c.arg("--ro-bind-try").arg(&program).arg(&program);
            }
            for d in [&dirs.data, &dirs.cache, &dirs.download] {
                c.arg("--bind").arg(d).arg(d);
            }
            c.arg("--setenv").arg("HOME").arg(&dirs.data);
            c.arg("--chdir").arg(folder);
            c.arg("--").arg(&program);
            c
        }
    };
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("KOREINK_PLUGIN_DATA", &dirs.data)
        .env("KOREINK_PLUGIN_CACHE", &dirs.cache);
    cmd
}

impl Plugin {
    /// Start the plugin and say `hello`. Its standard error goes to `log`, one line at a time.
    ///
    /// Start it from a thread that lives as long as the plugin should: under bubblewrap the
    /// plugin ends when the thread that started it ends (`--die-with-parent`).
    ///
    /// Start it from a thread that lives as long as the plugin should: under bubblewrap the
    /// plugin ends when the thread that started it ends (`--die-with-parent`).
    pub fn start(
        mut cmd: Command,
        hello: &Hello,
        log: impl Fn(&str) + Send + 'static,
    ) -> Result<Plugin, RunError> {
        Plugin::start_with(&mut cmd, hello, log, STUCK)
    }

    /// [`Plugin::start`] with another stuck time, for tests.
    pub fn start_with(
        cmd: &mut Command,
        hello: &Hello,
        log: impl Fn(&str) + Send + 'static,
        stuck: Duration,
    ) -> Result<Plugin, RunError> {
        let mut child = cmd.spawn().map_err(RunError::CannotStart)?;
        let (Some(stdin), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(RunError::Crashed);
        };
        let (sender, lines) = channel();
        let to_host = sender.clone();
        let reader = std::thread::Builder::new()
            .name("koreink-plugin-out".into())
            .stack_size(THREAD_STACK)
            .spawn(move || read_lines(stdout, &to_host));
        let errors = std::thread::Builder::new()
            .name("koreink-plugin-err".into())
            .stack_size(THREAD_STACK)
            .spawn(move || {
                for line in BufReader::new(stderr.take(64 * 1024 * 1024)).lines() {
                    let Ok(line) = line else { break };
                    log(&line);
                }
            });
        if reader.is_err() || errors.is_err() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(RunError::Crashed);
        }
        let mut p = Plugin {
            child,
            stdin: Some(stdin),
            lines,
            sender,
            next_id: 1,
            last_used: Instant::now(),
            stuck,
            hello: HelloReply {
                name: None,
                version: None,
            },
        };
        // Starting a program can take a while on a slow device or a busy machine, so the hello
        // gets at least STARTING before the plugin counts as stuck.
        p.stuck = stuck.max(STARTING);
        let answer = p.call(protocol::hello(hello), |_, _| {}, |_| {});
        p.stuck = stuck;
        let answer = answer?;
        if !answer.is_object() {
            p.stop();
            return Err(RunError::BadHello);
        }
        p.hello = protocol::hello_reply(&answer);
        Ok(p)
    }

    /// Something that cancels requests from another thread.
    pub fn canceller(&self) -> Canceller {
        Canceller(self.sender.clone())
    }

    /// How long since the last request ended.
    pub fn idle_for(&self) -> Duration {
        self.last_used.elapsed()
    }

    /// Send `request` and wait for its answer. `progress` hears progress messages; `started`
    /// hears the request's id, for [`Canceller::cancel`].
    pub fn call(
        &mut self,
        request: Value,
        mut progress: impl FnMut(Option<&str>, Option<f64>),
        started: impl FnOnce(u64),
    ) -> Result<Value, RunError> {
        let id = self.next_id;
        self.next_id += 1;
        let mut obj = match request {
            Value::Object(m) => m,
            _ => serde_json::Map::new(),
        };
        obj.insert("id".into(), Value::from(id));
        let mut line = Value::Object(obj).to_string();
        line.push('\n');
        let Some(stdin) = self.stdin.as_mut() else {
            return Err(RunError::Crashed);
        };
        if stdin.write_all(line.as_bytes()).is_err() || stdin.flush().is_err() {
            return Err(RunError::Crashed);
        }
        started(id);
        let result = loop {
            match self.lines.recv_timeout(self.stuck) {
                Ok(Line::Message(Incoming::Progress { id: i, text, part })) if i == id => {
                    progress(text.as_deref(), part);
                }
                Ok(Line::Message(Incoming::Ok { id: i, value })) if i == id => break Ok(value),
                Ok(Line::Message(Incoming::Error { id: i, error })) if i == id => {
                    break Err(RunError::Plugin(error));
                }
                // A late answer to an earlier, cancelled request.
                Ok(Line::Message(_)) => {}
                Ok(Line::Cancel(i)) if i == id => {
                    let mut c = protocol::cancel(id);
                    if let Value::Object(m) = &mut c {
                        m.insert("id".into(), Value::from(self.next_id));
                        self.next_id += 1;
                    }
                    let mut line = c.to_string();
                    line.push('\n');
                    if let Some(stdin) = self.stdin.as_mut() {
                        let _ = stdin.write_all(line.as_bytes());
                        let _ = stdin.flush();
                    }
                    break Err(RunError::Cancelled);
                }
                Ok(Line::Cancel(_)) => {}
                Ok(Line::Closed) | Err(RecvTimeoutError::Disconnected) => {
                    break Err(RunError::Crashed);
                }
                Err(RecvTimeoutError::Timeout) => {
                    self.kill();
                    break Err(RunError::Stuck);
                }
            }
        };
        self.last_used = Instant::now();
        result
    }

    fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    /// Stop the plugin: close its input, wait briefly, then end it.
    pub fn stop(mut self) {
        drop(self.stdin.take());
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            match self.child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(_) => break,
            }
        }
        self.kill();
    }
}

impl Drop for Plugin {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            self.kill();
        }
    }
}

fn read_lines(stdout: impl Read, to_host: &Sender<Line>) {
    let mut reader = BufReader::new(stdout);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        // Read up to the limit, then skip the rest of an over-long line.
        let n = match (&mut reader)
            .take(MAX_LINE as u64 + 1)
            .read_until(b'\n', &mut buf)
        {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        if buf.last() != Some(&b'\n') && n > MAX_LINE {
            let mut skip = Vec::new();
            if reader.read_until(b'\n', &mut skip).is_err() {
                break;
            }
            continue;
        }
        let line = buf.strip_suffix(b"\n").unwrap_or(&buf);
        if let Some(m) = protocol::parse_line(line)
            && to_host.send(Line::Message(m)).is_err()
        {
            return;
        }
    }
    let _ = to_host.send(Line::Closed);
}

#[cfg(test)]
mod links {
    use super::*;

    #[test]
    fn a_link_out_of_the_shared_folders_is_followed_to_its_target() {
        let root = std::env::temp_dir().join(format!("koreink-links-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let etc = root.join("etc");
        let run = root.join("run/nm");
        std::fs::create_dir_all(&etc).unwrap();
        std::fs::create_dir_all(&run).unwrap();
        std::fs::write(run.join("resolv.conf"), "nameserver 192.0.2.1\n").unwrap();
        std::os::unix::fs::symlink("../run/nm/resolv.conf", etc.join("resolv.conf")).unwrap();
        std::fs::write(etc.join("hosts"), "").unwrap();
        std::os::unix::fs::symlink("hosts", etc.join("hosts.link")).unwrap();

        let files = [
            etc.join("resolv.conf"),
            etc.join("hosts"),
            etc.join("hosts.link"),
        ];
        let files: Vec<&str> = files.iter().map(|p| p.to_str().unwrap()).collect();
        let bound = [etc.to_str().unwrap()];
        let got = outside_targets(&files, &bound);
        assert_eq!(got, vec![run.join("resolv.conf")]);
        assert!(
            std::fs::read_to_string(&got[0])
                .unwrap()
                .contains("nameserver")
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
