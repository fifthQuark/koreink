// SPDX-License-Identifier: MIT OR Apache-2.0
//! Running book-source plugins for the Catalog tab (docs/12, docs/13).
//!
//! The shell finds installed plugins by their `plugin.toml`, starts one when its page needs it,
//! and stops it after [`IDLE`] without use. Each source has one thread of its own that starts the
//! plugin and makes every call, so the page never waits on a plugin; the answer comes back to
//! the main loop as a future. One lasting thread matters: bubblewrap ends the plugin when the
//! thread that started it ends (`--die-with-parent`), and GIO's worker threads come and go.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gtk4::{gio, glib};
use koreink_plugin::manifest::{Ability, Manifest};
use koreink_plugin::protocol::{Folders, Hello};
use koreink_plugin::runner::{self, Dirs, IDLE, Plugin, RunError, Sandbox};
use serde_json::Value;

/// The plugin that version 1 uses for catalogs (docs/20: OPDS only).
pub const OPDS: &str = "org.koreink.opds";

/// Folders that may hold plugins, each in a folder of its own with its `plugin.toml`, most
/// important first: `KOREINK_PLUGIN_DIR`, the person's own, then the system's (docs/12).
/// In a safe start only the system's are used, the plugins that came with Kore Ink (docs/23).
pub fn plugin_dirs() -> Vec<PathBuf> {
    plugin_dirs_when(crate::recovery::safe().is_some())
}

/// Every folder that may hold plugins, also in a safe start, so Settings > Plugins can still list
/// and remove the person's own.
pub fn all_plugin_dirs() -> Vec<PathBuf> {
    plugin_dirs_when(false)
}

fn plugin_dirs_when(safe: bool) -> Vec<PathBuf> {
    let mut d = Vec::new();
    if !safe && let Some(dir) = std::env::var_os("KOREINK_PLUGIN_DIR") {
        d.push(PathBuf::from(dir));
    }
    if !safe && let Some(home) = data_home() {
        d.push(home.join("koreink/plugins"));
    }
    let data = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
    for dir in data.split(':').filter(|s| !s.is_empty()) {
        d.push(Path::new(dir).join("koreink/plugins"));
    }
    d
}

/// The person's own plugins folder, where Settings > Plugins installs (D84).
pub fn own_plugin_dir() -> Option<PathBuf> {
    data_home().map(|h| h.join("koreink/plugins"))
}

fn data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
}

fn cache_home() -> Option<PathBuf> {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
}

/// Where downloaded books go: `KOREINK_BOOKS`, else `~/Books` (D54).
pub fn book_folder() -> Option<PathBuf> {
    std::env::var_os("KOREINK_BOOKS")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Books")))
}

/// Every book folder: the main one, then those added in Settings (docs/10), then each card
/// that is in, whole (docs/25).
pub fn book_folders() -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = book_folder().into_iter().collect();
    if let Some(p) = crate::settings::path() {
        for f in crate::settings::book_folders(&p) {
            if !all.contains(&f) {
                all.push(f);
            }
        }
    }
    for card in crate::cards::mounted() {
        // A folder already added on the card stays as it is; the rest of the card joins too.
        if !all.contains(&card) {
            all.push(card);
        }
    }
    all
}

/// Where a downloaded book goes: the first card's Books folder when Settings > Book Folders says
/// so and a card is in, else the main folder (docs/25).
pub fn download_folder() -> Option<PathBuf> {
    let to_card =
        crate::settings::path().is_some_and(|p| crate::settings::flag(&p, "downloads_to_card"));
    if to_card && let Some(card) = crate::cards::mounted().into_iter().next() {
        return Some(card.join("Books"));
    }
    book_folder()
}

/// The first plugin with id `id` in [`plugin_dirs`], with its folder.
pub fn find(id: &str) -> Option<(Manifest, PathBuf)> {
    for dir in plugin_dirs() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut folders: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        folders.sort();
        for folder in folders {
            let Ok(text) = std::fs::read_to_string(folder.join("plugin.toml")) else {
                continue;
            };
            if text.len() > koreink_plugin::manifest::MAX_FILE {
                continue;
            }
            if let Ok(m) = Manifest::parse(&text)
                && m.id == id
            {
                return Some((m, folder));
            }
        }
    }
    None
}

