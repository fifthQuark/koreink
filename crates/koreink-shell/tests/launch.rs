// SPDX-License-Identifier: MIT OR Apache-2.0
//! Apps started from their desktop files see `SDL_APP_ID` (D48). The test runs itself again with
//! `XDG_DATA_DIRS` set, because GIO reads it once and setting it here would need `unsafe`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use koreink_shell::launch;

#[test]
fn started_apps_see_sdl_app_id() {
    if let Some(dir) = std::env::var_os("KOREINK_LAUNCH_TEST") {
        return child(std::path::Path::new(&dir));
    }
    let dir = std::env::temp_dir().join(format!("koreink-launch-{}", std::process::id()));
    let apps = dir.join("applications");
    std::fs::create_dir_all(&apps).unwrap();
    let out = dir.join("seen");
    std::fs::write(
        apps.join("koreader.desktop"),
        format!(
            "[Desktop Entry]\nType=Application\nName=KOReader\nExec=sh -c 'echo \"$SDL_APP_ID\" > {}'\n",
            out.display()
        ),
    )
    .unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "started_apps_see_sdl_app_id", "--quiet"])
        .env("KOREINK_LAUNCH_TEST", &dir)
        .env("XDG_DATA_DIRS", &dir)
        .env("XDG_DATA_HOME", dir.join("home"))
        .status()
        .unwrap();
    assert!(status.success());
    let mut seen = String::new();
    for _ in 0..50 {
        seen = std::fs::read_to_string(&out).unwrap_or_default();
        if !seen.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(seen.trim(), "koreader");
    std::fs::remove_dir_all(dir).unwrap();
}

fn child(dir: &std::path::Path) {
    assert_eq!(
        std::env::var_os("XDG_DATA_DIRS").as_deref(),
        Some(dir.as_os_str())
    );
    let app = launch::find("koreader.desktop").expect("installed");
    launch::launch(&app, &[]).unwrap();
}

/// Apps installed, removed or changed after Home listed them are seen without a restart, once
/// for a burst of changes, also in a data folder that had no `applications` folder yet (D101).
#[test]
fn installed_and_removed_apps_are_seen() {
    if let Some(dir) = std::env::var_os("KOREINK_WATCH_TEST") {
        return watch_child(std::path::Path::new(&dir));
    }
    let dir = std::env::temp_dir().join(format!("koreink-watch-{}", std::process::id()));
    let apps = dir.join("sys").join("applications");
    std::fs::create_dir_all(&apps).unwrap();
    // Like /usr/local/share with no applications folder yet.
    std::fs::create_dir_all(dir.join("local")).unwrap();
    std::fs::write(apps.join("alpha.desktop"), desktop("Alpha")).unwrap();
    let data_dirs = format!(
        "{}:{}",
        dir.join("sys").display(),
        dir.join("local").display()
    );
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "installed_and_removed_apps_are_seen", "--quiet"])
        .env("KOREINK_WATCH_TEST", &dir)
        .env("XDG_DATA_DIRS", data_dirs)
        .env("XDG_DATA_HOME", dir.join("home"))
        .status()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(status.success());
}

fn desktop(name: &str) -> String {
    format!("[Desktop Entry]\nType=Application\nName={name}\nExec=true\n")
}

fn watch_child(dir: &std::path::Path) {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    let ctx = gtk4::glib::MainContext::default();
    let _owner = ctx.acquire().unwrap();
    let names = || -> Vec<String> {
        let mut n: Vec<String> = launch::apps()
            .iter()
            .map(|a| launch::tile_key(a).1)
            .collect();
        n.sort();
        n
    };
    assert_eq!(names(), ["Alpha"]);
    let seen: Rc<RefCell<Vec<Vec<String>>>> = Rc::default();
    let calls = Rc::clone(&seen);
    let _watch = launch::watch_apps(move || calls.borrow_mut().push(names()));
    // Run the main loop until `want` is the last list seen, or fail after 10 seconds.
    let wait_for = |want: &[&str]| {
        let start = Instant::now();
        loop {
            while ctx.iteration(false) {}
            if seen.borrow().last().is_some_and(|l| l == want) {
                return;
            }
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "never saw {want:?}, saw {:?}",
                seen.borrow()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let apps = dir.join("sys").join("applications");

    // Two apps installed a moment apart, as one package manager run: one call.
    std::fs::write(apps.join("beta.desktop"), desktop("Beta")).unwrap();
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(300) {
        while ctx.iteration(false) {}
        std::thread::sleep(Duration::from_millis(20));
    }
    std::fs::write(apps.join("gamma.desktop"), desktop("Gamma")).unwrap();
    wait_for(&["Alpha", "Beta", "Gamma"]);
    assert_eq!(seen.borrow().len(), 1, "one call for the burst");

    // The first app in a data folder that had no applications folder.
    let local = dir.join("local").join("applications");
    std::fs::create_dir_all(&local).unwrap();
    std::fs::write(local.join("delta.desktop"), desktop("Delta")).unwrap();
    wait_for(&["Alpha", "Beta", "Delta", "Gamma"]);

    // Removed.
    std::fs::remove_file(apps.join("beta.desktop")).unwrap();
    wait_for(&["Alpha", "Delta", "Gamma"]);

    // Its desktop file changed: the new name shows.
    std::fs::write(apps.join("alpha.desktop"), desktop("Aleph")).unwrap();
    wait_for(&["Aleph", "Delta", "Gamma"]);
}
