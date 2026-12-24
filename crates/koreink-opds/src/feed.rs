// SPDX-License-Identifier: MIT OR Apache-2.0
//! OPDS feeds, both versions, read into one model: OPDS 1.2 (Atom XML) and OPDS 2.0 (JSON).
//!
//! Every link is resolved against the address the feed was read from. Anything missing or odd is
//! skipped rather than refused, because catalogs differ; a feed that is not a feed at all is an
//! error.

use serde_json::Value;

use crate::url::Url;
use crate::xml::{self, Element};

const ATOM: &str = "http://www.w3.org/2005/Atom";
const DC_TERMS: &str = "http://purl.org/dc/terms/";
const DC_ELEMENTS: &str = "http://purl.org/dc/elements/1.1/";
const OPDS: &str = "http://opds-spec.org/2010/catalog";
const OPENSEARCH: &str = "http://a9.com/-/spec/opensearch/1.1/";

/// Longest title kept.
const MAX_TITLE: usize = 500;
/// Longest description kept.
const MAX_SUMMARY: usize = 2000;
/// Most entries read from one feed. A longer feed is cut, and says so.
pub const MAX_ENTRIES: usize = 10_000;

/// One page of a catalog.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Feed {
    /// Its title.
    pub title: Option<String>,
    /// Entries in order: folders and books.
    pub entries: Vec<Entry>,
    /// The next page.
    pub next: Option<Url>,
    /// How to search this catalog, when it says.
    pub search: Option<Search>,
    /// True when entries past [`MAX_ENTRIES`] were left out.
    pub cut: bool,
}

/// How a catalog is searched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Search {
    /// An OpenSearch description to read first (OPDS 1.2).
    Description(Url),
    /// An address with `{searchTerms}` in it (OPDS 1.2).
    Terms(String),
    /// An address template with `{?query}` or `{query}` (OPDS 2.0).
    Query(String),
}

/// A folder or a book.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Entry {
    /// The catalog's own id for it, when given.
    pub id: Option<String>,
    /// Title.
    pub title: String,
    /// Authors, in order.
    pub authors: Vec<String>,
    /// Description as plain text.
    pub summary: Option<String>,
    /// RFC 3339 date of publication or change.
    pub date: Option<String>,
    /// Language, BCP 47.
    pub lang: Option<String>,
    /// Series and place in it.
    pub series: Option<(String, Option<f64>)>,
    /// For a folder: the feed it opens.
    pub folder: Option<Url>,
    /// For a book: the files offered.
    pub files: Vec<File>,
    /// Full-size cover.
    pub cover: Option<Url>,
    /// Small cover.
    pub thumbnail: Option<Url>,
}

/// One file offered for a book.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    /// Where to get it.
    pub url: Url,
    /// Its media type, without parameters, lower case.
    pub media_type: String,
    /// Its size, when given.
    pub size: Option<u64>,
}

/// Why a feed could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedError {
    /// Neither OPDS 1.2 nor OPDS 2.0.
    NotAFeed,
    /// Over the limits.
    TooBig,
}

/// Read a feed from `body`, found at `base`. `media_type` is the server's, if it gave one.
pub fn parse(body: &str, base: &Url, media_type: Option<&str>) -> Result<Feed, FeedError> {
    let t = body.trim_start_matches('\u{feff}').trim_start();
    let json = match media_type {
        Some(m) if m.contains("json") => true,
        Some(m) if m.contains("xml") => false,
        _ => t.starts_with('{'),
    };
    if json {
        parse_json(t, base)
    } else {
        parse_atom(t, base)
    }
}

/// True when a media type names a book file that readers open (docs/07).
pub fn is_book_type(media_type: &str) -> bool {
    matches!(
        media_type,
        "application/epub+zip"
            | "application/kepub+zip"
            | "application/pdf"
            | "application/x-fictionbook+xml"
            | "application/x-zip-compressed-fb2"
            | "application/fb2+zip"
            | "application/x-mobipocket-ebook"
            | "application/vnd.amazon.ebook"
            | "application/x-mobi8-ebook"
            | "image/vnd.djvu"
            | "image/x-djvu"
            | "application/vnd.comicbook+zip"
            | "application/x-cbz"
            | "application/x-cbr"
            | "application/vnd.comicbook-rar"
            | "application/rtf"
            | "text/plain"
    )
}

