// SPDX-License-Identifier: MIT OR Apache-2.0
//! Updates from Kore Ink's web site (D90). Settings > Update Kore Ink reads the site's
//! signed list of updates (`koreink_update::Release`) when the page opens, never in the background
//! (docs/08), and offers the newest update for this device of Kore Ink and, as its own entry, of
//! Kore Ink Reader, each when it is newer than what is installed.
//! The download is checked against the list's size and SHA-256, and then goes through the same
//! checks and root helper as an update file the person picks (D82).
//!
//! The update channel (D97), chosen in Settings > Update Kore Ink > Update Channel: Normal reads the site's list, Testing
//! reads it and the testing list under `testing/` too, and offers the newest of both.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use koreink_opds::http::{self, HttpError, Sink, Watch};
use koreink_opds::url::Url;
use koreink_update::{Offer, Problem, Release, System};
use sha2::{Digest, Sha256};

/// What the site offers for one installed package on its lists, such as `koreink` or
/// `koreink-reader`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The package.
    pub name: String,
    /// What is offered.
    pub offer: Offer,
    /// The list the offered update is on, for its download.
    pub at: Url,
}

/// What the site offers, one entry for each installed package.
pub type Offers = Vec<Found>;

/// The list of updates. `KOREINK_UPDATE_INDEX` names another list, for the simulator, the checks
/// and a test copy of the site; it must be `https`, or `http` on this device or the local
/// network, as for plugin sources.
const INDEX_URL: &str = "https://koreink.org/updates/index.toml"; // text-check: not for people (an address)

/// The testing channel's list (D97), read besides the normal one. `KOREINK_UPDATE_TESTING_INDEX`
/// names another, as `KOREINK_UPDATE_INDEX` does.
const TESTING_INDEX_URL: &str = "https://koreink.org/testing/updates/index.toml"; // text-check: not for people (an address)

/// The key in `shell.toml` that keeps the channel.
const CHANNEL_KEY: &str = "update_channel"; // text-check: not for people (a setting's name)

/// Which updates the Update page offers (D97).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Channel {
    /// Released versions.
    #[default]
    Normal,
    /// Released versions and testing ones, whichever is newer.
    Testing,
}

impl Channel {
    /// Both, in the order they are shown.
    pub const ALL: [Channel; 2] = [Channel::Normal, Channel::Testing];

    fn word(self) -> &'static str {
        match self {
            Channel::Normal => "normal", // text-check: not for people (a setting's value)
            Channel::Testing => "testing", // text-check: not for people (a setting's value)
        }
    }

    fn from_word(w: &str) -> Channel {
        if w == Channel::Testing.word() {
            Channel::Testing
        } else {
            Channel::Normal
        }
    }
}

/// The channel chosen in Settings, Normal when none is.
pub fn channel() -> Channel {
    crate::settings::path()
        .and_then(|p| crate::settings::text_value(&p, CHANNEL_KEY))
        .map(|w| Channel::from_word(&w))
        .unwrap_or_default()
}

/// Keep `c` as the channel.
pub fn save_channel(c: Channel) -> std::io::Result<()> {
    let path = crate::settings::path().ok_or_else(|| std::io::Error::other("no home"))?; // text-check: not for people (an error that is not shown)
    crate::settings::save_text_value(&path, CHANNEL_KEY, c.word())
}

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
    from_env("KOREINK_UPDATE_INDEX").or_else(|| Url::parse(INDEX_URL)) // text-check: not for people (a variable)
}

/// The lists `channel` reads, the normal one first.
pub fn index_urls(channel: Channel) -> Vec<Url> {
    let mut urls: Vec<Url> = index_url().into_iter().collect();
    if channel == Channel::Testing {
        urls.extend(
            from_env("KOREINK_UPDATE_TESTING_INDEX") // text-check: not for people (a variable)
                .or_else(|| Url::parse(TESTING_INDEX_URL)),
        );
    }
    urls
}

