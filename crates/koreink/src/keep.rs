// SPDX-License-Identifier: MIT OR Apache-2.0
//! Programs the compositor starts and keeps running, such as the shell (docs/01, "Failure
//! behavior"): when one ends, it is started again, waiting longer after each quick failure. No
//! service manager is needed.
//!
//! A helper thread waits for each run to end, so nothing polls (docs/08).

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use smithay::reexports::calloop::LoopHandle;
use smithay::reexports::calloop::channel::{Event as ChannelEvent, Sender, channel};
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};

use crate::run::THREAD_STACK;
use crate::state::Koreink;

/// A program to keep running.
#[derive(Debug, Clone)]
pub struct Program {
    /// The program, found on `PATH` if it has no slash.
    pub program: PathBuf,
    /// Its arguments.
    pub args: Vec<String>,
    /// Extra environment, such as `WAYLAND_DISPLAY`.
    pub env: Vec<(String, String)>,
    /// Started as a trusted client of this display (docs/18): the shell is shown in Reading
    /// mode because the compositor connected it itself.
    pub trusted: Option<(
        smithay::reexports::wayland_server::DisplayHandle,
        crate::lock::Trust,
    )>,
    /// More environment once it has stopped [`SAFE_AFTER`] times in a row soon after starting:
    /// the shell's safe start (`docs/23`).
    pub safe_env: Vec<(String, String)>,
}

/// Quick failures in a row after which a program starts with its `safe_env` (`docs/23`).
pub const SAFE_AFTER: u32 = 3;

impl PartialEq for Program {
    fn eq(&self, other: &Self) -> bool {
        self.program == other.program
            && self.args == other.args
            && self.env == other.env
            && self.safe_env == other.safe_env
            && self.trusted.as_ref().map(|t| t.1) == other.trusted.as_ref().map(|t| t.1)
    }
}

impl Eq for Program {}

/// How long to wait before starting a program again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Backoff {
    /// The wait after the first quick failure.
    pub first: Duration,
    /// The longest wait.
    pub most: Duration,
    /// A run at least this long counts as working, and the waits start again from `first`.
    pub steady: Duration,
}

impl Default for Backoff {
    fn default() -> Self {
        Backoff {
            first: Duration::from_secs(1),
            most: Duration::from_secs(60),
            steady: Duration::from_secs(60),
        }
    }
}

impl Backoff {
    /// The wait before the next start, after `fails` quick failures in a row (1 or more).
    pub fn wait(&self, fails: u32) -> Duration {
        let doublings = fails.saturating_sub(1).min(16);
        self.first
            .saturating_mul(1 << doublings)
            .min(self.most)
            .max(self.first)
    }
}

/// What happened to a kept program, for the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// It started.
    Started,
    /// It ended after running for `ran`, and starts again in `wait`.
    Ended {
        /// How long it ran.
        ran: Duration,
        /// How long until the next start.
        wait: Duration,
    },
    /// It could not be started; the next try is in `wait`.
    CannotStart {
        /// What went wrong, in English, for the log.
        reason: String,
        /// How long until the next try.
        wait: Duration,
    },
}

/// Where a kept program's events go.
type Log = Rc<dyn Fn(&Program, &Event)>;

#[derive(Debug)]
struct Kept {
    program: Program,
    backoff: Backoff,
    fails: u32,
    ended: Sender<Duration>,
}

/// Start `program` now and start it again whenever it ends. `log` hears what happens.
pub fn keep(
    handle: &LoopHandle<'static, Koreink>,
    program: Program,
    backoff: Backoff,
    log: impl Fn(&Program, &Event) + 'static,
) -> std::io::Result<()> {
    let (ended, receiver) = channel::<Duration>();
    let kept = Rc::new(RefCell::new(Kept {
        program,
        backoff,
        fails: 0,
        ended,
    }));
    let log: Log = Rc::new(log);
    let restart_handle = handle.clone();
    let k = kept.clone();
    let l = log.clone();
    handle
        .insert_source(receiver, move |event, _, _| {
            if let ChannelEvent::Msg(ran) = event {
                let wait = {
                    let mut kept = k.borrow_mut();
                    kept.fails = if ran >= kept.backoff.steady {
                        1
                    } else {
                        kept.fails.saturating_add(1)
                    };
                    kept.backoff.wait(kept.fails)
                };
                l(&k.borrow().program, &Event::Ended { ran, wait });
                later(&restart_handle, &k, &l, wait);
            }
        })
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    start(handle, &kept, &log);
    Ok(())
}

/// Start the program, or schedule another try if it cannot start.
fn start(handle: &LoopHandle<'static, Koreink>, kept: &Rc<RefCell<Kept>>, log: &Log) {
    let (mut program, ended) = {
        let k = kept.borrow();
        (k.program.clone(), k.ended.clone())
    };
    if kept.borrow().fails >= SAFE_AFTER {
        let extra = program.safe_env.clone();
        program.env.extend(extra);
    }
    let started = Instant::now();
    let child = match &program.trusted {
        Some((dh, trust)) => crate::lock::connect_trusted(dh, *trust).and_then(|socket| {
            crate::lock::spawn_with_socket(&program.program, &program.args, &program.env, &socket)
        }),
        None => {
            let mut cmd = std::process::Command::new(&program.program);
            cmd.args(&program.args);
            for (k, v) in &program.env {
                cmd.env(k, v);
            }
            cmd.spawn()
        }
    };
    let spawned = child.and_then(|mut child| {
        std::thread::Builder::new()
            .name("koreink-keep".into())
            .stack_size(THREAD_STACK)
            .spawn(move || {
                let _ = child.wait();
                let _ = ended.send(started.elapsed());
            })
            .map(|_| ())
    });
    match spawned {
        Ok(()) => log(&program, &Event::Started),
        Err(e) => {
            let wait = {
                let mut k = kept.borrow_mut();
                k.fails = k.fails.saturating_add(1);
                k.backoff.wait(k.fails)
            };
            log(
                &program,
                &Event::CannotStart {
                    reason: e.to_string(),
                    wait,
                },
            );
            later(handle, kept, log, wait);
        }
    }
}

fn later(
    handle: &LoopHandle<'static, Koreink>,
    kept: &Rc<RefCell<Kept>>,
    log: &Log,
    wait: Duration,
) {
    let h = handle.clone();
    let k = kept.clone();
    let l = log.clone();
    let _ = handle.insert_source(Timer::from_duration(wait), move |_, _, _| {
        start(&h, &k, &l);
        TimeoutAction::Drop
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_double_up_to_the_most() {
        let b = Backoff::default();
        let secs: Vec<u64> = (1..=9).map(|f| b.wait(f).as_secs()).collect();
        assert_eq!(secs, vec![1, 2, 4, 8, 16, 32, 60, 60, 60]);
        assert_eq!(b.wait(0), Duration::from_secs(1));
        assert_eq!(b.wait(u32::MAX), Duration::from_secs(60));
    }
}
