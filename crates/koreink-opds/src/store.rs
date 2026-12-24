// SPDX-License-Identifier: MIT OR Apache-2.0
//! What the plugin keeps in its own data folder: the catalogs the person added, with their
//! sign-ins, and what each item id stands for.
//!
//! Catalog addresses can hold secrets too (Kavita puts a key in the path), so nothing here is in
//! an item id, and both files are readable by the user only (mode 0600, docs/12). Item ids are
//! short hashes, the same each time a catalog lists the same entry, so reading positions and the
//! shell's index survive.

use std::collections::BTreeMap;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::feed::{Entry, File};
use crate::url::Url;

/// Most item records kept. The oldest are dropped first.
pub const MAX_ITEMS: usize = 20_000;
/// Most catalogs.
pub const MAX_CATALOGS: usize = 100;

/// A catalog the person added.
#[derive(Clone, PartialEq, Eq)]
pub struct Catalog {
    /// Short id, such as `c3`, the start of every item id from this catalog.
    pub id: String,
    /// The name shown.
    pub title: String,
    /// Its first page.
    pub url: Url,
    /// User name, when it needs a sign-in.
    pub user: Option<String>,
    /// Password, when it needs a sign-in.
    pub password: Option<String>,
    /// The person accepted sending the password without encryption on the local network.
    pub plain_ok: bool,
}

impl std::fmt::Debug for Catalog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // No address or password, so neither can reach a log.
        f.debug_struct("Catalog")
            .field("id", &self.id)
            .field("title", &self.title)
            .finish()
    }
}

impl Catalog {
    /// The sign-in to send with requests, if any.
    pub fn sign_in(&self) -> Option<crate::http::SignIn> {
        Some(crate::http::SignIn {
            origin: self.url.origin(),
            user: self.user.clone()?,
            password: self.password.clone().unwrap_or_default(),
            plain_ok: self.plain_ok,
        })
    }
}

/// What an item id stands for.
#[derive(Debug, Clone, PartialEq)]
pub enum Record {
    /// A folder: the feed it opens.
    Folder {
        /// Catalog id.
        catalog: String,
        /// The feed.
        url: Url,
    },
    /// A book: its files and pictures.
    Book {
        /// Catalog id.
        catalog: String,
        /// Title, for the file name.
        title: String,
        /// Files offered, best first.
        files: Vec<File>,
        /// Large picture.
        cover: Option<Url>,
        /// Small picture.
        thumbnail: Option<Url>,
    },
}

/// The plugin's saved state.
#[derive(Debug)]
pub struct Store {
    dir: PathBuf,
    /// Catalogs in the order added.
    pub catalogs: Vec<Catalog>,
    items: BTreeMap<String, (u64, Record)>,
    counter: u64,
    items_loaded: bool,
    items_changed: bool,
}

/// Saving failed.
#[derive(Debug)]
pub struct SaveError;

