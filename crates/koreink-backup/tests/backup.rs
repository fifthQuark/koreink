// SPDX-License-Identifier: MIT OR Apache-2.0
//! A whole backup made from one home folder and brought back into another (docs/24, D110).

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use koreink_backup::{Options, Part, Places, Progress, ReadError, SignIn};

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kb-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let _ = std::fs::create_dir_all(&d);
    d
}

fn write(p: &Path, bytes: &[u8]) {
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(p, bytes);
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_default()
}

fn places(home: &Path, comics: bool) -> Places {
    let mut books = vec![home.join("Books")];
    if comics {
        books.push(home.join("More/Comics"));
    }
    books.push(PathBuf::from("/media/card-that-is-not-here"));
    Places {
        home: home.to_path_buf(),
        config: home.join(".config/koreink"),
        data_home: home.join(".local/share"),
        books,
    }
}

/// One person's things on the old device.
fn old_home(root: &Path) -> Places {
    let h = root.join("alice");
    let p = places(&h, true);
    write(&h.join("Books/Dune.epub"), b"dune book");
    write(&h.join("Books/Shared.epub"), b"same everywhere");
    write(&h.join("Books/Mine.epub"), b"alice's copy");
    write(
        &h.join("Books/Dune.sdr/metadata.epub.lua"),
        b"-- highlights",
    );
    write(&h.join("Books/.hidden-download.part"), b"half");
    write(&h.join("More/Comics/Tide.cbz"), b"comic");
    let _ = std::os::unix::fs::symlink("/etc/passwd", h.join("Books/link.epub"));
    let reader = p.reader_data();
    write(
        &reader.join("notes").join(
            h.join("Books/Dune.sdr/metadata.epub.lua")
                .strip_prefix("/")
                .unwrap_or(Path::new("x")),
        ),
        b"reader notes",
    );
    write(&reader.join("places.db"), b"places");
    write(&reader.join("backup/Dune.epub.1"), b"old copy");
    let data = p.koreink_data();
    let _ = std::fs::create_dir_all(&data);
    if let Ok(db) = rusqlite::Connection::open(data.join("library.db")) {
        let _ = db.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE books (fingerprint TEXT, title TEXT);
             INSERT INTO books VALUES ('f1', 'Dune');
             CREATE TABLE removed (fingerprint TEXT PRIMARY KEY, original TEXT, stored TEXT, removed INTEGER);
             INSERT INTO removed VALUES ('f9', '/x', '/y', 1);",
        );
    }
    if let Ok(db) = rusqlite::Connection::open(data.join("reading.db")) {
        let _ = db.execute_batch("CREATE TABLE sittings (book TEXT, seconds INTEGER); INSERT INTO sittings VALUES ('f1', 600);");
    }
    let books_line = format!(
        "language = \"he\"\nbook_folders = [\"{}\", \"/media/card-that-is-not-here\"]\n",
        h.join("More/Comics").display()
    );
    write(&p.config.join("shell.toml"), books_line.as_bytes());
    write(&p.config.join("pen.toml"), b"hand = \"left\"\n");
    write(
        &p.config.join("reader-sync.conf"),
        b"server = https://sync.example.org\nuser = alice\nkey = 5f4dcc3b5aa765d61d8327deb882cf99\ndevice_id = olddevice\non = true\n",
    );
    write(&data.join("themes/sea.toml"), b"name = \"Sea\"\n");
    write(&data.join("sleep-picture"), b"png");
    write(
        &data.join("plugins/feeds/plugin.toml"),
        b"id = \"org.example.feeds\"\n",
    );
    write(&data.join("plugins/feeds/run"), b"#!/bin/sh\n");
    let _ = std::fs::set_permissions(
        data.join("plugins/feeds/run"),
        std::fs::Permissions::from_mode(0o755),
    );
    write(
        &data.join("plugin-data/org.koreink.opds/catalogs.json"),
        br#"{"catalogs":[{"id":"c1","title":"Home Server","url":"https://home.example/opds","user":"alice","password":"correct horse","plain_ok":false},{"id":"c2","title":"Gutenberg","url":"https://gutenberg.example/opds"}]}"#,
    );
    write(&data.join("plugin-data/org.koreink.opds/items.json"), b"{}");
    write(
        &data.join("plugin-data/org.example.feeds/token"),
        b"secret-token-123",
    );
    write(&data.join("removed/f9/Old.epub"), b"removed");
    write(&p.dictionaries().join("en/en.ifo"), b"dict");
    p
}

