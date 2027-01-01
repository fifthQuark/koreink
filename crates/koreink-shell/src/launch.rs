// SPDX-License-Identifier: MIT OR Apache-2.0
//! Starting apps from their desktop files (docs/08), through GIO, which reads `Exec` lines and
//! file arguments.
//!
//! Every app started gets `SDL_APP_ID` set to its desktop file's name (D48). SDL apps that set no
//! app id, such as KOReader, otherwise name their window after the program (`luajit`), and then
//! per-app settings and the Apps page cannot find them. Other toolkits ignore the variable.
//!
//! Where the GPU works, each app draws with it or with the CPU, as chosen for it in the Screen
//! panel, else as the check at Kore Ink's start found best (D109): see [`uses_gpu`]. This reaches
//! GTK 4 apps that are started by their `Exec` line. The session bus starts the others, with the
//! session's own environment.
//!
//! The Apps page follows installs and removals by itself (D101): see [`watch_apps`].

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gtk4::gio;
use gtk4::gio::prelude::*;
use gtk4::glib;

/// How long the desktop files must stay unchanged before the apps are read again. A package
/// manager writes an app's files one after another; the page is drawn once, when it is done.
pub const SETTLE: Duration = Duration::from_millis(1000);

/// The app id for a desktop file id: `koreader.desktop` is `koreader`.
pub fn app_id(desktop_id: &str) -> &str {
    desktop_id.strip_suffix(".desktop").unwrap_or(desktop_id)
}

/// What the check at Kore Ink's start found: `Some(true)` for a GPU worth using, `Some(false)` for
/// a slow one, `None` where no app can use it.
pub fn gpu_found() -> Option<bool> {
    match std::env::var("KOREINK_GPU").ok()?.as_str() {
        "fast" => Some(true),
        "slow" => Some(false),
        _ => None,
    }
}

/// Apps that show less without a GPU, so they use even a slow one: GTK's CPU drawing leaves out
/// every pen stroke of Rnote (D105).
const NEED_GPU: &[&str] = &["com.github.flxzt.rnote"];

/// Whether `app` draws with the GPU, which is `fast` or not: as `chosen` for the app, else as is
/// best.
pub fn uses_gpu(app: &str, fast: bool, chosen: &[(String, bool)]) -> bool {
    chosen
        .iter()
        .find(|(a, _)| a == app)
        .map_or(fast || NEED_GPU.contains(&app), |(_, on)| *on)
}

/// The launch context every app is started with.
pub fn context(app: &gio::AppInfo) -> gio::AppLaunchContext {
    let ctx = gio::AppLaunchContext::new();
    if let Some(id) = app.id() {
        let app = app_id(id.as_str());
        ctx.setenv("SDL_APP_ID", app);
        if let Some(fast) = gpu_found() {
            let chosen = crate::settings::path()
                .map(|p| crate::settings::app_gpu(&p))
                .unwrap_or_default();
            if uses_gpu(app, fast, &chosen) {
                ctx.unsetenv("GSK_RENDERER");
            } else {
                ctx.setenv("GSK_RENDERER", "cairo");
            }
        }
    }
    // A time zone chosen since the shell started, which the system has but this session's
    // programs read only at their start (docs/25).
    if let Some(zone) = crate::timezone::chosen() {
        ctx.setenv("TZ", zone);
    }
    ctx
}

/// Every installed app GIO knows, from the desktop files in `XDG_DATA_DIRS`.
pub fn apps() -> Vec<gio::AppInfo> {
    gio::AppInfo::all()
}

/// The installed app with desktop file id `desktop_id`, such as `koreader.desktop`.
pub fn find(desktop_id: &str) -> Option<gio::AppInfo> {
    apps()
        .into_iter()
        .find(|a| a.id().is_some_and(|i| i.as_str() == desktop_id))
}

/// Call `changed` whenever the installed apps change: an app installed or removed, or its
/// desktop file changed, however it came (apk or apt in a terminal, Flatpak, Kore Ink's own
/// installer). A burst of changes gives one call, [`SETTLE`] after the last.
///
/// GIO already watches every folder it reads desktop files from, through inotify (a missing
/// folder through its parent), once the apps have been listed. This only listens to it: no timer
/// runs and nothing wakes the device until a desktop file changes (docs/08). Keep the returned
/// monitor: dropping it stops the calls.
pub fn watch_apps(changed: impl Fn() + 'static) -> gio::AppInfoMonitor {
    let monitor = gio::AppInfoMonitor::get();
    let changed = Rc::new(changed);
    let pending: Rc<Cell<Option<glib::SourceId>>> = Rc::new(Cell::new(None));
    monitor.connect_changed(move |_| {
        if let Some(wait) = pending.take() {
            wait.remove();
        }
        let pending_now = Rc::clone(&pending);
        let changed = Rc::clone(&changed);
        let wait = glib::timeout_add_local_once(SETTLE, move || {
            // Fired: the source is gone by itself, so forget its id without removing it.
            pending_now.set(None);
            changed();
        });
        pending.set(Some(wait));
    });
    monitor
}

/// What of an app shows on its tile: its desktop file id, name and icon.
pub type TileKey = (Option<String>, String, Option<String>);

/// What of an app shows on its tile, to tell whether the Apps page needs drawing again.
pub fn tile_key(app: &gio::AppInfo) -> TileKey {
    (
        app.id().map(String::from),
        app.display_name().to_string(),
        app.icon()
            .and_then(|i| IconExt::to_string(&i))
            .map(String::from),
    )
}

/// Start `app`, opening `files` if given.
pub fn launch(app: &gio::AppInfo, files: &[gio::File]) -> Result<(), gtk4::glib::Error> {
    app.launch(files, Some(&context(app)))
}

/// Start `app` with a web address, such as a browser with a network's sign-in page.
pub fn launch_address(app: &gio::AppInfo, address: &str) -> Result<(), gtk4::glib::Error> {
    app.launch_uris(&[address], Some(&context(app)))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn desktop_ids_become_app_ids() {
        assert_eq!(app_id("koreader.desktop"), "koreader");
        assert_eq!(app_id("org.gnome.Papers.desktop"), "org.gnome.Papers");
        assert_eq!(app_id("plain"), "plain");
    }

    #[test]
    fn the_gpu_is_used_where_it_helps_or_was_chosen() {
        let rnote = "com.github.flxzt.rnote";
        assert!(uses_gpu("org.gnome.Papers", true, &[]));
        assert!(!uses_gpu("org.gnome.Papers", false, &[]));
        assert!(uses_gpu(rnote, false, &[]));
        let chosen = [(rnote.to_owned(), false), ("a".to_owned(), true)];
        assert!(!uses_gpu(rnote, true, &chosen));
        assert!(uses_gpu("a", false, &chosen));
        assert!(!uses_gpu("b", false, &chosen));
    }
}
