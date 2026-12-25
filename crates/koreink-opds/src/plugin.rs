// SPDX-License-Identifier: MIT OR Apache-2.0
//! The plugin side of protocol 1 (docs/13) for OPDS: `hello`, `setup` (add a catalog), `list`,
//! `search`, `cover`, `content`, `action` (remove a catalog) and `cancel`.
//!
//! The top of the list is the catalogs the person added, each a folder. Requests are answered one
//! at a time; a helper thread reads input so that `cancel` stops a transfer in progress.

use std::collections::HashSet;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use koreink_text::{Text, tr};
use serde_json::{Map, Value, json};
use unic_langid::LanguageIdentifier;

use crate::feed::{self, Entry, Feed, FeedError, Search};
use crate::http::{self, HttpError, Sink, Watch};
use crate::store::{Catalog, Record, Store};
use crate::url::Url;

/// Longest input line, as in docs/13.
pub const MAX_LINE: usize = 4 * 1024 * 1024;
/// Items in one answer (docs/13, "Limits").
pub const PAGE: usize = 200;
/// Feed pages followed in one folder before `next` stops being offered, against endless links.
pub const MAX_PAGES: u64 = 1000;
/// Time between progress messages, well under the host's 30 seconds.
const TICK: Duration = Duration::from_secs(5);

/// An error answer: kind and message for the person.
struct Fail {
    kind: &'static str,
    message: String,
}

type Answer = Result<Value, Fail>;

struct Ctx {
    text: Text,
    store: Option<Store>,
    download: Option<PathBuf>,
    cancelled: Arc<Mutex<HashSet<u64>>>,
}

/// Run the plugin until its input ends.
pub fn run(input: impl BufRead + Send + 'static, mut output: impl Write) {
    let cancelled = Arc::new(Mutex::new(HashSet::new()));
    let requests = read_input(input, Arc::clone(&cancelled));
    let mut ctx = Ctx {
        text: Text::english(),
        store: None,
        download: None,
        cancelled,
    };
    while let Ok(msg) = requests.recv() {
        let Some(id) = msg.get("id").and_then(Value::as_u64) else {
            continue;
        };
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let answer = handle(&mut ctx, id, method, &msg, &mut output);
        let line = match answer {
            Ok(v) => json!({"id": id, "ok": v}),
            Err(f) => json!({"id": id, "error": {"kind": f.kind, "message": f.message}}),
        };
        if send(&mut output, &line).is_err() {
            return;
        }
        if let Ok(mut c) = ctx.cancelled.lock() {
            c.remove(&id);
        }
    }
}

fn send(out: &mut impl Write, v: &Value) -> std::io::Result<()> {
    let mut s = v.to_string();
    s.push('\n');
    out.write_all(s.as_bytes())?;
    out.flush()
}

/// Read lines on a helper thread. `cancel` marks its request at once, then is answered in turn.
fn read_input(
    mut input: impl BufRead + Send + 'static,
    cancelled: Arc<Mutex<HashSet<u64>>>,
) -> Receiver<Value> {
    let (tx, rx) = channel();
    let _ = std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || {
            let mut buf = Vec::new();
            loop {
                buf.clear();
                let n = match std::io::Read::take(&mut input, MAX_LINE as u64 + 1)
                    .read_until(b'\n', &mut buf)
                {
                    Ok(0) | Err(_) => return,
                    Ok(n) => n,
                };
                if n > MAX_LINE && buf.last() != Some(&b'\n') {
                    // Too long: skip the rest of it.
                    let mut rest = Vec::new();
                    if input.read_until(b'\n', &mut rest).is_err() {
                        return;
                    }
                    continue;
                }
                let Ok(v) = serde_json::from_slice::<Value>(&buf) else {
                    continue;
                };
                if v.get("method").and_then(Value::as_str) == Some("cancel")
                    && let Some(r) = v.get("request").and_then(Value::as_u64)
                    && let Ok(mut c) = cancelled.lock()
                {
                    c.insert(r);
                }
                if tx.send(v).is_err() {
                    return;
                }
            }
        });
    rx
}

/// Progress messages and cancelling for one request.
struct Progress<'a, W: Write> {
    id: u64,
    out: &'a mut W,
    text: String,
    last: Instant,
    cancelled: &'a Mutex<HashSet<u64>>,
}

