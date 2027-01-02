// SPDX-License-Identifier: MIT OR Apache-2.0
//! On-screen keyboard apps (docs/15, "Choosing the app"; D75). A keyboard app is any program with
//! a file in `/usr/share/koreink/keyboards/`: its name, its command and which rows of the
//! Keyboard page it follows. Kore Ink writes no keyboard of its own. The shell starts the chosen
//! one and starts it again after a crash; after three crashes it uses squeekboard and says so.
//! With None, squeekboard still runs when no keyboard other than the device's own buttons is
//! connected, so there is always a way to type.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;

/// The keyboard app everyone gets at first (the owner's choice, R40).
pub const STANDARD: &str = "squeekboard";
/// The settings key holding the chosen app's id, or `none`.
pub const SETTING: &str = "keyboard_app";
/// Crashes before giving up on an app.
const MAX_CRASHES: u32 = 3;

/// One keyboard app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    /// The file's name without `.toml`, such as `squeekboard`.
    pub id: String,
    /// Its name as shown.
    pub name: String,
    /// The program and its arguments.
    pub command: Vec<String>,
    /// Rows of the Keyboard page it follows: `open-on-tap`, `size`, `languages`.
    pub supports: Vec<String>,
}

impl App {
    /// Whether the Keyboard page's row `what` applies to it.
    pub fn supports(&self, what: &str) -> bool {
        self.supports.iter().any(|s| s == what)
    }
}

/// Where keyboard app files are looked for, first wins.
fn dirs() -> Vec<PathBuf> {
    let mut d = Vec::new();
    if let Some(p) = std::env::var_os("KOREINK_KEYBOARD_DIR").filter(|p| !p.is_empty()) {
        d.push(PathBuf::from(p));
    }
    d.push(PathBuf::from("/etc/koreink/keyboards"));
    d.push(PathBuf::from("/usr/share/koreink/keyboards"));
    if cfg!(debug_assertions) || std::env::var_os("KOREINK_DEV").is_some() {
        d.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/keyboards"));
    }
    d
}

/// Read one file. A file whose program is not installed is left out.
fn read(path: &Path) -> Option<App> {
    let id = path.file_stem()?.to_str()?.to_owned();
    let meta = path.metadata().ok()?;
    if meta.len() > 16 * 1024 {
        return None;
    }
    let doc = std::fs::read_to_string(path)
        .ok()?
        .parse::<toml_edit::DocumentMut>()
        .ok()?;
    let strings = |k: &str| -> Vec<String> {
        doc.get(k)
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str())
                    .map(str::to_owned)
                    .take(32)
                    .collect()
            })
            .unwrap_or_default()
    };
    let command = strings("command");
    let program = command.first()?;
    if program.is_empty() || !installed(program) {
        return None;
    }
    Some(App {
        id,
        name: doc.get("name")?.as_str()?.to_owned(),
        command,
        supports: strings("supports"),
    })
}

/// Whether `program` can be run: an absolute path that exists, or a name found on `PATH`.
fn installed(program: &str) -> bool {
    let p = Path::new(program);
    if p.is_absolute() {
        return p.is_file();
    }
    if program.contains('/') {
        return false;
    }
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|d| d.join(program).is_file()))
}

/// The installed keyboard apps, the standard one first, then by name.
pub fn all() -> Vec<App> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for dir in dirs() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "toml"))
            .collect();
        paths.sort();
        for p in paths.into_iter().take(64) {
            if let Some(app) = read(&p)
                && seen.insert(app.id.clone())
            {
                out.push(app);
            }
        }
    }
    out.sort_by_key(|a| (a.id != STANDARD, a.name.to_lowercase()));
    out
}

/// The chosen app's id: what Settings saved, or the standard one. `none` is None.
pub fn chosen() -> String {
    crate::settings::path()
        .and_then(|p| crate::settings::text_value(&p, SETTING))
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| STANDARD.to_owned())
}

