# 07 Readers

## What the user sees

- **Settings > Default reader** lists installed readers, one choice per format: EPUB, PDF, comics,
  other. "Always ask" is also an option.
- Opening a book anywhere (Books, a file manager, a download) uses that choice.
- The preinstalled default opens like part of the system: same look, no splash, straight to the
  page.

A reader is an app, not a plugin.

## How the choice works

Use the freedesktop standard and nothing else. A reader is any app whose `.desktop` file lists the
book's type in `MimeType`. The choice is saved in `~/.config/mimeapps.list`, so other apps and
`xdg-open` follow it too. A newly installed reader appears by itself. No plugin system and no
Kore Ink-specific registration. Until the person chooses, the preinstalled defaults below come from
`/usr/share/applications/koreink-mimeapps.list`, which the freedesktop rules read in sessions whose
`XDG_CURRENT_DESKTOP` is `KoreInk` (D83).

| Format | MIME type | Preinstalled default |
|---|---|---|
| EPUB | `application/epub+zip` | Built-in reader (`koreink-reader`), then KOReader when it is not installed |
| PDF | `application/pdf` | KOReader |
| Comics | `application/vnd.comicbook+zip`, `application/x-cbz` | KOReader |
| FB2, MOBI, DjVu and others | as listed in KOReader's `.desktop` file | KOReader |

KOReader is packaged in Alpine edge (check the stable branch you target). For Debian, the KOReader
project publishes its own `.deb`. KOReader's Linux package already ships a `.desktop` file with these types. If the chosen reader is
removed, fall back to another installed one and say so once.

## Reading-progress sync stays in the reader

KOReader's sync stores, on a server, a fingerprint of the book, a position, a percentage and the device name. The
position is a path inside the book as KOReader's engine sees it. Only the reader knows where the person is, and only the
reader can jump there. CrossPoint uses the same system and needs its own code to translate positions.

So the desktop has no sync setting. KOReader has KOSync built in, and the built-in reader gets it too, in its own menu. Both use the
same engine and the same positions. On one device they do not need a server at all: see "Sharing notes" below.

## The reading font

Kore Ink has a font for books and articles, separate from its own. **A reader may follow it or ignore it.** It is offered as
the standard `document-font-name` value in the settings portal, beside `font-name` for the interface. Details are in
`docs/15`. Order of importance in a reader: a font chosen for that book, then one chosen in the reader, then this one, then
the book's own. A reader that wants to follow it reads the value at start and when it changes.

## The built-in reader

The owner chose this in December 2026, replacing Kobalt: **KOReader's engine, with Kore Ink's own simple front end.** It is what
Kobalt does for Kobo, made for this desktop.

**Why not Kobalt itself.** It has no Linux version, so C++ work was needed either way. It needs Qt 6.11, which Debian 13 lacks. Its
engine is a separate fork, and it keeps notes in its own database. This way there is one toolkit, KOReader's own engine and
KOReader's own note format. The cost is honest: we build and maintain the reading interface ourselves.

| Part | Choice |
|---|---|
| Name | "Reader" in Apps, "Built-in reader" in Settings, `koreink-reader` in code. Never "Kore Reader", which sounds like KOReader |
| Engine | CREngine from <https://github.com/koreader/crengine>, **never modified**, at the exact commit a KOReader release uses |
| Front end | Rust with GTK 4, using the shell's components and theme values |
| Between them | `cre-sys`: one small C++ file with plain C functions, and safe Rust types around it. All `unsafe` stays here |
| Where | **Its own repository.** Kore Ink's repository contains no book rendering code |
| License | See "Licenses" below |

**Checked in December 2026** with a throwaway test on an x86_64 PC (Ubuntu 24.04), engine commit `3bf141c`:

- The engine builds on its own, without KOReader or Lua, in 49 seconds on two cores. The library is 4.2 MB.
- 60 lines of C++ were enough to open an EPUB, lay it out, turn pages, draw in color and read positions.
- A five-chapter test book opened in 0.13 s. Pages took under 5 ms to draw at 1072 x 1448.
- Positions saved at one font size were found again at another, on different pages.
- **Set `crengine.render.requested_dom_version`, as KOReader does.** Without it, positions come out in an older style
  (`/body[1]/DocFragment[1]/...` instead of `/body/DocFragment[1]/...`).

Not checked: ARM, musl, large real books, memory use, and exchange with a running KOReader.

### Using the engine

- Start from the calls KOReader makes in `cre.cpp` and `credocument.lua`. Read them to learn, then write new code: they are
  GPL 3 or later and AGPL 3. That matters little for the reader, which is GPL anyway, but keep the origin clear.
