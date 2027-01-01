// SPDX-License-Identifier: MIT OR Apache-2.0
//! Installing a plugin from a file (docs/12, "Installing a plugin"; D84, D93): a `.tar`,
//! `.tar.xz` or `.zip` holding a plugin's folder, with its `plugin.toml` at the top or inside one folder. It is
//! unpacked into a new folder first and its manifest read, so Settings can show what it is
//! before anything is installed; installing then moves that folder to the person's plugins
//! folder, named by the plugin's id, in place of an earlier copy with the same id.
//!
//! A package comes from anyone, so unpacking never panics and accepts only plain files and
//! folders with plain names: no links, no devices, no `..`, nothing outside the folder.

use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use crate::manifest::{MAX_FILE, Manifest, Problem};

/// The largest package, unpacked.
pub const MAX_UNPACKED: u64 = 64 * 1024 * 1024;

/// The most files and folders in a package.
pub const MAX_ENTRIES: usize = 4096;

/// Why a file cannot be installed as a plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallError {
    /// Not a package Kore Ink can read, or it holds something other than plain files and
    /// folders.
    NotAPlugin,
    /// It has no `plugin.toml`.
    NoManifest,
    /// Its `plugin.toml` cannot be used.
    Manifest(Problem),
    /// The program its `plugin.toml` names is not in the package.
    NoProgram,
    /// Larger than [`MAX_UNPACKED`], or more than [`MAX_ENTRIES`] files.
    TooLarge,
    /// The disk is full.
    NoSpace,
    /// The file could not be read or the folder written.
    Unreadable,
}

/// A package unpacked and checked, waiting to be installed or thrown away.
#[derive(Debug)]
pub struct Unpacked {
    /// The plugin's folder, inside the work folder.
    pub folder: PathBuf,
    /// Its `plugin.toml`.
    pub manifest: Manifest,
}

/// True for a file name that may be a plugin package.
pub fn looks_like_package(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    !n.starts_with('.') && (n.ends_with(".tar") || n.ends_with(".tar.xz") || n.ends_with(".zip"))
}

/// The first bytes of a zip archive: a local file header, or the end record of an empty one.
const ZIP_MAGIC: [&[u8]; 2] = [b"PK\x03\x04", b"PK\x05\x06"];
/// The first bytes of an xz stream.
const XZ_MAGIC: &[u8] = b"\xfd7zXZ\x00";

