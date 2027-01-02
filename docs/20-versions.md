# 20 What is in versions 1, 2 and 3

This document decides **which version** something belongs to. `docs/05` decides the **order of work** inside a version. If they disagree, this one wins.

| Version | In one sentence | For whom |
|---|---|---|
| **1. Read** | One person reads books every day on one real device | The owner and early testers, comfortable with a terminal |
| **2. Live with it** | Nobody needs a terminal or another computer, and several people can share the device | Anyone who likes e-readers |
| **3. More than reading** | Listening, writing by hand, reading without seeing, and many more devices | Everyone |

## Rules

- **A version is finished when its finish line is met,** not when its list is empty.
- **Adding something to a version means moving something else out of it,** and the owner decides. Claude Code never adds an item by itself.
- Do not build later items early because they are close by. Do build what "Leave room for" names.
- Nothing half-working is shown. A row, tab or button appears when it works.
- The pictures in `docs/design/` show all versions together. Its index says which version each screen belongs to and what version 1 leaves out.

## Release names

Every Kore Ink version after the first finished release is named after a tree, in alphabetical order: the first
name starts with A, the next with B, and so on (for example Alder, Birch, Cedar). The owner picks each name. The name
is used together with "Kore Ink", never with "Kore" alone (D43).

## Version 1: Read

**Finish line:** the owner reads three whole books on a real device over two weeks, gets them over Wi-Fi, and never needs a keyboard or another computer after installing. No lost places, no lost notes.

| Area | In version 1 | Not yet |
|---|---|---|
| Screen | Color mapping for black-and-white and color, refresh policy, screen modes, cleaning, rotation, simulator | Measured color profile, unless the first device is a color one |
| Reading | Built-in reader, "First version" column of `docs/17`: pages, formatting, contents, search, highlights, notes, dictionaries, KOSync. KOReader for PDF and comics. Default reader setting | Second column. Sharing notes with KOReader |
| Books and Library | Both built-in home pages, all five Library views, sort and filter, collections, book status, removing with undo | Editing details, several books at once |
| Getting books | **OPDS**, with search and sign-in. A folder on the device, and downloads from a browser | Cloud storage, feeds, other plugins, cable |
| Look | Plain theme, light and dark. Fonts, bold, easier fonts, size of everything, front light and warmth | Other themes, own themes, looks for each app |
| Input | Touch, page turn buttons in every rotation with "Reverse the buttons", standard gestures, squeekboard and fcitx5, choosing a keyboard app | Changing gestures, editing keyboard layouts |
| Pen | Works in apps as a pen, and as a pointer elsewhere. Palm rejection | Test and calibration pages, a suggested app |
| Power | Sleep, cover, sleep pictures, low battery notices, turning off at 3% | Battery use by app |
| Languages | Everything in `docs/15` that concerns text, direction and typing. English and at least one right-to-left language complete | More translations |
| Apps | Installed apps are listed and open full-screen | Get apps, Just me or Everyone |
| People | One ordinary Linux user, signed in by the distribution's login manager or automatically | Users page, PIN and Reading mode |
| First start | Language, keyboards, Wi-Fi, catalogs, turning pages, reading comfort, tour. Skip on each | User and start steps |
| Care | Licenses and credits, labels on every control with the automatic test, clear error messages | Updates and recovery from the screen. Use apt or apk |
| Installing | `.deb` and `.apk` packages for an existing Debian or Alpine system | Ready-made images |

**If the built-in reader is late,** the owner may release version 1 with KOReader as the default for EPUB. Everything else in this list stays.

**Leave room for (costs little now, a lot later):**

- **Record reading times from the first day.** The stats page comes in version 2, but past reading cannot be recorded afterwards.
- The `edits` table and the one function that shows a book's details (`docs/19`).
- Notes in the `.sdr` format from the first highlight (`docs/07`).
- The compositor knows which windows belong to programs it started itself. Reading mode needs this.
- OPDS is written as a plugin, using the first part of the protocol (`list`, `search`, `content`, sign-in, running and stopping). Version 2 adds the rest without changing it.
- Colors, corners and borders only through theme tokens. Gestures and buttons only through their settings files.
- Nothing assumes that there is one user, or that every book has pages.

### Settings in version 1

18 rows on two pages. The full design has 26 rows on three pages.