/// Order of choice among a book's files: EPUB, then PDF, then the rest as the feed lists them
/// (docs/12).
pub fn preference(media_type: &str) -> u8 {
    match media_type {
        "application/epub+zip" => 0,
        "application/kepub+zip" => 1,
        "application/pdf" => 2,
        _ => 3,
    }
}

/// A file name ending for a media type.
pub fn extension(media_type: &str) -> &'static str {
    match media_type {
        "application/epub+zip" => "epub",
        "application/kepub+zip" => "kepub.epub",
        "application/pdf" => "pdf",
        "application/x-fictionbook+xml" => "fb2",
        "application/x-zip-compressed-fb2" | "application/fb2+zip" => "fb2.zip",
        "application/x-mobipocket-ebook" => "mobi",
        "application/vnd.amazon.ebook" | "application/x-mobi8-ebook" => "azw3",
        "image/vnd.djvu" | "image/x-djvu" => "djvu",
        "application/vnd.comicbook+zip" | "application/x-cbz" => "cbz",
        "application/x-cbr" | "application/vnd.comicbook-rar" => "cbr",
        "application/rtf" => "rtf",
        "text/plain" => "txt",
        _ => "bin",
    }
}

/// A media type without parameters, lower case.
pub fn bare_type(t: &str) -> String {
    t.split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

fn cut(mut s: String, max: usize) -> String {
    if s.len() > max {
        let mut end = max;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        s.truncate(end);
        s.push('…');
    }
    s
}

/// A title without a reading-state mark in front, such as the circles Kavita adds (unread, part
/// read, read). The library keeps its own state, so the mark would only be noise.
pub fn clean_title(s: String) -> String {
    const MARKS: [char; 8] = ['⭘', '◔', '◑', '◕', '⬤', '●', '○', '◯'];
    match s.strip_prefix(MARKS) {
        Some(rest) if rest.starts_with(' ') => rest.trim_start().to_owned(),
        _ => s,
    }
}

fn non_empty(s: String) -> Option<String> {
    if s.is_empty() { None } else { Some(s) }
}

/// A date that is RFC 3339, or starts like one with a full day.
fn date(s: &str) -> Option<String> {
    let s = s.trim();
    let b = s.as_bytes();
    let ok = b.len() >= 10
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[7] == b'-'
        && b[8..10].iter().all(u8::is_ascii_digit);
    if !ok {
        return None;
    }
    if b.len() == 10 {
        return Some(format!("{s}T00:00:00Z")); // text-check: not for people (a date)
    }
    if s.len() <= 40
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-:.+".contains(c))
    {
        Some(s.to_owned())
    } else {
        None
    }
}

/// Plain text from HTML: tags removed, the common references resolved. Block tags end a run of
/// words; inline tags such as `<em>` do not.
pub fn strip_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut tag: Option<String> = None;
    for c in html.chars() {
        match (&mut tag, c) {
            (None, '<') => tag = Some(String::new()),
            (Some(t), '>') => {
                let name: String = t
                    .trim_start_matches('/')
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric())
                    .collect::<String>()
                    .to_ascii_lowercase();
                if !crate::xml::is_inline(&name) {
                    out.push(' ');
                }
                tag = None;
            }
            (Some(t), c) => {
                if t.len() < 16 {
                    t.push(c);
                }
            }
            (None, c) => out.push(c),
        }
    }
    let out = out
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&");
    xml::squeeze(&out)
}

// ------------------------------------------------------------------------------------ OPDS 1.2

fn parse_atom(body: &str, base: &Url) -> Result<Feed, FeedError> {
    let root = xml::parse(body).map_err(|e| match e {
        xml::XmlError::TooBig => FeedError::TooBig,
        xml::XmlError::Broken => FeedError::NotAFeed,
    })?;
    if root.ns != ATOM || root.name != "feed" {
        return Err(FeedError::NotAFeed);
    }
    let mut feed = Feed {
        title: root
            .first(ATOM, "title")
            .map(Element::text)
            .and_then(non_empty)
            .map(|t| cut(t, MAX_TITLE)),
        ..Feed::default()
    };
    for link in root.all(ATOM, "link") {
        let Some(url) = link.attr("href").and_then(|h| base.join(h)) else {
            continue;
        };
        let rel = link.attr("rel").unwrap_or("");
        let ty = bare_type(link.attr("type").unwrap_or(""));
        match rel {
            "next" if feed.next.is_none() => feed.next = Some(url),
            "search" if feed.search.is_none() => {
                if ty == "application/opensearchdescription+xml" {
                    feed.search = Some(Search::Description(url));
                } else if let Some(h) = link.attr("href")
                    && h.contains("{searchTerms}")
                {
                    // Joining would encode the braces; join the part before them instead.
                    feed.search = template(base, h, "{searchTerms}").map(Search::Terms);
                }
            }
            _ => {}
        }
    }
    for e in root.all(ATOM, "entry") {
        if feed.entries.len() >= MAX_ENTRIES {
            feed.cut = true;
            break;
        }
        if let Some(entry) = atom_entry(e, base) {
            feed.entries.push(entry);
        }
    }
    Ok(feed)
}

