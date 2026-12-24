// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Library tab's Sort and filter (docs/19, `LibrarySort.png`): how book lists are sorted,
//! in which order, covers or a list, and which status, format or language is shown. Kept in the
//! library database, so each user has their own.

use koreink_library::{Book, Library, Status, by_opened, by_title, title_key};

/// What book lists are sorted by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    /// Title, leading articles skipped.
    #[default]
    Title,
    /// First author's last name, then title.
    Author,
    /// Series name, then book number; books in no series last.
    Series,
    /// Last opened first.
    Opened,
    /// Newest first.
    Added,
    /// Newest first; books with no year last.
    Year,
}

/// Every sort, in the page's order.
pub const SORTS: [Sort; 6] = [
    Sort::Title,
    Sort::Author,
    Sort::Series,
    Sort::Opened,
    Sort::Added,
    Sort::Year,
];

impl Sort {
    fn key(self) -> &'static str {
        match self {
            Sort::Title => "title",
            Sort::Author => "author",
            Sort::Series => "series",
            Sort::Opened => "opened",
            Sort::Added => "added",
            Sort::Year => "year",
        }
    }

    fn from_key(k: &str) -> Sort {
        SORTS.into_iter().find(|s| s.key() == k).unwrap_or_default()
    }

    /// True for sorts by a date or year, whose order reads Newest first and Oldest first.
    pub fn by_time(self) -> bool {
        matches!(self, Sort::Opened | Sort::Added | Sort::Year)
    }
}

/// Which status is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Only {
    /// Books with this status.
    Status(Status),
    /// Books removed from the device, kept for 30 days.
    Removed,
}

/// Sort and filter, as the person left it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Prefs {
    /// What lists are sorted by.
    pub sort: Sort,
    /// The other way round.
    pub reversed: bool,
    /// A list instead of covers.
    pub list: bool,
    /// Only one status.
    pub status: Option<Only>,
    /// Only one format, such as `epub`.
    pub format: Option<String>,
    /// Only one language, such as `en`.
    pub language: Option<String>,
}

const STATUS_KEYS: [(Status, &str); 5] = [
    (Status::NotStarted, "not-started"),
    (Status::Reading, "reading"),
    (Status::Paused, "paused"),
    (Status::Finished, "finished"),
    (Status::DidNotFinish, "did-not-finish"),
];

impl Prefs {
    /// Read them from the library; anything missing or unknown is the default.
    pub fn load(lib: &Library) -> Prefs {
        let get = |k: &str| lib.pref(k).ok().flatten();
        Prefs {
            sort: get("library.sort")
                .map(|s| Sort::from_key(&s))
                .unwrap_or_default(),
            reversed: get("library.order").as_deref() == Some("reversed"),
            list: get("library.look").as_deref() == Some("list"),
            status: get("library.status").and_then(|s| {
                if s == "removed" {
                    Some(Only::Removed)
                } else {
                    STATUS_KEYS
                        .iter()
                        .find(|(_, k)| *k == s)
                        .map(|(st, _)| Only::Status(*st))
                }
            }),
            format: get("library.format"),
            language: get("library.language"),
        }
    }

    /// Keep them in the library.
    pub fn save(&self, lib: &mut Library) -> Result<(), koreink_library::LibraryError> {
        lib.set_pref("library.sort", Some(self.sort.key()))?;
        lib.set_pref("library.order", self.reversed.then_some("reversed"))?;
        lib.set_pref("library.look", self.list.then_some("list"))?;
        let status = self.status.map(|s| match s {
            Only::Removed => "removed",
            Only::Status(st) => STATUS_KEYS
                .iter()
                .find(|(x, _)| *x == st)
                .map_or("reading", |(_, k)| k),
        });
        lib.set_pref("library.status", status)?;
        lib.set_pref("library.format", self.format.as_deref())?;
        lib.set_pref("library.language", self.language.as_deref())?;
        Ok(())
    }

    /// True while something is left out.
    pub fn filtering(&self) -> bool {
        self.status.is_some() || self.format.is_some() || self.language.is_some()
    }

    /// The books that pass the filters. The Removed status is handled by the page, not here.
    pub fn filter(&self, books: Vec<Book>) -> Vec<Book> {
        books
            .into_iter()
            .filter(|b| match self.status {
                Some(Only::Status(s)) => b.status == s,
                _ => true,
            })
            .filter(|b| self.format.as_deref().is_none_or(|f| b.format == f))
            .filter(|b| {
                self.language
                    .as_deref()
                    .is_none_or(|l| b.language.as_deref() == Some(l))
            })
            .collect()
    }

