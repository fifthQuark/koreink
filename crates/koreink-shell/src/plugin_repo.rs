// SPDX-License-Identifier: MIT OR Apache-2.0
//! Plugin sources (D86, docs/21 "Publishing plugins"): web addresses of a `plugins.json` that
//! lists plugins to download. There is none built in; the owner adds their own in Settings >
//! Plugins. A listed plugin is one archive, or a folder whose files the list names (D93). It is
//! downloaded, each file checked against the size and SHA-256 the list gives, and then goes
//! through the same checks and Install page as a file (`koreink_plugin::install`).
//!
//! The list and the plugins are read over `https`, or plain `http` on this device or the local
//! network only, as for a sync server at home.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use koreink_opds::http::{self, HttpError, Sink};
use koreink_opds::url::Url;
use koreink_plugin::manifest::Text as Words;
use sha2::{Digest, Sha256};

/// The file that keeps the addresses, one to a line, in Kore Ink's settings folder.
const FILE: &str = "plugin-sources"; // text-check: not for people (a file name)
/// Largest list.
const MAX_LIST: u64 = 1024 * 1024;
/// Largest plugin download, as `koreink_plugin::install` takes.
const MAX_PLUGIN: u64 = 64 * 1024 * 1024;

/// One plugin on a source's list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// Its id, as in its `plugin.toml`.
    pub id: String,
    /// Its name.
    pub name: Words,
    /// Its version, as the list gives it.
    pub version: String,
    /// What it does, if the list says.
    pub description: Option<Words>,
    /// Where to download it, from the list's own address: the archive, or the folder.
    pub url: Url,
    /// Its size in bytes, all files together for a folder.
    pub size: u64,
    /// Its SHA-256, in lower-case hex; empty for a folder, whose files each have one.
    pub sha256: String,
    /// For a plugin kept as a folder, its files; empty for an archive.
    pub files: Vec<ListedFile>,
}

/// One file of a plugin kept as a folder on the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedFile {
    /// Where it goes inside the plugin's folder, such as `lib/helper.py`.
    pub path: PathBuf,
    /// Where to download it.
    pub url: Url,
    /// Its size in bytes.
    pub size: u64,
    /// Its SHA-256, in lower-case hex; empty for a file read at a fixed commit of a GitHub
    /// repository, which is checked by size.
    pub sha256: String,
    /// It is a program, to be made runnable.
    pub runs: bool,
}

/// A source's list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Index {
    /// The source's name, if it gives one.
    pub name: Option<Words>,
    /// Its plugins, in the list's order.
    pub plugins: Vec<Listed>,
}

/// Why a list or a plugin could not be had.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failed {
    /// Not a web address, or plain `http` away from the local network.
    Address,
    /// The server could not be reached.
    Offline,
    /// The server answered with an error, or something that is not a plugin list.
    NotAList,
    /// The download is not the file the list describes.
    NotTheFile,
    /// It could not be written.
    Write,
}