/// FNV-1a, 64 bits: stable across versions, unlike the standard library's hasher.
fn hash(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

impl Store {
    /// Read what is saved in `dir`. Missing or damaged files count as empty.
    pub fn open(dir: &Path) -> Store {
        let mut store = Store {
            dir: dir.to_owned(),
            catalogs: Vec::new(),
            items: BTreeMap::new(),
            counter: 0,
            items_loaded: false,
            items_changed: false,
        };
        if let Some(v) = read_json(&dir.join("catalogs.json")) {
            for c in v
                .get("catalogs")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let (Some(id), Some(url)) = (
                    c.get("id").and_then(Value::as_str),
                    c.get("url").and_then(Value::as_str).and_then(Url::parse),
                ) else {
                    continue;
                };
                store.catalogs.push(Catalog {
                    id: id.to_owned(),
                    title: c
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or(&url.host)
                        .to_owned(),
                    url,
                    user: c.get("user").and_then(Value::as_str).map(str::to_owned),
                    password: c.get("password").and_then(Value::as_str).map(str::to_owned),
                    plain_ok: c.get("plain_ok").and_then(Value::as_bool).unwrap_or(false),
                });
            }
        }
        store
    }

    /// The catalog with this id.
    pub fn catalog(&self, id: &str) -> Option<&Catalog> {
        self.catalogs.iter().find(|c| c.id == id)
    }

    /// A new catalog id.
    pub fn new_id(&self) -> String {
        let mut n = self.catalogs.len() + 1;
        loop {
            let id = format!("c{n}"); // text-check: not for people (an id)
            if self.catalog(&id).is_none() {
                return id;
            }
            n += 1;
        }
    }

    /// Save the catalogs.
    pub fn save_catalogs(&self) -> Result<(), SaveError> {
        let list: Vec<Value> = self
            .catalogs
            .iter()
            .map(|c| {
                json!({"id": c.id, "title": c.title, "url": c.url.to_string(), "user": c.user,
                       "password": c.password, "plain_ok": c.plain_ok})
            })
            .collect();
        write_private(&self.dir.join("catalogs.json"), &json!({"catalogs": list}))
    }

    fn load_items(&mut self) {
        if self.items_loaded {
            return;
        }
        self.items_loaded = true;
        let Some(v) = read_json(&self.dir.join("items.json")) else {
            return;
        };
        let Some(m) = v.get("items").and_then(Value::as_object) else {
            return;
        };
        for (id, r) in m.iter().take(MAX_ITEMS) {
            let n = r.get("n").and_then(Value::as_u64).unwrap_or(0);
            if let Some(rec) = record_from_json(r) {
                self.counter = self.counter.max(n);
                self.items.insert(id.clone(), (n, rec));
            }
        }
    }

    /// Remember an entry from `catalog` and return its item id.
    pub fn remember(&mut self, catalog: &str, entry: &Entry) -> String {
        self.load_items();
        let (kind, key, rec) = if let Some(url) = &entry.folder {
            (
                "f",
                url.to_string(),
                Record::Folder {
                    catalog: catalog.to_owned(),
                    url: url.clone(),
                },
            )
        } else {
            // The catalog's own id is stable; failing that, the best file's address without its
            // query, which may hold a signature that changes.
            let key = entry.id.clone().unwrap_or_else(|| {
                entry
                    .files
                    .first()
                    .map(|f| {
                        let mut u = f.url.clone();
                        u.query = None;
                        u.to_string()
                    })
                    .unwrap_or_default()
            });
            (
                "b",
                key,
                Record::Book {
                    catalog: catalog.to_owned(),
                    title: entry.title.clone(),
                    files: entry.files.clone(),
                    cover: entry.cover.clone(),
                    thumbnail: entry.thumbnail.clone(),
                },
            )
        };
        let id = format!("{catalog}.{kind}{}", hash(&key));
        self.counter += 1;
        self.items.insert(id.clone(), (self.counter, rec));
        self.items_changed = true;
        if self.items.len() > MAX_ITEMS {
            let mut by_age: Vec<(u64, String)> = self
                .items
                .iter()
                .map(|(k, (n, _))| (*n, k.clone()))
                .collect();
            by_age.sort();
            for (_, k) in by_age.into_iter().take(self.items.len() - MAX_ITEMS) {
                self.items.remove(&k);
            }
        }
        id
    }

    /// What `id` stands for, if it was seen.
    pub fn record(&mut self, id: &str) -> Option<&Record> {
        self.load_items();
        self.items.get(id).map(|(_, r)| r)
    }

    /// Forget every item of `catalog`.
    pub fn forget(&mut self, catalog: &str) {
        self.load_items();
        let prefix = format!("{catalog}.");
        self.items.retain(|k, _| !k.starts_with(&prefix));
        self.items_changed = true;
    }

    /// Save the item records if they changed.
    pub fn save_items(&mut self) -> Result<(), SaveError> {
        if !self.items_changed {
            return Ok(());
        }
        let mut m = Map::new();
        for (id, (n, r)) in &self.items {
            let mut v = record_to_json(r);
            if let Value::Object(o) = &mut v {
                o.insert("n".into(), Value::from(*n));
            }
            m.insert(id.clone(), v);
        }
        write_private(&self.dir.join("items.json"), &json!({"items": m}))?;
        self.items_changed = false;
        Ok(())
    }
}

