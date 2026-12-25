// SPDX-License-Identifier: MIT OR Apache-2.0
//! The messages of plugin protocol 1 (docs/13), both ways: requests the host sends, as JSON
//! values, and replies read into types.
//!
//! Everything a plugin sends is untrusted. Reading never panics, unknown fields and kinds are
//! ignored so the protocol can grow, lists are cut at the limits in docs/13, and file names are
//! checked so they can never be used as paths.

use serde_json::{Map, Value, json};

/// Longest line read from a plugin (docs/13, "Limits").
pub const MAX_LINE: usize = 4 * 1024 * 1024;
/// Most items kept from one page of a list.
pub const MAX_ITEMS: usize = 200;
/// Largest article, HTML and pictures together.
pub const MAX_ARTICLE: usize = 20 * 1024 * 1024;
/// Most marks kept from one answer (docs/13: "Limit 500 a chapter").
pub const MAX_MARKS: usize = 500;
/// Longest short text kept: titles, labels, notes.
const MAX_TEXT: usize = 1000;

// ------------------------------------------------------------------------------------ requests

/// Folders a plugin may use, given in `hello`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folders {
    /// Its own settings and secrets, readable by the user only.
    pub data: String,
    /// Its cache.
    pub cache: String,
    /// Where it writes files for `content` and `cover`.
    pub download: String,
}

/// What the host tells a plugin first.
#[derive(Debug, Clone, PartialEq)]
pub struct Hello {
    /// Languages in order of preference, BCP 47.
    pub langs: Vec<String>,
    /// Its folders.
    pub folders: Folders,
    /// Screen size in pixels.
    pub screen: (u32, u32),
    /// True when the panel shows color.
    pub color: bool,
    /// True in dark mode.
    pub dark: bool,
}

/// Build a request line's object. `id` is added by the runner.
fn request(method: &str, mut fields: Map<String, Value>) -> Value {
    fields.insert("method".into(), Value::String(method.into()));
    Value::Object(fields)
}

fn obj(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(m) => m,
        _ => Map::new(),
    }
}

/// `hello`, always sent first.
pub fn hello(h: &Hello) -> Value {
    request(
        "hello",
        obj(json!({
            "protocol": crate::manifest::PROTOCOL,
            "lang": h.langs.first().cloned().unwrap_or_else(|| "en".into()),
            "langs": h.langs,
            "dir": h.folders.download,
            "dirs": {"data": h.folders.data, "cache": h.folders.cache, "download": h.folders.download},
            "screen": {"width": h.screen.0, "height": h.screen.1},
            "color": h.color,
            "dark": h.dark,
        })),
    )
}

/// `setup`: with no answers, asks what to ask the person; with answers, sends them.
pub fn setup(answers: Option<&Map<String, Value>>) -> Value {
    setup_for(None, answers)
}

/// `setup` for an item that is already there, such as a catalog, to change it: `item` is its id,
/// taken from an action marked `setup`.
pub fn setup_for(item: Option<&str>, answers: Option<&Map<String, Value>>) -> Value {
    let mut m = Map::new();
    if let Some(i) = item {
        m.insert("item".into(), Value::String(i.to_owned()));
    }
    if let Some(a) = answers {
        m.insert("answers".into(), Value::Object(a.clone()));
    }
    request("setup", m)
}

/// `list`: items in `folder`, or at the top, from `page` (the `next` of the page before).
pub fn list(folder: Option<&str>, page: Option<&str>) -> Value {
    request("list", obj(json!({"folder": folder, "page": page})))
}

/// `search`: items matching `query`, from `page`.
pub fn search(query: &str, page: Option<&str>) -> Value {
    request("search", obj(json!({"query": query, "page": page})))
}

/// `cover`: write `item`'s picture into `dir`.
pub fn cover(item: &str, dir: &str) -> Value {
    request("cover", obj(json!({"item": item, "dir": dir})))
}

/// `content`: produce what opens for `item`, writing any file into `dir`. `format` is one of the
/// item's `formats` the person chose; without it the plugin picks (D53).
pub fn content(item: &str, dir: &str, format: Option<&str>) -> Value {
    let mut m = obj(json!({"item": item, "dir": dir}));
    if let Some(f) = format {
        m.insert("format".into(), Value::String(f.into()));
    }
    request("content", m)
}

/// `open_file`: turn the file the person opened into items or content.
pub fn open_file(path: &str, media_type: &str, dir: &str) -> Value {
    request(
        "open_file",
        obj(json!({"path": path, "media_type": media_type, "dir": dir})),
    )
}

/// `refresh`: changes since `cursor`. `text` is whatever the plugin stored last time.
pub fn refresh(cursor: Option<&str>, text: Option<&str>) -> Value {
    request("refresh", obj(json!({"cursor": cursor, "text": text})))
}