/// What kind of package a file is, from its first bytes, so a downloaded file is read right
/// whatever its name.
fn kind_of(file: &Path) -> Result<Kind, InstallError> {
    let mut head = [0u8; 6];
    let mut f = std::fs::File::open(file).map_err(|_| InstallError::Unreadable)?;
    let mut got = 0;
    while got < head.len() {
        match f.read(&mut head[got..]) {
            Ok(0) => break,
            Ok(n) => got += n,
            Err(_) => return Err(InstallError::Unreadable),
        }
    }
    let head = &head[..got];
    Ok(if ZIP_MAGIC.iter().any(|m| head.starts_with(m)) {
        Kind::Zip
    } else if head.starts_with(XZ_MAGIC) {
        Kind::Xz
    } else {
        Kind::Tar
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Tar,
    Xz,
    Zip,
}

/// Unpack the package at `file` into `work`, a new folder that must not exist yet, and check
/// it. `file` may also be a plugin's folder, which is copied with the same rules (D93).
/// `work` stays as it is when this fails, for the caller to remove.
pub fn unpack(file: &Path, work: &Path) -> Result<Unpacked, InstallError> {
    std::fs::create_dir_all(work.parent().unwrap_or(work)).map_err(|e| io(&e))?;
    std::fs::create_dir(work).map_err(|e| io(&e))?;
    let files = work.join("files");
    std::fs::create_dir(&files).map_err(|e| io(&e))?;
    let meta = std::fs::symlink_metadata(file).map_err(|_| InstallError::Unreadable)?;
    if meta.is_dir() {
        let mut budget = Budget::default();
        copy_plain(file, &files, &mut budget)?;
        return check(&files);
    }
    let kind = kind_of(file)?;
    if kind == Kind::Zip {
        let f = std::fs::File::open(file).map_err(|_| InstallError::Unreadable)?;
        crate::unzip::unpack(&mut std::io::BufReader::new(f), &files)?;
    } else if kind == Kind::Xz {
        let tar = work.join("package.tar");
        {
            let input = std::fs::File::open(file).map_err(|_| InstallError::Unreadable)?;
            let out = std::fs::File::create(&tar).map_err(|e| io(&e))?;
            let mut out = Limited {
                inner: std::io::BufWriter::new(out),
                left: MAX_UNPACKED,
            };
            lzma_rs::xz_decompress(&mut std::io::BufReader::new(input), &mut out).map_err(|e| {
                match e {
                    lzma_rs::error::Error::IoError(e) if e.to_string() == TOO_BIG => {
                        InstallError::TooLarge
                    }
                    _ => InstallError::NotAPlugin,
                }
            })?;
            out.flush().map_err(|e| io(&e))?;
        }
        let f = std::fs::File::open(&tar).map_err(|_| InstallError::Unreadable)?;
        let unpacked = unpack_tar(std::io::BufReader::new(f), &files);
        let _ = std::fs::remove_file(&tar);
        unpacked?;
    } else {
        let f = std::fs::File::open(file).map_err(|_| InstallError::Unreadable)?;
        unpack_tar(std::io::BufReader::new(f), &files)?;
    }
    check(&files)
}

/// The path a package or a plugin list gives for a file inside a plugin, such as `lib/a.py`, if
/// it is plain: no leading slash, no `..`, no backslash or control character.
pub fn plain_path(name: &str) -> Option<PathBuf> {
    crate::unzip::plain_path(name)
        .ok()
        .filter(|(p, folder)| !folder && !p.as_os_str().is_empty())
        .map(|(p, _)| p)
}

/// Files and bytes copied so far from a folder.
#[derive(Debug, Default)]
struct Budget {
    files: usize,
    bytes: u64,
}

/// Copy the folder `from` into `to` with the rules a package follows: only plain files and
/// folders with plain names, no links, within the limits.
fn copy_plain(from: &Path, to: &Path, budget: &mut Budget) -> Result<(), InstallError> {
    for e in std::fs::read_dir(from).map_err(|_| InstallError::Unreadable)? {
        let e = e.map_err(|_| InstallError::Unreadable)?;
        budget.files += 1;
        if budget.files > MAX_ENTRIES {
            return Err(InstallError::TooLarge);
        }
        let name = e.file_name();
        let plain = name
            .to_str()
            .is_some_and(|n| plain_path(n).is_some_and(|p| p.components().count() == 1));
        if !plain {
            return Err(InstallError::NotAPlugin);
        }
        // Not followed: a link is never copied.
        let kind = e.file_type().map_err(|_| InstallError::Unreadable)?;
        let dest = to.join(&name);
        if kind.is_dir() {
            std::fs::create_dir(&dest).map_err(|e| io(&e))?;
            copy_plain(&e.path(), &dest, budget)?;
        } else if kind.is_file() {
            let meta = e.metadata().map_err(|_| InstallError::Unreadable)?;
            budget.bytes = budget.bytes.saturating_add(meta.len());
            if budget.bytes > MAX_UNPACKED {
                return Err(InstallError::TooLarge);
            }
            let mut input = std::fs::File::open(e.path()).map_err(|_| InstallError::Unreadable)?;
            let mut out = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&dest)
                .map_err(|e| io(&e))?;
            let n = std::io::copy(&mut (&mut input).take(meta.len() + 1), &mut out)
                .map_err(|e| io(&e))?;
            if n != meta.len() {
                // It changed while being copied.
                return Err(InstallError::Unreadable);
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if meta.permissions().mode() & 0o111 != 0 {
                    make_runnable(&dest);
                }
            }
        } else {
            return Err(InstallError::NotAPlugin);
        }
    }
    Ok(())
}

/// Check what was unpacked into `files`: find its `plugin.toml`, read it, and make sure the
/// program it names is there.
fn check(files: &Path) -> Result<Unpacked, InstallError> {
    let folder = plugin_folder(files)?;
    let text = std::fs::read(folder.join("plugin.toml")).map_err(|_| InstallError::NoManifest)?;
    if text.len() > MAX_FILE {
        return Err(InstallError::Manifest(Problem::TooLarge));
    }
    let text = String::from_utf8(text).map_err(|_| InstallError::Manifest(Problem::NotToml))?;
    let manifest = Manifest::parse(&text).map_err(InstallError::Manifest)?;
    // A program named with a slash ships in the package and must be there; a bare name is a
    // program on the system, found when the plugin runs (docs/13).
    if manifest.exec.contains('/') {
        let program = folder.join(&manifest.exec);
        let inside = Path::new(&manifest.exec)
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
        if !inside || !program.is_file() {
            return Err(InstallError::NoProgram);
        }
        make_runnable(&program);
    }
    Ok(Unpacked { folder, manifest })
}

/// Install what [`unpack`] checked into `plugins`, the person's plugins folder, as a folder
/// named by its id, in place of one with the same id. Returns the installed folder.
pub fn install(u: &Unpacked, plugins: &Path) -> Result<PathBuf, InstallError> {
    std::fs::create_dir_all(plugins).map_err(|e| io(&e))?;
    let target = plugins.join(&u.manifest.id);
    let old = plugins.join(format!(".{}.old", u.manifest.id)); // text-check: not for people (a folder name)
    let _ = std::fs::remove_dir_all(&old);
    let had = target.exists();
    if had {
        std::fs::rename(&target, &old).map_err(|e| io(&e))?;
    }
    if let Err(e) = move_folder(&u.folder, &target) {
        if had {
            let _ = std::fs::rename(&old, &target);
        }
        return Err(e);
    }
    let _ = std::fs::remove_dir_all(&old);
    Ok(target)
}

/// Remove an installed plugin's folder.
pub fn remove(folder: &Path) -> std::io::Result<()> {
    std::fs::remove_dir_all(folder)
}

/// Move a folder, copying it where a rename cannot, such as to another disk.
fn move_folder(from: &Path, to: &Path) -> Result<(), InstallError> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_folder(from, to).inspect_err(|_| {
        let _ = std::fs::remove_dir_all(to);
    })
}

