// SPDX-License-Identifier: MIT OR Apache-2.0
//! The docs/12 OPDS check against a real server: add it, browse until a book turns up, search for
//! it, get its cover and download it. Not run by default; for a local test copy of Calibre-Web,
//! Kavita or Komga:
//!
//! ```sh
//! KOREINK_OPDS_LIVE_URL=http://127.0.0.1:25600/opds/v1.2/catalog KOREINK_OPDS_LIVE_USER=... \
//! KOREINK_OPDS_LIVE_PASSWORD=... KOREINK_OPDS_LIVE_SEARCH=... cargo test -p koreink-opds --test live -- --ignored --nocapture
//! ```
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::process::{Command, Stdio};

use koreink_plugin::protocol::{self, Content, Folders, Hello, ItemKind, SetupReply};
use koreink_plugin::runner::Plugin;
use serde_json::{Map, Value};

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

#[test]
#[ignore = "needs a running catalog"]
fn real_catalog() {
    let url = env("KOREINK_OPDS_LIVE_URL").expect("set KOREINK_OPDS_LIVE_URL");
    let root = std::env::temp_dir().join(format!("koreink-opds-live-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (data, cache, download) = (root.join("data"), root.join("cache"), root.join("download"));
    for d in [&data, &cache, &download] {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_koreink-opds"));
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let hello = Hello {
        langs: vec!["en".into()],
        folders: Folders {
            data: data.display().to_string(),
            cache: cache.display().to_string(),
            download: download.display().to_string(),
        },
        screen: (1264, 1680),
        color: true,
        dark: false,
    };
    let mut p = Plugin::start(cmd, &hello, |l| eprintln!("plugin: {l}")).unwrap();
    let mut call = |r: Value| p.call(r, |_, _| {}, |_| {});

    let mut a = Map::new();
    a.insert("url".into(), Value::String(url));
    if let Some(u) = env("KOREINK_OPDS_LIVE_USER") {
        a.insert("user".into(), Value::String(u));
        a.insert(
            "password".into(),
            Value::String(env("KOREINK_OPDS_LIVE_PASSWORD").unwrap_or_default()),
        );
        a.insert("plain_ok".into(), Value::Bool(true));
    }
    let r = protocol::setup_reply(&call(protocol::setup(Some(&a))).unwrap());
    assert_eq!(r, SetupReply::Done);
    let top = protocol::page(&call(protocol::list(None, None)).unwrap());
    println!("catalog: {}", top.items[0].title);

    // Browse breadth first until a book turns up.
    let mut queue = vec![top.items[0].id.clone()];
    let mut book = None;
    let mut seen = 0;
    while let Some(folder) = queue.first().cloned() {
        queue.remove(0);
        seen += 1;
        assert!(seen < 60, "no book within 60 folders");
        let page = match call(protocol::list(Some(&folder), None)) {
            Ok(v) => protocol::page(&v),
            Err(e) => {
                println!("folder failed: {e:?}");
                continue;
            }
        };
        println!("folder {:?}: {} items", page.title, page.items.len());
        if let Some(b) = page.items.iter().find(|i| i.kind == ItemKind::Book) {
            book = Some(b.clone());
            break;
        }
        queue.extend(
            page.items
                .iter()
                .filter(|i| i.kind == ItemKind::Folder)
                .map(|i| i.id.clone()),
        );
    }
    let book = book.expect("a book");
    println!(
        "book: {} by {:?}, formats {:?}",
        book.title, book.author, book.formats
    );

    // Some servers search only series (Komga) or only titles, so the word can be given.
    let word = env("KOREINK_OPDS_LIVE_SEARCH").unwrap_or_else(|| {
        book.title
            .split_whitespace()
            .max_by_key(|w| w.len())
            .unwrap_or("a")
            .to_owned()
    });
    match call(protocol::search(&word, None)) {
        Ok(v) => {
            let found = protocol::page(&v);
            let titles: Vec<&str> = found.items.iter().map(|i| i.title.as_str()).collect();
            println!("search {word:?}: {titles:?}");
            let w = word.to_lowercase();
            assert!(
                titles.iter().any(|t| t.to_lowercase().contains(&w)),
                "search finds something"
            );
        }
        Err(e) => panic!("search failed: {e:?}"),
    }

    let dir = download.display().to_string();
    match call(protocol::cover(&book.id, &dir)) {
        Ok(v) => println!("cover: {:?}", protocol::cover_reply(&v)),
        Err(e) => println!("no cover: {e:?}"),
    }
    let c = protocol::content_reply(&call(protocol::content(&book.id, &dir, None)).unwrap());
    let Some(Content::File {
        file, media_type, ..
    }) = c
    else {
        panic!("no file")
    };
    let size = std::fs::metadata(download.join(&file)).unwrap().len();
    println!("downloaded {file} ({media_type:?}, {size} bytes)");
    assert!(size > 0);
    p.stop();
    let _ = std::fs::remove_dir_all(&root);
}
