// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Library tab's views (docs/19): books by title, by author, by series, and by when they were
//! opened. Sorting follows the person's language through `key`, which the shell gives (GLib's
//! collation keys); a book with a missing detail goes under a last group, never left out.

use std::collections::BTreeMap;

use crate::db::{Book, Status};

/// Words skipped at the start of a title when sorting, by the book's language.
fn articles(language: Option<&str>) -> &'static [&'static str] {
    let lang = language
        .unwrap_or("en")
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    match lang.as_str() {
        "en" | "" => &["the ", "a ", "an "],
        "fr" => &["le ", "la ", "les ", "l'", "l’", "un ", "une "],
        "de" => &["der ", "die ", "das ", "ein ", "eine "],
        "es" => &["el ", "la ", "los ", "las ", "un ", "una "],
        "it" => &[
            "il ", "lo ", "la ", "i ", "gli ", "le ", "l'", "l’", "un ", "una ",
        ],
        "nl" => &["de ", "het ", "een "],
        "pt" => &["o ", "a ", "os ", "as ", "um ", "uma "],
        _ => &[],
    }
}

/// The part of a title it sorts by: without a leading article such as The.
pub fn title_key(title: &str, language: Option<&str>) -> String {
    let t = title.trim();
    let lower = t.to_lowercase();
    for a in articles(language) {
        if lower.starts_with(a) && lower.len() > a.len() {
            // Same length in bytes for the ASCII articles and the two apostrophes.
            if let Some(rest) = t.get(a.len()..) {
                return rest.trim_start().to_owned();
            }
        }
    }
    t.to_owned()
}

/// One group in a view: an author, a series, or the last group for books without one.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    /// The author's sort name or the series name; `None` for the last group.
    pub name: Option<String>,
    /// The author's name as shown on books, for a series: its first book's authors.
    pub by: Option<String>,
    /// Its books, in order.
    pub books: Vec<Book>,
}

impl Group {
    /// How many of its books are Finished.
    pub fn read(&self) -> usize {
        self.books
            .iter()
            .filter(|b| b.status == Status::Finished)
            .count()
    }
}

/// All books by title, leading articles skipped.
pub fn by_title<K: Ord>(mut books: Vec<Book>, key: impl Fn(&str) -> K) -> Vec<Book> {
    books.sort_by_cached_key(|b| {
        (
            key(&title_key(&b.title, b.language.as_deref())),
            b.title.clone(),
            b.fingerprint.clone(),
        )
    });
    books
}

/// Last opened first, then books never opened, newest first.
pub fn by_opened(mut books: Vec<Book>) -> Vec<Book> {
    books.sort_by(|a, b| {
        b.opened
            .is_some()
            .cmp(&a.opened.is_some())
            .then(b.opened.cmp(&a.opened))
            .then(b.added.cmp(&a.added))
            .then(a.title.cmp(&b.title))
    });
    books
}

/// Authors by sort name, each with their books by title. A book with two authors is under both.
/// Books with no author are in the last group.
pub fn by_author<K: Ord + Clone>(books: Vec<Book>, key: impl Fn(&str) -> K) -> Vec<Group> {
    let mut groups: BTreeMap<(K, String), Vec<Book>> = BTreeMap::new();
    let mut none = Vec::new();
    for b in books {
        if b.author_sort.is_empty() {
            none.push(b);
            continue;
        }
        for sort in &b.author_sort {
            groups
                .entry((key(sort), sort.clone()))
                .or_default()
                .push(b.clone());
        }
    }
    let mut out: Vec<Group> = groups
        .into_iter()
        .map(|((_, name), books)| Group {
            name: Some(name),
            by: None,
            books: by_title(books, &key),
        })
        .collect();
    if !none.is_empty() {
        out.push(Group {
            name: None,
            by: None,
            books: by_title(none, &key),
        });
    }
    out
}

