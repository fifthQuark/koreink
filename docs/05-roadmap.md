# 05 Roadmap

**`docs/20` says what belongs to versions 1, 2 and 3. Read it first.** Items marked **v2** or **v3** here are not part of version 1: skip them, and do not count them when a milestone's checks are done. Items without a mark are version 1.

**Order for version 1:** M0, M1, M2, M3, M4, then M9 with the first part of M8, then M5. M4R runs beside them from M4 on. Then the finish line in `docs/20`.
**Order for version 2:** the twelve steps in `docs/20`. **Version 3:** M10 and "Future versions".

Each milestone ends in something that runs. Do not start the next until its checks pass. All
checks through M4 run without hardware.

## M0 Project skeleton

- [ ] Cargo workspace, layout from `docs/01`, clippy warnings as errors, unsafe rules from
      `CLAUDE.md` enforced
- [ ] License set up as in `docs/14`: Cargo fields, SPDX lines, README text, `cargo deny` in CI
- [ ] CI builds everything and runs the tests in Debian and Alpine containers
- [ ] Smithay pinned to exactly 0.7.1. A tiny test program confirms pixman rendering into a memory
      buffer and creates the tablet-v2 global, before anything is built on them
- [ ] Message files, language fallback and the two test languages from `docs/15`, used by the first line of text shown.
      CI fails on text for people written in code
- [ ] CI also builds for aarch64 on both, for armv7 on Alpine, and runs `cargo audit`. **Not tried
      yet:** only an x86_64 glibc build of Smithay was checked while preparing these docs

## M1 `inkmap`

The riskiest original part, and it needs no compositor.

- [ ] Profile parser and three example profiles, all `measured = false`
- [ ] Mapping for `mono`, `cfa` and `palette`, then `simulate`
- [ ] `inkmap-cli in.png out.png --panel P [--simulate] [--fast]`
- [ ] All seven tests in `docs/02` pass, including random-rectangle partial-equals-full
- [ ] A sheet with text, a photo, a gradient and saturated swatches, viewed in every profile.
      Show it to the owner before moving on
- [ ] Benchmark for a full frame and for one text line

## M2 Compositor core

- [ ] Runs headless, nested, on KMS and through `adapters/none --present`. A GTK app and a terminal open full-screen
- [ ] Shadow buffer, mapping and compare step, with only changed areas committed
- [ ] `--simulate`, control socket and `koreinkctl`
- [ ] Check: with a still screen, no commits for 60 seconds
- [ ] Check: typing one character commits an area near that character, not the full screen
- [ ] Check: after random activity, the screen equals a fresh full-frame map
- [ ] Check: 1,000 malformed socket messages do not crash it

## M3 Input and refresh policy

- [x] Touch, pointer, keyboard, on-screen keyboard, rotation
- [x] Mouse and touchpad (version 1.5, D96): a cursor only while one is used, drawn `fast`; edge push; the wheel turns
      Kore Ink's pages; right click as press and hold; Settings > Mouse and Touchpad
- [x] text-input-v3 and input-method-v2 tested with fcitx5, including its candidate window
- [x] Squeekboard running, with the six checks in `docs/15` (results in `docs/plans/m3.md`). **Report the results to the owner before building the layout editor**
- [x] Page turn buttons (`docs/04`): data files, set up by pressing, rotation, hold, remotes. Tested with recorded key events from the table there.
      The set-up page itself is in M4; M3 reads what it saves
- [x] Gesture matcher and `gestures.toml` (`docs/04`), tested with recorded touches. Check: pinch zoom reaches the app
- [ ] Check: with every gesture set to Nothing, a person can still reach Home and quick settings.
      Home passes in M3; quick settings needs the bar (tap it), so this finishes in M4
- [x] Policy state machine with recorded-event tests: typing, scrolling, page turns, video
- [x] `adapters/none`, plus timeout and adapter-crash tests
- [x] Pen events and palm rejection, with the simulator checks in `docs/06`
- [x] **v2** Pen calibration and pressure curve (D95)
- [x] Check: scrolling switches to two-level, then settles to full quality
- [x] Check: touch and mapped pixels line up in all four rotations

## M4 Shell and readers

- [x] **First, a short trial:** run unmodified KOReader and a few GTK and Qt apps under Kore Ink and list what breaks.
      Show the owner before going on (`docs/plans/m4.md`, D48)