/// The saved sources, in the order added.
pub fn sources() -> Vec<String> {
    path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| {
            t.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Keep `list` as the sources.
pub fn save(list: &[String]) -> std::io::Result<()> {
    let p = path().ok_or_else(|| std::io::Error::other("HOME"))?; // text-check: not for people
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = p.with_extension("new");
    let mut text = String::new();
    for l in list {
        text.push_str(l);
        text.push('\n');
    }
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &p)
}

fn path() -> Option<PathBuf> {
    crate::settings::path().and_then(|p| p.parent().map(|d| d.join(FILE)))
}

/// The list's file name, which nobody has to type.
pub const LIST: &str = "plugins.json"; // text-check: not for people (a file name)

/// The address typed, as a source address: `https`, or `http` on the local network. An address
/// without a scheme is taken as `https`. A domain alone, or an address ending in `/`, stands for
/// the `plugins.json` there; a GitHub repository's address and any other are kept as typed.
pub fn address(typed: &str) -> Result<Url, Failed> {
    let t = typed.trim();
    let full = if t.contains("://") {
        t.to_owned()
    } else {
        format!("https://{t}") // text-check: not for people (a scheme)
    };
    let mut url = Url::parse(&full).ok_or(Failed::Address)?;
    if url.query.is_none() && url.path.ends_with('/') && GitHub::from(&url).is_none() {
        url.path.push_str(LIST);
    }
    if allowed(&url) {
        Ok(url)
    } else {
        Err(Failed::Address)
    }
}

pub(crate) fn allowed(url: &Url) -> bool {
    url.is_secure() || (url.scheme == "http" && url.is_local())
}

/// Read the list at `url`: a `plugins.json`, or a GitHub repository whose folders are plugins.
/// Runs off the main thread.
pub fn fetch(url: &Url) -> Result<Index, Failed> {
    if !allowed(url) {
        return Err(Failed::Address);
    }
    if let Some(repo) = GitHub::from(url) {
        let api = Url::parse(GITHUB_API).ok_or(Failed::Address)?;
        let raw = Url::parse(GITHUB_RAW).ok_or(Failed::Address)?;
        return repo.list(&api, &raw);
    }
    let body = get_small(url, "application/json, */*;q=0.1", MAX_LIST)?;
    parse(&body.0, &body.1)
}

/// Read `url` into memory, at most `max` bytes, and say where it was read in the end.
fn get_small(url: &Url, accept: &str, max: u64) -> Result<(Vec<u8>, Url), Failed> {
    let got = http::get(
        url,
        accept,
        None,
        max,
        Sink::Memory(Vec::new()),
        &mut http::NoWatch,
    )
    .map_err(failed)?;
    let Sink::Memory(body) = got.sink else {
        return Err(Failed::NotAList);
    };
    Ok((body, got.url))
}

const GITHUB_API: &str = "https://api.github.com/"; // text-check: not for people (an address)
const GITHUB_RAW: &str = "https://raw.githubusercontent.com/"; // text-check: not for people (an address)
/// Largest listing of a repository's files.
const MAX_TREE: u64 = 8 * 1024 * 1024;

/// A GitHub repository given as a source, such as `https://github.com/owner/plugins`, or
/// `.../tree/BRANCH` for another branch than the default (D93). Each folder at its top holding a
/// `plugin.toml` is a plugin, and that file says its id, name, description and version, so the
/// repository needs no `plugins.json`. Files are read at one commit, so a list and its downloads
/// always match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitHub {
    /// The owner, a user or an organization.
    pub owner: String,
    /// The repository's name.
    pub repo: String,
    /// The branch or tag, or `None` for the default branch.
    pub reference: Option<String>,
}

