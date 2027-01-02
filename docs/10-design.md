# 10 Design framework

## Toolkit

**Plain GTK 4 from Rust (gtk4-rs), with one shared stylesheet, and no libadwaita.**

- It has touch, on-screen keyboard, accessibility and right-to-left text already, and is in both
  Debian and Alpine.
- libadwaita is left out because its look depends on soft grays, rounded shadows and animated page
  changes, all of which are poor on e-ink.
- Use the Cairo renderer (`GSK_RENDERER=cairo`) so no GPU is needed. Confirm at the start of M4 that
  the chosen GTK version still supports it well. The compositor sets it for the shell and every app
  started from it (D103), but only where apps cannot draw with a GPU (D105).

### Why not Qt

Qt was compared when a Qt reader was planned. The same 20-row settings page added 18 to 19 MB of memory with GTK 4, 17 to 18 MB with Qt Widgets,
and 38 MB with Qt Quick, measured with software drawing on an x86_64 PC. Qt Widgets has no usable safe Rust bindings. The built-in reader is now
GTK too, so one toolkit covers everything we write.

GTK's own widgets are used only through the components below, never placed directly on a page.

## Page frame

Every shell page has the same four parts, so only the body changes between pages.

```
+------------------------------------------+
| Bar      time          Wi-Fi  battery    |
| Title row    back | title | one action   |
| Body     fits the screen, never scrolls  |
| Footer   < Previous   2 of 5    Next >   |
+------------------------------------------+
```

The footer is hidden when there is one page. On Home, the title row holds four tabs, Books, Library, Catalog and Apps, and a
settings icon at the right end. If a language or a large size does not fit, use the tabs' icons with the name under the current one. The tabs sit together in
one rounded panel with lines between them, like a list group. The selected one has a thick underline, not a solid fill,
which would leave ghosts. On other pages the back arrow and title sit in the same kind of panel.

## Six templates

| Template | Used for |
|---|---|
| Grid | Books, Apps |
| List | Settings, recents, search results, Get apps, Wi-Fi networks |
| Detail | One book, one app, one setting that needs explaining |
| Choice | Pick one: default reader, font, rotation. Applies at once, no Save button |
| Panel | Quick settings, covering the top part of the screen |
| Message | Confirm, error, progress. At most two buttons |

A new screen must use one of these. Adding a seventh needs a reason in `docs/00`.

## Components

Button, icon button, tab, list row, cover tile, app tile, switch, stepper, text field, page footer,
progress text.

- **Switch** shows the word On or Off, not only a position or color.
- **Slider**, thin and continuous, for front light and warmth only. The light follows the finger at once. The
  screen redraws only the slider's own strip, in `fast` class, at most 5 times a second, then once cleanly on release.
- **Tile**: a boxed on/off control with icon, name and state. Shaded means on. Text and icon turn black or white,
  whichever has more contrast with the shade on this panel. This applies to everything that is shaded when selected.
- **Stepper** (minus, value, plus) for other numbers.
- **List row**: label, current value, then an arrow if it opens another page.
- **List group**: related rows always sit together in one bordered, rounded panel, never as loose lines across the page.
  Row padding is 3 mm. Lines between rows are half the border width, at least 1 pixel. The group's heading sits above
  the panel. A single row gets its own panel. Groups are at least 3 mm apart.
- **Progress** is text such as "Installing, 40%". No spinner.

## Sizes

These are the values of the default theme, Plain. Themes may change corners, borders, shading and
density within the limits in `docs/11`.

Sizes are physical, converted using the panel's real ppi, so 6 and 13 inch screens feel alike.

| Token | Value |
|---|---|
| Touch target | 9 mm minimum |
| List row | 11 mm |
| Page margin | 5 mm |
| Gap | 2.5 mm, or 5 mm between groups |
| Border | 0.25 mm, at least 2 pixels |
| Corner | 1.5 mm on boxes, buttons, tiles, covers and panels. Full-width lines stay straight |
| Text | 10 pt body, 13 pt title, 8 pt captions |
| Text weight | Regular and bold only |

The person's text-size setting scales all text. Rows grow and pages hold fewer items. The grid picks
its number of columns from the width: a cover is about 28 mm wide on Home, and in the Library as Settings > Library Covers says: about 10, 13 (the default) or 19 mm (D86, D87). A short row keeps its covers' size and starts at the reading side.

## Icons

**All icons come from Phosphor** (<https://phosphoricons.com>, MIT, npm package `@phosphor-icons/core`, 2.1.1 used in the
design). Do not draw, trace, edit or generate icons. If an idea has no icon in the set, use words.

| Version | Used for |
|---|---|
| Bold | Everything up to 6 mm: top bar, tiles, rows, buttons |
| Regular | Larger than 6 mm |
| Fill | A state that is on, such as airplane mode, and the half circle for dark mode |

