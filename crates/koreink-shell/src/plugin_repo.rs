// SPDX-License-Identifier: MIT OR Apache-2.0
//! Plugin sources (D86, docs/21 "Publishing plugins"): web addresses of a `plugins.json` that
//! lists plugins to download. There is none built in; the owner adds their own in Settings >
//! Plugins. A listed plugin is downloaded, checked against the size and SHA-256 the list gives,
//! and then goes through the same checks and Install page as a file (`koreink_plugin::install`).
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
    /// Where to download it, from the list's own address.
    pub url: Url,
    /// Its size in bytes.
    pub size: u64,
    /// Its SHA-256, in lower-case hex.
    pub sha256: String,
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

/// The address typed, as a source address: `https`, or `http` on the local network. An address
/// without a scheme is taken as `https`.
pub fn address(typed: &str) -> Result<Url, Failed> {
    let t = typed.trim();
    let full = if t.contains("://") {
        t.to_owned()
    } else {
        format!("https://{t}") // text-check: not for people (a scheme)
    };
    let url = Url::parse(&full).ok_or(Failed::Address)?;
    if allowed(&url) {
        Ok(url)
    } else {
        Err(Failed::Address)
    }
}

pub(crate) fn allowed(url: &Url) -> bool {
    url.is_secure() || (url.scheme == "http" && url.is_local())
}

/// Read the list at `url`. Runs off the main thread.
pub fn fetch(url: &Url) -> Result<Index, Failed> {
    if !allowed(url) {
        return Err(Failed::Address);
    }
    let got = http::get(
        url,
        "application/json, */*;q=0.1",
        None,
        MAX_LIST,
        Sink::Memory(Vec::new()),
        &mut http::NoWatch,
    )
    .map_err(failed)?;
    let Sink::Memory(body) = got.sink else {
        return Err(Failed::NotAList);
    };
    parse(&body, &got.url)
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

fn listed(p: &serde_json::Value, base: &Url) -> Option<Listed> {
    let text = |k: &str| {
        p.get(k)
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
    };
    let url = base.join(&text("file")?)?;
    if !allowed(&url) {
        return None;
    }
    let sha256 = text("sha256")?.to_ascii_lowercase();
    if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let size = p.get("size").and_then(serde_json::Value::as_u64)?;
    if size == 0 || size > MAX_PLUGIN {
        return None;
    }
    let id = text("id").filter(|i| !i.is_empty())?;
    Some(Listed {
        name: p.get("name").and_then(words)?,
        id,
        version: text("version").unwrap_or_default(),
        description: p.get("description").and_then(words),
        url,
        size,
        sha256,
    })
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

/// Download `p` into `dir`, check it against the list, and give the file. Runs off the main
/// thread.
pub fn download(p: &Listed, dir: &Path) -> Result<PathBuf, Failed> {
    std::fs::create_dir_all(dir).map_err(|_| Failed::Write)?;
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
            "application/x-xz, application/x-tar, */*;q=0.1",
            None,
            p.size,
            Sink::File(&mut f),
            &mut http::NoWatch,
        )
        .map_err(failed)?;
        f.flush().map_err(|_| Failed::Write)?;
        if matches(&file, p) {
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

fn failed(e: HttpError) -> Failed {
    match e {
        HttpError::Offline | HttpError::Certificate => Failed::Offline,
        HttpError::TooBig => Failed::NotTheFile,
        HttpError::Write => Failed::Write,
        _ => Failed::NotAList,
    }
}

/// The file has the listed size and SHA-256.
fn matches(path: &Path, p: &Listed) -> bool {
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
    size == p.size && hex == p.sha256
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
                {{"id": "org.example.tide", "name": "Tide Tables", "version": "1.0",
                  "description": {{"en": "Tides", "he": "גאות"}},
                  "file": "tide-tables-1.0.tar.xz", "size": 1200, "sha256": "{sha}"}},
                {{"id": "org.example.nohash", "name": "No Hash", "file": "a.tar", "size": 5}},
                {{"id": "org.example.plain", "name": "Plain", "file": "http://far.example.org/p.tar",
                  "size": 5, "sha256": "{sha}"}}
              ]}}"#
        );
        let i = parse(body.as_bytes(), &base()).unwrap();
        assert_eq!(i.name.as_ref().unwrap().get(&["he"]), "בית");
        assert_eq!(i.plugins.len(), 1);
        let p = &i.plugins[0];
        assert_eq!(p.id, "org.example.tide");
        assert_eq!(
            p.url.to_string(),
            "https://plugins.example.org/koreink/tide-tables-1.0.tar.xz"
        );
        assert_eq!(p.description.as_ref().unwrap().get(&["en"]), "Tides");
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
        }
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
}
