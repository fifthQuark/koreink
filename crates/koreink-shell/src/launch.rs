// SPDX-License-Identifier: MIT OR Apache-2.0
//! Starting apps from their desktop files (docs/08), through GIO, which reads `Exec` lines and
//! file arguments.
//!
//! Every app started gets `SDL_APP_ID` set to its desktop file's name (D48). SDL apps that set no
//! app id, such as KOReader, otherwise name their window after the program (`luajit`), and then
//! per-app settings and the Apps page cannot find them. Other toolkits ignore the variable.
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

/// The launch context every app is started with.
pub fn context(app: &gio::AppInfo) -> gio::AppLaunchContext {
    let ctx = gio::AppLaunchContext::new();
    if let Some(id) = app.id() {
        ctx.setenv("SDL_APP_ID", app_id(id.as_str()));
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
}
