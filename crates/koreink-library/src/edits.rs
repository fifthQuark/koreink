// SPDX-License-Identifier: MIT OR Apache-2.0
//! Edited book details (docs/19, `EditBook.png`): the person's own title, author, series and so
//! on, kept in the library database beside the book's own, for this user only. The book file is
//! never changed. An edit wins over new values from a rescan, a new copy of the file or a catalog,
//! and only the fields the person changed are kept as edits, so **Use the book's own** always
//! works, for one field or for all.
//!
//! Every page reads books through `shown_books`, a view with the edits over the book's own
//! details, so a changed title shows everywhere at once.

use std::collections::BTreeSet;

use rusqlite::{OptionalExtension, params};

use crate::db::{Book, Library, LibraryError, MAX_COVER, default_sort, picture_ext, select_books};

/// The view every query reads books from: the book's own details with the edits over them. A
/// temporary view, made each time the database is opened, so an older Kore Ink that opens the
/// same database finds nothing it does not know.
pub(crate) const SHOWN_BOOKS: &str = "
CREATE TEMP VIEW IF NOT EXISTS shown_books AS
SELECT b.id, b.fingerprint, b.path, b.size, b.modified, b.format,
    COALESCE((SELECT value FROM edits e WHERE e.fingerprint = b.fingerprint AND e.field = 'title'), b.title) AS title,
    COALESCE((SELECT value FROM edits e WHERE e.fingerprint = b.fingerprint AND e.field = 'authors'), b.authors) AS authors,
    COALESCE((SELECT value FROM edits e WHERE e.fingerprint = b.fingerprint AND e.field = 'author_sort'), b.author_sort) AS author_sort,
    CASE WHEN EXISTS (SELECT 1 FROM edits e WHERE e.fingerprint = b.fingerprint AND e.field = 'series')
        THEN NULLIF((SELECT value FROM edits e WHERE e.fingerprint = b.fingerprint AND e.field = 'series'), '')
        ELSE b.series END AS series,
    CASE WHEN EXISTS (SELECT 1 FROM edits e WHERE e.fingerprint = b.fingerprint AND e.field = 'series_number')
        THEN CAST(NULLIF((SELECT value FROM edits e WHERE e.fingerprint = b.fingerprint AND e.field = 'series_number'), '') AS REAL)
        ELSE b.series_number END AS series_number,
    CASE WHEN EXISTS (SELECT 1 FROM edits e WHERE e.fingerprint = b.fingerprint AND e.field = 'language')
        THEN NULLIF((SELECT value FROM edits e WHERE e.fingerprint = b.fingerprint AND e.field = 'language'), '')
        ELSE b.language END AS language,
    CASE WHEN EXISTS (SELECT 1 FROM edits e WHERE e.fingerprint = b.fingerprint AND e.field = 'year')
        THEN CAST(NULLIF((SELECT value FROM edits e WHERE e.fingerprint = b.fingerprint AND e.field = 'year'), '') AS INTEGER)
        ELSE b.year END AS year,
    COALESCE((SELECT value FROM edits e WHERE e.fingerprint = b.fingerprint AND e.field = 'cover'), b.cover) AS cover,
    b.status, b.added, b.opened, b.present
FROM books b;
"; // text-check: not for people (SQL)

/// A detail that can be edited.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Field {
    /// The title.
    Title,
    /// The authors, one to a line.
    Authors,
    /// How each author sorts, one to a line, in the order of the authors.
    AuthorSort,
    /// The series; empty for none.
    Series,
    /// The book's number in its series, such as 1.5; empty for none.
    Number,
    /// The language code, such as `he`; empty for none.
    Language,
    /// The year published; empty for none.
    Year,
    /// The cover: set with [`Library::set_cover`].
    Cover,
}

impl Field {
    /// Every field, in the order of the Edit details page.
    pub const ALL: [Field; 8] = [
        Field::Cover,
        Field::Title,
        Field::Authors,
        Field::AuthorSort,
        Field::Series,
        Field::Number,
        Field::Language,
        Field::Year,
    ];

    /// Its name in the database.
    fn key(self) -> &'static str {
        match self {
            Field::Title => "title",
            Field::Authors => "authors",
            Field::AuthorSort => "author_sort",
            Field::Series => "series",
            Field::Number => "series_number",
            Field::Language => "language",
            Field::Year => "year",
            Field::Cover => "cover",
        } // text-check: not for people (database names)
    }

    fn from_key(k: &str) -> Option<Field> {
        Field::ALL.into_iter().find(|f| f.key() == k)
    }
}