/// Events about items (docs/13, "State and events").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemEvent {
    /// The person opened it.
    Opened,
    /// They closed it.
    Closed,
    /// They removed it.
    Removed,
    /// It expired.
    Expired,
    /// Marked read.
    MarkedRead,
    /// Marked unread.
    MarkedUnread,
}

impl ItemEvent {
    /// The name on the wire.
    pub fn name(self) -> &'static str {
        match self {
            ItemEvent::Opened => "opened",
            ItemEvent::Closed => "closed",
            ItemEvent::Removed => "removed",
            ItemEvent::Expired => "expired",
            ItemEvent::MarkedRead => "marked_read",
            ItemEvent::MarkedUnread => "marked_unread",
        }
    }
}

/// `event` about `item`.
pub fn event(e: ItemEvent, item: &str) -> Value {
    request("event", obj(json!({"event": e.name(), "item": item})))
}

/// `action`: run the item's command `action`.
pub fn action(action: &str, item: &str) -> Value {
    request("action", obj(json!({"action": action, "item": item})))
}

/// `home_page`: the blocks of the plugin's home page `page`.
pub fn home_page(page: &str) -> Value {
    request("home_page", obj(json!({"page": page})))
}

/// `cancel`: stop request `request`.
pub fn cancel(request_id: u64) -> Value {
    request("cancel", obj(json!({"request": request_id})))
}

/// Reader host: a plugin button was pressed at `place`, with what the plugin may see (already
/// filtered by its `sees`).
pub fn button(button: &str, place: &str, seen: Map<String, Value>) -> Value {
    let mut m = seen;
    m.insert("button".into(), Value::String(button.into()));
    m.insert("place".into(), Value::String(place.into()));
    request("button", m)
}

/// Reader host: the person sent a form the plugin showed.
pub fn form(values: Map<String, Value>) -> Value {
    request("form", obj(json!({ "values": values })))
}

/// Reader host: the person chose an option or a list entry the plugin showed.
pub fn choose(choice: &str) -> Value {
    request("choose", obj(json!({ "choice": choice })))
}

/// Reader host: something happened to the open book, such as `book_opened`, `page_turned` or
/// `looked_up`, with what the plugin may see.
pub fn reader_event(name: &str, seen: Map<String, Value>) -> Value {
    let mut m = seen;
    m.insert("event".into(), Value::String(name.into()));
    request("reader_event", m)
}

// ------------------------------------------------------------------------------------- replies

/// Error kinds (docs/13, "Errors"). Each has a standard screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// Needs signing in again: setup opens.
    SignIn,
    /// No network.
    Offline,
    /// The item is not there.
    NotFound,
    /// The item is gone for good.
    Gone,
    /// A limit of the service.
    Limit,
    /// The plugin cannot do this.
    Unsupported,
    /// Anything else, unknown kinds too.
    Other,
}

/// An error a plugin answered with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginError {
    /// Its kind.
    pub kind: ErrorKind,
    /// A short message in the person's language, from the plugin.
    pub message: String,
}

/// One line from a plugin.
#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    /// Work in progress on request `id`.
    Progress {
        /// The request.
        id: u64,
        /// What is happening, in the person's language.
        text: Option<String>,
        /// How far, 0 to 1.
        part: Option<f64>,
    },
    /// The answer to request `id`.
    Ok {
        /// The request.
        id: u64,
        /// The answer, read by the typed readers below.
        value: Value,
    },
    /// Request `id` failed.
    Error {
        /// The request.
        id: u64,
        /// What went wrong.
        error: PluginError,
    },
}

/// Read one line, without its newline. Lines that are not a reply are ignored (`None`).
pub fn parse_line(line: &[u8]) -> Option<Incoming> {
    if line.len() > MAX_LINE {
        return None;
    }
    let v: Value = serde_json::from_slice(line).ok()?;
    let id = v.get("id")?.as_u64()?;
    if let Some(ok) = v.get("ok") {
        return Some(Incoming::Ok {
            id,
            value: ok.clone(),
        });
    }
    if let Some(e) = v.get("error") {
        let kind = match e.get("kind").and_then(Value::as_str) {
            Some("sign_in") => ErrorKind::SignIn,
            Some("offline") => ErrorKind::Offline,
            Some("not_found") => ErrorKind::NotFound,
            Some("gone") => ErrorKind::Gone,
            Some("limit") => ErrorKind::Limit,
            Some("unsupported") => ErrorKind::Unsupported,
            _ => ErrorKind::Other,
        };
        let message = e
            .get("message")
            .and_then(Value::as_str)
            .or_else(|| e.as_str())
            .and_then(short)
            .unwrap_or_default();
        return Some(Incoming::Error {
            id,
            error: PluginError { kind, message },
        });
    }
    if let Some(p) = v.get("progress") {
        return Some(Incoming::Progress {
            id,
            text: p.get("text").and_then(Value::as_str).and_then(short),
            part: p
                .get("part")
                .and_then(Value::as_f64)
                .filter(|x| x.is_finite())
                .map(|x| x.clamp(0.0, 1.0)),
        });
    }
    None
}

