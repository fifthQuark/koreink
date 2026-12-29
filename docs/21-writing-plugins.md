# 21 Writing a plugin

This is the guide for people who write plugins. `docs/13` is the design of the protocol and the reasons behind it;
this page says exactly what to write, with the messages as Kore Ink sends and reads them today. Where the two
differ, the code in `crates/koreink-plugin` is right, and this page is fixed to match it.

A working example is in `examples/plugins/sample-articles`: a source with one folder of two articles, in about 80 lines
of Python. A test (`crates/koreink-plugin/tests/example.rs`) runs it through the same code the shell uses, with and
without the sandbox, so it stays true.

## There is no binary interface

A plugin is **a separate program**, in any language, that reads requests on its standard input and writes replies on
its standard output, one JSON object per line. Nothing is loaded into Kore Ink, so there are no libraries to link,
no symbols, no structs in memory and nothing that breaks when Kore Ink is rebuilt. What stays fixed is the protocol:

- **The protocol number.** `plugin.toml` says `protocol = 1`. Kore Ink refuses a plugin that asks for a protocol it
  does not speak ("This plugin needs a newer Kore Ink" in Settings > Plugins).
- **Within protocol 1 things are only added**: new methods, new fields, new error kinds, new item types. Both sides
  ignore what they do not know, so a plugin written today keeps working, and a newer plugin still runs on an older
  Kore Ink, without the parts that are new.
- **A change that would break plugins** would be protocol 2, and Kore Ink would keep speaking 1 beside it.

The exact shapes are also written as a JSON schema, `crates/koreink-plugin/schema/protocol-1.schema.json`, with example
messages in `crates/koreink-plugin/tests/messages.txt`.

## What a plugin is made of

A folder with a `plugin.toml` and the program, plus anything else the program needs:

```
sample-articles/
  plugin.toml
  sample-articles.py  (the program, executable)
```

### `plugin.toml`

| Key | Needed | Meaning |
|---|---|---|
| `id` | yes | A name no other plugin has, written backwards like a web address: `org.example.sample-articles`. Letters, digits, `.`, `-` and `_` only. It names the plugin's folders, so keep it forever |
| `name` | yes | Its name, as people see it |
| `name_translations` | no | `{ he = "...", de = "..." }`. English, in `name`, is used where there is no translation. Or write `name.en` and `name.he` instead of `name` |
| `description` | no | One or two sentences, shown in Settings > Plugins. Translated the same way |
| `protocol` | yes | `1` |
| `exec` | yes | The program. With a slash, such as `./sample-articles.py`, it is in the plugin's folder; without one, such as `rclone-plugin`, it is found on the system's `PATH`. Never `..` |
| `abilities` | no | What Kore Ink may ask: `list`, `search`, `content`, `refresh`, `state`, `actions`, `reader`. Kore Ink asks nothing else |
| `opens` | no | File types it turns into books, as media types: `["text/x-opml"]` |
| `network` | no | Where it connects, shown to the person: `[]` for nowhere, `["*"]` for anywhere, or addresses. **Not enforced** in protocol 1, and Settings says so |
| `refresh_hours` | no | The shortest useful time between refreshes. Kore Ink decides when |
| `home` | no | `true` if it may offer one short section on the Books page |
| `index` | no | `full`, `recent` or `none`: how much of the source Kore Ink may keep for searching (`docs/12`) |
| `[[home_page]]` | no | Whole home pages to choose in Settings: `id` and `name` |
| `[reader]` | no | For the built-in reader: `sees`, `changes` and `[[reader.button]]` (`docs/13`, "Working with the open book") |
| `[labels]` | no | Translations for setting labels: `server = { en = "Server", he = "שרת" }` |

Keys Kore Ink does not know are ignored. The file may be at most 64 KB.

## How Kore Ink runs a plugin

- **Started when needed**, when a page needs the source, and **stopped after 60 seconds** without a request. A plugin
  never starts itself, wakes the device or pushes anything. Keep nothing important only in memory.
- **The first request is always `hello`.** After that, requests come **one at a time**: the next is sent after the
  reply to the last.
- **Each request has an `id`.** Answer with the same `id`. Before the answer, send as many `progress` lines as you
  like. Then exactly one `ok` or `error`.
- **Standard error** goes to Kore Ink's log, a line at a time. Write anything there; never secrets.
- **30 seconds without any line** while a request waits means the plugin is stuck: Kore Ink stops it and the page says
  "This source stopped working". Send `progress` during long work.
- **Cancel:** the person can stop a request. Kore Ink then sends `{"id": 9, "method": "cancel", "request": 7}`, with
  an `id` of its own, and expects no reply to it. Stop the work for request 7 if you can; a late reply to 7 is dropped.
