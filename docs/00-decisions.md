# 00 Decisions, assumptions and open questions

## Goal

A person picks up an e-reader running Linux, opens a book with one tap, and can also run
ordinary Linux apps. Text is crisp, the screen does not flash more than it has to, and
color appears where the panel can show it.

## Requirements from the owner

| # | Requirement |
|---|---|
| R1 | Linux DE designed for e-readers |
| R2 | Works in both black-and-white and color |
| R3 | Maps colors into the limited range of color e-ink |
| R4 | Display, touchscreen and other hardware are handled by drivers, not the DE |
| R5 | The pen behaves like a Wacom stylus for apps that support one, and like a finger or mouse for all others |
| R6 | Rust, for memory safety |
| R7 | Test on a simulator first, then possibly a Kindle and a Boox |
| R8 | As few new components as possible |
| R9 | A default-reader setting, so people can choose between readers |
| R10 | The default reader feels built in, and uses KOReader's own renderer with a different interface (Kobalt was chosen first, then replaced) |
| R11 | Run other Linux apps, and install them from the device itself |
| R12 | No heavy app store or framework that costs battery life |
| R13 | Work broadly across distributions, with Debian and Alpine as the focus |
| R14 | One app at a time, full-screen. No split view, no floating windows |
| R15 | Themes for color and style: corners, borders, shading |
| R16 | OPDS catalogs |
| R17 | ACSM is possible through a third-party plugin, not built in |
| R18 | Plugins that add storage such as Dropbox and WebDAV |
| R19 | The plugin interface also fits other things, such as RSS with changing articles |
| R20 | Plugins and apps are different: a plugin extends Kore Ink, an app is made for its own ends |
| R22 | Dark mode |
| R23 | Pen testing and calibration, shown only on devices with a stylus |
| R24 | A page of reading statistics, such as books read |
| R25 | Gestures that people can configure |
| R26 | App icons can use shading or color. Each app can have settings for light, dark, color and black and white, in any combination |
| R27 | A book's status can be Not started, Reading, Paused, Finished or Did not finish |
| R28 | All icons come from one professionally designed set, never hand-made or generated |
| R29 | A font for books and articles, separate from Kore Ink's own font, which readers may follow |
| R30 | Many languages are supported from the first implementation, not added later |
| R31 | Apps from other e-reader projects are as easy as possible to bring over |
| R41 | A person on the device is an ordinary Linux user, as in other desktops |
| R42 | Reading mode: part of the user. Opens without a PIN, locked to reading, so the device acts like a normal e-reader. The PIN opens the rest |
| R43 | A PIN can be used to sign in to a normal user and to change settings |
| R44 | First start: language, keyboards, user, Wi-Fi, catalogs, a few basic settings, then a short tour. Everything can be skipped |
| R45 | When installing, choose whether an app is for one user or everyone. Ask each time or set a default |
| R47 | Library tab: all books, sorted by their details |
| R48 | Series come from the book's details and can be corrected. Collections are the person's own groups, separate from series |
| R49 | Edit book details, on this device only |
| R50 | System updates need a minimum charge. The person decides when to be told about a low battery |
| R51 | Closing the cover sleeps, opening it wakes |
| R52 | Bold text and fonts for dyslexia on the Fonts page. A size setting for everything, for easier tapping |
| R53 | Every element has a proper label from the start. The screen reader itself comes later |
| R54 | A Licenses and credits page |
| R55 | Works with KDE Connect, and does everything KDE Connect does where the hardware allows (the owner, 2026-12-28) |
| R40 | Squeekboard is the first on-screen keyboard. Settings can edit its layouts and choose another keyboard app |
| R39 | Audiobooks, in a future version |
| R38 | Physical page turn buttons work everywhere it makes sense, and can be configured |
| R34 | The built-in reader keeps most of KOReader's reading features. Its menus hold only things about reading, never general settings |
| R35 | In the reader, page formatting is at the bottom and book navigation at the top |
| R36 | Kore Ink's own plugins, the ones in Settings, can work with the open book, such as making Anki cards. KOReader's plugins are not used |
| R37 | Dictionaries are managed in Settings |
| R33 | KOReader's engine is changed as little as possible, so it can be upgraded with each KOReader release |
| R32 | Notes are stored KOReader's way, in the `.sdr` folder. Sharing them is an option in Settings, with a warning |
| R21 | Name: **Kore Ink**. Commands, packages and folders: `koreink` |

## Assumed (the owner has not confirmed these)

| # | Assumption | Why | Cost to change |
|---|---|---|---|
| A2 | Smithay as the compositor library | The established Rust choice; niri and COSMIC are built on it | Very high |
| A3 | Shell in Rust with plain GTK 4 (gtk4-rs, gtk4-layer-shell), without libadwaita | Same language as the rest. Qt was compared and saves almost no memory (`docs/10`). Repeat the measurement in M5 | Medium |
| A4 | EPUB opens in the built-in reader; PDF, comics and other formats open in KOReader | KOReader already covers the rest well | Low |
| A5 | No store and no two-way sync. OPDS is in version 1, cloud sources in version 2 (`docs/20`) | Scope | Low |

## Decided, with reasons

**D1. Our own compositor, not a theme or plugin for an existing one.** Two parts need
control of the final frame: mapping after all windows are combined, and choosing when and
how the panel refreshes.

**D2. The DE maps color; the driver moves ink.** The DE turns an RGB frame into values the
panel can show. The driver handles waveforms, voltage, temperature and timing. See `docs/03`.

**D3. CPU rendering (pixman) by default.** E-ink updates a few times a second, the mapping
step needs the pixels in CPU memory anyway, and GPU support on e-reader chips is uneven.

**D4. Ordered dithering, not error diffusion, on the live screen.** With error diffusion a
one-character change shifts dots across the rest of the page, forcing needless redraws and
ghosting. Error diffusion remains allowed for sleep covers, which are drawn once.

**D5. Panel differences are data.** A new panel is a new profile file, not new code.

**D6. Refresh adapters are separate, optional programs.** KMS has no standard property for
choosing an e-ink waveform, so drivers expose this in their own ways. The DE defines one
small interface and stays free of driver code.

**D7. Rust with Smithay, not C with wlroots.** The owner chose Rust. Smithay is written for it,
so no unsafe wrapper around wlroots is needed. Memory safety has limits: libinput, xkbcommon,
pixman, GTK and any PDF library remain C or C++. Hence one `unsafe` module, and
readers kept in their own processes. What Smithay lacks is listed in `docs/01`.

**D8. The pen uses the standard Linux tablet path.** libinput to compositor to Wayland
`tablet-v2`. App toolkits already turn unused pen input into mouse input, so Kore Ink adds no emulation.
See `docs/06-pen.md`.

**D9. Devices without KMS use a presenter bridge.** Kindles do not offer a KMS display. A
separate bridge program receives finished frames and talks to the vendor driver, so R4 still
holds inside the DE.

**D10. Readers are ordinary apps.** The built-in one has no private access to Kore Ink, so any reader can take its place. See D31 and
`docs/07-readers.md`.

**D11. No existing app store.** The stores looked at (GNOME Software, KDE Discover, Bazaar) are full
desktop apps, and Bazaar added a background service in 2026. Kore Ink has a small install page over
the distribution's package manager instead. See `docs/08-apps.md`.

**D12. Debian and Alpine are the supported pair.** They differ in C library, service manager and
package manager. Code that works on both usually works elsewhere. See `docs/09-distributions.md`.

**D13. The library belongs to the shell, not to a reader.** Readers can be swapped, so the page that
lists books must stay the same whichever one opens them. This replaces the earlier idea of using
each reader's own library. Reading progress stays with the reader.

**D14. Themes are data, not CSS.** This keeps every theme readable on e-ink and safe to share.

**D15. Plugins are separate programs that send data, not screens.** They run only when used, cannot
crash the shell, and can be written in any language.

**D22. No reading-progress sync in Kore Ink.** It depends on the reader, and the owner asked for it only if it did not.
See `docs/07`.