| Group | Rows in version 1 | Smaller than the design |
|---|---|---|
| Home and reading | Home page, default reader, book folders, dictionaries | Home page has the two built-in pages |
| Screen | Front light, warmth, screen modes, dark mode, sleep screen | Dark mode is one row, in place of Theme. Sleep screen: book cover, own picture or blank |
| Text and size | Fonts, size of everything | |
| Buttons and connections | Page turn buttons, Wi-Fi | Remotes only if already paired by the system |
| Device | Language, keyboard, sleep and battery, storage and time, about | Keyboard: languages and which app, no layout editor. Sleep and battery: no use by app. About: version, tour, licenses, no updates |

**Version 2 adds:** Theme (instead of dark mode), top bar, pen, gestures, Bluetooth, phones and computers (KDE Connect), reading stats, plugins, users, apps.

Rows for hardware that is missing are hidden, as always. A setting outside this list has a sensible fixed value, and is read from its settings file, so testers can change it by hand.

## Version 2: Live with it

**Finish line:** a person who has never used Linux sets up the device alone, installs an app, updates the system, lends it to someone, and gets it working again after a failed update, all by touch.

**In this order,** because each step protects or supports the next:

1. **Recovery:** safe start, going back to the last working version, forgotten password, factory reset.
2. **System updates** with the minimum charge.
3. **Backup** and moving to another device (`docs/24`, D110).
4. **People:** users, PIN, permission dialog, Reading mode as part of each user, the whole first start and tour, ready-made images.
5. **Apps:** Get apps, Just me or Everyone, app details and looks, battery use by app.
6. **Library:** edit details, several books at once, the Reading stats page.
7. **Plugins:** the rest of the protocol, Plugins page, feeds, WebDAV and Dropbox, home pages from plugins, Anki with the open book. Settings > Plugins, with installing from a file, came early, at the owner's request (D84).
8. **Making it yours:** other themes and own themes, changing gestures, editing keyboard layouts, top bar choices.
9. **Reader, second part:** the "Second version" column, as chosen with the owner, and sharing notes with KOReader.
10. **Pen:** test and calibration pages, and Rnote compared with Xournal++. The pages are built (D95); the comparison needs the first pen device.
11. **Everyday gaps:** Wi-Fi sign-in pages, notifications, screenshots, SD cards, time zone while traveling, books by cable where the device allows it. Its design is in `docs/25`.
12. **KDE Connect:** phones and computers that use KDE Connect, GSConnect or Valent pair with the device, and everything KDE Connect does works where the hardware allows: files, links and text, clipboard, notifications both ways, calls and messages, the phone as touchpad and keyboard, presenter, the pen as a drawing tablet, a second screen, media, volume, commands, lock, finding each other, battery and browsing files (`docs/22`). Added by the owner (D130).
13. **A second real device,** and a measured color panel.

Steps 1 to 4 must be in version 2. The others may move to a 2.1 if they hold it up.

**Leave room for:** new kinds of library items (audiobooks), speech output, and drawing layers saved beside a book.

## Version 3: More than reading

**Finish line:** a blind person can set up the device and listen to a book, and a student can write in a notebook and in a book's margins, without help.

| Area | What |
|---|---|
| Listening | Audiobooks: library, player, screen off, headphone buttons, and Audiobookshelf servers (the owner, 2027-01-02: "Add audioboolshelf compatibility to v3"). Reading aloud for ordinary books, if a good enough free voice exists for the language |
| Reading without seeing | Screen reader with its own gestures, tested with people who use one |
| Writing | Our own notebook app for e-ink, and handwriting inside books |
| Bringing apps over | App folders, `koreink-port`, the `qtfb` bridge and the porting guide (`docs/16`) |
| Devices | More Boox, Kindle, Kobo and PineNote models, each with a data file and test report |
| Later ideas | Moving between a book and its audiobook, writing details into book files, following a book across devices |

Write a design document for each area and show it to the owner before starting. Version 3 is a direction, not a promise: decide it again when version 2 is finished.

## Every requirement and its version

Requirements are listed in `docs/00`.

| Version | Requirements |
|---|---|
| **Always, from the start** | R1, R2, R3, R4, R6, R8, R12, R13, R14, R20, R21, R28, R30, R33, R53 |
| **1** | R5, R7, R9, R10, R16, R22, R27, R29, R34, R35, R37, R38, R47, R51, R52, R54 |
| **1 in part, finished in 2** | R11 (run in 1, install in 2), R32 (`.sdr` format in 1, sharing in 2), R40 (choose in 1, edit in 2), R44 (all but the user steps in 1), R48 (series and collections in 1, correcting in 2), R50 (notices in 1, updates in 2) |
| **2** | R15, R17, R18, R19, R23, R24, R25, R26, R36, R41, R42, R43, R45, R49, R55 |
| **3** | R31, R39 |

## Not planned

An app store of our own, a cloud account, email delivery, DRM, split view, collecting any data.