- **Folders:** `hello` gives three, and they are the only places to write:
  - `data`: settings and secrets, readable by the person only. Also in `KOREINK_PLUGIN_DATA`.
  - `cache`: anything that can be thrown away. Also in `KOREINK_PLUGIN_CACHE`.
  - `download`: where files for `content` and `cover` go, unless a request names another `dir`.
- **The working folder** is the plugin's own folder, which may be read-only.

### The sandbox

Where **bubblewrap** is installed, the plugin runs inside it (`crates/koreink-plugin/src/runner.rs`):

- It sees the system read-only (`/usr`, `/etc`, `/opt`, `/lib`, `/bin`), its own folder read-only, and its three
  folders read-write. `HOME` is its `data` folder.
- It does not see the person's files, other plugins or Kore Ink's own files. `/tmp` is empty and its own.
- It shares the network, because protocol 1 states the network and does not enforce it.

Without bubblewrap the plugin runs as the person, and Settings > Plugins says it can read their files. Write the
plugin as if the sandbox is there: use only the folders you were given.

## Messages

One JSON object per line, UTF-8, ending with a newline. **Flush after every line**; many languages buffer standard
output when it is not a terminal. A line may be at most 4 MB.

```
request   {"id": 2, "method": "list", "folder": null, "page": null}
progress  {"id": 2, "progress": {"text": "Reading the feed", "part": 0.5}}
answer    {"id": 2, "ok": {"items": [...], "next": null}}
or        {"id": 2, "error": {"kind": "offline", "message": "No connection."}}
```

`text` in progress and `message` in an error are shown to the person: write them in the language `hello` asked for,
short and plain. `part` is how far, from 0 to 1, or left out.

### `hello`

```json
{"id": 1, "method": "hello", "protocol": 1, "lang": "he", "langs": ["he", "en"],
 "dir": "/home/me/.cache/koreink/downloads/org.example.sample-articles",
 "dirs": {"data": "...", "cache": "...", "download": "..."},
 "screen": {"width": 1264, "height": 1680}, "color": true, "dark": false}
```

Answer with `{"name": "Sample Articles", "version": "1.0"}`. Both are optional.

### `setup`

Asks what to ask the person, to add or change the source.

- Asked with no `answers`: reply with `fields` to ask for, or `{}` when nothing is needed.
- Asked with `answers` (`{"server": "...", "user": "..."}`): check them, keep them in `data`, and reply `{}` when done,
  `fields` again to ask more, or an `error` such as `sign_in` to say what is wrong.
- With `item`, it changes that item, from an action marked `"setup": true`. Send the `fields` filled in with `value`.

```json
{"fields": [
  {"id": "server", "label": "Server", "type": "text", "value": "https://"},
  {"id": "password", "label": "Password", "type": "password"},
  {"id": "kind", "label": "Kind", "type": "choice", "options": [{"id": "a", "label": "First"}, "Second"]}
]}
```

Types: `text`, `password`, `number`, `switch`, `choice`. At most 32 fields. For a sign-in on another device, reply
`{"code": "AB12-CD34", "url": "https://example.org/device"}` instead; the address must start with `https://`.

### `list` and `search`

```json
{"id": 3, "method": "list", "folder": "tides", "page": null}
{"id": 4, "method": "search", "query": "neap", "page": null}
```

`folder` is `null` at the top of the source. Reply with a page of items:

```json
{"title": "Tides", "items": [ ...items... ], "next": "page-2"}
```

`next` is any text you like, sent back as `page` for the next page, or `null` at the end. At most 200 items a page.

### Items

```json
{"id": "neap", "type": "article", "title": "Neap Tides", "author": "R. Lane", "lang": "en",
 "date": "2026-12-22T08:10:00Z", "size": 48211, "summary": "Why some tides barely rise.",
 "series": "Tides", "series_index": 2, "formats": ["application/epub+zip", "application/pdf"],
 "state": ["unread"], "note": "4 min", "expires": null, "prefetch": false,
 "actions": [{"id": "remove", "label": "Remove", "confirm": true},
             {"id": "edit", "label": "Edit", "setup": true}]}
```

Only `id` and `title` are needed. `id` must never change for the same thing: places and states hang on it.
`type` is `folder`, `book`, `article`, `issue` or `file`; anything else is shown as `file`. Dates are RFC 3339 and
sizes are numbers, which Kore Ink formats for the person.

### `cover`

```json
{"id": 5, "method": "cover", "item": "neap", "dir": "/.../covers"}
```

Write a picture into `dir` and reply `{"file": "neap.jpg"}`, the plain name only.

### `content`

```json
{"id": 6, "method": "content", "item": "neap", "dir": "/.../downloads/...", "format": "application/epub+zip"}
```