fn from_env(name: &str) -> Option<Url> {
    std::env::var(name)
        .ok()
        .and_then(|u| Url::parse(&u))
        .filter(crate::plugin_repo::allowed)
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

/// Read the lists at `urls`, check their signatures, and say what they offer this device: the
/// newest of all of them for each package. Runs off the main thread. `runtime` is a folder for a
/// private scratch folder.
pub fn look(urls: &[Url], runtime: &Path) -> Result<Offers, Failed> {
    let sys = koreink_update::Real::new();
    look_with(urls, &koreink_update::keys_for(sys.kind()), runtime, &sys)
}

/// [`look`] with given keys and system, for tests.
pub fn look_with(
    urls: &[Url],
    keys: &[PathBuf],
    runtime: &Path,
    sys: &impl System,
) -> Result<Offers, Failed> {
    let first = urls.first().ok_or(Failed::NotAList)?;
    let mut all: Vec<(Release, Url)> = Vec::new();
    for (i, url) in urls.iter().enumerate() {
        match read_list(url, keys, runtime) {
            Ok((list, at)) => all.extend(list.into_iter().map(|r| (r, at.clone()))),
            // Only the first list must be there: the testing list is missing until a testing
            // version is first published, and then the normal list alone is offered.
            Err(Got::Missing) if i > 0 => {}
            Err(Got::Missing) => return Err(Failed::NotAList),
            Err(Got::Failed(f)) => return Err(f),
        }
    }
    let list: Vec<Release> = all.iter().map(|(r, _)| r.clone()).collect();
    Ok(koreink_update::offers(&list, sys)
        .into_iter()
        .map(|(name, offer)| {
            // A release on two lists is the same build (the release workflow refuses to publish
            // one version from two commits), so the first list it is on is as good as any.
            let at = match &offer {
                Offer::Newer { release, .. } => all
                    .iter()
                    .find(|(r, _)| r == release)
                    .map(|(_, u)| u.clone()),
                _ => None,
            }
            .unwrap_or_else(|| first.clone());
            Found { name, offer, at }
        })
        .collect())
}

/// Why a list was not read.
enum Got {
    /// The site has no list there.
    Missing,
    /// Anything else.
    Failed(Failed),
}

/// Read the list at `url` and check its signature: the list, and its address after redirects.
fn read_list(url: &Url, keys: &[PathBuf], runtime: &Path) -> Result<(Vec<Release>, Url), Got> {
    if !crate::plugin_repo::allowed(url) {
        return Err(Got::Failed(Failed::NotAList));
    }
    let (index, at) = small(url, koreink_update::MAX_INDEX).map_err(|e| match e {
        HttpError::NotFound | HttpError::Gone => Got::Missing,
        e => Got::Failed(failed(e)),
    })?;
    let sig_url = at
        .join(koreink_update::INDEX_SIGNATURE)
        .ok_or(Got::Failed(Failed::NotAList))?;
    let (sig, _) =
        small(&sig_url, koreink_update::MAX_INDEX_SIGNATURE).map_err(|e| Got::Failed(failed(e)))?;
    let scratch = koreink_update::private_dir(runtime, "koreink-update-index") // text-check: not for people (a folder name)
        .map_err(|_| Got::Failed(Failed::Write))?;
    let got = koreink_update::read_index(&index, &sig, keys, &scratch);
    let _ = std::fs::remove_dir_all(&scratch);
    let list = got.map_err(|p| {
        Got::Failed(match p {
            Problem::NotSigned => Failed::NotSigned,
            Problem::NoChecker => Failed::NoChecker,
            _ => Failed::NotAList,
        })
    })?;
    Ok((list, at))
}

/// A small file, in memory, and the address it was read at after redirects.
fn small(url: &Url, max: u64) -> Result<(Vec<u8>, Url), HttpError> {
    let got = http::get(
        url,
        "application/toml, text/plain;q=0.9, */*;q=0.1",
        None,
        max,
        Sink::Memory(Vec::new()),
        &mut http::NoWatch,
    )?;
    match got.sink {
        Sink::Memory(b) => Ok((b, got.url)),
        Sink::File(_) => Err(HttpError::Other),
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

        let url = std::slice::from_ref(&url);
        let offers = look_with(url, &keys, &dir, &Fake("0.1.0-r11")).unwrap();
        assert_eq!(
            offers,
            vec![Found {
                name: "koreink".to_owned(),
                offer: Offer::Newer {
                    release: release.clone(),
                    installed: "0.1.0-r11".into()
                },
                at: url[0].clone(),
            }]
        );
        let at = offers[0].at.clone();
        let offers = look_with(url, &keys, &dir, &Fake("0.1.0-r12")).unwrap();
        assert_eq!(offers[0].offer, Offer::Current("0.1.0-r12".into()));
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
            look_with(url, &[dir.join("o.rsa.pub")], &dir, &Fake("0.1.0-r11")),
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
            look_with(&[url], &keys, &dir, &Fake("0.1.0-r11")),
            Err(Failed::NotAList)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A signed list of `releases`, as `(index.toml, index.toml.sig)`.
    fn signed(dir: &Path, releases: &[Release]) -> (Vec<u8>, Vec<u8>) {
        let index = koreink_update::index_toml(releases);
        let d = |n: &str| dir.join(n).to_str().unwrap().to_owned();
        std::fs::write(d("l.toml"), &index).unwrap();
        openssl(&[
            "dgst",
            "-sha256",
            "-sign",
            &d("k.rsa"),
            "-out",
            &d("l.toml.sig"),
            &d("l.toml"),
        ]);
        (index.into_bytes(), std::fs::read(d("l.toml.sig")).unwrap())
    }

    fn named(version: &str) -> Release {
        Release {
            name: "koreink".into(),
            version: version.into(),
            kind: Kind::Apk,
            arch: "aarch64".into(),
            file: format!("koreink-update-{version}-aarch64.zip"),
            size: 1,
            sha256: "b".repeat(64),
        }
    }

    #[test]
    fn testing_offers_the_newest_of_both_lists_and_normal_never_goes_back() {
        let dir = std::env::temp_dir().join(format!("koreink-channel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let d = |n: &str| dir.join(n).to_str().unwrap().to_owned();
        openssl(&["genrsa", "-out", &d("k.rsa"), "2048"]);
        openssl(&["rsa", "-in", &d("k.rsa"), "-pubout", "-out", &d("k.pub")]);
        let keys = vec![dir.join("k.pub")];
        let (normal, normal_sig) = signed(&dir, &[named("0.1.0-r13")]);
        let (testing, testing_sig) = signed(&dir, &[named("0.1.0-r14")]);
        let files = vec![
            ("/updates/index.toml", normal),
            ("/updates/index.toml.sig", normal_sig),
            ("/testing/updates/index.toml", testing),
            ("/testing/updates/index.toml.sig", testing_sig),
        ];
        let base = serve(files.clone(), 32);
        let normal_url = Url::parse(&format!("{base}/updates/index.toml")).unwrap();
        let testing_url = Url::parse(&format!("{base}/testing/updates/index.toml")).unwrap();
        let both = [normal_url.clone(), testing_url.clone()];

        // Testing: the testing version, downloaded from the testing list.
        let got = look_with(&both, &keys, &dir, &Fake("0.1.0-r12")).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(
            got[0].offer,
            Offer::Newer {
                release: named("0.1.0-r14"),
                installed: "0.1.0-r12".into()
            }
        );
        assert_eq!(got[0].at.path, testing_url.path);
        // Normal: the normal version, from the normal list.
        let got = look_with(&both[..1], &keys, &dir, &Fake("0.1.0-r12")).unwrap();
        assert_eq!(
            got[0].offer,
            Offer::Newer {
                release: named("0.1.0-r13"),
                installed: "0.1.0-r12".into()
            }
        );
        assert_eq!(got[0].at.path, normal_url.path);
        // Back to Normal with the testing version installed: nothing older is offered.
        let got = look_with(&both[..1], &keys, &dir, &Fake("0.1.0-r14")).unwrap();
        assert_eq!(
            got[0].offer,
            Offer::Ahead {
                installed: "0.1.0-r14".into(),
                newest: "0.1.0-r13".into()
            }
        );

        // A normal version newer than the testing one is offered on Testing too.
        let (normal, normal_sig) = signed(&dir, &[named("0.1.0-r15")]);
        let mut newer = files.clone();
        newer[0].1 = normal;
        newer[1].1 = normal_sig;
        let base = serve(newer, 8);
        let both = [
            Url::parse(&format!("{base}/updates/index.toml")).unwrap(),
            Url::parse(&format!("{base}/testing/updates/index.toml")).unwrap(),
        ];
        let got = look_with(&both, &keys, &dir, &Fake("0.1.0-r14")).unwrap();
        assert_eq!(
            got[0].offer,
            Offer::Newer {
                release: named("0.1.0-r15"),
                installed: "0.1.0-r14".into()
            }
        );
        assert_eq!(got[0].at.path, "/updates/index.toml");

        // No testing list yet: Testing offers what Normal does. A testing list that is there but
        // not signed is still refused.
        let base = serve(files[..2].to_vec(), 8);
        let both = [
            Url::parse(&format!("{base}/updates/index.toml")).unwrap(),
            Url::parse(&format!("{base}/testing/updates/index.toml")).unwrap(),
        ];
        let got = look_with(&both, &keys, &dir, &Fake("0.1.0-r12")).unwrap();
        assert_eq!(
            got[0].offer,
            Offer::Newer {
                release: named("0.1.0-r13"),
                installed: "0.1.0-r12".into()
            }
        );
        let mut unsigned = files;
        unsigned[3].1 = b"not a signature".to_vec();
        let base = serve(unsigned, 8);
        let both = [
            Url::parse(&format!("{base}/updates/index.toml")).unwrap(),
            Url::parse(&format!("{base}/testing/updates/index.toml")).unwrap(),
        ];
        assert_eq!(
            look_with(&both, &keys, &dir, &Fake("0.1.0-r12")),
            Err(Failed::NotSigned)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_testing_address_is_good_and_channels_read_back() {
        let u = Url::parse(TESTING_INDEX_URL).unwrap();
        assert!(u.is_secure());
        assert_eq!(site_name(&u), "koreink.org");
        for c in Channel::ALL {
            assert_eq!(Channel::from_word(c.word()), c);
        }
        assert_eq!(Channel::from_word("nightly"), Channel::Normal);
    }
}