impl<W: Write> Watch for Progress<'_, W> {
    fn tick(&mut self, done: u64, total: Option<u64>) -> bool {
        if self
            .cancelled
            .lock()
            .map(|c| c.contains(&self.id))
            .unwrap_or(false)
        {
            return false;
        }
        if self.last.elapsed() >= TICK {
            self.last = Instant::now();
            let mut p = Map::new();
            p.insert("text".into(), Value::String(self.text.clone()));
            if let Some(t) = total.filter(|t| *t > 0) {
                p.insert(
                    "part".into(),
                    json!((done as f64 / t as f64).clamp(0.0, 1.0)),
                );
            }
            let _ = send(self.out, &json!({"id": self.id, "progress": p}));
        }
        true
    }
}

fn handle(ctx: &mut Ctx, id: u64, method: &str, msg: &Value, out: &mut impl Write) -> Answer {
    match method {
        "hello" => hello(ctx, msg),
        "cancel" => Ok(json!({})),
        "event" => Ok(json!({})),
        "setup" => setup(ctx, id, msg, out),
        "list" => list(ctx, id, msg, out),
        "search" => search(ctx, id, msg, out),
        "cover" => cover(ctx, id, msg, out),
        "content" => content(ctx, id, msg, out),
        "action" => action(ctx, msg),
        _ => Err(Fail {
            kind: "unsupported",
            message: tr!(ctx.text, "opds-error-other"),
        }),
    }
}

fn hello(ctx: &mut Ctx, msg: &Value) -> Answer {
    let langs: Vec<LanguageIdentifier> = msg
        .get("langs")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .filter_map(|l| l.parse().ok())
                .collect()
        })
        .or_else(|| {
            msg.get("lang")
                .and_then(Value::as_str)
                .and_then(|l| l.parse().ok())
                .map(|l| vec![l])
        })
        .unwrap_or_default();
    ctx.text = Text::new(&langs, &koreink_text::locale_dirs());
    let dir = |k: &str| {
        msg.pointer(&format!("/dirs/{k}")) // text-check: not for people (a JSON pointer)
            .and_then(Value::as_str)
            .or_else(|| msg.get("dir").and_then(Value::as_str))
            .map(PathBuf::from)
    };
    if let Some(data) = dir("data") {
        ctx.store = Some(Store::open(&data));
    }
    ctx.download = dir("download");
    Ok(json!({"name": "OPDS", "version": env!("CARGO_PKG_VERSION")})) // text-check: not for people (a format's name)
}

fn state(ctx: &mut Ctx) -> Result<(&mut Store, &Text), Fail> {
    match ctx.store.as_mut() {
        Some(s) => Ok((s, &ctx.text)),
        None => Err(Fail {
            kind: "other",
            message: tr!(ctx.text, "opds-error-save"),
        }),
    }
}

fn fail_http(text: &Text, e: &HttpError) -> Fail {
    let (kind, message) = match e {
        HttpError::Offline => ("offline", tr!(text, "opds-error-offline")),
        HttpError::SignIn => ("sign_in", tr!(text, "opds-error-sign-in")),
        HttpError::NotFound => ("not_found", tr!(text, "opds-error-not-found")),
        HttpError::Gone => ("gone", tr!(text, "opds-error-gone")),
        HttpError::Status(c) => ("other", tr!(text, "opds-error-server", code = *c)),
        HttpError::TooBig => ("limit", tr!(text, "opds-error-too-big")),
        HttpError::Cancelled => ("other", tr!(text, "opds-error-other")),
        HttpError::Redirects => ("other", tr!(text, "opds-error-redirects")),
        HttpError::Certificate => ("other", tr!(text, "opds-error-certificate")),
        HttpError::Write => ("other", tr!(text, "opds-error-save")),
        HttpError::Other => ("other", tr!(text, "opds-error-other")),
    };
    Fail { kind, message }
}

fn fail_feed(text: &Text, e: &FeedError) -> Fail {
    match e {
        FeedError::NotAFeed => Fail {
            kind: "other",
            message: tr!(text, "opds-error-not-feed"),
        },
        FeedError::TooBig => Fail {
            kind: "limit",
            message: tr!(text, "opds-error-too-big"),
        },
    }
}

