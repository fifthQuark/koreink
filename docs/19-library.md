# 19 Library, series, collections and book details

**Books** is the home page: what is being read, and recent books. **Library** is its own tab beside it, with every book, arranged by its details. Catalog stays the place for getting new books.

## The Library tab

Five views in one row, then Search, and Sort and filter:

| View | Shows |
|---|---|
| Title | All books by title. Leading words such as The are skipped, by the book's language |
| Author | A list of authors by last name, then their books. A book with two authors is under both |
| Series | A list of series, with how many are read, then their books in order. Last row: Not in a series |
| Collections | The person's own groups. New collection is here too |
| Opened | Last opened first |

**Sort and filter:** also date added and year published, both directions, covers or list, and show only one status, format or language. Remembered for each user, and shown on the page while a filter is on ("Showing: Reading").

- A book with a missing detail goes under a clear last row, such as No author. It is never left out.
- Sorting follows the person's language (`docs/15`).
- Search covers title, author, series and collections, in the same SQLite index as Catalog.
- In Reading mode the tab is there, without editing, removing or New collection.

## Series and collections are different things

| | Series | Collection |
|---|---|---|
| What | The book's own series, with a number | A group the person makes, such as Summer |
| Comes from | The details in the book file | Only the person |
| A book can be in | One | Many |
| Order | By number, also 1.5 | By the current sort, or by hand |
| Changing one | Never changes the other | Never changes the other |

They are separate tables in the database and separate rows on the page. Never make a collection from a series, or the other way round, without being asked.

**Reading the series from a file:** EPUB 3 `belongs-to-collection` with type `series` and its `group-position`, then calibre's `calibre:series` and `calibre:series_index`. For CBZ, `Series` and `Number` in `ComicInfo.xml`. A plugin can also
give a series for the books it brings.

**Grouping books with wrong details:** open the series and use Add books, or select several books in Library (hold one, then tap others) and choose Set series, Set author, Add to collection or Change status. Suggest existing names while
typing, so that one series does not become two by a spelling mistake. Renaming a series changes it for all its books.

## Edit details

From Book details, or for several selected books. Fields: cover, title, author, sort author as, series, book number, language, year.

**The page always says: "Only on this device."** The book file is not changed. A server or catalog keeps its own details, and may show the old ones.

- Edits are kept in the library's own database, beside the file's original values, for each user. Both are kept, so **Use the book's own** always works, for one field or all.
- **An edit wins over new values** from a rescan, a new copy of the file or a Catalog refresh. Only fields the person changed are protected.
- A book is known by the fingerprint of its content, so edits survive moving or renaming it.
- A cover comes from a picture on the device, or the book's own.
- Languages are chosen from a list and years are numbers. Everything else is free text, in any script.
- KOReader has its own file for changed details inside `.sdr`. When Share notes with KOReader is on, check its current format and offer to share these too. Never write into the book.
- Writing details into the file itself could come later as a clear, separate choice.

## Removing a book, with undo

- "Remove from device" asks once, then moves the book to `~/.local/share/koreink/removed/` for **30 days**. A line says "Removed. Undo".
- Library > Sort and filter > Status > Removed lists these books, with Bring back and Delete now.
- **Notes, place, status and reading times are always kept,** also after the 30 days. If the same book comes back, they return with it. "Delete the notes too" is a separate choice, off at first.
- When storage is low, offer to delete removed books, oldest first. Never do it without asking.
- Removing never touches a server or catalog.
- Files outside the book folders, or on a card, are not moved. Say that they will be deleted at once, and ask.

## Data

Tables: `books` (original values), `edits` (book, field, value), `series`, `collections`, `collection_books`. The shell shows the edit if there is one, else the original. One function does this, used by every page, so a changed title is never
missing somewhere. Plugins see the shown values and cannot change edits.

## Acceptance checks

- [ ] A removed book comes back with its place, notes, series and collections, and its notes are still there after it was deleted for good and downloaded again
- [ ] Each view opens in under 1 second with 2,000 books in the simulator
- [ ] A changed title appears in Books, Library, search, the reader's status line, stats and the sleep picture
- [ ] After an edit, the book file is the same, byte for byte
- [ ] An edit survives a rescan, renaming the file, and downloading the same book again
- [ ] Use the book's own brings back every original value and cover
- [ ] Adding a book to two collections leaves its series as it was. Removing a collection removes no book
- [ ] Books numbered 1, 1.5, 2 and 10 are in that order
- [ ] Every view works with titles in all the test languages, and with a book that has no details at all