#[test]
fn backup_and_bring_back_into_another_home() {
    let root = temp("whole");
    let old = old_home(&root);
    let plan = koreink_backup::plan(&old);
    assert_eq!(plan.folders.len(), 2);
    assert_eq!(
        plan.folders_left_out,
        vec![PathBuf::from("/media/card-that-is-not-here")]
    );
    assert!(
        plan.sign_in_again
            .contains(&SignIn::Catalog("Home Server".into()))
    );
    assert!(
        plan.sign_in_again
            .contains(&SignIn::Sync("https://sync.example.org".into()))
    );
    assert!(
        plan.sign_in_again
            .contains(&SignIn::Plugin("org.example.feeds".into()))
    );
    assert_eq!(plan.sizes.of(Part::Books).0, 4);

    let out = root.join("card");
    let _ = std::fs::create_dir_all(&out);
    let file = koreink_backup::file_name(&out, "Alice 2026-12-30");
    let made = koreink_backup::make(
        &plan,
        &Options::default(),
        &old,
        "Alice",
        &file,
        &Progress::default(),
    );
    assert!(made.is_ok(), "{made:?}");
    // Nothing secret is in the file, and no half-written file is left.
    let raw = std::fs::read(&file).unwrap_or_default();
    let has = |s: &str| raw.windows(s.len()).any(|w| w == s.as_bytes());
    for secret in [
        "correct horse",
        "5f4dcc3b5aa765d61d8327deb882cf99",
        "olddevice",
        "secret-token-123",
        "removed/f9",
        "old copy",
        "half",
        "root:",
    ] {
        assert!(!has(secret), "{secret} is in the backup");
    }
    assert!(has("dune book"));
    let names: Vec<String> = std::fs::read_dir(&out)
        .map(|r| {
            r.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(names, vec!["Alice 2026-12-30.koreink-backup".to_owned()]);

    // The new device: another home folder, one book already there and one that differs, and a
    // catalog set up during the first start.
    let bh = root.join("bob");
    let new = places(&bh, false);
    write(&bh.join("Books/Shared.epub"), b"same everywhere");
    write(&bh.join("Books/Mine.epub"), b"a different book");
    write(
        &new.koreink_data().join("plugin-data/org.koreink.opds/catalogs.json"),
        br#"{"catalogs":[{"id":"c1","title":"Library","url":"https://library.example/opds","user":"bob","password":"kept"},{"id":"c2","title":"Gutenberg","url":"https://gutenberg.example/opds"}]}"#,
    );

    let checked = koreink_backup::check(&file, &new, &Progress::default());
    let Ok(c) = checked else {
        panic!("check: {checked:?}");
    };
    assert_eq!(c.manifest.person, "Alice");
    assert_eq!(c.books_here, 1);

    let got = koreink_backup::restore(&file, &new, &Progress::default());
    let Ok(r) = got else {
        panic!("restore: {got:?}");
    };
    assert_eq!(read(&bh.join("Books/Dune.epub")), "dune book");
    assert_eq!(read(&bh.join("Books/Mine.epub")), "alice's copy");
    assert_eq!(read(&bh.join("More/Comics/Tide.cbz")), "comic");
    assert_eq!(
        read(&bh.join("Books/Dune.sdr/metadata.epub.lua")),
        "-- highlights"
    );
    // What was replaced is kept.
    let kept = r.kept.clone().unwrap_or_default();
    assert_eq!(read(&kept.join("books/0/Mine.epub")), "a different book");
    assert!(r.same >= 1);
    // The reader's notes follow the new home folder.
    let notes = new.reader_data().join("notes").join(
        bh.join("Books/Dune.sdr/metadata.epub.lua")
            .strip_prefix("/")
            .unwrap_or(Path::new("x")),
    );
    assert_eq!(read(&notes), "reader notes");
    assert!(!new.reader_data().join("backup").exists());
    // Settings, with book folders in the new home folder.
    let shell = read(&new.config.join("shell.toml"));
    assert!(
        shell.contains(&bh.join("More/Comics").display().to_string()),
        "{shell}"
    );
    assert!(shell.contains("/media/card-that-is-not-here"));
    let sync = read(&new.config.join("reader-sync.conf"));
    assert!(
        sync.contains("user = alice") && sync.contains("on = false") && !sync.contains("key =")
    );
    // Catalogs are added, the one set up here keeps its sign-in.
    let cats: serde_json::Value = serde_json::from_str(&read(
        &new.koreink_data()
            .join("plugin-data/org.koreink.opds/catalogs.json"),
    ))
    .unwrap_or_default();
    let list = cats["catalogs"].as_array().cloned().unwrap_or_default();
    assert_eq!(list.len(), 3);
    assert_eq!(list[0]["password"], "kept");
    let home_server = list
        .iter()
        .find(|c| c["title"] == "Home Server")
        .cloned()
        .unwrap_or_default();
    assert_eq!(home_server["id"], "c3");
    assert!(home_server.get("password").is_none());
    let mode = std::fs::metadata(
        new.koreink_data()
            .join("plugin-data/org.koreink.opds/catalogs.json"),
    )
    .map(|m| m.permissions().mode() & 0o777)
    .unwrap_or(0);
    assert_eq!(mode, 0o600);
    // Plugins stay programs; other plugins' own folders stay behind.
    let run = std::fs::metadata(new.koreink_data().join("plugins/feeds/run"))
        .map(|m| m.permissions().mode())
        .unwrap_or(0);
    assert_ne!(run & 0o100, 0);
    assert!(
        !new.koreink_data()
            .join("plugin-data/org.example.feeds")
            .exists()
    );
    // The library comes back without books waiting to be deleted.
    let db = rusqlite::Connection::open(new.koreink_data().join("library.db"));
    let (books, removed): (i64, i64) = db
        .and_then(|db| {
            Ok((
                db.query_row("SELECT count(*) FROM books", [], |r| r.get(0))?,
                db.query_row("SELECT count(*) FROM removed", [], |r| r.get(0))?,
            ))
        })
        .unwrap_or((0, -1));
    assert_eq!((books, removed), (1, 0));
    assert_eq!(read(&new.dictionaries().join("en/en.ifo")), "dict");
    assert_eq!(
        read(&new.koreink_data().join("themes/sea.toml")),
        "name = \"Sea\"\n"
    );
    // Nothing is left half unpacked.
    let work: Vec<String> = std::fs::read_dir(new.work())
        .map(|r| {
            r.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    assert!(work.iter().all(|n| n.starts_with("before-")), "{work:?}");

    // Bringing it back a second time changes nothing.
    let again = koreink_backup::restore(&file, &new, &Progress::default());
    assert!(again.is_ok_and(|r| r.sizes.of(Part::Books).0 == 0));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn without_books_only_their_notes() {
    let root = temp("nobooks");
    let old = old_home(&root);
    let plan = koreink_backup::plan(&old);
    let file = root.join("b.koreink-backup");
    let opts = Options { books: false };
    assert!(koreink_backup::make(&plan, &opts, &old, "Alice", &file, &Progress::default()).is_ok());
    let raw = std::fs::read(&file).unwrap_or_default();
    let has = |s: &str| raw.windows(s.len()).any(|w| w == s.as_bytes());
    assert!(!has("dune book"));
    assert!(has("-- highlights"));
    let m = koreink_backup::open(&file);
    assert!(m.is_ok_and(|m| !m.books && m.sizes.of(Part::Books) == (0, 0)));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn damaged_or_cut_short_files_change_nothing() {
    let root = temp("damaged");
    let old = old_home(&root);
    let plan = koreink_backup::plan(&old);
    let file = root.join("a.koreink-backup");
    assert!(
        koreink_backup::make(
            &plan,
            &Options::default(),
            &old,
            "A",
            &file,
            &Progress::default()
        )
        .is_ok()
    );
    let raw = std::fs::read(&file).unwrap_or_default();
    // One changed byte inside a book.
    let at = raw.windows(9).position(|w| w == b"dune book").unwrap_or(0);
    let mut bad = raw.clone();
    if let Some(b) = bad.get_mut(at) {
        *b = b'D';
    }
    let changed = root.join("changed.koreink-backup");
    write(&changed, &bad);
    let new = places(&root.join("new"), false);
    assert!(matches!(
        koreink_backup::check(&changed, &new, &Progress::default()),
        Err(ReadError::Damaged)
    ));
    assert!(matches!(
        koreink_backup::restore(&changed, &new, &Progress::default()),
        Err(ReadError::Damaged)
    ));
    assert!(!new.main_books().join("Dune.epub").exists());
    assert!(!new.config.exists());
    // Cut short.
    let short = root.join("short.koreink-backup");
    write(&short, raw.get(..raw.len() / 2).unwrap_or_default());
    assert!(koreink_backup::restore(&short, &new, &Progress::default()).is_err());
    assert!(!new.main_books().join("Dune.epub").exists());
    // Not a backup at all.
    let other = root.join("other.koreink-backup");
    write(&other, b"hello");
    assert!(matches!(
        koreink_backup::open(&other),
        Err(ReadError::NotABackup)
    ));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn stopping_leaves_nothing() {
    let root = temp("stop");
    let old = old_home(&root);
    let plan = koreink_backup::plan(&old);
    let file = root.join("s.koreink-backup");
    let p = Progress::default();
    p.stop();
    assert!(matches!(
        koreink_backup::make(&plan, &Options::default(), &old, "A", &file, &p),
        Err(koreink_backup::MakeError::Stopped)
    ));
    let left: Vec<_> = std::fs::read_dir(&root)
        .map(|r| r.flatten().filter(|e| e.path().is_file()).collect())
        .unwrap_or_default();
    assert!(left.is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

/// A hand-made archive with `entries`, a right manifest and right sums.
fn crafted(path: &Path, entries: &[(&str, tar::EntryType, &[u8])]) {
    use sha2::Digest;
    let Ok(f) = std::fs::File::create(path) else {
        return;
    };
    let mut t = tar::Builder::new(f);
    let manifest = br#"{"format":1,"kind":"koreink-backup","home":"/home/a","folders":["/home/a/Books"],"books":true}"#;
    let add =
        |t: &mut tar::Builder<std::fs::File>, name: &[u8], kind: tar::EntryType, data: &[u8]| {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o644);
            h.set_entry_type(kind);
            // Written raw, so a bad name reaches the reader as it is.
            if let Some(gnu) = h.as_gnu_mut() {
                let n = name.len().min(gnu.name.len());
                gnu.name[..n].copy_from_slice(&name[..n]);
            }
            h.set_cksum();
            let _ = t.append(&h, data);
        };
    add(
        &mut t,
        b"koreink-backup.json",
        tar::EntryType::Regular,
        manifest,
    );
    let mut sums = String::new();
    for (name, kind, data) in entries {
        add(&mut t, name.as_bytes(), *kind, data);
        let hex: String = sha2::Sha256::digest(data)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        sums.push_str(&format!("{hex}  {name}\n"));
    }
    add(
        &mut t,
        b"SHA256SUMS",
        tar::EntryType::Regular,
        sums.as_bytes(),
    );
    let _ = t.finish();
}

#[test]
fn files_out_of_place_are_refused() {
    let root = temp("evil");
    let new = places(&root.join("home"), false);
    for (n, entry) in [
        ("../../escape", tar::EntryType::Regular),
        ("/etc/evil", tar::EntryType::Regular),
        ("books/0/../../../escape", tar::EntryType::Regular),
        ("etc/passwd", tar::EntryType::Regular),
        ("books/0/link.epub", tar::EntryType::Symlink),
        ("books/0/dev", tar::EntryType::Char),
    ]
    .iter()
    .enumerate()
    {
        let f = root.join(format!("{n}.koreink-backup"));
        crafted(&f, &[(entry.0, entry.1, b"x")]);
        let got = koreink_backup::restore(&f, &new, &Progress::default());
        assert!(
            matches!(got, Err(ReadError::Damaged)),
            "{}: {got:?}",
            entry.0
        );
    }
    assert!(!root.join("escape").exists());
    // A plain good one goes through.
    let good = root.join("good.koreink-backup");
    crafted(
        &good,
        &[("books/0/Fine.epub", tar::EntryType::Regular, b"fine")],
    );
    let got = koreink_backup::restore(&good, &new, &Progress::default());
    assert!(got.is_ok(), "{got:?}");
    assert_eq!(read(&new.main_books().join("Fine.epub")), "fine");
    let _ = std::fs::remove_dir_all(&root);
}