/// Read one feed page.
fn fetch_feed<W: Write>(
    text: &Text,
    catalog: &Catalog,
    url: &Url,
    id: u64,
    out: &mut W,
    cancelled: &Mutex<HashSet<u64>>,
) -> Result<(Url, Feed), Fail> {
    let mut watch = Progress {
        id,
        out,
        text: tr!(text, "opds-progress-reading"),
        last: Instant::now(),
        cancelled,
    };
    let sign_in = catalog.sign_in();
    let r = http::get(
        url,
        http::ACCEPT_FEED,
        sign_in.as_ref(),
        http::MAX_FEED,
        Sink::Memory(Vec::new()),
        &mut watch,
    )
    .map_err(|e| fail_http(text, &e))?;
    let Sink::Memory(body) = r.sink else {
        return Err(fail_http(text, &HttpError::Other));
    };
    let body = String::from_utf8_lossy(&body);
    let feed =
        feed::parse(&body, &r.url, r.media_type.as_deref()).map_err(|e| fail_feed(text, &e))?;
    Ok((r.url, feed))
}

// ----------------------------------------------------------------------------------------- setup

fn field(id: &str, label: String, kind: &str, value: Option<&Value>) -> Value {
    let mut f = json!({"id": id, "label": label, "type": kind});
    if let (Some(v), Value::Object(m)) = (value, &mut f) {
        m.insert("value".into(), v.clone());
    }
    f
}

