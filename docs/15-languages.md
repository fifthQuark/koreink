# 15 Languages, scripts and fonts

**Kore Ink supports many languages from the first line of code, not as a later milestone.** Adding a language must mean
adding a file, never changing code. This applies to the shell, the compositor's few messages, `koreinkctl` and plugins.

## Four separate things

| Setting | Effect |
|---|---|
| Interface language | Text of Kore Ink, and the language apps are told |
| Region | Dates, numbers, first day of the week. Follows the language unless changed |
| Keyboards | One or more. Not tied to the interface language |
| Book language | Comes from the book, never from the interface |

Someone using an English interface must be able to read, search and type Hebrew and Japanese without changing anything.

## Text in the code

- **Fluent** message files: `locales/<language>/koreink.ftl`, read with `fluent-bundle`. Chosen over gettext because it
  handles plurals and grammar in the translation, and does not depend on the C library, which differs on Alpine.
- Each message has an id and a comment saying where it appears. Whole sentences only: never join pieces, and never build
  plurals in code.
- **ICU4X** (`icu` crate) for dates, numbers, plural rules, sorting and word breaks. Its data is built in.
- Fallback goes from exact to general to English, such as `pt-BR`, `pt`, `en`. A missing message shows English, never an id.
- CI fails on text for people that is written in code, on missing or broken placeholders, and on unused messages.
- Languages are stored as BCP 47 tags. The language page lists each in its own language and script.
- Translations are made or checked by people who speak the language. A language is offered on the page once 90% is done.

## Layout

- Use start and end, never left and right. GTK mirrors its own widgets when the direction is set. Generated CSS and custom
  drawing must do the same.
- **Mirrored in right-to-left:** tabs, rows, arrows, grids, sliders, page order, and Previous and Next. **Not mirrored:** covers,
  clock digits, the physical corners used by gestures, and the pen page.
- Mixed text, such as a Hebrew title with an English author, uses Unicode isolation around every inserted value. Fluent
  does this by default. Do not turn it off.
- Text may be twice as long for short labels and a third longer for sentences. Rows grow or wrap. Only book titles may be
  cut, with an ellipsis at the end. Some scripts need taller lines, so row height comes from the font.
- No capital-letter styling and no letter spacing: they are wrong or harmful in many scripts.

## Fonts

**Two separate choices** in Settings > Fonts:

| Setting | Offered to apps as | Default |
|---|---|---|
| Kore Ink font and size | `org.gnome.desktop.interface` / `font-name` | Atkinson Hyperlegible |
| Font for books and articles | `org.gnome.desktop.interface` / `document-font-name` | Literata |

- Both go through the settings portal, and into GSettings when the schema is installed. `document-font-name` already exists
  and is described as the default font for reading documents, so nothing new is invented.
- **Readers choose whether to listen.** The page lists each installed reader with "Uses this font" or "Uses its own setting".
  A reader says it listens with `X-KoreInk-ReadingFont=true` in its `.desktop` file; anything else counts as its own. When
  "Offer this font to readers" is off, the value goes back to the system's standard and every reader uses its own setting.
- The built-in reader follows it. KOReader is expected to keep its own setting.
- Fonts can be added from a file into `~/.local/share/fonts`. The person's font files are never changed.

**Bold text:** one switch for Kore Ink and one for books, both on the Fonts page. Uses the font's own bold. Headings become heavier only if the font has such a weight, otherwise they get a line under them, so they still stand out.

**Easier fonts,** offered in both lists with a short note:

| Font | Note shown | License |
|---|---|---|
| Atkinson Hyperlegible | Clear letters. The default for Kore Ink | SIL OFL 1.1 |
| OpenDyslexic | Made for dyslexia | SIL OFL 1.1 for the current version. **Debian's package is an old version under different terms**, so package the current one |
| Lexend | Easier to read | SIL OFL 1.1 |

Present these as a choice, not as a treatment: people differ in what helps them. Letter, word and line spacing help many readers too, and are in the reading menu (`docs/17`).

**Scripts a font does not cover** use Noto through fontconfig. Install rules:

- In the base: Latin, Greek, Cyrillic, Hebrew, Arabic.
- Chinese, Japanese and Korean fonts are large, so they are offered when such a language or keyboard is chosen, or when
  a book in it is first found. Until then show a clear note, not empty boxes.
- **Always pass the language with the text.** The same character is drawn differently in Chinese and Japanese, and without
  a language the wrong form appears. For titles, use the book's language.
- "Other scripts: Automatic" can be opened to choose a font for each script.

## Typing

- The compositor offers `text-input-v3` to apps and `input-method-v2` and `virtual-keyboard-v1` to input programs. All three
  are in Smithay.
- Chinese, Japanese, Korean and similar typing uses **fcitx5**, an ordinary program, started only when such a keyboard is
  chosen. Its candidate window is a small popup beside the text, which some compositors do not support. Test it in M3.
- IBus did not support `input-method-v2` when this was checked. Do not promise it.
- The on-screen keyboard is squeekboard at first; see below.
- Toolkits differ in how well they handle this protocol. Qt apps should use 6.8.2 or newer.

## On-screen keyboard