/// A short text with no control characters, cut at [`MAX_TEXT`] characters. Empty is `None`.
fn short(s: &str) -> Option<String> {
    let s: String = s
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(MAX_TEXT)
        .collect();
    let s = s.trim().to_owned();
    (!s.is_empty()).then_some(s)
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).and_then(short)
}

fn texts(v: &Value, key: &str, max: usize) -> Vec<String> {
    v.get(key)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .filter_map(short)
                .take(max)
                .collect()
        })
        .unwrap_or_default()
}

/// Ids name items; they must be short and printable.
fn id_of(v: &Value) -> Option<String> {
    v.as_str()
        .filter(|s| !s.is_empty() && s.len() <= 512 && !s.chars().any(char::is_control))
        .map(str::to_owned)
}

/// A file name a plugin gave: kept only if it is one plain name inside the folder it was given,
/// never a path (docs/13, "Limits").
pub fn file_name(name: &str) -> Option<String> {
    let ok = !name.is_empty()
        && name.len() <= 255
        && !name.starts_with('.')
        && !name.contains('/')
        && !name.contains('\\')
        && !name.chars().any(char::is_control);
    ok.then(|| name.to_owned())
}

/// The plugin's name and version, from `hello`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelloReply {
    /// Name.
    pub name: Option<String>,
    /// Version.
    pub version: Option<String>,
}

/// Read a `hello` answer.
pub fn hello_reply(v: &Value) -> HelloReply {
    HelloReply {
        name: text(v, "name"),
        version: text(v, "version"),
    }
}

/// Kinds of setting fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldKind {
    /// One line of text.
    Text,
    /// A secret, typed in a password box and never shown or logged.
    Password,
    /// A whole number.
    Number,
    /// On or off.
    Switch,
    /// One of these options, as (id, label).
    Choice(Vec<(String, String)>),
}

/// A field to ask for, in setup or in a reader form.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// Its id, used for the answer.
    pub id: String,
    /// Its label; the manifest's `[labels]` may translate it.
    pub label: String,
    /// What kind of field.
    pub kind: FieldKind,
    /// Value to start with.
    pub value: Option<Value>,
}