/// A name GitHub allows for an owner or a repository.
fn github_name(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 100
        && !n.starts_with('.')
        && n.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

impl GitHub {
    /// The repository `url` names, if it is a GitHub repository's address.
    pub fn from(url: &Url) -> Option<GitHub> {
        if !url.is_secure() || !matches!(url.host.as_str(), "github.com" | "www.github.com") {
            return None;
        }
        let parts: Vec<&str> = url.path.split('/').filter(|p| !p.is_empty()).collect();
        let (owner, repo, rest) = match parts.as_slice() {
            [o, r, rest @ ..] => (*o, r.trim_end_matches(".git"), rest),
            _ => return None,
        };
        if !github_name(owner) || !github_name(repo) {
            return None;
        }
        let reference = match rest {
            [] => None,
            ["tree", r @ ..] if !r.is_empty() => {
                let r = r.join("/");
                // Branch and tag names: plain words between slashes.
                if r.split('/').all(|p| {
                    !p.is_empty()
                        && p != ".."
                        && p.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
                }) {
                    Some(r)
                } else {
                    return None;
                }
            }
            _ => return None,
        };
        Some(GitHub {
            owner: owner.to_owned(),
            repo: repo.to_owned(),
            reference,
        })
    }

    /// The repository's plugins, read through GitHub's interface at `api` and its files at `raw`.
    pub fn list(&self, api: &Url, raw: &Url) -> Result<Index, Failed> {
        let base = format!("repos/{}/{}/", self.owner, self.repo); // text-check: not for people (an address)
        // The commit the branch is at now.
        let reference = self.reference.as_deref().unwrap_or("HEAD");
        let at = api
            .join(&format!("{base}commits/{reference}")) // text-check: not for people (an address)
            .ok_or(Failed::Address)?;
        let (sha, _) = get_small(&at, "application/vnd.github.sha", 1024)?;
        let commit = String::from_utf8(sha).map_err(|_| Failed::NotAList)?;
        let commit = commit.trim().to_ascii_lowercase();
        if commit.len() != 40 || !commit.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Failed::NotAList);
        }
        let at = api
            .join(&format!("{base}git/trees/{commit}?recursive=1")) // text-check: not for people (an address)
            .ok_or(Failed::Address)?;
        let (tree, _) = get_small(&at, "application/vnd.github+json", MAX_TREE)?;
        let tree: serde_json::Value =
            serde_json::from_slice(&tree).map_err(|_| Failed::NotAList)?;
        let entries = tree
            .get("tree")
            .and_then(serde_json::Value::as_array)
            .ok_or(Failed::NotAList)?;
        let folder_of = |e: &serde_json::Value| -> Option<String> {
            let path = e.get("path")?.as_str()?;
            let (folder, name) = path.split_once('/')?;
            (name == "plugin.toml" && e.get("type")?.as_str()? == "blob").then(|| folder.to_owned())
        };
        let files_at = raw
            .join(&format!("{}/{}/{commit}/", self.owner, self.repo)) // text-check: not for people (an address)
            .ok_or(Failed::Address)?;
        let mut plugins = Vec::new();
        for folder in entries.iter().filter_map(folder_of) {
            if let Some(p) = self.plugin(entries, &folder, &files_at) {
                plugins.push(p);
            }
        }
        Ok(Index {
            name: Some(Words {
                english: format!("{}/{}", self.owner, self.repo), // text-check: not for people (a repository's name)
                translated: Default::default(),
            }),
            plugins,
        })
    }

    /// The plugin in `folder`, from the repository's list of files, or `None` when it cannot be
    /// installed: a link or another repository inside, a name that is not plain, too large, or a
    /// `plugin.toml` that cannot be read.
    fn plugin(
        &self,
        entries: &[serde_json::Value],
        folder: &str,
        files_at: &Url,
    ) -> Option<Listed> {
        let prefix = format!("{folder}/");
        let at = files_at.join(&format!("{}/", escaped(Path::new(folder))?))?;
        let mut files = Vec::new();
        let mut total = 0u64;
        for e in entries {
            let Some(path) = e.get("path").and_then(serde_json::Value::as_str) else {
                continue;
            };
            let Some(inside) = path.strip_prefix(&prefix) else {
                continue;
            };
            let mode = e.get("mode").and_then(serde_json::Value::as_str)?;
            match (e.get("type").and_then(serde_json::Value::as_str)?, mode) {
                ("tree", _) => continue,
                ("blob", "100644" | "100755") => {}
                // A link or another repository: not plain files.
                _ => return None,
            }
            let path = koreink_plugin::install::plain_path(inside)?;
            let size = e.get("size").and_then(serde_json::Value::as_u64)?;
            total = total.checked_add(size)?;
            if total > MAX_PLUGIN || files.len() >= koreink_plugin::install::MAX_ENTRIES {
                return None;
            }
            files.push(ListedFile {
                url: at.join(&escaped(&path)?)?,
                path,
                size,
                // Read at one commit, whose files GitHub never changes; the size is checked.
                sha256: String::new(),
                runs: mode == "100755",
            });
        }
        let toml_file = files.iter().find(|f| f.path == Path::new("plugin.toml"))?;
        let (text, _) = get_small(
            &toml_file.url,
            "text/plain, */*",
            koreink_plugin::manifest::MAX_FILE as u64,
        )
        .ok()?;
        let m = koreink_plugin::manifest::Manifest::parse(std::str::from_utf8(&text).ok()?).ok()?;
        Some(Listed {
            id: m.id,
            name: m.name,
            version: m.version.unwrap_or_default(),
            description: m.description,
            url: at,
            size: total,
            sha256: String::new(),
            files,
        })
    }
}

/// Read a list from `body`, read at `base`.
pub fn parse(body: &[u8], base: &Url) -> Result<Index, Failed> {
    let v: serde_json::Value = serde_json::from_slice(body).map_err(|_| Failed::NotAList)?;
    if v.get("koreink-plugins").and_then(serde_json::Value::as_u64) != Some(1) {
        return Err(Failed::NotAList);
    }
    let plugins = v
        .get("plugins")
        .and_then(serde_json::Value::as_array)
        .ok_or(Failed::NotAList)?
        .iter()
        .filter_map(|p| listed(p, base))
        .collect();
    Ok(Index {
        name: v.get("name").and_then(words),
        plugins,
    })
}