fn setup<W: Write>(ctx: &mut Ctx, id: u64, msg: &Value, out: &mut W) -> Answer {
    // With `item`, an existing catalog is changed rather than one added (docs/13, D80).
    let editing = match msg.get("item").and_then(Value::as_str) {
        Some(item) => {
            let (store, text) = state(ctx)?;
            let c = store.catalog(item).cloned().ok_or_else(|| Fail {
                kind: "not_found",
                message: tr!(text, "opds-error-unknown"),
            })?;
            Some(c)
        }
        None => None,
    };
    let text = &ctx.text;
    let Some(answers) = msg.get("answers").and_then(Value::as_object) else {
        // The catalog's fields filled in; its password is never sent back, and an empty one
        // keeps it.
        let filled = editing.as_ref().map(|c| {
            let mut m = Map::new();
            m.insert("url".into(), Value::String(c.url.to_string()));
            m.insert("title".into(), Value::String(c.title.clone()));
            if let Some(u) = &c.user {
                m.insert("user".into(), Value::String(u.clone()));
            }
            m
        });
        return Ok(json!({"fields": setup_fields(text, filled.as_ref(), false)}));
    };
    let get = |k: &str| {
        answers
            .get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    let address = get("url").unwrap_or("");
    let address = if address.contains("://") {
        address.to_owned()
    } else {
        // text-check: not for people (an address)
        format!("https://{address}")
    };
    let Some(url) = Url::parse(&address) else {
        return Err(Fail {
            kind: "other",
            message: tr!(text, "opds-error-address"),
        });
    };
    let user = get("user").map(str::to_owned);
    let typed_password = answers
        .get("password")
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
        .map(str::to_owned);
    // Editing with the password left empty keeps the one saved, for the same user.
    let password = typed_password.or_else(|| {
        editing
            .as_ref()
            .filter(|c| c.user == user)
            .and_then(|c| c.password.clone())
    });
    let plain_ok = answers
        .get("plain_ok")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || editing
            .as_ref()
            .is_some_and(|c| c.plain_ok && c.url == url && c.user == user);
    if user.is_some() && !url.is_secure() {
        if !url.is_local() {
            return Err(Fail {
                kind: "other",
                message: tr!(text, "opds-error-plain-password"),
            });
        }
        if !plain_ok {
            // Ask again, with the warning as a switch the person must turn on (docs/12).
            return Ok(json!({"fields": setup_fields(text, Some(answers), true)}));
        }
    }
    let editing_id = editing.as_ref().map(|c| c.id.clone());
    let (store, text) = state(ctx)?;
    if store
        .catalogs
        .iter()
        .any(|c| c.url == url && Some(&c.id) != editing_id.as_ref())
    {
        return Err(Fail {
            kind: "other",
            message: tr!(text, "opds-error-already"),
        });
    }
    if editing.is_none() && store.catalogs.len() >= crate::store::MAX_CATALOGS {
        return Err(Fail {
            kind: "limit",
            message: tr!(text, "opds-error-too-many"),
        });
    }
    let new_id = editing_id.clone().unwrap_or_else(|| store.new_id());
    let mut catalog = Catalog {
        id: new_id,
        title: String::new(),
        url: url.clone(),
        user,
        password,
        plain_ok: plain_ok && url.is_local() && !url.is_secure(),
    };
    // `check: false` saves the catalog without reading it first, for catalogs added on the
    // person's word before the network may be up, as the free ones chosen during setup.
    let check = answers
        .get("check")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let feed_title = if check {
        fetch_feed(&ctx.text, &catalog, &url, id, out, &ctx.cancelled)?
            .1
            .title
    } else {
        None
    };
    catalog.title = get("title")
        .map(str::to_owned)
        .or(feed_title)
        .unwrap_or_else(|| url.host.clone());
    let (store, text) = state(ctx)?;
    let before = store.catalogs.clone();
    match store
        .catalogs
        .iter_mut()
        .find(|c| Some(&c.id) == editing_id.as_ref())
    {
        Some(c) => *c = catalog.clone(),
        None => store.catalogs.push(catalog.clone()),
    }
    if store.save_catalogs().is_err() {
        store.catalogs = before;
        return Err(Fail {
            kind: "other",
            message: tr!(text, "opds-error-save"),
        });
    }
    // A new address makes what was remembered from the old one useless.
    if editing.as_ref().is_some_and(|c| c.url != url) {
        store.forget(&catalog.id);
        let _ = store.save_items();
    }
    Ok(json!({}))
}

fn setup_fields(text: &Text, answers: Option<&Map<String, Value>>, warn: bool) -> Vec<Value> {
    let a = |k: &str| answers.and_then(|m| m.get(k));
    let mut f = vec![
        field("url", tr!(text, "opds-field-url"), "text", a("url")),
        field("title", tr!(text, "opds-field-title"), "text", a("title")),
        field("user", tr!(text, "opds-field-user"), "text", a("user")),
        field(
            "password",
            tr!(text, "opds-field-password"),
            "password",
            a("password"),
        ),
    ];
    if warn {
        f.push(field(
            "plain_ok",
            tr!(text, "opds-field-plain"),
            "switch",
            Some(&Value::Bool(false)),
        ));
    }
    f
}

// ------------------------------------------------------------------------------------ list, search

/// A page position: a folder record and where in its feed.
fn token(folder: &str, offset: usize, pages: u64, catalog_index: Option<usize>) -> String {
    json!({"f": folder, "o": offset, "n": pages, "c": catalog_index}).to_string()
}

fn item_json(store: &mut Store, catalog: &str, e: &Entry) -> Value {
    let id = store.remember(catalog, e);
    let mut m = Map::new();
    m.insert("id".into(), Value::String(id));
    m.insert(
        "type".into(),
        Value::String(if e.folder.is_some() { "folder" } else { "book" }.into()),
    );
    m.insert("title".into(), Value::String(e.title.clone()));
    if !e.authors.is_empty() {
        m.insert("author".into(), Value::String(e.authors.join(", ")));
    }
    for (k, v) in [
        ("date", &e.date),
        ("lang", &e.lang),
        ("summary", &e.summary),
    ] {
        if let Some(v) = v {
            m.insert(k.into(), Value::String(v.clone()));
        }
    }
    if let Some((name, index)) = &e.series {
        m.insert("series".into(), Value::String(name.clone()));
        if let Some(i) = index {
            m.insert("series_index".into(), json!(i));
        }
    }
    if !e.files.is_empty() {
        m.insert(
            "formats".into(),
            json!(
                e.files
                    .iter()
                    .map(|f| f.media_type.clone())
                    .collect::<Vec<_>>()
            ),
        );
        if let Some(s) = e.files[0].size {
            m.insert("size".into(), json!(s));
        }
    }
    Value::Object(m)
}

/// Where a page starts: an entry in a feed page, which is page number `pages` of its folder, and
/// for search, which catalog.
#[derive(Debug, Clone, Copy)]
struct Spot {
    offset: usize,
    pages: u64,
    catalog_index: Option<usize>,
}

/// One answer to `list` or `search`.
struct Listed {
    items: Vec<Value>,
    next: Option<String>,
    title: Option<String>,
}

/// One page from a folder's feed.
fn page_of<W: Write>(
    ctx: &mut Ctx,
    id: u64,
    out: &mut W,
    catalog: &Catalog,
    url: &Url,
    spot: Spot,
) -> Result<Listed, Fail> {
    let Spot {
        offset,
        pages,
        catalog_index,
    } = spot;
    let (read_at, feed) = fetch_feed(&ctx.text, catalog, url, id, out, &ctx.cancelled)?;
    let (store, _) = state(ctx)?;
    let items: Vec<Value> = feed
        .entries
        .iter()
        .skip(offset)
        .take(PAGE)
        .map(|e| item_json(store, &catalog.id, e))
        .collect();
    let this = store.remember(
        &catalog.id,
        &Entry {
            folder: Some(read_at.clone()),
            ..Entry::default()
        },
    );
    let next = if offset + PAGE < feed.entries.len() {
        Some(token(&this, offset + PAGE, pages, catalog_index))
    } else {
        feed.next
            .filter(|n| *n != read_at && *n != *url && pages + 1 < MAX_PAGES)
            .map(|n| {
                let f = store.remember(
                    &catalog.id,
                    &Entry {
                        folder: Some(n),
                        ..Entry::default()
                    },
                );
                token(&f, 0, pages + 1, catalog_index)
            })
    };
    let _ = store.save_items();
    Ok(Listed {
        items,
        next,
        title: feed.title,
    })
}

struct Position {
    folder: String,
    offset: usize,
    pages: u64,
    catalog_index: Option<usize>,
}

fn read_token(s: &str) -> Option<Position> {
    let v: Value = serde_json::from_str(s).ok()?;
    Some(Position {
        folder: v.get("f")?.as_str()?.to_owned(),
        offset: usize::try_from(v.get("o")?.as_u64()?).ok()?,
        pages: v.get("n")?.as_u64()?,
        catalog_index: v
            .get("c")
            .and_then(Value::as_u64)
            .and_then(|c| usize::try_from(c).ok()),
    })
}

/// The catalog and feed an item or catalog id opens.
fn folder_of(ctx: &mut Ctx, folder: &str) -> Result<(Catalog, Url), Fail> {
    let (store, text) = state(ctx)?;
    if let Some(c) = store.catalog(folder) {
        return Ok((c.clone(), c.url.clone()));
    }
    let unknown = || Fail {
        kind: "not_found",
        message: tr!(text, "opds-error-unknown"),
    };
    match store.record(folder).cloned() {
        Some(Record::Folder { catalog, url }) => {
            let c = store.catalog(&catalog).cloned().ok_or_else(unknown)?;
            Ok((c, url))
        }
        _ => Err(unknown()),
    }
}

fn list<W: Write>(ctx: &mut Ctx, id: u64, msg: &Value, out: &mut W) -> Answer {
    let page = msg.get("page").and_then(Value::as_str).and_then(read_token);
    let folder = msg.get("folder").and_then(Value::as_str);
    let Some(folder) = page.as_ref().map(|p| p.folder.as_str()).or(folder) else {
        // The top: the catalogs.
        let (store, text) = state(ctx)?;
        let remove = tr!(text, "opds-action-remove");
        let edit = tr!(text, "opds-action-edit");
        let items: Vec<Value> = store
            .catalogs
            .iter()
            .map(|c| {
                json!({"id": c.id, "type": "folder", "title": c.title,
                            "actions": [{"id": "edit", "label": edit, "setup": true},
                                        {"id": "remove", "label": remove, "confirm": true}]})
            })
            .collect();
        return Ok(json!({"items": items, "next": null}));
    };
    let folder = folder.to_owned();
    let (catalog, url) = folder_of(ctx, &folder)?;
    let (offset, pages) = page.map(|p| (p.offset, p.pages)).unwrap_or((0, 0));
    let spot = Spot {
        offset,
        pages,
        catalog_index: None,
    };
    let l = page_of(ctx, id, out, &catalog, &url, spot)?;
    Ok(json!({"items": l.items, "next": l.next, "title": l.title}))
}

/// The search address for `catalog` and `query`, reading its first page and search description.
fn search_url<W: Write>(
    ctx: &mut Ctx,
    id: u64,
    out: &mut W,
    catalog: &Catalog,
    query: &str,
) -> Option<Url> {
    let (_, root) = fetch_feed(&ctx.text, catalog, &catalog.url, id, out, &ctx.cancelled).ok()?;
    let template = match root.search? {
        Search::Terms(t) | Search::Query(t) => t,
        Search::Description(d) => {
            let mut watch = Progress {
                id,
                out,
                text: tr!(ctx.text, "opds-progress-reading"),
                last: Instant::now(),
                cancelled: &ctx.cancelled,
            };
            let sign_in = catalog.sign_in();
            let r = http::get(
                &d,
                "application/opensearchdescription+xml, */*;q=0.1",
                sign_in.as_ref(),
                1024 * 1024,
                Sink::Memory(Vec::new()),
                &mut watch,
            )
            .ok()?;
            let Sink::Memory(body) = r.sink else {
                return None;
            };
            feed::opensearch(&String::from_utf8_lossy(&body), &r.url)?
        }
    };
    feed::fill(&template, query)
}

fn search<W: Write>(ctx: &mut Ctx, id: u64, msg: &Value, out: &mut W) -> Answer {
    let query = msg
        .get("query")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let page = msg.get("page").and_then(Value::as_str).and_then(read_token);
    let count = ctx.store.as_ref().map_or(0, |s| s.catalogs.len());
    // Continue inside one catalog's results.
    if let Some(p) = page.as_ref().filter(|p| !p.folder.is_empty()) {
        let (catalog, url) = folder_of(ctx, &p.folder)?;
        let spot = Spot {
            offset: p.offset,
            pages: p.pages,
            catalog_index: p.catalog_index,
        };
        let Listed { items, next, .. } = page_of(ctx, id, out, &catalog, &url, spot)?;
        let next = next.or_else(|| {
            p.catalog_index
                .map(|c| c + 1)
                .filter(|c| *c < count)
                .map(|c| token("", 0, 0, Some(c)))
        });
        return Ok(json!({"items": items, "next": next}));
    }
    // Start with the next catalog that can be searched, skipping those with no results.
    let mut index = page.as_ref().and_then(|p| p.catalog_index).unwrap_or(0);
    let mut searched = false;
    while index < count {
        let Some(catalog) = ctx
            .store
            .as_ref()
            .and_then(|s| s.catalogs.get(index))
            .cloned()
        else {
            break;
        };
        if let Some(url) = search_url(ctx, id, out, &catalog, query) {
            searched = true;
            let spot = Spot {
                offset: 0,
                pages: 0,
                catalog_index: Some(index),
            };
            let Listed { items, next, .. } = page_of(ctx, id, out, &catalog, &url, spot)?;
            let next =
                next.or_else(|| (index + 1 < count).then(|| token("", 0, 0, Some(index + 1))));
            if !items.is_empty() || next.is_none() {
                return Ok(json!({"items": items, "next": next}));
            }
        }
        index += 1;
    }
    if !searched && page.is_none() {
        return Err(Fail {
            kind: "unsupported",
            message: tr!(ctx.text, "opds-error-no-search"),
        });
    }
    Ok(json!({"items": [], "next": null}))
}

// --------------------------------------------------------------------------------- cover, content

fn book_of(
    ctx: &mut Ctx,
    item: &str,
) -> Result<(Catalog, String, Vec<feed::File>, Option<Url>), Fail> {
    let (store, text) = state(ctx)?;
    let unknown = || Fail {
        kind: "not_found",
        message: tr!(text, "opds-error-unknown"),
    };
    match store.record(item).cloned() {
        Some(Record::Book {
            catalog,
            title,
            files,
            cover,
            thumbnail,
        }) => {
            let c = store.catalog(&catalog).cloned().ok_or_else(unknown)?;
            Ok((c, title, files, thumbnail.or(cover)))
        }
        _ => Err(unknown()),
    }
}

/// The folder given in the request, which must be the download folder or inside it.
fn target_dir(ctx: &Ctx, msg: &Value) -> Result<PathBuf, Fail> {
    let fail = || Fail {
        kind: "other",
        message: tr!(ctx.text, "opds-error-save"),
    };
    let dir = msg
        .get("dir")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .or_else(|| ctx.download.clone());
    dir.filter(|d| d.is_dir()).ok_or_else(fail)
}

/// A plain file name from a title: letters, digits and a few marks, at most 80 characters.
pub fn safe_name(title: &str, extension: &str) -> String {
    let mut s: String = title
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_,()".contains(c) {
                c
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if s.chars().count() > 80 {
        s = s.chars().take(80).collect::<String>().trim_end().to_owned();
    }
    if s.is_empty() || s.starts_with('.') {
        s = "book".into(); // text-check: not for people (a file name the shell replaces)
    }
    format!("{s}.{extension}")
}

/// Does the start of the file fit its type? Catches login pages sent instead of a book.
pub fn looks_like(media_type: &str, head: &[u8]) -> bool {
    let zip = head.starts_with(b"PK\x03\x04");
    match media_type {
        "application/epub+zip"
        | "application/kepub+zip"
        | "application/vnd.comicbook+zip"
        | "application/x-cbz"
        | "application/x-zip-compressed-fb2"
        | "application/fb2+zip" => zip,
        "application/pdf" => head.starts_with(b"%PDF"),
        "image/vnd.djvu" | "image/x-djvu" => head.starts_with(b"AT&TFORM"),
        "application/x-mobipocket-ebook"
        | "application/vnd.amazon.ebook"
        | "application/x-mobi8-ebook" => head.len() >= 68 && &head[60..68] == b"BOOKMOBI",
        "application/x-cbr" | "application/vnd.comicbook-rar" => head.starts_with(b"Rar!"),
        "image/jpeg" => head.starts_with(&[0xff, 0xd8, 0xff]),
        "image/png" => head.starts_with(b"\x89PNG"),
        "image/gif" => head.starts_with(b"GIF8"),
        "image/webp" => head.len() >= 12 && &head[..4] == b"RIFF" && &head[8..12] == b"WEBP",
        _ => !head.trim_ascii_start().starts_with(b"<"),
    }
}

/// Download `url` into `dir/name`. The file is removed if anything fails.
fn download<W: Write>(
    ctx: &Ctx,
    id: u64,
    out: &mut W,
    catalog: &Catalog,
    url: &Url,
    path: &Path,
    max: u64,
) -> Result<(PathBuf, Option<String>), Fail> {
    let path = path.to_owned();
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&path)
        .map_err(|_| Fail {
            kind: "other",
            message: tr!(ctx.text, "opds-error-save"),
        })?;
    let mut watch = Progress {
        id,
        out,
        text: tr!(ctx.text, "opds-progress-download"),
        last: Instant::now(),
        cancelled: &ctx.cancelled,
    };
    let sign_in = catalog.sign_in();
    let r = http::get(
        url,
        "*/*",
        sign_in.as_ref(),
        max,
        Sink::File(&mut file),
        &mut watch,
    );
    let r = match r {
        Ok(r) => r,
        Err(e) => {
            drop(file);
            let _ = std::fs::remove_file(&path);
            return Err(fail_http(&ctx.text, &e));
        }
    };
    let media_type = r.media_type.clone();
    drop(r);
    if file.sync_all().is_err() {
        let _ = std::fs::remove_file(&path);
        return Err(Fail {
            kind: "other",
            message: tr!(ctx.text, "opds-error-save"),
        });
    }
    Ok((path, media_type))
}