fn fields(v: &Value) -> Vec<Field> {
    v.get("fields")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .take(32)
                .filter_map(|f| {
                    let id = f.get("id").and_then(id_of)?;
                    let label = text(f, "label").unwrap_or_else(|| id.clone());
                    let kind = match f.get("type").and_then(Value::as_str) {
                        Some("password") => FieldKind::Password,
                        Some("number") => FieldKind::Number,
                        Some("switch") => FieldKind::Switch,
                        Some("choice") => FieldKind::Choice(options(f)),
                        _ => FieldKind::Text,
                    };
                    let value = f.get("value").filter(|v| {
                        matches!(v, Value::String(_) | Value::Bool(_) | Value::Number(_))
                    });
                    Some(Field {
                        id,
                        label,
                        kind,
                        value: value.cloned(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Options as (id, label). Plain strings are their own id.
fn options(v: &Value) -> Vec<(String, String)> {
    v.get("options")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .take(64)
                .filter_map(|o| {
                    if let Some(s) = o.as_str().and_then(short) {
                        return Some((s.clone(), s));
                    }
                    let id = o.get("id").and_then(id_of)?;
                    let label = text(o, "label").unwrap_or_else(|| id.clone());
                    Some((id, label))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// What setup needs next.
#[derive(Debug, Clone, PartialEq)]
pub enum SetupReply {
    /// Ask the person for these, then call `setup` again with the answers.
    Fields(Vec<Field>),
    /// Show this code and web address to sign in elsewhere, then call `setup` again.
    Code {
        /// The code to type on the other device.
        code: String,
        /// Where to type it, https only.
        url: String,
    },
    /// Set up; nothing more to ask.
    Done,
}

/// Read a `setup` answer.
pub fn setup_reply(v: &Value) -> SetupReply {
    if let (Some(code), Some(url)) = (text(v, "code"), text(v, "url"))
        && url.starts_with("https://")
    {
        return SetupReply::Code { code, url };
    }
    let f = fields(v);
    if f.is_empty() {
        SetupReply::Done
    } else {
        SetupReply::Fields(f)
    }
}

/// What an item is. Affects only its icon and default choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    /// Holds more items.
    Folder,
    /// A book.
    Book,
    /// An article.
    Article,
    /// An issue of something.
    Issue,
    /// Any file; also any kind Kore Ink does not know.
    File,
}

/// A command on an item, drawn by the shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemAction {
    /// Its id, sent back in `action`.
    pub id: String,
    /// Its label, in the person's language.
    pub label: String,
    /// Choosing it opens the plugin's setup for this item, to change it (`setup` with `item`).
    pub setup: bool,
    /// The shell asks before running it, as for removing something.
    pub confirm: bool,
}

/// Anything shown in a list (docs/13, "Items").
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Stable id.
    pub id: String,
    /// Kind.
    pub kind: ItemKind,
    /// Title.
    pub title: String,
    /// Author.
    pub author: Option<String>,
    /// Date, RFC 3339, as given.
    pub date: Option<String>,
    /// Size in bytes.
    pub size: Option<u64>,
    /// States such as `unread` and `starred`.
    pub state: Vec<String>,
    /// A short note, such as "4 min".
    pub note: Option<String>,
    /// When it expires, RFC 3339, as given.
    pub expires: Option<String>,
    /// Extra commands.
    pub actions: Vec<ItemAction>,
    /// Fetch its content in the same refresh, for offline reading.
    pub prefetch: bool,
    /// Its language, BCP 47.
    pub lang: Option<String>,
    /// Formats it comes in, as media types, when the source says (OPDS lists them).
    pub formats: Vec<String>,
    /// The series it belongs to and its place there, when known.
    pub series: Option<(String, Option<f64>)>,
    /// A short description.
    pub summary: Option<String>,
}

/// Read one item. Items without an id are dropped.
pub fn item(v: &Value) -> Option<Item> {
    let id = v.get("id").and_then(id_of)?;
    let kind = match v.get("type").and_then(Value::as_str) {
        Some("folder") => ItemKind::Folder,
        Some("book") => ItemKind::Book,
        Some("article") => ItemKind::Article,
        Some("issue") => ItemKind::Issue,
        _ => ItemKind::File,
    };
    let actions = v
        .get("actions")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .take(8)
                .filter_map(|x| {
                    Some(ItemAction {
                        id: x.get("id").and_then(id_of)?,
                        label: text(x, "label")?,
                        setup: x.get("setup").and_then(Value::as_bool).unwrap_or(false),
                        confirm: x.get("confirm").and_then(Value::as_bool).unwrap_or(false),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let series = text(v, "series").map(|s| {
        (
            s,
            v.get("series_index")
                .and_then(Value::as_f64)
                .filter(|x| x.is_finite() && *x >= 0.0),
        )
    });
    Some(Item {
        title: text(v, "title").unwrap_or_else(|| id.clone()),
        id,
        kind,
        author: text(v, "author"),
        date: text(v, "date"),
        size: v.get("size").and_then(Value::as_u64),
        state: texts(v, "state", 8),
        note: text(v, "note"),
        expires: text(v, "expires"),
        actions,
        prefetch: v.get("prefetch").and_then(Value::as_bool) == Some(true),
        lang: text(v, "lang"),
        formats: texts(v, "formats", 16),
        series,
        summary: text(v, "summary"),
    })
}

fn items(v: &Value, key: &str) -> Vec<Item> {
    v.get(key)
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(item).take(MAX_ITEMS).collect())
        .unwrap_or_default()
}

fn ids(v: &Value, key: &str, max: usize) -> Vec<String> {
    v.get(key)
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(id_of).take(max).collect())
        .unwrap_or_default()
}

/// One page of a list or search.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    /// The items, at most [`MAX_ITEMS`].
    pub items: Vec<Item>,
    /// What to send as `page` for the next page, or `None` at the end.
    pub next: Option<String>,
    /// The folder's title, when it has one.
    pub title: Option<String>,
}

/// Read a `list` or `search` answer.
pub fn page(v: &Value) -> Page {
    Page {
        items: items(v, "items"),
        next: text(v, "next"),
        title: text(v, "title"),
    }
}

/// Read a `cover` answer: the picture's file name in the folder given.
pub fn cover_reply(v: &Value) -> Option<String> {
    v.get("file").and_then(Value::as_str).and_then(file_name)
}

/// How long content stays (docs/13, "Content").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// In the book folder, until the person removes it.
    Library,
    /// In plugin storage, until removed or expired.
    Offline,
    /// In the cache, oldest removed first.
    Temporary,
}

fn keep(v: &Value) -> Keep {
    match v.get("keep").and_then(Value::as_str) {
        Some("library") => Keep::Library,
        Some("offline") => Keep::Offline,
        _ => Keep::Temporary,
    }
}

/// An article as simple HTML, which the host cleans and packs into an EPUB.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Article {
    /// Title.
    pub title: String,
    /// Author.
    pub author: Option<String>,
    /// The HTML, not yet cleaned.
    pub html: String,
    /// Picture files in the folder given, by plain name.
    pub images: Vec<String>,
    /// Language, BCP 47.
    pub lang: Option<String>,
}

fn article(v: &Value) -> Option<Article> {
    let html = v.get("html").and_then(Value::as_str)?;
    if html.len() > MAX_ARTICLE {
        return None;
    }
    Some(Article {
        title: text(v, "title").unwrap_or_default(),
        author: text(v, "author"),
        html: html.to_owned(),
        images: v
            .get("images")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .filter_map(file_name)
                    .take(500)
                    .collect()
            })
            .unwrap_or_default(),
        lang: text(v, "lang"),
    })
}

/// What opens for an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    /// A file the plugin wrote into the folder given.
    File {
        /// Its plain name there.
        file: String,
        /// Its media type.
        media_type: Option<String>,
        /// How long it stays.
        keep: Keep,
    },
    /// One article.
    Article {
        /// The article.
        article: Article,
        /// How long it stays.
        keep: Keep,
    },
    /// Several articles, made into one book with a chapter for each.
    Articles {
        /// The book's title, if given.
        title: Option<String>,
        /// The articles, in order.
        articles: Vec<Article>,
        /// How long it stays.
        keep: Keep,
    },
}

/// Read a `content` answer. `None` when it names no usable file or article.
pub fn content_reply(v: &Value) -> Option<Content> {
    let keep = keep(v);
    if let Some(f) = v.get("file").and_then(Value::as_str) {
        return Some(Content::File {
            file: file_name(f)?,
            media_type: text(v, "media_type"),
            keep,
        });
    }
    if let Some(a) = v.get("article") {
        return Some(Content::Article {
            article: article(a)?,
            keep,
        });
    }
    if let Some(list) = v.get("articles").and_then(Value::as_array) {
        let mut total = 0usize;
        let mut articles = Vec::new();
        for a in list.iter().take(MAX_ITEMS) {
            let a = article(a)?;
            total = total.saturating_add(a.html.len());
            if total > MAX_ARTICLE {
                return None;
            }
            articles.push(a);
        }
        return Some(Content::Articles {
            title: text(v, "title"),
            articles,
            keep,
        });
    }
    None
}

/// A section on the Books page (at most 4 items).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeSection {
    /// Its title.
    pub title: String,
    /// Item ids.
    pub items: Vec<String>,
}

/// What changed since the last refresh.
#[derive(Debug, Clone, PartialEq)]
pub struct Refreshed {
    /// Cursor to send next time.
    pub cursor: Option<String>,
    /// Anything the plugin wants back next time.
    pub text: Option<String>,
    /// New and changed items.
    pub changed: Vec<Item>,
    /// Ids of removed items.
    pub removed: Vec<String>,
    /// Replace everything stored with `changed`.
    pub reset: bool,
    /// Number to show beside the source.
    pub badge: Option<u32>,
    /// Its section on the Books page.
    pub home: Option<HomeSection>,
}

/// Read a `refresh` answer.
pub fn refresh_reply(v: &Value) -> Refreshed {
    Refreshed {
        cursor: text(v, "cursor"),
        text: v
            .get("text")
            .and_then(Value::as_str)
            .filter(|t| t.len() <= 64 * 1024)
            .map(str::to_owned),
        changed: v
            .get("changed")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(item).take(10 * MAX_ITEMS).collect())
            .unwrap_or_default(),
        removed: ids(v, "removed", 10 * MAX_ITEMS),
        reset: v.get("reset").and_then(Value::as_bool) == Some(true),
        badge: v
            .get("badge")
            .and_then(Value::as_u64)
            .and_then(|b| u32::try_from(b).ok()),
        home: v.get("home").and_then(|h| {
            Some(HomeSection {
                title: text(h, "title")?,
                items: ids(h, "items", 4),
            })
        }),
    }
}