**D58. Recording reading times, 2026-12-24.** Choices made without the owner, so they can be changed. Version 1 records; the stats page is version 2 (docs/20, "Leave room for").
- `~/.local/share/koreink/reading.db` holds `sittings` (book fingerprint, start, seconds) and `statuses` (book, status, time), in `koreink-library`'s `ReadingLog`. Sittings under 5 seconds are not kept.
- The compositor adds `idle` to its state: true after 5 minutes without touch, keys or pen, false again at the next input, sent to subscribers when it changes. When it turns true the sitting ends 3 minutes back, so only the first 2 quiet minutes count (docs/10).
- `koreinkctl reading FILE` (`{"cmd":"reading","path":...}`) lets a reader say which book it shows; the compositor passes it to the shell with the app in front. The built-in reader will send it when it opens a book.
- The shell knows which book it opened in which app (the default app for the file's type when none was chosen), and times a sitting while that app is in front and the person is not idle. The sitting in progress is written when the shell stops. Status changes from opening a book and from the status panel are logged too.
- Device sleep is seen as idle for now; the shell does not yet hear about suspend itself.
- Settings' switch to turn recording off, export as CSV and delete comes with the Settings page.

**D59. Settings tab, first part, 2026-12-24.** Choices made without the owner, so they can be changed.
- The Settings tab shows the version 1 rows that work now: Default reader, Book folders, Dark mode, Language, Storage and time, About. Front light, warmth, screen modes, sleep screen, fonts, size of everything, page turn buttons, Wi-Fi, keyboard, sleep and battery, and dictionaries are added with their pages (docs/20: nothing half-working is shown). Rows for missing hardware stay hidden.
- Default reader writes `~/.config/mimeapps.list` through GIO, for every type of the chosen format that the app opens. "Ask each time", Share notes with KOReader and Find more readers are not built yet.
- Book folders: `~/Books` (or `KOREINK_BOOKS`) is always first and takes downloads; added folders are kept in `shell.toml` as `book_folders`. Folders are chosen from the home folder and cards under `/media`, `/run/media` and `/mnt`. Removing one leaves its files.
- Language: kept in `shell.toml` as `language`; a language is offered when its message file has 90% of the English messages and names itself with `shell-language-name` (docs/15). Choosing one starts the shell again in the same process (`exec`), so the compositor keeps it; this is the one redraw. Telling apps the language through `LANG` comes later.
- Storage and time only shows free space, size, the date and the time zone. Setting them comes later.
- Japanese is now complete, so the Language page can be checked.

**D60. Licenses and credits, 2026-12-24.** Choices made without the owner, so they can be changed.
- `scripts/licenses.sh` runs `cargo about generate --format json` and writes `data/licenses/rust-crates.json` (each license text once, each crate with version, license, website and texts). A test fails when `Cargo.lock` has a crate that is neither in that file nor in `data/licenses/not-shipped.txt` (benchmark, test and other-system crates), so the file is made again after every dependency change. cargo-about is not in the check containers; the file is committed.
- System packages come from the system's own records at run time: dpkg's status and `/usr/share/doc/<package>/copyright` (with `/usr/share/common-licenses`) on Debian, `/lib/apk/db/installed` on Alpine, with the GPL, LGPL, AGPL and OFL texts in `data/licenses/texts/` (copied from Debian's common-licenses). Packages near the top: GTK, gtk4-layer-shell, Atkinson Hyperlegible, Literata, Noto Sans CJK, the built-in reader, KOReader, Squeekboard, when installed.
- Order: Kore Ink, Smithay, GTK, Phosphor Icons, the other packages above, then every crate by name. A crate's "used for" is its own description, in English.
- Save all as a file writes `~/kore-ink-licenses.txt`. Contributors are not listed yet: there is no contributors file. Where to get the source of GPL programs is said in their own copyright files on Debian; a line for it on Alpine comes with packaging.

**D61. First start, first part, 2026-12-24.** Choices made without the owner, so they can be changed.
- First start shows over Home until it is finished or skipped (`setup_done` in `shell.toml`), for each person the first time Kore Ink starts on a system that already has its user (docs/18). The step it is on is kept as `setup_step`, so choosing a language, which starts the shell again, comes back to the same step.
- Steps shown now: Language (when more than one is offered), Catalogs (when the OPDS plugin is installed), Reading comfort, Tour. Keyboards, Wi-Fi and Turning pages come with their pages; light sliders with a front light.
- Catalogs: "Free books" adds Project Gutenberg's OPDS feed (`https://www.gutenberg.org/ebooks.opds/`) when first start ends; "My own server" opens Catalog's Add source page. Cloud storage and feeds are version 2.
- Reading comfort sets the built-in reader's text size and font for all books in `~/.config/koreink/reader.conf`, under KOReader's names, and dark mode. Fonts are offered only when installed: Literata, Bitter, Atkinson Hyperlegible.
- The tour has four slides about what works now (Home, Settings, quick settings, the reading menu), each with an icon. Pictures of the real pages with the part marked, as in `Tour.png`, come later; the slides about gestures, screen modes and words wait for those features.

**D62. Hebrew, 2026-12-24.** A first Hebrew translation of every message, written by Claude, so the right-to-left layout can be checked and version 1 has one right-to-left language complete (docs/20). docs/15 asks that translations be made or checked by people who speak the language, so it needs that check before a release. The clock is wrapped in left-to-right isolation marks so that hours come before minutes.

**D63. Fonts, 2026-12-24.** Settings > Fonts (docs/15) is built: Kore Ink's font, bold and text size (Small 90%, Normal, Large 115%, Larger 130%), and the font for books and articles with bold and "Offer this font to readers", with the readers listed as using it or their own setting. The lists show only installed fonts from docs/15, plus one chosen that is not in them. The offered font reaches the built-in reader through `theme.json`; a font chosen in the reader's menu still wins, and bold makes the reader's thickness steps start from bold. First start's font now sets this same font, so the two never disagree. Not yet: telling other apps through the settings portal (no portal exists yet, as for dark mode), "Add a font from a file", and "Other scripts". At Large and Larger, and in OpenDyslexic, the text size choices go under their label and the Fonts page leaves out the book sample, so the page still fits.

**D139. Version 2 is numbered 2.0.N, 2027-01-01.** The owner: "v2 should be call 2.0 and the r's shoud be the third zero. The first v2 testing should be v2.0.1".
- **Packages.** Version 2's packages are 2.0.N: `pkgver=2.0.N` with `pkgrel=0` on Alpine (so `2.0.N-r0`), and `2.0.N` on Debian. Each release, testing or normal, raises N by one, as version 1.5 raises `pkgrel` (D97). The first testing release is 2.0.1. Kore Ink Reader keeps its own numbers for now.
- **Above version 1.5.** `apk version` and `dpkg --compare-versions` put 2.0.1 above every 0.1.0 release, so a device on version 2 is never offered version 1.5 as an update, and one on 1.5 sees 2.0.N as newer.
- **Settings > About** shows Version 2.0 (`RELEASE`, D98), with the package version as Build.
- **Tags and releases** are `v2.0.N` and "Kore Ink 2.0.N"; version 1.5 keeps `v0.1.0-rN`.
- **No release suffix.** The owner: "get rid of the r-0 terminology", and "2.0.1 r-1 should be called 2.0.2 ... and so on". A build made again is the next 2.0.N, never a `-r1`; `pkgrel` stays 0. Alpine still writes `-r0` inside its packages and their file names in the repository, where apk needs it, and the update lists keep the package's own version so that comparing versions stays right (`apk` puts 2.0.1 below 2.0.1-r0). Everywhere people read a version it is left out (`koreink_update::for_people`): Settings > About's Build and Kore Ink Reader rows, Update Kore Ink, and the update files' names, such as `koreink-update-2.0.1-aarch64.zip`.

**D130. KDE Connect in version 2, 2026-12-28.** The owner asked whether a KDE Connect compatible endpoint fits the plan, then: "make sure it is feature complete with kde-connect" and "add it to the roadmap". It is step 12 of version 2, its own step after Everyday gaps (`docs/20`), with its design in `docs/22`. Nothing is built yet. Details chosen without the owner, so they can be changed:
- **Its own step, not part of Everyday gaps.** Everyday gaps is a list of small things; this is a program, a protocol and about fifteen pages, with its own design document. It comes after Everyday gaps because its notifications, calls and messages need step 11's notifications, and it also leans on step 4 (permission dialog, PIN, Reading mode), step 10 (the pen, for the drawing tablet) and mouse support (D96, on v1.5) for the pointer. Its files feature covers step 11's "books by cable" without a cable.
- **Feature complete** means every plugin in KDE's own `kdeconnect-kde` (31) and what only the Android app adds, each listed in `docs/22` with its packets and what Kore Ink sends and receives. Two things do not fit and are said so there: nothing arrives while the device sleeps, and Kore Ink does not give its own extra screen to others. Rows for sound or a modem are hidden on devices without them.
- **Our own small program, `koreink-connect`,** with the shell drawing every page, so Reading mode and the PIN hold. KDE's code is GPL and is not copied; `kdeconnect-proto` (MIT) is checked first.
- **Off at first,** with no timers, and nothing while asleep (`docs/08`). Each person has their own identity and paired devices.
- **The rule on adding.** `docs/20` says adding to a version means moving something out, and steps 5 to 13 may move to a 2.1. The owner added it; which step, if any, moves out is still the owner's choice.

**D114. The Screen panel's settings last through a restart, 2027-01-01.** In version 1.5. The owner: "The settings for the screen popup do not persist between updates".
- **The cause.** The compositor keeps no settings (as for D64), and the shell kept only Pen Drawing, Faster Pen and App Size (D102, D108). The refresh mode, the color mode with its strength and contrast, and the full clean every N pages lived only in the compositor, so the restart after an update, or any restart, set them back.
- **Now the shell keeps all of them** in `shell.toml`: `refresh_mode`, `colors` (`mode`, `strength`, `contrast`) and `clean_every` for all apps, and the tables `app_mode` and `app_colors` by app id, at most 200 apps, beside `pen_drawing`, `pen_boost`, `app_pen` and `app_size`. Each change in the Screen panel, and the Fast switch in Quick Settings, is saved as it is sent, and the shell sends all of them when it starts. Until a setting is first changed, the compositor's own default stands. Bad values in the file are left out, one by one.
- `koreinkctl` still changes these only until the shell starts again, as for Pen Drawing.

**D109. A check at the start decides whether apps use the GPU, 2026-12-31.** In version 1.5. The owner: "Add a check at startup for nura that tests for whether or not it is worth it to use the gpu", and "There should still be an option for relevant apps to use the GPU".
- **`koreink-gpu-check`** draws one page (a scaled picture and lines of letters) with the GPU, into a buffer in plain rows that the CPU then reads as Kore Ink reads a window, and the same page with pixman. Kore Ink runs it at each start, on every device with a render node, beside the rest of its start, counts the shortest of 15 pages of each kind because a starting device is busy, and waits for it at most 4 seconds in all. It is a program of its own, so a driver that crashes or hangs cannot stop the session, and the compositor stays without OpenGL (D42). It needs libgbm and libEGL, which GTK needs too.
- **Three answers.** *Worth it*: right picture, and a page within 33 ms or within twice the CPU's time. *Slow*: right picture, but slower than that. *Not usable*: no answer, a wrong picture, or a driver that only pretends to be a GPU. The CPU gets this handicap because pixman only puts ready pictures in place; apps draw several times slower. The laptop this was written on takes 13 ms with the GPU and 4 to 16 ms with pixman.
- **What follows.** Worth it: as D105. Slow: apps get `GSK_RENDERER=cairo` but may still hand over GPU windows, so single apps can use the GPU. Not usable: as on a device without a GPU. The answer and the times are in the log.
- **A switch for each app**, "Use the GPU When Next Opened", in the Screen panel under This App, where the GPU works (`app_gpu` in `shell.toml`). Without a choice an app follows the check, except Rnote, which uses even a slow GPU, because GTK's CPU drawing leaves out its strokes (D105).
- **Limits.** The switch changes how GTK 4 draws; other toolkits choose by themselves. It does not reach apps that the session bus starts (`DBusActivatable=true`). The check uses OpenGL, while GTK may pick Vulkan. `KOREINK_GPU_WINDOWS` set to 0 or 1 skips the check, and `GSK_RENDERER` set before Kore Ink starts counts for every app and hides the switch.
- **On the Boox** (Adreno 619) the answer is *worth it*: 9 ms with the GPU at 1264x1680, 8 ms with pixman, the picture right. Of the 9 ms, copying the page back is 6 and the GPU's own work 1.4 to 2.5. A GTK page of text with a picture took the app 18 ms of processor time with the GPU and 40 to 45 ms with Cairo.
- **The first version said *slow* there, wrongly:** 43 to 53 ms. It drew about 1100 letters one by one, and nearly all of the time was the renderer preparing them. Apps send many letters at once, so now a line of letters is one picture.

**D108. Faster Pen can be turned off, 2026-12-31.** In version 1.5. The owner: "For anything being pushed that affects the battery make sure the pen settings in the screen popup in koreink can toggle it on and off".
- **One switch, "Faster Pen, More Battery Use"**, under Pen Drawing in the Screen panel. It is for the whole device, not per app, because it acts while the pen is only near. It covers all of it: the processor speed that Kore Ink asks for (D107) and, through `"pen_boost"` in the mode message, what the adapter's driver does. For epdd that is keeping the processor out of deep sleep and the panel's power on while the pen is near (`boost=off` on its profile line).
- **On at first**, chosen without the owner, who asked to keep the fast pen after trying it. Turning it off counts at once, also in the middle of a stroke. Drawing around the pen first (D107) stays, because it saves work.
- Kept by the shell in `shell.toml` (`pen_boost`), and sent when the shell starts, like Pen Drawing. `koreinkctl set-pen-boost on|off` does the same from a terminal, until the shell starts again.
- **Not measured:** how much battery it uses.

**D107. Pen strokes come first, 2026-12-31.** In version 1.5. More of the owner's wish under D106: writing "should feel as instant as possible". Two causes were left, both measured on the Boox in Rnote with strokes sent by a test program.
- **Reading a whole window drawn by the GPU took 40 to 95 ms**, and at the start of a stroke Rnote reports its whole window as changed several times. While the pen touches, and for 0.4 s after, a large change is now drawn around the pen's path only. One row in 32 is checked elsewhere, a different one each time: when any differs, everything is drawn at once, as before. When none does, the rest is drawn once the pen has rested for 0.4 s. So something thin that changes away from the pen can appear that much later.
- **The processor ran at its lowest speed.** Pen work comes in bursts of a few milliseconds, too short for the kernel to speed up. While the pen is near, and for 2 s after, Kore Ink asks the kernel for a minimum speed (`sched_setattr`, 700 of 1024) for itself and the app under the pen. It counts only while they have work and needs no extra rights. libc is now used directly for that call; it was already in the lock file.
- **Measured**, median from pen-down to the first change, and between changes: 178 and 38 ms with D106; 103 and 40 ms with the first part; 37 and 5 ms with both. The panel's own time comes on top.
- **Tried by hand on the Boox** by the owner, together with a new epdd that draws ink straight from the pen: "it feel a lot faster". Not measured: what the speed costs in battery (it can be turned off, D108).

**D106. Only what really changed is drawn, 2026-12-31.** In version 1.5. The owner, with GPU windows (D105): "it is better but the lag is still too big. It should feel as instant as possible".
- **The cause.** At the start of each pen stroke Rnote reports its whole window as damaged for about four frames, though a few hundred pixels change. Kore Ink mapped all of it each time. An app draws its next frame only after the last one is shown, so the ink waited for all four.
- **Now the new picture is compared with the shadow buffer** before mapping, whole rows first, then squares of 32 pixels, and only squares that differ are mapped and compared with the panel. A redraw of everything (a clean, a new color table) still maps everything.
- **Measured on a PC**, Rnote with pen strokes sent by a test program, median from the app's commit to its next frame: 23.5 ms before and 9.6 ms after for a frame with the whole window damaged, 1.4 and 1.3 ms for a small one.
- **On the Boox** reading the window turned out to cost more than mapping it: see D107.

**D105. Apps draw with the GPU, 2026-12-30.** In version 1.5. The owner, writing in Rnote on the Boox: the pen is slow, "this may be a gpu issue", and with 0.1.0-r17 every stroke is a pink box, whatever the color.
- **Kore Ink now takes windows drawn by the GPU** (linux-dmabuf, plain rows only), where the device has a render node. Before, Mesa could not show a GPU picture, so apps drew in software. Kore Ink itself still draws with the CPU (D3): it reads the app's picture once the GPU has finished it. `KOREINK_GPU_WINDOWS=0` turns it off.
- **`GSK_RENDERER=cairo` (D103) is now set only without GPU windows.** GTK's Cairo renderer cannot draw a node whose transform is a whole matrix, and fills its box with pink (`gsktransformnode.c`). Rnote gives every stroke such a matrix, so with Cairo no stroke can be seen. This still holds on a device without GPU windows.
- **Measured on the Boox**, real strokes in Rnote, median from pen-down to the first ink and between updates: Cairo (r17) about 330 ms and 256 ms; GPU windows on r16 about 170 ms and 74 ms. A test window that redraws the whole page took 148% of a core in software and 16% with the GPU, with the same picture.
- **Not finished:** the rest of the wait before the first ink, and app start times with the GPU against Cairo.

**D104. App Size waits for the app, and goes to 300%, 2026-12-31.** In version 1.5, on the `v1.5` branch. The owner, with App Size on Rnote in testing 0.1.0-r17 on the Boox: "Koreink is scaling the inputs but the app itself isn't scaled. Also don't limit scaling to 150% make it up to 300%". Smithay converts touch, mouse and pen with the client's scale at once, but the app's picture with the scale stamped on each of its commits, so until the app drew again at its new size, input already used the new size over the old picture. Not seen under headless Kore Ink on a PC: Rnote 0.13.1 (GTK 4.22, Cairo, at 1264x1680 with the Boox's panel file) took 70% and 150% at once, live or set before it started, and touch, mouse and a pen landed under the input. Details chosen without the owner, so they can be changed:
- **The new size waits for the app.** Kore Ink tells the app its new preferred scale and sends it a configure with its new size in its own units, but changes its client scale only when the app answers that configure. An app answers just before it draws at the new size, so input and its picture switch together. An app that never answers keeps its input and its picture as they were. Before an app's first configure the size applies at once, as before.
- **App Size goes from 50% to 300%** (`set-app-size` takes 0.5 to 3; Size of everything stays 0.5 to 2). The Screen panel steps 70, 80, 90, 100, 115, 130, 150, 175, 200, 250 and 300%.
- `koreinkctl pen near|down|move|up|away X Y` moves a pretend pen with pressure, so the pen can be tried at any size without one.
- Not checked on the Boox: whether the owner's Rnote now draws at its new size there.

**D103. Apps start faster, 2026-12-30.** In version 1.5, on the `v1.5` branch. The owner, testing 0.1.0-r16 on the Boox: apps take a long time to start, "any app at first startup after reboot", Rnote for one. Measured under headless Kore Ink in an Alpine 3.24 container on a PC (GTK 4.22, Mesa 26.1, Rnote 0.13.1, page cache emptied first, the shell started before the app as on the device):
- **GTK drew with software Vulkan.** docs/10 chose the Cairo renderer, but nothing set it, so the shell and every GTK 4 app picked Vulkan, running on the CPU through Mesa's lavapipe (GTK turns down lavapipe and llvmpipe, then takes Vulkan anyway as its last choice). Rnote's first start went from 3.4 s to 0.6 s with Cairo, and later starts from 1.7 s to 0.5 s; the shell's first picture from 1.8 s to 0.9 s. The compositor now gives the programs it starts `GSK_RENDERER=cairo`, unless the variable is already set, and the shell passes it on to every app. Kore Ink offers apps no GPU buffers (no linux-dmabuf), so a GPU could not help here anyway. Apps can still use OpenGL themselves (a `GtkGLArea`); only GTK's own drawing changes. GTK 3, Qt and SDL apps are not affected.
- **Bus-started programs never got the screen.** The session bus starts before Kore Ink, so programs it starts on demand lacked `WAYLAND_DISPLAY`: on each session start the GTK portal's window part failed once for every portal (12 times), and apps whose desktop file has `DBusActivatable=true` (many GNOME apps) could not open at all. The shell now hands `WAYLAND_DISPLAY`, `XDG_RUNTIME_DIR`, `XDG_CURRENT_DESKTOP`, `XDG_SESSION_TYPE`, `GSK_RENDERER` and `XCURSOR_SIZE` to the bus before GTK starts, and to systemd's user manager when one is on the bus, as `dbus-update-activation-environment --systemd` does, with GIO's D-Bus calls and nothing new installed. Failures are logged and do not stop the shell.
- **Not changed:** a cold start still reads the app's own files from storage (18 MB for Rnote), and every GTK 4 process on Alpine maps Mesa and LLVM, because GTK links GStreamer's GL library. Reading apps ahead at boot would cost battery for apps that may not be opened (docs/08), so it is not done. A clean on switching to an app (D79, `clean_hold_ms`) runs while the app starts, not after it.

**D102. Pen Drawing and App Size in the Screen panel, 2026-12-30.** In version 1.5, on the `v1.5` branch. The owner, writing in Rnote on the Boox with testing 0.1.0-r16: "it takes half a second to switch to pen mode for every pen down", which he described as the wait before epdd's pen drawing that "updates under the pen before a proper refresh". Kore Ink passes each pen-down on at once and has no timer on the pen's path; the half second is epdd starting its pen mode on its own. The adapter sends `profile app=ID reset …` with the fields of Kore Ink's mode, so whatever `draw` mode epdd's own `apps.conf` might give an app does not survive. The owner's quick solution: "a thing in the screen quick settings … drawing/pen mode where it just means that that app should have the pen-mode at startup", then "Add app scaling there too for each app so it is scaled properly for the screen size". Details chosen without the owner, so they can be changed:
- **Pen Drawing** is a switch in the Screen panel, for the app in front or for all apps, like the other rows. The mode message to adapters gains `"pen": true` (docs/03). `adapters/epdd` then sends the fields of epdd's `draw` mode in place of the mode's own. These are `motion=off pen=on`, read from epdd's source; `--draw FIELDS` on the adapter's command line replaces them without a new build. On panels where Kore Ink chooses the refresh, the pen's strokes are already drawn at once; Pen Drawing also keeps them `fast` in Crisp mode.
- **App Size** is a stepper under This App: 70, 80, 90, 100, 115, 130 or 150% of everything else (up to 300% since D104) (Settings > Size of everything, D64). It is Smithay's client scale: the app is told a smaller or larger screen in its own units, and each of its units takes that many logical units, so it draws larger or smaller in the same place. Its preferred fractional scale is the size of everything times its own size, so GTK and Qt draw at the panel's own pixels and nothing is stretched; apps without fractional scale get the whole-number scale above it. Touch, mouse and pen arrive in the app's own units. Smithay leaves popup positions and window geometry in the app's units, so `AppWindow` places popups and reports geometry in logical units. Kore Ink's own windows keep the size of everything.
- **Both are kept by the shell** in `shell.toml` (`pen_drawing`, and the tables `app_pen` and `app_size` by app id, at most 200 apps), and sent to the compositor when the shell starts, since the compositor keeps none (as for D64). `koreinkctl set-pen on|off [--app ID]` and `set-app-size ID PERCENT` do the same by hand.
- **Why not `motion=always`**, which 0.1.0-r17 sent as a placeholder: epdd's pen path starts at each pen-down by itself, with no warm-up to skip. With `motion=always`, though, a page the app redraws after a stroke goes out in two levels and is cleaned as a whole 0.4 s later, and new ink on pixels still being cleaned waits for that to end. With epdd's own engine code on a PC, a stroke begun 0.4 to 1 s after the last one waited up to 0.3 s, and none with `motion=off pen=on`. Fast and Fastest send `motion=always`, so without Pen Drawing they slow the pen in the same way.
- **`reset` stays, also for Balanced.** It returns epdd to its start settings, so nothing is left from the app before. It drops nothing from `apps.conf`: epdd never reads that file, only `epdd-appwatch` does, which is off while Kore Ink runs.
- Not checked on the Boox: the time to the first ink with these fields, and how Rnote's menus look at its own size.

**D101. The Apps page follows installs, 2026-12-30.** In version 1.5, on the `v1.5` branch. The owner: "make sure when app installed it updates the apps screen automatically". Home > Apps listens to GIO's app monitor, which already watches every folder in `XDG_DATA_DIRS` that holds desktop files, through inotify, once the apps are listed. So an app installed or removed with apk or apt in a terminal, with Flatpak, or by Kore Ink itself, comes or goes without a restart, and a changed desktop file (a new name or icon) shows too. Details chosen without the owner, so they can be changed:
- **One redraw after the burst.** The list is read again 1 second after the last change, since a package manager writes several files one after another.
- **Only when it shows.** The page is drawn again only while the Apps tab is open and the tiles on the page shown, or the number of pages, changed. It is an ordinary redraw of the page, never a full clean. Another tab, or another app in front, keeps the new list for when Apps is opened.
- **No wakeups of its own.** No timer and no polling: nothing runs until a desktop file changes (docs/08).

**D100. Start Again restarts the device, 2026-12-30.** In version 1.5, on the `v1.5` branch. The owner, testing 0.1.0-r16 on the Boox: the "start again" button in Update Kore Ink "doesn't reboot the device". It only started the shell again (D82), in the same process, with `exec` of the program's own path; after an update had replaced that file, Linux names the running program `… (deleted)`, so the `exec` failed and the page showed only "The setting could not be saved", while the compositor and the adapter kept running the old version anyway. Details chosen without the owner, so they can be changed:
- **Start Again restarts the device** through logind's `Reboot`, as Restart in quick settings does (D83), so every part runs the new version. Settings are saved as they change, so nothing is saved first. The page first says that the device is starting again and waits 1.5 s, so the panel shows it before the device goes down. The button is off until the restart has failed.
- **A failed restart is shown, never silent.** When logind cannot be reached or refuses (for example "Interactive authentication required", when this session may not restart the device without a password), the page says the device could not start again, with logind's own words, and asks to turn it off and on with the power button. When logind took the request but the device is still on 30 seconds later, the page says that too. Quick settings' Restart and Turn Off still only log a refusal, since the panel has closed by then; they are shown only where logind answers that it may.
- **Starting the shell again after a change of language** now finds the new program at the path without ` (deleted)`, so a language chosen after an update, before the restart, works too.
- `KOREINK_LOGIND_BUS=session` makes the shell look for logind on the session bus, for a pretend logind in the simulator, as `KOREINK_NM_BUS` does for NetworkManager.

**D99. Plugin sources by domain, and plugins in the reader, 2026-12-29.** In version 1.5, on the `v1.5` branch. The owner: "to add a plugin source it is the domain like plugins.koreink.org", then "implement reader plugin buttons and forms". Details chosen without the owner, so they can be changed:
- **A plugin source is its domain.** `plugins.koreink.org` stands for `https://plugins.koreink.org/plugins.json`, and an address ending in `/` works the same way. A GitHub repository's address (D93) and any other address are used as typed. The page shows the domain alone. Sources saved in full before keep working and are the same source.
- **Plugins in the built-in reader** (docs/13, "Working with the open book"): buttons in `selection`, `lookup` and `menu`, all five kinds of panel, and `marks`. The reader uses this repository's `koreink-plugin` crate, at a fixed commit. A plugin gets only what its `sees` allows. A plugin that hangs or crashes gives one line, and what was typed in a form stays.
- **On a wide, low screen** plugin buttons share the row of the reader's own, so the panel fits, and the reader's More page is split into parts.
- **Releases from `v1.5`** build the reader from its own `v1.5` branch; every other branch still builds the reader's default branch.
- **Not yet:** marks are forgotten when the book closes, since `reader_event` is not sent. `gesture` buttons, notes, going to a place, dictionaries and status from plugins follow in version 2.

**D98. Version 1.5 in About, 2026-12-29.** The owner: "Make sure that v1.5 says Version 1.5 in about". Settings shows Kore Ink's version as people know it, `RELEASE` in `koreink-shell` (1.5 on the `v1.5` branch), on the About row of the Settings list and on the About page. The packages' own version, such as 0.1.0-r13, which updates compare, stays on the About page as its own row, Build, under Kore Ink; Kore Ink Reader keeps its package version. The Update page still shows package versions, since those are what it installs. Chosen without the owner, so it can be changed: the packages keep 0.1.0 with a release number, as raising them to 1.5 would change every version the update lists compare.

**D97. Normal and testing updates, 2026-12-28.** In version 1.5. The owner: "allow for there to be multiple branches to update to in settings (normal, and testing)". Details chosen without the owner, so they can be changed:
- **Where updates are in Settings.** The owner: "move the update screen up one level in the settings so it is not under the about tag". Update Kore Ink is a row of This Device, after Storage and before About, with the channel as its value; About keeps the versions and Licenses and Credits.
- **The choice.** Settings > Update Kore Ink > Update Channel, the first row on that page: Normal (the default) or Testing, kept as `update_channel` in `shell.toml`, like the person's other settings. The page says under the choices that testing versions come before they are ready and can lose settings or keep the device from starting until it is repaired with a computer, and the Update page says so again while Testing is on. Changing it makes the Update page read the site again.
- **Where testing versions are.** koreink.org/testing holds a whole second site with the same layout (`testing/updates/index.toml` and its signature, the update files, the Alpine and apt repositories, and an `install.sh` that adds the testing repositories), signed with the same keys. Normal reads `updates/index.toml`; Testing reads that and `testing/updates/index.toml` and offers the newest of both, so a normal release that is newer than the last testing one still reaches testing devices. Until a testing version is first published the testing list is missing, and Testing then offers what Normal does. `KOREINK_UPDATE_TESTING_INDEX` points it at a test copy, as `KOREINK_UPDATE_INDEX` does.
- **Going back to Normal never goes back a version.** Nothing older than what is installed is offered, and the root helper refuses an older version anyway (D82), so that an old update cannot undo a fix. A device keeps its testing version until a normal version newer than it comes out, and the Update page says so ("…is newer than the newest version on koreink.org…"), from a new `Offer::Ahead`. Going back by hand stays possible with the package manager.
- **Publishing.** The Release workflow has a `channel` input. Testing is built by `site.sh` with `CHANNEL=testing` and put under `testing/` of koreink-website's `pages` branch by the new `scripts/release/pages.sh`, which keeps the other channel's files: publishing Normal replaces everything but `testing/`, publishing Testing replaces only `testing/`. The branch is still one commit. Its release on GitHub is a pre-release. A version is published from one commit only: the workflow stops before publishing when the release's tag is already on another commit, so a testing build and a normal build never share a version number. Publishing the same commit as Normal later makes its release a full one. Runs are queued one at a time, since each one rewrites the `pages` branch from what is on it.
- **Version numbers** are shared by both channels: a testing version is the next release (`pkgrel`), and the next normal release comes after it.
- **One name for the Alpine key.** apk trusts a signature only when `/etc/apk/keys` has a file of the very name it was signed with. 0.1.0-r12 was signed as `fifthquark@koreink.org-6b3228ce.pub` (`ALPINE_KEY_NAME` without `.rsa`), and the testing 0.1.0-r13 as `…-6b3228ce.rsa.pub` after the secret was corrected, so a device set up from one refused the other. The same key, under two names. `apk.sh` and `site.sh` now add `.rsa` when it is missing, and `site.sh` stops when `data/update-keys` holds the key under another name. The normal site matches again once it is built with the corrected secret.

**D96. Mouse and touchpad, 2026-12-28.** In version 1.5, on the `mouse` branch made from `v1.5`, as the owner chose ("add mouse support", then "Have mouse be in v1.5"). Clicks, the wheel and moving already reached apps through `wl_pointer`; what was missing was what an e-ink screen needs on top (docs/04, "Mouse and touchpad"). Details chosen without the owner, so they can be changed:
- **A cursor, only while it is used.** The compositor draws the cursor above everything (cursor-shape-v1 for apps that name a shape, `wl_pointer.set_cursor` surfaces for the others). It appears when a connected mouse or touchpad moves or clicks, and goes when a finger or the pen touches the screen or the last one is unplugged; plugging one in alone shows nothing. Only libinput devices with the pointer capability count, so pointer events from anything else (a screen that reports a finger or pen as a pointer) still reach apps but never bring up a cursor, and a device used only by touch never shows one. The owner asked for this: "make sure the mouse only shows up when there is a mouse/trackpad input device".
- **Pictures from the system's cursor theme**, read with the `xcursor` crate (0.3.12, MIT, already in the lock file through winit, nothing new downloaded): `XCURSOR_THEME`, then `default`, then Adwaita. First frame only, so a busy cursor does not animate. Size 72 at the normal size (an arrow about 4 mm tall at 300 ppi; a desktop's 24 is 2 mm and hard to find on e-ink), growing with Size of everything; `XCURSOR_SIZE` changes it, and programs Kore Ink starts get the same `XCURSOR_SIZE`, so apps that draw their own cursor match. The packages now depend on `adwaita-icon-theme` (Alpine 50.0, 12 MiB, LGPL-3.0-or-later OR CC-BY-SA-3.0, read as data, never linked), since Alpine's GTK brings no cursor theme; Debian's GTK already brings it. Phosphor has cursor icons, but the compositor has no SVG renderer, and apps' own cursors come from the system theme anyway.
- **Refresh: the pen's path.** The owner, 2026-12-29: "make sure that the mouse updates moving on the screen are at the highest speed refresh available", then, after r15 was "very jittery" on the Boox: "make it use the same protocol as the stylus when drawing for speed". A draw where only the cursor changed now goes exactly the way a pen stroke does: drawn at once while the mouse moves (instead of after `min_interval_ms`), mapped in full grays like a stroke, and hinted `fast` with reason `pen`, so adapters and drivers give it their pen fast path (A2 where there is one). Unlike the pen it stays `fast` in Crisp too. Under `policy = driver` it gets what a stroke gets there (`text`, reason `pen`; epdd picks the waveform from the pixels itself), and no settle pass of Kore Ink's. On other panels what the cursor passed over is redrawn in full quality once the mouse rests, as after the pen. It does not switch the rest of the screen to motion rules, so a click that opens a page is drawn as before. r15 had instead mapped the cursor's steps at two levels with a reason of their own (`pointer`), and on the Boox redrew the area in full grays at every rest: the two pictures alternating under the cursor is the likely cause of the jitter. In r14 and before, a moving cursor was `fast` with reason `motion` but mapped in full grays and collected for `min_interval_ms`, and `text` in Crisp and on the Boox.
- **Edges.** A pointer cannot swipe in from outside the screen, so pushing it on past the top edge by 10 mm within a second does what `edge-top` is set to (quick settings), and past the bottom edge what `edge-bottom` is set to (Home), once per push. Each follows the gestures table, so Nothing turns it off. Clicking the bar opens quick settings as before.
- **Kore Ink's own pages.** The wheel or two fingers on a touchpad turn the page, one page per notch, as Previous and Next do; nothing in the shell scrolls smoothly, which Home's scrolled view would otherwise have done. A slider under the pointer keeps the wheel. A right click does what press and hold does (a book's details). No hover styles: moving over a control does not redraw it, which would cost a refresh on every pass; the shell's styles were checked for this with the pointer over rows and buttons. Icon buttons keep their tooltips, which name the icon.
- **Settings > This Device > Mouse and Touchpad**, shown while one is connected: Pointer Speed (Slow, Normal, Fast: libinput's -0.5, 0, 0.5), Main Button (Left or Right, left-handed), Natural Scrolling (off), and Tap to Click with a touchpad (on, though libinput leaves it off). Saved in `~/.config/koreink/mouse.toml`; the compositor applies it to libinput devices as they connect and again on `reload-mouse`. Left and Right stay in their places in right-to-left languages, since they name the mouse's buttons.
- **For tests and the simulator**, `{"cmd":"mouse",...}` and `koreinkctl mouse` pretend a mouse, which counts as a connected one.
- **Not done:** apps keep their own wheel and hover behavior (a browser still scrolls smoothly; its mode can be set to `fast` in quick settings). The built-in reader's wheel handling is in its own repository. Not tried on real hardware yet: how a cursor ghosts on a real panel, and pointer speed on a high-ppi screen.

**D95. Pen test, calibration and choices, 2026-12-28.** The owner chose the pen (docs/20, step 10) for version 2 next. Settings > Pen (`Pen.png`) and the calibration screen (`PenCalibrate.png`) are built, as docs/06 "Test and calibrate" describes. (D93 is on the `v1.5` branch.) Details chosen without the owner, so they can be changed:
- **The compositor applies everything,** so every app gets it: the position map, the pressure curve (Soft p^0.6, Normal unchanged, Firm p^1.6, as in the design), the side button and the hand rule. The shell writes the choices to `~/.config/koreink/pen.toml` and sends `reload-pen`, as for page buttons.
- **The position map is applied in the compositor, not through libinput's calibration matrix,** for every device. The result for apps is the same, it works on every backend and in the simulator, so it can be tested without a device, and the 15-second undo lives in one place. docs/06 allowed this when a device takes no matrix.
- **Built into the screen** means the kernel marks the device `INPUT_PROP_DIRECT` (sysfs `properties`), which libinput also reads when libwacom does not know the device. The Pen row shows for any pen, so a pen tablet on a desk gets the test; Calibrate Position shows only for a pen built into the screen.
- **Calibration.** While the five taps are collected the pen's positions pass unmapped. The fit is least squares over six numbers. When a tap is more than 3 mm from the fit, the tap asked for again is the one without which the other four agree best. Millimeters assume 300 dots per inch, as for gestures, since panels do not report their size. The new map is tried for 15 seconds; Save keeps it only when tapped with the pen, which shows the new position works, and a finger's tap on Save says so. Cancel, Try Again and Reset Position (a row shown once a pen is calibrated) work by finger.
- **Side button.** Erase (the default, as in the design): while it is held the pen is its own eraser to apps, which see the pen leave and the eraser arrive. Right Click: apps get the lower stylus button, `BTN_STYLUS`, which GTK, Qt and SDL treat as a right click. Nothing: apps get no button. An eraser's own buttons pass unchanged.
- **The test area** draws with pressure, as in the design, and an eraser takes away the strokes it touches. Values change at most 5 times a second, and Pressure or Tilt are left out once a pen shows it cannot report them.
- **Not yet:** the hardware checks in docs/06 (pressure and eraser in Xournal++ and Krita, latency, ghosting), and choosing between Rnote and Xournal++, which needs the device.

**D94. Themes, 2026-12-28.** The owner chose themes next for version 2 ("Do the themes"), the themes part of "Making it yours" (docs/20). Built from docs/11, `Theme.png` and `ThemeEditor.png`, on the theme tokens from M4. Details chosen without the owner, so they can be changed:
- **Included themes.** Soft, Print, Bold, Signal, Harbor and Garden are files in `themes/` beside Plain, each written on Plain (`base = "plain"`). Signal has docs/11's six colors; Harbor's and Garden's are blues, and greens with amber; Bold's tiles are white with a hard shadow. A test reads every one with no problems and checks that, light and dark, color and black-and-white, no text color has to be replaced and every tile's text keeps 4.5:1.
- **Where the choice is kept.** `shell.toml`'s `theme`, the theme's file name without its ending. A theme that has gone falls back to Plain.
- **Settings > Screen > Theme** is the first row of Screen, with the theme in use as its value. Dark Mode stays a row of its own for now. The page shows every theme drawn small (its title row and four tiles in its own colors, corners, borders, shading and shadow), named, with In Use, Built In, Built In, Color, Made by You or Added from a File, then Add from a File, then Customize *name*. A tap uses a theme at once and causes one full refresh. When a theme's text had to be made black or white, the page says so.
- **The editor** opens on the theme in use and shows every change at once on the whole shell. Back leaves without saving. A control is tapped, then one of eight colors known to work on e-ink: Signal's six, gray and white. Corners: Square, Round (1.5 mm), Rounder (3 mm). Borders: Thin, Medium, Thick (0.25, 0.4, 0.6 mm). Spacing: Compact, Normal, Roomy. Under them, whether the theme stays readable on this screen and in black and white.
- **Shading is an amount** (None, Light, Medium, Heavy) rather than `ThemeEditor.png`'s None, Flat, Dots, Lines, because dot, line and hatch patterns are not drawn yet: a theme that asks for them, such as Print, shows flat shading of the same amount. Cut corners are still drawn square. Both wait for the patterns of M7.
- **Saving.** An own theme is written again; an included one is never changed, so Save asks for a name first, offering the theme's name with a number. Names that another theme has get a number, and file names come from names. A theme is written out whole, every setting on Plain, so it looks the same on another device, and settings this version does not know are kept.
- **Own themes** are in `~/.local/share/koreink/themes/`: made here as `.toml`, added as `.koretheme`. A file there with an included theme's name is ignored. Rename or Delete, for the own theme in use, gives it a new name or deletes it after asking; deleting it goes back to Plain.
- **Share as a File** writes `name.koretheme` to the home folder, with a number when that file is there. **Add from a File** takes a `.koretheme` or `.toml` of up to 64 KB from the file chooser, copies it as it is (settings it does not know are kept), with its name made unique and a `base` this device lacks dropped, uses it, and says how many settings could not be read.
- **Not yet:** Print's serif headings (a theme names one font for all text), opening a theme file from a file manager, a font or icon theme that is not installed being named on the page, copying a theme without changing it, and the built-in reader reading the colors of controls.

**D93. Plugins from a zip or a folder, and updating them, 2026-12-28.** In version 1.5, the `v1.5` branch made from `main`, as the owner chose ("The plugin improvements should go to v1.5"). The owner: "allow plugins to be a .zip". Settings > Plugins > Install a Plugin, and plugin sources' downloads (D86), take a `.zip` as well as a `.tar` or `.tar.xz`, with the plugin's folder at its top or inside one folder, as before. Details chosen without the owner, so they can be changed:
- **What a file is** comes from its first bytes, not its name, so a download named oddly is still read right. The file chooser lists names ending in `.zip` too.
- **The same rules as a tar**: only plain files and folders with plain names, nothing named with `..`, a leading slash or a backslash, no links, devices or pipes (from the Unix mode a zip records), 64 MB unpacked and 4096 entries at most. Only stored and deflated files are read; encrypted entries, archives over several disks and ZIP64 are refused. Each file's size and CRC-32 are checked as it is written, so a zip that understates a size stops there. A program marked runnable in the zip stays runnable.
- **Folders too.** The owner: "when there is a plugin repo it will be with folders not a compressed files ... make sure that there is a way to update plugins from both a local file and a repo". A plugin source's list can name a plugin's folder and each of its files, with size and SHA-256 (docs/21, "A plugin kept as a folder"); each file is downloaded and checked, then the folder goes through the same checks as an archive. On the device, a plugin's own folder can be chosen in place of a file (Use This Plugin Folder); it is copied with the archive rules, and links in it are refused, never followed.
- **A GitHub repository as a source.** The owner keeps plugins in a repository of folders, each with its `plugin.toml` and no `plugins.json` ("install a plugin from a repo should support the config it has"). A source's address may be a GitHub repository (`https://github.com/owner/repo`, or `.../tree/BRANCH`): each top folder with a `plugin.toml` is listed by what that file says, and downloaded file by file from the same commit, checked by size, then checked as a folder. Links and submodules leave a plugin out. Public repositories only: there is no GitHub sign-in. Checked with the owner's Anki plugin, served from a stand-in for GitHub, since the repository is private.
- **Updating.** `plugin.toml` may give a `version` (docs/13). Installing over a plugin of the same id was already a replacement; now the Install page says "It updates version 1.0 to 1.1", a plugin's page shows its version and has Update from a File, and a source's list shows the installed version and Update when the list's version differs.
- **Reused:** the zip reading follows `koreink-update`'s (D89) and uses `flate2`, already in the workspace; nothing new is added.

**D92. Version 2 begins with Reading stats, 2026-12-28.** The owner asked to start version 2 on a new branch, `v2` (in Kore Ink and Kore Ink Reader), and chose the Reading stats page as its first item. The page (`Stats.png`, docs/10) and the Time Read row on Book details are built. Details chosen without the owner, so they can be changed:
- **Where it opens.** The chart button beside Search on Books, and a Reading Stats row in Settings under Home and Reading, after Dictionaries, whose value is the time read in the last 7 days. The page lives with the Library, so a book on it opens its details; Back from the page goes to the tab it was opened from.
- **Periods.** Last 7 Days: a bar a day, today last. 4 Weeks: four bars of 7 days, the last ending today, each named by its first day. This Year: a bar a month, January to December. Days follow the device's time zone. The chosen bar is the current one at first; a tap on another shows its time beside the heading, and the bar is drawn darkest with its label in bold, so color is never the only sign.
- **What counts.** This device's sittings, and the other devices' from the account's history when CrossPoint Sync brings it (D91), never both for the same sitting. A sitting across midnight or a bar's edge counts on each side for its part. Finished counts books marked Finished in the period, once each. Days Read counts days with at least a minute, out of the period's days up to today.
- **The books read most.** As many as fit, three at most, with the time read in the period and Finished when that is the book's status. Books only ever read on other devices count in the numbers but are not listed, since Kore Ink has no title for them.
- **Time Read on Book details** is the time on every device (`ReadingLog::time_read`, D91), shown once a book has been read for a minute.
- **Not yet:** Settings' switch to stop recording, export as CSV and delete (docs/10, "Storage"). The Settings row opens the page itself until then.

**D91. Reading time and more over CrossPoint Sync, 2026-12-27.** The owner: "When using the crosspoint protocol it needs to sync reading time". Sittings already went up as CrossPoint Sync reading sessions (`PUT /api/v1/stats/sessions`); now time comes back too, and less of it is lost on the way. Details chosen without the owner, so they can be changed:
- **What comes back.** After sending its sittings, a pass asks `GET /api/v1/stats/books/{book}` for the books whose place moved since the last pass, the books it just sent time for, and the books another device sent stats for (`GET /api/v1/stats/books?since=`). The server's `combined` time, every device together, goes into `reading.db`'s new `synced` table with this device's own time at that moment. A book's time read is then the server's time plus what this device read since, or this device's own time when that is more (`ReadingLog::time_read`). The server's time never goes into `sittings`, which stay this device's own and are all it sends, as CrossPoint Sync asks.
- **The sitting in progress goes too.** A pass starting (by itself, before sleep, Sync Now) ends the sitting of the book on screen and starts the next one at once, so reading that goes on for hours is sent as it happens and not only once the book closes. Each pass can add one session to the server's count.
- **Sleep stops the clock.** The device going to sleep ends the sitting and waking starts the next one, so time asleep never counts, and the sync before sleep sends the time up to then (D58 had sleep seen only as idle).
- **Only CrossPoint Sync.** KOReader Sync servers have no reading time, so nothing more is asked of them, and Settings > Accounts' Reading Stats switch turns both directions off.
- **More from CrossPoint Sync.** The owner then asked for everything else it offers ("add all of them"), with a screen only for what belongs to version 1: "for things in v2 and v3 don't build the gui just implement the backend". So:
  - **Book status** goes both ways: a status set here is sent (`PUT /api/v1/documents/{book}/status`, Not started hands it back to the server), and one set by hand on another device and newer than this device's last change comes here, read from `GET /api/v1/progress` (`status`, `status_at`). A status the server only works out from the place, or a pause it makes by itself after days without reading, is left alone, since Kore Ink never guesses a status (docs/10).
  - **Start and finish dates** go up with a status (`PUT .../dates`: the first day it was Reading, the last day it was Finished), and the server's come back into `synced` (`started`, `finished`) with the time.
  - **Reading history and totals** come back every 6 hours: the account's sittings on every device (`GET /api/v1/stats/sessions/export`, this device's own left out) into a `history` table, and time read, today, this week, reading days, days in a row and books finished (`GET /api/v1/stats/overview`) into `totals`. They wait for the Reading stats page (version 2); no screen shows them.
  - **Book details**: a book the server knows only from time or a status sent from here, never from a place (a book read only in another app), gets its title, authors, language, file name and size once (`PUT /api/v1/documents`), so the server's pages name it. Found when checking the whole path through the real shell against the real server.
  - **This device's own counters** go up as CrossPoint Sync's global snapshot (`PUT /api/v1/stats/counters/global`), worked out from this device's sittings alone: time, sittings, books marked Finished, time of day and weekday, the last 730 days with reading as the server's bitmap, the longest run of days and the last 20 days' time. The owner asked for it ("Fix the streak too") after the server's summary showed a 0-day streak for a device that sent only sessions. Its counter ID is made once with `reading.db`, so a new log is never taken for the old one; it is sent again only when the counters or the day change, and never to a server that does not answer that it knows counter IDs.
  - **Covers**: a book with no cover gets the one the server found for it (`GET /api/v1/documents/{book}/cover`), asked once a book. The picture is fetched without the account's headers when it is on another site. Books have no description in Kore Ink's Book details design, so none is fetched.
  - **The sleep screen** can show the server's reading journal (`GET /api/v1/stats/sleep-image?mode=overlay&placement=top`) at the top of the sleep picture: Settings > Sleep and battery > Sleep screen, Extra information, "Reading Journal from Sync Server", off at first and offered only with CrossPoint Sync and reading stats on. Each sync fetches it at the screen's size, so the sync before sleep brings it up to date; the server draws its words, in English only.
- Not shown, as the owner asked for version 2 and 3 items: Time read on Book details and the Reading stats page (`docs/design/README.md`, docs/20). The time, dates, history and totals are kept for them.

**D90. Updates from koreink.org, 2026-12-27.** The owner has the domain koreink.org for the project, to be hosted with GitHub Pages (since 2026-12-28 from the koreink-website repository), with an Alpine repository and an apt repository, connected to the update page; and asked for it in before he signs the release packages with his own keys. Details chosen without the owner, so they can be changed:
- **What Settings reads.** Beside the update files, the site has `updates/index.toml`, a list of updates (the package each is for, version, `apk` or `deb`, processor, file, size, SHA-256), and `updates/index.toml.sig`, signed as an update's own list is (`openssl dgst -sha256`, RSA). Settings > About > Update Kore Ink reads it when the page opens, never in the background (docs/08), and for each installed package on it offers the newest update for this device's package manager and processor when it is newer than what is installed.
- **Kore Ink Reader is its own entry.** The owner: "Make sure that the koreink reader has a separate entry than the shell". Each release has two update files for each distribution and processor, Kore Ink's (`koreink`, `koreink-shell`, `koreink-adapter-epdd`) and Kore Ink Reader's (`koreink-reader`, named `koreink-update-reader-…`), and two entries on the list (`name = "koreink"` and `name = "koreink-reader"`). The Update page shows each under its own heading with the installed version, the new one and its size, and its own Download button; installing the reader alone needs no restart of Kore Ink. Settings > About shows Kore Ink Reader's version on its own row, `install.sh` installs it as its own step (`--no-reader` leaves it out), and the install page lists it apart. Download fetches the file next to the list, checks its size and SHA-256 against the list, and hands it to the same checks, Install step and root helper as a file the person picks (D82, D89): the update's own signature still decides what is installed. Update from a file stays, under the site's part of the page. Downloads go to `~/.cache/koreink/updates/` and are removed once installed; the page shows the percentage at most every 2 seconds, and Stop stops the download. The battery rule is checked before downloading too (docs/04).
- **Why a list, and not apk or apt.** The page already installs signed update files through one small root helper for both distributions. A list of those files keeps one path, one set of checks and one helper, and needs no package manager running as the person. `apk upgrade` and `apt upgrade` update from the same site's repositories as well.
- **Keys.** One RSA key, abuild's, signs the Alpine packages, their APKINDEX, the update files and the list (secrets `ALPINE_KEY` and `ALPINE_KEY_NAME`). Its public half goes in `data/update-keys/`, which the `koreink` package puts in `/usr/share/koreink/update-keys/`, a third folder the helper trusts, so Debian devices trust the site's updates too. A GPG key signs the apt repository's Release file (`DEB_GPG_KEY`, `DEB_GPG_PASSPHRASE`). The site's address is fixed in the shell; `KOREINK_UPDATE_INDEX` points it at a test copy (`https`, or `http` on the local network, as for plugin sources).
- **The site.** `scripts/release/apk.sh` and `deb.sh` build and sign both repositories' packages, `scripts/release/site.sh` builds the site: `alpine/v3.24/<arch>/` (a signed apk repository), `debian/` (suite `forky`, component `main`, signed `InRelease`), `koreink.gpg`, the abuild public key and `updates/`, beside `install.sh` from the koreink-website repository. The owner, 2026-12-28: "add the script to the kore-ink readme and the files and the repos in the koreink-website repo", and then: "I don't like the current website, can you wipe it and just have the file host at the moment". So koreink.org has no pages for now, only the files and a plain `index.html` that `site.sh` writes to list them; the install script lives in koreink-website (its `main` holds the source, with `@NAME@` words that `site.sh` fills in), the README here says how to use the script, and the `Release` workflow, run by hand on GitHub for x86_64 and aarch64, publishes only when asked, by replacing koreink-website's `pages` branch with the built site, one commit, which GitHub Pages serves as koreink.org. Pages needs koreink-website to be public; the source repositories should be public by the first published release too, since Kore Ink Reader is AGPL-3.0 and its source has to be offered with its packages. Each run builds the whole site again, so it holds the newest release only.
- **Install script.** `curl -fsSL https://koreink.org/install.sh | sh` (POSIX sh, for BusyBox) finds Alpine, Nura or Debian, downloads the repository's key and trusts it only when its SHA-256 matches the one written into the script when the site was built, adds the repository, and installs `koreink`, `koreink-shell` and `koreink-reader` (and `koreink-adapter-epdd` where `epdd` is installed, or with `--epdd`), as root or through `doas` or `sudo`.

**D89. Updates from a zip file, 2026-12-26.** The owner: "make sure that the update from file in settings updates from a zip of the updates". Settings > About > Update Kore Ink now takes a `koreink-update….zip` as well as a `.tar`. A zip holds the same signed files (`update.toml`, `update.toml.sig` and the packages), at its top or all inside one folder, as when a folder is zipped; `scripts/make-update.sh --zip` makes one. The signed list stays required, so a zip of bare packages is not an update: without the list nothing says which versions it holds, and nothing ties it to a trusted key. A public key file (`*.pub`) beside them is skipped and never trusted, so the same zip can carry a test key for someone to trust by hand. The root helper copies a zip from its input into its own folder before reading it, because a zip lists its files at its end; encrypted entries, links, nested folders and ZIP64 archives are refused. The reader is our own, over `flate2`, which the library already uses.

**D88. The Fonts page on the Boox, 2026-12-26.** The owner, on the sixth round: "There is still one issue: there is a mess at the tittle". The sample under the title (the words in the chosen font) sat against its box's edges, and the owner then asked for it to go ("You removes the circled item?"), so the Kore Ink font page has no sample box; each font's name is already shown in that font. The book font page keeps its sample as it was: margins added around it made that page wider than the screen. And none of the fonts was chosen: the default, Atkinson Hyperlegible, is not packaged for Alpine, so it was not on the device and not in the list. When the chosen font is not installed, the page now marks the first offered font that is, which is the one the shell falls back to, and says so under the list.

**D87. Sixth round from the Boox, 2026-12-26.** The owner tried the fifth round on the Boox, with photos, and listed six more; details chosen without the owner, so they can be changed:
- **The sleep picture fills the screen.** It was drawn inside the page's margin, so a cover had white on three sides. It now has the page's colour with no margin; the extra information still sits inside the margin over it.
- **Catalog once in setup.** With My Own Server on, Catalog opened Add Source again after the tour; that is gone, since setup has its own Add Your Server step (D86). Skipping that step adds nothing.
- **The Catalog search field's icon** did not load: it named a theme icon the Boox does not have. It uses Kore Ink's own magnifying glass.
- **A trace of the old page on Settings > Fonts.** The photo shows a curved line where no line is drawn, most likely left by the partial refresh after the font changed. A change of font or size now ends with one full refresh, as dark mode does.
- **Books tab**: the Continue Reading cover has the card's padding around it, and a short row of Recent Books starts at the reading side (left in English, right in Hebrew) instead of the middle.
- **Library covers**: a short row of covers spread across the whole width (two books made two half-page covers), which made every size look too large. Covers now keep their size and start at the reading side, and the sizes are about 10, 13 and 19 mm (Medium: seven to a row on the Boox), about a quarter of the width the owner saw.

**D86. Fifth round from the Boox, 2026-12-26.** The owner tried the fourth round on the Boox and listed five more; details chosen without the owner, so they can be changed:
- **Hebrew lacked what English had** on Settings > Sleep screen (the owner: "The cover sleep page. But do a check on all pages"). The Hebrew label for Fill was too wide for the row of four choices, so they became a list and pushed Cover on the Screen and the extra information onto later pages. The label is now מילוי, and Settings, every setup step and the reader's pages were compared side by side in both languages; this was the only difference.
- **My Own Server in setup** adds a step right after Catalogs, Add Your Server, with the same form as Add Source in Catalog. If it is skipped, Catalog opens Add Source after setup, as before (docs/18).
- **Catalog says how to edit a source**: under the list, "Press and hold a source to edit or remove it."
- **Library covers**: the three sizes are now about 13, 16 and 21 mm (were 16, 21 and 28), Medium still the default, and the Library's rows are closer, so Medium fits 14 books on the Boox's page instead of 10. The setting did change the grid in the simulator; the owner may have seen little change because so few rows fitted.
- **Plugin sources**: Settings > Plugins > Plugin Sources keeps web addresses of `plugins.json` lists (docs/21, "Publishing plugins in a list"), in `~/.config/koreink/plugin-sources`. None is built in. (The domain alone is enough since D99.) A listed plugin is downloaded only over `https`, or `http` on the local network, checked against the list's size and SHA-256, and then shown on the same Install page as a file.

**D85. Fourth round from the Boox, 2026-12-26.** The owner tried the third round on the Boox and listed four more; details chosen without the owner, so they can be changed:
- **No address shown in Settings > Accounts.** The owner: "There should be no URL by default in the sync settings in KoreInk-shell". The server field has no example in grey any more, and an address that versions before D84 filled in by themselves (the CrossPoint Sync and KOReader Sync servers) is dropped when nobody signed in to it. An account signed in to one of them keeps it, since the owner chose it. Kore Ink Reader does the same.
- **Sync in first start**, after Wi-Fi: the same sign-in as Settings > Accounts (docs/18), and once signed in, Sync by Itself and Sync Before Sleep. Skipping it leaves sync off.
- **A Picture of My Own** on Settings > Sleep screen (docs/10's "My picture"): choosing it opens a file chooser for a picture (PNG, JPEG, GIF, WebP, BMP or TIFF); a copy is kept as `~/.local/share/koreink/sleep-picture`. Picture on the Screen offers the same four fits as the cover.
- **Cover on the Screen did nothing** for a book whose cover the Library had not found: the sleep screen then drew the title on a plain cover, at one size. The drawn cover now follows the choice too, and the Library also finds the picture on a book's cover page when the book names no cover picture, or names an SVG one: the guide's cover page, or a first page that is mostly a picture. Books already in the Library with no cover are looked at again once. When the sleep screen cannot show a cover picture it says why in the log.

**D84. Third round from the Boox, 2026-12-26.** The owner tested the second round on the Boox and listed eight more; details chosen without the owner, so they can be changed:
- **No built-in sync server.** The owner: "The accounts/sync page should not point to any server and instead should ask for a url of a server. We should not use other projects infra if we can avoid it." Settings > Accounts and Kore Ink Reader's Sync My Place ask for the server's address; the CrossPoint Sync and KOReader Sync addresses are gone from both. Accounts already saved keep the address they have.
- **Sync by itself and before sleep.** Both are kept in `reader-sync.conf` (`sync_every`, `sync_on_sleep`), so Settings > Accounts and the reader set the same thing. Sync by itself: Never, or every 15, 30 or 60 minutes, 30 unless changed, only while awake; the timer is set for when a pass is due, so the shell does not wake every minute (docs/08). Sync Before Sleep, on unless changed: the device waits on the sleep picture for the pass to end, up to 30 seconds, never for an empty battery. The reader, while a book is open, sends its place if it moved and fetches it on the same schedule, and with a logind delay lock saves the book's notes and sends its place before the device sleeps and fetches it after waking. Saving the account in the reader keeps the lines it does not use.
- **Sync in quick settings** runs a pass now, shown while signed in with sync on, and says how it ended. Phosphor `arrows-clockwise`.
- **The sleep cover's fit**: Fill, Cut Edges (as before), Whole Cover, Stretch and Own Size (GTK's cover, contain, fill and scale-down), kept as `sleep_cover_fit` in `shell.toml`, offered on Settings > Sleep screen when the picture shows the cover.
- **Settings > Plugins** comes into version 1 for this (docs/20 had it in version 2): the installed plugins, each with what it adds, the network it says it uses and whether it is kept apart, Remove for the person's own, and Install a Plugin from a `.tar` or `.tar.xz` file (`koreink_plugin::install`): only plain files and folders with plain names, 64 MB and 4096 files at most, a `plugin.toml` at the top or in one folder, the program it names in the package; installed into `~/.local/share/koreink/plugins/<id>`, in place of an earlier copy. The Catalog tab still shows only the OPDS plugin's catalogs, as docs/20 orders.
- **Plugin documentation**: `docs/21-writing-plugins.md`, every message as the code sends and reads it, packaging and installing, with a tested example plugin in `examples/plugins/sample-articles`. **How the shell works**: `crates/koreink-shell/README.md`.
- **Covers inside books** (Kore Ink Reader): covers that books wrap in an `<svg>`, as Calibre and Sigil write them, were blank, because the engine was built without LunaSVG (docs/07 planned it). The reader now builds LunaSVG 2.3.9 with KOReader's two patches and extra sources, as KOReader v2026.07.2 does. KOReader's patches are under the AGPL 3.0, so the reader program as a whole is now distributed under the AGPL 3.0 instead of the GPL 3.0; Kore Ink itself does not change, since the reader is a separate program. **The owner chose this (2026-12-26):** "Use the AGPL 3.0".

**D83. Second round of fixes from the Boox, 2026-12-25.** The owner tested the first round on the Boox and listed seven more; details chosen without the owner, so they can be changed:
- **Clean is a full reset on epdd.** A white screen before the page (D79) was not enough there. `clean = flash` commits a black screen, then a white one, then the page, each held for `clean_hold_ms` so epdd has drawn it whole; every pixel is driven to both ends, as a full flashing refresh does. The Boox profile holds each for 900 ms, a guess to check on the device.
- **Cover sleep.** The device now sleeps once the sleep picture's clean has finished (the state's `cleaning`), not after a fixed 1.5 s that could cut a clean off half way. When it wakes while asleep under the closed cover, a wake the person did not make, it waits 1.5 s for the cover to open and otherwise sleeps again, instead of showing the page under a closed cover and staying awake.
- **Free Books in setup** adds Project Gutenberg and Wikisource (its export service's list of finished public domain books), saved without being read first (`check: false` in the OPDS plugin's setup answers), so they are added even when the network is not up during setup.
- **Passwords** have an eye at the end of the field that shows and hides what is typed (Phosphor `eye`, `eye-slash`).
- **Power** in quick settings shows Restart and Turn Off, through logind; shown only where the session may restart or turn off.
- **Default reader.** `koreink-mimeapps.list`, read for sessions whose `XDG_CURRENT_DESKTOP` is `KoreInk`, makes Kore Ink Reader the default for EPUB, then KOReader, and KOReader for PDF and comics, until the person chooses in Settings (docs/07).
- **Reader text size** is kept in KOReader's own unit, as the name it is kept under (`copt_font_size`, shared with KOReader in a book's notes) means to KOReader: pixels on a screen 600 pixels across, growing with the screen; 22 by default. A KOReader size of 22 was read as 22 points, nearly twice as large. Sizes in points from earlier versions are read as the same size, and setup's size step follows.
- **Wi-Fi in Settings** is looked for again while none was found, so it shows once NetworkManager comes up after the shell.

**D82. Updates from a file, 2026-12-25.** The owner asked for "a way for it to update from settings (for now it will ask for a file in the future it will pull from a url)". docs/20 puts system updates in version 2; this brings in only the file part, now. Details chosen without the owner, so they can be changed:
- **Where.** Settings > About > Update Kore Ink. Choose an Update File opens the folder picker, which also lists files named `koreink-update*.tar`. The page shows what the update replaces (each package, installed version to new one), then Install, or why it cannot be used. After installing, Start Again starts the shell again; the compositor's part takes effect when the session starts again. (Since D100, Start Again restarts the device.)
- **The update file** is a plain tar archive (or, since D89, a zip archive): the distribution's own packages, `update.toml` listing each package's name, version, file and SHA-256, and `update.toml.sig`, an RSA signature of that list. `scripts/make-update.sh KEY PACKAGE...` makes one from an abuild or dpkg-buildpackage build.
- **Which keys are trusted.** Keys in `/etc/koreink/update-keys/`, and on Alpine and Nura also the keys apk trusts in `/etc/apk/keys/`, so a key made with `abuild-keygen -a -i` on the device works with nothing more to set up. On Alpine apk also checks each package's own signature.
- **What it may install.** Only Kore Ink's own packages (names starting with `koreink`), only for the same package manager and processor, only packages already installed, and only newer versions: an update that would put an older version back is refused whole.
- **Root.** A small helper, `/usr/libexec/koreink/koreink-update`, started with polkit's `pkexec` (action `org.koreink.update.install`). It reads the file from standard input, so it never opens a path the person chose, unpacks it into a folder only root can write, checks everything again, and runs `apk add` or `apt-get install`. Until the shell has its own polkit password dialog (docs/18), a polkit rule lets members of `wheel` and `sudo` run it without a password; anyone else is refused. Removing `50-koreink-update.rules` makes polkit ask for an administrator's password, as docs/04 wants.
- **Safety.** Needs 40% battery, or 20% while charging, and three times the packages' size free. The device does not sleep while it installs (only an empty battery still turns it off). Nothing runs in the background: the helper runs only while an update installs (docs/08).
- **Later: a web address.** Where an update comes from is a `Source` in `koreink-update`. A web source downloads the same file, which then goes through the same checks.
- New packages needed: `polkit` and `openssl` on Alpine, `polkitd`, `pkexec` and `openssl` on Debian. Debian's package version now follows the Alpine release (`0.1.0+r3`), so updates can tell newer from older there too.

**D81. Typing fixes from the first run on the Boox, 2026-12-25.** Asked for by the owner after the first run; details chosen without the owner, so they can be changed:
- **Why fields were hard to open.** Tapping a field gave it the cursor and the keyboard came up, which made the Home window shorter, and Home drew its page again for the new size. The new page's field had no cursor, so typing went nowhere and the keyboard could go away again (seen under headless Kore Ink with squeekboard). Now a shorter window while a field has the cursor keeps the page as it is, and a page drawn again while the person types (a list that changed) keeps the cursor and what was typed in each field.
- **A tap anywhere on a field** puts the cursor in it, at the end, not only a tap on the text inside.
- **The keyboard never hides the field.** While it is up, Home shows the part of the page with the field and its name, moved in one step, never scrolled; a finger cannot drag it. Enter moves to the next field and the page follows; Enter in the last field puts the keyboard away and the whole page shows again.
- **A tap outside the fields puts the keyboard away**, also when it was opened with the keyboard button. The tap still does what it does.
- **Focus rings** are drawn on the focused control only. Typing with the on-screen keyboard turns them on, and they were drawn around every box that held the field.
- **`touch`** in the control socket and `koreinkctl touch` pretend a finger, so these can be tried without a touch screen.

**D80. Settings fixes from the first run on the Boox, 2026-12-25.** Asked for by the owner after the first run; details chosen without the owner, so they can be changed:
- **Sizes.** Normal is now what Small was: 90% of the designed size, for both the size of everything and Kore Ink's text size. Smallest (80%) and Small (90%) go down from it, Large, Larger and Largest (115%, 130%, 150%) up. They are kept under new keys (`everything_size`, `ui_text_size`), so a Small saved before is not read as the new, smaller Small. The shell sends its scale as a number (`set-size` with `scale`); the compositor keeps its own 100% when no shell has spoken, so tests and other front ends are unchanged.
- **Lists fill the page.** A paged settings page lays out its lists row by row and carries a list on to the next page, instead of moving whole groups; pages are laid out for real while filled. The Wi-Fi networks are one list rather than groups of four.
- **Library Covers** (Settings > Home and Reading): Small, Medium (default) or Large covers in the Library's grid, about 16, 21 and 28 mm wide. Large is the old size. (Made smaller in D86.)
- **Book Cover Alone**, a new sleep screen: the cover with no words over it, whatever Extra Information says (only an empty battery is still said).
- **Serif fonts.** Noto Serif and DejaVu Serif, which come with both distributions' font packages, are offered for Kore Ink and for books, so a serif is there even when none of the Google fonts is installed.
- **Editing a catalog.** Press and hold a source in the Catalog tab to see its actions. The plugin protocol grows two optional action fields (docs/13): `setup`, which opens the plugin's setup for that item (`setup` with `item`, fields filled in), and `confirm`, which makes the shell ask first. The OPDS plugin offers Edit Catalog (address, name, user; an empty password keeps the saved one) and Remove Catalog.
- **Reader spacing** (koreink-reader): Between Words, Side Margins and Top and Bottom are numbers with less and more, as Between Lines is, instead of Small, Medium and Large. Words go from 50% to 200%, side margins from 0% to 15% of the page's width, the top margin from 1% to 15% of its height with the bottom one a quarter of it. Earlier choices are read as the nearest number.

**D79. Fixes from the first run on the Boox, 2026-12-25.** The owner ran v1-canary on the Boox Go Color 7 Gen 2 and listed 20 issues. Screen and input fixes, chosen without the owner, so they can be changed:
- **Cleaning on epdd.** epdd picks a waveform from what changed and has no `clean` command yet (D46), so Kore Ink's full refresh, which commits the same pixels again, did nothing there: Clean in quick settings, the clean on waking and "clean every N pages" left ghosts and traces of the sleep picture. A profile may now say `clean = blank` (docs/03): a full refresh commits a blank screen, waits `settle_ms`, then commits the whole picture. The Boox profile says so. `koreink-adapter-epdd --clean` also passes on a clean asked for by hand, for when epdd takes the line. Clean in quick settings first closes quick settings, so the page under it is what gets cleaned; waking always asks for a clean.
- **Screen panel in apps.** The compositor kept an app's own colors but never used them, and the state reported only the settings for all apps, so under This App the panel showed no change. Now an app's own mode and colors are used while it is in front, and the state reports them as `app`; the panel shows them under This App.
- **Full-screen apps** get the whole output and the `Fullscreen` state; the shell hides the bar while one is in front.
- **Panels close when pressed outside**, from `press` events the compositor sends while a panel that takes the keyboard on demand is open.
- **Press and hold is a right click** on other apps' windows after 500 ms held within 2 mm, so their menus with Copy and Paste open (docs/04). Kore Ink's own apps and KOReader are left out, since they use press and hold.
- **`page-turned`**: an app tells the compositor it turned a page (the built-in reader does on every turn). It counts as a natural break, and the app's next picture is committed over the whole screen, so the margins and status line are redrawn with the text.

**D78. Packages and the session, 2026-12-24.** Choices made without the owner, so they can be changed.
- `packaging/debian/` and `packaging/alpine/APKBUILD` build three packages with the distribution's own Rust, offline: `koreink` (compositor, `koreinkctl`, `koreink-session`, the session file, panel profiles, page button files), `koreink-shell` (shell, OPDS plugin, themes, keyboard app files, English and Hebrew text) and `koreink-adapter-epdd`. `scripts/install.sh` places the files for both. The compositor is built without the nested window, which needs GL (D42). `packaging/README.md` says how to build them.
- The session file `koreink.desktop` runs `koreink-session`, a POSIX sh script that starts `koreink --backend kms --shell koreink-shell`, with `--adapter` for each installed refresh adapter (`koreink-adapter-*`, not the test one; a device package installs its adapter only where its driver runs). The compositor keeps both running as #6 does for the shell (`keep.rs`); `--adapter` is new here, and can be given more than once. This branch takes #6 in by a merge.
- Shell dependencies: GSettings with dconf, the desktop schemas, and fonts. Debian has Atkinson Hyperlegible; Alpine has no package for it, so there the shell falls back to Noto, with Noto Hebrew and Arabic for the base scripts (docs/15). Recommended: `sdcv` for dictionaries, `bubblewrap` for plugins, an on-screen keyboard, `koreink-reader` or KOReader, and `greetd`. Alpine has no Recommends, so these are left for the shell to offer.
- Checked here on x86_64 only: the packages build on Debian forky and Alpine 3.24, install, and start the compositor with the shell, which comes back after being killed. Packages for the Boox (aarch64) must be built on an aarch64 machine or the device, the same way. The Debian `Maintainer` line is a placeholder for the owner to fill.

**D77. Home pages, 2026-12-24.** Choices made without the owner, so they can be changed.
- Settings > Home and Reading starts with Home Page, whose value is the page chosen. The page follows `HomeSettings.png`: Book List and Current Book, each drawn small, the chosen one framed in the accent color, each marked Built In; then Sections, with a switch for Continue Reading and Recent Books, and Change the Order, which moves each section up or down. Morning Paper and Find More Home Pages are left out until pages from plugins come in version 2 (docs/20).
- Book List is the default and follows `Main.png`: Continue Reading, one wide row with the last opened book's cover, title and author, which opens it; then Recent Books with Search, a grid of four covers across, in pages, most recent first, then the newest never opened. Search opens the Library's search. The chart icon for Reading stats is left out, since that page is version 2.
- Where only one row of full-size covers fits, as on a 6-inch screen at the usual size, the covers are made smaller so that two rows fit, as in the design. Sizes are measured as the stylesheet draws them.
- Pressing and holding a book on either page opens its details in the Library (docs/10).
- The sections apply to both pages, in the chosen order; the Library row stays at the foot of Current Book. Settings are saved in `shell.toml` as `home_page`, `home_sections` and `home_continue_reading` and `home_recent_books`.

**D76. Recents, 2026-12-24.** Choices made without the owner, so they can be changed.
- Recents is a panel over the top of the screen titled Open Apps, as docs/04 asks: a plain list of the open apps with each one's icon, its window's title and the app's name, the one in front first and in bold, and Close beside each. Tapping a row brings that app to the front. At most eight rows are shown, then "And N more". There is no design picture for it.
- It opens with the `recents` action (Swipe Up from the Bottom and Hold, and Super+Tab) and closes with its X or the same action.
- For the simulator and checks: a shell step `ask:ACTION` does what a gesture's action asks, and the example `test_window APP_ID TITLE` opens a plain window to list.

**D75. Keyboard page and keyboard app, 2026-12-24.** Choices made without the owner, so they can be changed.
- Settings > This Device > Keyboard follows the `Keyboard` design: Keyboard App, Open When I Tap a Text Field, Size (Small, Normal, Large), Languages with Add, then Bluetooth and USB Keyboards and Try It. Keyboard App follows `KeyboardApp`: each installed keyboard app with a line about it, and None.
- A keyboard app is a file in `/usr/share/koreink/keyboards/` (`data/keyboards/`: squeekboard and wvkbd) with its name, command and the rows it follows. Only apps whose program is installed are offered. The shell starts the chosen one, starts it again when it ends with an error, and after three such ends uses Squeekboard and says so on the page. With None, Squeekboard still runs while no keyboard other than the device's own buttons is connected.
- Squeekboard keeps its settings in GSettings, so the page writes them there: `org.gnome.desktop.a11y.applications` `screen-keyboard-enabled` for opening on a tap, `sm.puri.Squeekboard` scales 0.85, 1.0 and 1.2 for Size, and `org.gnome.desktop.input-sources` for Languages (offered from 16 common layouts). At first start, where nothing was chosen, opening on a tap is turned on, as the design shows, and the languages are English, with Hebrew too in a Hebrew Kore Ink. The packages need `dconf` so these are kept, and `gsettings-desktop-schemas` (docs/plans/m3.md).
- Kore Ink's theme restyles Squeekboard through `~/.config/gtk-3.0/gtk.css`, between two marker lines, keeping anything else in the file: bordered keys in the theme's text and background colors, pressed keys inverted, as docs/15 asks for e-ink.
- Bluetooth and USB Keyboards chooses the system's layout, one on-screen language, or all of them switched with Alt and Shift. The compositor reads it from `~/.config/koreink/keyboard.toml` at start and takes it at once with a new `set-keyboard-layout` command.
- **Not yet:** Number Row and editing a layout's keys (KeyboardEdit) need layout files written for Squeekboard, so they are not shown; a language's page offers Move Up and Remove. The keyboard button in the bar works with Squeekboard's own service only, not wvkbd. Find More Keyboards waits for Get Apps (v2). The lock screen keyboard comes with users (v2).

**D74. Page Turn Buttons page, 2026-12-24.** Choices made without the owner, so they can be changed.
- Settings > This Device gets a Page Turn Buttons row, shown only when the device's data file lists page buttons, a device with keys is connected, or one was set up before. Its value says Standard or Reversed.
- The page follows the `Buttons` design: This Device and Remote. This Device shows a picture of the device with its buttons, the one for next page filled, and Turn the Device turns the picture a quarter turn clockwise to show which button turns forward then, as the compositor would decide. Under it are Follow How I Hold It, Reverse the Buttons and Set Up by Pressing. Remote has a Reverse the Buttons switch for each page turner that was set up, and Set Up by Pressing. A device without buttons of its own shows Remote alone. Set Up Buttons follows `ButtonsSetup`: the step, Step 1 of 2, the device's picture, and Cancel. Buttons on one edge are drawn in their order and spread out, since data files give their order more surely than their places. Choices go in `~/.config/koreink/buttons.toml` under the names docs/04 gives, keeping anything else in the file, and the compositor reads the file again (`reload-buttons`).
- Set Up by Pressing asks for next, then previous, on the same device. While it listens the compositor sends key presses to the shell instead of apps (`learn-buttons`), and stops by itself after two presses or a minute, so keys can never stay taken if the page is left some other way.
- For the simulator and checks: `koreinkctl key DEVICE CODE` pretends a key press, and `KOREINK_COMPATIBLE` (development builds only) pretends to be a device, such as `onyx,gocolor7-gen2`.
- **Not yet:** Hold a Button, Volume Keys Turn Pages and Wake with a Button (they need the compositor to do more), the picture of the device for Follow How I Hold It, and offering to share a new device's buttons as a data file.

**D73. Dictionaries to download, 2026-12-24.** Choices made without the owner, so they can be changed.
- The list is FreeDict's StarDict dictionaries, in `crates/koreink-shell/data/freedict.toml`, built into the shell. `scripts/freedict-list.py` makes it from FreeDict's database and reads each dictionary's licence in the TEI header of its source file on GitHub, where FreeDict keeps them. A dictionary whose licence could not be read there is left out: 77 are listed, all GNU GPL, GNU FDL or CC BY-SA, and the 272 left out are mostly ones FreeDict builds from Wiktionary through WikDict, whose headers are only inside the downloads. FreeDict has no Hebrew dictionary.
- Add a Dictionary follows the `GetDictionaries` design, with one change by the owner (2026-12-24): one Language choice in place of From and To (English at first in an English Kore Ink, any language otherwise), and the list shows every dictionary with that language on either side, its own words first. Then each dictionary with its licence and size, and Download or On Device, in pages, then Add from a File. The licence is named, not called a free licence, since docs/17 asks to show it.
- A download goes through the system's libcurl, as catalogs do (D53). It must have the listed size and SHA-512 before it is opened. The `.tar.xz` is unpacked in a new folder, and only plain files ending in `.ifo`, `.idx`, `.dict`, `.syn` (or their compressed forms) are taken out, each by its own name alone, so nothing in an archive can write elsewhere. The dictionary is then added as Add from a File does. New dependencies: `sha2`, `tar` and `lzma-rs`.
- **Not tested against FreeDict itself:** this environment cannot reach `download.freedict.org`. The download was tested against a local server with a test archive, using `KOREINK_FREEDICT_LIST` and `KOREINK_FREEDICT_BASE`, which exist only for the simulator and checks. Downloading one dictionary on the device is part of the visual check.

**D72. The Screen panel, 2026-12-24.** Choices made without the owner, so they can be changed.
- Quick settings' actions get Screen (a faders icon), which closes quick settings and opens the panel over the bottom of the screen. The `screen-panel` gesture action opens it too, and `light` and `dark` now turn the front light and dark mode on or off.
- The refresh modes are named for what they are for: Crisp (for pictures), Balanced (for reading), Fast (for scrolling) and Fastest (for drawing and video). On color panels, Color is Natural, Vivid or Gray, with Color Strength under Contrast. Sliders send their value once they stop moving.
- Full Clean Every steps through Off, 4, 6, 8, 10, 12, 16, 20, 30 and 50 pages. It sets the compositor's clean every N page turns through a new control command, `set-clean-every`, and the state now reports `clean_every`.
- With an app in front, Only This App or All Apps decides whether a change goes to that app alone. Only This App is the default, so a change made while reading stays with the reader.
- Found while building it: the compositor never sent frame callbacks to the shell's bar, panels and sheets, so a panel that changed while open did not draw again. It now does.

**D71. Dictionaries, 2026-12-24.** Choices made without the owner, so they can be changed.
- Settings > Home and Reading > Dictionaries (docs/17): the dictionaries on this device in lookup order, each with an arrow to move it up and On or Off; First for Books in English and in Hebrew, the two languages Kore Ink ships in; Similar Words Too; Keep a List of Words I Look Up, with Clear the List of Words.
- The settings are in `~/.config/koreink/dictionaries.toml`: `order` and `off` (lists of names), `similar` and `history` (true or false), and a `[first]` table from language code to name. A name is the dictionary's `bookname`. The built-in reader reads the file and looks words up with `sdcv`; this book's own order is KOReader's `preferred_dictionaries` in its notes file.
- Add a Dictionary has Add from a File for now: the folder picker of Book Folders, with a button that copies the StarDict dictionary in the folder shown (its `.ifo`, `.idx`, `.dict` and `.syn` files, compressed or not, never links) into `~/.local/share/stardict/dic`. Archives must be unpacked first.
- **Not yet:** the download list, since built (D73). Text size for definitions, Hunspell base forms, and the longest match for Chinese, Japanese and Thai are also not built yet.

**D70. Removing a book from CrossPoint Sync, 2026-12-24.** Asked for by the owner: Delete Now can also remove the book from CrossPoint Sync, the upgraded KOReader sync kept by the CrossPoint reader team.
- A second tick box, "Also Remove from CrossPoint Sync", off unless ticked, shown only while the built-in reader is signed in to a server that can forget a book. The reader notes that when it signs in (`extended = true` in `reader-sync.conf`, set when the server answers `/api/v1/progress`). Plain KOReader sync has no way to forget a book, so it gets no box.
- The reader keeps the account and the book's name on the server, so the shell runs `koreink-reader --forget-from-sync FILE` with the kept file before deleting it. The name comes from the file, so this has to happen first.
- If the server cannot be reached, the book is not deleted and the Removed page says so once, so the person can try again with Wi-Fi on.

**D69. Wi-Fi, 2026-12-24.** Choices made without the owner, so they can be changed.
- Wi-Fi goes through NetworkManager's D-Bus interface only (CLAUDE.md). NetworkManager keeps the passwords and joins saved networks by itself; the shell switches Wi-Fi on and off, lists networks, joins one and forgets a saved one.
- Quick settings starts with a Wi-Fi tile, shown only when the device has Wi-Fi. The bar shows the Wi-Fi icon while connected, as Top bar settings' "When on" would.
- Settings gets a Connections group with Wi-Fi. Its page: Wi-Fi On or Off, the networks in range (the one in use first, then saved ones, then by strength, one row per name, marked Connected, Saved or No Password), and Look Again. A network that needs a password asks for it in a message with the field; the network in use asks before forgetting it. A few seconds after joining, the page says whether it worked.
- `KOREINK_NM_BUS=session` points the shell at a NetworkManager on the session bus. The example `fake_network_manager` is one, with four networks, for the simulator and pictures; `wifi_probe` prints what the shell sees.
- First start has a Wi-Fi step after Language, on a device with Wi-Fi: the five strongest networks, a tap to join, the password field under the list for a network that needs one, and Skip to stay offline.
- **Not yet:** networks that need a user name (WPA Enterprise) or a sign-in page, and hidden networks.

**D68. Low battery, 2026-12-24.** Choices made without the owner, so they can be changed.
- The level is read from the kernel's `power_supply` class each minute, when the clock changes, and on waking, as the bar already does; docs/04 names UPower, which would add a service for the same number.
- Settings > Sleep and Battery has a Low Battery group: Low Battery Notices On or Off, First At (20%) and Again At (10%) in steps of 5, Again always lower. Each notice shows once until the device has been charged, at the bottom of the screen as in `LowBattery.png`, with Change This (opens that page) and Keep Reading. Not yet: waiting for a page turn while someone reads; the notice shows at once.
- At 3% the device shows the sleep picture with "Charge to continue" and turns off through logind 1.5 seconds later. This cannot be switched off. Apps get the usual signal to stop from the system, so readers save their place as they do on any shutdown. The power key does nothing meanwhile.
- In Hebrew, a percent sign written after an inserted number showed on the wrong side, because the number is isolated from the text around it. Hebrew messages put the sign before the number in the file, which shows it after the number on screen.
- Home's tabs keep their names when equal widths do not fit but each name at its own width does, as with Hebrew's אפליקציות, instead of turning into icons.

**D67. The front light, 2026-12-24.** Choices made without the owner, so they can be changed.
- Quick settings ends with Front Light and, where the device has a warm light, Warmth (docs/10). The lights are the kernel's `backlight` class, set through logind's `SetBrightness`, so the shell needs no special rights. Which light is warm is the setting `warm_light`, which a device's defaults give (docs/16), since code may not name devices.
- People see 0 to 100. The raw value follows a square curve, so the dim end, where eyes notice most, has more steps. Warmth shares the light: at 50 both lights are as bright as the light, toward 0 only white, toward 100 only warm.
- The light and warmth are kept in `shell.toml` and set again when the shell starts. The light goes off while the device sleeps and comes back as it was.
- The bar shows a sun while the light is on, as Top bar settings' "When on" would. Top bar settings themselves, and the `light` gestures, are not built yet.

**D66. The owner's first look at the pictures, 2026-12-24.**
- Version 1 ships English and Hebrew only, the languages the owner can check. The Japanese files are taken out of both apps (they are in the history). The two test languages stay, in development builds only.
- Names of things are in Title Case in English (docs/10, "Rules for every page"). Hebrew calls an author סופר.
- Rows in a group are split by straight lines, and a group's first and last rows follow its rounded corners, so rows no longer look like boxes stuck together. Switches and choices inside a row, such as On and Off or A to Z, keep a little space from the row's lines, and in Sort and Filter the choices of every row line up.
- **KOReader's notes:** removing a book and deleting it after 30 days never touch the `.sdr` folder beside it. Delete Now shows a tick box, off unless ticked, to also delete KOReader's notes for that book; the folder itself goes only when no other format's notes are left in it.

**D65. Sleep, the power key and the cover, 2026-12-24.** Choices made without the owner, so they can be changed.
- Settings > Sleep and battery sets Sleep after (5, 10, 15, 30 or 60 minutes, or Never) and, on a device with a cover sensor, whether closing the cover sleeps and opening it wakes. Settings > Sleep screen picks what stays on the screen: the book's cover, the page that was on, or blank, with Extra information (the book's title, how to wake, the battery and since when) in a box at the bottom.
- The compositor counts idle time and asks the shell once (`idle-sleep`); the power and sleep keys and the lid switch go to the shell too, and `koreinkctl sleep`, `cover open|closed` and `set-sleep-after` do the same by hand. The shell draws the sleep screen as a full-screen layer, then asks logind to suspend 1.5 seconds later, so the e-ink panel keeps the picture. It takes logind's power key, suspend key and lid inhibitor, so logind does not suspend first with the old screen on. Waking (logind's PrepareForSleep false, the power key or opening the cover) removes the sleep screen. Without logind, or where it cannot suspend, the screen still shows and only the panel stays on.
- Smithay 0.7.1 refuses a layer window that GTK hides and then commits with a zero size, and that closed GTK apps that hide a layer window (quick settings too). The compositor now gives such a surface all four anchors before the check, until Smithay fixes it.
- **Not yet:** low battery notices and turning off at 3% (the Low battery group stays hidden until then).