fn head(path: &Path) -> Vec<u8> {
    use std::io::Read;
    let mut buf = vec![0; 68];
    let n = std::fs::File::open(path)
        .and_then(|mut f| f.read(&mut buf))
        .unwrap_or(0);
    buf.truncate(n);
    buf
}

fn cover<W: Write>(ctx: &mut Ctx, id: u64, msg: &Value, out: &mut W) -> Answer {
    let item = msg.get("item").and_then(Value::as_str).unwrap_or("");
    let (catalog, _, _, picture) = book_of(ctx, item)?;
    let dir = target_dir(ctx, msg)?;
    let Some(url) = picture else {
        return Err(Fail {
            kind: "not_found",
            message: tr!(ctx.text, "opds-error-no-cover"),
        });
    };
    // text-check: not for people (a file name)
    let name = format!(
        "cover-{}",
        item.replace(|c: char| !c.is_ascii_alphanumeric(), "-")
    );
    let (path, media_type) = download(
        ctx,
        id,
        out,
        &catalog,
        &url,
        &dir.join(&name),
        http::MAX_COVER,
    )
    .map_err(|f| match f.kind {
        // A missing picture is not a missing book.
        "not_found" | "gone" => Fail {
            kind: "not_found",
            message: tr!(ctx.text, "opds-error-no-cover"),
        },
        _ => f,
    })?;
    let start = head(&path);
    let kind = ["image/jpeg", "image/png", "image/gif", "image/webp"]
        .into_iter()
        .find(|t| looks_like(t, &start))
        .filter(|_| {
            media_type
                .as_deref()
                .is_none_or(|t| t.starts_with("image/"))
        });
    let Some(kind) = kind else {
        let _ = std::fs::remove_file(&path);
        return Err(Fail {
            kind: "not_found",
            message: tr!(ctx.text, "opds-error-no-cover"),
        });
    };
    let ext = kind.trim_start_matches("image/").replace("jpeg", "jpg");
    let file = format!("{name}.{ext}");
    if std::fs::rename(&path, dir.join(&file)).is_err() {
        let _ = std::fs::remove_file(&path);
        return Err(Fail {
            kind: "other",
            message: tr!(ctx.text, "opds-error-save"),
        });
    }
    Ok(json!({"file": file}))
}