- [x] Theme tokens in place, with Plain as the only theme (`docs/11`)
- [x] A script that puts a screenshot beside the matching picture in `docs/design/`, light and dark
- [ ] The six page templates and shared components from `docs/10`, on a sample page the owner approves.
      The sample is shown in English, the long test language, the mirrored test language and Japanese
- [x] Icons bundled from Phosphor at a pinned version, with the list in `docs/10`
- [ ] Fonts page, language page, book status
- [ ] Keyboard page and keyboard app choice (`docs/15`)
- [ ] **v2** Keyboard layout editor
- [ ] Page turn buttons page, shown only when there are buttons
- [ ] First start for one user: language, keyboards, Wi-Fi, catalogs, turning pages, reading comfort, tour (`docs/18`, `docs/20`)
- [x] Labels on every control, and the automatic test for them (`docs/10`), before the second page is built
- [ ] Library tab: five views, sort and filter, series, collections, removing with undo (`docs/19`)
- [ ] **v2** Edit details, and changing several books at once
- [ ] Fonts page with bold and easier fonts, and Size of everything
- [ ] Sleep and battery page, with a pretend cover switch and battery in the simulator
- [ ] Licenses and credits page, built automatically
- [ ] Bar, Books with both built-in home pages, Apps, Settings, quick settings, recents
- [ ] Screen panel and its corner gesture, sleep screen settings
- [ ] **v2** Top bar settings
- [ ] Dark mode, including covers left alone and the contrast rule for shaded tiles (`docs/11`)
- [ ] **v2** Gestures page, and Pen pages shown only when a built-in pen exists
- [ ] **v2** App details page and icon choice for light, dark, color and gray (`docs/08`)
- [ ] **v2** **Try early:** can a running app be told light or dark on its own? See "Limits" in `docs/08`
- [x] Recording reading times, from the first book opened (`docs/10`, D58)
- [x] **v2** Reading stats page (D92)
- [ ] Default-reader setting on `mimeapps.list`
- [ ] **v2** Get apps with both backends, battery list and the `docs/08` checks
- [ ] The checks in `docs/09` pass on Debian and Alpine
- [ ] KOReader opens every format, and the `docs/07` checks that do not need the built-in reader pass
- [ ] Every screen reviewed in mono16, cfa and cfa with color off, light and dark, and in both test languages
- [ ] All checks in `docs/15` pass
- [ ] Check: opening a book, turning 50 pages and closing it causes one content redraw per
      action, apart from scheduled cleaning
- [ ] Check: killing the shell leaves apps running, and it returns by itself

## M4U Users and first start (v2)

After the M4 pages exist. Needs a full image or virtual machine, not only the simulator. Test on Debian and Alpine.

