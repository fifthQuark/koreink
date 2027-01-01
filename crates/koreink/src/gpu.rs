// SPDX-License-Identifier: MIT OR Apache-2.0
//! Whether apps should draw with this device's GPU (D109), measured at each start by
//! `koreink-gpu-check`. That is a program of its own, so a GPU driver that crashes or hangs cannot
//! stop the session.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use crate::run::THREAD_STACK;

/// The environment variable that tells the shell what was found: `fast` or `slow`. Not set
/// without a GPU that works.
pub const FOUND: &str = "KOREINK_GPU";
/// The check may take this long from its start. It usually needs less than a second.
const LONGEST: Duration = Duration::from_secs(4);
/// A page drawn within this time holds up no e-ink screen, however fast the CPU is.
const SOON_ENOUGH: u64 = 33_000;
/// The longest answer read.
const MAX_ANSWER: u64 = 4096;

/// What the check found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gpu {
    /// Apps draw with it unless they are told not to.
    Fast,
    /// It works, but the CPU is quicker: only apps that are told to use it.
    Slow,
    /// Missing, not working, or drawing wrong pictures: no app gets to use it.
    Unusable,
}

impl Gpu {
    /// The value of [`FOUND`].
    pub fn word(self) -> Option<&'static str> {
        match self {
            Gpu::Fast => Some("fast"),
            Gpu::Slow => Some("slow"),
            Gpu::Unusable => None,
        }
    }
}

/// Judge the check's answer. The CPU's time is a lower limit: the check only puts ready pictures
/// in place with it, while apps also have to draw their letters and lines, which takes them
/// several times longer. So the GPU may take twice as long before it counts as slower.
pub fn judge(answer: &str) -> Gpu {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(answer) else {
        return Gpu::Unusable;
    };
    let number = |k: &str| v.get(k).and_then(serde_json::Value::as_u64);
    let (Some(gpu), Some(cpu)) = (number("gpu_us"), number("cpu_us")) else {
        return Gpu::Unusable;
    };
    let name = v.get("name").and_then(serde_json::Value::as_str);
    let name = name.unwrap_or_default().to_lowercase();
    // Mesa's and Google's drivers that only pretend to be a GPU.
    let pretends = ["llvmpipe", "softpipe", "swrast", "swiftshader"] // text-check: not for people
        .iter()
        .any(|n| name.contains(n));
    if pretends || v.get("same").and_then(serde_json::Value::as_bool) != Some(true) {
        Gpu::Unusable
    } else if gpu <= SOON_ENOUGH || gpu <= cpu.saturating_mul(2) {
        Gpu::Fast
    } else {
        Gpu::Slow
    }
}

/// The check, running beside the rest of the start.
#[derive(Debug)]
pub struct Check {
    answer: Receiver<Option<String>>,
    until: Instant,
}

/// Where the check program is: beside this one while developing, else where packages put it.
fn program() -> PathBuf {
    let name = "koreink-gpu-check";
    std::env::current_exe()
        .ok()
        .map(|p| p.with_file_name(name))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("/usr/libexec/koreink").join(name)) // text-check: not for people (a path)
}

/// Start checking the GPU with pages of `size` pixels.
pub fn check(size: (usize, usize)) -> Check {
    let mut command = Command::new(program());
    command.arg(format!("{}x{}", size.0, size.1)); // text-check: not for people
    check_with(command, LONGEST)
}

/// [`check`] with any program and time limit.
pub fn check_with(mut command: Command, longest: Duration) -> Check {
    let (send, answer) = channel();
    let until = Instant::now() + longest;
    // Waits for the program and is then gone. If the driver hangs so hard that the program
    // cannot be ended, only these two stay behind.
    let _ = std::thread::Builder::new()
        .name("gpu-check".into())
        .stack_size(THREAD_STACK)
        .spawn(move || {
            let child = command.stdin(Stdio::null()).stdout(Stdio::piped()).spawn();
            let Ok(mut child) = child else {
                return;
            };
            let pipe = child.stdout.take();
            let reader = std::thread::Builder::new().stack_size(THREAD_STACK);
            let (done, finished) = channel();
            let _ = reader.spawn(move || {
                let mut text = String::new();
                let ok = pipe.is_some_and(|p| p.take(MAX_ANSWER).read_to_string(&mut text).is_ok());
                let _ = done.send(ok.then_some(text));
            });
            let text = finished
                .recv_timeout(until.saturating_duration_since(Instant::now()))
                .ok()
                .flatten();
            if text.is_none() {
                let _ = child.kill();
            }
            let _ = send.send(text);
            let _ = child.wait();
        });
    Check { answer, until }
}

impl Check {
    /// What was found, and the check's own words for the log. Waits for the check to end, but
    /// not past its time limit.
    pub fn result(self) -> (Gpu, String) {
        let left = self.until.saturating_duration_since(Instant::now());
        // A little more, so that the thread above gives up first.
        let answer = self.answer.recv_timeout(left + Duration::from_millis(200));
        let answer = answer.ok().flatten().unwrap_or_default();
        (judge(&answer), answer.trim().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(gpu: u64, cpu: u64) -> Gpu {
        judge(&format!(
            r#"{{"name":"FD619","gpu_us":{gpu},"cpu_us":{cpu},"same":true}}"#
        ))
    }

    #[test]
    fn a_quick_gpu_is_worth_it_and_a_slow_one_is_not() {
        assert_eq!(page(8_000, 20_000), Gpu::Fast);
        // Slower than the CPU, but nobody can see that on e-ink.
        assert_eq!(page(30_000, 5_000), Gpu::Fast);
        assert_eq!(page(70_000, 40_000), Gpu::Fast);
        assert_eq!(page(90_000, 40_000), Gpu::Slow);
        assert_eq!(page(u64::MAX, u64::MAX / 2 + 9), Gpu::Fast);
    }

    #[test]
    fn a_gpu_that_does_not_work_is_never_used() {
        for answer in [
            "",
            "what",
            "[]",
            r#"{"gpu_us":1,"same":true}"#,
            r#"{"name":"FD619","gpu_us":1,"cpu_us":9}"#,
            r#"{"name":"FD619","gpu_us":1,"cpu_us":9,"same":false}"#,
            r#"{"name":"llvmpipe (LLVM 21, 128 bits)","gpu_us":1,"cpu_us":9,"same":true}"#,
        ] {
            assert_eq!(judge(answer), Gpu::Unusable, "{answer}");
        }
    }

    #[test]
    fn a_check_that_hangs_or_fails_is_given_up() {
        let start = Instant::now();
        let mut hangs = Command::new("sleep");
        hangs.arg("20");
        let check = check_with(hangs, Duration::from_millis(100));
        assert_eq!(check.result(), (Gpu::Unusable, String::new()));
        assert!(start.elapsed() < Duration::from_secs(3));
        for missing in ["false", "/nonexistent/koreink-gpu-check"] {
            let check = check_with(Command::new(missing), Duration::from_secs(5));
            assert_eq!(check.result().0, Gpu::Unusable);
        }
        assert!(start.elapsed() < Duration::from_secs(3));
        let mut says = Command::new("echo");
        says.arg(r#"{"name":"FD619","gpu_us":5,"cpu_us":9,"same":true}"#);
        assert_eq!(
            check_with(says, Duration::from_secs(5)).result().0,
            Gpu::Fast
        );
    }
}