**D64. Size of everything, 2026-12-24.** Settings > Size of everything (docs/10) sets the compositor's output scale: Small 0.9, Normal 1, Large 1.15, Larger 1.3, Largest 1.5, through the control command `set-size`. The compositor offers `wp_fractional_scale_v1` and `wp_viewporter`, so GTK apps draw at the panel's own pixels and nothing is stretched; input, layout and gesture distances follow the scale. The shell keeps the setting in `shell.toml` and sends it when it starts, since the compositor keeps none. Settings pages that no longer fit are split into pages with Previous and Next, a group at a time, and a choice of five side by side becomes a list when the names do not fit. Not yet: Home, Library and Catalog at Larger and Largest are not checked page by page, and "offer a smaller size for that app only" is not built (App Size in the Screen panel since D102).

**D57. Sort and filter, status panel, removing with undo, 2026-12-24.** Choices made without the owner, so they can be changed.
- **Sort and filter** follows `LibrarySort.png` and is kept in the library database (table `prefs`), so each user has their own. The sort applies to the Title view and to collection pages; Opened keeps last opened first, author pages keep titles and series pages keep book numbers. Filters apply to every view, and "Showing: Reading" sits under the heading while one is on. For date and year sorts the two orders read Newest first and Oldest first instead of A to Z and Z to A, which would mean nothing there. **For your check:** the picture shows only A to Z and Z to A.
- Sort and filter's rows are as short as a touch target (9 mm) and its notes sit at the end of the line, as in the picture, so the whole page fits at 600 by 800. Choice rows everywhere now have padding only at the sides, with their words centered, like the pictures' rows.
- Languages in Show only are shown by the code in the book, such as `en`, until docs/15's language names are in a shared place.
- **Status** opens as a panel rising over Book details, with an icon for each status and the chosen one filled, as in `BookStatus.png`, instead of a Choice page.
- **Removing** asks once, then moves the file to `~/.local/share/koreink/removed/<fingerprint>/` and shows "Removed … Undo" on the page. Show only > Status > Removed lists those books with Bring back and Delete now; Delete now asks once. Books removed 30 days ago are deleted when the Library is next read. The book's row, status, collections and KOReader's `.sdr` folder beside it are never touched, so all of it is there when the same book comes back, also after it was deleted and downloaded again. A book brought back to a name that is now taken gets " (2)".
- Asking before removing is the Message template over the page; the question names the book.