/// What a file the person opened became.
#[derive(Debug, Clone, PartialEq)]
pub struct OpenFileReply {
    /// Items for the library, such as feeds from an OPML file.
    pub items: Vec<Item>,
    /// Content to open now, such as a converted comic.
    pub content: Option<Content>,
}

/// Read an `open_file` answer.
pub fn open_file_reply(v: &Value) -> OpenFileReply {
    OpenFileReply {
        items: items(v, "items"),
        content: content_reply(v),
    }
}

/// What an `action` did.
#[derive(Debug, Clone, PartialEq)]
pub struct ActionReply {
    /// Items that changed.
    pub changed: Vec<Item>,
    /// Ids of items that went away, such as an archived article.
    pub removed: Vec<String>,
    /// A short message to show, in the person's language.
    pub message: Option<String>,
}

/// Read an `action` answer.
pub fn action_reply(v: &Value) -> ActionReply {
    ActionReply {
        changed: items(v, "changed"),
        removed: ids(v, "removed", MAX_ITEMS),
        message: text(v, "message"),
    }
}

/// A block of a plugin's home page, laid out by the shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// One large item.
    Feature(String),
    /// A list of items.
    List(Vec<String>),
    /// A grid of covers.
    Covers(Vec<String>),
    /// The shell's own "continue reading".
    ContinueReading,
    /// The shell's own recent books.
    RecentBooks,
}