- The engine keeps global state and is not safe to use from two threads. One worker thread owns it. The interface sends it requests.
- Draw in 32-bit color. No gray conversion, dithering or night mode in the engine: `inkmap` does those. For dark mode, set page
  and text colors and leave pictures alone.
- Lay out the next page while the current one is read, then do nothing.
- Give the engine the reading font, Noto as the fallback, its hyphenation files, and a cache folder with a size limit.
- Keep the DOM version each book was first opened with, as KOReader does, so old positions stay valid.
- EPUBs come from anywhere, and this is C++ code. The reader is its own process with no network access except for KOSync and
  dictionary downloads. Run the engine under bubblewrap when that proves practical.

### Keeping up with KOReader releases

**The owner's rule: change KOReader's engine as little as possible, so each KOReader release can be taken over easily. The target is zero
changes.**

1. The engine is a git submodule pointing at `koreader/crengine`. No fork, no patch files, no edited copies. CI fails if the submodule has
   local changes or points at a commit that no KOReader release used.
2. Everything of ours sits outside it: `cre-sys` (the C functions), the front end, and extra CSS passed in when a book opens.
3. Use only what KOReader itself uses, called the same way. Those parts are the least likely to break.
4. Take the engine's own data too: `cr3gui/data/epub.css`, `html5.css` and the hyphenation files. Never keep our own versions.
5. Set behavior through the engine's properties, not by changing code.
6. If the engine has a bug or lacks something, report or offer it to KOReader, and wait for the release that has it. Until then, work around
   it in `cre-sys` with a comment linking to the report. Ask the owner before any exception.

**Which commit:** KOReader release tag, then its `base` submodule, then `thirdparty/kpvcrlib/crengine` in that. For v2026.07.2 this gives
`b32a88ffb`. KOReader adds no patches to the engine in that step.

**`scripts/update-engine.sh v2026.07.2`** should do all of this and stop at the first problem:

1. Find the commit as above and move the submodule.
2. Show which engine functions used by `cre-sys` changed, by comparing the header files.
3. Build on Debian and Alpine, x86_64 and ARM.
4. Run the engine tests: a set of free EPUBs in several languages, with saved positions, highlighted text, search counts and contents. **Positions
   must still point at the same words. Page numbers and pictures of pages may differ**, and are shown to a person.
5. Write the new version into About and the change notes.

CI looks for a new KOReader release once a week and opens a change with the result. This runs on the project's server, never on the reader.
If an update fails, stay on the old engine. Notes remain shared, because the DOM version is stored with each book.

**Does this hold up? Tested in December 2026.** One small C++ layer (open, draw, contents, search, words, selection text, highlight shapes, links,
colors, positions) was built against the engine from six KOReader releases: v2023.06.1, v2024.01, v2024.11, v2025.10, v2026.03 and v2026.07.2.

- **One change was needed in three years:** `findText` returns its results in a different type since v2026.07.
- All six found the same saved positions and the same highlighted text in a small test book.
- Page counts changed once, between v2024.01 and v2024.11. So never store page numbers as positions.
- The test used the PC's libraries, with SVG and some line breaking support left out.

**Libraries:** the engine wants HarfBuzz 8 or newer and libunibreak 6 or newer, and leaves features out without an error if they are missing. Ubuntu 24.04
has only libunibreak 5.1. Check Debian and Alpine. Where a version is too old, build the one KOReader uses into the package. Make the build fail,
not shrink, when one is missing: a missing line-breaking library would show pages differently from KOReader.

SVG pictures need LunaSVG with KOReader's own additions (`extended.patch` in `koreader-base`). That is a change to LunaSVG, not to the engine. Take the
patched library exactly as that KOReader release builds it, in the same upgrade step.

### Pages and features

See `docs/17`. PDF and comics stay with KOReader. CREngine also reads FB2, MOBI and others: offer them later, one format at a time, after testing.

### Until it is ready

KOReader opens EPUBs. The built-in reader becomes the default when every check below passes. If it stalls, KOReader stays the
default and nothing else in Kore Ink changes.

## Highlights, notes and bookmarks

The built-in reader stores these **the way KOReader does**: a Lua table in `metadata.epub.lua`, inside `<book name>.sdr/` beside the book.

**Reading and writing the file**

- **Never run it.** KOReader loads it as a Lua program. Ours is a strict parser that accepts only `return { ... }` with strings, numbers,
  true, false, nil and tables, with limits on size and depth. Anything else means "cannot read": leave the file alone and say so.
- Keep every field we do not know, exactly. KOReader stores much more there, including its own settings for the book.
- Fields we write: `annotations`, `last_xpointer`, `percent_finished`, `summary` (status), `cre_dom_version`, `partial_md5_checksum`,
  `doc_props`, `doc_pages`.
