// SPDX-License-Identifier: MIT OR Apache-2.0
//! Dictionaries to download (docs/17, "Add"; D73). The list is ours: `data/freedict.toml`, made
//! by `scripts/freedict-list.py` from FreeDict's database, with each licence read in the
//! dictionary's own TEI header. A download is checked against the listed size and SHA-512 before
//! it is opened, and only the StarDict files in it are taken out, by name alone, so nothing in the
//! archive can write anywhere else.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use koreink_opds::http::{self, HttpError, Sink};
use koreink_opds::url::Url;
use sha2::{Digest, Sha512};

use crate::dictionaries::{self, CannotAdd, Dict};

/// The list, built into the shell.
const LIST: &str = include_str!("../data/freedict.toml");
/// Where the listed files are. `KOREINK_FREEDICT_BASE` points the downloads at another server,
/// for the simulator and the checks only.
const BASE: &str = "https://download.freedict.org/";
/// Largest unpacked archive.
const MAX_UNPACKED: u64 = 512 * 1024 * 1024;
/// The files kept from an archive.
const KEPT: [&str; 7] = [
    ".ifo", ".idx", ".idx.gz", ".dict", ".dict.dz", ".syn", ".syn.dz",
];

/// One dictionary on the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// FreeDict's name, such as `eng-fra`.
    pub name: String,
    /// The language of its words, as an ISO 639-3 code.
    pub from: String,
    /// The language of its definitions.
    pub to: String,
    /// How many words it has.
    pub words: u64,
    /// The download's size in bytes.
    pub size: u64,
    /// Where it is.
    pub url: String,
    /// Its SHA-512, in hexadecimal.
    pub sha512: String,
    /// Its licence, as an SPDX expression.
    pub licence: String,
}

/// The whole list, in the order of the file. `KOREINK_FREEDICT_LIST` names another list file, for
/// the simulator and the checks only.
pub fn list() -> Vec<Entry> {
    match std::env::var_os("KOREINK_FREEDICT_LIST") {
        Some(f) => parse(&std::fs::read_to_string(f).unwrap_or_default()),
        None => parse(LIST),
    }
}

fn parse(text: &str) -> Vec<Entry> {
    let Ok(doc) = text.parse::<toml_edit::DocumentMut>() else {
        return Vec::new();
    };
    let Some(items) = doc.get("dictionary").and_then(|d| d.as_array_of_tables()) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|t| {
            let s = |k: &str| t.get(k).and_then(|v| v.as_str()).map(str::to_owned);
            let n = |k: &str| {
                t.get(k)
                    .and_then(|v| v.as_integer())
                    .and_then(|n| u64::try_from(n).ok())
            };
            let e = Entry {
                name: s("name")?,
                from: s("from")?,
                to: s("to")?,
                words: n("words").unwrap_or(0),
                size: n("size")?,
                url: s("url")?,
                sha512: s("sha512")?,
                licence: s("licence")?,
            };
            (e.url.starts_with(BASE) && e.sha512.len() == 128).then_some(e)
        })
        .collect()
}

/// The languages on one side of the list, `from` or `to`, without repeats.
pub fn languages(list: &[Entry], from: bool) -> Vec<String> {
    let mut out: Vec<String> = list
        .iter()
        .map(|e| if from { &e.from } else { &e.to })
        .cloned()
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Whether `e` is already in `dir`: a download is kept in a folder named after its `.ifo`
/// file, which FreeDict names after the dictionary.
pub fn on_device(e: &Entry, dir: &Path) -> bool {
    dir.join(&e.name)
        .join(format!("{}.ifo", e.name)) // text-check: not for people (a file name)
        .symlink_metadata()
        .is_ok_and(|m| m.is_file())
}

/// Why a download did not end in a dictionary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failed {
    /// No network, or the server could not be reached.
    Offline,
    /// The server answered, but not with the file.
    Server,
    /// The file is not the one listed: another size or checksum.
    NotTheFile,
    /// The file is not an archive with a StarDict dictionary in it.
    NotADictionary,
    /// Already there.
    AlreadyThere,
    /// Writing failed, perhaps for lack of space.
    Write,
}

/// Download `e`, check it, and add the dictionary in it to `dir`. Runs off the main thread.
pub fn download(e: &Entry, dir: &Path) -> Result<Dict, Failed> {
    let base = std::env::var("KOREINK_FREEDICT_BASE").ok();
    let address = match &base {
        Some(b) => format!("{}/{}", b.trim_end_matches('/'), &e.url[BASE.len()..]),
        None => e.url.clone(),
    };
    let url = Url::parse(&address).ok_or(Failed::Server)?;
    if base.is_none() && !url.is_secure() {
        return Err(Failed::Server);
    }
    let work = work_dir(dir).ok_or(Failed::Write)?;
    let result = fetch_and_add(e, &url, &work, dir);
    let _ = std::fs::remove_dir_all(&work);
    result
}