/// A whole home page from a plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomePageReply {
    /// Title.
    pub title: String,
    /// Line under it.
    pub subtitle: Option<String>,
    /// The page's one main action: label and the item it opens.
    pub main_action: Option<(String, String)>,
    /// Blocks in order; unknown kinds are skipped.
    pub blocks: Vec<Block>,
}

/// Read a `home_page` answer.
pub fn home_page_reply(v: &Value) -> Option<HomePageReply> {
    let blocks = v
        .get("blocks")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .take(16)
                .filter_map(|b| match b.get("kind").and_then(Value::as_str)? {
                    "feature" => b.get("item").and_then(id_of).map(Block::Feature),
                    "list" => Some(Block::List(ids(b, "items", 20))),
                    "covers" => Some(Block::Covers(ids(b, "items", 20))),
                    "builtin" => match b.get("name").and_then(Value::as_str)? {
                        "continue_reading" => Some(Block::ContinueReading),
                        "recent_books" => Some(Block::RecentBooks),
                        _ => None,
                    },
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    Some(HomePageReply {
        title: text(v, "title")?,
        subtitle: text(v, "subtitle"),
        main_action: v
            .get("main_action")
            .and_then(|m| Some((text(m, "label")?, m.get("item").and_then(id_of)?))),
        blocks,
    })
}

/// A panel the built-in reader draws for a plugin, with the normal components.
#[derive(Debug, Clone, PartialEq)]
pub enum Panel {
    /// A message.
    Message {
        /// Its text.
        text: String,
    },
    /// Pick one option; the answer goes back with `choose`.
    Choice {
        /// Title.
        title: Option<String>,
        /// Options as (id, label).
        options: Vec<(String, String)>,
    },
    /// A form; the answer goes back with `form`.
    Form {
        /// Title.
        title: Option<String>,
        /// Fields.
        fields: Vec<Field>,
        /// The send button's label.
        button: Option<String>,
    },
    /// A list to pick from; the answer goes back with `choose`.
    List {
        /// Title.
        title: Option<String>,
        /// Entries as (id, label, note).
        items: Vec<(String, String, Option<String>)>,
    },
    /// Some text to read.
    Text {
        /// Title.
        title: Option<String>,
        /// The text.
        text: String,
    },
}

fn panel(v: &Value) -> Option<Panel> {
    Some(match v.get("kind").and_then(Value::as_str)? {
        "message" => Panel::Message {
            text: text(v, "text")?,
        },
        "choice" => Panel::Choice {
            title: text(v, "title"),
            options: options(v),
        },
        "form" => Panel::Form {
            title: text(v, "title"),
            fields: fields(v),
            button: text(v, "button"),
        },
        "list" => Panel::List {
            title: text(v, "title"),
            items: v
                .get("items")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .take(MAX_ITEMS)
                        .filter_map(|i| {
                            let id = i.get("id").and_then(id_of)?;
                            let label = text(i, "label").unwrap_or_else(|| id.clone());
                            Some((id, label, text(i, "note")))
                        })
                        .collect()
                })
                .unwrap_or_default(),
        },
        "text" => Panel::Text {
            title: text(v, "title"),
            text: v
                .get("text")
                .and_then(Value::as_str)
                .filter(|t| t.len() <= 256 * 1024)?
                .to_owned(),
        },
        _ => return None,
    })
}

/// How a mark looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkStyle {
    /// A line under.
    Underline,
    /// Shaded with a real gray level.
    Shade,
}

/// Words or a range to mark in the open book, without saving a note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mark {
    /// Every place a word appears in the chapter.
    Word {
        /// The word.
        word: String,
        /// Its look.
        style: MarkStyle,
    },
    /// One range, by positions.
    Range {
        /// Start position.
        start: String,
        /// End position.
        end: String,
        /// Its look.
        style: MarkStyle,
    },
}

/// A note to add or change in the open book.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// The note to change, for `edit_note`; `None` adds one.
    pub id: Option<String>,
    /// Start position.
    pub start: Option<String>,
    /// End position.
    pub end: Option<String>,
    /// The note's text, if any.
    pub text: Option<String>,
}

/// What a plugin asked of the open book. Only what its manifest's `changes` allows is kept, by
/// [`ReaderReply::allowed`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReaderReply {
    /// A panel to show.
    pub panel: Option<Panel>,
    /// Marks.
    pub marks: Vec<Mark>,
    /// Notes to add or change.
    pub notes: Vec<Note>,
    /// A position to go to.
    pub goto: Option<String>,
    /// A dictionary answer: (word, definition).
    pub dictionary: Option<(String, String)>,
    /// One short text for the status line.
    pub status: Option<String>,
}

