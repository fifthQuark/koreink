# Anki cards

This is a native Kore Ink reader plugin, not a KOReader plugin. It uses protocol 1's `reader`
ability and only Python's standard library.

## Use

1. Package this folder with `anki/` at the top of a `.tar` or `.tar.xz` archive, then install that
   archive through **Settings > Plugins > Install a Plugin**. For development, put the folder in
   `KOREINK_PLUGIN_DIR` instead.
2. Open a book in Kore Ink Reader. Select text or look up a word, then choose **Add to Anki**.
3. Edit the front, back, and deck in the form and save. The plugin underlines the looked-up word or
   selected range.
4. Open the book's **More** menu, choose **Make Anki cards**, and choose **Export cards to CSV**.
   **Show saved cards** lets you review them before exporting.

Cards and the in-progress form are stored in the plugin's private data directory. The export is
written as `anki-cards.csv` in the plugin's download directory. The CSV has `Front`, `Back`, and
`Tags` columns, so it can be imported into Anki's basic note type. Deck, book, and chapter names are
included as tags; choose the destination deck during Anki's import step.

The plugin does not use the network or send cards to a computer automatically.

## Check

From the repository root:

```sh
cargo test -p koreink-plugin --test anki --locked
```

The test drives the plugin through Kore Ink's runner, including selection, lookup, marks, saved-card
listing, and CSV export. It also runs with bubblewrap when available.