fn text_of(v: &serde_json::Value, k: &str) -> Option<String> {
    v.get(k)
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
}

fn hash_of(v: &serde_json::Value) -> Option<String> {
    let sha256 = text_of(v, "sha256")?.to_ascii_lowercase();
    (sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit())).then_some(sha256)
}

fn listed(p: &serde_json::Value, base: &Url) -> Option<Listed> {
    let id = text_of(p, "id").filter(|i| !i.is_empty())?;
    let (url, size, sha256, files) = match p.get("files") {
        Some(files) => {
            let (url, files) = folder(p, files, base, &id)?;
            (
                url,
                files.iter().map(|f| f.size).sum(),
                String::new(),
                files,
            )
        }
        None => {
            let url = base.join(&text_of(p, "file")?)?;
            if !allowed(&url) {
                return None;
            }
            let sha256 = hash_of(p)?;
            let size = p.get("size").and_then(serde_json::Value::as_u64)?;
            if size == 0 || size > MAX_PLUGIN {
                return None;
            }
            (url, size, sha256, Vec::new())
        }
    };
    Some(Listed {
        name: p.get("name").and_then(words)?,
        id,
        version: text_of(p, "version").unwrap_or_default(),
        description: p.get("description").and_then(words),
        url,
        size,
        sha256,
        files,
    })
}

/// A plugin kept as a folder: `folder` (the id when not given), relative to the list, and
/// `files`, each with its `path` inside the folder, `size`, `sha256` and, for a program,
/// `"run": true`. The whole entry is left out when any file is not plain or not checkable, or
/// they are too many or too large together, as for a package.
fn folder(
    p: &serde_json::Value,
    files: &serde_json::Value,
    base: &Url,
    id: &str,
) -> Option<(Url, Vec<ListedFile>)> {
    let mut name = text_of(p, "folder").unwrap_or_else(|| id.to_owned());
    if !name.ends_with('/') {
        name.push('/');
    }
    let at = base.join(&name)?;
    if !allowed(&at) {
        return None;
    }
    let files = files.as_array()?;
    if files.is_empty() || files.len() > koreink_plugin::install::MAX_ENTRIES {
        return None;
    }
    let mut out: Vec<ListedFile> = Vec::with_capacity(files.len());
    let mut total = 0u64;
    for f in files {
        let path = koreink_plugin::install::plain_path(&text_of(f, "path")?)?;
        if out.iter().any(|o| o.path == path) {
            return None;
        }
        let size = f.get("size").and_then(serde_json::Value::as_u64)?;
        total = total.checked_add(size)?;
        if total > MAX_PLUGIN {
            return None;
        }
        let url = at.join(&escaped(&path)?)?;
        // Inside the folder, and on a server that may be used.
        if !allowed(&url) || !url.path.starts_with(&at.path) || url.host != at.host {
            return None;
        }
        out.push(ListedFile {
            url,
            size,
            sha256: hash_of(f)?,
            runs: f.get("run").and_then(serde_json::Value::as_bool) == Some(true),
            path,
        });
    }
    Some((at, out))
}

/// `path` written for a web address: each part percent-encoded, joined with slashes.
fn escaped(path: &Path) -> Option<String> {
    let mut out = String::new();
    for (i, part) in path.components().enumerate() {
        let std::path::Component::Normal(part) = part else {
            return None;
        };
        if i > 0 {
            out.push('/');
        }
        for b in part.to_str()?.bytes() {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                out.push(char::from(b));
            } else {
                out.push_str(&format!("%{b:02X}")); // text-check: not for people (percent-encoding)
            }
        }
    }
    Some(out)
}

/// A text, or a table of texts by language with `en` the fallback.
fn words(v: &serde_json::Value) -> Option<Words> {
    match v {
        serde_json::Value::String(s) => Some(Words {
            english: s.clone(),
            translated: Default::default(),
        }),
        serde_json::Value::Object(m) => {
            let english = m.get("en").and_then(serde_json::Value::as_str)?.to_owned(); // text-check: not for people (a language tag)
            let translated = m
                .iter()
                .filter(|(k, _)| k.as_str() != "en") // text-check: not for people (a language tag)
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_owned())))
                .collect();
            Some(Words {
                english,
                translated,
            })
        }
        _ => None,
    }
}