/// Resolve a template whose placeholder must survive joining.
fn template(base: &Url, href: &str, placeholder: &str) -> Option<String> {
    let marker = "KOREINKPLACEHOLDER";
    let joined = base.join(&href.replace(placeholder, marker))?;
    let s = joined.to_string();
    s.contains(marker).then(|| s.replace(marker, placeholder))
}

fn atom_entry(e: &Element, base: &Url) -> Option<Entry> {
    let title = e
        .first(ATOM, "title")
        .map(Element::text)
        .unwrap_or_default();
    let mut entry = Entry {
        id: e.first(ATOM, "id").map(Element::text).and_then(non_empty),
        title: cut(clean_title(title), MAX_TITLE),
        ..Entry::default()
    };
    for a in e.all(ATOM, "author") {
        if let Some(name) = a.first(ATOM, "name").map(Element::text).and_then(non_empty) {
            entry.authors.push(cut(name, MAX_TITLE));
        }
        if entry.authors.len() >= 20 {
            break;
        }
    }
    let summary = e
        .first(ATOM, "summary")
        .or_else(|| e.first(ATOM, "content"))
        .map(|s| match s.attr("type") {
            Some("html") => strip_html(&s.text()),
            _ => s.text(),
        })
        .and_then(non_empty);
    entry.summary = summary.map(|s| cut(s, MAX_SUMMARY));
    entry.date = [
        e.first(DC_TERMS, "issued"),
        e.first(DC_ELEMENTS, "date"),
        e.first(ATOM, "published"),
        e.first(ATOM, "updated"),
    ]
    .into_iter()
    .flatten()
    .find_map(|d| date(&d.text()));
    entry.lang = e
        .first(DC_TERMS, "language")
        .or_else(|| e.first(DC_ELEMENTS, "language"))
        .map(Element::text)
        .filter(|l| l.len() <= 35 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    for link in e.all(ATOM, "link") {
        let Some(url) = link.attr("href").and_then(|h| base.join(h)) else {
            continue;
        };
        let rel = link.attr("rel").unwrap_or("");
        let ty = bare_type(link.attr("type").unwrap_or(""));
        if rel == "http://opds-spec.org/acquisition"
            || rel == "http://opds-spec.org/acquisition/open-access"
        {
            // An indirect acquisition (a ticket or a page) is not a book file.
            if is_book_type(&ty) && link.first(OPDS, "indirectAcquisition").is_none() {
                entry.files.push(File {
                    url,
                    media_type: ty,
                    size: link.attr("length").and_then(|l| l.trim().parse().ok()),
                });
            }
        } else if rel.starts_with("http://opds-spec.org/acquisition") {
            // Buying, borrowing, samples and subscriptions are left for later (docs/12).
        } else if rel == "http://opds-spec.org/image" || rel == "http://opds-spec.org/cover" {
            entry.cover.get_or_insert(url);
        } else if rel == "http://opds-spec.org/image/thumbnail"
            || rel == "http://opds-spec.org/thumbnail"
        {
            entry.thumbnail.get_or_insert(url);
        } else if ty == "application/atom+xml"
            && !matches!(
                rel,
                "self" | "related" | "alternate" | "up" | "start" | "search"
            )
            && !rel.starts_with("http://opds-spec.org/sort")
            && !rel.starts_with("http://opds-spec.org/facet")
        {
            entry.folder.get_or_insert(url);
        }
    }
    entry.files.sort_by_key(|f| preference(&f.media_type));
    entry.files.dedup_by(|a, b| a.media_type == b.media_type);
    if entry.folder.is_some() && !entry.files.is_empty() {
        entry.folder = None;
    }
    (entry.folder.is_some() || !entry.files.is_empty()).then_some(entry)
}

/// Read an OpenSearch description and return the template for Atom results.
pub fn opensearch(body: &str, base: &Url) -> Option<String> {
    let root = xml::parse(body).ok()?;
    if root.name != "OpenSearchDescription" {
        return None;
    }
    let mut best: Option<(u8, String)> = None;
    for u in root
        .elements()
        .filter(|e| e.name == "Url" && (e.ns == OPENSEARCH || e.ns.is_empty()))
    {
        let Some(t) = u.attr("template") else {
            continue;
        };
        if !t.contains("{searchTerms}") {
            continue;
        }
        let ty = bare_type(u.attr("type").unwrap_or(""));
        let rank = if ty == "application/atom+xml" { 0 } else { 1 };
        if best.as_ref().is_none_or(|(r, _)| rank < *r)
            && let Some(resolved) = template(base, t, "{searchTerms}")
        {
            best = Some((rank, resolved));
        }
    }
    best.map(|(_, t)| t)
}

/// Fill a search template with the query. Optional OpenSearch parameters are dropped.
pub fn fill(template: &str, query: &str) -> Option<Url> {
    let q = crate::url::encode_query_value(query);
    let mut s = template.replace("{searchTerms}", &q);
    if let Some(start) = s.find("{?") {
        // RFC 6570 form query: {?query,other}
        let end = s[start..].find('}')? + start;
        let names: Vec<&str> = s[start + 2..end].split(',').map(str::trim).collect();
        let mut parts = Vec::new();
        for n in &names {
            if *n == "query" || *n == "title" {
                parts.push(format!("{n}={q}"));
                break;
            }
        }
        let joiner = if s[..start].contains('?') { "&" } else { "?" };
        let filled = if parts.is_empty() {
            String::new()
        } else {
            format!("{joiner}{}", parts.join("&"))
        };
        s.replace_range(start..=end, &filled);
    }
    s = s.replace("{query}", &q);
    // Remaining optional parameters, such as {startPage?}, become empty.
    while let Some(start) = s.find('{') {
        let end = s[start..].find('}')? + start;
        s.replace_range(start..=end, "");
    }
    Url::parse(&s)
}

// ------------------------------------------------------------------------------------ OPDS 2.0

fn parse_json(body: &str, base: &Url) -> Result<Feed, FeedError> {
    let v: Value = serde_json::from_str(body).map_err(|_| FeedError::NotAFeed)?;
    let Some(obj) = v.as_object() else {
        return Err(FeedError::NotAFeed);
    };
    if !obj.contains_key("metadata")
        || !(obj.contains_key("links")
            || obj.contains_key("navigation")
            || obj.contains_key("publications")
            || obj.contains_key("groups"))
    {
        return Err(FeedError::NotAFeed);
    }
    let mut feed = Feed {
        title: v
            .pointer("/metadata/title")
            .and_then(lang_text)
            .map(|t| cut(t, MAX_TITLE)),
        ..Feed::default()
    };
    for l in links(&v, "links") {
        let Some(url) = l.get("href").and_then(Value::as_str) else {
            continue;
        };
        let templated = l.get("templated").and_then(Value::as_bool).unwrap_or(false);
        if has_rel(l, "next") && feed.next.is_none() {
            feed.next = base.join(url);
        } else if has_rel(l, "search") && feed.search.is_none() && templated {
            let t = template(base, url, "{?query}").or_else(|| template(base, url, "{query}"));
            feed.search = t.map(Search::Query);
        }
    }
    let add = |feed: &mut Feed, entry: Option<Entry>| {
        if feed.entries.len() >= MAX_ENTRIES {
            feed.cut = true;
        } else if let Some(e) = entry {
            feed.entries.push(e);
        }
    };
    for n in links(&v, "navigation") {
        add(&mut feed, json_folder(n, base));
    }
    for p in links(&v, "publications") {
        add(&mut feed, json_publication(p, base));
    }
    for g in links(&v, "groups") {
        for n in links(g, "navigation") {
            add(&mut feed, json_folder(n, base));
        }
        for p in links(g, "publications") {
            add(&mut feed, json_publication(p, base));
        }
    }
    Ok(feed)
}

fn links<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    v.get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MAX_ENTRIES + 1)
}