/// Read an answer from a reader plugin.
pub fn reader_reply(v: &Value) -> ReaderReply {
    let style = |m: &Value| match m.get("style").and_then(Value::as_str) {
        Some("shade") => MarkStyle::Shade,
        _ => MarkStyle::Underline,
    };
    let marks = v
        .get("marks")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .take(MAX_MARKS)
                .filter_map(|m| {
                    if let Some(word) = text(m, "word") {
                        return Some(Mark::Word {
                            word,
                            style: style(m),
                        });
                    }
                    Some(Mark::Range {
                        start: text(m, "start")?,
                        end: text(m, "end")?,
                        style: style(m),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let notes = v
        .get("notes")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .take(MAX_ITEMS)
                .map(|n| Note {
                    id: n.get("id").and_then(id_of),
                    start: text(n, "start"),
                    end: text(n, "end"),
                    text: n
                        .get("text")
                        .and_then(Value::as_str)
                        .filter(|t| t.len() <= 64 * 1024)
                        .map(str::to_owned),
                })
                .filter(|n| n.id.is_some() || (n.start.is_some() && n.end.is_some()))
                .collect()
        })
        .unwrap_or_default();
    ReaderReply {
        panel: v.get("panel").and_then(panel),
        marks,
        notes,
        goto: text(v, "goto"),
        dictionary: v
            .get("dictionary")
            .and_then(|d| Some((text(d, "word")?, text(d, "definition")?))),
        status: text(v, "status").map(|s| s.chars().take(60).collect()),
    }
}

impl ReaderReply {
    /// Keep only what `changes` allows. A panel is always allowed (docs/13).
    pub fn allowed(mut self, changes: &[crate::manifest::Changes]) -> ReaderReply {
        use crate::manifest::Changes as C;
        if !changes.contains(&C::Marks) {
            self.marks.clear();
        }
        self.notes.retain(|n| {
            if n.id.is_some() {
                changes.contains(&C::EditNote)
            } else {
                changes.contains(&C::AddNote)
            }
        });
        if !changes.contains(&C::Goto) {
            self.goto = None;
        }
        if !changes.contains(&C::Dictionary) {
            self.dictionary = None;
        }
        if !changes.contains(&C::Status) {
            self.status = None;
        }
        self
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
    use super::*;

    #[test]
    fn lines_are_ok_error_or_progress() {
        assert_eq!(
            parse_line(br#"{"id":1,"ok":{"name":"Feeds","version":"0.1"}}"#),
            Some(Incoming::Ok {
                id: 1,
                value: json!({"name":"Feeds","version":"0.1"})
            })
        );
        assert_eq!(
            parse_line(br#"{"id":2,"progress":{"text":"Checking 8 feeds","part":1.5}}"#),
            Some(Incoming::Progress {
                id: 2,
                text: Some("Checking 8 feeds".into()),
                part: Some(1.0)
            })
        );
        let Some(Incoming::Error { error, .. }) =
            parse_line(br#"{"id":3,"error":{"kind":"later","message":"No."}}"#)
        else {
            panic!("not an error");
        };
        assert_eq!(error.kind, ErrorKind::Other);
        assert_eq!(error.message, "No.");
        assert_eq!(parse_line(br#"{"ok":{}}"#), None);
        assert_eq!(parse_line(b"junk"), None);
        assert_eq!(parse_line(br#"{"id":4,"later":true}"#), None);
    }

    #[test]
    fn items_keep_what_is_known() {
        let i = item(
            &json!({"id": "post-8841", "type": "article", "title": "Tides",
            "author": "R. Lane", "date": "2026-12-22T08:10:00Z", "size": 48211,
            "state": ["unread"], "note": "4 min", "expires": null,
            "actions": [{"id": "star", "label": "Star"}], "new_field": 1}),
        )
        .unwrap();
        assert_eq!(i.kind, ItemKind::Article);
        assert_eq!(i.size, Some(48211));
        assert_eq!(i.actions[0].label, "Star");
        assert_eq!(
            item(&json!({"id": "x", "type": "hologram"})).unwrap().kind,
            ItemKind::File
        );
        assert_eq!(item(&json!({"title": "no id"})), None);
        assert_eq!(item(&json!({"id": "a\u{0}b"})), None);
    }

    #[test]
    fn file_names_are_never_paths() {
        assert_eq!(file_name("tides.epub").as_deref(), Some("tides.epub"));
        for bad in ["", "../x", "a/b", "/etc/passwd", ".hidden", "a\\b", "a\nb"] {
            assert_eq!(file_name(bad), None, "{bad:?}");
        }
        assert_eq!(content_reply(&json!({"file": "../../x.epub"})), None);
    }

    #[test]
    fn content_comes_as_file_article_or_articles() {
        assert_eq!(
            content_reply(
                &json!({"file": "tides.epub", "media_type": "application/epub+zip", "keep": "library"})
            ),
            Some(Content::File {
                file: "tides.epub".into(),
                media_type: Some("application/epub+zip".into()),
                keep: Keep::Library
            })
        );
        let Some(Content::Article { article, keep }) = content_reply(
            &json!({"article": {"title": "Tides", "html": "<p>...</p>", "images": ["wave.jpg", "../x"]}, "keep": "temporary"}),
        ) else {
            panic!("not an article");
        };
        assert_eq!(keep, Keep::Temporary);
        assert_eq!(article.images, vec!["wave.jpg"]);
        let Some(Content::Articles { articles, .. }) = content_reply(
            &json!({"articles": [{"title": "A", "html": "<p>a</p>"}, {"title": "B", "html": "<p>b</p>"}]}),
        ) else {
            panic!("not articles");
        };
        assert_eq!(articles.len(), 2);
        assert_eq!(content_reply(&json!({})), None);
    }

    #[test]
    fn refresh_and_home_pages_read_the_docs_examples() {
        let c = refresh_reply(
            &json!({"cursor": "2026-12-22T10:00Z", "changed": [], "removed": ["post-8102"],
            "badge": 12, "home": {"title": "Feeds", "items": ["post-8841", "post-8840", "a", "b", "c"]}}),
        );
        assert_eq!(c.removed, vec!["post-8102"]);
        assert_eq!(c.badge, Some(12));
        assert_eq!(
            c.home.unwrap().items.len(),
            4,
            "a section has at most 4 items"
        );
        let h = home_page_reply(
            &json!({"title": "Morning paper", "subtitle": "Wednesday 23 December",
            "main_action": {"label": "Read all 12", "item": "today"},
            "blocks": [{"kind": "list", "items": ["post-8841", "post-8840"]},
                       {"kind": "builtin", "name": "recent_books"}, {"kind": "video"}]}),
        )
        .unwrap();
        assert_eq!(h.main_action, Some(("Read all 12".into(), "today".into())));
        assert_eq!(
            h.blocks,
            vec![
                Block::List(vec!["post-8841".into(), "post-8840".into()]),
                Block::RecentBooks
            ]
        );
    }

    #[test]
    fn setup_asks_for_fields_or_a_code() {
        let s = setup_reply(&json!({"fields": [
            {"id": "url", "label": "Address", "type": "text"},
            {"id": "password", "label": "Password", "type": "password"}]}));
        let SetupReply::Fields(f) = s else {
            panic!("no fields")
        };
        assert_eq!(f[1].kind, FieldKind::Password);
        assert_eq!(
            setup_reply(&json!({"code": "WXYZ-1234", "url": "https://example.org/device"})),
            SetupReply::Code {
                code: "WXYZ-1234".into(),
                url: "https://example.org/device".into()
            }
        );
        // A code with an address that is not https is not shown.
        assert_eq!(
            setup_reply(&json!({"code": "1", "url": "http://x"})),
            SetupReply::Done
        );
    }

    #[test]
    fn reader_answers_keep_only_what_the_manifest_allows() {
        use crate::manifest::Changes as C;
        let r = reader_reply(&json!({"marks": [{"word": "quay", "style": "underline"}],
            "panel": {"kind": "message", "text": "Saved. 13 cards wait to be sent."},
            "goto": "/body/DocFragment[2]", "status": "13 cards"}));
        assert_eq!(r.marks.len(), 1);
        let only_marks = r.clone().allowed(&[C::Marks]);
        assert_eq!(only_marks.marks.len(), 1);
        assert_eq!(only_marks.goto, None);
        assert_eq!(only_marks.status, None);
        assert!(only_marks.panel.is_some(), "a panel is always allowed");
        let nothing = r.allowed(&[]);
        assert!(nothing.marks.is_empty());
    }

    #[test]
    fn requests_carry_their_method() {
        assert_eq!(list(None, None)["method"], "list");
        assert_eq!(content("post-8841", "/run/x", None)["item"], "post-8841");
        assert_eq!(event(ItemEvent::MarkedRead, "a")["event"], "marked_read");
        let h = hello(&Hello {
            langs: vec!["he".into(), "en".into()],
            folders: Folders {
                data: "/d".into(),
                cache: "/c".into(),
                download: "/w".into(),
            },
            screen: (1072, 1448),
            color: true,
            dark: false,
        });
        assert_eq!(h["protocol"], 1);
        assert_eq!(h["lang"], "he");
        assert_eq!(h["dir"], "/w");
    }
}