    /// Books sorted as chosen.
    pub fn sort<K: Ord + Clone>(&self, books: Vec<Book>, key: impl Fn(&str) -> K) -> Vec<Book> {
        let mut books = match self.sort {
            Sort::Title => by_title(books, &key),
            Sort::Opened => by_opened(books),
            Sort::Added => {
                let mut b = by_title(books, &key);
                b.sort_by_key(|x| std::cmp::Reverse(x.added));
                b
            }
            Sort::Year => {
                let mut b = by_title(books, &key);
                // Newest first; no year last.
                b.sort_by(|x, y| match (x.year, y.year) {
                    (Some(a), Some(c)) => c.cmp(&a),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => std::cmp::Ordering::Equal,
                });
                b
            }
            Sort::Author => {
                let mut b = by_title(books, &key);
                b.sort_by_cached_key(|x| {
                    (
                        x.author_sort.is_empty(),
                        x.author_sort.first().map(|a| key(a)),
                    )
                });
                b
            }
            Sort::Series => {
                let mut b = by_title(books, &key);
                b.sort_by(|x, y| {
                    let name = |b: &Book| b.series.as_ref().map(|s| key(&s.0));
                    let num = |b: &Book| b.series.as_ref().and_then(|s| s.1);
                    x.series
                        .is_none()
                        .cmp(&y.series.is_none())
                        .then_with(|| name(x).cmp(&name(y)))
                        .then_with(|| match (num(x), num(y)) {
                            (Some(a), Some(c)) => a.total_cmp(&c),
                            (Some(_), None) => std::cmp::Ordering::Less,
                            (None, Some(_)) => std::cmp::Ordering::Greater,
                            (None, None) => std::cmp::Ordering::Equal,
                        })
                });
                b
            }
        };
        if self.reversed {
            books.reverse();
        }
        books
    }
}

/// The formats and languages present, for the Show only pages, sorted.
pub fn present(books: &[Book]) -> (Vec<String>, Vec<String>) {
    let mut formats: Vec<String> = books
        .iter()
        .map(|b| b.format.clone())
        .filter(|f| !f.is_empty())
        .collect();
    formats.sort();
    formats.dedup();
    let mut langs: Vec<String> = books.iter().filter_map(|b| b.language.clone()).collect();
    langs.sort();
    langs.dedup();
    (formats, langs)
}

/// For tests and the title sort: the part of a title it sorts by.
pub fn sort_title(book: &Book) -> String {
    title_key(&book.title, book.language.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn book(title: &str, author: Option<&str>, year: Option<i32>, added: i64) -> Book {
        Book {
            fingerprint: title.to_owned(),
            path: PathBuf::from(title),
            format: if title.starts_with('P') {
                "pdf"
            } else {
                "epub"
            }
            .to_owned(),
            title: title.to_owned(),
            authors: author.map(|a| vec![a.to_owned()]).unwrap_or_default(),
            author_sort: author
                .map(|a| vec![koreink_library::default_sort(a)])
                .unwrap_or_default(),
            series: None,
            cover: None,
            status: Status::NotStarted,
            opened: None,
            added,
            size: 0,
            language: Some("en".to_owned()),
            year,
        }
    }

    fn titles(b: &[Book]) -> Vec<&str> {
        b.iter().map(|b| b.title.as_str()).collect()
    }

    fn books() -> Vec<Book> {
        vec![
            book("The Harbor Clock", Some("Adela Marlowe"), Some(2019), 3),
            book("Field Notes", Some("Ines Calloway"), None, 1),
            book("Paper Birds", None, Some(2021), 2),
        ]
    }

    #[test]
    fn sorts_and_reverses() {
        let k = |s: &str| s.to_lowercase();
        let mut p = Prefs::default();
        assert_eq!(
            titles(&p.sort(books(), k)),
            vec!["Field Notes", "The Harbor Clock", "Paper Birds"]
        );
        p.reversed = true;
        assert_eq!(
            titles(&p.sort(books(), k)),
            vec!["Paper Birds", "The Harbor Clock", "Field Notes"]
        );
        p.reversed = false;
        p.sort = Sort::Author;
        assert_eq!(
            titles(&p.sort(books(), k)),
            vec!["Field Notes", "The Harbor Clock", "Paper Birds"]
        );
        p.sort = Sort::Year;
        assert_eq!(
            titles(&p.sort(books(), k)),
            vec!["Paper Birds", "The Harbor Clock", "Field Notes"]
        );
        p.sort = Sort::Added;
        assert_eq!(
            titles(&p.sort(books(), k)),
            vec!["The Harbor Clock", "Paper Birds", "Field Notes"]
        );
        assert_eq!(sort_title(&books()[0]), "Harbor Clock");
    }

    #[test]
    fn filters_and_lists_what_is_there() {
        let mut p = Prefs {
            format: Some("pdf".to_owned()),
            ..Prefs::default()
        };
        assert!(p.filtering());
        assert_eq!(titles(&p.filter(books())), vec!["Paper Birds"]);
        p.format = None;
        p.status = Some(Only::Status(Status::Reading));
        assert!(p.filter(books()).is_empty());
        assert_eq!(
            present(&books()),
            (
                vec!["epub".to_owned(), "pdf".to_owned()],
                vec!["en".to_owned()]
            )
        );
    }

    #[test]
    fn kept_in_the_library() -> Result<(), koreink_library::LibraryError> {
        let dir = std::env::temp_dir().join(format!("koreink-prefs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lib = Library::open(&dir.join("l.db"), &dir.join("c"))?;
        assert_eq!(Prefs::load(&lib), Prefs::default());
        let p = Prefs {
            sort: Sort::Year,
            reversed: true,
            list: true,
            status: Some(Only::Removed),
            format: Some("epub".to_owned()),
            language: Some("ja".to_owned()),
        };
        p.save(&mut lib)?;
        assert_eq!(Prefs::load(&lib), p);
        let p = Prefs {
            status: Some(Only::Status(Status::DidNotFinish)),
            ..Prefs::default()
        };
        p.save(&mut lib)?;
        assert_eq!(Prefs::load(&lib), p);
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