fn copy_folder(from: &Path, to: &Path) -> Result<(), InstallError> {
    std::fs::create_dir(to).map_err(|e| io(&e))?;
    for e in std::fs::read_dir(from).map_err(|e| io(&e))?.flatten() {
        let kind = e.file_type().map_err(|e| io(&e))?;
        let dest = to.join(e.file_name());
        if kind.is_dir() {
            copy_folder(&e.path(), &dest)?;
        } else if kind.is_file() {
            std::fs::copy(e.path(), &dest).map_err(|e| io(&e))?;
        }
    }
    Ok(())
}

/// The folder holding `plugin.toml`: `files` itself, or its one folder.
fn plugin_folder(files: &Path) -> Result<PathBuf, InstallError> {
    if files.join("plugin.toml").is_file() {
        return Ok(files.to_path_buf());
    }
    let inside: Vec<PathBuf> = std::fs::read_dir(files)
        .map_err(|e| io(&e))?
        .flatten()
        .map(|e| e.path())
        .collect();
    match inside.as_slice() {
        [one] if one.is_dir() && one.join("plugin.toml").is_file() => Ok(one.clone()),
        _ => Err(InstallError::NoManifest),
    }
}

/// Unpack plain files and folders from a tar into `to`.
fn unpack_tar(r: impl Read, to: &Path) -> Result<(), InstallError> {
    let mut limited = r.take(MAX_UNPACKED + 1);
    let mut archive = tar::Archive::new(&mut limited);
    let entries = archive.entries().map_err(|_| InstallError::NotAPlugin)?;
    let mut total = 0u64;
    let mut count = 0usize;
    for entry in entries {
        let mut entry = entry.map_err(|_| InstallError::NotAPlugin)?;
        count += 1;
        if count > MAX_ENTRIES {
            return Err(InstallError::TooLarge);
        }
        let kind = entry.header().entry_type();
        let path = entry
            .path()
            .map_err(|_| InstallError::NotAPlugin)?
            .into_owned();
        let mut rel = PathBuf::new();
        for c in path.components() {
            match c {
                Component::Normal(p) => {
                    let s = p.to_str().ok_or(InstallError::NotAPlugin)?;
                    if s.chars().any(char::is_control) {
                        return Err(InstallError::NotAPlugin);
                    }
                    rel.push(p);
                }
                Component::CurDir => {}
                _ => return Err(InstallError::NotAPlugin),
            }
        }
        if rel.as_os_str().is_empty() {
            continue;
        }
        let dest = to.join(&rel);
        match kind {
            tar::EntryType::Directory => {
                std::fs::create_dir_all(&dest).map_err(|e| io(&e))?;
            }
            tar::EntryType::Regular => {
                total = total.saturating_add(entry.size());
                if total > MAX_UNPACKED {
                    return Err(InstallError::TooLarge);
                }
                if let Some(d) = dest.parent() {
                    std::fs::create_dir_all(d).map_err(|e| io(&e))?;
                }
                let mut out = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&dest)
                    .map_err(|e| {
                        if e.kind() == std::io::ErrorKind::AlreadyExists {
                            InstallError::NotAPlugin
                        } else {
                            io(&e)
                        }
                    })?;
                std::io::copy(&mut entry, &mut out).map_err(|e| io(&e))?;
                let runs = entry.header().mode().is_ok_and(|m| m & 0o111 != 0);
                if runs {
                    make_runnable(&dest);
                }
            }
            // Pax and GNU headers carry long names and are read by the tar crate itself.
            tar::EntryType::XHeader | tar::EntryType::XGlobalHeader => {}
            _ => return Err(InstallError::NotAPlugin),
        }
    }
    if limited.limit() == 0 {
        return Err(InstallError::TooLarge);
    }
    Ok(())
}

