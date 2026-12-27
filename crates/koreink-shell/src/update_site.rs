// SPDX-License-Identifier: MIT OR Apache-2.0
//! Updates from Kore Ink's web site (D90). Settings > About > Update Kore Ink reads the site's
//! signed list of updates (`koreink_update::Release`) when the page opens, never in the background
//! (docs/08), and offers the newest update for this device of Kore Ink and, as its own entry, of
//! Kore Ink Reader, each when it is newer than what is installed.
//! The download is checked against the list's size and SHA-256, and then goes through the same
//! checks and root helper as an update file the person picks (D82).

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use koreink_opds::http::{self, HttpError, Sink, Watch};
use koreink_opds::url::Url;
use koreink_update::{Offer, Problem, Release, System};

/// What the site offers: for each installed package on its list, such as `koreink` and
/// `koreink-reader`, its offer.
pub type Offers = Vec<(String, Offer)>;
use sha2::{Digest, Sha256};

/// The list of updates. `KOREINK_UPDATE_INDEX` names another list, for the simulator, the checks
/// and a test copy of the site; it must be `https`, or `http` on this device or the local
/// network, as for plugin sources.
const INDEX_URL: &str = "https://koreink.org/updates/index.toml"; // text-check: not for people (an address)

/// Why the site's list or update could not be had.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failed {
    /// The site could not be reached.
    Offline,
    /// The site did not send a list that can be read.
    NotAList,
    /// No trusted key signed the list.
    NotSigned,
    /// openssl, which checks the signature, is not installed.
    NoChecker,
    /// The download is not the file the list describes.
    NotTheFile,
    /// It could not be written.
    Write,
    /// The person stopped the download.
    Stopped,
}

/// The list's address. `INDEX_URL` is always good; a test checks it.
pub fn index_url() -> Option<Url> {
    std::env::var("KOREINK_UPDATE_INDEX") // text-check: not for people (a variable)
        .ok()
        .and_then(|u| Url::parse(&u))
        .filter(crate::plugin_repo::allowed)
        .or_else(|| Url::parse(INDEX_URL))
}

/// The site's name as people see it, such as `koreink.org`.
pub fn site_name(url: &Url) -> String {
    match url.port {
        Some(p) => format!("{}:{p}", url.host),
        None => url.host.clone(),
    }
}

/// Where downloaded updates are kept until they are installed.
pub fn downloads_dir() -> PathBuf {
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache"))) // text-check: not for people (a folder name)
        .unwrap_or_else(std::env::temp_dir);
    cache.join("koreink").join("updates") // text-check: not for people (a folder name)
}

/// True when `p` is an update downloaded from the site.
pub fn downloaded(p: &Path) -> bool {
    p.starts_with(downloads_dir())
}

/// Read the list at `url`, check its signature, and say what it offers this device. Runs off the
/// main thread. `runtime` is a folder for a private scratch folder.
pub fn look(url: &Url, runtime: &Path) -> Result<(Offers, Url), Failed> {
    let sys = koreink_update::Real::new();
    look_with(url, &koreink_update::keys_for(sys.kind()), runtime, &sys)
}

/// [`look`] with given keys and system, for tests.
pub fn look_with(
    url: &Url,
    keys: &[PathBuf],
    runtime: &Path,
    sys: &impl System,
) -> Result<(Offers, Url), Failed> {
    if !crate::plugin_repo::allowed(url) {
        return Err(Failed::NotAList);
    }
    let (index, at) = small(url, koreink_update::MAX_INDEX)?;
    let sig_url = at
        .join(koreink_update::INDEX_SIGNATURE)
        .ok_or(Failed::NotAList)?;
    let (sig, _) = small(&sig_url, koreink_update::MAX_INDEX_SIGNATURE)?;
    let scratch = koreink_update::private_dir(runtime, "koreink-update-index") // text-check: not for people (a folder name)
        .map_err(|_| Failed::Write)?;
    let got = koreink_update::read_index(&index, &sig, keys, &scratch);
    let _ = std::fs::remove_dir_all(&scratch);
    let list = got.map_err(|p| match p {
        Problem::NotSigned => Failed::NotSigned,
        Problem::NoChecker => Failed::NoChecker,
        _ => Failed::NotAList,
    })?;
    Ok((koreink_update::offers(&list, sys), at))
}

