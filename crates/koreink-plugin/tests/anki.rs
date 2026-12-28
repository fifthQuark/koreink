// SPDX-License-Identifier: MIT OR Apache-2.0
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use koreink_plugin::manifest::{Ability, Manifest};
use koreink_plugin::protocol::{self, Folders, Hello, Mark, Panel};
use koreink_plugin::runner::{Dirs, Plugin, Sandbox, command};
use serde_json::{Map, Value, json};

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins/anki")
}

fn object(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

fn run(sandbox: &Sandbox, name: &str) {
    let text = std::fs::read_to_string(folder().join("plugin.toml")).unwrap();
    let manifest = Manifest::parse(&text).unwrap();
    assert_eq!(manifest.id, "org.example.anki");
    assert!(manifest.has(Ability::Reader));
    let reader = manifest.reader.as_ref().unwrap();
    assert_eq!(reader.buttons.len(), 2);

    let root = std::env::temp_dir().join(format!("koreink-anki-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dirs = Dirs {
        data: root.join("data"),
        cache: root.join("cache"),
        download: root.join("download"),
    };
    for directory in [&dirs.data, &dirs.cache, &dirs.download] {
        std::fs::create_dir_all(directory).unwrap();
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
    let mut plugin = Plugin::start_with(&mut cmd, &hello, |_| {}, Duration::from_secs(10)).unwrap();
    assert_eq!(plugin.hello.name.as_deref(), Some("Anki"));
    let mut call = |request| plugin.call(request, |_, _| {}, |_| {});

    call(protocol::reader_event(
        "book_opened",
        object(json!({"title": "The Night Watch", "identifier": "book-1"})),
    ))
    .unwrap();

    let answer = call(protocol::button(
        "add",
        "lookup",
        object(json!({"word": "quay", "definition": "A hard edge beside the water."})),
    ))
    .unwrap();
    assert!(matches!(
        protocol::reader_reply(&answer).panel,
        Some(Panel::Form { .. })
    ));
    let answer = call(protocol::form(object(json!({
        "front": "quay", "back": "A hard edge beside the water.", "deck": "Reading"
    }))))
    .unwrap();
    let reply = protocol::reader_reply(&answer);
    assert!(matches!(reply.marks.as_slice(), [Mark::Word { .. }]));
    assert!(reply.panel.is_some());

    let answer = call(protocol::button(
        "add",
        "selection",
        object(json!({
            "text": "a hard edge",
            "sentence": "The quay was a hard edge.",
            "start": "/body/3",
            "end": "/body/4",
            "chapter": "Chapter 1"
        })),
    ))
    .unwrap();
    assert!(matches!(
        protocol::reader_reply(&answer).panel,
        Some(Panel::Form { .. })
    ));
    let answer = call(protocol::form(object(json!({
        "front": "a hard edge", "back": "The quay was a hard edge.", "deck": "Language"
    }))))
    .unwrap();
    let reply = protocol::reader_reply(&answer);
    assert!(matches!(reply.marks.as_slice(), [Mark::Range { .. }]));

    let answer = call(protocol::button("make", "menu", Map::new())).unwrap();
    assert!(matches!(
        protocol::reader_reply(&answer).panel,
        Some(Panel::Choice { .. })
    ));
    let answer = call(protocol::choose("list")).unwrap();
    assert!(matches!(
        protocol::reader_reply(&answer).panel,
        Some(Panel::List { .. })
    ));
    let answer = call(protocol::choose("export")).unwrap();
    assert!(protocol::reader_reply(&answer).panel.is_some());

    let cards: Value =
        serde_json::from_str(&std::fs::read_to_string(dirs.data.join("cards.json")).unwrap())
            .unwrap();
    assert_eq!(cards.as_array().unwrap().len(), 2);
    let csv = std::fs::read_to_string(dirs.download.join("anki-cards.csv")).unwrap();
    assert!(csv.contains("Front,Back,Tags"));
    assert!(csv.contains("quay"));
    assert!(csv.contains("deck_Language"));
    assert!(csv.contains("book_The_Night_Watch"));

    drop(call);
    plugin.stop();

    let mut cmd = command(&manifest, &folder(), &dirs, sandbox);
    let mut plugin = Plugin::start_with(&mut cmd, &hello, |_| {}, Duration::from_secs(10)).unwrap();
    let answer = plugin
        .call(protocol::choose("list"), |_, _| {}, |_| {})
        .unwrap();
    assert!(matches!(
        protocol::reader_reply(&answer).panel,
        Some(Panel::List { .. })
    ));
    plugin.stop();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_anki_example_works_as_a_reader_plugin() {
    run(&Sandbox::None, "plain");
}

#[test]
fn the_anki_example_works_inside_bubblewrap() {
    match Sandbox::detect() {
        Sandbox::None => eprintln!("bubblewrap is not installed: skipped"),
        sandbox => run(&sandbox, "bwrap"),
    }
}