fn content<W: Write>(ctx: &mut Ctx, id: u64, msg: &Value, out: &mut W) -> Answer {
    let item = msg.get("item").and_then(Value::as_str).unwrap_or("");
    let (catalog, title, files, _) = match book_of(ctx, item) {
        Ok(b) => b,
        Err(f) => {
            // A folder opens as a list, never as content.
            let folder = ctx.store.as_mut().and_then(|s| s.record(item).cloned());
            if matches!(folder, Some(Record::Folder { .. })) {
                return Err(Fail {
                    kind: "unsupported",
                    message: tr!(ctx.text, "opds-error-no-file"),
                });
            }
            return Err(f);
        }
    };
    let wanted = msg.get("format").and_then(Value::as_str);
    let file = match wanted {
        Some(w) => files.iter().find(|f| f.media_type == w),
        None => files.first(),
    };
    let Some(file) = file.cloned() else {
        return Err(Fail {
            kind: "unsupported",
            message: tr!(ctx.text, "opds-error-no-file"),
        });
    };
    let dir = target_dir(ctx, msg)?;
    let name = safe_name(&title, feed::extension(&file.media_type));
    let target = dir.join(&name);
    let (path, _) = download(ctx, id, out, &catalog, &file.url, &target, http::MAX_BOOK)?;
    if !looks_like(&file.media_type, &head(&path)) {
        let _ = std::fs::remove_file(&path);
        return Err(Fail {
            kind: "other",
            message: tr!(ctx.text, "opds-error-not-book"),
        });
    }
    Ok(json!({"file": name, "media_type": file.media_type, "keep": "library"}))
}

// ------------------------------------------------------------------------------------------ action

fn action(ctx: &mut Ctx, msg: &Value) -> Answer {
    let item = msg.get("item").and_then(Value::as_str).unwrap_or("");
    let (store, text) = state(ctx)?;
    match msg.get("action").and_then(Value::as_str) {
        Some("remove") if store.catalog(item).is_some() => {
            let before = store.catalogs.clone();
            store.catalogs.retain(|c| c.id != item);
            if store.save_catalogs().is_err() {
                store.catalogs = before;
                return Err(Fail {
                    kind: "other",
                    message: tr!(text, "opds-error-save"),
                });
            }
            store.forget(item);
            let _ = store.save_items();
            Ok(json!({"changed": [], "removed": [item]}))
        }
        _ => Err(Fail {
            kind: "unsupported",
            message: tr!(text, "opds-error-other"),
        }),
    }
}