/// What went wrong with a call, for the page.
#[derive(Debug)]
pub enum CallError {
    /// The plugin answered with an error: its kind and message, already in the person's language.
    Plugin(koreink_plugin::protocol::PluginError),
    /// It crashed, hung or could not start: "This source stopped working" (docs/12).
    Stopped,
}

/// Work for a source's own thread.
enum Job {
    Call(Value, Sender<Result<Value, CallError>>),
    StopIfIdle,
}

impl std::fmt::Debug for Job {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Job::Call(..) => "Call",         // text-check: not for people (debug output)
            Job::StopIfIdle => "StopIfIdle", // text-check: not for people (debug output)
        })
    }
}

/// One source plugin, started when needed.
#[derive(Debug, Clone)]
pub struct Source {
    inner: Arc<Inner>,
    jobs: Sender<Job>,
}

#[derive(Debug)]
struct Inner {
    manifest: Manifest,
    folder: PathBuf,
    dirs: Dirs,
    sandbox: Sandbox,
    langs: Vec<String>,
    dark: bool,
    running: Mutex<Option<Plugin>>,
}

impl Source {
    /// The installed plugin `id`, with folders made for it. `None` if it is not installed or its
    /// folders cannot be made.
    pub fn open(id: &str, langs: Vec<String>, dark: bool) -> Option<Source> {
        let (manifest, folder) = find(id)?;
        let data = data_home()?.join("koreink/plugin-data").join(&manifest.id);
        let cache = cache_home()?.join("koreink/plugins").join(&manifest.id);
        let download = cache_home()?.join("koreink/downloads").join(&manifest.id);
        for d in [&data, &cache, &download] {
            std::fs::create_dir_all(d).ok()?;
        }
        // Secrets live in the data folder: the user's only (docs/12).
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&data, std::fs::Permissions::from_mode(0o700)).ok()?;
        let inner = Arc::new(Inner {
            manifest,
            folder,
            dirs: Dirs {
                data,
                cache,
                download,
            },
            sandbox: Sandbox::detect(),
            langs,
            dark,
            running: Mutex::new(None),
        });
        let (jobs, todo) = channel::<Job>();
        let worker = Arc::clone(&inner);
        std::thread::Builder::new()
            .name("koreink-source".into())
            .stack_size(512 * 1024)
            .spawn(move || {
                // Ends when the last Source handle is dropped.
                while let Ok(job) = todo.recv() {
                    match job {
                        Job::Call(request, reply) => {
                            let _ = reply.send(worker.call(request));
                        }
                        Job::StopIfIdle => worker.stop_if_idle(),
                    }
                }
                if let Ok(mut slot) = worker.running.lock()
                    && let Some(p) = slot.take()
                {
                    p.stop();
                }
            })
            .ok()?;
        Some(Source { inner, jobs })
    }

    /// Its manifest.
    pub fn manifest(&self) -> &Manifest {
        &self.inner.manifest
    }

    /// True when it runs without bubblewrap, which the add page must say (docs/12).
    pub fn unfenced(&self) -> bool {
        self.inner.sandbox == Sandbox::None
    }

    /// Where it writes files for `content` and `cover`.
    pub fn download_dir(&self) -> &Path {
        &self.inner.dirs.download
    }

    /// True when the manifest lists `a`.
    pub fn can(&self, a: Ability) -> bool {
        self.inner.manifest.has(a)
    }

    /// Send `request` and wait for its answer, without blocking the main loop.
    pub async fn call(&self, request: Value) -> Result<Value, CallError> {
        let (reply, answer) = channel();
        if self.jobs.send(Job::Call(request, reply)).is_err() {
            return Err(CallError::Stopped);
        }
        // Waiting happens on one of GIO's threads; the call itself runs on the source's own.
        let result = gio::spawn_blocking(move || answer.recv().unwrap_or(Err(CallError::Stopped)))
            .await
            .unwrap_or(Err(CallError::Stopped));
        self.stop_when_idle();
        result
    }

    /// Stop the plugin once it has been idle for [`IDLE`] (docs/12).
    fn stop_when_idle(&self) {
        let jobs = self.jobs.clone();
        glib::timeout_add_local_once(IDLE + Duration::from_secs(1), move || {
            let _ = jobs.send(Job::StopIfIdle);
        });
    }
}

