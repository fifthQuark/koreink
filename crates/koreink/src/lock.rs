// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reading mode's lock (docs/18, "How it is enforced"). **The compositor holds the lock, not the
//! shell:** while locked, only windows and layer surfaces of programs the compositor started
//! itself are shown and get input: the shell, the built-in reader and the on-screen keyboard.
//! Everything else keeps running, hidden, and comes back as it was when the lock opens.
//!
//! A program is trusted because of how it connected, never because of its app id: the
//! compositor makes a socket pair, keeps one end as a client marked with its [`Trust`], and
//! gives the other to the program it starts as `WAYLAND_SOCKET`. libwayland takes that
//! variable away from the program's own children, so they connect as ordinary apps.
//!
//! **Only a right PIN or password opens the lock.** The compositor starts `koreink-auth`, which
//! asks PAM as the login screen does; nothing on the control socket opens it otherwise.

use std::io::Write as _;
use std::os::fd::AsRawFd as _;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use smithay::desktop::{LayerSurface, Window, layer_map_for_output};
use smithay::reexports::calloop::LoopHandle;
use smithay::reexports::calloop::channel::{Event as ChannelEvent, Sender, channel};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{DisplayHandle, Resource as _};
use smithay::utils::{Logical, Point};

use crate::app_window::AppWindow;
use crate::run::THREAD_STACK;
use crate::state::{ClientState, Koreink};

/// Who a client is. Only programs the compositor started itself are more than [`Trust::App`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Trust {
    /// Anything that connected to the Wayland socket by itself.
    #[default]
    App,
    /// The shell, kept running by the compositor.
    Shell,
    /// The built-in reader, started by the compositor at the shell's request.
    Reader,
    /// The on-screen keyboard, started by the compositor at the shell's request.
    Keyboard,
}

impl Trust {
    /// The name used on the control socket and in the state.
    pub fn as_str(self) -> &'static str {
        match self {
            Trust::App => "app",
            Trust::Shell => "shell",
            Trust::Reader => "reader",
            Trust::Keyboard => "keyboard",
        }
    }
}

/// How the last try to open the lock ended, as told to the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tried {
    /// Wrong PIN or password.
    Wrong,
    /// The checker could not be started, or PAM could not be.
    Failed,
}

/// The lock and what it hides.
#[derive(Debug, Default)]
pub struct Lock {
    /// Locked now.
    pub locked: bool,
    /// Windows hidden by the lock, bottom first, with where they were.
    hidden_windows: Vec<(AppWindow, Point<i32, Logical>)>,
    /// Layer surfaces hidden by the lock.
    hidden_layers: Vec<LayerSurface>,
    /// A check is under way; another waits until it ends.
    pub checking: bool,
    /// The last check's answer, until the next check starts.
    pub tried: Option<Tried>,
    /// The program that checks a secret: `koreink-auth`.
    pub checker: PathBuf,
    /// Where checkers' answers go.
    answers: Option<Sender<Option<i32>>>,
    /// Environment for programs started trusted: `WAYLAND_DISPLAY`, `KOREINK_SOCKET`.
    pub env: Vec<(String, String)>,
    /// Apps' top and overlay layer surfaces, hidden while the permission dialog is up.
    dialog_hidden: Vec<LayerSurface>,
    /// This lock lets the person read: the built-in reader is shown. Otherwise only the shell
    /// and the on-screen keyboard are, for the PIN (D145).
    pub reading: bool,
    /// What a new lock allows: the person's "Open Without a PIN, for Reading Only", which the
    /// shell tells. Until it does, a lock lets nobody read.
    pub reading_default: bool,
    /// The shell has told [`Lock::reading_default`] once. After that, it can only be loosened
    /// while unlocked, so no app can turn a lock that asks for the PIN into one you can read on.
    kind_told: bool,
    /// The lock for the start of the session was asked for, or the session started locked: it
    /// is taken once, and a shell that starts again does not take it again (D145).
    pub start_asked: bool,
}

/// The shell's permission dialog (docs/18): while it is up it gets every touch and key, and
/// nothing of an app's is drawn over it.
pub const DIALOG: &str = "koreink-permission";

/// True when `l` is the permission dialog of a trusted program.
pub fn is_dialog(l: &LayerSurface) -> bool {
    l.namespace() == DIALOG && trust_of(l.wl_surface()) != Trust::App
}

