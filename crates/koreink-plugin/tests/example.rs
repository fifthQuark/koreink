// SPDX-License-Identifier: MIT OR Apache-2.0
//! The example plugin in `examples/plugins/sample-articles`, which `docs/21-writing-plugins.md`
//! walks through, works as the guide says: through the same runner the shell uses, and inside
//! bubblewrap where it is installed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use koreink_plugin::manifest::{Ability, Manifest};
use koreink_plugin::protocol::{self, Content, ErrorKind, Folders, Hello, ItemKind, Keep};
use koreink_plugin::runner::{Dirs, Plugin, RunError, Sandbox, command};

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins/sample-articles")
}

fn run(sandbox: &Sandbox, name: &str) {
    let text = std::fs::read_to_string(folder().join("plugin.toml")).unwrap();
    let manifest = Manifest::parse(&text).unwrap();
    assert_eq!(manifest.id, "org.example.sample-articles");
    assert_eq!(manifest.name.get(&["he"]), "מאמרים לדוגמה");
    assert!(manifest.has(Ability::Search));
    assert!(manifest.network.is_empty());

    let root = std::env::temp_dir().join(format!("koreink-example-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dirs = Dirs {
        data: root.join("data"),
        cache: root.join("cache"),
        download: root.join("download"),
    };
    for d in [&dirs.data, &dirs.cache, &dirs.download] {
        std::fs::create_dir_all(d).unwrap();
    }
    let hello = Hello {
        langs: vec!["en".into()],
        folders: Folders {
            data: dirs.data.display().to_string(),
            cache: dirs.cache.display().to_string(),
            download: dirs.download.display().to_string(),
        },
        screen: (600, 800),
        color: false,
        dark: false,
    };
    let mut cmd = command(&manifest, &folder(), &dirs, sandbox);
    let mut p = Plugin::start_with(&mut cmd, &hello, |_| {}, Duration::from_secs(10)).unwrap();
    assert_eq!(p.hello.name.as_deref(), Some("Sample Articles"));

    let mut call = |req| p.call(req, |_, _| {}, |_| {});
    let top = protocol::page(&call(protocol::list(None, None)).unwrap());
    assert_eq!(top.items.len(), 1);
    assert_eq!(top.items[0].kind, ItemKind::Folder);
    let inside = protocol::page(&call(protocol::list(Some("tides"), None)).unwrap());
    let titles: Vec<&str> = inside.items.iter().map(|i| i.title.as_str()).collect();
    assert_eq!(titles, ["Spring Tides", "Neap Tides"]);
    assert_eq!(inside.next, None);
    let found = protocol::page(&call(protocol::search("neap", None)).unwrap());
    assert_eq!(found.items.len(), 1);
    match protocol::content_reply(&call(protocol::content("neap", "/x", None)).unwrap()) {
        Some(Content::Article { article, keep }) => {
            assert_eq!(article.title, "Neap Tides");
            assert_eq!(keep, Keep::Temporary);
        }
        other => panic!("{other:?}"),
    }
    match call(protocol::content("nothing", "/x", None)) {
        Err(RunError::Plugin(e)) => assert_eq!(e.kind, ErrorKind::NotFound),
        other => panic!("{other:?}"),
    }
    p.stop();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_example_plugin_works_as_the_guide_says() {
    run(&Sandbox::None, "plain");
}

#[test]
fn the_example_plugin_works_inside_bubblewrap() {
    match Sandbox::detect() {
        Sandbox::None => eprintln!("bubblewrap is not installed: skipped"),
        s => run(&s, "bwrap"),
    }
}