/// Why an edit was not kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError {
    /// The title cannot be empty.
    NoTitle,
    /// The book number is not a number.
    NotANumber,
    /// The year is not a whole number from 1 to 9999.
    NotAYear,
    /// A language code has letters, digits and hyphens only.
    NotALanguage,
    /// The picture is not a PNG, JPEG, GIF or WebP, or is larger than 8 MB.
    NotAPicture,
}

/// A number as the page shows it and the database keeps it: 2, 1.5.
fn number_text(n: f64) -> String {
    format!("{n}") // text-check: not for people (a number)
}

/// The value of `field` on `book`, as text, the way an edit keeps it.
pub fn field_text(book: &Book, field: Field) -> String {
    match field {
        Field::Title => book.title.clone(),
        Field::Authors => book.authors.join("\n"),
        Field::AuthorSort => book.author_sort.join("\n"),
        Field::Series => book
            .series
            .as_ref()
            .map(|(s, _)| s.clone())
            .unwrap_or_default(),
        Field::Number => book
            .series
            .as_ref()
            .and_then(|(_, n)| *n)
            .map(number_text)
            .unwrap_or_default(),
        Field::Language => book.language.clone().unwrap_or_default(),
        Field::Year => book.year.map(|y| y.to_string()).unwrap_or_default(),
        Field::Cover => book
            .cover
            .as_ref()
            .and_then(|c| c.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
    }
}

/// `value` cleaned for `field`: spaces trimmed, empty lines dropped, numbers written one way.
fn clean(field: Field, value: &str) -> Result<String, EditError> {
    let lines = |v: &str| {
        v.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    };
    let v = value.trim();
    match field {
        Field::Title => {
            let t = v.split_whitespace().collect::<Vec<_>>().join(" ");
            if t.is_empty() {
                Err(EditError::NoTitle)
            } else {
                Ok(t)
            }
        }
        Field::Authors | Field::AuthorSort => Ok(lines(v)),
        Field::Series => Ok(v.split_whitespace().collect::<Vec<_>>().join(" ")),
        Field::Number => {
            if v.is_empty() {
                return Ok(String::new());
            }
            // People write 1,5 as often as 1.5.
            v.replace(',', ".")
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite() && *n >= 0.0)
                .map(number_text)
                .ok_or(EditError::NotANumber)
        }
        Field::Year => {
            if v.is_empty() {
                return Ok(String::new());
            }
            v.parse::<i32>()
                .ok()
                .filter(|y| (1..=9999).contains(y))
                .map(|y| y.to_string())
                .ok_or(EditError::NotAYear)
        }
        Field::Language => {
            if v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                Ok(v.to_owned())
            } else {
                Err(EditError::NotALanguage)
            }
        }
        Field::Cover => Ok(v.to_owned()),
    }
}

/// Edits for one book or several, checked before anything is kept.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Edits {
    values: Vec<(Field, String)>,
}

impl Edits {
    /// No edits yet.
    pub fn new() -> Edits {
        Edits::default()
    }

    /// Set `field` to `value`. A value the same as the book's own takes the edit away.
    pub fn set(&mut self, field: Field, value: &str) -> &mut Edits {
        self.values.retain(|(f, _)| *f != field);
        self.values.push((field, value.to_owned()));
        self
    }

    /// The fields set, in order.
    pub fn fields(&self) -> impl Iterator<Item = Field> + '_ {
        self.values.iter().map(|(f, _)| *f)
    }

    /// Check every value; the first that cannot be kept says why.
    pub fn check(&self) -> Result<(), EditError> {
        for (f, v) in &self.values {
            clean(*f, v)?;
        }
        Ok(())
    }
}

impl Library {
    /// The book with this fingerprint, with its own details and none of the edits.
    pub fn original(&self, fingerprint: &str) -> Result<Option<Book>, LibraryError> {
        let sql = concat!(
            "SELECT fingerprint, path, format, title, authors, series, series_number, cover, status, opened, author_sort, added, size, language, year FROM books ",
            "WHERE fingerprint = ?1"
        );
        Ok(self.query(sql, [fingerprint])?.into_iter().next())
    }