/// A small file, in memory, and the address it was read at after redirects.
fn small(url: &Url, max: u64) -> Result<(Vec<u8>, Url), Failed> {
    let got = http::get(
        url,
        "application/toml, text/plain;q=0.9, */*;q=0.1",
        None,
        max,
        Sink::Memory(Vec::new()),
        &mut http::NoWatch,
    )
    .map_err(failed)?;
    match got.sink {
        Sink::Memory(b) => Ok((b, got.url)),
        Sink::File(_) => Err(Failed::NotAList),
    }
}

fn failed(e: HttpError) -> Failed {
    match e {
        HttpError::Offline | HttpError::Certificate => Failed::Offline,
        HttpError::TooBig => Failed::NotTheFile,
        HttpError::Write => Failed::Write,
        HttpError::Cancelled => Failed::Stopped,
        _ => Failed::NotAList,
    }
}

/// How far a download is, and a way to stop it, shared with the page.
#[derive(Debug, Clone, Default)]
pub struct Progress {
    percent: Arc<AtomicU8>,
    stop: Arc<AtomicBool>,
}

impl Progress {
    /// Percent downloaded.
    pub fn percent(&self) -> u8 {
        self.percent.load(Ordering::Relaxed)
    }

    /// Ask the download to stop.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

struct Ticks<'a> {
    progress: &'a Progress,
    size: u64,
}

impl Watch for Ticks<'_> {
    fn tick(&mut self, done: u64, _: Option<u64>) -> bool {
        let p = done.saturating_mul(100) / self.size.max(1);
        self.progress
            .percent
            .store(u8::try_from(p.min(100)).unwrap_or(100), Ordering::Relaxed);
        !self.progress.stop.load(Ordering::Relaxed)
    }
}

/// Download `r` from next to the list at `at` into `dir`, which is emptied of earlier downloads
/// first, and check it against the list. Runs off the main thread.
pub fn download(r: &Release, at: &Url, dir: &Path, progress: &Progress) -> Result<PathBuf, Failed> {
    let url = at.join(&r.file).ok_or(Failed::NotAList)?;
    if !crate::plugin_repo::allowed(&url) {
        return Err(Failed::NotAList);
    }
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|_| Failed::Write)?;
    // The list allows only plain names (koreink_update::parse_index).
    let file = dir.join(&r.file);
    let result = (|| {
        let mut f = std::fs::File::create(&file).map_err(|_| Failed::Write)?;
        http::get(
            &url,
            "application/zip, application/x-tar, */*;q=0.1",
            None,
            r.size,
            Sink::File(&mut f),
            &mut Ticks {
                progress,
                size: r.size,
            },
        )
        .map_err(failed)?;
        f.flush().map_err(|_| Failed::Write)?;
        if matches(&file, r) {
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

/// The file has the listed size and SHA-256.
fn matches(path: &Path, r: &Release) -> bool {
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
                hash.update(buf.get(..n).unwrap_or_default());
            }
            Err(_) => return false,
        }
    }
    let hex: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    size == r.size && hex == r.sha256
}

#[cfg(test)]
mod tests {
    use std::cmp::Ordering as Cmp;
    use std::io::BufRead;
    use std::process::Command;

    use koreink_update::Kind;

    use super::*;

    #[test]
    fn the_built_in_address_is_good() {
        let u = Url::parse(INDEX_URL).unwrap();
        assert!(u.is_secure());
        assert_eq!(site_name(&u), "koreink.org");
    }