| Idea | Icon | Idea | Icon |
|---|---|---|---|
| Settings | `gear-six` | Sources | `books`, `globe`, `cloud`, `hard-drives` |
| Wi-Fi, off | `wifi-high`, `wifi-slash` | Reading stats | `chart-bar` |
| Bluetooth, off | `bluetooth`, `bluetooth-slash` | Search, sort | `magnifying-glass`, `sort-descending` |
| Airplane | `airplane` | Back, forward | `caret-left`, `caret-right` |
| Front light, warmth | `sun`, `sun-horizon` | Clean, rotate | `broom`, `device-rotate` |
| Power | `power` | Show and hide a password | `eye`, `eye-slash` |
| Sync | `arrows-clockwise` | Pen calibration cross | `plus-circle` (regular, larger than 6 mm) |
| Color, dark, fast | `palette`, `circle-half`, `lightning` | Sleep, screen | `moon`, `device-tablet` |
| Status | `book`, `book-open`, `pause-circle`, `check-circle`, `x-circle` | Close, add, less | `x`, `plus`, `minus` |
| Home tabs when names do not fit | `book-open`, `books`, `globe`, `squares-four` | Open and close quick settings, check | `caret-down`, `caret-up`, `check` |
| Gestures (D134) | `arrow-down`, `arrow-up`, `arrow-circle-up`, `arrow-elbow-right-up`, `arrow-elbow-left-up`, `caret-double-down`, `caret-double-up`, `hand-tap`, `arrows-vertical` | Clock, battery, front light off (D134) | `clock`, `battery-full`, `battery-high`, `battery-medium`, `battery-low`, `battery-empty`, `sun-dim` |
| Keyboard layout editor (D134) | `caret-left`, `caret-right`, `plus`, `trash`, `globe` (the language key) | | |
| Notifications (D136) | `bell` (the top bar, and a banner without its app's icon) | | |
| Screenshot (D112) | `camera` (quick settings) | | |
| USB (D113) | `usb` (the page while a computer has the books) | | |

Shipped: Phosphor 2.1.1, bold weight for all of the above, fill weight for `airplane` and `circle-half`, regular weight for `plus-circle`. The files are in
`crates/koreink-shell/icons/`; adding an icon means copying it from the same release.

- Ship only the files used, as symbolic icons in a GResource, so they take the text color. Pin the version and list the
  notice in `THIRD-PARTY.md`.
- Mirror `caret-*`, `sort-*` and other direction icons in right-to-left languages. Never mirror clocks, media or logos.
- Real apps bring their own icons (`docs/08`). The app icons in the design are stand-ins made from this set.

## Color

Black on white by default. One accent, dark blue, marks the selected item on color panels, always
together with a bold label or thick border. Book covers and app icons keep their own colors, mapped
by `inkmap`. The default theme has no other colors and no grays.

Dark mode is described in `docs/11`. Covers are not inverted.

## Size and labels, for everyone

**Size of everything** (Settings > Text and size): Smallest 80%, Small 90%, Normal, Large 115%, Larger 130%, Largest 150%, all of Normal, which is 90% of the designed size (D80). It makes buttons, icons and text larger together, in Kore Ink and in apps, with a sample that changes at once. Kore Ink's text size alone (Fonts) steps the same way from a Normal of 90%.

- It is the compositor's scale (`fractional-scale`), so apps follow it without changes. Text size in Fonts is separate and only for text.
- Normal already meets the 9 mm touch minimum on every device. Small may not, and says so.
- Pages hold fewer items at larger sizes. Nothing is cut off or overlaps. If an app cannot fit, offer a smaller size for that app only.
- Books keep their own text size.

**Labels, from the first page built.** The screen reader comes later (`docs/05`), but adding labels afterwards means touching every page again.

- Every control and every meaningful picture has a role and a name in the person's language, through GTK's accessibility interface. Names say what it does: "Next page", not "arrow".
- State is part of it: On or Off, selected, 3 of 5, 42%.
- Decorative pictures are marked as such. A book cover's name is the title and author.
- The order for moving through a page matches the reading order, and every action also works without gestures.
- Plugins must give a name for each item. An item without one is refused.
- **An automatic test opens every page and fails if any control has no name.**

## Home pages

Settings > Home page chooses what the Books tab shows:

| Page | From |
|---|---|
| Book list (default) | Built in |
| Current book: large cover, Continue, four recent books, Library | Built in |
| Any page offered by an installed plugin, such as a morning paper | Plugin (`docs/13`). In Reading mode, only if it opens no app |

The same screen turns **sections** on or off and orders them: Continue reading, Recent books, and one from each plugin
that offers it. If a plugin is removed or fails, Home falls back to Book list and says so once. The Books tab shows
recent books only. All books are in the Library tab (`docs/19`).

## Home: Catalog tab

Where books come from. Each place is called a **source**, so that "catalog" is not used for two things. *Discover* and
*Browse* are the alternatives if testing shows people do not understand the name.

1. **Search every source**, answered from the local index (`docs/12`).
2. **Sources**: name, kind, number of books, when last updated, or Offline. Add source.
3. **New in your sources**: four recent covers.

Search results merge copies of the same book and list every source that has it. Each result shows Download, a percentage
with Stop, or On device. The page says when the lists were saved.

## Home: Books tab (Book list)

The first thing people see. From top to bottom:

1. **Continue reading:** the last opened book, wide, with cover, title and author. One tap opens it.
2. **Books grid:** cover and title, most recent first. Search and Sort in the title row.
3. **Footer.**

- Files come from `~/Books` and folders added in Settings, including nested folders. Watch folders
  with inotify, without polling.
- Tap opens the book in the default reader. Long press opens its Detail page: open with another
  reader, remove from device (asks whether to keep notes, `docs/07`), file information.
- No cover: draw the title and author in a bordered box.
- Titles and authors are cached. A new book appears on the next visit, or after one redraw.
- **Reading progress is not shown at first.** Each reader stores it differently. Add it only if a
  simple shared way appears.
- Empty state: how to copy books over, and a button to pick a folder.
- A small chart icon beside Sort opens Reading stats.

## Book status

On the book's details page. Tapping the Status row opens a panel with five choices, one selected:

| Status | Stored as | Set by |
|---|---|---|
| Not started | `not-started` | The default |
| Reading | `reading` | Opening a book that was Not started. Opening a Paused book asks nothing and also sets Reading |
| Paused | `paused` | The person |
| Finished | `finished` | The person, or a reader that reports it |
| Did not finish | `did-not-finish` | The person |

- Kore Ink never guesses Finished. Opening a Finished or Did not finish book leaves its status alone.
- Continue reading shows the last opened book with status Reading. Paused, Finished and Did not finish books leave it.
- The Sort menu on Books can also show only one status.
- Time spent on a book counts in Reading stats whatever its status. Did not finish never counts as finished.
- A book is known by a fingerprint of its content, so moving or renaming the file keeps its status.

## Reading stats

Opened from the Books tab or Settings. A choice of Last 7 days, 4 weeks or This year, then:

1. Three numbers: time read, books finished, days read.
2. One bar chart: minutes a day, minutes a week or hours a month. One color, with the chosen bar darkest. Tapping a bar
   shows its value. The current period is chosen at first. No goals, streaks or badges.
3. The books read most in that time, with time read and whether each was finished.

**How it is measured**, without asking any reader:

- The shell knows which book it opened and in which reader. The compositor knows when that window is on screen.
- Count time only while the reader is on screen and the device is awake. After 5 minutes without touch, key or pen, stop,
  and do not count more than the first 2 of those minutes.
- If the person opens a second book inside the reader, Kore Ink cannot see it. The time goes to the first book. Readers
  may report the open book with `koreinkctl reading <file>`; the built-in reader does.
- **Finished** counts books whose status was set to Finished in that period (see Book status).
- "Days read" counts days with at least 1 minute.

**Storage:** `~/.local/share/koreink/reading.db`, SQLite. One row per sitting: book, start, seconds. One row per
status change: book, status, time. It is written when a
sitting ends or the device sleeps. It never leaves the device, and plugins cannot read it. Settings can turn it off, export it
as CSV, or delete it. Pages read, speed and progress are left out because only the reader knows them.

## Home: Apps tab

Apps only, never plugins. A grid of icons and names, alphabetical, with Get apps in the title row. Icons may use shading and
color (`docs/08`). Long press opens the Detail page: open, light or dark, color or gray, screen mode, gestures, battery
use, uninstall.

## Home: Settings tab

One list, two levels deep at most. Each row shows its current value, so most questions are answered
without opening it.

| Group | Rows |
|---|---|
| Home and reading | Home page, default reader, book folders |
| Screen | Front light, warmth, screen modes, sleep screen, top bar, theme, color, dark mode, text size, rotation |
| Pen, touch and buttons | Pen (`docs/06`), gestures (`docs/04`), page turn buttons (`docs/04`) |
| Connections | Wi-Fi, Bluetooth, Phones and Computers (KDE Connect, `docs/22`) |
| Text and size | Fonts: Kore Ink's own font, bold and size, and the font for books and articles (`docs/15`). Size of everything |
| Reading and plugins | Dictionaries (`docs/17`), reading stats, plugins with On or Off, find more |
| Device | Users (`docs/18`), apps: who new ones are for, battery use, updates (`docs/08`), language, keyboard (`docs/15`), sleep and battery, storage and time, about and updates (`docs/04`) with licenses (`docs/14`) |

- A row appears only when the device supports it: no Color row on a black-and-white panel, no Pen row
  without a built-in pen, no Page turn buttons row without buttons.
- Panel profile and test patches live under About > Advanced.
- Reader settings such as margins stay inside the reader. The reading font is offered to readers, which may ignore it.

## Quick settings panel

From top to bottom:

1. **Tiles** that switch something on or off: Wi-Fi, Bluetooth, Airplane, Color, Dark mode, Fast mode. On is
   shaded with one real gray level of the panel, with a bold name and the word On. Off is unshaded, with the
   word Off. Tiles for missing hardware are left out. Airplane mode turns Wi-Fi and Bluetooth off.
2. **Actions**, without a box so they do not look like tiles: Clean, Rotate, Sleep, Screen, which opens the Screen panel,
   Sync, which syncs now and says how it ended, shown while signed in with sync on (D84), and Power, which shows
   Restart and Turn Off to choose from, so a stray tap does nothing (D83). Power shows only where logind lets the
   session restart or turn off.
3. **Sliders** at the bottom, near the thumb: Front light and Warmth.

## Screen panel

Opens over the bottom of any app, so the effect on the page stays visible. Refresh mode, Pen Drawing, Faster Pen, App Size, color
mode, contrast, color strength, full clean every N pages, and whether this applies to the current app or all apps.
Color rows appear only on color panels. App Size shows only for the app in front, under This App. Terms and effects are
in `docs/02` and `docs/03`; Pen Drawing and App Size are D102; App Size goes up to 300% (D104);
Faster Pen is D108 and is for the whole device, under This App and All Apps alike. Every setting here is kept by the shell and set
again when Kore Ink starts, so an update or a restart changes none of them (D114).
Use the GPU When Next Opened (D109) shows under This App, on devices whose GPU works.

## Sleep screen settings

- **Picture:** book cover, my picture, the page I was on, or blank. A small preview shows the result.
- **Cover on the screen:** for the cover, how it fills the screen: **Fill, Cut Edges** (the default), **Whole Cover**,
  **Stretch** or **Own Size** (D84). A book with no cover picture gets the drawn cover, which follows the same choice
  (D85). For my picture the same choice is called **Picture on the screen**, with **Whole Picture**.
- **My picture** ("A Picture of My Own", D85): chosen from a file, and a copy is kept so it stays when the file is
  moved. "New picture each time" (a folder) is still to come. Pictures are mapped with error diffusion where the panel
  does that, since they are drawn once.
- **Extra information:** one switch, then book title, how to wake, battery, and when it went to sleep. There is no
  clock, because the picture cannot change while the device sleeps.
- "The page I was on" leaves the text readable by anyone nearby. Say so beside the choice.

## Top bar settings

Settings > Screen > Top bar chooses what the bar shows, with a live preview. Airplane mode, Bluetooth, Wi-Fi and
front light: Always, When on, or Hidden. Clock: Always or Hidden, and 24-Hour or 12-Hour (with AM and PM). Battery: Percent, Icon, Both (a
battery with the number inside) or Hidden. An icon that is
off has a line through it; the airplane is an outline when off and solid when on. Tapping the bar always opens quick
settings, even when every item is hidden.

## Rules for every page

- A tap gives a visible response at once (inverted control), then one redraw with the result.
- Nothing appears late or moves. If data is not ready within 300 ms, show the page with text such as
  "Looking for networks" and redraw once.
- Every action can be done by touch alone, and by keyboard.
- Text is plain and short. No page has more than one bold main action.
- In English, names of things are in Title Case: tabs, page titles, group headings, rows, buttons, tiles and choices,
  such as Default Reader and Sort and Filter. Small words (a, and, of, the, to and the like) stay lower case in the
  middle. Sentences, notes under a choice, hints in an empty field and messages stay in sentence case (the owner,
  2026-12-24).

## Acceptance checks

- [ ] Each template is viewed at 6, 7.8 and 10.3 inch sizes, portrait and landscape
- [ ] Each page is viewed in mono16, cfa, cfa with color off, and dark mode
- [ ] Largest text size: nothing overlaps or is cut off
- [ ] A library of 2,000 books opens in under 1 second after the first scan, in the simulator
- [ ] Shaded tiles have at least 4.5:1 contrast on every panel profile, light and dark
- [ ] A 30-minute sitting with one sleep in the middle is counted within 1 minute, in the built-in reader and in KOReader
- [ ] Changing a setting causes one redraw, limited to the changed row where possible
- [ ] A person who has not seen Kore Ink can open a book, change the front light and connect to Wi-Fi
      without help
