// SPDX-License-Identifier: MIT OR Apache-2.0
//! Resetting the device (`docs/23`, "Reset this device"): every person and their files, PINs,
//! recovery codes, saved Wi-Fi networks and kept versions are removed, so the next start is a
//! first start. Books may be kept and given to the first person made afterwards.
//!
//! A reset is asked for by writing [`ASKED`] ([`ask`]), and done by `koreink-recovery boot` at
//! the next start, before anyone can sign in ([`plan`], [`run`]).
//!
//! **Guarded.** Everything works on a [`Target`]. [`Target::system`] is the only way to reach the
//! real system, and only for root; tests use [`Target::sandbox`], a folder that must hold
//! [`SANDBOX_MARK`]. Every path removed is checked to be inside the target, and people are removed
//! through the [`Users`] trait, so a test never runs `userdel`.

use std::path::{Component, Path, PathBuf};

/// The file a waiting reset is written to.
pub const ASKED: &str = "var/lib/koreink/reset"; // text-check: not for people (a path)
/// Where kept books wait for the first person made after a reset.
pub const KEPT_BOOKS: &str = "var/lib/koreink/kept-books"; // text-check: not for people (a path)
/// A sandbox folder must hold this file before anything in it is removed.
pub const SANDBOX_MARK: &str = ".koreink-recovery-sandbox"; // text-check: not for people (a file name)
/// The lowest and highest user ids of people, as `/etc/login.defs` has them on Debian and Alpine
/// (docs/18: people are ids 1000 to 59999 with a shell).
const FIRST_UID: u32 = 1000;
const LAST_UID: u32 = 59999;
/// A person's own book folder, in their home (D54).
const BOOKS: &str = "Books"; // text-check: not for people (a folder name)
/// What is removed besides the people, relative to the target.
const REMOVED: [&str; 5] = [
    "var/lib/koreink/pin",                   // text-check: not for people (a path)
    "var/lib/koreink/recovery",              // text-check: not for people (a path)
    "var/lib/koreink/versions",              // text-check: not for people (a path)
    "etc/NetworkManager/system-connections", // text-check: not for people (a path)
    "var/lib/iwd",                           // text-check: not for people (a path)
];

/// Where a reset works: the real system, or a sandbox folder for tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    root: PathBuf,
}

impl Target {
    /// The real system, only when running as root.
    pub fn system() -> Option<Target> {
        rustix::process::geteuid().is_root().then(|| Target {
            root: PathBuf::from("/"),
        })
    }

    /// A folder standing in for the system, for tests. It must be an absolute path other than
    /// `/`, and hold [`SANDBOX_MARK`].
    pub fn sandbox(dir: &Path) -> Option<Target> {
        let plain = dir.is_absolute()
            && dir.parent().is_some()
            && dir.components().all(|c| !matches!(c, Component::ParentDir));
        (plain && dir.join(SANDBOX_MARK).is_file()).then(|| Target {
            root: dir.to_path_buf(),
        })
    }

    /// `rel`, a path inside the system without its leading `/`, in this target.
    pub fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel.trim_start_matches('/'))
    }

    /// True when `p` is inside this target, not the target itself, and has no `..`.
    fn inside(&self, p: &Path) -> bool {
        p.starts_with(&self.root)
            && p != self.root
            && p.components().all(|c| !matches!(c, Component::ParentDir))
    }
}

/// What a reset keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Request {
    /// Book files from every person's book folder are kept.
    pub keep_books: bool,
}

/// Ask for a reset at the next start.
pub fn ask(t: &Target, r: Request) -> std::io::Result<()> {
    let p = t.path(ASKED);
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(
        &p,
        format!("keep-books = {}\n", r.keep_books), // text-check: not for people (a file)
    )
}

/// The reset waiting for the next start, if any. A damaged file keeps no books.
pub fn waiting(t: &Target) -> Option<Request> {
    let text = std::fs::read_to_string(t.path(ASKED)).ok()?;
    let keep_books = text
        .parse::<toml_edit::DocumentMut>()
        .ok()
        .and_then(|d| d.get("keep-books").and_then(|v| v.as_bool()))
        .unwrap_or(false);
    Some(Request { keep_books })
}

