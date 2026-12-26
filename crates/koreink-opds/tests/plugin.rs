// SPDX-License-Identifier: MIT OR Apache-2.0
//! The OPDS plugin run by the real plugin runner, against a catalog served on this machine:
//! adding a catalog with a sign-in, browsing pages, search, covers, downloads, removing, and the
//! cases docs/12 asks about: bad feeds, huge feeds, endless page links and redirects.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use common::{Answer, Request, basic, serve};
use koreink_plugin::manifest::{Ability, Manifest};
use koreink_plugin::protocol::{self, Content, ErrorKind, Folders, Hello, ItemKind, SetupReply};
use koreink_plugin::runner::{Dirs, Plugin, RunError};
use serde_json::{Map, Value, json};

const EPUB: &[u8] = b"PK\x03\x04 a tiny stand-in for an EPUB";
const JPEG: &[u8] = b"\xff\xd8\xff\xe0 a tiny stand-in for a JPEG";

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!("{}/tests/feeds/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

/// A Calibre-Web-like catalog that wants `me` / `pw`, with traps beside it.
fn catalog(r: &Request) -> Answer {
    let atom = "application/atom+xml;profile=opds-catalog";
    let signed_in = r.authorization.as_deref() == Some(basic("me", "pw").as_str());
    let p = r.path.as_str();
    if p.starts_with("/opds") && !signed_in {
        return Answer::needs_sign_in();
    }
    match p {
        "/opds" => Answer::ok(atom, fixture("calibre-web-root.xml")),
        "/opds/osd" => Answer::ok(
            "application/opensearchdescription+xml",
            fixture("calibre-web-osd.xml"),
        ),
        "/opds/books" => Answer::ok(atom, fixture("calibre-web-books.xml")),
        "/opds/books?offset=2" => Answer::ok(atom, fixture("calibre-web-books-2.xml")),
        "/opds/search?query=time%20machine&page=" => {
            Answer::ok(atom, fixture("calibre-web-books-2.xml"))
        }
        "/opds/download/1/epub/" => Answer::redirect("/files/pride.epub"),
        // A sign-in page where the book should be.
        "/opds/download/1/pdf/" => Answer::ok("text/html", "<html>Please sign in</html>"),
        "/opds/download/3/epub/" => Answer::ok("application/epub+zip", EPUB),
        "/opds/cover/1" => Answer::ok("image/jpeg", JPEG),
        "/files/pride.epub" => Answer::ok("application/epub+zip", EPUB),
        _ => Answer::status(404),
    }
}

fn dirs(name: &str) -> Dirs {
    let root = std::env::temp_dir().join(format!("koreink-opds-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let d = Dirs {
        data: root.join("data"),
        cache: root.join("cache"),
        download: root.join("download"),
    };
    for p in [&d.data, &d.cache, &d.download] {
        std::fs::create_dir_all(p).unwrap();
    }
    d
}

fn start(d: &Dirs) -> Plugin {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_koreink-opds"));
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // A test catalog on this machine must not go through a proxy.
    cmd.env_remove("http_proxy")
        .env_remove("HTTP_PROXY")
        .env("no_proxy", "*");
    let hello = Hello {
        langs: vec!["en".into()],
        folders: Folders {
            data: d.data.display().to_string(),
            cache: d.cache.display().to_string(),
            download: d.download.display().to_string(),
        },
        screen: (1264, 1680),
        color: true,
        dark: false,
    };
    Plugin::start(cmd, &hello, |_| {}).unwrap()
}

fn call(p: &mut Plugin, request: Value) -> Result<Value, RunError> {
    p.call(request, |_, _| {}, |_| {})
}

fn answers(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(m) => m,
        _ => Map::new(),
    }
}

fn kind_of(r: Result<Value, RunError>) -> ErrorKind {
    match r {
        Err(RunError::Plugin(e)) => e.kind,
        other => panic!("expected an error, got {other:?}"),
    }
}

/// Add the catalog at `url` with the sign-in, accepting the warning about plain HTTP.
fn add(p: &mut Plugin, url: &str) {
    let first = answers(json!({"url": url, "user": "me", "password": "pw"}));
    let r = protocol::setup_reply(&call(p, protocol::setup(Some(&first))).unwrap());
    let SetupReply::Fields(fields) = r else {
        panic!("the warning should be asked first")
    };
    assert!(fields.iter().any(|f| f.id == "plain_ok"));
    let second = answers(json!({"url": url, "user": "me", "password": "pw", "plain_ok": true}));
    let r = protocol::setup_reply(&call(p, protocol::setup(Some(&second))).unwrap());
    assert_eq!(r, SetupReply::Done);
}

#[test]
fn manifest_is_valid() {
    let text =
        std::fs::read_to_string(format!("{}/plugin.toml", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let m = Manifest::parse(&text).unwrap();
    assert_eq!(m.id, "org.koreink.opds");
    assert!(m.has(Ability::List) && m.has(Ability::Search) && m.has(Ability::Content));
    assert_eq!(m.name.get(&["he"]), "קטלוג OPDS");
}

#[test]
fn browse_search_and_download() {
    let server = serve(catalog);
    let d = dirs("browse");
    let mut p = start(&d);

    // Nothing added yet: an empty list, and setup asks for the address first.
    let top = protocol::page(&call(&mut p, protocol::list(None, None)).unwrap());
    assert!(top.items.is_empty());
    let SetupReply::Fields(fields) =
        protocol::setup_reply(&call(&mut p, protocol::setup(None)).unwrap())
    else {
        panic!()
    };
    assert_eq!(fields[0].id, "url");

    // A wrong password is refused, and nothing is saved.
    let wrong = answers(
        json!({"url": format!("{}/opds", server.base), "user": "me", "password": "no", "plain_ok": true}),
    );
    assert_eq!(
        kind_of(call(&mut p, protocol::setup(Some(&wrong)))),
        ErrorKind::SignIn
    );
    add(&mut p, &format!("{}/opds", server.base));

    let top = protocol::page(&call(&mut p, protocol::list(None, None)).unwrap());
    assert_eq!(top.items.len(), 1);
    let cat = &top.items[0];
    // The same catalog twice is refused.
    let again = answers(
        json!({"url": format!("{}/opds", server.base), "user": "me", "password": "pw", "plain_ok": true}),
    );
    assert_eq!(
        kind_of(call(&mut p, protocol::setup(Some(&again)))),
        ErrorKind::Other
    );
    assert_eq!(cat.title, "Calibre-Web");
    assert_eq!(cat.kind, ItemKind::Folder);

    let root = protocol::page(&call(&mut p, protocol::list(Some(&cat.id), None)).unwrap());
    assert_eq!(root.items.len(), 2);
    let books_folder = root
        .items
        .iter()
        .find(|i| i.title == "Alphabetical Books")
        .unwrap();
    let page1 =
        protocol::page(&call(&mut p, protocol::list(Some(&books_folder.id), None)).unwrap());
    assert_eq!(page1.items.len(), 2);
    assert_eq!(page1.title.as_deref(), Some("Alphabetical Books"));
    let pride = &page1.items[0];
    assert_eq!(pride.kind, ItemKind::Book);
    assert_eq!(pride.formats, ["application/epub+zip", "application/pdf"]);
    // Ids and page tokens never carry addresses.
    for s in page1
        .items
        .iter()
        .map(|i| i.id.as_str())
        .chain(page1.next.as_deref())
    {
        assert!(!s.contains("opds") && !s.contains("127.0.0.1"), "{s}");
    }
    let next = page1.next.clone().unwrap();
    let page2 =
        protocol::page(&call(&mut p, protocol::list(Some(&books_folder.id), Some(&next))).unwrap());
    assert_eq!(page2.items.len(), 1);
    assert_eq!(page2.items[0].title, "The Time Machine");
    assert!(page2.next.is_none());

    // The same entry keeps its id when listed again.
    let again =
        protocol::page(&call(&mut p, protocol::list(Some(&books_folder.id), None)).unwrap());
    assert_eq!(again.items[0].id, pride.id);

    // Search goes through the OpenSearch description.
    let found = protocol::page(&call(&mut p, protocol::search("time machine", None)).unwrap());
    assert_eq!(found.items.len(), 1);
    assert_eq!(found.items[0].title, "The Time Machine");

    // Cover and book, the book through a redirect.
    let dir = d.download.display().to_string();
    let cover =
        protocol::cover_reply(&call(&mut p, protocol::cover(&pride.id, &dir)).unwrap()).unwrap();
    assert_eq!(std::fs::read(d.download.join(&cover)).unwrap(), JPEG);
    assert!(cover.ends_with(".jpg"));
    let Some(Content::File {
        file,
        media_type,
        keep,
    }) = protocol::content_reply(&call(&mut p, protocol::content(&pride.id, &dir, None)).unwrap())
    else {
        panic!()
    };
    assert_eq!(file, "Pride and Prejudice.epub");
    assert_eq!(media_type.as_deref(), Some("application/epub+zip"));
    assert_eq!(keep, protocol::Keep::Library);
    assert_eq!(std::fs::read(d.download.join(&file)).unwrap(), EPUB);

    // The PDF link gives a sign-in page: refused, and no file is left.
    let r = call(
        &mut p,
        protocol::content(&pride.id, &dir, Some("application/pdf")),
    );
    assert_eq!(kind_of(r), ErrorKind::Other);
    assert!(!d.download.join("Pride and Prejudice.pdf").exists());

    // Every catalog request carried the sign-in (the catalog refuses any without it).
    assert!(
        server
            .seen
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r.path.starts_with("/opds/"))
            .count()
            > 5
    );

    // Saved files are the user's only, and hold no password in the item records.
    let items = std::fs::read_to_string(d.data.join("items.json")).unwrap();
    assert!(!items.contains("\"pw\""));

    // Removing the catalog leaves an empty list.
    let r = protocol::action_reply(&call(&mut p, protocol::action("remove", &cat.id)).unwrap());
    assert_eq!(r.removed, std::slice::from_ref(&cat.id));
    let top = protocol::page(&call(&mut p, protocol::list(None, None)).unwrap());
    assert!(top.items.is_empty());
    p.stop();
}

#[test]
fn a_catalog_is_edited_and_removed_through_its_actions() {
    let server = serve(catalog);
    let d = dirs("edit");
    let mut p = start(&d);
    add(&mut p, &format!("{}/opds", server.base));
    let top = protocol::page(&call(&mut p, protocol::list(None, None)).unwrap());
    let cat = top.items[0].clone();
    let edit = cat.actions.iter().find(|a| a.setup).unwrap();
    assert_eq!(edit.id, "edit");
    let remove = cat.actions.iter().find(|a| a.confirm).unwrap();
    assert_eq!(remove.id, "remove");

    // Its fields come back filled in, without the password.
    let SetupReply::Fields(fields) =
        protocol::setup_reply(&call(&mut p, protocol::setup_for(Some(&cat.id), None)).unwrap())
    else {
        panic!("fields expected")
    };
    let value = |id: &str| {
        fields
            .iter()
            .find(|f| f.id == id)
            .and_then(|f| f.value.clone())
    };
    assert_eq!(value("url"), Some(json!(format!("{}/opds", server.base))));
    assert_eq!(value("user"), Some(json!("me")));
    assert_eq!(value("password"), None);

    // A new name, with the password left empty: the saved one is kept, so the feed still opens.
    let a = answers(
        json!({"url": format!("{}/opds", server.base), "title": "Home Books",
        "user": "me", "password": ""}),
    );
    let r =
        protocol::setup_reply(&call(&mut p, protocol::setup_for(Some(&cat.id), Some(&a))).unwrap());
    assert_eq!(r, SetupReply::Done);
    let top = protocol::page(&call(&mut p, protocol::list(None, None)).unwrap());
    assert_eq!(top.items.len(), 1, "changed, not added");
    assert_eq!(top.items[0].id, cat.id);
    assert_eq!(top.items[0].title, "Home Books");
    assert!(call(&mut p, protocol::list(Some(&cat.id), None)).is_ok());

    // An unknown catalog cannot be edited.
    assert_eq!(
        kind_of(call(&mut p, protocol::setup_for(Some("c99"), None))),
        ErrorKind::NotFound
    );

    let r = protocol::action_reply(&call(&mut p, protocol::action("remove", &cat.id)).unwrap());
    assert_eq!(r.removed, vec![cat.id.clone()]);
    let top = protocol::page(&call(&mut p, protocol::list(None, None)).unwrap());
    assert!(top.items.is_empty());
    p.stop();
}

#[test]
fn sign_in_stays_with_its_catalog() {
    // A second server stands for another host: covers there must not get the password.
    let other = serve(|_| Answer::ok("image/jpeg", JPEG));
    let other_base = other.base.clone();
    let server = serve(move |r| {
        if r.path == "/opds" {
            let feed = fixture("calibre-web-books.xml")
                .replace("/opds/cover/1", &format!("{other_base}/c.jpg"));
            if r.authorization.is_none() {
                return Answer::needs_sign_in();
            }
            return Answer::ok("application/atom+xml", feed);
        }
        Answer::status(404)
    });
    let d = dirs("origin");
    let mut p = start(&d);
    add(&mut p, &format!("{}/opds", server.base));
    let top = protocol::page(&call(&mut p, protocol::list(None, None)).unwrap());
    let books =
        protocol::page(&call(&mut p, protocol::list(Some(&top.items[0].id), None)).unwrap());
    let dir = d.download.display().to_string();
    assert!(call(&mut p, protocol::cover(&books.items[0].id, &dir)).is_ok());
    let seen = other.seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert!(
        seen[0].authorization.is_none(),
        "the password went to another host"
    );
    p.stop();
}

#[test]
fn free_catalogs_from_setup_are_saved_without_being_read() {
    let d = dirs("unchecked");
    let mut p = start(&d);
    // Nothing answers at this address: with `check: false` the catalog is saved all the same,
    // under the name given.
    let a = answers(json!({"url": "https://127.0.0.1:9/opds", "title": "Free", "check": false}));
    let r = protocol::setup_reply(&call(&mut p, protocol::setup(Some(&a))).unwrap());
    assert_eq!(r, SetupReply::Done);
    let saved = std::fs::read_to_string(d.data.join("catalogs.json")).unwrap();
    assert!(saved.contains("\"Free\"") && saved.contains("127.0.0.1:9"));
    // The same address again is refused, as for any catalog.
    assert_eq!(
        kind_of(call(&mut p, protocol::setup(Some(&a)))),
        ErrorKind::Other
    );
    // Without `check: false`, the catalog is read first, and nothing answers.
    let b = answers(json!({"url": "https://127.0.0.1:9/other", "title": "Other"}));
    assert!(call(&mut p, protocol::setup(Some(&b))).is_err());
    p.stop();
}

#[test]
fn no_password_over_the_internet_without_encryption() {
    let d = dirs("plain");
    let mut p = start(&d);
    let a = answers(
        json!({"url": "http://books.example.org/opds", "user": "me", "password": "pw", "plain_ok": true}),
    );
    let r = call(&mut p, protocol::setup(Some(&a)));
    assert_eq!(kind_of(r), ErrorKind::Other);
    assert!(!d.data.join("catalogs.json").exists());
    // Typing the address without a scheme means https.
    let a = answers(json!({"url": "not a valid address"}));
    assert_eq!(
        kind_of(call(&mut p, protocol::setup(Some(&a)))),
        ErrorKind::Other
    );
    p.stop();
}

#[test]
fn bad_huge_endless_and_looping() {
    let server = serve(|r| {
        let atom = "application/atom+xml";
        match r.path.as_str() {
            "/root" => Answer::ok(
                atom,
                r#"<feed xmlns="http://www.w3.org/2005/Atom"><title>Traps</title>
                <entry><title>bad</title><link href="/bad" type="application/atom+xml"/></entry>
                <entry><title>json</title><link href="/badjson" type="application/atom+xml"/></entry>
                <entry><title>huge</title><link href="/huge" type="application/atom+xml"/></entry>
                <entry><title>loop</title><link href="/loop" type="application/atom+xml"/></entry>
                <entry><title>self</title><link href="/self" type="application/atom+xml"/></entry>
                <entry><title>endless</title><link href="/endless/0" type="application/atom+xml"/></entry>
                </feed>"#,
            ),
            "/bad" => Answer::ok(
                atom,
                "<feed xmlns=\"http://www.w3.org/2005/Atom\"><entry><title>",
            ),
            "/badjson" => Answer::ok(
                "application/opds+json",
                "{\"metadata\": {\"title\": \"x\"}, \"publications\": [{",
            ),
            "/huge" => Answer::ok(atom, vec![b' '; 17 * 1024 * 1024]),
            "/loop" => Answer::redirect("/loop"),
            "/self" => Answer::ok(
                atom,
                r#"<feed xmlns="http://www.w3.org/2005/Atom"><link rel="next" href="/self"/>
                <entry><title>t</title><link rel="http://opds-spec.org/acquisition" href="/b" type="application/epub+zip"/></entry></feed>"#,
            ),
            p if p.starts_with("/endless/") => {
                let n: u64 = p.trim_start_matches("/endless/").parse().unwrap_or(0);
                Answer::ok(
                    atom,
                    format!(
                        r#"<feed xmlns="http://www.w3.org/2005/Atom"><link rel="next" href="/endless/{}"/>
                    <entry><title>t{n}</title><link rel="http://opds-spec.org/acquisition" href="/b{n}" type="application/epub+zip"/></entry></feed>"#,
                        n + 1
                    ),
                )
            }
            _ => Answer::status(404),
        }
    });
    let d = dirs("traps");
    let mut p = start(&d);
    let a = answers(json!({"url": format!("{}/root", server.base)}));
    assert_eq!(
        protocol::setup_reply(&call(&mut p, protocol::setup(Some(&a))).unwrap()),
        SetupReply::Done
    );
    let top = protocol::page(&call(&mut p, protocol::list(None, None)).unwrap());
    let root = protocol::page(&call(&mut p, protocol::list(Some(&top.items[0].id), None)).unwrap());
    let folder = |t: &str| root.items.iter().find(|i| i.title == t).unwrap().id.clone();

    assert_eq!(
        kind_of(call(&mut p, protocol::list(Some(&folder("bad")), None))),
        ErrorKind::Other
    );
    assert_eq!(
        kind_of(call(&mut p, protocol::list(Some(&folder("json")), None))),
        ErrorKind::Other
    );
    assert_eq!(
        kind_of(call(&mut p, protocol::list(Some(&folder("huge")), None))),
        ErrorKind::Limit
    );
    assert_eq!(
        kind_of(call(&mut p, protocol::list(Some(&folder("loop")), None))),
        ErrorKind::Other
    );
    // A page whose next page is itself ends there.
    let s = protocol::page(&call(&mut p, protocol::list(Some(&folder("self")), None)).unwrap());
    assert_eq!(s.items.len(), 1);
    assert!(s.next.is_none());
    // Endless next links stop after the page limit.
    let e = protocol::page(&call(&mut p, protocol::list(Some(&folder("endless")), None)).unwrap());
    let next: Value = serde_json::from_str(e.next.as_deref().unwrap()).unwrap();
    let mut last = next.clone();
    last["n"] = json!(koreink_opds::plugin::MAX_PAGES - 1);
    let end = protocol::page(&call(&mut p, protocol::list(None, Some(&last.to_string()))).unwrap());
    assert_eq!(end.items.len(), 1);
    assert!(end.next.is_none());
    // The plugin is still fine.
    assert!(call(&mut p, protocol::list(None, None)).is_ok());
    p.stop();
}

#[test]
fn cancel_stops_a_download() {
    let server = serve(|r| {
        if r.path == "/slow.epub" {
            std::thread::sleep(Duration::from_secs(20));
        }
        Answer::ok(
            "application/atom+xml",
            r#"<feed xmlns="http://www.w3.org/2005/Atom"><entry><title>Slow</title><id>s</id>
            <link rel="http://opds-spec.org/acquisition" href="/slow.epub" type="application/epub+zip"/></entry></feed>"#,
        )
    });
    let d = dirs("cancel");
    let mut p = start(&d);
    let a = answers(json!({"url": format!("{}/opds", server.base)}));
    assert!(call(&mut p, protocol::setup(Some(&a))).is_ok());
    let top = protocol::page(&call(&mut p, protocol::list(None, None)).unwrap());
    let books =
        protocol::page(&call(&mut p, protocol::list(Some(&top.items[0].id), None)).unwrap());
    let canceller = p.canceller();
    let dir = d.download.display().to_string();
    let started = std::time::Instant::now();
    let r = p.call(
        protocol::content(&books.items[0].id, &dir, None),
        |_, _| {},
        |id| {
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(500));
                canceller.cancel(id);
            });
        },
    );
    assert!(matches!(r, Err(RunError::Cancelled)));
    // The plugin stops the transfer and answers the next request soon after.
    assert!(call(&mut p, protocol::list(None, None)).is_ok());
    assert!(started.elapsed() < Duration::from_secs(10));
    assert!(!PathBuf::from(&dir).join("Slow.epub").exists());
    p.stop();
}
