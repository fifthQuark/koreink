# 12 Book sources: plugins, cloud storage and OPDS

A **source** is a place books come from. The local library stays the center: every source ends in a
file in the book folder, which then opens in the chosen reader.

```
Books page -> Sources -> koreink-shell -> plugin process -> OPDS, Dropbox, WebDAV, ...
                              |
                              +-- draws every screen itself
```

OPDS and cloud storage use the same plugin interface that others can use, so it is tested by our own
needs. Everything here is optional and off until the person adds a source.

## Plugin system

A plugin is a **separate program** plus a `plugin.toml`, in any language. The full interface is in
`docs/13-plugin-protocol.md`. It covers fixed sources such as cloud storage, sources that change such
as RSS, and file types that need converting, all with the same few building blocks.

Plugins extend Kore Ink's library. They are not apps; `docs/13` defines the difference.

**Rules**

- Plugins send data, never screens or code. The shell draws everything with its own templates.
- Out of process, so a crash or hang shows "This source stopped working" and nothing else breaks.
- The shell starts a plugin when needed and stops it after 60 seconds idle. Plugins cannot start
  themselves, wake the device or push. No remote folder is mounted.
- The shell chooses file names and checks type and size before adding a file to the library.
- With bubblewrap installed, a plugin sees only its own settings folder and the download folder.
  Without it, the add page says the plugin can read the person's files. The network list is a
  statement by the plugin, **not enforced** in protocol 1, and the page must say that.
- Secrets are kept in the plugin's own folder, readable by the user only (mode 0600). Never logged.
- Managed under **Settings > Plugins**: on or off, set up, permissions, remove. Never in the Apps tab.
- Installed as distribution packages, or from a file with **Settings > Plugins > Install a Plugin**
  (D84, D93): a `.tar`, `.tar.xz` or `.zip` holding the plugin's folder, unpacked and checked first, shown with
  what it adds, its network and whether it is kept apart, with a warning that plugins are programs,
  then installed into `~/.local/share/koreink/plugins/<id>`. No plugin store is built in, but the
  owner can add plugin sources, lists of plugins to download (D86). How to write, pack and list
  one is in `docs/21`.

## The index: searching every source at once

One SQLite database, `~/.cache/koreink/catalog.db`, holds what each source offers: titles, authors, series, format, size and
where to get it. Never passwords or book files. It is a cache, so deleting it only costs a refresh.

- Full-text search with SQLite's FTS5 (`unicode61 remove_diacritics 2`), ignoring accents and matching the start of words.
- **Languages without spaces need one extra step.** FTS5 treats a Japanese or Chinese title as one word. Before storing and
  before searching, put a space around every Chinese, Japanese, Korean and Thai character, and search them as a phrase.
  Tested with eight titles in six languages: without the step 4 of 8 searches found their book, with it all 8 did. The
  built-in `trigram` tokenizer found 3, because it needs three characters. Show the original title, never the split one.