fn record_to_json(r: &Record) -> Value {
    match r {
        Record::Folder { catalog, url } => json!({"c": catalog, "folder": url.to_string()}),
        Record::Book {
            catalog,
            title,
            files,
            cover,
            thumbnail,
        } => json!({
            "c": catalog, "title": title,
            "files": files.iter().map(|f| json!({"url": f.url.to_string(), "type": f.media_type, "size": f.size})).collect::<Vec<_>>(),
            "cover": cover.as_ref().map(Url::to_string),
            "thumbnail": thumbnail.as_ref().map(Url::to_string),
        }),
    }
}

fn record_from_json(v: &Value) -> Option<Record> {
    let catalog = v.get("c")?.as_str()?.to_owned();
    if let Some(f) = v.get("folder") {
        return Some(Record::Folder {
            catalog,
            url: Url::parse(f.as_str()?)?,
        });
    }
    let url = |k: &str| v.get(k).and_then(Value::as_str).and_then(Url::parse);
    Some(Record::Book {
        catalog,
        title: v
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        files: v
            .get("files")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|f| {
                Some(File {
                    url: Url::parse(f.get("url")?.as_str()?)?,
                    media_type: f.get("type")?.as_str()?.to_owned(),
                    size: f.get("size").and_then(Value::as_u64),
                })
            })
            .collect(),
        cover: url("cover"),
        thumbnail: url("thumbnail"),
    })
}

fn read_json(path: &Path) -> Option<Value> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() > 64 * 1024 * 1024 {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

/// Write a file readable by the user only, replacing the old one in one step.
pub fn write_private(path: &Path, v: &Value) -> Result<(), SaveError> {
    let tmp = path.with_extension("tmp");
    let _ = std::fs::remove_file(&tmp);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(|_| SaveError)?;
    f.write_all(v.to_string().as_bytes())
        .map_err(|_| SaveError)?;
    f.sync_all().map_err(|_| SaveError)?;
    std::fs::rename(&tmp, path).map_err(|_| SaveError)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("koreink-opds-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::create_dir_all(&d);
        d
    }

    #[test]
    fn saved_privately_and_read_back() {
        let dir = temp_dir("store");
        let mut s = Store::open(&dir);
        let Some(url) = Url::parse("https://books.example/opds/key123") else {
            return;
        };
        s.catalogs.push(Catalog {
            id: s.new_id(),
            title: "Home".into(),
            url: url.clone(),
            user: Some("me".into()),
            password: Some("secret".into()),
            plain_ok: false,
        });
        assert!(s.save_catalogs().is_ok());
        let entry = Entry {
            id: Some("urn:uuid:1".into()),
            title: "Book".into(),
            files: vec![File {
                url: url.clone(),
                media_type: "application/epub+zip".into(),
                size: None,
            }],
            ..Entry::default()
        };
        let id = s.remember("c1", &entry);
        assert!(id.starts_with("c1.b"));
        assert!(!id.contains("key123"));
        assert_eq!(s.remember("c1", &entry), id, "the same entry keeps its id");
        assert!(s.save_items().is_ok());
        for f in ["catalogs.json", "items.json"] {
            let mode = std::fs::metadata(dir.join(f)).map(|m| m.permissions().mode() & 0o777);
            assert_eq!(mode.ok(), Some(0o600), "{f}");
        }
        let mut again = Store::open(&dir);
        assert_eq!(again.catalogs.len(), 1);
        assert_eq!(again.catalogs[0].password.as_deref(), Some("secret"));
        assert!(matches!(again.record(&id), Some(Record::Book { .. })));
        again.forget("c1");
        assert!(again.record(&id).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn damaged_files_are_empty() {
        let dir = temp_dir("damaged");
        let _ = std::fs::write(dir.join("catalogs.json"), "{not json");
        let _ = std::fs::write(dir.join("items.json"), "[]");
        let mut s = Store::open(&dir);
        assert!(s.catalogs.is_empty());
        assert!(s.record("c1.bx").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