fn has_rel(link: &Value, rel: &str) -> bool {
    match link.get("rel") {
        Some(Value::String(s)) => s == rel,
        Some(Value::Array(a)) => a.iter().any(|r| r.as_str() == Some(rel)),
        _ => false,
    }
}

/// A string, or a map of languages to strings (the first one is taken).
fn lang_text(v: &Value) -> Option<String> {
    let s = match v {
        Value::String(s) => s.clone(),
        Value::Object(m) => m.values().find_map(Value::as_str)?.to_owned(),
        _ => return None,
    };
    non_empty(xml::squeeze(&s))
}

fn json_folder(n: &Value, base: &Url) -> Option<Entry> {
    let url = base.join(n.get("href")?.as_str()?)?;
    let title = n.get("title").and_then(lang_text).unwrap_or_default();
    Some(Entry {
        id: None,
        title: cut(clean_title(title), MAX_TITLE),
        folder: Some(url),
        ..Entry::default()
    })
}

fn contributors(v: Option<&Value>) -> Vec<String> {
    let one = |c: &Value| match c {
        Value::String(_) => lang_text(c),
        Value::Object(_) => c.get("name").and_then(lang_text),
        _ => None,
    };
    match v {
        Some(Value::Array(a)) => a
            .iter()
            .take(20)
            .filter_map(one)
            .map(|s| cut(s, MAX_TITLE))
            .collect(),
        Some(c) => one(c).map(|s| cut(s, MAX_TITLE)).into_iter().collect(),
        None => Vec::new(),
    }
}

