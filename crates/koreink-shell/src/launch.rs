// SPDX-License-Identifier: MIT OR Apache-2.0
//! Starting apps from their desktop files (docs/08), through GIO, which reads `Exec` lines and
//! file arguments.
//!
//! Every app started gets `SDL_APP_ID` set to its desktop file's name (D48). SDL apps that set no
//! app id, such as KOReader, otherwise name their window after the program (`luajit`), and then
//! per-app settings and the Apps page cannot find them. Other toolkits ignore the variable.

use gtk4::gio;
use gtk4::gio::prelude::*;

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
}
