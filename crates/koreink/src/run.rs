// SPDX-License-Identifier: MIT OR Apache-2.0
//! The event loop: Wayland clients, the control socket, table builds, and redraws on time.
//!
//! Tests drive [`Compositor::dispatch`] themselves with a manual clock, so they can check what is
//! committed over a minute without waiting a minute.

use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

use smithay::reexports::calloop::channel::{Event as ChannelEvent, Sender, channel};
use smithay::reexports::calloop::generic::Generic;
use smithay::reexports::calloop::{EventLoop, Interest, LoopHandle, Mode as LoopMode, PostAction};
use smithay::reexports::wayland_server::Display;
use smithay::wayland::socket::ListeningSocketSource;

use inkmap::{Lut, Panel, Tone};

use crate::present::Presenter;
use crate::screen::Screen;
use crate::state::{Koreink, StateError, client_data};

/// Stack size for helper threads, set explicitly because musl's default is small (docs/09).
pub const THREAD_STACK: usize = 4 << 20;

/// Where time comes from.
#[derive(Debug, Clone, Copy)]
pub enum Clock {
    /// Real time since this instant.
    Real(Instant),
    /// Time set by a test.
    Manual(Duration),
}

/// Why the compositor could not start.
#[derive(Debug)]
pub enum StartError {
    /// The event loop or Wayland display could not be created.
    Io(std::io::Error),
    /// Creating the state failed.
    State(StateError),
    /// The Wayland socket could not be bound.
    Socket(String),
}

impl From<std::io::Error> for StartError {
    fn from(e: std::io::Error) -> Self {
        StartError::Io(e)
    }
}

/// A running compositor: display, event loop and state.
#[derive(Debug)]
pub struct Compositor {
    /// The Wayland display.
    pub display: Display<Koreink>,
    event_loop: EventLoop<'static, Koreink>,
    /// The state.
    pub state: Koreink,
    tables: Sender<Lut>,
    panel: Panel,
}

impl Compositor {
    /// A compositor for `panel` on an output `w` by `h`, starting with table `lut`.
    pub fn new(
        panel: Panel,
        lut: Lut,
        size: (usize, usize),
        presenter: Box<dyn Presenter>,
        simulate: bool,
        clock: Clock,
    ) -> Result<Compositor, StartError> {
        let event_loop = EventLoop::<Koreink>::try_new()
            .map_err(|e| StartError::Io(std::io::Error::other(e.to_string())))?;
        let mut display = Display::<Koreink>::new()
            .map_err(|e| StartError::Io(std::io::Error::other(e.to_string())))?;
        let tone = lut.tone();
        let screen = Screen::new(panel.clone(), lut, size.0, size.1);
        let mut state = Koreink::new(&display.handle(), screen, presenter, simulate, clock)
            .map_err(StartError::State)?;
        state.settings.tone = tone;

        // Wake the loop when clients send requests; they are read after each dispatch.
        let poll_fd = display.backend().poll_fd().try_clone_to_owned()?;
        let handle = event_loop.handle();
        handle
            .insert_source(
                Generic::new(poll_fd, Interest::READ, LoopMode::Level),
                |_, _, _| Ok(PostAction::Continue),
            )
            .map_err(|e| StartError::Io(std::io::Error::other(e.to_string())))?;

        let (tables, receiver) = channel::<Lut>();
        handle
            .insert_source(receiver, |event, _, state| {
                if let ChannelEvent::Msg(lut) = event {
                    state.table_ready(lut);
                }
            })
            .map_err(|e| StartError::Io(std::io::Error::other(e.to_string())))?;

        crate::lock::listen(&handle, &mut state)?;

        Ok(Compositor {
            display,
            event_loop,
            state,
            tables,
            panel,
        })
    }

