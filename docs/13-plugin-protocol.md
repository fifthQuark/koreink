# 13 Plugin protocol 1

The design and its reasons. To write a plugin, start with `docs/21`, which gives every message as Kore Ink
sends and reads it, and a working example.

The interface is built from a few general ideas, so new kinds of plugin fit without changes to Kore Ink.
**Nothing in it may be specific to one service.** A new need is first checked against the table at the
end. The protocol is extended only if no combination of existing abilities covers it.

## Plugins and apps are different things

**A plugin extends what Kore Ink already does. An app is made for its own ends.**

| | Plugin | App |
|---|---|---|
| Purpose | Adds to an existing part of Kore Ink, such as the library | Whatever its author wants |
| Screens | None. Kore Ink draws everything | Its own window and design |
| Where people see it | Inside Books and the built-in reader, and under Settings > Plugins | Its own icon in the Apps tab |
| Started by | Kore Ink, when that part is used | The person |
| Lifetime | Stops when idle | Runs until closed |
| Described by | `plugin.toml` and this protocol | A standard `.desktop` file |
| Knows about Kore Ink | Yes, made for it | No. Any Linux app works unchanged |
| Useful without Kore Ink | No | Yes |

**The test:** if it needs its own screen, it is an app. If it makes sense only as part of a Kore Ink page,
it is a plugin.

- An RSS plugin puts articles in the library. An RSS *app* is a separate feed reader. Both may exist.
- **Readers are apps**, including the built-in reader and KOReader. Choosing a default reader is choosing an app.
- A plugin never has an icon in the Apps tab, opens a window or starts an app. It hands content to Kore Ink,
  which opens it in the default reader.
- An app cannot add to Kore Ink's pages. If its author wants that too, they ship a plugin beside it, as a
  second program with its own `plugin.toml`. Each can be installed and removed alone.
- **Neither:** themes are data (`docs/11`), and adapters are device support (`docs/03`). KOReader's own
  plugins belong to KOReader. They are not used, loaded or shown here.

### What a plugin can extend

| Part of Kore Ink | Protocol 1 |
|---|---|
| Library: sources of books and articles | Yes |
| Library: turning a file type into library items | Yes (`opens`) |
| Books page: one short section | Yes (`home`) |
| Books page: a complete home page to choose | Yes (`home_page`), built from the shell's blocks |
| The open book, in the built-in reader | Yes (`reader`), see "Working with the open book" |
| Sleep picture, search, quick settings, status bar | Not yet. Possible later as new abilities |

Later parts are added only when someone has a real plugin for them. Each one must stay data-only.

## Ideas

| Idea | Meaning |
|---|---|
| **Item** | Anything shown in a list: folder, book, article, issue, file. It has a stable `id` |
| **Content** | What opens when an item is chosen. Made or fetched only then, never in advance unless asked |
| **Keep** | How long content stays: `library`, `offline` or `temporary` |
| **Refresh** | "What changed since last time?" A source may change between visits |
| **State** | Read, unread, starred. Can be reported back to the plugin |
| **Action** | An extra command on an item, with a label. The plugin defines it, the shell draws it |
| **Input file** | A file the person opened, which the plugin turns into items |

## Manifest: `plugin.toml`

```toml
id = "org.example.feeds"
name = "Feeds"
protocol = 1
exec = "feeds-plugin"
abilities = ["list", "content", "refresh", "state", "actions"]
opens = []                    # file types it accepts, for example ["text/x-opml"]
network = ["*"]               # shown to the person, not enforced
refresh_hours = 6             # shortest useful interval. The shell decides when
home = true                   # may offer one section on the Books page
index = "full"                # full, recent or none: see docs/12

[[home_page]]                 # optional: a whole home page to choose in Settings
id = "paper"
name = "Morning paper"
```

The shell calls only what `abilities` lists. A plugin may have one ability or all of them.

## Transport

JSON, one object per line, UTF-8, over standard input and output. Standard error goes to the log.
Every request has an `id` and gets progress messages, then exactly one `ok` or `error`. The shell
sends `hello` first. **Unknown fields and events are ignored on both sides**, so protocol 1 can grow.

