# 17 The built-in reader: pages and features

How it is built, its engine and its notes file are in `docs/07`. This document is what a person sees. Designs: `docs/design/`, section "Reading a book".

## Rule for every menu

**Only things about reading this book.** No Wi-Fi, brightness, sleep, storage, language, screen refresh, update or other device settings: Kore Ink has those, and its
quick settings open over the reader as over any app. If an entry would make sense without a book open, it belongs in Settings.

## The reading page

- The book fills the screen, with one status line. Nothing else.
- Tap the middle: the menu. Tap or swipe the sides: turn pages. Hold a word: look it up. Hold and drag: select text.
- The menu shows two panels with the page still visible between them. Changes to the page appear at once. A tap on the page closes both.
- Opening the menu redraws only the panels. Closing it redraws the page once.

### Top: finding your way

| Part | Does |
|---|---|
| First row | Back to Books, title, bookmark this page, More |
| Contents | Chapters with page numbers, nested, the current one bold |
| Notes | Highlights, notes and bookmarks. All, Highlights or Bookmarks. Save as a file |
| Pages | Small pictures of nine pages at a time, bookmarks marked |
| Search | Results with the words around them, grouped by chapter |
| Go to | Page or percent. Back to where I was, start, last page read |
| Slider | Moves through the book. Arrows go to the previous and next chapter. Below: chapter, pages left in it, page |

### Bottom: how the page looks

| Tab | Rows |
|---|---|
| Text | Font, size, thickness, contrast |
| Spacing | Between lines, between words, side margins, top and bottom: each a number with less and more (D80) |
| Page | Direction, columns, line ends (even or ragged), status line |
| Style | Book's own style, book's own fonts, split long words, style changes |

Under every tab: **This book** or **All books**, and Reset. This book is the default. Reset returns to the settings for all books.

### Other pages

- **Selected text:** Note, Look up, Search, Copy, More words (grow or shrink by a word or sentence), style, color, Highlight, and up to two plugin buttons.
- **Look up:** the definition in a panel at the bottom, with arrows between dictionaries. If the word is in the lower half of the page, the panel opens at the top.
- **More:** book details, dictionaries for this book, notes and extras at the back, taps and page turns, turning pages by itself, end of the book, sync my place, then entries
  from plugins under their own heading.
- **Page turn buttons** turn pages here, in Contents, Notes, Pages and search results, and step through long definitions. While text is selected they grow or shrink the selection by a
  word. Buttons themselves are set up in Settings (`docs/04`). Taps and page turns in More links there and offers only what a hold does in this reader.
- **Footnotes** open in a panel, not on another page. Other links go there, with Back.

## Features compared with KOReader

Checked against KOReader's menus and options, December 2026. The aim is to keep what people use for reading. Most of it is the engine's work already, and only needs a control.

| Feature | First version | Second version | Left out, and why |
|---|---|---|---|
| **Text** | Font, size, thickness, contrast | Separate fonts for headings and code, letter widening, hinting and kerning, extra width for Chinese and Japanese | |
| **Page** | Margins, line and word spacing, direction, two columns, status line | Different top and bottom margins, continuous view with overlap, render modes, zoom of fixed sizes | |
| **Style** | Book's style and fonts, hyphenation, a short list of style changes (such as indents, spacing between paragraphs, footnotes in the page) | Full list of style changes, own CSS, language rules for typography | |
| **Getting around** | Contents, page pictures, go to, slider, chapters, back and forward, links | Book map, other contents levels, hand-made contents, hiding parts that are not the main text | |
| **Page numbers** | Pages on this screen | Printed page numbers when the book has them, fixed number of characters for each page | |
| **Marks** | Bookmarks, highlights in KOReader's styles and colors, notes, save as a file | Browse all books' notes, change several at once | |
| **Search** | Whole book, ignoring case and accents | Regular expressions, search in notes | |
| **Looking up** | Several dictionaries, similar words, order for each book, history | Look up inside a definition, word lists | Translation and encyclopedias come from plugins |
| **Taps** | Areas, swipes, buttons, hold actions | Own areas | System-wide gestures are in Settings |
| **Pictures** | Tap to enlarge, dark mode leaves them alone | Rotate, invert one picture | |
| **Reading** | Turn pages by itself, end of book, sync my place (KOSync), book status | Reading guide lines, time estimates by own pace | |
| **PDF, comics** | | | KOReader opens these |
| **General** | | | Network, screen, light, sleep, power, storage, file manager, terminal, text editor, SSH, updates: Kore Ink or apps do these |
| **Statistics, library, feeds, OPDS, cloud, calibre** | | | Kore Ink's stats, Books, Catalog and plugins do these |
| **KOReader plugins** | | | Not used. Kore Ink's plugins work with the open book instead (`docs/13`) |

Before starting the second version, show the owner this table and ask what matters most.

Settings changed in the reader are saved in the book's notes file under KOReader's own names where the meaning is the same (`font_face`, `copt_font_size` and so on), **only when sharing is off or
the person turns on "Share the look too"**. Two readers with different screens and menus should not change each other's pages by surprise.

## Dictionaries

**Settings > Reading and plugins > Dictionaries**, also reachable from the look-up panel and from More.

- **On this device:** each dictionary with name, number of words, On or Off, and an arrow to move it up. Lookups follow this order.
- **Add:** a list to download, filtered by language from and to, with size and license, and Add from a file for StarDict files.
- **First for books in a language:** English books start with one dictionary, Hebrew books with another. The book's language decides. One book can have its own order.
- **Similar words too**, a list of looked-up words (can be turned off and cleared), and text size.

How it works:

- StarDict format, looked up by `sdcv`, a separate program. Files live in `~/.local/share/stardict/dic`, its usual place, so other programs find them too. Try pointing KOReader at the
  same folder.
- Settings are in `~/.config/koreink/dictionaries.toml` (keys in D71). The page belongs to the shell; the reader only reads the file. No dictionary code in the shell beyond the list and downloads.
- **The download list is ours**, a data file. Include only dictionaries whose license clearly allows sharing, and show the license. Do not copy KOReader's list: some entries in it have an unknown
  license. Check size and checksum, and unpack safely.
- Word forms: try the word, then its base form with the language's Hunspell data if installed, then similar words.
- Chinese, Japanese and Thai have no spaces: try the longest match from the held character. Hebrew and Arabic: also try without vowel marks and common prefixes.
- Definitions may contain HTML. Clean it as for articles, with no scripts or remote pictures.
- With no dictionary installed, holding a word offers to add one in the book's language.

## Acceptance checks

- [ ] No menu in the reader has an entry that works without a book, except links to Dictionaries and Fonts
- [ ] Each formatting control changes the page at once, and only for this book unless All books is chosen
- [ ] After changing size, font and margins, the same first word is still on the page
- [ ] Turning a page takes one redraw. Opening the menu does not redraw the page text
- [ ] Everything in the First version column works by touch alone, in `en-XA` and `ar-XB`, light and dark
- [ ] With page turn buttons alone, a person can read a whole book, and 20 quick presses move exactly 20 pages
- [ ] In a right-to-left book, page turns, slider and Pages run the other way
- [ ] A word is found in English, Hebrew, Russian and Japanese books, each starting with the right dictionary
- [ ] A definition appears in under 1 second on the first real device
- [ ] The Anki sample plugin adds a card from a selection and from a lookup, and marks the word in the book
- [ ] Killing the plugin, or making it hang, changes nothing about reading
- [ ] A plugin without `text` never receives page text