`format` is one of the item's `formats` that the person chose, or left out. Reply with one of:

- A file you wrote into `dir`: `{"file": "neap.epub", "media_type": "application/epub+zip", "keep": "library"}`
- One article: `{"article": {"title": "...", "author": "...", "html": "<p>...</p>", "images": ["wave.jpg"]}, "keep": "temporary"}`
- Several, made into one book: `{"title": "Today", "articles": [ ... ], "keep": "offline"}`

Kore Ink chooses the file's name in the library, checks its type and size, and never uses your file name as a path.
For articles it removes scripts, forms, styles, frames and remote pictures, and packs an EPUB. Pictures named in
`images` must be files you wrote into `dir`. `keep` is `library`, `offline` or `temporary` (`docs/13`).

### The rest

| Method | Ability | Request | Reply |
|---|---|---|---|
| `open_file` | `opens` | `path`, `media_type`, `dir` | Items or content, as above |
| `refresh` | `refresh` | `cursor`, `text` (what you sent last time) | `cursor`, `changed` (items), `removed` (ids), `reset`, `badge`, `home` |
| `event` | `state` | `event` (`opened`, `closed`, `removed`, `expired`, `marked_read`, `marked_unread`), `item` | `{}` |
| `action` | `actions` | `action`, `item` | `changed` (items), `removed` (ids), `message` |
| `home_page` | `[[home_page]]` | `page` | `title`, `subtitle`, `main_action`, `blocks` |
| `button`, `form`, `choose`, `reader_event` | `reader` | from the built-in reader, see `docs/13` | `panel`, `marks`, notes |

## Errors

`{"kind": "...", "message": "..."}`. Kore Ink shows a standard page for each kind:

| Kind | When |
|---|---|
| `sign_in` | The sign-in is missing or wrong. Kore Ink offers setup again |
| `offline` | No connection |
| `not_found` | No such item |
| `gone` | It was there and is not any more |
| `limit` | The service refuses more for now |
| `unsupported` | The plugin does not do this |
| `other` | Anything else. Unknown kinds count as `other` |

## Limits

| What | Limit |
|---|---|
| A line | 4 MB; a longer one is skipped |
| Items in a page | 200 |
| An article with its pictures | 20 MB |
| Silence while a request waits | 30 seconds, then the plugin is stopped |
| Idle | 60 seconds, then the plugin is stopped |
| `plugin.toml` | 64 KB |
| An installed package | 64 MB unpacked, 4096 files |

## Trying it by hand

A plugin is an ordinary program, so it can be tried in a terminal before Kore Ink sees it:

```sh
cd examples/plugins/sample-articles
printf '%s\n' \
  '{"id":1,"method":"hello","protocol":1,"lang":"en","langs":["en"],"dir":"/tmp"}' \
  '{"id":2,"method":"list","folder":null,"page":null}' \
  '{"id":3,"method":"list","folder":"tides","page":null}' \
  '{"id":4,"method":"content","item":"neap","dir":"/tmp"}' | ./sample-articles.py
```

Each line printed is one reply. To run it inside Kore Ink's runner, copy `crates/koreink-plugin/tests/example.rs`.

## Packaging and installing

Pack the folder, with the plugin's folder at the top of the archive:

```sh
tar -cJf sample-articles-1.0.tar.xz sample-articles/
```

A plain `.tar` works too, and so does a `.zip` (`zip -r sample-articles-1.0.zip sample-articles/`), with only stored or
deflated files and no encryption. Keep the program executable in the archive; Kore Ink also makes the program named in
`exec` executable when it installs. Archives may hold only plain files and folders: links, devices and names with
`..` are refused.

Then, on the device: copy the file anywhere, such as the Books folder, and open **Settings > Plugins > Install a
Plugin**. Kore Ink unpacks it, shows its name, what it adds, the network it says it uses and whether it is kept apart
from the person's files, and installs it on **Install** into `~/.local/share/koreink/plugins/<id>`. Installing the
same `id` again replaces the older copy. Remove it on its page in Settings > Plugins.

A distribution package installs the folder into `/usr/share/koreink/plugins/<id>` instead. A plugin the person
installed with the same `id` is used in its place. `KOREINK_PLUGIN_DIR` adds a folder before both, for development.

## Publishing plugins in a list

To let people download plugins, put the archives on a web server beside a `plugins.json` (D86). People add its
address in **Settings > Plugins > Plugin Sources > Add a Source**; Kore Ink has no source built in. Each plugin then
has **Get**, which downloads it, checks it, and shows the same Install page as a file.

Put `plugins.json` at the top of the domain, and the domain is all a person types: `plugins.example.org` stands for
`https://plugins.example.org/plugins.json`. An address ending in `/` works the same way. Any other address must be the
list's own, in full.