**D56. The Library tab, first part, 2026-12-24.** Choices made without the owner, so they can be changed.
- Built from `Library*.png`, `SeriesBooks.png`, `BookDetails.png` and `AddToCollection.png`: the five views, author, series and collection pages, Book details with Read, Open with another reader, Series, Collections and Status, a book's collections with New collection, and Search over title, author, series and collection names.
- **Left for the next parts:** Sort and filter, removing a book with undo, the series page's Add books, Change the order and Rename (they are edits, v2 in docs/05), Time read until reading times are recorded, and Edit details (v2). The design's Sort and filter button is not shown until it works (docs/20).
- A tap on a cover opens the book; pressing and holding it opens Book details (docs/10). A series page row opens the book's details, as its arrow says. `--press hold:NAME` does the long press for screenshots, and `--press` ignores Fluent's invisible marks in names.
- Sorting uses GLib's collation keys for the person's language, with leading articles skipped by the book's language for English, French, German, Spanish, Italian, Dutch and Portuguese. Authors sort by their sort name, as in the picture ("Calloway, Ines"). Series numbers sort as numbers, so 1, 1.5, 2, 10.
- Collections are kept in `collections` and `collection_books` in the library database; a book's series is never changed by them. Making a collection uses the Message template over the page, as in the sample.
- The view names take the width they need rather than equal widths, so "Collections" is not cut short at 600 pixels.