/// True when `l` is the on-screen keyboard the compositor started, which still gets touches while
/// the dialog is up, so a password can be typed into it.
pub fn types_into_dialog(l: &LayerSurface) -> bool {
    gets_touches_over_dialog(trust_of(l.wl_surface()))
}

/// Of all clients, only the trusted on-screen keyboard is touched through the dialog.
pub fn gets_touches_over_dialog(trust: Trust) -> bool {
    trust == Trust::Keyboard
}

/// True when `l` could be drawn over the dialog.
fn covers(l: &LayerSurface) -> bool {
    matches!(
        l.layer(),
        smithay::wayland::shell::wlr_layer::Layer::Top
            | smithay::wayland::shell::wlr_layer::Layer::Overlay
    )
}

impl Lock {
    /// Unlocked, checking with `koreink-auth`.
    pub fn new() -> Lock {
        Lock {
            checker: PathBuf::from(CHECKER),
            ..Lock::default()
        }
    }
}

/// The built-in reader, found on `PATH` (docs/07).
pub const READER: &str = "koreink-reader"; // text-check: not for people (a program)

/// Where `koreink-auth` is installed.
pub const CHECKER: &str = "/usr/libexec/koreink/koreink-auth"; // text-check: not for people (a path)

fn window_alive(w: &Window) -> bool {
    w.toplevel().is_some_and(|t| t.wl_surface().is_alive())
}

/// True when a surface of a client with `trust` may be seen: everything while unlocked; while
/// locked, the shell and the on-screen keyboard, and the built-in reader only when the lock lets
/// the person read (D145).
pub fn shown_while(locked: bool, reading: bool, trust: Trust) -> bool {
    match trust {
        Trust::App => !locked,
        Trust::Reader => !locked || reading,
        Trust::Shell | Trust::Keyboard => true,
    }
}

/// The trust of the client that owns `surface`.
pub fn trust_of(surface: &WlSurface) -> Trust {
    surface
        .client()
        .and_then(|c| c.get_data::<ClientState>().map(|d| d.trust))
        .unwrap_or_default()
}

impl Koreink {
    /// True when `surface` may be seen and touched now.
    pub fn may_show(&self, surface: &WlSurface) -> bool {
        shown_while(
            self.lock.locked,
            self.lock.reading,
            trust_of(surface),
        )
    }

    /// Lock as the person chose: to Reading mode when "Open Without a PIN, for Reading Only" is
    /// on, otherwise to the PIN alone (D145).
    pub fn lock(&mut self) {
        self.lock_to(None);
    }

    /// Lock: hide every window and layer surface of an ordinary app, and the built-in reader's
    /// too when this lock does not let the person read. `reading` false asks for the PIN alone,
    /// as After Sleep's Ask does; nothing can ask for more than the person allows. A lock that
    /// is already taken can only become stricter. Nothing is closed. A full clean follows, so no
    /// trace of a hidden page stays on the panel.
    pub fn lock_to(&mut self, reading: Option<bool>) {
        let reading = self.lock.reading_default && reading.unwrap_or(true);
        self.lock.start_asked = true;
        if self.lock.locked {
            if reading || !self.lock.reading {
                return;
            }
            self.lock.reading = false;
        } else {
            self.lock.locked = true;
            self.lock.reading = reading;
            self.lock.tried = None;
        }
        self.hide_what_may_not_show();
    }

    /// The lock for the start of the session, taken once in the compositor's life (D145).
    pub fn start_lock(&mut self) {
        if !self.lock.start_asked {
            self.lock();
        }
    }

    /// The person's "Open Without a PIN, for Reading Only", told by the shell. It can always
    /// make the lock stricter; loosening a lock already taken is refused, except the first
    /// time the shell tells it, for a session that started locked (D145).
    pub fn set_reading_default(&mut self, on: bool) -> bool {
        if on && self.lock.locked && self.lock.kind_told {
            return false;
        }
        let first = !self.lock.kind_told;
        self.lock.kind_told = true;
        self.lock.reading_default = on;
        if !self.lock.locked {
            return true;
        }
        if !on && self.lock.reading {
            self.lock.reading = false;
            self.hide_what_may_not_show();
        } else if on && first && !self.lock.reading {
            self.lock.reading = true;
            self.show_what_may_show();
        }
        true
    }