/// A person on the device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    /// Their user name.
    pub user: String,
    /// Their user id.
    pub uid: u32,
    /// Their group id.
    pub gid: u32,
    /// Their home folder, inside the target.
    pub home: PathBuf,
}

/// The people in the target's `/etc/passwd`: ids 1000 to 59999 with a login shell.
pub fn people(t: &Target) -> Vec<Person> {
    let Ok(text) = std::fs::read_to_string(t.path("etc/passwd")) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split(':').collect();
            let (user, uid, gid, home, shell) = match f.as_slice() {
                [user, _, uid, gid, _, home, shell] => (*user, uid, gid, *home, *shell),
                _ => return None,
            };
            let uid: u32 = uid.parse().ok()?;
            let gid: u32 = gid.parse().ok()?;
            let no_login = shell.ends_with("nologin") || shell.ends_with("false"); // text-check: not for people (shells)
            if !(FIRST_UID..=LAST_UID).contains(&uid)
                || no_login
                || !koreink_pin::valid_user(user)
                || !home.starts_with('/')
            {
                return None;
            }
            let home = t.path(home);
            t.inside(&home).then(|| Person {
                user: user.to_owned(),
                uid,
                gid,
                home,
            })
        })
        .collect()
}

/// Removing people, so tests never touch the real system's users.
pub trait Users {
    /// Remove `user` and their home folder.
    fn remove(&mut self, user: &str) -> std::io::Result<()>;
}

/// What a reset will do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The people removed.
    pub people: Vec<Person>,
    /// Folders emptied: everything in them is removed, the folder stays.
    pub emptied: Vec<PathBuf>,
    /// Books are kept.
    pub keep_books: bool,
}

/// What a reset in `t` would do, as `r` asks.
pub fn plan(t: &Target, r: Request) -> Plan {
    Plan {
        people: people(t),
        emptied: REMOVED.iter().map(|p| t.path(p)).collect(),
        keep_books: r.keep_books,
    }
}

/// Do `plan` in `t`. Books are moved first, then people removed, then the folders emptied, and
/// the waiting reset is forgotten last, so a reset cut off by the power starts again.
pub fn run(t: &Target, plan: &Plan, users: &mut impl Users) -> std::io::Result<()> {
    if plan.keep_books {
        let kept = t.path(KEPT_BOOKS);
        for p in &plan.people {
            let books = p.home.join(BOOKS);
            if books.is_dir() && t.inside(&books) {
                std::fs::create_dir_all(&kept)?;
                move_tree(&books, &kept.join(&p.user))?;
            }
        }
    } else {
        empty(t, &t.path(KEPT_BOOKS))?;
    }
    for p in &plan.people {
        users.remove(&p.user)?;
        // userdel may leave a home that was not its own; it goes too.
        if p.home.exists() && t.inside(&p.home) {
            std::fs::remove_dir_all(&p.home)?;
        }
    }
    for d in &plan.emptied {
        empty(t, d)?;
    }
    match std::fs::remove_file(t.path(ASKED)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Remove everything inside `dir`, which must be inside `t`. Links are removed, never followed.
fn empty(t: &Target, dir: &Path) -> std::io::Result<()> {
    if !t.inside(dir) {
        return Err(std::io::Error::other("outside the target")); // text-check: not for people (log)
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(());
    };
    for e in entries {
        let e = e?;
        let p = e.path();
        if e.file_type()?.is_dir() {
            std::fs::remove_dir_all(&p)?;
        } else {
            std::fs::remove_file(&p)?;
        }
    }
    Ok(())
}

/// Move `from` to `to`: a rename, or a copy and removal across file systems. `to` gets a number
/// when it is taken.
fn move_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut dest = to.to_path_buf();
    let mut n = 2;
    while dest.exists() {
        dest = to.with_file_name(format!(
            "{}-{n}", // text-check: not for people (a folder name)
            to.file_name().and_then(|s| s.to_str()).unwrap_or("books") // text-check: not for people (a folder name)
        ));
        n += 1;
    }
    match std::fs::rename(from, &dest) {
        Ok(()) => Ok(()),
        // EXDEV: another file system, such as a separate /home.
        Err(e) if e.raw_os_error() == Some(18) => {
            copy_tree(from, &dest)?;
            std::fs::remove_dir_all(from)
        }
        Err(e) => Err(e),
    }
}

/// Copy the folders and plain files in `from` to `to`. Links are left out.
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let ft = e.file_type()?;
        let dest = to.join(e.file_name());
        if ft.is_dir() {
            copy_tree(&e.path(), &dest)?;
        } else if ft.is_file() {
            std::fs::copy(e.path(), &dest)?;
        }
    }
    Ok(())
}