```json
{
  "koreink-plugins": 1,
  "name": { "en": "Harbor Plugins", "he": "תוספי הנמל" },
  "plugins": [
    {
      "id": "org.example.sample-articles",
      "name": { "en": "Sample Articles", "he": "מאמרים לדוגמה" },
      "version": "1.0",
      "description": "Two short example articles about tides.",
      "file": "sample-articles-1.0.tar.xz",
      "size": 1840,
      "sha256": "…64 hex digits…"
    }
  ]
}
```

- `koreink-plugins` is the list's version, 1. Anything else is not read as a list.
- `name` and `description` are a text, or a table of texts by language with `en` as the fallback.
- `file` is relative to the list's address, or a whole address. The list and the files must be `https`, or plain
  `http` on the device or the local network (`localhost`, private addresses and `.local` names).
- `size` and `sha256` must match the file exactly; a download that does not is thrown away. An entry without them, or
  larger than 64 MB, is left out of the list.
- The archive's own `plugin.toml` decides what is installed. A list can say anything about a plugin, so the Install
  page shows what the archive says, as for a file.

`sha256sum sample-articles-1.0.tar.xz` and `stat -c %s sample-articles-1.0.tar.xz` give the two values.

### A plugin kept as a folder

A source may keep a plugin as its folder instead of an archive (D93). A web server cannot list a folder, so the entry
names every file, in place of `file`, `size` and `sha256`:

```json
{
  "id": "org.example.sample-articles",
  "name": "Sample Articles",
  "version": "1.1",
  "folder": "sample-articles/",
  "files": [
    { "path": "plugin.toml", "size": 212, "sha256": "…" },
    { "path": "sample-articles", "size": 1630, "sha256": "…", "run": true },
    { "path": "data/articles.json", "size": 5120, "sha256": "…" }
  ]
}
```

- `folder` is relative to the list's address, or a whole address; without it, the plugin's id is the folder's name.
- Each `path` is inside the folder, with `/` between folders: no leading `/`, no `..`, no `\`, each path once.
  `"run": true` marks a program, which is made runnable.
- Every file must match its `size` and `sha256`, all files together at most 64 MB and 4096 files, as for an archive;
  otherwise the whole plugin is left out of the list, or thrown away when a download does not match.
- The files come down into one folder, which then goes through the same checks and Install page as an archive.

### A GitHub repository of plugin folders

A source can also be a GitHub repository's address, such as `https://github.com/owner/plugins`, or
`https://github.com/owner/plugins/tree/BRANCH` for a branch other than the default (D93). It needs no `plugins.json`:
each folder at the top of the repository that holds a `plugin.toml` is one plugin, and its `plugin.toml` gives the
id, name, description and version shown in the list.

```
plugins/
  anki/
    plugin.toml
    anki.py          (executable in git: it is made runnable)
    README.md
  sample-articles/
    plugin.toml
    ...
```

- The list and the downloads are read at one commit, the branch's newest when the list is read, so a download always
  matches what the list showed. Each file is checked against the size GitHub gives.
- A plugin folder that holds a link or another repository (a submodule), or a name that is not plain, is left out,
  as is one over 64 MB or 4096 files, or whose `plugin.toml` cannot be read.
- The repository must be public: Kore Ink does not sign in to GitHub. A private repository's list comes back empty
  or as "no list of plugins at that address".
- Reading a list uses two requests to GitHub's interface, which allows 60 an hour without signing in.

### Updating

Give `plugin.toml` a `version` (docs/13). Installing a plugin whose id is already installed replaces it, so an update
is the same as an install:

- **From a file or a folder:** Settings > Plugins > Install a Plugin, or the plugin's page > Update from a File. A
  plugin's folder, not packed, can be chosen too: open it and choose Use This Plugin Folder. The Install page says
  which version it replaces.
- **From a source:** when the list's `version` differs from the installed plugin's, its button reads Update; with the
  same version, or none, it reads Get Again.

## What this version shows

Version 1 of Kore Ink speaks all of protocol 1 (D52), and Settings > Plugins installs any plugin (D84). The pages that
show a plugin's work come in order (`docs/20`): today the Catalog tab shows the built-in OPDS plugin's catalogs.

Version 1.5 adds plugins to the built-in reader: buttons in the places `selection`, `lookup` and `menu`, every kind of
`panel`, and `marks`, kept while the book is open. Icons built in for buttons: `cards`, `translate`, `globe`, `book`,
`note-pencil`, `magnifying-glass`, `export` and `copy`; any other name shows a puzzle piece.

Sources from other plugins, sections and home pages from plugins follow, and in the reader the place `gesture`,
`reader_event`, and the changes `add_note`, `edit_note`, `goto`, `dictionary` and `status`.