    /// Take off the screen every window and layer surface that may not be seen now.
    fn hide_what_may_not_show(&mut self) {
        let windows: Vec<AppWindow> = self.space.elements().cloned().collect();
        for w in windows {
            let Some(t) = w.toplevel() else { continue };
            if self.may_show(t.wl_surface()) {
                continue;
            }
            let loc = self.space.element_location(&w).unwrap_or_default();
            self.space.unmap_elem(&w);
            self.lock.hidden_windows.push((w, loc));
        }
        let layers: Vec<LayerSurface> = layer_map_for_output(&self.output)
            .layers()
            .filter(|l| !self.may_show(l.wl_surface()))
            .cloned()
            .collect();
        for l in layers {
            layer_map_for_output(&self.output).unmap_layer(&l);
            self.lock.hidden_layers.push(l);
        }
        self.after_lock_change();
    }

    /// Bring back what the lock hid that may be seen now, where it was.
    fn show_what_may_show(&mut self) {
        let (shown, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.lock.hidden_windows)
            .into_iter()
            .partition(|(w, _)| w.toplevel().is_some_and(|t| self.may_show(t.wl_surface())));
        self.lock.hidden_windows = kept;
        for (w, loc) in shown {
            if window_alive(&w) {
                self.space.map_element(w, loc, false);
            }
        }
        let (shown, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.lock.hidden_layers)
            .into_iter()
            .partition(|l| self.may_show(l.wl_surface()));
        self.lock.hidden_layers = kept;
        for l in shown {
            if l.wl_surface().is_alive() {
                let _ = layer_map_for_output(&self.output).map_layer(&l);
            }
        }
        self.after_lock_change();
    }

    fn after_lock_change(&mut self) {
        let top = self
            .space
            .elements()
            .rev()
            .find(|w| w.toplevel().is_some_and(|t| self.may_show(t.wl_surface())))
            .cloned();
        self.focus(top);
        self.relayout();
        self.full_refresh();
        self.state_changed = true;
    }

    /// Open the lock: hidden windows and layer surfaces come back where they were, in the
    /// same order. Only called after a right PIN or password.
    pub(crate) fn unlock(&mut self) {
        if !self.lock.locked {
            return;
        }
        self.lock.locked = false;
        self.lock.reading = false;
        self.lock.tried = None;
        for (w, loc) in std::mem::take(&mut self.lock.hidden_windows) {
            if window_alive(&w) {
                self.space.map_element(w, loc, false);
            }
        }
        for l in std::mem::take(&mut self.lock.hidden_layers) {
            if l.wl_surface().is_alive() {
                let _ = layer_map_for_output(&self.output).map_layer(&l);
            }
        }
        let top = self.space.elements().next_back().cloned();
        self.focus(top);
        self.relayout();
        self.full_refresh();
        self.state_changed = true;
    }

    /// A new window of an ordinary app while locked: kept hidden until the lock opens.
    /// Returns true when it was hidden.
    pub fn hide_new_window(
        &mut self,
        window: &crate::app_window::AppWindow,
        loc: Point<i32, Logical>,
    ) -> bool {
        let Some(t) = window.toplevel() else {
            return false;
        };
        if self.may_show(t.wl_surface()) {
            return false;
        }
        self.lock.hidden_windows.push((window.clone(), loc));
        true
    }

    /// A new layer surface of an ordinary app while locked, or one that would cover the
    /// permission dialog: kept hidden.
    pub fn hide_new_layer(&mut self, layer: &LayerSurface) -> bool {
        if !self.may_show(layer.wl_surface()) {
            self.lock.hidden_layers.push(layer.clone());
            return true;
        }
        if self.dialog_layer().is_some()
            && trust_of(layer.wl_surface()) == Trust::App
            && covers(layer)
        {
            self.lock.dialog_hidden.push(layer.clone());
            return true;
        }
        false
    }

    /// The permission dialog, while it is up.
    pub fn dialog_layer(&self) -> Option<LayerSurface> {
        layer_map_for_output(&self.output)
            .layers()
            .find(|l| is_dialog(l))
            .cloned()
    }

    /// The dialog came up: apps' surfaces that could cover it go, and it takes the keyboard.
    pub fn dialog_shown(&mut self, dialog: &LayerSurface) {
        let covering: Vec<LayerSurface> = layer_map_for_output(&self.output)
            .layers()
            .filter(|l| trust_of(l.wl_surface()) == Trust::App && covers(l))
            .cloned()
            .collect();
        for l in covering {
            layer_map_for_output(&self.output).unmap_layer(&l);
            self.lock.dialog_hidden.push(l);
        }
        if let Some(keyboard) = self.seat.get_keyboard() {
            let serial = smithay::utils::SERIAL_COUNTER.next_serial();
            keyboard.set_focus(self, Some(dialog.wl_surface().clone()), serial);
        }
        self.relayout();
    }

