// SPDX-License-Identifier: MIT OR Apache-2.0
//! Every test message in `messages.txt` is read as its line says, and the bad ones are refused.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use koreink_plugin::protocol::{self, Incoming, SetupReply};

#[test]
fn test_messages_read_as_expected() {
    let text = include_str!("messages.txt");
    let mut checked = 0;
    for (n, line) in text.lines().enumerate() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let (reader, json) = line.split_once(' ').unwrap();
        let parsed = protocol::parse_line(json.as_bytes());
        let at = n + 1;
        match reader {
            "bad" => assert_eq!(parsed, None, "line {at} was accepted"),
            "progress" => assert!(
                matches!(parsed, Some(Incoming::Progress { .. })),
                "line {at}"
            ),
            "error" => assert!(matches!(parsed, Some(Incoming::Error { .. })), "line {at}"),
            _ => {
                let Some(Incoming::Ok { value, .. }) = parsed else {
                    panic!("line {at} is not an answer");
                };
                let ok = match reader {
                    "hello" => protocol::hello_reply(&value).name.is_some(),
                    "refresh" => {
                        let r = protocol::refresh_reply(&value);
                        r.cursor.is_some()
                    }
                    "content" => protocol::content_reply(&value).is_some(),
                    "bad_content" => protocol::content_reply(&value).is_none(),
                    "page" => !protocol::page(&value).items.is_empty(),
                    "home_page" => protocol::home_page_reply(&value).is_some(),
                    "setup" => !matches!(protocol::setup_reply(&value), SetupReply::Done),
                    "cover" => protocol::cover_reply(&value).is_some(),
                    "action" => !protocol::action_reply(&value).removed.is_empty(),
                    "open_file" => !protocol::open_file_reply(&value).items.is_empty(),
                    "reader" => protocol::reader_reply(&value).panel.is_some(),
                    other => panic!("line {at}: unknown reader {other}"),
                };
                assert!(ok, "line {at} read wrong: {json}");
            }
        }
        checked += 1;
    }
    assert!(checked >= 25, "only {checked} messages");
}

/// The schema file is JSON and names every method the requests use.
#[test]
fn schema_lists_every_method() {
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../schema/protocol-1.schema.json")).unwrap();
    let methods = schema["$defs"]["request"]["properties"]["method"]["enum"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m.as_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    use serde_json::Map;
    let made = [
        protocol::setup(None),
        protocol::list(None, None),
        protocol::search("x", None),
        protocol::cover("a", "/d"),
        protocol::content("a", "/d", Some("application/pdf")),
        protocol::open_file("/f", "text/x-opml", "/d"),
        protocol::refresh(None, None),
        protocol::event(protocol::ItemEvent::Opened, "a"),
        protocol::action("star", "a"),
        protocol::home_page("paper"),
        protocol::cancel(3),
        protocol::button("add", "lookup", Map::new()),
        protocol::form(Map::new()),
        protocol::choose("x"),
        protocol::reader_event("book_opened", Map::new()),
    ];
    for m in made {
        let name = m["method"].as_str().unwrap().to_owned();
        assert!(methods.contains(&name), "{name} is not in the schema");
    }
}