- [x] greetd, the greeter, and a session for an ordinary user (D131; the start step in setup is not done)
- [x] Permission dialog for polkit, used by Get apps, Users, updates and saved Wi-Fi (D131; Get apps comes with step 5)
- [ ] Reading mode: the lock in the compositor, the locked pages and reader, and after sleep. **Review with the owner before going on** (built in D131, waiting for that review; the reader's own locked setting is still to do)
- [ ] `koreink-app-scope`: Just me or Everyone, the default, and uninstalling (`docs/08`)
- [ ] `koreink-pin`, with fuzz tests and a review by someone who did not write it (built with its fuzz target in D131; the review is still to do)
- [ ] Setup steps, skipping, and the tour made from the real pages
- [ ] All checks in `docs/18` pass

## M4R Built-in reader

In its own repository. It can run beside M5 and later, because KOReader covers reading until it is done.

- [ ] Repository, license files, and `cre-sys` building the unmodified engine of the latest KOReader release
      on Debian and Alpine, x86_64 and ARM
- [ ] `update-engine.sh`, its test books, and the weekly check, tried by moving from the previous release to the latest
- [ ] Pages as in `docs/design/` and `docs/17`, first version list
- [ ] Open, page turns, contents, go to page, fonts and spacing, dark mode, saved position
- [ ] `.sdr` parser and writer, fuzz-tested, with KOReader's own files as examples
- [ ] Bookmarks, highlights, notes, search, footnotes, links, dictionary
- [ ] **v2** Share notes with KOReader: merge, one reader at a time, backups, restore
- [ ] KOSync, reading font, book status, both test languages
- [ ] **v2** `reader` ability in the plugin protocol, with a sample Anki plugin that uses selection, lookup, marks and a menu entry
- [ ] Dictionaries page: add, order, turn off, first by book language
- [ ] **v2** Second version list in `docs/17`
- [ ] Vertical Japanese and right-to-left books turn pages the right way, or the reader offers KOReader for them
- [ ] All checks in `docs/07` pass, then make it the EPUB default

## M5 First real device

- [ ] **Needs Q1.** Read "Test devices" in `docs/03`. A Boox Palma 2 is the easiest start. The owner chose the Go Color 7 Gen 2 on Nura; the steps to run on it are in `docs/plans/m5.md`
- [ ] Follow "Adding a device"
- [ ] Cover: sleep and wake, 50 times, and folded behind the device
- [ ] Low battery notices, and turning off at 3% without losing the place
- [ ] **v2** System updates with the minimum charge, tried by cutting the power at each stage (built and tried in containers at 11 stages on Alpine and Debian, D111; still to try on the device)
- [ ] Updates from koreink.org (D90): the Release workflow run with the owner's keys, the site published, `install.sh` on the device, and an update found and installed from Settings
- [ ] Testing updates (D97): a testing version published to koreink.org/testing without touching the normal site, found and installed by a device set to Testing, and the same device back on Normal keeping it until a newer normal version
- [ ] **v2** Rnote and Xournal++ compared on a pen device (`docs/06`)
- [ ] Page turn buttons: data file, all four rotations, and no page turns while asleep
- [ ] Adapter for that driver, if it has refresh controls
- [ ] Tune `[refresh]` on the device and compare the simulator with a photo
- [ ] Measure memory, tap response and idle battery drain against the `docs/04` budgets
- [ ] Suspend and resume 20 times without losing the picture or touch

## M6 Kindle, color and packaging (v2, except the items marked v1)

- [ ] Answer the four Kindle checks in `docs/03` on the actual model before writing code
- [ ] Presenter bridge for that Kindle, then the M5 measurements again
- [ ] Measured profile for a real color panel, set to `measured = true`
- [ ] Re-tune the gamut-fit weights `kL` and `kC` by eye with real covers and comics
- [x] **v1** Login-manager session file, `.deb` and `.apk` packages. Notices and `THIRD-PARTY.md` complete (D78; built and installed on x86_64, aarch64 still to build)

## M7 Theming (v2)

Version 1 has only Plain, light and dark, but already built on theme tokens (M4).

- [x] Theme file parser, tokens to GTK CSS, and the readability check through `inkmap`
- [ ] Corners, borders, dividers, hard shadow, density
- [ ] Shading that uses the panel's real gray levels, plus dot, line and hatch patterns
- [x] Seven included themes, three of them colored (D94). Show them to the owner on mono16 and cfa before finishing
- [x] Theme page with samples, Customize, and user themes: save, share, add from a file, delete (D94)
- [ ] The built-in reader reads the theme values
- [ ] All checks in `docs/11` pass

## M8 Sources and plugins (v2, except the items marked v1)

- [ ] **v1** Protocol 1 from `docs/13` as a JSON schema with test messages. **Go through its "Does it fit?"
      table with the owner before coding.** The owner chose the whole protocol for version 1 (D52)
- [ ] **v1** Plugin runner: start, timeout, cancel, limits, bubblewrap, idle stop
- [ ] Settings > Plugins: find, install, turn on or off, set up, remove. Separate from Get apps
- [ ] **v1** Catalog tab: sources, add, browse, download progress, and search from the SQLite index
- [ ] Home pages and sections from plugins
- [ ] Content: files, and articles packed as EPUB. Keep rules, cache limit, expiry
- [ ] `refresh`, stored items, events kept while offline, and the Home section
- [ ] `opens`: plugins that handle a file type
- [ ] Two sample plugins, storage and RSS, as templates for other people
- [ ] rclone plugin: WebDAV first, then Dropbox with an imported setup
- [ ] The plugin and storage checks in `docs/12` pass

## M9 OPDS

- [x] Choose a crate or write a parser, with the reason recorded in `docs/00` (D53: written on quick-xml)
- [x] OPDS 1.2, then 2.0. Search, sign-in, covers, formats
- [x] OPDS runs as a plugin through the first part of the protocol. If that does not fit, fix the protocol now, before others depend on it (D53: `content` takes `format`)
- [x] The OPDS checks in `docs/12` pass (`docs/plans/m9.md`)

## M10 Porting (v3)

- [ ] App folders: find, ask once, open, remove (`docs/16`)
- [ ] `koreink-port` reads the four kinds of app description and writes a draft app folder
- [ ] `koreink-qtfb` bridge, as a separate optional package
- [ ] Porting guide, with one real app ported in each group of the table in `docs/16`
- [ ] All checks in `docs/16` pass

## Future versions (v2 and v3)

Not scheduled, and nothing in M0 to M10 waits for these. Write a design document and show it to the owner before starting one.

`docs/20` gives the version and order. Audiobooks and KDE Connect have their own sections below.

| Later step | What it must answer |
|---|---|
| **Recovery** | A safe start without plugins and themes, going back to the last working version, a forgotten password, factory reset. All of it without a keyboard. Do this first, since it makes updates safer. Design: `docs/23`; first part built (D132) |
| **Backup and moving to another device** | Books, notes, details, collections, settings and sources in one file or folder. What is left out, such as passwords. Designed in `docs/24` (D110) |
| **Notifications** | Which ones deserve a redraw on e-ink, where they wait, and quiet while reading. Built: `docs/25` (D136) |
| **Books by cable** | Depends on each device: whether its USB port can act as a drive or as MTP. Never let a computer and Kore Ink write to the same storage at once. Built as Settings > USB: `docs/25` (D113) |
| **KDE Connect** | Phones and computers pair with the device and everything KDE Connect does works where the hardware allows (R55, D130). Its design is written: `docs/22`, and the section below. Pages drawn and approved; first part built: D115; files, links and text: D116; notifications, calls and messages: D117; clipboard, commands, lock and finding: D118; touchpad, keyboard and presenter: D119 |
| **Screenshots** | How to take one, where it goes, and whether it keeps the panel's look or the original colors. Built: `docs/25` (D112) |
| **Screen reader** | Orca or another reader, speech output, and gestures for it. The labels are already there |
| **Page Turn Buttons page shaped by each device** | The owner's request (2026-12-24), for after v1: a table in the device's buttons data file (`docs/04`) says which parts of Settings > Page Turn Buttons show and in what order, and the device's size for its picture, so each device gets the page that suits its buttons. Parts that a later version adds, such as holding a button, the volume keys or waking with a button, are passed over by older versions. With no table, every part shows |
| **Our own handwriting app** | Notebooks made for e-ink, and writing inside books, saved so that other apps can open it |

### Audiobooks

**Goal:** audiobooks sit in Books beside other books and play with the screen off.

- **Library:** M4B files, and folders of MP3, M4A, Opus or FLAC as one book, with cover, author, narrator and chapters. Marked with a small headphones icon. Same book
  status, and listening time shown separately in Reading stats.
- **Player:** play and pause, back and forward 30 seconds, chapters, speed, sleep timer, bookmarks. It remembers its place. Page turn buttons can skip. The page is redrawn once a
  minute at most, not every second.
- **Sound:** Bluetooth headphones, wired or USB-C sound, or a built-in speaker, through PipeWire. Headphone buttons through MPRIS, the usual Linux standard.
- **Sources:** through the Catalog, like books. No code for protected files.
- **Audiobookshelf** (the owner, 2027-01-02: "Add audioboolshelf compatibility to v3"): an Audiobookshelf server is a source in Catalog, signed in with the person's own server address and account. Its libraries and series can be browsed, books downloaded to listen offline or played from the server, and the place in each book kept in step both ways, so listening can go on from a phone or the server's web page where the device stopped. Its ebooks come into Books like any other. Use the server's own published API; check its license and how it signs in before starting.
- **Later still:** switching between the book and the audiobook at the same place, and text highlighted as it is read aloud, for EPUBs that contain both.

**To settle first**

1. **Battery.** Playing sound keeps the processor awake, so the device cannot suspend as it does while reading. Measure how long a real device plays with the screen off, and whether it
   can play in a light sleep.
2. **Hardware.** Many e-readers have no speaker or headphone socket, and some limit Bluetooth. Hide the feature where there is no way to hear it.
3. **App or part of the reader.** Suggested: a small separate app, `koreink-listen`, chosen in Settings as the default for audiobooks, like readers are. First look for an existing GTK
   audiobook player that suits e-ink and can be used or improved.
4. Playing media with GStreamer or a similar existing library, and the licenses of its format support.

**What to keep open until then:** the library's item types must allow new kinds, book status must not assume pages, and the rule that hidden apps may be stopped to save power needs an
exception for one that is playing sound.

### KDE Connect

**Goal:** a phone or computer with KDE Connect, GSConnect or Valent pairs with the device by touch, and every KDE Connect feature works where the hardware allows
(`docs/22`, version 2 step 12, D130). In the order of `docs/22`, each item useful alone:

- [x] Check `kdeconnect-proto` (protocol 8, the pairing code, Bluetooth, memory, `cargo deny`) and record the choice in `docs/00` (D115: not used)
- [x] `koreink-connect`: discovery by broadcast and address, TLS, pairing with the code and PIN, Ping, battery, Phones and Computers page (D115)
- [ ] Discovery by mDNS, and the Bluetooth link
- [x] Files, links and text both ways; books land in the book folder and show in Books (D116)
- [x] Notifications both ways, calls, Messages and contacts (after step 11's notifications) (D117)
- [x] Clipboard, run commands with Kore Ink's actions, lock, find this device and find my phone, connectivity (D118)
- [ ] Phone as touchpad and keyboard, this device as touchpad and keyboard, shared keyboard and mouse, presenter (after the pointer cursor, D96, is in version 2)
- [ ] Drawing tablet both ways (after the pen, D95, is in version 2)
- [ ] SFTP both ways (phone in Catalog through rclone; book folders to a computer), media, volume, keep awake
- [ ] Second screen through FreeRDP
- [ ] All checks in `docs/22` pass, including Reading mode and battery

**To settle first**

1. **Waking for a phone.** Nothing arrives while the device sleeps. Measure on a real device how often people try to send while it is asleep, and whether
   staying awake while charging is enough.
2. **The SFTP server** that lets a computer browse the device: an existing small one, its license, and how tightly it can be held to the book folders.
3. **The clipboard** for a program without a window: Smithay's data-control protocol, offered only to Kore Ink's own programs.
4. **Pretend input** from `koreink-connect` (pointer, keys, pen) through the compositor, refused while locked, and never offered to apps.

## Risks

| Risk | Effect | Response |
|---|---|---|
| No KMS driver for color e-readers | R3 is harder to prove on a device | Simulator first, then a presenter bridge on a color Kindle |
| Flashing or jailbreaking damages a device | Lost hardware | Full backup first; never use someone's only reader |
| Placeholder color data is far from real panels | Colors look wrong at first | Profiles are data; measure in M6 |
| CPU mapping too slow on weak chips | Sluggish page turns | M1 benchmark, changed areas only, NEON |
| The built-in reader takes longer than planned | EPUBs open in KOReader, which looks less built in | It blocks nothing. Keep the first version small |
| A KOReader release changes an engine function we use | The update waits | Thin layer, weekly check, stay on the old engine meanwhile |
| Mistakes in PIN or Reading mode rights | Someone reads private files or changes the device | Installing and users always go through polkit. The lock is in the compositor and small, with outside review. |
| Two readers write one notes file | Lost highlights | Off at first, one reader at a time, merge, backups |
| Alpine's package service changes with apk-tools | Get apps breaks on Alpine | Small backend, tested in CI on each new Alpine release |
| Ordinary apps animate or use thin gray text | Flashing, poor contrast | Frame throttling, motion policy, theme, per-app mode |
| Plugins are programs and can be harmful | Stolen files or passwords | bubblewrap, clear warnings, no plugin store |
| A cloud service blocks rclone's shared keys | Sign-in fails | Support the person's own keys |
| Smithay API changes or gaps | Rework | Exact pin, upgrades as their own task, keep Smithay calls inside `koreink` |

## First prompt for Claude Code

> Read CLAUDE.md and everything in docs/. We are building version 1 only (`docs/20`). Tell me about any contradictions or gaps, and ask me
> the open questions that block M0 and M1. Then plan M0 and M1 only, and wait for my approval
> before writing code.