    /// The dialog went: what it hid comes back, unless the lock still hides it.
    pub fn dialog_gone(&mut self) {
        for l in std::mem::take(&mut self.lock.dialog_hidden) {
            if !l.wl_surface().is_alive() {
                continue;
            }
            if self.lock.locked {
                self.lock.hidden_layers.push(l);
            } else {
                let _ = layer_map_for_output(&self.output).map_layer(&l);
            }
        }
        let top = self
            .space
            .elements()
            .rev()
            .find(|w| w.toplevel().is_some_and(|t| self.may_show(t.wl_surface())))
            .cloned();
        self.focus(top);
        self.relayout();
    }

    /// A hidden window committed: keep its state current, and answer its first commit, so an
    /// app opened while locked starts as usual and waits only to be shown.
    pub fn commit_hidden(&mut self, root: &WlSurface) {
        let Some((w, _)) = self
            .lock
            .hidden_windows
            .iter()
            .find(|(w, _)| w.toplevel().is_some_and(|t| t.wl_surface() == root))
        else {
            return;
        };
        w.on_commit();
        if let Some(t) = w.toplevel()
            && !t.is_initial_configure_sent()
        {
            t.send_configure();
        }
    }

    /// Forget hidden surfaces that are gone.
    pub fn forget_dead(&mut self) {
        self.lock.hidden_windows.retain(|(w, _)| window_alive(w));
        self.lock
            .hidden_layers
            .retain(|l| l.wl_surface().is_alive());
    }

    /// How many windows and layer surfaces are hidden, for the state and tests.
    pub fn hidden_count(&self) -> usize {
        self.lock.hidden_windows.len() + self.lock.hidden_layers.len()
    }
}

/// Get ready to hear checkers' answers on the event loop: a right one opens the lock, a wrong
/// one is told to subscribers.
pub fn listen(handle: &LoopHandle<'static, Koreink>, state: &mut Koreink) -> std::io::Result<()> {
    let (send, receive) = channel::<Option<i32>>();
    handle
        .insert_source(receive, |event, _, state: &mut Koreink| {
            if let ChannelEvent::Msg(code) = event {
                state.lock.checking = false;
                match code {
                    Some(0) => state.unlock(),
                    Some(1) => state.lock.tried = Some(Tried::Wrong),
                    _ => state.lock.tried = Some(Tried::Failed),
                }
                state.state_changed = true;
            }
        })
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    state.lock.answers = Some(send);
    Ok(())
}

/// Start checking `secret`. One check at a time; false when none could start.
pub fn check(state: &mut Koreink, secret: String) -> bool {
    if !state.lock.locked || state.lock.checking {
        return false;
    }
    let Some(send) = state.lock.answers.clone() else {
        return false;
    };
    state.lock.checking = true;
    state.lock.tried = None;
    state.state_changed = true;
    let checker = state.lock.checker.clone();
    let spawned = std::thread::Builder::new()
        .name("koreink-auth".into())
        .stack_size(THREAD_STACK)
        .spawn(move || {
            let code = run_checker(&checker, secret);
            let _ = send.send(code);
        });
    if spawned.is_err() {
        state.lock.checking = false;
        return false;
    }
    true
}

/// Run the checker with `secret` on its standard input; its exit status.
fn run_checker(checker: &Path, secret: String) -> Option<i32> {
    let mut child = std::process::Command::new(checker)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let mut bytes = secret.into_bytes();
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(&bytes);
        let _ = stdin.write_all(&[0]);
    }
    bytes.iter_mut().for_each(|b| *b = 0);
    child.wait().ok()?.code()
}

/// A new socket for a trusted client: the other end is added to the display, marked `trust`.
pub fn connect_trusted(dh: &DisplayHandle, trust: Trust) -> std::io::Result<UnixStream> {
    let (ours, theirs) = UnixStream::pair()?;
    dh.clone()
        .insert_client(ours, Arc::new(ClientState::trusted(trust)))
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok(theirs)
}