**D55. The library and the Books tab, 2026-12-24.** Choices made without the owner, so they can be changed.
- **Library database:** `crates/koreink-library`, SQLite through `rusqlite` 0.38.0 on the system's SQLite (Alpine `sqlite-dev`, Debian `libsqlite3-dev` in the check containers), at `~/.local/share/koreink/library.db`. One row per book: details from the file, status, when it was added and last opened, and whether its file is there. A book whose file goes away keeps its row, so its status returns with it.
- **Fingerprint:** KOReader's own, `util.partialMD5` (MD5 of 1 KiB samples at 0, 1 KiB, 4 KiB and so on), so a book is the same book in KOReader, in KOSync and here. MD5 is a small module of its own, checked with RFC 1321's examples; it is not used for security.
- **Details and covers are read by the library itself** for EPUB (EPUB 3 and EPUB 2 with calibre's series) and CBZ (`ComicInfo.xml`, first page), with a small ZIP reader under size limits. Other formats get the file name as the title and the drawn cover. Thumbnailers (docs/00 reuse table) were left for other formats: an EPUB thumbnailer is often not installed, and the cover is one file inside the ZIP. Covers are kept in `~/.cache/koreink/covers` and scaled by averaging to the exact size shown.
- **Books tab follows `HomeCurrentBook.png`:** the last opened book with status Reading, wide with Continue, then Recent: four covers. docs/10's "Books grid" is the Library tab now (docs/19). When nothing has been opened, the heading reads New books and shows the newest books. The design's Library row waits for the Library tab, so it is left out for now.
- The book folder is scanned on a worker thread when Home is shown and when GIO's directory monitor reports a change, without polling. Nested folders are scanned but only the top folder is watched; a book added deeper shows on the next visit.
- Tapping a book opens it in the default reader and records the time; Not started and Paused become Reading, Finished and Did not finish stay (docs/10).

**D54. The Catalog tab, 2026-12-24.** Choices made without the owner, so they can be changed.
- Downloaded books go to `~/Books`, or `KOREINK_BOOKS`, until the Book folders setting exists. The shell checks the type and size and names the file from the plugin's name, made plain, never over another file.
- Plugins are found in `KOREINK_PLUGIN_DIR`, `~/.local/share/koreink/plugins` and `koreink/plugins` in each `XDG_DATA_DIRS` folder, one folder per plugin with its `plugin.toml`. Their folders are `~/.local/share/koreink/plugin-data/<id>` (mode 0700), `~/.cache/koreink/plugins/<id>` and `~/.cache/koreink/downloads/<id>`. A program named without a path is looked up on `PATH` when the plugin starts and bound into the sandbox.
- Each source has one thread of its own that starts its plugin and makes every call: bubblewrap ends a plugin when the thread that started it ends, so GIO's coming-and-going worker threads cannot be used for that.
- The Catalog tab is shown only when the OPDS plugin is installed (docs/20: only what works). "New in your sources" is left out until the index and `refresh` are built.
- An answer that arrives after the person left its page is dropped.
- `koreink-shell --press NAME` and `--type NAME=TEXT` act on controls by their names, three seconds apart, so screenshots can follow a path through the pages.

**D50. Owner's answers, 2026-12-23 (evening).**
- Downloads and new dependencies up to version 1 are approved: the serde_json upgrade, fonts for the language checks
  on Alpine, an SQLite crate, a D-Bus crate for NetworkManager, image decoding for covers, HTTP and OPDS crates,
  bubblewrap, packaging tools, and the built-in reader's repository with KOReader's engine. `font-dejavu` and
  gtk4-layer-shell are approved too. Each is still recorded here, with its size and license, when it is added.
- KOReader's first-start step writes its screen setting as color (open item 2 in `docs/plans/m4.md`).
- Q1: the first real device (M5) is the Boox Go Color 7 Gen 2 running Nura (postmarketOS's new name).
- Sign-offs: work goes on without waiting for them. The owner checks everything with a screen once, at the end,
  before merging. Owner reviews in `docs/05` are collected for that check rather than blocking the next item.
- Plugins: build only the OPDS plugin for now, and no other plugins (no RSS, storage or Anki samples) until the owner
  says so.
- The "New, small" row for `koreink::typing` in "New or reused" is approved.

**D53. The OPDS plugin, 2026-12-24.** M9's choices, made without the owner so they can be changed. The plugin is `crates/koreink-opds`, a Rust program with its `plugin.toml`, spoken to only through protocol 1.
- **Parser: neither crate.** `opds-client` 0.3.0 (MIT, 25 downloads) is asynchronous on reqwest and tokio, and its parsing and client code unwrap. `rustomize-opds` 1.3.1 (MIT, 61 downloads) maps XML onto fixed structs with serde-xml-rs, which refuses what it does not expect, and is mostly a feed writer. Both were first published on 2026-12-18. The plugin reads OPDS 1.2 with `quick-xml` 0.43.0 (MIT) into a small tree under limits, and OPDS 2.0 with `serde_json`. Addresses are resolved by a small RFC 3986 function, tested with the RFC's examples, instead of the `url` crate and its Unicode tables.
- **HTTP: the system's libcurl**, through the `curl` crate 0.4.51 without its bundled OpenSSL, so TLS, certificates and proxies follow the distribution and its security updates. ureq with rustls was the other choice; it adds a second TLS stack to keep current. The check containers get the libcurl development packages (Alpine `curl-dev` and `zlib-dev`, Debian `libcurl4-openssl-dev` and `zlib1g-dev`), covered by the owner's approval of the roadmap's downloads.
- **Protocol change:** `content` takes an optional `format`, one of the item's `formats` (media types), so the person can choose a format (docs/12). Without it the plugin picks EPUB, then PDF, then the feed's order. Made now, as M9 asks, before anything else depends on `content`.
- **Many catalogs, one plugin.** Each answered `setup` adds a catalog. The top of `list` is the catalogs, as folders with a Remove action. Changing a catalog's sign-in after a `sign_in` error is open; for now it is removed and added again.
- **No addresses in ids or page tokens.** Kavita puts its key in every path, and docs/12 keeps signed links out of the index. Item ids are the catalog id and a hash of the entry's own id; what each stands for is kept in the plugin's data folder, readable by the user only, like the catalogs and their passwords.
- **Sign-in** goes only to the catalog's own scheme, host and port, through redirects handled by the plugin. Over plain HTTP it is refused unless the host is on the local network (loopback, private ranges, link-local, `.local`), and there the person must turn on a switch that says the password is sent without encryption.
- **What is offered:** plain and open-access acquisition links to book file types. Buying, borrowing, samples, subscriptions, indirect acquisition (tickets) and OPDS-PSE page streams are left for later, as docs/12 says.
- **Limits:** a feed page 16 MiB and 10,000 entries, 1,000 pages in one folder, 8 redirects, a cover 10 MiB, a book 1 GiB. A downloaded file must start the way its type does, which catches sign-in pages sent instead of a book.
- **`index = "none"` for now.** Whether each catalog is copied whole (a home server) or only searched (a public catalog) is decided with the index and the Catalog tab.
- **Not yet:** suggested public-domain catalogs on the Add catalog page, after checking their terms. Checked against real Calibre-Web, Kavita and Komga, as `docs/plans/m9.md` records.

**D52. The whole plugin protocol is in version 1, 2026-12-24.** The owner's answer to the M8 "Does it fit?" step: build all of protocol 1 as `docs/13` describes it, so third-party plugins have every ability from the start, though OPDS stays the only plugin built for version 1 (D50). The protocol and its runner are in `crates/koreink-plugin`; the pages that host the other abilities (Settings > Plugins, home pages and sections from plugins, the reader's plugin buttons) stay in version 2 as `docs/20` orders them, unless the owner moves them too. Details `docs/13` left open, settled without the owner so they can be changed:
- Paging: `list` and `search` take `page` and answer `next`, a token to send for the next page, or null at the end. A page may carry its folder's `title`.
- `setup` answers `fields` (text, password, number, switch, choice), or a `code` and an `https` `url`, or nothing when done. Answers go back as `answers`.
- `action` answers `changed` items, `removed` ids and an optional `message`.
- `hello` also carries `langs` (all of them, in order), `dirs` (data, cache, download), `screen` and `dark`; `lang` and `dir` stay as in the example.
- Items may carry `formats`, `series`, `series_index` and `summary`, which OPDS has.
- The reader host also sends `choose` (the person picked an option or list entry) and `reader_event` for `book_opened`, `book_closed`, `looked_up`, `notes_changed` and `page_turned`.
- Translations in `plugin.toml`: `name.en` with `name.he`, or `name` with `name_translations = { he = "..." }`, since TOML cannot hold `name` and `name.he` together.
- `plugin.toml` may have a `[labels]` table of setting labels with translations.
- Without bubblewrap installed, plugins run unfenced and the host must say so (docs/12). Bubblewrap gets the system read-only, the plugin's own folder read-only, and its data, cache and download folders; the network is shared, as protocol 1 states the network and does not enforce it.
- The schema is `crates/koreink-plugin/schema/protocol-1.schema.json`, with test messages in `crates/koreink-plugin/tests/messages.txt`.
- The owner approved the download of bubblewrap for the check containers (Alpine `bubblewrap`, Debian `bubblewrap`).
**D51. Details settled while building the bar, 2026-12-24.** Small choices made without the owner, listed so they can be changed.
- `koreink-shell` with no `--sample` is the running shell. The bar and quick settings are two layer-shell surfaces on the top layer, through gtk4-layer-shell 0.9.0 (MIT) on the system library 1.3.0 (MIT). The bar keeps its height for itself, so apps get the rest; quick settings opens under it and covers the top of the app.
- The bar shows the clock, the battery percentage and the arrow. Wi-Fi, Bluetooth, airplane and front light icons are left out until the parts that report them exist, as `docs/20` asks ("Nothing half-working is shown"). The clock and the battery are redrawn once a minute, on the minute, together; nothing else wakes the shell.
- The battery is read from the kernel's `power_supply` class (`type`, `capacity`, `status`). `KOREINK_POWER_SUPPLY` points elsewhere for the simulator and tests.
- Quick settings shows what works today: Color (color panels only, through `set-color`), Dark mode, Fast mode (`set-mode fast` or `auto`), Clean and Rotate. Wi-Fi, Airplane, Sleep, Screen and the light sliders follow with NetworkManager, logind and the Screen panel. Escape closes it; tapping the bar again closes it too.
- Dark mode is saved in `~/.config/koreink/shell.toml` (`dark = true`), keeping anything else in the file. Changing it asks the compositor for one full refresh (`docs/11`).
- Gestures that belong to the shell reach it as `{"event":"ask","action":"quick-settings"}` lines on its `subscribe` connection (`docs/01`). They wait while nothing is subscribed.
- **The owner decided (2026-12-24):** the bar holds indicators only, as the design shows, and stays separate from the Home tabs. Home, the app's title, Close and the keyboard button show only after a swipe down from the top, at the top of quick settings; `docs/04` now says so. The keyboard button appears while an on-screen keyboard service (`sm.puri.OSK0`, squeekboard's) is running, and asks it to show itself. **Easy to change back:** the owner asked for this note in case the request was misunderstood. Before this, `docs/04` read: "Home, current app title, close, on-screen keyboard, clock, and status icons ... Tapping the battery side opens quick settings." The row is built in `app_row` in `crates/koreink-shell/src/shell.rs`, so moving it onto the bar touches only that and `Ui::bar`.
- The owner approved the downloads: gtk4-layer-shell and gtk4-layer-shell-sys crates (28 KiB; `gl` 0.14.0, Apache-2.0, appears in `Cargo.lock` only for docs.rs builds and is never compiled), and the development packages for the check containers (Alpine `gtk4-layer-shell-dev` 1.3.0-r0, 150 KiB with its library; Debian `libgtk4-layer-shell-dev` 1.3.0-1+b1, 156 KiB with its library).