/// Download `p` into `dir`, check it against the list, and give the file, or the folder for a
/// plugin kept as a folder. Runs off the main thread.
pub fn download(p: &Listed, dir: &Path) -> Result<PathBuf, Failed> {
    std::fs::create_dir_all(dir).map_err(|_| Failed::Write)?;
    if !p.files.is_empty() {
        return download_folder(p, dir);
    }
    let name = p
        .url
        .path
        .rsplit('/')
        .next()
        .filter(|n| !n.is_empty() && !n.starts_with('.') && !n.contains('\\'))
        .unwrap_or("plugin.tar.xz"); // text-check: not for people (a file name)
    let file = dir.join(name);
    let result = (|| {
        let mut f = std::fs::File::create(&file).map_err(|_| Failed::Write)?;
        http::get(
            &p.url,
            "application/x-xz, application/x-tar, application/zip, */*;q=0.1",
            None,
            p.size,
            Sink::File(&mut f),
            &mut http::NoWatch,
        )
        .map_err(failed)?;
        f.flush().map_err(|_| Failed::Write)?;
        if matches(&file, p.size, &p.sha256) {
            Ok(file.clone())
        } else {
            Err(Failed::NotTheFile)
        }
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&file);
    }
    result
}

/// Download each of a folder plugin's files into a new folder in `dir`, named by the plugin's
/// id, checking each against the list. Nothing is left when one fails.
fn download_folder(p: &Listed, dir: &Path) -> Result<PathBuf, Failed> {
    // The id comes from the list: used as a folder name only when it is one plain name.
    let name = koreink_plugin::install::plain_path(&p.id)
        .filter(|n| n.components().count() == 1 && !p.id.starts_with('.'))
        .unwrap_or_else(|| PathBuf::from("plugin")); // text-check: not for people (a folder name)
    let into = dir.join(name);
    let _ = std::fs::remove_dir_all(&into);
    std::fs::create_dir(&into).map_err(|_| Failed::Write)?;
    let result = (|| {
        for f in &p.files {
            let dest = into.join(&f.path);
            if let Some(d) = dest.parent() {
                std::fs::create_dir_all(d).map_err(|_| Failed::Write)?;
            }
            let mut out = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&dest)
                .map_err(|_| Failed::Write)?;
            if f.size > 0 {
                http::get(
                    &f.url,
                    "*/*",
                    None,
                    f.size,
                    Sink::File(&mut out),
                    &mut http::NoWatch,
                )
                .map_err(failed)?;
            }
            out.flush().map_err(|_| Failed::Write)?;
            drop(out);
            if !matches(&dest, f.size, &f.sha256) {
                return Err(Failed::NotTheFile);
            }
            #[cfg(unix)]
            if f.runs {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755))
                    .map_err(|_| Failed::Write)?;
            }
        }
        Ok(into.clone())
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&into);
    }
    result
}

fn failed(e: HttpError) -> Failed {
    match e {
        HttpError::Offline | HttpError::Certificate => Failed::Offline,
        HttpError::TooBig => Failed::NotTheFile,
        HttpError::Write => Failed::Write,
        _ => Failed::NotAList,
    }
}

/// The file has the listed size and SHA-256.
fn matches(path: &Path, want_size: u64, want_sha256: &str) -> bool {
    let Ok(mut f) = std::fs::File::open(path) else {
        return false;
    };
    let mut hash = Sha256::new();
    let mut size = 0u64;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                size += n as u64;
                hash.update(&buf[..n]);
            }
            Err(_) => return false,
        }
    }
    let hex: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    size == want_size && (want_sha256.is_empty() || hex == want_sha256)
}

#[cfg(test)]
mod tests {
    use std::io::BufRead;

    use super::*;

    fn base() -> Url {
        Url::parse("https://plugins.example.org/koreink/plugins.json").unwrap()
    }