/// Give the books kept by a reset to `person`: they go into a folder in their book folder, owned
/// by them. True when there were books to give.
pub fn give_kept_books(t: &Target, person: &Person) -> std::io::Result<bool> {
    let kept = t.path(KEPT_BOOKS);
    if !kept.is_dir() || !t.inside(&person.home) {
        return Ok(false);
    }
    let books = person.home.join(BOOKS);
    std::fs::create_dir_all(&books)?;
    // The folder's name is a file name, not words for people: it is the same in every language.
    move_tree(&kept, &books.join("kept"))?; // text-check: not for people (a folder name)
    own_tree(&books, person.uid, person.gid)?;
    Ok(true)
}

/// Make `dir` and everything in it owned by `uid` and `gid`. Links are left alone.
fn own_tree(dir: &Path, uid: u32, gid: u32) -> std::io::Result<()> {
    use rustix::fs::{Gid, Uid};
    let (u, g) = (Uid::from_raw(uid), Gid::from_raw(gid));
    if rustix::process::geteuid().is_root() {
        rustix::fs::chown(dir, Some(u), Some(g))?;
    }
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        let ft = e.file_type()?;
        if ft.is_dir() {
            own_tree(&e.path(), uid, gid)?;
        } else if ft.is_file() && rustix::process::geteuid().is_root() {
            rustix::fs::chown(e.path(), Some(u), Some(g))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sandbox with two people, their books and the files a reset removes.
    fn sandbox(name: &str) -> (PathBuf, Target) {
        let d = std::env::temp_dir().join(format!(
            "koreink-reset-{name}-{}", // text-check: not for people (a folder name)
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(Target::sandbox(&d), None, "not marked yet");
        std::fs::write(d.join(SANDBOX_MARK), "").unwrap();
        let t = Target::sandbox(&d).unwrap();
        std::fs::create_dir_all(t.path("etc")).unwrap();
        std::fs::write(
            t.path("etc/passwd"),
            "root:x:0:0:root:/root:/bin/sh\n\
             erez:x:1000:1000:Erez:/home/erez:/bin/sh\n\
             dana:x:1001:1001:Dana:/home/dana:/bin/bash\n\
             greeter:x:999:999::/var/lib/greeter:/sbin/nologin\n\
             nobody:x:65534:65534::/:/usr/sbin/nologin\n",
        )
        .unwrap();
        for (who, book) in [("erez", "a.epub"), ("dana", "b.epub")] {
            let books = t.path(&format!("home/{who}/Books"));
            std::fs::create_dir_all(books.join("Series")).unwrap();
            std::fs::write(books.join(book), who).unwrap();
            std::fs::write(books.join("Series/c.epub"), who).unwrap();
            std::fs::create_dir_all(t.path(&format!("home/{who}/.local/share/koreink"))).unwrap();
            std::fs::write(t.path(&format!("home/{who}/notes.sdr")), "notes").unwrap();
        }
        for p in REMOVED {
            std::fs::create_dir_all(t.path(p)).unwrap();
            std::fs::write(t.path(p).join("something"), "x").unwrap();
        }
        std::fs::create_dir_all(t.path("usr/share/koreink")).unwrap();
        std::fs::write(t.path("usr/share/koreink/kept"), "system").unwrap();
        (d, t)
    }

    #[derive(Default)]
    struct FakeUsers(Vec<String>);

    impl Users for FakeUsers {
        fn remove(&mut self, user: &str) -> std::io::Result<()> {
            self.0.push(user.to_owned());
            Ok(())
        }
    }

    #[test]
    fn only_a_marked_folder_is_a_sandbox() {
        assert_eq!(Target::sandbox(Path::new("/")), None);
        assert_eq!(Target::sandbox(Path::new("relative")), None);
        assert_eq!(Target::sandbox(Path::new("/tmp/../")), None);
        let (d, t) = sandbox("mark");
        assert!(t.inside(&t.path("home/erez")));
        assert!(!t.inside(&d));
        assert!(!t.inside(Path::new("/home")));
        assert!(!t.inside(&t.path("home/../../etc")));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn people_are_ordinary_users() {
        let (d, t) = sandbox("people");
        let names: Vec<String> = people(&t).into_iter().map(|p| p.user).collect();
        assert_eq!(names, vec!["erez".to_owned(), "dana".to_owned()]);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn reset_keeping_books() {
        let (d, t) = sandbox("keep");
        ask(&t, Request { keep_books: true }).unwrap();
        let r = waiting(&t).unwrap();
        assert!(r.keep_books);
        let mut users = FakeUsers::default();
        run(&t, &plan(&t, r), &mut users).unwrap();
        assert_eq!(users.0, vec!["erez".to_owned(), "dana".to_owned()]);
        assert!(!t.path("home/erez").exists());
        assert!(!t.path("home/dana").exists());
        let kept = t.path(KEPT_BOOKS);
        assert!(kept.join("erez/a.epub").is_file());
        assert!(kept.join("dana/Series/c.epub").is_file());
        assert!(!kept.join("erez/notes.sdr").exists());
        for p in REMOVED {
            assert!(t.path(p).is_dir(), "{p} stays as a folder");
            assert_eq!(std::fs::read_dir(t.path(p)).unwrap().count(), 0, "{p}");
        }
        assert!(t.path("usr/share/koreink/kept").is_file());
        assert_eq!(waiting(&t), None);

        // The first person made afterwards gets them.
        std::fs::write(
            t.path("etc/passwd"),
            "noa:x:1000:1000:Noa:/home/noa:/bin/sh\n",
        )
        .unwrap();
        std::fs::create_dir_all(t.path("home/noa")).unwrap();
        let noa = people(&t).remove(0);
        assert!(give_kept_books(&t, &noa).unwrap());
        assert!(t.path("home/noa/Books/kept/erez/a.epub").is_file());
        assert!(!t.path(KEPT_BOOKS).exists());
        assert!(!give_kept_books(&t, &noa).unwrap());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn reset_without_books() {
        let (d, t) = sandbox("all");
        std::fs::create_dir_all(t.path(KEPT_BOOKS).join("old")).unwrap();
        ask(&t, Request { keep_books: false }).unwrap();
        let mut users = FakeUsers::default();
        run(&t, &plan(&t, waiting(&t).unwrap()), &mut users).unwrap();
        assert!(!t.path("home/erez").exists());
        assert_eq!(std::fs::read_dir(t.path(KEPT_BOOKS)).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_home_outside_the_target_is_left_alone() {
        let (d, t) = sandbox("outside");
        std::fs::write(
            t.path("etc/passwd"),
            "eve:x:1000:1000::/../../outside:/bin/sh\n",
        )
        .unwrap();
        assert_eq!(people(&t), Vec::new());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_damaged_request_keeps_no_books() {
        let (d, t) = sandbox("damaged");
        std::fs::create_dir_all(t.path("var/lib/koreink")).unwrap();
        std::fs::write(t.path(ASKED), "keep-books = maybe").unwrap();
        assert_eq!(waiting(&t), Some(Request { keep_books: false }));
        let _ = std::fs::remove_dir_all(d);
    }
}