**Squeekboard is the default** (the owner's choice). It is an existing program, GPL 3, run on its own. The person can pick another. Kore Ink writes no keyboard of its own
unless testing shows that none works on e-ink.

**Settings > This device > Keyboard**

| Row | Does |
|---|---|
| Keyboard app | Squeekboard, another installed one, or None |
| Open when I tap a text field | On or Off. With Off, the keyboard icon in the bar opens it |
| Size | Small, Normal, Large. Keys stay at least 9 mm wide where the screen allows |
| Number row | On or Off |
| Languages | Add, remove and order. Each opens its layout to edit |
| Bluetooth and USB keyboards | Their layout, separate from the on-screen one |
| Try it | A text field |

**Typing in Kore Ink's own pages** (D81)

- A tap anywhere on a text field puts the cursor in it, at the end of what is there, and the keyboard opens.
- While the keyboard is up, the page keeps its layout and shows the part with the field and its name above the keyboard, moved in one step. Enter moves to the next field; in
  the last one it puts the keyboard away.
- A tap outside the fields puts the keyboard away. So does Enter in the last field.
- If the page is drawn again while the person types, the cursor and what was typed stay.

**Choosing the app**

- A keyboard app is any installed program with a file in `/usr/share/koreink/keyboards/`: name, command, and which rows above it supports. Packages for squeekboard and wvkbd come
  with the project. Others can add their own.
- Rows the chosen app does not support are hidden, and the page says that the app has its own settings.
- Only one runs. It starts at the first use and stays until sleep. The compositor restarts it after a crash. If it fails three times, squeekboard is used and the person is told.
- **There is always a way to type.** With None, squeekboard still opens when no real keyboard is connected. The lock screen always uses squeekboard.

**Editing a layout**

- Choose a language, then Letters, Capitals or Symbols. Tap a key, then change what it types, its width or its place, add a key beside it, or remove it.
- Space, Enter, Delete, Shift, the symbols key and the language key can be moved but not removed.
- Saving writes an ordinary squeekboard layout file, `~/.local/share/squeekboard/keyboards/<name>.yaml`. Squeekboard already looks there before its own layouts, so nothing in it changes. A person can also edit the
  file by hand or copy it to another device. Keep parts of a file the editor does not understand.
- Check each layout before use: every row has a key, the required keys exist, and no key is too narrow to hit. A broken file is ignored with a message, and the standard layout is used.
- Put back standard removes the person's file. The earlier version is kept once, for Undo.
- Number row and Size are written into the same generated files. A wide version is made for landscape.

**On e-ink**

- Black on white with borders, following the theme and dark mode. No key animation, sound or vibration.
- A pressed key inverts at once in `fast` class, only that key. Changing between letters and symbols redraws the keyboard once.
- Pages move or shrink so the text field stays visible. This happens once when it opens.

**To check in M3, before relying on it**

1. How squeekboard's look can be changed. Its styles are part of the program, and its documentation does not describe a way to replace them. If there is none, offer the project an option for it.
2. How its height is set, for Size.
3. Which languages have a good layout, Hebrew among them. Write missing ones and offer them to squeekboard. Hide languages with no way to type.
4. Whether it starts without the rest of GNOME. It takes the current language from the `org.gnome.desktop.input-sources` setting, so its schema must be installed or an equivalent provided.
5. That it and fcitx5 can be used together. Both want to be the input method. If only one can, fcitx5 takes over for Chinese and Japanese, and squeekboard sends plain keys.
6. That Alpine and Debian both package a recent version.

## Data

- All text is UTF-8, stored as given. Compare and search in a normalized form (NFKC with case folding).
- Sort with ICU4X in the interface language. Books in another script follow, grouped by script.
- Search in languages without spaces needs the step in `docs/12`.
- File names may be in any script. Show names that are not valid UTF-8 with replacement marks, and still open them.
- Books carry a language and, for some, vertical text or right-to-left pages. Showing them is the reader's work. The shell
  uses the language for the title only.

## Apps

Set `LANG` and `LANGUAGE` for apps when they start. Changing the language applies to Kore Ink at once with one redraw, and to
apps when they are next opened. musl has only limited locale support, so some apps on Alpine may stay in English.

## Test languages

Two made-up languages are generated from English and are always available in development builds:

| Tag | What it does | What it finds |
|---|---|---|
| `en-XA` | Adds accents and makes text about 40% longer | Text in code, cut-off labels |
| `ar-XB` | Shows English mirrored, right to left | Layout that assumes a direction |

Version 1 ships English and Hebrew only, the two languages the owner can check (the owner, 2026-12-24). The test
languages are in development builds only. A Japanese translation was made and taken out again; it is in the history
of `locales/ja/` for whoever picks it up. Later translations should cover other problems: one without spaces (Japanese
or Chinese), one long (German), and one with many plural forms (Russian or Polish).

## Acceptance checks

- [ ] Adding a language is one new file, with no code change
- [ ] Every page in `en-XA` and `ar-XB`, light and dark, at the largest text size: nothing is cut off, overlaps or points the
      wrong way
- [ ] A library with titles in Hebrew, Arabic, Japanese, Chinese, Korean, Thai, Russian and English shows, sorts and finds all
- [ ] The same Chinese character shows its Japanese form in a Japanese title and its Chinese form in a Chinese one
- [ ] Hebrew and Japanese can be typed in the search field, by on-screen and by hardware keyboard
- [ ] A layout edited on the device types the right characters, survives a restart, and works after copying it to another device
- [ ] A broken layout file, a crashing keyboard app and None never leave a person unable to type
- [ ] Pressing 20 keys quickly shows and types all 20, and redraws only the keys and the text
- [ ] Changing the language takes one redraw and no restart
- [ ] The reading font changes in a small test reader that listens, and changes nothing in one that does not
- [ ] All of this gives the same result on Debian and Alpine