    #[test]
    fn a_list_is_read_and_bad_entries_are_left_out() {
        let sha = "a".repeat(64);
        let body = format!(
            r#"{{"koreink-plugins": 1, "name": {{"en": "Home", "he": "בית"}},
              "plugins": [
                {{"id": "org.example.sample-articles", "name": "Sample Articles", "version": "1.0",
                  "description": {{"en": "Articles", "he": "מאמרים"}},
                  "file": "sample-articles-1.0.tar.xz", "size": 1200, "sha256": "{sha}"}},
                {{"id": "org.example.nohash", "name": "No Hash", "file": "a.tar", "size": 5}},
                {{"id": "org.example.plain", "name": "Plain", "file": "http://far.example.org/p.tar",
                  "size": 5, "sha256": "{sha}"}}
              ]}}"#
        );
        let i = parse(body.as_bytes(), &base()).unwrap();
        assert_eq!(i.name.as_ref().unwrap().get(&["he"]), "בית");
        assert_eq!(i.plugins.len(), 1);
        let p = &i.plugins[0];
        assert_eq!(p.id, "org.example.sample-articles");
        assert_eq!(
            p.url.to_string(),
            "https://plugins.example.org/koreink/sample-articles-1.0.tar.xz"
        );
        assert_eq!(p.description.as_ref().unwrap().get(&["en"]), "Articles");
    }

    #[test]
    fn something_else_is_not_a_list() {
        assert_eq!(parse(b"{}", &base()), Err(Failed::NotAList));
        assert_eq!(parse(b"<html>", &base()), Err(Failed::NotAList));
    }

    #[test]
    fn addresses() {
        assert!(address("plugins.example.org/p.json").is_ok_and(|u| u.is_secure()));
        assert_eq!(
            address("http://plugins.example.org/p.json"),
            Err(Failed::Address)
        );
        assert!(address("http://192.168.1.5/p.json").is_ok());
        assert_eq!(address("not an address at all"), Err(Failed::Address));
    }

    #[test]
    fn a_domain_is_enough() {
        let at = |t: &str| address(t).unwrap().to_string();
        let list = "https://plugins.example.org/plugins.json";
        for typed in [
            "plugins.example.org",
            " Plugins.Example.org ",
            "plugins.example.org/",
            "https://plugins.example.org",
            "plugins.example.org/plugins.json",
        ] {
            assert_eq!(at(typed), list, "{typed}");
        }
        assert_eq!(
            at("example.org/koreink/"),
            "https://example.org/koreink/plugins.json"
        );
        assert_eq!(
            at("http://192.168.1.5:8000"),
            "http://192.168.1.5:8000/plugins.json"
        );
        // Anything more exact is used as typed.
        assert_eq!(at("example.org/list"), "https://example.org/list");
        assert_eq!(at("example.org/?list=1"), "https://example.org/?list=1");
        assert_eq!(address("http://plugins.example.org"), Err(Failed::Address));
        // A GitHub repository stays one, with or without the last slash.
        for typed in ["github.com/owner/plugins", "github.com/owner/plugins/"] {
            let url = address(typed).unwrap();
            assert!(
                GitHub::from(&url).is_some_and(|g| g.repo == "plugins"),
                "{typed}"
            );
        }
    }

    /// Serve `body` once on a local port, and give the base address.
    fn serve(body: Vec<u8>) -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            if let Ok((mut s, _)) = l.accept() {
                let mut r = std::io::BufReader::new(s.try_clone().unwrap());
                let mut line = String::new();
                while r.read_line(&mut line).is_ok_and(|n| n > 2) {
                    line.clear();
                }
                let _ = write!(
                    s,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(&body);
            }
        });
        format!("http://127.0.0.1:{port}")
    }

    fn listed_for(body: &[u8], url: &str) -> Listed {
        let hex: String = Sha256::digest(body)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        Listed {
            id: "org.example.t".into(),
            name: Words::default(),
            version: "1".into(),
            description: None,
            url: Url::parse(url).unwrap(),
            size: body.len() as u64,
            sha256: hex,
            files: Vec::new(),
        }
    }

    fn hex(body: &[u8]) -> String {
        Sha256::digest(body)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    #[test]
    fn a_folder_plugin_is_read_from_the_list() {
        let (a, b) = (hex(b"toml"), hex(b"prog"));
        let body = format!(
            r#"{{"koreink-plugins": 1, "plugins": [
                {{"id": "org.example.sample-articles", "name": "Sample Articles", "version": "1.1",
                  "folder": "sample-articles", "files": [
                    {{"path": "plugin.toml", "size": 4, "sha256": "{a}"}},
                    {{"path": "bin/sample articles", "size": 4, "sha256": "{b}", "run": true}}]}},
                {{"id": "org.example.climb", "name": "Climb", "files": [
                    {{"path": "../plugin.toml", "size": 4, "sha256": "{a}"}}]}},
                {{"id": "org.example.twice", "name": "Twice", "files": [
                    {{"path": "a", "size": 4, "sha256": "{a}"}},
                    {{"path": "./a", "size": 4, "sha256": "{a}"}}]}},
                {{"id": "org.example.away", "name": "Away", "folder": "https://far.example.org/x/",
                  "files": [{{"path": "plugin.toml", "size": 4, "sha256": "{a}"}}]}},
                {{"id": "org.example.nohash", "name": "No Hash", "files": [
                    {{"path": "plugin.toml", "size": 4}}]}}
              ]}}"#
        );
        let i = parse(body.as_bytes(), &base()).unwrap();
        // Only the plain one; a folder on another https server is allowed too.
        let ids: Vec<&str> = i.plugins.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["org.example.sample-articles", "org.example.away"]);
        let p = &i.plugins[0];
        assert_eq!(p.size, 8);
        assert_eq!(
            p.files[1].url.to_string(),
            "https://plugins.example.org/koreink/sample-articles/bin/sample%20articles"
        );
        assert!(p.files[1].runs && !p.files[0].runs);
    }

    /// Serve each of `files` (path, body) on a local port, one connection each, in any order.
    fn serve_files(files: Vec<(&'static str, Vec<u8>)>) -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for _ in 0..files.len() {
                let Ok((mut s, _)) = l.accept() else { return };
                let mut r = std::io::BufReader::new(s.try_clone().unwrap());
                let mut first = String::new();
                let _ = r.read_line(&mut first);
                let mut line = String::new();
                while r.read_line(&mut line).is_ok_and(|n| n > 2) {
                    line.clear();
                }
                let want = first.split(' ').nth(1).unwrap_or("");
                let body = files
                    .iter()
                    .find(|(p, _)| *p == want)
                    .map(|(_, b)| b.clone())
                    .unwrap_or_default();
                let _ = write!(
                    s,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(&body);
            }
        });
        format!("http://127.0.0.1:{port}")
    }

    #[test]
    fn a_folder_plugin_downloads_file_by_file() {
        let dir = std::env::temp_dir().join(format!("koreink-repo-folder-{}", std::process::id()));
        let toml = b"id = 1".to_vec();
        let prog = b"#!/bin/sh".to_vec();
        let at = serve_files(vec![
            ("/p/sample-articles/plugin.toml", toml.clone()),
            ("/p/sample-articles/bin/run", prog.clone()),
        ]);
        let body = format!(
            r#"{{"koreink-plugins": 1, "plugins": [{{"id": "org.example.sample-articles", "name": "T",
                "folder": "sample-articles/", "files": [
                  {{"path": "plugin.toml", "size": {}, "sha256": "{}"}},
                  {{"path": "bin/run", "size": {}, "sha256": "{}", "run": true}}]}}]}}"#,
            toml.len(),
            hex(&toml),
            prog.len(),
            hex(&prog)
        );
        let base = Url::parse(&format!("{at}/p/plugins.json")).unwrap();
        let i = parse(body.as_bytes(), &base).unwrap();
        let got = download(&i.plugins[0], &dir).unwrap();
        assert_eq!(got, dir.join("org.example.sample-articles"));
        assert_eq!(std::fs::read(got.join("bin/run")).unwrap(), prog);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(got.join("bin/run"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o755);
        }
        // A file that is not what the list says leaves nothing behind.
        let at = serve_files(vec![("/p/sample-articles/plugin.toml", b"id = 2".to_vec())]);
        let base = Url::parse(&format!("{at}/p/plugins.json")).unwrap();
        let mut p = parse(body.as_bytes(), &base).unwrap().plugins.remove(0);
        p.files.truncate(1);
        assert_eq!(download(&p, &dir), Err(Failed::NotTheFile));
        assert!(!dir.join("org.example.sample-articles").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_download_is_checked_against_the_list() {
        let dir = std::env::temp_dir().join(format!("koreink-repo-{}", std::process::id()));
        let good = b"a plugin package".to_vec();
        let at = serve(good.clone());
        let p = listed_for(&good, &format!("{at}/t-1.tar"));
        let f = download(&p, &dir).unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), good);
        // A server that sends something else is refused, and nothing is left.
        let at = serve(b"something else, same size".to_vec());
        let mut p = listed_for(b"another plugin, same size", &format!("{at}/t-2.tar"));
        p.size = 25;
        assert_eq!(download(&p, &dir), Err(Failed::NotTheFile));
        assert!(!dir.join("t-2.tar").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn github_repository_addresses() {
        let gh = |s: &str| GitHub::from(&Url::parse(s).unwrap());
        assert_eq!(
            gh("https://github.com/fifthQuark/KoreInk-plugins"),
            Some(GitHub {
                owner: "fifthQuark".into(),
                repo: "KoreInk-plugins".into(),
                reference: None
            })
        );
        assert_eq!(
            gh("https://github.com/o/r.git/").map(|g| g.repo),
            Some("r".to_owned())
        );
        assert_eq!(
            gh("https://github.com/o/r/tree/feature/x").and_then(|g| g.reference),
            Some("feature/x".to_owned())
        );
        assert_eq!(gh("https://github.com/o"), None);
        assert_eq!(gh("https://github.com/o/r/blob/main/a"), None);
        assert_eq!(gh("https://github.com/o/r/tree/../x"), None);
        assert_eq!(gh("https://example.org/o/r"), None);
    }

    #[test]
    fn a_github_repository_lists_its_plugin_folders() {
        let commit = "0123456789abcdef0123456789abcdef01234567";
        let toml = "id = \"org.example.anki\"\nname = \"Anki\"\nversion = \"0.2\"\n\
                    description = \"Cards\"\nprotocol = 1\nexec = \"./anki.py\"\n\
                    abilities = [\"reader\"]\n";
        let tree = format!(
            r#"{{"sha": "x", "truncated": false, "tree": [
              {{"path": "README.md", "mode": "100644", "type": "blob", "size": 5}},
              {{"path": "anki", "mode": "040000", "type": "tree"}},
              {{"path": "anki/plugin.toml", "mode": "100644", "type": "blob", "size": {}}},
              {{"path": "anki/anki.py", "mode": "100755", "type": "blob", "size": 9}},
              {{"path": "anki/tests", "mode": "040000", "type": "tree"}},
              {{"path": "anki/tests/test anki.py", "mode": "100644", "type": "blob", "size": 3}},
              {{"path": "linked", "mode": "040000", "type": "tree"}},
              {{"path": "linked/plugin.toml", "mode": "100644", "type": "blob", "size": 3}},
              {{"path": "linked/run", "mode": "120000", "type": "blob", "size": 9}},
              {{"path": "notes/readme.txt", "mode": "100644", "type": "blob", "size": 3}}
            ]}}"#,
            toml.len()
        );
        let raw = format!("/raw/o/plugins/{commit}/anki/");
        let at = serve_files(vec![
            (
                "/api/repos/o/plugins/commits/HEAD",
                commit.as_bytes().to_vec(),
            ),
            (
                Box::leak(
                    format!("/api/repos/o/plugins/git/trees/{commit}?recursive=1").into_boxed_str(),
                ),
                tree.into_bytes(),
            ),
            (
                Box::leak(format!("{raw}plugin.toml").into_boxed_str()),
                toml.as_bytes().to_vec(),
            ),
        ]);
        let repo = GitHub::from(&Url::parse("https://github.com/o/plugins").unwrap()).unwrap();
        let i = repo
            .list(
                &Url::parse(&format!("{at}/api/")).unwrap(),
                &Url::parse(&format!("{at}/raw/")).unwrap(),
            )
            .unwrap();
        // The folder with a link inside is left out, and a folder without plugin.toml is not one.
        assert_eq!(i.plugins.len(), 1);
        let p = &i.plugins[0];
        assert_eq!(
            (p.id.as_str(), p.version.as_str()),
            ("org.example.anki", "0.2")
        );
        assert_eq!(p.name.get(&["en"]), "Anki");
        assert_eq!(p.files.len(), 3);
        let py = p
            .files
            .iter()
            .find(|f| f.path == Path::new("anki.py"))
            .unwrap();
        assert!(py.runs);
        assert_eq!(py.url.to_string(), format!("{at}{raw}anki.py"));
        let spaced = p
            .files
            .iter()
            .find(|f| f.path == Path::new("tests/test anki.py"))
            .unwrap();
        assert!(
            spaced
                .url
                .to_string()
                .ends_with("/anki/tests/test%20anki.py")
        );
        assert!(spaced.sha256.is_empty());
    }
}