/// A new folder for the work, beside the dictionaries so a move stays on one disk.
fn work_dir(dir: &Path) -> Option<PathBuf> {
    let parent = dir.parent()?;
    std::fs::create_dir_all(parent).ok()?;
    for i in 0..100u32 {
        let p = parent.join(format!(".koreink-download-{}-{i}", std::process::id())); // text-check: not for people
        if std::fs::create_dir(&p).is_ok() {
            return Some(p);
        }
    }
    None
}

fn fetch_and_add(e: &Entry, url: &Url, work: &Path, dir: &Path) -> Result<Dict, Failed> {
    let archive = work.join("download");
    {
        let mut f = std::fs::File::create(&archive).map_err(|_| Failed::Write)?;
        http::get(
            url,
            "application/x-xz, */*;q=0.1",
            None,
            e.size,
            Sink::File(&mut f),
            &mut http::NoWatch,
        )
        .map_err(|err| match err {
            HttpError::Offline | HttpError::Certificate => Failed::Offline,
            HttpError::TooBig => Failed::NotTheFile,
            HttpError::Write => Failed::Write,
            _ => Failed::Server,
        })?;
        f.flush().map_err(|_| Failed::Write)?;
    }
    if !matches_listing(&archive, e) {
        return Err(Failed::NotTheFile);
    }
    let unpacked = work.join("dictionary");
    std::fs::create_dir(&unpacked).map_err(|_| Failed::Write)?;
    unpack(&archive, &work.join("download.tar"), &unpacked)?;
    dictionaries::add_from(&unpacked, dir).map_err(|err| match err {
        CannotAdd::NotADictionary => Failed::NotADictionary,
        CannotAdd::AlreadyThere => Failed::AlreadyThere,
        CannotAdd::Copy => Failed::Write,
    })
}

/// The file has the listed size and SHA-512.
fn matches_listing(path: &Path, e: &Entry) -> bool {
    let Ok(mut f) = std::fs::File::open(path) else {
        return false;
    };
    let mut hash = Sha512::new();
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
    size == e.size && hex.eq_ignore_ascii_case(&e.sha512)
}

/// A writer that stops past a size.
struct Limited<W> {
    inner: W,
    left: u64,
}