- In an annotation: `page`, `pos0`, `pos1` (positions), `text`, `note`, `chapter`, `datetime`, `datetime_updated`, `drawer`, `color`,
  `pageno`. An entry without `drawer` is a bookmark.
- `drawer` is `lighten`, `underscore`, `strikeout` or `invert`. Colors are red, orange, yellow, green, olive, cyan, blue, purple and gray.
  Show ones we do not offer; do not change them.
- After changing annotations, set `annotations_externally_modified` to true. KOReader then sorts them and updates page numbers.
- Write to a temporary file, flush, then rename. Keep the earlier file as `.old`, as KOReader does.
- If the book sits on read-only storage, use KOReader's other place, its `docsettings` folder.
- Book status: Reading, Finished and Paused match KOReader's `reading`, `complete` and `abandoned` (shown there as "On hold"). It has nothing
  for Did not finish. Write `abandoned` for that and keep the real status in Kore Ink's own database.

### Sharing notes

**Settings > Default reader > Share notes with KOReader.** Off at first.

| | Built-in reader keeps notes in |
|---|---|
| Off | Its own folder, `~/.local/share/koreink-reader/notes/`, in the same format |
| On | The `.sdr` folder beside the book, the one KOReader uses |

The page always shows: "When on, highlights, notes and bookmarks are kept in one place beside the book. Some reader apps may show them in the
wrong place or lose them. A copy is kept before every change."

- **Turning it on** merges both sets for each book when it is next opened: the same position and end is one note, and the later change wins.
  Turning it off copies the shared notes back. Neither deletes anything.
- With it off, opening a book that already has a KOReader `.sdr` folder offers once: "This book has notes from KOReader. Use them?"
- **Only one reader may have a book open.** KOReader keeps everything in memory and rewrites the whole file when it closes, so whichever
  closes last would win. The shell knows which reader has a book. Before opening it in the other, ask to close the first.
- Check that the file has not changed since it was read, just before writing. If it has, merge again.
- Keep the last five versions of each book's file in `~/.local/share/koreink-reader/backup/`, with a Restore choice.
- The switch appears only while KOReader is installed. Its text names KOReader, the one reader this is tested with.

### Other readers

Checked in their source, December 2026. Neither uses this format, so neither can share:

| | Kobalt | CrossPoint |
|---|---|---|
| Place | One SQLite database | `.crosspoint` on the card |
| Format | Rows, with CREngine positions | JSON for bookmarks, a binary format for highlights |
| On Kore Ink | No Linux version | No. It is firmware for ESP32 devices |

### What the desktop does

- The shell itself never reads or changes these files, and never shows `.sdr` folders as books.
- When the library moves or renames a book, it moves the `.sdr` folder too. The folder is named after the book without its last extension, so
  `book.epub` and `book.pdf` share one: move only the `metadata.<extension>.lua` files that belong to it.
- Remove from device asks whether to keep notes. Keep is the default.

## Licenses (facts for the owner, not legal advice)

- CREngine says it is under the GNU GPL, version 2. Its source files name the GPL without a version, and Kobalt treats it as version 2 or
  later. Confirm that with KOReader before the first release, because parts of the Rust world use Apache-2.0, which fits GPL 3 but not GPL 2 alone.
- The owner agreed that the reader may have its own license. The finished `koreink-reader` program is distributed under GPL 3 or later. Its
  own source files can stay MIT OR Apache-2.0.
- Kore Ink stays MIT OR Apache-2.0. It starts the reader as a separate program and links nothing from it.
- KOReader is AGPL 3 and is also a separate program. Shipping either in an image means meeting their source and notice terms.

## Acceptance checks

- [ ] Moving, renaming and removing a book in Kore Ink keeps KOReader's highlights, also when an EPUB and a PDF share a name
- [ ] A highlight, note and bookmark made in KOReader show at the right place in the built-in reader, and back, in ten real books
- [ ] After 100 random changes in turn by both readers, nothing is lost and KOReader's own settings for the book are untouched
- [ ] The engine submodule is unmodified and matches a KOReader release
- [ ] `update-engine.sh` moves from the release before to the current one, with every saved position still on the same words
- [ ] Hostile and damaged `.lua` files are never run, never crash the reader and are never overwritten
- [ ] Power cut during a save leaves either the old or the new notes
- [ ] With the same KOSync account, a position saved in KOReader opens at the right place in the built-in reader, and back

- [ ] Switching the EPUB default between the built-in reader and KOReader takes effect from Home and `xdg-open`
- [ ] Installing a third reader adds it to the list without a restart
- [ ] Removing the default falls back cleanly
- [ ] One page turn in the built-in reader gives one content redraw in Kore Ink's commit log
- [ ] Covers and highlights appear in color in `cfa`, and are still distinct in `mono16`
- [ ] The built-in reader and KOReader both work through a full book in the simulator, by touch only