| Method | Ability | Purpose |
|---|---|---|
| `hello` | always | Versions, languages in order of preference (BCP 47, such as `he` or `zh-Hans`), folders to use, screen size, color or not |
| `setup` | always | Returns the fields to ask for, or a code and web address. Called again with answers. With `item`, changes that item (fields come back filled in), from an action marked `setup` |
| `list`, `search` | `list`, `search` | Items, a page at a time |
| `cover` | `list` | Picture for an item, written to a given folder |
| `content` | `content` | Produce what opens for an item, in one of its `formats` if the person chose one (D53) |
| `open_file` | from `opens` | Turn an opened file into items or content for the library |
| `refresh` | `refresh` | Changes since `cursor` |
| `event` | `state` | Something happened to an item |
| `action` | `actions` | Run a command from an item's `actions` list |
| `cancel` | always | Stop a request |

Details the table leaves open, such as paging tokens and the shape of `setup` answers, are in D52 in `docs/00`, and the
whole protocol is written down as a JSON schema in `crates/koreink-plugin/schema/protocol-1.schema.json`.

## Items

```json
{"id": "post-8841", "type": "article", "title": "Tides", "author": "R. Lane",
 "date": "2026-12-22T08:10:00Z", "size": 48211, "state": ["unread"],
 "note": "4 min", "expires": null,
 "actions": [{"id": "star", "label": "Star"}]}
```

An action may say `"setup": true`: choosing it calls `setup` with the item's id as `item`, to change it, such as
editing a catalog's address. `"confirm": true` makes the shell ask before running it, as for removing. The shell
shows an item's actions when it is pressed and held (D80).

`type` is `folder`, `book`, `article`, `issue` or `file`. It affects only the icon and default choices.
An unknown type is shown as `file`. `id` must stay the same when the item changes, because reading
position and state depend on it.

## Content

The reply to `content` takes one of two forms.

**A file** the plugin wrote into the given folder:

```json
{"id": 12, "ok": {"file": "tides.epub", "media_type": "application/epub+zip", "keep": "library"}}
```

**An article**, as simple HTML with pictures. The shell cleans it and packs it into an EPUB, so plugins
for text need no EPUB code and every reader can open the result:

```json
{"id": 12, "ok": {"article": {"title": "Tides", "author": "R. Lane", "html": "<p>...</p>",
 "images": ["wave.jpg"]}, "keep": "temporary"}}
```

Cleaning removes scripts, forms, styles, frames and all remote links to pictures. Ordinary links stay.

For a **folder** item, the plugin may return `"articles": [...]`. They become one book with a chapter
for each, so a person turns pages through a whole feed without going back to the list. While such a
book is open it is never rebuilt. New articles wait for the next opening.

| `keep` | Where | Removed |
|---|---|---|
| `library` | The book folder, like any other book | Only by the person |
| `offline` | Plugin storage, listed in its source | When the plugin or person removes it, or after `expires` |
| `temporary` | Cache | Oldest first, over 200 MB in total. Never while open |

## Changing content

`refresh` sends the last `cursor`, any text the plugin likes, and gets back:

```json
{"id": 20, "ok": {"cursor": "2026-12-22T10:00Z", "changed": [], "removed": ["post-8102"],
 "badge": 12, "home": {"title": "Feeds", "items": ["post-8841", "post-8840"]}}}
```

- `changed` holds new and updated items. Send `"reset": true` to replace everything.
- The shell stores the items, so lists open at once and work offline.
- `prefetch: true` on an item asks for its content to be fetched in the same run, for offline reading.
- **The shell decides when:** when the source is opened, when the person asks, and, if they allow it,
  while charging or together with other sources. Never more often than `refresh_hours`.
- **Screen:** a refresh never redraws a page being read. A visible list shows "12 new, tap to update"
  once, rather than moving under the finger.
- `home` gives one short section on the Books page, at most 4 items, off until the person turns it on.

A plugin cannot run by itself, wake the device or push. This is what keeps many plugins affordable for
the battery.

### Home pages from plugins

