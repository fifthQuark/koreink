// SPDX-License-Identifier: MIT OR Apache-2.0
//! Checking update files (D82): signatures, damaged or odd archives, versions. Needs `openssl`.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use koreink_update::{Kind, Manifest, Package, Problem, Said, Stage, System};

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("koreink-update-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A new RSA key pair in `dir`: (private, public).
fn key(dir: &Path, name: &str) -> (PathBuf, PathBuf) {
    let private = dir.join(format!("{name}.rsa"));
    let public = dir.join(format!("{name}.rsa.pub"));
    assert!(
        Command::new("openssl")
            .args(["genrsa", "-out"])
            .arg(&private)
            .arg("2048")
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(
        Command::new("openssl")
            .args(["rsa", "-in"])
            .arg(&private)
            .args(["-pubout", "-out"])
            .arg(&public)
            .output()
            .unwrap()
            .status
            .success()
    );
    (private, public)
}

fn sign(private: &Path, data: &[u8], dir: &Path) -> Vec<u8> {
    let m = dir.join("to-sign");
    let s = dir.join("to-sign.sig");
    std::fs::write(&m, data).unwrap();
    assert!(
        Command::new("openssl")
            .args(["dgst", "-sha256", "-sign"])
            .arg(private)
            .arg("-out")
            .arg(&s)
            .arg(&m)
            .status()
            .unwrap()
            .success()
    );
    std::fs::read(s).unwrap()
}

fn sha(data: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn package(name: &str, version: &str, body: &[u8]) -> (Package, Vec<u8>) {
    (
        Package {
            name: name.into(),
            version: version.into(),
            file: format!("{name}-{version}.apk"),
            sha256: sha(body),
        },
        body.to_vec(),
    )
}

fn manifest(packages: Vec<Package>) -> Manifest {
    Manifest {
        version: "0.1.0-r3".into(),
        kind: Kind::Apk,
        arch: "aarch64".into(),
        packages,
    }
}

/// A tar archive of `files`, in order.
fn tar(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut b = tar::Builder::new(Vec::new());
    for (name, data) in files {
        let mut h = tar::Header::new_gnu();
        h.set_size(data.len() as u64);
        h.set_mode(0o644);
        h.set_entry_type(tar::EntryType::Regular);
        b.append_data(&mut h, name, *data).unwrap();
    }
    b.into_inner().unwrap()
}

/// An update signed by `private`, with `extra` files after the packages.
fn update(
    private: &Path,
    dir: &Path,
    pkgs: &[(Package, Vec<u8>)],
    extra: &[(&str, &[u8])],
) -> Vec<u8> {
    let m = manifest(pkgs.iter().map(|p| p.0.clone()).collect()).to_toml();
    let sig = sign(private, m.as_bytes(), dir);
    let mut files: Vec<(&str, &[u8])> = vec![
        (koreink_update::MANIFEST, m.as_bytes()),
        (koreink_update::SIGNATURE, &sig),
    ];
    for (p, body) in pkgs {
        files.push((&p.file, body));
    }
    files.extend_from_slice(extra);
    tar(&files)
}

/// A system with packages installed, comparing versions like `0.1.0-rN` by N.
struct Fake {
    kind: Kind,
    arch: &'static str,
    installed: BTreeMap<&'static str, &'static str>,
}

impl Fake {
    fn alpine(installed: &[(&'static str, &'static str)]) -> Fake {
        Fake {
            kind: Kind::Apk,
            arch: "aarch64",
            installed: installed.iter().copied().collect(),
        }
    }
}

fn release(v: &str) -> Option<u32> {
    v.rsplit_once("-r")?.1.parse().ok()
}

impl System for Fake {
    fn kind(&self) -> Option<Kind> {
        Some(self.kind)
    }
    fn arch(&self) -> Option<String> {
        Some(self.arch.into())
    }
    fn installed(&self, name: &str) -> Option<String> {
        self.installed.get(name).map(|v| (*v).to_owned())
    }
    fn compare(&self, a: &str, b: &str) -> Option<Ordering> {
        Some(release(a)?.cmp(&release(b)?))
    }
}

struct Setup {
    dir: PathBuf,
    private: PathBuf,
    keys: Vec<PathBuf>,
    scratch: PathBuf,
    pkgs: Vec<(Package, Vec<u8>)>,
}

fn setup(name: &str) -> Setup {
    let dir = temp(name);
    let (private, _) = key(&dir, "owner");
    let scratch = dir.join("scratch");
    std::fs::create_dir(&scratch).unwrap();
    Setup {
        keys: koreink_update::trusted_keys(&[&dir]),
        pkgs: vec![
            package("koreink", "0.1.0-r3", b"compositor"),
            package("koreink-shell", "0.1.0-r3", b"shell"),
            package("koreink-adapter-epdd", "0.1.0-r3", b"adapter"),
        ],
        dir,
        private,
        scratch,
    }
}

fn check(s: &Setup, archive: &[u8], sys: &Fake) -> Result<koreink_update::Plan, Problem> {
    let c = koreink_update::read(archive, None)?;
    koreink_update::check(&c, &s.keys, &s.scratch, sys)
}

const R2: &[(&str, &str)] = &[("koreink", "0.1.0-r2"), ("koreink-shell", "0.1.0-r2")];

#[test]
fn a_signed_update_replaces_only_installed_older_packages() {
    let s = setup("good");
    let a = update(&s.private, &s.dir, &s.pkgs, &[]);
    let plan = check(&s, &a, &Fake::alpine(R2)).unwrap();
    assert_eq!(plan.version, "0.1.0-r3");
    let names: Vec<&str> = plan.steps.iter().map(|x| x.name.as_str()).collect();
    // The epdd adapter is not installed here, so it is left out.
    assert_eq!(names, ["koreink", "koreink-shell"]);
    assert_eq!(plan.steps[0].from, "0.1.0-r2");
    assert_eq!(plan.bytes(), 15);
    // Nothing is left in the scratch folder.
    assert_eq!(std::fs::read_dir(&s.scratch).unwrap().count(), 0);
}

#[test]
fn unpacking_writes_each_package_once() {
    let s = setup("unpack");
    let a = update(&s.private, &s.dir, &s.pkgs, &[]);
    let out = s.dir.join("out");
    std::fs::create_dir(&out).unwrap();
    let c = koreink_update::read(&a[..], Some(&out)).unwrap();
    assert_eq!(c.files.len(), 3);
    assert_eq!(
        std::fs::read(out.join("koreink-shell-0.1.0-r3.apk")).unwrap(),
        b"shell"
    );
    // A second unpack into the same folder does not overwrite.
    assert!(koreink_update::read(&a[..], Some(&out)).is_err());
}

#[test]
fn signatures_must_come_from_a_trusted_key() {
    let s = setup("keys");
    let (other, _) = {
        let d = s.dir.join("other");
        std::fs::create_dir(&d).unwrap();
        key(&d, "stranger")
    };
    let a = update(&other, &s.dir, &s.pkgs, &[]);
    assert_eq!(check(&s, &a, &Fake::alpine(R2)), Err(Problem::NotSigned));

    // No signature at all.
    let m = manifest(s.pkgs.iter().map(|p| p.0.clone()).collect()).to_toml();
    let mut files: Vec<(&str, &[u8])> = vec![(koreink_update::MANIFEST, m.as_bytes())];
    for (p, body) in &s.pkgs {
        files.push((&p.file, body));
    }
    assert_eq!(
        check(&s, &tar(&files), &Fake::alpine(R2)),
        Err(Problem::NotSigned)
    );

    // A list changed after signing.
    let sig = sign(&s.private, m.as_bytes(), &s.dir);
    let changed = m.replace("0.1.0-r3\"\npackages", "0.1.0-r9\"\npackages");
    let mut files: Vec<(&str, &[u8])> = vec![
        (koreink_update::MANIFEST, changed.as_bytes()),
        (koreink_update::SIGNATURE, &sig),
    ];
    for (p, body) in &s.pkgs {
        files.push((&p.file, body));
    }
    assert_eq!(
        check(&s, &tar(&files), &Fake::alpine(R2)),
        Err(Problem::NotSigned)
    );
}

#[test]
fn a_changed_or_missing_package_is_damage() {
    let s = setup("damage");
    let m = manifest(s.pkgs.iter().map(|p| p.0.clone()).collect()).to_toml();
    let sig = sign(&s.private, m.as_bytes(), &s.dir);
    let head: Vec<(&str, &[u8])> = vec![
        (koreink_update::MANIFEST, m.as_bytes()),
        (koreink_update::SIGNATURE, &sig),
    ];
    let mut changed = head.clone();
    changed.push((&s.pkgs[0].0.file, b"evil"));
    changed.push((&s.pkgs[1].0.file, &s.pkgs[1].1));
    changed.push((&s.pkgs[2].0.file, &s.pkgs[2].1));
    assert_eq!(
        check(&s, &tar(&changed), &Fake::alpine(R2)),
        Err(Problem::Damaged)
    );
    let mut missing = head.clone();
    missing.push((&s.pkgs[0].0.file, &s.pkgs[0].1));
    assert_eq!(
        check(&s, &tar(&missing), &Fake::alpine(R2)),
        Err(Problem::Damaged)
    );
    // A file the list does not name.
    let a = update(&s.private, &s.dir, &s.pkgs, &[("busybox-1.0-r0.apk", b"x")]);
    assert_eq!(check(&s, &a, &Fake::alpine(R2)), Err(Problem::Damaged));
}

#[test]
fn odd_archives_are_not_updates() {
    let s = setup("odd");
    assert_eq!(
        koreink_update::read(&b"not a tar file at all"[..], None).map(|_| ()),
        Err(Problem::NotAnUpdate)
    );
    // A name with a folder in it, written by hand, since the tar crate refuses to.
    let mut h = tar::Header::new_gnu();
    h.set_size(1);
    h.set_mode(0o644);
    h.set_entry_type(tar::EntryType::Regular);
    let name = b"../koreink-0.1.0-r3.apk";
    h.as_gnu_mut().unwrap().name[..name.len()].copy_from_slice(name);
    h.set_cksum();
    let mut b = tar::Builder::new(Vec::new());
    b.append(&h, &b"x"[..]).unwrap();
    let up = b.into_inner().unwrap();
    assert_eq!(
        koreink_update::read(&up[..], None).map(|_| ()),
        Err(Problem::NotAnUpdate)
    );
    // A link.
    let mut b = tar::Builder::new(Vec::new());
    let mut h = tar::Header::new_gnu();
    h.set_entry_type(tar::EntryType::Symlink);
    h.set_size(0);
    b.append_link(&mut h, "koreink-0.1.0-r3.apk", "/etc/shadow")
        .unwrap();
    let link = b.into_inner().unwrap();
    assert_eq!(
        koreink_update::read(&link[..], None).map(|_| ()),
        Err(Problem::NotAnUpdate)
    );
    // Two lists.
    let m = manifest(vec![s.pkgs[0].0.clone()]).to_toml();
    let two = tar(&[
        (koreink_update::MANIFEST, m.as_bytes()),
        (koreink_update::MANIFEST, m.as_bytes()),
    ]);
    assert_eq!(
        koreink_update::read(&two[..], None).map(|_| ()),
        Err(Problem::NotAnUpdate)
    );
    // A package that is not Kore Ink's.
    let mut foreign = s.pkgs.clone();
    foreign.push(package("busybox", "1.0-r0", b"x"));
    let a = update(&s.private, &s.dir, &foreign, &[]);
    assert_eq!(check(&s, &a, &Fake::alpine(R2)), Err(Problem::NotAnUpdate));
}

#[test]
fn versions_only_move_forward() {
    let s = setup("versions");
    let a = update(&s.private, &s.dir, &s.pkgs, &[]);
    let same = Fake::alpine(&[("koreink", "0.1.0-r3"), ("koreink-shell", "0.1.0-r3")]);
    assert_eq!(check(&s, &a, &same), Err(Problem::NothingNew));
    let newer = Fake::alpine(&[("koreink", "0.1.0-r2"), ("koreink-shell", "0.1.0-r4")]);
    assert_eq!(
        check(&s, &a, &newer),
        Err(Problem::Older("koreink-shell".into()))
    );
    let mut debian = Fake::alpine(R2);
    debian.kind = Kind::Deb;
    assert_eq!(check(&s, &a, &debian), Err(Problem::WrongSystem));
    let mut x86 = Fake::alpine(R2);
    x86.arch = "x86_64";
    assert_eq!(check(&s, &a, &x86), Err(Problem::WrongSystem));
}

#[test]
fn the_shell_reads_what_the_helper_says() {
    let d = temp("run");
    let file = d.join("koreink-update-test.tar");
    std::fs::write(&file, b"input").unwrap();
    // A stand-in helper: reads its input and prints what the real one would.
    let script = "read -r x; [ \"$x\" = input ] || exit 3; echo 'stage checking'; echo 'noise'; echo 'stage installing'; echo 'done 0.1.0-r3'";
    let mut seen = Vec::new();
    let got = koreink_update::run_with(
        "sh".as_ref(),
        &["-c".as_ref(), script.as_ref()],
        &file,
        |s| seen.push(s.clone()),
    );
    assert_eq!(got, Ok("0.1.0-r3".to_owned()));
    assert_eq!(
        seen,
        [
            Said::Stage(Stage::Checking),
            Said::Stage(Stage::Installing),
            Said::Done("0.1.0-r3".into())
        ]
    );
    let got = koreink_update::run_with(
        "sh".as_ref(),
        &[
            "-c".as_ref(),
            "echo 'failed older koreink'; exit 1".as_ref(),
        ],
        &file,
        |_| {},
    );
    assert_eq!(got, Err(Problem::Older("koreink".into())));
    // pkexec's answer when polkit says no.
    let got = koreink_update::run_with(
        "sh".as_ref(),
        &["-c".as_ref(), "exit 126".as_ref()],
        &file,
        |_| {},
    );
    assert_eq!(got, Err(Problem::NotAllowed));
    let got = koreink_update::run_with("/nonexistent/pkexec".as_ref(), &[], &file, |_| {});
    assert_eq!(got, Err(Problem::NotAllowed));
}

// Zip update files (D89).

/// The files of an update signed by `private`: the list, its signature and the packages.
fn signed_files(private: &Path, dir: &Path, pkgs: &[(Package, Vec<u8>)]) -> Vec<(String, Vec<u8>)> {
    let m = manifest(pkgs.iter().map(|p| p.0.clone()).collect()).to_toml();
    let sig = sign(private, m.as_bytes(), dir);
    let mut files = vec![
        (koreink_update::MANIFEST.to_owned(), m.into_bytes()),
        (koreink_update::SIGNATURE.to_owned(), sig),
    ];
    for (p, body) in pkgs {
        files.push((p.file.clone(), body.clone()));
    }
    files
}

/// One entry of a zip made by hand: its name, data, whether to deflate it and its Unix mode.
struct Z<'a> {
    name: &'a str,
    data: &'a [u8],
    deflate: bool,
    mode: u32,
}

fn z<'a>(name: &'a str, data: &'a [u8]) -> Z<'a> {
    Z {
        name,
        data,
        deflate: true,
        mode: 0o100_644,
    }
}

/// A zip archive of `entries`, as zip tools write one.
fn zip(entries: &[Z<'_>], flags: u16) -> Vec<u8> {
    use std::io::Write as _;
    let mut out = Vec::new();
    let mut central = Vec::new();
    for e in entries {
        let mut crc = flate2::Crc::new();
        crc.update(e.data);
        let (method, packed): (u16, Vec<u8>) = if e.deflate {
            let mut d =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            d.write_all(e.data).unwrap();
            (8, d.finish().unwrap())
        } else {
            (0, e.data.to_vec())
        };
        let offset = out.len() as u32;
        let mut common = Vec::new();
        common.extend_from_slice(&20u16.to_le_bytes());
        common.extend_from_slice(&flags.to_le_bytes());
        common.extend_from_slice(&method.to_le_bytes());
        common.extend_from_slice(&[0, 0, 0, 0]); // time and date
        common.extend_from_slice(&crc.sum().to_le_bytes());
        common.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        common.extend_from_slice(&(e.data.len() as u32).to_le_bytes());
        common.extend_from_slice(&(e.name.len() as u16).to_le_bytes());
        common.extend_from_slice(&0u16.to_le_bytes()); // extra
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&common);
        out.extend_from_slice(e.name.as_bytes());
        out.extend_from_slice(&packed);
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&[20, 3]); // made by: Unix
        central.extend_from_slice(&common);
        central.extend_from_slice(&0u16.to_le_bytes()); // comment
        central.extend_from_slice(&0u16.to_le_bytes()); // disk
        central.extend_from_slice(&0u16.to_le_bytes()); // inside attributes
        central.extend_from_slice(&(e.mode << 16).to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(e.name.as_bytes());
    }
    let at = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    let n = entries.len() as u16;
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&at.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn read_zip(archive: &[u8]) -> Result<koreink_update::Contents, Problem> {
    koreink_update::read_file(&mut std::io::Cursor::new(archive), None)
}

fn check_zip(s: &Setup, archive: &[u8], sys: &Fake) -> Result<koreink_update::Plan, Problem> {
    let c = read_zip(archive)?;
    koreink_update::check(&c, &s.keys, &s.scratch, sys)
}

#[test]
fn a_zip_update_works_like_a_tar_one() {
    let s = setup("zip");
    let files = signed_files(&s.private, &s.dir, &s.pkgs);
    let flat: Vec<Z<'_>> = files.iter().map(|(n, d)| z(n, d)).collect();
    let plan = check_zip(&s, &zip(&flat, 0), &Fake::alpine(R2)).unwrap();
    let names: Vec<&str> = plan.steps.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names, ["koreink", "koreink-shell"]);
    assert_eq!(plan.bytes(), 15);

    // Stored rather than deflated, too.
    let stored: Vec<Z<'_>> = files
        .iter()
        .map(|(n, d)| Z {
            deflate: false,
            ..z(n, d)
        })
        .collect();
    assert!(check_zip(&s, &zip(&stored, 0), &Fake::alpine(R2)).is_ok());

    // A zipped folder, with the folder's own entry and a public key beside the packages.
    let names: Vec<String> = files.iter().map(|(n, _)| format!("round7/{n}")).collect();
    let mut nested = vec![Z {
        mode: 0o040_755,
        ..z("round7/", b"")
    }];
    nested.extend(names.iter().zip(&files).map(|(n, (_, d))| z(n, d)));
    nested.push(z("round7/koreink-test.rsa.pub", b"not a trusted key"));
    let plan = check_zip(&s, &zip(&nested, 0), &Fake::alpine(R2)).unwrap();
    assert_eq!(plan.steps.len(), 2);
}

#[test]
fn the_helper_reads_a_zip_from_its_input() {
    let s = setup("zip-stream");
    let files = signed_files(&s.private, &s.dir, &s.pkgs);
    let flat: Vec<Z<'_>> = files.iter().map(|(n, d)| z(n, d)).collect();
    let archive = zip(&flat, 0);
    let out = s.dir.join("out");
    std::fs::create_dir(&out).unwrap();
    let spill = s.dir.join("update.zip");
    let c = koreink_update::read_stream(&archive[..], &spill, Some(&out)).unwrap();
    assert_eq!(c.files.len(), 3);
    assert_eq!(
        std::fs::read(out.join("koreink-shell-0.1.0-r3.apk")).unwrap(),
        b"shell"
    );
    assert!(koreink_update::check(&c, &s.keys, &s.scratch, &Fake::alpine(R2)).is_ok());
    // A tar update still comes through the same door.
    let tar_update = update(&s.private, &s.dir, &s.pkgs, &[]);
    let c = koreink_update::read_stream(&tar_update[..], &s.dir.join("unused.zip"), None).unwrap();
    assert_eq!(c.files.len(), 3);
    assert!(!s.dir.join("unused.zip").exists());
    assert!(koreink_update::looks_like_update(
        "koreink-update-0.1.0-r11-aarch64.zip"
    ));
    assert!(!koreink_update::looks_like_update("photos.zip"));
}

#[track_caller]
fn nope(a: &[u8]) {
    assert_eq!(read_zip(a).map(|_| ()), Err(Problem::NotAnUpdate));
}

#[test]
fn odd_zips_are_not_updates() {
    let s = setup("zip-odd");
    let files = signed_files(&s.private, &s.dir, &s.pkgs);
    let flat: Vec<Z<'_>> = files.iter().map(|(n, d)| z(n, d)).collect();
    // Encrypted.
    nope(&zip(&flat, 1));
    // A link.
    let mut link: Vec<Z<'_>> = files.iter().map(|(n, d)| z(n, d)).collect();
    link.push(Z {
        mode: 0o120_777,
        ..z("koreink-extra-0.1.0-r3.apk", b"/etc/shadow")
    });
    nope(&zip(&link, 0));
    // A name that climbs out, and a folder inside the folder.
    nope(&zip(&[z("../update.toml", b"x")], 0));
    nope(&zip(&[z("a/b/update.toml", b"x")], 0));
    // Files in two folders, or some in a folder and some not.
    nope(&zip(
        &[z("a/update.toml", b"x"), z("b/update.toml.sig", b"x")],
        0,
    ));
    nope(&zip(
        &[z("a/update.toml", b"x"), z("update.toml.sig", b"x")],
        0,
    ));
    // No list.
    nope(&zip(&[z("koreink-0.1.0-r3.apk", b"x")], 0));
    // A damaged entry: its bytes no longer match its CRC.
    let mut bad = zip(
        &files
            .iter()
            .map(|(n, d)| Z {
                deflate: false,
                ..z(n, d)
            })
            .collect::<Vec<_>>(),
        0,
    );
    let at = bad.windows(10).position(|w| w == b"compositor").unwrap();
    bad[at] ^= 1;
    nope(&bad);
    // Not a zip at all, though it starts like one.
    nope(b"PK\x03\x04 and then nothing");
    // A package changed after signing is damage, as in a tar.
    let mut changed = files.clone();
    changed[2].1 = b"something else".to_vec();
    let flat: Vec<Z<'_>> = changed.iter().map(|(n, d)| z(n, d)).collect();
    assert_eq!(
        check_zip(&s, &zip(&flat, 0), &Fake::alpine(R2)),
        Err(Problem::Damaged)
    );
}