**D49. Details settled while building M4, 2026-12-23.** Small choices made without the owner, listed so they can be changed.
- Themes are a module of `koreink-shell` (`crates/koreink-shell/src/theme/`), as `docs/01` places them; the built-in reader reads `theme.json`, so nothing else needs the code. Installed themes end in `.toml`, shared ones in `.koretheme`; both load.
- Plain's numbers are `docs/10`'s; its colors are the design's: accent `#1f3a5f`, a control that is on `#cccccc`. On black-and-white the accent is black.
- Shading amounts aim at a shown lightness of 62% (light), 42% (medium) and 25% (heavy), then take the nearest gray the panel shows with no dithering, found by mapping each gray through `inkmap`.
- Density scales spacing by 0.8 (compact) and 1.25 (roomy). Rows never go under the 9 mm touch minimum.
- In dark mode on black-and-white, the accent is white.
- Cut corners are drawn square, and dot, line and hatch shading are left to the components, until the themes that use them arrive in M7. Plain uses neither.
- Components use the classes listed in `crates/koreink-shell/src/theme/css.rs` (`ki-row`, `ki-tile`, and so on) and nothing else.
- gtk4-rs is built for the GTK 4.22 API (`v4_22`), the older of Alpine 3.24 (4.22.4) and Debian forky (4.24.1). `DesktopAppInfo` moved to a separate crate, `gio-unix`, in gtk4-rs 0.11, so apps are listed and started through the generic `gio::AppInfo`, which covers what the shell needs.
- Shell components and templates are methods on one `Ui` value in `crates/koreink-shell/src/ui/`, which also records each control's name for the label check. The sample page draws the bar inside the page; the running shell shows it as a layer-shell surface (D51).
- A Detail page's picture is 40 mm wide. A Message sits at the bottom of the screen with a thick border, its main button last, as in the design's Low battery picture. A Choice option's radio mark is drawn by the stylesheet, not an icon.
- When the Home tab names do not fit, every tab shows its icon and the selected one also its name. Fit is measured in the theme's font, so it follows text size and language.
- Kore Ink's own font for the sample shots is Atkinson Hyperlegible (`docs/15`), set with `--font`; on devices it comes from `org.gnome.desktop.interface font-name`.
- The owner approved downloading Phosphor icons 2.1.1 (1.4 MiB, checked against the npm checksum), and Atkinson Hyperlegible (0.1 MiB) and Noto Sans CJK (54.0 MiB) into the Debian check container.
- The owner approved adding `font-dejavu` (5.1 MiB) to the Alpine check container, so GTK has a font there (2026-12-23).
- The owner approved downloading gtk4-rs and its dependencies (at most 62 crates, 7.0 MiB) and the GTK 4 development packages for the check containers (Debian 90.4 MiB, Alpine 178.8 MiB).

