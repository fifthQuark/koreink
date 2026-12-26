# How koreink-shell works

`koreink-shell` is everything people touch in Kore Ink apart from apps: the bar, quick settings, the Home tabs
(Books, Library, Catalog, Apps, Settings), first start, the sleep screen and the Screen panel. It is a GTK 4
program in Rust. This page is the map; the design behind each part is in `docs/` and named at the top of every file.

## Where it sits

```
koreink (compositor) ── control socket ──> koreink-shell ── starts ──> apps, readers, plugins
   │ draws every window to the panel           │ draws its own windows as layer-shell surfaces
   │ reads touch, keys, the cover              │ talks to NetworkManager, logind, epdd's light
   └ asks the shell: sleep, quick settings     └ keeps its settings in ~/.config/koreink
```

- **The compositor** (`crates/koreink`) owns the screen and input. It starts the shell, maps every frame to the panel
  and decides how each refresh is done. It keeps almost no settings of its own: the shell sends them at start (sleep
  time, size of everything, clean every so many page turns).
- **The control socket** (`$XDG_RUNTIME_DIR/koreink.sock`, `docs/01` "Control socket") is how the two talk: one JSON
  object per line. The shell sends commands (`refresh`, `set-mode`, `focus`, `set-size`...) and keeps one
  `subscribe` connection open, on which the compositor sends its state whenever it changes (panel, rotation, windows,
  the cover, whether a clean is running) and asks for things (`ask quick-settings`, `sleep`, `idle-sleep`).
  `control.rs` is the shell's side.
- **Apps** are started from their `.desktop` files through GIO (`launch.rs`). Readers are apps too: the built-in
  reader is [Kore Ink Reader](https://github.com/fifthQuark/koreink-reader), a separate program and repository, and
  the default reader for each format is the system's own setting, with Kore Ink's list in
  `session/koreink-mimeapps.list`.
- **Plugins** are programs too, started when a page needs them (`sources.rs`, `docs/12`, `docs/21`).

## Windows

| Window | Kind | Made in |
|---|---|---|
| The bar | layer-shell, top edge | `shell.rs` |
| Quick settings | layer-shell, under the bar | `shell.rs` |
| Home with its tabs | an ordinary window, below the bar | `home.rs` |
| First start | inside Home, before the tabs | `setup.rs` |
| The sleep picture | layer-shell, over everything | `sleep.rs` |
| The Screen panel, Recents, low battery | layer-shell | `screen_panel.rs`, `recents.rs`, `battery.rs` |

Everything is drawn from the shared components and the six page templates in `ui/` (`docs/10`), styled by the
theme in `theme/` (`docs/11`), which turns a theme file and the panel's real gray levels into pixel sizes and colors.
Pages never scroll: long pages turn with Previous and Next (`SettingsTab::paged`), because e-ink turns pages.

## The files

| File | What it does |
|---|---|
| `main.rs`, `shell.rs` | Start-up, the bar, quick settings, and wiring the parts below together |
| `control.rs` | The control socket: commands out, state and asks in |
| `home.rs` | The Home window and its tabs |
| `books.rs` | The Books tab: the two home pages |
| `library.rs`, `library_prefs.rs` | The Library tab: views, sort and filter, collections, removing with undo |
| `catalog.rs` | The Catalog tab: OPDS catalogs through the OPDS plugin, search, download |
| `sources.rs` | Finding plugins, starting them on a thread of their own, stopping them when idle |
| `settings_tab.rs` and `settings_tab/` | The Settings tab and its pages, one file per larger page |
| `settings.rs` | `shell.toml`: reading and writing one setting at a time, keeping the rest of the file |
| `setup.rs` | First start: language, Wi-Fi, catalogs, reading comfort, tour |
| `sleep.rs` | Sleep: the picture, waiting for it to be drawn, logind, the cover, Restart and Turn Off |
| `sync_run.rs` | Sync: one pass at a time, from Settings, quick settings, a timer and before sleep |
| `wifi.rs`, `light.rs`, `power.rs`, `battery.rs` | NetworkManager, the front light, the battery, low battery |
| `fonts.rs`, `keyboards.rs`, `osk.rs` | Fonts and size, on-screen keyboard apps, opening the keyboard |
| `dictionaries.rs`, `dict_download.rs` | StarDict dictionaries, and the FreeDict download list |
| `reading.rs`, `recents.rs` | Reading times from the open book, and the open apps |
| `screen_panel.rs` | Refresh mode, color and contrast for the app in front |
| `launch.rs` | Starting apps and readers |
| `licenses.rs` | Licenses and credits |
| `sample.rs` | Every component on every template, for checking the look (`--sample`) |

## Where things are kept

| What | Where |
|---|---|
| Shell settings | `~/.config/koreink/shell.toml` (`settings.rs`) |
| Sync account, shared with Kore Ink Reader | `~/.config/koreink/reader-sync.conf` (`koreink-sync`) |
| The library | `~/.local/share/koreink/` (`koreink-library`) |
| Books | `~/Books`, or `KOREINK_BOOKS`, and the folders added in Settings |
| The person's plugins | `~/.local/share/koreink/plugins/<id>`; the system's in `/usr/share/koreink/plugins` |
| Plugin data, cache and downloads | `~/.local/share/koreink/plugin-data/<id>`, `~/.cache/koreink/plugins/<id>`, `~/.cache/koreink/downloads/<id>` |
| Dictionaries | `~/.local/share/stardict/dic` |

## How a few things happen

**A setting changes.** The page writes it to `shell.toml` at once (`settings.rs` keeps the rest of the file as it
was), sends the compositor anything it needs (`set-size`, `set-sleep-after`), and draws itself again. Settings
pages are drawn whole each time from what is saved, so what is shown is always what is kept.

**The cover closes.** The compositor's state says the cover is closed; `sleep.rs` shows the sleep picture, asks for
one clean refresh, runs sync before sleep if it is on, waits until the clean is done and the picture is drawn, then
asks logind to suspend. If the device wakes with the cover still closed, it goes back to sleep (D83, D84).

**A book is downloaded from a catalog.** `catalog.rs` asks the OPDS plugin, through `sources.rs`, for the book's
`content`; the plugin writes the file into its download folder; the shell checks the file's type and size, moves it
into the book folder under a name it chooses, and the library picks it up.

**Sync runs.** `sync_run.rs` reads the account, runs `koreink_sync::sync_all` on a worker thread, which reads and
writes KOReader `.sdr` folders (Kore Ink Reader's notes folder and those beside books) and talks to the person's own
server, then tells the pages that show sync. The reader sends its own place too (D84).

## Text and languages

Every word people read is in `locales/<lang>/koreink.ftl` (Fluent), with a comment saying where it appears, and is
used with `tr!(text, "id", arg = value)`. `cargo xtask check` refuses words written in the code, messages without a
comment, and messages used or translated that English does not have. Right-to-left languages mirror the whole layout (`docs/15`).

## Running and testing it

- `cargo test -p koreink-shell` runs the tests that need no screen.
- The shell runs on a PC inside the compositor's simulator, `koreink --simulate` (`docs/01`, "Simulation"), which
  shows the panel's own gray paper and colors. `koreinkctl` sends control socket commands by hand, including pretend touches, keys and the cover.
- `scripts/check.sh` runs everything CI runs, in the Alpine and Debian containers (`README.md`, "Building").