fn json_publication(p: &Value, base: &Url) -> Option<Entry> {
    let m = p.get("metadata")?;
    let mut entry = Entry {
        id: m
            .get("identifier")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .and_then(non_empty),
        title: cut(
            clean_title(m.get("title").and_then(lang_text).unwrap_or_default()),
            MAX_TITLE,
        ),
        // Some servers (Komga) name everyone a `contributor` when the role is not known.
        authors: Some(contributors(m.get("author")))
            .filter(|a| !a.is_empty())
            .unwrap_or_else(|| contributors(m.get("contributor"))),
        summary: m
            .get("description")
            .and_then(Value::as_str)
            .map(strip_html)
            .and_then(non_empty)
            .map(|s| cut(s, MAX_SUMMARY)),
        date: ["published", "modified"]
            .iter()
            .find_map(|k| m.get(*k).and_then(Value::as_str).and_then(date)),
        lang: match m.get("language") {
            Some(Value::String(s)) => Some(s.clone()),
            Some(Value::Array(a)) => a.first().and_then(Value::as_str).map(str::to_owned),
            _ => None,
        }
        .filter(|l| l.len() <= 35 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')),
        ..Entry::default()
    };
    let series = m.pointer("/belongsTo/series").map(|s| match s {
        Value::Array(a) => a.first().cloned().unwrap_or(Value::Null),
        other => other.clone(),
    });
    if let Some(s) = series {
        let name = match &s {
            Value::String(_) => lang_text(&s),
            _ => s.get("name").and_then(lang_text),
        };
        if let Some(name) = name {
            entry.series = Some((
                cut(name, MAX_TITLE),
                s.get("position").and_then(Value::as_f64),
            ));
        }
    }
    for l in links(p, "links") {
        let Some(url) = l
            .get("href")
            .and_then(Value::as_str)
            .and_then(|h| base.join(h))
        else {
            continue;
        };
        let ty = bare_type(l.get("type").and_then(Value::as_str).unwrap_or(""));
        let direct = l.pointer("/properties/indirectAcquisition").is_none();
        if (has_rel(l, "http://opds-spec.org/acquisition")
            || has_rel(l, "http://opds-spec.org/acquisition/open-access"))
            && direct
            && is_book_type(&ty)
        {
            entry.files.push(File {
                url,
                media_type: ty,
                size: None,
            });
        }
    }
    let mut images: Vec<(u64, Url)> = links(p, "images")
        .filter_map(|i| {
            let url = base.join(i.get("href")?.as_str()?)?;
            let w = i.get("width").and_then(Value::as_u64).unwrap_or(0);
            Some((w, url))
        })
        .collect();
    images.sort_by_key(|(w, _)| *w);
    // The smallest is the thumbnail, the largest the cover; sizes left out count as large.
    entry.thumbnail = images
        .iter()
        .find(|(w, _)| *w > 0)
        .or(images.first())
        .map(|(_, u)| u.clone());
    entry.cover = images.last().map(|(_, u)| u.clone());
    entry.files.sort_by_key(|f| preference(&f.media_type));
    entry.files.dedup_by(|a, b| a.media_type == b.media_type);
    (!entry.files.is_empty()).then_some(entry)
}