A plugin may offer whole home pages. It still draws nothing: `home_page` returns a title and a list of blocks, and the
shell lays them out with its own components.

```json
{"id": 31, "ok": {"title": "Morning paper", "subtitle": "Wednesday 23 December",
 "main_action": {"label": "Read all 12", "item": "today"},
 "blocks": [{"kind": "list", "items": ["post-8841", "post-8840"]}]}}
```

Blocks in protocol 1: `feature` (one large item), `list`, `covers` (a grid) and `builtin` (`continue_reading` or
`recent_books`). The last answer is stored and shown at once, so Home never waits for a plugin.

## State and events

`event` tells the plugin about `opened`, `closed`, `removed`, `expired`, `marked_read`,
`marked_unread`. Events made offline are kept and sent at the next run, in order. The plugin may ignore
them or pass them to its service.

Reading percentage is not included, because readers do not share it in a common way. In the built-in reader, use the `reader` ability.

## Working with the open book

The `reader` ability lets a plugin add to the built-in reader. Turned on and off with the plugin in Settings > Plugins. **The reader is the host here**: it starts the
plugin itself and speaks the same protocol. Other readers, KOReader included, do not offer this.

**The engine does not limit this and is not changed for it.** The reader already gets text, positions, chapters and shapes from the engine. A plugin asks the
reader, and the reader asks the engine. No plugin code runs inside the reader.

```toml
abilities = ["reader"]

[reader]
sees = ["selection", "lookup", "book"]     # what it may be told, shown to the person and enforced
changes = ["marks"]                        # what it may do, shown to the person and enforced

[[reader.button]]
id = "add"
label = "Add to Anki"
icon = "cards"                             # a Phosphor name
places = ["selection", "lookup"]

[[reader.button]]
id = "make"
label = "Make Anki cards"
places = ["menu"]
```

**Places for a button:** `selection` (text is selected), `lookup` (a word is open in the dictionary), `menu` (the book's More page), `gesture` (can be chosen in
Settings > Gestures while a book is open). Up to two plugin buttons show in a panel. More go behind a button named More.

**`sees`: what the plugin is told**

| Name | Gives |
|---|---|
| `book` | Title, author, language, identifier, fingerprint. Events `book_opened` and `book_closed` |
| `selection` | On a button press: text, its sentence, the text just before and after, chapter, start and end position, percent |
| `lookup` | The same, with the word and the definition shown. Event `looked_up` if the plugin asks for it |
| `notes` | Highlights, notes and bookmarks. Event `notes_changed` |
| `position` | Place and percent. Event `page_turned`, at most one a second, and only the latest |
| `text` | Text of the current page or chapter. Shown to the person as "Can read your books" |

**`changes`: what the plugin may ask for**

| Request | Does |
|---|---|
| `marks` | Underlines or shades given words or ranges, without saving them as notes. For example words that already have a card. Limit 500 a chapter |
| `add_note`, `edit_note` | Adds or changes a highlight or note. The person sees it at once, and can undo |
| `goto` | Goes to a position. "Back to where I was" always works |
| `dictionary` | Answers lookups, shown as one more dictionary |
| `status` | One short text in the status line |

**`panel`, always allowed:** shows something, drawn by the reader with the normal components. Kinds: `message`, `choice`, `form` (text, number, switch, choice), `list` and `text`. One at a
time, only in answer to something the person did.

```
reader {"id":7,"method":"button","button":"add","place":"lookup","word":"quay","sentence":"...the whole quay went quiet to watch.",
        "definition":"A hard edge beside the water...","chapter":"The Night Watch","start":"/body/DocFragment[3]/...","end":"..."}
plugin {"id":7,"ok":{"panel":{"kind":"form","title":"New card","fields":[
        {"id":"front","type":"text","value":"quay"},{"id":"back","type":"text","value":"A hard edge beside the water..."},
        {"id":"deck","type":"choice","value":"Reading","options":["Reading","English"]}],"button":"Save"}}}
reader {"id":8,"method":"form","values":{"front":"quay","back":"...","deck":"Reading"}}
plugin {"id":8,"ok":{"marks":[{"word":"quay","style":"underline"}],"panel":{"kind":"message","text":"Saved. 13 cards wait to be sent."}}}
```