    /// The fields edited on this book.
    pub fn edited(&self, fingerprint: &str) -> Result<BTreeSet<Field>, LibraryError> {
        let mut st = self
            .db
            .prepare("SELECT field FROM edits WHERE fingerprint = ?1")?;
        let rows = st.query_map([fingerprint], |r| r.get::<_, String>(0))?;
        let mut out = BTreeSet::new();
        for k in rows {
            if let Some(f) = Field::from_key(&k?) {
                out.insert(f);
            }
        }
        Ok(out)
    }

    /// Every book with an edit, and its edited fields.
    pub fn all_edited(
        &self,
    ) -> Result<std::collections::HashMap<String, BTreeSet<Field>>, LibraryError> {
        let mut st = self.db.prepare("SELECT fingerprint, field FROM edits")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut out: std::collections::HashMap<String, BTreeSet<Field>> =
            std::collections::HashMap::new();
        for row in rows {
            let (fp, k) = row?;
            if let Some(f) = Field::from_key(&k) {
                out.entry(fp).or_default().insert(f);
            }
        }
        Ok(out)
    }

    /// Keep `edits` for every book in `fingerprints`. A value the same as a book's own takes the
    /// edit away for that book, so only what the person changed is protected. When the authors
    /// change and how they sort does not, they sort the usual way ("Marlowe, Adela"). Nothing is
    /// kept when a value cannot be: the answer says which.
    pub fn edit(
        &mut self,
        fingerprints: &[String],
        edits: &Edits,
    ) -> Result<Result<(), EditError>, LibraryError> {
        let mut cleaned = Vec::new();
        for (f, v) in &edits.values {
            match clean(*f, v) {
                Ok(v) => cleaned.push((*f, v)),
                Err(e) => return Ok(Err(e)),
            }
        }
        let sort_too = cleaned.iter().any(|(f, _)| *f == Field::Authors)
            && !cleaned.iter().any(|(f, _)| *f == Field::AuthorSort);
        let mut originals = Vec::new();
        for fp in fingerprints {
            if let Some(b) = self.original(fp)? {
                originals.push(b);
            }
        }
        let tx = self
            .db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        for own in &originals {
            let mut these = cleaned.clone();
            if sort_too
                && let Some((_, authors)) = cleaned.iter().find(|(f, _)| *f == Field::Authors)
            {
                // How they sorted in the book, when the names are the book's own.
                let sort = if *authors == field_text(own, Field::Authors) {
                    field_text(own, Field::AuthorSort)
                } else {
                    authors
                        .lines()
                        .map(default_sort)
                        .collect::<Vec<_>>()
                        .join("\n")
                };
                these.push((Field::AuthorSort, sort));
            }
            for (field, value) in these {
                if field == Field::Cover {
                    continue; // Only through set_cover, which keeps the picture.
                }
                if value == field_text(own, field) {
                    tx.execute(
                        "DELETE FROM edits WHERE fingerprint = ?1 AND field = ?2",
                        params![own.fingerprint, field.key()],
                    )?;
                } else {
                    tx.execute(
                        "INSERT INTO edits (fingerprint, field, value) VALUES (?1, ?2, ?3)
                         ON CONFLICT (fingerprint, field) DO UPDATE SET value = excluded.value",
                        params![own.fingerprint, field.key(), value],
                    )?;
                }
            }
        }
        tx.commit()?;
        Ok(Ok(()))
    }