**D48. Owner's answers for the M4 app trial, 2026-12-23.**
- The trial in `docs/plans/m4.md` is accepted: unmodified KOReader, GTK 4, GTK 3 and Qt 6 apps all work under Kore Ink, so M4 goes on.
- KOReader names its window `luajit`, because SDL uses the program's name. When the shell starts an app from its desktop file, it sets `SDL_APP_ID` to the desktop file's name (`koreader` for `koreader.desktop`), so per-app settings and the Apps page find it.
- The owner approved downloading KOReader, Papers, GNOME Text Editor, Mousepad and Kate into the Alpine test machine (108 packages, 167.4 MiB).

**D47. Details settled while building M3, 2026-12-23.** Small choices made without the owner, listed so they can be changed.
- Rotation numbers are how far the **picture** is turned clockwise on the panel. A tablet held a quarter turn clockwise shows the picture at 270. Wayland counts output transforms the other way, so 90 is sent as `_270`.
- Gestures: a swipe from an edge travels 10 mm; "and hold" is 500 ms; a touch on an edge that is not a gesture within 1 s goes to the app. Pixels per millimetre assume 300 per inch until panels report their size.
- `gestures.toml`: `edge-size = "small|normal|large"`, `gesture = "action"` lines, and `[app."<id>"]` sections with their own lines or `off = true`. Lines not understood are skipped and named in the log.
- The way out also works when an app turned gestures off: two swipes up from the bottom within 2 s are Home.
- Page buttons: data files are `/usr/share/koreink/buttons/*.toml` (format in `crates/koreink/src/buttons.rs`); entries at the same place are one physical button sending different codes. Devices that already send page keys are left alone, so their holds repeat as the app likes. Holding repeats after 600 ms, then once per finished refresh.
- `[match] driver` matches the name of the card's device or of its kernel driver in sysfs, so no card is opened to learn it. A profile that names a driver never falls back to another card.
- Smithay 0.7.1 sends a tablet's product ID where the vendor ID belongs; Kore Ink swaps them before Smithay sees them.

**D46. Owner's answers for M3, 2026-12-23.**
- M3 must fit the owner's Linux port for the Boox Go Color 7 Gen 2 (`~/boox-gc7g2-port`). There the panel is a KMS card, `onyx-epd` (1264×1680, damage clips), and the port's userspace daemon `epdd` drives the panel: waveforms, temperature, the CFA pick, its own automatic waveform choice, motion detection and a pen fast path. Per-app settings live in epdd's `apps.conf`.
- **Split on that tablet: "in between".** epdd keeps choosing the waveform of every update. Kore Ink owns what epdd cannot see: the per-app mode chosen in Kore Ink, which app is in front, and natural breaks (page turn, "full clean every N pages", app switch, going home, waking). A new `adapters/epdd` turns these into epdd commands. Kore Ink's own motion and settle rules are off there. The profile says so with `policy = driver` (`docs/03`, "Avoiding double processing"). epdd needs one small change in the port, a `clean` command on its user-writable app FIFO; Kore Ink does not edit the port.
- **Hints gain two optional fields**, `why` (`typing`, `motion`, `pen`, `menu`, `page`, `settle`, `wake`, `switch`) and `color` (true or false), so adapters can pick between waveforms of one class (DU or A2, GL16 or GCC16). The four classes stay. Adapters ignore fields they do not know.
- The owner approved downloading fcitx5, its GTK 4 module, Chinese and Japanese input, and squeekboard into the Alpine test machine (91 packages, about 241 MiB).