/// Let the owner run `file`; nobody else may write it.
pub(crate) fn make_runnable(file: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755));
    }
}

const TOO_BIG: &str = "too big";

/// A writer that refuses more than `left` bytes.
struct Limited<W> {
    inner: W,
    left: u64,
}

impl<W: Write> Write for Limited<W> {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        let n = b.len() as u64;
        if n > self.left {
            return Err(std::io::Error::other(TOO_BIG));
        }
        self.left -= n;
        self.inner.write(b)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

pub(crate) fn io(e: &std::io::Error) -> InstallError {
    // ENOSPC, without libc.
    if e.raw_os_error() == Some(28) {
        InstallError::NoSpace
    } else {
        InstallError::Unreadable
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    const TOML: &str = "id = \"org.example.feeds\"\nname = \"Feeds\"\nprotocol = 1\nexec = \"./feeds\"\nabilities = [\"list\"]\n";

    fn work(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "koreink-plugin-install-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A tar with `files` (name, text, runnable) under `top`.
    fn tar(files: &[(&str, &str, bool)]) -> Vec<u8> {
        let mut b = tar::Builder::new(Vec::new());
        for (name, text, runs) in files {
            let mut h = tar::Header::new_gnu();
            h.set_size(text.len() as u64);
            h.set_mode(if *runs { 0o755 } else { 0o644 });
            h.set_entry_type(tar::EntryType::Regular);
            h.set_cksum();
            b.append_data(&mut h, name, text.as_bytes()).unwrap();
        }
        b.into_inner().unwrap()
    }

    #[test]
    fn a_package_in_a_folder_installs_and_replaces_the_older_one() {
        let d = work("ok");
        let pkg = d.join("feeds-1.0.tar.xz");
        let plain = tar(&[
            ("feeds/plugin.toml", TOML, false),
            ("feeds/feeds", "#!/bin/sh\n", true),
            ("feeds/lib/helper.py", "print()\n", false),
        ]);
        let mut xz = Vec::new();
        lzma_rs::xz_compress(&mut &plain[..], &mut xz).unwrap();
        std::fs::write(&pkg, xz).unwrap();
        assert!(looks_like_package("feeds-1.0.tar.xz"));
        assert!(!looks_like_package("feeds.rar"));

        let u = unpack(&pkg, &d.join("work")).unwrap();
        assert_eq!(u.manifest.id, "org.example.feeds");
        let plugins = d.join("plugins");
        // An older copy is replaced, not mixed with the new one.
        std::fs::create_dir_all(plugins.join("org.example.feeds")).unwrap();
        std::fs::write(plugins.join("org.example.feeds/stale"), "x").unwrap();
        let at = install(&u, &plugins).unwrap();
        assert_eq!(at, plugins.join("org.example.feeds"));
        assert!(at.join("plugin.toml").is_file());
        assert!(at.join("lib/helper.py").is_file());
        assert!(!at.join("stale").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(at.join("feeds"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o755);
        }
        assert_eq!(
            std::fs::read_dir(&plugins).unwrap().count(),
            1,
            "no old copy left"
        );
        remove(&at).unwrap();
        assert!(!at.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn bad_packages_are_refused() {
        let d = work("bad");
        let cases: Vec<(&str, Vec<u8>, InstallError)> = vec![
            ("not.tar", b"hello".to_vec(), InstallError::NotAPlugin),
            (
                "none.tar",
                tar(&[("readme.txt", "hi", false)]),
                InstallError::NoManifest,
            ),
            (
                "noprog.tar",
                tar(&[("plugin.toml", TOML, false)]),
                InstallError::NoProgram,
            ),
            (
                "broken.tar",
                tar(&[("plugin.toml", "id = \"a\"", false)]),
                InstallError::Manifest(Problem::Missing("name")),
            ),
        ];
        for (i, (name, bytes, want)) in cases.into_iter().enumerate() {
            let f = d.join(name);
            std::fs::write(&f, bytes).unwrap();
            assert_eq!(
                unpack(&f, &d.join(format!("w{i}"))).unwrap_err(),
                want,
                "{name}"
            );
        }
        // A link, or a name that climbs out of the folder, is never unpacked.
        let mut b = tar::Builder::new(Vec::new());
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Symlink);
        h.set_size(0);
        b.append_link(&mut h, "plugin.toml", "/etc/passwd").unwrap();
        let f = d.join("link.tar");
        std::fs::write(&f, b.into_inner().unwrap()).unwrap();
        assert_eq!(
            unpack(&f, &d.join("wl")).unwrap_err(),
            InstallError::NotAPlugin
        );
        // A name that climbs out of the folder, written into the header by hand as a hostile
        // package would, with a good checksum.
        let mut h = tar::Header::new_old();
        let name = b"../plugin.toml";
        h.as_old_mut().name[..name.len()].copy_from_slice(name);
        h.set_size(TOML.len() as u64);
        h.set_mode(0o644);
        h.set_entry_type(tar::EntryType::Regular);
        h.set_cksum();
        let mut b = tar::Builder::new(Vec::new());
        b.append(&h, TOML.as_bytes()).unwrap();
        let f = d.join("climb.tar");
        std::fs::write(&f, b.into_inner().unwrap()).unwrap();
        assert_eq!(
            unpack(&f, &d.join("wc")).unwrap_err(),
            InstallError::NotAPlugin
        );
        assert!(!d.join("plugin.toml").exists());
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn a_zip_package_installs_with_its_program_runnable() {
        use crate::unzip::tests::{Item, make};
        let d = work("zip");
        let mut program = Item::file("feeds/feeds", b"#!/bin/sh\n");
        program.mode = Some(0o100_755);
        let mut stored = Item::file("feeds/lib/helper.py", b"print()\n");
        stored.deflate = false;
        let folder = Item {
            mode: Some(0o040_755),
            ..Item::file("feeds/", b"")
        };
        let zip = make(&[
            folder,
            Item::file("feeds/plugin.toml", TOML.as_bytes()),
            program,
            stored,
        ]);
        // Named without .zip, as a download may be: the first bytes decide.
        let pkg = d.join("feeds-download");
        std::fs::write(&pkg, zip).unwrap();
        assert!(looks_like_package("Feeds-1.0.ZIP"));
        let u = unpack(&pkg, &d.join("work")).unwrap();
        assert_eq!(u.manifest.id, "org.example.feeds");
        let at = install(&u, &d.join("plugins")).unwrap();
        assert_eq!(
            std::fs::read_to_string(at.join("lib/helper.py")).unwrap(),
            "print()\n"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(at.join("feeds"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o755);
        }
        // A zip made on another system, with the plugin at the top and no modes, works too.
        let mut plain = Item::file("plugin.toml", TOML.as_bytes());
        plain.mode = None;
        let mut prog = Item::file("feeds", b"#!/bin/sh\n");
        prog.mode = None;
        let pkg = d.join("top.zip");
        std::fs::write(&pkg, make(&[plain, prog])).unwrap();
        let u = unpack(&pkg, &d.join("work2")).unwrap();
        assert!(u.folder.join("feeds").is_file());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn hostile_zips_are_refused() {
        use crate::unzip::tests::{Item, make};
        let d = work("badzip");
        let toml = Item::file("plugin.toml", TOML.as_bytes());
        let with = |extra: Item<'_>| make(&[Item::file("plugin.toml", TOML.as_bytes()), extra]);
        let link = Item {
            mode: Some(0o120_777),
            ..Item::file("feeds", b"/etc/passwd")
        };
        let locked = Item {
            flags: 1,
            ..Item::file("feeds", b"x")
        };
        let liar = Item {
            claim: Some(2),
            ..Item::file("feeds", b"a file longer than it says")
        };
        let huge = Item {
            claim: Some(u32::try_from(MAX_UNPACKED).unwrap() + 1),
            ..Item::file("feeds", b"x")
        };
        let mut broken = make(&[toml]);
        // Damage the stored CRC-32 of plugin.toml in the central directory.
        let at = broken.len() - 22 - 46 - "plugin.toml".len() + 16;
        broken[at] ^= 0xff;
        let cases: Vec<(&str, Vec<u8>, InstallError)> = vec![
            (
                "slip.zip",
                with(Item::file("../evil", b"x")),
                InstallError::NotAPlugin,
            ),
            (
                "deep.zip",
                with(Item::file("a/../../evil", b"x")),
                InstallError::NotAPlugin,
            ),
            (
                "abs.zip",
                with(Item::file("/tmp/evil", b"x")),
                InstallError::NotAPlugin,
            ),
            (
                "dos.zip",
                with(Item::file("..\\evil", b"x")),
                InstallError::NotAPlugin,
            ),
            ("link.zip", with(link), InstallError::NotAPlugin),
            ("locked.zip", with(locked), InstallError::NotAPlugin),
            ("liar.zip", with(liar), InstallError::NotAPlugin),
            ("huge.zip", with(huge), InstallError::TooLarge),
            (
                "twice.zip",
                with(Item::file("plugin.toml", b"x")),
                InstallError::NotAPlugin,
            ),
            ("crc.zip", broken, InstallError::NotAPlugin),
            (
                "cut.zip",
                b"PK\x03\x04 not really".to_vec(),
                InstallError::NotAPlugin,
            ),
            (
                "none.zip",
                make(&[Item::file("readme.txt", b"hi")]),
                InstallError::NoManifest,
            ),
        ];
        for (i, (name, bytes, want)) in cases.into_iter().enumerate() {
            let f = d.join(name);
            std::fs::write(&f, bytes).unwrap();
            assert_eq!(
                unpack(&f, &d.join(format!("w{i}"))).unwrap_err(),
                want,
                "{name}"
            );
        }
        assert!(!d.join("evil").exists() && !Path::new("/tmp/evil").exists());
        // Too many entries.
        let names: Vec<String> = (0..=MAX_ENTRIES).map(|i| format!("f{i}")).collect();
        let many: Vec<Item<'_>> = names.iter().map(|n| Item::file(n, b"")).collect();
        let f = d.join("many.zip");
        std::fs::write(&f, make(&many)).unwrap();
        assert_eq!(
            unpack(&f, &d.join("wm")).unwrap_err(),
            InstallError::TooLarge
        );
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn a_folder_installs_as_a_package_and_shows_its_version() {
        let d = work("folder");
        let src = d.join("src/feeds");
        std::fs::create_dir_all(src.join("lib")).unwrap();
        std::fs::write(
            src.join("plugin.toml"),
            format!("version = \"1.1\"\n{TOML}"),
        )
        .unwrap();
        std::fs::write(src.join("feeds"), "#!/bin/sh\n").unwrap();
        std::fs::write(src.join("lib/helper.py"), "print()\n").unwrap();
        // The folder itself, or the folder around it, as with an archive.
        for (i, from) in [src.clone(), d.join("src")].iter().enumerate() {
            let u = unpack(from, &d.join(format!("work{i}"))).unwrap();
            assert_eq!(u.manifest.version.as_deref(), Some("1.1"));
            assert!(u.folder.join("lib/helper.py").is_file());
        }
        // A link inside is refused, never followed.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("/etc/passwd", src.join("lib/link")).unwrap();
            assert_eq!(
                unpack(&src, &d.join("work-link")).unwrap_err(),
                InstallError::NotAPlugin
            );
        }
        assert_eq!(plain_path("lib/a.py"), Some(PathBuf::from("lib/a.py")));
        assert_eq!(plain_path("../a"), None);
        assert_eq!(plain_path("lib/"), None);
        let _ = std::fs::remove_dir_all(&d);
    }
}
