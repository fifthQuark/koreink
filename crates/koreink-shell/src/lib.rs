// SPDX-License-Identifier: MIT OR Apache-2.0
//! Kore Ink's shell (docs/04, docs/10): theme, components and templates, the bar and quick
//! settings, starting apps, and the sample page.
#![forbid(unsafe_code)]

/// Kore Ink's version as people know it (docs/20), shown in Settings > About (D98). The packages'
/// own version, such as `0.1.0-r13`, is shown beside it as the build.
pub const RELEASE: &str = "2.0"; // text-check: not for people (a version number)

pub mod battery;
pub mod books;
pub mod cards;
pub mod catalog;
pub mod connect;
pub mod desktop_portal;
pub mod control;
pub mod dict_download;
pub mod dictionaries;
pub mod fonts;
pub mod forgot;
pub mod geo;
pub mod greetd;
pub mod greeter;
pub mod home;
pub mod keyboard_layout;
pub mod keyboards;
pub mod launch;
pub mod library;
pub mod library_prefs;
pub mod licenses;
pub mod light;
pub mod notify;
pub mod osk;
pub mod people;
pub mod permission;
pub mod plugin_repo;
pub mod portal;
pub mod power;
pub mod problems;
pub mod reading;
pub mod recents;
pub mod recovery;
pub mod sample;
pub mod screen_panel;
pub mod screenshot;
pub mod session_env;
pub mod settings;
pub mod settings_tab;
pub mod setup;
pub mod shell;
pub mod sleep;
pub mod sources;
pub mod stats;
pub mod sync_run;
pub mod theme;
pub mod themes;
pub mod timezone;
pub mod topbar;
pub mod tour;
pub mod ui;
pub mod unlock;
pub mod update_site;
pub mod usb;
pub mod wifi;
