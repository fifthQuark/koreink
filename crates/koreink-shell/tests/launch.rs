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