    /// Give a book the cover `bytes`, such as a picture from the device. The book's own cover is
    /// kept for Use the book's own.
    pub fn set_cover(
        &mut self,
        fingerprint: &str,
        bytes: &[u8],
    ) -> Result<Result<(), EditError>, LibraryError> {
        let Some(ext) = picture_ext(bytes).filter(|_| bytes.len() <= MAX_COVER) else {
            return Ok(Err(EditError::NotAPicture));
        };
        if fingerprint.contains(['/', '.']) || self.original(fingerprint)?.is_none() {
            return Ok(Ok(()));
        }
        // A new name each time, so a page that still shows the old picture is not confused.
        let name = format!("{fingerprint}-edit-{}.{ext}", crate::db::now()); // text-check: not for people (file name)
        std::fs::create_dir_all(&self.covers)?;
        let tmp = self.covers.join(format!(".{name}.tmp")); // text-check: not for people
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, self.covers.join(&name))?;
        let old = self.edit_value(fingerprint, Field::Cover)?;
        self.db.execute(
            "INSERT INTO edits (fingerprint, field, value) VALUES (?1, 'cover', ?2)
             ON CONFLICT (fingerprint, field) DO UPDATE SET value = excluded.value",
            params![fingerprint, name],
        )?;
        if let Some(old) = old.filter(|o| *o != name) {
            let _ = std::fs::remove_file(self.covers.join(old));
        }
        Ok(Ok(()))
    }

    fn edit_value(&self, fingerprint: &str, field: Field) -> Result<Option<String>, LibraryError> {
        Ok(self
            .db
            .query_row(
                "SELECT value FROM edits WHERE fingerprint = ?1 AND field = ?2",
                params![fingerprint, field.key()],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Use the book's own value for `field`, or for every field when `None`.
    pub fn use_own(&mut self, fingerprint: &str, field: Option<Field>) -> Result<(), LibraryError> {
        let fields: Vec<Field> = match field {
            Some(f) => vec![f],
            None => Field::ALL.to_vec(),
        };
        for f in fields {
            if f == Field::Cover
                && let Some(old) = self.edit_value(fingerprint, f)?
                && !old.contains('/')
            {
                let _ = std::fs::remove_file(self.covers.join(old));
            }
            self.db.execute(
                "DELETE FROM edits WHERE fingerprint = ?1 AND field = ?2",
                params![fingerprint, f.key()],
            )?;
        }
        Ok(())
    }

    /// Rename a series for every book in it. Returns how many books changed.
    pub fn rename_series(
        &mut self,
        from: &str,
        to: &str,
    ) -> Result<Result<usize, EditError>, LibraryError> {
        let books: Vec<String> = self
            .query(select_books!("WHERE series = ?1"), [from])?
            .into_iter()
            .map(|b| b.fingerprint)
            .collect();
        let mut e = Edits::new();
        e.set(Field::Series, to);
        Ok(self.edit(&books, &e)?.map(|()| books.len()))
    }

    /// The names already used for `field` on books on the device, by how often, for suggesting
    /// while typing: series names, or authors one at a time.
    pub fn names(&self, field: Field) -> Result<Vec<String>, LibraryError> {
        let mut count: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for b in self.query(select_books!("WHERE present = 1"), [])? {
            match field {
                Field::Series => {
                    if let Some((s, _)) = b.series {
                        *count.entry(s).or_default() += 1;
                    }
                }
                Field::Authors => {
                    for a in b.authors {
                        *count.entry(a).or_default() += 1;
                    }
                }
                _ => {}
            }
        }
        let mut names: Vec<(String, usize)> = count.into_iter().collect();
        names.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        Ok(names.into_iter().map(|(n, _)| n).collect())
    }
}

/// The names in `names` that start with what was typed, or have a word that does, ignoring case,
/// at most `limit` of them, leaving out one exactly as typed.
pub fn suggest(names: &[String], typed: &str, limit: usize) -> Vec<String> {
    let typed = typed.trim().to_lowercase();
    if typed.is_empty() {
        return Vec::new();
    }
    names
        .iter()
        .filter(|n| {
            let low = n.to_lowercase();
            low != typed
                && (low.starts_with(&typed)
                    || low.split_whitespace().any(|w| w.starts_with(&typed)))
        })
        .take(limit)
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Status;
    use std::path::PathBuf;

    struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn temp(name: &str) -> Temp {
        let p = std::env::temp_dir().join(format!("koreink-edits-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        let _ = std::fs::create_dir_all(&p);
        Temp(p)
    }

    fn one(lib: &Library) -> Result<Book, LibraryError> {
        Ok(lib
            .all()?
            .into_iter()
            .next()
            .unwrap_or_else(|| unreachable!("one book")))
    }

    #[test]
    fn an_edit_shows_everywhere_and_survives_a_rescan_and_a_move() -> Result<(), LibraryError> {
        let t = temp("shows");
        let books = t.0.join("Books");
        std::fs::create_dir_all(&books)?;
        std::fs::write(books.join("low tide.txt"), b"the sea went out")?;
        let before = std::fs::read(books.join("low tide.txt"))?;
        let mut lib = Library::open(&t.0.join("library.db"), &t.0.join("covers"))?;
        lib.scan(std::slice::from_ref(&books))?;
        let b = one(&lib)?;
        let fp = b.fingerprint.clone();
        let mut e = Edits::new();
        e.set(Field::Title, "  Low   Tide ")
            .set(Field::Authors, "Ines Calloway")
            .set(Field::Series, "Tidewater")
            .set(Field::Number, "1,5")
            .set(Field::Language, "en")
            .set(Field::Year, "2019");
        assert_eq!(lib.edit(std::slice::from_ref(&fp), &e)?, Ok(()));
        let b = one(&lib)?;
        assert_eq!(b.title, "Low Tide");
        assert_eq!(b.authors, vec!["Ines Calloway".to_owned()]);
        assert_eq!(b.author_sort, vec!["Calloway, Ines".to_owned()]);
        assert_eq!(b.series, Some(("Tidewater".to_owned(), Some(1.5))));
        assert_eq!(b.language.as_deref(), Some("en"));
        assert_eq!(b.year, Some(2019));
        // Every way of reading books shows the edit.
        assert_eq!(lib.book(&fp)?.map(|b| b.title), Some("Low Tide".to_owned()));
        assert_eq!(lib.recent(5, None)?[0].title, "Low Tide");
        lib.set_status(&fp, Status::Reading)?;
        lib.opened(&fp, 10)?;
        assert_eq!(lib.current()?.map(|b| b.title), Some("Low Tide".to_owned()));
        // The file is the same, byte for byte.
        assert_eq!(std::fs::read(books.join("low tide.txt"))?, before);
        // A rescan and a rename keep the edit.
        std::fs::create_dir_all(books.join("moved"))?;
        std::fs::rename(books.join("low tide.txt"), books.join("moved/renamed.txt"))?;
        lib.scan(std::slice::from_ref(&books))?;
        assert_eq!(one(&lib)?.title, "Low Tide");
        // The book's own is kept beside it.
        assert_eq!(
            lib.original(&fp)?.map(|b| b.title),
            Some("low tide".to_owned())
        );
        assert_eq!(
            lib.edited(&fp)?,
            [
                Field::Title,
                Field::Authors,
                Field::AuthorSort,
                Field::Series,
                Field::Number,
                Field::Language,
                Field::Year
            ]
            .into_iter()
            .collect()
        );
        // Removing it and the same book coming back keeps the edit.
        let store = t.0.join("removed");
        lib.remove(&fp, &store)?;
        lib.delete_removed(&fp, false)?;
        std::fs::write(books.join("again.txt"), b"the sea went out")?;
        lib.scan(std::slice::from_ref(&books))?;
        assert_eq!(one(&lib)?.title, "Low Tide");
        Ok(())
    }

    #[test]
    fn the_books_own_comes_back_for_one_field_or_all() -> Result<(), LibraryError> {
        let t = temp("own");
        let books = t.0.join("Books");
        std::fs::create_dir_all(&books)?;
        std::fs::write(books.join("salt road.txt"), b"salt")?;
        let mut lib = Library::open(&t.0.join("library.db"), &t.0.join("covers"))?;
        lib.scan(std::slice::from_ref(&books))?;
        let fp = one(&lib)?.fingerprint;
        let mut e = Edits::new();
        e.set(Field::Title, "The Salt Road")
            .set(Field::Year, "1999");
        assert_eq!(lib.edit(std::slice::from_ref(&fp), &e)?, Ok(()));
        let png = b"\x89PNG\r\n\x1a\nrest";
        assert_eq!(lib.set_cover(&fp, png)?, Ok(()));
        let cover = one(&lib)?.cover.unwrap_or_default();
        assert!(cover.exists());
        lib.use_own(&fp, Some(Field::Year))?;
        let b = one(&lib)?;
        assert_eq!((b.title.as_str(), b.year), ("The Salt Road", None));
        lib.use_own(&fp, None)?;
        let b = one(&lib)?;
        assert_eq!(b.title, "salt road");
        assert_eq!(b.cover, None);
        assert!(!cover.exists(), "the edited cover's file goes too");
        assert!(lib.edited(&fp)?.is_empty());
        Ok(())
    }

    #[test]
    fn the_same_value_as_the_books_own_is_no_edit() -> Result<(), LibraryError> {
        let t = temp("same");
        let books = t.0.join("Books");
        std::fs::create_dir_all(&books)?;
        std::fs::write(books.join("harbor.txt"), b"harbor")?;
        let mut lib = Library::open(&t.0.join("library.db"), &t.0.join("covers"))?;
        lib.scan(std::slice::from_ref(&books))?;
        let fp = one(&lib)?.fingerprint;
        let mut e = Edits::new();
        e.set(Field::Title, "harbor")
            .set(Field::Series, "")
            .set(Field::Year, " ");
        assert_eq!(lib.edit(std::slice::from_ref(&fp), &e)?, Ok(()));
        assert!(lib.edited(&fp)?.is_empty());
        Ok(())
    }

    #[test]
    fn bad_values_keep_nothing() -> Result<(), LibraryError> {
        let t = temp("bad");
        let books = t.0.join("Books");
        std::fs::create_dir_all(&books)?;
        std::fs::write(books.join("harbor.txt"), b"harbor")?;
        let mut lib = Library::open(&t.0.join("library.db"), &t.0.join("covers"))?;
        lib.scan(std::slice::from_ref(&books))?;
        let fp = one(&lib)?.fingerprint;
        for (field, value, why) in [
            (Field::Title, "  ", EditError::NoTitle),
            (Field::Number, "two", EditError::NotANumber),
            (Field::Year, "19 99", EditError::NotAYear),
            (Field::Year, "0", EditError::NotAYear),
            (Field::Language, "en us", EditError::NotALanguage),
        ] {
            let mut e = Edits::new();
            e.set(Field::Series, "Kept?").set(field, value);
            assert_eq!(e.check(), Err(why.clone()));
            assert_eq!(lib.edit(std::slice::from_ref(&fp), &e)?, Err(why));
        }
        assert!(lib.edited(&fp)?.is_empty());
        assert_eq!(
            lib.set_cover(&fp, b"not a picture")?,
            Err(EditError::NotAPicture)
        );
        Ok(())
    }

    #[test]
    fn several_books_and_renaming_a_series() -> Result<(), LibraryError> {
        let t = temp("several");
        let books = t.0.join("Books");
        std::fs::create_dir_all(&books)?;
        for (n, body) in [("a.txt", "one"), ("b.txt", "two"), ("c.txt", "three")] {
            std::fs::write(books.join(n), body)?;
        }
        let mut lib = Library::open(&t.0.join("library.db"), &t.0.join("covers"))?;
        lib.scan(std::slice::from_ref(&books))?;
        let mut all = lib.all()?;
        all.sort_by(|a, b| a.title.cmp(&b.title));
        let two: Vec<String> = all[..2].iter().map(|b| b.fingerprint.clone()).collect();
        let mut e = Edits::new();
        e.set(Field::Series, "Tidewter")
            .set(Field::Authors, "Ines Calloway");
        assert_eq!(lib.edit(&two, &e)?, Ok(()));
        assert_eq!(lib.names(Field::Series)?, vec!["Tidewter".to_owned()]);
        assert_eq!(lib.names(Field::Authors)?, vec!["Ines Calloway".to_owned()]);
        assert_eq!(
            suggest(&lib.names(Field::Series)?, "tid", 5),
            vec!["Tidewter".to_owned()]
        );
        assert_eq!(lib.rename_series("Tidewter", "Tidewater")?, Ok(2));
        let mut shown: Vec<(String, Option<String>)> = lib
            .all()?
            .into_iter()
            .map(|b| (b.title, b.series.map(|s| s.0)))
            .collect();
        shown.sort();
        assert_eq!(
            shown,
            vec![
                ("a".to_owned(), Some("Tidewater".to_owned())),
                ("b".to_owned(), Some("Tidewater".to_owned())),
                ("c".to_owned(), None),
            ]
        );
        Ok(())
    }

    #[test]
    fn suggestions_match_word_starts_and_leave_out_the_same() {
        let names = vec![
            "Harbor Tales".to_owned(),
            "The Tide Pool".to_owned(),
            "Tidewater".to_owned(),
            "tide".to_owned(),
        ];
        assert_eq!(
            suggest(&names, "Tide", 5),
            vec!["The Tide Pool".to_owned(), "Tidewater".to_owned()]
        );
        assert!(suggest(&names, " ", 5).is_empty());
        assert_eq!(suggest(&names, "ha", 1), vec!["Harbor Tales".to_owned()]);
    }
}