/// Series by name, each with its books by number (1, 1.5, 2, 10), unnumbered ones last by title.
/// Books in no series are in the last group.
pub fn by_series<K: Ord + Clone>(books: Vec<Book>, key: impl Fn(&str) -> K) -> Vec<Group> {
    let mut groups: BTreeMap<(K, String), Vec<Book>> = BTreeMap::new();
    let mut none = Vec::new();
    for b in books {
        match b.series.clone() {
            Some((name, _)) => groups.entry((key(&name), name)).or_default().push(b),
            None => none.push(b),
        }
    }
    let mut out: Vec<Group> = groups
        .into_iter()
        .map(|((_, name), books)| {
            let mut books = by_title(books, &key);
            books.sort_by(|a, b| {
                let n = |x: &Book| x.series.as_ref().and_then(|s| s.1);
                match (n(a), n(b)) {
                    (Some(x), Some(y)) => x.total_cmp(&y),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => std::cmp::Ordering::Equal,
                }
            });
            let by = books
                .first()
                .map(|b| b.authors.join(", "))
                .filter(|a| !a.is_empty());
            Group {
                name: Some(name),
                by,
                books,
            }
        })
        .collect();
    if !none.is_empty() {
        out.push(Group {
            name: None,
            by: None,
            books: by_title(none, &key),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn book(title: &str, authors: &[&str], series: Option<(&str, Option<f64>)>) -> Book {
        Book {
            fingerprint: title.to_owned(),
            path: PathBuf::from(title),
            format: "epub".to_owned(),
            title: title.to_owned(),
            authors: authors.iter().map(|a| (*a).to_owned()).collect(),
            author_sort: authors.iter().map(|a| crate::default_sort(a)).collect(),
            series: series.map(|(s, n)| (s.to_owned(), n)),
            cover: None,
            status: Status::NotStarted,
            opened: None,
            added: 0,
            size: 0,
            language: None,
            year: None,
        }
    }

    fn titles(books: &[Book]) -> Vec<&str> {
        books.iter().map(|b| b.title.as_str()).collect()
    }

    fn key(s: &str) -> String {
        s.to_lowercase()
    }

    #[test]
    fn titles_skip_articles() {
        let books = vec![
            book("The Harbor Clock", &[], None),
            book("Field Notes", &[], None),
            book("A Map", &[], None),
            book("an", &[], None),
        ];
        assert_eq!(
            titles(&by_title(books, key)),
            vec!["an", "Field Notes", "The Harbor Clock", "A Map"]
        );
        assert_eq!(title_key("Les Misérables", Some("fr")), "Misérables");
        assert_eq!(title_key("L’Étranger", Some("fr-FR")), "Étranger");
        assert_eq!(title_key("The End", Some("ja")), "The End");
    }

    #[test]
    fn authors_include_both_and_no_author_last() {
        let books = vec![
            book("One", &["Ines Calloway"], None),
            book("Two", &["Adela Marlowe", "Ines Calloway"], None),
            book("Three", &[], None),
        ];
        let g = by_author(books, key);
        let summary: Vec<(Option<&str>, Vec<&str>)> = g
            .iter()
            .map(|g| (g.name.as_deref(), titles(&g.books)))
            .collect();
        assert_eq!(
            summary,
            vec![
                (Some("Calloway, Ines"), vec!["One", "Two"]),
                (Some("Marlowe, Adela"), vec!["Two"]),
                (None, vec!["Three"]),
            ]
        );
    }

    #[test]
    fn series_in_number_order() {
        let mut finished = book("B", &["Ines Calloway"], Some(("Tidewater", Some(1.5))));
        finished.status = Status::Finished;
        let books = vec![
            book("D", &[], Some(("Tidewater", Some(10.0)))),
            finished,
            book("A", &["Ines Calloway"], Some(("Tidewater", Some(1.0)))),
            book("C", &[], Some(("Tidewater", Some(2.0)))),
            book("E", &[], Some(("Tidewater", None))),
            book("Lone", &[], None),
            book("X", &[], Some(("Harbor Tales", Some(1.0)))),
        ];
        let g = by_series(books, key);
        assert_eq!(
            g.iter().map(|g| g.name.as_deref()).collect::<Vec<_>>(),
            vec![Some("Harbor Tales"), Some("Tidewater"), None]
        );
        assert_eq!(titles(&g[1].books), vec!["A", "B", "C", "D", "E"]);
        assert_eq!(g[1].read(), 1);
        assert_eq!(g[1].by.as_deref(), Some("Ines Calloway"));
        assert_eq!(titles(&g[2].books), vec!["Lone"]);
    }

    #[test]
    fn opened_first_then_newest() {
        let mut a = book("A", &[], None);
        a.opened = Some(5);
        let mut b = book("B", &[], None);
        b.opened = Some(9);
        let mut c = book("C", &[], None);
        c.added = 3;
        let d = book("D", &[], None);
        assert_eq!(
            titles(&by_opened(vec![d, a, c, b])),
            vec!["B", "A", "C", "D"]
        );
    }
}