/// Kore Ink's starting keyboard settings, written once where nothing was chosen yet (D75):
/// the keyboard opens when a text field is tapped, as the design shows, and the on-screen
/// languages are English, with Hebrew too in a Hebrew Kore Ink.
pub fn first_settings(language: &str) {
    let Some(source) = gio::SettingsSchemaSource::default() else {
        return;
    };
    if source
        .lookup("org.gnome.desktop.a11y.applications", true)
        .is_some()
    {
        let s = gio::Settings::new("org.gnome.desktop.a11y.applications");
        if s.user_value("screen-keyboard-enabled").is_none() {
            let _ = s.set_boolean("screen-keyboard-enabled", true);
        }
    }
    if source
        .lookup("org.gnome.desktop.input-sources", true)
        .is_some()
    {
        let s = gio::Settings::new("org.gnome.desktop.input-sources");
        if s.user_value("sources").is_none() {
            let mut v = vec![("xkb".to_owned(), "us".to_owned())];
            if language == "he" {
                v.push(("xkb".to_owned(), "il".to_owned()));
            }
            let _ = s.set_value("sources", &v.to_variant());
        }
    }
}

/// Squeekboard is a GTK 3 program, so a style sheet in `~/.config/gtk-3.0/gtk.css` restyles it
/// (docs/plans/m3.md, check 1). Write Kore Ink's colors there between two marker lines, keeping
/// anything else in the file: keys as bordered boxes in the text color on the background, with no
/// gray or blue.
pub fn style(text: [u8; 3], background: [u8; 3], border_px: u32) {
    const START: &str = "/* Kore Ink keyboard: start. Changed by Kore Ink. */"; // text-check: not for people
    const END: &str = "/* Kore Ink keyboard: end */"; // text-check: not for people
    let Some(dir) = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".config")))
    else {
        return;
    };
    let path = dir.join("gtk-3.0").join("gtk.css");
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let kept = match (old.find(START), old.find(END)) {
        (Some(a), Some(b)) if b > a => format!("{}{}", &old[..a], &old[b + END.len()..]),
        _ => old,
    };
    let hex = |c: [u8; 3]| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]); // text-check: not for people
    let (fg, bg) = (hex(text), hex(background));
    let w = border_px.max(1);
    // text-check: not for people (a style sheet)
    let ours = format!(
        "{START}\nsq_view {{ background: {bg}; color: {fg}; }}\nsq_view sq_button {{ background: {bg}; color: {fg}; border: {w}px solid {fg}; box-shadow: none; }}\nsq_view sq_button:active, sq_view sq_button.latched, sq_view sq_button.locked {{ background: {fg}; color: {bg}; }}\nsq_view sq_button.action, sq_view sq_button.wide, sq_view .enter {{ background: {bg}; color: {fg}; }}\n{END}\n"
    );
    let new = format!(
        "{}{ours}",
        kept.trim_end_matches('\n').to_owned() + if kept.trim().is_empty() { "" } else { "\n" }
    );
    if new != std::fs::read_to_string(&path).unwrap_or_default() {
        let _ = std::fs::create_dir_all(dir.join("gtk-3.0"));
        let tmp = path.with_extension("css.new");
        if std::fs::write(&tmp, new).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

/// Starts the keyboard app and keeps it running.
#[derive(Debug, Default)]
pub struct Runner {
    child: RefCell<Option<(String, u32)>>,
    crashes: Cell<u32>,
    /// When the app in use was started, and the wait before starting it again after it ends.
    started: Cell<Option<std::time::Instant>>,
    wait: Cell<u32>,
    /// The app in use failed three times, so squeekboard took over.
    pub fell_back: Cell<bool>,
    /// Only the device's own buttons are connected, so None still needs a keyboard.
    no_real_keyboard: Cell<bool>,
}

impl Runner {
    /// A runner that has started nothing yet. A keyboard left running by a shell that crashed
    /// is stopped first, so only one keyboard runs and this shell owns it.
    pub fn new() -> Rc<Runner> {
        if let Some(pid) = pid_file().and_then(|p| left_running(&p)) {
            stop(pid);
        }
        Rc::new(Runner {
            no_real_keyboard: Cell::new(true),
            wait: Cell::new(1),
            ..Runner::default()
        })
    }

    /// The app that should run now: the chosen one, squeekboard after three crashes, and with
    /// None, squeekboard only while no real keyboard is connected.
    fn wanted(&self, apps: &[App]) -> Option<App> {
        let id = if self.fell_back.get() {
            STANDARD.to_owned()
        } else {
            chosen()
        };
        if id == "none" {
            return self
                .no_real_keyboard
                .get()
                .then(|| apps.iter().find(|a| a.id == STANDARD).cloned())
                .flatten();
        }
        apps.iter()
            .find(|a| a.id == id)
            .or_else(|| apps.iter().find(|a| a.id == STANDARD))
            .cloned()
    }

    /// Whether a keyboard other than `own` (the device's own buttons) is connected.
    pub fn set_devices(self: &Rc<Self>, devices: &[String], own: &[String]) {
        let none = devices.iter().all(|d| own.contains(d));
        if self.no_real_keyboard.replace(none) != none {
            self.apply();
        }
    }

    /// Start, change or stop the app to match the settings.
    pub fn apply(self: &Rc<Self>) {
        let apps = all();
        let want = self.wanted(&apps);
        let running = self.child.borrow().clone();
        match (&running, &want) {
            (Some((id, _)), Some(w)) if *id == w.id => {}
            _ => {
                if let Some((_, pid)) = running {
                    stop(pid);
                }
                self.child.replace(None);
                if let Some(w) = want {
                    self.start(&w);
                }
            }
        }
    }

    /// The chosen app changed in Settings: start counting crashes again.
    pub fn chose(self: &Rc<Self>) {
        self.crashes.set(0);
        self.fell_back.set(false);
        self.apply();
    }

    fn start(self: &Rc<Self>, app: &App) {
        // Through the compositor when there is one: it starts the keyboard as a client it trusts,
        // so the keyboard is still there to type a password in Reading mode (docs/18).
        if crate::control::socket_path().is_some()
            && let Ok(v) = crate::control::ask(&serde_json::json!({
                "cmd": "start", "role": "keyboard", "id": app.id,
            }))
            && let Some(pid) = v.get("pid").and_then(serde_json::Value::as_u64)
            && let Ok(pid) = u32::try_from(pid)
            && let Some(watch) = PidWatch::new(pid)
        {
            self.started_as(app, pid);
            let weak = Rc::downgrade(self);
            let app = app.clone();
            watch.on_end(move || {
                if let Some(r) = weak.upgrade() {
                    // Not our child, so how it ended is not known: a short run counts as a crash.
                    let ran = r.started.get().map_or(0, |t| t.elapsed().as_secs());
                    // text-check: not for people (a report for developers)
                    let how = (ran < 60).then(|| format!("it ended after {ran} seconds"));
                    r.ended(&app, pid, how);
                }
            });
            return;
        }
        let Some((program, args)) = app.command.split_first() else {
            return;
        };
        let Ok(child) = std::process::Command::new(program)
            .args(args)
            .stdin(std::process::Stdio::null())
            .spawn()
        else {
            // text-check: not for people (a report for developers)
            self.crashed(app, "it could not start");
            return;
        };
        let pid = child.id();
        self.started_as(app, pid);
        // GLib reaps the child and tells us when it ends.
        std::mem::forget(child);
        let weak = Rc::downgrade(self);
        let app = app.clone();
        glib::child_watch_add_local(
            glib::Pid(i32::try_from(pid).unwrap_or(0)),
            move |_, status| {
                if let Some(r) = weak.upgrade() {
                    r.ended(&app, pid, how_it_ended(status));
                }
            },
        );
    }

    fn started_as(&self, app: &App, pid: u32) {
        self.child.replace(Some((app.id.clone(), pid)));
        self.started.set(Some(std::time::Instant::now()));
        if let Some(path) = pid_file() {
            let _ = std::fs::write(path, pid.to_string());
        }
    }

    /// The keyboard app `pid` ended; `crashed` says how when it failed.
    fn ended(self: &Rc<Self>, app: &App, pid: u32, crashed: Option<String>) {
        let ours = self.child.borrow().as_ref().is_some_and(|(_, p)| *p == pid);
        if !ours {
            return;
        }
        self.child.replace(None);
        if let Some(how) = crashed {
            self.crashed(app, &how);
        }
        // Started again after 1, 2, 4 up to 60 seconds, and after 1 again once it ran
        // for a minute, so an app that cannot start never runs in a loop.
        let ran = self.started.get().map(|t| t.elapsed().as_secs());
        let wait = if ran.is_some_and(|s| s >= 60) {
            1
        } else {
            self.wait.get()
        };
        self.wait.set((wait * 2).min(60));
        let weak = Rc::downgrade(self);
        glib::timeout_add_seconds_local_once(wait, move || {
            if let Some(r) = weak.upgrade() {
                r.apply();
            }
        });
    }

    fn crashed(&self, app: &App, how: &str) {
        // Kept as a problem report (D146).
        crate::problems::keyboard_stopped(&app.id, how);
        let n = self.crashes.get() + 1;
        self.crashes.set(n);
        if n >= MAX_CRASHES && app.id != STANDARD {
            self.fell_back.set(true);
        }
    }
}

/// How a child ended, from its wait status, when it failed: the signal that stopped it, or
/// its exit status. `None` when it ended well.
fn how_it_ended(status: i32) -> Option<String> {
    let signal = status & 0x7f;
    let code = (status >> 8) & 0xff;
    // text-check: not for people (a report for developers)
    if signal != 0 {
        Some(format!("stopped by signal {signal}")) // text-check: not for people (a report or file name)
    } else if code != 0 {
        Some(format!("ended with status {code}")) // text-check: not for people (a report or file name)
    } else {
        None
    }
}

/// Waits for a process that is not the shell's child to end, without polling: a pidfd becomes
/// readable when it ends.
struct PidWatch(std::os::fd::OwnedFd);

impl PidWatch {
    fn new(pid: u32) -> Option<PidWatch> {
        let pid = rustix::process::Pid::from_raw(i32::try_from(pid).ok()?)?;
        rustix::process::pidfd_open(pid, rustix::process::PidfdFlags::empty())
            .ok()
            .map(PidWatch)
    }

    fn on_end(self, f: impl FnOnce() + 'static) {
        let fd = self.0;
        // A pool thread waits on the pidfd; nothing wakes until the program ends.
        let ended = gtk4::gio::spawn_blocking(move || {
            let mut fds = [rustix::event::PollFd::new(
                &fd,
                rustix::event::PollFlags::IN,
            )];
            while let Err(rustix::io::Errno::INTR) = rustix::event::poll(&mut fds, None) {}
        });
        glib::spawn_future_local(async move {
            let _ = ended.await;
            f();
        });
    }
}

/// Where the shell notes the keyboard app it started: `koreink-keyboard.pid` in
/// `XDG_RUNTIME_DIR`, which is the user's own and emptied at each start of the device.
fn pid_file() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|d| !d.is_empty())
        .map(|d| PathBuf::from(d).join("koreink-keyboard.pid"))
}