An Anki plugin keeps cards on the device, then writes a file Anki can import or sends them to Anki on a computer over Wi-Fi when the person asks.
The working example in `examples/plugins/anki` keeps cards in its data folder and exports an Anki-compatible CSV.

**Rules**

- The reader never waits for a plugin to turn a page, open a book or show a menu. A late answer is dropped if the person has moved on.
- A plugin that crashes or hangs is stopped with one message. The book is not affected.
- With no plugin asking for events, none runs while reading.
- What a plugin sees and changes is on its page in Settings. Asking for more after an update turns it off until the person agrees.
- Plugins never get engine objects, the notes file or the reader's settings file.

## Errors

`error` has a `kind` and a short `message` in the person's language. Kinds: `sign_in`, `offline`,
`not_found`, `gone`, `limit`, `unsupported`, `other`. The shell has a standard screen for each, for
example `sign_in` opens setup again. An unknown kind is treated as `other`.

## Languages

- Items and articles may carry `lang` (BCP 47). The shell uses it for font choice, direction and hyphenation, and writes it
  into the EPUB. Without it, direction is taken from the text.
- `plugin.toml` may translate its name, description and setting labels: `name.he = "..."`. English is the fallback.
- Send dates as RFC 3339 and sizes as numbers. The shell formats them for the person.

## Limits

Item lists 200 per page, one line 4 MB, article 20 MB with pictures, 30 seconds without any message
means stuck. Plugins stop after 60 seconds idle, except
while a book is open and they asked for its events. File names from plugins are never used as paths.

## Does it fit? Check before changing the protocol

| Plugin idea | Uses |
|---|---|
| OPDS catalog | `list`, `search`, `content` (file, `library`) |
| Dropbox, WebDAV | `list`, `content` (file, `library`) |
| **RSS and Atom** | `list`, `refresh`, `content` (article, `temporary`), `state`, `home`, `opens` for OPML |
| Read-later service | As RSS, plus `actions` (Archive) and `prefetch` |
| Daily newspaper | `refresh`, one `issue` with `articles`, `offline` with `expires` |
| Podcast or video player | An app, because it needs its own screen |
| Audiobook server | Later, with audiobooks: `list`, `search`, `content` (`docs/05`, Future versions) |
| Game, notes, browser, mail | Apps |
| Comic converter | `opens`, `content` (file, `library`) |
| Tickets such as ACSM, by third parties | `opens`, `content`, `expires`, `actions` (Return) |
| Wikipedia or dictionary lookup | `search`, `content` (article, `temporary`) |
| Library from another computer | `list`, `refresh`, `content` |
| **Anki cards** | `reader`: selection and lookup buttons, `marks`, `panel`, a menu entry |
| Notes export | `reader`: `notes` |
| Translation, encyclopedia lookup | `reader`: selection button, `panel` |
| Another dictionary format or online dictionary | `reader`: `dictionary` |
| Progress sync to another service | `reader`: `position` and `goto` |

## Example: opening a feed

```
shell  {"id":1,"method":"hello","protocol":1,"lang":"en","dir":"/run/.../feeds","color":false}
plugin {"id":1,"ok":{"name":"Feeds","version":"0.1"}}
shell  {"id":2,"method":"refresh","cursor":"2026-12-21T09:00Z"}
plugin {"id":2,"progress":{"text":"Checking 8 feeds","part":0.5}}
plugin {"id":2,"ok":{"cursor":"2026-12-22T10:00Z","changed":[{"id":"post-8841","type":"article","title":"Tides"}],"removed":[],"badge":1}}
shell  {"id":3,"method":"content","item":"post-8841"}
plugin {"id":3,"ok":{"article":{"title":"Tides","html":"<p>...</p>"},"keep":"temporary"}}
        (the shell packs an EPUB and opens it in the default reader)
shell  {"id":4,"method":"event","event":"closed","item":"post-8841"}
plugin {"id":4,"ok":{}}
```