    /// The loop handle, to add sources.
    pub fn handle(&self) -> LoopHandle<'static, Koreink> {
        self.event_loop.handle()
    }

    /// Listen for Wayland clients on `name` in `XDG_RUNTIME_DIR`, or on a free `wayland-N`.
    /// Returns the socket name for `WAYLAND_DISPLAY`.
    pub fn listen_wayland(&mut self, name: Option<&str>) -> Result<String, StartError> {
        let source = match name {
            Some(n) => ListeningSocketSource::with_name(n),
            None => ListeningSocketSource::new_auto(),
        }
        .map_err(|e| StartError::Socket(e.to_string()))?;
        let socket = source.socket_name().to_string_lossy().into_owned();
        self.handle()
            .insert_source(source, |stream, _, state| {
                let _ = state.dh.insert_client(stream, client_data());
            })
            .map_err(|e| StartError::Socket(e.to_string()))?;
        Ok(socket)
    }

    /// Let apps hand over windows drawn by the GPU whose render node has device number `device`.
    pub fn accept_gpu_windows(&mut self, device: u64) -> std::io::Result<()> {
        let handle = self.handle();
        self.state.accept_gpu_windows(device, handle)
    }

    /// Accept refresh adapters and restarted bridges on `listener` (docs/03).
    pub fn listen_refresh(
        &mut self,
        listener: std::os::unix::net::UnixListener,
    ) -> std::io::Result<()> {
        listener.set_nonblocking(true)?;
        self.handle()
            .insert_source(
                Generic::new(listener, Interest::READ, LoopMode::Level),
                |_, listener, state| {
                    while let Some(link) = crate::refresh::accept(listener) {
                        state.adapter_connected(link);
                    }
                    Ok(PostAction::Continue)
                },
            )
            .map(|_| ())
            .map_err(|e| std::io::Error::other(e.to_string()))
    }

    /// Start `program` and start it again whenever it ends (docs/01, "Failure behavior").
    pub fn keep(
        &mut self,
        program: crate::keep::Program,
        backoff: crate::keep::Backoff,
        log: impl Fn(&crate::keep::Program, &crate::keep::Event) + 'static,
    ) -> std::io::Result<()> {
        crate::keep::keep(&self.handle(), program, backoff, log)
    }

    /// Serve the control socket at `path`.
    pub fn listen_control(&mut self, path: &Path) -> std::io::Result<()> {
        let handle = self.handle();
        crate::control::listen(&handle, &mut self.state, path)
    }

    /// Add a client connected through `stream`, as tests do.
    pub fn insert_client(&mut self, stream: UnixStream) -> std::io::Result<()> {
        self.display
            .handle()
            .insert_client(stream, client_data())
            .map(|_| ())
    }

    /// The display, to connect trusted clients (docs/18).
    pub fn display_handle(&self) -> smithay::reexports::wayland_server::DisplayHandle {
        self.display.handle()
    }

    /// Lock to Reading mode now, as a session that started without a PIN must (docs/18).
    pub fn lock(&mut self) {
        self.state.lock();
    }

    /// Never take the lock for the start of a session: for checks and a nested window (D145).
    pub fn skip_start_lock(&mut self) {
        self.state.lock.start_asked = true;
    }

    /// Environment for the trusted programs the shell asks the compositor to start.
    pub fn set_program_env(&mut self, env: Vec<(String, String)>) {
        self.state.lock.env = env;
    }

    /// The program that checks a PIN or password, in place of `koreink-auth`.
    pub fn set_checker(&mut self, checker: std::path::PathBuf) {
        self.state.lock.checker = checker;
    }

    /// Time since the start.
    pub fn now(&self) -> Duration {
        self.state.now()
    }

    /// Set the manual clock. Ignored for a real clock.
    pub fn set_time(&mut self, t: Duration) {
        if let Clock::Manual(_) = self.state.clock {
            self.state.clock = Clock::Manual(t);
        }
    }

    /// Wait for events up to `max_wait` (or until a redraw is due), handle them, and redraw if it
    /// is time.
    pub fn dispatch(&mut self, max_wait: Option<Duration>) -> std::io::Result<()> {
        let now = self.now();
        let wait = match (self.state.next_wake(now), max_wait) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        self.event_loop
            .dispatch(wait, &mut self.state)
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        self.display.dispatch_clients(&mut self.state)?;
        self.state.tick(self.now());
        if let Some(tone) = self.state.table_wanted.take() {
            self.build_table(tone);
        }
        crate::control::after_dispatch(&self.event_loop.handle(), &mut self.state);
        self.display.flush_clients()?;
        Ok(())
    }

    fn build_table(&self, tone: Tone) {
        let panel = self.panel.clone();
        let tables = self.tables.clone();
        let _ = std::thread::Builder::new()
            .name("koreink-table".into())
            .stack_size(THREAD_STACK)
            .spawn(move || {
                let _ = tables.send(crate::tables::table(&panel, &tone));
            });
    }

    /// Run until stopped.
    pub fn run(&mut self) -> std::io::Result<()> {
        while !self.state.stop {
            self.dispatch(None)?;
        }
        Ok(())
    }
}
