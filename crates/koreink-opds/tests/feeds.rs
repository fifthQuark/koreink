// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reading feeds shaped like those of Calibre-Web, Kavita and Komga, and feeds that are broken,
//! huge or hostile (docs/12, "Acceptance checks").
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use koreink_opds::feed::{self, FeedError, Search};
use koreink_opds::url::Url;

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!("{}/tests/feeds/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn base(s: &str) -> Url {
    Url::parse(s).unwrap()
}

#[test]
fn calibre_web_navigation_and_search() {
    let b = base("https://books.example/opds");
    let f = feed::parse(
        &fixture("calibre-web-root.xml"),
        &b,
        Some("application/atom+xml"),
    )
    .unwrap();
    assert_eq!(f.title.as_deref(), Some("Calibre-Web"));
    assert_eq!(f.entries.len(), 2);
    assert_eq!(f.entries[0].title, "Alphabetical Books");
    assert_eq!(
        f.entries[0].folder.as_ref().map(Url::to_string).as_deref(),
        Some("https://books.example/opds/books")
    );
    // The OpenSearch description comes first in the feed, so it is used.
    assert_eq!(
        f.search,
        Some(Search::Description(base("https://books.example/opds/osd")))
    );
    let t = feed::opensearch(
        &fixture("calibre-web-osd.xml"),
        &base("https://books.example/opds/osd"),
    )
    .unwrap();
    assert_eq!(
        t,
        "https://books.example/opds/search?query={searchTerms}&page={startPage?}"
    );
    assert_eq!(
        feed::fill(&t, "war & peace")
            .map(|u| u.to_string())
            .as_deref(),
        Some("https://books.example/opds/search?query=war%20%26%20peace&page=")
    );
}

#[test]
fn calibre_web_books() {
    let b = base("https://books.example/opds/books");
    let f = feed::parse(&fixture("calibre-web-books.xml"), &b, None).unwrap();
    assert_eq!(
        f.next.as_ref().map(Url::to_string).as_deref(),
        Some("https://books.example/opds/books?offset=2")
    );
    let p = &f.entries[0];
    assert_eq!(p.title, "Pride and Prejudice");
    assert_eq!(p.authors, ["Jane Austen"]);
    assert_eq!(p.lang.as_deref(), Some("en"));
    assert_eq!(p.date.as_deref(), Some("1813-01-28T00:00:00Z"));
    assert_eq!(p.summary.as_deref(), Some("A novel of manners."));
    // EPUB is preferred over PDF, whatever order the feed lists them in.
    let types: Vec<&str> = p.files.iter().map(|f| f.media_type.as_str()).collect();
    assert_eq!(types, ["application/epub+zip", "application/pdf"]);
    assert_eq!(p.files[0].size, Some(4321));
    assert!(p.thumbnail.is_some() && p.cover.is_some());
    // A buy link is not a file.
    assert_eq!(f.entries[1].files.len(), 1);
    assert_eq!(f.entries[1].title, "吾輩は猫である");
}

#[test]
fn kavita_keys_and_page_streams() {
    let b = base("http://192.168.1.5:5000/api/opds/f00d-secret-key/series/1");
    let f = feed::parse(&fixture("kavita-series.xml"), &b, Some("application/xml")).unwrap();
    assert_eq!(f.entries.len(), 2);
    let v = &f.entries[0];
    assert_eq!(
        v.title, "Volume 1",
        "Kavita's unread mark is not part of the title"
    );
    assert_eq!(v.files.len(), 1, "the page stream is not a file");
    assert_eq!(
        v.files[0].url.to_string(),
        "http://192.168.1.5:5000/api/opds/f00d-secret-key/series/1/volume/2/chapter/3/download/Dune%201.epub"
    );
    assert!(f.entries[1].folder.is_some());
}

#[test]
fn komga_opds2() {
    let b = base("https://komga.example/opds/v2/catalog");
    let f = feed::parse(&fixture("komga-v2.json"), &b, Some("application/opds+json")).unwrap();
    assert_eq!(f.title.as_deref(), Some("Komga"));
    assert_eq!(
        f.search,
        Some(Search::Query(
            "https://komga.example/opds/v2/search{?query}".into()
        ))
    );
    let Some(Search::Query(t)) = &f.search else {
        panic!()
    };
    assert_eq!(
        feed::fill(t, "saga").map(|u| u.to_string()).as_deref(),
        Some("https://komga.example/opds/v2/search?query=saga")
    );
    assert_eq!(
        f.entries.len(),
        2,
        "one folder and one book; the ticket-only book is left out"
    );
    let book = &f.entries[1];
    assert_eq!(book.title, "Saga 1");
    assert_eq!(book.authors, ["Brian K. Vaughan", "Fiona Staples"]);
    assert_eq!(book.series, Some(("Saga".into(), Some(1.0))));
    assert_eq!(book.summary.as_deref(), Some("Space opera."));
    assert_eq!(book.files[0].media_type, "application/epub+zip");
    assert_eq!(book.files.len(), 2, "borrowing is left for later");
    assert!(
        book.thumbnail
            .as_ref()
            .is_some_and(|u| u.path.ends_with("thumbnail"))
    );
    assert!(
        book.cover
            .as_ref()
            .is_some_and(|u| u.path.ends_with("cover"))
    );
}

#[test]
fn not_feeds() {
    let b = base("https://x.example/");
    for body in [
        "",
        "<html><body>Sign in</body></html>",
        "<feed xmlns=\"http://www.w3.org/2005/Atom\"><entry>",
        "{\"error\": \"nope\"}",
        "{\"metadata\": {}, \"links\": [",
        "[1,2,3]",
        "\u{0}\u{1}\u{2}",
    ] {
        assert_eq!(
            feed::parse(body, &b, None),
            Err(FeedError::NotAFeed),
            "{body:?}"
        );
    }
}

#[test]
fn hostile_feeds() {
    let b = base("https://x.example/");
    // Many entries: cut at the limit, and said so.
    let entry = "<entry><title>t</title><link rel=\"http://opds-spec.org/acquisition\" href=\"/b\" type=\"application/epub+zip\"/></entry>";
    let big = format!(
        "<feed xmlns=\"http://www.w3.org/2005/Atom\">{}</feed>",
        entry.repeat(feed::MAX_ENTRIES + 5)
    );
    let f = feed::parse(&big, &b, None).unwrap();
    assert_eq!(f.entries.len(), feed::MAX_ENTRIES);
    assert!(f.cut);
    // Links to other schemes and to user details are dropped.
    let odd = r#"<feed xmlns="http://www.w3.org/2005/Atom"><entry><title>t</title>
        <link rel="http://opds-spec.org/acquisition" href="file:///etc/passwd" type="application/epub+zip"/>
        <link rel="http://opds-spec.org/acquisition" href="javascript:alert(1)" type="application/pdf"/>
        <link rel="http://opds-spec.org/acquisition" href="http://me:pw@x.example/b" type="application/epub+zip"/>
        </entry></feed>"#;
    assert!(feed::parse(odd, &b, None).unwrap().entries.is_empty());
    // A huge title is shortened.
    let long = format!(
        "<feed xmlns=\"http://www.w3.org/2005/Atom\"><title>{}</title></feed>",
        "a".repeat(100_000)
    );
    assert!(feed::parse(&long, &b, None).unwrap().title.unwrap().len() < 600);
    // Deep JSON is refused by the parser's own limit, not a crash.
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    assert_eq!(
        feed::parse(&deep, &b, Some("application/opds+json")),
        Err(FeedError::NotAFeed)
    );
}
