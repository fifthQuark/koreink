// SPDX-License-Identifier: MIT OR Apache-2.0
//! `koreink-backup`: the same backups as Settings > Backup, from a terminal or a script, as the
//! signed-in person (docs/24). Never run as root.
//!
//! ```text
//! koreink-backup make FOLDER [--no-books] [--name NAME] [--person NAME]
//! koreink-backup check FILE
//! koreink-backup restore FILE
//! ```
//!
//! Output is `key = value` lines for scripts, not text for people.

#![forbid(unsafe_code)]

use std::path::Path;
use std::process::ExitCode;

use koreink_backup::{Options, Part, Places, Progress, SignIn};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(places) = Places::from_env() else {
        eprintln!("error = no home folder"); // text-check: not for people
        return ExitCode::from(2);
    };
    let file = args.get(1).filter(|_| args.len() == 2).map(Path::new);
    match (args.first().map(String::as_str), file) {
        (Some("make"), _) => make(&places, args.get(1..).unwrap_or_default()),
        (Some("check"), Some(f)) => check(&places, f),
        (Some("restore"), Some(f)) => restore(&places, f),
        _ => {
            // text-check: not for people
            eprintln!(
                "usage = koreink-backup make FOLDER [--no-books] [--name NAME] [--person NAME] | check FILE | restore FILE"
            ); // text-check: not for people
            ExitCode::from(2)
        }
    }
}

fn make(places: &Places, args: &[String]) -> ExitCode {
    let mut folder = None;
    let mut options = Options::default();
    let mut name = String::from("koreink"); // text-check: not for people (a file name)
    let mut person = String::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--no-books" => options.books = false,
            "--name" => {
                if let Some(n) = it.next() {
                    name.clone_from(n);
                }
            }
            "--person" => {
                if let Some(n) = it.next() {
                    person.clone_from(n);
                }
            }
            other => folder = Some(other.to_owned()),
        }
    }
    let Some(folder) = folder else {
        eprintln!("error = no folder"); // text-check: not for people
        return ExitCode::from(2);
    };
    let plan = koreink_backup::plan(places);
    let to = koreink_backup::file_name(Path::new(&folder), &name);
    if person.is_empty() {
        person.clone_from(&name);
    }
    match koreink_backup::make(&plan, &options, places, &person, &to, &Progress::default()) {
        Ok(()) => {
            println!("file = {}", to.display()); // text-check: not for people
            print_sizes(&plan.sizes, options.books);
            print_sign_ins(&plan.sign_in_again);
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error = {e}"); // text-check: not for people
            ExitCode::FAILURE
        }
    }
}

fn check(places: &Places, file: &Path) -> ExitCode {
    match koreink_backup::check(file, places, &Progress::default()) {
        Ok(c) => {
            println!("person = {}", c.manifest.person); // text-check: not for people
            println!("made = {}", c.manifest.made); // text-check: not for people
            print_sizes(&c.sizes, true);
            println!("books_here = {}", c.books_here); // text-check: not for people
            println!("needs = {}", c.needs); // text-check: not for people
            print_sign_ins(&c.manifest.sign_in_again);
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error = {e}"); // text-check: not for people
            ExitCode::FAILURE
        }
    }
}

fn restore(places: &Places, file: &Path) -> ExitCode {
    match koreink_backup::restore(file, places, &Progress::default()) {
        Ok(r) => {
            print_sizes(&r.sizes, true);
            println!("same = {}", r.same); // text-check: not for people
            if let Some(k) = &r.kept {
                println!("kept = {}", k.display()); // text-check: not for people
            }
            print_sign_ins(&r.sign_in_again);
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error = {e}"); // text-check: not for people
            ExitCode::FAILURE
        }
    }
}

fn print_sizes(sizes: &koreink_backup::Sizes, books: bool) {
    for p in Part::ALL {
        if p == Part::Books && !books {
            continue;
        }
        let (files, bytes) = sizes.of(p);
        println!("{p:?} = {files} files, {bytes} bytes"); // text-check: not for people
    }
}

fn print_sign_ins(list: &[SignIn]) {
    for s in list {
        println!("sign_in_again = {s:?}"); // text-check: not for people
    }
}