/// Start `program` with `args` as a trusted client: it gets its own end of a socket pair as
/// `WAYLAND_SOCKET`, and the other end is added to the display marked `trust`. Returns its
/// process id. A thread waits for it to end, so it never becomes a zombie.
pub fn spawn_trusted(
    dh: &DisplayHandle,
    program: &Path,
    args: &[String],
    env: &[(String, String)],
    trust: Trust,
) -> std::io::Result<u32> {
    let socket = connect_trusted(dh, trust)?;
    let child = spawn_with_socket(program, args, env, &socket)?;
    drop(socket);
    let pid = child.id();
    let _ = std::thread::Builder::new()
        .name("koreink-trusted".into())
        .stack_size(THREAD_STACK)
        .spawn(move || {
            let mut child = child;
            let _ = child.wait();
        });
    Ok(pid)
}

/// Start `program` with `socket` left open for it and named in `WAYLAND_SOCKET`. The socket is
/// made inheritable only for the moment of starting; the compositor starts its programs from
/// the event loop's one thread, and the threads that wait for programs start nothing.
pub fn spawn_with_socket(
    program: &Path,
    args: &[String],
    env: &[(String, String)],
    socket: &UnixStream,
) -> std::io::Result<std::process::Child> {
    use rustix::io::{FdFlags, fcntl_getfd, fcntl_setfd};
    let flags = fcntl_getfd(socket)?;
    fcntl_setfd(socket, flags - FdFlags::CLOEXEC)?;
    let mut cmd = std::process::Command::new(program);
    cmd.args(args)
        .stdin(std::process::Stdio::null())
        .env("WAYLAND_SOCKET", socket.as_raw_fd().to_string());
    for (k, v) in env {
        if k != "WAYLAND_SOCKET" {
            cmd.env(k, v);
        }
    }
    let spawned = cmd.spawn();
    let _ = fcntl_setfd(socket, flags | FdFlags::CLOEXEC);
    spawned
}

/// The command of keyboard app `id`, from `/usr/share/koreink/keyboards/ID.toml` only: the
/// shell's own copy of the list, where a person's files could add a program, is not read here.
pub fn keyboard_command(dirs: &[PathBuf], id: &str) -> Option<Vec<String>> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return None;
    }
    let file = format!("{id}.toml"); // text-check: not for people (a file name)
    let text = dirs
        .iter()
        .find_map(|d| std::fs::read_to_string(d.join(&file)).ok())?;
    let doc: toml_edit::DocumentMut = text.parse().ok()?;
    let command: Vec<String> = doc
        .get("command")?
        .as_array()?
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    (!command.is_empty()).then_some(command)
}

/// Folders keyboard apps are listed in.
pub fn keyboard_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    // Tests and the simulator name a folder of their own.
    if let Some(d) = std::env::var_os("KOREINK_KEYBOARDS_DIR") {
        dirs.push(PathBuf::from(d));
    }
    dirs.push(PathBuf::from("/usr/share/koreink/keyboards")); // text-check: not for people (a path)
    dirs
}

/// A file a reader may be asked to open: an absolute path that is not an option.
pub fn reader_arg(arg: &str) -> bool {
    Path::new(arg).is_absolute() && !arg.starts_with('-') && arg.len() <= 4096
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_trusted_keyboard_is_touched_through_the_dialog() {
        // 2.0.1 gave the dialog every touch, so its password could not be typed.
        assert!(gets_touches_over_dialog(Trust::Keyboard));
        for other in [Trust::App, Trust::Shell, Trust::Reader] {
            assert!(!gets_touches_over_dialog(other), "{other:?}");
        }
    }

    #[test]
    fn keyboard_commands_come_only_from_the_list() {
        let dir = std::env::temp_dir().join(format!("koreink-kb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("squeekboard.toml"),
            "name = \"S\"\ncommand = [\"squeekboard\", \"--x\"]\n",
        )
        .unwrap();
        let dirs = vec![dir.clone()];
        assert_eq!(
            keyboard_command(&dirs, "squeekboard"),
            Some(vec!["squeekboard".to_owned(), "--x".to_owned()])
        );
        assert_eq!(keyboard_command(&dirs, "../etc/passwd"), None);
        assert_eq!(keyboard_command(&dirs, "missing"), None);
        assert_eq!(keyboard_command(&dirs, ""), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reader_files_are_paths_not_options() {
        assert!(reader_arg("/home/ari/Books/a.epub"));
        assert!(!reader_arg("--help"));
        assert!(!reader_arg("a.epub"));
    }
}