    struct Fake(&'static str);

    impl System for Fake {
        fn kind(&self) -> Option<Kind> {
            Some(Kind::Apk)
        }
        fn arch(&self) -> Option<String> {
            Some("aarch64".into())
        }
        fn installed(&self, _: &str) -> Option<String> {
            Some(self.0.into())
        }
        fn compare(&self, a: &str, b: &str) -> Option<Cmp> {
            let r = |v: &str| v.rsplit_once("-r")?.1.parse::<u32>().ok();
            Some(r(a)?.cmp(&r(b)?))
        }
    }

    /// Serve each path's body on a local port, for as many requests as given, and give the base
    /// address.
    fn serve(files: Vec<(&'static str, Vec<u8>)>, requests: usize) -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for _ in 0..requests {
                let Ok((mut s, _)) = l.accept() else { return };
                let mut r = std::io::BufReader::new(s.try_clone().unwrap());
                let mut first = String::new();
                let _ = r.read_line(&mut first);
                let mut line = String::new();
                while r.read_line(&mut line).is_ok_and(|n| n > 2) {
                    line.clear();
                }
                let path = first.split(' ').nth(1).unwrap_or("");
                match files.iter().find(|(p, _)| *p == path) {
                    Some((_, body)) => {
                        let _ = write!(
                            s,
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = s.write_all(body);
                    }
                    None => {
                        let _ = write!(
                            s,
                            "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        );
                    }
                }
            }
        });
        format!("http://127.0.0.1:{port}")
    }

    fn openssl(args: &[&str]) {
        assert!(
            Command::new("openssl")
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }

    #[test]
    fn the_site_offers_a_newer_update_and_the_download_is_checked() {
        let dir = std::env::temp_dir().join(format!("koreink-site-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let d = |n: &str| dir.join(n).to_str().unwrap().to_owned();
        openssl(&["genrsa", "-out", &d("k.rsa"), "2048"]);
        openssl(&[
            "rsa",
            "-in",
            &d("k.rsa"),
            "-pubout",
            "-out",
            &d("k.rsa.pub"),
        ]);
        let body = b"an update file".to_vec();
        let hex: String = Sha256::digest(&body)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let release = Release {
            name: "koreink".into(),
            version: "0.1.0-r12".into(),
            kind: Kind::Apk,
            arch: "aarch64".into(),
            file: "koreink-update-0.1.0-r12-aarch64.zip".into(),
            size: body.len() as u64,
            sha256: hex,
        };
        let index = koreink_update::index_toml(std::slice::from_ref(&release));
        std::fs::write(d("index.toml"), &index).unwrap();
        openssl(&[
            "dgst",
            "-sha256",
            "-sign",
            &d("k.rsa"),
            "-out",
            &d("index.toml.sig"),
            &d("index.toml"),
        ]);
        let sig = std::fs::read(d("index.toml.sig")).unwrap();
        let keys = vec![dir.join("k.rsa.pub")];
        let files = vec![
            ("/u/index.toml", index.into_bytes()),
            ("/u/index.toml.sig", sig),
            ("/u/koreink-update-0.1.0-r12-aarch64.zip", body.clone()),
        ];
        let base = serve(files.clone(), 7);
        let url = Url::parse(&format!("{base}/u/index.toml")).unwrap();

        let (offers, at) = look_with(&url, &keys, &dir, &Fake("0.1.0-r11")).unwrap();
        assert_eq!(
            offers,
            vec![(
                "koreink".to_owned(),
                Offer::Newer {
                    release: release.clone(),
                    installed: "0.1.0-r11".into()
                }
            )]
        );
        let (offers, _) = look_with(&url, &keys, &dir, &Fake("0.1.0-r12")).unwrap();
        assert_eq!(
            offers,
            vec![("koreink".to_owned(), Offer::Current("0.1.0-r12".into()))]
        );
        // A key this device does not trust.
        openssl(&["genrsa", "-out", &d("o.rsa"), "2048"]);
        openssl(&[
            "rsa",
            "-in",
            &d("o.rsa"),
            "-pubout",
            "-out",
            &d("o.rsa.pub"),
        ]);
        assert_eq!(
            look_with(&url, &[dir.join("o.rsa.pub")], &dir, &Fake("0.1.0-r11")),
            Err(Failed::NotSigned)
        );

        let got = download(&release, &at, &dir.join("dl"), &Progress::default()).unwrap();
        assert_eq!(std::fs::read(&got).unwrap(), body);

        // A server that sends something else of the same size is refused, and nothing is left.
        let mut other = files;
        other[2].1 = b"another updat!".to_vec();
        let base = serve(other, 1);
        let at = Url::parse(&format!("{base}/u/index.toml")).unwrap();
        assert_eq!(
            download(&release, &at, &dir.join("dl"), &Progress::default()),
            Err(Failed::NotTheFile)
        );
        assert!(!dir.join("dl").join(&release.file).exists());

        // Nothing there.
        let base = serve(Vec::new(), 1);
        let url = Url::parse(&format!("{base}/u/index.toml")).unwrap();
        assert_eq!(
            look_with(&url, &keys, &dir, &Fake("0.1.0-r11")),
            Err(Failed::NotAList)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