impl Inner {
    fn hello(&self) -> Hello {
        Hello {
            langs: self.langs.clone(),
            folders: Folders {
                data: self.dirs.data.display().to_string(),
                cache: self.dirs.cache.display().to_string(),
                download: self.dirs.download.display().to_string(),
            },
            screen: (0, 0),
            color: false,
            dark: self.dark,
        }
    }

    fn call(&self, request: Value) -> Result<Value, CallError> {
        let Ok(mut slot) = self.running.lock() else {
            return Err(CallError::Stopped);
        };
        if slot.is_none() {
            let cmd = runner::command(&self.manifest, &self.folder, &self.dirs, &self.sandbox);
            let id = self.manifest.id.clone();
            match Plugin::start(cmd, &self.hello(), move |line| eprintln!("{id}: {line}")) {
                Ok(p) => *slot = Some(p),
                Err(e) => {
                    eprintln!("{}: {e:?}", self.manifest.id); // text-check: not for people (log)
                    return Err(CallError::Stopped);
                }
            }
        }
        let Some(plugin) = slot.as_mut() else {
            return Err(CallError::Stopped);
        };
        match plugin.call(request, |_, _| {}, |_| {}) {
            Ok(v) => Ok(v),
            Err(RunError::Plugin(e)) => Err(CallError::Plugin(e)),
            Err(e) => {
                eprintln!("{}: {e:?}", self.manifest.id); // text-check: not for people (log)
                // Crashed, hung or sent nonsense: start afresh next time.
                if let Some(p) = slot.take() {
                    p.stop();
                }
                Err(CallError::Stopped)
            }
        }
    }

    fn stop_if_idle(&self) {
        let Ok(mut slot) = self.running.lock() else {
            return;
        };
        if slot.as_ref().is_some_and(|p| p.idle_for() >= IDLE)
            && let Some(p) = slot.take()
        {
            p.stop();
        }
    }
}

/// Book file types the library takes from a source (docs/12: the shell checks type and size).
pub fn is_book(media_type: &str) -> bool {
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

/// Largest book taken into the library.
pub const MAX_BOOK: u64 = 1024 * 1024 * 1024;

/// Move a downloaded file into `folder` under a name the shell chooses from `wanted`: the plugin's
/// name, made plain, never a path, and never over another file (docs/12).
pub fn take_into(file: &Path, folder: &Path, wanted: &str) -> std::io::Result<PathBuf> {
    let size = std::fs::metadata(file)?.len();
    if size == 0 || size > MAX_BOOK {
        let _ = std::fs::remove_file(file);
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "size"));
    }
    std::fs::create_dir_all(folder)?;
    let plain = koreink_plugin::protocol::file_name(wanted).unwrap_or_else(|| "book".to_owned()); // text-check: not for people (a file name)
    let (stem, ext) = match plain.find('.') {
        Some(i) if i > 0 => (&plain[..i], &plain[i..]),
        _ => (plain.as_str(), ""),
    };
    let mut target = folder.join(&plain);
    let mut n = 2;
    while target.exists() {
        target = folder.join(format!("{stem} ({n}){ext}")); // text-check: not for people (a file name)
        n += 1;
    }
    if std::fs::rename(file, &target).is_err() {
        // Another file system: copy, then remove.
        std::fs::copy(file, &target)?;
        let _ = std::fs::remove_file(file);
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taking_a_file_never_overwrites() {
        let root = std::env::temp_dir().join(format!("koreink-take-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dl = root.join("dl");
        let books = root.join("Books");
        let _ = std::fs::create_dir_all(&dl);
        for _ in 0..2 {
            let f = dl.join("x.epub");
            let _ = std::fs::write(&f, b"PK");
            assert!(take_into(&f, &books, "Pride.epub").is_ok());
        }
        assert!(books.join("Pride.epub").is_file());
        assert!(books.join("Pride (2).epub").is_file());
        let f = dl.join("y");
        let _ = std::fs::write(&f, b"PK");
        let t =
            take_into(&f, &books, "../../etc/passwd").map(|p| p.parent().map(Path::to_path_buf));
        assert_eq!(t.ok().flatten().as_deref(), Some(books.as_path()));
        let empty = dl.join("empty");
        let _ = std::fs::write(&empty, b"");
        assert!(take_into(&empty, &books, "e.epub").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