- **Merging:** the same book in several sources is one result. Match on identifier (ISBN or the catalog's own), else on
  normalized title and author. When unsure, show two results.
- **Not every source can be copied.** A plugin says which kind it is in `plugin.toml`:

  | `index` | Meaning |
  |---|---|
  | `full` | The whole list can be fetched. For cloud folders and personal servers |
  | `recent` | Only new items are kept. For large public catalogs, which must not be crawled |
  | `none` | Nothing is kept |

  For `recent` and `none`, search shows local results first, then a **Search online too** button, which asks those
  sources through `search`. Results already on screen do not move.
- Updated by `refresh` (`docs/13`), only when Catalog is opened, on request, or while charging. Limit of 50,000 items per
  source by default.
- Works offline. Items from an unreachable source are marked, and Download waits until it is back.
- One writer, in the shell's worker thread. WAL mode. A damaged file is deleted and rebuilt.
- The text inside books is not indexed.

Measured on a PC with made-up data: 100,000 titles took 24 MB, and searches took 1 to 19 ms. Measure again on a device.

## Cloud storage: one plugin over rclone

rclone already supports Dropbox, WebDAV (including Nextcloud), Google Drive, OneDrive, S3, SFTP and
dozens more, so one small plugin covers them. The plugin runs `rclone lsjson` and `rclone copyto` for
each request and leaves nothing running.

- **WebDAV and SFTP:** server, name and password on the device.
- **Dropbox and other services with web sign-in:** rclone expects a browser. Offer importing a setup
  made with `rclone` on a computer first. Signing in on the device comes later, if a browser app is
  installed.
- rclone's own shared app keys may be rate limited or withdrawn by a service. Allow own keys.
- Version 1 browses and downloads. No upload, no deletion of remote files, no two-way sync.
- If rclone is not installed, offer to install it through Get apps.

Apache OpenDAL (Rust) was considered. It avoids an outside program, but its current release needs a
recent Rust (1.95), and sign-in would be ours to write. Reconsider if rclone uses too much memory.

## OPDS

OPDS is the common format for book catalogs, used by calibre, Calibre-Web, Kavita, Komga and public
sites. It ships as a bundled plugin, written in Rust.

- Read **OPDS 1.2 and 2.0**: browse, pages, search, details, covers, download.
- Sign-in with HTTP Basic. Refuse to send a password over plain HTTP, except to a local network
  address after a warning.
- If a book has several formats, prefer EPUB, then PDF, and let the person choose.
- Remember which books are already on the device.
- Evaluate the existing Rust crates (`opds-client`, `rustomize-opds`) before writing a parser. Both
  are young: check license, tests and behavior on bad input.
- Later: comic page streaming (OPDS-PSE), and borrowing with OPDS 2.0 availability.
- Start with an empty list plus an Add catalog page. Suggest public-domain catalogs, checking their
  terms first.

KOReader has its own OPDS browser. Kore Ink's is for people who use another reader.

## ACSM and protected books: left to third parties

Kore Ink contains no ACSM, Adobe or other DRM code, ships no such plugin and recommends none. Someone
else can add it without any change to Kore Ink, using two general features:

1. **`opens` in the plugin protocol** (`docs/13`). A plugin can declare file types it handles, such as
   `application/vnd.adobe.adept+xml`. The first time such a file is opened, the shell asks whether to
   use that plugin. If an app also handles the type, both are offered in plain words: "Add to library
   with (plugin)" or "Open in (app)". The choice is remembered. `expires` and `actions` cover end dates and commands such as Return.
2. **The default-reader setting.** If the resulting book needs a special reader, the third party
   supplies that reader as an ordinary app, and it appears in the list (`docs/07`).

`opens` is not special to ACSM. A comic converter or another ticket format could use it too.

With no plugin installed, opening an `.acsm` file shows "No installed app can open this file". A
protected book that the chosen reader refuses shows that reader's own message.

## Acceptance checks

- [ ] With 100,000 indexed items, results appear in under 100 ms on the target device
- [ ] Search works in airplane mode, and says how old the lists are
- [ ] A public catalog marked `recent` is never crawled page by page
- [ ] The database contains no passwords, tokens or signed links

- [ ] Two sample plugins, storage and RSS, each under 150 lines in a scripting language, work from
      `docs/13` alone, with no shell code that knows about either
- [ ] Plugins that hang, crash, send 1 GB of output or invalid JSON leave the shell usable
- [ ] A test plugin with `opens` for a made-up file type receives the file and adds a book
- [ ] RSS sample: new articles appear after refresh, open in both the built-in reader and KOReader, and turn pages
      from one article to the next when a whole feed is opened
- [ ] RSS sample: a refresh while an article is open causes no redraw and does not lose the position
- [ ] RSS sample: offline, stored items still list and prefetched articles open; read marks are sent later
- [ ] Articles with scripts, remote pictures or broken HTML give a clean, valid EPUB
- [ ] Unknown fields, item types, events and error kinds are ignored safely on both sides
- [ ] Installed plugins never appear in the Apps tab or Get apps, and apps never appear under Plugins
- [ ] A plugin cannot write outside the paths it was given, with bubblewrap installed
- [x] OPDS: browse, search and download from local test copies of Calibre-Web, Kavita and Komga (2026-12-24, `docs/plans/m9.md`)
- [x] OPDS: bad XML and JSON, huge feeds, endless page links and redirects are handled safely (`crates/koreink-opds/tests`)
- [ ] Storage: list and download over WebDAV from a local server, and from Dropbox with an imported setup
- [ ] 60 seconds after leaving Sources, no plugin or rclone process is running