**D45. Details settled while building M2, 2026-12-23.** Small choices `docs/plans/m2.md` said I would settle and report:
- KMS keeps one dumb buffer on screen. A commit writes only the changed rectangles into it and passes them to the driver as `DIRTYFB` clip rectangles, which e-ink DRM drivers turn into partial refreshes and virtio-gpu into partial uploads. No second buffer and no page flips: an e-ink panel reads the buffer when told to.
- The KMS backend sits behind a `kms` cargo feature, on by default. Building it needs the libseat, libinput and libudev headers. `scripts/run-sim.sh` and `scripts/shot.sh` build without it, and fall back to the Debian container when the host lacks the other development files.
- `libudev` is a direct link of `koreink` (Smithay's udev backend). It is not a systemd library under D42: Alpine provides it from eudev. `scripts/check.sh` fails if any binary has `libsystemd` among its `NEEDED` entries.
- Profile choice, as in `docs/01`: `--panel`, else the first profile whose `[match] compatible` equals one of the device's `compatible` strings (most specific first), else one whose `[match] output` equals the connector name (such as `DSI-1`), else `generic-mono16`.
- Ctrl+Alt+F1 to F12 switch virtual terminals on KMS. When the seat comes back, the whole screen is mapped and committed again.
- `run-sim.sh` now runs apps on a simulated panel through the compositor (D40). The M1 test-sheet viewer is kept as `scripts/sheet-sim.sh`.
- The KMS test machine is built and run by `scripts/vm/build.sh` and `scripts/vm/run.py`: Alpine 3.24 with `linux-virt`, booted by QEMU with virtio-gpu, a virtual keyboard and tablet, and no network. Alpine's `seatd` package does not include `libseat`; the machine adds it.

**D44. Domain, 2026-12-23.** The owner owns the domain `koreink.org`. Nothing uses it yet: it is not in package metadata, the README or any code until the owner asks.

**D43. Versions after the first are named after trees, alphabetically.** The owner asked for this on 2026-12-23.
The first release after version 1 is finished gets a tree name starting with A, the next with B, and so on. The
owner picks the names. See "Release names" in `docs/20`.

**D42. Owner's answers for M2, 2026-12-23.**
- C9: the `docs/09` rule "no Kore Ink binary links to a systemd library" means **direct** links only. Kore Ink's own code never links or calls systemd and never needs it running. What the distribution's libinput and libseat link is the distribution's choice: on Debian they pull in `libudev1` and `libsystemd0`, on Alpine eudev and elogind. The check runs `readelf -d` on our binaries' own `NEEDED` entries.
- The KMS check runs in a QEMU virtual machine with a virtual GPU, booting a small Alpine image.
- Settled by me, reported to the owner: the nested window reuses Smithay's `backend_winit`. It needs GL, which is used only to show the finished mapped frame; windows are still combined with pixman. It sits behind a `nested` cargo feature, so device packages can leave GL out. The headless backend is new, as `docs/01` says. The test terminal is `foot`.

**D41. Details settled while building M1, 2026-12-23.** Small choices `docs/plans/m0-m1.md` said I would settle and report:
- Contrast slope tops out at 1.5, not 1.6: above 1.5 the curve gets darker as the input gets lighter near the ends.
- `mono` uses 4096 luminance bins, not 256, so dark gradients have no visible steps.
- `text_snap` is measured in reflectance, as a share of the black-to-paper range.
- `map` returns a `Result` and refuses frames whose stride or size does not fit the buffer.
- Test 6 is read as in `docs/02`: strict for grays and exact colors, within test 3's bound for dithered colored tiles.
- `Lut::cfa_drive_of` is public but hidden from the docs, only so tests can compare tables with the reference.
- `cfa` mapping remembers the result for the last 2048 source colors (exact, same output). This took a full frame from 123 ms to 41 ms on x86_64.

**D40. Owner's answers for M0 and M1, 2026-12-23.** The owner accepted the defaults in `docs/plans/m0-m1.md`:
- Rust: `rust-version = 1.96` (Alpine 3.24's rustc). CI builds with each distribution's own rustc in Debian 14 and Alpine 3.24 containers (`ci/`). Debian 13 is best effort through rustup.
- CI: GitHub Actions in the owner's own repository. aarch64 on native ARM runners, armv7 Alpine as a build-only job under qemu.
- Shared message code lives in one new crate, `koreink-text` (see "New or reused").
- Text for people in code is found by `cargo xtask check`. Log lines for developers stay English and are marked `// text-check: not for people`.
- `run-sim.sh` and `shot.sh` first work on `inkmap-cli` (M1), and switch to the compositor in M2.
- The inkmap API changes, the profile keys `paper` and `out.<ink>`, `dither = none`, and `Quality::Fast1Bit` are as now written in `docs/02`.

**D39. Three versions: Read, Live with it, More than reading.** OPDS moved into version 1, because cable transfer is later and people need an easy way to get books. See `docs/20`.

**D38. Rnote first, Xournal++ as the fallback, for handwriting.** Rnote is GTK 4 and Rust like Kore Ink, adapts to small screens, marks up PDFs and exports Xournal++ files. Its smoothness on e-ink is untested, so M5 compares both. Our own app is a later idea.

**D37. Changed book details stay on the device.** Files and servers are never changed by the editor. See `docs/19`.

**D36. For distribution packages, "Just me" means shown only to me.** apt and apk have no installs for one user. A second package system only for this would cost storage and updates. See `docs/08`.

**D35. Reading mode is a part of the user: a lock on their own session.** Not an account, and there is no guest account either. Both were tried on paper and dropped: a separate account needs shared folders for books and notes and a slow change to open a setting. The cost: Kore Ink enforces the lock, not Linux, so installing and changing users still need a password. See `docs/18`.

**D34. A PIN signs in, a password changes the device.** The PIN works only on the device's own screens, with few tries. See `docs/18`.

**D33. One plugin system, extended to the open book.** Plugins from Settings get a new `reader` ability in the same protocol. They ask the reader to
do things and never touch the engine, so the engine stays unmodified and a faulty plugin cannot crash a book. See `docs/13`.

**D32. KOReader's engine is never modified.** It is pinned to the commit each KOReader release uses, and a script moves it to the next. The owner
asked for upgrades to be easy. A test against six releases over three years needed one small change on our side. See `docs/07`.

**D31. Our own reader on KOReader's engine, replacing Kobalt.** `koreink-reader` is a separate program in its own repository. KOReader stays
the EPUB default until it is ready. A small test showed the engine works on its own. See `docs/07`.

**D30. Notes use KOReader's format.** Sharing the same files with KOReader is a setting, off at first, with a warning. Only one reader may have
a book open at a time. See `docs/07`.

**D29. App folders and a reMarkable bridge, but no emulation of vendor systems.** Apps can be copied over as a folder. See
`docs/16`.

**D28. Messages use Fluent files, and locale rules come from ICU4X.** Both are Rust code, so results are the same on
glibc and musl. See `docs/15`.

**D27. The reading font uses the existing `document-font-name` desktop setting.** No new standard is needed. See `docs/15`.

**D26. Icons are Phosphor, MIT licensed.** It has matching bold, filled and two-tone versions, which suit e-ink. See `docs/10`.

**D25. Per-app looks use standard app files with optional extra keys.** An ordinary app needs no changes, and one that
wants separate icons or a grayscale version can say so. See `docs/08`.

**D24. Reading time is measured by Kore Ink, from the outside.** It counts how long a reader is on screen, so it works
the same with every reader and reads no reader's private files. See `docs/10`.

**D23. Dark mode is a full second look, not an inverted picture.** Covers and pictures keep their colors. See `docs/11`.

**D21. Catalog** (first called Stacks) is the tab for getting books: OPDS catalogs, cloud storage and other sources, with one search over all of
them from a local SQLite index. Home pages and home sections are chosen in Settings, including ones from plugins.

**D20. License: MIT OR Apache-2.0.** The owner chose to start permissive. All planned built-in libraries
allow it. No GPL or AGPL code is linked or copied in. See `docs/14-licensing.md`.

**D19. The name is Kore Ink.** *Kore* (קורא, said ko-REH) is Hebrew for "reader" and echoes the English
"core". Always write both words in public text: other companies and a Linux program use "Kore" alone, and
"Kore Reader" would be confused with KOReader. In code, use `koreink`, never `kore`. The name still needs a
trademark check before release. Description: "a reading environment for e-ink".

**D18. Plugins have no screens, and apps cannot change Kore Ink's pages.** They are described, installed,
shown and removed separately. `docs/13` has the definition and a simple test.

**D17. Plugins deal in items and content, not in services.** Content can be a file or an article, can be
made on demand, can change and can expire. The shell turns articles into EPUB, so any reader opens them.

**D16. ACSM is left to third-party plugins.** The owner decided this after reviewing how CrossPoint
Reader does it. Kore Ink offers only the general `opens` hook and the default-reader setting.

## New or reused

| Need | Choice | New code? |
|---|---|---|
| Combining windows, mapping, refresh policy | `koreink` on Smithay | **New.** No existing project found does this |
| Nested development window | Smithay `backend_winit`, behind the `nested` feature (D42) | Reused |
| Real screens (KMS) | Smithay `backend_drm`, `backend_session_libseat`, `backend_libinput`, `backend_udev`, behind the `kms` feature (D45) | Reused |
| Gestures and page buttons | Pure matchers in `koreink`; settings files read with `toml_edit` (already in the build through Smithay's macros) | **New, small** |
| Pen | Smithay `tablet_manager` (tablet-v2) | Reused |
| Pen calibration, pressure curve and side button (D95) | `koreink::pen`: a least-squares fit and a few choices from `pen.toml` | **New, small** |
| Typing protocols and the keyboard's place on screen | Smithay `text_input`, `input_method`, `virtual_keyboard`, `wlr_layer` | Reused |
| On-screen keys through the input method's keyboard grab | `koreink::typing`, a thin layer in front of Smithay's `input_method` and `virtual_keyboard` handlers. Smithay 0.7.1 sends virtual keyboard keys past the grab | **New, small** |
| epdd on the Go Color 7 Gen 2 port | `adapters/epdd`: modes and breaks as lines for epdd's FIFO | **New, small** |
| Headless output | Small backend in `koreink`: fixed-size output and a timer | **New, small.** Smithay 0.7.1 has none |
| Color mapping | `inkmap` | **New** |
| Bar, library and apps pages, settings | `koreink-shell` | **New, small** |
| Bar and quick settings on top of apps | gtk4-layer-shell, on Smithay's `wlr_layer` (D51) | Reused |
| Shell widgets and drawing without a GPU | GTK 4 through gtk4-rs 0.11.5, Cairo renderer (`GSK_RENDERER=cairo`, checked on GTK 4.24.1) | Reused |
| Listing and starting apps | GIO `AppInfo` (desktop files, `Exec` lines), with `SDL_APP_ID` added (D48) | Reused |
| EPUB reader: engine | CREngine, KOReader's version, unmodified | Reused |
| EPUB reader: interface | `koreink-reader`, in its own repository | **New, medium.** The largest new part after the compositor |
| Dictionary lookup | `sdcv` with StarDict files | Reused |
| Running plugins | `koreink-plugin` crate, used by the shell and the reader | **New, small** |
| Unpacking plugin packages | `tar`, `lzma-rs`, and `flate2` with a small zip reader like `koreink-update`'s (D93) | Reused, zip reader is **new, small** |
| PDF, comics, other formats | KOReader | Reused |
| Installing apps: page to browse and install | `koreink-shell` | **New, small** |
| Installing apps: the real work | PackageKit on Debian, apk-polkit-rs on Alpine | Reused |
| Book covers | Installed freedesktop thumbnailers | Reused |
| Themes | `koreink-shell`, generating GTK CSS | **New, small** |
| Index for searching every source | SQLite with FTS5, through `rusqlite` | Reused |
| Cleaning article HTML | An existing Rust crate, such as ammonia | Reused |
| Cloud storage | rclone, behind one small plugin | Mostly reused |
| OPDS | Bundled plugin on an existing Rust crate, if one is good enough | **New, small** |
| Choosing a default reader | freedesktop default apps (`mimeapps.list`) | Reused |
| On-screen keyboard | squeekboard, or another the person picks | Reused |
| Editing keyboard layouts | A page in `koreink-shell` that writes squeekboard's own layout files | **New, small** |
| Icons | Phosphor (MIT) | Reused |
| Message files | Fluent (`fluent-bundle`) | Reused |
| Loading messages, language fallback, test languages | `koreink-text`, used by every Kore Ink program | **New, small.** `fluent-pseudo` was checked and not used: its text grows about 30%, not 40%, and it leaves vowels unaccented |
| Repository checks: license lines, text in code, message files | `xtask` | **New, small** |
| Dates, numbers, sorting | ICU4X (`icu`) | Reused |
| Typing Chinese, Japanese, Korean and others | fcitx5 | Reused, optional |
| Handwriting | Rnote, or Xournal++ if it works better on the real panel | Reused |
| Wi-Fi, Bluetooth, power, brightness | NetworkManager, BlueZ, logind or elogind | Reused |
| Signing in and starting without a password | greetd, with a small greeter made from the shell's components | Reused, greeter is **new, small** |
| Making and changing users | AccountsService | Reused |
| Asking for permission | polkit, with a password dialog in the shell | Reused, dialog is **new, small** |
| Updates from a file (D82) | `koreink-update`: checks the file and runs apk or apt as root through `pkexec`; signatures checked with `openssl` | **New, small** |
| Updates from koreink.org (D90) | A signed list of update files on the site, read with the shell's own HTTP code (libcurl) and installed by `koreink-update`; the site's repositories made by abuild, apt-ftparchive and GPG | **New, small** (the list and the scripts) |
| Apps page following installs and removals (D101) | GIO's `GAppInfoMonitor`, which watches the desktop file folders with inotify | Reused; the one redraw after a burst is **new, small** |
| Normal and testing updates (D97) | The same list, scripts and helper, with a second list under `testing/`; `pages.sh` keeps both on the `pages` branch | **New, small** (the choice and `pages.sh`) |
| Reading time, status, dates, history, covers and the sleep journal from the sync server (D91) | CrossPoint Sync's routes through `koreink-sync`'s client; `synced`, `history` and `totals` tables in `reading.db` | **New, small** |
| Phones and computers over KDE Connect (D130) | `koreink-connect`, on `kdeconnect-proto` (MIT, rustls) if it passes review; files from phones through rclone's SFTP; a second screen through FreeRDP, run as an app | **New, medium** (the program and its pages) |
| Who an app is shown to | `koreink-app-scope`, through polkit | **New, small** |
| Checking a PIN | `koreink-pin`, called by Linux's `pam_exec` | **New, small.** Security-sensitive, needs outside review |
| Notifications, file manager, terminal | Whatever the distribution offers | Reused |
| Pen and touch | libinput, libwacom | Reused |
| Mouse and touchpad: cursor pictures, pointer settings (D96) | The system cursor theme through `xcursor`; libinput's own settings | Reused; drawing the cursor and the edge push are **new, small** |
| Refresh adapter or presenter bridge | One per device, only when needed | **New, small** |

niri and cosmic-comp were considered as a base. Both draw with the GPU, and both are built around
moving, animated windows, so changing them would mean carrying a large fork.

## Open questions for the owner

| # | Question | Default if unanswered | Needed by |
|---|---|---|---|
| Q1 | ~~Exact Boox and Kindle models?~~ Answered in D50: Boox Go Color 7 Gen 2 on Nura | Simulator only | M5 |

## Prior art to look at first

- **PineNote images** already run Sway or GNOME with a D-Bus service that controls the e-ink
  driver. Learn from their refresh handling: <https://git.sr.ht/~hrdl/pinenote-dist>,
  <https://git.sr.ht/~phantomas/pinenote-service>
- **WinkShell**: scripts for wlroots compositors on e-ink, Sway only. Linked from
  <https://pine64.org/documentation/PineNote/Development/Apps/>
- **epd-wm**: unfinished Wayland compositor for IT8951 panels. It drives the panel directly
  and bypasses the kernel, the opposite of R4: <https://github.com/dj311/epd-wm>
- **Nura on Kobo Clara HD** (Nura is the new name of postmarketOS since September 2026): its wiki says a patched mainline kernel exposes the
  panel as a DRM device: <https://wiki.postmarketos.org/wiki/Kobo_Clara_HD_(kobo-clara)>

What Kore Ink adds: panel-aware color mapping for color e-ink, inside the compositor, together
with a refresh policy and a shell designed around it.