/// The keyboard app that the note at `path` names, if it still runs and is one of the keyboard
/// apps, so that a number reused by another program is never stopped.
fn left_running(path: &Path) -> Option<u32> {
    let pid: u32 = std::fs::read_to_string(path).ok()?.trim().parse().ok()?;
    let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?; // text-check: not for people
    let first = cmdline.split(|b| *b == 0).next()?;
    let name = Path::new(std::str::from_utf8(first).ok()?)
        .file_name()?
        .to_owned();
    all()
        .iter()
        .filter_map(|a| a.command.first())
        .any(|c| Path::new(c).file_name() == Some(name.as_os_str()))
        .then_some(pid)
}

/// Ask a keyboard app to end.
fn stop(pid: u32) {
    if let Ok(p) = i32::try_from(pid) {
        // SIGTERM through `kill`, the plain way to ask a program to end.
        let _ = std::process::Command::new("kill")
            .arg(p.to_string())
            .status();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_keyboard_that_stopped_says_how() {
        assert_eq!(super::how_it_ended(0), None);
        assert_eq!(
            super::how_it_ended(11).as_deref(),
            Some("stopped by signal 11")
        );
        assert_eq!(
            super::how_it_ended(1 << 8).as_deref(),
            Some("ended with status 1")
        );
    }

    use super::*;

    #[test]
    fn a_file_names_an_app_that_is_installed() {
        let d = std::env::temp_dir().join(format!("koreink-kb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("sh-keys.toml"),
            "name = \"Shell Keys\"\ncommand = [\"/bin/sh\", \"-c\", \"true\"]\nsupports = [\"size\"]\n",
        )
        .unwrap();
        std::fs::write(
            d.join("missing.toml"),
            "name = \"Missing\"\ncommand = [\"/no/such/program\"]\n",
        )
        .unwrap();
        let app = read(&d.join("sh-keys.toml")).unwrap();
        assert_eq!(app.name, "Shell Keys");
        assert!(app.supports("size") && !app.supports("languages"));
        assert!(read(&d.join("missing.toml")).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_program_name_with_a_slash_must_be_absolute() {
        assert!(!installed("bin/sh"));
        assert!(installed("/bin/sh"));
    }
}