impl<W: Write> Write for Limited<W> {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        let n = b.len() as u64;
        if n > self.left {
            return Err(std::io::Error::other("too big"));
        }
        self.left -= n;
        self.inner.write(b)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// Unpack the `.tar.xz` at `archive` through `tar_file`, keeping only plain files whose names
/// end like StarDict files, each written by its last name into `to`.
fn unpack(archive: &Path, tar_file: &Path, to: &Path) -> Result<(), Failed> {
    {
        let input = std::fs::File::open(archive).map_err(|_| Failed::Write)?;
        let out = std::fs::File::create(tar_file).map_err(|_| Failed::Write)?;
        let mut out = Limited {
            inner: std::io::BufWriter::new(out),
            left: MAX_UNPACKED,
        };
        lzma_rs::xz_decompress(&mut std::io::BufReader::new(input), &mut out)
            .map_err(|_| Failed::NotADictionary)?;
        out.flush().map_err(|_| Failed::Write)?;
    }
    let f = std::fs::File::open(tar_file).map_err(|_| Failed::Write)?;
    let mut tar = tar::Archive::new(std::io::BufReader::new(f));
    let entries = tar.entries().map_err(|_| Failed::NotADictionary)?;
    for entry in entries {
        let mut entry = entry.map_err(|_| Failed::NotADictionary)?;
        if entry.header().entry_type() != tar::EntryType::Regular {
            continue;
        }
        let Some(name) = entry
            .path()
            .ok()
            .and_then(|p| p.file_name().and_then(|n| n.to_str()).map(str::to_owned))
        else {
            continue;
        };
        if name.starts_with('.') || !KEPT.iter().any(|k| name.ends_with(k)) {
            continue;
        }
        let path = to.join(&name);
        if path.exists() {
            return Err(Failed::NotADictionary);
        }
        let mut out = std::fs::File::create(&path).map_err(|_| Failed::Write)?;
        std::io::copy(&mut entry, &mut out).map_err(|_| Failed::Write)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufRead;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("koreink-dl-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_built_in_list_reads() {
        let l = list();
        assert!(l.len() > 50, "{}", l.len());
        assert!(l.iter().all(|e| e.url.starts_with(BASE)));
        assert!(
            l.iter()
                .any(|e| e.name == "eng-fra" && e.licence.starts_with("GPL"))
        );
        assert!(languages(&l, true).contains(&"eng".to_owned()));
    }

    #[test]
    fn entries_elsewhere_are_dropped() {
        let text = format!(
            "[[dictionary]]\nname = \"a-b\"\nfrom = \"a\"\nto = \"b\"\nsize = 1\nurl = \"https://example.com/x\"\nsha512 = \"{}\"\nlicence = \"GPL-2.0-or-later\"\n",
            "0".repeat(128)
        );
        assert!(parse(&text).is_empty());
    }

    /// A `.tar.xz` holding `files`, with its entry for the list.
    fn archive(files: &[(&str, &[u8])]) -> (Vec<u8>, Entry) {
        let mut tar = tar::Builder::new(Vec::new());
        for (name, data) in files {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o644);
            h.set_entry_type(tar::EntryType::Regular);
            h.set_cksum();
            // Written by hand so a test can hold names that tar::Builder refuses, like `..`.
            let mut raw = h.as_bytes().to_owned();
            raw[..name.len()].copy_from_slice(name.as_bytes());
            let mut h = tar::Header::from_byte_slice(&raw).clone();
            h.set_cksum();
            tar.append(&h, *data).unwrap();
        }
        let tar = tar.into_inner().unwrap();
        let mut xz = Vec::new();
        lzma_rs::xz_compress(&mut std::io::BufReader::new(&tar[..]), &mut xz).unwrap();
        let hex: String = Sha512::digest(&xz)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let e = Entry {
            name: "tst-eng".into(),
            from: "tst".into(),
            to: "eng".into(),
            words: 1,
            size: xz.len() as u64,
            url: format!("{BASE}dictionaries/tst-eng/1/freedict-tst-eng-1.stardict.tar.xz"),
            sha512: hex,
            licence: "GPL-2.0-or-later".into(),
        };
        (xz, e)
    }

    const IFO: &[u8] = b"StarDict's dict ifo file\nversion=2.4.2\nbookname=Test English\nwordcount=1\nidxfilesize=10\n";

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

    #[test]
    fn a_download_is_checked_and_only_stardict_files_are_kept() {
        let d = temp("ok");
        let dir = d.join("stardict").join("dic");
        let (xz, _) = archive(&[
            ("tst-eng/tst-eng.ifo", IFO),
            ("tst-eng/tst-eng.idx", b"0123456789"),
            ("tst-eng/tst-eng.dict.dz", b"words"),
            ("tst-eng/README", b"read me"),
            ("../../evil.ifo", IFO),
        ]);
        // The `..` entry is written by its last name alone, so it cannot leave the folder.
        let unpacked = d.join("u");
        std::fs::create_dir(&unpacked).unwrap();
        std::fs::write(d.join("a.xz"), &xz).unwrap();
        unpack(&d.join("a.xz"), &d.join("a.tar"), &unpacked).unwrap();
        let mut names: Vec<String> = std::fs::read_dir(&unpacked)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            ["evil.ifo", "tst-eng.dict.dz", "tst-eng.idx", "tst-eng.ifo"]
        );
        assert!(!d.parent().unwrap().join("evil.ifo").exists());

        let (xz, e2) = archive(&[
            ("tst-eng/tst-eng.ifo", IFO),
            ("tst-eng/tst-eng.idx", b"0123456789"),
            ("tst-eng/tst-eng.dict.dz", b"words"),
        ]);
        let base = serve(xz);
        let url = Url::parse(&format!("{base}/x.tar.xz")).unwrap();
        let work = work_dir(&dir).unwrap();
        let got = fetch_and_add(&e2, &url, &work, &dir).unwrap();
        assert_eq!(got.name, "Test English");
        assert!(on_device(&e2, &dir));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_file_that_is_not_the_listed_one_is_refused() {
        let d = temp("bad");
        let dir = d.join("stardict").join("dic");
        let (xz, mut e) = archive(&[("tst-eng/tst-eng.ifo", IFO)]);
        e.sha512 = "0".repeat(128);
        let url = Url::parse(&format!("{}/x.tar.xz", serve(xz))).unwrap();
        let work = work_dir(&dir).unwrap();
        assert_eq!(
            fetch_and_add(&e, &url, &work, &dir),
            Err(Failed::NotTheFile)
        );
        assert!(!on_device(&e, &dir));
        let _ = std::fs::remove_dir_all(&d);
    }
}
